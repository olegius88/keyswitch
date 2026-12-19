//! A key for each language (`detection.english_key`, `detection.russian_key`): a lone tap of the one turns the English
//! layout on, of the other the Russian one, and leaves a layout that is on already as it is. The tap is the layout switch
//! key's in all else: a key held with another key, held too long or not chosen does nothing, and the next word stays as
//! typed. One key has one role in every setting of a lone tap.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::{CONTROL_MASK, SHIFT_MASK};
use ks_config::constants::{
    DETECTION_CONVERT_LAST_KEY, DETECTION_EARLY_SWITCH, DETECTION_ENGLISH_KEY, DETECTION_LAYOUT_SWITCH_KEY, DETECTION_RUSSIAN_KEY, DIAGNOSTICS_TECHNICAL_LOGGING,
};
use ks_engine::constants::LAYOUT_TAP_MAX_SECONDS;
use ks_engine::engine::{ENGLISH_KEY_TITLE, LAYOUT_TAP_SOURCE, RUSSIAN_KEY_TITLE, TapAction, single_key_conflict};
use ks_replay::harness::{Bundle, KEYS, Session};

fn keycode(name: &str) -> u32 {
    match name {
        "Shift_L" => 150,
        "Shift_R" => 162,
        "Control_L" => 137,
        "Control_R" => 205,
        _ => 0,
    }
}

fn modifier(session: &Session, name: &str, pressed: bool) -> KeyEvent {
    KeyEvent {
        pressed,
        keycode: keycode(name),
        key_name: name.to_owned(),
        characters: vec![String::new(), String::new()],
        group: session.backend.group(),
        ..KeyEvent::default()
    }
}

fn down(session: &mut Session, name: &str) {
    let event = modifier(session, name, true);
    session.handle(event);
}

fn up(session: &mut Session, name: &str) {
    let event = modifier(session, name, false);
    session.handle(event);
}

fn tap_alone(session: &mut Session, name: &str) {
    down(session, name);
    session.advance(0.08);
    up(session, name);
    session.idle(0.05);
}

fn letter_event(session: &Session, english: char) -> KeyEvent {
    let key = KEYS.iter().find(|key| key.characters[0] == english).expect("a key of the US layout");
    let group = session.backend.group();
    let strings = key.strings();
    KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: english.to_string(),
        character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
        characters: strings,
        group,
        state: if key.shift { SHIFT_MASK } else { 0 },
        ..KeyEvent::default()
    }
}

fn type_keys(session: &mut Session, english: &str) {
    for character in english.chars() {
        let event = letter_event(session, character);
        session.tap(event);
    }
}

/// A field in `group` with the left Ctrl for English and the right one for Russian; no early switch, so that only the
/// keys change the layout while a word is typed.
fn session(bundle: &mut Bundle, group: i32) -> Session {
    let session = bundle.session("firefox", group, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    session.core.settings.write(DETECTION_ENGLISH_KEY, "Control_L".to_owned(), false).expect("in memory");
    session.core.settings.write(DETECTION_RUSSIAN_KEY, "Control_R".to_owned(), false).expect("in memory");
    session.core.shared.refresh_hook_settings();
    session
}

fn text(session: &Session) -> String {
    session.backend.text().iter().collect()
}

#[test]
fn each_language_key_turns_its_layout_on_and_keeps_it() {
    let mut bundle = Bundle::load(None);
    let mut field = session(&mut bundle, 0);
    assert_eq!(
        (field.core.tap_action("Control_L"), field.core.tap_action("Control_R"), field.core.tap_action("Shift_L")),
        (Some(TapAction::ChooseLayout(0)), Some(TapAction::ChooseLayout(1)), None)
    );
    // The Russian key switches, and switches nothing more when tapped again.
    tap_alone(&mut field, "Control_R");
    assert_eq!((field.backend.group(), field.core.manual_layout_group, field.core.manual_layout_source.as_str()), (1, Some(1), LAYOUT_TAP_SOURCE));
    tap_alone(&mut field, "Control_R");
    assert_eq!(field.backend.group(), 1);
    // The English key, from the Russian layout and then once more in English.
    tap_alone(&mut field, "Control_L");
    assert_eq!((field.backend.group(), field.core.manual_layout_group), (0, Some(0)));
    tap_alone(&mut field, "Control_L");
    assert_eq!(field.backend.group(), 0);
    // The person chose English: the next word is theirs as typed, as after the layout switch key.
    type_keys(&mut field, "ghbdtn ");
    field.idle(0.1);
    assert_eq!(text(&field), "ghbdtn ");
    bundle.give_back(field);

    // A key tapped in the layout it chooses books that choice all the same: the word typed next stays.
    let mut kept = session(&mut bundle, 1);
    tap_alone(&mut kept, "Control_R");
    assert_eq!((kept.backend.group(), kept.core.manual_layout_group), (1, Some(1)));
    type_keys(&mut kept, "hello ");
    kept.idle(0.1);
    assert_eq!(text(&kept), "руддщ ");
    bundle.give_back(kept);
    bundle.clean();
}

#[test]
fn a_language_key_held_with_another_key_or_too_long_does_nothing() {
    let mut bundle = Bundle::load(None);
    let mut field = session(&mut bundle, 0);
    // Ctrl+C: the key held for a shortcut.
    down(&mut field, "Control_R");
    let copy = KeyEvent { state: CONTROL_MASK, character: String::new(), ..letter_event(&field, 'c') };
    field.tap(copy);
    up(&mut field, "Control_R");
    field.idle(0.05);
    assert_eq!(field.backend.group(), 0);
    // Held longer than a tap.
    down(&mut field, "Control_R");
    field.advance(LAYOUT_TAP_MAX_SECONDS + 0.1);
    up(&mut field, "Control_R");
    field.idle(0.05);
    assert_eq!(field.backend.group(), 0);
    // A switch the system refuses: the layout stays, and the window says so.
    field.backend.set_unconfirmed(true);
    tap_alone(&mut field, "Control_R");
    field.backend.set_unconfirmed(false);
    assert_eq!((field.backend.group(), field.core.manual_layout_group), (0, None));
    assert_eq!(field.core.shared.snapshot().last_error, "the window did not confirm the layout");
    bundle.give_back(field);
    bundle.clean();
}

#[test]
fn a_key_has_one_role_among_the_keys_tapped_alone() {
    let mut bundle = Bundle::load(None);
    let field = session(&mut bundle, 0);
    let settings = &field.core.settings;
    // The windows refuse a key another setting of a lone tap has, naming that setting.
    let refused = single_key_conflict(settings, DETECTION_RUSSIAN_KEY.path(), "Control_L").expect("the English key has it");
    assert!(refused.starts_with(&format!("Левый Ctrl уже выбран в настройке «{ENGLISH_KEY_TITLE}»")), "{refused}");
    let refused = single_key_conflict(settings, DETECTION_LAYOUT_SWITCH_KEY.path(), "Control_R").expect("the Russian key has it");
    assert!(refused.contains(RUSSIAN_KEY_TITLE), "{refused}");
    assert_eq!(single_key_conflict(settings, DETECTION_ENGLISH_KEY.path(), "Control_L"), None);
    assert_eq!(single_key_conflict(settings, DETECTION_ENGLISH_KEY.path(), "Shift_L"), None);
    // Either Shift as the layout switch key has both Shifts.
    settings.write(DETECTION_LAYOUT_SWITCH_KEY, "Shift".to_owned(), false).expect("in memory");
    assert!(single_key_conflict(settings, DETECTION_ENGLISH_KEY.path(), "Shift_R").is_some_and(|refused| refused.starts_with("Любой Shift")));
    // A file that names one key twice gives it to the first setting: the layout switch key, the conversion key, then
    // English before Russian. A value not offered is no key.
    settings.write(DETECTION_LAYOUT_SWITCH_KEY, "Control_R".to_owned(), false).expect("in memory");
    assert_eq!(field.core.tap_action("Control_R"), Some(TapAction::SwitchLayout));
    settings.write(DETECTION_LAYOUT_SWITCH_KEY, String::new(), false).expect("in memory");
    settings.write(DETECTION_CONVERT_LAST_KEY, "Control_L".to_owned(), false).expect("in memory");
    assert_eq!(field.core.tap_action("Control_L"), Some(TapAction::ConvertLast));
    settings.write(DETECTION_CONVERT_LAST_KEY, String::new(), false).expect("in memory");
    settings.write(DETECTION_RUSSIAN_KEY, "Control_L".to_owned(), false).expect("in memory");
    assert_eq!(field.core.tap_action("Control_L"), Some(TapAction::ChooseLayout(0)));
    settings.write(DETECTION_ENGLISH_KEY, "Alt_L".to_owned(), false).expect("in memory");
    assert_eq!((field.core.tap_action("Alt_L"), field.core.tap_action("Control_L")), (None, Some(TapAction::ChooseLayout(1))));
    bundle.give_back(field);
    bundle.clean();
}
