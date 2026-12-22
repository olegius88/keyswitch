//! The signs after an English word typed in the Russian layout, in a line of Russian text: the word goes into the English
//! layout and the signs stay those of the Russian one, `?` and not `&`, `.` and not `/`.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_replay::harness::{Bundle, PAUSE_KEYCODE, Session, key_for_group};

/// The key that types `russian` in the Russian layout, as it comes in the layout that is on.
fn key(session: &Session, russian: char) -> KeyEvent {
    let physical = key_for_group(1, russian).expect("a key of the Russian layout");
    let group = session.backend.group();
    let strings = physical.strings();
    KeyEvent {
        pressed: true,
        keycode: physical.keycode,
        key_name: if russian == ' ' { "space".to_owned() } else { russian.to_string() },
        character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
        characters: strings,
        group,
        state: if physical.shift { SHIFT_MASK } else { 0 },
        ..KeyEvent::default()
    }
}

fn type_keys(session: &mut Session, text: &str) {
    for character in text.chars() {
        let key = key(session, character);
        session.tap(key);
    }
}

fn shown(session: &Session) -> String {
    session.backend.text().iter().collect()
}

/// What stands in the field after the keys of `text`, typed at an even pace from an empty field in the Russian layout.
fn typed(bundle: &mut Bundle, application: &str, early: bool, text: &str) -> String {
    let mut session = bundle.session(application, 1, Vec::new());
    session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
    type_keys(&mut session, text);
    session.idle(1.0);
    let result = shown(&session);
    bundle.give_back(session);
    result
}

/// Two keys pressed together, the second before the first comes up.
fn together(session: &mut Session, first: char, second: char) {
    let (first, second) = (key(session, first), key(session, second));
    for event in [first.clone(), second.clone()] {
        session.advance(0.03);
        session.backend.type_key(&event);
        session.handle(event);
    }
    for event in [first, second] {
        session.advance(0.03);
        session.handle(KeyEvent { pressed: false, ..event });
    }
}

/// Enter the hook keeps back until the engine has answered it.
fn held_enter(session: &Session) -> KeyEvent {
    KeyEvent {
        pressed: true,
        keycode: 36,
        key_name: "Return".to_owned(),
        character: "\r".to_owned(),
        characters: vec!["\r".to_owned(), "\r".to_owned()],
        group: session.backend.group(),
        deferred: true,
        ..KeyEvent::default()
    }
}

fn enter(session: &mut Session) {
    let event = held_enter(session);
    session.handle(event.clone());
    session.handle(KeyEvent { pressed: false, ..event });
    session.idle(0.3);
}

#[test]
fn a_sign_of_the_russian_layout_stays_after_a_word_converted_in_a_russian_line() {
    let mut bundle = Bundle::load(None);
    for application in ["org.telegram.desktop", "firefox", "code"] {
        for early in [true, false] {
            for (text, expected) in [
                ("запись в ьз4?", "запись в mp4?"),
                ("запись в ьз4: да", "запись в mp4: да"),
                ("открой вщслук? да", "открой docker? да"),
                ("открой вщслук; потом", "открой docker; потом"),
                ("открой вщслук?? да", "открой docker?? да"),
                ("посмотри пшерги: там", "посмотри github: там"),
                // A full stop is one only before a space: until then the key may be the slash of a path.
                ("посмотри пшерги. Там", "посмотри github. Там"),
                ("запись в ьз4. Там", "запись в mp4. Там"),
                ("посмотри пшерги... Там", "посмотри github... Там"),
                // A sign both layouts type alike among them.
                ("(посмотри пшерги.) Там", "(посмотри github.) Там"),
                ("открой вщслук?! да", "открой docker?! да"),
                // Nothing stands before the word: the line is of no other language either.
                ("вщслук?", "docker?"),
            ] {
                assert_eq!(typed(&mut bundle, application, early, text), expected, "{application}, early={early}: {text}");
            }
        }
    }
    bundle.clean();
}

#[test]
fn a_sign_goes_with_the_word_in_a_line_of_english_and_in_a_path() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        for (text, expected) in [
            // The line is English: the keys are those of the English layout.
            ("пше куыуе РУФВ:", "git reset HEAD^"),
            // The slash before a letter, and the one a path ends with.
            ("файл ыкс.ьфшт", "файл src/main"),
        ] {
            assert_eq!(typed(&mut bundle, "code", early, text), expected, "early={early}: {text}");
        }
    }
    bundle.clean();
}

#[test]
fn a_russian_word_begun_in_the_english_layout_keeps_its_sign() {
    // The early switch goes the other way: the sign is typed in the Russian layout as it is.
    let mut bundle = Bundle::load(None);
    for text in ["привет. Как дела", "привет? Да", "привет: да"] {
        let mut session = bundle.session("firefox", 0, Vec::new());
        type_keys(&mut session, text);
        session.idle(1.0);
        assert_eq!(shown(&session), text);
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn enter_that_corrects_nothing_leaves_the_slash() {
    // The full stop is typed at Enter as a correction is: not with the corrections off, nor with those at Enter off.
    let mut bundle = Bundle::load(None);
    for setting in ["enabled", "detection.correct_on_enter"] {
        let mut session = bundle.session("org.telegram.desktop", 1, Vec::new());
        type_keys(&mut session, "смотри пшерги.");
        session.idle(0.5);
        session.core.settings.set(setting, false.into(), false).expect("in memory");
        enter(&mut session);
        assert_eq!(shown(&session).trim_end_matches(['\r', '\n']), "смотри github/", "{setting}");
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn enter_after_the_full_stop_sends_the_full_stop() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        for (text, expected) in [("смотри пшерги.", "смотри github."), ("смотри пшерги?", "смотри github?"), ("смотри пшерги", "смотри github")] {
            for settled in [true, false] {
                let mut session = bundle.session("org.telegram.desktop", 1, Vec::new());
                session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
                type_keys(&mut session, text);
                if settled {
                    session.idle(0.5);
                }
                enter(&mut session);
                assert_eq!(shown(&session).trim_end_matches(['\r', '\n']), expected, "early={early}, settled={settled}: {text}");
                bundle.give_back(session);
            }
        }
    }
    bundle.clean();
}

#[test]
fn a_space_pressed_with_the_sign_makes_it_the_same_sign() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        for (sign, expected) in [('.', "смотри github. "), ('?', "смотри github? "), (';', "смотри github; ")] {
            let mut session = bundle.session("firefox", 1, Vec::new());
            session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
            type_keys(&mut session, "смотри пшерги");
            together(&mut session, sign, ' ');
            session.idle(1.0);
            assert_eq!(shown(&session), expected, "early={early}: {sign}");
            bundle.give_back(session);
        }
    }
    // The key of an address's last sign is the slash it ends with: there is nothing to type again.
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.set("detection.early_switch", false.into(), false).expect("in memory");
    type_keys(&mut session, "смотри дщсфдрщыеЖ3000");
    together(&mut session, '.', ' ');
    session.idle(1.0);
    assert_eq!(shown(&session), "смотри localhost:3000/ ");
    bundle.give_back(session);
    bundle.clean();
}

/// The sign, a letter and a space typed in one go, each key pressed before the one before it comes up: the space ends the
/// letter's word and not the sign. Taken for the sign's, it was typed again right after it in a field that cannot be read:
/// `what. xj`. The word itself stays as typed, as any word does when the next one ends before every key is up
/// (`next_word_committed`).
#[test]
fn a_letter_between_the_sign_and_the_space_keeps_its_place() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("editor", 1, Vec::new());
    session.core.settings.set("detection.early_switch", false.into(), false).expect("in memory");
    session.core.settings.set("detection.context_read_field", false.into(), false).expect("in memory");
    type_keys(&mut session, "црфе");
    let mut down: Option<KeyEvent> = None;
    for character in ".ч о".chars() {
        let event = key(&session, character);
        session.advance(0.03);
        session.backend.type_key(&event);
        session.handle(event.clone());
        if let Some(before) = down.replace(event) {
            session.advance(0.02);
            session.handle(KeyEvent { pressed: false, ..before });
        }
    }
    session.handle(KeyEvent { pressed: false, ..down.expect("a key") });
    session.idle(1.0);
    assert_eq!(shown(&session), "црфе.ч о");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn enter_pressed_with_the_full_stop_sends_the_full_stop() {
    // The correction of the word still waits for the sign's key to come up.
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        for (sign, expected) in [('.', "смотри github."), ('?', "смотри github?")] {
            let mut session = bundle.session("org.telegram.desktop", 1, Vec::new());
            session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
            type_keys(&mut session, "смотри пшерги");
            let sign = key(&session, sign);
            session.backend.type_key(&sign);
            session.handle(sign.clone());
            let held = held_enter(&session);
            session.handle(held.clone());
            session.handle(KeyEvent { pressed: false, ..sign });
            session.handle(KeyEvent { pressed: false, ..held });
            session.idle(0.5);
            assert_eq!(shown(&session).trim_end_matches(['\r', '\n']), expected, "early={early}");
            bundle.give_back(session);
        }
    }
    bundle.clean();
}

#[test]
fn a_sign_typed_after_the_space_is_taken_back_is_the_same_sign() {
    // The word had two capitals, Shift held a letter too long: the keys it was typed with are not the ones that stand.
    let mut bundle = Bundle::load(None);
    for (signs, expected) in [("? да ", "смотри Github? да "), (". Да ", "смотри Github. Да "), ("ы: да ", "смотри Githubs: да ")] {
        let mut session = bundle.session("org.telegram.desktop", 1, Vec::new());
        type_keys(&mut session, "смотри ПШерги ");
        session.idle(0.5);
        session.tap_named("BackSpace");
        type_keys(&mut session, signs);
        session.idle(0.5);
        assert_eq!(shown(&session), expected);
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn pause_and_undo_take_back_the_word_with_its_sign() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        for text in ["смотри пшерги. ", "смотри пшерги? ", "смотри пшерги?"] {
            for undo in [true, false] {
                let mut session = bundle.session("firefox", 1, Vec::new());
                session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
                type_keys(&mut session, text);
                session.idle(1.0);
                assert_eq!(shown(&session), text.replace("пшерги", "github"));
                if undo {
                    session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
                    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
                } else {
                    session.tap_named("Pause");
                }
                session.idle(1.0);
                assert_eq!(shown(&session), text, "early={early}, undo={undo}: the keys as typed");
                bundle.give_back(session);
            }
        }
    }
    bundle.clean();
}
