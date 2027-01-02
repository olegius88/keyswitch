//! Caps Lock as the layout switch key (`detection.layout_switch_key`): the hook keeps the press from the window, so that no
//! capitals come on, and the engine switches the layout for that press and for no other. With Shift or another modifier,
//! while the automatic switching is paused, where the key cannot be kept and for a key of another program the key goes on to
//! the system and switches nothing.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::constants::{ALT_MASK, CONTROL_MASK, LOCK_MASK, SHIFT_MASK, SUPER_MASK};
use ks_backend::{KeyDisposition, KeyEvent};
use ks_config::constants::{
    CAPS_LOCK_KEY, DETECTION_CONVERT_LAST_KEY, DETECTION_CORRECT_ON_PAUSE, DETECTION_DOUBLE_TAP_CONVERTS, DETECTION_EARLY_SWITCH, DETECTION_ENGLISH_KEY,
    DETECTION_INJECTED_INPUT, DETECTION_LAYOUT_SWITCH_KEY, DIAGNOSTICS_TECHNICAL_LOGGING, ENABLED, EXCLUSIONS_APPLICATIONS,
};
use ks_engine::constants::{LAYOUT_DOUBLE_TAP_SECONDS, LAYOUT_TAP_MAX_SECONDS};
use ks_engine::engine::{LAYOUT_TAP_SOURCE, TapAction, single_key_conflict};
use ks_replay::harness::{Bundle, KEYS, Session};

const CAPS_LOCK_KEYCODE: u32 = 58;

fn caps_lock(session: &Session, pressed: bool) -> KeyEvent {
    KeyEvent {
        pressed,
        keycode: CAPS_LOCK_KEYCODE,
        key_name: CAPS_LOCK_KEY.to_owned(),
        characters: vec![String::new(), String::new()],
        group: session.backend.group(),
        ..KeyEvent::default()
    }
}

/// A key as the program gets it: the hook asks what to do with it and marks the one it keeps, then the engine takes it. True
/// when the window does not get the key.
fn send(session: &mut Session, event: KeyEvent) -> bool {
    let kept = session.core.shared.consumes_key(&event) == KeyDisposition::Consume;
    session.handle(KeyEvent { kept, ..event });
    kept
}

fn press(session: &mut Session) -> bool {
    let event = caps_lock(session, true);
    send(session, event)
}

fn release(session: &mut Session) {
    let event = caps_lock(session, false);
    session.handle(event);
}

/// A press and a release, and the timers after them.
fn tap(session: &mut Session) -> bool {
    let kept = press(session);
    session.advance(0.08);
    release(session);
    session.idle(0.02);
    kept
}

fn letter(session: &Session, english: char, pressed: bool) -> KeyEvent {
    let key = KEYS.iter().find(|key| key.characters[0] == english).expect("a key of the US layout");
    let group = session.backend.group();
    let characters = key.strings();
    KeyEvent {
        pressed,
        keycode: key.keycode,
        key_name: english.to_string(),
        character: characters[usize::try_from(group).expect("a layout of the two")].clone(),
        characters,
        group,
        ..KeyEvent::default()
    }
}

fn type_keys(session: &mut Session, english: &str) {
    for character in english.chars() {
        let event = letter(session, character, true);
        session.tap(event);
    }
}

/// A letter going down or coming up on its own, as in quick typing, where the next key goes down before it is up.
fn letter_moves(session: &mut Session, english: char, pressed: bool) {
    let event = letter(session, english, pressed);
    session.backend.type_key(&event);
    session.handle(event);
}

fn text(session: &Session) -> String {
    session.backend.text().iter().collect()
}

/// A field in EN over a backend that can keep Caps Lock, with Caps Lock chosen; no early switch and no correction at a
/// pause, so that only the key changes the layout. The technical log is on, so that every record of the key is written.
fn session(bundle: &mut Bundle) -> Session {
    let session = bundle.session("firefox", 0, Vec::new());
    session.backend.set_keeps_caps_lock(true);
    let settings = &session.core.settings;
    settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    settings.write(DETECTION_CORRECT_ON_PAUSE, false, false).expect("in memory");
    settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    settings.write(DETECTION_LAYOUT_SWITCH_KEY, CAPS_LOCK_KEY.to_owned(), false).expect("in memory");
    session
}

#[test]
fn a_press_switches_the_layout_as_the_persons_own_choice() {
    let mut bundle = Bundle::load(None);
    let mut field = session(&mut bundle);
    assert_eq!(field.core.tap_action(CAPS_LOCK_KEY), Some(TapAction::SwitchLayout));
    // It switches as it goes down, and its release, however late, does nothing more.
    assert!(press(&mut field));
    assert_eq!((field.backend.group(), field.core.shared.current_group()), (1, 1));
    assert_eq!((field.core.manual_layout_group, field.core.manual_layout_source.as_str()), (Some(1), LAYOUT_TAP_SOURCE));
    field.advance(LAYOUT_TAP_MAX_SECONDS + 1.0);
    release(&mut field);
    field.idle(0.02);
    assert_eq!(field.backend.group(), 1);
    assert!(tap(&mut field));
    assert_eq!(field.backend.group(), 0);
    bundle.give_back(field);
    // The next word stays as typed, once.
    let mut after = session(&mut bundle);
    type_keys(&mut after, "hello ");
    tap(&mut after);
    type_keys(&mut after, "hello hello ");
    assert_eq!(text(&after), "hello руддщ hello ");
    bundle.give_back(after);
    // In the middle of a word: its next letter in the other layout lets the word go, and the rest stays as typed.
    let mut middle = session(&mut bundle);
    type_keys(&mut middle, "hel");
    tap(&mut middle);
    type_keys(&mut middle, "lo ");
    assert_eq!(text(&middle), "helдщ ");
    bundle.give_back(middle);
    bundle.clean();
}

/// Quick typing overlaps the keys: the letter or the space before Caps Lock is still down, and the next letter goes down
/// before Caps Lock is up.
#[test]
fn a_press_among_the_keys_of_quick_typing_switches_too() {
    let mut bundle = Bundle::load(None);
    let mut field = session(&mut bundle);
    type_keys(&mut field, "hello");
    letter_moves(&mut field, ' ', true);
    assert!(press(&mut field));
    letter_moves(&mut field, ' ', false);
    letter_moves(&mut field, 'h', true);
    release(&mut field);
    letter_moves(&mut field, 'h', false);
    type_keys(&mut field, "ello ");
    assert_eq!((text(&field), field.backend.group()), ("hello руддщ ".to_owned(), 1));
    bundle.give_back(field);
    bundle.clean();
}

/// What the hook lets go on to the system switches no layout, whatever it is let go for.
#[test]
fn a_press_that_goes_on_to_the_system_switches_nothing() {
    let mut bundle = Bundle::load(None);
    let untouched = |field: &Session| field.backend.group() == 0 && field.core.manual_layout_group.is_none();
    let mut field = session(&mut bundle);
    // Shift+Caps Lock turns capitals on and off, and the other chords are the system's.
    for state in [SHIFT_MASK, CONTROL_MASK, ALT_MASK, SUPER_MASK, SHIFT_MASK | LOCK_MASK] {
        let event = KeyEvent { state, ..caps_lock(&field, true) };
        assert!(!send(&mut field, event), "state {state}");
        release(&mut field);
        assert!(untouched(&field), "state {state}");
    }
    // A press the hook let go on for a reason of its own: a repeat of the key held since Shift+Caps Lock.
    let repeat = caps_lock(&field, true);
    field.handle(repeat);
    release(&mut field);
    assert!(untouched(&field));
    // Paused, the program leaves the key alone, and takes it again once it is turned on.
    field.core.settings.write(ENABLED, false, false).expect("in memory");
    assert!(!tap(&mut field) && untouched(&field));
    field.core.settings.write(ENABLED, true, false).expect("in memory");
    // A key another program sent is a key of the person's only where the settings say so.
    for (injected, kept) in [(false, false), (true, true)] {
        field.core.settings.write(DETECTION_INJECTED_INPUT, injected, false).expect("in memory");
        let event = KeyEvent { foreign: true, ..caps_lock(&field, true) };
        assert_eq!(send(&mut field, event), kept, "injected input {injected}");
        let up = KeyEvent { foreign: true, ..caps_lock(&field, false) };
        field.handle(up);
        assert_eq!(untouched(&field), !kept, "injected input {injected}");
    }
    bundle.give_back(field);
    // The rule window has the keyboard.
    let mut ruled = session(&mut bundle);
    ruled.core.shared.set_rule_editor_open(true);
    assert!(!tap(&mut ruled) && untouched(&ruled));
    ruled.core.shared.set_rule_editor_open(false);
    assert!(tap(&mut ruled) && !untouched(&ruled));
    bundle.give_back(ruled);
    // A backend that cannot keep the key (X11, macOS) with the setting of a file brought from Windows.
    let mut elsewhere = session(&mut bundle);
    elsewhere.backend.set_keeps_caps_lock(false);
    elsewhere.core.shared.refresh_hook_settings();
    assert!(!tap(&mut elsewhere) && untouched(&elsewhere));
    bundle.give_back(elsewhere);
    // Another key chosen, or none.
    for chosen in ["Shift", ""] {
        let mut other = session(&mut bundle);
        other.core.settings.write(DETECTION_LAYOUT_SWITCH_KEY, chosen.to_owned(), false).expect("in memory");
        assert!(!tap(&mut other) && untouched(&other), "{chosen:?}");
        bundle.give_back(other);
    }
    bundle.clean();
}

/// A password is typed in some layout as well, and so is a text in a program the person excluded from corrections.
#[test]
fn a_password_field_and_an_excluded_program_have_the_key() {
    let mut bundle = Bundle::load(None);
    let mut password = session(&mut bundle);
    password.core.track_focus();
    password.core.shared.set_sensitive_context_window(password.core.shared.focus_window());
    assert!(password.core.shared.sensitive_context_window().is_some());
    assert!(tap(&mut password));
    assert_eq!(password.backend.group(), 1);
    bundle.give_back(password);
    let mut excluded = session(&mut bundle);
    excluded.core.settings.write(EXCLUSIONS_APPLICATIONS, vec!["firefox".to_owned()], false).expect("in memory");
    type_keys(&mut excluded, "hello ");
    assert!(excluded.core.shared.front_excluded());
    assert!(tap(&mut excluded));
    assert_eq!(excluded.backend.group(), 1);
    bundle.give_back(excluded);
    bundle.clean();
}

#[test]
fn two_quick_presses_convert_the_word() {
    let mut bundle = Bundle::load(None);
    // The setting, the gap between the presses, what is typed between them, and the text and the layout they end with.
    let cases = [
        (true, 0.1, "", "привет", 1),
        (false, 0.1, "", "ghbdtn", 0),
        (true, LAYOUT_DOUBLE_TAP_SECONDS + 0.1, "", "ghbdtn", 0),
        (true, 0.1, "h", "ghbdtnр", 0),
    ];
    for (converts, gap, between, expected, group) in cases {
        let mut field = session(&mut bundle);
        field.core.settings.write(DETECTION_DOUBLE_TAP_CONVERTS, converts, false).expect("in memory");
        type_keys(&mut field, "ghbdtn");
        assert!(tap(&mut field));
        type_keys(&mut field, between);
        field.advance(gap);
        assert!(tap(&mut field));
        field.idle(0.05);
        assert_eq!((text(&field), field.backend.group()), (expected.to_owned(), group), "converts {converts}, {gap} s apart, {between:?} between");
        bundle.give_back(field);
    }
    // The second press takes the switch of the first back, and the word is converted once the key is up.
    let mut held = session(&mut bundle);
    held.core.settings.write(DETECTION_DOUBLE_TAP_CONVERTS, true, false).expect("in memory");
    type_keys(&mut held, "ghbdtn");
    tap(&mut held);
    press(&mut held);
    assert_eq!((text(&held), held.backend.group()), ("ghbdtn".to_owned(), 0));
    release(&mut held);
    held.idle(0.05);
    assert_eq!((text(&held), held.backend.group()), ("привет".to_owned(), 1));
    bundle.give_back(held);
    bundle.clean();
}

/// Caps Lock is a key of the one setting alone, and shares it with no other.
#[test]
fn no_other_setting_has_the_key() {
    let mut bundle = Bundle::load(None);
    let field = session(&mut bundle);
    let settings = &field.core.settings;
    settings.write(DETECTION_CONVERT_LAST_KEY, "Shift_L".to_owned(), false).expect("in memory");
    assert_eq!((field.core.tap_action("Shift_L"), field.core.tap_action("Shift_R")), (Some(TapAction::ConvertLast), None));
    assert_eq!(single_key_conflict(settings, DETECTION_LAYOUT_SWITCH_KEY.path(), CAPS_LOCK_KEY), None);
    settings.write(DETECTION_LAYOUT_SWITCH_KEY, String::new(), false).expect("in memory");
    for setting in [DETECTION_CONVERT_LAST_KEY, DETECTION_ENGLISH_KEY] {
        settings.write(setting, CAPS_LOCK_KEY.to_owned(), false).expect("in memory");
        assert_eq!(field.core.tap_action(CAPS_LOCK_KEY), None, "{}", setting.path());
    }
    bundle.give_back(field);
    bundle.clean();
}
