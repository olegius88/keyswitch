//! A word the model waited on or kept, then the layout picked by hand and a word typed in it: the picked word stays as
//! typed, and it is the context the word before it is asked with.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_CONTEXT_POLICY, DETECTION_CONTEXT_READ_FIELD, DIAGNOSTICS_TECHNICAL_LOGGING, ENABLED, EXCLUSIONS_APPLICATIONS};
use ks_engine::engine::{CorrectionPlan, Stroke, Strokes, WaitingContextWord};
use ks_replay::harness::{Bundle, KEYS, PAUSE_KEYCODE, Session};

/// The key that types `english` in the US layout, pressed in whatever layout is on.
fn press(session: &mut Session, english: char) {
    let key = KEYS.iter().find(|key| key.characters[0] == english).expect("a key of the US layout");
    let group = session.backend.group();
    let strings = key.strings();
    session.tap(KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: english.to_string(),
        character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
        characters: strings,
        group,
        state: if key.shift { SHIFT_MASK } else { 0 },
        ..KeyEvent::default()
    });
}

/// What happens after the text is typed.
#[derive(Clone, Copy)]
enum After {
    Nothing,
    Pause,
    Undo,
}

/// The field and its layout after `steps` were typed from an empty field in the layout `group`: each step is a layout
/// picked by hand first, if any, and the keys as on a US keyboard, a short gap after each space.
fn typed(bundle: &mut Bundle, group: i32, steps: &[(Option<i32>, &str)], after: After) -> (String, i32) {
    let mut session = bundle.session("firefox", group, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    // The log says what the engine saw, the resolved wait included.
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    for (picked, keys) in steps {
        if let Some(layout) = picked {
            session.select_layout(*layout);
        }
        for character in keys.chars() {
            press(&mut session, character);
            if character == ' ' {
                session.idle(0.4);
            }
        }
    }
    session.idle(3.0);
    match after {
        After::Nothing => {}
        After::Pause => session.tap_named("Pause"),
        After::Undo => {
            session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
            session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
        }
    }
    session.idle(2.0);
    let shown = (session.backend.text().iter().collect(), session.backend.group());
    bundle.give_back(session);
    shown
}

const PHRASE: &str = "f xnj gj gjdjle ghj,ktvs? rjulf yfgbcfk yjdsq rjynfrn yf ";

#[test]
fn a_waiting_word_converts_before_a_word_typed_in_the_layout_picked_for_it() {
    let mut bundle = Bundle::load(None);
    // `z` waits after `olegius888 ? `; the Russian layout is picked by hand and `ожидал,` typed in it. The wait was
    // dropped with the analysis of the protected word, and `z` stayed (field typing, 10.11.2026).
    let steps = [(None, PHRASE), (Some(0), "olegius888 ? z "), (Some(1), "j;blfk? xnj ")];
    let (text, layout) = typed(&mut bundle, 1, &steps, After::Nothing);
    assert_eq!(text, "а что по поводу проблемы, когда написал новый контакт на olegius888 ? я ожидал, что ");
    assert_eq!(layout, 1, "the layout picked by hand stays");
    // Pause right after the correction, and the undo hotkey, give the text back as it was typed, the picked word in
    // the layout it was typed in.
    let steps = [(None, PHRASE), (Some(0), "olegius888 ? z "), (Some(1), "j;blfk? ")];
    for after in [After::Pause, After::Undo] {
        assert_eq!(typed(&mut bundle, 1, &steps, after), ("а что по поводу проблемы, когда написал новый контакт на olegius888 ? z ожидал, ".to_owned(), 1));
    }
    bundle.clean();
}

#[test]
fn a_waiting_capital_letter_stays_before_a_word_typed_in_the_layout_picked_for_it() {
    let mut bundle = Bundle::load(None);
    // `B` waits after `Combo`; the Russian layout is picked by hand and `имел` typed in it. The model was asked about the
    // letter as if the program had converted `имел`, and made `И` of it (rehearsals of cycle v109).
    let steps = [(Some(0), "Combo B "), (Some(1), "bvtk cbvvtnhbxyst ldthb ")];
    assert_eq!(typed(&mut bundle, 0, &steps, After::Nothing), ("Combo B имел симметричные двери ".to_owned(), 1));
    bundle.clean();
}

#[test]
fn a_kept_word_converts_before_a_word_typed_in_the_layout_picked_for_it() {
    let mut bundle = Bundle::load(None);
    // `f` is kept at its space after `github ? `, and goes with `ожидал` when that is typed in the English layout
    // and converted; typed after the Russian layout was picked, it is the same context.
    let steps = [(None, "yf "), (Some(0), "github ? f "), (Some(1), "j;blfk ")];
    assert_eq!(typed(&mut bundle, 1, &steps, After::Nothing), ("на github ? а ожидал ".to_owned(), 1));
    for after in [After::Pause, After::Undo] {
        assert_eq!(typed(&mut bundle, 1, &steps, after), ("на github ? f ожидал ".to_owned(), 1));
    }
    bundle.clean();
}

#[test]
fn a_word_left_undecided_otherwise_asks_nothing_of_the_words_before_it() {
    let mut bundle = Bundle::load(None);
    // The program paused: no word is analysed, and none picked by hand settles the words before it.
    let mut session = bundle.session("firefox", 0, Vec::new());
    session.core.settings.write(ENABLED, false, false).expect("in memory");
    for character in "ghbdtn vbh ".chars() {
        press(&mut session, character);
    }
    session.idle(3.0);
    assert_eq!(session.backend.text().iter().collect::<String>(), "ghbdtn vbh ");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn a_word_the_model_keeps_before_a_picked_word_stays() {
    let mut bundle = Bundle::load(None);
    // English typed on purpose before a Russian word picked by hand: the model keeps it, as it keeps a term before
    // a Russian word typed in the Russian layout.
    let steps = [(None, PHRASE), (Some(0), "olegius888 ? I "), (Some(1), "j;blfk? xnj ")];
    assert_eq!(typed(&mut bundle, 1, &steps, After::Nothing).0, "а что по поводу проблемы, когда написал новый контакт на olegius888 ? I ожидал, что ");
    assert_eq!(typed(&mut bundle, 1, &[(None, "yf "), (Some(0), "github "), (Some(1), "ytn ")], After::Nothing).0, "на github нет ");
    bundle.clean();
}

#[test]
fn a_token_typed_in_full_before_a_word_picked_by_hand_is_asked_as_kept_before_it() {
    let mut bundle = Bundle::load(None);
    // A token that opens a message waits, and the Russian layout is picked by hand for the next word: the word stayed as
    // typed, and the token is asked before it as before a kept word. Asked as if the program had converted that word,
    // the model took a version or a hash typed in full into Cyrillic: `псс-13ю2-1 Не поддерживает`.
    const HASH: &str = "4b825dc642cb6eb9a060e54bf8d69288";
    let (hash, hash_typed) = (format!("{HASH} "), format!("{HASH} Есть возможность проверить "));
    for (token, next, expected) in [
        ("gcc-13.2-1 ", "Yt gjllth;bdftn nfrjq ht;bv hf,jns ", "gcc-13.2-1 Не поддерживает такой режим работы "),
        (hash.as_str(), "Tcnm djpvj;yjcnm ghjdthbnm ", hash_typed.as_str()),
    ] {
        assert_eq!(typed(&mut bundle, 0, &[(None, token), (Some(1), next)], After::Nothing), (expected.to_owned(), 1), "{token:?}");
    }
    // The question is asked with the next word as a kept word.
    let mut session = bundle.session("firefox", 0, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    let origins = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = origins.clone();
    let model = session.core.context_policy.model.as_mut().expect("a model");
    let real = Arc::new(model.clone());
    model.answer = Some(Arc::new(move |item| {
        if !item.field.after.is_empty() {
            seen.lock().expect("not poisoned").push((item.original.clone(), item.after_origin));
        }
        real.predict(item)
    }));
    for character in hash.chars() {
        press(&mut session, character);
    }
    session.select_layout(1);
    for character in "Tcnm djpvj;yjcnm ".chars() {
        press(&mut session, character);
    }
    session.idle(3.0);
    session.core.context_policy.model.as_mut().expect("a model").answer = None;
    bundle.give_back(session);
    let asked = origins.lock().expect("not poisoned").clone();
    assert!(asked.contains(&(HASH.to_owned(), ks_context::AfterOrigin::KeptNextWord)), "{asked:?}");
    bundle.clean();
}

/// The key that types `character`, in the layout it types it in.
fn stroke(character: char) -> Stroke {
    let (physical, group) = KEYS
        .iter()
        .find_map(|key| Some((key, key.characters.iter().position(|typed| *typed == character)?)))
        .unwrap_or_else(|| panic!("no key types {character}"));
    Arc::new(KeyEvent {
        pressed: true,
        keycode: physical.keycode,
        key_name: character.to_string(),
        character: character.to_string(),
        characters: physical.strings(),
        group: i32::try_from(group).expect("a layout of the two"),
        ..KeyEvent::default()
    })
}

fn strokes(text: &str) -> Strokes {
    text.chars().map(stroke).collect()
}

#[test]
fn a_waiting_word_is_asked_before_a_picked_word_only_when_all_holds() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    for character in "yf ".chars() {
        press(&mut session, character);
    }
    session.select_layout(0);
    for character in "olegius888 ? z ".chars() {
        press(&mut session, character);
    }
    let waiting = session.core.context_waiting.clone().expect("`z` waits for its neighbour");
    let core = &mut session.core;
    let (word, space, application) = (strokes("ожидал"), stroke(' '), waiting.plan.application.clone());
    let with_plan = |change: &dyn Fn(&mut CorrectionPlan)| {
        let mut plan = (*waiting.plan).clone();
        change(&mut plan);
        WaitingContextWord { plan: Arc::new(plan), ..waiting.clone() }
    };
    let declined = |core: &mut ks_engine::engine::EngineCore, waiting: &WaitingContextWord, keys: &Strokes, boundary: &Stroke, text: &str, picked: i64, application: &str| {
        core.decide_before_picked_word(waiting, keys, boundary, text, picked, application, true).expect("no failure").is_none()
    };
    // As typed so far the text ends before the picked word: nothing to decide yet.
    assert!(declined(core, &waiting, &word, &space, "ожидал", 1, &application));
    // A word that could not be decided at all, a program excluded.
    assert!(core.decide_before_picked_word(&waiting, &word, &space, "ожидал", 1, &application, false).expect("no failure").is_none());
    core.settings.write(EXCLUSIONS_APPLICATIONS, vec![application.clone()], false).expect("in memory");
    assert!(declined(core, &waiting, &word, &space, "ожидал", 1, &application));
    core.settings.write(EXCLUSIONS_APPLICATIONS, Vec::new(), false).expect("in memory");
    // A waiting word whose space is another sign, a model of another version, a word converted already, the policy off.
    assert!(declined(core, &with_plan(&|plan| plan.boundary = Some(stroke(','))), &word, &space, "ожидал", 1, &application));
    let model = core.context_policy.model.take();
    assert!(declined(core, &waiting, &word, &space, "ожидал", 1, &application));
    core.context_policy.model = model;
    assert!(declined(core, &WaitingContextWord { converted: true, ..waiting.clone() }, &word, &space, "ожидал", 1, &application));
    core.settings.write(DETECTION_CONTEXT_POLICY, "off".to_owned(), false).expect("in memory");
    assert!(declined(core, &waiting, &word, &space, "ожидал", 1, &application));
    core.settings.write(DETECTION_CONTEXT_POLICY, "assist".to_owned(), false).expect("in memory");
    // The layout picked away from the waiting word's reading, a boundary still held back, no word or two.
    assert!(declined(core, &waiting, &word, &space, "ожидал", 0, &application));
    let deferred = Arc::new(KeyEvent { deferred: true, ..(*space).clone() });
    assert!(declined(core, &waiting, &word, &deferred, "ожидал", 1, &application));
    assert!(declined(core, &waiting, &word, &space, "", 1, &application));
    assert!(declined(core, &waiting, &word, &space, "ожидал всё", 1, &application));
    // Too late, in another window or program, keys of the waiting word or of the picked word in the other layout.
    assert!(declined(core, &WaitingContextWord { deadline: 0.0, ..waiting.clone() }, &word, &space, "ожидал", 1, &application));
    assert!(declined(core, &WaitingContextWord { window: waiting.window + 1, ..waiting.clone() }, &word, &space, "ожидал", 1, &application));
    assert!(declined(core, &waiting, &word, &space, "ожидал", 1, "another"));
    assert!(declined(core, &with_plan(&|plan| plan.strokes.push(stroke('я'))), &word, &space, "ожидал", 1, &application));
    assert!(declined(core, &waiting, &strokes("j;blfk"), &space, "ожидал", 1, &application));
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn kept_words_are_asked_before_a_picked_word_only_when_all_holds() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("firefox", 1, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    for character in "yf ".chars() {
        press(&mut session, character);
    }
    session.select_layout(0);
    for character in "github ? f ".chars() {
        press(&mut session, character);
    }
    let kept = session.core.kept.clone();
    assert!(!kept.is_empty(), "`f` is kept for the next word");
    let core = &mut session.core;
    let (word, space, application) = (strokes("ожидал"), stroke(' '), kept[0].plan.application.clone());
    let asked = |core: &mut ks_engine::engine::EngineCore, kept: &[Arc<ks_engine::engine::KeptWord>], keys: &Strokes, picked: i64, application: &str, analyzable: bool| {
        core.take_along_before_picked_word(kept, keys, &space, picked, application, analyzable).expect("no failure")
    };
    // Nothing kept, a word that could not be decided at all, a program excluded.
    assert!(asked(core, &[], &word, 1, &application, true).is_none());
    assert!(asked(core, &kept, &word, 1, &application, false).is_none());
    core.settings.write(EXCLUSIONS_APPLICATIONS, vec![application.clone()], false).expect("in memory");
    assert!(asked(core, &kept, &word, 1, &application, true).is_none());
    core.settings.write(EXCLUSIONS_APPLICATIONS, Vec::new(), false).expect("in memory");
    // The layout picked away from the kept word's other reading, no keys, keys of the other layout.
    assert!(asked(core, &kept, &word, 0, &application, true).is_none());
    assert!(asked(core, &kept, &Vec::new(), 1, &application, true).is_none());
    assert!(asked(core, &kept, &strokes("j;blfk"), 1, &application, true).is_none());
    // As typed so far the text ends before the picked word: the model is not asked, and nothing is taken.
    assert!(asked(core, &kept, &word, 1, &application, true).is_none());
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn a_word_after_one_kept_in_a_picked_layout_does_not_convert_alone_before_a_kept_word() {
    let mut bundle = Bundle::load(None);
    // The Russian layout is picked by hand before `emerged`, and the English sentence goes on in it: the picked word stays,
    // and `фы` (`as`) waits between it and `фт` (`an`). Converted alone before a next word the model keeps, it stood as `as`
    // with the Russian layout left on (the measure of the rehearsals' text, 20.12.2026).
    // It goes on as a kept word, and the layout picked for the words stays with all three.
    assert_eq!(typed(&mut bundle, 0, &[(None, "Fadil "), (Some(1), "emerged as an ")], After::Nothing), ("Fadil уьукпув фы фт ".to_owned(), 1));
    // A next word that converts takes it along.
    assert_eq!(typed(&mut bundle, 0, &[(None, "Fadil "), (Some(1), "emerged as the ")], After::Nothing), ("Fadil уьукпув as the ".to_owned(), 0));
}
