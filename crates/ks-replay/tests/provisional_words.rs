//! A word the model converts alone at the start of a text is asked again when the next word goes the other way
//! (`revert_with_next_word`): `vs` becomes `мы`, the layout follows, and `code` comes out as `сщву`. The next word may end
//! with a key that is a sign in the layout it converts to (`сщвуб` is `code,`), split off it because the word converts
//! without it: the pair still goes back, with the sign, at a space and at a pause.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_CONTEXT_READ_FIELD, DETECTION_EARLY_SWITCH};
use ks_context::{ContextAction, ContextPrediction};
use ks_replay::harness::{Bundle, KEYS, PAUSE_KEYCODE, Session};

const ENGLISH: usize = 0;
const RUSSIAN: usize = 1;

/// The key that types `character` in layout `layout`, in the layout the window is in, and a tenth of a second.
fn press(session: &mut Session, character: char, layout: usize) {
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
    session.idle(0.1);
}

/// The keys of `text` as layout `layout` types them, in the layout the window is in, a tenth of a second apart, then a second
/// with no key.
fn type_keys(session: &mut Session, text: &str, layout: usize) {
    for character in text.chars() {
        press(session, character, layout);
    }
    session.idle(1.0);
}

fn shown(session: &Session) -> String {
    session.backend.text().iter().collect()
}

fn prediction(action: ContextAction) -> ContextPrediction {
    let mut probabilities = [0.0; 4];
    probabilities[usize::from(action == ContextAction::Convert)] = 1.0;
    ContextPrediction { action, probability: 1.0, probabilities, model_version: "test".to_owned(), supported: true, doubted: false, latin_name: false, taken_back: false }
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

/// The second English word of a name, typed in the Russian layout that came back after the first, stays before a Russian word though the
/// model asked again would keep its keys: they are no Russian word. Keys that are one (`руки` is `herb`) go back as the model says.
#[test]
fn a_second_english_word_goes_back_only_where_its_keys_are_a_russian_word() {
    let mut bundle = Bundle::load(None);
    for (second, expected) in [("bot", "ставлю docker bot и "), ("herb", "ставлю docker руки и ")] {
        let mut session = bundle.session("app", 1, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        let model = session.core.context_policy.model.as_mut().expect("a model");
        model.answer = Some(Arc::new(|item| {
            let alone = item.field.after.is_empty() && !matches!(item.original.as_str(), "ставлю" | "и");
            prediction(if alone { ContextAction::Convert } else { ContextAction::Keep })
        }));
        type_keys(&mut session, "ставлю ", RUSSIAN);
        type_keys(&mut session, "docker ", ENGLISH);
        type_keys(&mut session, &format!("{second} "), ENGLISH);
        assert_eq!(shown(&session), format!("ставлю docker {second} "));
        type_keys(&mut session, "и ", RUSSIAN);
        assert_eq!(shown(&session), expected);
        session.core.context_policy.model.as_mut().expect("a model").answer = None;
        bundle.give_back(session);
    }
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

/// A word turned at its space stays when the space is erased and typed again: the model, sure of such a pair of readings both ways round,
/// took `т.п.` back to `n/g/`. With a letter more it is another word, and is asked about.
#[test]
fn a_word_whose_space_is_typed_again_is_not_turned_back() {
    let mut bundle = Bundle::load(None);
    for (after, expected) in [(" ", "мы "), ("а ", "vsf ")] {
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        session.core.context_policy.model.as_mut().expect("a model").answer = Some(Arc::new(|_| prediction(ContextAction::Convert)));
        type_keys(&mut session, "vs ", ENGLISH);
        assert_eq!(shown(&session), "мы ");
        session.tap_named("BackSpace");
        type_keys(&mut session, after, RUSSIAN);
        assert_eq!(shown(&session), expected);
        session.core.context_policy.model.as_mut().expect("a model").answer = None;
        bundle.give_back(session);
    }
    bundle.clean();
}

/// «и» and «в» typed in the English layout between two names of a line of names are put right though the model, asked with the next name after
/// them, keeps them: in Latin letters hardly anybody writes them there. A letter that is a name itself, one beside a sign, a letter or a number,
/// and one of an English sentence stay as the model says.
#[test]
fn a_russian_letter_between_two_names_is_put_right_by_its_key() {
    let mut bundle = Bundle::load(None);
    for (typed, expected) in [
        ("docker b run ", "docker и run "),
        ("nginx.conf d docker ", "nginx.conf в docker "),
        ("docker c run ", "docker c run "),
        ("docker b 15 ", "docker b 15 "),
        ("docker b x ", "docker b x "),
        ("docker: b run ", "docker: b run "),
        ("docker x b run ", "docker x b run "),
        ("docker 2024 b run ", "docker 2024 b run "),
        ("the plan b run ", "the plan b run "),
        ("option b is ", "option b is "),
    ] {
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        session.core.context_policy.model.as_mut().expect("a model").answer = Some(Arc::new(|item| {
            prediction(if item.field.after.is_empty() && matches!(item.original.as_str(), "b" | "c" | "d") { ContextAction::Suggest } else { ContextAction::Keep })
        }));
        type_keys(&mut session, typed, ENGLISH);
        assert_eq!(shown(&session), expected);
        session.core.context_policy.model.as_mut().expect("a model").answer = None;
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn a_converted_word_the_model_still_converts_stays_and_its_neighbour_keeps_its_sign() {
    let mut bundle = Bundle::load(None);
    assert_eq!(typed(&mut bundle, "vs ", "сщвуб ", ContextAction::Convert), "мы code, ");
    assert_eq!(typed(&mut bundle, "vs ", "сщвуб", ContextAction::Convert), "мы code,");
    bundle.clean();
}

/// `Vs ` typed in English and converted, then each of `next`: with the keys of the Russian layout in the layout the program set,
/// or in a layout picked by hand first. The model converts every word alone, waits with `ф`, and takes `Мы` back when it is asked
/// again. `early`: the early switch is on, which does nothing while a short word waits, and the first word is `Even`, the keys of
/// `Умут`; `twice`: the model has a second look.
fn typed_beyond(bundle: &mut Bundle, next: &[(Option<i32>, &str)], early: bool, twice: bool) -> String {
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, early, false).expect("in memory");
    let model = session.core.context_policy.model.as_mut().expect("a model");
    let shipped = std::mem::replace(&mut model.looks_twice, twice);
    model.answer = Some(Arc::new(|item| {
        prediction(match (item.original.as_str(), item.field.after.is_empty()) {
            ("Vs" | "Even", false) | ("code" | "sandwich" | "-" | "5", _) => ContextAction::Keep,
            ("ф", true) => ContextAction::Wait,
            _ => ContextAction::Convert,
        })
    }));
    let (first, converted) = if early { ("Even ", "Умут ") } else { ("Vs ", "Мы ") };
    type_keys(&mut session, first, ENGLISH);
    assert_eq!(shown(&session), converted);
    for (picked, text) in next {
        if let Some(layout) = picked {
            session.select_layout(*layout);
        }
        type_keys(&mut session, text, picked.map_or(RUSSIAN, |layout| usize::try_from(layout).expect("a layout")));
    }
    let text = shown(&session);
    let model = session.core.context_policy.model.as_mut().expect("a model");
    (model.answer, model.looks_twice) = (None, shipped);
    bundle.give_back(session);
    text
}

/// The next word does not always convert at its own end right after the word: the early switch takes it back while it is
/// typed, a dash stands before it, or a word that waits. The second look is asked there too, and no other model is.
#[test]
fn a_converted_word_goes_back_past_an_early_switch_a_dash_and_a_waiting_word() {
    let mut bundle = Bundle::load(None);
    for (next, early, back, stays) in [
        (vec![(None, "ыфтвцшср ")], true, "Even sandwich ", "Умут sandwich "),
        (vec![(None, "- "), (None, "сщву ")], false, "Vs - code ", "Мы - code "),
        (vec![(None, "- "), (None, "- "), (None, "сщву")], false, "Vs - - code", "Мы - - code"),
        (vec![(None, "ф "), (None, "сщву ")], false, "Vs a code ", "Мы a code "),
        (vec![(None, "ф "), (None, "сщву")], false, "Vs a code", "Мы a code"),
        // A number reads the same in either layout too.
        (vec![(None, "5 "), (None, "сщву ")], false, "Vs 5 code ", "Мы 5 code "),
    ] {
        assert_eq!(typed_beyond(&mut bundle, &next, early, true), back, "{next:?}");
        assert_eq!(typed_beyond(&mut bundle, &next, early, false), stays, "{next:?} without a second look");
    }
    bundle.clean();
}

/// The user saw the layout change, put it back by hand and typed on: the next word is right as typed, and no conversion of it
/// asks about the one before.
#[test]
fn a_converted_word_goes_back_before_a_word_typed_right_in_the_layout_put_back_by_hand() {
    const PICKED: Option<i32> = Some(0);
    let mut bundle = Bundle::load(None);
    for (next, back, stays) in [
        (vec![(PICKED, "code ")], "Vs code ", "Мы code "),
        // With a sign typed after it, and past a dash the layout was picked for, which says nothing of the layout.
        (vec![(PICKED, "code, ")], "Vs code, ", "Мы code, "),
        (vec![(PICKED, "- "), (None, "сщву ")], "Vs - code ", "Мы - code "),
        // A word waiting before it converts with it, and the two of them take the first one back.
        (vec![(None, "ф "), (PICKED, "code ")], "Vs a code ", "Мы a code "),
        // The second word after it asks nothing more.
        (vec![(PICKED, "code "), (None, "сщву ")], "Vs code code ", "Мы code code "),
    ] {
        assert_eq!(typed_beyond(&mut bundle, &next, false, true), back, "{next:?}");
        assert_eq!(typed_beyond(&mut bundle, &next, false, false), stays, "{next:?} without a second look");
    }
    bundle.clean();
}

/// `first` typed in the layout `layout` and converted, then `next`, whose keys went with the layout: the text when the model
/// gives the conversion the probability `converts` as it is asked again.
fn asked_again_with(bundle: &mut Bundle, layout: usize, first: &str, next: &str, converts: f64) -> String {
    let mut session = bundle.session("app", i32::try_from(layout).expect("a layout"), Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    let model = session.core.context_policy.model.as_mut().expect("a model");
    let shipped = std::mem::replace(&mut model.looks_twice, true);
    model.answer = Some(Arc::new(move |item| {
        if item.revisit {
            let action = if converts > 0.5 { ContextAction::Suggest } else { ContextAction::Keep };
            return ContextPrediction { probability: converts.max(1.0 - converts), probabilities: [1.0 - converts, converts, 0.0, 0.0], ..prediction(action) };
        }
        prediction(ContextAction::Convert)
    }));
    type_keys(&mut session, first, layout);
    type_keys(&mut session, next, 1 - layout);
    let text = shown(&session);
    let model = session.core.context_policy.model.as_mut().expect("a model");
    (model.answer, model.looks_twice) = (None, shipped);
    bundle.give_back(session);
    text
}

/// A Latin name in a Russian message is followed by a Russian word as a rule: a doubt leaves its conversion, and it goes back
/// only where the model finds the typed reading the likelier one. A word converted into Russian goes back only where the model is
/// as sure of the typed reading as it has to be to convert a word (`перенёс backup по ssh` came out with `gj`, cycle v112).
#[test]
fn a_word_converted_into_latin_letters_goes_back_only_where_its_typed_reading_is_the_likelier() {
    let mut bundle = Bundle::load(None);
    assert_eq!(asked_again_with(&mut bundle, RUSSIAN, "Руку ", "rjvgjytyn ", 0.6), "Here компонент ");
    assert_eq!(asked_again_with(&mut bundle, RUSSIAN, "Руку ", "rjvgjytyn ", 0.4), "Руку компонент ");
    // A short word both languages write is not asked about again: the head that knows such words was sure of it, and the rest of the
    // model knows the Russian one alone.
    assert_eq!(asked_again_with(&mut bundle, RUSSIAN, "Мгу ", "rjvgjytyn ", 0.4), "Vue компонент ");
    for (converts, expected) in [(0.6, "Мы code "), (0.02, "Мы code "), (0.004, "Vs code ")] {
        assert_eq!(asked_again_with(&mut bundle, ENGLISH, "Vs ", "сщву ", converts), expected, "asked again at {converts}");
    }
    bundle.clean();
}

/// A word Russian texts hardly hold goes back where the model finds its keys the likelier reading: `Ibn Khaldun`, typed right, came out as `Шит Khaldun`
/// with the model for the keys at 0.988. What technical text writes, rare as it is elsewhere, needs the surety of a common word (`бэкап`).
#[test]
fn a_rare_russian_word_goes_back_where_its_keys_are_the_likelier_reading() {
    let mut bundle = Bundle::load(None);
    for (first, converts, expected) in [("Ibn ", 0.4, "Ibn wifi "), ("Ibn ", 0.6, "Шит wifi "), (",'rfg ", 0.4, "бэкап wifi "), ("Vs ", 0.4, "Мы wifi ")] {
        assert_eq!(asked_again_with(&mut bundle, ENGLISH, first, "цшаш ", converts), expected, "{first}asked again at {converts}");
    }
    bundle.clean();
}

/// The signs after a converted word that stay as typed go back with it: `Gjerde, who uses`, typed right, came out as `Поукву, who uses`, and no word after
/// the comma asked about the one before.
#[test]
fn a_converted_word_goes_back_past_the_comma_after_it() {
    let mut bundle = Bundle::load(None);
    assert_eq!(asked_again_with(&mut bundle, ENGLISH, "Ibn, ", "цшаш ", 0.4), "Ibn, wifi ");
    assert_eq!(asked_again_with(&mut bundle, ENGLISH, "Ibn, ", "цшаш ", 0.6), "Шит, wifi ");
    assert_eq!(asked_again_with(&mut bundle, ENGLISH, "Ibn, ", "цшаш", 0.4), "Ibn, wifi");
    bundle.clean();
}

/// `first` typed and converted, then `next` with the keys of the layout it set, a second and a half of rest after each word where `rests`: the model waits with `Ш` for
/// its next word and takes `Шит` back when it is asked again.
fn typed_with_rests(first: &str, next: &str, rests: bool, early: bool) -> String {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, early, false).expect("in memory");
    let model = session.core.context_policy.model.as_mut().expect("a model");
    model.looks_twice = true;
    model.answer = Some(Arc::new(|item| {
        prediction(match (item.original.as_str(), item.field.after.is_empty(), item.revisit) {
            ("Ш", true, _) => ContextAction::Wait,
            ("Ibn" | "Ehhh," | "Ehhh" | "Ш" | "рщзу" | "рщз" | "рщ", _, false) => ContextAction::Convert,
            _ => ContextAction::Keep,
        })
    }));
    for (text, layout) in std::iter::once((first, ENGLISH)).chain(next.split_inclusive(' ').map(|word| (word, RUSSIAN))) {
        let word = text.trim_end();
        type_keys(&mut session, word, layout);
        if rests {
            session.idle(1.5);
        }
        type_keys(&mut session, &text[word.len()..], layout);
    }
    let text = shown(&session);
    session.core.context_policy.model.as_mut().expect("a model").answer = None;
    bundle.give_back(session);
    bundle.clean();
    text
}

/// A rest after each word puts it right before its space, and it goes back as one converted at that space does: with a word that waited between (`Ehhh, I hope`, typed
/// right, came out as `Урррб I hope`), with the signs after it, with a last key that is a sign in one layout and a letter in the other, and where the next word is
/// switched while it is typed.
#[test]
fn a_word_put_right_at_a_rest_goes_back_with_the_next_ones() {
    for rests in [false, true] {
        for early in [false, true] {
            let said = |first, next| typed_with_rests(first, next, rests, early);
            assert_eq!(said("Ibn ", "Ш рщзу "), "Ibn I hope ", "rests {rests}, early switch {early}");
            assert_eq!(said("Ibn, ", "рщзу "), "Ibn, hope ", "rests {rests}, early switch {early}");
        }
        assert_eq!(typed_with_rests("Ehhh, ", "Ш рщзу ", rests, false), "Ehhh, I hope ", "rests {rests}");
    }
}

/// An undo types every key of the pair in the layout the conversion had set, as after any other pair, the comma too, whose key is `б` there: what the engine
/// holds of the text is what stands in it.
#[test]
fn an_undo_of_a_word_that_went_back_past_a_comma_knows_what_it_typed() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    let model = session.core.context_policy.model.as_mut().expect("a model");
    model.answer = Some(Arc::new(|item| prediction(if item.revisit { ContextAction::Keep } else { ContextAction::Convert })));
    type_keys(&mut session, "Ibn, ", ENGLISH);
    type_keys(&mut session, "цшаш ", RUSSIAN);
    assert_eq!(shown(&session), "Ibn, wifi ");
    session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
    assert_eq!(shown(&session), "Шитб цшаш ");
    assert!(session.core.context_policy.stream.text.ends_with("Шитб цшаш "), "{}", session.core.context_policy.stream.text);
    session.core.context_policy.model.as_mut().expect("a model").answer = None;
    bundle.give_back(session);
    bundle.clean();
}

/// A sign typed in the other layout than its word is no key of the word's own: the comma of the Russian layout is `?` in the English one, and gone back with it, `Ibn,`
/// would come out `Ibn?`. The word stays. So does one with a sign typed after an early switch, in the layout it set.
#[test]
fn a_word_with_a_sign_of_the_other_layout_after_it_stays() {
    let mut bundle = Bundle::load(None);
    for (typed, picked, sign, early, expected) in [("Ibn", true, ", ", false, "Шит, wifi "), ("Even", false, ": ", true, "Умут: wifi ")] {
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, early, false).expect("in memory");
        let model = session.core.context_policy.model.as_mut().expect("a model");
        model.answer = Some(Arc::new(|item| {
            let converts = matches!(item.original.as_str(), "Ibn" | "Even" | "цшаш") && !item.revisit;
            prediction(if converts { ContextAction::Convert } else { ContextAction::Keep })
        }));
        for character in typed.chars() {
            press(&mut session, character, ENGLISH);
        }
        if picked {
            session.select_layout(1);
        }
        for character in sign.chars() {
            press(&mut session, character, RUSSIAN);
        }
        session.idle(1.0);
        type_keys(&mut session, "цшаш ", RUSSIAN);
        assert_eq!(shown(&session), expected, "{typed}");
        session.core.context_policy.model.as_mut().expect("a model").answer = None;
        bundle.give_back(session);
    }
    bundle.clean();
}

/// Before a word English prose writes and Russian technical text hardly does, with no Russian text before the pair, the phrase is
/// an English one: a doubt takes the Russian word back (`ye who`, typed right, came out as `ну who`, cycle v112). A name after it
/// leaves it. Keys English prose never writes begin no English sentence (`pf go` is `за go`), initials aside.
#[test]
fn a_word_converted_into_russian_goes_back_at_a_doubt_before_a_word_of_an_english_sentence() {
    let mut bundle = Bundle::load(None);
    for (first, next, expected) in [("Ye ", "црщ ", "Ye who "), ("Ye ", "цшаш ", "Ну wifi "), ("pf ", "пщ ", "за go "), ("CJ ", "цуте ", "CJ went ")] {
        assert_eq!(asked_again_with(&mut bundle, ENGLISH, first, next, 0.6), expected);
    }
    bundle.clean();
}

/// Keys no text writes at all make a common Russian word, and it stays however sure of them the model is now; keys somebody writes (`pf`) and
/// initials go back at that.
#[test]
fn a_common_russian_word_whose_keys_nobody_writes_stays_before_any_word() {
    let mut bundle = Bundle::load(None);
    for (first, next, expected) in [("gj ", "пщ ", "по go "), ("gj ", "оы ", "по js "), ("pf ", "пщ ", "pf go "), ("GJ ", "цуте ", "GJ went ")] {
        assert_eq!(asked_again_with(&mut bundle, ENGLISH, first, next, 0.005), expected);
    }
    bundle.clean();
}

/// A short name in small letters whose keys are no Russian word is such a name too (`mr и` came out as `ьк и`, cycle v112). What
/// Russian text writes as typed (`ге`) and a reading that is no word (`гупшуп`) go back at the same doubt. One that texts write a hundred
/// times as often as Russian text its keys stays whatever the model says of it now: it was converted by what it is.
#[test]
fn a_short_latin_name_whose_keys_are_no_russian_word_stays_at_a_doubt() {
    let mut bundle = Bundle::load(None);
    for (typed, converts, expected) in [("ьк ", 0.94, "mr если "), ("м4 ", 0.94, "v4 если "), ("з67 ", 0.94, "p67 если "), ("ьк ", 0.4, "mr если "), ("ге ", 0.97, "ге если "), ("гупшуп ", 0.97, "гупшуп если ")] {
        assert_eq!(asked_again_with(&mut bundle, RUSSIAN, typed, "tckb ", converts), expected, "{typed}asked again at {converts}");
    }
    bundle.clean();
}

/// A word in capitals converted out of the Russian layout is an abbreviation wherever it stands: inside a phrase, where the
/// second look does not read it, a doubt leaves its conversion too (`не HK а`), and it goes back only where the model finds
/// the typed reading the likelier one.
#[test]
fn a_word_in_capitals_converted_inside_a_phrase_goes_back_only_where_its_typed_reading_is_the_likelier() {
    let mut bundle = Bundle::load(None);
    for (converts, expected) in [(0.6_f64, "не HK а "), (0.4, "не РЛ а ")] {
        let mut session = bundle.session("app", i32::try_from(RUSSIAN).expect("a layout"), Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        let model = session.core.context_policy.model.as_mut().expect("a model");
        let shipped = std::mem::replace(&mut model.looks_twice, true);
        model.answer = Some(Arc::new(move |item| {
            if item.revisit {
                let action = if converts > 0.5 { ContextAction::Suggest } else { ContextAction::Keep };
                return ContextPrediction { probability: converts.max(1.0 - converts), probabilities: [1.0 - converts, converts, 0.0, 0.0], ..prediction(action) };
            }
            prediction(if matches!(item.original.as_str(), "РЛ" | "f") { ContextAction::Convert } else { ContextAction::Keep })
        }));
        type_keys(&mut session, "не РЛ ", RUSSIAN);
        assert_eq!(shown(&session), "не HK ", "the abbreviation converts");
        type_keys(&mut session, "а ", RUSSIAN);
        assert_eq!(shown(&session), expected, "asked again at {converts}");
        let model = session.core.context_policy.model.as_mut().expect("a model");
        (model.answer, model.looks_twice) = (None, shipped);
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

/// A key of the layout `layout`, as the user types it there.
fn stroke(character: char, layout: usize) -> Arc<KeyEvent> {
    let key = KEYS.iter().find(|key| key.characters[layout] == character).expect("a key of the layout");
    Arc::new(KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: key.characters[0].to_string(),
        character: character.to_string(),
        characters: key.strings(),
        group: i32::try_from(layout).expect("a layout"),
        ..KeyEvent::default()
    })
}

/// The layout changed by hand once more between the next word and the sign after it: the sign is no part of the pair, whose
/// keys are all typed again in one layout, and the converted word stands.
#[test]
fn a_converted_word_stays_before_a_word_whose_sign_is_typed_in_the_other_layout() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    let model = session.core.context_policy.model.as_mut().expect("a model");
    let shipped = std::mem::replace(&mut model.looks_twice, true);
    model.answer = Some(Arc::new(|item| prediction(if item.field.after.is_empty() { ContextAction::Convert } else { ContextAction::Keep })));
    type_keys(&mut session, "Vs ", ENGLISH);
    assert_eq!(shown(&session), "Мы ");
    let code: Vec<_> = "code".chars().map(|letter| stroke(letter, ENGLISH)).collect();
    let core = &mut session.core;
    let converted = core.provisional.clone().expect("the word converted just now");
    for (layout, back) in [(ENGLISH, true), (RUSSIAN, false)] {
        core.context_policy.stream.text = "Мы code, ".to_owned();
        let plan = core.revert_before_picked_word(Some(&converted), None, &code, &[stroke(',', layout)], &stroke(' ', ENGLISH), "app").expect("no failure");
        assert_eq!(plan.is_some(), back, "the sign typed in layout {layout}");
    }
    let model = core.context_policy.model.as_mut().expect("a model");
    (model.answer, model.looks_twice) = (None, shipped);
    bundle.give_back(session);
    bundle.clean();
}

/// A short word converted at its space waits only for a next word to go back with: a pause has nothing left to convert.
/// It was erased and typed once more at every such pause, in a field that cannot be read.
#[test]
fn a_pause_does_not_convert_a_converted_word_again() {
    let mut bundle = Bundle::load(None);
    for (typed, word) in [("d", "в"), ("gj", "по"), ("yt", "не")] {
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
        type_keys(&mut session, &format!("{typed} "), ENGLISH);
        session.idle(3.0);
        assert_eq!(shown(&session), format!("{word} "));
        assert_eq!(session.backend.corrections().len(), 1, "{word}: one correction");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A lone letter that opens the text is converted at its space and waits only for a next word to go back with. The pause
/// after a second space typed it once more, erasing that space and the letter: `вв `. In a field that cannot be read.
#[test]
fn a_pause_after_a_second_space_leaves_the_converted_word_whole() {
    let mut bundle = Bundle::load(None);
    for spaces in [" ", "  ", "   "] {
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
        type_keys(&mut session, &format!("d{spaces}"), ENGLISH);
        session.idle(3.0);
        assert_eq!(shown(&session), format!("в{spaces}"), "{spaces:?}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// With no context model (its file damaged) nobody answers the second question, and the correction made stands.
#[test]
fn a_converted_word_stays_when_there_is_no_model_to_ask() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.write(DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    let model = session.core.context_policy.model.take();
    type_keys(&mut session, "ghbdtn ", ENGLISH);
    type_keys(&mut session, "руддщ ", RUSSIAN);
    assert_eq!(shown(&session), "привет hello ");
    session.core.context_policy.model = model;
    bundle.give_back(session);
    bundle.clean();
}

/// `word` typed with the keys of the Russian layout, the early switch on, the model in doubt about it at its space.
fn doubted_after_a_switch(bundle: &mut Bundle, word: &str) -> String {
    let mut session = bundle.session("app", 1, Vec::new());
    let model = session.core.context_policy.model.as_mut().expect("a model");
    model.answer = Some(Arc::new(|_| ContextPrediction { probabilities: [0.4, 0.3, 0.0, 0.3], probability: 0.4, ..prediction(ContextAction::Suggest) }));
    type_keys(&mut session, &format!("{word} "), RUSSIAN);
    let text = shown(&session);
    session.core.context_policy.model.as_mut().expect("a model").answer = None;
    bundle.give_back(session);
    text
}

#[test]
fn a_switch_the_model_doubts_at_the_end_of_the_word_is_taken_back_where_the_typed_letters_read_better() {
    let mut bundle = Bundle::load(None);
    // `Ифку` was switched to `Bare` while it was typed, and the whole word stayed `Barebkm`, which no language writes.
    assert_eq!(doubted_after_a_switch(&mut bundle, "Ифкуиль"), "Ифкуиль ");
    // The keys of `rustls`, no word either, read worse as typed: the switch stands.
    assert_eq!(doubted_after_a_switch(&mut bundle, "кгыеды"), "rustls ");
    bundle.clean();
}

/// Two words in capitals under one Shift: the correction of the first waits for the Shift to come up, and the second ends
/// before that. The first is settled with the second: it was left as typed, `GHBDTN `, and the second beside it.
#[test]
fn two_words_under_one_shift_are_both_corrected() {
    let mut bundle = Bundle::load(None);
    for (keys, expected) in [("GHBDTN VBH ", "ПРИВЕТ МИР "), ("GHBDTN ", "ПРИВЕТ "), ("HELLO WORLD ", "HELLO WORLD ")] {
        for read in [true, false] {
            let mut session = bundle.session("editor", 0, Vec::new());
            session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, read, false).expect("in memory");
            under_one_shift(&mut session, keys);
            assert_eq!(shown(&session), expected, "{keys:?}, the field read: {read}");
            bundle.give_back(session);
        }
    }
    bundle.clean();
}

/// Every key of `text` typed in English with one Shift held from before the first to after the last.
fn under_one_shift(session: &mut Session, text: &str) {
    let shift = KeyEvent { pressed: true, keycode: 50, key_name: "Shift_L".to_owned(), ..KeyEvent::default() };
    session.handle(shift.clone());
    for character in text.chars() {
        let key = KEYS.iter().find(|key| key.characters[ENGLISH] == character).unwrap_or_else(|| panic!("no key types {character:?}"));
        let strings = key.strings();
        let group = session.backend.group();
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: key.characters[0].to_string(),
            character: strings[usize::try_from(group).expect("a layout")].clone(),
            characters: strings,
            group,
            state: SHIFT_MASK,
            ..KeyEvent::default()
        });
        session.idle(0.1);
    }
    session.handle(KeyEvent { pressed: false, state: SHIFT_MASK, ..shift });
    session.idle(2.0);
}
