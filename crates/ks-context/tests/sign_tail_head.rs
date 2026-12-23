//! The head of the keys of a Russian word typed with the English layout on and the key of a Russian sentence sign typed right
//! after them in the same layout (cycle v112): `at./` for `фею.`, `FNA/` for `АТФ.`, `etlen?` for `уедут,` opening a field,
//! which the rest of the model left or only suggested in the open sets. Its class, what it reads, that it only converts and
//! otherwise leaves the rest's answer, and that a model without its weights answers as before.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::{KEYS_FEATURE_PREFIX, SIGN_KEY_FEATURE_PREFIX, SIGN_TAIL_FEATURE_PREFIX};
use ks_context::context_action_features::{extract_action_features, own_class, sign_tail_keys, sign_tail_question};
use ks_context::context_model::{ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

fn tables() -> Arc<TermTables> {
    Arc::new(TermTables::load(&PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))).expect("the shipped tables"))
}

const RUSSIAN: &str = "я думаю, что это ";

/// A question about keys typed in the English layout after `before` and asked with the signs `tail` typed after them.
fn asked(original: &str, alternative: &str, before: &str, tail: &str) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, 0, field);
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    tail.clone_into(&mut item.literal_tail);
    item
}

/// The same question asked as the key `key` ends the token.
fn ended(original: &str, alternative: &str, before: &str, key: &str) -> ContextEvidence {
    let mut item = asked(original, alternative, before, "");
    "punctuation".clone_into(&mut item.trigger);
    key.clone_into(&mut item.boundary_text);
    item
}

/// A model whose rest answers every question by `rest`, with the letters of `fzn` and `аят` known, and with the weights given.
fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let mut weights = vec![("bias", rest), ("serial|bias", [1.0, 0.0, 0.0, 0.0])];
    for letters in ["source:char:0:2:fz", "target:char:0:2:ая"] {
        weights.push((letters, [0.0; 4]));
    }
    weights.extend(heads.iter().copied());
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-sign-tail", 0.99, tables.clone())
}

/// The features of the head of a question the rest of a model leaves, without its prefix.
fn head(item: &ContextEvidence, tables: &Arc<TermTables>) -> BTreeSet<String> {
    let features = model(tables, [0.0; 4], &[]).features_fitted_onto(item).expect("features");
    assert!(extract_action_features(item, tables).expect("features").keys().all(|name| !name.starts_with(SIGN_TAIL_FEATURE_PREFIX)));
    assert!(features.keys().all(|name| name.starts_with(SIGN_TAIL_FEATURE_PREFIX)), "{features:?}");
    features.keys().filter_map(|name| name.strip_prefix(SIGN_TAIL_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_the_keys_of_a_russian_word_with_the_key_of_a_russian_sign_after_them() {
    let tables = tables();
    let question = |original: &str, alternative: &str, group: i64, before: &str, keys: &str| sign_tail_question(original, alternative, group, before, keys, &tables);
    for (original, alternative, before, tail) in [
        ("fzn", "аят", RUSSIAN, "&"), ("at.", "фею", RUSSIAN, "/"), (".y", "юн", RUSSIAN, "?"), ("FNA", "АТФ", RUSSIAN, "/"), ("R{K", "КХЛ", RUSSIAN, "/"), ("etlen", "уедут", "", "?"), ("Kinnear", "Лшттуфк", RUSSIAN, "?"),
        ("bcrfnm", "искать", RUSSIAN, "^/"), ("bcrfnm", "искать", RUSSIAN, "$"), ("bcrfnm", "искать", RUSSIAN, "@"),
    ] {
        assert!(question(original, alternative, 0, before, tail), "{original}{tail}");
        assert_eq!(own_class(&asked(original, alternative, before, tail), &tables), Ok(Some(SIGN_TAIL_FEATURE_PREFIX)), "{original}{tail}");
        assert_eq!(own_class(&ended(original, alternative, before, tail), &tables), Ok(Some(SIGN_TAIL_FEATURE_PREFIX)), "{original}{tail}");
    }
    // After English text; no key after it, one that types the same sign in both layouts, a letter, a hash or a bar; two letters;
    // what English or technical text writes (`next` is `туче`, `dto` is `вещ`); signs alone; a digit among the keys; a reading
    // with a sign in it; keys of the Russian layout.
    for (original, alternative, group, before, tail) in [
        ("fzn", "аят", 0, "this is ", "&"), ("fzn", "аят", 0, RUSSIAN, ""), ("fzn", "аят", 0, RUSSIAN, "!"), ("fzn", "аят", 0, RUSSIAN, "."), ("fzn", "аят", 0, RUSSIAN, "#"),
        ("fzn", "аят", 0, RUSSIAN, "|"), ("yf", "на", 0, RUSSIAN, "/"), ("Next", "Туче", 0, "", "?"), ("DTO", "ВЕЩ", 0, RUSSIAN, "?"), ("wotz", "цоt'z", 0, RUSSIAN, "?"),
        (",.", "бю", 0, RUSSIAN, "/"), ("a1b", "ф1и", 0, RUSSIAN, "/"), ("аят", "fzn", 1, RUSSIAN, "?"),
    ] {
        assert!(!question(original, alternative, group, before, tail), "{original}{tail} after {before:?}");
    }
}

#[test]
fn the_keys_after_a_token_are_the_signs_it_is_asked_with_or_the_one_that_ended_it() {
    assert_eq!(sign_tail_keys("/", " "), "/");
    assert_eq!(sign_tail_keys("/", "?"), "/");
    assert_eq!(sign_tail_keys("", "? "), "?");
    assert_eq!(sign_tail_keys("", " "), "");
    // Without such a key the classes of the keys take the question.
    let tables = tables();
    assert_eq!(own_class(&asked("gtc", "пес", RUSSIAN, ""), &tables), Ok(Some(KEYS_FEATURE_PREFIX)));
    assert_eq!(own_class(&asked("at.", "фею", RUSSIAN, "!"), &tables), Ok(Some(SIGN_KEY_FEATURE_PREFIX)));
}

#[test]
fn the_head_reads_what_the_heads_of_keys_read_but_neither_the_key_after_the_token_nor_what_ended_it() {
    let tables = tables();
    let keys = head(&asked("fzn", "аят", RUSSIAN, "&"), &tables);
    for told in ["bias", "known:00", "letters:3", "case:lower", "previous:ru:", "before:ru", "place:000", "sign:", "before:ru:letters:3", "before:ru:known:00"] {
        assert!(keys.contains(told), "{told}: {keys:?}");
    }
    assert!(keys.iter().any(|name| name.starts_with("lean:")), "{keys:?}");
    // Whatever the key and however the engine asked it, the head is told the same.
    let mut paused = asked("fzn", "аят", RUSSIAN, "/");
    "pause".clone_into(&mut paused.trigger);
    for other in [asked("fzn", "аят", RUSSIAN, "?"), ended("fzn", "аят", RUSSIAN, "?"), ended("fzn", "аят", RUSSIAN, "@"), paused] {
        assert_eq!(head(&other, &tables), keys, "{} {:?} {:?}", other.trigger, other.literal_tail, other.boundary_text);
    }
    // The first word of a field, with a sign among its keys.
    let keys = head(&ended("at.", "фею", "", "/"), &tables);
    assert!(["before:none", "place:001", "sign:."].iter().all(|told| keys.contains(*told)), "{keys:?}");
}

#[test]
fn the_head_only_converts_and_otherwise_leaves_the_rest_of_the_model() {
    let tables = tables();
    let keys = asked("fzn", "аят", RUSSIAN, "&");
    let answer = |rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| model(&tables, rest, heads).predict(&keys).action;
    let (leave, suggest, convert) = ([3.0, 0.0, 0.0, 0.0], [0.0, 2.0, 0.0, 3.0], [0.0, 9.0, 0.0, 0.0]);
    let (turns, keeps) = (("signtail|bias", [0.0, 9.0, 0.0, 0.0]), ("signtail|bias", [9.0, 0.0, 0.0, 0.0]));
    assert_eq!((answer(leave, &[turns]), answer(suggest, &[turns])), (ContextAction::Convert, ContextAction::Convert));
    assert_eq!((answer(leave, &[keeps]), answer(suggest, &[keeps])), (ContextAction::Keep, ContextAction::Suggest));
    // Keys the rest converts are not put to the head, and a model without its weights answers as the rest does, whatever the
    // heads of the other keys say.
    assert_eq!(answer(convert, &[keeps]), ContextAction::Convert);
    assert_eq!(answer(leave, &[("signkey|bias", [0.0, 9.0, 0.0, 0.0]), ("keys|bias", [0.0, 9.0, 0.0, 0.0])]), ContextAction::Keep);
    // A question it does not convert is asked of the head that answered it before, and so is every one where it has no weights.
    let soul = asked("leif", "душа", RUSSIAN, "&");
    assert_eq!(own_class(&soul, &tables), Ok(Some(SIGN_TAIL_FEATURE_PREFIX)));
    let converts = |heads: &[(&'static str, [f64; 4])]| model(&tables, leave, heads).predict(&soul).action == ContextAction::Convert;
    let (keys_turn, keys_keep) = (("keys|bias", [0.0, 9.0, 0.0, 0.0]), ("keys|bias", [9.0, 0.0, 0.0, 0.0]));
    assert!(converts(&[keeps, keys_turn]) && converts(&[keys_turn]) && converts(&[turns, keys_keep]) && !converts(&[keeps, keys_keep]));
    assert_eq!(model(&tables, convert, &[]).leaning_fitted_onto(&keys), Ok(None));
    assert_eq!(model(&tables, leave, &[]).leaning_fitted_onto(&keys), Ok(Some(-3.0)));
}
