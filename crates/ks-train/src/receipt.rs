//! The public aggregate evidence of an accepted pair and its verification (`verify_context_action_model`): every count
//! recomputed from the private cases of the sealed test before it is published, every gate recomputed from the counts.
use ks_cast::To as _;
use crate::artifact::{tree_of, typed};
use crate::corpus::{checksum, read_json};
use crate::evaluate::{
    EARLY_KIND, Earliness, EvaluationRequest, FALSE_EARLY_ALLOWANCE, FIRST_PLANS_VERSION, INSTALLED, INSTALLED_GATES_VERSION, PROFILES, PROTOCOLS, SEQUENCE_PROTOCOL_VERSION, SWITCH_KEY_HISTOGRAM_KEYS,
    SWITCH_KEY_HISTOGRAM_LATER, against_installed, earliness, earliness_by_layout, early_switches, evaluation_identity, protocol_set, validate_candidate_seal, validate_prefix_seal,
};
use crate::fit::readable;
use crate::physical::hex_digest;
use crate::sequence_report::{
    ByLayout, ByPair, Case, FirstGates, InstalledGates, PairCounts, Profile, Profiles, PublicEarlyOff, PublicFirst, PublicProfile, PublicProfiles, PublicTest, Report, ReportHead, protocol_version,
};
use ks_context::VersionedPrefixModel;
use ks_context::context_model::ContextModel;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

const OUTSIDE_LONE_WORD: &str = "outside_lone_word";
const DEVCHAT: &str = "devchat_test";
const TEST_SPLIT: &str = "test";
const REJECTED_ARTIFACT: &str = "55f0d735de8751f3f414d569b6e1eb2bbb294303d8fe01f2fde66c3fadecfeb1";
const BASELINE: &str = "model/context_v3/baseline-context-v1.json";
const PREFIX_BASELINE: &str = "model/prefix_v2/baseline-prefix-v1.json";
const RECIPE: &str = "model/context_v3/recipe.json";
const COUNTS: [&str; 11] = ["rows", "initially_correct", "initially_wrong", "preserved_correct", "exactly_restored", "correct_text_corruptions", "length_mismatches", "injections", "execution_errors", "correction_layout_mismatches", "final_layout_mismatches"];
const CALIBRATION: [&str; 5] = ["rows", "convert_rows", "converted_correctly", "false_conversions", "conversion_recall"];
const SEQUENCE_DOCUMENT_CAP_PER_GROUP: i64 = 512;
const SEQUENCE_MAXIMUM_SELECTED_ROWS: i64 = 3 * SEQUENCE_DOCUMENT_CAP_PER_GROUP;
const MINIMUM_SEQUENCE_DOCUMENTS_PER_GROUP: i64 = 32;
const DEVCHAT_MIN_NET_MARGIN: i64 = 1;
const RECEIPT_FIELDS: [&str; 29] = [
    "schema_version", "feature_version", "model_version", "conversion_threshold", "artifact_sha256", "weights_sha256", "baseline_path", "baseline_sha256", "recipe_path", "recipe_sha256",
    "candidate_seal_sha256", "full_test_report_sha256", "corpus_manifest_sha256", "provenance", "calibration", "test", "gate_policy", "protocol", "scope", "quality_gates_passed",
    "prefix_model_version", "prefix_feature_version", "prefix_conversion_threshold", "prefix_artifact_sha256", "prefix_weights_sha256", "prefix_candidate_seal_sha256", "prefix_baseline_path",
    "prefix_baseline_sha256", "devchat_test",
];
/// The fields of a receipt's test block, by the protocol version that wrote it: a test of version 5 also says how many
/// rows had no first plans and which installed pair was the reference.
const TEST_FIELDS: [&str; 5] = ["documents", "selected_rows", "trimmed_rows", "unsupported_rows", "profiles"];
const TEST_FIELDS_WITH_FIRST_PLANS: [&str; 7] = ["documents", "selected_rows", "trimmed_rows", "unsupported_rows", "first_ineligible_rows", "installed_reference", "profiles"];
const DEVCHAT_SIGNIFICANCE: f64 = 0.05;
const MODES: [&str; 4] = ["correct", "forget_ru", "forget_en", "start_wrong"];
const RESTORING_MODES: [&str; 3] = ["forget_ru", "forget_en", "start_wrong"];

/// What a case was typed from, which every block that holds a case of the plan must agree on: the document and its layout,
/// the text expected, what the window lost at each end, the layout the text ends in and, for a first plan, the letters of
/// the word it opens with.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Inputs {
    document: String,
    group: Option<i64>,
    expected: String,
    trimmed_left: i64,
    trimmed_right: i64,
    intended: i64,
    letters: Option<usize>,
}

/// What a report says of the rows without first plans, and nothing else of it.
#[derive(Deserialize)]
struct Ineligible {
    selection: IneligibleRows,
}

#[derive(Deserialize)]
struct IneligibleRows {
    first_ineligible: Vec<String>,
}

/// What the identity of an evaluation says of the candidate pair's prefix model, and nothing else of it.
#[derive(Deserialize)]
struct PrefixOfIdentity {
    prefix_candidate_sha256: String,
}

fn fields_exact(value: &Value, label: &str, fields: &[&str]) -> Result<(), String> {
    let table = value.as_object().ok_or_else(|| format!("invalid object: {label}"))?;
    if table.len() != fields.len() || fields.iter().any(|name| !table.contains_key(*name)) {
        return Err(format!("missing or extra fields: {label}"));
    }
    Ok(())
}

fn count(value: &Value, label: &str) -> Result<i64, String> {
    natural(value.as_i64(), label)
}

/// A count a record states: a number of no less than nothing.
fn natural(value: Option<i64>, label: &str) -> Result<i64, String> {
    value.filter(|number| *number >= 0).ok_or_else(|| format!("invalid count: {label}"))
}

fn sha(value: &Value) -> Result<&str, String> {
    sha_text(value.as_str().unwrap_or_default())
}

/// A SHA-256 digest as the lower-case hexadecimal text of its 32 bytes.
fn sha_text(text: &str) -> Result<&str, String> {
    Some(text).filter(|text| text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))).ok_or_else(|| "invalid SHA256".to_owned())
}

#[expect(clippy::float_cmp, reason = "the exact double is the meaning here, as it is in the Python this was checked against")]
fn calibration_counts(row: &Value, policy: &Value) -> Result<(), String> {
    let number = |name: &str| count(&row[name], name);
    let (rows, possible, right, wrong) = (number("rows")?, number("convert_rows")?, number("converted_correctly")?, number("false_conversions")?);
    let recall = row["conversion_recall"].as_f64().filter(|value| value.is_finite()).ok_or("calibration gate failed")?;
    if possible <= 0
        || possible > rows
        || right > possible
        || recall != right.to::<f64>() / possible.to::<f64>()
        || wrong > right
        || right - wrong < policy["minimum_calibration_net_benefit"].as_i64().unwrap_or(1)
        || recall < policy["minimum_calibration_conversion_recall"].as_f64().unwrap_or(0.0)
    {
        return Err("calibration gate failed".to_owned());
    }
    Ok(())
}

fn validate_calibration_block(block: &Value, label: &str, policy: &Value) -> Result<(), String> {
    calibration_counts(block, policy)?;
    let profiles = &block["by_profile"];
    fields_exact(profiles, label, &PROFILES)?;
    for name in PROFILES {
        calibration_counts(&profiles[name], policy)?;
    }
    for name in ["rows", "convert_rows", "converted_correctly", "false_conversions"] {
        let sum: i64 = PROFILES.iter().map(|profile| profiles[*profile][name].as_i64().unwrap_or(0)).sum();
        if block[name].as_i64() != Some(sum) {
            return Err(format!("{label} aggregate mismatch"));
        }
    }
    Ok(())
}

fn public_calibration_block(block: &Value) -> Value {
    let mut public = Map::new();
    for name in CALIBRATION {
        public.insert(name.to_owned(), block[name].clone());
    }
    let mut profiles = Map::new();
    for profile in PROFILES {
        let mut row = Map::new();
        for name in CALIBRATION {
            row.insert(name.to_owned(), block["by_profile"][profile][name].clone());
        }
        profiles.insert(profile.to_owned(), Value::Object(row));
    }
    public.insert("by_profile".to_owned(), Value::Object(profiles));
    Value::Object(public)
}

fn sequence_counts(value: &Value, documents: &BTreeMap<String, i64>) -> Result<BTreeMap<&'static str, i64>, String> {
    let wrong = documents["0"] + documents["1"];
    plan_counts(value, wrong, wrong + documents["None"])
}

/// The counts of a pair's replay of `wrong` wrong plans and `correct` correct ones, checked against each other.
fn plan_counts(value: &Value, wrong: i64, correct: i64) -> Result<BTreeMap<&'static str, i64>, String> {
    fields_exact(value, "sequence counts", &COUNTS)?;
    let mut counts = BTreeMap::new();
    for name in COUNTS {
        counts.insert(name, count(&value[name], name)?);
    }
    held_together(counts, wrong, correct)
}

/// The same for the counts of a record that was read as its type.
fn typed_plan_counts(counts: &PairCounts, wrong: i64, correct: i64) -> Result<BTreeMap<&'static str, i64>, String> {
    let named = counts.entries().into_iter().map(|(name, number)| Ok((name, natural(Some(number), name)?))).collect::<Result<_, String>>()?;
    held_together(named, wrong, correct)
}

/// A pair's counts of `wrong` wrong plans and `correct` correct ones, checked against each other.
fn held_together(counts: BTreeMap<&'static str, i64>, wrong: i64, correct: i64) -> Result<BTreeMap<&'static str, i64>, String> {
    if counts["rows"] != wrong + correct
        || counts["initially_correct"] != correct
        || counts["initially_wrong"] != wrong
        || counts["exactly_restored"] > wrong
        || counts["exactly_restored"] > counts["injections"]
        || counts["preserved_correct"] + counts["correct_text_corruptions"] != correct
        || ["length_mismatches", "execution_errors", "final_layout_mismatches"].iter().any(|key| counts[key] > counts["rows"])
        || counts["correction_layout_mismatches"] > counts["injections"]
    {
        return Err("inconsistent sequence counts".to_owned());
    }
    Ok(counts)
}

fn validate_gated_block(block: &Value, documents: &BTreeMap<String, i64>) -> Result<(), String> {
    let candidate = sequence_counts(&block["counts"]["candidate"], documents)?;
    let baseline = sequence_counts(&block["counts"]["baseline"], documents)?;
    let gates = json!({
        "correct_text_preserved": candidate["correct_text_corruptions"] <= baseline["correct_text_corruptions"],
        "length_preserved": candidate["length_mismatches"] == 0,
        "net_restorations_at_least_baseline": candidate["exactly_restored"] - candidate["correct_text_corruptions"] >= baseline["exactly_restored"] - baseline["correct_text_corruptions"],
        "enough_documents_us": documents["0"] >= MINIMUM_SEQUENCE_DOCUMENTS_PER_GROUP,
        "enough_documents_ru": documents["1"] >= MINIMUM_SEQUENCE_DOCUMENTS_PER_GROUP,
        "execution_succeeded": candidate["execution_errors"] == 0 && baseline["execution_errors"] == 0,
        "correction_layouts_match": candidate["correction_layout_mismatches"] == 0,
    });
    if !gates.as_object().is_some_and(|table| table.values().all(|value| value == &json!(true))) || block["gates"] != gates {
        return Err("sequence gates failed or contradicted by counts".to_owned());
    }
    Ok(())
}

/// The test of a receipt, checked by the version of the protocol it was made by; `prefix_sha256` is the digest of the
/// pair's prefix model, as the receipt names it.
fn validate_test(test: &Value, version: i64, prefix_sha256: &str) -> Result<(), String> {
    let first_plans = version >= FIRST_PLANS_VERSION;
    fields_exact(test, "test", if first_plans { &TEST_FIELDS_WITH_FIRST_PLANS } else { &TEST_FIELDS })?;
    // What protocol 5 adds to a test, read as its type: the rows without first plans, the installed reference and the first
    // plans of each profile.
    let added: Option<PublicTest> = if first_plans { Some(typed(test).map_err(|error| format!("invalid receipt test: {error}"))?) } else { None };
    let mut documents = BTreeMap::new();
    for name in ["0", "1", "None"] {
        documents.insert(name.to_owned(), count(&test["documents"][name], "documents")?);
    }
    let selected = count(&test["selected_rows"], "selected_rows")?;
    let ineligible = added.as_ref().map_or(Ok(0), |added| natural(added.first_ineligible_rows, "first_ineligible_rows"))?;
    let typed_words = documents["0"] + documents["1"];
    if documents.values().any(|value| *value > SEQUENCE_DOCUMENT_CAP_PER_GROUP)
        || selected > SEQUENCE_MAXIMUM_SELECTED_ROWS
        || selected != documents.values().sum::<i64>() + count(&test["unsupported_rows"], "unsupported_rows")?
        || count(&test["trimmed_rows"], "trimmed_rows")? > selected
        || ineligible > typed_words
    {
        return Err("inconsistent sequence selection".to_owned());
    }
    // From protocol 6 the candidate pair is held to the installed pair the test names; whether its prefix model is that
    // pair's is read from the two digests.
    let reference = added.as_ref().and_then(|added| added.installed_reference.as_ref());
    if let Some(reference) = reference {
        sha_text(&reference.context_sha256)?;
        sha_text(&reference.prefix_sha256)?;
    }
    let prefix_is_installed = (version >= INSTALLED_GATES_VERSION).then(|| reference.is_some_and(|pair| pair.prefix_sha256 == prefix_sha256));
    fields_exact(&test["profiles"], "test profiles", &PROFILES)?;
    for name in PROFILES {
        let profile = &test["profiles"][name];
        validate_gated_block(profile, &documents)?;
        validate_gated_block(&profile["early_off"], &documents)?;
        if let Some(added) = &added {
            let first = added.profiles.named(name).and_then(|profile| profile.first.as_ref()).ok_or("missing or extra fields: test profile")?;
            validate_first_block(first, typed_words - ineligible, documents.values().sum())?;
            validate_against_installed(first, prefix_is_installed)?;
        }
    }
    Ok(())
}

/// The numbers of a pair's earliness, in the order they are declared: those of the wrong and the correct first plans, then
/// the four of the correct protocol-4 plans.
fn earliness_scalars(early: &Earliness) -> [i64; 18] {
    let (first, sequence) = (&early.correct_first_plans, &early.correct_sequence_plans);
    [
        early.inside_word,
        early.last_letter,
        early.boundary_key,
        early.later,
        early.never,
        early.first_word_correct,
        early.started_right_ended_wrong,
        early.switch_key_sum,
        early.switch_key_rows,
        first.false_early,
        first.false_early_on_focus,
        first.false_early_flicker,
        first.false_early_corrupted,
        first.early_returns,
        sequence.false_early,
        sequence.false_early_flicker,
        sequence.false_early_corrupted,
        sequence.early_returns,
    ]
}

/// How many of `earliness_scalars` count the protocol-4 plans: the last ones.
const SEQUENCE_SCALARS: usize = 4;

/// Whether a pair's earliness by layout adds up to its earliness: every first plan is of one layout or the other, so the
/// numbers, the bins and the kinds of the first plans are the sums; a protocol-4 row may have no layout, so those of the
/// protocol-4 plans are at most the pair's.
fn layouts_add_up(whole: &Earliness, parts: &ByLayout<Earliness>) -> bool {
    let (us, ru, all) = (earliness_scalars(&parts.us), earliness_scalars(&parts.ru), earliness_scalars(whole));
    // The numbers of a receipt are whatever its file says: the sums saturate, so that no number stops the check short of
    // its answer.
    let tables = |table: fn(&Earliness) -> &BTreeMap<String, i64>| {
        let mut sum = table(&parts.us).clone();
        for (name, rows) in table(&parts.ru) {
            let entry = sum.entry(name.clone()).or_insert(0);
            *entry = entry.saturating_add(*rows);
        }
        table(&parts.us).values().chain(table(&parts.ru).values()).all(|rows| *rows >= 0) && sum == *table(whole)
    };
    let opening = all.len() - SEQUENCE_SCALARS;
    us.iter().chain(&ru).all(|number| *number >= 0)
        && (0..opening).all(|index| us[index].saturating_add(ru[index]) == all[index])
        && (opening..all.len()).all(|index| us[index].saturating_add(ru[index]) <= all[index])
        && tables(|early| &early.switch_key_histogram)
        && tables(|early| &early.first_correction_kinds)
}

/// What protocol 6 adds to the first plans of a profile, held to what the block already states: each pair's earliness by
/// layout adds up to its earliness; the early switches of the candidate pair and of the installed pair are those their
/// earliness counts; the gates are recomputed from them and all hold. `prefix_is_installed` is whether the pair's prefix
/// model is the installed pair's, by the digests the receipt names; None for a receipt of protocol 5, which holds neither
/// block.
fn validate_against_installed(block: &PublicFirst, prefix_is_installed: Option<bool>) -> Result<(), String> {
    const FIELDS: &str = "missing or extra fields: first plans";
    let Some(prefix_is_installed) = prefix_is_installed else {
        return if block.earliness_by_layout.is_none() && block.against_installed.is_none() { Ok(()) } else { Err(FIELDS.to_owned()) };
    };
    let (Some(by_layout), Some(against)) = (&block.earliness_by_layout, &block.against_installed) else { return Err(FIELDS.to_owned()) };
    if block.earliness.each().into_iter().zip(by_layout.each()).any(|((_, whole), (_, parts))| !layouts_add_up(whole, parts)) {
        return Err("inconsistent first-plan earliness by layout".to_owned());
    }
    for (early, switches) in [(&block.earliness.candidate, &against.candidate), (&block.earliness.installed, &against.installed)] {
        let (first, sequence) = (&early.correct_first_plans, &early.correct_sequence_plans);
        if switches.inside_word != early.inside_word
            || switches.early_by_key < 0
            || switches.early_by_key > early.first_correction_kinds.get(EARLY_KIND).copied().unwrap_or(0)
            || switches.false_early != first.false_early + sequence.false_early
            || switches.false_early_left != first.false_early_corrupted + sequence.false_early_corrupted
        {
            return Err("inconsistent early switches".to_owned());
        }
    }
    let gates = InstalledGates::of(&against.candidate, &against.installed, prefix_is_installed, FALSE_EARLY_ALLOWANCE);
    if against.prefix_is_installed != prefix_is_installed || !gates.all_held() || against.gates != gates {
        return Err("installed-pair gates failed or contradicted by counts".to_owned());
    }
    Ok(())
}

/// The first plans of a profile (protocol 5): a correct and a wrong plan of each of `words` words, the counts and the
/// earliness of each pair published, and the gates recomputed from the counts. `correct_sequences` is the number of
/// correct plans of protocol 4, the most that can carry a false early switch inside a text.
fn validate_first_block(block: &PublicFirst, words: i64, correct_sequences: i64) -> Result<(), String> {
    for ((_, published), (_, early)) in block.counts.each().into_iter().zip(block.earliness.each()) {
        let counts = typed_plan_counts(published, words, words)?;
        validate_earliness(early, &counts, (published.preserved_correct, published.correct_text_corruptions), correct_sequences)?;
    }
    let gates = FirstGates::of(&block.counts.candidate, &block.counts.baseline);
    if !gates.all_held() || block.gates != gates {
        return Err("first-plan gates failed or contradicted by counts".to_owned());
    }
    Ok(())
}

/// A pair's earliness, held to its counts: every wrong first plan in one class, the bins and the kinds adding up to the
/// rows they count, the sum of the keys within what the bins allow, the false early switches within the correct plans
/// that kept their text (`preserved`) and those that spoiled it (`corrupted`). Two bounds follow from the others and are
/// not checked apart: the rows with a counted key are within the rows switched, since a right start undone is never
/// negative, and the false early switches are within the correct plans, which are the kept and the spoiled ones.
fn validate_earliness(early: &Earliness, counts: &BTreeMap<&'static str, i64>, (preserved, corrupted): (i64, i64), correct_sequences: i64) -> Result<(), String> {
    const INCONSISTENT: &str = "inconsistent first-plan earliness";
    let (wrong, correct) = (counts["initially_wrong"], counts["initially_correct"]);
    let (first, sequence) = (&early.correct_first_plans, &early.correct_sequence_plans);
    let scalars = earliness_scalars(early);
    let bins: BTreeSet<String> = (1..=SWITCH_KEY_HISTOGRAM_KEYS).map(|key| key.to_string()).chain(std::iter::once(SWITCH_KEY_HISTOGRAM_LATER.to_owned())).collect();
    if scalars.iter().chain(early.switch_key_histogram.values()).chain(early.first_correction_kinds.values()).any(|number| *number < 0)
        || early.switch_key_histogram.keys().cloned().collect::<BTreeSet<String>>() != bins
        || early.first_correction_kinds.keys().any(String::is_empty)
    {
        return Err(INCONSISTENT.to_owned());
    }
    let switched = early.inside_word + early.last_letter + early.boundary_key + early.later;
    // The least the keys can sum to: each bin at its own key, the last at the first key after the numbered ones.
    let least: i64 = (1..=SWITCH_KEY_HISTOGRAM_KEYS).map(|key| key.to::<i64>() * early.switch_key_histogram[&key.to_string()]).sum::<i64>()
        + (SWITCH_KEY_HISTOGRAM_KEYS + 1).to::<i64>() * early.switch_key_histogram[SWITCH_KEY_HISTOGRAM_LATER];
    if switched + early.never != wrong
        || early.first_correction_kinds.values().sum::<i64>() != switched
        || early.first_word_correct > wrong
        || counts["exactly_restored"] > early.first_word_correct
        || early.started_right_ended_wrong > wrong - early.first_word_correct
        || early.started_right_ended_wrong > switched - early.switch_key_rows
        || early.switch_key_rows > early.first_word_correct
        || early.switch_key_histogram.values().sum::<i64>() != early.switch_key_rows
        || early.switch_key_sum < least
        || (early.switch_key_histogram[SWITCH_KEY_HISTOGRAM_LATER] == 0 && early.switch_key_sum != least)
        || first.false_early != first.false_early_flicker + first.false_early_corrupted
        || first.false_early_on_focus > first.false_early
        || first.false_early_flicker > preserved
        || first.false_early_corrupted > corrupted
        || first.early_returns > correct
        || sequence.false_early != sequence.false_early_flicker + sequence.false_early_corrupted
        || sequence.false_early > correct_sequences
        || sequence.early_returns > correct_sequences
    {
        return Err(INCONSISTENT.to_owned());
    }
    Ok(())
}

fn loss_chance(losses: i64, gains: i64) -> f64 {
    let total = losses + gains;
    let mut combination = 1.0_f64;
    let mut sum = 0.0;
    for number in 0..=total {
        if number >= losses {
            sum += combination;
        }
        combination = combination * (total - number).to::<f64>() / (number + 1).to::<f64>();
    }
    sum / 2_f64.powi(total.to::<i32>())
}

fn validate_devchat(block: &Value, receipt: &Value) -> Result<(), String> {
    for name in ["messages_sha256", "result_sha256", "access"] {
        sha(&block[name])?;
    }
    let pairs = &block["pairs"];
    if pairs["candidate"]["sha256"] != receipt["artifact_sha256"] || pairs["candidate"]["model_version"] != receipt["model_version"] || pairs["baseline"]["sha256"] != receipt["baseline_sha256"] {
        return Err("the developer-chat test compared other pairs".to_owned());
    }
    let results = &block["results"];
    let ok = |pair: &str, mode: &str| results[pair][mode]["ok"].as_i64().unwrap_or(0);
    let n = |pair: &str, mode: &str| results[pair][mode]["n"].as_i64().unwrap_or(0);
    let corruptions = |pair: &str| n(pair, "correct") - ok(pair, "correct");
    let restored = |pair: &str| RESTORING_MODES.iter().map(|mode| ok(pair, mode)).sum::<i64>();
    let errors: i64 = ["candidate", "released", "baseline"].iter().flat_map(|pair| MODES.iter().map(move |mode| results[*pair][*mode]["errors"].as_i64().unwrap_or(0))).sum();
    let f1 = restored("candidate") - corruptions("candidate") >= restored("baseline") - corruptions("baseline") + DEVCHAT_MIN_NET_MARGIN && corruptions("candidate") <= corruptions("baseline");
    let chance = |mode: &str| loss_chance(block["discordance"][mode]["losses"].as_i64().unwrap_or(0), block["discordance"][mode]["gains"].as_i64().unwrap_or(0));
    let f3 = RESTORING_MODES.iter().all(|mode| chance(mode) >= DEVCHAT_SIGNIFICANCE) && restored("candidate") >= restored("released") && corruptions("candidate") <= corruptions("released");
    let held = json!({"every_message_typed": errors == 0, "f1_better_than_baseline": f1, "f3_not_worse_than_released": f3});
    if errors != 0 || !f1 || !f3 || block["floors"] != held {
        return Err("developer-chat floors failed or contradicted by counts".to_owned());
    }
    Ok(())
}

/// `require_provenance`: what a seal's or a receipt's provenance must name at least, what the program and the fit are
/// made of as the tree has them now. The bytes of the files it names are checked elsewhere; this catches a file added
/// since, a source file new in a crate included, which no check of the named files can see.
pub fn require_provenance<'a>(root: &Path, named: impl IntoIterator<Item = &'a String>) -> Result<(), String> {
    let named: BTreeSet<&String> = named.into_iter().collect();
    let current = crate::fit::provenance(root, &root.join(RECIPE))?;
    match current.into_keys().find(|name| !named.contains(name)) {
        Some(name) => Err(format!("missing required provenance: {name}")),
        None => Ok(()),
    }
}

/// `validate_receipt`.
pub fn validate_receipt(receipt: &Value, artifact: &Path, root: &Path, prefix_artifact: &Path, models_dir: &Path) -> Result<(), String> {
    validate_evidence(receipt, artifact, root, prefix_artifact, models_dir)?;
    let recipe = read_json(&root.join(RECIPE))?;
    // A pair taken over to changed sources that type the same is held to those (`reseal`). The record stands beside the
    // receipt of the tree: a receipt that pins other sources is held to its own.
    // A digest that is no text matches no file.
    let own: BTreeMap<String, String> = receipt["provenance"].as_object().ok_or("invalid object: provenance")?.iter().map(|(name, digest)| (name.clone(), digest.as_str().unwrap_or_default().to_owned())).collect();
    let hashes = crate::reseal::pinned_sources(root, &own)?.unwrap_or(own);
    require_provenance(root, hashes.keys())?;
    for (name, expected) in &hashes {
        if name.contains("..") || name.starts_with('/') || name.starts_with('.') {
            return Err("nonpublic provenance path".to_owned());
        }
        if &crate::corpus::pinned_digest(root, name)? != expected {
            return Err(format!("context provenance mismatch: {name}"));
        }
    }
    if hashes.get(PREFIX_BASELINE).map(String::as_str) != receipt["prefix_baseline_sha256"].as_str() && receipt["prefix_baseline_sha256"].as_str() != Some(checksum(&root.join(PREFIX_BASELINE))?.as_str()) {
        return Err("prefix baseline mismatch".to_owned());
    }
    if hashes.get(RECIPE).map(String::as_str) != receipt["recipe_sha256"].as_str() || recipe["schema_version"] != json!(1) || recipe["feature_version"] != json!(3) || recipe["profiles"] != json!(PROFILES) {
        return Err("baseline, recipe or gate policy mismatch".to_owned());
    }
    Ok(())
}

/// Everything a receipt claims except the bytes of the sources it names: the identity of the pair, every gate recomputed.
pub fn validate_evidence(receipt: &Value, artifact: &Path, root: &Path, prefix_artifact: &Path, models_dir: &Path) -> Result<(), String> {
    fields_exact(receipt, "receipt", &RECEIPT_FIELDS)?;
    let protocols = read_json(&root.join(PROTOCOLS))?;
    let recipe = read_json(&root.join(RECIPE))?;
    let policy = &recipe["gate_policy"];
    // The receipt is checked by the protocol it was made by: the version it names, as the protocols file states it.
    let version = protocol_version(&receipt["protocol"]).unwrap_or_default();
    let Some(protocol) = protocol_set(&protocols, version) else { return Err("unsupported receipt identity or policy".to_owned()) };
    if receipt["schema_version"] != json!(1)
        || receipt["feature_version"] != json!(3)
        || receipt["quality_gates_passed"] != json!(true)
        || receipt["scope"] != protocol["scope"]
        || receipt["protocol"] != protocol["receipt"]
        || receipt["gate_policy"] != *policy
        || receipt["baseline_path"] != json!(BASELINE)
        || receipt["recipe_path"] != json!(RECIPE)
        || receipt["prefix_baseline_path"] != json!(PREFIX_BASELINE)
    {
        return Err("unsupported receipt identity or policy".to_owned());
    }
    let actual = checksum(artifact)?;
    if actual == REJECTED_ARTIFACT || receipt["artifact_sha256"].as_str() != Some(actual.as_str()) {
        return Err("unaccepted or changed context artifact".to_owned());
    }
    let model = ContextModel::load_artifact(artifact, models_dir).map_err(|error| error.name.to_string())?;
    let payload = read_json(artifact)?;
    if model.version != format!("context-v3-{}", sha(&receipt["weights_sha256"])?.get(..12).unwrap_or_default()) || receipt["model_version"].as_str() != Some(model.version.as_str()) || receipt["conversion_threshold"].as_f64() != Some(model.conversion_threshold) || payload["weights_sha256"] != receipt["weights_sha256"] {
        return Err("context weights, version or threshold mismatch".to_owned());
    }
    let prefix_payload = read_json(prefix_artifact)?;
    let prefix = VersionedPrefixModel::load(prefix_artifact).map_err(|error| error.name.to_string())?;
    let prefix_sha256 = checksum(prefix_artifact)?;
    if receipt["prefix_artifact_sha256"].as_str() != Some(prefix_sha256.as_str())
        || receipt["prefix_feature_version"].as_i64() != Some(prefix.feature_version)
        || receipt["prefix_conversion_threshold"].as_f64() != Some(prefix.model.conversion_threshold)
        || prefix.version() != format!("prefix-v{}-{}", prefix.feature_version, sha(&receipt["prefix_weights_sha256"])?.get(..12).unwrap_or_default())
        || receipt["prefix_model_version"].as_str() != Some(prefix.version())
        || prefix_payload["weights_sha256"] != receipt["prefix_weights_sha256"]
    {
        return Err("prefix weights, version or threshold mismatch".to_owned());
    }
    let calibration = &receipt["calibration"];
    validate_calibration_block(calibration, "calibration", policy)?;
    validate_calibration_block(&calibration[OUTSIDE_LONE_WORD], "calibration outside the lone-word class", policy)?;
    validate_test(&receipt["test"], version, &prefix_sha256)?;
    validate_devchat(&receipt[DEVCHAT], receipt)?;
    Ok(())
}

/// The inputs a case was typed from, and the counts it adds (`case_evidence`). From protocol 5 on (`kinds`) every
/// correction names the kind of plan that made it.
fn case_evidence(case: &Value, kinds: bool) -> Result<((String, bool), Inputs, BTreeMap<&'static str, i64>), String> {
    let text = |field: &str| case[field].as_str().ok_or("invalid case text or identity");
    let (identifier, document, expected, actual) = (text("identifier")?, text("document")?, text("expected")?, text("actual")?);
    let group = case["group"].as_i64();
    let wrong = case["initially_wrong"].as_bool().ok_or("invalid case intervention mode")?;
    if wrong && group.is_none() {
        return Err("invalid case intervention mode".to_owned());
    }
    let (Some(last), Some(intended)) = (case["final_group"].as_i64(), case["expected_final_group"].as_i64()) else { return Err("invalid case final layout".to_owned()) };
    let error = &case["error"];
    if !error.is_null() && !error.is_string() {
        return Err("invalid case execution error".to_owned());
    }
    let exact = error.is_null() && actual == expected;
    let length = actual.chars().count() != expected.chars().count();
    let layout = last == intended;
    if case["exact"].as_bool() != Some(exact) || case["length_mismatch"].as_bool() != Some(length) || case["final_layout_matches"].as_bool() != Some(layout) {
        return Err("case outcome contradicts actual text or layout".to_owned());
    }
    let characters: Vec<char> = expected.chars().collect();
    let intervention = &case["intervention"];
    if wrong {
        let event = count(&intervention["event"], "case intervention event")?;
        let source = intervention["source_group"].as_i64();
        let target = intervention["target_group"].as_i64();
        let observed = intervention["observed"].as_str().unwrap_or("");
        if event < 1
            || event.to::<usize>() > characters.len()
            || source.is_none()
            || target != group
            || source == target
            || intervention["expected"].as_str() != Some(characters[event.to::<usize>() - 1].to_string().as_str())
            || observed.chars().count() != 1
            || intervention["observed"] == intervention["expected"]
        {
            return Err("case does not show an effective wrong intervention".to_owned());
        }
    } else if !intervention.is_null() {
        return Err("correct case unexpectedly has a wrong intervention".to_owned());
    }
    let corrections = case["corrections"].as_array().ok_or("invalid case corrections or restoration without injection")?;
    if wrong && exact && corrections.is_empty() {
        return Err("invalid case corrections or restoration without injection".to_owned());
    }
    let mut layout_errors = 0;
    for correction in corrections {
        let event = count(&correction["event"], "case correction event")?;
        if event < 1 || event.to::<usize>() > characters.len() || ["source_group", "target_group", "actual_group"].iter().any(|key| !matches!(correction[*key].as_i64(), Some(0 | 1))) {
            return Err("invalid case correction layout or event".to_owned());
        }
        if kinds && correction["kind"].as_str().is_none_or(str::is_empty) {
            return Err("a case correction without its kind".to_owned());
        }
        for (name, caret) in [("before", "caret_before"), ("after", "caret_after")] {
            let held = correction[name].as_str().ok_or("invalid case correction text or caret")?;
            if (count(&correction[caret], "case correction caret")?).to::<usize>() > held.chars().count() {
                return Err("invalid case correction text or caret".to_owned());
            }
        }
        layout_errors += i64::from(correction["actual_group"] != correction["target_group"]);
    }
    let counts = BTreeMap::from([
        ("rows", 1), ("initially_correct", i64::from(!wrong)), ("initially_wrong", i64::from(wrong)), ("preserved_correct", i64::from(!wrong && exact)), ("exactly_restored", i64::from(wrong && exact)),
        ("correct_text_corruptions", i64::from(!wrong && !exact)), ("length_mismatches", i64::from(length)), ("injections", corrections.len().to::<i64>()), ("execution_errors", i64::from(!error.is_null())),
        ("correction_layout_mismatches", layout_errors), ("final_layout_mismatches", i64::from(!layout)),
    ]);
    let inputs = Inputs { document: document.to_owned(), group, expected: expected.to_owned(), trimmed_left: count(&case["trimmed_left"], "case left trim")?, trimmed_right: count(&case["trimmed_right"], "case right trim")?, intended, letters: None };
    Ok(((identifier.to_owned(), wrong), inputs, counts))
}

/// The inputs of every case of a pair's block and the counts recomputed from them, held to the counts the block claims.
fn recounted(cases: &Value, claimed: &Value, selected: &HashSet<&str>, omitted: &HashSet<&str>, document_hashes: &HashSet<&str>, kinds: bool) -> Result<BTreeMap<(String, bool), Inputs>, String> {
    let mut inputs = BTreeMap::new();
    let mut counts: BTreeMap<&str, i64> = COUNTS.iter().map(|name| (*name, 0)).collect();
    for case in cases.as_array().ok_or("missing case rows")? {
        let (key, values, outcome) = case_evidence(case, kinds)?;
        if inputs.contains_key(&key) || !selected.contains(key.0.as_str()) || omitted.contains(key.0.as_str()) {
            return Err("duplicate, omitted or unselected case".to_owned());
        }
        if !document_hashes.contains(hex_digest(&values.document).as_str()) {
            return Err("case document is outside immutable test membership".to_owned());
        }
        inputs.insert(key, values);
        for (field, number) in outcome {
            *counts.get_mut(field).expect("a known count") += number;
        }
    }
    if COUNTS.iter().any(|field| claimed[*field].as_i64() != Some(counts[field])) {
        return Err("claimed counts differ from actual cases".to_owned());
    }
    Ok(inputs)
}

/// The first plans of a report (protocol 5) recomputed from their cases: each a word that protocol 4 typed as a US or RU
/// row, opening with as many letters as the case says; the same inputs for every pair and profile; each word once
/// correct and once wrong, and every word but the ones the selection says opened otherwise; the counts, the earliness and
/// the gates as the cases give them. `sequence` holds the inputs of the protocol-4 cases.
fn validate_first_cases(report: &Report, listed: &[String], sequence: &BTreeMap<(String, bool), Inputs>, prefix_is_installed: Option<bool>) -> Result<(), String> {
    const OTHER: &str = "first-plan case of a row without first plans, of another document or layout, or of a word it does not open with";
    let ineligible: HashSet<&str> = listed.iter().map(String::as_str).collect();
    let rows: BTreeMap<&str, &Inputs> = sequence.iter().filter(|(key, values)| !key.1 && matches!(values.group, Some(0 | 1))).map(|(key, values)| (key.0.as_str(), values)).collect();
    if ineligible.len() != listed.len() || ineligible.iter().any(|name| !rows.contains_key(name)) {
        return Err("invalid first-plan selection".to_owned());
    }
    let mut reference: Option<BTreeMap<(String, bool), Inputs>> = None;
    for (_, profile) in report.profiles.iter().flat_map(Profiles::each) {
        let block = profile.first.as_ref().ok_or("missing first-plan case rows")?;
        for (pair, cases) in block.cases.published() {
            let mut inputs = BTreeMap::new();
            let mut counts: BTreeMap<&str, i64> = COUNTS.iter().map(|name| (*name, 0)).collect();
            for case in cases {
                let (key, mut values, outcome) = case_evidence(&tree_of(case), true)?;
                let letters = natural(case.focus_letters, "first-plan letters")?.to::<usize>();
                let row = rows.get(key.0.as_str()).filter(|_| !ineligible.contains(key.0.as_str())).ok_or(OTHER)?;
                let expected: Vec<char> = case.expected.chars().collect();
                let opening = expected.get(..letters).unwrap_or_default();
                let first_key = !key.1 || case.intervention.as_ref().is_some_and(|intervention| intervention.event == 1);
                if values.document != row.document || values.group != row.group || !first_key || letters == 0 || opening.len() != letters || !opening.iter().all(|character| crate::rows::is_alpha(*character)) {
                    return Err(OTHER.to_owned());
                }
                if inputs.contains_key(&key) {
                    return Err("duplicate first-plan case".to_owned());
                }
                values.letters = Some(letters);
                inputs.insert(key, values);
                for (field, number) in outcome {
                    *counts.get_mut(field).expect("a known count") += number;
                }
            }
            let claimed = block.counts.named(pair).ok_or("first-plan counts of an unknown pair")?;
            if claimed.entries().iter().any(|(field, number)| counts[field] != *number) {
                return Err("claimed first-plan counts differ from actual cases".to_owned());
            }
            let early = earliness(cases, profile.sequence_cases(pair).ok_or("missing case rows")?)?;
            if block.earliness.named(pair) != Some(&early) {
                return Err("claimed earliness differs from actual cases".to_owned());
            }
            if reference.as_ref().is_some_and(|known| known != &inputs) {
                return Err("compared models or profiles have different first-plan inputs".to_owned());
            }
            reference = Some(inputs);
        }
        if block.gates != FirstGates::of(&block.counts.candidate, &block.counts.baseline) {
            return Err("first-plan gates contradicted by counts".to_owned());
        }
        // What protocol 6 adds, as the cases give it; a report of protocol 5 holds neither block.
        // Every pair named here had its cases read above, the protocol-4 ones among them.
        let sequences = |pair: &str| profile.sequence_cases(pair).unwrap_or_default();
        let (by_layout, against) = match prefix_is_installed {
            Some(prefix_is_installed) => {
                let layouts = |cases: &[Case], pair: &str| earliness_by_layout(cases, sequences(pair));
                let switched = |cases: &[Case], pair: &str| early_switches(cases, sequences(pair));
                let cases = &block.cases;
                let by_layout = ByPair { baseline: layouts(&cases.baseline, "baseline")?, candidate: layouts(&cases.candidate, "candidate")?, installed: layouts(&cases.installed, INSTALLED)? };
                (Some(by_layout), Some(against_installed(switched(&cases.candidate, "candidate")?, switched(&cases.installed, INSTALLED)?, prefix_is_installed)))
            }
            None => (None, None),
        };
        if block.earliness_by_layout != by_layout || block.against_installed != against {
            return Err("claimed early switches or earliness by layout differ from actual cases".to_owned());
        }
    }
    let reference = reference.ok_or("no first-plan case rows")?;
    let correct: BTreeMap<&String, &Inputs> = reference.iter().filter(|(key, _)| !key.1).map(|(key, values)| (&key.0, values)).collect();
    let wanted = rows.keys().filter(|name| !ineligible.contains(*name)).count();
    if correct.len() != wanted || reference.iter().any(|(key, values)| key.1 && correct.get(&key.0) != Some(&values)) || reference.len() != 2 * wanted {
        return Err("first-plan coverage or paired correct/wrong inputs differ".to_owned());
    }
    Ok(())
}

/// `validate_full_report`: aggregates recomputed from the private cases, without reading corpus text.
pub fn validate_full_report(report: &Value, identity: &Value) -> Result<(), String> {
    let first_plans = protocol_version(&report["protocol"]).is_some_and(|version| version >= FIRST_PLANS_VERSION);
    let selection = &report["selection"];
    let identifiers: Vec<&str> = selection["source_ids"].as_array().ok_or("case selection IDs are missing")?.iter().filter_map(Value::as_str).collect();
    let selected: HashSet<&str> = identifiers.iter().copied().collect();
    if selected.len() != identifiers.len() || identifiers.len().to::<i64>() != count(&selection["selected_rows"], "selected case rows")? {
        return Err("case selection IDs are missing, duplicated or inconsistent".to_owned());
    }
    let membership = |field: &str| -> HashSet<&str> { identity["test_membership"][field].as_array().into_iter().flatten().filter_map(Value::as_str).collect() };
    let (row_hashes, document_hashes) = (membership("row_ids_sha256"), membership("document_ids_sha256"));
    if selected.iter().any(|name| !row_hashes.contains(hex_digest(name).as_str())) {
        return Err("selected case is outside immutable test membership".to_owned());
    }
    let omitted: HashSet<&str> = selection["unsupported"].as_array().ok_or("invalid unsupported case selection")?.iter().filter_map(|item| item["identifier"].as_str()).collect();
    let mut reference: Option<BTreeMap<(String, bool), Inputs>> = None;
    for name in PROFILES {
        let profile = &report["profiles"][name];
        let mut blocks: Vec<(&Value, &Value)> = Vec::new();
        for block in [profile, &profile["early_off"]] {
            for model in ["baseline", "candidate"] {
                blocks.push((&block["cases"][model], &block["counts"][model]));
            }
        }
        if first_plans {
            // The installed pair's protocol-4 cases: its earliness counts the false early switches in them.
            blocks.push((&profile[INSTALLED]["cases"], &profile[INSTALLED]["counts"]));
        }
        for (cases, claimed) in blocks {
            let inputs = recounted(cases, claimed, &selected, &omitted, &document_hashes, first_plans)?;
            if reference.as_ref().is_some_and(|known| known != &inputs) {
                return Err("compared models, modes or profiles have different case inputs".to_owned());
            }
            reference = Some(inputs);
        }
    }
    let reference = reference.ok_or("no case rows")?;
    let correct: BTreeMap<&String, &Inputs> = reference.iter().filter(|(key, _)| !key.1).map(|(key, values)| (&key.0, values)).collect();
    let wanted: HashSet<&str> = selected.difference(&omitted).copied().collect();
    if correct.len() != wanted.len() {
        return Err("case coverage or paired correct/wrong inputs differ".to_owned());
    }
    for (key, values) in &reference {
        if key.1 && correct.get(&key.0) != Some(&values) {
            return Err("case coverage or paired correct/wrong inputs differ".to_owned());
        }
    }
    let documents = |group: Option<i64>| correct.values().filter(|values| values.group == group).map(|values| values.document.as_str()).collect::<HashSet<_>>().len();
    if json!({"0": documents(Some(0)), "1": documents(Some(1)), "None": documents(None)}) != selection["replayed_documents"] {
        return Err("case document counts or one-focus-per-document policy differ".to_owned());
    }
    if first_plans {
        // What protocol 5 adds, read as its type once everything protocol 4 holds has been checked of the report.
        let listed: Ineligible = typed(report).map_err(|_| "invalid first-plan selection")?;
        let whole: Report = typed(report).map_err(|error| format!("invalid first-plan block: {error}"))?;
        // From protocol 6: whether the pair's prefix model is the installed pair's, by the digest the identity names of
        // the one and the report of the other.
        let installed_gates = whole.protocol_version().is_some_and(|version| version >= INSTALLED_GATES_VERSION);
        let candidate_prefix = typed::<PrefixOfIdentity, _>(identity).ok().map(|named| named.prefix_candidate_sha256);
        let prefix_is_installed = installed_gates.then(|| whole.installed_reference.as_ref().map(|pair| &pair.prefix_sha256) == candidate_prefix.as_ref());
        validate_first_cases(&whole, &listed.selection.first_ineligible, &reference, prefix_is_installed)?;
    }
    Ok(())
}

/// `devchat_block`: the receipt's block of the candidate's developer-chat test, from the immutable result in its ledger.
fn devchat_block(artifact_sha256: &str, ledger: &Path) -> Result<Value, String> {
    let mut paths: Vec<_> = std::fs::read_dir(ledger).map_err(|error| error.to_string())?.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect();
    paths.retain(|path| path.to_string_lossy().ends_with(".access.json"));
    paths.sort();
    for access in paths {
        let identity = read_json(&access)?;
        if identity["pairs"]["candidate"]["sha256"].as_str() != Some(artifact_sha256) || identity["test_membership"]["messages"].as_array().is_none_or(Vec::is_empty) {
            continue;
        }
        let path = std::path::PathBuf::from(access.to_string_lossy().replace(".access.json", ".result.json"));
        let result = read_json(&path)?;
        if result.get("error").is_some() {
            return Err("the developer-chat test of this candidate failed to run".to_owned());
        }
        let pins = &identity["messages_sha256"];
        let messages = pins.as_str().map_or_else(|| hex_digest(&ks_text::json_dumps(pins, &ks_text::JsonOptions::default())), str::to_owned);
        let pair = |name: &str| json!({"model_version": identity["pairs"][name]["model_version"], "sha256": identity["pairs"][name]["sha256"]});
        return Ok(json!({"protocol": identity["protocol"], "bench": identity["bench"], "messages_sha256": messages, "seed": identity["seed"], "messages": result["messages"], "access": result["access"], "result_sha256": checksum(&path)?,
            "pairs": {"candidate": pair("candidate"), "released": pair("released"), "baseline": pair("baseline")}, "results": result["results"], "discordance": result["discordance"], "floors": result["floors"]}));
    }
    Err("no developer-chat test of this candidate is recorded".to_owned())
}

/// `export_receipt`.
pub fn export_receipt(request: &EvaluationRequest<'_>, report_path: &Path, devchat_ledger: &Path, output: &Path) -> Result<Value, String> {
    let root = request.root;
    let models_dir = request.resource_dir.join("models");
    let seal = validate_candidate_seal(root, request.artifact, request.seal, request.corpus, &models_dir)?;
    validate_prefix_seal(root, request.prefix, request.prefix_seal, true)?;
    let identity = evaluation_identity(request)?;
    const NOT_ACCEPTED: &str = "report is not an accepted current sealed test";
    let tree = read_json(report_path)?;
    let head: ReportHead = typed(&tree).map_err(|_| NOT_ACCEPTED)?;
    let recipe = read_json(&root.join(RECIPE))?;
    let protocols = read_json(&root.join(PROTOCOLS))?;
    // A receipt is exported of a test of the protocol the tree evaluates by, the one its identity names.
    let protocol = protocol_set(&protocols, SEQUENCE_PROTOCOL_VERSION).ok_or(NOT_ACCEPTED)?;
    if head.schema_version != 1 || head.split != TEST_SPLIT || !head.answers(&identity.value, &protocol["sequence"], &recipe["gate_policy"]) || !head.promotion_passed || head.execution_error.is_some() {
        return Err(NOT_ACCEPTED.to_owned());
    }
    if std::fs::read(request.ledger.join(format!("{}.access.json", identity.key))).map_err(|error| error.to_string())? != crate::artifact::canonical(&identity.value)
        || std::fs::read(request.ledger.join(format!("{}.outcome.json", identity.key))).map_err(|error| error.to_string())? != std::fs::read(report_path).map_err(|error| error.to_string())?
    {
        return Err("immutable access or outcome does not confirm report".to_owned());
    }
    validate_full_report(&tree, &identity.value)?;
    let report: Report = typed(&tree).map_err(|_| NOT_ACCEPTED)?;
    let mut hashes = seal["provenance"].as_object().cloned().ok_or("seal provenance")?;
    hashes.extend(identity.value["runtime"].as_object().ok_or("runtime provenance")?.clone());
    let calibration = &seal["calibration"];
    let mut public_calibration = public_calibration_block(calibration);
    public_calibration[OUTSIDE_LONE_WORD] = public_calibration_block(&calibration[OUTSIDE_LONE_WORD]);
    let (selection, profiles) = (report.selection.as_ref().ok_or(NOT_ACCEPTED)?, report.profiles.as_ref().ok_or(NOT_ACCEPTED)?);
    let public_profile = |private: &Profile| -> Result<PublicProfile, String> {
        // Of the first plans, the counts and the earliness of the gated pairs and of the installed reference; no case.
        let first = private.first.as_ref().ok_or(NOT_ACCEPTED)?;
        let first = Some(PublicFirst {
            counts: first.counts.public(),
            earliness: first.earliness.public(),
            gates: first.gates.clone(),
            earliness_by_layout: first.earliness_by_layout.clone(),
            against_installed: first.against_installed.clone(),
        });
        let early_off = PublicEarlyOff { counts: private.early_off.counts.clone(), gates: private.early_off.gates.clone() };
        Ok(PublicProfile { counts: private.counts.clone(), gates: private.gates.clone(), early_off, first })
    };
    let test = PublicTest {
        documents: selection.replayed_documents.clone(),
        selected_rows: selection.selected_rows,
        trimmed_rows: selection.trimmed_rows,
        unsupported_rows: selection.unsupported.len().to::<i64>(),
        first_ineligible_rows: Some(selection.first_ineligible.len().to::<i64>()),
        installed_reference: report.installed_reference.clone(),
        profiles: PublicProfiles { portable: public_profile(&profiles.portable)?, reference_hunspell: public_profile(&profiles.reference_hunspell)? },
    };
    let payload = read_json(request.artifact)?;
    let prefix_payload = read_json(request.prefix)?;
    let prefix = VersionedPrefixModel::load(request.prefix).map_err(|error| error.name.to_string())?;
    let mut receipt = json!({
        "schema_version": 1, "feature_version": 3, "model_version": seal["model_version"], "conversion_threshold": seal["conversion_threshold"], "artifact_sha256": checksum(request.artifact)?,
        "weights_sha256": payload["weights_sha256"], "baseline_path": BASELINE, "baseline_sha256": identity.value["baseline_sha256"], "recipe_path": RECIPE, "recipe_sha256": hashes[RECIPE],
        "prefix_model_version": prefix.version(), "prefix_feature_version": prefix.feature_version, "prefix_conversion_threshold": prefix.model.conversion_threshold, "prefix_artifact_sha256": identity.value["prefix_candidate_sha256"],
        "prefix_weights_sha256": prefix_payload["weights_sha256"], "prefix_candidate_seal_sha256": identity.value["prefix_candidate_seal_sha256"], "prefix_baseline_path": PREFIX_BASELINE, "prefix_baseline_sha256": identity.value["prefix_baseline_sha256"],
        "candidate_seal_sha256": checksum(request.seal)?, "full_test_report_sha256": checksum(report_path)?, "corpus_manifest_sha256": identity.value["corpus_manifest_sha256"], "provenance": hashes,
        "calibration": public_calibration,
        "gate_policy": recipe["gate_policy"], "protocol": protocol["receipt"], "scope": protocol["scope"], "quality_gates_passed": true,
    });
    receipt["test"] = tree_of(&test);
    receipt[DEVCHAT] = devchat_block(&checksum(request.artifact)?, devchat_ledger)?;
    validate_receipt(&receipt, request.artifact, root, request.prefix, &models_dir)?;
    if output.exists() {
        if std::fs::read(output).map_err(|error| error.to_string())? != readable(&receipt) {
            return Err("immutable test record differs: the receipt".to_owned());
        }
    } else {
        std::fs::write(output, readable(&receipt)).map_err(|error| error.to_string())?;
    }
    Ok(receipt)
}
