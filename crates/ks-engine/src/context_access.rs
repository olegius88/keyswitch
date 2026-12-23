//! Optional, explicitly enabled accessibility reads outside keyboard hooks.

use ks_cast::To as _;
use crate::constants::{FIELD_READER_RETRY_DELAYS_SECONDS, MILLISECONDS_PER_SECOND, NO_BREAK_SPACE};
use ks_backend::{FieldContext, FieldReader, FieldRole, ManagedFieldReader, ReaderFailure};
use ks_context::input_context::Clock;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::sync::{Arc, Mutex, PoisonError};

/// Opens the reader of this platform, on the thread that will read with it.
pub type ReaderFactory = Arc<dyn Fn() -> Result<Box<dyn ManagedFieldReader>, ReaderFailure> + Send + Sync>;
/// A compositor that knows the keyboard is in a password field it draws itself says so before any accessibility read.
pub type PasswordFocus = Arc<dyn Fn(i64) -> bool + Send + Sync>;

thread_local! {
    // COM/provider ownership stays on the engine worker: the reader is built on the thread that reads with it and
    // never leaves it, and only one engine runs in a process.
    static READER: RefCell<Option<Box<dyn ManagedFieldReader>>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct ReaderState {
    status: String,
    failure_stage: Option<&'static str>,
    failure_type: Option<&'static str>,
    failure_name: Option<&'static str>,
    failure_code: Option<i64>,
    last_read_ms: Option<i64>,
    retry_attempts: usize,
    retry_after: Option<f64>,
}

pub struct PlatformFieldReader {
    factory: ReaderFactory,
    clock: Clock,
    password: Option<PasswordFocus>,
    state: Mutex<ReaderState>,
}

impl PlatformFieldReader {
    pub fn new(factory: ReaderFactory, clock: Clock) -> PlatformFieldReader {
        PlatformFieldReader {
            factory,
            clock,
            password: None,
            state: Mutex::new(ReaderState { status: "not_requested".to_owned(), ..ReaderState::default() }),
        }
    }

    #[must_use]
    pub fn with_password_focus(mut self, password: PasswordFocus) -> PlatformFieldReader {
        self.password = Some(password);
        self
    }

    fn state(&self) -> std::sync::MutexGuard<'_, ReaderState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Provider status without field contents.
    ///
    /// The exception's class name and, where the provider gives one, its HRESULT are named here on purpose: they say
    /// which call fails without carrying a single character the user typed. Anything else the provider puts into an
    /// exception stays out of the log.
    pub fn diagnostics(&self) -> Map<String, Value> {
        let state = self.state();
        let mut result = Map::new();
        result.insert("status".into(), json!(state.status));
        result.insert("failure_stage".into(), json!(state.failure_stage));
        result.insert("failure_type".into(), json!(state.failure_type));
        if let Some(name) = state.failure_name {
            result.insert("failure_name".into(), json!(name));
        }
        if let Some(code) = state.failure_code {
            result.insert("failure_code".into(), json!(code));
        }
        if let Some(elapsed) = state.last_read_ms {
            result.insert("last_read_ms".into(), json!(elapsed));
        }
        result
    }

    pub fn close(&self) {
        READER.with_borrow_mut(|reader| {
            if let Some(mut reader) = reader.take() {
                reader.close();
            }
        });
        *self.state() = ReaderState { status: "not_requested".to_owned(), ..ReaderState::default() };
    }

    pub fn retry_diagnostics(&self) -> Map<String, Value> {
        let state = self.state();
        let mut result = Map::new();
        result.insert("attempts".into(), json!(state.retry_attempts));
        result.insert("limit".into(), json!(FIELD_READER_RETRY_DELAYS_SECONDS.len()));
        let after = state.retry_after.map(|after| (ks_text::py_round((after - (self.clock)()) * MILLISECONDS_PER_SECOND)).to::<i64>().max(0));
        result.insert("after_ms".into(), json!(after));
        result
    }

    /// The last attempt failed (`fail`): the next one waits for its time, or never comes.
    fn unavailable(&self) -> bool {
        self.state().status == "unavailable"
    }

    /// The reader of this thread, built where it is not yet; false, with the failure recorded, where it cannot be.
    fn opened(&self) -> bool {
        let opened = READER.with_borrow_mut(|reader| {
            if reader.is_none() {
                *reader = Some((self.factory)()?);
            }
            Ok::<(), ReaderFailure>(())
        });
        match opened {
            Ok(()) => true,
            Err(failure) => {
                self.fail("initialization", failure);
                false
            }
        }
    }

    fn fail(&self, stage: &'static str, failure: ReaderFailure) -> Option<FieldContext> {
        // Never format provider exceptions: they may contain user text. Missing dependencies, access denial and failed
        // cleanup require an explicit reset, not repeated calls against the same failure.
        let mut state = self.state();
        "unavailable".clone_into(&mut state.status);
        state.failure_stage = Some(stage);
        state.failure_name = Some(failure.failure_name);
        state.failure_code = failure.failure_code;
        state.failure_type = Some(failure.failure_type);
        // A missing module or a denied right needs a new process, so nothing is gained by asking again. Everything else
        // is about one window at one moment - a provider that has not woken up, a call that ran out of time - and the
        // next application may answer immediately, so the attempts slow down to one a minute instead of stopping for good.
        let delay = FIELD_READER_RETRY_DELAYS_SECONDS[state.retry_attempts.min(FIELD_READER_RETRY_DELAYS_SECONDS.len() - 1)];
        state.retry_after = if failure.permanent { None } else { Some((self.clock)() + delay) };
        None
    }
}

/// The field with its no-break spaces read as the spaces that were typed.
///
/// Firefox shows a space at the end of an editable element as a no-break one until a letter follows it (`vs\u{a0}` after
/// `vs `). The field then did not end with the word and its space, and the correction made at that space was refused as
/// one of a changed field.
fn typed_spaces(mut field: FieldContext) -> FieldContext {
    for text in [&mut field.before, &mut field.after] {
        *text = text.replace(NO_BREAK_SPACE, " ");
    }
    field
}

impl FieldReader for PlatformFieldReader {
    fn read(&self, application: &str, window: i64) -> Option<FieldContext> {
        if application.is_empty() || window == 0 {
            return None;
        }
        if self.password.as_ref().is_some_and(|password| password(window)) {
            let mut field = FieldContext::new(application, format!("{window}:compositor"));
            field.role = FieldRole::Password;
            field.sensitive = true;
            "compositor".clone_into(&mut field.source);
            return Some(field);
        }
        if self.unavailable() {
            let mut state = self.state();
            if state.retry_after.is_none_or(|after| (self.clock)() < after) {
                return None;
            }
            state.retry_attempts += 1;
            drop(state);
            // Reopen a failed bridge, never carry stale field ranges into a retry. A bridge that cannot even be closed
            // is dropped all the same: holding the reference would only send the next attempt into the same broken object.
            READER.with_borrow_mut(|reader| {
                if let Some(mut reader) = reader.take() {
                    reader.close();
                }
            });
        }
        if !self.opened() {
            return None;
        }
        let started = (self.clock)();
        let result = READER.with_borrow(|reader| reader.as_ref().expect("just opened").read(application, window));
        // How long the provider took is a fact about the provider, and the only way to tell "too slow for the timeout"
        // from "cannot do it at all" without printing anything the user typed.
        self.state().last_read_ms = Some((ks_text::py_round(((self.clock)() - started) * MILLISECONDS_PER_SECOND)).to::<i64>());
        match result {
            Err(failure) => self.fail("read", failure),
            Ok(result) => {
                let mut state = self.state();
                if result.is_some() { "available" } else { "unsupported_field" }.clone_into(&mut state.status);
                state.failure_stage = None;
                state.failure_type = None;
                state.failure_name = None;
                state.failure_code = None;
                state.retry_attempts = 0;
                state.retry_after = None;
                result.map(|field| typed_spaces(field.bounded()))
            }
        }
    }

    /// The platform's own answer where it has one (UI Automation's password flag of the focused element, one call), not a
    /// read of a dozen calls: the engine asks it at the first key of every word. The text is not read, so the status of the
    /// last read stands. A failed reader is reopened or left alone as a read decides, and the compositor's word is the
    /// read's, so those go through `read`.
    fn sensitive(&self, application: &str, window: i64) -> Option<bool> {
        if application.is_empty()
            || window == 0
            || self.password.as_ref().is_some_and(|password| password(window))
            || self.unavailable()
        {
            return self.read(application, window).map(|field| field.sensitive);
        }
        if !self.opened() {
            return None;
        }
        match READER.with_borrow(|reader| reader.as_ref().expect("just opened").sensitive(application, window)) {
            Ok(answer) => answer,
            Err(failure) => {
                self.fail("read", failure);
                None
            }
        }
    }

    fn status(&self) -> String {
        self.state().status.clone()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    type Answer = Result<Option<FieldContext>, ReaderFailure>;

    struct Scripted {
        answers: Arc<Mutex<VecDeque<Answer>>>,
        closed: Arc<AtomicU64>,
    }

    impl ManagedFieldReader for Scripted {
        fn read(&self, _application: &str, _window: i64) -> Answer {
            self.answers.lock().unwrap().pop_front().unwrap_or(Ok(None))
        }
        fn close(&mut self) {
            self.closed.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn failure(permanent: bool) -> ReaderFailure {
        ReaderFailure { failure_type: "T", failure_name: "N", failure_code: Some(7), permanent }
    }

    #[test]
    fn a_reader_opens_fails_retries_and_closes() {
        let answers: Arc<Mutex<VecDeque<Answer>>> = Arc::default();
        let closed = Arc::new(AtomicU64::new(0));
        let opens: Arc<Mutex<VecDeque<Result<(), ReaderFailure>>>> = Arc::default();
        let now = Arc::new(AtomicU64::new(0));
        let clock_now = now.clone();
        let clock: Clock = Arc::new(move || clock_now.load(Ordering::SeqCst).to::<f64>());
        let (factory_answers, factory_closed, factory_opens) = (answers.clone(), closed.clone(), opens.clone());
        let factory: ReaderFactory = Arc::new(move || {
            factory_opens.lock().unwrap().pop_front().unwrap_or(Ok(()))?;
            let opened: Box<dyn ManagedFieldReader> = Box::new(Scripted { answers: factory_answers.clone(), closed: factory_closed.clone() });
            Ok(opened)
        });
        let reader = PlatformFieldReader::new(factory, clock);
        assert_eq!(reader.status(), "not_requested");
        assert!(reader.read("", 1).is_none() && reader.read("app", 0).is_none());

        // An opening that fails for now, and the attempts that wait for their time.
        opens.lock().unwrap().push_back(Err(failure(false)));
        assert!(reader.read("app", 1).is_none());
        assert_eq!(reader.diagnostics()["failure_stage"], "initialization");
        assert_eq!((&reader.diagnostics()["failure_name"], &reader.diagnostics()["failure_code"]), (&json!("N"), &json!(7)));
        assert!(reader.retry_diagnostics()["after_ms"].is_i64());
        assert!(reader.read("app", 1).is_none());
        now.store(1000, Ordering::SeqCst);

        // A text, then a field it cannot read, then a failure in the read, which closes the old reader on the next try.
        answers.lock().unwrap().push_back(Ok(Some(FieldContext::new("app", "1"))));
        assert!(reader.read("app", 1).is_some());
        assert_eq!(reader.status(), "available");
        assert!(reader.diagnostics().contains_key("last_read_ms"));
        assert!(reader.read("app", 1).is_none());
        assert_eq!(reader.status(), "unsupported_field");
        answers.lock().unwrap().push_back(Err(failure(false)));
        assert!(reader.read("app", 1).is_none());
        assert_eq!(reader.diagnostics()["failure_stage"], "read");
        now.store(2000, Ordering::SeqCst);
        answers.lock().unwrap().push_back(Ok(Some(FieldContext::new("app", "1"))));
        assert!(reader.read("app", 1).is_some());
        assert_eq!(closed.load(Ordering::SeqCst), 1);

        // A failure that lasts: no more attempts, whatever the clock says.
        answers.lock().unwrap().push_back(Err(failure(true)));
        assert!(reader.read("app", 1).is_none());
        now.store(100_000, Ordering::SeqCst);
        assert!(reader.read("app", 1).is_none());
        assert_eq!(reader.retry_diagnostics()["after_ms"], Value::Null);
        reader.close();
        reader.close();
        assert_eq!(reader.status(), "not_requested");
        assert_eq!(closed.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_password_field_the_compositor_knows_is_never_read() {
        let factory: ReaderFactory = Arc::new(|| Err(failure(true)));
        let reader = PlatformFieldReader::new(factory, Arc::new(|| 0.0)).with_password_focus(Arc::new(|window| window == 5));
        let field = reader.read("app", 5).unwrap();
        assert!(field.sensitive && field.role == FieldRole::Password && field.source == "compositor");
        assert!(reader.read("app", 6).is_none());
        assert!(!reader.diagnostics().is_empty());
    }

    #[test]
    fn a_no_break_space_of_the_field_is_read_as_the_space_typed() {
        let answers: Arc<Mutex<VecDeque<Answer>>> = Arc::default();
        let factory_answers = answers.clone();
        let factory: ReaderFactory = Arc::new(move || {
            let opened: Box<dyn ManagedFieldReader> = Box::new(Scripted { answers: factory_answers.clone(), closed: Arc::default() });
            Ok(opened)
        });
        let reader = PlatformFieldReader::new(factory, Arc::new(|| 0.0));
        let mut shown = FieldContext::new("app", "1");
        "one \u{a0}two\u{a0}".clone_into(&mut shown.before);
        "\u{a0}three".clone_into(&mut shown.after);
        answers.lock().unwrap().push_back(Ok(Some(shown)));
        let field = reader.read("app", 1).unwrap();
        assert_eq!((field.before.as_str(), field.after.as_str()), ("one  two ", " three"));
        reader.close();
    }

    #[test]
    fn the_password_question_takes_the_platform_answer_and_leaves_the_status_of_reads() {
        let answers: Arc<Mutex<VecDeque<Answer>>> = Arc::default();
        let opens: Arc<Mutex<VecDeque<Result<(), ReaderFailure>>>> = Arc::default();
        let now = Arc::new(AtomicU64::new(0));
        let clock_now = now.clone();
        let clock: Clock = Arc::new(move || clock_now.load(Ordering::SeqCst).to::<f64>());
        let (factory_answers, factory_opens) = (answers.clone(), opens.clone());
        let factory: ReaderFactory = Arc::new(move || {
            factory_opens.lock().unwrap().pop_front().unwrap_or(Ok(()))?;
            let opened: Box<dyn ManagedFieldReader> = Box::new(Scripted { answers: factory_answers.clone(), closed: Arc::default() });
            Ok(opened)
        });
        let reader = PlatformFieldReader::new(factory, clock).with_password_focus(Arc::new(|window| window == 5));
        // No application or window, and a password field the compositor draws: as a read answers.
        assert_eq!((reader.sensitive("", 1), reader.sensitive("app", 0), reader.sensitive("app", 5)), (None, None, Some(true)));
        // A reader that cannot be built, then one that failed and waits for its time: as a read.
        opens.lock().unwrap().push_back(Err(failure(false)));
        assert_eq!(reader.sensitive("app", 1), None);
        assert_eq!(reader.diagnostics()["failure_stage"], "initialization");
        let mut password = FieldContext::new("app", "1");
        password.sensitive = true;
        answers.lock().unwrap().push_back(Ok(Some(password)));
        assert_eq!(reader.sensitive("app", 1), None);
        now.store(1000, Ordering::SeqCst);
        assert_eq!(reader.sensitive("app", 1), Some(true));
        assert_eq!(reader.status(), "available");
        // A reader that works answers itself (here as its read does), and the status stays that of the last read.
        answers.lock().unwrap().push_back(Ok(Some(FieldContext::new("app", "1"))));
        assert_eq!(reader.sensitive("app", 1), Some(false));
        assert_eq!(reader.sensitive("app", 1), None);
        assert_eq!(reader.status(), "available");
        answers.lock().unwrap().push_back(Err(failure(false)));
        assert_eq!(reader.sensitive("app", 1), None);
        assert_eq!((reader.status().as_str(), &reader.diagnostics()["failure_stage"]), ("unavailable", &json!("read")));
        reader.close();
    }
}
