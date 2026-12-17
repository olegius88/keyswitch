//! One combination for the conversion hotkey and the hotkey of the selection's layout. A press converts the last word, as
//! the conversion hotkey does, and with no word to convert, the selection, as the selection's hotkey does; with nothing
//! selected, or a selection that cannot be read, it switches the layout, as the conversion hotkey does with nothing to
//! convert. That is the choice a double tap of the layout switch key makes (`shift_keys.rs`).
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::{Arc, Mutex};

use ks_backend::KeyEvent;
use ks_backend::constants::{ALT_MASK, CONTROL_MASK, SHIFT_MASK};
use ks_config::constants::{
    DETECTION_CORRECT_ON_PAUSE, DETECTION_EARLY_SWITCH, DIAGNOSTICS_TECHNICAL_LOGGING, ENABLED, HOTKEYS_CONVERT_LAST, HOTKEYS_SELECTION_LAYOUT,
    SELECTION_COMMAND_MAX_CHARACTERS,
};
use ks_engine::constants::{DOUBLE_CONVERT_PRESS_WINDOW_SECONDS, MANUAL_RELEASE_TIMEOUT_SECONDS};
use ks_engine::engine::Hotkey;
use ks_replay::harness::{Bundle, KEYS, PAUSE_KEYCODE, Session};

const CONTROL_KEYCODE: u32 = 37;
const ALT_KEYCODE: u32 = 64;
const K_KEYCODE: u32 = 45;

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

fn pause(session: &mut Session) {
    let group = session.backend.group();
    session.tap(KeyEvent { pressed: true, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), characters: vec![String::new(), String::new()], group, ..KeyEvent::default() });
}

/// A key of Ctrl+Alt+K going down or up, with the modifiers held as `state` says.
fn key(session: &mut Session, name: &str, keycode: u32, pressed: bool, state: u32) {
    let group = session.backend.group();
    session.handle(KeyEvent { pressed, keycode, key_name: name.to_owned(), characters: vec![String::new(), String::new()], group, state, ..KeyEvent::default() });
}

/// A field in EN whose conversion hotkey is Pause and whose hotkey of the selection's layout is `selection`, the early
/// switch and the correction at a pause off, so that only the keys convert here. The notices of the selection commands go
/// to `notices`.
fn session(bundle: &mut Bundle, selection: &str, notices: &Arc<Mutex<Vec<String>>>) -> Session {
    let session = bundle.session("firefox", 0, Vec::new());
    let settings = &session.core.settings;
    for (key, on) in [(DETECTION_EARLY_SWITCH, false), (DETECTION_CORRECT_ON_PAUSE, false), (DIAGNOSTICS_TECHNICAL_LOGGING, true)] {
        settings.write(key, on, false).expect("in memory");
    }
    for (key, hotkey) in [(HOTKEYS_CONVERT_LAST, "Pause"), (HOTKEYS_SELECTION_LAYOUT, selection)] {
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

#[test]
fn one_combination_converts_the_word_and_with_none_the_selection() {
    let mut bundle = Bundle::load(None);
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    // A word typed: the word is converted, whatever the window says is selected (an address bar completing the word).
    let mut typed = session(&mut bundle, "Pause", &notices);
    typed.backend.set_selection(Some("tn.ru"));
    type_keys(&mut typed, "ghbdtn");
    pause(&mut typed);
    typed.idle(0.05);
    assert_eq!((text(&typed), typed.backend.selection().as_deref(), typed.backend.group()), ("привет".to_owned(), Some("tn.ru"), 1));
    bundle.give_back(typed);
    // Selected after a click, which lets the typed word go: the selection is converted, as Shift+Pause converts it, and the
    // text typed before stays as it was.
    let mut selected = session(&mut bundle, "Pause", &notices);
    type_keys(&mut selected, "hello");
    selected.pointer();
    selected.backend.set_selection(Some("ghbdtn"));
    // Copied where the program does not report it, as Shift+Pause copies it.
    selected.backend.set_selection_unreported(true);
    pause(&mut selected);
    selected.idle(0.05);
    assert_eq!((selected.backend.selection().as_deref(), selected.backend.group(), text(&selected)), (Some("привет"), 1, "hello".to_owned()));
    // The result stays selected, and the next press converts it back, however soon: no rule is offered for a selection.
    pause(&mut selected);
    selected.idle(0.05);
    assert_eq!((selected.backend.selection().as_deref(), selected.backend.group()), (Some("ghbdtn"), 0));
    selected.idle(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    pause(&mut selected);
    selected.idle(0.05);
    assert_eq!((selected.backend.selection().as_deref(), selected.backend.group()), (Some("привет"), 1));
    assert!(selected.core.shared.learning_prompt().is_none());
    bundle.give_back(selected);
    // The selection has a key of its own: Pause with no word converts only a selection the program reports
    // (`pause_selection.rs`), and one it does not report is left to Shift+Pause, which copies it; Pause switches the layout.
    let mut apart = session(&mut bundle, "Shift+Pause", &notices);
    apart.pointer();
    apart.backend.set_selection(Some("ghbdtn"));
    apart.backend.set_selection_unreported(true);
    pause(&mut apart);
    apart.idle(0.05);
    assert_eq!((apart.backend.selection().as_deref(), apart.backend.group()), (Some("ghbdtn"), 1));
    bundle.give_back(apart);
    assert!(notices.lock().unwrap().is_empty(), "{notices:?}");
    bundle.clean();
}

/// Pause pressed once, or twice within the window of a double press, in a field where nothing is typed and `selected` is
/// selected, the selection's hotkey `selection`: the layout, the selection and whether a rule is offered.
fn pressed_with_nothing_typed(bundle: &mut Bundle, selection: &str, selected: Option<&str>, twice: bool, paused: bool) -> (i32, Option<String>, bool) {
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut field = session(bundle, selection, &notices);
    field.core.settings.write(ENABLED, !paused, false).expect("in memory");
    field.backend.set_selection(selected);
    pause(&mut field);
    if twice {
        field.advance(0.1);
        pause(&mut field);
    }
    field.idle(0.05);
    let outcome = (field.backend.group(), field.backend.selection(), field.core.shared.learning_prompt().is_some());
    assert!(notices.lock().unwrap().is_empty(), "{notices:?}");
    bundle.give_back(field);
    outcome
}

#[test]
fn with_nothing_to_convert_the_combination_does_what_pause_does() {
    let mut bundle = Bundle::load(None);
    // Nothing selected: the layout switches, and a second press at once switches it back and offers a rule, as Pause does.
    for twice in [false, true] {
        let by_pause = pressed_with_nothing_typed(&mut bundle, "Shift+Pause", None, twice, false);
        assert_eq!(by_pause, (if twice { 0 } else { 1 }, None, twice), "twice {twice}");
        assert_eq!(pressed_with_nothing_typed(&mut bundle, "Pause", None, twice, false), by_pause, "twice {twice}");
    }
    // A selection not read (KeySwitch paused): the same, and the selection stays as it was.
    let by_pause = pressed_with_nothing_typed(&mut bundle, "Shift+Pause", Some("ghbdtn"), false, true);
    assert_eq!(by_pause, (1, Some("ghbdtn".to_owned()), false));
    assert_eq!(pressed_with_nothing_typed(&mut bundle, "Pause", Some("ghbdtn"), false, true), by_pause);
    // A selection Shift+Pause refuses (too long): refused the same way, said where the person looks, the layout as it was.
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut long = session(&mut bundle, "Pause", &notices);
    let too_long = "a".repeat(SELECTION_COMMAND_MAX_CHARACTERS + 1);
    long.backend.set_selection(Some(&too_long));
    pause(&mut long);
    long.idle(0.05);
    assert_eq!((long.backend.group(), long.backend.selection() == Some(too_long)), (0, true));
    assert_eq!(notices.lock().unwrap().as_slice(), ["Выделение не изменено: предел — 1000 символов"]);
    bundle.give_back(long);
    bundle.clean();
}

#[test]
fn hotkeys_fire_together_on_the_same_modifiers_and_a_key_of_one_name() {
    let fires_with = |one: &str, other: &str| Hotkey::new(one).fires_with(&Hotkey::new(other));
    assert!(fires_with("Pause", "pause") && fires_with("Ctrl+Alt+K", "alt+ctrl+k"));
    // A Pause hotkey fires on a key named Break as well, and so does a Break hotkey.
    assert!(fires_with("Pause", "Break") && fires_with("Break", "Pause"));
    assert!(!fires_with("Pause", "Shift+Pause") && !fires_with("Ctrl+Alt+K", "Ctrl+Alt+L"));
    // A hotkey with no key fires on nothing.
    assert!(!fires_with("Ctrl", "Ctrl") && !fires_with("Ctrl+K", "Ctrl"));
}

#[test]
fn a_combination_with_modifiers_converts_once_its_keys_are_up() {
    let mut bundle = Bundle::load(None);
    let notices: Arc<Mutex<Vec<String>>> = Arc::default();
    let chord = CONTROL_MASK | ALT_MASK;
    let mut field = session(&mut bundle, "Ctrl+Alt+K", &notices);
    field.core.settings.write(HOTKEYS_CONVERT_LAST, "Ctrl+Alt+K".to_owned(), false).expect("in memory");
    field.core.shared.refresh_hook_settings();
    // The word typed is converted, as by the conversion hotkey.
    type_keys(&mut field, "ghbdtn");
    key(&mut field, "Control_L", CONTROL_KEYCODE, true, CONTROL_MASK);
    key(&mut field, "Alt_L", ALT_KEYCODE, true, chord);
    key(&mut field, "k", K_KEYCODE, true, chord);
    key(&mut field, "k", K_KEYCODE, false, chord);
    key(&mut field, "Alt_L", ALT_KEYCODE, false, CONTROL_MASK);
    key(&mut field, "Control_L", CONTROL_KEYCODE, false, 0);
    field.idle(0.05);
    assert_eq!((text(&field), field.backend.group()), ("привет".to_owned(), 1));
    // A selection after a click: nothing is typed over it while Ctrl and Alt are down, and it is converted once they are up.
    field.idle(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    field.pointer();
    field.backend.set_selection(Some("руддщ"));
    key(&mut field, "Control_L", CONTROL_KEYCODE, true, CONTROL_MASK);
    key(&mut field, "Alt_L", ALT_KEYCODE, true, chord);
    key(&mut field, "k", K_KEYCODE, true, chord);
    key(&mut field, "k", K_KEYCODE, false, chord);
    key(&mut field, "Alt_L", ALT_KEYCODE, false, CONTROL_MASK);
    field.idle(0.05);
    assert_eq!(field.backend.selection().as_deref(), Some("руддщ"));
    key(&mut field, "Control_L", CONTROL_KEYCODE, false, 0);
    field.idle(0.05);
    assert_eq!((field.backend.selection().as_deref(), field.backend.group(), text(&field)), (Some("hello"), 0, "привет".to_owned()));
    // Keys whose release never comes: nothing is typed, and the notice says why.
    field.idle(DOUBLE_CONVERT_PRESS_WINDOW_SECONDS + 0.1);
    key(&mut field, "Control_L", CONTROL_KEYCODE, true, CONTROL_MASK);
    key(&mut field, "Alt_L", ALT_KEYCODE, true, chord);
    key(&mut field, "k", K_KEYCODE, true, chord);
    field.idle(MANUAL_RELEASE_TIMEOUT_SECONDS + 0.1);
    key(&mut field, "k", K_KEYCODE, false, chord);
    key(&mut field, "Alt_L", ALT_KEYCODE, false, CONTROL_MASK);
    key(&mut field, "Control_L", CONTROL_KEYCODE, false, 0);
    field.idle(0.05);
    assert_eq!((field.backend.selection().as_deref(), field.backend.group()), (Some("hello"), 0));
    assert_eq!(notices.lock().unwrap().as_slice(), ["Выделение не изменено: не получено отпускание клавиш"]);
    bundle.give_back(field);
    bundle.clean();
}
