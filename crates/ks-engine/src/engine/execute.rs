//! A correction is carried out: the keys typed after it collected, the backend's injection, and what the engine then knows.

use super::logging::technical_event;
use super::russian_signs::literal;
use super::shared::QueueItem;
use super::*;
use crate::constants::{CORRECTION_ATTEMPTS, KEPT_SIGNS_PLAN_MODE, LATE_STROKE_COMMIT_MODE, SHIFT_KEYS, SHIFT_REFUSAL, SIGNS_BACK_PLAN_MODE, SNIPPET_PLAN_MODE};
use ks_backend::constants::{CHORD_MODIFIERS_MASK, SHIFT_MASK};
use ks_backend::{BackendError, Injection, TextExpansion};
use ks_context::context_policy::{caret_lag, ends_with_typed, typed_short_of};
use ks_context::input_context::CONTEXT_TTL;
use std::sync::atomic::Ordering;

fn owned(strokes: &[Stroke]) -> Vec<KeyEvent> {
    strokes.iter().map(|stroke| (**stroke).clone()).collect()
}

fn is_planned(planned: &[*const KeyEvent], stroke: &Stroke) -> bool {
    planned.contains(&Arc::as_ptr(stroke))
}

impl EngineCore {
    // The kind of a key that keeps the keys typed after a word from being typed again; never its character.
    //
    // The log said only that one was there, and the one correction a user lost this way in October could
    // not be told apart from a space typed early (notebook, 10.10.2026: Pause found nothing to convert after it).
    fn late_key_kind(event: &KeyEvent) -> &'static str {
        if is_modifier_key(&event.key_name) {
            return "modifier";
        }
        if is_shortcut(event) {
            return "shortcut";
        }
        if event.key_name == "BackSpace" {
            return "backspace";
        }
        if is_navigation_key(&event.key_name) {
            return "navigation";
        }
        if event.character == " " {
            return "space";
        }
        if !event.character.is_empty() && pystr::isprintable(&event.character) {
            return "composed";
        }
        "other_key"
    }

    pub(super) fn late_text_key(event: &KeyEvent) -> bool {
        event.pressed
            && !event.character.is_empty()
            && pystr::isprintable(&event.character)
            && event.character != " "
            && !is_modifier_key(&event.key_name)
            && !is_navigation_key(&event.key_name)
            && event.key_name != "BackSpace"
            && !(event.control() || event.alt() || event.super_key())
    }

    /// A key of text, or the space after one, that goes with the correction of a word before it. The switch of a word in progress
    /// takes no space along: it ends that word, and its boundary decides it.
    pub(super) fn follows_word(plan: &CorrectionPlan, event: &KeyEvent) -> bool {
        let space = event.character == " " && !(event.control() || event.alt() || event.super_key());
        Self::late_text_key(event) || (space && plan.word_is_over())
    }

    /// The text typed after ``original``: the keys queued, and the word begun since if ``original`` is
    /// not the word in progress (a decision put off to a later key: the next word's letters are taken).
    pub fn typed_after(&self, original: &str) -> String {
        let same = self.strokes.iter().map(|stroke| stroke.character.as_str()).collect::<String>() == original;
        if same { self.typed_ahead(&self.strokes) } else { self.typed_ahead(&[]) }
    }

    /// The text typed after the given strokes that the field may already show.
    ///
    /// The hook passes every key on to the window as it queues it, and a correction
    /// runs only once the key that triggered it is up. A user who presses the next
    /// letter before the space comes up (rollover typing) has the next word begun by
    /// then, and keys still queued behind the trigger stand in the field too.
    /// `collect_late_input` deletes such keys with the word and types them again; the
    /// field check has to expect them as well. It refused every such correction as a
    /// changed field: with the field reader on, `ghbdtn vbh` typed with the `v` pressed
    /// before the space came up stayed as typed, its next word with it (Windows field
    /// logs, 08.10.2026). Plain text only, up to the first key that is not.
    pub fn typed_ahead(&self, typed: &[Stroke]) -> String {
        let planned: Vec<*const KeyEvent> = typed.iter().map(Arc::as_ptr).collect();
        let mut ahead = String::new();
        // The strokes outside `typed` come first; the queue is looked at only if they do not end the text.
        for stroke in self.strokes.iter().filter(|stroke| !is_planned(&planned, stroke)) {
            if !stroke.pressed || is_modifier_key(&stroke.key_name) {
                continue;
            }
            if stroke.character.is_empty() || !pystr::isprintable(&stroke.character) || stroke.control() || stroke.alt() || stroke.super_key() {
                return ahead;
            }
            ahead.push_str(&stroke.character);
        }
        for item in self.shared.queued() {
            let QueueItem::Key(item) = item else {
                break;
            };
            if !item.pressed || is_modifier_key(&item.key_name) {
                continue;
            }
            if item.character.is_empty() || !pystr::isprintable(&item.character) || item.control() || item.alt() || item.super_key() {
                break;
            }
            ahead.push_str(&item.character);
        }
        ahead
    }

    /// Why the field read before a correction is not where its word was typed; empty if it is.
    ///
    /// The text before the caret ends with the word and its boundary, and then with as much
    /// of the text typed ahead as the window has taken in so far.
    fn field_refusal(plan: &CorrectionPlan, field: Option<&FieldContext>, suffix: &str, ahead: &str) -> &'static str {
        let Some(field) = field else {
            return "unread";
        };
        if field.field_id != plan.context_field || field.application != plan.application {
            return "other_field";
        }
        if field.sensitive || field.selection {
            return "sensitive_or_selected";
        }
        let boundaries = ahead.char_indices().map(|(index, _)| index).chain(std::iter::once(ahead.len()));
        for end in boundaries {
            if caret_lag(&field.before, &field.after, &format!("{suffix}{}", ahead.get(..end).unwrap_or_default()), true).is_some() {
                return "";
            }
        }
        "other_text"
    }

    /// Whether the field shows before the caret the text `plan` replaces, as far as it can be read: a plan of a field that
    /// was never read is not checked. The undo hotkey asks it before it reaches across words (`undo_across_words`): an undo
    /// refused as it is typed would leave the word in progress untracked, where the hotkey should do what it did before.
    pub(crate) fn field_shows(&self, plan: &CorrectionPlan) -> bool {
        if plan.context_field.is_empty() {
            return true;
        }
        let field = self.context_policy.reader.as_ref().and_then(|reader| reader.read(&plan.application, self.focus_or_zero()));
        Self::field_refusal(plan, field.as_ref(), &plan.original, &self.typed_ahead(&plan.strokes)).is_empty()
    }

    /// How long a correction may wait for its field (`detection.field_catch_up`); a value not offered is the default.
    pub(super) fn field_catch_up_seconds(&self) -> f64 {
        let mut value = self.text_setting("detection.field_catch_up", DEFAULT_FIELD_CATCH_UP);
        if !FIELD_CATCH_UP_CHOICES.contains(&value.as_str()) {
            DEFAULT_FIELD_CATCH_UP.clone_into(&mut value);
        }
        if value == FIELD_CATCH_UP_OFF { 0.0 } else { value.parse::<f64>().unwrap_or(0.0) / MILLISECONDS_PER_SECOND }
    }

    /// Whether a correction waits for a field that has not shown its word yet, rather than give it up.
    ///
    /// A browser or an Electron editor on Windows reports its text a moment after the keys: the word is there short
    /// of its last letters or its boundary (_`typed_in_field`), and refused as a changed field, the correction was
    /// lost (`ашкуащч` stayed for `firefox` in Antigravity, field typing of 19.10.2026). It is tried again on
    /// the engine's timer (`retry_field_wait`) for as long as `detection.field_catch_up` allows, and made only once the
    /// field shows the very word typed (_`field_refusal`); one that never does is given up as before.
    fn waits_for_field(&mut self, plan: &PlanRef, learning_prompt: Option<&LearningPrompt>, field: &FieldContext, waiting: Option<&FieldWait>) -> bool {
        let mut typed = plan.original.clone();
        typed.extend(plan.trailing.iter().map(|stroke| stroke.character.as_str()));
        let closing = plan.boundary.as_ref().filter(|boundary| !boundary.deferred).map_or("", |boundary| boundary.character.as_str());
        // Behind is missing, not shifted: the last letters, or the boundary after the whole word, are nowhere in the
        // field yet; standing after the caret, they are a caret seen off (caret_lag), which waiting does not mend.
        if typed_short_of(&field.before, &field.after, &typed).is_none()
            && (closing.is_empty() || !ends_with_typed(&field.before, &typed))
        {
            return false;
        }
        let now = self.monotonic();
        let same_early = |waited: &FieldWait| {
            matches!(waited.plan.mode, "early")
                && matches!(plan.mode, "early")
                && waited.plan.strokes.first().zip(plan.strokes.first()).is_some_and(|(a, b)| Arc::ptr_eq(a, b))
        };
        let matched = waiting.filter(|waited| Arc::ptr_eq(&waited.plan, plan) || same_early(waited));
        let deadline = if let Some(waited) = matched {
            waited.deadline
        } else {
            let catch_up = self.field_catch_up_seconds();
            if catch_up <= 0.0 {
                return false;
            }
            technical_event!(
                self.shared, "correction_awaiting_field", "mode": plan.mode, "application": plan.application,
                "catch_up_ms": ms(catch_up),
            );
            // An Enter that waited for the field to show its word is not kept that long once more.
            self.action_waited_until.unwrap_or(now + catch_up)
        };
        if now >= deadline {
            technical_event!(self.shared, "field_wait_expired", "mode": plan.mode, "application": plan.application);
            return false;
        }
        // A wait that goes on keeps the count it began with: the keys typed since are counted from its first moment.
        let (presses, rolled) = match matched.filter(|waited| Arc::ptr_eq(&waited.plan, plan)) {
            Some(waited) => (waited.presses, waited.rolled),
            None => (self.presses_handled, self.rolled_after(plan)),
        };
        self.field_wait = Some(FieldWait { plan: plan.clone(), learning_prompt: learning_prompt.cloned(), deadline, presses, rolled });
        true
    }

    /// How many keys of the word in progress `plan` does not type: the letters begun after its boundary, which its
    /// correction takes with it and types again (`collect_late_input`).
    fn rolled_after(&self, plan: &CorrectionPlan) -> usize {
        let planned: Vec<*const KeyEvent> = plan.strokes.iter().chain(plan.trailing.iter()).map(Arc::as_ptr).collect();
        self.strokes.iter().filter(|stroke| !is_planned(&planned, stroke)).count()
    }

    /// Whether every key answered since the correction began to wait is a letter of the word typed on after it.
    ///
    /// The correction deletes the word, its boundary and those letters, and types them again: it counts the keys after
    /// the boundary by the word in progress and the queue (`collect_late_input`). A key that is in neither stands in the
    /// window all the same: a bracket or a second space before the next word, a word that was finished and kept, a
    /// Backspace. The correction then deleted that many characters too few and typed its own over the wrong ones: with
    /// the field of an Electron editor read a moment late, `gthtl (j` became `gперед о` for `перед (о` (the walk of
    /// `tests/integrity.rs`, 11.11.2026). A correction that is about to run drops at any such key (`additional_boundary`,
    /// Backspace); one that waits for its field is held to the same.
    fn typed_on_since(&self, waiting: &FieldWait) -> bool {
        let typed = self.presses_handled - waiting.presses;
        self.rolled_after(&waiting.plan).checked_sub(waiting.rolled).and_then(|rolled| u64::try_from(rolled).ok()) == Some(typed)
    }

    /// A correction waiting for its field (`waits_for_field`) is tried again once no key is held down; a correction
    /// planned since then supersedes it, and it is given up as an unseen field always was.
    pub fn retry_field_wait(&mut self) -> EngineResult<()> {
        let Some(waiting) = self.field_wait.clone() else {
            return Ok(());
        };
        let early_wait = matches!(waiting.plan.mode, "early");
        let letters_allowed = (early_wait || self.correction_waiting().is_some()) && self.backend.allows_pressed_letters_during_early_switch();
        let keys_down = !self.modifier_keycodes.is_empty() || (!self.pressed.is_empty() && !letters_allowed);
        if keys_down && !self.enter_waits_for_no_key() {
            return Ok(());
        }
        let given_up = if self.pending.is_some() {
            Some("correction_pending")
        } else if !self.typed_on_since(&waiting) {
            // The word stays as typed, and Pause no longer reaches it: other text stands after it.
            self.last_committed_stale = true;
            Some("other_keys_typed")
        } else {
            None
        };
        if let Some(reason) = given_up {
            self.field_wait = None;
            technical_event!(self.shared, "field_wait_dropped", "mode": waiting.plan.mode, "reason": reason);
            // An Enter kept back meanwhile was left to this wait (maybe_execute_pending). With the wait over it is
            // answered now, with the correction that is its own if it has one, and not when its two seconds run out.
            if let Some(action) = self.deferred_action.clone() {
                self.maybe_execute_pending(&action)?;
            }
            return Ok(());
        }
        let plan = if early_wait {
            let Some(refreshed) = self.refresh_early_plan(&waiting.plan)? else {
                self.field_wait = None;
                technical_event!(
                    self.shared, "early_switch_dropped",
                    "reason": "word_changed_during_field_wait",
                    "current_word_length": self.strokes.len(),
                );
                // An Enter that ended the word while the switch waited was left to this wait: it goes on now.
                if let Some(action) = self.deferred_action.clone() {
                    self.maybe_execute_pending(&action)?;
                }
                return Ok(());
            };
            refreshed
        } else {
            waiting.plan
        };
        let action_waits = self.deferred_action.is_some();
        if self.action_behind {
            self.pending = Some(plan);
            self.correct_ahead_of_action();
            return Ok(());
        }
        let takes_action = plan.takes_action;
        let made = self.execute_correction(plan, waiting.learning_prompt);
        if action_waits && self.field_wait.is_none() {
            // The Enter that waited with this correction (maybe_execute_pending) follows it now. One whose correction
            // was refused with nothing typed has gone on already (action_goes_on); one still here is answered as an Enter
            // is whose correction did not wait.
            if self.deferred_action.is_some() {
                self.answer_deferred_action(made, takes_action, "corrected");
            }
            self.clear_word(None, "action_completed");
            self.contexts.clear();
            self.context_policy.stream.clear();
        }
        Ok(())
    }

    /// Keys typed after the word but before its correction lands.
    ///
    /// Their characters already follow the word on screen, so the backend
    /// deletes them with the word and types them again in the new layout;
    /// they come back through the hook as fresh input. Called while the hook
    /// holds input, so the queue cannot grow in the meantime. Anything that is
    /// not plain text (Enter, a caret move, a shortcut) makes the outcome
    /// unpredictable; then nothing is touched and the keys stay queued.
    fn collect_late_input(&mut self, plan: &CorrectionPlan) -> Option<Strokes> {
        let planned: Vec<*const KeyEvent> = plan.strokes.iter().chain(plan.trailing.iter()).map(Arc::as_ptr).collect();
        let rollover: Strokes = self.strokes.iter().filter(|stroke| !is_planned(&planned, stroke)).cloned().collect();
        let queued = self.shared.take_queued();
        let mut late = rollover.clone();
        let mut kept: Vec<QueueItem> = Vec::new();
        let mut refusal: &'static str = rollover.iter().find(|stroke| !Self::follows_word(plan, stroke)).map_or("", |stroke| Self::late_key_kind(stroke));
        for item in &queued {
            match item {
                QueueItem::Key(key) => {
                    if key.synthetic {
                        kept.push(item.clone());
                    } else if is_modifier_key(&key.key_name) {
                        // A Shift alone begins a capital; with another modifier it is a chord, the system's own for the layout often.
                        let shift = SHIFT_KEYS.contains(&key.key_name.as_str());
                        if (refusal.is_empty() || (refusal == SHIFT_REFUSAL && !shift)) && !self.queued_conversion_tap(&queued, key) {
                            refusal = if shift { SHIFT_REFUSAL } else { "modifier" };
                        }
                        kept.push(item.clone());
                    } else if !key.pressed || self.matches_hotkey("convert_last", key) {
                        // A key-up types nothing, and neither does a second press of the
                        // conversion hotkey: it is answered once this correction lands.
                        kept.push(item.clone());
                    } else if key.deferred {
                        // An Enter or Tab the hook keeps back has not reached the window, and the hook holds every key
                        // pressed after it: nothing stands after the word because of it, and it is answered once this
                        // correction lands. Taken for a key typed after the word, it stopped the correction: `ytn`, a
                        // space and Enter typed faster than the engine took them sent `ytn` (a review, 12.11.2026).
                        kept.push(item.clone());
                    } else if self.typed_elsewhere(key) {
                        // The hook saw it on its way to another window: it does not stand after the word.
                        refusal = "another_window";
                    } else if Self::follows_word(plan, key) && (key.character == " " || Self::safe_text_stroke(key)) {
                        late.push(key.clone());
                    } else if refusal.is_empty() {
                        refusal = Self::late_key_kind(key);
                    }
                }
                QueueItem::LayoutSelection(_) | QueueItem::Stop => {
                    if refusal.is_empty() {
                        refusal = if matches!(item, QueueItem::Stop) { "stop" } else { "menu_layout" };
                    }
                    kept.push(item.clone());
                }
            }
        }
        refusal.clone_into(&mut self.late_refusal);
        let usable = refusal.is_empty();
        if !usable || late.is_empty() {
            self.shared.put_back(queued);
            return if usable { Some(Vec::new()) } else { None };
        }
        let behind = self.take_action_behind();
        if !behind.is_empty() {
            // The hook holds every key pressed after that Enter: what is queued are key-ups, and they follow it.
            self.shared.put_behind(late.len(), behind.into_iter().chain(kept.drain(..)).collect());
        }
        let action = kept.iter().enumerate().find_map(|(place, item)| match item {
            QueueItem::Key(key) if key.deferred => Some((place, key.clone())),
            QueueItem::Key(_) | QueueItem::LayoutSelection(_) | QueueItem::Stop => None,
        });
        if let Some((place, action)) = action {
            // The letters typed after the word are deleted with it and typed again, and come back through the hook as
            // keys just typed: at the end of the queue, behind the Enter that already waits there, though they stand
            // before it in the window. The engine would take them for the start of the line after the Enter.
            if plan.mode == EARLY_PLAN_MODE {
                // A switch planned on the first letters of a word whose other letters and Enter are all typed: the
                // Enter decides the whole word a moment later, and the switch is given up as before.
                Self::late_key_kind(&action).clone_into(&mut self.late_refusal);
                self.shared.put_back(queued);
                return None;
            }
            // That Enter, and what was queued after it, is queued again behind the last of the letters. Such a correction
            // used to be given up: `ytn ghbdtn` and Enter typed faster than the engine took the keys sent the words as
            // typed, unless the Enter then found the whole phrase to correct.
            self.shared.put_behind(late.len(), kept.split_off(place));
        }
        self.shared.put_back(kept);
        if !rollover.is_empty() {
            self.strokes.retain(|stroke| is_planned(&planned, stroke));
            // Letters begun after the boundary go with the correction and come back, typed again
            // in the new layout, as the start of a word: with none of the word left, nothing ties
            // it to the old layout. Kept, that layout read the first key coming back as a layout
            // change in the middle of a word and cleared the observed text with it: `тфеы и` with
            // the `и` down before the space came up became `nats b`, and the `b` lost the
            // `и redis` it gets when typed after the space.
            if self.strokes.is_empty() {
                self.source_group = -1;
            }
        }
        Some(late)
    }

    /// Holds the keyboard and types the plan with the keys typed after its word (`collect_late_input`), which it gives with
    /// the outcome: None, with nothing typed, where one of them lets no correction be made. `begun` are the letters of the
    /// next word among them that the engine has taken already.
    ///
    /// X11 cannot keep every key back, and one may reach the window between that look and the first Backspace: `hello слово`
    /// became `hellсловов`. The backend types nothing then (`BackendError::Overtaken`). The keys looked at go back where they
    /// were, and the plan is typed again with that key among them, the keyboard held all along.
    ///
    /// The layout may be switched by then, and goes back at the release where the plan is given up.
    fn type_with_late(&mut self, plan: &CorrectionPlan, begun: &[Stroke]) -> (Option<Strokes>, Result<i32, BackendError>) {
        let source_group = self.source_group;
        for attempt in 1..=CORRECTION_ATTEMPTS {
            if let Err(error) = self.backend.try_hold_input() {
                return (Some(Vec::new()), Err(error));
            }
            let Some(late) = self.collect_late_input(plan) else {
                return (None, Ok(0));
            };
            let typed = self.inject_inner(plan, &late);
            let Err(BackendError::Overtaken(_)) = typed else {
                return (Some(late), typed);
            };
            technical_event!(self.shared, "correction_overtaken", "correction_id": self.correction_sequence, "attempt": attempt, "late_keys": late.len());
            // The person's layout comes back by the engine's switch: taken for their own pick, it kept the next word from
            // correction. A pick they made before stays (`note_engine_switch` drops one).
            self.engine_switch_at = Some(self.monotonic());
            self.engine_switch_group = Some(self.shared.current_group());
            // An Enter kept back behind these letters stands behind them again.
            self.shared.release_behind();
            self.shared.put_back(late.into_iter().skip(begun.len()).map(QueueItem::Key).collect());
            self.strokes.extend(begun.iter().cloned());
            self.source_group = source_group;
        }
        "overtaken".clone_into(&mut self.late_refusal);
        (None, Ok(0))
    }

    pub fn maybe_execute_pending(&mut self, event: &KeyEvent) -> EngineResult<()> {
        if self.selection_pending.is_some() {
            self.advance_selection_command();
            return Ok(());
        }
        if self.action_field_until.is_some() {
            // The word is decided once the field shows it (`waits_for_shown_word`), whatever was planned at its first letters.
            return Ok(());
        }
        let goes = self.enter_waits_for_no_key()
            || self
                .deferred_action
                .as_ref()
                .is_some_and(|action| self.pressed.is_empty() && self.modifier_keycodes.is_empty() || self.goes_under_its_modifiers(action.state));
        if goes {
            if self.pending.is_none() && self.field_wait.is_some() {
                // The Enter waits with its correction for the field (below): a key coming up meanwhile changes nothing.
                return Ok(());
            }
            if self.action_behind {
                self.correct_ahead_of_action();
                return Ok(());
            }
            let mut plan = self.pending.take();
            self.learning_prompt_after = None;
            if let Some(early) = plan.clone().filter(|plan| matches!(plan.mode, "early" | "early_undo" | "late_stroke")) {
                // A switch planned on the first letters of the word waits for the keys to come up, and a word typed
                // without a gap up to its Enter brings it here as it was planned. It is looked at again, as it is
                // before any other key comes up (below): made as planned, it deleted the last letters of the word and
                // typed the first ones over them (a review of the Windows hook, 11.11.2026).
                plan = self.refresh_early_plan(&early)?;
                if plan.is_none() {
                    technical_event!(
                        self.shared, "early_switch_dropped",
                        "reason": "word_changed_before_action",
                        "current_word_length": self.strokes.len(),
                    );
                }
            }
            let corrected = plan.is_some();
            let takes_action = plan.as_ref().is_some_and(|plan| plan.takes_action);
            let succeeded = match plan {
                None => true,
                Some(plan) => self.execute_correction(plan, None),
            };
            if !succeeded && self.field_wait.is_some() {
                // The field has not shown the word yet, and the correction waits for it (waits_for_field). The Enter
                // waits with it: the hook keeps every key back meanwhile, so nothing changes in the field, and
                // retry_field_wait passes the Enter on after the correction. Given up here, the Enter was dropped and
                // the wait with it at once: `ytn` and Enter in an editor that shows its text a moment late left the
                // word as typed and the message unsent, and the second Enter sent `ytn` (found by the walk of
                // `tests/integrity.rs` and by a review of the Windows hook, 11.11.2026).
                return Ok(());
            }
            if self.deferred_action.is_some() {
                self.answer_deferred_action(succeeded, takes_action, if corrected { "corrected" } else { "no_correction" });
            }
            self.clear_word(None, "action_completed");
            self.contexts.clear();
            self.context_policy.stream.clear();
            return Ok(());
        }
        if self.pending.is_none() {
            return Ok(());
        }
        if i64::from(event.keycode) == self.pending_trigger_keycode && !event.pressed {
            self.pending_trigger_keycode = -1;
        }
        // The letters typed on go with the correction of a finished word too (`collect_late_input`): waiting for every key to come up, it
        // waited to the end of what a quick typist types without a gap, and the words stood in the other layout until then.
        let rollover = (self.pending.as_ref().is_some_and(|plan| matches!(plan.mode, "early" | "late_stroke")) || self.correction_waiting().is_some())
            && self.backend.allows_pressed_letters_during_early_switch();
        let under_shift = self.goes_under_shift(event);
        let modifiers = !self.modifier_keycodes.is_empty() && !under_shift;
        let keys = !rollover && self.pressed.iter().any(|keycode| !(under_shift && self.modifier_keycodes.contains(keycode)));
        if self.pending_trigger_keycode != -1 || modifiers || keys {
            return Ok(());
        }
        let mut plan = self.pending.take().expect("checked above");
        self.manual_release_deadline = 0.0;
        let learning_prompt = self.learning_prompt_after.take();
        if matches!(plan.mode, "early" | "early_undo" | "late_stroke") {
            let Some(refreshed) = self.refresh_early_plan(&plan)? else {
                technical_event!(
                    self.shared, "early_switch_dropped",
                    "reason": "word_changed_before_release",
                    "current_word_length": self.strokes.len(),
                );
                return Ok(());
            };
            plan = refreshed;
        }
        if plan.mode == "mention_hidden" && plan.boundary.is_none() && plan.trailing.is_empty() {
            // Letters typed before the first one came up stand after the "@" too.
            let typed = self.strokes.clone();
            if typed.len() >= plan.strokes.len() && typed[..plan.strokes.len() - 1] == plan.strokes[1..] {
                plan = self.mention_write_back(&plan.strokes[0], &typed, &[], None, &plan.application);
            }
        }
        self.execute_correction(plan, learning_prompt);
        Ok(())
    }

    /// Whether the switch planned on the first letters of a word in capitals goes on under the Shift they are typed with (`event`, one of
    /// them coming up): the user holds it to the end of the word, and `SELECT` stood in the other layout up to the space after it. Every
    /// key of the plan was typed with that Shift, so that the backend types them again under it and leaves the key itself alone.
    fn goes_under_shift(&self, event: &KeyEvent) -> bool {
        event.state & CHORD_MODIFIERS_MASK == SHIFT_MASK
            && self.modifier_keycodes.len() == 1
            && !is_modifier_key(&event.key_name)
            && self.pending.as_ref().is_some_and(|plan| plan.mode == EARLY_PLAN_MODE && plan.strokes.len() > 1 && plan.strokes.iter().all(|stroke| stroke.shift()))
    }

    /// Whether the Enter kept back, pressed with the modifiers of `state`, goes on now though keys are still down: its own
    /// key is up, no correction is left to type before it, and every key still down is a modifier it was pressed with. The
    /// backend delivers it under them as pressed (Shift+Enter breaks a line in a chat). Waiting for those modifiers to
    /// come up too, it kept the keyboard while Shift stayed down for the capital that begins the next line: the hook
    /// holds every key typed meanwhile, and the user saw the keyboard hang for up to two seconds. An Enter waiting for the
    /// field has its correction (`pending`) or is held below.
    fn goes_under_its_modifiers(&self, state: u32) -> bool {
        let pressed_at = self.action_deadline - ACTION_TIMEOUT_SECONDS;
        state & CHORD_MODIFIERS_MASK != 0
            && self.pending.is_none()
            && self.pressed.iter().all(|keycode| {
                self.modifier_keycodes.contains(keycode)
                    && self.pressed_since.iter().any(|(down, since)| down == keycode && *since <= pressed_at)
            })
    }

    /// `execute_correction`; what a replay asks to see is noted here, on success, as the plan was asked to run.
    pub fn execute_correction(&mut self, plan: PlanRef, learning_prompt: Option<LearningPrompt>) -> bool {
        let requested = plan.clone();
        let ok = self.execute_correction_inner(plan, learning_prompt);
        if ok && let Some(executed) = self.executed.as_mut() {
            executed.push(ExecutedPlan {
                mode: requested.mode,
                original: requested.original.clone(),
                replacement: requested.replacement.clone(),
                automatic: requested.automatic,
            });
        }
        ok
    }

    fn execute_correction_inner(&mut self, plan: PlanRef, learning_prompt: Option<LearningPrompt>) -> bool {
        let plan = self.comma_of_a_word_begun(plan);
        let requested = plan.clone();
        let mut plan = plan;
        let waiting = self.field_wait.take();
        if !plan.head.is_empty() {
            // The word decided; the mention head is rewritten with it, and the
            // rule the user may confirm still names the word alone.
            let head = plan.head.clone();
            plan = plan.replaced_with(|plan| {
                plan.original = format!("{}{}", text_for_group(&head, plan.source_group), plan.original);
                plan.replacement = format!("{}{}", text_for_group(&head, plan.target_group), plan.replacement);
                let mut strokes = head.clone();
                strokes.append(&mut plan.strokes);
                plan.strokes = strokes;
                plan.head = Vec::new();
            });
            self.symbol_strokes = Vec::new();
            self.mention_shown = None;
            let taken = if head.len() == 1 { "mention_head_applied" } else { "boundary_sign_converted" };
            technical_event!(
                self.shared, taken,
                "mode": plan.mode,
                "application": plan.application,
                "application_excluded": self.application_excluded(&plan.application),
                "source_group": plan.source_group,
                "target_group": plan.target_group,
            );
        }
        if self.track_focus().changed {
            technical_event!(self.shared, "correction_aborted", "mode": plan.mode, "reason": "focus_changed");
            return false;
        }
        let erased = plan.strokes.iter().chain(&plan.replaced_strokes).chain(&plan.replaced).chain(&plan.head).chain(&plan.trailing).chain(&plan.boundary);
        if erased.into_iter().any(|stroke| self.typed_elsewhere(stroke)) {
            // A key of this word went to another window than the one in front (KeySwitch's own window came to the
            // front, which is no change of the window the user works in): its character is not there to erase.
            // Nothing is typed, so an Enter kept back for this correction goes on: the backend passes it only to the
            // window it was pressed for.
            self.action_goes_on("key_of_another_window");
            self.clear_word(None, "typed_in_another_window");
            technical_event!(self.shared, "correction_aborted", "mode": plan.mode, "reason": "key_of_another_window");
            return false;
        }
        if self.shared.input_overflow.load(Ordering::Relaxed) {
            self.clear_word(None, "input_overflow");
            technical_event!(self.shared, "correction_aborted", "mode": plan.mode, "reason": "input_overflow");
            return false;
        }
        if self.take_hook_gap() {
            technical_event!(self.shared, "correction_aborted", "mode": plan.mode, "reason": "hook_gap");
            return false;
        }
        let typed_again = || plan.strokes.iter().chain(plan.trailing.iter());
        if typed_again().any(|stroke| !Self::safe_text_stroke(stroke)) || typed_again().chain(plan.boundary.iter()).any(|stroke| !self.backend.types_again(stroke)) {
            self.action_goes_on("unrepresentable_text");
            self.clear_word(None, "unrepresentable_text");
            technical_event!(
                self.shared, "correction_aborted", "mode": plan.mode, "reason": "unrepresentable_text",
                "character_lengths": plan.strokes.iter().map(|stroke| stroke.characters.iter().map(|char| pystr::len(char)).collect::<Vec<_>>()).collect::<Vec<_>>(),
            );
            return false;
        }
        if !plan.context_field.is_empty() {
            let field = self.context_policy.reader.as_ref().and_then(|reader| reader.read(&plan.application, self.focus_or_zero()));
            let mut suffix = plan.original.clone();
            suffix.extend(plan.trailing.iter().map(|stroke| stroke.character.as_str()));
            suffix.push_str(plan.boundary.as_ref().map_or("", |boundary| boundary.character.as_str()));
            // Read after the field: whatever the field can show was typed by then.
            let typed: Strokes = plan.strokes.iter().chain(plan.trailing.iter()).cloned().collect();
            let ahead = self.typed_ahead(&typed);
            let refusal = Self::field_refusal(&plan, field.as_ref(), &suffix, &ahead);
            let early = plan.mode == "early";
            if refusal == "other_text" && early && field.as_ref().is_some_and(|field| Self::typed_in_field(field, &plan.original, &ahead).is_some()) {
                // Wait briefly for slow browsers/Electron editors to expose the just-typed prefix instead of dropping
                // the early switch and forcing the user to wait for a pause or word boundary.
                if field.as_ref().is_some_and(|field| self.waits_for_field(&requested, learning_prompt.as_ref(), field, waiting.as_ref())) {
                    return false;
                }
                technical_event!(self.shared, "early_switch_dropped", "reason": "field_behind", "current_word_length": self.strokes.len());
                return false;
            }
            if refusal == "other_text"
                && !early
                && field.as_ref().is_some_and(|field| self.waits_for_field(&requested, learning_prompt.as_ref(), field, waiting.as_ref()))
            {
                return false;
            }
            // An early switch that took the field kept at an earlier letter of its word (`early_field`) finds the field
            // changed since then, not since the letter it was planned at: a selection, another field of the window, a page
            // that built the field anew. A read at this letter would have given the switch up and kept the word, and so
            // does this: its next letter reads the field again, and its boundary decides it. Dropped with the word as
            // below, a word whose field a page rebuilt mid-word stayed unconverted.
            let kept_earlier = self.early_field.as_ref().is_some_and(|kept| {
                requested.strokes.first().is_some_and(|first| Arc::ptr_eq(&kept.first, first)) && kept.letters < pystr::len(&requested.original)
            });
            if !refusal.is_empty() && early && kept_earlier {
                self.early_field = None;
                technical_event!(self.shared, "early_switch_dropped", "reason": "context_field_changed", "current_word_length": self.strokes.len());
                return false;
            }
            if !refusal.is_empty() {
                let typed_after_boundary = !self.strokes.is_empty();
                self.action_goes_on("field_refused");
                self.clear_word(None, "context_field_changed");
                // The letters already typed for the next word stand somewhere
                // the engine can no longer vouch for. The rest of that token is
                // left alone rather than judged on its own: "все" must not turn
                // into "в" + "се" with only the tail converted.
                self.untracked_token = self.untracked_token || typed_after_boundary;
                technical_event!(
                    self.shared, "correction_aborted", "mode": plan.mode, "reason": "context_field_changed",
                    "letters_untracked": typed_after_boundary, "field_check": refusal, "typed_ahead": pystr::len(&ahead),
                );
                return false;
            }
        }
        let application_excluded = self.application_excluded(&plan.application);
        let logged_original = if application_excluded { "<redacted>".to_owned() } else { plan.original.clone() };
        // The text of an abbreviation is the user's own, and may hold what was on the clipboard: never in the log.
        let logged_replacement = if application_excluded || plan.mode == SNIPPET_PLAN_MODE { "<redacted>".to_owned() } else { plan.replacement.clone() };
        let previous_group = self.shared.current_group();
        let started = self.monotonic();
        let typed_before = self.shared.typed_events.load(Ordering::Relaxed);
        let presses_before = self.shared.typed_presses.load(Ordering::Relaxed);
        self.correction_sequence += 1;
        let correction_id = self.correction_sequence;
        // From here on the hook keeps the user's keys back; whatever was typed
        // before this moment is collected and typed again after the word.
        let mut held: i64 = 0;
        let mut failure: Option<BackendError> = None;
        let mut unsafe_input = false;
        let planned: Vec<*const KeyEvent> = plan.strokes.iter().chain(plan.trailing.iter()).map(Arc::as_ptr).collect();
        // Letters of the next word the engine has taken already, and so the observed text too.
        let begun: Strokes = self.strokes.iter().filter(|stroke| !is_planned(&planned, stroke)).cloned().collect();
        let rolled: String = begun.iter().map(|stroke| stroke.character.as_str()).collect();
        let action_behind = self.action_behind;
        let (late, typed) = self.type_with_late(&plan, &begun);
        match typed {
            Ok(count) => held = i64::from(count),
            Err(error) => failure = Some(error),
        }
        // The Shift of the capital that begins the next word, pressed before the correction was typed, says nothing of the word
        // before it: the plan waits for that Shift to come up, as it waits for a Shift the engine has taken already, and takes
        // the capital along. Given up, `МЫ Сщву` typed with the keys overlapping stayed, though the model had read `VS`. An
        // early switch has its next letter and its boundary to be decided at, and an Enter kept back waits for no other key.
        let waits_for_shift = late.is_none() && self.late_refusal == SHIFT_REFUSAL && !matches!(plan.mode, "early" | "late_stroke") && self.deferred_action.is_none();
        if waits_for_shift {
            technical_event!(self.shared, "correction_waits", "correction_id": correction_id, "mode": plan.mode, "reason": "shift_pressed");
        } else if late.is_none() {
            if plan.mode == "early" {
                // The keys stay queued with the word, and its boundary decides it: each of the 14 early
                // switches field logs showed given up this way (01-26.10.2026) was followed by the
                // correction at its space within 0.2 s. Logged as a correction lost, they read as 14 losses.
                technical_event!(
                    self.shared, "early_switch_dropped", "reason": "unsafe_input_after_word", "unsafe_key": self.late_refusal,
                    "current_word_length": self.strokes.len(),
                );
            } else {
                technical_event!(
                    self.shared, "correction_aborted", "correction_id": correction_id,
                    "mode": plan.mode, "reason": "unsafe_input_after_word", "unsafe_key": self.late_refusal,
                );
            }
            self.last_committed_stale = true;
            unsafe_input = true;
        }
        match self.backend.release_input() {
            Ok(count) => held += i64::from(count),
            Err(error) => failure = Some(error),
        }
        if let Some(error) = failure {
            technical_event!(
                self.shared, "correction_failed",
                "correction_id": correction_id,
                "mode": plan.mode,
                "original": logged_original,
                "replacement": logged_replacement,
                "source_group": plan.source_group,
                "target_group": plan.target_group,
                "application": plan.application,
                "application_excluded": application_excluded,
                "automatic": plan.automatic,
                "keys_during_injection": self.shared.typed_events.load(Ordering::Relaxed) - typed_before,
                "keypresses_during_injection": self.shared.typed_presses.load(Ordering::Relaxed) - presses_before,
                "late_keys": late.as_ref().map_or(0, Vec::len),
                "text_verified": false,
                "error": error.to_string(),
            );
            // The Enter kept back for this correction goes no further (`clear_word`), put behind the letters after the word or not: what
            // stands before it may be typed by half.
            if action_behind {
                self.deferred_action = self.deferred_action.take().or_else(|| self.shared.take_action_behind());
            }
            // The keys that waited for letters typed again wait no more: what the correction did type has come back or
            // is owed (`owed_late_letter`).
            self.release_behind_late("correction_failed");
            self.note_unconfirmed_switch(&error);
            self.early_switch_origin = None;
            self.early_switch_at = None;
            self.snippet_reset(false);
            self.clear_word(None, "injection_failed");
            // A refusal changed nothing on screen, and says why (a text of several lines for a terminal).
            let action = if matches!(error, BackendError::Refused(_)) { "Сокращение не раскрыто" } else { "Ошибка замены · проверьте текст в приложении" };
            self.shared.update(Update { last_error: Some(error.to_string()), last_action: Some(action.to_owned()), ..Update::default() });
            return false;
        }
        if waits_for_shift {
            self.pending = Some(requested);
            self.learning_prompt_after = learning_prompt;
            return false;
        }
        if unsafe_input {
            // Nothing was typed: an Enter kept back for this correction is the user's to have.
            self.action_goes_on("unsafe_input_after_word");
            if requested.mode == "mention_hidden" && requested.boundary.is_some() && self.mention_shown.is_some() {
                // The quote is written back once the keys after it are taken: a sign typed next joins this correction
                // (`sign_follows_quote`). Made anew at that sign, it forgot the space between, and `" "` typed at once
                // was left as `@""`.
                self.pending = Some(requested);
            }
            return false;
        }
        let late = late.unwrap_or_default();
        self.unread_from = None;
        // The signs among the late keys are noted once more as they come back.
        self.sign_run.retain(|sign| !late.iter().any(|key| Arc::ptr_eq(key, sign)));
        self.late_letters_typed = late.len();
        self.snippet_after_injection(&plan);
        if self.shared.waits_behind() {
            // The letters are typed: the time they have to come back starts now, not while the layout was switched.
            self.behind_late_until = Some(self.monotonic() + LATE_KEYS_RETURN_SECONDS);
        }
        let typed_events = self.shared.typed_events.load(Ordering::Relaxed);
        let typed_presses = self.shared.typed_presses.load(Ordering::Relaxed);
        // A word converted before a kept neighbour leaves the layout where the neighbour was typed.
        let layout_after = if plan.kept_tail != 0 || plan.layout_returns { plan.source_group } else { plan.target_group };
        // A correction that leaves the layout as it was says nothing of who chose it.
        let left = if plan.source_group == layout_after {
            self.left_by_program
        } else {
            (self.layout_name(plan.source_group) == "ru" && self.layout_name(layout_after) == "us").then(|| self.focus_or_zero())
        };
        self.note_engine_switch(layout_after);
        self.left_by_program = left;
        let replayed_only_releases = held > 0 && typed_events - typed_before == held && typed_presses == presses_before;
        // The keys held back while the word was replaced are typed again after it, in order, and reach
        // the engine after this line like any typed key: the text before them is still the context.
        // Cleared, it took `нажимаю на` from the `b` after an early-switched `Pause`, and the letter
        // stayed `b`. What went past the hook meanwhile is no text: the key-up of a key held back and
        // let go once the keyboard was free (taken for a click, it took `для ipv6` from the `b` typed
        // during that correction), and a click, which clears the text itself when the engine takes it.
        let mut context_reset_reason = if late.is_empty() { "" } else { "late_input" };
        if self.context_policy.stream.withdraw(&rolled) && context_reset_reason == "late_input" {
            // The late keys come back typed again and are observed then: the text before them
            // stays the context of the next word. Cleared, it left the word after `nats` with
            // nothing before it, and the model declined `b redis` as `и redis` (rollover typing).
            // So with a key pressed while the correction was typed: it follows the late ones. Cleared
            // for it, a word that waited for this one was let go, and `фе` stayed before `least`.
            context_reset_reason = "";
        }
        if context_reset_reason.is_empty() {
            // The shown "@" is the replacement itself, not a literal after it.
            let boundary: String = if plan.mode == "mention_shown" {
                String::new()
            } else {
                let mut text: String = plan.trailing.iter().map(|stroke| stroke.character.as_str()).collect();
                text.push_str(plan.boundary.as_ref().map_or("", |boundary| boundary.character.as_str()));
                text
            };
            self.context_policy.stream.replace_suffix(&plan.original, &plan.replacement, &boundary);
        } else {
            self.context_policy.stream.clear();
        }
        let erased_strokes = if plan.replaced_strokes.is_empty() { plan.strokes.len() } else { plan.replaced_strokes.len() };
        technical_event!(
            self.shared, "correction_applied",
            "correction_id": correction_id,
            "text_verified": false,
            "mode": plan.mode,
            "original": logged_original,
            "replacement": logged_replacement,
            "source_group": plan.source_group,
            "target_group": plan.target_group,
            "previous_group": previous_group,
            "layout_switched": plan.source_group != plan.target_group,
            "deleted_characters": erased_strokes + plan.trailing.len() + usize::from(plan.boundary.is_some()) + late.len(),
            "literal_characters": plan.trailing.len(),
            "replayed_strokes": plan.strokes.len(),
            "boundary_replayed": plan.boundary.is_some(),
            "injection_ms": ms(self.monotonic() - started),
            // Typed key by key with a pause after each (a remote-control window on Windows), or in one burst.
            "paced": self.backend.typed_key_by_key(),
            // Legacy field counts presses AND releases, not typed characters.
            "keys_during_injection": typed_events - typed_before,
            "keypresses_during_injection": typed_presses - presses_before,
            "queued_events": self.shared.qsize(),
            "late_keys": late.len(),
            "held_keys": held,
            "context_reset_reason": context_reset_reason,
            "replayed_only_releases": replayed_only_releases,
            "application": plan.application,
            "application_excluded": application_excluded,
            "automatic": plan.automatic,
            "confidence": logged(plan.confidence),
            "boundary": plan.boundary.as_ref().map(|boundary| boundary.key_name.as_str()),
        );
        self.note_signs_shown(&plan, &late);
        if plan.mode == SNIPPET_PLAN_MODE {
            self.snippet_applied(&plan);
            return true;
        }
        if plan.mode == SIGNS_BACK_PLAN_MODE {
            self.signs_typed_back(&plan);
            return true;
        }
        if plan.mode == "undo" && !plan.replaced_strokes.is_empty() {
            // A typo correction typed other keys than the user's: its undo typed those back (undo_of), and the word is
            // the user's own from now on (personal_words). Not before the undo lands: one given up (a modifier still
            // coming up, another window) leaves the correction on screen, and the word would stay uncorrected after.
            // The text typed after the word that the undo typed again (undo_across_words) is no part of it.
            let word = text_for_group(&plan.strokes[..plan.strokes.len() - plan.typed_after], plan.source_group);
            self.personal.add(&word);
            technical_event!(self.shared, "personal_word_added", "reason": "correction_undone", "letters": pystr::len(&word));
        }
        if plan.typed_after == 0 && matches!(plan.mode, "mention_shown" | "mention_hidden" | "early" | "late_stroke" | LATE_STROKE_COMMIT_MODE | "early_undo") {
            // These change letters already typed after the last correction's text, and no correction is remembered for
            // them: the keys typed since no longer say what stands there. Their number stays, and so does the count of
            // characters after a typo correction.
            self.typed_after_correction = None;
        }
        if plan.mode == "mention_shown" || plan.mode == "mention_hidden" {
            // Only the head changed; the word being typed goes on as it was.
            self.mention_shown = if plan.mode == "mention_shown" { self.symbol_strokes.first().cloned() } else { None };
            self.shared.update(Update { current_group: Some(plan.target_group), last_error: Some(String::new()), ..Update::default() });
            return true;
        }
        self.late_stroke_dirty_from = None;
        if plan.mode == LATE_STROKE_COMMIT_MODE {
            self.shared.update(Update {
                current_group: Some(plan.target_group),
                last_error: Some(String::new()),
                ..Update::default()
            });
            return true;
        }
        if plan.mode == "early" || plan.mode == "late_stroke" {
            // The prefix is finished later; only then does it become a
            // correction that can be undone or listed in the history.
            if plan.mode == "early" {
                if self.early_switch_origin == Some(plan.target_group) {
                    // Returned mid-word to the layout the user began in: the word is back in its origin layout
                    // and must not ping-pong back again before its boundary. A key pressed before the window took
                    // the return still comes in the layout it left: the time and that layout keep it a late stroke.
                    self.early_switch_origin = None;
                    self.early_switch_at = Some(self.monotonic());
                    self.early_switch_length = 0;
                    self.early_switch_returned = true;
                    self.early_return_left = Some(plan.source_group);
                    if self.last_correction.as_ref().is_some_and(|last| last.layout_returns) {
                        // The part after a hyphen, back in the layout the part before was typed in: text typed after that correction.
                        self.typed_after_correction = Some(self.strokes.iter().map(|stroke| literal(stroke, plan.target_group)).collect());
                    }
                } else {
                    self.early_switch_origin = Some(plan.source_group);
                    self.early_switch_at = Some(self.monotonic());
                    self.early_switch_length = requested.strokes.len();
                    self.comma_taken = Vec::new();
                    if requested.head.len() > 1 {
                        // The comma before the word went with it (`comma_before`).
                        self.pending_boundary_sign = None;
                        self.comma_taken.clone_from(&requested.head);
                    }
                }
                self.early_switch_confidence = plan.confidence;
            }
            self.source_group = plan.target_group;
            self.shared.update(Update {
                current_group: Some(plan.target_group),
                current_word: Some(text_for_group(&self.strokes, plan.target_group)),
                last_error: Some(String::new()),
                ..Update::default()
            });
            return true;
        }
        if plan.mode == "early_undo" {
            self.early_switch_origin = None;
            self.early_switch_at = None;
            self.early_switch_length = 0;
            self.early_switch_returned = false;
            self.source_group = plan.target_group;
            self.early_switch_undone = true;
            self.manual_layout_group = self.flag("detection.respect_manual_layout", true).then_some(plan.target_group);
            self.manual_layout_observed_at = Some(self.monotonic());
            "early_undo".clone_into(&mut self.manual_layout_source);
            self.manual_layout_word = true;
            self.shared.update(Update {
                current_group: Some(plan.target_group),
                current_word: Some(text_for_group(&self.strokes, plan.target_group)),
                last_action: Some(format!("{} → {} · раннее переключение отменено", plan.original, plan.replacement)),
                last_error: Some(String::new()),
                ..Update::default()
            });
            return true;
        }
        if self.is_of_the_comma(&plan) {
            self.pending_boundary_sign = None;
        }
        if plan.mode == KEPT_SIGNS_PLAN_MODE && plan.source_group != plan.target_group {
            // The layout is given back. A comma after the word waits for the next one as before, which comes in the Russian layout now.
            let comma = self.pending_boundary_sign.take().filter(|sign| matches!(sign.kind, BoundarySignKind::Comma) && sign.space.is_some());
            self.pending_boundary_sign = comma.map(|sign| PendingBoundarySign { returned: true, ..sign });
        }
        if plan.mode == KEPT_SIGNS_PLAN_MODE {
            // The words stand as they were, and what Pause and undo reach of them with them, but for the keys between. A hyphen typed
            // again as it was, for the layout alone (`end_part`), leaves the keys after the last correction as they are.
            if let Some(whole) = plan.signs_of.as_ref().filter(|_| !self.strokes.is_empty()) {
                // The comma went in under the first letters of the next word (`comma_before_a_word_begun`), which stand after that correction.
                self.last_correction = Some(whole.clone());
                return true;
            }
            if let Some(whole) = &plan.signs_of {
                // The person saw the word change before its layout went back.
                let shown_at = self.corrected_word.as_ref().map(|word| word.shown_at);
                self.signs_typed_again(whole, context_reset_reason.is_empty());
                self.corrected_word = self.corrected_word.take().map(|word| CorrectedWord { shown_at: shown_at.unwrap_or(word.shown_at), ..word });
                return true;
            }
            if plan.original != plan.replacement {
                self.typed_after_correction = None;
            }
            self.shared.update(Update { last_error: Some(String::new()), ..Update::default() });
            return true;
        }
        if let Some(whole) = &plan.signs_of {
            self.signs_typed_again(whole, context_reset_reason.is_empty());
            return true;
        }
        self.remember_correction(&plan);
        self.last_requested_plan = Some(requested.clone());
        if matches!(&self.convert_outcome, Some(ConvertOutcome::Plan(outcome)) if Arc::ptr_eq(outcome, &requested)) && self.convert_press_at != 0.0 {
            // A second press of the hotkey made while this conversion was being
            // typed waited behind it in the hook; slow typing into a slow program
            // must not turn a double press into two single ones, so the window
            // for the second press starts once the word is on screen.
            self.convert_press_at = self.monotonic();
        }
        if plan.mode == "symbols" {
            self.shared.update(Update {
                current_group: Some(plan.target_group),
                last_action: Some(format!("{} → {}", plan.original, plan.replacement)),
                last_error: Some(String::new()),
                ..Update::default()
            });
            for callback in self.shared.correction_callbacks() {
                callback(&plan);
            }
            return true;
        }
        self.last_committed = Some(Self::taken_back(&plan));
        // A sign plan typed no key in another layout: Pause has nothing of it to convert back. An undo that typed the text
        // after its word again (undo_across_words) put back a word that other text follows: neither Pause nor undo reach it.
        self.last_committed_stale = !context_reset_reason.is_empty() || plan.mode == "sign" || plan.typed_after != 0;
        let deadline = self.monotonic() + CONTEXT_TTL;
        let window = self.focus_or_zero();
        let open = (plan.revisit.is_some() && context_reset_reason.is_empty()).then(|| ProvisionalWord { plan: plan.clone(), between: Vec::new(), window, deadline, doubted: false });
        (self.provisional, self.paused_conversion) = if plan.boundary.is_some() { (open, None) } else { (None, open) };
        // An undo that typed the text after its word again leaves the word in progress as it was: the last keys it typed.
        if plan.boundary.is_none()
            && plan.trailing.is_empty()
            && !plan.sign_replayed
            && plan.typed_after == 0
            && context_reset_reason.is_empty()
            && any_alpha(&plan.replacement)
        {
            // Idle/manual correction did not end the word. Keep its physical
            // prefix so continued typing and Backspace still refer to the
            // whole token instead of a detached suffix.
            self.strokes.clone_from(&plan.strokes);
            self.source_group = plan.target_group;
            self.shared.update(Update { current_word: Some(plan.replacement.clone()), ..Update::default() });
            self.paused_from = (plan.automatic && self.paused_from != Some(plan.target_group)).then_some(plan.source_group);
            if !plan.automatic {
                self.manual_layout_group = Some(plan.target_group);
                self.manual_layout_observed_at = Some(self.monotonic());
                "current_word".clone_into(&mut self.manual_layout_source);
                self.manual_layout_word = true;
            }
        }
        if plan.kept_tail == 0 {
            // The kept neighbour was remembered at its own boundary and is still the last word.
            self.remember_context(&plan.application, plan.target_group, &plan.strokes);
        }
        let count = self.shared.correction_count() + i64::from(plan.automatic);
        self.shared.update(Update {
            current_group: Some(layout_after),
            correction_count: Some(count),
            last_action: Some(format!("{} → {}", plan.original, plan.replacement)),
            last_error: Some(String::new()),
            ..Update::default()
        });
        if plan.automatic {
            self.record_history(&plan.original, &plan.replacement, &plan.application, plan.confidence);
        }
        for callback in self.shared.correction_callbacks() {
            callback(&plan);
        }
        if let Some(prompt) = learning_prompt {
            self.shared.show_learning_prompt(prompt);
        }
        true
    }

    /// What Pause right after the correction `plan` converts: the same word back.
    pub(super) fn taken_back(plan: &CorrectionPlan) -> PlanRef {
        Arc::new(CorrectionPlan {
            automatic: false,
            trailing: plan.trailing.clone(),
            kept_tail: plan.stood_already(),
            ..CorrectionPlan::new(
                plan.strokes.clone(), plan.boundary.clone(), plan.target_group, plan.source_group, plan.replacement.clone(),
                if plan.typed.is_empty() { plan.original.clone() } else { plan.typed.clone() },
                plan.confidence, &plan.application,
            )
        })
    }

    /// The backend's injection for this plan.
    fn inject_inner(&mut self, plan: &CorrectionPlan, late: &[Stroke]) -> Result<i32, BackendError> {
        let late = owned(late);
        if plan.mode == SNIPPET_PLAN_MODE {
            // The abbreviation's keys are erased, not typed again: in their place goes its text.
            let boundary = plan.boundary.as_ref().map(|boundary| (**boundary).clone());
            return self.backend.inject_text_expansion(TextExpansion {
                erase: plan.strokes.len(),
                typed: &plan.original,
                text: &plan.replacement,
                boundary: boundary.as_ref(),
                late: &late,
                paste: plan.paste,
            });
        }
        let source = Some(plan.source_group.to::<i32>());
        if plan.mode == "sign" {
            // Every key of the token, the signs after it and its boundary go out as literals of the layout the
            // sign belongs to; nothing is converted. The backend types each sign where the current layout has it too
            // by that layout's own key (Windows), and the others in the sign's layout, restoring the current one after.
            let meant = (self.other_groups(plan.source_group)[0]).to::<i32>();
            let literal: Vec<KeyEvent> = plan
                .strokes
                .iter()
                .chain(plan.trailing.iter())
                .chain(plan.boundary.iter())
                .map(|stroke| KeyEvent { group: meant, character: stroke.character_for(meant).to_owned(), ..(**stroke).clone() })
                .collect();
            return self.backend.inject_correction(Injection {
                strokes: &[],
                target_group: plan.source_group.to::<i32>(),
                boundary: None,
                source_group: source,
                late: &late,
                trailing: &literal,
                kept_tail: 0,
                erased: None,
                mode: plan.mode,
            });
        }
        let mut strokes = owned(&plan.strokes);
        let mut trailing = owned(&plan.trailing);
        let mut boundary = plan.boundary.as_ref().map(|boundary| (**boundary).clone());
        let mut kept_tail = plan.kept_tail;
        if plan.layout_returns {
            kept_tail = trailing.len() + usize::from(boundary.is_some());
            strokes.extend(trailing.drain(..).chain(boundary.take()));
        }
        one_layout(&mut trailing, boundary.as_mut());
        let mut injection = Injection {
            strokes: &strokes,
            target_group: plan.target_group.to::<i32>(),
            boundary: boundary.as_ref(),
            source_group: source,
            late: &late,
            trailing: &trailing,
            // The undo of a typo correction with the text after it typed again has both (undo_across_words).
            kept_tail,
            erased: None,
            mode: plan.mode,
        };
        if !plan.replaced_strokes.is_empty() && plan.replaced_strokes.len() != plan.strokes.len() {
            // A typo correction (or its undo) types more or fewer keys than the word on screen has.
            if !self.backend.erases_any_length() {
                return Err(BackendError::Failed("Бэкенд не умеет стирать другое число символов; замена отменена".to_owned()));
            }
            injection.erased = Some(plan.replaced_strokes.len());
        }
        self.backend.inject_correction(injection)
    }
}

/// Puts the signs after a word and its boundary into one layout, where one types them all as they are: a system types the literals of a
/// correction in one layout and refuses any other. The full stop typed again after `github` is of the Russian layout and the
/// space after it of the English one, and the undo of the two was refused.
fn one_layout(trailing: &mut [KeyEvent], boundary: Option<&mut KeyEvent>) {
    let mut literals: Vec<&mut KeyEvent> = trailing.iter_mut().chain(boundary).collect();
    let mut groups = literals.iter().map(|literal| literal.group);
    let Some(first) = groups.next().filter(|&first| literals.iter().any(|literal| literal.group != first)) else { return };
    let alike = |group: i32| literals.iter().all(|literal| literal.character_for(group) == literal.character);
    if let Some(group) = std::iter::once(first).chain(groups).find(|&group| alike(group)) {
        for literal in &mut literals {
            literal.group = group;
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use ks_backend::constants::{ALT_MASK, CONTROL_MASK, SUPER_MASK};

    fn key(name: &str, character: &str, state: u32) -> KeyEvent {
        KeyEvent { pressed: true, key_name: name.to_owned(), character: character.to_owned(), state, ..KeyEvent::default() }
    }

    #[test]
    fn signs_of_two_layouts_go_into_one_that_types_them_all() {
        let sign = |group: i32, english: &str, russian: &str| {
            let characters = vec![english.to_owned(), russian.to_owned()];
            KeyEvent { group, character: characters[usize::try_from(group).expect("a layout")].clone(), characters, ..key("sign", "", 0) }
        };
        let groups = |trailing: &[KeyEvent], boundary: &KeyEvent| trailing.iter().chain([boundary]).map(|event| event.group).collect::<Vec<_>>();
        // The full stop of the Russian layout and the space typed after the switch; then the full stops of both, which no layout types.
        for (mut trailing, mut boundary, expected) in [
            (vec![sign(1, "/", ".")], sign(0, " ", " "), [1, 1]),
            (vec![sign(0, " ", " ")], sign(1, "/", "."), [1, 1]),
            (vec![sign(1, "/", ".")], sign(1, " ", " "), [1, 1]),
            (vec![sign(1, "/", ".")], sign(0, ".", "ю"), [1, 0]),
        ] {
            one_layout(&mut trailing, Some(&mut boundary));
            assert_eq!(groups(&trailing, &boundary), expected);
        }
    }

    #[test]
    fn a_late_key_is_named_by_its_kind() {
        for (event, kind) in [
            (key("Shift_L", "", 0), "modifier"),
            (key("a", "a", CONTROL_MASK), "shortcut"),
            (key("a", "a", ALT_MASK), "shortcut"),
            (key("a", "a", SUPER_MASK), "shortcut"),
            (key("BackSpace", "", 0), "backspace"),
            (key("Left", "", 0), "navigation"),
            (key("space", " ", 0), "space"),
            (key("a", "a", 0), "composed"),
            (key("F1", "", 0), "other_key"),
            (key("a", "\u{7}", 0), "other_key"),
            // An Enter kept back with Ctrl is named as a plain one: the backend delivers it once the correction lands.
            (KeyEvent { deferred: true, ..key("Return", "", CONTROL_MASK) }, "other_key"),
        ] {
            assert_eq!(EngineCore::late_key_kind(&event), kind, "{}", event.key_name);
        }
    }

    #[test]
    fn only_text_is_late_text() {
        assert!(EngineCore::late_text_key(&key("a", "a", 0)));
        for event in [
            KeyEvent { pressed: false, ..key("a", "a", 0) },
            key("F1", "", 0),
            key("a", "\u{7}", 0),
            key("space", " ", 0),
            key("Shift_L", "x", 0),
            key("Left", "x", 0),
            key("BackSpace", "x", 0),
            key("a", "a", CONTROL_MASK),
            key("a", "a", ALT_MASK),
            key("a", "a", SUPER_MASK),
        ] {
            assert!(!EngineCore::late_text_key(&event), "{}", event.key_name);
        }
    }

    #[test]
    fn a_field_that_shows_anything_but_the_word_refuses_the_correction() {
        let mut plan = CorrectionPlan::new(Vec::new(), None, 0, 1, "ghbdtn".to_owned(), "привет".to_owned(), 1.0, "app");
        "field".clone_into(&mut plan.context_field);
        let shown = |field_id: &str, application: &str, before: &str, sensitive: bool, selection: bool| {
            let mut field = FieldContext::new(application, field_id);
            field.before = before.to_owned();
            field.sensitive = sensitive;
            field.selection = selection;
            field
        };
        assert_eq!(EngineCore::field_refusal(&plan, None, "", ""), "unread");
        assert_eq!(EngineCore::field_refusal(&plan, Some(&shown("other", "app", "ghbdtn", false, false)), "", ""), "other_field");
        assert_eq!(EngineCore::field_refusal(&plan, Some(&shown("field", "other", "ghbdtn", false, false)), "", ""), "other_field");
        assert_eq!(EngineCore::field_refusal(&plan, Some(&shown("field", "app", "ghbdtn", true, false)), "", ""), "sensitive_or_selected");
        assert_eq!(EngineCore::field_refusal(&plan, Some(&shown("field", "app", "ghbdtn", false, true)), "", ""), "sensitive_or_selected");
        assert_eq!(EngineCore::field_refusal(&plan, Some(&shown("field", "app", "ghbdtn", false, false)), "", ""), "");
    }
}
