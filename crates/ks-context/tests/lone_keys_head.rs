//! The head of a letter alone typed in the layout of the other language (cycle v115): `Т` for `N`, `\т` for `\n`, `n.` for `т.`. Its
//! class, what it reads, that it speaks last and only converts, that the rule on a letter alone yields to it, and that a model without
//! its weights answers as before.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::{DIGIT_KEYS_FEATURE_PREFIX, LONE_KEYS_FEATURE_PREFIX};
use ks_context::context_action_features::{last_class, lone_keys_question};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::context_policy::{ContextPolicy, DecideOptions};
use ks_context::flat_table::WeightTable;
use ks_lang::Resources;
use ks_lang::detector::DetectionDecision;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

const RUSSIAN: &str = "для массива из ";
const LEAVE: [f64; 4] = [3.0, 0.0, 0.0, 0.0];
const CONVERT: [f64; 4] = [0.0, 9.0, 0.0, 0.0];
const KEEP: [f64; 4] = [30.0, 0.0, 0.0, 0.0];
const TURNS: [(&str, [f64; 4]); 2] = [("lonekeys|bias:one", CONVERT), ("lonekeys|bias:back", CONVERT)];
const KEEPS: [(&str, [f64; 4]); 2] = [("lonekeys|bias:one", KEEP), ("lonekeys|bias:back", KEEP)];

fn resources() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"))
}

fn tables() -> Arc<TermTables> {
    Arc::new(TermTables::load(&resources().join("models")).expect("the shipped tables"))
}

fn field(before: &str) -> FieldContext {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    field
}

fn asked(original: &str, alternative: &str, group: i64, before: &str) -> ContextEvidence {
    let mut item = ContextEvidence::new(original, alternative, group, field(before));
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item
}

fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let weights: Vec<(&str, [f64; 4])> = std::iter::once(("bias", rest)).chain(heads.iter().copied()).collect();
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-lone-keys", 0.99, tables.clone())
}

/// The features of the head of a question the rest of a model leaves, without its prefix.
fn head(item: &ContextEvidence, tables: &Arc<TermTables>) -> BTreeSet<String> {
    let features = model(tables, LEAVE, &[]).last_features_fitted_onto(item, LONE_KEYS_FEATURE_PREFIX).expect("features").expect("a question of the head");
    assert!(features.keys().all(|name| name.starts_with(LONE_KEYS_FEATURE_PREFIX)), "{features:?}");
    features.keys().filter_map(|name| name.strip_prefix(LONE_KEYS_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_one_letter_and_signs() {
    let tables = tables();
    for (original, alternative, group) in [("т", "n", 1), ("Т", "N", 1), ("(ч", "(x", 1), ("%с", "%c", 1), ("\\в", "\\d", 1), ("n", "т", 0), ("n/", "т.", 0), ("b", "и", 0)] {
        assert!(lone_keys_question(original, alternative, group, RUSSIAN), "{original}");
        assert_eq!(last_class(original, alternative, group, [RUSSIAN, ""], &tables), Some(LONE_KEYS_FEATURE_PREFIX), "{original}");
    }
    for (original, alternative, group, before) in [
        // The first token of a field, a Russian word of one letter, more letters, a digit, no letter in the other layout, a third layout.
        ("т", "n", 1, ""), ("т", "n", 1, " \n"), ("с", "c", 1, RUSSIAN), ("С,", "C,", 1, RUSSIAN), ("С++", "C++", 1, RUSSIAN), ("ту", "ne", 1, RUSSIAN), ("т2", "n2", 1, RUSSIAN), ("ю", ".", 1, RUSSIAN),
        ("т", "n", 2, RUSSIAN),
        // Right after a letter or a digit: the rest of a word that stood there.
        ("т", "n", 1, "создаш"), ("т", "n", 1, "версия 2"),
        // Right after a closing bracket; a capital that looks like another Latin letter.
        ("т", "n", 1, "сумма (int)"), ("Н", "Y", 1, RUSSIAN),
        // A letter no Russian word begins with.
        ("ы", "s", 1, RUSSIAN), ("Ь", "M", 1, RUSSIAN), ("s", "ы", 0, RUSSIAN),
        // Typed with the English layout on, in a line of no Russian letter.
        ("n", "т", 0, "the number "), ("n", "т", 0, "размер\nthe number "),
        // The key of a Russian word where a variable stands before it.
        ("b", "и", 0, "объект B "),
    ] {
        assert!(!lone_keys_question(original, alternative, group, before), "{original} after {before:?}");
    }
    assert_eq!(last_class("А5", "F5", 1, [RUSSIAN, ""], &tables), Some(DIGIT_KEYS_FEATURE_PREFIX));
}

#[test]
fn it_reads_the_letter_its_signs_and_what_stands_around() {
    let tables = tables();
    let key = head(&asked("Т", "N", 1, RUSSIAN), &tables);
    for name in ["bias:one", "letter:n:one", "case:1:one", "signs:::one", "previous:ru::one", "word:из:one", "letter:n:word:из:one", "stem:масси:one", "alone:0:0:one", "letter:n:case:1:one"] {
        assert!(key.contains(name), "{name}: {key:?}");
    }
    // Words of fewer letters than a stem has say nothing of the text.
    assert!(!key.iter().any(|name| name.starts_with("stem:для")), "{key:?}");
    assert!(head(&asked("т++", "n++", 1, RUSSIAN), &tables).contains("signs::++:one"));
    // The end of a word torn by a space.
    assert!(head(&asked("ш", "i", 1, "нажатие клави "), &tables).contains("ends:1:one") && key.contains("ends:0:one"));
    // A Latin letter alone before, and a Russian one that is no word.
    assert!(head(&asked("т", "n", 1, "от x до "), &tables).contains("alone:1:0:one"));
    assert!(head(&asked("т", "n", 1, "и т. д. или "), &tables).contains("alone:0:1:one"));
    // Typed with the English layout on; the word after it.
    assert!(head(&asked("n/", "т.", 0, RUSSIAN), &tables).contains("letter:n:back"));
    let mut followed = asked("т", "n", 1, RUSSIAN);
    "Элементов есть".clone_into(&mut followed.field.after);
    let followed = ContextEvidence { after_origin: AfterOrigin::Field, ..followed };
    let read = head(&followed, &tables);
    assert!(read.contains("next:элементов:one") && read.contains("after:field:ru:one"), "{read:?}");
}

#[test]
fn it_speaks_last_and_only_converts() {
    let tables = tables();
    let answer = |item: &ContextEvidence, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        let said = model(&tables, rest, heads).predict(item);
        (said.action, said.latin_name)
    };
    let (letter, back) = (asked("Т", "N", 1, RUSSIAN), asked("n", "т", 0, RUSSIAN));
    let own = (ContextAction::Convert, true);
    assert_eq!((answer(&letter, LEAVE, &TURNS), answer(&back, LEAVE, &TURNS)), (own, own));
    // Any other answer of its leaves the one before (a model of a bias alone knows no letter of the token, and only suggests). A model
    // without its weights answers as before, and so does one asked about a letter typed inside a word or at which typing stopped.
    let suggested = (ContextAction::Suggest, false);
    assert_eq!((answer(&letter, LEAVE, &KEEPS), answer(&back, LEAVE, &KEEPS), answer(&letter, LEAVE, &[])), (suggested, suggested, suggested));
    assert_eq!(answer(&ContextEvidence { trigger: "pause".to_owned(), ..letter.clone() }, LEAVE, &TURNS), suggested);
    assert_eq!(answer(&ContextEvidence { inside: true, ..letter.clone() }, LEAVE, &TURNS), suggested);
    assert!(model(&tables, LEAVE, &[]).last_lean_fitted_onto(&letter, LONE_KEYS_FEATURE_PREFIX).expect("a lean").is_some_and(|lean| (lean + 3.0).abs() < 1e-9));
    assert_eq!(model(&tables, LEAVE, &[]).last_lean_fitted_onto(&letter, DIGIT_KEYS_FEATURE_PREFIX), Ok(None));
}

#[test]
fn the_rule_on_a_letter_alone_yields_to_it() {
    let (resources, tables) = (Resources::new(resources()), tables());
    let detector = resources.language_detector(&["en_US", "ru_RU"]).expect("the detector");
    let mut policy = ContextPolicy::new(&resources, None, None, None);
    let mut converts = |rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        policy.model = Some(model(&tables, rest, heads));
        let score = detector.model_for(1).expect("the second model").score("Т");
        let baseline = DetectionDecision::new(false, "Т", "N", 1, 0, 0.9, "test", score.clone(), score);
        let options = DecideOptions { field_override: Some(field(RUSSIAN)), boundary_text: " ", ..DecideOptions::default() };
        policy.decide(&baseline, "N", 0, &detector, "space", "assist", &options).expect("a decision").decision.should_convert
    };
    assert!(converts(LEAVE, &TURNS));
    assert!(!converts(CONVERT, &[]) && !converts(LEAVE, &KEEPS));
}
