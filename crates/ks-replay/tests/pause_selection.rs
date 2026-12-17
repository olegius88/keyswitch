//! Pause, and the key that does what it does (`detection.convert_last_key`), with no word to convert: a selection the
//! program reports is converted, as Shift+Pause converts it; with none, the layout switches at once, as it did before.
//! The selection is read only as the program reports it, never copied (`InputBackend::read_reported_selection`), so a
//! press with nothing selected costs no wait for a copy, and a program that does not report its selection gets the
//! switch it always got. A word typed is converted whatever is selected. The selection is looked at only after the
//! person selected something (Shift with an arrow, Ctrl+A, the pointer), and the whole text of a field after a single
//! click is the field's own doing (an address bar): neither is converted.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::{Arc, Mutex};

use ks_backend::constants::{CONTROL_MASK, SHIFT_MASK, SUPER_MASK};
use ks_backend::{KeyEvent, RefusalReason};
use ks_config::constants::{
    DETECTION_CONVERT_LAST_KEY, DETECTION_CORRECT_ON_PAUSE, DETECTION_DOUBLE_TAP_CONVERTS, DETECTION_EARLY_SWITCH, DETECTION_LAYOUT_SWITCH_KEY,
    DIAGNOSTICS_TECHNICAL_LOGGING, HOTKEYS_CONVERT_LAST, HOTKEYS_SELECTION_LAYOUT,
};
use ks_engine::constants::DOUBLE_CONVERT_PRESS_WINDOW_SECONDS;
use ks_replay::harness::{Bundle, KEYS, PAUSE_KEYCODE, Session};

const CONVERT_KEY: &str = "Control_R";
const CONVERT_KEYCODE: u32 = 105;
const SWITCH_KEY: &str = "Shift_L";
const SWITCH_KEYCODE: u32 = 50;

fn type_keys(session: &mut Session, english: &str) {
    for character in english.chars() {
        let key = KEYS.iter().find(|key| key.characters[0] == character).expect("a key of the US layout");
        let group = session.backend.group();
        let strings = key.strings();
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: character.to_string(),
            character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
            characters: strings,
            group,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        });
    }
}

fn pause_key(session: &Session, pressed: bool) -> KeyEvent {
    let group = session.backend.group();
    KeyEvent { pressed, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), characters: vec![String::new(), String::new()], group, ..KeyEvent::default() }
}

fn pause(session: &mut Session) {
    let press = pause_key(session, true);
    session.tap(press);
}

/// Shift+Left: the person selects a character.
fn select_by_keys(session: &mut Session) {
    let group = session.backend.group();
    session.tap(KeyEvent { pressed: true, keycode: 113, key_name: "Left".to_owned(), characters: vec![String::new(), String::new()], group, state: SHIFT_MASK, ..KeyEvent::default() });
}

/// The key A with the modifiers `state` (Ctrl+A, Cmd+A), named by its letter of the layout in use, as X11 names it.
fn press_a(session: &mut Session, state: u32) {
    let group = session.backend.group();
    let characters = vec!["a".to_owned(), "ф".to_owned()];
    let key_name = if group == 0 { "a" } else { "Cyrillic_ef" }.to_owned();
    session.tap(KeyEvent { pressed: true, keycode: 38, key_name, characters, group, state, ..KeyEvent::default() });
}

fn select_all(session: &mut Session) {
    press_a(session, CONTROL_MASK);
}

/// Shift+Pause, the selection's layout.
fn shift_pause(session: &mut Session) {
    let press = KeyEvent { state: SHIFT_MASK, ..pause_key(session, true) };
    session.tap(press);
}

/// A modifier pressed and released alone.
fn tap_alone(session: &mut Session, name: &str, keycode: u32) {
    let group = session.backend.group();
    let key = KeyEvent { pressed: true, keycode, key_name: name.to_owned(), characters: vec![String::new(), String::new()], group, ..KeyEvent::default() };
    session.handle(key.clone());
    session.advance(0.08);
    session.handle(KeyEvent { pressed: false, ..key });
    session.idle(0.0);
}

/// A field in EN whose conversion hotkey is Pause and whose selection's layout is Shift+Pause, the early switch and the
/// correction at a pause off, so that only the keys convert here. The notices of the selection commands go to `notices`.
fn session(bundle: &mut Bundle, notices: &Arc<Mutex<Vec<String>>>) -> Session {
    let session = bundle.session("firefox", 0, Vec::new());
    let settings = &session.core.settings;
    for (key, on) in [(DETECTION_EARLY_SWITCH, false), (DETECTION_CORRECT_ON_PAUSE, false), (DIAGNOSTICS_TECHNICAL_LOGGING, true)] {
        settings.write(key, on, false).expect("in memory");
    }
    for (key, hotkey) in [(HOTKEYS_CONVERT_LAST, "Pause"), (HOTKEYS_SELECTION_LAYOUT, "Shift+Pause")] {
        settings.write(key, hotkey.to_owned(), false).expect("in memory");
    }
    session.core.shared.refresh_hook_settings();
    let sink = notices.clone();
    session.core.shared.subscribe_selection_notices(Arc::new(move |notice: &str| sink.lock().unwrap().push(notice.to_owned())));
    session
}

fn text(session: &Session) -> String {
    session.backend.text().iter().collect()
}

/// The selection and the layout.
fn selection(session: &Session) -> (Option<String>, i32) {
    (session.backend.selection(), session.backend.group())
}

#[test]
fn pause_converts_a_selection_the_program_reports_when_no_word_is_typed() {
    let mut bundle = Bundle::load(None);
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    // Selected after a click, which lets the typed word go: the selection is converted, and the text typed before stays.
    let mut selected = session(&mut bundle, &notices);
    type_keys(&mut selected, "hello");
    selected.pointer();
    selected.backend.set_selection(Some("ghbdtn"));
    pause(&mut selected);
    selected.idle(0.05);
    assert_eq!((selection(&selected), text(&selected)), ((Some("привет".to_owned()), 1), "hello".to_owned()));
    // The result stays selected, and the next press converts it back, however soon: no rule is offered for a selection.
    pause(&mut selected);
    selected.idle(0.05);
    assert_eq!(selection(&selected), (Some("ghbdtn".to_owned()), 0));
    selected.idle(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    pause(&mut selected);
    selected.idle(0.05);
    assert_eq!(selection(&selected), (Some("привет".to_owned()), 1));
    assert!(selected.core.shared.learning_prompt().is_none());
    bundle.give_back(selected);
    // A word typed: the word is converted, whatever the window says is selected (an address bar completing the word).
    let mut typed = session(&mut bundle, &notices);
    typed.backend.set_selection(Some("tn.ru"));
    type_keys(&mut typed, "ghbdtn");
    pause(&mut typed);
    typed.idle(0.05);
    assert_eq!((text(&typed), selection(&typed)), ("привет".to_owned(), (Some("tn.ru".to_owned()), 1)));
    bundle.give_back(typed);
    assert!(notices.lock().unwrap().is_empty(), "{notices:?}");
    bundle.clean();
}

/// Pause with nothing typed in a field where `selected` is selected with Shift+Left and its read is answered as `setup`
/// says: the selection, the layout and the notices.
fn pressed_with_nothing_typed(bundle: &mut Bundle, selected: Option<&str>, setup: fn(&Session)) -> ((Option<String>, i32), Vec<String>) {
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut field = session(bundle, &notices);
    select_by_keys(&mut field);
    field.backend.set_selection(selected);
    setup(&field);
    pause(&mut field);
    field.idle(0.05);
    let outcome = (selection(&field), notices.lock().unwrap().clone());
    bundle.give_back(field);
    outcome
}

#[test]
fn pause_switches_the_layout_as_before_where_no_selection_is_reported() {
    let mut bundle = Bundle::load(None);
    let switched = |selected: Option<&str>| ((selected.map(str::to_owned), 1), Vec::<String>::new());
    // Nothing selected.
    assert_eq!(pressed_with_nothing_typed(&mut bundle, None, |_| {}), switched(None));
    // A program that does not report its selection (Chrome on macOS): only a copy would read it, and nothing is copied.
    assert_eq!(pressed_with_nothing_typed(&mut bundle, Some("ghbdtn"), |field| field.backend.set_selection_unreported(true)), switched(Some("ghbdtn")));
    // Text that cannot be edited (a page, the output of a terminal), a terminal, a read that fails: the switch, no notice.
    let setups: [fn(&Session); 3] = [
        |field| field.backend.set_selection_refusal(Some(RefusalReason::ReadOnly)),
        |field| field.backend.set_selection_refusal(Some(RefusalReason::Terminal)),
        |field| field.backend.set_selection_read_fails(true),
    ];
    for setup in setups {
        assert_eq!(pressed_with_nothing_typed(&mut bundle, Some("ghbdtn"), setup), switched(Some("ghbdtn")));
    }
    // A selection that is there and cannot be converted (several at once) is the press's: refused as Shift+Pause refuses
    // it, said where the person looks, and the layout stays.
    let (several, notices) =
        pressed_with_nothing_typed(&mut bundle, Some("ghbdtn"), |field| field.backend.set_selection_refusal(Some(RefusalReason::MultipleSelection)));
    assert_eq!((several, notices.len()), ((Some("ghbdtn".to_owned()), 0), 1));
    bundle.clean();
}

#[test]
fn a_selection_the_person_did_not_make_is_left_to_the_switch() {
    let mut bundle = Bundle::load(None);
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    // Selected with no key or click of the person's (a field that selects its text as it takes the focus): the switch.
    let mut field = session(&mut bundle, &notices);
    field.backend.set_selection(Some("ghbdtn"));
    pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("ghbdtn".to_owned()), 1));
    bundle.give_back(field);
    // Selected, then a key that edits or moves the caret: what was selected is no longer the person's concern.
    let mut field = session(&mut bundle, &notices);
    select_by_keys(&mut field);
    field.backend.set_selection(Some("ghbdtn"));
    field.tap_named("Escape");
    pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("ghbdtn".to_owned()), 1));
    bundle.give_back(field);
    // Selected, then a shortcut that is no selecting one (Ctrl+Shift+A).
    let mut field = session(&mut bundle, &notices);
    select_by_keys(&mut field);
    field.backend.set_selection(Some("ghbdtn"));
    press_a(&mut field, CONTROL_MASK | SHIFT_MASK);
    pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("ghbdtn".to_owned()), 1));
    bundle.give_back(field);
    // Selected in KeySwitch's own window: the window's keys are its own.
    let mut field = session(&mut bundle, &notices);
    select_by_keys(&mut field);
    field.backend.set_selection(Some("ghbdtn"));
    field.backend.set_own(true);
    pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("ghbdtn".to_owned()), 1));
    bundle.give_back(field);
    // One click on a field that selects its whole text as it takes the focus (an address bar): the field's doing. So is
    // a click a while after another, which is no double click.
    let mut field = session(&mut bundle, &notices);
    type_keys(&mut field, "ghbdtn");
    field.idle(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    field.pointer();
    field.advance(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    field.pointer();
    field.backend.set_selection(Some("ghbdtn"));
    pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("ghbdtn".to_owned()), 1));
    // Ctrl+A in the other layout then, or a double click, selects it all on purpose: it is converted.
    select_all(&mut field);
    pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("привет".to_owned()), 1));
    field.idle(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    field.tap_named("Escape");
    field.backend.set_selection(Some("привет"));
    field.pointer();
    field.pointer();
    pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("ghbdtn".to_owned()), 0));
    // Cmd+A on a Mac selects it on purpose too.
    field.idle(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    field.tap_named("Escape");
    field.pointer();
    press_a(&mut field, SUPER_MASK);
    pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("привет".to_owned()), 1));
    bundle.give_back(field);
    assert!(notices.lock().unwrap().is_empty(), "{notices:?}");
    bundle.clean();
}

/// Pause held down over a selection made with Shift+Left, `meanwhile` done to the field before it comes up: the selection,
/// the layout and whether nothing was said.
fn held_over_a_selection(bundle: &mut Bundle, meanwhile: fn(&mut Session)) -> ((Option<String>, i32), bool) {
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut field = session(bundle, &notices);
    select_by_keys(&mut field);
    field.backend.set_selection(Some("ghbdtn"));
    let press = pause_key(&field, true);
    field.handle(press);
    // Nothing is typed over the selection while Pause is down.
    assert_eq!(selection(&field), (Some("ghbdtn".to_owned()), 0));
    meanwhile(&mut field);
    field.advance(0.05);
    let release = pause_key(&field, false);
    field.handle(release);
    field.idle(0.05);
    let outcome = (selection(&field), notices.lock().unwrap().is_empty());
    bundle.give_back(field);
    outcome
}

#[test]
fn a_selection_gone_before_pause_comes_up_leaves_the_switch() {
    let mut bundle = Bundle::load(None);
    // Gone, or no longer read: the layout switches, and nothing is said.
    assert_eq!(held_over_a_selection(&mut bundle, |field| field.backend.set_selection(None)), ((None, 1), true));
    assert_eq!(held_over_a_selection(&mut bundle, |field| field.backend.set_selection_read_fails(true)), ((Some("ghbdtn".to_owned()), 1), true));
    // Pause held repeats its press: still one conversion when it comes up.
    let repeated = held_over_a_selection(&mut bundle, |field| {
        let again = pause_key(field, true);
        field.handle(again);
    });
    assert_eq!(repeated, ((Some("привет".to_owned()), 1), true));
    bundle.clean();
}

#[test]
fn shift_pause_between_leaves_pause_the_selection() {
    let mut bundle = Bundle::load(None);
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut field = session(&mut bundle, &notices);
    select_by_keys(&mut field);
    field.backend.set_selection(Some("ghbdtn"));
    shift_pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("привет".to_owned()), 1));
    pause(&mut field);
    field.idle(0.05);
    assert_eq!(selection(&field), (Some("ghbdtn".to_owned()), 0));
    assert!(notices.lock().unwrap().is_empty(), "{notices:?}");
    bundle.give_back(field);
    bundle.clean();
}

#[test]
fn a_write_that_fails_over_the_selection_is_an_error_and_no_switch() {
    let mut bundle = Bundle::load(None);
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut field = session(&mut bundle, &notices);
    select_by_keys(&mut field);
    field.backend.set_selection(Some("ghbdtn"));
    field.backend.set_selection_write_fails(true);
    pause(&mut field);
    field.idle(0.05);
    // The selection may be changed in part: the person is told to look at it, and the layout stays.
    assert_eq!((selection(&field), notices.lock().unwrap().len()), ((Some("ghbdtn".to_owned()), 0), 1));
    bundle.give_back(field);
    bundle.clean();
}

#[test]
fn the_conversion_key_converts_the_selection_as_pause_does() {
    let mut bundle = Bundle::load(None);
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut field = session(&mut bundle, &notices);
    field.core.settings.write(DETECTION_CONVERT_LAST_KEY, CONVERT_KEY.to_owned(), false).expect("in memory");
    // A word typed: the word.
    type_keys(&mut field, "ghbdtn");
    tap_alone(&mut field, CONVERT_KEY, CONVERT_KEYCODE);
    assert_eq!(text(&field), "привет");
    // A selection after a click: the selection.
    field.idle(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    field.pointer();
    field.backend.set_selection(Some("руддщ"));
    tap_alone(&mut field, CONVERT_KEY, CONVERT_KEYCODE);
    assert_eq!((selection(&field), text(&field)), ((Some("hello".to_owned()), 0), "привет".to_owned()));
    // Nothing selected: the layout switches.
    field.idle(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    field.backend.set_selection(None);
    tap_alone(&mut field, CONVERT_KEY, CONVERT_KEYCODE);
    assert_eq!(selection(&field), (None, 1));
    assert!(notices.lock().unwrap().is_empty(), "{notices:?}");
    bundle.give_back(field);
    bundle.clean();
}

#[test]
fn a_double_tap_on_text_that_cannot_be_edited_switches_the_layout() {
    let mut bundle = Bundle::load(None);
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut field = session(&mut bundle, &notices);
    field.core.settings.write(DETECTION_LAYOUT_SWITCH_KEY, SWITCH_KEY.to_owned(), false).expect("in memory");
    field.core.settings.write(DETECTION_DOUBLE_TAP_CONVERTS, true, false).expect("in memory");
    // A line selected in a terminal: the double tap does what Pause does with nothing to convert, and says nothing.
    field.backend.set_selection(Some("ghbdtn"));
    field.backend.set_selection_refusal(Some(RefusalReason::ReadOnly));
    tap_alone(&mut field, SWITCH_KEY, SWITCH_KEYCODE);
    field.advance(0.1);
    tap_alone(&mut field, SWITCH_KEY, SWITCH_KEYCODE);
    field.idle(0.05);
    assert_eq!((selection(&field), notices.lock().unwrap().is_empty()), ((Some("ghbdtn".to_owned()), 1), true));
    bundle.give_back(field);
    bundle.clean();
}
