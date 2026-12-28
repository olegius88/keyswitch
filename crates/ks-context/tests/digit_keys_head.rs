//! The head of a token of letters and digits typed in the layout of the other language (cycle v114): `А5` for `F5`, `м2` for `v2` and
//! `60cv` for `60см`, which the rest of the model left or only suggested. Its class, what it reads, that it speaks last and only
//! converts, that the rule on a letter alone yields to it, and that a model without its weights answers as before.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::{DIGIT_KEYS_FEATURE_PREFIX, LATIN_KEYS_FEATURE_PREFIX};
use ks_context::context_action_features::{digit_keys_question, last_class};
use ks_context::context_model::{ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::context_policy::{ContextPolicy, DecideOptions};
use ks_context::flat_table::WeightTable;
use ks_lang::Resources;
use ks_lang::detector::DetectionDecision;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

const RUSSIAN: &str = "нужно нажать ";
const LEAVE: [f64; 4] = [3.0, 0.0, 0.0, 0.0];
const CONVERT: [f64; 4] = [0.0, 9.0, 0.0, 0.0];
const TURNS: [(&str, [f64; 4]); 4] = [("digitkeys|bias:one:end", CONVERT), ("digitkeys|bias:more:end", CONVERT), ("digitkeys|bias:back:end", CONVERT), ("digitkeys|bias:back-more:end", CONVERT)];
const KEEPS: [(&str, [f64; 4]); 1] = [("digitkeys|bias:one:end", [9.0, 0.0, 0.0, 0.0])];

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
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-digit-keys", 0.99, tables.clone())
}

/// The features of the head of a question the rest of a model leaves, without its prefix.
fn head(item: &ContextEvidence, tables: &Arc<TermTables>) -> BTreeSet<String> {
    let features = model(tables, LEAVE, &[]).last_features_fitted_onto(item, DIGIT_KEYS_FEATURE_PREFIX).expect("features").expect("a question of the head");
    assert!(features.keys().all(|name| name.starts_with(DIGIT_KEYS_FEATURE_PREFIX)), "{features:?}");
    features.keys().filter_map(|name| name.strip_prefix(DIGIT_KEYS_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_letters_and_digits_in_both_readings() {
    let tables = tables();
    for (original, alternative, group) in [("А5", "F5", 1), ("м2", "v2", 1), ("л8ы", "k8s", 1), ("шзм6б", "ipv6,", 1), ("60cv", "60см", 0), ("2uj", "2го", 0)] {
        assert!(digit_keys_question(original, alternative, group, RUSSIAN), "{original}");
        assert_eq!(last_class(original, alternative, group, [RUSSIAN, ""], &tables), Some(DIGIT_KEYS_FEATURE_PREFIX), "{original}");
    }
    // The first token of a field, a longer one, one with a sign inside, letters alone, digits alone, and a third layout.
    for (original, alternative, group, before) in [
        ("А5", "F5", 1, ""), ("А5", "F5", 1, " \n"), ("цштвщцы10", "windows10", 1, RUSSIAN), ("5ю2", "5.2", 1, RUSSIAN), ("гзч", "upx", 1, RUSSIAN),
        ("52", "52", 1, RUSSIAN), ("А5", "F5", 2, RUSSIAN),
        // The rest of a decimal number.
        ("3в", "3d", 1, "между 3,"), ("3в", "3d", 1, "между 3."),
        // Typed with the English layout on, in a line of no Russian letter.
        ("60cv", "60см", 0, "the size is "), ("60cv", "60см", 0, "размер\nthe size is "),
    ] {
        assert!(!digit_keys_question(original, alternative, group, before), "{original} after {before:?}");
    }
    assert_eq!(last_class("гзч", "upx", 1, [RUSSIAN, ""], &tables), Some(LATIN_KEYS_FEATURE_PREFIX));
    assert_eq!(last_class("привет", "ghbdtn", 1, [RUSSIAN, ""], &tables), None);
}

#[test]
fn it_reads_the_letters_the_number_and_what_stands_around() {
    let tables = tables();
    let key = head(&asked("А5", "F5", 1, RUSSIAN), &tables);
    for name in ["bias:one:end", "letters:lead:f:one:end", "number:4-9:one:end", "family:0:0:one:end", "letters:lead:f:number:4-9:one:end", "previous:ru::one:end"] {
        assert!(key.contains(name), "{name}: {key:?}");
    }
    // A capital or none: `М4` is a road, `м4` the keys of `v4`.
    let small = head(&asked("м4", "v4", 1, RUSSIAN), &tables);
    assert!(key.contains("capital:1:one:end") && small.contains("capital:0:one:end") && small.contains("letters:lead:v:capital:0:one:end"), "{small:?}");
    // The words around, by themselves and beside its letters.
    let named = head(&asked("А5", "F5", 1, "попробуй нажать "), &tables);
    for name in ["word:нажать:one:end", "letters:lead:f:word:нажать:one:end", "stem:попро:one:end", "letters:lead:f:stem:нажат:one:end"] {
        assert!(named.contains(name), "{name}: {named:?}");
    }
    // A token of its family earlier in the line, in the layout it is meant in and in the other.
    assert!(head(&asked("А5", "F5", 1, "жму F2 или "), &tables).contains("family:1:0:one:end"));
    assert!(head(&asked("А5", "F5", 1, "лист А4 или "), &tables).contains("family:0:1:one:end"));
    // The other way round, letters after the number, more letters, several numbers; and where typing stopped.
    assert!(head(&asked("60cv", "60см", 0, "экран IPS "), &tables).is_empty() || head(&asked("60cv", "60см", 0, "размер экрана "), &tables).contains("letters:trail:cv:back-more:end"));
    assert!(head(&asked("2q", "2й", 0, RUSSIAN), &tables).contains("letters:trail:q:back:end"));
    assert!(head(&asked("шзм6", "ipv6", 1, RUSSIAN), &tables).contains("letters:lead:3:more:end"));
    assert!(head(&asked("8ь3", "8m3", 1, RUSSIAN), &tables).contains("number:many:one:end"));
    assert!(head(&asked("л8ы", "k8s", 1, RUSSIAN), &tables).contains("letters:both:ks:more:end"));
    let stopped = ContextEvidence { trigger: "pause".to_owned(), ..asked("А5", "F5", 1, RUSSIAN) };
    assert!(head(&stopped, &tables).contains("bias:one:stop"));
    for (token, reading, band) in [("А0", "F0", "0"), ("А1", "F1", "1"), ("А2", "F2", "2"), ("А3", "F3", "3"), ("А12", "F12", "10-12"), ("А20", "F20", "13-31"), ("А64", "F64", "32-99"), ("А100", "F100", "100-999"), ("А2000", "F2000", "more")] {
        assert!(head(&asked(token, reading, 1, RUSSIAN), &tables).contains(&format!("number:{band}:one:end")), "{token}");
    }
}

#[test]
fn it_speaks_last_and_only_converts() {
    let tables = tables();
    let answer = |item: &ContextEvidence, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        let said = model(&tables, rest, heads).predict(item);
        (said.action, said.latin_name)
    };
    let (key, unit) = (asked("А5", "F5", 1, RUSSIAN), asked("60cv", "60см", 0, "размер экрана "));
    let (own, kept) = ((ContextAction::Convert, true), (ContextAction::Suggest, false));
    assert_eq!((answer(&key, LEAVE, &TURNS), answer(&unit, LEAVE, &TURNS)), (own, own));
    assert_eq!((answer(&key, LEAVE, &KEEPS), answer(&key, LEAVE, &[])), (kept, kept));
    // A model with the other last head alone does not put the token to it.
    assert_eq!(answer(&key, LEAVE, &[("latinkeys|bias:one:end", CONVERT)]), kept);
    assert_eq!(answer(&ContextEvidence { inside: true, ..key.clone() }, LEAVE, &TURNS), kept);
    let lean = model(&tables, LEAVE, &[]).last_lean_fitted_onto(&key, DIGIT_KEYS_FEATURE_PREFIX).expect("a lean");
    assert!(lean.is_some_and(|lean| (lean + 3.0).abs() < 1e-9));
    assert_eq!(model(&tables, LEAVE, &[]).last_lean_fitted_onto(&key, LATIN_KEYS_FEATURE_PREFIX), Ok(None));
}

#[test]
fn the_rule_on_a_letter_alone_yields_to_it() {
    let (resources, tables) = (Resources::new(resources()), tables());
    let detector = resources.language_detector(&["en_US", "ru_RU"]).expect("the detector");
    let mut policy = ContextPolicy::new(&resources, None, None, None);
    let mut converts = |rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        policy.model = Some(model(&tables, rest, heads));
        let score = detector.model_for(1).expect("the second model").score("А5");
        let baseline = DetectionDecision::new(false, "А5", "F5", 1, 0, 0.9, "test", score.clone(), score);
        let options = DecideOptions { field_override: Some(field(RUSSIAN)), boundary_text: " ", ..DecideOptions::default() };
        policy.decide(&baseline, "F5", 0, &detector, "space", "assist", &options).expect("a decision").decision.should_convert
    };
    assert!(converts(LEAVE, &TURNS));
    assert!(!converts(CONVERT, &[]) && !converts(LEAVE, &KEEPS));
}
