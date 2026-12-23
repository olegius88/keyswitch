//! The head of the keys of a Russian word typed with the English layout on after Russian text that are Latin letters no text
//! writes (cycle v110): `gtc` for `пес`, which the rest of the model left or only suggested in the rehearsals. Its class, what
//! it reads, that it only converts and otherwise leaves the rest's answer, and that a model without its weights answers as
//! before. The keys with a sign among them are the sign-key head's (`sign_key_head.rs`).

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::KEYS_FEATURE_PREFIX;
use ks_context::context_action_features::{extract_action_features, keys_question, own_class, sign_key_question};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

fn tables() -> Arc<TermTables> {
    Arc::new(TermTables::load(&PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))).expect("the shipped tables"))
}

const RUSSIAN: &str = "я думаю, что это ";

/// A question about keys typed in the English layout after `before`, ended by a space.
fn asked(original: &str, alternative: &str, before: &str) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, 0, field);
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item
}

/// A model whose rest answers every question by `rest`, with the letters of `gtc` and `пес` known, and with the weights given.
fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let mut weights = vec![("bias", rest), ("serial|bias", [1.0, 0.0, 0.0, 0.0])];
    for letters in ["source:char:0:2:gt", "target:char:0:2:пе"] {
        weights.push((letters, [0.0; 4]));
    }
    weights.extend(heads.iter().copied());
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-keys", 0.99, tables.clone())
}

/// The features of the head of a question the rest of a model leaves, without its prefix.
fn head(item: &ContextEvidence, tables: &Arc<TermTables>) -> BTreeSet<String> {
    let features = model(tables, [0.0; 4], &[]).features_fitted_onto(item).expect("features");
    assert!(extract_action_features(item, tables).expect("features").keys().all(|name| !name.starts_with(KEYS_FEATURE_PREFIX)));
    assert!(features.keys().all(|name| name.starts_with(KEYS_FEATURE_PREFIX)), "{features:?}");
    features.keys().filter_map(|name| name.strip_prefix(KEYS_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_the_keys_of_a_russian_word_of_three_latin_letters_or_more_that_no_text_writes() {
    let tables = tables();
    for (original, alternative) in [("gtc", "пес"), ("rnj", "кто"), ("Gtc", "Пес")] {
        assert!(keys_question(original, alternative, RUSSIAN, &tables), "{original}");
        assert_eq!(own_class(&asked(original, alternative, RUSSIAN), &tables), Ok(Some(KEYS_FEATURE_PREFIX)), "{original}");
    }
    // After English text or none, two letters, keys that English text writes (`the` is `еру`), in capitals, a reading no text
    // writes (`Figma`), a sign among the keys, and a token of Russian letters are not.
    for (original, alternative, before) in [
        ("gtc", "пес", "this is "), ("gtc", "пес", ""), ("yf", "на", RUSSIAN), ("the", "еру", RUSSIAN), ("GTC", "ПЕС", RUSSIAN), ("Figma", "Аштьф", RUSSIAN), (",b", "би", RUSSIAN),
        ("im.", "шью", RUSSIAN), ("пес", "gtc", RUSSIAN),
    ] {
        assert!(!keys_question(original, alternative, before, &tables), "{original} {before:?}");
    }
    assert!(!sign_key_question("gtc", "пес", RUSSIAN, &tables));
}

#[test]
fn the_head_reads_the_counts_the_lexicons_and_what_stands_beside_the_keys() {
    let tables = tables();
    let keys = head(&asked("gtc", "пес", RUSSIAN), &tables);
    for told in ["bias", "prose:from:1", "known:00:prose:from:1", "known:00", "typo:00", "letters:3", "case:lower", "previous:ru:", "boundary:space:", "after:none:none", "among:0", "echo:0:0", "known:00:letters:3", "letters:3:case:lower", "case:lower:previous:ru:"] {
        assert!(keys.contains(told), "{told}: {keys:?}");
    }
    assert!(keys.iter().any(|name| name.starts_with("lean:")) && keys.contains("measure:prose") && keys.contains("measure:score") && keys.contains("measure:lean"), "{keys:?}");
    // No sign stands among its keys.
    assert!(!keys.iter().any(|name| name.starts_with("place:") || name.starts_with("sign:")), "{keys:?}");
    // A known reading after a number, the reading in the text already, Latin words before it, a next word and a sign.
    let mut item = asked("gtc", "пес", "пес и 5 ");
    item.target_known = true;
    item.target_typo = true;
    "бежит".clone_into(&mut item.field.after);
    item.after_origin = AfterOrigin::Field;
    let read = head(&item, &tables);
    assert!(["known:01", "typo:01", "previous:number:", "echo:1:0", "after:field:ru"].iter().all(|told| read.contains(*told)), "{read:?}");
    let mut item = asked("rnj", "кто", "привет, mail и ");
    "punctuation".clone_into(&mut item.trigger);
    "! ".clone_into(&mut item.boundary_text);
    let read = head(&item, &tables);
    assert!(read.contains("among:1") && read.contains("boundary:punctuation:!") && read.contains("previous:ru:"), "{read:?}");
}

#[test]
fn the_head_only_converts_and_otherwise_leaves_the_rest_of_the_model() {
    let tables = tables();
    let keys = asked("gtc", "пес", RUSSIAN);
    let answer = |rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| model(&tables, rest, heads).predict(&keys).action;
    let (leave, suggest, convert) = ([3.0, 0.0, 0.0, 0.0], [0.0, 2.0, 0.0, 3.0], [0.0, 9.0, 0.0, 0.0]);
    let (turns, keeps) = (("keys|bias", [0.0, 9.0, 0.0, 0.0]), ("keys|bias", [9.0, 0.0, 0.0, 0.0]));
    // Keys the rest leaves or suggests are converted where the head converts them, and stay so where it does not.
    assert_eq!((answer(leave, &[turns]), answer(suggest, &[turns])), (ContextAction::Convert, ContextAction::Convert));
    assert_eq!((answer(leave, &[keeps]), answer(suggest, &[keeps])), (ContextAction::Keep, ContextAction::Suggest));
    // Keys the rest converts are not put to the head, and a model without its weights answers as the rest does.
    assert_eq!(answer(convert, &[keeps]), ContextAction::Convert);
    assert_eq!(answer(leave, &[("signkey|bias", [0.0, 9.0, 0.0, 0.0])]), ContextAction::Keep);
    assert_eq!(model(&tables, convert, &[]).leaning_fitted_onto(&keys), Ok(None));
    assert_eq!(model(&tables, leave, &[]).leaning_fitted_onto(&keys), Ok(Some(-3.0)));
}
