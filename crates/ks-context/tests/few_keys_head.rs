//! The head of a word of two or three letters that both languages write (cycle v116): `МЫ` for `VS`, `учу` for `exe`. Its class, what it
//! reads, that it speaks last and only converts; and that the heads of a letter alone and of letters and digits are asked whatever the rest says.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::{DIGIT_KEYS_FEATURE_PREFIX, FEW_KEYS_FEATURE_PREFIX, LATIN_KEYS_FEATURE_PREFIX, LONE_KEYS_FEATURE_PREFIX};
use ks_context::context_action_features::{few_keys_question, last_class};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

const RUSSIAN: &str = "открой проект в ";
const LEAVE: [f64; 4] = [3.0, 0.0, 0.0, 0.0];
const CONVERT: [f64; 4] = [0.0, 9.0, 0.0, 0.0];
const KEEP: [f64; 4] = [30.0, 0.0, 0.0, 0.0];
/// Leaning to the other reading, and short of the threshold.
const LEAN: [f64; 4] = [0.0, 3.0, 0.0, 0.0];
/// Letters of the tokens asked about, so that the rest of the model is sure of its answer.
const LETTERS: [&str; 10] = [
    "source:char:1:2:мы", "target:char:1:2:vs", "source:char:1:2:^е", "target:char:1:2:^t", "source:char:1:2:0г", "target:char:1:2:0u", "source:char:0:2:0u", "target:char:0:2:0г",
    "source:char:1:2:ш2", "target:char:1:2:i2",
];

fn tables() -> Arc<TermTables> {
    let resources = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"));
    Arc::new(TermTables::load(&resources.join("models")).expect("the shipped tables"))
}

fn asked(original: &str, alternative: &str, before: &str, after: &str) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    after.clone_into(&mut field.after);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, 1, field);
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item
}

fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let weights: Vec<(&str, [f64; 4])> = std::iter::once(("bias", rest)).chain(LETTERS.map(|name| (name, [0.0; 4]))).chain(heads.iter().copied()).collect();
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-few-keys", 0.99, tables.clone())
}

#[test]
fn the_class_is_a_short_word_both_languages_write() {
    let tables = tables();
    let class = |original: &str, alternative: &str, group: i64, before: &str, after: &str| few_keys_question(original, alternative, group, [before, after], &tables).expect("the tables");
    for (original, alternative) in [("МЫ", "VS"), ("мы", "vs"), ("учу", "exe"), ("мгу", "vue"), ("ЗЫ", "PS"), ("(зы", "(ps"), ("кпи", "rgb")] {
        assert!(class(original, alternative, 1, RUSSIAN, ""), "{original}");
        assert_eq!(last_class(original, alternative, 1, [RUSSIAN, ""], &tables), Some(FEW_KEYS_FEATURE_PREFIX), "{original}");
    }
    // The first word of a field, beside the next one alone.
    assert!(class("ЗЫ", "PS", 1, "", "Как") && !class("ЗЫ", "PS", 1, "", "") && !class("ЗЫ", "PS", 1, " \n", " "));
    for (original, alternative, group, before) in [
        // Far commoner in Russian text; a Latin word no text writes; one letter, four letters, a digit, a sign inside, a mixed token.
        ("вы", "ds", 1, RUSSIAN), ("йц", "qw", 1, RUSSIAN), ("т", "n", 1, RUSSIAN), ("мыло", "vskj", 1, RUSSIAN), ("м2", "v2", 1, RUSSIAN), ("об", "j,", 1, RUSSIAN), ("мs", "vs", 1, RUSSIAN),
        // Typed with the English layout on; right after a letter, a digit or a closing bracket.
        ("vs", "мы", 0, RUSSIAN), ("мы", "vs", 1, "фор"), ("мы", "vs", 1, "2"), ("мы", "vs", 1, "main()"),
        // Of the class of the head of the keys of a Latin name.
        ("ша", "if", 1, RUSSIAN),
    ] {
        assert!(!class(original, alternative, group, before, ""), "{original} after {before:?}");
    }
    assert_eq!(last_class("ша", "if", 1, [RUSSIAN, ""], &tables), Some(LATIN_KEYS_FEATURE_PREFIX));
}

#[test]
fn it_reads_the_word_and_what_stands_around() {
    let tables = tables();
    let head = |item: &ContextEvidence| -> BTreeSet<String> {
        let features = model(&tables, LEAVE, &[]).last_features_fitted_onto(item, FEW_KEYS_FEATURE_PREFIX).expect("features").expect("a question of the head");
        features.keys().map(|name| name.strip_prefix(FEW_KEYS_FEATURE_PREFIX).expect("of the head alone").to_owned()).collect()
    };
    let key = head(&asked("МЫ", "VS", RUSSIAN, ""));
    for name in ["bias", "name:vs", "spelled:8:-1", "word:в", "name:vs:word:в", "stem:откро", "stem:проек", "signs::"] {
        assert!(key.contains(name), "{name}: {key:?}");
    }
    // Beside a Russian word in capitals; one letter and a Latin word say nothing.
    for (before, after, loud) in [("НО ", "", "1"), ("", "ПРАВДА", "1"), ("я ", "", "0"), ("В ", "", "0"), ("SQL ", "", "0"), ("Но, ", "", "0")] {
        assert!(head(&asked("МЫ", "VS", before, after)).contains(&format!("loud:{loud}")), "{before}|{after}");
    }
    // The end of a word torn by a space.
    assert!(head(&asked("ка", "rf", "в творчестве художни ", "")).contains("ends:1") && head(&asked("ка", "rf", "в творчестве ", "")).contains("ends:0"));
    let followed = ContextEvidence { after_origin: AfterOrigin::KeptNextWord, ..asked("ЗЫ", "PS", "", "Как") };
    let read = head(&followed);
    assert!(read.contains("next:как") && read.contains("name:ps:next:как"), "{read:?}");
}

#[test]
fn it_speaks_last_and_only_converts() {
    let tables = tables();
    let answer = |item: &ContextEvidence, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        let said = model(&tables, rest, heads).predict(item);
        (said.action, said.latin_name)
    };
    let word = asked("мы", "vs", RUSSIAN, "");
    assert_eq!(answer(&word, LEAVE, &[("fewkeys|bias", CONVERT)]), (ContextAction::Convert, true));
    assert!(!answer(&word, LEAVE, &[("fewkeys|bias", KEEP)]).1);
    assert_eq!(answer(&word, CONVERT, &[("fewkeys|bias", KEEP)]), (ContextAction::Convert, false));
    // At a pause a word begins with these letters as often.
    assert!(!answer(&ContextEvidence { trigger: "pause".to_owned(), ..word.clone() }, LEAVE, &[("fewkeys|bias", CONVERT)]).1);
}

/// The head of a letter alone confirms a conversion of the rest or leaves it to the policy; that of letters and digits refuses one too, of a
/// token of one letter typed in the Russian layout, wherever it falls short of its threshold.
#[test]
fn a_letter_the_rest_converts_is_asked_of_its_head_too() {
    let tables = tables();
    let (letter, number) = (asked("е", "t", "и т ", ""), asked("2020г", "2020u", RUSSIAN, ""));
    let unit = ContextEvidence::new("2020u", "2020г", 0, number.field.clone());
    let unit = ContextEvidence { trigger: "space".to_owned(), boundary_text: " ".to_owned(), ..unit };
    let several = asked("ш2с", "i2c", RUSSIAN, "");
    for (item, bias, class, left) in [
        (&letter, "lonekeys|bias:one", LONE_KEYS_FEATURE_PREFIX, ContextAction::Convert),
        (&number, "digitkeys|bias:one:end", DIGIT_KEYS_FEATURE_PREFIX, ContextAction::Keep),
        (&several, "digitkeys|bias:more:end", DIGIT_KEYS_FEATURE_PREFIX, ContextAction::Convert),
        (&unit, "digitkeys|bias:back:end", DIGIT_KEYS_FEATURE_PREFIX, ContextAction::Convert),
    ] {
        let latin = |heads: &[(&'static str, [f64; 4])]| model(&tables, CONVERT, heads).predict(item);
        // Weights of the head of short words mark a model whose heads are asked so.
        let (confirmed, doubted) = (latin(&[(bias, CONVERT), ("fewkeys|bias", KEEP)]), latin(&[(bias, KEEP), ("fewkeys|bias", KEEP)]));
        assert_eq!((confirmed.action, confirmed.latin_name, doubted.action, doubted.latin_name), (ContextAction::Convert, true, left, false), "{bias}");
        let leaned = latin(&[(bias, LEAN), ("fewkeys|bias", KEEP)]);
        assert_eq!((leaned.action, leaned.latin_name), (left, false), "{bias}");
        assert!(!latin(&[(bias, CONVERT)]).latin_name, "{bias}");
        assert!(model(&tables, CONVERT, &[]).last_lean_fitted_onto(item, class).expect("a lean").is_some_and(|lean| lean > 8.0), "{bias}");
    }
}
