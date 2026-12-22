//! The head of tokens of two or three Russian letters that are no common word (`5 шт`, `пгт`, `утв.`, `в Уфе`): the frozen
//! model turned them into `in`, `gun`, `end` and `Eat`.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::CLIPPED_FEATURE_PREFIX;
use ks_context::context_action_features::{clipped_question, clipped_shape, extract_action_features};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

fn models() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))
}

fn tables() -> Arc<TermTables> {
    Arc::new(TermTables::load(&models()).expect("the shipped tables"))
}

/// A question about a token typed in the Russian layout after `before`, ended by a space.
fn asked(original: &str, alternative: &str, before: &str) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, 1, field);
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item
}

/// The head's features of a question the rest of a model leans to convert, without their prefix.
fn head(item: &ContextEvidence, tables: &Arc<TermTables>) -> BTreeSet<String> {
    let leaning = ContextModel::new(WeightTable::from_entries([("bias", [0.0, 9.0, 0.0, 0.0])]), "context-v3-leaning", 0.99, tables.clone());
    let features = leaning.features_fitted_onto(item).expect("features");
    assert!(extract_action_features(item, tables).expect("features").keys().all(|name| !name.starts_with(CLIPPED_FEATURE_PREFIX)));
    features.keys().filter_map(|name| name.strip_prefix(CLIPPED_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_a_short_token_prose_seldom_uses_after_russian_text() {
    let tables = tables();
    let shape = |original: &str, alternative: &str| clipped_shape(original, alternative, &tables).expect("the short-token table");
    let question = |original: &str, alternative: &str, before: &str| clipped_question(original, alternative, before, &tables).expect("the short-token table");
    for (original, alternative) in [("шт", "in"), ("пгт", "gun"), ("Уфе", "Eat"), ("уфе", "eat"), ("свт", "cdn"), ("зк", "pr")] {
        assert!(shape(original, alternative) && question(original, alternative, "купил 5 "), "{original}");
        assert!(!question(original, alternative, "") && !question(original, alternative, "we bought "), "{original}");
    }
    // An English phrase that goes on in the Russian layout is no Russian text, though it has more letters of it; one Latin
    // word among Russian ones is.
    assert!(!question("шт", "in", "Sami was куздфнштп ше ") && question("шт", "in", "роутер tplink купил 5 "));
    // The text on the token's own line alone: a Russian line above says nothing of the one it opens.
    assert!(!question("шт", "in", "Привет всем\n") && !question("шт", "in", "Привет всем\nwe bought ") && question("шт", "in", "we bought\nкупил 5 "));
    // A common word, capitals, another length, a key that types a sign, a token of Latin letters, what no text writes and
    // what text writes in capitals alone are other heads'.
    for (original, alternative) in [("уже", "e;t"), ("не", "yt"), ("США", "CIF"), ("я", "z"), ("штук", "iner"), ("их", "b["), ("in", "шт"), ("с3", "c3"), ("зва", "pdf"), ("дшв", "lid"), ("гш", "ui"), ("ше", "it")] {
        assert!(!question(original, alternative, "купил 5 "), "{original}");
        assert!(head(&asked(original, alternative, "купил 5 "), &tables).is_empty(), "{original}");
    }
}

#[test]
fn the_head_reads_how_often_texts_write_each_reading_and_what_stands_beside_it() {
    let tables = tables();
    // General text writes `шт` 498 times in small letters and 502 in any, technical text 359 times in prose and `in` 9 027 times.
    let unit = head(&asked("шт", "in", "купил 5 "), &tables);
    for told in ["bias", "general:cyrillic:from:9", "small:cyrillic:from:9", "prose:cyrillic:from:9", "technical:latin:from:14", "typed:from:5", "ratio:from:5", "seen:1:1:1", "letters:2", "case:small", "vowels:1:0", "previous:number:", "among:0", "echo:0:0", "after:none:none"] {
        assert!(unit.contains(told), "{told}: {unit:?}");
    }
    for untold in ["general:cyrillic:from:10", "title:cyrillic:from:1", "typed:from:6"] {
        assert!(!unit.contains(untold), "{untold}: {unit:?}");
    }
    // `уфе` is a word of small letters 4 times, which the table cuts, and a name 1 664: the counts are of the spelling typed.
    let (name, small) = (head(&asked("Уфе", "Eat", "приехал в "), &tables), head(&asked("уфе", "eat", "приехал в "), &tables));
    assert!(name.contains("typed:from:-5") && !name.contains("typed:from:-4"), "{name:?}");
    assert!(small.contains("typed:from:6") && small.contains("title:cyrillic:from:11"), "{small:?}");
    // A name after a word, and an abbreviation before a full stop.
    let city = head(&asked("Уфе", "Eat", "приехал в "), &tables);
    assert!(city.contains("case:title") && city.contains("previous:ru:") && city.contains("vowels:1:1"), "{city:?}");
    let mut item = asked("утв", "end", "(");
    "план работ, ".clone_into(&mut item.field.before);
    "punctuation".clone_into(&mut item.trigger);
    ".".clone_into(&mut item.boundary_text);
    let approved = head(&item, &tables);
    assert!(approved.contains("boundary:punctuation:.") && approved.contains("previous:ru:,"), "{approved:?}");
    // Either reading in the text already, and Latin words before the token.
    assert!(head(&asked("зк", "pr", "открыл pr, потом второй "), &tables).is_superset(&BTreeSet::from(["echo:1:0".to_owned(), "among:1".to_owned()])));
    assert!(head(&asked("шт", "in", "было 5 шт, стало 6 "), &tables).contains("echo:0:1"));
}

#[test]
fn the_head_reads_what_the_word_before_the_token_tells_by_itself() {
    let tables = tables();
    let told = |token: (&str, &str), before: &str| head(&asked(token.0, token.1, before), &tables);
    let holds = |features: &BTreeSet<String>, names: &[&str]| names.iter().for_each(|name| assert!(features.contains(*name), "{name}: {features:?}"));
    // Of a thousand words after `запусти` 231 are Latin ones, of those after `пять` 16, of those after any word 65; an ordinary
    // word whose share is near that has none of its own.
    let run = told(("сс", "cc"), "запусти ");
    holds(&run, &["follows:8", "follows:from:8", "follows:8:after:none:none", "follows:8:known:0:0:0", "ordinary:from:8", "ordinary:2:case:small"]);
    assert!(!run.contains("follows:from:9") && !run.contains("ordinary:from:9"), "{run:?}");
    holds(&told(("ин", "by"), "проверь сортировку "), &["follows:none", "follows:none:after:none:none", "ordinary:2:previous:ru:"]);
    // A numeral is a number, in any case of letters and with a sign after it; what comes after it has a share all the same.
    for before in ["купил пять ", "Пять ", "купил 5 "] {
        holds(&told(("шт", "in"), before), &["previous:number:", "case:small:previous:number:"]);
    }
    holds(&told(("шт", "in"), "нас было пять, "), &["previous:number:,", "follows:5"]);
    // A piece of a name texts hardly write, a Latin word and a number in digits.
    let name = told(("Ин", "By"), "президент Мун Чжэ ");
    holds(&name, &["ordinary:0", "ordinary:0:case:title"]);
    assert!(!name.contains("ordinary:from:1"), "{name:?}");
    for before in ["роутер был tplink ", "купил ещё 5 "] {
        let other = told(("шт", "in"), before);
        holds(&other, &["ordinary:none", "follows:none", "ordinary:none:case:small"]);
        assert!(!other.contains("ordinary:from:1") && !other.contains("follows:from:1"), "{other:?}");
    }
}

#[test]
fn the_head_takes_a_leaning_to_the_other_layout_back_and_gives_none() {
    let tables = tables();
    // The rest of the model, which knows the letters of both readings, leans by `lean`, and the head answers `head`.
    let model = |lean: f64, head: f64| {
        let letters = [("source:char:1:2:зк", [0.0; 4]), ("target:char:1:2:pr", [0.0; 4])];
        let weights = [("bias", [0.0, lean, 0.0, 0.0]), ("serial|bias", [1.0, 0.0, 0.0, 0.0]), ("clipped|bias", [0.0, head, 0.0, 0.0])];
        ContextModel::new(WeightTable::from_entries(weights.into_iter().chain(letters)), "context-v3-clipped", 0.99, tables.clone())
    };
    let item = asked("зк", "pr", "открыл ");
    let answered = |lean: f64, head: f64| {
        let answer = model(lean, head).predict(&item);
        (answer.action, answer.doubted)
    };
    // What the head confirms stands as the rest of the model gave it, a conversion or a suggestion, and what it does not stays.
    assert_eq!(answered(9.0, 9.0), (ContextAction::Convert, false));
    assert_eq!(answered(2.0, 9.0), (ContextAction::Suggest, false));
    assert_eq!(answered(9.0, 2.0), (ContextAction::Suggest, true));
    assert_eq!(answered(9.0, -9.0), (ContextAction::Keep, true));
    // What the rest of the model keeps is not put to the head.
    assert_eq!(answered(-9.0, 9.0), (ContextAction::Keep, false));
    assert_eq!(model(-9.0, 9.0).leaning_fitted_onto(&item).expect("an answer"), None);
    let read = model(9.0, 0.0).features_fitted_onto(&item).expect("features");
    assert!(read.contains_key("clipped|lean:4:case:small") && read.keys().all(|name| name.starts_with(CLIPPED_FEATURE_PREFIX)), "{read:?}");
    assert!(model(-9.0, 0.0).features_fitted_onto(&item).expect("features").keys().all(|name| !name.starts_with(CLIPPED_FEATURE_PREFIX)));
    // Beside a next word kept as typed and one planned for conversion too.
    for (after, origin) in [("за", AfterOrigin::KeptNextWord), ("for", AfterOrigin::PlannedNextConversion)] {
        let mut beside = asked("зк", "pr", "открыл ");
        after.clone_into(&mut beside.field.after);
        beside.after_origin = origin;
        assert!(head(&beside, &tables).iter().any(|name| name.starts_with(&format!("after:{}:", origin.as_str()))), "{after}");
    }
}

#[test]
fn a_table_that_does_not_load_is_no_answer() {
    let folder = std::env::temp_dir().join(format!("ks-clipped-head-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::copy(models().join("context-term-frequency.json"), folder.join("context-term-frequency.json")).expect("the term table");
    let without = TermTables::load(&folder).expect("the term table loads");
    assert!(extract_action_features(&asked("шт", "in", "купил 5 "), &without).is_err() && clipped_shape("шт", "in", &without).is_err());
    std::fs::remove_dir_all(&folder).expect("cleaned");
}
