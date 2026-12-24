//! A Russian word between two names, each typed in the other layout: `перенёс backup по ssh`, the layout never touched. The word
//! converts at its space, the next name converts the other way, and the model is asked about the word once more
//! (`stays_converted`). The pair of cycle v111 was for the Russian word at p 0.51 to 0.99, less than it converts at, and the
//! word went back: 108 of these 480 phrases came out with its keys, `gj` for `по`, where the pair before it took back none.
#![cfg(any(not(debug_assertions), coverage))]

use std::collections::BTreeMap;
use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_CONTEXT_POLICY, DETECTION_CONTEXT_READ_FIELD};
use ks_replay::harness::{Bundle, CaretReader, KEYS, Session};
use ks_text::layouts::LayoutPair;

/// The commonest short words of Russian messages about machines, and longer ones beside them.
const WORDS: [&str; 24] = ["по", "но", "не", "на", "из", "за", "до", "от", "или", "для", "без", "через", "это", "как", "что", "там", "где", "тоже", "потом", "если", "и", "в", "с", "к"];
const NAMES: [(&str, &str); 10] = [
    ("adb", "wifi"), ("android", "adb"), ("wifi", "linux"), ("docker", "ssh"), ("redis", "nats"), ("vscode", "git"), ("nginx", "https"), ("api", "json"), ("github", "ssh"), ("postgres", "docker"),
];
/// The words before the first name, as the keys of the US layout.
const OPENINGS: [&str; 2] = ["drk.xb", "gjlrk.xbcm r"];
/// How many of the phrases may lose their word: the pair of 0.85.0 lost none.
const MOST_TAKEN_BACK: usize = 2;

/// The keys that type `text` in the US layout, pressed in whatever layout is on.
fn keys(session: &mut Session, text: &str) {
    for character in text.chars() {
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
        session.idle(if character == ' ' { 0.3 } else { 0.1 });
    }
}

/// What the field holds after the second key of each part.
fn typed(bundle: &mut Bundle, layout: i32, parts: &[&str]) -> Vec<String> {
    let mut session = bundle.session("Telegram", layout, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DETECTION_CONTEXT_POLICY, "assist".to_owned(), false).expect("in memory");
    session.core.context_policy.reader = Some(Arc::new(CaretReader { backend: session.backend.clone() }));
    let shown = parts
        .iter()
        .map(|part| {
            keys(&mut session, &format!("{part} "));
            session.backend.text().iter().collect()
        })
        .collect();
    bundle.give_back(session);
    shown
}

#[test]
fn a_russian_word_between_two_names_stays_russian() {
    let mut bundle = Bundle::load(None);
    let layouts = LayoutPair::default();
    let (mut converted, mut taken_back) = (0, BTreeMap::<&str, Vec<String>>::new());
    for word in WORDS {
        let as_typed = layouts.translate(word, "ru", "us").expect("us/ru");
        for (first, second) in NAMES {
            for opening in OPENINGS {
                let shown = typed(&mut bundle, 1, &[&format!("{opening} {first}"), &as_typed, second]);
                if shown[1] == format!("{}{word} ", shown[0]) {
                    converted += 1;
                    if shown[2].contains(&format!(" {as_typed} ")) {
                        taken_back.entry(word).or_default().push(format!("{first} {second}"));
                    }
                }
            }
        }
    }
    bundle.clean();
    let lost: usize = taken_back.values().map(Vec::len).sum();
    println!("{lost} of {converted} words between two names went back: {taken_back:?}");
    assert!(converted > 400, "{converted} words converted at their own space");
    assert!(lost <= MOST_TAKEN_BACK, "{lost} of {converted}: {taken_back:?}");
}
