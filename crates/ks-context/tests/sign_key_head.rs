//! The head of the keys of a Russian word typed with the English layout on after Russian text with a sign among them whose
//! Russian key is a letter (cycle v108): `,b` for `би`, `.y` for `юн`, `im.` for `шью`, which the rest of the model left or only
//! suggested in the rehearsals. Its class, what it reads, that it only converts and otherwise leaves the rest's answer, the
//! second look's included, and that a model without its weights answers as before.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::SIGN_KEY_FEATURE_PREFIX;
use ks_context::context_action_features::{extract_action_features, own_class, sign_key_question};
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

/// A model whose rest answers every question by `rest`, with the letters of `im.` and `шью` known, and with the weights given.
fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let mut weights = vec![("bias", rest), ("serial|bias", [1.0, 0.0, 0.0, 0.0])];
    for letters in ["source:char:0:2:im", "target:char:0:2:шь"] {
        weights.push((letters, [0.0; 4]));
    }
    weights.extend(heads.iter().copied());
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-keys", 0.99, tables.clone())
}

/// The features of the head of a question the rest of a model leaves, without its prefix.
fn head(item: &ContextEvidence, tables: &Arc<TermTables>) -> BTreeSet<String> {
    let features = model(tables, [0.0; 4], &[]).features_fitted_onto(item).expect("features");
    assert!(extract_action_features(item, tables).expect("features").keys().all(|name| !name.starts_with(SIGN_KEY_FEATURE_PREFIX)));
    assert!(features.keys().all(|name| name.starts_with(SIGN_KEY_FEATURE_PREFIX)), "{features:?}");
    features.keys().filter_map(|name| name.strip_prefix(SIGN_KEY_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_the_keys_of_a_russian_word_with_a_sign_that_russian_text_writes() {
    let tables = tables();
    let class = |original: &str, alternative: &str, before: &str| own_class(&asked(original, alternative, before), &tables).expect("a class");
    for (original, alternative) in [(",b", "би"), (".y", "юн"), ("im.", "шью"), ("at.", "фею"), ("k.,k.", "люблю"), ("fubnbhe.", "агитирую"), ("`krf", "ёлка")] {
        assert!(sign_key_question(original, alternative, RUSSIAN, &tables), "{original}");
        assert_eq!(class(original, alternative, RUSSIAN), Some(SIGN_KEY_FEATURE_PREFIX), "{original}");
    }
    // After English text or none, keys of Latin letters alone, of one key, a reading no text writes (`e.g`), a sign whose key
    // is no letter, a reading that is no letters, and a token of Russian letters are not.
    for (original, alternative, before) in [
        (",b", "би", "this is "), (",b", "би", ""), ("gtc", "пес", RUSSIAN), (",", "б", RUSSIAN), ("e.g", "уюп", RUSSIAN), ("im/", "шь.", RUSSIAN), (",b1", "би1", RUSSIAN),
        ("пес", "gtc", RUSSIAN),
    ] {
        assert!(!sign_key_question(original, alternative, before, &tables), "{original} {before:?}");
    }
}

#[test]
fn the_head_reads_the_counts_the_lexicons_the_signs_and_what_stands_beside_the_keys() {
    let tables = tables();
    let read = head(&asked(",b", "би", RUSSIAN), &tables);
    for told in ["bias", "prose:from:1", "known:00:prose:from:1", "known:00", "typo:00", "letters:2", "previous:ru:", "boundary:space:", "after:none:none", "among:0", "echo:0:0", "known:00:letters:2"] {
        assert!(read.contains(told), "{told}: {read:?}");
    }
    assert!(read.iter().any(|name| name.starts_with("lean:")) && read.contains("measure:prose") && read.contains("measure:score") && read.contains("measure:lean"), "{read:?}");
    // Where the signs stand, and which comes first.
    for (original, alternative, place, sign) in [(",b", "би", "place:100", "sign:,"), ("im.", "шью", "place:001", "sign:."), ("k.,k.", "люблю", "place:011", "sign:."), ("fubnbhe.", "агитирую", "place:001", "sign:.")] {
        let read = head(&asked(original, alternative, RUSSIAN), &tables);
        assert!(read.contains(place) && read.contains(sign) && read.contains(&format!("{place}:known:00")) && read.contains(&format!("{sign}:letters:{}", alternative.chars().count().min(7))), "{original}: {read:?}");
    }
    // A known reading after a number, the reading in the text already, a next word.
    let mut item = asked(",b", "би", "би и 5 ");
    item.target_known = true;
    item.target_typo = true;
    "бежит".clone_into(&mut item.field.after);
    item.after_origin = AfterOrigin::Field;
    let read = head(&item, &tables);
    assert!(["known:01", "typo:01", "previous:number:", "echo:1:0", "after:field:ru"].iter().all(|told| read.contains(*told)), "{read:?}");
    // Latin words before it and a sign after it.
    let mut item = asked(".y", "юн", "привет, mail и ");
    "punctuation".clone_into(&mut item.trigger);
    "? ".clone_into(&mut item.boundary_text);
    let read = head(&item, &tables);
    assert!(read.contains("among:1") && read.contains("boundary:punctuation:?") && read.contains("previous:ru:"), "{read:?}");
    // Signs alone before it are no number and no word.
    let read = head(&asked(".y", "юн", "я думаю, что это ... "), &tables);
    assert!(read.contains("previous:none:."), "{read:?}");
}

#[test]
fn the_head_only_converts_and_otherwise_leaves_the_rest_of_the_model_and_its_second_look() {
    let tables = tables();
    let answer = |rest: [f64; 4], heads: &[(&'static str, [f64; 4])], item: &ContextEvidence| model(&tables, rest, heads).predict(item).action;
    let keys = asked("im.", "шью", RUSSIAN);
    let (leave, suggest, convert) = ([3.0, 0.0, 0.0, 0.0], [0.0, 2.0, 0.0, 3.0], [0.0, 9.0, 0.0, 0.0]);
    // Keys the rest leaves or suggests are converted where the head converts them, and stay so where it does not.
    assert_eq!(answer(leave, &[("signkey|bias", [0.0, 9.0, 0.0, 0.0])], &keys), ContextAction::Convert);
    assert_eq!(answer(suggest, &[("signkey|bias", [0.0, 9.0, 0.0, 0.0])], &keys), ContextAction::Convert);
    assert_eq!(answer(leave, &[("signkey|bias", [9.0, 0.0, 0.0, 0.0])], &keys), ContextAction::Keep);
    assert_eq!(answer(suggest, &[("signkey|bias", [9.0, 0.0, 0.0, 0.0])], &keys), ContextAction::Suggest);
    // Keys the rest converts are not put to the head, and a model without its weights answers as the rest does.
    assert_eq!(answer(convert, &[("signkey|bias", [9.0, 0.0, 0.0, 0.0])], &keys), ContextAction::Convert);
    assert_eq!(answer(leave, &[], &keys), ContextAction::Keep);
    assert_eq!(model(&tables, convert, &[]).leaning_fitted_onto(&keys).expect("an answer"), None);
    assert_eq!(model(&tables, leave, &[]).leaning_fitted_onto(&keys).expect("an answer"), Some(-3.0));
    // `im.` ends with a sign of a sentence: where the head does not convert it, the second look does or does not.
    let signed = asked("im.", "шью", RUSSIAN);
    let look = ("second|~bias:direction:0", [0.0, 9.0, 0.0, 0.0]);
    assert_eq!(answer(leave, &[("signkey|bias", [0.0, 9.0, 0.0, 0.0])], &signed), ContextAction::Convert);
    assert_eq!(answer(leave, &[("signkey|bias", [9.0, 0.0, 0.0, 0.0]), look], &signed), ContextAction::Convert);
    assert_eq!(answer(leave, &[("signkey|bias", [9.0, 0.0, 0.0, 0.0])], &signed), ContextAction::Keep);
    // Keys whose letters the model does not know are no answer of the second look either: it suggests, with no doubt.
    let unknown = model(&tables, leave, &[("signkey|bias", [9.0, 0.0, 0.0, 0.0]), look]).predict(&asked("k.,k.", "люблю", RUSSIAN));
    assert_eq!((unknown.action, unknown.supported, unknown.doubted), (ContextAction::Suggest, false, false));
}
