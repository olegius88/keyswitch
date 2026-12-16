//! A word the model converts alone at the start of a text is asked again when the next word goes the other way
//! (`revert_with_next_word`): `vs` becomes `мы`, the layout follows, and `code` comes out as `сщву`. The next word may end
//! with a key that is a sign in the layout it converts to (`сщвуб` is `code,`), split off it because the word converts
//! without it: the pair still goes back, with the sign, at a space and at a pause.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::DETECTION_EARLY_SWITCH;
use ks_context::{ContextAction, ContextPrediction};
use ks_replay::harness::{Bundle, KEYS, Session};

const ENGLISH: usize = 0;
const RUSSIAN: usize = 1;

/// The keys of `text` as layout `layout` types them, in the layout the window is in, then a second with no key.
fn type_keys(session: &mut Session, text: &str, layout: usize) {
    for character in text.chars() {
        let key = KEYS.iter().find(|key| key.characters[layout] == character).unwrap_or_else(|| panic!("no key types {character:?}"));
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
    }
    session.idle(1.0);
}

fn shown(session: &Session) -> String {
    session.backend.text().iter().collect()
}

fn prediction(action: ContextAction) -> ContextPrediction {
    let mut probabilities = [0.0; 4];
    probabilities[usize::from(action == ContextAction::Convert)] = 1.0;
    ContextPrediction { action, probability: 1.0, probabilities, model_version: "test".to_owned(), supported: true }
}

/// `first` typed in English, then `next` with the keys of the Russian layout the conversion of `first` switched to, the
/// model converting every word alone and, asked again with a word after it, answering `again`.
fn typed(bundle: &mut Bundle, first: &str, next: &str, again: ContextAction) -> String {
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    let model = session.core.context_policy.model.as_mut().expect("a model");
    model.answer = Some(Arc::new(move |item| prediction(if item.field.after.is_empty() { ContextAction::Convert } else { again })));
    type_keys(&mut session, first, ENGLISH);
    assert_eq!(shown(&session), "мы ", "{first:?} converts alone");
    type_keys(&mut session, next, RUSSIAN);
    let text = shown(&session);
    session.core.context_policy.model.as_mut().expect("a model").answer = None;
    bundle.give_back(session);
    text
}

#[test]
fn a_converted_word_goes_back_with_a_neighbour_whose_sign_split_off() {
    let mut bundle = Bundle::load(None);
    // At a space: the comma typed on its English key reads `б` in the Russian layout.
    assert_eq!(typed(&mut bundle, "vs ", "сщвуб ", ContextAction::Keep), "vs code, ");
    // The full stop, before a word in capitals.
    assert_eq!(typed(&mut bundle, "vs ", "сщвую ", ContextAction::Keep), "vs code. ");
    // At a pause, before any space.
    assert_eq!(typed(&mut bundle, "vs ", "сщвуб", ContextAction::Keep), "vs code,");
    // Without a sign, as before.
    assert_eq!(typed(&mut bundle, "vs ", "сщву ", ContextAction::Keep), "vs code ");
    bundle.clean();
}

/// A pair taken back together is one correction holding the keys of both words and the space between them. A Backspace
/// over the space after it puts the caret right after the second word, and letters typed then continue that word alone:
/// reopened whole, the pair cut back to its first word and a space was judged with the next letter as one word, and the
/// model converted the two of them at once.
#[test]
fn a_backspace_after_a_pair_taken_back_reopens_its_last_word() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    let model = session.core.context_policy.model.as_mut().expect("a model");
    model.answer = Some(Arc::new(|item| prediction(if item.field.after.is_empty() { ContextAction::Convert } else { ContextAction::Keep })));
    type_keys(&mut session, "vs ", ENGLISH);
    type_keys(&mut session, "сщву ", RUSSIAN);
    assert_eq!(shown(&session), "vs code ");
    session.tap_named("BackSpace");
    let group = usize::try_from(session.core.source_group).expect("a layout");
    let word: String = session.core.strokes.iter().map(|stroke| stroke.characters[group].as_str()).collect();
    assert_eq!((shown(&session), word.as_str()), ("vs code".to_owned(), "code"));
    session.core.context_policy.model.as_mut().expect("a model").answer = None;
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn a_converted_word_the_model_still_converts_stays_and_its_neighbour_keeps_its_sign() {
    let mut bundle = Bundle::load(None);
    assert_eq!(typed(&mut bundle, "vs ", "сщвуб ", ContextAction::Convert), "мы code, ");
    assert_eq!(typed(&mut bundle, "vs ", "сщвуб", ContextAction::Convert), "мы code,");
    bundle.clean();
}

/// A word in capitals converted out of the Russian layout is an abbreviation wherever it stands: inside a phrase a doubt leaves
/// its conversion (`не HK а`), and it goes back only where the model finds the typed reading the likelier one.
#[test]
fn a_word_in_capitals_converted_inside_a_phrase_goes_back_only_where_its_typed_reading_is_the_likelier() {
    let mut bundle = Bundle::load(None);
    for (converts, expected) in [(0.6_f64, "не HK а "), (0.4, "не РЛ а ")] {
        let mut session = bundle.session("app", i32::try_from(RUSSIAN).expect("a layout"), Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        let model = session.core.context_policy.model.as_mut().expect("a model");
        model.answer = Some(Arc::new(move |item| {
            if item.revisit {
                let action = if converts > 0.5 { ContextAction::Suggest } else { ContextAction::Keep };
                return ContextPrediction { probability: converts.max(1.0 - converts), probabilities: [1.0 - converts, converts, 0.0, 0.0], ..prediction(action) };
            }
            prediction(if item.original == "РЛ" || item.original == "f" { ContextAction::Convert } else { ContextAction::Keep })
        }));
        type_keys(&mut session, "не РЛ ", RUSSIAN);
        assert_eq!(shown(&session), "не HK ", "the abbreviation converts");
        type_keys(&mut session, "а ", RUSSIAN);
        assert_eq!(shown(&session), expected, "asked again at {converts}");
        session.core.context_policy.model.as_mut().expect("a model").answer = None;
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A word converted into Russian stays before an abbreviation converted into Latin capitals, even where the model asked again
/// would take it back: `не` typed in the English layout, then the keys of `HK` in the Russian layout the conversion switched
/// to, is `не HK`, not `yt HK`. Before a word in small letters it is still asked (`vs code`).
#[test]
fn a_word_converted_into_russian_stays_before_an_abbreviation_in_latin_capitals() {
    let mut bundle = Bundle::load(None);
    for (next, expected) in [("HK ", "не HK "), ("hk ", "yt hk ")] {
        let mut session = bundle.session("app", i32::try_from(ENGLISH).expect("a layout"), Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        let model = session.core.context_policy.model.as_mut().expect("a model");
        model.answer = Some(Arc::new(|item| prediction(if item.revisit { ContextAction::Keep } else { ContextAction::Convert })));
        type_keys(&mut session, "yt ", ENGLISH);
        assert_eq!(shown(&session), "не ", "the word converts alone");
        type_keys(&mut session, next, ENGLISH);
        assert_eq!(shown(&session), expected, "before {next:?}");
        session.core.context_policy.model.as_mut().expect("a model").answer = None;
        bundle.give_back(session);
    }
    bundle.clean();
}
