//! An Enter pressed with Ctrl, Shift or Cmd, which sends a message or breaks a line in many programs: the hook keeps it
//! back as it keeps a plain Enter, where the backend types the chord again, so the word before it is decided first and
//! the window gets the chord once the word is converted. Alt+Enter, Tab with a modifier and a chord the backend cannot
//! type again go on to the window as they are pressed, and the word before them stays as typed.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::constants::{ALT_MASK, CONTROL_MASK, SHIFT_MASK, SUPER_MASK};
use ks_backend::{KeyDisposition, KeyEvent};
use ks_config::constants::HOTKEYS_CONVERT_LAST;
use ks_engine::engine::{EngineSnapshot, Shared};
use ks_replay::harness::{Bundle, KEYS, Session};

const CONTROL_KEYCODE: u32 = 37;
const SHIFT_KEYCODE: u32 = 50;
const SUPER_KEYCODE: u32 = 133;
const ALT_KEYCODE: u32 = 64;
const RETURN_KEYCODE: u32 = 36;
const TAB_KEYCODE: u32 = 23;
/// The modifiers the backends of Windows, macOS and Wayland deliver a kept Enter with, between them.
const KEPT: u32 = CONTROL_MASK | SHIFT_MASK | SUPER_MASK;

/// A modifier as the engine knows it: the name of its key, its keycode and its bit in the state.
type Modifier = (&'static str, u32, u32);

const CONTROL: Modifier = ("Control_L", CONTROL_KEYCODE, CONTROL_MASK);
const SHIFT: Modifier = ("Shift_L", SHIFT_KEYCODE, SHIFT_MASK);
const SUPER: Modifier = ("Super_L", SUPER_KEYCODE, SUPER_MASK);
const ALT: Modifier = ("Alt_L", ALT_KEYCODE, ALT_MASK);

fn key(session: &Session, name: &str, keycode: u32, pressed: bool, state: u32) -> KeyEvent {
    KeyEvent {
        pressed,
        keycode,
        key_name: name.to_owned(),
        characters: vec![String::new(), String::new()],
        group: session.backend.group(),
        state,
        ..KeyEvent::default()
    }
}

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

fn state_of(held: &[Modifier]) -> u32 {
    held.iter().fold(0, |state, (_, _, mask)| state | mask)
}

/// `jr` typed in the English layout and Enter pressed with `held` down, kept back by the hook: what the window shows
/// while the modifiers are still down, and the text it has once the backend delivers the Enter, if it does.
fn sent_with(bundle: &mut Bundle, held: &[Modifier]) -> (String, Option<String>) {
    let mut session = bundle.session("Telegram", 0, Vec::new());
    type_keys(&mut session, "jr");
    let mut state = 0;
    for (name, keycode, mask) in held {
        state |= mask;
        let down = key(&session, name, *keycode, true, state);
        session.handle(down);
    }
    let enter = KeyEvent { deferred: true, ..key(&session, "Return", RETURN_KEYCODE, true, state) };
    session.backend.watch_enter(enter.clone());
    session.handle(enter.clone());
    session.idle(0.2);
    session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
    session.idle(0.2);
    // The engine converts the word only once every key is up, the modifiers too.
    let shown = session.backend.text().iter().collect();
    for (name, keycode, mask) in held.iter().rev() {
        let up = key(&session, name, *keycode, false, state);
        state &= !mask;
        session.handle(up);
    }
    session.idle(0.2);
    let delivered = session.backend.stop_watching_enter();
    bundle.give_back(session);
    (shown, delivered)
}

#[test]
fn an_enter_kept_back_with_its_modifiers_has_the_word_before_it_converted() {
    let mut bundle = Bundle::load(None);
    // A plain Enter goes as its key comes up, with the word converted.
    assert_eq!(sent_with(&mut bundle, &[]), (String::new(), Some("ок".to_owned())));
    // Each chord the backends keep back, alone or together, waits for its modifiers to come up as well: the window still
    // has `jr` and no Enter while they are down, then gets the Enter after `ок`.
    for held in [&[CONTROL][..], &[SHIFT], &[SUPER], &[CONTROL, SHIFT], &[SHIFT, SUPER]] {
        let names: Vec<&str> = held.iter().map(|(name, _, _)| *name).collect();
        assert_eq!(sent_with(&mut bundle, held), ("jr".to_owned(), Some("ок".to_owned())), "{names:?}");
    }
    bundle.clean();
}

#[test]
fn a_modifier_held_on_past_the_wait_lets_the_enter_go_with_the_word_as_typed() {
    // Ctrl still down when the wait for the keys to come up ends is held, not lost: a correction typed under it would
    // reach the window as shortcuts, Ctrl+Backspace and Ctrl+J in place of `ок`. The Enter goes on at once with the word
    // as typed, and Ctrl coming up later changes nothing.
    let mut bundle = Bundle::load(None);
    for held in [&[CONTROL][..], &[SHIFT, SUPER]] {
        let names: Vec<&str> = held.iter().map(|(name, _, _)| *name).collect();
        let mut session = bundle.session("Telegram", 0, Vec::new());
        type_keys(&mut session, "jr");
        let state = state_of(held);
        for (name, keycode, mask) in held {
            let down = key(&session, name, *keycode, true, *mask);
            session.handle(down);
        }
        session.advance(0.05);
        let enter = KeyEvent { deferred: true, ..key(&session, "Return", RETURN_KEYCODE, true, state) };
        session.backend.watch_enter(enter.clone());
        session.handle(enter.clone());
        session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
        session.idle(1.0);
        assert_eq!(session.backend.text().iter().collect::<String>(), "jr", "{names:?}");
        session.idle(1.5);
        assert_eq!(session.backend.stop_watching_enter().as_deref(), Some("jr"), "{names:?}");
        for (name, keycode, mask) in held {
            let up = key(&session, name, *keycode, false, *mask);
            session.handle(up);
        }
        session.idle(0.5);
        assert!(session.backend.text().is_empty(), "{names:?}");
        assert!(session.backend.corrections().is_empty(), "{names:?}");
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn an_enter_with_nothing_to_convert_goes_while_its_modifiers_are_still_down() {
    // Shift+Enter breaks a line in a chat, and Shift is often still down for the capital that begins the next line. An
    // Enter whose word stays as typed goes on as its own key comes up: waiting for every modifier to come up as well, it
    // kept the keyboard (the hook holds every key typed meanwhile) for as long as Shift stayed down, up to two seconds.
    let mut bundle = Bundle::load(None);
    for held in [&[SHIFT][..], &[CONTROL], &[CONTROL, SHIFT]] {
        let names: Vec<&str> = held.iter().map(|(name, _, _)| *name).collect();
        let mut session = bundle.session("Telegram", 0, Vec::new());
        type_keys(&mut session, "the");
        let state = state_of(held);
        for (name, keycode, mask) in held {
            let down = key(&session, name, *keycode, true, *mask);
            session.handle(down);
        }
        session.advance(0.05);
        let enter = KeyEvent { deferred: true, ..key(&session, "Return", RETURN_KEYCODE, true, state) };
        session.backend.watch_enter(enter.clone());
        session.handle(enter.clone());
        session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
        session.advance(0.01);
        assert_eq!(session.backend.stop_watching_enter().as_deref(), Some("the"), "{names:?}");
        for (name, keycode, mask) in held {
            let up = key(&session, name, *keycode, false, *mask);
            session.handle(up);
        }
        session.idle(0.5);
        assert!(session.backend.corrections().is_empty(), "{names:?}");
        bundle.give_back(session);
    }
    // A modifier pressed after the Enter is none of its own: the Enter waits for it as for any key pressed after it.
    let (name, keycode, mask) = CONTROL;
    let (shift, shift_keycode, shift_mask) = SHIFT;
    let mut session = bundle.session("Telegram", 0, Vec::new());
    type_keys(&mut session, "the");
    let down = key(&session, name, keycode, true, mask);
    session.handle(down);
    session.advance(0.05);
    let enter = KeyEvent { deferred: true, ..key(&session, "Return", RETURN_KEYCODE, true, mask) };
    session.backend.watch_enter(enter.clone());
    session.handle(enter.clone());
    session.advance(0.05);
    let shift_down = key(&session, shift, shift_keycode, true, mask | shift_mask);
    session.handle(shift_down);
    session.handle(KeyEvent { pressed: false, deferred: false, state: mask | shift_mask, ..enter });
    session.advance(0.01);
    // The window still has the line and no Enter.
    assert_eq!(session.backend.text().iter().collect::<String>(), "the");
    let up = key(&session, name, keycode, false, mask | shift_mask);
    session.handle(up);
    let shift_up = key(&session, shift, shift_keycode, false, shift_mask);
    session.handle(shift_up);
    session.advance(0.01);
    assert_eq!(session.backend.stop_watching_enter().as_deref(), Some("the"));
    bundle.give_back(session);
    // The last letter of the word still down as the Enter comes up (typed fast, the keys overlap): the Enter waits for it
    // as for any key but its modifiers, and then goes under Shift.
    let mut session = bundle.session("Telegram", 0, Vec::new());
    type_keys(&mut session, "th");
    let letter = KEYS.iter().find(|key| key.characters[0] == 'e').expect("a key of the US layout");
    let last = KeyEvent { character: "e".to_owned(), characters: letter.strings(), ..key(&session, "e", letter.keycode, true, 0) };
    session.backend.type_key(&last);
    session.handle(last.clone());
    let down = key(&session, shift, shift_keycode, true, shift_mask);
    session.handle(down);
    session.advance(0.05);
    let enter = KeyEvent { deferred: true, ..key(&session, "Return", RETURN_KEYCODE, true, shift_mask) };
    session.backend.watch_enter(enter.clone());
    session.handle(enter.clone());
    session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
    session.advance(0.01);
    assert!(session.core.deferred_action.is_some(), "the Enter went with a letter down");
    session.handle(KeyEvent { pressed: false, state: shift_mask, ..last });
    session.advance(0.01);
    assert!(session.core.deferred_action.is_none(), "the Enter waited for Shift");
    assert_eq!(session.backend.stop_watching_enter().as_deref(), Some("the"));
    let up = key(&session, shift, shift_keycode, false, shift_mask);
    session.handle(up);
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn other_keys_down_at_the_end_of_the_wait_are_answered_as_with_a_plain_enter() {
    let mut bundle = Bundle::load(None);
    let (name, keycode, mask) = CONTROL;
    let (shift, shift_keycode, shift_mask) = SHIFT;
    // A plain Enter after a Shift whose release was lost, which the hook no longer counts as down: at the end of the wait
    // the press is forgotten, and the word goes as `ок`.
    let mut session = bundle.session("Telegram", 0, Vec::new());
    type_keys(&mut session, "jr");
    let lost = key(&session, shift, shift_keycode, true, shift_mask);
    session.handle(lost);
    session.advance(0.05);
    let enter = KeyEvent { deferred: true, ..key(&session, "Return", RETURN_KEYCODE, true, 0) };
    session.backend.watch_enter(enter.clone());
    session.handle(enter.clone());
    session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "jr");
    session.idle(1.5);
    assert_eq!(session.backend.stop_watching_enter().as_deref(), Some("ок"));
    bundle.give_back(session);
    // Shift pressed after Ctrl+Enter and still down is no modifier of that Enter: the cautious answer stands, and the
    // Enter is not sent.
    let mut session = bundle.session("Telegram", 0, Vec::new());
    type_keys(&mut session, "jr");
    let down = key(&session, name, keycode, true, mask);
    session.handle(down);
    session.advance(0.05);
    let enter = KeyEvent { deferred: true, ..key(&session, "Return", RETURN_KEYCODE, true, mask) };
    session.backend.watch_enter(enter.clone());
    session.handle(enter.clone());
    session.advance(0.05);
    let shift_down = key(&session, shift, shift_keycode, true, mask | shift_mask);
    session.handle(shift_down);
    session.handle(KeyEvent { pressed: false, deferred: false, state: mask | shift_mask, ..enter });
    let up = key(&session, name, keycode, false, mask | shift_mask);
    session.handle(up);
    session.idle(2.5);
    assert_eq!(session.backend.stop_watching_enter(), None);
    assert!(session.backend.corrections().is_empty());
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn alt_enter_goes_to_the_window_as_pressed_and_the_word_stays() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("Telegram", 0, Vec::new());
    type_keys(&mut session, "jr");
    let (name, keycode, mask) = ALT;
    let down = key(&session, name, keycode, true, mask);
    session.handle(down);
    // The hook let it through, so the engine is shown it as the window had it: a shortcut, after which the word is over.
    let enter = key(&session, "Return", RETURN_KEYCODE, true, mask);
    session.handle(enter.clone());
    session.handle(KeyEvent { pressed: false, ..enter });
    let up = key(&session, name, keycode, false, mask);
    session.handle(up);
    session.idle(2.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "jr");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn the_hook_keeps_back_only_the_enter_chords_the_backend_types_again() {
    let mut bundle = Bundle::load(None);
    let session = bundle.session("Telegram", 0, Vec::new());
    let letter = KeyEvent { character: "j".to_owned(), ..key(&session, "j", KEYS[0].keycode, true, 0) };
    let chord = |name: &str, keycode: u32, state: u32| key(&session, name, keycode, true, state);
    // The backend of the session types no chord again: an Enter with Ctrl goes on to the window, as before.
    let plain = session.core.shared.clone();
    assert_eq!(plain.consumes_key(&letter), KeyDisposition::Pass);
    assert_eq!(plain.consumes_key(&chord("Return", RETURN_KEYCODE, CONTROL_MASK)), KeyDisposition::Pass);
    assert_eq!(plain.consumes_key(&chord("Return", RETURN_KEYCODE, 0)), KeyDisposition::Defer);
    // One that does keeps back Enter and the keypad's Enter with Ctrl, Shift and Cmd, alone or together, as a plain one:
    // when a key was typed after the last Enter kept back.
    session.backend.set_kept_enter_modifiers(KEPT);
    let kept = Shared::new(session.core.settings.clone(), session.core.backend.clone(), session.core.clock.clone(), 2, EngineSnapshot::default());
    for state in [CONTROL_MASK, SHIFT_MASK, SUPER_MASK, state_of(&[CONTROL, SHIFT]), KEPT] {
        for name in ["Return", "KP_Enter"] {
            assert_eq!(kept.consumes_key(&letter), KeyDisposition::Pass);
            assert_eq!(kept.consumes_key(&chord(name, RETURN_KEYCODE, state)), KeyDisposition::Defer, "{name} {state}");
            assert_eq!(kept.consumes_key(&chord(name, RETURN_KEYCODE, state)), KeyDisposition::Pass, "{name} {state}");
        }
    }
    // Alt+Enter, with Ctrl or without, Tab with a modifier and a letter with Ctrl go on to the window.
    for (name, keycode, state) in [
        ("Return", RETURN_KEYCODE, ALT_MASK),
        ("Return", RETURN_KEYCODE, ALT_MASK | CONTROL_MASK),
        ("KP_Enter", RETURN_KEYCODE, ALT_MASK),
        ("Tab", TAB_KEYCODE, CONTROL_MASK),
        ("Tab", TAB_KEYCODE, SHIFT_MASK),
        ("c", KEYS[0].keycode, CONTROL_MASK),
    ] {
        assert_eq!(kept.consumes_key(&letter), KeyDisposition::Pass);
        assert_eq!(kept.consumes_key(&chord(name, keycode, state)), KeyDisposition::Pass, "{name} {state}");
    }
    // A rule offer is answered by Enter alone. Ctrl+Enter is no answer: it is kept back as any, and the offer no longer
    // takes the next Enter.
    let offered_until = (session.core.clock)() + 1.0;
    kept.set_prompt_key_deadline(offered_until);
    assert_eq!(kept.consumes_key(&chord("Return", RETURN_KEYCODE, 0)), KeyDisposition::Consume);
    assert_eq!(kept.consumes_key(&letter), KeyDisposition::Pass);
    kept.set_prompt_key_deadline(offered_until);
    assert_eq!(kept.consumes_key(&chord("Return", RETURN_KEYCODE, CONTROL_MASK)), KeyDisposition::Defer);
    assert_eq!(kept.consumes_key(&chord("Return", RETURN_KEYCODE, 0)), KeyDisposition::Pass);
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn ctrl_enter_set_as_a_hotkey_of_the_program_is_that_hotkey() {
    let mut bundle = Bundle::load(None);
    let session = bundle.session("Telegram", 0, Vec::new());
    session.core.settings.write(HOTKEYS_CONVERT_LAST, "Ctrl+Return".to_owned(), false).expect("in memory");
    session.backend.set_kept_enter_modifiers(KEPT);
    let shared = Shared::new(session.core.settings.clone(), session.core.backend.clone(), session.core.clock.clone(), 2, EngineSnapshot::default());
    let letter = KeyEvent { character: "j".to_owned(), ..key(&session, "j", KEYS[0].keycode, true, 0) };
    assert_eq!(shared.consumes_key(&letter), KeyDisposition::Pass);
    // The backend leaves the program's hotkeys to the window, and the engine answers this one as the hotkey.
    assert_eq!(shared.consumes_key(&key(&session, "Return", RETURN_KEYCODE, true, CONTROL_MASK)), KeyDisposition::Pass);
    // Shift+Enter is no such hotkey: it is kept back.
    assert_eq!(shared.consumes_key(&key(&session, "Return", RETURN_KEYCODE, true, SHIFT_MASK)), KeyDisposition::Defer);
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn a_shortcut_still_ends_the_word_it_follows() {
    // Ctrl, Alt and Cmd with a key the hook let through may paste, cut or move the caret: the word typed before is over,
    // and the Enter after it has nothing to convert.
    let mut bundle = Bundle::load(None);
    for (name, keycode, mask) in [CONTROL, ALT, SUPER] {
        let mut session = bundle.session("Telegram", 0, Vec::new());
        type_keys(&mut session, "jr");
        let down = key(&session, name, keycode, true, mask);
        session.handle(down);
        let shortcut = KeyEvent { character: "c".to_owned(), ..key(&session, "c", KEYS[0].keycode, true, mask) };
        session.handle(shortcut.clone());
        session.handle(KeyEvent { pressed: false, ..shortcut });
        let up = key(&session, name, keycode, false, mask);
        session.handle(up);
        let enter = KeyEvent { deferred: true, ..key(&session, "Return", RETURN_KEYCODE, true, 0) };
        session.backend.watch_enter(enter.clone());
        session.handle(enter.clone());
        session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
        session.idle(0.2);
        assert_eq!(session.backend.stop_watching_enter().as_deref(), Some("jr"), "{name}");
        bundle.give_back(session);
    }
    bundle.clean();
}
