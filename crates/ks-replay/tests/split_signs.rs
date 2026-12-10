//! Keys off a word's end that are signs in the other layout are split off it, and the model is asked about the word
//! without them (`replayed_signs`): `руддщб` is `hello,`. A short token Russian text writes whole is a word as it is:
//! `вшэ` ends with the key of `'`, and asked about as `вш` it came out `di'`.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::{Arc, Mutex};

use ks_backend::KeyEvent;
use ks_config::constants::DETECTION_EARLY_SWITCH;
use ks_context::{ContextAction, ContextPrediction};
use ks_replay::harness::{Bundle, KEYS};

const RUSSIAN: usize = 1;

/// What the model is asked about while `text` is typed with the keys of the Russian layout, it keeping every word.
fn asked(bundle: &mut Bundle, text: &str) -> Vec<String> {
    let mut session = bundle.session("app", 1, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    let originals = Arc::new(Mutex::new(Vec::new()));
    let seen = originals.clone();
    session.core.context_policy.model.as_mut().expect("a model").answer = Some(Arc::new(move |item| {
        seen.lock().expect("not poisoned").push(item.original.clone());
        ContextPrediction { action: ContextAction::Keep, probability: 1.0, probabilities: [1.0, 0.0, 0.0, 0.0], model_version: "test".to_owned(), supported: true }
    }));
    for character in text.chars() {
        let key = KEYS.iter().find(|key| key.characters[RUSSIAN] == character).unwrap_or_else(|| panic!("no key types {character:?}"));
        let strings = key.strings();
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: key.characters[0].to_string(),
            character: strings[RUSSIAN].clone(),
            characters: strings,
            group: 1,
            ..KeyEvent::default()
        });
    }
    session.idle(1.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), text, "kept as typed");
    session.core.context_policy.model.as_mut().expect("a model").answer = None;
    bundle.give_back(session);
    let asked = originals.lock().expect("not poisoned").clone();
    asked
}

#[test]
fn a_short_token_russian_text_writes_whole_is_asked_about_whole() {
    let mut bundle = Bundle::load(None);
    let whole = asked(&mut bundle, "поступил в вшэ ");
    assert!(whole.iter().any(|original| original == "вшэ"), "{whole:?}");
    assert!(!whole.iter().any(|original| original == "вш"), "{whole:?}");
    // A token no table counts still loses the signs off its end: `руддщб` is asked about as `руддщ` (`hello`).
    let split = asked(&mut bundle, "руддщб ");
    assert!(split.iter().any(|original| original == "руддщ"), "{split:?}");
    bundle.clean();
}
