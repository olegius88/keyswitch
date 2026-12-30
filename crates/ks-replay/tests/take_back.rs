//! The head that takes conversions back (cycle v121): Russian words typed as meant that the rest of the model turned into Latin letters, one with
//! a slip, the beginning of one, a rare name or abbreviation, stay; Latin words typed with the Russian layout on beside them do not. Where a word
//! stands in the Russian layout because the program put it there, a conversion gives it back as it was typed (`ContextEvidence::returns`), and
//! the head is not asked about it (`take_back_question`).
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_CONTEXT_READ_FIELD, DETECTION_EARLY_SWITCH, DETECTION_RESPECT_MANUAL_LAYOUT};
use ks_context::context_action_features::take_back_question;
use ks_context::{ContextAction, ContextPrediction};
use ks_replay::harness::{Bundle, KEYS, Session};
use std::sync::{Arc, Mutex};

/// Until this cycle each of these came out with a word in Latin letters: `xttp неделю`, `UNL-1250 надёжен`, `Ie разъединил`.
const TYPED_AS_MEANT: [&str; 10] = [
    "чеез неделю", "двеь закрыта", "дкнь прошёл", "Шу разъединил супругов", "Йен растёт", "ГТД-1250 надёжен", "НГЧ-3 приехала", "двигатель ГТД-1250", "НФР также даёт", "КазГМУ открыт",
];
/// Typed with the Russian layout on all along, the signs of the sentence on its keys too.
const LATIN_WORDS: [&str; 7] = ["P.S. если что пишите", "скинь в tg", "это too much для меня", "смотри CVE и сделай обновления", "поставь docker, но потом", "NBC не работает", "открой GCC и URL"];

fn stroke(session: &mut Session, character: char, layout: usize) {
    let key = KEYS.iter().find(|key| key.characters[layout] == character).unwrap_or_else(|| panic!("no key types {character:?}"));
    let (group, strings) = (session.backend.group(), key.strings());
    let shown = strings[usize::try_from(group).expect("a layout")].clone();
    let state = if key.shift { SHIFT_MASK } else { 0 };
    session.tap(KeyEvent { pressed: true, keycode: key.keycode, key_name: key.characters[0].to_string(), character: shown, characters: strings, group, state, ..KeyEvent::default() });
    session.idle(0.1);
}

/// What stands in an empty field after a person who thinks of no layout typed a text with the Russian one on.
fn typed(bundle: &mut Bundle, text: &str) -> String {
    let mut session = bundle.session("Telegram", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    for word in text.split_inclusive(' ') {
        let name = word.trim_end_matches([' ', ',', '.']);
        let layout = usize::from(!name.is_ascii());
        for (place, character) in word.char_indices() {
            stroke(&mut session, character, if place < name.len() { layout } else { 1 });
        }
    }
    session.idle(2.0);
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

#[test]
fn a_russian_word_with_a_slip_or_a_rare_one_stays_and_a_latin_one_does_not() {
    let mut bundle = Bundle::load(None);
    let wrong: Vec<String> = TYPED_AS_MEANT.iter().chain(&LATIN_WORDS).map(|text| (text, typed(&mut bundle, &format!("{text} ")))).filter(|(text, shown)| *shown != format!("{text} ")).map(|(_, shown)| shown).collect();
    bundle.clean();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Each word in its own layout, switched before it as something else than a choice by hand switches it, with a stop after the word. Until cycle v122 they
/// came out `десятка в ШЕП`, `Спутник М`, `XI-XII dd.` and `с объектом ERCC`.
const TYPED_IN_BOTH_LAYOUTS: [&str; 6] = [
    "десятка в ITG вполне сравнима", "вакцина Спутник V поступила", "с XI-XII вв. язык", "объект ДОС с УКСС внутри", "группу KBC Band, выпустив", "работает только J, останавливаясь",
];
/// A Russian abbreviation, and a word of one letter that opens a phrase after no full stop, typed with the English layout on.
const RUSSIAN_IN_ENGLISH_LAYOUT: [(&str, &str); 4] = [("посол ", "США"), ("", "МВД"), ("не успел ", "Я"), ("в составе ", "ОБСЕ")];

/// What stands in the field after `text`, no choice of a layout by hand protected; `english` are the words typed with the English layout on whatever they are.
fn unprotected(bundle: &mut Bundle, text: &str, english: &str) -> String {
    let mut session = bundle.session("Telegram", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DETECTION_RESPECT_MANUAL_LAYOUT, false, false).expect("in memory");
    let mut layout = 1;
    for word in text.split_inclusive(' ') {
        let name = word.trim();
        layout = if name.chars().any(|character| character.is_ascii_alphabetic()) || name == english { 0 } else if name.chars().any(char::is_alphabetic) { 1 } else { layout };
        session.backend.set_group(i32::from(layout == 1));
        for character in word.chars() {
            if character == ' ' {
                session.idle(1.0);
            }
            stroke(&mut session, character, if name == english { 1 } else { layout });
        }
    }
    session.idle(2.0);
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

#[test]
fn a_latin_name_in_a_russian_sentence_stays_and_a_russian_one_typed_in_latin_letters_does_not() {
    let mut bundle = Bundle::load(None);
    let mut wrong: Vec<String> = TYPED_IN_BOTH_LAYOUTS.iter().map(|text| (*text, unprotected(&mut bundle, text, ""))).filter(|(text, shown)| shown != text).map(|(_, shown)| shown).collect();
    for (before, word) in RUSSIAN_IN_ENGLISH_LAYOUT {
        let shown = unprotected(&mut bundle, &format!("{before}{word} "), word);
        wrong.extend((shown != format!("{before}{word} ")).then_some(shown));
    }
    bundle.clean();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn one_letter_after_a_click_is_the_word_that_opens_the_next_sentence() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("Telegram", 0, "всё готово ".chars().collect());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    stroke(&mut session, 'F', 0);
    session.idle(2.0);
    let shown: String = session.backend.text().iter().collect();
    bundle.give_back(session);
    bundle.clean();
    assert_eq!(shown, "всё готово А");
}

/// `cpy` typed with the English layout on, with a stop after its first letter: the engine makes `с` of that letter, and the letters after it come
/// out Russian too. The word goes back as it was typed, at the next stop and at its space.
#[test]
fn a_word_whose_first_letter_a_pause_turned_goes_back_as_typed() {
    let mut bundle = Bundle::load(None);
    for (rest, whole) in [("py", "cpy"), ("py ", "cpy ")] {
        let mut session = bundle.session("Telegram", 0, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        let shown = ["c", rest].map(|keys| {
            keys.chars().for_each(|character| stroke(&mut session, character, 0));
            session.idle(1.5);
            session.backend.text().iter().collect::<String>()
        });
        bundle.give_back(session);
        assert_eq!(shown, ["с", whole]);
    }
}

#[test]
fn a_word_an_early_switch_turned_is_asked_about_as_one_that_goes_back() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        let mut session = bundle.session("Telegram", 0, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, early, false).expect("in memory");
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        let asked: Arc<Mutex<Vec<(String, bool, bool)>>> = Arc::default();
        let seen = asked.clone();
        let model = session.core.context_policy.model.as_mut().expect("a model");
        model.answer = Some(Arc::new(move |item| {
            seen.lock().expect("one thread").push((item.original.clone(), item.returns, take_back_question(item)));
            ContextPrediction { action: ContextAction::Keep, probability: 1.0, probabilities: [1.0, 0.0, 0.0, 0.0], model_version: "test".to_owned(), supported: true, doubted: false, latin_name: false, taken_back: false }
        }));
        "ghbdtn ".chars().for_each(|character| stroke(&mut session, character, 0));
        session.core.context_policy.model.as_mut().expect("a model").answer = None;
        bundle.give_back(session);
        let asked = asked.lock().expect("one thread");
        // Shown as `привет` because the program had turned it, the word goes back as typed; never turned, it is asked about as it stands.
        let (word, returns) = if early { ("привет", true) } else { ("ghbdtn", false) };
        assert!(!asked.is_empty() && asked.iter().all(|question| *question == (word.to_owned(), returns, false)), "{asked:?}");
    }
}
