//! The Russian layout given back after an English word in a Russian line (`give_layout_back`): the program turned the English one on for
//! that word, and the next word is typed in Russian from its first letter. What the person does right after the return, an undo, Pause,
//! Backspace, a layout picked by hand, goes on from the layout that is on then.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_CORRECT_ON_SPACE, DETECTION_EARLY_SWITCH, DETECTION_LAYOUT_BACK, DIAGNOSTICS_TECHNICAL_LOGGING, EXCLUSIONS_APPLICATIONS};
use ks_replay::harness::{Bundle, PAUSE_KEYCODE, Session, key_for_group};

const ENGLISH: i32 = 0;
const RUSSIAN: i32 = 1;

/// What a person does.
#[derive(Clone, Copy)]
enum Step<'a> {
    /// Types a text without a look at the layout: letters by the keys of their script, signs by those of the Russian layout.
    Type(&'a str),
    /// The same with the signs by the keys of the English layout.
    EnglishSigns(&'a str),
    /// Types a text with the key after each space down before the space is up.
    Rolled(&'a str),
    /// Types a text with every key down before the one before it is up.
    Held(&'a str),
    Pick(i32),
    Undo,
    Pause,
    Backspace(usize),
    /// The hands rest for longer than a pause takes to decide a word.
    Rest,
    /// They rest for longer than a sign waits for the word after it.
    LongRest,
}
use Step::{Backspace, EnglishSigns, Held, LongRest, Pause, Pick, Rest, Rolled, Type, Undo};

/// The key of `character`, as it comes in the layout that is on: a letter by the key of its script, a sign by that of the layout `signs`.
fn key(session: &Session, character: char, signs: i32) -> KeyEvent {
    let layout = if character.is_ascii_alphabetic() { ENGLISH } else if character.is_alphabetic() || character == ' ' { RUSSIAN } else { signs };
    let physical = key_for_group(usize::try_from(layout).expect("a layout"), character).expect("a key of the layout");
    let (group, strings) = (session.backend.group(), physical.strings());
    KeyEvent {
        pressed: true,
        keycode: physical.keycode,
        key_name: if character == ' ' { "space".to_owned() } else { character.to_string() },
        character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
        characters: strings,
        group,
        state: if physical.shift { SHIFT_MASK } else { 0 },
        ..KeyEvent::default()
    }
}

fn type_keys(session: &mut Session, text: &str, signs: i32) {
    for character in text.chars() {
        let pressed = key(session, character, signs);
        session.tap(pressed);
        if character == ' ' {
            session.idle(0.3);
        }
    }
}

/// Types `text` with each space (`every`: with each key) still down as the next key goes down.
fn roll_keys(session: &mut Session, text: &str, every: bool) {
    let mut space: Option<KeyEvent> = None;
    for character in text.chars() {
        let pressed = key(session, character, RUSSIAN);
        session.advance(0.03);
        session.backend.type_key(&pressed);
        session.handle(pressed.clone());
        if let Some(space) = space.take() {
            session.advance(0.03);
            session.handle(KeyEvent { pressed: false, ..space });
        }
        if every || character == ' ' {
            space = Some(pressed);
        } else {
            session.advance(0.03);
            session.handle(KeyEvent { pressed: false, ..pressed });
            session.idle(0.02);
        }
    }
    if let Some(space) = space {
        session.handle(KeyEvent { pressed: false, ..space });
    }
}

/// The field and its layout after `steps` from an empty field with the Russian layout on.
fn after(bundle: &mut Bundle, early: bool, prepare: impl Fn(&mut Session), steps: &[Step<'_>]) -> (String, i32) {
    let mut session = bundle.session("firefox", RUSSIAN, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, early, false).expect("in memory");
    prepare(&mut session);
    for step in steps {
        match *step {
            Type(text) => type_keys(&mut session, text, RUSSIAN),
            EnglishSigns(text) => type_keys(&mut session, text, ENGLISH),
            Rolled(text) => roll_keys(&mut session, text, false),
            Held(text) => roll_keys(&mut session, text, true),
            Pick(layout) => session.select_layout(layout),
            Undo => {
                session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
                session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
            }
            Pause => session.tap_named("Pause"),
            Backspace(times) => (0..times).for_each(|_| session.tap_named("BackSpace")),
            Rest => session.idle(2.0),
            LongRest => session.idle(120.0),
        }
        session.idle(0.5);
    }
    assert_eq!(session.core.learning.count(), 0, "nothing the person did makes a rule of the word");
    let result = (session.backend.text().iter().collect(), session.backend.group());
    bundle.give_back(session);
    result
}

/// `after` with the early switch and without it, which come to the same.
fn comes_out(bundle: &mut Bundle, steps: &[Step<'_>], text: &str, layout: i32) {
    for early in [true, false] {
        assert_eq!(after(bundle, early, |_| {}, steps), (text.to_owned(), layout), "early={early}");
    }
}

#[test]
fn the_russian_layout_is_on_again_after_the_space() {
    let mut bundle = Bundle::load(None);
    for text in ["поставь docker ", "поставь docker на ", "это docker. ", "в docker, потом в nginx ", "через css это "] {
        comes_out(&mut bundle, &[Type(text)], text, RUSSIAN);
    }
    // The English one stays after a word another English one often follows, after a second English word, at the start of a line, and where
    // the setting says so.
    comes_out(&mut bundle, &[Type("ставлю visual ")], "ставлю visual ", ENGLISH);
    comes_out(&mut bundle, &[Type("поставь docker nginx ")], "поставь docker nginx ", ENGLISH);
    comes_out(&mut bundle, &[Type("docker ")], "docker ", ENGLISH);
    let off = |session: &mut Session| session.core.settings.write(DETECTION_LAYOUT_BACK, false, false).expect("in memory");
    for early in [true, false] {
        assert_eq!(after(&mut bundle, early, off, &[Type("поставь docker ")]), ("поставь docker ".to_owned(), ENGLISH));
        assert_eq!(after(&mut bundle, early, off, &[Type("поставь docker на сервер ")]), ("поставь docker на сервер ".to_owned(), RUSSIAN));
        // A part of a joined word keeps the way it had: the hyphen erased, the ending is typed in Russian.
        assert_eq!(after(&mut bundle, early, off, &[Type("это docker-"), Backspace(1)]).1, after(&mut bundle, early, |_| {}, &[Type("это docker-"), Backspace(1)]).1);
    }
    // Nothing is corrected at a space, and nothing in an excluded program: the layout is not given back there either.
    let at_no_space = |session: &mut Session| session.core.settings.write(DETECTION_CORRECT_ON_SPACE, false, false).expect("in memory");
    assert_eq!(after(&mut bundle, true, at_no_space, &[Type("поставь docker ")]), ("поставь docker ".to_owned(), ENGLISH));
    let excluded = |session: &mut Session| session.core.settings.write(EXCLUSIONS_APPLICATIONS, vec!["firefox".to_owned()], false).expect("in memory");
    assert_eq!(after(&mut bundle, true, excluded, &[Type("поставь docker ")]), ("поставь вщслук ".to_owned(), RUSSIAN));
    // It stays after a word of Russian letters that is no Russian word: an English one nobody knew stands so in an English line.
    comes_out(&mut bundle, &[Type("docker "), Pick(RUSSIAN), Type("зщклы nginx ")], "docker зщклы nginx ", ENGLISH);
    comes_out(&mut bundle, &[Type("docker "), Pick(RUSSIAN), Type("на nginx ")], "docker на nginx ", RUSSIAN);
    // Two words that go into English together are an English phrase.
    comes_out(&mut bundle, &[Type("вот if hello ")], "вот if hello ", ENGLISH);
    // A Russian word among English ones does not make the line Russian.
    comes_out(&mut bundle, &[Type("he left the "), Pick(RUSSIAN), Type("рук nginx ")], "he left the рук nginx ", ENGLISH);
    // A layout picked by hand is the person's, and stays.
    comes_out(&mut bundle, &[Type("поставь "), Pick(ENGLISH), Type("docker ")], "поставь docker ", ENGLISH);
    bundle.clean();
}

#[test]
fn what_the_person_does_right_after_goes_on_from_there() {
    let mut bundle = Bundle::load(None);
    comes_out(&mut bundle, &[Type("поставь docker "), Undo, Type("на сервер ")], "поставь вщслук на сервер ", RUSSIAN);
    comes_out(&mut bundle, &[Type("это docker. "), Undo, Type("на ")], "это вщслук. на ", RUSSIAN);
    comes_out(&mut bundle, &[Type("в docker, "), Undo, Type("на ")], "в вщслук, на ", RUSSIAN);
    comes_out(&mut bundle, &[Type("поставь docker на"), Undo], "поставь вщслук на", RUSSIAN);
    comes_out(&mut bundle, &[Type("поставь docker "), Pause, Type("на сервер ")], "поставь вщслук на сервер ", RUSSIAN);
    // Backspace into the word: its layout comes back with it, and goes again after it.
    comes_out(&mut bundle, &[Type("поставь docker "), Backspace(1)], "поставь docker", ENGLISH);
    comes_out(&mut bundle, &[Type("поставь docker "), Backspace(3), Type("er на ")], "поставь docker на ", RUSSIAN);
    comes_out(&mut bundle, &[Type("поставь docker на"), Backspace(3)], "поставь docker", ENGLISH);
    // Past a word finished after it, it is followed no more, and typed again it comes out as it did.
    comes_out(&mut bundle, &[Type("поставь docker на "), Backspace(10), Type("docker на ")], "поставь docker на ", RUSSIAN);
    // Erased whole and typed again, by the same keys as the first time: it is no word the person keeps in Russian letters.
    comes_out(&mut bundle, &[Type("поставь docker "), Backspace(7), Type("docker на ")], "поставь docker на ", RUSSIAN);
    // The English layout picked by hand stays the person's, Backspace or not.
    comes_out(&mut bundle, &[Type("поставь docker "), Pick(ENGLISH), Backspace(1), Type(" ")], "поставь docker ", ENGLISH);
    // A layout that comes later than it was asked for is still the program's: the next word is corrected as any other.
    for early in [true, false] {
        let mut session = bundle.session("firefox", RUSSIAN, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, early, false).expect("in memory");
        type_keys(&mut session, "поставь docker ", RUSSIAN);
        session.backend.set_unconfirmed(true);
        session.tap_named("BackSpace");
        session.backend.set_unconfirmed(false);
        assert!(session.core.manual_layout_group.is_none(), "early={early}: no layout picked by hand");
        bundle.give_back(session);
    }
    // Put right at a pause, before its end, and with its capitals.
    comes_out(&mut bundle, &[Type("поставь docker"), Rest, Type(" "), Undo, Type("на ")], "поставь вщслук на ", RUSSIAN);
    comes_out(&mut bundle, &[Type("поставь DOcker ")], "поставь Docker ", RUSSIAN);
    // The signs after the word stay with it, whichever layout they were typed for.
    comes_out(&mut bundle, &[Type("поставь docker, на "), Undo], "поставь вщслук, на ", RUSSIAN);
    assert_eq!(after(&mut bundle, true, |_| {}, &[Type("это docker"), EnglishSigns(", "), Type("на "), Undo]), ("это вщслук, на ".to_owned(), RUSSIAN));
    // Picked by hand, the English layout holds for the next word.
    comes_out(&mut bundle, &[Type("поставь docker "), Pick(ENGLISH), Type("studio ")], "поставь docker studio ", ENGLISH);
    comes_out(&mut bundle, &[Type("поставь docker "), Pick(RUSSIAN), Type("на ")], "поставь docker на ", RUSSIAN);
    bundle.clean();
}

/// A scrap of a Russian word the program converted is taken back by the Russian word after it, though nobody typed that one in the wrong
/// layout.
#[test]
fn a_russian_word_typed_after_the_return_takes_a_scrap_back() {
    let mut bundle = Bundle::load(None);
    for text in ["Зимой ноч ь длиннее ", "купи сол ь и хлеб ", "Мы видели н корабль вдали "] {
        comes_out(&mut bundle, &[Type(text)], text, RUSSIAN);
    }
    bundle.clean();
}

/// The second English word of a name is typed in the Russian layout that came back after the first, and a Russian word after it leaves it.
#[test]
fn a_second_english_word_stays_before_a_russian_one() {
    let mut bundle = Bundle::load(None);
    for text in ["сделай для nginx bot и всё ", "открой наш telegram bot и смотри ", "поставь docker nginx на сервер "] {
        comes_out(&mut bundle, &[Type(text)], text, RUSSIAN);
    }
    bundle.clean();
}

/// The signs and numbers after the word by the keys of the English layout, which was left on for them before.
#[test]
fn signs_typed_for_the_english_layout_after_the_word() {
    let mut bundle = Bundle::load(None);
    for text in ["ставлю docker , и ", "ставлю docker . и ", "ставлю docker .. и ", "ставлю docker : и ", "ставлю node 24, но ", "ставлю node 5.5, но ", "ставлю node 5.5 и ", "ставлю node 5.5 5.5 и ", "ставлю node - 10, и ", "ставлю docker > и ", "ставлю docker { и "] {
        comes_out(&mut bundle, &[EnglishSigns(text)], text, RUSSIAN);
    }
    // A number left at a pause is put right there, and typed on after it.
    comes_out(&mut bundle, &[EnglishSigns("ставлю docker 5.5"), Rest], "ставлю docker 5.5", RUSSIAN);
    comes_out(&mut bundle, &[EnglishSigns("ставлю docker 5.5"), Rest, EnglishSigns(".1 и ")], "ставлю docker 5.5.1 и ", RUSSIAN);
    comes_out(&mut bundle, &[EnglishSigns("ставлю docker 5.5"), Rest, Backspace(1), Type("6, но ")], "ставлю docker 5.6, но ", RUSSIAN);
    comes_out(&mut bundle, &[EnglishSigns("ставлю docker б"), Rest], "ставлю docker б", RUSSIAN);
    comes_out(&mut bundle, &[EnglishSigns("вышла версия 5.5"), Rest], "вышла версия 5ю5", RUSSIAN);
    // After a Russian word the letters of those keys stay, and those that Russian text writes alone stay after an English one.
    for text in ["в доме 24б и ", "переходим на plan Б сразу ", "это docker ХХ века "] {
        comes_out(&mut bundle, &[Type(text)], text, RUSSIAN);
    }
    bundle.clean();
}

/// The next key is down before the space is up: it follows the space typed again.
#[test]
fn keys_that_overlap_at_the_space() {
    let mut bundle = Bundle::load(None);
    for text in ["поставь docker на сервер ", "это docker, но не nginx ", "это docker. Потом ", "ставлю visual studio и всё ", "порты docker 80, 443 и вот ", "поставь docker  на "] {
        comes_out(&mut bundle, &[Rolled(text)], text, RUSSIAN);
    }
    bundle.clean();
}

/// The key of the comma is that of the question mark in the English layout, and whoever sees that layout on ends a question with it. The
/// word after it tells them apart: a comma goes on with a small letter or a number.
#[test]
fn a_question_mark_after_an_english_word_waits_for_the_next_one() {
    let mut bundle = Bundle::load(None);
    comes_out(&mut bundle, &[EnglishSigns("это про docker? ")], "это про docker? ", RUSSIAN);
    comes_out(&mut bundle, &[EnglishSigns("это про docker? "), Rest], "это про docker? ", RUSSIAN);
    comes_out(&mut bundle, &[EnglishSigns("это про docker? "), Type("Или нет ")], "это про docker? Или нет ", RUSSIAN);
    comes_out(&mut bundle, &[Type("поставь docker, "), Rest, Type("потом nginx ")], "поставь docker, потом nginx ", RUSSIAN);
    comes_out(&mut bundle, &[Type("поставь docker, nginx, и ")], "поставь docker, nginx, и ", RUSSIAN);
    comes_out(&mut bundle, &[Type("порты docker, 80 и ")], "порты docker, 80 и ", RUSSIAN);
    comes_out(&mut bundle, &[Type("поставь docker, HTML, CSS. ")], "поставь docker, HTML, CSS. ", ENGLISH);
    comes_out(&mut bundle, &[Type("поставь docker, \"потом\" и ")], "поставь docker, \"потом\" и ", RUSSIAN);
    comes_out(&mut bundle, &[Type("поставь docker, (потом) и ")], "поставь docker, (потом) и ", RUSSIAN);
    comes_out(&mut bundle, &[Type("знаю вообще HTML, CSS. ")], "знаю вообще HTML, CSS. ", ENGLISH);
    comes_out(&mut bundle, &[EnglishSigns("это про docker? "), LongRest, Type("но ")], "это про docker? но ", RUSSIAN);
    comes_out(&mut bundle, &[Type("поставь docker, "), Held("и "), Type("nginx ")], "поставь docker, и nginx ", RUSSIAN);
    let logged = |session: &mut Session| session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    assert_eq!(after(&mut bundle, true, logged, &[Type("поставь docker, но ")]).0, "поставь docker, но ");
    // The letters after it are the word of the next key all the same: Pause converts the whole of it.
    comes_out(&mut bundle, &[Type("в docker, и "), Pause], "в docker, b ", ENGLISH);
    bundle.clean();
}

/// Pause and undo take back a word with the signs after it. A sign changed where no word is in reach they give back alone.
#[test]
fn pause_and_undo_give_a_sign_back_where_no_word_is_in_reach() {
    let mut bundle = Bundle::load(None);
    for (early, expected) in [(true, "вызови вщслук(). "), (false, "вызови docker()/ ")] {
        for back in [Pause, Undo] {
            assert_eq!(after(&mut bundle, early, |_| {}, &[Type("вызови docker(). "), back]).0, expected, "early={early}");
        }
    }
    // The Russian layout has no key for `^` and `$`: they go back by their own, and it stays on.
    comes_out(&mut bundle, &[Type("укажи save(docker: "), Undo], "укажи save(docker^ ", RUSSIAN);
    comes_out(&mut bundle, &[Type("вызови save(docker); "), Undo, Type("и ")], "вызови save(docker)$ и ", RUSSIAN);
    // Nor does the layout picked by hand change with such a sign. The program writes down that it gave one back.
    let off = |session: &mut Session| {
        session.core.settings.write(DETECTION_LAYOUT_BACK, false, false).expect("in memory");
        session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    };
    for on in [RUSSIAN, ENGLISH] {
        let shown = after(&mut bundle, true, off, &[Type("укажи save(docker: "), Pick(on), Undo]);
        assert_eq!(shown, ("укажи save(docker^ ".to_owned(), on));
    }
    for back in [Pause, Undo] {
        comes_out(&mut bundle, &[Type("это docker. "), back], "это вщслук. ", RUSSIAN);
        comes_out(&mut bundle, &[Type("вернёт "), EnglishSigns("ХЪ "), back], "вернёт ХЪ ", RUSSIAN);
        // Any key after the sign is the text the person goes on with.
        comes_out(&mut bundle, &[Type("вызови docker(). На "), Pause], "вызови docker(). Yf ", ENGLISH);
    }
    bundle.clean();
}

/// Erased and typed again, the sign is what the person means.
#[test]
fn a_sign_typed_again_after_its_correction_stays() {
    let mut bundle = Bundle::load(None);
    comes_out(&mut bundle, &[EnglishSigns("папка docker/ "), Backspace(2), EnglishSigns("/ "), Type("и всё ")], "папка docker/ и всё ", RUSSIAN);
    assert_eq!(after(&mut bundle, true, |_| {}, &[Type("это docker?"), Backspace(1), EnglishSigns("& "), Type("и всё ")]).0, "это docker& и всё ");
    // The comma that went in with the next word, erased with it.
    comes_out(&mut bundle, &[Type("поставь docker, nginx "), Backspace(8), EnglishSigns("? github ")], "поставь docker? github ", ENGLISH);
    // At another place the same sign is put right as any other.
    for early in [true, false] {
        assert_eq!(after(&mut bundle, early, |_| {}, &[EnglishSigns("папка docker/ "), Backspace(2), EnglishSigns("/ "), Type("и nginx. ")]).0, "папка docker/ и nginx. ", "early={early}");
    }
    bundle.clean();
}

/// A letter that waited for the next word is put right beside it. The next word had changed at its own first letters, rightly, and stays.
#[test]
fn pause_and_undo_leave_the_next_word_that_was_put_right_before() {
    let mut bundle = Bundle::load(None);
    for (text, given_back) in [("nginx и много ", "nginx b много "), ("Docker я вообще ", "Docker z вообще ")] {
        assert_eq!(after(&mut bundle, true, |_| {}, &[Type(text)]).0, text);
        for back in [Pause, Undo] {
            assert_eq!(after(&mut bundle, true, |_| {}, &[Type(text), back]), (given_back.to_owned(), RUSSIAN));
        }
        assert_eq!(after(&mut bundle, true, |_| {}, &[Type(text), Pause, Pause]).0, text, "the next press converts them again");
    }
    bundle.clean();
}
