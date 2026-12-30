//! An Enter or Tab kept back that comes before the field shows the word it ends, and a field that still shows what the last Enter
//! took away.
//!
//! A program reports its text a moment after the keys: a page in Edge 15 to 60 ms, a long chat up to 150 ms once a message has gone,
//! and a page busy with every key 110 ms and more. Who types a short word and Enter at once is quicker. Read then, the field held
//! nothing of the word, or the message before it, and the word was refused as one typed into another text (`field_changed`), or judged
//! without knowing that it opens the field: `Ytn` and `ye lf` went out as typed, 53 of 880 such messages on such a page. The hook holds
//! the keyboard for that Enter, so nothing comes into the field but what is on its way there: the word is asked about once the field
//! shows it, and no later than a correction waits for its field (`detection.field_catch_up`).

use super::logging::technical_event;
use super::{pystr, text_for_group, Arc, EngineCore, EngineResult, InsertionPoint, LanguageModel, Stroke};
use crate::constants::SENT_TEXT_CHARACTERS;
use ks_backend::FieldContext;
use ks_cast::To as _;
use ks_context::context_policy::{caret_lag, FieldRead};

impl EngineCore {
    /// The word an Enter or Tab ends: decided at once, or once the field shows it. The field is read for the word's own question either
    /// way, and not a second time.
    pub(super) fn end_word_at_action(&mut self, action: &Stroke) -> EngineResult<()> {
        if self.waits_for_shown_word() {
            return Ok(());
        }
        self.commit_word_with_field(action)
    }

    /// The question about the word an Enter or Tab ends, with the field as it was read a moment ago (`word_shown`). That read is for no
    /// other word: left there by a wait a click or another window ended, it was taken for the field of the next one.
    fn commit_word_with_field(&mut self, action: &Stroke) -> EngineResult<()> {
        let ended = self.commit_word(action);
        self.field_read = FieldRead::Anew;
        ended
    }

    /// Whether the word is asked about later, when the field shows it.
    ///
    /// Only right after its letters: a field that has had the time a correction waits for shows them or never will. Nor is a word
    /// waited for that its own layout knows and the other does not: it stays whatever the field says.
    fn waits_for_shown_word(&mut self) -> bool {
        let catch_up = self.field_catch_up_seconds();
        let now = self.monotonic();
        let asked = self.flag("detection.context_read_field", false) && self.flag("detection.context_aware", true) && self.context_assists();
        if !asked || !self.last_word_input_at.is_some_and(|at| now - at < catch_up) || self.stays_as_typed() {
            return false;
        }
        match self.word_shown() {
            Some((false, field)) if self.late_field.as_ref() != Some(&field) => {
                // The switch of its first letters that waited for the field has nothing to wait for: the whole word is decided.
                self.field_wait = None;
                technical_event!(self.shared, "action_awaiting_field", "typed_characters": self.strokes.len(), "catch_up_ms": super::ms(catch_up));
                self.action_field_until = Some(now + catch_up);
                self.action_waited_until = self.action_field_until;
                self.field_read = FieldRead::Anew;
                true
            }
            Some((true, _)) => {
                self.late_field = None;
                false
            }
            _ => false,
        }
    }

    /// The timer of `waits_for_shown_word`: the word is decided once the field shows it, or when its time is over, and the Enter goes on
    /// after it. A field that did not show the word in its time (an editor's input buffer) is not waited for again until it shows one.
    pub fn ask_word_at_action(&mut self) -> EngineResult<()> {
        let (Some(until), Some(action)) = (self.action_field_until, self.deferred_action.clone()) else {
            return Ok(());
        };
        let read = self.word_shown();
        let shown = read.as_ref().is_some_and(|(shown, _)| *shown);
        if !shown && read.is_some() && self.monotonic() < until {
            self.field_read = FieldRead::Anew;
            return Ok(());
        }
        technical_event!(self.shared, "action_field_read", "shown": shown);
        self.action_field_until = None;
        self.late_field = read.filter(|_| !shown).map(|(_, field)| field);
        self.commit_word_with_field(&action)?;
        self.maybe_execute_pending(&action)
    }

    /// Whether the word is one of its own layout and none of the other.
    fn stays_as_typed(&self) -> bool {
        let knows = |(group, model): (i64, &Arc<LanguageModel>)| model.score(&text_for_group(&self.strokes, group)).known.then_some(group);
        (0..).zip(&self.models).filter_map(knows).eq([self.source_group])
    }

    /// Whether the field shows the word in progress before its caret, and which field it is; None for a field that cannot be read, or
    /// that a word is not looked for in.
    fn word_shown(&mut self) -> Option<(bool, String)> {
        let application = self.backend.active_application();
        let read = self.context_policy.reader.as_ref()?.read(&application, self.focus_or_zero());
        self.field_read = FieldRead::Before(read.clone());
        let field = read?;
        if field.sensitive || field.selection {
            return None;
        }
        let typed = text_for_group(&self.strokes, self.source_group);
        Some((caret_lag(&field.before, &field.after, &typed, true).is_some(), field.field_id))
    }

    /// The window has an Enter now that the text before it was typed for: a field read next may still show that text.
    pub(super) fn note_sent_text(&mut self) {
        let text = &self.context_policy.stream.text;
        let tail = pystr::slice(text, Some(-SENT_TEXT_CHARACTERS.to::<i64>()), None).to_owned();
        self.sent_text = (!tail.is_empty()).then(|| (tail, self.monotonic()));
    }

    /// Where a word begins whose field still shows the text the last Enter took away (a message sent): after that Enter, at the
    /// beginning of a line. Read as it stood, the word was one typed right behind the last word of the message, and stayed as typed.
    pub(super) fn begun_after_sent_text(&self, field: &FieldContext) -> Option<InsertionPoint> {
        let (sent, at) = self.sent_text.as_ref()?;
        let late = self.monotonic() - at < self.field_catch_up_seconds() && field.after.is_empty() && field.before.ends_with(sent.as_str());
        late.then(|| {
            technical_event!(self.shared, "field_shows_sent_text", "since_ms": super::ms(self.monotonic() - at));
            InsertionPoint { head: String::new(), tail: String::new() }
        })
    }
}
