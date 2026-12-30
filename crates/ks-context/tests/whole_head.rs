//! The head of a word that is a whole message, or stands before its first sign (cycle v123): `ну` typed `ye`, `Эй!` typed `"q!`, `OK` typed `ЩЛ`. Its class,
//! what it reads, and that it speaks after all the rest of the model and answers for it.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::WHOLE_FEATURE_PREFIX;
use ks_context::context_action_features::whole_question;
use ks_context::context_model::{ContextAction, ContextEvidence, ContextModel, TermTables, ALONE_CYRILLIC, ALONE_LATIN};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

const KEEP: [f64; 4] = [30.0, 0.0, 0.0, 0.0];
const CONVERT: [f64; 4] = [0.0, 30.0, 0.0, 0.0];
const SUGGEST: [f64; 4] = [0.0, 0.0, 0.0, 30.0];
/// Letters of the word asked about, so that the rest of the model is sure of its answer.
const LETTERS: [&str; 2] = ["source:char:0:2:ye", "target:char:0:2:ну"];

fn tables() -> Arc<TermTables> {
    let resources = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"));
    Arc::new(TermTables::load(&resources.join("models")).expect("the shipped tables"))
}

/// A word sent with Enter from an empty field.
fn sent(original: &str, alternative: &str, group: i64) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, group, field);
    "enter".clone_into(&mut item.trigger);
    item
}

fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let weights: Vec<(&str, [f64; 4])> = std::iter::once(("bias", rest)).chain(LETTERS.map(|name| (name, [0.0; 4]))).chain(heads.iter().copied()).collect();
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-whole", 0.99, tables.clone())
}

#[test]
fn the_class_is_a_short_word_sent_alone_or_before_its_first_sign() {
    for (original, alternative, group) in [("ye", "ну", 0), ("\"q", "эй", 0), ("[p", "хз", 0), ("Z///", "Я...", 0), ("щл", "ok", 1), ("F-f", "А-а", 0), ("нуфр", "yeah", 1)] {
        let item = sent(original, alternative, group);
        assert!(whole_question(&item) && whole_question(&ContextEvidence { trigger: "punctuation".to_owned(), ..item.clone() }), "{original}");
        // At a space the next word tells the two readings apart, and at a pause the word may go on.
        for trigger in ["space", "pause", "tab"] {
            assert!(!whole_question(&ContextEvidence { trigger: trigger.to_owned(), ..item.clone() }), "{original} at {trigger}");
        }
        assert!(!whole_question(&ContextEvidence { inside: true, ..item.clone() }) && !whole_question(&ContextEvidence { revisit: true, ..item }), "{original}");
    }
    // Five letters, a digit, two words, no letter at all.
    for (original, alternative) in [("ghbdt", "приве"), ("v2", "м2"), ("ye lf", "ну да"), ("///", "...")] {
        assert!(!whole_question(&sent(original, alternative, 0)), "{original}");
    }
    let beside = |before: &str, after: &str| {
        let mut item = sent("ye", "ну", 0);
        before.clone_into(&mut item.field.before);
        after.clone_into(&mut item.field.after);
        whole_question(&item)
    };
    assert!(beside(" ", "\n") && !beside("да ", "") && !beside("", " да"));
}

#[test]
fn it_reads_how_often_either_reading_is_said_alone() {
    let tables = tables();
    let short = tables.short().expect("the table of short words");
    assert!(short.alphabet(ALONE_CYRILLIC).count("ну") > 100 * short.alphabet(ALONE_LATIN).count("ye"));
    let head = |item: &ContextEvidence| -> BTreeSet<String> {
        let features = model(&tables, KEEP, &[]).last_features_fitted_onto(item, WHOLE_FEATURE_PREFIX).expect("features").expect("a question of the head");
        features.keys().map(|name| name.strip_prefix(WHOLE_FEATURE_PREFIX).expect("of the head alone").to_owned()).collect()
    };
    let order = |item: &ContextEvidence, fact: &str| head(item).iter().find_map(|name| name.strip_prefix(fact)?.parse::<i64>().ok()).expect("the fact by itself");
    assert!(order(&sent("ye", "ну", 0), "over:") > 6 && order(&sent("ну", "ye", 1), "over:") < -6);
    // A reading that opens with a sign is no word, whatever the letter after it; a sign after one is no part of it.
    assert_eq!([order(&sent("\"q", "эй", 0), "typed:"), order(&sent("ok.", "щлю", 0), "read:")], [0, 0]);
    assert_eq!(order(&sent("ok.", "щлю", 0), "typed:"), order(&sent("ok", "щл", 0), "typed:"));
    let ended = |item: &ContextEvidence, name: &str| assert!(head(item).contains(name), "{name}: {:?}", head(item));
    ended(&sent("Z///", "Я...", 0), "ended:enter:/");
    ended(&sent("ye", "ну", 0), "ended:enter:none");
    ended(&ContextEvidence { trigger: "punctuation".to_owned(), boundary_text: "&".to_owned(), ..sent("ye", "ну", 0) }, "ended:punctuation:&");
    ended(&sent("\"q", "эй", 0), "signs:1:0");
    ended(&sent("\"Q", "ЭЙ", 0), "case:upper");
    // A word it is not asked about has no features of its own.
    let mut second = sent("ye", "ну", 0);
    "да ".clone_into(&mut second.field.before);
    assert_eq!(model(&tables, KEEP, &[]).last_features_fitted_onto(&second, WHOLE_FEATURE_PREFIX), Ok(None));
}

#[test]
fn it_answers_for_the_rest_of_the_model_unless_it_doubts() {
    let tables = tables();
    let item = sent("ye", "ну", 0);
    let answer = |rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        let said = model(&tables, rest, heads).predict(&item);
        (said.action, said.latin_name, said.taken_back)
    };
    assert_eq!(answer(SUGGEST, &[("whole|bias", CONVERT)]), (ContextAction::Convert, true, false));
    assert_eq!(answer(CONVERT, &[("whole|bias", KEEP)]), (ContextAction::Keep, false, true));
    // In doubt, and in a model of before the head, the rest answers.
    assert_eq!(answer(KEEP, &[("whole|bias", SUGGEST)]), (ContextAction::Keep, false, false));
    assert_eq!(answer(SUGGEST, &[]).0, ContextAction::Suggest);
}
