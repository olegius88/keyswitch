//! The selection hotkeys: a command waits for its keys to come up, then reads the selection and types the result.

use super::logging::technical_event;
use super::{Value, pystr, EngineCore, MANUAL_RELEASE_TIMEOUT_SECONDS, sorted_keycodes, Update, ms, SelectionGesture};
use ks_backend::{RefusalReason, SelectedText, SelectionError, SelectionRefused};
use super::snippet::AddedSnippet;
use crate::constants::{SNIPPET_UNNAMED, SNIPPET_UNREAD};
use ks_config::selection_commands::{checked_selection, command_of_hotkey, plan_selection, refusal_message, PendingSelection, SelectionCommand, SelectionPlan};
use ks_config::snippets::{chosen_trigger, proposed_triggers, selected_snippet_text};
use serde_json::{json, Map};

fn lengths(selected: Option<&SelectedText>, plan: &SelectionPlan) -> Map<String, Value> {
    // The selection as the log may describe it: where it was read, how long it was and what it became.
    let mut fields = Map::new();
    if let Some(selected) = selected {
        fields.insert("source".into(), json!(selected.source));
        fields.insert("selected_characters".into(), json!(pystr::len(&selected.text)));
        fields.insert("replacement_characters".into(), json!(pystr::len(&plan.replacement)));
        fields.insert("source_group".into(), json!(plan.source_group));
        fields.insert("target_group".into(), json!(plan.target_group));
    }
    fields
}

/// Whether a selection command refused for `reason` found no selection to change, or did not read it: KeySwitch paused,
/// its own window, an excluded program or a password field, a backend or a terminal where the selection cannot be read, no
/// caret, a clipboard another program holds, or text that cannot be edited (a page, the output of a terminal). The other
/// reasons are about a selection in a field, which the person selected to change.
fn leaves_selection_unknown(reason: RefusalReason) -> bool {
    matches!(
        reason,
        RefusalReason::Disabled
            | RefusalReason::OwnWindow
            | RefusalReason::ExcludedApplication
            | RefusalReason::SensitiveField
            | RefusalReason::Unsupported
            | RefusalReason::NoSelection
            | RefusalReason::Terminal
            | RefusalReason::NoCaret
            | RefusalReason::ClipboardBusy
            | RefusalReason::ReadOnly
    )
}

impl EngineCore {
    // A selection hotkey: its command runs once every key is up, as a Pause conversion waits for them.
    //
    // Text typed while a modifier of the hotkey is still held would come out as shortcuts (Ctrl+C under a held Alt is
    // Ctrl+Alt+C). The selection is not the word being typed, so that word and whatever waits for it are let go
    // first: a correction of it typed after the selection changed would land in the wrong place.
    pub fn schedule_selection_command(&mut self, name: &str) {
        let Some(command) = command_of_hotkey(name) else {
            return;
        };
        self.clear_word(None, "selection_command");
        self.selection_pending =
            Some(PendingSelection { command, deadline: self.monotonic() + MANUAL_RELEASE_TIMEOUT_SECONDS, or_switch: None, reported: false });
        technical_event!(self.shared, "selection_command_scheduled", "command": command.as_str());
    }

    /// A press of the conversion hotkey with no word to convert that converts the selection instead
    /// (`schedule_conversion`): once every key is up, as the selection hotkey of the layout converts it, and with nothing
    /// selected, or a selection that cannot be read, the layout switches, as the conversion hotkey does with nothing to
    /// convert (`convert_selection_or_switch`). There is no word here, and nothing that waits for one, to let go first. A
    /// double tap of the layout switch key and a tap of the conversion key come up with their last key: they run at once
    /// (`maybe_execute_pending`). With `reported` the selection is read only as the program reports it, never copied.
    pub(crate) fn schedule_selection_or_switch(&mut self, trigger_keycode: i64, reported: bool) {
        let command = SelectionCommand::Layout;
        self.selection_pending =
            Some(PendingSelection { command, deadline: self.monotonic() + MANUAL_RELEASE_TIMEOUT_SECONDS, or_switch: Some(trigger_keycode), reported });
        technical_event!(self.shared, "selection_command_scheduled", "command": command.as_str(), "or_switch": true, "reported": reported);
    }

    /// Whether a press of Pause with no word to convert is for the selected text.
    ///
    /// Only after the person selected something (`selection_gesture`): otherwise nothing is asked of the program and the
    /// press switches the layout at once, as it did before it looked at the selection, since a selection the person did
    /// not make is one the program made itself, as a field selects its text when it takes the focus. Then the program must
    /// report a selection, read at once and never copied (`InputBackend::read_reported_selection`), that is there to
    /// change. Nothing selected, a selection the program does not report or one that cannot be changed
    /// (`leaves_selection_unknown`) leave the press to switch the layout; so does a failed read, and the whole text of a
    /// field after a single click, which selects nothing in a field that keeps its text as it is: the field selected it
    /// itself (an address bar). A selection that is there and cannot be converted (several, too long, of several lines)
    /// is the press's: its conversion says why. A press while the selection waits for the keys to come up (a held key
    /// repeating) is the same press.
    pub(crate) fn reported_selection_found(&self) -> bool {
        let Some(gesture) = self.selection_gesture else { return false };
        if self.selection_pending.is_some() {
            return true;
        }
        let application = self.backend.active_application();
        let focus = self.backend.focused_window();
        let answer = match self.selection_refusal(&application, focus.is_some_and(|focus| focus.own)) {
            Some(refusal) => Err(SelectionError::Refused(refusal)),
            None => self.backend.read_reported_selection(&application, focus.map_or(0, |focus| focus.window)),
        };
        let single_click = matches!(gesture, SelectionGesture::Clicks { count: 1, .. });
        let (found, reason) = match &answer {
            Ok(reported) if reported.whole_field && single_click => (false, Some("whole_field")),
            Ok(_) => (true, None),
            Err(SelectionError::Refused(refusal)) => (!leaves_selection_unknown(refusal.reason), Some(refusal.reason.as_str())),
            Err(SelectionError::Failed(_)) => (false, Some("failed")),
        };
        technical_event!(self.shared, "reported_selection_probed", "found": found, "reason": reason, "application": application);
        found
    }

    pub fn advance_selection_command(&mut self) {
        let Some(pending) = self.selection_pending else {
            return;
        };
        if !self.pressed.is_empty() || !self.modifier_keycodes.is_empty() {
            return;
        }
        self.selection_pending = None;
        match pending.or_switch {
            Some(trigger_keycode) => self.convert_selection_or_switch(trigger_keycode, pending.reported),
            None => self.run_selection_command(pending.command),
        }
    }

    /// A selection hotkey whose keys were not seen to come up in time changes nothing.
    ///
    /// As with `expire_manual_correction`, a timeout is no proof that the keys are up, so nothing is typed.
    pub fn expire_selection_command(&mut self) {
        let Some(pending) = self.selection_pending else {
            return;
        };
        if self.monotonic() < pending.deadline {
            return;
        }
        self.selection_pending = None;
        let mut fields = Map::new();
        fields.insert("reason".into(), json!("release_timeout"));
        fields.insert("pressed_keycodes".into(), json!(sorted_keycodes(&self.pressed)));
        fields.insert("modifier_keycodes".into(), json!(sorted_keycodes(&self.modifier_keycodes)));
        self.log_selection(pending.command, "refused", self.monotonic(), fields);
        self.report_selection_outcome(refusal_message(RefusalReason::ReleaseTimeout));
    }

    /// Why a selection hotkey may not touch the focused field: the checks every correction passes.
    fn selection_refusal(&self, application: &str, own_window: bool) -> Option<SelectionRefused> {
        let reason = if !self.flag("enabled", true) {
            RefusalReason::Disabled
        } else if own_window {
            // KeySwitch's own window answers accessibility requests on the thread that would be waiting for this one.
            RefusalReason::OwnWindow
        } else if self.shared.sensitive_context_window().is_some() && self.shared.sensitive_context_window() == self.shared.focus_window() {
            RefusalReason::SensitiveField
        } else if self.application_excluded(application) {
            RefusalReason::ExcludedApplication
        } else if !self.backend.supports_selection() {
            RefusalReason::Unsupported
        } else {
            return None;
        };
        Some(SelectionRefused::new(reason))
    }

    /// Read the selection, change it and type the result over it; the log gets lengths, never the text.
    pub fn run_selection_command(&mut self, command: SelectionCommand) {
        self.selection_command(command, false, false);
    }

    /// `hotkeys.selection_snippet`: the selected text, read as the other commands read it, becomes an abbreviation named
    /// by its first letters (`chosen_trigger`); the windows say so at the caret with the other names it may have
    /// (`AddedSnippet`). The text is left as it is, line breaks and all: nothing is typed over it. The message that says
    /// why it was not added, or None when it was.
    fn add_selected_snippet(&self, selected: &str) -> Option<String> {
        let text = selected_snippet_text(selected);
        if text.is_empty() {
            return Some(refusal_message(RefusalReason::NoSelection));
        }
        let names = proposed_triggers(&text);
        let store = self.snippets.clone();
        let saved = chosen_trigger(&names, |name| store.has(name), |name| self.models.iter().any(|model| model.is_known(name)))
            .ok_or_else(|| SNIPPET_UNNAMED.to_owned())
            .and_then(|name| store.save(None, &name, &text).map_err(|error| error.to_string()));
        match saved {
            Ok(snippet) => {
                let added = AddedSnippet::new(&snippet, names, store);
                for callback in self.shared.snippet_added_callbacks() {
                    callback(&added);
                }
                None
            }
            Err(message) => Some(message),
        }
    }

    /// A press of the conversion hotkey with no word to convert that is for the selection (`schedule_selection_or_switch`):
    /// the selection is converted as the selection hotkey of the layout converts it, read only as the program reports it
    /// with `reported`. With nothing selected, or where the selection cannot be read, it does what the conversion hotkey
    /// does with nothing to convert.
    fn convert_selection_or_switch(&mut self, trigger_keycode: i64, reported: bool) {
        if !self.selection_command(SelectionCommand::Layout, true, reported) {
            self.switch_layout_only(trigger_keycode);
        }
    }

    /// `run_selection_command`; with `or_else`, a refusal that found no selection or could not tell
    /// (`leaves_selection_unknown`) is left to the caller, who does something else: false then. With `reported` the
    /// selection is read only as the program reports it (`InputBackend::read_reported_selection`).
    fn selection_command(&mut self, command: SelectionCommand, or_else: bool, reported: bool) -> bool {
        let started = self.monotonic();
        let application = self.backend.active_application();
        let focus = self.backend.focused_window();
        if let Some(refusal) = self.selection_refusal(&application, focus.is_some_and(|focus| focus.own)) {
            let mut fields = Map::new();
            fields.insert("reason".into(), json!(refusal.reason.as_str()));
            fields.insert("application".into(), json!(application));
            let handed_back = or_else && leaves_selection_unknown(refusal.reason);
            if or_else {
                // Only a press of the conversion hotkey or a double tap hands a refusal back: the records of the selection
                // hotkeys stay as they were.
                fields.insert("handed_back".into(), json!(handed_back));
            }
            self.log_selection(command, "refused", started, fields);
            if !handed_back {
                self.report_selection_outcome(refusal_message(refusal.reason));
            }
            return !handed_back;
        }
        let backend = self.backend.clone();
        let mut selected: Option<SelectedText> = None;
        let mut plan = SelectionPlan { replacement: String::new(), source_group: None, target_group: None };
        let mut reselected = false;
        // Whether the selection was being written over: a failure before that changed nothing in the text.
        let mut replacing = false;
        let hold = backend.try_hold_input();
        let hold_failed = hold.is_err();
        let mut outcome: Result<(), SelectionError> = (|| {
            hold.map_err(SelectionError::Failed)?;
            let window = focus.map_or(0, |focus| focus.window);
            selected = Some(if reported {
                backend.read_reported_selection(&application, window).map(|reported| reported.selected)
            } else {
                backend.read_selection(&application, window)
            }?);
            if command == SelectionCommand::Snippet {
                // Kept as it is: nothing to plan or to type.
                return Ok(());
            }
            let text = checked_selection(&selected.as_ref().expect("just read").text)?.to_owned();
            let group = backend.current_group().map_err(SelectionError::Failed)?;
            plan = plan_selection(command, &text, i64::from(group), &self.layout_names())?;
            if plan.changes(&text) {
                let read = selected.as_ref().expect("just read");
                replacing = true;
                reselected = backend.replace_selection(read, &plan.replacement, plan.target_group.map(ks_cast::To::to::<i32>))?;
            }
            Ok(())
        })();
        if !hold_failed
            && let Err(error) = backend.release_input()
        {
            outcome = Err(SelectionError::Failed(error));
        }
        match outcome {
            Err(SelectionError::Refused(error)) => {
                let mut fields = lengths(selected.as_ref(), &plan);
                fields.insert("reason".into(), json!(error.reason.as_str()));
                fields.insert("application".into(), json!(application));
                let handed_back = or_else && leaves_selection_unknown(error.reason);
                if or_else {
                    fields.insert("handed_back".into(), json!(handed_back));
                }
                self.log_selection(command, "refused", started, fields);
                if !handed_back {
                    self.report_selection_outcome(refusal_message(error.reason));
                }
                return !handed_back;
            }
            Err(SelectionError::Failed(error)) => {
                // Nothing was written yet: a press with something else to do does it, and switches the layout (its own
                // event in the log), as with a selection that cannot be read.
                let handed_back = or_else && !replacing;
                if !handed_back {
                    // The type names the failure for the log; the message, which names the step, goes to the status line.
                    self.note_unconfirmed_switch(&error);
                    self.clear_word(None, "selection_failed");
                }
                let mut fields = lengths(selected.as_ref(), &plan);
                // The type names the failure for the log.
                let name = if matches!(error, ks_backend::BackendError::LayoutSwitchUnconfirmed { .. }) { "LayoutSwitchUnconfirmed" } else { "BackendError" };
                fields.insert("error".into(), json!(name));
                fields.insert("application".into(), json!(application));
                self.log_selection(command, "failed", started, fields);
                if handed_back {
                    return false;
                }
                self.shared.update(Update { last_error: Some(error.to_string()), ..Update::default() });
                let message = if command == SelectionCommand::Snippet { SNIPPET_UNREAD } else { "Ошибка замены выделения · проверьте текст в приложении" };
                self.report_selection_outcome(message.to_owned());
                return true;
            }
            Ok(()) => {}
        }
        let refused = (command == SelectionCommand::Snippet).then(|| self.add_selected_snippet(selected.as_ref().map_or("", |selected| &selected.text)));
        let changed = refused.is_none() && selected.as_ref().is_some_and(|selected| plan.changes(&selected.text));
        if changed {
            // The text around the caret is no longer what the engine saw typed.
            self.clear_word(None, "selection_replaced");
        }
        if changed && let Some(target) = plan.target_group {
            // As Pause with no word to convert: the layout is the user's explicit choice and protects the next word.
            self.note_engine_switch(target);
            let protects = self.flag("detection.respect_manual_layout", true);
            self.manual_layout_group = protects.then_some(target);
            self.manual_layout_observed_at = Some(self.monotonic());
            "selection_layout".clone_into(&mut self.manual_layout_source);
            self.manual_layout_word = false;
            self.shared.update(Update { current_group: Some(target), ..Update::default() });
        }
        let mut fields = lengths(selected.as_ref(), &plan);
        fields.insert("application".into(), json!(application));
        fields.insert("reselected".into(), json!(reselected));
        let outcome = match &refused {
            Some(Some(_)) => "refused",
            Some(None) => "applied",
            None if changed => "applied",
            None => "unchanged",
        };
        self.log_selection(command, outcome, started, fields);
        if let Some(Some(message)) = refused {
            self.report_selection_outcome(message);
            return true;
        }
        let changed = changed || refused.is_some();
        self.shared.update(Update {
            last_action: Some(if changed { command.title().to_owned() } else { "Выделение не изменилось".to_owned() }),
            last_error: Some(String::new()),
            ..Update::default()
        });
        true
    }

    /// A selection hotkey that could not do its work says why where the user is looking, not only on the status line.
    fn report_selection_outcome(&self, message: String) {
        self.shared.update(Update { last_action: Some(message.clone()), ..Update::default() });
        for callback in self.shared.selection_notice_callbacks() {
            callback(&message);
        }
    }

    fn layout_names(&self) -> Vec<String> {
        let names: Vec<String> = self.settings.with_value("detection.layouts", |names| match names {
            Some(Value::Array(items)) => items.iter().map(|item| item.as_str().map_or_else(|| item.to_string(), str::to_owned)).collect(),
            _ => vec!["us".to_owned(), "ru".to_owned()],
        });
        names.into_iter().take(self.models.len()).collect()
    }

    fn log_selection(&self, command: SelectionCommand, outcome: &str, started: f64, fields: Map<String, Value>) {
        if !self.shared.technical_logging() {
            return;
        }
        let mut payload = Map::new();
        payload.insert("schema".into(), json!(1));
        payload.insert("event".into(), json!("selection_command"));
        payload.insert("command".into(), json!(command.as_str()));
        payload.insert("outcome".into(), json!(outcome));
        payload.insert("elapsed_ms".into(), json!(ms(self.monotonic() - started)));
        payload.extend(fields);
        self.shared.emit_technical(payload);
    }
}
