//! The X11 clipboard (the `CLIPBOARD` selection) for the text of an abbreviation: read for `{clipboard}`, lent for a paste
//! and given back after it (ICCCM, section 2).
//!
//! On X11 the clipboard keeps nothing itself: the program that copied holds the data and hands it to each program that
//! asks for it (`ConvertSelection`), so whoever puts text there must answer for it as long as it is there. Reading asks the
//! owner and waits for its answer until a deadline. Lending first asks the owner for everything it holds, each target with
//! its data (`snapshot`); then this connection takes the clipboard with the text and answers for it (`lend`, `serve`).
//! Giving back takes the clipboard once more with what was saved and answers for that on a thread of its own until
//! another program takes the clipboard (`give_back`, `keep`); a clipboard that held nothing is given back by letting it
//! go, which closing the connection does.
//!
//! What talks to the server is `SelectionLink` (`x11_clipboard_native`), so a fake stands in for it in the tests.

use std::io;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ks_config::logsetup;
use ks_text::pystr;

use crate::constants::{
    ATOM_TYPE, CLIPBOARD_MAX_TARGETS, CLIPBOARD_SERVICE_TARGETS, CLIPBOARD_SNAPSHOT_MAX_BYTES, CLIPBOARD_THREAD_NAME, INCR_TYPE, INTEGER_TYPE,
    PROPERTY_FORMAT_BYTES, PROPERTY_FORMAT_WORDS, PROPERTY_UNIT_BYTES, SERVER_TIME_HALF_RANGE, STRING_TARGET, TARGETS_TARGET, TEXT_TARGET,
    TIMESTAMP_TARGET, UTF8_MAX_BYTES_PER_CHARACTER, UTF8_MIME_TARGET, UTF8_STRING_TARGET,
};

const LOGGER: &str = "keyswitch.x11_clipboard";

/// The owner did not answer before the deadline.
const LATE: &str = "Буфер обмена не ответил вовремя";
/// What the clipboard holds could not be put aside whole: a target refused, one too large or sent in parts.
const NOT_WHOLE: &str = "Буфер обмена не вернуть таким, как он есть, поэтому текст не вставлен";

/// Another program asks for the clipboard this connection holds (`SelectionRequest`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionRequest {
    pub requestor: u32,
    pub target: u32,
    /// Where the requestor wants the data; 0 from an obsolete client, which takes it in the property named as the target.
    pub property: u32,
    /// When the requestor asked, as the server counts time; 0 for any time (`CurrentTime`).
    pub time: u32,
}

/// What the clipboard's connection hears from the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionEvent {
    /// The owner answered a `convert`: the data waits in the property `read` reads, or the owner refused it.
    Converted { target: u32, delivered: bool },
    /// Another program asks for the clipboard this connection holds.
    Requested(SelectionRequest),
    /// Another program took the clipboard.
    Cleared,
    /// The server's time, as `stamp` asked for it.
    Stamp(u32),
    /// Anything else: nothing waits for it.
    Other,
}

/// The value of a property: its type, its format (the bits of one unit: 8, 16 or 32) and its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyValue {
    pub kind: u32,
    pub format: u8,
    pub bytes: Vec<u8>,
    /// The property holds more than was read.
    pub more: bool,
}

/// One connection to the X server with a window of its own, for the clipboard.
pub trait SelectionLink: Send {
    /// The atom of `name` (`InternAtom`).
    fn atom(&self, name: &str) -> Result<u32, String>;
    /// The window that holds the clipboard; 0 for none.
    fn owner(&self) -> Result<u32, String>;
    /// Asks the owner for the clipboard as `target`, into a property of this connection's window (`ConvertSelection`).
    fn convert(&self, target: u32) -> Result<(), String>;
    /// Reads and deletes that property, `limit` bytes of it at most.
    fn read(&self, limit: usize) -> Result<PropertyValue, String>;
    /// Asks the server for its time: a `SelectionEvent::Stamp` brings it.
    fn stamp(&self) -> Result<(), String>;
    /// Takes the clipboard as of `time` (`SetSelectionOwner`); whether the server made this connection its owner.
    fn own(&self, time: u32) -> Result<bool, String>;
    /// Answers `request` with `value` in its property, or refuses it with None.
    fn answer(&self, request: &SelectionRequest, value: Option<&PropertyValue>) -> Result<(), String>;
    /// The next event, waiting `timeout` at most (None: as long as it takes); None when the time ran out.
    fn next_event(&self, timeout: Option<Duration>) -> Result<Option<SelectionEvent>, String>;
    /// The most bytes the value of one answer can carry.
    fn max_value_bytes(&self) -> usize;
    /// Whether two windows are of one connection to the server, which gives each connection ids of a range of its own.
    fn same_client(&self, window: u32, other: u32) -> bool;
}

/// Opens a connection for the clipboard.
pub type SelectionConnector = Arc<dyn Fn() -> Result<Box<dyn SelectionLink>, String> + Send + Sync>;

/// Everything the clipboard held: each target with its value, in the order its owner named them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedClipboard {
    items: Vec<(u32, PropertyValue)>,
}

/// The atoms the clipboard is spoken with.
struct Atoms {
    targets: u32,
    timestamp: u32,
    incr: u32,
    atom: u32,
    integer: u32,
    utf8: u32,
    text: u32,
    mime: u32,
    string: u32,
    service: Vec<u32>,
}

/// What came of asking the owner for one target.
enum Fetched {
    Value(PropertyValue),
    Refused,
    Late,
}

/// The clipboard as one connection sees it, and what it answers for while it holds it.
pub struct X11Clipboard {
    link: Box<dyn SelectionLink>,
    atoms: Atoms,
    /// What this connection answers with while it holds the clipboard.
    serving: Option<Vec<(u32, PropertyValue)>>,
    /// The server's time this connection took the clipboard at.
    owned_since: u32,
    /// Another program took the clipboard.
    lost: bool,
    /// The window the text is lent for took it: one of its targets was answered since `lend`.
    asked: bool,
    /// That window (`wait_for`); None while whoever takes the text counts.
    taker: Option<u32>,
}

/// A failure of the server's connection, as the user reads it.
fn unavailable(error: String) -> String {
    format!("Буфер обмена недоступен: {error}")
}

/// Whether server time `time` comes before `than` (`SERVER_TIME_HALF_RANGE`).
fn earlier(time: u32, than: u32) -> bool {
    let gap = than.wrapping_sub(time);
    gap != 0 && gap < SERVER_TIME_HALF_RANGE
}

/// Numbers of 32 bits as the bytes of a property of format 32: in the order of this machine, as the server sends them to it.
fn units(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_ne_bytes()).collect()
}

/// A thread for the clipboard that the system refused: what was copied before is gone.
fn thread_refused(error: io::Error) {
    logsetup::error(LOGGER, &format!("Буфер обмена не вернуть: поток для него не запущен: {error}"));
}

impl X11Clipboard {
    /// The clipboard over a new connection of `connector`.
    pub fn connect(connector: &SelectionConnector) -> Result<X11Clipboard, String> {
        X11Clipboard::open(connector().map_err(unavailable)?)
    }

    /// The clipboard over `link`, with the atoms it is spoken with.
    pub fn open(link: Box<dyn SelectionLink>) -> Result<X11Clipboard, String> {
        let atom = |name: &str| link.atom(name).map_err(unavailable);
        let atoms = Atoms {
            targets: atom(TARGETS_TARGET)?,
            timestamp: atom(TIMESTAMP_TARGET)?,
            incr: atom(INCR_TYPE)?,
            atom: atom(ATOM_TYPE)?,
            integer: atom(INTEGER_TYPE)?,
            utf8: atom(UTF8_STRING_TARGET)?,
            text: atom(TEXT_TARGET)?,
            mime: atom(UTF8_MIME_TARGET)?,
            string: atom(STRING_TARGET)?,
            service: CLIPBOARD_SERVICE_TARGETS.iter().map(|name| atom(name)).collect::<Result<_, _>>()?,
        };
        Ok(X11Clipboard { link, atoms, serving: None, owned_since: 0, lost: false, asked: false, taker: None })
    }

    /// The text on the clipboard, `limit` characters at most: UTF-8 if its owner gives it so, ISO Latin-1 otherwise, and an
    /// empty one when nobody holds the clipboard or what it holds is no text. A longer one, and an owner that does not
    /// answer by `deadline`, are refused with the reason.
    pub fn read_text(&mut self, limit: usize, deadline: Instant) -> Result<String, String> {
        if self.link.owner().map_err(unavailable)? == 0 {
            return Ok(String::new());
        }
        for target in [self.atoms.utf8, self.atoms.string] {
            let value = match self.fetch(target, limit * UTF8_MAX_BYTES_PER_CHARACTER, deadline)? {
                Fetched::Value(value) => value,
                Fetched::Refused => continue,
                Fetched::Late => return Err(LATE.to_owned()),
            };
            let text = if target == self.atoms.utf8 {
                String::from_utf8_lossy(&value.bytes).into_owned()
            } else {
                value.bytes.iter().copied().map(char::from).collect()
            };
            if value.kind == self.atoms.incr || value.more || pystr::len(&text) > limit {
                return Err(format!("В буфере обмена больше {limit} символов"));
            }
            return Ok(text);
        }
        Ok(String::new())
    }

    /// Everything the clipboard holds, read whole before `deadline`, or None when nobody holds it. Each target its owner
    /// names is asked for but those that are no data (`CLIPBOARD_SERVICE_TARGETS`). One larger than an answer can carry or
    /// than `CLIPBOARD_SNAPSHOT_MAX_BYTES` leaves for it, one sent in parts (`INCR`), a list of targets refused and an owner
    /// that does not answer in time make it a refusal: what could not be read could not be given back. A target the owner
    /// refuses is left out: nobody could have it, so nothing of it is lost.
    pub fn snapshot(&mut self, deadline: Instant) -> Result<Option<SavedClipboard>, String> {
        if self.link.owner().map_err(unavailable)? == 0 {
            return Ok(None);
        }
        let listed = self.fetch_whole(self.atoms.targets, CLIPBOARD_MAX_TARGETS * PROPERTY_UNIT_BYTES, deadline)?;
        let Some(listed) = listed.filter(|value| value.format == PROPERTY_FORMAT_WORDS) else {
            return Err(NOT_WHOLE.to_owned());
        };
        let mut targets: Vec<u32> = Vec::new();
        for target in listed.bytes.as_chunks::<PROPERTY_UNIT_BYTES>().0.iter().map(|bytes| u32::from_ne_bytes(*bytes)) {
            if !self.atoms.service.contains(&target) && !targets.contains(&target) {
                targets.push(target);
            }
        }
        let mut budget = CLIPBOARD_SNAPSHOT_MAX_BYTES;
        let mut items = Vec::with_capacity(targets.len());
        for target in targets {
            let limit = budget.min(self.link.max_value_bytes());
            if let Some(value) = self.fetch_whole(target, limit, deadline)? {
                budget = budget.saturating_sub(value.bytes.len());
                items.push((target, value));
            }
        }
        Ok(Some(SavedClipboard { items }))
    }

    /// Takes the clipboard with `text` and answers for it from now on: as UTF-8 (`UTF8_STRING`, `TEXT`,
    /// `text/plain;charset=utf-8`), and as ISO Latin-1 (`STRING`) when it has no other character.
    pub fn lend(&mut self, text: &str, deadline: Instant) -> Result<(), String> {
        let utf8 = |kind: u32| PropertyValue { kind, format: PROPERTY_FORMAT_BYTES, bytes: text.as_bytes().to_vec(), more: false };
        let mut items = vec![(self.atoms.utf8, utf8(self.atoms.utf8)), (self.atoms.text, utf8(self.atoms.utf8)), (self.atoms.mime, utf8(self.atoms.mime))];
        let latin: Option<Vec<u8>> = text.chars().map(|character| u8::try_from(character).ok()).collect();
        if let Some(bytes) = latin {
            items.push((self.atoms.string, PropertyValue { kind: self.atoms.string, format: PROPERTY_FORMAT_BYTES, bytes, more: false }));
        }
        if self.take(items, deadline)? { Ok(()) } else { Err("Буфер обмена не удалось занять, поэтому текст не вставлен".to_owned()) }
    }

    /// The window the text is lent for. A clipboard manager reads whatever is copied within milliseconds, and its request
    /// says nothing of the window that has the shortcut.
    pub fn wait_for(&mut self, window: Option<u32>) {
        self.taker = window;
    }

    /// Answers for the clipboard until `until`, or until another program takes it. With `after_asked`, only until that
    /// long after the window (`wait_for`) first took the text, if that comes sooner.
    pub fn serve(&mut self, until: Instant, after_asked: Option<Duration>) -> Result<(), String> {
        let mut asked_at: Option<Instant> = None;
        while !self.lost {
            if self.asked && asked_at.is_none() {
                asked_at = Some(Instant::now());
            }
            let limit = asked_at.zip(after_asked).map_or(until, |(at, delay)| until.min(at + delay));
            if self.next(limit)?.is_none() {
                break;
            }
        }
        Ok(())
    }

    /// Gives the clipboard back what `saved` held, unless another program took it meanwhile: what it holds then is the
    /// user's. A clipboard that held nothing is let go as the connection closes. The clipboard to `keep` answering for,
    /// if it was taken back.
    pub fn give_back(mut self, saved: Option<SavedClipboard>, deadline: Instant) -> Result<Option<X11Clipboard>, String> {
        let Some(saved) = saved.filter(|_| !self.lost) else {
            return Ok(None);
        };
        Ok(self.take(saved.items, deadline)?.then_some(self))
    }

    /// Answers for the clipboard on a thread of its own until another program takes it or the connection fails.
    pub fn keep(self) {
        let spawned = thread::Builder::new().name(CLIPBOARD_THREAD_NAME.to_owned()).spawn(move || self.serve_until_cleared());
        spawned.map_or_else(thread_refused, drop);
    }

    fn serve_until_cleared(mut self) {
        loop {
            if self.lost {
                return;
            }
            let Ok(Some(event)) = self.link.next_event(None) else { return };
            if self.handle(event).is_err() {
                return;
            }
        }
    }

    /// Takes the clipboard as of the server's time now, to answer with `items`; whether it was taken. Not when another
    /// program took it from this connection while the server's time was on its way: what it holds then is the user's.
    fn take(&mut self, items: Vec<(u32, PropertyValue)>, deadline: Instant) -> Result<bool, String> {
        self.link.stamp().map_err(unavailable)?;
        let time = loop {
            let Some(event) = self.next(deadline)? else {
                return Err("X-сервер не ответил вовремя".to_owned());
            };
            if let SelectionEvent::Stamp(time) = event {
                break time;
            }
        };
        if self.lost || !self.link.own(time).map_err(unavailable)? {
            return Ok(false);
        }
        self.serving = Some(items);
        self.owned_since = time;
        self.lost = false;
        self.asked = false;
        Ok(true)
    }

    /// `target`'s value read whole, or None when the owner refused it. One that holds more than `limit` bytes or comes in
    /// parts cannot be given back, and neither can a value the owner did not send in time.
    fn fetch_whole(&mut self, target: u32, limit: usize, deadline: Instant) -> Result<Option<PropertyValue>, String> {
        match self.fetch(target, limit, deadline)? {
            Fetched::Value(value) if value.kind == self.atoms.incr || value.more => Err(NOT_WHOLE.to_owned()),
            Fetched::Value(value) => Ok(Some(value)),
            Fetched::Refused => Ok(None),
            Fetched::Late => Err(format!("{LATE}, поэтому текст не вставлен")),
        }
    }

    /// Asks the owner for `target` and reads its answer, `limit` bytes of it at most.
    fn fetch(&mut self, target: u32, limit: usize, deadline: Instant) -> Result<Fetched, String> {
        self.link.convert(target).map_err(unavailable)?;
        loop {
            let Some(event) = self.next(deadline)? else {
                return Ok(Fetched::Late);
            };
            if let SelectionEvent::Converted { target: answered, delivered } = event
                && answered == target
            {
                return if delivered { self.link.read(limit).map(Fetched::Value).map_err(unavailable) } else { Ok(Fetched::Refused) };
            }
        }
    }

    /// The next event before `deadline`, handled; None when the time ran out.
    fn next(&mut self, deadline: Instant) -> Result<Option<SelectionEvent>, String> {
        let event = self.link.next_event(Some(deadline.saturating_duration_since(Instant::now()))).map_err(unavailable)?;
        if let Some(event) = event {
            self.handle(event)?;
        }
        Ok(event)
    }

    /// A request is answered, and the loss of the clipboard noted.
    fn handle(&mut self, event: SelectionEvent) -> Result<(), String> {
        if let SelectionEvent::Requested(request) = event {
            let property = if request.property == 0 { request.target } else { request.property };
            let request = SelectionRequest { property, ..request };
            let value = self.value_for(&request);
            self.link.answer(&request, value.as_ref()).map_err(unavailable)?;
        } else if event == SelectionEvent::Cleared {
            self.lost = true;
            self.serving = None;
        }
        Ok(())
    }

    /// What `request` is answered with: None while this connection holds no clipboard, for a request made before it took
    /// it, and for a target it does not have.
    fn value_for(&mut self, request: &SelectionRequest) -> Option<PropertyValue> {
        let items = self.serving.as_ref()?;
        if request.time != 0 && earlier(request.time, self.owned_since) {
            return None;
        }
        let words = |kind: u32, values: &[u32]| PropertyValue { kind, format: PROPERTY_FORMAT_WORDS, bytes: units(values), more: false };
        if request.target == self.atoms.targets {
            let mut listed = vec![self.atoms.targets, self.atoms.timestamp];
            listed.extend(items.iter().map(|(target, _)| *target));
            return Some(words(self.atoms.atom, &listed));
        }
        if request.target == self.atoms.timestamp {
            return Some(words(self.atoms.integer, &[self.owned_since]));
        }
        let value = items.iter().find(|(target, _)| *target == request.target).map(|(_, value)| value.clone());
        self.asked |= value.is_some() && self.taker.is_none_or(|window| self.link.same_client(window, request.requestor));
        value
    }
}

#[cfg(test)]
#[path = "x11_clipboard_tests.rs"]
pub(crate) mod tests;
