//! The head that knows slips (cycle v126): `ыто` for `это` the rest of the model made `snj` of, `кще` for `ещё` it made `rot`. Which words it is asked
//! about, what it reads, and that it only leaves a word as typed, where it is sure, and converts nothing.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::SLIP_BACK_FEATURE_PREFIX;
use ks_context::context_action_features::slip_back_question;
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::path::PathBuf;
use std::sync::Arc;

const CONVERT: [f64; 4] = [0.0, 9.0, 0.0, 0.0];
const SUGGEST: [f64; 4] = [0.0, 0.0, 0.0, 9.0];
const KEEP: [f64; 4] = [30.0, 0.0, 0.0, 0.0];
/// Letters of the tokens asked about, so that the rest of the model is sure of its answer.
const LETTERS: [&str; 10] = [
    "source:char:1:2:ыт", "target:char:1:2:sn", "source:char:1:2:кщ", "target:char:1:2:ro", "source:char:1:2:ещ", "target:char:1:2:to", "source:char:1:2:ыс", "target:char:1:2:sc",
    "source:char:0:2:sn", "target:char:0:2:ыт",
];

fn tables() -> Arc<TermTables> {
    let resources = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"));
    Arc::new(TermTables::load(&resources.join("models")).expect("the shipped tables"))
}

/// A word after `если `, which so many pages write as a slip, by the natural logarithm (`slip_weight`).
fn asked(original: &str, alternative: &str, group: i64, weight: Option<f64>) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    "если ".clone_into(&mut field.before);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, group, field);
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item.slip_weight = weight;
    item
}

fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let weights: Vec<(&str, [f64; 4])> = std::iter::once(("bias", rest)).chain(LETTERS.map(|name| (name, [0.0; 4]))).chain(heads.iter().copied()).collect();
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-slip-back", 0.99, tables.clone())
}

#[test]
fn it_is_asked_about_a_word_near_a_russian_one() {
    assert!(slip_back_question(&asked("ыто", "snj", 1, Some(4.8))));
    assert!(!slip_back_question(&asked("ыто", "snj", 1, None)));
    // It is none of the questions of the head that takes conversions back: one letter, and one asked about once more.
    assert!(!slip_back_question(&asked("ы", "s", 1, Some(4.8))));
    assert!(!slip_back_question(&ContextEvidence { revisit: true, ..asked("ыто", "snj", 1, Some(4.8)) }));
}

#[test]
fn it_leaves_a_word_as_typed_or_says_nothing() {
    let tables = tables();
    let slip = asked("ыто", "snj", 1, Some(4.8));
    let sure = [("slipback|bias:small", KEEP)];
    let said = |rest: [f64; 4], heads: &[(&'static str, [f64; 4])], item: &ContextEvidence| {
        let answer = model(&tables, rest, heads).predict(item);
        (answer.action, answer.doubted, answer.taken_back)
    };
    assert_eq!(said(CONVERT, &[], &slip), (ContextAction::Convert, false, false));
    // At its own space the word waits for the next one; beside it, or where another key ended it, it stays for good.
    assert_eq!(said(CONVERT, &sure, &slip), (ContextAction::Suggest, true, true));
    let beside = ContextEvidence { after_origin: AfterOrigin::Field, field: FieldContext { after: " уже".to_owned(), ..slip.field.clone() }, ..slip.clone() };
    let ended = ContextEvidence { trigger: "enter".to_owned(), ..slip.clone() };
    assert_eq!([&beside, &ended].map(|item| said(CONVERT, &sure, item)), [(ContextAction::Keep, false, true); 2]);
    // A suggestion comes to a conversion by the order of the letters, and it is asked about it too.
    assert_eq!((said(SUGGEST, &[], &slip).2, said(SUGGEST, &sure, &slip)), (false, (ContextAction::Suggest, true, true)));
    // In a doubt, and where it leans to the other reading, the answer of the rest stands; and it converts nothing the rest leaves.
    let leaning = [("slipback|bias:small", CONVERT)];
    assert_eq!(said(CONVERT, &leaning, &slip), (ContextAction::Convert, false, false));
    assert_ne!(said(KEEP, &leaning, &slip).0, ContextAction::Convert);
    // Not asked about a word near no Russian one, about one typed with the English layout on, or about capitals, which are names and abbreviations as often.
    for item in [asked("ыто", "snj", 1, None), asked("snj", "ыто", 0, Some(4.8)), asked("ЫТО", "SNJ", 1, Some(4.8))] {
        let heads = [("slipback|bias:small", KEEP), ("slipback|bias:capitals", KEEP), ("slipback|bias:latin", KEEP)];
        assert!(!said(CONVERT, &heads, &item).2, "{}", item.original);
    }
    // What another head took back is its answer, and what the head of short words of both languages converts stands: it learned both readings.
    assert_eq!(said(CONVERT, &[("takeback|bias:small", KEEP), ("slipback|bias:small", CONVERT)], &slip), (ContextAction::Suggest, true, true));
    let both = ContextEvidence { field: FieldContext { before: "открой проект в ".to_owned(), ..slip.field.clone() }, ..asked("мы", "vs", 1, Some(3.0)) };
    assert_eq!(said([3.0, 0.0, 0.0, 0.0], &[("fewkeys|bias", CONVERT), ("slipback|bias:small", KEEP)], &both).0, ContextAction::Convert);
}

/// It weighs how often pages write the word with that slip against how often texts write the other reading, by steps.
#[test]
fn it_reads_how_much_oftener_the_word_is_a_slip_than_the_other_reading_a_word() {
    let tables = tables();
    let step = |item: &ContextEvidence| {
        let features = model(&tables, CONVERT, &[]).last_features_fitted_onto(item, SLIP_BACK_FEATURE_PREFIX).expect("features").expect("asked about a conversion");
        assert!(features.keys().all(|name| name.starts_with(SLIP_BACK_FEATURE_PREFIX)), "of the head alone");
        let named = |step: usize| features.contains_key(&format!("slipback|slip:{step}:small"));
        let steps: Vec<usize> = (0..=20).filter(|&step| named(step)).collect();
        assert_eq!(steps.len(), 1, "{steps:?}");
        steps[0]
    };
    let weighed = |weight: f64| step(&asked("ыто", "snj", 1, Some(weight)));
    // `snj` is no word: the weight of the slip alone, from 1 up, within the bounds.
    assert_eq!([-20.0, -7.5, 0.0, 0.9, 4.8, 6.0, 40.0].map(weighed), [1, 1, 9, 9, 13, 15, 15]);
    // `top` texts write far oftener than anyone makes that slip of `ещё`.
    assert!(step(&asked("ещз", "top", 1, Some(1.8))) < 4);
    // The key of `ё` types a sign no Latin word ends with: `ещёё` is asked about as `ещ`, and `to` is no reading of it.
    let whole = ContextEvidence { literal_tail: "ёё".to_owned(), ..asked("ещ", "to", 1, Some(4.8)) };
    assert_eq!((step(&whole), whole.typed_letters().as_str()), (13, "ещёё"));
    assert!(step(&asked("ещ", "to", 1, Some(4.8))) < 6);
    // A word the rest leaves as typed is none of its questions.
    assert_eq!(model(&tables, KEEP, &[]).last_lean_fitted_onto(&asked("ыто", "snj", 1, Some(4.8)), SLIP_BACK_FEATURE_PREFIX), Ok(None));
}
