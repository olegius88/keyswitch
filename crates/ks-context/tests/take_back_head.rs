//! The head that takes a conversion back (cycle v121): `НГЧ-3` the rest of the model made `YUX-3` of, `чеез` it made `xttp`. Which words it is
//! asked about, what it reads, and that a word goes back only where it is sure of that.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::TAKE_BACK_FEATURE_PREFIX;
use ks_context::context_action_features::{learned_both_ways, take_back_question};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

const CONVERT: [f64; 4] = [0.0, 9.0, 0.0, 0.0];
const KEEP: [f64; 4] = [30.0, 0.0, 0.0, 0.0];
/// Leaning to the word as typed, and no surer of it than two to one.
const DOUBT: [f64; 4] = [0.7, 0.0, -9.0, -9.0];
/// Letters of the tokens asked about, so that the rest of the model is sure of its answer.
const LETTERS: [&str; 12] = [
    "source:char:1:2:рв", "target:char:1:2:hd", "source:char:1:2:нг", "target:char:1:2:yu", "source:char:1:2:мы", "target:char:1:2:vs",
    "source:char:1:2:цы", "target:char:1:2:ws", "source:char:1:2:че", "target:char:1:2:xt", "source:char:1:2:ка", "target:char:1:2:rf",
];

fn tables() -> Arc<TermTables> {
    let resources = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"));
    Arc::new(TermTables::load(&resources.join("models")).expect("the shipped tables"))
}

fn asked(original: &str, alternative: &str, group: i64, before: &str) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, group, field);
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item
}

fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let weights: Vec<(&str, [f64; 4])> = std::iter::once(("bias", rest)).chain(LETTERS.map(|name| (name, [0.0; 4]))).chain(heads.iter().copied()).collect();
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-take-back", 0.99, tables.clone())
}

#[test]
fn it_is_asked_about_a_word_of_two_letters_or_more() {
    for (original, wanted) in [("РВК", true), ("Шу", true), ("НГЧ-3", true), ("300-кг", true), ("к", false), ("5к", false), ("и и", false), ("12", false), ("ц4и", false), ("ЕТ25", false)] {
        assert_eq!(take_back_question(&asked(original, "", 1, "")), wanted, "{original}");
    }
    // Typed with the English layout on, a word is hardly ever converted wrongly.
    assert!(!take_back_question(&asked("Ibn", "Шит", 0, "")));
    // Nor is a word the program itself had put into the Russian layout, which the conversion gives back as typed.
    assert!(!take_back_question(&ContextEvidence { returns: true, ..asked("Шит", "Ibn", 1, "") }));
    // Nor is a conversion that was made, asked about again beside the next word.
    assert!(!take_back_question(&ContextEvidence { revisit: true, ..asked("ТИС", "NBC", 1, "") }));
    // Letters typed inside a word that stood there say nothing of the word.
    assert!(!take_back_question(&ContextEvidence { inside: true, ..asked("РВК", "HDR", 1, "") }));
}

#[test]
fn a_conversion_of_a_token_whose_own_head_learned_both_readings_stands() {
    let tables = tables();
    let learned = |original: &str, alternative: &str| learned_both_ways(&asked(original, alternative, 1, ""), &tables).expect("whole tables");
    // A short word both languages write, and words joined by a hyphen.
    for (original, alternative) in [("ин", "by"), ("Фе", "At"), ("сс", "cc"), ("пше-ВО", "git-DJ")] {
        assert!(learned(original, alternative), "{original}");
    }
    // In capitals it is an abbreviation, no Russian prose holds `шу`, and one whose Latin reading is rare may be a slip.
    for (original, alternative) in [("СС", "CC"), ("Шу", "Ie"), ("чем", "xtv"), ("НГЧ-3", "YUX-3"), ("чеез", "xttp")] {
        assert!(!learned(original, alternative), "{original}");
    }
    let keep = model(&tables, CONVERT, &[("takeback|bias:small", KEEP)]);
    for (original, alternative, action) in [("Цыб", "Ws,", ContextAction::Suggest), ("мы", "vs", ContextAction::Convert)] {
        assert_eq!(keep.predict(&asked(original, alternative, 1, "")).action, action, "{original}");
    }
}

#[test]
fn a_word_goes_back_only_where_the_head_is_sure() {
    let tables = tables();
    let (abbreviation, name) = (asked("РВК", "HDR", 1, "служит в "), asked("Цыб", "Ws,", 1, ""));
    for (item, bias) in [(&abbreviation, "takeback|bias:capitals"), (&name, "takeback|bias:small")] {
        let action = |heads: &[(&'static str, [f64; 4])]| model(&tables, CONVERT, heads).predict(item).action;
        assert_eq!(action(&[]), ContextAction::Convert, "{bias}");
        // At its own space it waits for the next word; beside that word, or where another key ended it, it stays for good.
        let sure = |item: &ContextEvidence| model(&tables, CONVERT, &[(bias, KEEP)]).predict(item);
        assert!((sure(item).action, sure(item).doubted) == (ContextAction::Suggest, true), "{bias}");
        let field = FieldContext { after: " уже".to_owned(), ..item.field.clone() };
        let beside = ContextEvidence { after_origin: AfterOrigin::Field, field, ..item.clone() };
        let ended = ContextEvidence { trigger: "enter".to_owned(), ..item.clone() };
        assert_eq!([sure(&beside).action, sure(&ended).action], [ContextAction::Keep; 2], "{bias}");
        assert_eq!((action(&[(bias, DOUBT)]), action(&[(bias, CONVERT)])), (ContextAction::Convert, ContextAction::Convert), "{bias}");
        // A word the rest leaves is none of its questions.
        assert_ne!(model(&tables, KEEP, &[(bias, CONVERT)]).predict(item).action, ContextAction::Convert, "{bias}");
        let lean = |rest: [f64; 4]| model(&tables, rest, &[]).last_lean_fitted_onto(item, TAKE_BACK_FEATURE_PREFIX).expect("a lean");
        assert!(lean(CONVERT).is_some_and(|lean| lean > 8.0) && lean(KEEP).is_none(), "{bias}");
    }
    // What the head of short words of both languages converts itself stands: it learned both readings.
    let short = asked("мы", "vs", 1, "открой проект в ");
    let short = |heads: &[(&'static str, [f64; 4])]| model(&tables, [3.0, 0.0, 0.0, 0.0], heads).predict(&short).action;
    assert_eq!(short(&[("fewkeys|bias", CONVERT), ("takeback|bias:small", KEEP)]), ContextAction::Convert);
}

/// What is read of the capitals inside a word.
fn capitals_of(read: &BTreeSet<String>) -> String {
    let named = read.iter().find(|name| name.starts_with("capitals:") && name.matches(':').count() == 2).expect("read of every word");
    named.split(':').nth(1).expect("a fact").to_owned()
}

#[test]
fn it_reads_the_word_its_letters_and_how_often_texts_write_either_reading() {
    let tables = tables();
    let head = |item: &ContextEvidence| -> BTreeSet<String> {
        let features = model(&tables, CONVERT, &[]).last_features_fitted_onto(item, TAKE_BACK_FEATURE_PREFIX).expect("features").unwrap_or_else(|| panic!("no question of the head: {}", item.original));
        features.keys().map(|name| name.strip_prefix(TAKE_BACK_FEATURE_PREFIX).expect("of the head alone").to_owned()).collect()
    };
    let read = head(&asked("РВК,", "HDR,", 1, "служит в "));
    for name in ["bias", "word:рвк:upper", "spelling:р", "spelling:^р", "spelling:вк", "case:upper:0", "letters:3", "opens:0", "ended:space:0", "signs:0"] {
        assert!(read.contains(&format!("{name}:capitals")), "{name}: {read:?}");
    }
    let number = head(&asked("НГЧ-3", "YUX-3", 1, ""));
    for name in ["case:upper:1", "opens:1", "typed:0:0", "read:0:0"] {
        assert!(number.contains(&format!("{name}:capitals")), "{name}: {number:?}");
    }
    // One letter away from a common word.
    let slip = head(&asked("чеез", "xttp", 1, ""));
    assert!(slip.contains("spelling:ее:small") && slip.contains("spelled:small:small") && slip.contains("word:чеез:lower:small") && slip.contains("near:5:0:small"), "{slip:?}");
    assert!(head(&asked("КазГМУ", "RfpUVE", 1, "")).contains("capitals:end:small"));
    let inside = |typed: &str| capitals_of(&head(&asked(typed, "RfP.S", 1, "")));
    assert_eq!([inside("КаЗюЫ"), inside("Казань"), inside("КаЗ")], ["inside", "none", "inside"].map(str::to_owned));
    // The comma of the Latin reading is a letter of the Russian one.
    assert!(head(&asked("Цыб", "Ws,", 1, "")).contains("signs:1:small"));
}
