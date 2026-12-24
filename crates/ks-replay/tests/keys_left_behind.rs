//! Keys the engine still holds when the text they stand in has changed: signs before a word that is over, letters of an
//! abbreviation another program typed into, an Enter pressed before the question it seems to answer. Each of them once
//! reached a later correction, which then erased a character too few or too many.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ks_backend::constants::{CONTROL_MASK, SHIFT_MASK};
use ks_backend::{FieldContext, FieldReader, KeyDisposition, KeyEvent};
use ks_config::constants::{DETECTION_CONTEXT_READ_FIELD, DETECTION_EARLY_SWITCH, ENABLED, GENERAL_SNIPPETS_INSTANT};
use ks_config::learning::RuleAction;
use ks_config::snippets::SnippetStore;
use ks_engine::engine::LearningPrompt;
use ks_replay::harness::{Bundle, CaretReader, KEYS, PAUSE_KEYCODE, Session};

const ENGLISH: i32 = 0;
const RUSSIAN: i32 = 1;
const RETURN_KEYCODE: u32 = 36;

/// The key that types `english` in the US layout, as it types in the layout that is on.
fn key(session: &Session, english: char) -> KeyEvent {
    let key = KEYS.iter().find(|key| key.characters[0] == english).expect("a key of the US layout");
    let group = session.backend.group();
    let strings = key.strings();
    KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: if english == ' ' { "space".to_owned() } else { english.to_string() },
        character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
        characters: strings,
        group,
        state: if key.shift { SHIFT_MASK } else { 0 },
        window: 1,
        ..KeyEvent::default()
    }
}

fn named(session: &Session, name: &str, keycode: u32) -> KeyEvent {
    let characters = vec![String::new(), String::new()];
    KeyEvent { pressed: true, keycode, key_name: name.to_owned(), characters, group: session.backend.group(), window: 1, ..KeyEvent::default() }
}

fn type_keys(session: &mut Session, english: &str) {
    for character in english.chars() {
        let event = key(session, character);
        session.tap(event);
    }
}

fn down(session: &mut Session, event: &KeyEvent) {
    session.advance(0.04);
    session.backend.type_key(event);
    session.handle(event.clone());
}

fn up(session: &mut Session, event: KeyEvent) {
    session.advance(0.02);
    session.handle(KeyEvent { pressed: false, ..event });
}

/// Two keys, the second pressed before the first comes up.
fn together(session: &mut Session, first: char, second: char) {
    let first = key(session, first);
    down(session, &first);
    let second = key(session, second);
    down(session, &second);
    up(session, first);
    up(session, second);
    session.idle(0.3);
}

fn pause(session: &mut Session) {
    let event = named(session, "Pause", PAUSE_KEYCODE);
    session.tap(event);
    session.idle(0.3);
}

fn shown(session: &Session) -> String {
    session.backend.text().into_iter().collect()
}

fn abbreviations(entries: &[(&str, &str)]) -> Arc<SnippetStore> {
    let store = Arc::new(SnippetStore::in_memory());
    for (trigger, text) in entries {
        store.save(None, trigger, text).expect("a valid abbreviation");
    }
    store
}

/// A sign pressed before the space after a word comes up: the correction waits for the space, and the sign stands after
/// it already. It went for nothing, and the correction erased one key too few: `gпривет `, the sign gone.
#[test]
fn a_sign_pressed_before_the_space_comes_up_stands_after_the_corrected_word() {
    let mut bundle = Bundle::load(None);
    for (sign, stands) in [('/', "."), ('@', "\""), ('$', ";"), ('_', "_"), ('2', "2")] {
        let mut session = bundle.session("editor", ENGLISH, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        type_keys(&mut session, "ghbdtn");
        together(&mut session, ' ', sign);
        assert_eq!(shown(&session), format!("привет {stands}"), "{sign}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// The Enter that opens the rule window comes up when the window has the keyboard already, and so may a modifier. The engine
/// kept each of them for a key still down, and the word typed next was not corrected: its correction waits for every key to
/// come up.
#[test]
fn a_key_let_go_over_the_rule_window_is_down_no_more() {
    let mut bundle = Bundle::load(None);
    for (name, keycode) in [("Return", RETURN_KEYCODE), ("Shift_L", 50)] {
        let mut session = bundle.session("editor", ENGLISH, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        let held = named(&session, name, keycode);
        session.handle(held.clone());
        session.core.shared.set_rule_editor_open(true);
        up(&mut session, held);
        session.core.shared.set_rule_editor_open(false);
        assert!(session.core.pressed.is_empty() && session.core.modifier_keycodes.is_empty(), "{name}: every key is up");
        type_keys(&mut session, "ghbdtn ");
        assert_eq!(shown(&session), "привет ", "{name}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A field that shows what was typed two letters late, as an Electron editor on Windows does.
struct LateField {
    field: CaretReader,
}

impl FieldReader for LateField {
    fn read(&self, application: &str, window: i64) -> Option<FieldContext> {
        let mut field = self.field.read(application, window)?;
        field.before.pop();
        field.before.pop();
        Some(field)
    }

    fn status(&self) -> String {
        self.field.status()
    }
}

/// A word settled at a pause takes the signs before it along, converted or not: here its field shows it too late. Kept,
/// the `$` was counted with the word typed next, and Pause erased the letter before that word: `$ghbdt;"привет`.
#[test]
fn a_sign_before_a_word_settled_at_a_pause_is_over_with_it() {
    let mut bundle = Bundle::load(None);
    for (next, expected) in [("@ghbdtn", "$ghbdtn\"привет"), ("?@ghbdtn ", "$ghbdtn,\"привет "), ("/ghbdtn ", "$ghbdtn.привет ")] {
        let mut session = bundle.session("editor", ENGLISH, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        session.core.context_policy.reader = Some(Arc::new(LateField { field: CaretReader { backend: session.backend.clone() } }));
        type_keys(&mut session, "$ghbdtn");
        session.idle(3.0);
        assert_eq!(shown(&session), "$ghbdtn", "the field never showed the word whole");
        type_keys(&mut session, next);
        pause(&mut session);
        assert_eq!(shown(&session), expected, "{next}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A sign typed the same in both layouts between a sign that is not and the word: Pause counts both.
#[test]
fn a_sign_of_both_layouts_before_a_word_is_counted() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("editor", ENGLISH, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    type_keys(&mut session, "ok @!fkmaf");
    pause(&mut session);
    assert_eq!(shown(&session), "ok \"!альфа");
    bundle.give_back(session);
    bundle.clean();
}

/// A key of another program after an abbreviation: what stands before the caret is the abbreviation no more. Taken for one,
/// `->` with an `x` after it had its last two characters erased, and the arrow typed after the `-` left.
#[test]
fn a_key_of_another_program_ends_an_abbreviation() {
    let mut bundle = Bundle::load(None);
    for end in [' ', ','] {
        let mut session = bundle.session("editor", ENGLISH, Vec::new());
        // A field that is read says itself that no abbreviation stands there.
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
        session.core.snippets = abbreviations(&[("->", "→")]);
        type_keys(&mut session, "->");
        let foreign = KeyEvent { foreign: true, ..key(&session, 'x') };
        session.tap(foreign);
        let end = key(&session, end);
        session.tap(end.clone());
        session.idle(0.3);
        assert_eq!(shown(&session), format!("->x{}", end.character));
        bundle.give_back(session);
    }
    bundle.clean();
}

/// Pause pressed before the last key of an abbreviation comes up: the word before it is not what stands before the caret.
/// Converted, `btw ` had as many characters erased from the end of the line as it has, `btиец ` in place of `btw →`.
#[test]
fn pause_right_after_an_abbreviation_leaves_the_word_before_it() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("editor", ENGLISH, Vec::new());
    session.core.settings.write(GENERAL_SNIPPETS_INSTANT, true, false).expect("in memory");
    session.core.snippets = abbreviations(&[("->", "→")]);
    type_keys(&mut session, "btw -");
    let arrow = key(&session, '>');
    down(&mut session, &arrow);
    let convert = named(&session, "Pause", PAUSE_KEYCODE);
    down(&mut session, &convert);
    up(&mut session, arrow);
    up(&mut session, convert);
    session.idle(0.3);
    assert_eq!(shown(&session), "btw →");
    bundle.give_back(session);
    bundle.clean();
}

/// The text of an abbreviation did not go in, for Ctrl was pressed before the last key came up: its letters stay, and the
/// undo of the word before counts every one of them.
#[test]
fn an_undo_past_an_abbreviation_left_as_typed_counts_its_last_key() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("editor", RUSSIAN, Vec::new());
    session.core.settings.write(GENERAL_SNIPPETS_INSTANT, true, false).expect("in memory");
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    session.core.snippets = abbreviations(&[("ps1", "PowerShell")]);
    type_keys(&mut session, "hello ");
    session.idle(0.3);
    assert_eq!(shown(&session), "hello ");
    type_keys(&mut session, "ps");
    let last = key(&session, '1');
    down(&mut session, &last);
    // Ctrl is in the queue already when the engine hears that the key came up.
    let control = named(&session, "Control_L", 37);
    session.core.shared.enqueue(control.clone());
    up(&mut session, last);
    assert!(session.core.shared.get_nowait().is_some(), "the queued key");
    session.handle(control.clone());
    assert_eq!(shown(&session), "hello ps1");
    session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
    up(&mut session, control);
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
    assert_eq!(shown(&session), "руддщ ps1");
    bundle.give_back(session);
    bundle.clean();
}

/// A letter typed between the quote and a paste kept back for it stands before the pasted text: it begins no abbreviation
/// typed after the paste.
#[test]
fn a_letter_typed_before_a_paste_begins_no_abbreviation_after_it() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("Telegram", RUSSIAN, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
    session.core.snippets = abbreviations(&[("так", "Так")]);
    type_keys(&mut session, "@");
    session.idle(0.3);
    assert_eq!(shown(&session), "@");
    session.backend.set_clipboard(Some(" и "));
    let letter = key(&session, 'n');
    down(&mut session, &letter);
    let control = named(&session, "Control_L", 37);
    session.handle(KeyEvent { state: CONTROL_MASK, ..control.clone() });
    up(&mut session, letter);
    let paste = KeyEvent { state: CONTROL_MASK, deferred: true, ..key(&session, 'v') };
    assert_eq!(session.core.shared.consumes_key(&paste), KeyDisposition::Defer, "the quote is not written back yet");
    session.backend.watch_enter(paste.clone());
    session.handle(paste.clone());
    up(&mut session, paste);
    up(&mut session, control);
    session.idle(0.3);
    session.backend.stop_watching_enter();
    type_keys(&mut session, "fr ");
    session.idle(0.3);
    assert_eq!(shown(&session), "\"т и ак ");
    bundle.give_back(session);
    bundle.clean();
}

/// An Enter the hook let through to the window before the question about a rule was shown answers nothing: the window has
/// had it. One the hook kept from the window is the answer.
#[test]
fn an_enter_pressed_before_the_question_is_no_answer_to_it() {
    let mut bundle = Bundle::load(None);
    for (kept, key) in [(false, "Return"), (true, "Return"), (true, "KP_Enter")] {
        let mut session = bundle.session("editor", ENGLISH, Vec::new());
        let asked = Arc::new(AtomicUsize::new(0));
        let counted = asked.clone();
        session.core.shared.subscribe_rule_requests(Arc::new(move |_| {
            counted.fetch_add(1, Ordering::Relaxed);
        }));
        let enter = KeyEvent { timestamp: 77, ..named(&session, key, RETURN_KEYCODE) };
        if !kept {
            // The hook answers for the key first, and the question comes before the engine hears of it. An Enter with
            // nothing typed since the one before goes to the window as it is pressed.
            let _ = session.core.shared.consumes_key(&enter);
            assert_eq!(session.core.shared.consumes_key(&enter), KeyDisposition::Pass);
            session.backend.type_key(&enter);
        }
        session.core.shared.show_learning_prompt(LearningPrompt {
            source_group: 0,
            target_group: 1,
            original: "ok".to_owned(),
            replacement: "щл".to_owned(),
            application: "editor".to_owned(),
            action: RuleAction::Convert,
        });
        if kept {
            assert_eq!(session.core.shared.consumes_key(&enter), KeyDisposition::Consume);
        }
        session.handle(enter.clone());
        up(&mut session, enter);
        assert!(session.core.shared.learning_prompt().is_none(), "the question is closed");
        assert_eq!(asked.load(Ordering::Relaxed), usize::from(kept), "the window of the rule opens for an answer only");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// Automatic switching off, and a password field: Pause converts nothing there, as it does with the switching on.
#[test]
fn a_password_field_is_told_with_the_automatic_switching_off() {
    let mut bundle = Bundle::load(None);
    for enabled in [true, false] {
        let mut session = bundle.session("editor", ENGLISH, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        session.core.settings.write(ENABLED, enabled, false).expect("in memory");
        session.backend.set_sensitive(true);
        type_keys(&mut session, "ghbdtn");
        pause(&mut session);
        assert_eq!(shown(&session), "ghbdtn", "automatic switching {enabled}");
        bundle.give_back(session);
    }
    bundle.clean();
}
