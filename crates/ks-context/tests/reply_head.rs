//! The head of short replies typed in the English layout and ended by a space or by Enter (cycle v105): `jr ` for `ок `,
//! which the rest of the model left waiting for a next word at p 1.00. Its class, what it reads, that it answers alone in a
//! model that has its weights and only hastens a conversion, and that a model fitted before answers as it did.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::REPLY_FEATURE_PREFIX;
use ks_context::context_action_features::{extract_action_features, known_reply_question, reply_question};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

fn tables() -> TermTables {
    TermTables::load(&PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))).expect("the shipped tables")
}

/// A token typed in the English layout alone in a field, ended by `trigger`, which types `boundary`.
fn asked(original: &str, alternative: &str, trigger: &str, boundary: &str) -> ContextEvidence {
    let mut field = FieldContext::new("telegram", "1");
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, 0, field);
    trigger.clone_into(&mut item.trigger);
    boundary.clone_into(&mut item.boundary_text);
    item
}

/// The head's features of a question, without their prefix.
fn head(item: &ContextEvidence, tables: &TermTables) -> BTreeSet<String> {
    let features = extract_action_features(item, tables).expect("features");
    features.keys().filter_map(|name| name.strip_prefix(REPLY_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_a_known_reply_alone_in_the_field_ended_by_a_space() {
    let tables = tables();
    for (original, alternative) in [("jr", "ок"), ("tot", "еще"), ("Jr", "Ок"), ("xtv", "чем"), ("yt", "не")] {
        assert_eq!(reply_question(original, alternative, "", "", "space", "", &tables), Ok(true), "{original}");
    }
    // Enter sends the message: `tot` sent so was suggested at p 0.989 and stayed Latin.
    assert_eq!(reply_question("tot", "еще", "", "", "enter", "", &tables), Ok(true));
    // At a pause and at a sign the rest of the model answers: a pause in the middle of an English word is no reply.
    for trigger in ["pause", "punctuation", "tab"] {
        assert_eq!(known_reply_question("jr", "ок", "", "", &tables), Ok(true));
        assert_eq!(reply_question("jr", "ок", "", "", trigger, "", &tables), Ok(false), "{trigger}");
    }
    // And at the space or Enter after a sign typed right after it: `Jr.` of a signature in English is no reply.
    for (tail, trigger) in [(".", "space"), (".", "enter"), ("/", "space"), ("!", "enter")] {
        assert_eq!(reply_question("Jr", "Ок", "", "", trigger, tail, &tables), Ok(false), "{tail} {trigger}");
        let mut item = asked("Jr", "Ок", trigger, " ");
        tail.clone_into(&mut item.literal_tail);
        assert!(head(&item, &tables).is_empty(), "{tail} {trigger}");
    }
    // After a word, before one, typed as meant, in capitals, and a token technical text writes (`lf`, 132 times) are none.
    for (original, alternative, before, after) in [("jr", "ок", "ну ", ""), ("jr", "ок", "", "ltkfq"), ("ок", "jr", "", ""), ("JR", "ОК", "", ""), ("lf", "да", "", "")] {
        assert_eq!(reply_question(original, alternative, before, after, "space", "", &tables), Ok(false), "{original} {before:?} {after:?}");
        let mut item = asked(original, alternative, "space", " ");
        item.field.before = before.to_owned();
        item.field.after = after.to_owned();
        assert!(head(&item, &tables).is_empty(), "{original} {before:?} {after:?}");
    }
}

#[test]
fn the_head_reads_the_lexicon_the_boundary_the_case_the_application_and_the_counts() {
    let tables = tables();
    let mut item = asked("jr", "ок", "space", " ");
    item.source_known = true;
    let read = head(&item, &tables);
    for told in ["bias", "known:1", "trigger:space", "case:lower", "app:telegram", "known:1:trigger:space", "known:1:case:lower", "known:1:app:telegram", "measure:ratio", "measure:score"] {
        assert!(read.contains(told), "{told}: {read:?}");
    }
    // `ок` is counted in Russian text far more often than `jr` anywhere: by eight binary orders at least.
    assert!(read.contains("ratio:8") && read.contains("known:1:ratio:8") && read.contains("ratio:8:trigger:space"), "{read:?}");
    // With no model under it, the head reads no lean, and nothing but its own features.
    assert!(read.iter().all(|name| !name.contains("lean")), "{read:?}");
    let features = extract_action_features(&item, &tables).expect("features");
    assert!(features.keys().all(|name| name.starts_with(REPLY_FEATURE_PREFIX)), "{features:?}");
    let mut title = asked("Tot", "Еще", "space", " ");
    title.field.application = String::new();
    let read = head(&title, &tables);
    assert!(read.contains("known:0") && read.contains("case:title") && read.contains("app:none"), "{read:?}");
}

#[test]
fn a_model_fitted_before_answers_the_class_as_it_did_and_todays_by_its_head_alone() {
    let tables = Arc::new(tables());
    // The shared features wait, as they did for `jr ` in 0.82.1; the head converts.
    let (shared, kept_shared, serial, reply) = (("bias", [0.0, 0.0, 9.0, 0.0]), ("kept|bias", [0.0, 0.0, 9.0, 0.0]), ("serial|bias", [4.0, 0.0, 0.0, 0.0]), ("reply|bias", [0.0, 12.0, 0.0, 0.0]));
    let model = |entries: Vec<(&'static str, [f64; 4])>| ContextModel::new(WeightTable::from_entries(entries), "context-v3-replies", 0.99, tables.clone());
    let (plain, v104, today) = (model(vec![shared, kept_shared]), model(vec![shared, kept_shared, serial]), model(vec![shared, kept_shared, serial, reply]));
    assert!(!v104.answers_replies && today.answers_replies && v104.own_classes);
    let item = asked("jr", "ок", "space", " ");
    assert_eq!(plain.predict(&item).action, ContextAction::Wait);
    assert_eq!(v104.predict(&item).action, ContextAction::Wait);
    let answer = today.predict(&item);
    assert!(answer.action == ContextAction::Convert && answer.supported, "{answer:?}");
    // The head answers at Enter too; at a pause and beside the next word the rest of the model answers.
    assert_eq!(today.predict(&asked("jr", "ок", "enter", "")).action, ContextAction::Convert);
    assert_eq!(today.predict(&asked("jr", "ок", "pause", "")).action, ContextAction::Wait);
    let mut beside = asked("jr", "ок", "space", " ");
    "ltkfq".clone_into(&mut beside.field.after);
    beside.after_origin = AfterOrigin::KeptNextWord;
    assert_eq!(today.predict(&beside).action, ContextAction::Wait);
    // And after a sign typed right after the token: `Jr.` of a signature in English.
    let mut signed = asked("Jr", "Ок", "space", " ");
    ".".clone_into(&mut signed.literal_tail);
    assert_eq!(today.predict(&signed).action, ContextAction::Wait);
    // A head short of the threshold leaves the rest's answer: the wait a pause converts, not a suggestion that stays.
    let unsure = model(vec![shared, kept_shared, serial, ("reply|bias", [0.0, 4.0, 0.0, 0.0])]);
    let answer = unsure.predict(&item);
    assert!(unsure.answers_replies && answer.action == ContextAction::Wait, "{answer:?}");
}

#[test]
fn the_head_reads_how_far_the_rest_of_the_model_leans() {
    let tables = Arc::new(tables());
    let model = |convert: f64| ContextModel::new(WeightTable::from_entries(vec![("bias", [0.0, convert, 0.0, 0.0]), ("serial|bias", [4.0, 0.0, 0.0, 0.0])]), "context-v3-lean", 0.99, tables.clone());
    let item = asked("jr", "ок", "space", " ");
    let read = model(3.0).features_fitted_onto(&item).expect("features");
    assert_eq!(read.get("reply|measure:lean"), Some(&0.5));
    assert!(read.contains_key("reply|lean:1:trigger:space") && read.contains_key("reply|lean:1"), "{read:?}");
    assert!(read.keys().all(|name| name.starts_with(REPLY_FEATURE_PREFIX)));
}
