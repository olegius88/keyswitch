//! One key at a time: `handle_inner` and what it asks about a key.

use super::logging::technical_event;
use super::shared::SETTING_FROM_CORE;
use super::*;
use crate::constants::{CARET_MOVED_WORD_LETTERS, MULTI_CLICK_SECONDS, POINTER_KEY_NAME, SELECTION_MOVE_KEYS, WHEEL_KEY_NAME};
use crate::unicode_category::category;
use ks_config::constants::HOTKEY_SELECTION_LAYOUT;
use serde_json::json;

impl EngineCore {
    /// The toggle hotkey, and both Shifts together: the automatic switching is turned off or on, in the settings the tray
    /// menu shows. Says which.
    pub(crate) fn toggle_enabled(&mut self) -> EngineResult<bool> {
        let enabled = !self.flag("enabled", true);
        SETTING_FROM_CORE.set(true);
        let saved = self.settings.set("enabled", json!(enabled), true);
        SETTING_FROM_CORE.set(false);
        // In force whether or not it could be saved (`SettingsStore::set`).
        self.settings_changed("enabled", &json!(enabled));
        saved.map_err(|error| EngineError(error.to_string()))?;
        self.clear_word(Some(if enabled { "Автокоррекция включена" } else { "Автокоррекция на паузе" }), "engine_toggled");
        Ok(enabled)
    }

    // Let go of the text when keys may have passed the Windows hook; say whether they may have.
    //
    // Under CPU load the hook's thread waited 1.5 to 3.8 s for the processor (VM, 28.10.2026), and Windows
    // meanwhile gave every key that waited about 300 ms behind it to the window without the hook: the engine saw
    // `ghbd` of `ghbdtn`, and a correction made of that deletes the wrong letters. Each key that passed the hook
    // in those runs lay within the wait of a key the hook reached HOOK_GAP_MS late (take_hook_gap). What follows
    // is left alone as after an overflowing queue.
    pub fn take_hook_gap(&mut self) -> bool {
        let Some(gap) = self.backend.take_hook_gap() else {
            return false;
        };
        self.forget_taps();
        technical_event!(self.shared, "hook_gap", "late_ms": gap.late_ms, "callback_ms": gap.callback_ms, "threshold_ms": HOOK_GAP_MS);
        self.clear_word(Some("Клавиши прошли мимо KeySwitch"), "hook_gap");
        self.forget_caret_right();
        self.untracked_token = true;
        self.context_policy.stream.clear();
        true
    }

    /// `handle_inner`: every key the worker takes, in the order the hook saw them.
    ///
    /// An Enter or Tab the hook keeps back (`deferred`) is this key's to answer: it becomes the action that waits for its
    /// correction (`deferred_action`), or the hook is told at once what to do with it. The hook holds every key typed
    /// after it until it is answered, and nothing else answers it: an Enter that left this function unanswered kept the
    /// keyboard held until the program was restarted. One did when the rule window took the keyboard between the hook's
    /// answer and this call, and each time when a hotkey was set to Tab alone (a review of the Windows hook, 11.11.2026).
    /// Such a key goes on to the window it was pressed for.
    pub fn handle_inner(&mut self, event: Stroke) -> EngineResult<()> {
        // A click types nothing, and the word is forgotten at it: the Enter after it has nothing to wait for.
        if event.pressed && !is_action_boundary_key(&event.key_name) && event.key_name != POINTER_KEY_NAME {
            self.shared.note_typed();
        }
        let withheld = event.deferred && event.pressed;
        let completed = self.actions_completed;
        self.withheld_in_hand = withheld.then_some(completed);
        self.sync_enter_kept_ahead(&event);
        let result = self.handle_key(event.clone()).and_then(|()| self.read_left_behind()).and_then(|()| {
            // X11: the keyboards wait with this Enter, and no key comes up for the engine before it is answered.
            if withheld && self.enter_waits_for_no_key() { self.maybe_execute_pending(&event) } else { Ok(()) }
        });
        // Taken out to be read again behind the letters typed after its word (`take_action_behind`), it is answered then.
        let unanswered = self.withheld_in_hand.take().is_some() && self.deferred_action.is_none() && self.actions_completed == completed;
        self.sync_paste_kept();
        if withheld && is_enter_key(&event.key_name) {
            // The backend that takes an Enter when asked (`InputBackend::want_enter`) has taken the one it was asked for.
            self.enter_kept = false;
        }
        self.sync_enter_kept();
        if unanswered {
            self.actions_completed += 1;
            technical_event!(self.shared, "action_unclaimed", "text_verified": false);
            self.backend.complete_action(true)?;
        }
        result
    }

    pub(super) fn key_came_up(&mut self, keycode: u32) {
        self.pressed.remove(&keycode);
        self.pressed_since.retain(|entry| entry.0 != keycode);
    }

    fn handle_key(&mut self, event: Stroke) -> EngineResult<()> {
        if event.key_name == WHEEL_KEY_NAME {
            // Ctrl+wheel zooms and Shift+wheel scrolls sideways: the modifier was held for that, not tapped. The wheel
            // moves no caret, and it reaches the engine only while a key tapped alone or both Shifts are set (Shared::enqueue).
            self.forget_taps();
            return Ok(());
        }
        if event.pressed && !is_modifier_key(&event.key_name) && !event.deferred {
            // An Enter or Tab the hook keeps back has not reached the window: it is no key typed after the word. Counted,
            // it made a correction that waited for its field give up (typed_on_since), and the Enter was left to that
            // wait with nobody to answer it: `ytn `, the field a moment behind, and Enter held the keyboard for the two
            // seconds an unanswered Enter is given (a review, 12.11.2026).
            self.presses_handled += 1;
        }
        self.expire_manual_correction();
        if self.shared.input_overflow.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.forget_taps();
            self.complete_deferred_action(false, "input_overflow");
            self.snippet_reset(false);
            self.clear_word(Some("Очередь ввода переполнена"), "input_overflow");
            self.forget_caret_right();
            self.untracked_token = true;
            self.context_policy.stream.clear();
        }
        self.take_hook_gap();
        self.follow_layout_tap(&event);
        // Noticed once for this key: `observe_group_after` below is told of it, because a second look says the window
        // did not change.
        let focus = if event.pressed { self.track_focus() } else { FocusChange { changed: false, ignore_layout: false } };
        self.read_before(&event)?;
        if event.key_name == "Pointer" {
            if event.pressed {
                self.log_input_edit(&event, &self.backend.active_application());
                self.note_click();
            }
            self.convert_press_at = 0.0;
            self.snippet_reset(false);
            // A click changes no text. A word no read has shown yet is still looked for by the read of the next word, and
            // only right before it (`settle_unread`): a field read wrong is often one clicked again before typing on.
            let unread = self.context_waiting.take_if(|waiting| waiting.unread.is_some());
            self.clear_word(None, "pointer_activity");
            // After the word is dropped: its letters are those of a password field until then, and are logged as such.
            self.shared.set_sensitive_context_window(None);
            self.context_waiting = unread;
            self.untracked_token = false;
            // A click often lands in an empty field, which is exactly where the first
            // word must still be corrected, so it is not treated as a caret move.
            self.caret_moved = false;
            self.caret_right = Some(0);
            self.end_is_space = false;
            self.contexts.clear();
            self.context_policy.stream.clear();
            return Ok(());
        }
        if self.shared.input_suspended() {
            // The rule window is open: what is typed there is a rule, not text, and the text is left where it was. A key
            // that comes up over it may have gone down before: the Enter that opened it was held for a key still down, and
            // no correction was typed after it (a live test of the package on Linux, 24.12.2026).
            if !event.pressed {
                self.key_came_up(event.keycode);
                self.modifier_keycodes.remove(&event.keycode);
            }
            self.forget_text_after_correction();
            self.snippet_reset(false);
            self.forget_caret_right();
            if event.pressed && (!self.strokes.is_empty() || !self.symbol_strokes.is_empty()) {
                self.clear_word(None, "rule_editor_open");
            }
            self.convert_press_at = 0.0;
            return Ok(());
        }
        if event.foreign && !self.shared.accepts_injected(&event) {
            self.observe_foreign_input(&event);
            return Ok(());
        }
        if event.pressed && !is_modifier_key(&event.key_name) {
            self.foreign_input_active = false;
        }
        self.shared.expire_learning_prompt(None);
        let prompt_key = self.shared.prompt_key_taken(&event);
        let prompt = self.shared.learning_prompt();
        if let Some(prompt) = prompt
            && event.pressed
            && !is_modifier_key(&event.key_name)
        {
            let unmodified = !(event.control() || event.alt() || event.super_key() || event.shift());
            // A hook that can keep a key back let this one go to the window: it was pressed before the prompt was shown.
            let let_through = self.backend.filters_keys() && !event.deferred && !prompt_key;
            if let_through && PROMPT_KEYS.contains(&event.key_name.as_str()) {
                self.shared.dismiss_learning_prompt(Some(&prompt), "other_key");
            } else if unmodified && (event.key_name == "Return" || event.key_name == "KP_Enter") {
                self.shared.confirm_learning_prompt(Some(&prompt));
                if event.deferred {
                    // The prompt may have appeared after the hook deferred
                    // Enter but before the worker reached it. It still owns
                    // this key; release the barrier without submitting.
                    self.actions_completed += 1;
                    self.backend.complete_action(false)?;
                    return Ok(());
                }
                if prompt_key {
                    return Ok(());
                }
                // A hook that only watches (X11) could not keep this Enter from the window: the window has had it as it
                // has any other Enter, and the word before it is over. Kept, the word took the letters typed after the
                // Enter for its own: `Djn`, Pause twice, Enter and `string` typed in the wrong layout had Pause delete
                // nine characters of a line that held six and type `Djnstring` (the walk of `tests/integrity.rs`,
                // 11.11.2026). It goes on below as the action boundary it is.
            } else if unmodified && event.key_name == "Escape" {
                self.shared.dismiss_learning_prompt(Some(&prompt), "escape");
                return Ok(());
            } else {
                self.shared.dismiss_learning_prompt(Some(&prompt), "other_key");
            }
        }
        // A key that edits rather than types (Backspace, a click, a move of the caret, a shortcut) leaves the field an early
        // switch read for this word no answer for the next letter: a word reopened by Backspace has its first key again, and
        // the field around it is read anew, as it was before the field was kept (`early_prefix_field`).
        if event.pressed
            && (["BackSpace", "Delete", "Pointer"].contains(&event.key_name.as_str()) || is_navigation_key(&event.key_name) || is_shortcut(&event))
        {
            self.early_field = None;
        }
        // An Enter or Tab the hook keeps back has reached no window yet, and the backend passes it on only to the window
        // it was pressed for.
        let elsewhere = event.pressed && !event.deferred && self.typed_elsewhere(&event);
        // A key typed into another window says nothing of the program in front, of its field or of its layout.
        if event.pressed && !elsewhere {
            let application = self.front_application();
            if self.strokes.is_empty() && self.symbol_strokes.is_empty() {
                self.word_application.clone_from(&application);
            }
            // Asked with the automatic switching off as well: Pause converts a word then too, and a password it converted
            // was typed again in the open and kept in the history.
            if !event.character.is_empty()
                && self.strokes.is_empty()
                && self.shared.sensitive_context_window().is_none()
                && !self.application_excluded(&application)
                && self.flag("detection.context_read_field", false)
                && self.context_policy.reader.is_some()
            {
                // Only whether it is a password field: a platform that can tell without the text (UI Automation's password
                // flag) answers that for one call of a read's dozen, and every word asks it.
                let window = self.focus_or_zero();
                if self.context_policy.reader.as_ref().and_then(|reader| reader.sensitive(&application, window)) == Some(true) {
                    self.shared.set_sensitive_context_window(self.shared.focus_window());
                    self.cancel_context_wait("sensitive_field");
                    self.context_policy.stream.clear();
                }
            }
            let context_enabled = self.flag("enabled", true)
                && self.flag("detection.context_aware", true)
                && self.text_setting("detection.context_policy", "assist") != "off"
                && !self.application_excluded(&application);
            if self.shared.sensitive_context_window().is_none() && !self.application_excluded(&application) {
                // Each press shows the key of its letters: a typo correction types a letter not in the word with it.
                self.typo_keys.observe(&event);
            }
            let window = self.focus_or_zero();
            self.context_policy.stream.focus(&application, window);
            self.log_input_edit(&event, &application);
            // A lone tap of Shift or Ctrl (`layout_switch_key`, `convert_last_key`) and the OS layout-switch chords
            // (`Alt+Shift`, `Ctrl+Shift`) change no text, though Windows, macOS and Wayland mark a modifier's press
            // with its own flag: a real shortcut carries a non-modifier key whose own press clears context below.
            let layout_modifier = Self::is_layout_modifier_press(&event);
            if context_enabled {
                let hotkey = layout_modifier || ["toggle", "convert_last", "undo"].iter().chain(SELECTION_HOTKEYS.iter()).any(|name| self.matches_hotkey(name, &event));
                // An Enter the hook keeps back has not reached the window: the text before it stays for the word it ends,
                // and the stream has nothing to note of it. Shown one pressed with Ctrl or Cmd, the stream took it for a
                // shortcut and dropped that text.
                if !hotkey && !event.deferred {
                    self.context_policy.stream.observe(&event);
                }
            } else {
                self.context_policy.stream.clear();
            }
            if event.key_name == "BackSpace" || (!layout_modifier && is_shortcut(&event)) {
                self.cancel_context_wait(if event.key_name == "BackSpace" { "backspace" } else { "modifier_shortcut" });
            }
        }
        // Only presses carry a meaningful group: a release reports whatever
        // layout was active when the finger came up, which is stale right
        // after the engine switched the layout itself.
        if event.pressed {
            // A key pressed before an early switch landed still reports the
            // old layout; that is a race, not the user switching back.
            if !elsewhere && !self.late_stroke_after_early_switch(&event) {
                self.observe_group_after(i64::from(event.group), "keystroke", focus);
            }
            self.pressed.insert(event.keycode);
            let now = self.monotonic();
            match self.pressed_since.iter_mut().find(|entry| entry.0 == event.keycode) {
                Some(entry) => entry.1 = now,
                None => self.pressed_since.push((event.keycode, now)),
            }
        } else {
            self.key_came_up(event.keycode);
        }
        if is_modifier_key(&event.key_name) {
            let repeat = event.pressed && self.modifier_keycodes.contains(&event.keycode);
            if event.pressed {
                self.modifier_keycodes.insert(event.keycode);
            } else {
                self.modifier_keycodes.remove(&event.keycode);
            }
            self.maybe_execute_pending(&event)?;
            self.track_layout_tap(&event, repeat)?;
            self.track_shift_chord(&event, repeat)?;
            return Ok(());
        }
        if event.pressed && !event.synthetic {
            let typed = if event.key_name == "BackSpace" || event.key_name == "Delete" { "" } else { event.character.as_str() };
            self.character_before_key = std::mem::take(&mut self.last_key_character);
            self.last_key_character = if pystr::isprintable(typed) || pystr::isspace(typed) { typed.to_owned() } else { String::new() };
            self.key_after_erased_mention = std::mem::take(&mut self.mention_erased);
        }
        if !event.pressed {
            if i64::from(event.keycode) == self.convert_keycode {
                self.convert_released = true;
            }
            self.maybe_execute_pending(&event)?;
            return Ok(());
        }
        self.note_selection_keys(&event);
        let is_convert = self.matches_hotkey("convert_last", &event);
        if !is_convert {
            // Only two presses of the hotkey with nothing in between are a double press.
            self.convert_press_at = 0.0;
        }
        if self.matches_hotkey("toggle", &event) {
            self.toggle_enabled()?;
            return Ok(());
        }
        if elsewhere {
            // The key is in the window that was in front when it was pressed, or in this one if the hook saw the old
            // window a moment too long: nobody knows which. It is no key of a word here and no hotkey for the text here,
            // and what is typed up to the next boundary is left as typed: followed without its first letter, the rest
            // would be converted beside that letter. An Enter that waits for its correction goes on without it, and a
            // letter a correction typed again is counted as come back.
            self.owed_late_letter();
            self.convert_press_at = 0.0;
            self.snippet_reset(false);
            self.action_goes_on("typed_in_another_window");
            self.clear_word(None, "typed_in_another_window");
            self.forget_caret_right();
            self.contexts.clear();
            self.untracked_token = !Self::is_boundary(&event);
            return Ok(());
        }
        if is_convert {
            if self.double_convert_press(&event) {
                self.request_rule_after_double_press(i64::from(event.keycode));
            } else {
                // With no word to convert, a selection the program reports is converted. A combination given to the
                // selection's layout as well converts any selection, copied where the program does not report it, as a
                // double tap of the layout switch key does.
                let without_word =
                    if self.matches_hotkey(HOTKEY_SELECTION_LAYOUT, &event) { WithoutWord::Selection } else { WithoutWord::ReportedSelection };
                self.schedule_conversion(i64::from(event.keycode), without_word);
            }
            return Ok(());
        }
        if self.matches_hotkey("undo", &event) {
            self.schedule_undo_hotkey(i64::from(event.keycode));
            return Ok(());
        }
        if let Some(selection_hotkey) = self.selection_hotkey(&event) {
            // The selected text is replaced: what stands after the last correction is no longer known.
            self.forget_text_after_correction();
            self.forget_caret_right();
            self.schedule_selection_command(selection_hotkey);
            return Ok(());
        }
        if event.deferred && self.shared.is_kept_paste(&event) {
            // The hook keeps back a paste only while the `@` shown for a quote stands at the caret (`Shared::consumes_key`).
            self.paste_after_mention(&event);
            return Ok(());
        }
        if is_shortcut(&event) {
            // A shortcut may paste, cut or move the caret: what stands before it is not known key by key.
            self.snippet_reset(false);
            self.clear_word(None, "modifier_shortcut");
            self.forget_caret_right();
            return Ok(());
        }
        if event.key_name == "BackSpace" {
            self.snippet_backspace();
            self.note_backspace();
            if self.strokes.is_empty() {
                self.personal_word_settled(false);
            }
            let reopenable = self.reopenable_committed_word();
            self.last_committed_stale = true;
            let quote = self.quote_waits();
            self.log_pending_dropped("backspace");
            self.pending = None;
            self.learning_prompt_after = None;
            // Erasing is not appending. A caret moved into finished text makes the next
            // word untouchable because nobody knows what stands in front of it; a user
            // who then rubs that text out has answered the question - nothing does.
            self.caret_moved = false;
            if self.caret_right == Some(0) {
                self.end_is_space = false;
            }
            if !self.strokes.is_empty() {
                self.strokes.pop();
                if self.late_stroke_dirty_from.is_some_and(|from| from >= self.strokes.len()) {
                    self.late_stroke_dirty_from = None;
                }
                if self.strokes.is_empty() {
                    self.source_group = -1;
                    self.reset_pause_correction();
                    self.early_switch_origin = None;
                    self.early_switch_at = None;
                    self.early_switch_length = 0;
                    self.early_switch_returned = false;
                    if self.manual_layout_word {
                        // The reading a hotkey gave the word went with its last letter: what is typed now is another word.
                        self.manual_layout_group = None;
                        self.manual_layout_word = false;
                    }
                } else {
                    // Erasing is editing, not typing: the letters left are a word the
                    // user is still changing, and a pause over them is a pause to think,
                    // not a boundary. Re-arming the pause timer here corrected the
                    // half-erased word a pause delay after the Backspace, as if the
                    // erased letter had never gone (seen 02.10.2026). The next
                    // letter arms the timer again, as it does for a reopened word.
                    self.reset_pause_correction();
                    if let Some(dirty) = self.late_stroke_dirty_from {
                        // Earlier late strokes after an early switch are still in the old layout on screen: keep a
                        // rewrite pending so releasing BackSpace fixes the remaining prefix.
                        let application = self.backend.active_application();
                        self.pending = Some(self.dirty_late_stroke_plan(
                            self.strokes.clone(), None, self.source_group, self.late_stroke_origin(), dirty, "late_stroke", &application,
                        ));
                        self.pending_trigger_keycode = i64::from(event.keycode);
                    }
                }
                self.shared.update(Update { current_word: Some(text_for_group(&self.strokes, self.source_group)), ..Update::default() });
                if let Some((_, waits)) = quote {
                    // The letter erased stood after what the quote is written back with.
                    self.pending = Some(waits);
                    self.pending_trigger_keycode = i64::from(event.keycode);
                    return Ok(());
                }
            } else if let Some((shown, waits)) = quote {
                self.erase_after_quote(shown, &waits, i64::from(event.keycode));
            } else if !self.symbol_strokes.is_empty() {
                self.symbol_strokes.pop();
                if self.symbol_strokes.is_empty() {
                    // The "@" shown for the quote is what this key erased: a quote typed next opens the list again.
                    self.mention_erased = self.mention_shown.take().is_some();
                }
            } else if let Some(reopenable) = reopenable {
                // This Backspace took away the boundary that ended the last
                // word, so the caret stands right after that word again and
                // letters typed now continue it: "создаш" + "ь" is judged as
                // "создашь", not as a lone "ь" that no dictionary knows.
                // The word was already judged at that boundary, so reopening
                // alone does not arm the pause timer: a user who stops to
                // think after the Backspace must not get a second, unasked
                // judgement of the same letters. The next letter arms it.
                // A correction of two words (a word taken back with its neighbour, a waiting word with the next one)
                // holds the keys of both and the space between them; the caret stands after the second, and only that
                // one goes on: reopened whole, the pair cut back to its first word and a space was judged with the next
                // letter as one word, and converted as one.
                let last_word = reopenable.strokes.iter().rposition(|stroke| stroke.character == " ").map_or(0, |space| space + 1);
                self.strokes = reopenable.strokes[last_word..].to_vec();
                self.source_group = reopenable.source_group;
                if self.left_by_hand(&reopenable) {
                    // The word stands as the user's own hotkey left it, and going back into it changes no mind: `ру`
                    // became `he`, Pause brought `ру` back, and the full stop typed over its space made it `he/`
                    // again (a user's log, 13.11.2026). It is theirs as a word converted while it was typed is.
                    self.manual_layout_group = Some(reopenable.source_group);
                    self.manual_layout_observed_at = Some(self.monotonic());
                    "reopened_word".clone_into(&mut self.manual_layout_source);
                    self.manual_layout_word = true;
                }
                technical_event!(
                    self.shared, "committed_word_reopened",
                    "characters": self.strokes.len(),
                    "source_group": self.source_group,
                    "boundary": reopenable.boundary.as_ref().map_or("", |boundary| boundary.key_name.as_str()),
                );
                self.shared.update(Update { current_word: Some(text_for_group(&self.strokes, self.source_group)), ..Update::default() });
            } else {
                // This Backspace erased text no word of the engine holds: letters typed now may
                // continue a word in front of the caret, as after a click. `первую игру` cut back
                // to `перв` and finished as `первый` had its `ый` judged a word of its own, and
                // `sq` replaced it (0.44.0 log, 08.10.2026); the next word reads the field as it
                // begins (read_insertion).
                self.position_unknown = true;
            }
            if let Some(shown) = self.mention_shown.clone()
                && !self.strokes.is_empty()
            {
                // The pending write-back went with the erased letter; the
                // letters left still stand after the "@".
                self.hide_mention_head(&shown, None, i64::from(event.keycode));
            }
            return Ok(());
        }
        if is_action_boundary_key(&event.key_name) {
            // Enter and Tab may send the text or move to another field: no undo reaches across them.
            let after = self.typed_after_correction.take();
            self.forget_text_after_correction();
            if event.deferred {
                self.deferred_action = Some(event.clone());
                self.action_deadline = self.monotonic() + ACTION_TIMEOUT_SECONDS;
                technical_event!(self.shared, "action_deferred", "key_name": event.key_name);
                if self.shared.front_excluded() {
                    // The program came to the front a moment ago and the hook did not know yet that the user excluded
                    // it (`front_application` has said so for this very key). Nothing is corrected there, so the key
                    // goes on now and not when it comes up, and ends the word as an Enter the hook let through does:
                    // a Tab held in a game came once, after it was let go, and one held for two seconds never came.
                    self.complete_deferred_action(true, "application_excluded");
                } else if self.waits_for_correction(&event) {
                    // What was typed after the word goes with its correction, and this key after it.
                    self.action_behind = true;
                    return Ok(());
                } else {
                    if self.snippet_key(&event)? {
                        // The abbreviation before it is replaced first, and the key goes on after (maybe_execute_pending).
                        return Ok(());
                    }
                    if !self.strokes.is_empty() && !self.untracked_token {
                        self.end_word_at_action(&event)?;
                    } else {
                        self.settle_context_wait_at_action(&event)?;
                        self.russian_signs_at_action(&event, after.as_ref());
                        let application = self.backend.active_application();
                        self.kept_signs_at_end(&event, &application);
                    }
                    return Ok(());
                }
            }
            // These events have already reached the application. Enter may
            // submit a chat and Tab may focus another field; neither can be
            // undone with one BackSpace and safely replayed.
            self.clear_word(None, "action_boundary_already_delivered");
            // A new line or another field: nothing stands before the next key. An abbreviation is not replaced at a key
            // the window has had already (X11, where the hook cannot keep it back).
            self.snippet_reset(true);
            self.untracked_token = false;
            self.caret_moved = false;
            self.caret_right = Some(0);
            self.end_is_space = true;
            self.contexts.clear();
            self.context_policy.stream.clear();
            self.shared.set_sensitive_context_window(None);
            return Ok(());
        }
        if self.shared.sensitive_context_window().is_some() {
            self.forget_text_after_correction();
            self.snippet_reset(false);
            self.forget_caret_right();
            return Ok(());
        }
        if self.unread_from.is_some() {
            self.keep_unread(&event);
            return Ok(());
        }
        self.text_key(event)
    }

    /// A key that types text where the word in progress is.
    pub(super) fn text_key(&mut self, event: Stroke) -> EngineResult<()> {
        // Asked before the abbreviations: the letter is no start of one either.
        let owed = self.owed_late_letter();
        if !owed && self.snippet_key(&event)? {
            // An abbreviation ended here: it is replaced once the key comes up, and the key is no boundary of a word. The
            // text goes in where the abbreviation stood, and the key after it, so the end of the text is that key. The key
            // stands in the window whether the text goes in or not: left out where the window refused the text, it had an
            // undo of the word before erase one character too few.
            self.note_text_key(&event);
            self.note_caret_text(&event);
            return Ok(());
        }
        if owed {
            // Typed by a correction before an Enter that has gone on since: taken for the start of the line after that
            // Enter, it made a word of characters that are not there, and a correction of that word deleted others. On X11
            // it may be a letter typed before a paste kept for the quote before it (`maybe_execute_pending`).
            self.snippet_reset(false);
            self.clear_word(None, "late_key_after_its_action");
            self.forget_caret_right();
            self.untracked_token = !Self::is_boundary(&event);
            return Ok(());
        }
        if self.untracked_token {
            // The key types text all the same, though no word of the engine holds it.
            self.note_text_key(&event);
            self.typed_after_correction = None;
            if Self::is_boundary(&event) {
                self.untracked_token = false;
            }
            return Ok(());
        }
        if !(event.character.is_empty() || Self::safe_text_stroke(&event) || pystr::len(&event.character) == 1 && pystr::isspace(&event.character))
        {
            technical_event!(
                self.shared, "input_not_representable",
                // The name of a letter's key is the letter.
                "key_name": if self.shared.front_excluded() { "<redacted>" } else { event.key_name.as_str() },
                "group": event.group,
                "character_lengths": event.characters.iter().map(|char| pystr::len(char)).collect::<Vec<_>>(),
                "character_categories": event.characters.iter().map(|char| char.chars().next().map_or("empty", category)).collect::<Vec<_>>(),
            );
            self.clear_word(None, "unrepresentable_text");
            self.forget_caret_right();
            self.untracked_token = !Self::is_boundary(&event);
            return Ok(());
        }
        if self.strokes.len() + self.symbol_strokes.len() >= MAX_WORD_STROKES {
            self.clear_word(None, "token_too_long");
            self.forget_caret_right();
            self.untracked_token = !Self::is_boundary(&event);
            return Ok(());
        }
        if self.strokes.is_empty() {
            self.shared.log_word_begins();
        }
        self.note_text_key(&event);
        self.note_caret_text(&event);
        self.word_key(event)
    }

    /// `text_key` past what is noted of every key: the key begins a word, goes on with it or ends it.
    pub(super) fn word_key(&mut self, event: Stroke) -> EngineResult<()> {
        let mut event = event;
        if self.russian_sign_follows(&event) {
            if event.character == " " {
                self.give_layout_back(&event, &self.backend.active_application());
            }
            return Ok(());
        }
        if !self.strokes.is_empty() && (WORD_JOINERS.contains(&event.character.as_str()) || matches!(event.character.as_str(), "_" | "@" | "/" | "\\" | "=")) {
            if self.part_ends_at(&event)? {
                return Ok(());
            }
            self.strokes.push(event.clone());
            self.mark_word_activity();
            self.shared.update(Update { current_word: Some(text_for_group(&self.strokes, self.source_group)), ..Update::default() });
            return Ok(());
        }
        if Self::is_layout_letter(&event) {
            self.last_committed_stale = true;
            if !pystr::isalpha(&event.character) && self.ambiguous_key_is_boundary(&event)? {
                if self.left_unread(&event) {
                    return Ok(());
                }
                self.commit_word(&event)?;
                return Ok(());
            }
            if self.late_stroke_after_early_switch(&event) {
                event = self.convert_late_stroke(&event);
            }
            if self.source_group != -1 && self.source_group != i64::from(event.group) {
                self.clear_word(None, "layout_changed_mid_word");
            }
            if self.strokes.is_empty() && self.symbol_strokes.iter().any(|stroke| matches!(stroke.character.as_str(), "@" | "_" | "/" | "\\")) {
                self.strokes = std::mem::take(&mut self.symbol_strokes);
            }
            self.begin_word(&event);
            self.source_group = i64::from(event.group);
            self.strokes.push(event.clone());
            self.mark_word_activity();
            self.shared.update(Update {
                current_group: Some(i64::from(event.group)),
                current_word: Some(text_for_group(&self.strokes, i64::from(event.group))),
                last_error: Some(String::new()),
                ..Update::default()
            });
            self.after_mention_head(&event, None);
            self.comma_before_a_word_begun(&event);
            self.maybe_early_switch()?;
            return Ok(());
        }
        if Self::is_boundary(&event) {
            if self.strokes.is_empty() && event.character == "-" {
                self.source_group = i64::from(event.group);
                self.strokes.push(event.clone());
                self.mark_word_activity();
                self.after_mention_head(&event, None);
                return Ok(());
            }
            if !self.strokes.is_empty() {
                if self.left_unread(&event) {
                    return Ok(());
                }
                self.commit_word(&event)?;
                return Ok(());
            }
            let after_quote = self.sign_follows_quote(&event);
            if after_quote || self.space_follows_pending_sign(&event) {
                // The correction made at a sign waits until its keys come up, and a space pressed meanwhile stands
                // after the sign on screen: the correction deletes and types it as its boundary. Taken for a second
                // boundary, it dropped the correction: `bcntr?` and a space 37 ms later, the `?` key still down,
                // stayed as typed though the model converted the word (0.56.0 log, 15.10.2026).
                let pending = self.pending.clone().expect("a pending plan");
                let mut literal = pending.trailing.clone();
                literal.extend(pending.boundary.clone());
                self.pending = Some(pending.replaced_with(|plan| {
                    plan.trailing = literal;
                    plan.boundary = Some(event.clone());
                    plan.revisit = None;
                }));
            } else if self.left_unread(&event) {
                return Ok(());
            } else {
                self.log_pending_dropped("additional_boundary");
                self.pending = None;
            }
            self.word_of_the_pause_ends(&event);
            self.learning_prompt_after = None;
            // Nothing typed since the last boundary: remember layout-dependent
            // symbols so Pause converts just them (RU quote -> "@"). A space or a
            // sign typed the same in every layout leaves the previous word to
            // Pause (extend_last_committed); anything else ends its reach.
            if WORD_BOUNDARY_KEYS.contains(&event.key_name.as_str()) || pystr::isspace(&event.character) {
                self.symbol_strokes = Vec::new();
            } else if Self::layout_dependent(&event) || !self.symbol_strokes.is_empty() {
                // A sign typed the same in every layout after one that is not stands between that one and the word:
                // left out, `@/!c` was the word `@/c`, and its correction erased a character too few.
                self.symbol_strokes.push(event.clone());
            }
            if !self.comma_waits_past(&event)
                && let Some(mut pending) = self.pending_boundary_sign.take()
                && pending.space.is_none()
                && event.character == " "
                && (i64::from(event.group) == pending.source_group || self.pending.is_some())
                && self.monotonic() <= pending.deadline
                && pending.window == self.focus_or_zero()
            {
                pending.space = Some(event.clone());
                self.pending_boundary_sign = Some(pending);
            }
            if self.flag("enabled", true) && !self.shared.front_excluded() {
                let application = self.backend.active_application();
                self.remember_comma_after_sign(&event, &application);
                self.kept_signs_at_end(&event, &application);
                self.give_layout_back(&event, &application);
            }
            if self.pause_reaches_past(std::slice::from_ref(&event)) {
                self.extend_last_committed(std::slice::from_ref(&event));
            } else {
                self.last_committed_stale = true;
            }
            if after_quote {
                // The quote is written back with this key as well: see above.
            } else if self.mention_shown.is_some() {
                self.after_mention_head(&event, Some(&event));
            } else if self.symbol_strokes.len() == 1 {
                self.show_mention_head(&event);
            }
            return Ok(());
        }
        if is_navigation_key(&event.key_name) {
            // The caret moved: what was typed belongs to another position, and
            // the engine no longer knows what stands in front of the new one.
            // Unmodified `Right` that stops at the end with no tracked characters
            // remaining after the caret and whitespace already at that end leaves
            // the next word free to convert.
            self.last_committed_stale = true;
            self.clear_word(None, "navigation");
            self.caret_moved = self.step_caret(&event);
            return Ok(());
        }
        if !event.character.is_empty() {
            if !(Self::joins_parts(&event) && self.strokes.iter().all(|stroke| Self::joins_parts(stroke))) {
                // A token of signs typed the same in every layout (`+`, `=>`) is no word: the word
                // before it stays Pause's until a letter or a digit comes (pause_reaches_past).
                self.last_committed_stale = true;
            }
            if !self.strokes.is_empty() {
                if self.russian_sign_ends(&event) {
                    return self.commit_word(&event);
                }
                // A digit or another printable key inside a word ("зь2") stays
                // part of it, so Pause still converts the whole token. Nothing
                // changes for automatic correction: the detector treats a token
                // carrying a digit as code and leaves it alone.
                self.strokes.push(event.clone());
                self.mark_word_activity();
                self.shared.update(Update { current_word: Some(text_for_group(&self.strokes, self.source_group)), ..Update::default() });
                return Ok(());
            }
            // While a correction waits for its keys to come up, the sign begins a word, as `_` does: `collect_late_input` then
            // takes it as typed after the correction's text. Kept as a symbol, it was not counted: `ghbdtn` and `/` pressed
            // before the space came up became `gпривет `, with the slash gone. So does a sign after the `@` shown for a
            // quote: the quote is written back with it (`after_mention_head`).
            if Self::layout_dependent(&event) && self.pending.is_none() && self.mention_shown.is_none() {
                // "@" typed in the US layout but meant as the RU quote, or the
                // other way round: what it is depends on the word that follows,
                // so it waits here until that word is decided (mention_head).
                self.pending_boundary_sign = None;
                self.symbol_strokes.push(event.clone());
                return Ok(());
            }
            // A leading digit or path marker belongs to the token too:
            // `2ghbdtn` must not be seen as the unrelated word `ghbdtn`. A number goes on after a comma as a word does (`docker, 20`): in
            // 160 thousand messages a comma stands before one after a Latin word 619 times, and a question mark 21.
            if !event.character.chars().all(|character| character.is_ascii_digit()) {
                self.pending_boundary_sign = None;
            }
            self.begin_word(&event);
            self.source_group = i64::from(event.group);
            self.strokes.push(event.clone());
            self.mark_word_activity();
            self.shared.update(Update { current_word: Some(text_for_group(&self.strokes, i64::from(event.group))), ..Update::default() });
            self.after_mention_head(&event, None);
            self.comma_before_a_word_begun(&event);
        } else if event.key_name != "Pause" && event.key_name != "Break" {
            self.clear_word(None, "untracked_key");
            self.forget_caret_right();
            self.untracked_token = true;
        }
        Ok(())
    }

    /// Only one simple character per physical key can be backspaced.
    ///
    /// Composed text, surrogate pairs, combining marks and IME results do
    /// not have the one-key/one-deletion contract used by these backends.
    #[must_use]
    pub fn safe_text_stroke(event: &KeyEvent) -> bool {
        event.characters.iter().all(|char| {
            let mut characters = char.chars();
            match (characters.next(), characters.next()) {
                (Some(only), None) => {
                    let group = category(only).as_bytes()[0];
                    only.to::<u32>() <= BASIC_MULTILINGUAL_PLANE_MAX_CODEPOINT && group != b'M' && group != b'C'
                }
                _ => false,
            }
        })
    }

    /// A printable key whose character differs between the layouts.
    #[must_use]
    pub fn layout_dependent(event: &KeyEvent) -> bool {
        if event.character.is_empty() {
            return false;
        }
        let mut seen: Option<&str> = None;
        for character in &event.characters {
            if character.is_empty() {
                continue;
            }
            match seen {
                None => seen = Some(character),
                Some(first) if first != character => return true,
                Some(_) => {}
            }
        }
        false
    }

    #[must_use]
    pub fn is_layout_letter(event: &KeyEvent) -> bool {
        event.characters.iter().any(|character| pystr::isalpha(character))
    }

    /// A key that types one and the same sign in every layout (`-`, `_`, `+`, `=`) can join two
    /// words typed in different layouts. A sign that is a letter in another layout is a letter of the
    /// word: `,` is the `б` of `cj,thb` (`собери`), `;` the `ж` of `ye;yj` (`нужно`).
    #[must_use]
    pub fn joins_parts(stroke: &KeyEvent) -> bool {
        let Some(first) = stroke.characters.first() else {
            return false;
        };
        stroke.characters.iter().all(|character| character == first)
            && stroke.character == *first
            && !pystr::isalnum(first)
            && !pystr::isspace(first)
    }

    #[must_use]
    pub fn is_boundary(event: &KeyEvent) -> bool {
        let name = event.key_name.as_str();
        if WORD_BOUNDARY_KEYS.contains(&name) || ACTION_BOUNDARY_KEYS.contains(&name) {
            return true;
        }
        let character = event.character.as_str();
        if character.is_empty() {
            return false;
        }
        pystr::isspace(character)
            || (pystr::len(character) == 1 && PUNCTUATION.contains(character))
            || (!matches!(character, "_" | "/" | "\\" | "@")
                && character.chars().next().is_some_and(|first| category(first).starts_with('P')))
    }

    pub fn boundary_enabled(&self, event: &KeyEvent) -> bool {
        let name = event.key_name.as_str();
        if name == "space" || (pystr::isspace(&event.character) && !is_action_boundary_key(name)) {
            return self.flag("detection.correct_on_space", true);
        }
        if name == "Return" || name == "KP_Enter" {
            return self.flag("detection.correct_on_enter", true);
        }
        if name == "Tab" || name == "ISO_Left_Tab" {
            return self.flag("detection.correct_on_tab", true);
        }
        self.flag("detection.correct_on_punctuation", true)
    }

    #[must_use]
    pub fn trigger_for_boundary(event: &KeyEvent) -> ks_lang::intent_model::CorrectionTrigger {
        use ks_lang::intent_model::CorrectionTrigger;
        let name = event.key_name.as_str();
        if name == "space" || (pystr::isspace(&event.character) && !is_action_boundary_key(name)) {
            return CorrectionTrigger::Space;
        }
        if name == "Return" || name == "KP_Enter" {
            return CorrectionTrigger::Enter;
        }
        if name == "Tab" || name == "ISO_Left_Tab" {
            return CorrectionTrigger::Tab;
        }
        CorrectionTrigger::Punctuation
    }

    pub fn matches_hotkey(&self, name: &str, event: &KeyEvent) -> bool {
        if !event.pressed {
            return false;
        }
        let path = format!("hotkeys.{name}");
        self.settings.with_value(&path, |value| {
            let text;
            let value = match value {
                None => "",
                Some(Value::String(found)) => found.as_str(),
                Some(other) => {
                    text = other.to_string();
                    text.as_str()
                }
            };
            let mut cache = self.hotkey_cache.borrow_mut();
            if let Some(hotkey) = cache.get(value) {
                return hotkey.matches(event);
            }
            let hotkey = Arc::new(Hotkey::new(value));
            let answer = hotkey.matches(event);
            cache.insert(value.to_owned(), hotkey);
            answer
        })
    }

    pub fn selection_hotkey(&self, event: &KeyEvent) -> Option<&'static str> {
        SELECTION_HOTKEYS.iter().copied().find(|name| self.matches_hotkey(name, event))
    }

    /// A click of the pointer, counted with the clicks just before it (`SelectionGesture::Clicks`).
    fn note_click(&mut self) {
        let now = self.monotonic();
        let count = match self.selection_gesture {
            Some(SelectionGesture::Clicks { count, last_at }) if now - last_at <= MULTI_CLICK_SECONDS => count + 1,
            _ => 1,
        };
        self.selection_gesture = Some(SelectionGesture::Clicks { count, last_at: now });
    }

    /// What a press of a key that is no modifier says of a selection (`selection_gesture`): Shift with a key that moves
    /// the caret, Ctrl+A or Cmd+A select text; any other key types, edits or moves the caret, and what was selected is
    /// gone or no longer the person's concern. The conversion hotkeys keep it, so that a second press of Pause converts
    /// the selection back.
    fn note_selection_keys(&mut self, event: &KeyEvent) {
        let selects_all = (event.control() || event.super_key())
            && !event.alt()
            && !event.shift()
            && (pystr::casefold(&event.key_name) == "a" || event.characters.first().is_some_and(|character| character.eq_ignore_ascii_case("a")));
        if selects_all || (event.shift() && SELECTION_MOVE_KEYS.contains(&event.key_name.as_str())) {
            self.selection_gesture = Some(SelectionGesture::Keys);
        } else if self.selection_gesture.is_some() && !self.matches_hotkey("convert_last", event) && self.selection_hotkey(event).is_none() {
            self.selection_gesture = None;
        }
    }

    pub(crate) fn forget_caret_right(&mut self) {
        self.caret_right = None;
        self.end_is_space = false;
    }

    #[must_use]
    fn is_layout_modifier_press(event: &KeyEvent) -> bool {
        if event.super_key() {
            return false;
        }
        match event.key_name.as_str() {
            "Alt_L" | "Alt_R" => !event.control(),
            "Control_L" | "Control_R" => !event.alt(),
            "Shift_L" | "Shift_R" => !(event.control() && event.alt()),
            _ => false,
        }
    }

    fn note_caret_text(&mut self, event: &KeyEvent) {
        if self.caret_right != Some(0) {
            return;
        }
        if matches!(event.key_name.as_str(), "space") || pystr::isspace(&event.character) {
            self.end_is_space = true;
            if self.strokes.is_empty() {
                self.caret_moved = false;
            }
        } else if !event.character.is_empty() {
            self.end_is_space = false;
        }
    }

    fn step_caret(&mut self, event: &KeyEvent) -> bool {
        if event.shift() {
            self.forget_caret_right();
            return true;
        }
        match event.key_name.as_str() {
            "Left" => {
                if let Some(right) = self.caret_right.as_mut() {
                    *right = right.saturating_add(1);
                }
                true
            }
            "Right" => {
                // Nothing counted to the right is no proof that nothing stands there: the click, the Enter or the
                // window the count began at left the rest of the text unknown, and Right may go into it (a shell takes
                // its suggestion so). The caret counts from there, as from a click: what stands before it is unknown.
                match self.caret_right {
                    Some(right) if right > 0 => {
                        self.caret_right = Some(right - 1);
                        right > 1 || !self.end_is_space
                    }
                    Some(_) => {
                        self.end_is_space = false;
                        true
                    }
                    None => true,
                }
            }
            "Delete" => {
                if let Some(right) = self.caret_right.as_mut() {
                    if *right == 1 {
                        self.end_is_space = false;
                    }
                    *right = right.saturating_sub(1);
                }
                true
            }
            _ => {
                self.forget_caret_right();
                true
            }
        }
    }

    pub fn caret_unknown(&self) -> bool {
        // Whether this word is being typed where the engine cannot see the surroundings.
        //
        // An arrow key, Home or Page Up puts the caret somewhere the engine has not
        // watched being typed. Until now the word that followed was analysed as if it
        // opened an empty field, which is the one thing it is least likely to be: the
        // caret is usually moved back *into* text, to finish or fix a word. Feeding
        // that invented emptiness to the models is worse than saying nothing, so the
        // word is not decided alone and Pause still converts it by hand. It waits for
        // the word after it, which shows the layout the person is typing in, and goes
        // with that word when the model converts the pair (`wait_after_caret_move`).
        //
        // When the active field can be read, the surroundings are not a guess and the
        // rule does not apply - the models get the real text before the caret. Nor does
        // it to a word of `CARET_MOVED_WORD_LETTERS` letters: it was held as well, and
        // `gfhfkktkmyj` after End stayed as typed until the next word.
        if !self.caret_moved || self.strokes.iter().filter(|stroke| Self::is_layout_letter(stroke)).count() >= CARET_MOVED_WORD_LETTERS {
            return false;
        }
        if !self.flag("detection.hold_after_caret_move", true) {
            return false;
        }
        if !self.flag("detection.context_read_field", true) {
            return true;
        }
        self.context_policy.reader.as_ref().is_none_or(|reader| reader.status() != "available")
    }

    pub fn mark_word_activity(&mut self) {
        self.last_word_input_at = Some(self.monotonic());
        self.pause_correction_pending = true;
        self.pause_deferral_logged = false;
    }

    pub fn reset_pause_correction(&mut self) {
        self.last_word_input_at = None;
        self.pause_correction_pending = false;
    }

}
