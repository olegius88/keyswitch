//! A word of one letter after a Latin word. A list of names (`точки x, y, z`) holds letters whose keys are Russian words
//! (`z` is `я`, `d` is `в`), and the model, which has a head for them, keeps them; the rule that converts such a letter in a
//! Russian phrase (`про docker b` is `про docker и`) gives way to its `keep` and to no other answer. A letter and a sign
//! that together are a Russian word (`t`` is `её`) are converted as one word.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_CONTEXT_POLICY, DETECTION_EARLY_SWITCH};
use ks_context::context_model::{AfterOrigin, ContextEvidence};
use ks_context::{ContextAction, ContextPrediction};
use ks_replay::harness::{Bundle, KEYS};

const ENGLISH: usize = 0;
const RUSSIAN: usize = 1;

/// The text on the screen after `parts` are typed, each in its layout, the model answering as `answer` says.
fn typed(bundle: &mut Bundle, parts: &[(usize, &str)], answer: fn(&ContextEvidence) -> ContextAction) -> String {
    typed_under(bundle, "assist", parts, answer)
}

/// The same with the context model's setting `policy`: `shadow` asks the model and leaves the decision to the rules.
fn typed_under(bundle: &mut Bundle, policy: &str, parts: &[(usize, &str)], answer: fn(&ContextEvidence) -> ContextAction) -> String {
    typed_answered(bundle, policy, parts, move |item| predicted(answer(item)))
}

fn predicted(action: ContextAction) -> ContextPrediction {
    ContextPrediction { action, probability: 1.0, probabilities: [1.0, 0.0, 0.0, 0.0], model_version: "test".to_owned(), supported: true, doubted: false, latin_name: false, taken_back: false }
}

/// The same with every word of the answer.
fn typed_answered(bundle: &mut Bundle, policy: &str, parts: &[(usize, &str)], answer: impl Fn(&ContextEvidence) -> ContextPrediction + Send + Sync + 'static) -> String {
    let mut session = bundle.session("app", i32::from(parts[0].0 == RUSSIAN), Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    session.core.settings.write(DETECTION_CONTEXT_POLICY, policy.to_owned(), false).expect("in memory");
    session.core.context_policy.model.as_mut().expect("a model").answer = Some(Arc::new(answer));
    for (layout, text) in parts {
        session.backend.set_group(i32::from(*layout == RUSSIAN));
        for character in text.chars() {
            let key = KEYS.iter().find(|key| key.characters[*layout] == character).unwrap_or_else(|| panic!("no key types {character:?}"));
            let (strings, group) = (key.strings(), session.backend.group());
            session.tap(KeyEvent {
                pressed: true,
                keycode: key.keycode,
                key_name: key.characters[0].to_string(),
                character: strings[usize::from(group == 1)].clone(),
                characters: strings,
                group,
                state: if key.shift { SHIFT_MASK } else { 0 },
                ..KeyEvent::default()
            });
        }
    }
    if parts.last().is_some_and(|(_, text)| !text.ends_with(' ')) {
        // A stop for thought decides a word no space has ended.
        session.idle(2.0);
    }
    session.core.context_policy.model.as_mut().expect("a model").answer = None;
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

fn one_letter(item: &ContextEvidence) -> bool {
    item.original.chars().count() == 1
}

#[test]
fn the_rule_for_a_letter_after_a_term_gives_way_to_the_models_keep_alone() {
    let mut bundle = Bundle::load(None);
    let parts = [(RUSSIAN, "про "), (ENGLISH, "docker b ")];
    assert_eq!(typed(&mut bundle, &parts, |_| ContextAction::Keep), "про docker b ");
    assert_eq!(typed(&mut bundle, &parts, |item| if one_letter(item) { ContextAction::Wait } else { ContextAction::Keep }), "про docker и ");
    assert_eq!(typed(&mut bundle, &parts, |item| if one_letter(item) { ContextAction::Suggest } else { ContextAction::Keep }), "про docker и ");
    bundle.clean();
}

#[test]
fn at_a_stop_the_rule_for_a_short_word_gives_way_to_a_conversion_taken_back_alone() {
    let mut bundle = Bundle::load(None);
    let parts = [(ENGLISH, "B")];
    let stopped = |bundle: &mut Bundle, taken_back: bool| {
        typed_answered(bundle, "assist", &parts, move |item| ContextPrediction { taken_back: taken_back && one_letter(item), ..predicted(ContextAction::Keep) })
    };
    assert_eq!([false, true].map(|taken_back| stopped(&mut bundle, taken_back)), ["И", "B"]);
    bundle.clean();
}

#[test]
fn a_letter_of_a_list_stays_beside_a_converted_word() {
    let mut bundle = Bundle::load(None);
    let answer = |item: &ContextEvidence| match item.original.as_str() {
        "d" if item.after_origin == AfterOrigin::None => ContextAction::Wait,
        "ljv" => ContextAction::Convert,
        _ => ContextAction::Keep,
    };
    assert_eq!(typed(&mut bundle, &[(ENGLISH, "a, d ljv ")], answer), "a, d дом ");
    // A letter kept as typed at its own space goes with the next word where the model, asked again beside it, converts it.
    let again = |item: &ContextEvidence| match item.original.as_str() {
        "d" if item.after_origin == AfterOrigin::None => ContextAction::Keep,
        "d" | "ljv" => ContextAction::Convert,
        _ => ContextAction::Keep,
    };
    assert_eq!(typed(&mut bundle, &[(ENGLISH, "docker d ljv ")], again), "docker в дом ");
    // After a word that is no letter the curated word stands, as before.
    assert_eq!(typed(&mut bundle, &[(ENGLISH, "docker d ljv ")], answer), "docker в дом ");
    bundle.clean();
}

#[test]
fn a_letter_and_a_sign_meant_in_the_other_layout_are_one_word() {
    let mut bundle = Bundle::load(None);
    let parts = [(RUSSIAN, "про "), (ENGLISH, "docker t` ")];
    assert_eq!(typed(&mut bundle, &parts, |item| if item.original.starts_with('t') { ContextAction::Convert } else { ContextAction::Keep }), "про docker её ");
    assert_eq!(typed(&mut bundle, &parts, |_| ContextAction::Keep), "про docker t` ");
    // In capitals the boundary model splits the sign off, and the two are one word again.
    let parts = [(RUSSIAN, "про "), (ENGLISH, "docker J< ")];
    assert_eq!(typed(&mut bundle, &parts, |item| if item.original.starts_with('J') { ContextAction::Convert } else { ContextAction::Keep }), "про docker ОБ ");
    // A model that only watches settles nothing about the two, whichever way it answers.
    assert_eq!(typed_under(&mut bundle, "shadow", &parts, |item| if item.original.starts_with('J') { ContextAction::Convert } else { ContextAction::Keep }), "про docker J< ");
    // At a stop the rule of a letter after an English word takes `b` for `и`, and the watching model, which keeps it, has no
    // say: neither where the sign is split off nor where the two keys are read whole.
    for (keys, expected) in [("docker b,", "про docker и,"), ("docker b[", "про docker их")] {
        assert_eq!(typed_under(&mut bundle, "shadow", &[(RUSSIAN, "про "), (ENGLISH, keys)], |_| ContextAction::Keep), expected);
    }
    bundle.clean();
}
