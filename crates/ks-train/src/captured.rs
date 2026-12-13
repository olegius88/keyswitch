//! The questions the engine asked while public text was typed the way a person types it (`tools/mixed_typing.py capture`),
//! pinned by SHA-256 in their manifests, and the curricula read from them.
use ks_cast::To as _;
use crate::corpus::{checksum, read_json};
use crate::curricula::{Counts, Curriculum, curated};
use crate::physical::{hex, variant_choice};
use crate::rows::{ActionRow, APPLICATIONS, cyrillic_letter, field_of, has_word, word_at_start};
use crate::tools::{Options, Tools};
use ks_backend::FieldRole;
use ks_context::context_action_features as features;
use ks_context::context_model::{ACTIONS, AfterOrigin, BeforeOrigin, ContextAction, ContextEvidence};
use ks_lang::short_words::TRUSTED_SINGLE_LETTER_WORDS;
use ks_text::pystr;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use ContextAction::{Convert, Keep, Suggest, Wait};

const PLANNED_CONTEXT_WORD_MAX_CHARACTERS: usize = 3;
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
    for (item, label) in captured_rows(source)? {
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
        let mut origin = item.after_origin;
        if origin == AfterOrigin::PlannedNextConversion && pystr::len(&item.original) > PLANNED_CONTEXT_WORD_MAX_CHARACTERS {
            origin = AfterOrigin::Field;
        }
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

#[derive(serde::Deserialize)]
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
    #[serde(default)]
    captured: BTreeMap<String, Vec<[String; 2]>>,
}

const fn one_f64() -> f64 {
    1.0
}

/// `captured_head_curriculum`: a head's frames of one split: the questions about tokens of its class.
pub fn captured_head_curriculum(tools: &Tools, split: &str, options: &Value, question: &dyn Fn(&ContextEvidence) -> bool, category: &str) -> Result<Curriculum, String> {
    let parsed = <CapturedOptions as serde::Deserialize>::deserialize(options).map_err(|error| error.to_string())?;
    captured_head_frames(tools, split, &parsed, question, category, false)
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
pub fn captured_head_curriculum_with_wait(tools: &Tools, split: &str, options: &Value, question: &dyn Fn(&ContextEvidence) -> bool, category: &str) -> Result<Curriculum, String> {
    let parsed = <CapturedOptions as serde::Deserialize>::deserialize(options).map_err(|error| error.to_string())?;
    captured_head_frames(tools, split, &parsed, question, category, true)
}

#[expect(clippy::float_cmp, reason = "the exact double is the meaning here, as it is in the Python this was checked against")]
fn captured_head_frames(tools: &Tools, split: &str, options: &CapturedOptions, question: &dyn Fn(&ContextEvidence) -> bool, category: &str, allow_wait: bool) -> Result<Curriculum, String> {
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
        let sources = captured_sources(&tools.root.join(manifest))?;
        let source = sources.iter().find(|item| file_name(&item.path) == *name).ok_or_else(|| format!("no captured file {name}"))?;
        for (item, label) in captured_rows(source)? {
            let action = if allow_wait && letter_waits(&item, ACTIONS[label]) { Wait } else { ACTIONS[label] };
            let allowed = matches!(action, Keep | Convert) || (allow_wait && action == Wait);
            if !allowed || !question(&item) {
                continue;
            }
            let mut origin = item.after_origin;
            if origin == AfterOrigin::PlannedNextConversion && pystr::len(&item.original) > PLANNED_CONTEXT_WORD_MAX_CHARACTERS {
                origin = AfterOrigin::Field;
            }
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
                Wait => wait_weight,
                Keep | Suggest => 1.0,
            };
            let mass = weight * factor;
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
