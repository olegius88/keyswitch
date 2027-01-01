//! Questions captured from a typing run as a curriculum: the manifest and its pins, each column, each kind of row a file holds.
#![expect(clippy::disallowed_types, clippy::disallowed_macros, clippy::disallowed_methods, reason = "temporary: these tests still build and read their JSON as untyped trees; step 7 of the strict-json plan types them and removes this")]
mod support;

use ks_context::context_model::{AfterOrigin, BeforeOrigin, ContextAction, ContextEvidence, ContextModel};
use ks_context::flat_table::WeightTable;
use ks_lang::Resources;
use ks_train::captured::{SecondOptions, second_curriculum, after_origin_of, captured_head_curriculum, captured_head_curriculum_with_wait, captured_rows, captured_source_curriculum, captured_sources, group_of_word, role_of};
use ks_train::heads::own_curriculum;
use ks_train::tools::{Tools, reference_models};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use support::{digest, recipe, scratch, tree};

static TOOLS: LazyLock<Tools> = LazyLock::new(|| {
    let root = tree();
    let resources: Arc<Resources> = Resources::new(root.join("resources"));
    let portable = reference_models(&root, &resources, false).expect("the lexicons");
    Tools::new(&root, resources, portable, BTreeSet::new()).expect("the tools")
});

const COLUMNS: [&str; 21] = ["count", "original", "alternative", "source_group", "trigger", "baseline_convert", "source_known", "target_known", "score_delta", "literal_tail", "boundary_text", "after_origin", "source_typo", "target_typo", "source_opening", "target_opening", "inside", "before", "after", "role", "label"];

/// Where schema 2 puts the left context's origin (right after `after_origin`) and schema 3 the revisit mark (right after
/// `inside`), counted in the columns of schema 2.
const BEFORE_ORIGIN_AT: usize = 12;
const REVISIT_AT: usize = 18;

fn columns(schema: i64) -> Vec<&'static str> {
    let mut names = COLUMNS.to_vec();
    if schema >= 2 {
        names.insert(BEFORE_ORIGIN_AT, "before_origin");
    }
    if schema == 3 {
        names.insert(REVISIT_AT, "revisit");
    }
    names
}

/// A question with these values, the rest of it plain, as a captured row of a schema.
fn question(schema: i64, original: &str, alternative: &str, group: i64, changes: &[(&str, Value)]) -> Value {
    let mut values: Map<String, Value> = Map::new();
    for (name, value) in [("count", json!(1)), ("original", json!(original)), ("alternative", json!(alternative)), ("source_group", json!(group)), ("trigger", json!("space")), ("baseline_convert", false.into()), ("source_known", false.into()), ("target_known", false.into()), ("score_delta", json!(0.5)), ("literal_tail", json!("")), ("boundary_text", json!(" ")), ("after_origin", json!("none")), ("before_origin", json!("field")), ("source_typo", false.into()), ("target_typo", false.into()), ("source_opening", false.into()), ("target_opening", false.into()), ("inside", false.into()), ("revisit", false.into()), ("before", json!("это дом ")), ("after", json!("")), ("role", json!("text")), ("label", json!("keep"))] {
        values.insert(name.to_owned(), value);
    }
    for (name, value) in changes {
        values.insert((*name).to_owned(), value.clone());
    }
    Value::Array(columns(schema).iter().map(|name| values[*name].clone()).collect())
}

fn packed(rows: &[Value]) -> Vec<u8> {
    let mut encoder = xz2::write::XzEncoder::new(Vec::new(), 1);
    for row in rows {
        encoder.write_all(row.to_string().as_bytes()).expect("in memory");
        encoder.write_all(b"\n").expect("in memory");
    }
    encoder.finish().expect("in memory")
}

/// The weight the manifests of these tests give their file: every frame of it weighs as many times more.
const SOURCE_WEIGHT: f64 = 2.0;

/// A folder with a manifest of one question file, `name`.
fn manifest_of(name: &str, schema: i64, rows: &[Value]) -> PathBuf {
    let folder = scratch("captured");
    let file = packed(rows);
    std::fs::write(folder.join(name), &file).expect("a file");
    let manifest = folder.join("manifest.json");
    std::fs::write(&manifest, json!({"schema_version": schema, "columns": columns(schema), "sources": [{"file": name, "sha256": digest(&file), "weight": SOURCE_WEIGHT}]}).to_string()).expect("a manifest");
    manifest
}

/// A part of the recipe: a curriculum that names its captured questions, or anything else.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Part {
    Captured { captured: BTreeMap<String, Vec<(String, String)>> },
    Other(serde::de::IgnoredAny),
}

#[test]
fn every_manifest_the_recipe_names_is_a_file_of_the_tree() {
    let root = tree();
    let parts: BTreeMap<String, Part> = ks_text::json::loads(std::fs::read_to_string(root.join("model/context_v3/recipe.json")).expect("the recipe")).expect("json");
    let mut count = 0;
    for (manifest, file) in parts.values().filter_map(|part| if let Part::Captured { captured } = part { Some(captured) } else { None }).flat_map(BTreeMap::values).flatten() {
        // One named by the folder of the machine that fitted the pair is read from the tree, never from that folder.
        let path = ks_train::captured::manifest_of(&root, manifest);
        let inside = path.strip_prefix(&root).expect("in the tree");
        assert!(inside.starts_with("model") && path.is_file() && path.with_file_name(file).is_file(), "{}: {file}", path.display());
        count += 1;
    }
    assert!(count > 100, "{count}");
}

fn edited(manifest: &Path, change: &dyn Fn(&mut Value)) -> Result<(), String> {
    let good = std::fs::read(manifest).expect("a manifest");
    let mut value: Value = serde_json::from_slice(&good).expect("json");
    change(&mut value);
    std::fs::write(manifest, value.to_string()).expect("a manifest");
    let answer = captured_sources(manifest).map(|_| ());
    std::fs::write(manifest, good).expect("a manifest");
    answer
}

#[test]
fn a_manifest_names_its_columns_and_pins_its_files() {
    let manifest = manifest_of("one.jsonl.xz", 1, &[question(1, "дом", "ljv", 1, &[])]);
    assert!(edited(&manifest, &|_| ()).is_ok());
    let refused: [(&dyn Fn(&mut Value), &str); 5] = [
        (&|value: &mut Value| value["schema_version"] = json!(4), "invalid captured question manifest"),
        (&|value: &mut Value| value["columns"] = json!(["count"]), "invalid captured question manifest"),
        (&|value: &mut Value| value["sources"][0]["sha256"] = json!("0"), "captured questions changed"),
        (&|value: &mut Value| value["sources"][0]["weight"] = json!(0.0), "invalid weight or balance"),
        (&|value: &mut Value| value["sources"][0]["weight"] = json!(-1.0), "invalid weight or balance"),
    ];
    for (change, words) in refused {
        let error = edited(&manifest, change).expect_err(words);
        assert!(error.contains(words), "{error}");
    }
    let sources = captured_sources(&manifest).expect("the sources");
    assert!(sources[0].balanced);
    let wrong = manifest_of("wrong.jsonl.xz", 1, &[json!([1, "дом"])]);
    let error = captured_rows(&captured_sources(&wrong).expect("the sources")[0]).expect_err("other columns");
    assert!(error.contains("other columns"), "{error}");
}

#[test]
fn each_value_a_column_can_hold_is_read() {
    let mut rows = Vec::new();
    for role in ["text", "code", "search", "terminal", "password", "unknown"] {
        rows.push(question(2, "дом", "ljv", 1, &[("role", json!(role))]));
    }
    for (after, before) in [("none", "field"), ("field", "planned_previous_reading"), ("planned_next_conversion", "field"), ("kept_next_word", "field")] {
        rows.push(question(2, "дом", "ljv", 1, &[("after_origin", json!(after)), ("before_origin", json!(before))]));
    }
    let manifest = manifest_of("all.jsonl.xz", 2, &rows);
    let read = captured_rows(&captured_sources(&manifest).expect("the sources")[0]).expect("the rows");
    assert_eq!(read.len(), rows.len());
    assert!(read.iter().any(|(item, _)| item.before_origin == BeforeOrigin::PlannedPreviousReading));
    assert!(read.iter().any(|(item, _)| item.after_origin == AfterOrigin::KeptNextWord));
    assert_eq!(group_of_word("дом"), 1);
    assert_eq!(group_of_word("word"), 0);
}

#[test]
#[should_panic(expected = "no field role")]
fn a_role_no_field_has_stops_the_fit() {
    let _ = role_of("nothing");
}

#[test]
#[should_panic(expected = "no origin")]
fn an_origin_no_word_has_stops_the_fit() {
    let _ = after_origin_of("nothing");
}

#[test]
#[should_panic(expected = "no origin")]
fn an_origin_no_left_text_has_stops_the_fit() {
    let manifest = manifest_of("bad.jsonl.xz", 2, &[question(2, "дом", "ljv", 1, &[("before_origin", json!("nothing"))])]);
    let _ = captured_rows(&captured_sources(&manifest).expect("the sources")[0]);
}

fn options() -> Value {
    json!({"maximum_rows_per_source": 100, "convert_share": null, "keep_unknown_share": 0.5, "unknown_keep_groups": [1], "weight_scale": 1.0, "minimum_word_characters": 2, "excluded_file_markers": ["left-out"]})
}

#[test]
fn a_question_file_gives_a_frame_of_each_kind() {
    let plain = |original: &str, alternative: &str, group: i64, label: &str, changes: &[(&str, Value)]| {
        let mut all = vec![("label", json!(label))];
        all.extend(changes.iter().cloned());
        question(1, original, alternative, group, &all)
    };
    let rows = vec![
        plain("дом", "ljv", 1, "keep", &[]),
        plain("ljv", "дом", 0, "convert", &[]),
        plain("дом", "ljv", 1, "wait", &[("before", json!("ещё "))]),
        plain("я", "z", 1, "keep", &[]),
        plain("ñn", "ñn", 0, "keep", &[]),
        plain("цуиоы", "webjs", 1, "keep", &[("before", json!("там "))]),
        plain("word", "цщкв", 0, "keep", &[("before", json!("там "))]),
        plain("щт", "on", 1, "convert", &[("after_origin", json!("planned_next_conversion")), ("after", json!(" дом"))]),
        plain("ghbdtn", "привет", 0, "convert", &[("after_origin", json!("planned_next_conversion")), ("after", json!(" дом"))]),
        plain("ещё", "tot", 1, "convert", &[("after_origin", json!("planned_next_conversion")), ("after", json!(" "))]),
        plain("on", "щт", 0, "keep", &[("before", json!("")), ("after", json!(""))]),
        plain("щт", "on", 1, "convert", &[("before", json!("")), ("after", json!("")), ("trigger", json!("enter")), ("boundary_text", json!("\n"))]),
        plain("щт", "on", 1, "convert", &[("before", json!("дом ")), ("after", json!(""))]),
        plain("щт", "on", 1, "convert", &[("before", json!("")), ("after", json!("дом"))]),
        plain("ф", "a", 1, "convert", &[("before", json!("")), ("after", json!(""))]),
        plain("window", "цштвщц", 0, "keep", &[("before", json!("")), ("after", json!(""))]),
    ];
    let manifest = manifest_of("every-kind.jsonl.xz", 1, &rows);
    let source = &captured_sources(&manifest).expect("the sources")[0];
    let (frames, report) = captured_source_curriculum(&TOOLS, source, &options()).expect("the frames");
    assert!(!frames.is_empty(), "{report}");
    assert!(report["skipped_short"].as_i64() == Some(2), "{report}");
    assert!(frames.iter().any(|frame| frame.action == ContextAction::Wait), "{report}");
    assert!(frames.iter().any(|frame| frame.action == ContextAction::Suggest), "{report}");
    assert!(report["chosen"]["skipped_planned_without_word"].as_i64() == Some(1), "{report}");
    let mut shared = options();
    shared["convert_share"] = json!(0.25);
    shared["maximum_rows_per_source"] = json!(8);
    assert!(captured_source_curriculum(&TOOLS, source, &shared).expect("the frames").0.len() <= 8);
    let left_out = manifest_of("a-left-out-file.jsonl.xz", 1, &rows);
    let (none, said) = captured_source_curriculum(&TOOLS, &captured_sources(&left_out).expect("the sources")[0], &options()).expect("the frames");
    assert!(none.is_empty() && said["excluded"] == json!(true), "{said}");
}

#[test]
fn a_head_takes_the_questions_of_its_class_from_its_files() {
    let rows = vec![
        question(1, "дом", "ljv", 1, &[]),
        question(1, "дом", "ljv", 1, &[("label", "convert".into()), ("before", "в ".into())]),
        question(1, "ljv", "дом", 0, &[("label", json!("convert"))]),
        question(1, "ljv", "дом", 0, &[("label", json!("wait"))]),
        question(1, "ljv", "дом", 0, &[("label", "suggest".into())]),
        question(1, "щт", "on", 1, &[("label", json!("convert")), ("after_origin", json!("planned_next_conversion")), ("after", json!(" дом"))]),
        question(1, "ghbdtn", "привет", 0, &[("label", json!("convert")), ("after_origin", json!("planned_next_conversion")), ("after", json!(" дом"))]),
        question(1, "щт", "on", 1, &[("label", json!("convert")), ("after_origin", json!("planned_next_conversion")), ("after", json!(" "))]),
        question(1, "щт", "on", 1, &[("after_origin", json!("kept_next_word")), ("after", json!(" дом"))]),
        question(1, "щт", "on", 1, &[("after_origin", json!("kept_next_word")), ("after", json!(" дом")), ("trigger", json!("enter")), ("boundary_text", json!("\n"))]),
    ];
    let manifest = manifest_of("head.jsonl.xz", 1, &rows);
    let wanted = json!({"captured": {"train": [[manifest, "head.jsonl.xz"]]}, "sample_weight": 1.0, "convert_weight": 2.0, "token_cap": 0});
    let (frames, report) = captured_head_curriculum(&TOOLS, "train", &wanted, &|_| true, "test").expect("the frames");
    assert!(!frames.is_empty(), "{report}");
    let (with_wait, _) = captured_head_curriculum_with_wait(&TOOLS, "train", &wanted, &|_| true, "test").expect("the frames with wait");
    assert!(with_wait.len() > frames.len());
    let (none, _) = captured_head_curriculum(&TOOLS, "train", &wanted, &|_| false, "test").expect("the frames");
    assert!(none.is_empty());
    let (unused, said) = captured_head_curriculum(&TOOLS, "development", &wanted, &|_| true, "test").expect("the frames");
    assert!(unused.is_empty() && said["scope"] == json!("not used"), "{said}");
    let (capped, said) = captured_head_curriculum(&TOOLS, "train", &{ let mut value = wanted.clone(); value["token_cap"] = json!(1); value }, &|_| true, "test").expect("the frames");
    assert!(capped.len() <= frames.len());
    // The report counts what the cap leaves of each answer, which a recipe's convert_weight is computed from.
    let left = |answer: &str| said.pointer(&format!("/by_file/after_cap:{answer}")).map_or(0, |count| count.as_u64().unwrap_or(0));
    assert!(left("keep") > 0 && left("convert") > 0, "{said}");
    assert_eq!(usize::try_from(left("keep") + left("convert")).expect("a count"), capped.len(), "{said}");
    // Capped whole, a token keeps one frame whatever its answers, where capped by answer `дом` keeps one of each.
    let (whole, said) = capped_whole(&manifest, "head.jsonl.xz", false);
    let tokens: BTreeSet<&str> = capped.iter().map(|row| row.original.as_str()).collect();
    assert!(whole.len() < capped.len() && whole.len() == tokens.len(), "{said}");
    let missing = captured_head_curriculum(&TOOLS, "train", &json!({"captured": {"train": [[manifest, "nothing.jsonl.xz"]]}, "sample_weight": 1.0}), &|_| true, "test").expect_err("no such file");
    assert!(missing.contains("no captured file"), "{missing}");
}

#[test]
fn a_letter_that_is_a_russian_word_waits_for_its_neighbour_unless_it_stands_in_a_list() {
    // `c` is `с` on the same key, so at its space and on a pause nothing says yet which it is; `x` is no Russian word, and
    // `b` after `a,` goes on with the list. On a pause a letter to be converted may be the start of a word. Beside the next
    // word, or with a sign after it, the answer of the text stands.
    let asked = |word: &str, other: &str, before: &str, trigger: &str, label: &str, changes: &[(&str, Value)]| {
        let boundary = if trigger == "space" { " " } else { "" };
        let mut all = vec![("before", json!(before)), ("trigger", json!(trigger)), ("boundary_text", json!(boundary)), ("label", json!(label))];
        all.extend_from_slice(changes);
        question(1, word, other, 0, &all)
    };
    let rows = [
        (asked("c", "с", "язык docker ", "space", "keep", &[]), ContextAction::Wait),
        (asked("c", "с", "язык docker ", "pause", "convert", &[]), ContextAction::Wait),
        (asked("x", "ч", "язык docker ", "space", "keep", &[]), ContextAction::Keep),
        (asked("x", "ч", "язык docker ", "pause", "keep", &[]), ContextAction::Keep),
        (asked("g", "п", "язык docker ", "pause", "convert", &[]), ContextAction::Wait),
        (asked("g", "п", "язык docker ", "space", "convert", &[]), ContextAction::Convert),
        (asked("b", "и", "числа a, ", "space", "keep", &[]), ContextAction::Keep),
        (asked("b", "и", "числа a, ", "pause", "keep", &[]), ContextAction::Keep),
        (asked("b", "и", "числа a, ", "space", "convert", &[]), ContextAction::Wait),
        (asked("c", "с", "язык docker ", "space", "keep", &[("after_origin", json!("kept_next_word")), ("after", json!("ним"))]), ContextAction::Keep),
        (asked("c", "с", "язык docker ", "space", "keep", &[("literal_tail", json!(","))]), ContextAction::Keep),
        (asked("c", "с", "язык docker ", "enter", "convert", &[("boundary_text", json!("\n"))]), ContextAction::Convert),
    ];
    for (index, (row, expected)) in rows.into_iter().enumerate() {
        let file = format!("letter-{index}.jsonl.xz");
        let manifest = manifest_of(&file, 1, std::slice::from_ref(&row));
        let wanted = json!({"captured": {"train": [[manifest, file]]}, "sample_weight": 1.0, "convert_weight": 2.0, "token_cap": 0});
        let (frames, report) = captured_head_curriculum_with_wait(&TOOLS, "train", &wanted, &|_| true, "letter").expect("the frames");
        assert_eq!(frames.iter().map(|frame| frame.action).collect::<Vec<_>>(), [expected], "{row} {report}");
    }
}

/// The TRAIN frames one captured file gives with one frame of a token kept whatever its answers, of one letter alone every one where it is `letters_uncapped`, and their report.
fn capped_whole(manifest: &Path, file: &str, letters_uncapped: bool) -> (Vec<ks_train::rows::ActionRow>, String) {
    #[derive(serde::Serialize)]
    struct WholeCap<'a> {
        captured: BTreeMap<&'a str, [(&'a Path, &'a str); 1]>,
        sample_weight: f64,
        token_cap: i64,
        token_cap_whole: bool,
        letters_uncapped: bool,
    }
    let asked = WholeCap { captured: BTreeMap::from([("train", [(manifest, file)])]), sample_weight: 1.0, token_cap: 1, token_cap_whole: true, letters_uncapped };
    let options = ks_text::json::loads(ks_text::json::dumps(&asked, &ks_text::JsonOptions::default())).expect("the options");
    let (frames, report) = captured_head_curriculum(&TOOLS, "train", &options, &|_| true, "test").expect("the frames");
    (frames, report.to_string())
}

#[test]
fn the_cap_counts_a_name_read_apart_as_a_token_of_its_own() {
    // `М4` is read apart from `м4` by the letters-and-digits head, so the frames of one leave the other's alone; a word's
    // capital is the same word.
    let kept = |original: &str, alternative: &str, before: &str| question(1, original, alternative, 1, &[("label", "keep".into()), ("before", before.into())]);
    let rows = [
        kept("М4", "V4", "едем по "), kept("М4", "V4", "пробка на "), kept("м4", "v4", "поставил "),
        kept("Дом", "Ljv", "это "), kept("дом", "ljv", "мой "),
    ];
    let manifest = manifest_of("apart.jsonl.xz", 1, &rows);
    let (frames, said) = capped_whole(&manifest, "apart.jsonl.xz", false);
    let left: BTreeSet<String> = frames.iter().map(|row| ks_text::pystr::casefold(&row.original)).collect();
    assert_eq!((frames.len(), left.len()), (3, 2), "{said}");
    for counted in [r#""after_cap:capital:keep":1"#, r#""after_cap:keep":2"#] {
        assert!(said.contains(counted), "{counted} {said}");
    }
}

#[test]
fn one_letter_alone_comes_as_often_as_the_texts_have_it() {
    let kept = |original: &str, alternative: &str, before: &str| question(1, original, alternative, 0, &[("label", "keep".into()), ("before", before.into())]);
    let rows = [kept("B", "И", "в точке "), kept("B,", "Иб", "в корпусе "), kept("B", "И", "группа "), kept("ITG", "ШЕП", "десятка в "), kept("ITG", "ШЕП", "журнал ")];
    let manifest = manifest_of("letters.jsonl.xz", 1, &rows);
    let framed = |uncapped: bool| {
        let (frames, _) = capped_whole(&manifest, "letters.jsonl.xz", uncapped);
        frames.iter().filter(|frame| frame.original.starts_with('B')).count() * 10 + frames.len()
    };
    // Of a word one frame is left, of the letter every one.
    assert_eq!([framed(true), framed(false)], [34, 23]);
}

/// The head that knows slips is asked about a word near a Russian one typed with the Russian layout on, which the lists of slips tell: without them
/// no word is such a one. A Russian word, and the keys of one typed with the English layout on, are none either.
#[test]
fn the_head_that_knows_slips_is_asked_by_the_lists_of_slips() {
    let rows = [question(3, "ыто", "snj", 1, &[]), question(3, "вот", "djn", 1, &[]), question(3, "djn", "вот", 0, &[("label", "convert".into())])];
    let manifest = manifest_of("slips.jsonl.xz", 3, &rows);
    let mut wanted = recipe();
    wanted["slipback_curriculum"] = json!({"captured": {"train": [[manifest, "slips.jsonl.xz"]]}, "sample_weight": 1.0});
    let framed = |tools: &Tools| own_curriculum(tools, "slipback", "train", &[], &wanted).expect("the frames").0.iter().map(|frame| frame.original.clone()).collect::<Vec<_>>();
    assert_eq!(framed(&TOOLS), ["ыто"]);
    let mut tools = Tools::new(&tree(), TOOLS.resources.clone(), TOOLS.portable.clone(), BTreeSet::new()).expect("the tools");
    tools.shared.slips = None;
    assert!(framed(&tools).is_empty());
}

#[test]
fn a_question_asked_again_is_framed_as_the_engine_asked_it() {
    // A converted word asked about again once the next word went the other way, and the first question about it.
    let asked = |revisit: bool| {
        question(3, "щт", "on", 1, &[("label", "convert".into()), ("after_origin", "planned_next_conversion".into()), ("after", " дом".into()), ("revisit", revisit.into())])
    };
    let manifest = manifest_of("again.jsonl.xz", 3, &[asked(false), asked(true)]);
    let source = &captured_sources(&manifest).expect("the sources")[0];
    let read = captured_rows(source).expect("the rows");
    assert_eq!(read.iter().map(|(item, _)| item.revisit).collect::<Vec<_>>(), [false, true]);
    let wanted = json!({"captured": {"train": [[manifest, "again.jsonl.xz"]]}, "sample_weight": 1.0});
    let (frames, report) = captured_head_curriculum(&TOOLS, "train", &wanted, &|_| true, "test").expect("the frames");
    assert_eq!(frames.len(), 2, "{report}");
    assert!(frames.iter().any(|frame| frame.revisit) && frames.iter().any(|frame| !frame.revisit), "{report}");
    assert_ne!(frames[0].identifier, frames[1].identifier);
    let (frames, report) = captured_source_curriculum(&TOOLS, source, &options()).expect("the frames");
    assert_eq!(frames.iter().filter(|frame| frame.revisit).count(), 1, "{report}");
}

#[test]
fn the_heads_on_captured_questions_leave_out_what_they_were_told_to() {
    // A hypothesis, a short Russian word, a slip: asked with the left text given, or planned. A token of the common-reading
    // head's class after a Russian word, the same token a lexicon knows, and one held out.
    let rows = vec![
        question(2, "ру", "he", 1, &[("before", "сайт майл ".into())]),
        question(2, "ру", "he", 1, &[("before", "сайт майл ".into()), ("source_known", true.into())]),
        question(2, "ща", "of", 1, &[("before", "у нас ".into())]),
        question(2, "да", "lf", 1, &[("before", json!("это очень важная вещь для всех "))]),
        question(2, "да", "lf", 1, &[("before", json!("это очень важная вещь для всех ")), ("before_origin", json!("planned_previous_reading"))]),
        question(2, "вы", "ds", 1, &[("before", json!("это очень важная вещь для всех ")), ("before_origin", json!("planned_previous_reading")), ("baseline_convert", json!(true))]),
        question(2, "ljv", "дом", 0, &[("before_origin", json!("planned_previous_reading"))]),
        // The keys of a Russian word with a sign among them after Russian text; the same planned beside a next word with nothing
        // after it, which no engine asks; keys with no other reading.
        question(2, "im.", "шью", 0, &[("label", "convert".into())]),
        question(2, "im.", "шью", 0, &[("after_origin", "planned_next_conversion".into()), ("label", "convert".into())]),
        question(2, "im.€", "шью€", 0, &[("label", "convert".into())]),
        // Such keys that are three Latin letters no text writes, and two.
        question(2, "gtc", "пес", 0, &[("label", "convert".into())]),
        question(2, "yf", "на", 0, &[("label", "convert".into())]),
        // Such keys with the key of a Russian sentence sign after them (`&` is `?`).
        question(2, "fzn", "аят", 0, &[("literal_tail", "&".into()), ("label", "convert".into())]),
        // The keys of a Latin name typed in the Russian layout, a scrap of a Russian word, and a word Russian text writes.
        question(2, "гзч", "upx", 1, &[("label", "convert".into())]),
        question(2, "теб", "nt,", 1, &[]),
        question(2, "привет", "ghbdtn", 1, &[]),
        // A name of letters and digits, and a letter alone.
        question(2, "м2", "v2", 1, &[("label", "convert".into())]),
        question(2, "т", "n", 1, &[("label", "convert".into())]),
        // A short word of both languages.
        question(2, "мы", "vs", 1, &[("label", "convert".into())]),
        // A whole message of one word.
        question(2, "ye", "ну", 0, &[("label", "convert".into()), ("before", "".into()), ("trigger", "enter".into())]),
    ];
    let manifest = manifest_of("planned.jsonl.xz", 2, &rows);
    let mut wanted = recipe();
    let held = ["да", "ща"];
    // The heads that speak last are told of no words to leave out: that of the short words of both languages frames `ща` too.
    const TOLD_OF_NONE: [&str; 3] = ["fewkeys", "takeback", "whole"];
    let mut framed = BTreeMap::new();
    for head in ["hypothesis", "short", "slip", "common", "signkey", "keys", "signtail", "latinkeys", "digitkeys", "lonekeys", "fewkeys", "takeback", "whole"] {
        // The odds are of the head of a whole message alone; the rest pass them by.
        let options = json!({"captured": {"train": [[manifest, "planned.jsonl.xz"]]}, "sample_weight": 1.0, "held_out": held, "other_layout_odds": [3.0, 0.03]});
        let name = format!("{head}_curriculum");
        wanted[name.as_str()] = options.clone();
        let (frames, report) = own_curriculum(&TOOLS, head, "train", &[], &wanted).expect("the frames");
        assert!(report.is_object());
        assert!(TOLD_OF_NONE.contains(&head) || frames.iter().all(|frame| !held.contains(&frame.original.as_str())), "{head}: {report}");
        framed.insert(head, frames.iter().map(|frame| (frame.original.clone(), frame.field.before.clone())).collect::<Vec<_>>());
    }
    assert_eq!(framed.get("common"), Some(&vec![("ру".to_owned(), "сайт майл ".to_owned()), ("мы".to_owned(), "это дом ".to_owned())]));
    assert_eq!(framed.get("signkey"), Some(&vec![("im.".to_owned(), "это дом ".to_owned())]));
    // Three Latin letters no text writes, `ljv` beside the planned reading among them; two are not asked about.
    assert_eq!(framed.get("keys"), Some(&vec![("ljv".to_owned(), "это дом ".to_owned()), ("gtc".to_owned(), "это дом ".to_owned())]));
    assert_eq!(framed.get("signtail"), Some(&vec![("fzn".to_owned(), "это дом ".to_owned())]));
    let names = |frames: Option<&Vec<(String, String)>>| frames.expect("the head's frames").iter().map(|frame| frame.0.clone()).collect::<BTreeSet<_>>();
    assert_eq!(names(framed.get("latinkeys")), BTreeSet::from(["гзч".to_owned(), "теб".to_owned()]));
    assert_eq!((names(framed.get("digitkeys")), names(framed.get("lonekeys"))), (BTreeSet::from(["м2".to_owned()]), BTreeSet::from(["т".to_owned()])));
    assert_eq!(names(framed.get("fewkeys")), BTreeSet::from(["мы".to_owned(), "ру".to_owned(), "ща".to_owned()]));
    // The head that takes conversions back, fitted onto none, is asked about every word typed with the Russian layout on.
    assert_eq!(names(framed.get("takeback")), BTreeSet::from(["ру", "ща", "да", "вы", "гзч", "теб", "привет", "мы"].map(str::to_owned)));
    // That of a whole message, of one sent alone, whatever the model it is fitted onto says of it.
    assert_eq!(names(framed.get("whole")), BTreeSet::from(["ye".to_owned()]));
    // Fitted onto a model, the head of the keys of signs frames what that model leaves: onto one that converts the keys, none.
    // That of the keys of a Latin name frames what it leaves and what a rule would refuse.
    let onto = |entries: Vec<(&'static str, [f64; 4])>, head: &str| {
        let mut tools = Tools::new(&tree(), TOOLS.resources.clone(), TOOLS.portable.clone(), BTreeSet::new()).expect("the tools");
        tools.fitted_onto = Some(ContextModel::new(WeightTable::from_entries(entries), "context-v3-onto", 0.99, TOOLS.tables.clone()));
        own_curriculum(&tools, head, "train", &[], &wanted).expect("the frames").0.len()
    };
    let converts = || {
        let letters = ["source:char:0:2:im", "target:char:0:2:шь", "source:char:1:2:гз", "target:char:1:2:up", "source:char:1:2:те", "target:char:1:2:nt"];
        let mut entries = vec![("bias", [0.0, 30.0, 0.0, 0.0]), ("serial|bias", [1.0, 0.0, 0.0, 0.0])];
        entries.extend(letters.map(|letters| (letters, [0.0; 4])));
        entries
    };
    assert_eq!((onto(Vec::new(), "signkey"), onto(converts(), "signkey")), (1, 0));
    assert_eq!((onto(Vec::new(), "latinkeys"), onto(converts(), "latinkeys")), (2, 1));
    // And that head frames what the model converts: of one that suggests every word, `вы` alone, which the detector converts.
    assert_eq!((onto(Vec::new(), "takeback"), onto(converts(), "takeback")), (1, 3));
    assert_eq!((onto(Vec::new(), "whole"), onto(converts(), "whole")), (1, 1));
    // That head alone reads its questions where it is fitted; in the fit of another head they are read as any others.
    let read_alone = |fits_last: &[&'static str], original: &str, alternative: &str| {
        let mut tools = Tools::new(&tree(), TOOLS.resources.clone(), TOOLS.portable.clone(), BTreeSet::new()).expect("the tools");
        tools.fitted_onto = Some(ContextModel::new(WeightTable::from_entries(Vec::new()), "context-v3-onto", 0.99, TOOLS.tables.clone()));
        tools.fits_last = fits_last.to_vec();
        let mut field = ks_backend::FieldContext::new("firefox", "1");
        "это дом ".clone_into(&mut field.before);
        tools.features(&ContextEvidence::new(original, alternative, 1, field)).keys().all(|name| ["latinkeys|", "digitkeys|", "lonekeys|", "fewkeys|"].iter().any(|prefix| name.starts_with(prefix)))
    };
    assert_eq!([read_alone(&["latinkeys|"], "гзч", "upx"), read_alone(&[], "гзч", "upx"), read_alone(&["latinkeys|"], "привет", "ghbdtn")], [true, false, false]);
    // So does the head of letters and digits, which reads none of the other's questions.
    assert_eq!([read_alone(&["digitkeys|"], "м2", "v2"), read_alone(&["latinkeys|"], "м2", "v2"), read_alone(&["digitkeys|"], "гзч", "upx")], [true, false, false]);
    // And that of a letter alone.
    assert_eq!([read_alone(&["lonekeys|"], "т", "n"), read_alone(&["digitkeys|"], "т", "n"), read_alone(&["lonekeys|"], "м2", "v2")], [true, false, false]);
    // And that of a short word of both languages.
    assert_eq!([read_alone(&["fewkeys|"], "мы", "vs"), read_alone(&["latinkeys|"], "мы", "vs"), read_alone(&["fewkeys|"], "т", "n")], [true, false, false]);
    // The head that takes conversions back reads the frames of its own curriculum alone: every other is scored by the answer it comes after.
    let mut tools = Tools::new(&tree(), TOOLS.resources.clone(), TOOLS.portable.clone(), BTreeSet::new()).expect("the tools");
    tools.fitted_onto = Some(ContextModel::new(WeightTable::from_entries(converts()), "context-v3-onto", 0.99, TOOLS.tables.clone()));
    tools.fits_last = vec!["latinkeys|", "takeback|"];
    let word = ContextEvidence::new("теб", "nt,", 1, ks_backend::FieldContext::new("firefox", "1"));
    let of_the_head = |head: Option<&str>| tools.features_of_a_head(&word, head).keys().filter(|name| name.starts_with("takeback|")).count();
    assert!(of_the_head(Some("takeback|")) > 0 && of_the_head(None) == 0);
}

#[test]
fn a_name_kept_before_a_sign_is_asked_once_more_with_each_sign_the_recipe_names() {
    // Kept before a question mark; converted before one; kept at a space and beside a sign after it: only the first is asked again,
    // with the signs whose question is one of the head's (`!` is not).
    let rows = [
        question(1, "Kinnear", "Лшттуфк", 0, &[("trigger", "punctuation".into()), ("boundary_text", "?".into())]),
        question(1, "fzn", "аят", 0, &[("trigger", "punctuation".into()), ("boundary_text", "?".into()), ("label", "convert".into())]),
        question(1, "Kinnear", "Лшттуфк", 0, &[("literal_tail", "?".into())]),
        question(1, "Kinnear", "Лшттуфк", 0, &[]),
    ];
    let manifest = manifest_of("tails.jsonl.xz", 1, &rows).display().to_string();
    let framed = |more: &str| {
        let options = format!(r#"{{"signtail_curriculum": {{"captured": {{"train": [[{manifest:?}, "tails.jsonl.xz"]]}}, "sample_weight": 1.0{more}}}}}"#);
        let wanted = ks_text::json::loads(&options).expect("the options");
        let (frames, _) = own_curriculum(&TOOLS, "signtail", "train", &[], &wanted).expect("the frames");
        let asked: BTreeSet<(String, String, String, String)> =
            frames.iter().map(|frame| (frame.original.clone(), frame.trigger.to_owned(), frame.literal_tail.clone(), frame.boundary_text.clone())).collect();
        assert_eq!(asked.len(), frames.len(), "{asked:?}");
        asked
    };
    let as_typed = framed("");
    assert_eq!(as_typed.len(), 3, "{as_typed:?}");
    let more = framed(r#", "kept_tails": ["/", "@", "!"]"#);
    let added: Vec<_> = more.difference(&as_typed).map(|(original, trigger, tail, boundary)| (original.as_str(), trigger.as_str(), tail.as_str(), boundary.as_str())).collect();
    assert!(as_typed.is_subset(&more), "{more:?}");
    assert_eq!(added, [("Kinnear", "pause", "/", ""), ("Kinnear", "pause", "@", "")]);
}

#[test]
fn the_head_of_clipped_words_weighs_each_answer_as_often_as_texts_mean_it() {
    // `зк` is `pr` after a Russian word far more often than itself, `шт` a unit; of each one frame has either answer. A model
    // that leans to convert is under the head, and one question it cannot read is none: a planned next word with a space in it.
    // So is a word of six letters, which no text clips.
    let asked = |original: &str, alternative: &str, before: &str, label: &str| question(1, original, alternative, 1, &[("before", before.into()), ("label", label.into())]);
    let rows = [
        asked("зк", "pr", "открыл ", "convert"),
        asked("зк", "pr", "сидел в ", "keep"),
        asked("шт", "in", "купил пять ", "keep"),
        asked("шт", "in", "смотри ", "convert"),
        asked("Уфе", "Eat", "живу в ", "keep"),
        asked("привет", "ghbdtn", "напиши ", "keep"),
        question(1, "шт", "in", 1, &[("before", "открыл ".into()), ("label", "convert".into()), ("after_origin", "planned_next_conversion".into()), ("after", "and more".into())]),
    ];
    let manifest = manifest_of("clipped.jsonl.xz", 1, &rows).display().to_string();
    let mut tools = Tools::new(&tree(), TOOLS.resources.clone(), TOOLS.portable.clone(), BTreeSet::new()).expect("the tools");
    tools.fitted_onto = Some(ContextModel::new(WeightTable::from_entries([("bias", [0.0, 9.0, 0.0, 0.0]), ("serial|bias", [1.0, 0.0, 0.0, 0.0])]), "context-v3-onto", 0.99, TOOLS.tables.clone()));
    let framed = |more: &str| -> BTreeMap<(String, &'static str), f64> {
        let options = format!(r#"{{"clipped_curriculum": {{"captured": {{"train": [[{manifest:?}, "clipped.jsonl.xz"]]}}, "sample_weight": 1.0, "convert_weight": 2.0{more}}}}}"#);
        let wanted = ks_text::json::loads(&options).expect("the options");
        let (frames, _) = own_curriculum(&tools, "clipped", "train", &[], &wanted).expect("the frames");
        frames.iter().map(|frame| ((frame.original.clone(), frame.action.as_str()), frame.sample_weight / SOURCE_WEIGHT)).collect()
    };
    let (plain, natural) = (framed(""), framed(r#", "natural_shares": true"#));
    let weight = |table: &BTreeMap<(String, &'static str), f64>, word: &str, action: &'static str| table[&(word.to_owned(), action)];
    for (word, action, stands) in [("зк", "convert", 2.0), ("зк", "keep", 1.0), ("шт", "convert", 2.0), ("шт", "keep", 1.0), ("Уфе", "keep", 1.0)] {
        assert!((weight(&plain, word, action) - stands).abs() < f64::EPSILON, "{word} {action}: {plain:?}");
    }
    assert_eq!((plain.len(), natural.len()), (5, 5));
    // The commoner answer weighs up to the square root of two, the rarer down to the least; the city alone weighs near one.
    assert!(weight(&natural, "зк", "convert") > 2.5 && weight(&natural, "зк", "keep") < 0.7, "{natural:?}");
    assert!(weight(&natural, "Уфе", "keep") > 0.9 && weight(&natural, "Уфе", "keep") <= 1.0, "{natural:?}");
    assert!(weight(&natural, "шт", "convert") > weight(&natural, "зк", "keep"), "{natural:?}");
}

/// The recipe of the second look over one file, as the recipe spells it: of the questions settled `share` is framed, of the
/// conversions among them too.
fn second_options(manifest: &Path, share: Option<f64>) -> String {
    let share = share.map_or_else(String::new, |share| format!(r#", "settled_share": {share:?}, "settled_convert_share": {share:?}"#));
    let manifest = manifest.display().to_string();
    format!(r#"{{"captured": {{"train": [[{manifest:?}, "second.jsonl.xz"]]}}, "sample_weight": 1.0, "convert_weight": 2.0, "wait_weight": 3.0{share}}}"#)
}

fn options_of(text: &str) -> Result<SecondOptions, String> {
    ks_text::json::loads(text).map_err(|error| error.to_string())
}

#[test]
fn the_second_look_frames_what_the_model_under_it_leaves_open() {
    let model_of = |sure: bool| {
        // Every word typed in Russian letters is kept by far, every other converted by far.
        let entries = [("direction:1", [30.0, 0.0, 0.0, 0.0]), ("direction:0", [0.0, 30.0, 0.0, 0.0])];
        ContextModel::new(WeightTable::from_entries(if sure { entries.to_vec() } else { Vec::new() }), "context-v3-second", 0.99, TOOLS.tables.clone())
    };
    let asked = |original: &str, alternative: &str, group: i64, before: &str, trigger: &str, label: &str| {
        question(1, original, alternative, group, &[("before", before.into()), ("trigger", trigger.into()), ("label", label.into())])
    };
    let rows = [
        // Both readings are words: the first word of a field waits for the next one, and is a suggestion at a Return.
        asked("Руку", "Here", 1, "", "pause", "keep"),
        asked("Ешь", "Tim", 1, "", "enter", "convert"),
        // After a word the text's answer stands.
        asked("Руку", "Here", 1, "мама: ", "space", "keep"),
        asked("Ghbdtn", "Привет", 0, "это ", "space", "convert"),
        // A label of the engine's own, and words of no second look: no capital, a head's own class.
        asked("Ghbdtn", "Привет", 0, "это ", "space", "wait"),
        asked("Ghbdtn", "Привет", 0, "это ", "space", "suggest"),
        asked("ghbdtn", "привет", 0, "это ", "space", "convert"),
    ];
    let manifest = manifest_of("second.jsonl.xz", 1, &rows);
    let framed = |model: Option<ContextModel>, share: f64| {
        let mut tools = Tools::new(&tree(), TOOLS.resources.clone(), TOOLS.portable.clone(), BTreeSet::new()).expect("the tools");
        tools.fitted_onto = model;
        second_curriculum(&tools, "train", &options_of(&second_options(&manifest, Some(share))).expect("the options"), "second")
    };
    let answers = |frames: &[ks_train::rows::ActionRow]| -> Vec<(String, &'static str, f64)> {
        let mut all: Vec<_> = frames.iter().map(|frame| (frame.original.clone(), frame.action.as_str(), frame.sample_weight / SOURCE_WEIGHT)).collect();
        all.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        all
    };
    let every = [("Ghbdtn", "convert", 2.0), ("Ешь", "suggest", 3.0), ("Руку", "keep", 1.0), ("Руку", "wait", 3.0)].map(|(word, action, weight)| (word.to_owned(), action, weight));
    // A model that settles nothing leaves every question, and so does the whole share of those a sure one settles.
    for (sure, share) in [(false, 0.0), (true, 1.0)] {
        let (frames, report) = framed(Some(model_of(sure)), share).expect("the frames");
        assert_eq!(answers(&frames), every, "{sure} {report}");
        assert!(frames.iter().all(|frame| frame.identifier.starts_with("second:")), "{report}");
    }
    // A settled question drawn weighs for those left out: of the conversions a half is drawn here, of the words kept a quarter.
    let rows: Vec<_> = (0..64)
        .flat_map(|row| [asked("Ghbdtn", "Привет", 0, &format!("это {row} "), "space", "convert"), asked("Руку", "Here", 1, &format!("это {row} "), "space", "keep")])
        .collect();
    let many = manifest_of("many.jsonl.xz", 1, &rows);
    let mut tools = Tools::new(&tree(), TOOLS.resources.clone(), TOOLS.portable.clone(), BTreeSet::new()).expect("the tools");
    tools.fitted_onto = Some(model_of(true));
    let options = second_options(&many, Some(0.5)).replace("second.jsonl.xz", "many.jsonl.xz").replace(r#""settled_share": 0.5"#, r#""settled_share": 0.25"#);
    let (frames, _) = second_curriculum(&tools, "train", &options_of(&options).expect("the options"), "second").expect("the frames");
    let weights = |action: &str| -> Vec<f64> { frames.iter().filter(|frame| frame.action.as_str() == action).map(|frame| frame.sample_weight / SOURCE_WEIGHT).collect() };
    let (converted, kept) = (weights("convert"), weights("keep"));
    assert!(converted.len() > kept.len() && !kept.is_empty() && converted.len() < 64, "{} {}", converted.len(), kept.len());
    assert!(converted.iter().chain(&kept).all(|weight| (weight - 4.0).abs() < f64::EPSILON), "{converted:?} {kept:?}");
    // The frames of DEVELOPMENT weigh a conversion by a weight of their own where the recipe names one, those of TRAIN as before.
    let apart = options.replace(r#""convert_weight": 2.0"#, r#""convert_weight": 2.0, "development_convert_weight": 0.5"#).replace(r#""train": "#, r#""development": "#);
    let (frames, _) = second_curriculum(&tools, "development", &options_of(&apart).expect("the options"), "second").expect("the frames");
    let weighed = |action: &str| -> Vec<f64> { frames.iter().filter(|frame| frame.action.as_str() == action).map(|frame| frame.sample_weight / SOURCE_WEIGHT).collect() };
    assert_eq!((weighed("convert").len(), weighed("keep").len()), (converted.len(), kept.len()));
    // A settled question of TRAIN weighs the times its share the recipe names; one of DEVELOPMENT its share alone.
    let heavier = apart.replace(r#""development_convert_weight": 0.5"#, r#""development_convert_weight": 0.5, "settled_weight": 3.0"#);
    let (development, _) = second_curriculum(&tools, "development", &options_of(&heavier).expect("the options"), "second").expect("the frames");
    assert!(development.iter().zip(&frames).all(|(new, old)| (new.sample_weight - old.sample_weight).abs() < f64::EPSILON));
    let trained = options.replace(r#""wait_weight": 3.0"#, r#""wait_weight": 3.0, "settled_weight": 3.0"#);
    let (heavy, _) = second_curriculum(&tools, "train", &options_of(&trained).expect("the options"), "second").expect("the frames");
    assert!(heavy.iter().all(|frame| (frame.sample_weight / SOURCE_WEIGHT - 12.0).abs() < f64::EPSILON) && heavy.len() == converted.len() + kept.len());
    assert!(weighed("convert").iter().all(|weight| (weight - 1.0).abs() < f64::EPSILON) && weighed("keep").iter().all(|weight| (weight - 4.0).abs() < f64::EPSILON), "{:?} {:?}", weighed("convert"), weighed("keep"));
    // Of those a sure model settles none is drawn: the two it leaves open stay.
    let (frames, report) = framed(Some(model_of(true)), 0.0).expect("the frames");
    assert_eq!(answers(&frames), [every[1].clone(), every[3].clone()], "{report}");
    let missing = framed(None, 1.0).expect_err("no model under it");
    assert!(missing.contains("fitted onto"), "{missing}");
    let nameless = options_of(&second_options(&manifest, None)).err().expect("no share");
    assert!(nameless.contains("settled_share"), "{nameless}");
}

#[test]
fn a_curated_letter_alone_in_a_field_keeps_its_answer() {
    let alone = [("before", json!("")), ("after", json!(""))];
    let rows = vec![question(1, "я", "z", 1, &alone), question(1, "z", "я", 0, &[("before", json!("")), ("after", json!("")), ("label", json!("convert"))])];
    let manifest = manifest_of("letters.jsonl.xz", 1, &rows);
    let mut wanted = options();
    wanted["minimum_word_characters"] = json!(1);
    let (frames, report) = captured_source_curriculum(&TOOLS, &captured_sources(&manifest).expect("the sources")[0], &wanted).expect("the frames");
    assert!(frames.iter().any(|frame| frame.original == "я" && frame.action == ContextAction::Keep), "{report}");
    assert!(frames.iter().any(|frame| frame.original == "z" && frame.action == ContextAction::Convert), "{report}");
}

/// What either answer about a whole message weighs. `ну` is said far oftener than `ye`, and `я` than `z`. `v` sent alone is a command or a key pressed by mistake
/// oftener than `м`, which films say more.
#[test]
fn a_whole_message_weighs_by_how_often_it_is_sent() {
    let sent = |original: &str, alternative: &str, label: &str| question(2, original, alternative, 0, &[("label", label.into()), ("before", "".into()), ("trigger", "enter".into())]);
    let rows: Vec<_> = [("ye", "ну"), ("z", "я"), ("v", "м")].iter().flat_map(|(typed, read)| [sent(typed, read, "convert"), sent(typed, read, "keep")]).collect();
    let manifest = manifest_of("whole.jsonl.xz", 2, &rows);
    let mut wanted = recipe();
    let options = format!(r#"{{"captured": {{"train": [["{}", "whole.jsonl.xz"]]}}, "sample_weight": 1.0, "other_layout_odds": [3.0, 0.03]}}"#, manifest.display());
    wanted.as_object_mut().expect("a recipe").insert("whole_curriculum".to_owned(), ks_text::json::loads(&options).expect("the options"));
    let (frames, report) = own_curriculum(&TOOLS, "whole", "train", &[], &wanted).expect("the frames");
    let weight = |typed: &str, action: ContextAction| frames.iter().find(|frame| frame.original == typed && frame.action == action).map(|frame| frame.sample_weight / SOURCE_WEIGHT).expect("a frame");
    let converted = ["ye", "z", "v"].map(|typed| weight(typed, ContextAction::Convert));
    assert!(converted[0] > 0.98 && converted[1] > 0.95 && converted[2] < 0.5, "{converted:?} {report}");
    assert!((weight("v", ContextAction::Keep) + converted[2] - 1.0).abs() < 1e-9);
}
