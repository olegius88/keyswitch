//! A short word that waits for the word after it (the model asks for its neighbour) does not hold back the early switch
//! of that word. `ok c ljrevtynfwbtq` typed in the English layout stayed in English to the end of the long word: the letter
//! waited, and while it waited no word was switched early, so the person typed the whole word without seeing it. The
//! word after the letter switches while it is typed, and the letter goes with it at its space (`resolve_context_wait`,
//! the word switched early).
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use std::sync::Arc;

use ks_engine::engine::Update;
use ks_replay::harness::{Bundle, KEYS, Session, UnreadField};

const ENGLISH: i32 = 0;
const RUSSIAN: i32 = 1;

fn press(session: &mut Session, english: char) {
    let key = KEYS.iter().find(|key| key.characters[0] == english).expect("a key of the US layout");
    let group = session.backend.group();
    let strings = key.strings();
    session.tap(KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: english.to_string(),
        character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
        characters: strings,
        group,
        state: if key.shift { SHIFT_MASK } else { 0 },
        ..KeyEvent::default()
    });
}

fn shown(session: &Session) -> String {
    session.backend.text().iter().collect()
}

/// The keys of `typed` pressed into an empty field in the English layout, a tenth of a second apart, and whether the
/// letter waited for its word: what the field shows right before the last space, and at the end.
fn typed(bundle: &mut Bundle, typed: &str) -> (String, String) {
    let mut session = bundle.session("Telegram", ENGLISH, Vec::new());
    let body = typed.strip_suffix(' ').expect("the keys end with a space");
    let letter_at = body.rfind(' ').expect("a word after the letter");
    for (at, character) in body.char_indices() {
        press(&mut session, character);
        session.idle(if character == ' ' { 0.3 } else { 0.1 });
        if at == letter_at {
            assert!(session.core.context_waiting.is_some(), "{typed}: the letter waits for the word after it");
        }
    }
    let before_space = shown(&session);
    press(&mut session, ' ');
    session.idle(3.0);
    let after = shown(&session);
    bundle.give_back(session);
    (before_space, after)
}

fn cyrillic(text: &str) -> bool {
    text.chars().any(|character| matches!(character, 'а'..='я' | 'ё'))
}

#[test]
fn the_word_after_a_waiting_word_switches_while_it_is_typed() {
    let mut bundle = Bundle::load(None);
    for start in ["ok ", "test ", "the "] {
        for (keys, ends) in [("c ljrevtynfwbtq ", "с документацией "), ("d ghjuhfvvt ", "в программе "), ("b ghjdthm ", "и проверь ")] {
            let (before, after) = typed(&mut bundle, &format!("{start}{keys}"));
            let word = before.rsplit(' ').next().unwrap_or_default();
            assert!(cyrillic(word), "{start}{keys}: the word after the letter switched while it was typed: {before:?}");
            assert_eq!(after, format!("{start}{ends}"), "{start}{keys}");
        }
        // The letter of an English phrase: nothing switches, while it is typed or after.
        for keys in ["c programming ", "b testing "] {
            let (before, after) = typed(&mut bundle, &format!("{start}{keys}"));
            assert!(!cyrillic(&before), "{start}{keys}: {before:?}");
            assert_eq!(after, format!("{start}{keys}"), "{start}{keys}");
        }
    }
    bundle.clean();
}

/// The person stops for thought in the middle of the word after the letter, once it has switched: the stop decides the
/// pair, as it did when the word converted only there.
#[test]
fn a_stop_in_the_switched_word_converts_the_waiting_word_with_it() {
    let mut bundle = Bundle::load(None);
    for (keys, ends) in [("ok d ghjtr", "ok в проек"), ("test b ghjd", "test и пров"), ("the c ljrevty", "the с докумен"), ("ok d ghjtrn,", "ok в проектб")] {
        let mut session = bundle.session("Telegram", ENGLISH, Vec::new());
        for character in keys.chars() {
            press(&mut session, character);
            session.idle(if character == ' ' { 0.3 } else { 0.1 });
        }
        session.idle(4.0);
        assert_eq!(shown(&session), ends, "{keys}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A sign typed after the switched word stays as typed, and the waiting word still goes with the word: English typed in
/// the Russian layout into a field no reader reads, where the first word waits for the next one.
#[test]
fn a_sign_after_the_switched_word_keeps_the_waiting_word_with_it() {
    let mut bundle = Bundle::load(None);
    for (application, keys) in [("gnome-terminal", "the quick... "), ("gnome-terminal", "the quick, "), ("Telegram", "is working... ")] {
        let mut session = bundle.session(application, RUSSIAN, Vec::new());
        session.core.context_policy.reader = Some(Arc::new(UnreadField));
        let body = keys.strip_suffix(' ').expect("the keys end with a space");
        let first_space = body.find(' ').expect("two words");
        for (at, character) in body.char_indices() {
            press(&mut session, character);
            session.idle(if character == ' ' { 0.3 } else { 0.1 });
            if at == first_space {
                assert!(session.core.context_waiting.is_some(), "{keys}: the first word waits for the next one");
            }
        }
        let before_space = shown(&session);
        assert!(!cyrillic(before_space.rsplit(' ').next().unwrap_or_default()), "{keys}: the second word switched: {before_space:?}");
        press(&mut session, ' ');
        session.idle(3.0);
        assert_eq!(shown(&session), keys, "{application}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A word waits while the next word is typed in a layout that needs no switch: the early switch is asked about that word
/// now and keeps it, and the pair ends as it did when nothing was asked while a word waited. `tot` before `ghbdtn` is
/// `еще привет`; `z` before a word the person typed in the Russian layout is `я`; `If not,` typed in the Russian layout
/// stays English with the word after it.
#[test]
fn a_waiting_word_before_a_word_that_needs_no_switch_ends_as_before() {
    let mut bundle = Bundle::load(None);
    for (application, group, keys, then_russian, ends) in [
        ("Telegram", ENGLISH, "tot ghbdtn ", "", "еще привет "),
        ("firefox", ENGLISH, "tot ghbdtn ", "", "еще привет "),
        ("Telegram", ENGLISH, "z ", "ctujlyz ", "я сегодня "),
        ("Telegram", RUSSIAN, "If not, ", "", "If not, "),
        ("Telegram", RUSSIAN, "If not, you ", "", "If not, you "),
    ] {
        let mut session = bundle.session(application, group, Vec::new());
        for character in keys.chars() {
            press(&mut session, character);
            session.idle(if character == ' ' { 0.3 } else { 0.1 });
        }
        if !then_russian.is_empty() {
            assert!(session.core.context_waiting.is_some(), "{keys}: the word waits for the next one");
            session.backend.set_group(RUSSIAN);
            session.core.update(Update { current_group: Some(i64::from(RUSSIAN)), ..Update::default() });
            for character in then_russian.chars() {
                press(&mut session, character);
                session.idle(if character == ' ' { 0.3 } else { 0.1 });
            }
        }
        session.idle(3.0);
        assert_eq!(shown(&session), ends, "{application} {keys}{then_russian}");
        bundle.give_back(session);
    }
    bundle.clean();
}


/// Where no word waits, or the waiting word stays as typed beside the switched one, the stop and the sign leave the pair
/// as it is: the switched word is already in its layout, and the word before it keeps its own.
#[test]
fn a_stop_or_a_sign_with_no_word_to_take_along_leaves_the_text() {
    let mut bundle = Bundle::load(None);
    for (group, unread, keys, stop, ends) in [
        (ENGLISH, false, "ghjtr", true, "проек"),
        (ENGLISH, false, "ok ghjtr", true, "ok проек"),
        (ENGLISH, false, "ok hello", true, "ok hello"),
        (ENGLISH, false, "ghjdthm! ", false, "проверь! "),
        (RUSSIAN, true, "quick... ", false, "quick... "),
    ] {
        let mut session = bundle.session("Telegram", group, Vec::new());
        if unread {
            session.core.context_policy.reader = Some(Arc::new(UnreadField));
        }
        for character in keys.chars() {
            press(&mut session, character);
            session.idle(if character == ' ' { 0.3 } else { 0.1 });
        }
        session.idle(if stop { 7.0 } else { 3.0 });
        assert_eq!(shown(&session), ends, "{keys}");
        bundle.give_back(session);
    }
    bundle.clean();
}
