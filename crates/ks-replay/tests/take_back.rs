//! Where a word stands in the Russian layout because the program put it there, a conversion gives it back as it was typed
//! (`ContextEvidence::returns`), and the head that takes conversions back is not asked about it (`take_back_question`).
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_config::constants::{DETECTION_CONTEXT_READ_FIELD, DETECTION_EARLY_SWITCH};
use ks_context::context_action_features::take_back_question;
use ks_context::{ContextAction, ContextPrediction};
use ks_replay::harness::{Bundle, KEYS, Session};
use std::sync::{Arc, Mutex};

fn press(session: &mut Session, text: &str) {
    for character in text.chars() {
        let key = KEYS.iter().find(|key| key.characters[0] == character).expect("a key");
        let (group, strings) = (session.backend.group(), key.strings());
        let shown = strings[usize::try_from(group).expect("a layout")].clone();
        session.tap(KeyEvent { pressed: true, keycode: key.keycode, key_name: key.characters[0].to_string(), character: shown, characters: strings, group, ..KeyEvent::default() });
        session.idle(0.1);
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
            ContextPrediction { action: ContextAction::Keep, probability: 1.0, probabilities: [1.0, 0.0, 0.0, 0.0], model_version: "test".to_owned(), supported: true, doubted: false, latin_name: false }
        }));
        press(&mut session, "ghbdtn ");
        session.core.context_policy.model.as_mut().expect("a model").answer = None;
        bundle.give_back(session);
        let asked = asked.lock().expect("one thread");
        // Shown as `привет` because the program had turned it, the word goes back as typed; never turned, it is asked about as it stands.
        let (word, returns) = if early { ("привет", true) } else { ("ghbdtn", false) };
        assert!(!asked.is_empty() && asked.iter().all(|question| *question == (word.to_owned(), returns, false)), "{asked:?}");
    }
}
