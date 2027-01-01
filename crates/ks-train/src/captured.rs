//! The questions the engine asked while public text was typed the way a person types it (`tools/mixed_typing.py capture`),
//! pinned by SHA-256 in their manifests, and the curricula read from them.
use ks_cast::To as _;
use crate::corpus::{DEVELOPMENT, checksum, read_json};
use crate::curricula::{Counts, Curriculum, curated};
use crate::physical::{hex, variant_choice};
use crate::rows::{ActionRow, APPLICATIONS, cyrillic_letter, field_of, has_word, word_at_start};
use crate::tools::{Options, Tools};
use ks_backend::FieldRole;
use ks_context::context_action_features as features;
use ks_context::constants::{SLIP_BACK_FEATURE_PREFIX, TAKE_BACK_FEATURE_PREFIX, TYPO_RUSSIAN_LOCALE, WHOLE_FEATURE_PREFIX};
use ks_context::context_policy::slip_weight;
use ks_context::context_model::{ACTIONS, AfterOrigin, BeforeOrigin, ContextAction, ContextEvidence, ALONE_CYRILLIC, ALONE_LATIN, SHORT_AFTER_CYRILLIC, SHORT_SMALL, SHORT_TITLE};
use ks_lang::short_words::TRUSTED_SINGLE_LETTER_WORDS;
use ks_text::pystr;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use ContextAction::{Convert, Keep, Suggest, Wait};

const PLANNED_CONTEXT_WORD_MAX_CHARACTERS: usize = 3;
/// The answers of the model under the second look that stand by far: a conversion that leans to the other reading by so much in
/// the exponent, a word kept that leans to it by so little, and a wait or a suggestion this probable.
const SETTLED_CONVERT_LEAN: f64 = 9.0;
const SETTLED_KEEP_LEAN: f64 = -7.0;
const SETTLED_PROBABILITY: f64 = 0.999;
/// The places a settled question is drawn among.
const SETTLED_DRAWS: usize = 10_000;
/// The columns of a captured row of every schema: how often it was asked and the evidence up to how the word after it was
/// given; the left context's origin, from schema 2; the rest of the evidence; whether the question is the engine's second
/// about a word it converted (`ContextEvidence.revisit`), from schema 3; the text around the word and the label.
const CAPTURED_LEADING_COLUMNS: [&str; 12] =
    ["count", "original", "alternative", "source_group", "trigger", "baseline_convert", "source_known", "target_known", "score_delta", "literal_tail", "boundary_text", "after_origin"];
const CAPTURED_BEFORE_ORIGIN_COLUMN: &str = "before_origin";
const CAPTURED_EVIDENCE_COLUMNS: [&str; 5] = ["source_typo", "target_typo", "source_opening", "target_opening", "inside"];
const CAPTURED_REVISIT_COLUMN: &str = "revisit";
const CAPTURED_TRAILING_COLUMNS: [&str; 4] = ["before", "after", "role", "label"];

#[derive(Clone, Debug)]
pub struct CapturedSource {
    pub path: PathBuf,
    pub weight: f64,
    pub balanced: bool,
    pub columns: Vec<String>,
}

/// The columns a manifest of this schema lists, in the order of its rows; `None` for a schema no reader knows.
#[must_use]
pub fn captured_columns(version: i64) -> Option<Vec<String>> {
    let (before_origin, revisit) = match version {
        1 => (false, false),
        2 => (true, false),
        3 => (true, true),
        _ => return None,
    };
    let mut columns: Vec<&str> = CAPTURED_LEADING_COLUMNS.to_vec();
    columns.extend(before_origin.then_some(CAPTURED_BEFORE_ORIGIN_COLUMN));
    columns.extend(CAPTURED_EVIDENCE_COLUMNS);
    columns.extend(revisit.then_some(CAPTURED_REVISIT_COLUMN));
    columns.extend(CAPTURED_TRAILING_COLUMNS);
    Some(columns.into_iter().map(str::to_owned).collect())
}

/// The folder the recipe of cycle v110 names two manifests by, one of the machine that fitted it, and where the tree keeps them.
/// The seal of the pair holds the recipe to its bytes, so the name stands; the questions are held by the sums in the manifests.
const NAMED_OUTSIDE: &str = "/mnt/data2/_projects/puntoswitcher/.t/v106/base2/";
const KEPT_INSIDE: &str = "model/context_v3/captured/sentences";

/// The manifest a recipe names, in the tree `root`.
#[must_use]
pub fn manifest_of(root: &Path, named: &str) -> PathBuf {
    named.strip_prefix(NAMED_OUTSIDE).map_or_else(|| root.join(named), |name| root.join(KEPT_INSIDE).join(name))
}

/// `captured_sources`: the question files with their weights, each checked against its pinned SHA-256.
pub fn captured_sources(manifest: &Path) -> Result<Vec<CapturedSource>, String> {
    let payload = read_json(manifest)?;
    let columns = payload.get("schema_version").and_then(Value::as_i64).and_then(captured_columns).ok_or("invalid captured question manifest")?;
    let listed: Vec<&str> = payload.get("columns").and_then(Value::as_array).map_or_default(|items| items.iter().filter_map(Value::as_str).collect());
    if listed != columns.iter().map(String::as_str).collect::<Vec<_>>() {
        return Err("invalid captured question manifest".to_owned());
    }
    let parent = manifest.parent().ok_or("a manifest outside a folder")?;
    let mut sources = Vec::new();
    for source in payload.get("sources").and_then(Value::as_array).into_iter().flatten() {
        let path = parent.join(source["file"].as_str().ok_or("a source without a file")?);
        if Value::String(checksum(&path)?) != source["sha256"] {
            return Err(format!("captured questions changed: {}", path.display()));
        }
        let weight = source["weight"].as_f64().ok_or("a source without a weight")?;
        // A number serde_json reads is finite: it refuses one out of a double's range, and JSON writes no NaN.
        if weight <= 0.0 {
            return Err(format!("invalid weight or balance for {}", path.display()));
        }
        sources.push(CapturedSource { path, weight, balanced: source.get("balance").and_then(Value::as_bool).unwrap_or(true), columns: columns.clone() });
    }
    Ok(sources)
}

#[must_use]
pub fn role_of(name: &str) -> FieldRole {
    match name {
        "text" => FieldRole::Text,
        "code" => FieldRole::Code,
        "search" => FieldRole::Search,
        "terminal" => FieldRole::Terminal,
        "password" => FieldRole::Password,
        "unknown" => FieldRole::Unknown,
        _ => panic!("no field role {name}"),
    }
}

#[must_use]
pub fn after_origin_of(name: &str) -> AfterOrigin {
    match name {
        "none" => AfterOrigin::None,
        "field" => AfterOrigin::Field,
        "planned_next_conversion" => AfterOrigin::PlannedNextConversion,
        "kept_next_word" => AfterOrigin::KeptNextWord,
        _ => panic!("no origin {name}"),
    }
}

fn before_origin_of(name: &str) -> BeforeOrigin {
    match name {
        "field" => BeforeOrigin::Field,
        "planned_previous_reading" => BeforeOrigin::PlannedPreviousReading,
        _ => panic!("no origin {name}"),
    }
}

/// `captured_rows`: each distinct captured question once, with its label index and how often it was asked.
pub fn captured_rows(source: &CapturedSource) -> Result<Vec<(ContextEvidence, usize)>, String> {
    let file = std::fs::File::open(&source.path).map_err(|error| error.to_string())?;
    let mut text = Vec::new();
    xz2::read::XzDecoder::new(std::io::BufReader::new(file)).read_to_end(&mut text).map_err(|error| format!("{}: {error}", source.path.display()))?;
    let positions: HashMap<&str, usize> = source.columns.iter().enumerate().map(|(index, name)| (name.as_str(), index)).collect();
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.map_err(|error| error.to_string())?;
        let values: Value = serde_json::from_str(&line).map_err(|error| error.to_string())?;
        let values = values.as_array().ok_or("a captured row is a list")?;
        if values.len() != source.columns.len() {
            return Err("a captured row with other columns".to_owned());
        }
        let value = |name: &str| &values[positions[name]];
        let text_of = |name: &str| value(name).as_str().expect("a text column");
        let flag = |name: &str| value(name).as_bool().expect("a flag column");
        // No application name, as in every scenario row: the model does not read it.
        let field = field_of("", "captured", text_of("before"), text_of("after"), role_of(text_of("role")));
        let mut item = ContextEvidence::new(text_of("original"), text_of("alternative"), value("source_group").as_i64().expect("a group"), field);
        text_of("trigger").clone_into(&mut item.trigger);
        item.baseline_convert = flag("baseline_convert");
        item.source_known = flag("source_known");
        item.target_known = flag("target_known");
        item.score_delta = value("score_delta").as_f64().expect("a score");
        text_of("literal_tail").clone_into(&mut item.literal_tail);
        text_of("boundary_text").clone_into(&mut item.boundary_text);
        item.after_origin = after_origin_of(text_of("after_origin"));
        if let Some(index) = positions.get(CAPTURED_BEFORE_ORIGIN_COLUMN) {
            item.before_origin = before_origin_of(values[*index].as_str().expect("a text column"));
        }
        item.source_typo = flag("source_typo");
        item.target_typo = flag("target_typo");
        item.source_opening = flag("source_opening");
        item.target_opening = flag("target_opening");
        item.inside = flag("inside");
        item.revisit = positions.contains_key(CAPTURED_REVISIT_COLUMN) && flag(CAPTURED_REVISIT_COLUMN);
        let label = ACTIONS.iter().position(|action| action.as_str() == text_of("label")).expect("a label");
        rows.push((item.finished(), label));
    }
    Ok(rows)
}

/// The questions of a file (`captured_rows`), each told how often its word is written as a slip of a Russian one (`slip_weight`), as the
/// engine tells: a capture does not hold it. The word itself says it, whatever stands around it.
fn questions(tools: &Tools, source: &CapturedSource) -> Result<Vec<(ContextEvidence, usize)>, String> {
    let mut rows = captured_rows(source)?;
    let Some((slips, model)) = tools.shared.slips.as_ref().zip(tools.resources.engine_language_model(TYPO_RUSSIAN_LOCALE).ok()) else { return Ok(rows) };
    let mut told: HashMap<String, Option<f64>> = HashMap::new();
    for (item, _) in rows.iter_mut().filter(|(item, _)| item.source_group == 1 && features::take_back_question(item)) {
        item.slip_weight = *told.entry(item.typed_letters()).or_insert_with_key(|word| slip_weight(word, &model, slips));
    }
    Ok(rows)
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_default(|name| name.to_string_lossy().into_owned())
}

fn canonical_digest(value: &Value) -> [u8; 32] {
    Sha256::digest(crate::artifact::canonical(value)).into()
}

fn static_trigger(name: &str) -> &'static str {
    crate::evidence::trigger_of(name).as_str()
}

fn cyrillic_any(text: &str) -> bool {
    text.chars().any(cyrillic_letter)
}

/// `captured_source_curriculum`: the frames of one captured question file and its report.
pub fn captured_source_curriculum(tools: &Tools, source: &CapturedSource, options: &Value) -> Result<Curriculum, String> {
    let budget = options.int("maximum_rows_per_source");
    let convert_share = options.get("convert_share").filter(|value| !value.is_null()).map(|_| options.float("convert_share"));
    let keep_unknown_share = options.float("keep_unknown_share");
    let unknown_keep_groups: Vec<i64> = options["unknown_keep_groups"].as_array().ok_or("unknown_keep_groups")?.iter().filter_map(Value::as_i64).collect();
    let weight_scale = options.float("weight_scale");
    let minimum_characters = options.int("minimum_word_characters").to::<usize>();
    let excluded: Vec<&str> = options["excluded_file_markers"].as_array().ok_or("excluded_file_markers")?.iter().filter_map(Value::as_str).collect();
    let name = file_name(&source.path);
    if excluded.iter().any(|marker| name.contains(marker)) {
        return Ok((Vec::new(), json!({"excluded": true})));
    }
    let mut ranked: [Vec<([u8; 32], ContextEvidence)>; 2] = [Vec::new(), Vec::new()];
    let mut skipped_short = 0;
    for (item, label) in questions(tools, source)? {
        let action = ACTIONS[label];
        if !matches!(action, Keep | Convert) {
            continue;
        }
        if pystr::len(&item.original) < minimum_characters {
            // A lone letter is left out, as the corpus leaves it out.
            skipped_short += 1;
            continue;
        }
        if crate::physical::translated(&item.original, item.source_group).is_err() {
            continue;
        }
        // A second question about a word the engine converted is keyed apart from the first about the same word.
        let kind = if item.revisit { "captured revisit" } else { "captured" };
        let key = canonical_digest(&json!([kind, name, item.original, item.source_group, item.trigger, item.literal_tail, item.boundary_text, item.after_origin.as_str(), item.field.before, item.field.after, item.field.role.as_str()]));
        ranked[usize::from(action == Convert)].push((key, item));
    }
    let [mut keeps_ranked, mut converts] = ranked;
    let available = (keeps_ranked.len(), converts.len());
    let share = convert_share.unwrap_or(available.1.to::<f64>() / ((available.0 + available.1).max(1)).to::<f64>());
    converts.sort_by_key(|a| a.0);
    converts.truncate((budget.to::<f64>() * share).to::<usize>());
    // Correctly typed words no lexicon knows are the keep answers a uniform sample nearly never draws.
    let keep_budget = budget.to::<usize>() - converts.len();
    keeps_ranked.sort_by_key(|a| a.0);
    let unknown: Vec<usize> = keeps_ranked
        .iter()
        .enumerate()
        .filter(|(_, entry)| unknown_keep_groups.contains(&entry.1.source_group) && !tools.plausible_reading(&entry.1.original, entry.1.source_group))
        .map(|(index, _)| index)
        .collect();
    let chosen_unknown: Vec<usize> = unknown.iter().copied().take((keep_budget.to::<f64>() * keep_unknown_share).to::<usize>()).collect();
    let taken: HashSet<usize> = chosen_unknown.iter().copied().collect();
    let mut keeps: Vec<usize> = chosen_unknown.clone();
    keeps.extend((0..keeps_ranked.len()).filter(|index| !taken.contains(index)).take(keep_budget - chosen_unknown.len()));
    let stem = source.path.file_stem().map_or_default(|stem| stem.to_string_lossy().into_owned());
    let category = format!("captured_{}", name.split('.').next().unwrap_or("").replace('-', "_"));
    let weight = source.weight * weight_scale;
    let mut counts = Counts::default();
    let mut result = Vec::new();
    let mut emit = |key: &[u8; 32], item: &ContextEvidence, action: ContextAction| {
        let identifier = format!("captured:{stem}:{}", hex(key));
        let application = APPLICATIONS[variant_choice(&identifier, "application", APPLICATIONS.len())];
        let field = field_of(application, "captured", &item.field.before, &item.field.after, item.field.role);
        let origin = framed_origin(item);
        if origin == AfterOrigin::PlannedNextConversion && word_at_start(pystr::lstrip(&item.field.after)).is_none() {
            // The engine plans a next word only once one was typed.
            counts.add("skipped_planned_without_word");
            return;
        }
        let mut labelled = action;
        if origin != AfterOrigin::PlannedNextConversion
            && !curated(&item.original, &item.alternative)
            && !has_word(&item.field.before)
            && !has_word(&item.field.after)
            && tools.deferred_isolated(&item.original, &item.alternative, item.source_group)
        {
            labelled = if matches!(item.trigger.as_str(), "enter" | "tab" | "punctuation") { Suggest } else { Wait };
        }
        counts.add(labelled.as_str());
        let mut row = ActionRow::new(identifier, item.original.as_str(), item.source_group, field, static_trigger(&item.trigger), labelled, category.as_str(), item.boundary_text.as_str()).weighing(weight).originating(origin);
        row.literal_tail.clone_from(&item.literal_tail);
        row.revisit = item.revisit;
        result.push(row);
    };
    for (key, item) in &converts {
        emit(key, item, Convert);
    }
    for index in keeps {
        let (key, item) = &keeps_ranked[index];
        emit(key, item, Keep);
    }
    let report = json!({"available": {"keep": available.0, "convert": available.1}, "skipped_short": skipped_short, "unknown_keep_available": unknown.len(),
        "unknown_keep_chosen": chosen_unknown.len(), "chosen": counts.report(), "weight": weight});
    Ok((result, report))
}

#[derive(Clone, serde::Deserialize)]
struct CapturedOptions {
    #[serde(default)]
    sample_weight: f64,
    #[serde(default = "one_f64")]
    convert_weight: f64,
    #[serde(default = "one_f64")]
    wait_weight: f64,
    #[serde(default)]
    token_cap: i64,
    /// The cap counts every frame of a token whatever its answer, so a token keeps the share of each answer it was typed
    /// with (`а4` kept 172 times and converted 17 stays about ten to one), where a cap per answer leaves both at the cap.
    #[serde(default)]
    token_cap_whole: bool,
    /// Whether the cap holds for words alone: one letter is no word to learn by heart, and how much oftener one is meant than its key in the other layout is what
    /// the frames have to tell (`А` opens a sentence far oftener than a Latin `F` stands in one).
    #[serde(default)]
    letters_uncapped: bool,
    /// The signs a question kept as typed is asked with once more, each a question of its own (`with_other_tails`).
    #[serde(default)]
    kept_tails: Vec<String>,
    #[serde(default)]
    captured: BTreeMap<String, Vec<[String; 2]>>,
}

const fn one_f64() -> f64 {
    1.0
}

/// Whether a captured question is of a head's class. Threads ask it side by side (`taken`).
pub type Question<'a> = &'a (dyn Fn(&ContextEvidence) -> bool + Sync);

/// The threads that ask which items a class takes, and the least items a thread is worth.
const TAKEN_MAX_THREADS: usize = 8;
const TAKEN_MIN_ITEMS: usize = 64;

/// Which of `items`, in their order, `takes` says yes to. A question of a head fitted onto a model is one that whole model has to
/// answer first, a third of a millisecond each: the head of cycle v113 is chosen its questions among a quarter of a million.
pub fn taken<T: Sync>(items: &[T], takes: &(dyn Fn(&T) -> bool + Sync)) -> Vec<bool> {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get).min(TAKEN_MAX_THREADS);
    let size = items.len().div_ceil(threads).max(TAKEN_MIN_ITEMS);
    let mut answers = vec![false; items.len()];
    std::thread::scope(|scope| {
        for (items, answers) in items.chunks(size).zip(answers.chunks_mut(size)) {
            scope.spawn(move || items.iter().zip(answers).for_each(|(item, answer)| *answer = takes(item)));
        }
    });
    answers
}

/// `captured_head_curriculum`: a head's frames of one split: the questions about tokens of its class.
pub fn captured_head_curriculum(tools: &Tools, split: &str, options: &Value, question: Question<'_>, category: &str) -> Result<Curriculum, String> {
    let parsed = <CapturedOptions as serde::Deserialize>::deserialize(options).map_err(|error| error.to_string())?;
    captured_head_frames(tools, split, &parsed, question, category, &|_, label| matches!(label, Keep | Convert).then_some((label, 1.0)))
}

/// What the head of clipped words is fitted on beside the options of every captured curriculum.
#[derive(serde::Deserialize)]
pub struct ClippedOptions {
    #[serde(flatten)]
    captured: CapturedOptions,
    /// Whether the two answers of a token weigh as texts write them (`natural_weights`).
    #[serde(default)]
    natural_shares: bool,
}

/// How many million words the two texts of the short-token table have: the technical one, right after a Russian word, and the
/// general one. A count is told by the million, and `NATURAL_ADDED` added to it, so that what no text writes has a share too.
const TECHNICAL_MILLIONS: f64 = 40.5;
const GENERAL_MILLIONS: f64 = 136.5;
const NATURAL_ADDED: f64 = 0.5;
/// The least and the most a frame is weighed by the share of its answer.
const NATURAL_BOUNDS: (f64, f64) = (0.1, 10.0);

/// The frames of the head of clipped words: the questions about tokens of its class, and where the recipe says so, each answer
/// of a token weighed as often as texts mean it.
pub fn clipped_curriculum(tools: &Tools, split: &str, options: &ClippedOptions, question: Question<'_>, category: &str) -> Result<Curriculum, String> {
    let (mut rows, report) = captured_head_frames(tools, split, &options.captured, question, category, &|_, label| matches!(label, Keep | Convert).then_some((label, 1.0)))?;
    if options.natural_shares {
        natural_weights(tools, &mut rows)?;
    }
    Ok((rows, report))
}

/// How often the word typed on the keys of a clipped token is the Latin one after a Russian word, of the two readings: by the
/// counts of the short-token table, those of technical and of general text alike. General text is counted for the token alone,
/// spelled as it is typed.
fn natural_share(tools: &Tools, original: &str, group: i64) -> Result<f64, String> {
    let table = tools.tables.short().map_err(|error| error.message)?;
    let (typed, read) = (pystr::casefold(original), pystr::casefold(&crate::physical::translated(original, group)?));
    let part = |count: u64, millions: f64| (count.to::<f64>() + NATURAL_ADDED) / millions;
    let after = |word: &str| part(table.alphabet(SHORT_AFTER_CYRILLIC).count(word), TECHNICAL_MILLIONS);
    let title = if pystr::isupper(pystr::slice(original, None, Some(1))) { table.alphabet(SHORT_TITLE).count(&typed) } else { 0 };
    let (latin, russian) = (after(&read), after(&typed) + part(table.alphabet(SHORT_SMALL).count(&typed) + title, GENERAL_MILLIONS));
    Ok(latin / (latin + russian))
}

/// Weighs each frame by how often texts mean its answer: the captured messages were picked by token, of each as many with the
/// Latin word (`ин` for `by`) as with the token itself, and a head that takes both for equally likely keeps the Latin words of
/// the commonest tokens. A frame weighs the square root of the share of its answer in texts (`natural_share`) over that among
/// the frames of its token; the whole ratio leaves the rarer answer nothing to teach (cycle v111).
fn natural_weights(tools: &Tools, rows: &mut [ActionRow]) -> Result<(), String> {
    let mut frames: BTreeMap<String, [f64; 2]> = BTreeMap::new();
    for row in rows.iter() {
        frames.entry(pystr::casefold(&row.original)).or_default()[usize::from(row.action == Convert)] += 1.0;
    }
    for row in rows {
        let latin = natural_share(tools, &row.original, row.group)?;
        let answers = frames[&pystr::casefold(&row.original)];
        let (converted, wanted) = (usize::from(row.action == Convert), if row.action == Convert { latin } else { 1.0 - latin });
        let framed = answers[converted] / (answers[0] + answers[1]);
        row.sample_weight *= (wanted / framed).sqrt().clamp(NATURAL_BOUNDS.0, NATURAL_BOUNDS.1);
    }
    Ok(())
}

/// What the head of a whole message is fitted on beside the options of every captured curriculum.
#[derive(serde::Deserialize)]
pub struct WholeOptions {
    #[serde(flatten)]
    captured: CapturedOptions,
    /// How many messages are typed in the other layout for one typed as meant, with the English layout on and with the Russian one: a person who writes Russian
    /// has the first on by mistake, and hardly ever means English with the second.
    other_layout_odds: [f64; 2],
}

/// The words said alone in the subtitles of either language (`alone_cyrillic`, `alone_latin`), in millions, how many times a word is written for what one time said
/// alone tells of a message, and the least a frame is weighed by.
const SAID_MILLIONS: [f64; 2] = [3.4, 1.4];
const WRITTEN_FOR_SAID: f64 = 100.0;
/// How often in a million messages a given letter is sent alone that no film says: an answer to a prompt, a command, a key pressed by mistake (`y`, `q`, `v` for a
/// paste). By the films alone `v` was `м`.
const ONE_LETTER_PRESSED: f64 = 1000.0;
const WHOLE_LEAST_WEIGHT: f64 = 0.02;

/// The frames of the head of a whole message. A token typed both ways weighs what either answer is worth in life: how often the one reading and the other are said
/// alone, or written, times the odds of the layout. `ye` was typed as meant in as many messages as for `ну`, which is said six hundred times as often, and
/// with each frame weighed alike the head left it in doubt. A reading typed that nobody says or writes is no word: `щьп` is `omg`, however
/// rarely that is said. One letter is typed as meant oftener than it is said (`ONE_LETTER_PRESSED`). A token never typed in the other layout, a rare word or a
/// scrap (`uf`), weighs one.
pub fn whole_curriculum(tools: &Tools, split: &str, options: &WholeOptions, question: Question<'_>, category: &str) -> Result<Curriculum, String> {
    let (mut rows, report) = captured_head_frames(tools, split, &options.captured, question, category, &|_, label| matches!(label, Keep | Convert).then_some((label, 1.0)))?;
    let table = tools.tables.short().map_err(|error| error.message)?;
    let share = |reading: &str, group: usize| {
        let word = pystr::casefold(reading.trim_end_matches(|character: char| !character.is_alphabetic()));
        let (alone, texts) = [(ALONE_LATIN, ["english", "latin"]), (ALONE_CYRILLIC, ["russian", "cyrillic"])][group];
        let written = texts.map(|alphabet| tools.count(alphabet, &word)).into_iter().max().unwrap_or(0);
        (table.alphabet(alone).count(&word).to::<f64>() + written.to::<f64>() / WRITTEN_FOR_SAID) / SAID_MILLIONS[group]
    };
    let mut converted: BTreeSet<(String, i64)> = BTreeSet::new();
    converted.extend(rows.iter().filter(|row| row.action == Convert).map(|row| (pystr::casefold(&row.original), row.group)));
    for row in rows.iter_mut().filter(|row| converted.contains(&(pystr::casefold(&row.original), row.group))) {
        let typed = row.group.to::<usize>();
        let read = crate::physical::translated(&row.original, row.group)?;
        let pressed = if row.original.chars().filter(|character| character.is_alphabetic()).count() == 1 { ONE_LETTER_PRESSED } else { 0.0 };
        let (other, meant) = (options.other_layout_odds[typed] * (share(&read, 1 - typed) + NATURAL_ADDED), share(&row.original, typed) + pressed);
        let other = other / (other + meant);
        row.sample_weight *= (if row.action == Convert { other } else { 1.0 - other }).max(WHOLE_LEAST_WEIGHT);
    }
    Ok((rows, report))
}

/// Whether a word of one letter with no sign after it waits for the next word, whatever was meant. At its space or on a
/// pause: typed in English letters, the other reading a Russian word of one letter (`c` is `с`), unless it is kept after
/// another letter and a comma (`a, b`, `letter_list`), the name it looks like at once. On a pause alone: a letter to be
/// converted, as likely the start of a word as a word (`п` of `api_id принадлежит`).
fn letter_waits(item: &ContextEvidence, label: ContextAction) -> bool {
    if item.after_origin != AfterOrigin::None || !item.literal_tail.is_empty() {
        return false;
    }
    let kept_in_list = label == Keep && pystr::split(&item.field.before).last().is_some_and(|word| features::letter_list(word) == "list");
    let russian_word = item.source_group == 0 && TRUSTED_SINGLE_LETTER_WORDS.contains(&pystr::casefold(&item.alternative).as_str());
    match item.trigger.as_str() {
        "pause" => label == Convert || (russian_word && !kept_in_list),
        "space" => russian_word && !kept_in_list,
        _ => false,
    }
}

/// Like `captured_head_curriculum`, also preserving explicit `wait` labels (for heads that defer at their own boundary,
/// such as the single-letter head `letter|`), and labelling so what `letter_waits` says.
pub fn captured_head_curriculum_with_wait(tools: &Tools, split: &str, options: &Value, question: Question<'_>, category: &str) -> Result<Curriculum, String> {
    let parsed = <CapturedOptions as serde::Deserialize>::deserialize(options).map_err(|error| error.to_string())?;
    captured_head_frames(tools, split, &parsed, question, category, &|item, label| {
        let label = if letter_waits(item, label) { Wait } else { label };
        (label != Suggest).then_some((label, 1.0))
    })
}

/// Whether the first word of a field with nothing after it waits for the next one, whatever was meant: a word too short to
/// tell by itself, or one both of whose readings are words (`Ешь`, the keys of `Tim`), as the corpus labels such a word.
fn opening_waits(tools: &Tools, item: &ContextEvidence) -> bool {
    let plausible = |text: &str, group: i64| tools.plausible_reading(text, group);
    item.literal_tail.is_empty()
        && !has_word(&item.field.before)
        && !has_word(&item.field.after)
        && (tools.deferred_isolated(&item.original, &item.alternative, item.source_group) || (plausible(&item.original, item.source_group) && plausible(&item.alternative, 1 - item.source_group)))
}

/// What the second look is fitted on beside the options of every captured curriculum.
#[derive(serde::Deserialize)]
pub struct SecondOptions {
    #[serde(flatten)]
    captured: CapturedOptions,
    /// The share of the questions the model it is fitted onto settles already that are framed, and that of its conversions
    /// among them, a tenth as many.
    settled_share: f64,
    settled_convert_share: f64,
    /// The weight of a converted frame of DEVELOPMENT, the frames that choose each fit's epoch, where it is not that of TRAIN.
    /// The weight of TRAIN moves where the head settles between converting and keeping; weighed so, the frames that judge it
    /// chose the fifth to ninth epoch of twelve, before the head had learned the Russian words typed in the other layout on the
    /// keys of signs (`dt,` for `веб` in a Russian sentence stayed). With each answer weighed alike they choose the twelfth, and
    /// of the words of ordinary text typed in the other layout the head leaves 1046 in 12 403 instead of 1160 (cycle v106).
    #[serde(default)]
    development_convert_weight: Option<f64>,
    /// How many times its share a settled question of TRAIN weighs (1 where the recipe names none). The loss of an answer the
    /// model under the head gives rightly and by far is next to nothing until the head brings it near the threshold, and the
    /// head took about ten from such answers both ways: `dt,` for `веб` in a Russian sentence, +15.6 under it, came to +5.2
    /// and stayed as typed, and `об` typed right came near a conversion in the captured questions.
    /// Weighed three times their share, the words of ordinary text typed right that the head turns go from 40 to 28 in
    /// 12 403 and those typed in the other layout that it leaves from 1000 to 958; twice or five times, both are worse
    /// (cycle v106). The frames of DEVELOPMENT weigh their share alone.
    #[serde(default)]
    settled_weight: Option<f64>,
}

/// The frames of the second look (`second_question`): the questions of its class that no head answers alone beside the model
/// it is fitted onto and that model does not convert (`ContextModel::second_lean_fitted_onto`). Of those that model answers rightly and by far (`SETTLED_CONVERT_LEAN`, `SETTLED_KEEP_LEAN`,
/// `SETTLED_PROBABILITY`), a share is drawn by digest (`settled_share`, `settled_convert_share`) and weighs for those left
/// out: they teach that the answer stands. With the weight of the share alone the head had mostly the hard words to learn
/// from and grew wary of the plain ones: of the words of ordinary text typed in the other layout it left 1264 in 12 403
/// where, weighed so, it leaves 904, and turned 49 typed right against 41 (cycle v106). The first word of a field waits where
/// `opening_waits` says: without these frames the head turned `Ешь`, `Руку` and `Ищи` into `Tim`, `Here` and `Bob`, which the
/// model under it had left for the next word.
pub fn second_curriculum(tools: &Tools, split: &str, options: &SecondOptions, category: &str) -> Result<Curriculum, String> {
    let model = tools.fitted_onto.as_ref().ok_or("the second look is fitted onto a frozen model")?;
    let asked = |item: &ContextEvidence| {
        // A question no engine asks any more has no features.
        // Nor one the model under the second look converts, which it is not asked (`ContextModel::second_lean_fitted_onto`).
        framed_question(item).is_some_and(|item| model.second_lean_fitted_onto(&item).is_ok_and(|lean| lean.is_some()))
    };
    let mut captured = options.captured.clone();
    if let (DEVELOPMENT, Some(weight)) = (split, options.development_convert_weight) {
        captured.convert_weight = weight;
    }
    let settled_weight = if split == DEVELOPMENT { 1.0 } else { options.settled_weight.unwrap_or(1.0) };
    captured_head_frames(tools, split, &captured, &asked, category, &|item, label| {
        let label = match label {
            Keep | Convert if !opening_waits(tools, item) => label,
            Keep | Convert if matches!(item.trigger.as_str(), "enter" | "tab" | "punctuation") => Suggest,
            Keep | Convert => Wait,
            Wait | Suggest => return None,
        };
        let answer = model.predict(&framed_question(item).expect("a question asked")).probabilities;
        let lean = (answer[1] / answer[0].max(f64::MIN_POSITIVE)).ln();
        let settled = match label {
            Convert => lean >= SETTLED_CONVERT_LEAN,
            Keep => lean <= SETTLED_KEEP_LEAN,
            Wait => answer[2] >= SETTLED_PROBABILITY,
            Suggest => answer[3] >= SETTLED_PROBABILITY,
        };
        let place = || [item.original.as_str(), &item.trigger, &item.literal_tail, &item.field.before, &item.field.after, item.after_origin.as_str()].join("\n");
        if !settled {
            return Some((label, 1.0));
        }
        let share = if label == Convert { options.settled_convert_share } else { options.settled_share };
        (variant_choice(&place(), "settled", SETTLED_DRAWS).to::<f64>() < share * SETTLED_DRAWS.to::<f64>()).then(|| (label, share.recip() * settled_weight))
    })
}

/// A captured question as its frame asks it: the other reading is that of the keys, which the engine's may not be, and the
/// boundary one the trainer names; None where the keys have no other reading.
fn framed_question(item: &ContextEvidence) -> Option<ContextEvidence> {
    let alternative = crate::physical::translated(&item.original, item.source_group).ok()?;
    Some(ContextEvidence { alternative, after_origin: framed_origin(item), trigger: static_trigger(&item.trigger).to_owned(), ..item.clone() })
}

/// Whether a captured question is one the head of an own class whose prefix is given answers (`own_class`): one of its class,
/// as its frame asks it, that the model the head is fitted onto puts to it (`ContextModel::leaning_fitted_onto`), every one
/// where it is fitted onto none. A question no engine asks any more has no features, and is not.
pub fn own_class_asked(tools: &Tools, item: &ContextEvidence, prefix: &str) -> bool {
    framed_question(item).is_some_and(|item| {
        features::own_class(&item, &tools.tables).is_ok_and(|class| class == Some(prefix))
            && tools.fitted_onto.as_ref().is_none_or(|model| model.leaning_fitted_onto(&item).is_ok_and(|lean| lean.is_some()))
    })
}

/// Whether a captured question is one the head that speaks last whose prefix is given answers (`last_class`): one of its class, as its
/// frame asks it, that all of the model the head is fitted onto leaves, or converts where a rule would refuse it
/// (`ContextModel::last_lean_fitted_onto`), every one of its class where it is fitted onto none. Of the head that takes a conversion back,
/// one that model converts (`take_back_question`).
pub fn last_asked(tools: &Tools, item: &ContextEvidence, prefix: &str) -> bool {
    framed_question(item).is_some_and(|item| {
        let of_its_class = if prefix == TAKE_BACK_FEATURE_PREFIX {
            features::take_back_question(&item)
        } else if prefix == SLIP_BACK_FEATURE_PREFIX {
            features::slip_back_question(&item)
        } else if prefix == WHOLE_FEATURE_PREFIX {
            features::whole_question(&item, &tools.tables) == Ok(true)
        } else {
            features::last_class(&item.original, &item.alternative, item.source_group, [&item.field.before, &item.field.after], &tools.tables) == Some(prefix)
        };
        of_its_class && tools.fitted_onto.as_ref().is_none_or(|model| model.last_lean_fitted_onto(&item, prefix).is_ok_and(|lean| lean.is_some()))
    })
}

/// The origin of the word after a captured one as its frame names it: of a word longer than the engine holds for its next one,
/// the text after it was there before.
fn framed_origin(item: &ContextEvidence) -> AfterOrigin {
    if item.after_origin == AfterOrigin::PlannedNextConversion && pystr::len(&item.original) > PLANNED_CONTEXT_WORD_MAX_CHARACTERS { AfterOrigin::Field } else { item.after_origin }
}

/// A captured question, and where a sign ended a word kept as typed, the same word asked at a pause with each of `tails` typed
/// after it, as `question` takes it. The texts write a name before a question mark, hardly before a slash or an at sign, while
/// the Russian words typed in the other layout end with the keys of all of them (`/` is the full stop): the head of the
/// sign-tail class, fitted on the texts as they are, turned `CCF/` and `HCE@` beside `Kinnear?` it kept (cycle v112).
fn with_other_tails(item: ContextEvidence, label: usize, tails: &[String], question: Question<'_>) -> Vec<(ContextEvidence, usize)> {
    let mut asked = Vec::new();
    if ACTIONS[label] == Keep && matches!(item.trigger.as_str(), "punctuation") {
        let paused = |tail: &String| ContextEvidence { trigger: "pause".to_owned(), literal_tail: tail.clone(), boundary_text: String::new(), ..item.clone() };
        asked.extend(tails.iter().map(paused).filter(question).map(|item| (item, label)));
    }
    asked.push((item, label));
    asked
}

/// A captured curriculum: the questions `question` takes, each framed with the action `answer` gives its label and weighing
/// for as many questions as it says, or left out where that gives none. The questions of a file weigh as its manifest says (`CapturedSource::weight`): files hold
/// slips made in every sentence beside sentences typed as meant, and no text has as many of the first.
#[expect(clippy::float_cmp, reason = "the exact double is the meaning here, as it is in the Python this was checked against")]
fn captured_head_frames(
    tools: &Tools, split: &str, options: &CapturedOptions, question: Question<'_>, category: &str,
    answer: &dyn Fn(&ContextEvidence, ContextAction) -> Option<(ContextAction, f64)>,
) -> Result<Curriculum, String> {
    let named: Vec<(String, String)> = options
        .captured
        .get(split)
        .map_or_default(|items| items.iter().map(|pair| (pair[0].clone(), pair[1].clone())).collect());
    if named.is_empty() {
        return Ok((Vec::new(), json!({"frames": 0, "scope": "not used"})));
    }
    let weight = options.sample_weight;
    let convert_weight = options.convert_weight;
    let wait_weight = options.wait_weight;
    let token_cap = options.token_cap;
    let mut rows = Vec::new();
    let mut counts = Counts::default();
    for (manifest, name) in &named {
        let sources = captured_sources(&manifest_of(&tools.root, manifest))?;
        let source = sources.iter().find(|item| file_name(&item.path) == *name).ok_or_else(|| format!("no captured file {name}"))?;
        let captured = questions(tools, source)?;
        let taken = taken(&captured, &|(item, _)| question(item));
        let asked = captured.into_iter().zip(taken).filter_map(|(row, taken)| taken.then_some(row));
        for (item, label) in asked.flat_map(|(item, label)| with_other_tails(item, label, &options.kept_tails, question)) {
            let Some((action, stands_for)) = answer(&item, ACTIONS[label]) else { continue };
            let origin = framed_origin(&item);
            if origin == AfterOrigin::KeptNextWord && !features::kept_context_reachable(&item.original, &item.trigger, &item.boundary_text, &item.field.after) {
                // A next word kept as typed that the engine passes no further: no such question is asked.
                counts.add("skipped_unreachable_kept");
                continue;
            }
            if origin == AfterOrigin::PlannedNextConversion && word_at_start(pystr::lstrip(&item.field.after)).is_none() {
                counts.add("skipped_planned_without_word");
                continue;
            }
            // The left context's origin joins the key only where it is a hypothesis, and a second question about a word the
            // engine converted is keyed apart from the first about the same word in the same text, which is framed as a
            // word that waits for the next.
            let kind = if item.revisit { format!("{category} revisit") } else { category.to_owned() };
            let mut key = vec![
                json!(kind), json!(name), json!(item.original), json!(item.source_group), json!(item.trigger), json!(item.literal_tail), json!(item.boundary_text),
                json!(origin.as_str()), json!(item.field.before), json!(item.field.after), json!(item.field.role.as_str()),
            ];
            if item.before_origin != BeforeOrigin::Field {
                key.push(json!(item.before_origin.as_str()));
            }
            let identifier = format!("{category}:{}", hex(&canonical_digest(&Value::Array(key))));
            let application = APPLICATIONS[variant_choice(&identifier, "application", APPLICATIONS.len())];
            let field = field_of(application, "captured", &item.field.before, &item.field.after, item.field.role);
            counts.add(format!("{name}:{}", action.as_str()));
            let factor = match action {
                Convert => convert_weight,
                Wait | Suggest => wait_weight,
                Keep => 1.0,
            };
            let mass = weight * source.weight * factor * stands_for;
            let mut row = ActionRow::new(identifier, item.original.as_str(), item.source_group, field, static_trigger(&item.trigger), action, category, item.boundary_text.as_str()).weighing(mass).originating(origin);
            row.literal_tail.clone_from(&item.literal_tail);
            row.before_origin = item.before_origin;
            row.revisit = item.revisit;
            rows.push(row);
        }
    }
    let total = rows.len();
    if token_cap != 0 {
        // At most token_cap frames of one token with one answer, or of one token with token_cap_whole, in the order of their
        // identifiers.
        let mut taken: BTreeMap<(String, &'static str), i64> = BTreeMap::new();
        rows.sort_by(|a, b| a.identifier.cmp(&b.identifier));
        rows.retain(|row| {
            let answer = if options.token_cap_whole { "" } else { row.action.as_str() };
            // A name the letters-and-digits head reads apart is a token of its own: counted with `А4`, which texts write
            // far more often, `а4` kept one or two of its 68 frames of cycle v100.
            let token = if features::capital_name(&row.original) { row.original.clone() } else { pystr::casefold(&row.original) };
            if options.letters_uncapped && token.chars().filter(|&character| crate::rows::is_alpha(character)).count() == 1 {
                return true;
            }
            let count = taken.entry((token, answer)).or_insert(0);
            *count += 1;
            *count <= token_cap
        });
        // The frames of each answer the cap leaves: a recipe's convert_weight weighs the converted ones of TRAIN against
        // the kept ones counted here, the names read apart counted apart.
        for row in &rows {
            let apart = if features::capital_name(&row.original) { "capital:" } else { "" };
            counts.add(format!("after_cap:{apart}{}", row.action.as_str()));
        }
    }
    let mut report = json!({"frames": rows.len(), "by_file": counts.report(), "sample_weight": weight});
    if token_cap != 0 {
        report["capped"] = json!(total - rows.len());
        report["token_cap"] = json!(token_cap);
    }
    if convert_weight != 1.0 {
        report["convert_weight"] = json!(convert_weight);
    }
    Ok((rows, report))
}

/// `any cyrillic` of `natural_anchors`.
#[must_use]
pub fn group_of_word(text: &str) -> i64 {
    i64::from(cyrillic_any(text))
}
