//! Keys off a word's end that are signs in the other layout are split off it, and the model is asked about the word
//! without them (`replayed_signs`): `руддщб` is `hello,`. A short token Russian text writes whole is a word as it is:
//! `вшэ` ends with the key of `'`, and asked about as `вш` it came out `di'`; so is an abbreviation in capitals. A word its
//! first letters turned is asked about whole where nothing tells whether its last key is a sign.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::{Arc, Mutex};

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::DETECTION_EARLY_SWITCH;
use ks_context::{ContextAction, ContextPrediction};
use ks_replay::harness::{Bundle, KEYS};

const ENGLISH: usize = 0;
const RUSSIAN: usize = 1;

/// What the model is asked about while `text` is typed with the keys of a layout, it keeping every word.
fn asked(bundle: &mut Bundle, layout: usize, text: &str) -> Vec<String> {
    asked_waiting(bundle, layout, text, "")
}

/// `asked`, the model waiting about the one word given.
fn asked_waiting(bundle: &mut Bundle, layout: usize, text: &str, waits: &'static str) -> Vec<String> {
    let group = i32::from(layout == RUSSIAN);
    let mut session = bundle.session("app", group, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    let originals = Arc::new(Mutex::new(Vec::new()));
    let seen = originals.clone();
    session.core.context_policy.model.as_mut().expect("a model").answer = Some(Arc::new(move |item| {
        seen.lock().expect("not poisoned").push(item.original.clone());
        let action = if item.original == waits { ContextAction::Wait } else { ContextAction::Keep };
        ContextPrediction { action, probability: 1.0, probabilities: [1.0, 0.0, 0.0, 0.0], model_version: "test".to_owned(), supported: true, doubted: false, latin_name: false, taken_back: false }
    }));
    for character in text.chars() {
        let key = KEYS.iter().find(|key| key.characters[layout] == character).unwrap_or_else(|| panic!("no key types {character:?}"));
        let strings = key.strings();
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: key.characters[0].to_string(),
            character: strings[layout].clone(),
            characters: strings,
            group,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        });
    }
    session.idle(1.0);
    if waits.is_empty() {
        assert_eq!(session.backend.text().iter().collect::<String>(), text, "kept as typed");
    }
    session.core.context_policy.model.as_mut().expect("a model").answer = None;
    bundle.give_back(session);
    let asked = originals.lock().expect("not poisoned").clone();
    asked
}

#[test]
fn a_short_token_russian_text_writes_whole_is_asked_about_whole() {
    let mut bundle = Bundle::load(None);
    let whole = asked(&mut bundle, RUSSIAN, "поступил в вшэ ");
    assert!(whole.contains(&"вшэ".to_owned()), "{whole:?}");
    assert!(!whole.contains(&"вш".to_owned()), "{whole:?}");
    // A token no table counts still loses the signs off its end: `руддщб` is asked about as `руддщ` (`hello`).
    let split = asked(&mut bundle, RUSSIAN, "руддщб ");
    assert!(split.contains(&"руддщ".to_owned()), "{split:?}");
    bundle.clean();
}

/// What stands in the field after the keys of `text` in the Russian layout, that layout on at first, with the installed pair.
fn comes_out(bundle: &mut Bundle, text: &str) -> String {
    let mut session = bundle.session("app", 1, Vec::new());
    for character in text.chars() {
        let key = KEYS.iter().find(|key| key.characters[RUSSIAN] == character).unwrap_or_else(|| panic!("no key types {character:?}"));
        let group = session.backend.group();
        let strings = key.strings();
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: key.characters[0].to_string(),
            character: strings[usize::try_from(group).expect("a layout")].clone(),
            characters: strings,
            group,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        });
        session.idle(0.1);
    }
    session.idle(1.0);
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

/// `движ` is short for a movement: no lexicon holds it, Russian text writes it, and nothing writes `ldb`, so its last letter is
/// no semicolon. It came out `ldb;`.
#[test]
fn a_word_text_writes_is_not_cut_where_nothing_writes_the_rest() {
    let mut bundle = Bundle::load(None);
    let whole = asked(&mut bundle, RUSSIAN, "движ ");
    assert!(whole.contains(&"движ".to_owned()) && !whole.contains(&"дви".to_owned()), "{whole:?}");
    // Russian text writes no `сымж`: it is `csv;`.
    let split = asked(&mut bundle, RUSSIAN, "сымж ");
    assert!(split.contains(&"сым".to_owned()), "{split:?}");
    // It writes `исх` now and then, and `bc` as well: the sign is in doubt, and the word is asked about without it first.
    let doubt = asked(&mut bundle, RUSSIAN, "исх ");
    assert!(doubt.contains(&"ис".to_owned()), "{doubt:?}");
    bundle.clean();
}

/// The first letters of a rare word may turn it (`аукш` begins no known word), and the last key of it be a letter or a sign: the
/// whole is asked about, and goes back. It stood as `ferinfqncrb[`. The keys of a name with a sign after it stay turned: the
/// name is known (`sql;`), or they read as no Russian word (`htmx.`).
#[test]
fn a_word_turned_by_its_start_is_asked_about_whole_where_its_last_key_is_in_doubt() {
    let mut bundle = Bundle::load(None);
    for (typed, meant) in [
        ("говоры аукштайтских деревень ", "говоры аукштайтских деревень "),
        ("аукштайтскую ", "аукштайтскую "),
        ("ыйдж ", "sql; "),
        ("тзьб ", "npm, "),
        ("реьчю ", "htmx. "),
        ("лныуднх ", "kysely[ "),
    ] {
        assert_eq!(comes_out(&mut bundle, typed), meant);
    }
    bundle.clean();
}

/// An abbreviation in capitals whose last letter is the key of a sign (`АЧХ` is `FX{`) is asked about whole where Russian
/// text spells it or the sign is one no word ends in (`ГТБ` is `UN<`); asked about as `АЧ` it came out `FX{`. A Latin
/// abbreviation and the sign after it are told apart as before: `ЫЙДЖ` is `SQL:`.
#[test]
fn an_abbreviation_in_capitals_is_not_cut_at_its_last_letter() {
    let mut bundle = Bundle::load(None);
    for (whole, cut) in [("АЧХ", "АЧ"), ("ТТХ", "ТТ"), ("ГТБ", "ГТ"), ("ОГЭ", "ОГ"), ("ПСЖ", "ПС")] {
        for typed in [format!("из {whole} "), format!("из {whole}"), format!("{whole} и ")] {
            let asked = asked(&mut bundle, RUSSIAN, &typed);
            assert!(asked.contains(&whole.to_owned()) && !asked.contains(&cut.to_owned()), "{typed:?}: {asked:?}");
        }
    }
    let name = asked(&mut bundle, RUSSIAN, "про ЫЙДЖ ");
    assert!(name.contains(&"ЫЙД".to_owned()), "{name:?}");
    bundle.clean();
}

/// The two-letter Russian words the lexicon names (`её`, `ох`, `ух`) end with a key that is a sign of the English layout:
/// first in a message they are one word, where a letter and a sign that make no word are asked about as the letter.
#[test]
fn a_two_letter_word_of_the_other_layout_is_not_cut_at_its_sign() {
    let mut bundle = Bundle::load(None);
    for (letter, whole) in [("t", "t`"), ("j", "j["), ("e", "e[")] {
        let asked = asked(&mut bundle, ENGLISH, &format!("{whole} "));
        assert!(asked.contains(&whole.to_owned()) && !asked.contains(&letter.to_owned()), "{whole}: {asked:?}");
    }
    let letter = asked(&mut bundle, ENGLISH, "g` ");
    assert!(!letter.contains(&"g`".to_owned()), "{letter:?}");
    bundle.clean();
}

/// A letter and a sign after a Latin word are asked about as the letter where their keys are a Russian word of two letters
/// (`R,` is `Кб`, `j,` is `об`): the model has a head for a word of one letter, and keeping it, it leaves the sign after it.
/// Any other answer leaves the two keys one word (`docker j, 'njv` is `docker об этом`), and so does a word that is not
/// Latin before them, after which no such question is asked.
#[test]
fn a_letter_and_a_sign_after_a_latin_word_are_asked_about_as_the_letter() {
    let mut bundle = Bundle::load(None);
    for (letter, whole) in [("R", "R,"), ("j", "j,"), ("E", "E;")] {
        // At the space after the sign, and on a pause with nothing after it.
        for typed in [format!("docker {whole} "), format!("docker {whole}")] {
            let kept = asked(&mut bundle, ENGLISH, &typed);
            assert!(kept.contains(&letter.to_owned()) && !kept.contains(&whole.to_owned()), "{typed:?}: {kept:?}");
            let waiting = asked_waiting(&mut bundle, ENGLISH, &typed, letter);
            assert!(waiting.contains(&letter.to_owned()) && waiting.contains(&whole.to_owned()), "{typed:?}: {waiting:?}");
        }
        let alone = asked(&mut bundle, ENGLISH, &format!("{whole} "));
        assert!(alone.contains(&whole.to_owned()), "{alone:?}");
    }
    bundle.clean();
}

/// A Russian word whose last letter is a sign of the English layout, in a form the lexicon lacks: `cthdbcf[` is `сервисах`,
/// not `сервиса[`, and `utythfwb.` is `генерацию`, not `генераци.`. A sign that is one is split off as before.
#[test]
fn a_word_of_the_other_layout_is_not_cut_at_its_last_letter() {
    let mut bundle = Bundle::load(None);
    let mut last = |text: &str| asked(&mut bundle, ENGLISH, text).pop().expect("a question");
    // Nor where the lexicon lacks the whole too and what the sign would leave only begins its words: `созревани` (cycle v108).
    for whole in ["cthdbcf[", "utythfwb.", "cjphtdfyb.", "pfuhzpytyb."] {
        assert_eq!(last(&format!("{whole} ")), whole);
    }
    for (typed, word) in [("ghbdtn. ", "ghbdtn"), ("list[ ", "list")] {
        assert_eq!(last(typed), word);
    }
    bundle.clean();
}
