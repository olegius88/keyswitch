//! An abbreviation in capitals the model only suggests to convert stays as typed: no spelling of a language tells its keys
//! apart, and the orthotactic model, which settles such a doubt about a word no lexicon holds, made `DRC` of `ВКС` and `XUR`
//! of `ЧГК`. A model without the head that answers such tokens alone leaves the doubt to it as before. A clipped word whose
//! conversion the head of such words took back stays too, though the detector knows the word of its keys (`gun` for `пгт`).
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::DETECTION_EARLY_SWITCH;
use ks_context::{ContextAction, ContextPrediction};
use ks_replay::harness::{Bundle, KEYS};

/// The text on the screen after `text` is typed in the Russian layout, the model suggesting the other layout for tokens in
/// capitals and keeping the rest.
fn doubted(bundle: &mut Bundle, text: &str, own_classes: bool) -> String {
    suggested(bundle, text, own_classes, false, |token| token.chars().all(char::is_uppercase))
}

/// The same with a suggestion for the tokens `told` picks, taken back by the head of clipped words (`taken_back`) or not.
fn suggested(bundle: &mut Bundle, text: &str, own_classes: bool, taken_back: bool, told: fn(&str) -> bool) -> String {
    let mut session = bundle.session("app", 1, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    let model = session.core.context_policy.model.as_mut().expect("a model");
    let fitted = std::mem::replace(&mut model.own_classes, own_classes);
    model.answer = Some(Arc::new(move |item| {
        let picked = told(&item.original);
        let action = if picked { ContextAction::Suggest } else { ContextAction::Keep };
        ContextPrediction { action, probability: 0.6, probabilities: [0.4, 0.6, 0.0, 0.0], model_version: "test".to_owned(), supported: true, doubted: picked && taken_back, latin_name: false, taken_back: false }
    }));
    for character in text.chars() {
        let key = KEYS.iter().find(|key| key.characters[1] == character).unwrap_or_else(|| panic!("no key types {character:?}"));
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
    let model = session.core.context_policy.model.as_mut().expect("a model");
    (model.answer, model.own_classes) = (None, fitted);
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

#[test]
fn a_doubted_abbreviation_stays_as_typed() {
    let mut bundle = Bundle::load(None);
    for (typed, licensed) in [("акт ЧГК ", "акт XUR "), ("самолёты ВКС ", "самолёты DRC ")] {
        assert_eq!(doubted(&mut bundle, typed, true), typed);
        assert_eq!(doubted(&mut bundle, typed, false), licensed);
    }
    // One no source spells is no such abbreviation, and the licence holds for it as before.
    assert_eq!(doubted(&mut bundle, "акт ЧГРЬ ", true), doubted(&mut bundle, "акт ЧГРЬ ", false));
    bundle.clean();
}

#[test]
fn a_clipped_word_the_head_took_back_stays_as_typed() {
    let mut bundle = Bundle::load(None);
    let clipped = |token: &str| ["пгт", "свт"].contains(&token);
    // The detector converts the first, whose keys are a word of its lexicon, and would on any other suggestion.
    assert_eq!(suggested(&mut bundle, "живу в пгт ", true, false, clipped), "живу в gun ");
    for typed in ["живу в пгт ", "храм свт "] {
        assert_eq!(suggested(&mut bundle, typed, true, true, clipped), typed);
    }
    bundle.clean();
}
