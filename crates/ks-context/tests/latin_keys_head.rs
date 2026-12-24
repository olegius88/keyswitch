//! The head of the keys of a Latin name typed with the Russian layout on (cycle v113): `гзч` for `upx`, `ГИб` for `UB,`, `хеуые`
//! for `[test`, which the rest of the model left, only suggested or was sure of where a rule refused the reading. Its class, what
//! it reads, that it speaks last and only converts, that the rule yields to its conversion alone, and that a model without its
//! weights answers as before.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::LATIN_KEYS_FEATURE_PREFIX;
use ks_context::context_action_features::{latin_keys_question, reads_typos};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::context_policy::{ContextPolicy, DecideOptions, reads_as_a_word};
use ks_context::flat_table::WeightTable;
use ks_lang::Resources;
use ks_lang::detector::DetectionDecision;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

fn resources() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"))
}

fn tables() -> Arc<TermTables> {
    Arc::new(TermTables::load(&resources().join("models")).expect("the shipped tables"))
}

const RUSSIAN: &str = "я думаю, что это ";

fn field(before: &str) -> FieldContext {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    field
}

/// A question about keys typed in the Russian layout after `before`, asked at a space.
fn asked(original: &str, alternative: &str, before: &str) -> ContextEvidence {
    let mut item = ContextEvidence::new(original, alternative, 1, field(before));
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item
}

/// A model whose rest answers every question by `rest`, with the letters of the tokens asked about known, and with the weights
/// given.
fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let mut weights = vec![("bias", rest)];
    for letters in ["source:char:1:2:гз", "target:char:1:2:up", "source:char:1:2:ги", "target:char:1:2:ub", "source:char:1:2:чб", "target:char:1:2:^x", "source:char:1:2:^ф", "target:char:1:2:^a"] {
        weights.push((letters, [0.0; 4]));
    }
    weights.extend(heads.iter().copied());
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-latin-keys", 0.99, tables.clone())
}

const LEAVE: [f64; 4] = [3.0, 0.0, 0.0, 0.0];
const CONVERT: [f64; 4] = [0.0, 9.0, 0.0, 0.0];
const KEEP: [f64; 4] = [9.0, 0.0, 0.0, 0.0];
const TURNS: [(&str, [f64; 4]); 3] = [("latinkeys|bias:word", CONVERT), ("latinkeys|bias:one", CONVERT), ("latinkeys|bias:code", CONVERT)];
const KEEPS: [(&str, [f64; 4]); 3] = [("latinkeys|bias:word", KEEP), ("latinkeys|bias:one", KEEP), ("latinkeys|bias:code", KEEP)];

/// The features of the head of a question the rest of a model leaves, without its prefix.
fn head(item: &ContextEvidence, tables: &Arc<TermTables>) -> BTreeSet<String> {
    let features = model(tables, LEAVE, &[]).latin_features_fitted_onto(item).expect("features").expect("a question of the head");
    assert!(features.keys().all(|name| name.starts_with(LATIN_KEYS_FEATURE_PREFIX)), "{features:?}");
    features.keys().filter_map(|name| name.strip_prefix(LATIN_KEYS_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_russian_letters_no_text_writes_whose_keys_type_latin_ones() {
    let tables = tables();
    for (original, alternative) in [
        ("гзч", "upx"), ("ГИб", "UB,"), ("чб", "x,"), ("хеуые", "[test"), ("С№", "C#"), ("фкпмх0ъ", "argv[0]"), ("теб", "nt,"), ("ещеб", "tot,"),
    ] {
        assert!(latin_keys_question(original, alternative, 1, RUSSIAN, &tables), "{original}");
        assert!(reads_typos(original, alternative, 1, RUSSIAN, "", &tables), "{original}");
        // The first word of a field is not of the class: it has heads of its own.
        assert!(!latin_keys_question(original, alternative, 1, "", &tables) && !latin_keys_question(original, alternative, 1, " \n", &tables), "{original}");
    }
    // A Russian word, also where its other reading is one or ends in a sign; an abbreviation written more often than the Latin one
    // of its keys, or not ten times as seldom; a name spelt in Russian letters, which no text writes in either layout; a letter alone, a sign typed alike
    // beside it or not; letters and digits alone, or with a sign at an end; keys of the English layout; both scripts in one
    // token; no Latin letter in the reading.
    for (original, alternative, group) in [
        ("привет", "ghbdtn", 1), ("учу", "exe", 1), ("об", "j,", 1), ("мб", "v,", 1), ("КП", "RG", 1), ("КПИ", "RGB", 1), ("митап", "vbnfg", 1), ("чатгптб", "xfnugn,", 1), ("с", "c", 1), ("ч", "x", 1), ("(ф", "(a", 1), ("С++", "C++", 1), ("ц4и", "w4b", 1), ("шзм6б", "ipv6,", 1), ("(ФЙ9", "(AQ9", 1), ("ghbdtn", "привет", 0), ("фa", "aa", 1), ("бю", ",.", 1), ("12", "12", 1),
    ] {
        assert!(!latin_keys_question(original, alternative, group, RUSSIAN, &tables), "{original}");
    }
}

#[test]
fn a_reading_with_a_sign_where_no_word_has_one_is_no_word() {
    assert!(reads_as_a_word("гзч", "upx") && reads_as_a_word("ювшые", ".dist") && reads_as_a_word("вщтэе", "don't") && reads_as_a_word("ыевЖЖыцфз", "std::swap"));
    assert!(!reads_as_a_word("ГИб", "UB,") && !reads_as_a_word("хеуые", "[test") && !reads_as_a_word("учеб", "ext,"));
    // A token typed with a digit or a sign in it is judged by no such rule.
    assert!(reads_as_a_word("фкпмх0ъ", "argv[0]"));
}

#[test]
fn the_head_reads_the_counts_of_both_readings_and_what_stands_around() {
    let tables = tables();
    let keys = head(&asked("ГИб", "UB,", RUSSIAN), &tables);
    for told in ["bias:word", "opens:none:word", "closes:,:word", "case:upper:word", "letters:2:word", "previous:ru::word", "among:0:code:0:word", "echo:0:0:word", "after:none:none:word", "boundary:space::word"] {
        assert!(keys.contains(told), "{told}: {keys:?}");
    }
    assert!(keys.iter().any(|name| name.starts_with("lean:")) && keys.contains("measure:lean:word"), "{keys:?}");
    // `еще` is what is left of `ещеб` without the key of the comma; no word begins with `ещеб`, and many with `теб`.
    let from = |keys: &BTreeSet<String>, name: &str| keys.iter().filter(|key| key.starts_with(&format!("{name}:from:"))).count();
    let (cut, signed) = (head(&asked("теб", "nt,", RUSSIAN), &tables), head(&asked("ещеб", "tot,", RUSSIAN), &tables));
    assert!(from(&cut, "begins") > 8 && from(&signed, "begins") == 0, "{cut:?} {signed:?}");
    assert!(from(&signed, "stem") > 8 && from(&cut, "stem") > 0, "{cut:?} {signed:?}");
    // One letter with a sign is read by itself, and letters with signs between them by the rarest word among them.
    let letter = head(&asked("чб", "x,", "значение "), &tables);
    assert!(letter.contains("letter:x:one") && letter.contains("closes:,:one"), "{letter:?}");
    let code = head(&asked("фкпмх0ъ", "argv[0]", "в "), &tables);
    assert!(code.contains("bias:code") && code.contains("closes:]:code"), "{code:?}");
    // A word opened by a sign, and no word before it but signs.
    let opened = head(&asked("хеуые", "[test", "( "), &tables);
    assert!(["opens:[:word", "closes:none:word", "previous:none:(:word"].iter().all(|told| opened.contains(*told)), "{opened:?}");
    // What stands earlier in the text, a number before the token, and a next word it is asked again beside.
    let mut again = asked("гзч", "upx", "через upx = 5 ");
    "и".clone_into(&mut again.field.after);
    again.after_origin = AfterOrigin::KeptNextWord;
    let again = head(&again, &tables);
    assert!(["echo:1:0:word", "previous:number::word", "among:1:code:1:word", "after:kept_next_word:ru:word"].iter().all(|told| again.contains(*told)), "{again:?}");
    // By how much a key of the token is likelier in one layout, where the orthotactic model says so.
    let mut judged = asked("чб", "x,", "в ");
    (judged.ortho_typed_mean, judged.ortho_other_mean) = (Some(-4.5), Some(-2.0));
    let judged = head(&judged, &tables);
    assert!(judged.contains("ortho:-3:one") && letter.contains("ortho:na:one"), "{judged:?}");
}

#[test]
fn the_head_speaks_last_and_only_converts() {
    let tables = tables();
    // The answer, and whether it is the head's.
    let answer = |item: &ContextEvidence, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        let said = model(&tables, rest, heads).predict(item);
        (said.action, said.latin_name)
    };
    let (name, signed) = (asked("гзч", "upx", RUSSIAN), asked("ГИб", "UB,", RUSSIAN));
    let (own, rests, kept) = ((ContextAction::Convert, true), (ContextAction::Convert, false), (ContextAction::Keep, false));
    assert_eq!((answer(&name, LEAVE, &TURNS), answer(&name, LEAVE, &KEEPS), answer(&name, LEAVE, &[])), (own, kept, kept));
    // What the rest converts is not put to the head, but for a reading a rule would refuse: unconfirmed, it is the rest's still.
    assert_eq!((answer(&name, CONVERT, &TURNS), answer(&signed, CONVERT, &KEEPS)), (rests, rests));
    assert_eq!((answer(&signed, CONVERT, &TURNS), answer(&signed, CONVERT, &[])), (own, rests));
    // Nor is the first word of a field.
    assert_eq!(answer(&asked("гзч", "upx", ""), LEAVE, &TURNS), kept);
    // The head is fitted onto the questions it is asked: how far the rest leans in them.
    let lean = |item: &ContextEvidence, rest: [f64; 4]| model(&tables, rest, &[]).latin_lean_fitted_onto(item).expect("a lean");
    assert!(lean(&name, LEAVE).is_some_and(|lean| (lean + 3.0).abs() < 1e-9) && lean(&signed, CONVERT).is_some_and(|lean| lean > 8.0));
    assert_eq!((lean(&name, CONVERT), lean(&asked("привет", "ghbdtn", RUSSIAN), LEAVE)), (None, None));
    // A fit of the other heads reads such a question as they do, and this head reads none of what the rest converts.
    let onto = model(&tables, LEAVE, &[]);
    assert!(onto.features_fitted_onto(&name).expect("features").keys().all(|feature| !feature.starts_with(LATIN_KEYS_FEATURE_PREFIX)));
    assert_eq!(model(&tables, CONVERT, &[]).latin_features_fitted_onto(&name), Ok(None));
}

#[test]
fn the_rule_on_a_reading_that_is_no_word_yields_to_the_head_alone() {
    let (resources, tables) = (Resources::new(resources()), tables());
    let detector = resources.language_detector(&["en_US", "ru_RU"]).expect("the detector");
    let mut policy = ContextPolicy::new(&resources, None, None, None);
    // What the policy makes of keys typed in the Russian layout with a model of the weights given.
    let mut decided = |original: &str, reading: &str, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        policy.model = Some(model(&tables, rest, heads));
        let score = detector.model_for(1).expect("the second model").score(original);
        let baseline = DetectionDecision::new(false, original, reading, 1, 0, 0.9, "test", score.clone(), score);
        let options = DecideOptions { field_override: Some(field("пусть есть ")), boundary_text: " ", ..DecideOptions::default() };
        let result = policy.decide(&baseline, reading, 0, &detector, "space", "assist", &options).expect("a decision");
        (result.decision.should_convert, result.fallback_reason)
    };
    assert_eq!(decided("ГИб", "UB,", CONVERT, &[]), (false, "replacement_not_a_word".to_owned()));
    for (keys, reading) in [("ГИб", "UB,"), ("чб", "x,"), ("гзч", "upx")] {
        assert_eq!(decided(keys, reading, LEAVE, &TURNS), (true, String::new()), "{keys}");
        assert!(!decided(keys, reading, LEAVE, &KEEPS).0, "{keys}");
    }
    assert_eq!(decided("ГИб", "UB,", CONVERT, &TURNS), (true, String::new()));
    assert!(!decided("ГИб", "UB,", CONVERT, &KEEPS).0);
    // A letter alone or with digits is not of its class, and the rule on it stands.
    assert!(!decided("ч", "x", CONVERT, &TURNS).0 && !decided("ф81", "a81", CONVERT, &TURNS).0);
}
