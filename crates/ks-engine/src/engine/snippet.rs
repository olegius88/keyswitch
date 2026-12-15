//! The text expander: the keys typed since the last space, kept apart from the word, and the abbreviation they may end
//! with (`ks_config::snippets`).
//!
//! The word of the engine is not touched: an abbreviation of signs (`т.е.`, `->`) is typed as signs always are, each
//! one the boundary of a word, and only the keys kept here say that it is one. Without an abbreviation on, nothing here
//! runs: no key is kept and no field is read.

use super::logging::technical_event;
use super::*;
use crate::constants::{SNIPPET_PLAN_MODE, UNSCORED_CORRECTION_CONFIDENCE};
use super::types::is_action_boundary_key;
use ks_config::constants::{GENERAL_SNIPPETS, SNIPPET_MAX_CHARACTERS, SNIPPET_TRIGGER_MAX_CHARACTERS};
use ks_config::snippets::{TriggerMatch, render_snippet, starts_a_word, uses_clipboard};
use ks_context::context_policy::DecideOptions as PolicyOptions;

/// The one character a key typed, if it typed one.
fn one_character(text: &str) -> Option<char> {
    let mut characters = text.chars();
    match (characters.next(), characters.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// The keys as the window shows them.
fn shown(keys: &[Stroke]) -> String {
    keys.iter().map(|key| key.character.as_str()).collect()
}

/// What a field read where the abbreviation ends says of it.
enum FieldVerdict {
    /// No field could be read: what the engine kept is all there is to go by.
    Unread,
    /// The field shows the abbreviation, its id given to the plan to check again before it is replaced; `joined` when what
    /// stands before it there joins it to a word (`starts_a_word`).
    Shows { field_id: String, joined: bool },
    /// Not to be replaced: a password field, a selection, other text than the keys typed.
    Refused(&'static str),
}

impl EngineCore {
    /// Whether abbreviations are expanded at all: one is on, the setting allows them and KeySwitch is not turned off.
    fn snippets_on(&self) -> bool {
        self.snippets.active() && self.flag(GENERAL_SNIPPETS.path(), true) && self.flag("enabled", true)
    }

    /// Nothing is kept any more; `start` says whether what stands before the next key is known to be no letter.
    pub(super) fn snippet_reset(&mut self, start: bool) {
        self.snippet_keys.clear();
        self.snippet_start = start;
        self.snippet_after = None;
    }

    /// Backspace erased the last key kept, or a character before them all.
    pub(super) fn snippet_backspace(&mut self) {
        if self.snippet_keys.pop().is_none() {
            self.snippet_reset(false);
        }
    }

    /// Each reading of `keys`: the characters on screen, then those of every layout; a reading in which a key types other
    /// than one character is empty.
    fn snippet_readings(keys: &[Stroke]) -> Vec<Vec<char>> {
        let groups = keys.iter().map(|key| key.characters.len()).max().unwrap_or_default();
        let reading = |pick: &dyn Fn(&KeyEvent) -> &str| keys.iter().map(|key| one_character(pick(key))).collect::<Option<Vec<char>>>().unwrap_or_default();
        std::iter::once(reading(&|key: &KeyEvent| key.character.as_str()))
            .chain((0..groups).map(|group| reading(&|key: &KeyEvent| key.character_for(group.to::<i32>()))))
            .collect()
    }

    /// A key that types text, Enter or Tab, as the text expander takes it (`handle_key`): true when it ended an
    /// abbreviation, which waits for the key to come up to be replaced (`pending`); the engine does nothing else with it.
    ///
    /// A space, Enter and Tab end an abbreviation, and so does a sign, unless it is a part of one (`т.` of `т.е.`). The
    /// keys up to it are then looked up in each reading, so `;sig` typed in the Russian layout (`жышп`) is found too; one
    /// that starts with a letter or a digit only as the window shows it (`SnippetStore::find`).
    pub(super) fn snippet_key(&mut self, event: &Stroke) -> EngineResult<bool> {
        if !self.snippets_on() {
            self.snippet_reset(false);
            return Ok(false);
        }
        let action = is_action_boundary_key(&event.key_name);
        let Some(character) = one_character(&event.character).filter(|_| Self::safe_text_stroke(event)).or(action.then_some('\n')) else {
            // A caret move, a function key, composed text: what stands before the caret is not known key by key.
            self.snippet_reset(false);
            return Ok(false);
        };
        let space = character.is_whitespace();
        if space || (!character.is_alphanumeric() && !self.snippet_continues(event)) {
            let readings = Self::snippet_readings(&self.snippet_keys);
            if let Some(found) = self.snippets.find(&readings)
                && self.snippet_expand(&found, event)?
            {
                return Ok(true);
            }
        }
        if space {
            self.snippet_reset(true);
            self.snippet_after = Some(event.clone());
            return Ok(false);
        }
        self.snippet_keys.push(event.clone());
        if self.snippet_keys.len() > SNIPPET_TRIGGER_MAX_CHARACTERS {
            // One key more than the longest abbreviation is enough to see what stands before it.
            self.snippet_keys.remove(0);
            self.snippet_start = false;
            self.snippet_after = None;
        }
        Ok(false)
    }

    /// Whether the sign just typed is a part of an abbreviation, as the full stop of `т.` is of `т.е.`.
    fn snippet_continues(&self, event: &Stroke) -> bool {
        let mut keys = self.snippet_keys.clone();
        keys.push(event.clone());
        self.snippets.continues(&Self::snippet_readings(&keys))
    }

    /// Why the abbreviation found is not to be replaced here and now, if it is not.
    fn snippet_refusal(&self, boundary: &Stroke, application: &str) -> Option<&'static str> {
        let own = self.shared.focused_window().is_some_and(|focus| focus.own) && !self.shared.test_field_focused();
        if own {
            // KeySwitch's own window: its abbreviations are typed in there to be kept, not expanded.
            Some("own_window")
        } else if self.application_excluded(application) {
            Some("application_excluded")
        } else if self.pending.is_some() || self.field_wait.is_some() || self.selection_pending.is_some() {
            Some("correction_pending")
        } else if self.deferred_action.as_ref().is_some_and(|action| !Arc::ptr_eq(action, boundary)) {
            Some("action_pending")
        } else if self.mention_shown.is_some() {
            Some("mention_shown")
        } else {
            None
        }
    }

    /// The field read once, where an abbreviation was found: never at any other key.
    fn snippet_field(&self, typed: &str, boundary: &Stroke, application: &str) -> FieldVerdict {
        let Some(field) = self
            .context_policy
            .reader
            .clone()
            .filter(|_| self.flag("detection.context_read_field", false))
            .and_then(|reader| reader.read(application, self.focus_or_zero()))
            .filter(|field| field.application == application)
        else {
            return FieldVerdict::Unread;
        };
        if field.sensitive {
            return FieldVerdict::Refused("sensitive_field");
        }
        if field.selection {
            return FieldVerdict::Refused("selection");
        }
        // The boundary and the keys queued after it may stand in the field already, or not yet.
        let ahead = if boundary.deferred { String::new() } else { boundary.character.clone() } + &self.typed_ahead(&self.strokes);
        let Some((before, _)) = Self::typed_in_field(&field, typed, &ahead) else {
            return FieldVerdict::Refused("other_text");
        };
        FieldVerdict::Shows { field_id: Self::checked_field_id(&field), joined: starts_a_word(before.chars()) == Some(false) }
    }

    /// Replace the abbreviation `found` at `boundary`, if nothing stands in the way; whether a plan was made.
    fn snippet_expand(&mut self, found: &TriggerMatch, boundary: &Stroke) -> EngineResult<bool> {
        let application = self.backend.active_application();
        let start = self.snippet_keys.len() - found.length;
        let keys: Strokes = self.snippet_keys.get(start..).unwrap_or_default().to_vec();
        let typed = shown(&keys);
        let refusal = self.snippet_refusal(boundary, &application);
        let verdict = if refusal.is_some() { FieldVerdict::Unread } else { self.snippet_field(&typed, boundary, &application) };
        let refusal = refusal.or(match &verdict {
            FieldVerdict::Refused(reason) => Some(*reason),
            // A part of a word: `addr` at the end of `paddr` or `ip_addr` is no abbreviation.
            FieldVerdict::Shows { joined: true, .. } if found.needs_start => Some("inside_word"),
            // After a click or a move of the caret, with no field to read, nothing says that no letter stands before it.
            FieldVerdict::Unread if found.needs_start && !self.snippet_start => Some("start_unknown"),
            FieldVerdict::Shows { .. } | FieldVerdict::Unread => None,
        });
        if let Some(reason) = refusal {
            technical_event!(self.shared, "snippet_not_expanded", "reason": reason, "letters": found.length);
            return Ok(false);
        }
        let template = found.snippet.replacement.as_str();
        let clipboard = if uses_clipboard(template) {
            match self.backend.read_clipboard_text(SNIPPET_MAX_CHARACTERS) {
                Ok(text) => Some(text),
                Err(error) => return Ok(self.snippet_not_expanded("clipboard_unreadable", &error.to_string())),
            }
        } else {
            None
        };
        let text = render_snippet(template, &ks_config::logsetup::local_time(), clipboard.as_deref());
        let characters = pystr::len(&text);
        if characters > SNIPPET_MAX_CHARACTERS {
            return Ok(self.snippet_not_expanded("text_too_long", &format!("Текст сокращения длиннее {SNIPPET_MAX_CHARACTERS} символов")));
        }
        let field_id = match verdict {
            FieldVerdict::Shows { field_id, .. } => field_id,
            FieldVerdict::Unread | FieldVerdict::Refused(_) => String::new(),
        };
        let waiting = self.snippet_waiting_word(&application)?;
        let settled = waiting.is_some();
        let (mut strokes, mut original, mut replacement) = waiting.unwrap_or_default();
        // A word decided with the abbreviation is replaced with it, and so are the signs typed between the two (`"`).
        let lead = if settled { self.snippet_keys.get(..start).unwrap_or_default().to_vec() } else { Vec::new() };
        original.push_str(&shown(&lead));
        original.push_str(&typed);
        replacement.push_str(&shown(&lead));
        replacement.push_str(&text);
        strokes.extend(lead);
        strokes.extend(keys);
        let group = i64::from(boundary.group);
        let field_checked = !field_id.is_empty();
        self.pending = Some(Arc::new(CorrectionPlan {
            mode: SNIPPET_PLAN_MODE,
            context_field: field_id,
            paste: clipboard.is_some(),
            ..CorrectionPlan::new(
                strokes, (!boundary.deferred).then(|| boundary.clone()), group, group, original, replacement, UNSCORED_CORRECTION_CONFIDENCE,
                &application,
            )
        }));
        self.pending_trigger_keycode = i64::from(boundary.keycode);
        self.learning_prompt_after = None;
        technical_event!(
            self.shared, "snippet_matched", "letters": found.length, "reading": found.reading, "characters": characters,
            "lines": text.split('\n').count(), "clipboard": clipboard.is_some(), "field_checked": field_checked, "waiting_word": settled,
        );
        // The word in progress is the abbreviation, or ends with it: it is no word to decide, and nothing typed before it
        // waits for it any more.
        self.strokes.clear();
        self.symbol_strokes.clear();
        self.source_group = -1;
        self.context_waiting = None;
        self.provisional = None;
        self.paused_conversion = None;
        self.kept.clear();
        self.insertion = None;
        self.untracked_token = false;
        self.early_switch_origin = None;
        self.early_switch_at = None;
        self.early_switch_length = 0;
        self.early_switch_returned = false;
        self.early_switch_undone = false;
        self.late_stroke_dirty_from = None;
        self.reset_pause_correction();
        self.snippet_reset(false);
        self.shared.update(Update { current_word: Some(String::new()), ..Update::default() });
        Ok(true)
    }

    /// The abbreviation stays as typed, and the user is told why; false, for the key goes on as any other.
    fn snippet_not_expanded(&self, reason: &str, message: &str) -> bool {
        technical_event!(self.shared, "snippet_not_expanded", "reason": reason);
        self.shared.update(Update {
            last_error: Some(message.to_owned()),
            last_action: Some("Сокращение не раскрыто".to_owned()),
            ..Update::default()
        });
        false
    }

    /// A word that waits for its next word (`context_waiting`) when that word is an abbreviation: it is decided alone, as
    /// it would be with nothing after it. Converted, it is replaced together with the abbreviation; its keys, its
    /// boundary and the two texts come back. Left waiting, the abbreviation's replacement ended the wait without a word,
    /// and `jr ;sig` kept `jr`.
    ///
    /// The question is the one an Enter after it asks (`settle_context_wait_at_action`): the text of an abbreviation is
    /// no word of the language to judge it beside, so the word is the last of what was typed. Asked as at its own space,
    /// it gets the answer it got there, which was to wait.
    fn snippet_waiting_word(&mut self, application: &str) -> EngineResult<Option<(Strokes, String, String)>> {
        let Some(waiting) = self.context_waiting.take() else {
            return Ok(None);
        };
        let previous = waiting.plan.clone();
        let follows = self.snippet_start && previous.boundary.as_ref().zip(self.snippet_after.as_ref()).is_some_and(|(boundary, after)| Arc::ptr_eq(boundary, after));
        let usable = follows
            && !waiting.converted
            && !waiting.after_caret_move
            && waiting.unread.is_none()
            && self.monotonic() <= waiting.deadline
            && waiting.window == self.focus_or_zero()
            && previous.application == application
            && self.context_assists()
            && previous.strokes.iter().all(|stroke| i64::from(stroke.group) == previous.source_group);
        if !usable {
            self.log_context_wait("context_wait_cancelled", Some(&waiting), "snippet_follows", &[]);
            return Ok(None);
        }
        let boundary = previous.boundary.clone().expect("it follows the boundary");
        let trigger = ks_lang::intent_model::CorrectionTrigger::Enter;
        let mode = self.text_setting("detection.context_policy", "assist");
        let result = self.context_policy.decide(&waiting.decision, &previous.replacement, previous.target_group, &self.detector, trigger.as_str(), &mode, &PolicyOptions {
            field_override: Some(waiting.field.clone()),
            ..PolicyOptions::default()
        })?;
        if !result.decision.should_convert {
            self.log_context_wait("context_wait_cancelled", Some(&waiting), "snippet_kept_the_word", &[]);
            return Ok(None);
        }
        self.log_context_wait("context_wait_settled", Some(&waiting), "snippet", &[]);
        let mut strokes = previous.strokes.clone();
        strokes.push(boundary.clone());
        Ok(Some((strokes, format!("{}{}", previous.original, boundary.character), format!("{}{}", previous.replacement, boundary.character))))
    }

    /// The window shows what `plan` typed: the keys kept here are no longer what stands before the caret.
    ///
    /// A word converted while it is typed stays the keys it was, read in the layout it went to; anything else leaves
    /// nothing kept, and only a boundary typed again, a space or a sign, says what stands before the next key. The keys
    /// typed after the word come back as typed again and are kept then.
    pub(super) fn snippet_after_injection(&mut self, plan: &CorrectionPlan) {
        if !self.snippets.active() {
            return;
        }
        let begins = plan.strokes.first().and_then(|first| self.snippet_keys.iter().position(|key| Arc::ptr_eq(key, first)));
        let word_goes_on = plan.boundary.is_none()
            && plan.trailing.is_empty()
            && plan.replaced_strokes.is_empty()
            && plan.mode != SNIPPET_PLAN_MODE
            && self.deferred_action.is_none();
        if let Some(place) = begins.filter(|_| word_goes_on) {
            self.snippet_keys.truncate(place);
            let group = plan.target_group.to::<i32>();
            self.snippet_keys.extend(plan.strokes.iter().map(|key| Arc::new(KeyEvent { group, character: key.character_for(group).to_owned(), ..(**key).clone() })));
            return;
        }
        let start = plan.boundary.as_ref().map_or(self.deferred_action.is_some(), |boundary| one_character(&boundary.character).is_some_and(|character| !character.is_alphanumeric()));
        self.snippet_reset(start);
    }

    /// The abbreviation is replaced. It is no correction: nothing to undo, to convert back with Pause or to keep in the
    /// history, and the text typed after it is not counted as typed after a correction.
    pub(super) fn snippet_applied(&mut self, plan: &CorrectionPlan) {
        self.last_correction = None;
        self.correction_origin = None;
        self.last_committed = None;
        self.last_committed_stale = true;
        self.pause_agreement_open = false;
        self.forget_text_after_correction();
        self.provisional = None;
        self.paused_conversion = None;
        self.kept.clear();
        self.context_policy.stream.clear();
        self.shared.update(Update {
            current_group: Some(plan.target_group),
            last_action: Some("Сокращение раскрыто".to_owned()),
            last_error: Some(String::new()),
            ..Update::default()
        });
    }
}
