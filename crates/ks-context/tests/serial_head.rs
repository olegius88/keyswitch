//! The head of names and units joined to a number by a hyphen (`С-300`, `47-й`) and of words with a slash between them
//! (`км/ч`), typed in Russian letters: the frozen model turned them into `C-300`, `47-q` and `rv|x`.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::SERIAL_FEATURE_PREFIX;
use ks_context::context_action_features::{extract_action_features, serial_question};
use ks_context::context_model::{AfterOrigin, ContextEvidence, TermTables};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn models() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))
}

fn tables() -> TermTables {
    TermTables::load(&models()).expect("the shipped tables")
}

/// A question about a token typed in the Russian layout after `before`.
fn asked(original: &str, alternative: &str, before: &str) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, 1, field);
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item
}

/// The head's features of a question, without their prefix.
fn head(item: &ContextEvidence, tables: &TermTables) -> BTreeSet<String> {
    let features = extract_action_features(item, tables).expect("features");
    features.keys().filter_map(|name| name.strip_prefix(SERIAL_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_head_reads_how_often_texts_write_the_token_with_any_number() {
    let tables = tables();
    // `с-#` stands in Russian text far more often than `c-#` in any, `км/ч` has no Latin reading at all.
    let name = head(&asked("С-300", "C-300", "поставки систем "), &tables);
    for told in ["bias", "seen:1:1", "shape:L1-D3", "case:upper", "ratio:letter", "sign:0", "before:ru", "after:none:none", "echo:0:0"] {
        assert!(name.contains(told), "{told}: {name:?}");
    }
    let unit = head(&asked("км/ч", "rv|x", "со скоростью 90 "), &tables);
    assert!(unit.contains("seen:1:0") && unit.contains("shape:L2/L1") && unit.contains("case:lower"), "{unit:?}");
    // `utf-8` typed in the Russian layout: no Russian text writes `геа-8`.
    let latin = head(&asked("геа-8", "utf-8", "кодировка "), &tables);
    assert!(latin.contains("seen:0:1"), "{latin:?}");
    // In quotation marks and before a comma, all typed in the Russian layout: the name is read without them.
    let quoted = head(&asked("ЭГЕА-8Эб", "\"UTF-8\",", "кодировка "), &tables);
    assert!(quoted.contains("seen:0:1") && quoted.contains("edges:1:1") && latin.contains("edges:0:0"), "{quoted:?}");
    // The last letter of `47-х` is a sign on the English layout, which no Latin name holds.
    let ordinal = head(&asked("47-х", "47-[", "в "), &tables);
    assert!(ordinal.contains("sign:1"), "{ordinal:?}");
}

#[test]
fn a_reading_that_stands_earlier_in_the_text_is_told() {
    let tables = tables();
    assert!(head(&asked("геа-8", "utf-8", "сохрани в utf-8, а не в "), &tables).contains("echo:1:0"));
    assert!(head(&asked("С-300", "C-300", "сначала С-300, потом "), &tables).contains("echo:0:1"));
}

#[test]
fn the_class_is_a_token_in_russian_letters_not_after_english_text() {
    for (original, before) in [("С-300", ""), ("геа-8", "кодировка "), ("сщмшв-19ю", "болел ")] {
        assert!(serial_question(original, before), "{original}");
    }
    for (original, alternative, before) in [("C-300", "С-300", "систем "), ("геа-8", "utf-8", "save the file as "), ("кто-то", "rnj-nj", ""), ("м67", "v67", "")] {
        assert!(!serial_question(original, before), "{original}");
        assert!(head(&asked(original, alternative, before), &tables()).is_empty(), "{original}");
    }
}

#[test]
fn the_head_answers_beside_a_next_word_kept_as_typed() {
    let tables = tables();
    let mut item = asked("4-й", "4-q", "занял ");
    "класс".clone_into(&mut item.field.after);
    item.after_origin = AfterOrigin::KeptNextWord;
    assert!(head(&item, &tables).contains("after:next:ru"));
}

#[test]
fn a_table_that_does_not_load_is_no_answer() {
    let folder = std::env::temp_dir().join(format!("ks-serial-head-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::copy(models().join("context-term-frequency.json"), folder.join("context-term-frequency.json")).expect("the term table");
    let item = asked("С-300", "C-300", "систем ");
    let without = TermTables::load(&folder).expect("the term table loads");
    assert!(extract_action_features(&item, &without).is_err());
    std::fs::copy(models().join("context-alnum-frequency.json"), folder.join("context-alnum-frequency.json")).expect("the table of letters and digits");
    let without = TermTables::load(&folder).expect("the term table loads");
    assert!(extract_action_features(&item, &without).is_err());
    let mut kept = asked("4-й", "4-q", "занял ");
    "класс".clone_into(&mut kept.field.after);
    kept.after_origin = AfterOrigin::KeptNextWord;
    assert!(extract_action_features(&kept, &without).is_err());
    std::fs::remove_dir_all(&folder).expect("cleaned");
}
