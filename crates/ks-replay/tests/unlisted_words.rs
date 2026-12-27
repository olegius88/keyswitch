//! A Russian word no lexicon holds, a name as a rule, typed with the English layout on: the model is not sure of it at its space
//! (`Lfie` for `Дашу`). Once the word after it is put into Russian, it is asked about again, as a word of a lexicon is, where its
//! other reading sounds like a word and nothing knows what was typed. What a person typed as meant stays.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_replay::harness::{Bundle, Session, key_for_group};

const ENGLISH: i32 = 0;
const RUSSIAN: i32 = 1;

/// A step of the typing: a layout picked by hand, or a text whose every letter goes by its own key, whatever layout is on.
enum Step {
    Pick(i32),
    Type(&'static str),
}
use Step::{Pick, Type};

fn type_text(session: &mut Session, text: &str) {
    for character in text.chars() {
        let key = key_for_group(usize::from(!character.is_ascii()), character).unwrap_or_else(|| panic!("no key types {character:?}"));
        let group = session.backend.group();
        let strings = key.strings();
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: if character == ' ' { "space".to_owned() } else { character.to_string() },
            character: strings[usize::try_from(group).expect("a layout")].clone(),
            characters: strings,
            group,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        });
    }
}

/// What stands in the field after the steps, the layout `group` on at first.
fn typed(bundle: &mut Bundle, group: i32, steps: &[Step]) -> String {
    let mut session = bundle.session("firefox", group, Vec::new());
    for step in steps {
        match step {
            Pick(layout) => session.select_layout(*layout),
            Type(text) => type_text(&mut session, text),
        }
        session.idle(0.4);
    }
    session.idle(1.5);
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

#[test]
fn a_word_no_lexicon_holds_goes_with_the_word_after_it() {
    let mut bundle = Bundle::load(None);
    // A name and a form of a common word, sure or likely to the model beside the next word; a name of three letters that texts write.
    for text in ["Дашу видел вчера ", "чешем шерсть ", "Юлю видел вчера "] {
        assert_eq!(typed(&mut bundle, ENGLISH, &[Type(text)]), text);
    }
    // Inside a line too, after an English name typed as meant, with the layout never switched back.
    let line = [Type("тут "), Pick(ENGLISH), Type("docker тешим себя ")];
    assert_eq!(typed(&mut bundle, RUSSIAN, &line), "тут docker тешим себя ");
    // `httkcf[`, whose last key may be a letter or a sign: its keys alone read as Russian, also where Russian was picked by hand
    // for the word after it.
    let picked = [Type("реелсах "), Pick(RUSSIAN), Type("не то ")];
    assert_eq!(typed(&mut bundle, ENGLISH, &picked), "реелсах не то ");
    bundle.clean();
}

#[test]
fn a_word_typed_as_meant_stays_beside_a_converted_one() {
    let mut bundle = Bundle::load(None);
    for (name, why) in [
        ("htop ", "its other reading sounds like no word"),
        ("helm ", "text knows it"),
        ("dbt ", "three letters say nothing of the sound of a word"),
    ] {
        let steps = [Type(name), Type("показывает ошибку ")];
        assert_eq!(typed(&mut bundle, ENGLISH, &steps), format!("{name}показывает ошибку "), "{why}");
    }
    // Russian picked by hand after a name: the layout of the name was right.
    let steps = [Type("vuetify "), Pick(RUSSIAN), Type("не то ")];
    assert_eq!(typed(&mut bundle, ENGLISH, &steps), "vuetify не то ");
    bundle.clean();
}
