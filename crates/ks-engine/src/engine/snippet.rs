//! The text expander: the keys typed since the last space, kept apart from the word, and the abbreviation they may end
//! with (`ks_config::snippets`).
//!
//! The word of the engine is not touched: an abbreviation of signs (`т.е.`, `->`) is typed as signs always are, each
//! one the boundary of a word, and only the keys kept here say that it is one. Without an abbreviation on, nothing here
//! runs: no key is kept and no field is read.

use super::logging::technical_event;
use super::*;
use crate::constants::{SNIPPET_GHOST_CLIPBOARD, SNIPPET_PLAN_MODE, TAB_KEY_NAME, UNSCORED_CORRECTION_CONFIDENCE};
use super::types::is_action_boundary_key;
use ks_config::constants::{
    DEFAULT_SNIPPETS_GHOST, DEFAULT_SNIPPETS_INSTANT, GENERAL_SNIPPETS, GENERAL_SNIPPETS_GHOST, GENERAL_SNIPPETS_INSTANT, SNIPPET_GHOST_MIN_CHARACTERS,
    SNIPPET_MAX_CHARACTERS, SNIPPET_TRIGGER_MAX_CHARACTERS,
};
use ks_config::snippets::{Snippet, SnippetError, SnippetStore, TriggerMatch, render_snippet, starts_a_word, uses_clipboard};
use ks_context::context_policy::DecideOptions as PolicyOptions;

/// What puts an abbreviation's text in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
    /// A space, a sign, Enter or Tab after it: typed again after the text.
    Boundary,
    /// Its last character, with `general.snippets_instant`: nothing follows the text.
    Instant,
    /// Tab while its text shows at the caret (`general.snippets_ghost`): the Tab goes no further.
    Tab,
}

impl Ending {
    fn as_str(self) -> &'static str {
        match self {
            Ending::Boundary => "boundary",
            Ending::Instant => "instant",
            Ending::Tab => "tab",
        }
    }
}

/// An abbreviation just made of the selected text (`hotkeys.selection_snippet`), as the windows show it at the caret: its
/// name, its text, the other names it may have, and the way to give it one of those or to take it back.
#[derive(Clone)]
pub struct AddedSnippet {
    pub trigger: String,
    pub text: String,
    /// The names it may have (`snippets::proposed_triggers`), its own among them, the shortest first.
    pub names: Vec<String>,
    store: Arc<SnippetStore>,
}

impl AddedSnippet {
    #[must_use]
    pub fn new(snippet: &Snippet, names: Vec<String>, store: Arc<SnippetStore>) -> AddedSnippet {
        AddedSnippet { trigger: snippet.trigger.clone(), text: snippet.replacement.clone(), names, store }
    }

    /// The same abbreviation under the name `name`: another of `names` picked at the caret.
    pub fn renamed(&self, name: &str) -> Result<AddedSnippet, SnippetError> {
        let snippet = self.store.rename(&self.trigger, name)?;
        Ok(AddedSnippet::new(&snippet, self.names.clone(), self.store.clone()))
    }

    /// «Отменить»: the abbreviation goes, if it is still there. True when it was.
    pub fn remove(&self) -> Result<bool, SnippetError> {
        self.store.remove(&self.trigger)
    }
}

impl std::fmt::Debug for AddedSnippet {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("AddedSnippet").field("trigger", &self.trigger).field("names", &self.names).finish_non_exhaustive()
    }
}

impl PartialEq for AddedSnippet {
    fn eq(&self, other: &Self) -> bool {
        self.trigger == other.trigger && self.text == other.text && self.names == other.names && Arc::ptr_eq(&self.store, &other.store)
    }
}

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
        self.snippet_word_start = None;
        self.snippet_set_ghost(None);
    }

    /// Backspace erased the last key kept, or a character before them all.
    pub(super) fn snippet_backspace(&mut self) {
        if self.snippet_keys.pop().is_none() {
            self.snippet_reset(false);
        } else {
            self.snippet_show_ghost();
        }
    }

    /// The text at the caret is now `ghost`: the windows are told when it changes.
    fn snippet_set_ghost(&mut self, ghost: Option<(SnippetGhost, TriggerMatch)>) {
        if self.snippet_ghost == ghost {
            return;
        }
        self.snippet_ghost = ghost;
        // On X11 the window has Tab before KeySwitch hears it, unless the backend takes it while a text waits for it.
        self.backend.want_tab(self.snippet_ghost.is_some());
        for callback in self.shared.snippet_ghost_callbacks() {
            callback(self.snippet_ghost.as_ref().map(|(ghost, _)| ghost));
        }
    }

    /// The text of the abbreviation whose beginning the keys kept end with, shown at the caret (`general.snippets_ghost`),
    /// or none.
    fn snippet_show_ghost(&mut self) {
        let ghost = self.snippet_ghost_now();
        self.snippet_set_ghost(ghost);
    }

    /// A password field never gets here: its keys leave nothing kept (`handle_inner`).
    fn snippet_ghost_now(&mut self) -> Option<(SnippetGhost, TriggerMatch)> {
        if !self.snippets_on() || !self.flag(GENERAL_SNIPPETS_GHOST.path(), DEFAULT_SNIPPETS_GHOST) || !self.shared.snippet_ghost_drawn() {
            return None;
        }
        let found = self.snippets.suggest(&Self::snippet_readings(&self.snippet_keys), SNIPPET_GHOST_MIN_CHARACTERS)?;
        let application = self.backend.active_application();
        if self.snippet_refusal(None, &application).is_some() || (found.needs_start && !self.snippet_starts_word(found.typed, &application)) {
            return None;
        }
        let text = render_snippet(&found.snippet.replacement, &ks_config::logsetup::local_time(), Some(SNIPPET_GHOST_CLIPBOARD));
        let ghost = SnippetGhost { trigger: found.snippet.trigger.clone(), typed: found.typed, text };
        Some((ghost, found.as_match()))
    }

    /// Whether the last `typed` keys kept stand where a word begins: known from what was typed before them, or from the
    /// field, read once for each place (`snippet_word_start`).
    fn snippet_starts_word(&mut self, typed: usize, application: &str) -> bool {
        // Only opening brackets and quotes stand between the first key kept and the abbreviation (`TriggerStart::needs_start`).
        if self.snippet_start {
            return true;
        }
        let place = self.snippet_keys.len() - typed;
        if let Some((known, starts)) = self.snippet_word_start
            && known == place
        {
            return starts;
        }
        let keys = shown(self.snippet_keys.get(place..).unwrap_or_default());
        let starts = matches!(self.snippet_field(&keys, None, application), FieldVerdict::Shows { joined: false, .. });
        self.snippet_word_start = Some((place, starts));
        starts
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
        // The text shown at the caret goes in for a Tab, which goes no further: a Tab that comes here is one kept back
        // (`handle_inner`). One that cannot go in now leaves the Tab to do what it does.
        if let Some((_, found)) = self.snippet_ghost.clone().filter(|_| event.key_name == TAB_KEY_NAME && !event.shift())
            && self.snippet_expand(&found, event, Ending::Tab)?
        {
            return Ok(true);
        }
        let space = character.is_whitespace();
        if space || (!character.is_alphanumeric() && !self.snippet_continues(event)) {
            let readings = Self::snippet_readings(&self.snippet_keys);
            if let Some(found) = self.snippets.find(&readings)
                && self.snippet_expand(&found, event, Ending::Boundary)?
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
            self.snippet_word_start = None;
        }
        if self.snippet_instant(event)? {
            return Ok(true);
        }
        self.snippet_show_ghost();
        Ok(false)
    }

    /// With `general.snippets_instant`, an abbreviation the key just typed ends is replaced at once, with nothing after
    /// its text; true when it was. It waits for a space, a sign, Enter or Tab, as it does without the setting, while more
    /// keys may make it a longer abbreviation (`SnippetStore::extends`) or a longer word of a dictionary (`addr` begins
    /// `address`): replaced at once, it would leave no way to type those.
    fn snippet_instant(&mut self, event: &Stroke) -> EngineResult<bool> {
        if !self.flag(GENERAL_SNIPPETS_INSTANT.path(), DEFAULT_SNIPPETS_INSTANT) {
            return Ok(false);
        }
        let readings = Self::snippet_readings(&self.snippet_keys);
        let Some(found) = self.snippets.find(&readings) else {
            return Ok(false);
        };
        let waits = if self.snippets.extends(&readings, &found) {
            Some("longer_abbreviation")
        } else if self.snippet_begins_word(&found.snippet.trigger) {
            Some("longer_word")
        } else {
            None
        };
        if let Some(reason) = waits {
            technical_event!(self.shared, "snippet_waits", "reason": reason, "letters": found.length);
            return Ok(false);
        }
        self.snippet_expand(&found, event, Ending::Instant)
    }

    /// Whether a word of a dictionary of the program begins with `trigger` and goes on after it. Only an abbreviation of
    /// letters alone can begin one: the dictionaries hold no digits and no signs.
    fn snippet_begins_word(&self, trigger: &str) -> bool {
        if !trigger.chars().all(char::is_alphabetic) {
            return false;
        }
        let folded = pystr::casefold(trigger);
        self.models.iter().any(|model| {
            let (start, stop, exact) = model.frequencies.words().prefix_range_and_exact(&folded);
            stop - start > usize::from(exact)
        })
    }

    /// Whether the sign just typed is a part of an abbreviation, as the full stop of `т.` is of `т.е.`.
    fn snippet_continues(&self, event: &Stroke) -> bool {
        let mut keys = self.snippet_keys.clone();
        keys.push(event.clone());
        self.snippets.continues(&Self::snippet_readings(&keys))
    }

    /// Why the abbreviation found is not to be replaced here and now, if it is not; `key` is the one that replaces it, an
    /// Enter or Tab kept back among them, and none for the text shown at the caret, which waits for no key.
    fn snippet_refusal(&self, key: Option<&Stroke>, application: &str) -> Option<&'static str> {
        let own = self.shared.focused_window().is_some_and(|focus| focus.own) && !self.shared.test_field_focused();
        if own {
            // KeySwitch's own window: its abbreviations are typed in there to be kept, not expanded.
            Some("own_window")
        } else if self.application_excluded(application) {
            Some("application_excluded")
        } else if self.pending.is_some() || self.field_wait.is_some() || self.selection_pending.is_some() {
            Some("correction_pending")
        } else if self.deferred_action.as_ref().is_some_and(|action| key.is_none_or(|key| !Arc::ptr_eq(action, key))) {
            Some("action_pending")
        } else if self.mention_shown.is_some() {
            Some("mention_shown")
        } else {
            None
        }
    }

    /// The field read once, where an abbreviation was found or begins: never at any other key. `boundary` is the key after
    /// `typed`, which may stand in the field already, or not yet.
    fn snippet_field(&self, typed: &str, boundary: Option<&Stroke>, application: &str) -> FieldVerdict {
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
        let ahead = boundary.filter(|boundary| !boundary.deferred).map_or_else(String::new, |boundary| boundary.character.clone()) + &self.typed_ahead(&self.strokes);
        let Some((before, _)) = Self::typed_in_field(&field, typed, &ahead) else {
            return FieldVerdict::Refused("other_text");
        };
        FieldVerdict::Shows { field_id: Self::checked_field_id(&field), joined: starts_a_word(before.chars()) == Some(false) }
    }

    /// Replace the abbreviation `found` at `key`, if nothing stands in the way; whether a plan was made. `key` is the
    /// boundary typed after it (`Ending::Boundary`), its own last key (`Ending::Instant`) or the Tab that takes the text
    /// shown at the caret (`Ending::Tab`).
    fn snippet_expand(&mut self, found: &TriggerMatch, key: &Stroke, ending: Ending) -> EngineResult<bool> {
        let boundary = (ending == Ending::Boundary).then_some(key);
        let application = self.backend.active_application();
        let start = self.snippet_keys.len() - found.length;
        let keys: Strokes = self.snippet_keys.get(start..).unwrap_or_default().to_vec();
        let typed = shown(&keys);
        let refusal = self.snippet_refusal(Some(key), &application);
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
        let group = i64::from(key.group);
        let field_checked = !field_id.is_empty();
        self.pending = Some(Arc::new(CorrectionPlan {
            mode: SNIPPET_PLAN_MODE,
            context_field: field_id,
            paste: clipboard.is_some(),
            takes_action: ending == Ending::Tab,
            ..CorrectionPlan::new(
                strokes, boundary.filter(|boundary| !boundary.deferred).cloned(), group, group, original, replacement, UNSCORED_CORRECTION_CONFIDENCE,
                &application,
            )
        }));
        self.pending_trigger_keycode = i64::from(key.keycode);
        self.learning_prompt_after = None;
        technical_event!(
            self.shared, "snippet_matched", "letters": found.length, "reading": found.reading, "characters": characters,
            "lines": text.split('\n').count(), "clipboard": clipboard.is_some(), "field_checked": field_checked, "waiting_word": settled,
            "ending": ending.as_str(),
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
        // The abbreviation stands after the word before it: Pause pressed before the keys come up reaches that word no
        // more. Converted, it had the letters of `btw ->` erased from its end, `w ->` in place of `btw `.
        self.last_committed_stale = true;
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
