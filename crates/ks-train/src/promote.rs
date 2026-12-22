//! A sealed context-v3 and prefix-v2 pair promoted: checks first, the sealed test once, then the install
//! (`promote_context_action_pair`). A sealed test is read once, so everything the candidate's seal pins has to be final
//! before that read: this refuses to touch the test until every check holds.
use ks_cast::To as _;
use crate::artifact::typed;
use crate::corpus::read_json;
use crate::evaluate::{EvaluationRequest, evaluate, validate_candidate_seal, validate_prefix_seal};
use crate::mixed::{DevchatRequest, devchat};
use crate::receipt::{export_receipt, validate_receipt};
use crate::sequence_report::{Profiles, Report};
use ks_text::{Indent, JsonOptions};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

const CONTEXT_ARTIFACT: &str = "context-action.json";
const CONTEXT_SEAL: &str = "candidate-seal.json";
const PREFIX_ARTIFACT: &str = "prefix-candidate.json";
const PREFIX_SEAL: &str = "seal.json";
const INSTALLED_CONTEXT: &str = "resources/models/context_policy_v1.json";
const INSTALLED_CONTEXT_SEAL: &str = "model/context_v3/candidate-seal.json";
const INSTALLED_PREFIX: &str = "resources/models/prefix_policy_v1.json";
const INSTALLED_PREFIX_SEAL: &str = "model/prefix_v2/candidate-seal.json";
const RECEIPT: &str = "model/context_v3/release-receipt.json";
const RECIPE: &str = "model/context_v3/recipe.json";
/// The crates of the program, whose tests run in the tree and again in a scratch tree with the candidate pair installed.
const PROGRAM_CRATES: [&str; 6] = ["ks-text", "ks-lang", "ks-context", "ks-engine", "ks-config", REPLAY_CRATE];
const REPLAY_CRATE: &str = "ks-replay";
/// The trainer's tests run in the tree only: they hold the kept records (the release receipt, the engine replays of the
/// boundary and prefix models) to the installed pair, and a candidate has no receipt before its sealed test is read.
const TRAINER_CRATE: &str = "ks-train";
/// The trainer's test files, in the tree, and how many of them run side by side: one after another they take forty minutes,
/// most of it on one core, and the longest of them takes nine.
const TRAINER_TEST_FILES: &str = "crates/ks-train/tests";
const TRAINER_RUNS_AT_ONCE: usize = 4;
/// The folder of the candidate's tree, in the folder for temporary files: kept, with what was built in it.
const CANDIDATE_TREE: &str = "keyswitch-candidate";
/// The one test of the trainer the preflight leaves out: it holds the installed pair to the bytes of the sources the tree
/// has (`gates`), and a cycle changes them for the pair it installs, so before the install it cannot hold. The installed
/// pair's evidence is held by the test beside it (`gates::Sources::Replaced`), the new pair's sources by its seal
/// before the sealed test and by its receipt after the install, a released tree by `gates` itself.
pub const INSTALLED_SOURCES_TEST: &str = "the_installed_pair_is_made_of_the_sources_of_the_tree";
/// The tests of the replay that hold every word typed to what was recorded with the installed pair: they are recorded again
/// once a new one is installed, and before that no candidate can hold them.
pub const RECORDED_TESTS: [&str; 2] = ["every_word_comes_out_as_recorded", "with_hunspell_every_word_comes_out_as_recorded_with_it"];
/// The names the comparison of the calibration gives the two artifacts, and the file it is written to, beside the report.
const INSTALLED_NAME: &str = "installed";
const CANDIDATE_NAME: &str = "candidate";
const CALIBRATION_COMPARISON: &str = "calibration-comparison.json";
/// The floors the release receipt holds the sealed test to: more rows restored than the frozen baseline pair, by a mode.
const RECEIPT_MIN_RESTORATION_MARGIN: [(&str, i64); 2] = [("default", 0), ("early_off", 1)];
/// The floors the program's quality test holds the installed pair's receipt to.
const QUALITY_FLOORS: &str = "crates/ks-train/tests/data/quality_floors.json";
const RECEIPT_MIN_RESTORED_SHARE: f64 = 0.97;

pub struct PromoteRequest<'a> {
    pub root: &'a Path,
    pub candidate: &'a Path,
    pub prefix_candidate: &'a Path,
    pub corpus: &'a Path,
    pub report: &'a Path,
    pub released_rows: &'a Path,
    /// The tree whose private folder holds the owner's typing; the tree itself unless it is elsewhere.
    pub field_root: &'a Path,
    pub devchat_directory: &'a Path,
    pub ledger: &'a Path,
    pub devchat_ledger: &'a Path,
    pub check_only: bool,
    pub jobs: usize,
}

fn run(command: &mut Command, label: &str) -> bool {
    println!("$ {label}");
    command.status().is_ok_and(|status| status.success())
}

/// The tests of a tree, every test binary run whatever an earlier one says, so that a failure names all the others.
fn tests(tree: &Path) -> Command {
    let mut command = Command::new("cargo");
    // A tree's tests read files beside their sources, whose paths are compiled in: a target folder of its own.
    command.current_dir(tree).env("CARGO_TARGET_DIR", tree.join("target")).args(["test", "--profile", "parity", "--no-fail-fast"]);
    command
}

/// The tests of the program's crates in a tree.
fn tests_of(tree: &Path) -> Command {
    let mut command = tests(tree);
    for name in PROGRAM_CRATES {
        command.args(["-p", name]);
    }
    command
}

/// The tests of the replay that type through the engine, built as the program is: most of their files are left out of a build
/// with the checks of debugging (`tests_of`), for they take too long in one. Cycle v110 ran none of them on its candidate
/// before the sealed test, and five failed once the pair was installed. `RECORDED_TESTS` are left out by their whole names.
fn typed_through(tree: &Path) -> Command {
    let mut command = Command::new("cargo");
    command.current_dir(tree).env("CARGO_TARGET_DIR", tree.join("target")).args(["test", "--profile", "train", "--no-fail-fast", "-p", REPLAY_CRATE, "--"]);
    for name in RECORDED_TESTS {
        command.args(["--skip", name]);
    }
    command.arg("--exact");
    command
}

/// The runs that together are every test of the trainer: one for each file of its tests, the files with the most in them
/// first, and those of its sources and of its documentation.
fn trainer_runs(tree: &Path) -> Result<Vec<Vec<String>>, String> {
    let folder = tree.join(TRAINER_TEST_FILES);
    let sized = |entry: std::io::Result<std::fs::DirEntry>| entry.and_then(|entry| Ok((std::cmp::Reverse(entry.metadata()?.len()), entry.file_name().to_string_lossy().into_owned())));
    let mut files: Vec<_> = std::fs::read_dir(&folder).and_then(|entries| entries.map(sized).collect()).map_err(|error| format!("{}: {error}", folder.display()))?;
    files.sort();
    let named = files.iter().filter_map(|(_, file)| file.strip_suffix(".rs")).map(|name| vec!["--test".to_owned(), name.to_owned()]);
    let own = [vec!["--lib".to_owned(), "--bins".to_owned()], vec!["--doc".to_owned()]];
    Ok(named.chain(own).collect())
}

/// Whether the trainer's tests hold in a tree: built once, then run `TRAINER_RUNS_AT_ONCE` side by side, each telling what
/// it said when it is over.
fn trainer_tests_hold(tree: &Path) -> Result<bool, String> {
    if !run(tests(tree).args(["-p", TRAINER_CRATE, "--no-run"]), "the tests of the trainer built") {
        return Ok(false);
    }
    let (runs, held) = (Mutex::new(trainer_runs(tree)?.into_iter()), AtomicBool::new(true));
    let next = || runs.lock().unwrap_or_else(PoisonError::into_inner).next();
    std::thread::scope(|scope| {
        for _ in 0..TRAINER_RUNS_AT_ONCE {
            scope.spawn(|| {
                while let Some(which) = next() {
                    let output = tests(tree).args(["-p", TRAINER_CRATE]).args(&which).args(["--", "--skip", INSTALLED_SOURCES_TEST, "--exact"]).output();
                    let passed = output.as_ref().is_ok_and(|output| output.status.success());
                    let said = output.map_or_else(|error| error.to_string(), |output| format!("{}{}", String::from_utf8_lossy(&output.stderr), String::from_utf8_lossy(&output.stdout)));
                    println!("$ the tests of the trainer, {}: {}\n{said}", which.join(" "), if passed { "held" } else { "FAILED" });
                    held.fetch_and(passed, Ordering::Relaxed);
                }
            });
        }
    });
    Ok(held.into_inner())
}

/// The tree the candidate pair is put into for the program's tests, with the lock that keeps it for one promotion at a
/// time: the commit checked out in the folder the last promotion left, where only the files that differ are written, so
/// that only what they change is built again. A folder that cannot be taken to the commit is made anew.
fn candidate_tree(root: &Path) -> Result<(PathBuf, std::fs::File), String> {
    let tree = std::env::temp_dir().join(CANDIDATE_TREE);
    let lock = std::fs::File::create(tree.with_extension("lock")).and_then(|file| file.lock().map(|()| file)).map_err(|error| format!("{}: {error}", tree.display()))?;
    let commit = Command::new("git").current_dir(root).args(["rev-parse", "HEAD"]).output().map_err(|error| error.to_string())?;
    let commit = String::from_utf8_lossy(&commit.stdout).trim().to_owned();
    let kept = tree.join(".git").exists()
        && run(Command::new("git").current_dir(&tree).args(["checkout", "--quiet", "--force", "--detach", &commit]), "the candidate tree at the commit")
        && run(Command::new("git").current_dir(&tree).args(["clean", "--quiet", "-ffdx", "--exclude=/target"]), "nothing in it but the commit and what was built");
    if !kept {
        let _ = std::fs::remove_dir_all(&tree);
        if !run(Command::new("git").current_dir(root).args(["worktree", "add", "--force", "--detach"]).arg(&tree).arg("HEAD"), "a worktree of the commit") {
            return Err("no worktree of the commit".to_owned());
        }
    }
    Ok((tree, lock))
}

/// What the check of the calibration reads of a comparison (`compare`): each artifact's net on the calibration frames,
/// by profile.
#[derive(Deserialize)]
struct Comparison {
    calibration: BTreeMap<String, BTreeMap<String, Scored>>,
}

#[derive(Deserialize)]
struct Scored {
    by_class: Classes,
}

#[derive(Deserialize)]
struct Classes {
    all: Net,
}

#[derive(Deserialize)]
struct Net {
    net: i64,
}

/// `calibration_shortfall`: the profiles in which the candidate nets less on the calibration frames than the installed
/// pair. The quality ratchet holds the receipt to the installed pair's number there, so such a candidate could not be
/// installed whatever its sealed test said.
fn calibration_shortfall(comparison: &Comparison) -> Vec<String> {
    let net = |pairs: &BTreeMap<String, Scored>, name: &str| pairs.get(name).map(|scored| scored.by_class.all.net);
    comparison.calibration.iter().filter(|(_, pairs)| net(pairs, CANDIDATE_NAME) < net(pairs, INSTALLED_NAME)).map(|(profile, _)| profile.clone()).collect()
}

/// The candidate and the installed pair compared on the corpus's calibration frames, the comparison written beside the
/// report; the profiles the candidate falls short in.
fn calibration(request: &PromoteRequest<'_>) -> Result<Vec<String>, String> {
    let root = request.root;
    let inputs = crate::fit::load_inputs(root, &root.join("resources"), request.corpus, read_json(&root.join(RECIPE))?, request.ledger)?;
    let artifacts = [(INSTALLED_NAME.to_owned(), root.join(INSTALLED_CONTEXT)), (CANDIDATE_NAME.to_owned(), request.candidate.join(CONTEXT_ARTIFACT))];
    let report = crate::compare::compare(&inputs, &artifacts, request.jobs)?;
    let path = request.report.with_file_name(CALIBRATION_COMPARISON);
    let format = JsonOptions { ensure_ascii: false, sort_keys: true, indent: Some(Indent::Spaces(1)), ..JsonOptions::default() };
    let text = ks_text::json_dumps(&report, &format) + "\n";
    std::fs::write(&path, &text).map_err(|error| format!("{}: {error}", path.display()))?;
    let comparison: Comparison = ks_text::json::loads(text).map_err(|error| error.to_string())?;
    Ok(calibration_shortfall(&comparison))
}

/// `preflight`: every check of the pinned files, before any test byte is read; the failures, empty if none.
fn preflight(request: &PromoteRequest<'_>) -> Result<Vec<String>, String> {
    let root = request.root;
    let mut failures = Vec::new();
    let changed = Command::new("git").current_dir(root).args(["diff", "--name-only", "HEAD"]).output().map_err(|error| error.to_string())?;
    let pending = String::from_utf8_lossy(&changed.stdout).trim().to_owned();
    if !pending.is_empty() {
        failures.push(format!("uncommitted tracked files: {}", pending.replace('\n', ", ")));
    }
    let models_dir = root.join("resources/models");
    if let Err(error) = validate_candidate_seal(root, &request.candidate.join(CONTEXT_ARTIFACT), &request.candidate.join(CONTEXT_SEAL), request.corpus, &models_dir) {
        failures.push(format!("candidate seal: {error}"));
    }
    if let Err(error) = validate_prefix_seal(root, &request.prefix_candidate.join(PREFIX_ARTIFACT), &request.prefix_candidate.join(PREFIX_SEAL), true) {
        failures.push(format!("prefix seal: {error}"));
    }
    if let Err(error) = damage_floors(root) {
        failures.push(format!("the quality floors could not be read: {error}"));
    }
    match calibration(request) {
        Ok(short) => failures.extend(short.iter().map(|profile| format!("the calibration nets less than the installed pair's in the {profile} profile: the quality ratchet would refuse the install"))),
        Err(error) => failures.push(format!("the calibration could not be compared with the installed pair's: {error}")),
    }
    // The trainer's are run whatever the engine's say: a promotion that stops names everything it would stop for.
    let engine = run(&mut tests_of(root), "the tests of the engine");
    if !trainer_tests_hold(root)? || !engine {
        failures.push("the tests of the engine and the trainer".to_owned());
    }
    if failures.is_empty() {
        // The program's tests with the candidate pair installed, in a scratch worktree of the commit; then the owner's
        // typing in that tree against the last release. The gate runs in the scratch tree: what it reads is named from
        // anywhere, and the owner's typing stays in the tree it lives in.
        let (field_root, released) = (std::path::absolute(request.field_root).map_err(|error| error.to_string())?, std::path::absolute(request.released_rows).map_err(|error| error.to_string())?);
        let (scratch, _lock) = candidate_tree(root)?;
        for (source, target) in installed_files(request) {
            std::fs::copy(&source, scratch.join(target)).map_err(|error| error.to_string())?;
        }
        let checked = run(&mut tests_of(&scratch), "the program's tests with the candidate pair installed");
        if !run(&mut typed_through(&scratch), "the program typed through with the candidate pair installed") || !checked {
            failures.push("the tests, with the candidate pair installed".to_owned());
        }
        let mut build = Command::new("cargo");
        build.current_dir(&scratch).env("CARGO_TARGET_DIR", scratch.join("target")).args(["build", "--profile", "parity", "-p", "ks-replay", "--bins"]);
        let built = run(&mut build, "the replay of the candidate tree");
        let mut field = Command::new(scratch.join("target/parity/field-gate"));
        field.current_dir(&scratch).arg("--root").arg(&field_root).arg("--released").arg(&released).arg("--replay").arg(scratch.join("target/parity/ks-replay"));
        if !built || !run(&mut field, "the owner's typing against the last release") {
            failures.push("the owner's typing: a word the last release got right comes out wrong, or the field regression gate could not run".to_owned());
        }
    }
    // Every condition under which the developer-chat test is read, checked by the read itself before any byte of either
    // sealed test: the development result, its floors, its runtime and pairs, the pinned messages, enough fresh ones.
    let (artifact, released, baseline) = (request.candidate.join(CONTEXT_ARTIFACT), root.join(INSTALLED_CONTEXT), root.join("model/context_v3/baseline-context-v1.json"));
    let resource_dir = root.join("resources");
    let output = request.report.with_file_name("devchat-test.json");
    let check = DevchatRequest {
        root,
        resource_dir: &resource_dir,
        split: "test",
        directory: request.devchat_directory,
        candidate: &artifact,
        released: &released,
        baseline: &baseline,
        output: &output,
        ledger: request.devchat_ledger,
        sequences_ledger: request.ledger,
        workers: request.jobs,
        check_only: true,
    };
    if let Err(error) = devchat(&check) {
        failures.push(format!("the developer-chat test could not be read: {error}"));
    }
    Ok(failures)
}

fn installed_files(request: &PromoteRequest<'_>) -> [(PathBuf, &'static str); 4] {
    [
        (request.candidate.join(CONTEXT_ARTIFACT), INSTALLED_CONTEXT),
        (request.candidate.join(CONTEXT_SEAL), INSTALLED_CONTEXT_SEAL),
        (request.prefix_candidate.join(PREFIX_ARTIFACT), INSTALLED_PREFIX),
        (request.prefix_candidate.join(PREFIX_SEAL), INSTALLED_PREFIX_SEAL),
    ]
}

/// `restoration_shortfall`: where the sealed test leaves the candidate short of the release receipt's floors. The default
/// mode is held to its first plans, where every wrong word stands at the start of a text and so can be restored; its
/// sequences keep their gates. A report without the first plans of a profile is no test a receipt can be made of: an
/// error, before the developer-chat test is read.
fn restoration_shortfall(report: &Report) -> Result<Vec<String>, String> {
    let mut failures = Vec::new();
    for (name, profile) in report.profiles.iter().flat_map(Profiles::each) {
        let first = profile.first.as_ref().ok_or_else(|| format!("{name}: the report holds no first plans of the default mode, which the receipt's floors are read from"))?;
        let default = (&first.counts.candidate, &first.counts.baseline);
        let control = (&profile.early_off.counts.candidate, &profile.early_off.counts.baseline);
        for (mode, (candidate, baseline)) in [("default", default), ("early_off", control)] {
            let restored = candidate.exactly_restored;
            let margin = RECEIPT_MIN_RESTORATION_MARGIN.iter().find(|entry| entry.0 == mode).map_or(0, |entry| entry.1);
            if restored - baseline.exactly_restored < margin {
                failures.push(format!("{name}/{mode}: the margin over the baseline pair"));
            }
            if mode == "early_off" && restored.to::<f64>() < RECEIPT_MIN_RESTORED_SHARE * candidate.initially_wrong.to::<f64>() {
                failures.push(format!("{name}/{mode}: the share restored"));
            }
        }
    }
    Ok(failures)
}

/// The floors of the program's quality test (`QUALITY_FLOORS`) on what the sealed test may show spoiled; the rest of the
/// file is for other tests. The installed pair is held to them once installed, so a candidate past one is no pair to install.
#[derive(Deserialize)]
struct DamageFloors {
    #[serde(rename = "RECEIPT_MAX_CORRUPTIONS")]
    corruptions: i64,
    /// What the next pair may spoil, where the installed one was let through with more than that: the candidate is held
    /// to it, the installed pair to `corruptions`.
    #[serde(rename = "RECEIPT_MAX_CORRUPTIONS_NEXT_PAIR", default)]
    next_corruptions: Option<i64>,
    #[serde(rename = "RECEIPT_MAX_EXECUTION_ERRORS")]
    execution_errors: i64,
    #[serde(rename = "RECEIPT_MAX_LENGTH_MISMATCHES")]
    length_mismatches: i64,
    #[serde(rename = "RECEIPT_MAX_CORRECTION_LAYOUT_MISMATCHES")]
    correction_layout_mismatches: i64,
}

fn damage_floors(root: &Path) -> Result<DamageFloors, String> {
    typed::<DamageFloors, _>(&read_json(&root.join(QUALITY_FLOORS))?).map_err(|error| format!("{QUALITY_FLOORS}: {error}"))
}

/// `damage_shortfall`: where the sealed test shows the candidate spoiling more than the quality floors allow, by default and
/// with the early switch off, as the program's quality test reads the receipt after the install.
fn damage_shortfall(report: &Report, floors: &DamageFloors) -> Vec<String> {
    let mut failures = Vec::new();
    for (name, profile) in report.profiles.iter().flat_map(Profiles::each) {
        for (mode, candidate) in [("default", &profile.counts.candidate), ("early_off", &profile.early_off.counts.candidate)] {
            for (what, count, floor) in [
                ("correct rows spoiled", candidate.correct_text_corruptions, floors.next_corruptions.unwrap_or(floors.corruptions)),
                ("execution errors", candidate.execution_errors, floors.execution_errors),
                ("length mismatches", candidate.length_mismatches, floors.length_mismatches),
                ("correction layout mismatches", candidate.correction_layout_mismatches, floors.correction_layout_mismatches),
            ] {
                if count > floor {
                    failures.push(format!("{name}/{mode}: {count} {what}, the quality floor allows {floor}"));
                }
            }
        }
    }
    failures
}

/// `promote`: the checks, the sealed test (once), the install and the receipt.
pub fn promote(request: &PromoteRequest<'_>) -> Result<i32, String> {
    let failures = preflight(request)?;
    if !failures.is_empty() {
        println!("not ready for the sealed test; no test byte was read:");
        for failure in &failures {
            println!("  - {failure}");
        }
        return Ok(1);
    }
    println!("every check holds");
    if request.check_only {
        return Ok(0);
    }
    let root = request.root;
    let resource_dir = root.join("resources");
    let (artifact, seal, prefix, prefix_seal) = (request.candidate.join(CONTEXT_ARTIFACT), request.candidate.join(CONTEXT_SEAL), request.prefix_candidate.join(PREFIX_ARTIFACT), request.prefix_candidate.join(PREFIX_SEAL));
    let evaluation = EvaluationRequest { root, resource_dir: &resource_dir, artifact: &artifact, seal: &seal, prefix: &prefix, prefix_seal: &prefix_seal, corpus: request.corpus, split: "test", output: request.report, ledger: request.ledger, jobs: request.jobs, unsealed: false, cache: None };
    let report = if request.report.exists() { typed::<Report, _>(&read_json(request.report)?)? } else { evaluate(&evaluation)? };
    // A report without the first plans of a profile is no test a receipt can be made of: that is said first.
    let shortfall = restoration_shortfall(&report)?;
    // A report read back from its file is held to its own gates as well as to what it says of itself: a pair goes in only
    // when every gate of both profiles holds.
    let every_gate_held = report.profiles.as_ref().is_some_and(|profiles| profiles.each().iter().all(|(_, profile)| profile.every_gate_held()));
    if !report.promotion_passed || !every_gate_held {
        println!("the sealed test did not pass; nothing is installed");
        return Ok(1);
    }
    if !shortfall.is_empty() {
        println!("the sealed test leaves the candidate short of the release receipt's restoration floors ({}); nothing is installed and the developer-chat test is not read", shortfall.join("; "));
        return Ok(1);
    }
    let damage = damage_shortfall(&report, &damage_floors(root)?);
    if !damage.is_empty() {
        println!("the sealed test shows the candidate past the quality floors ({}); nothing is installed and the developer-chat test is not read", damage.join("; "));
        return Ok(1);
    }
    // The developer-chat test, while the released pair is still the installed one it is compared with.
    let released = root.join(INSTALLED_CONTEXT);
    let baseline = root.join("model/context_v3/baseline-context-v1.json");
    let output = request.report.with_file_name("devchat-test.json");
    let result = devchat(&DevchatRequest { root, resource_dir: &resource_dir, split: "test", directory: request.devchat_directory, candidate: &artifact, released: &released, baseline: &baseline, output: &output, ledger: request.devchat_ledger, sequences_ledger: request.ledger, workers: request.jobs, check_only: false })?;
    if !result["floors"].as_object().is_some_and(|floors| floors.values().all(|value| value == &Value::Bool(true))) {
        println!("the sealed developer-chat test did not pass; nothing is installed");
        return Ok(1);
    }
    for (source, target) in installed_files(request) {
        std::fs::copy(&source, root.join(target)).map_err(|error| error.to_string())?;
    }
    // The receipt is an immutable record: the one of the replaced pair goes first, and with it the record of the sources
    // that pair was taken over to.
    let receipt_path = root.join(RECEIPT);
    let _ = std::fs::remove_file(&receipt_path);
    let _ = std::fs::remove_file(root.join(crate::reseal::RECORD));
    let (installed_seal, installed_prefix, installed_prefix_seal) = (root.join(INSTALLED_CONTEXT_SEAL), root.join(INSTALLED_PREFIX), root.join(INSTALLED_PREFIX_SEAL));
    let installed = EvaluationRequest { artifact: &released, seal: &installed_seal, prefix: &installed_prefix, prefix_seal: &installed_prefix_seal, ..evaluation };
    let receipt = export_receipt(&installed, request.report, request.devchat_ledger, &receipt_path)?;
    validate_receipt(&receipt, &released, root, &installed_prefix, &resource_dir.join("models"))?;
    println!("installed {}", receipt["model_version"].as_str().unwrap_or(""));
    Ok(0)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::evaluate::Earliness;
    use crate::sequence_report::{AllPairs, EarlyOff, EarlySwitches, FirstBlock, FirstGates, Gated, Gates, PairCounts, Profile};

    fn comparison(text: &str) -> Comparison {
        ks_text::json::loads(text).expect("a comparison")
    }

    #[test]
    fn a_candidate_that_nets_less_on_the_calibration_than_the_installed_pair_falls_short_in_that_profile() {
        let scored = |installed: i64, candidate: i64| format!(r#"{{"installed": {{"by_class": {{"all": {{"net": {installed}}}}}}}, "candidate": {{"by_class": {{"all": {{"net": {candidate}}}}}}}}}"#);
        let both = comparison(&format!(r#"{{"calibration": {{"portable": {}, "reference_hunspell": {}}}, "development": {{}}}}"#, scored(13816, 13824), scored(13862, 13861)));
        assert_eq!(calibration_shortfall(&both), ["reference_hunspell"]);
        // Breaking even holds; a candidate the comparison does not name nets nothing.
        let even = comparison(&format!(r#"{{"calibration": {{"portable": {}}}}}"#, scored(5, 5)));
        assert!(calibration_shortfall(&even).is_empty());
        let unnamed = comparison(r#"{"calibration": {"portable": {"installed": {"by_class": {"all": {"net": 0}}}}}}"#);
        assert_eq!(calibration_shortfall(&unnamed), ["portable"]);
    }

    /// The default mode is held to its first plans, not to its sequences; early_off is held as before; a report without
    /// first plans holds no floor at all.
    #[test]
    fn the_default_floor_is_read_from_the_first_plans() {
        let counts = |candidate: i64, baseline: i64| Gated { candidate: PairCounts { exactly_restored: candidate, initially_wrong: candidate, ..PairCounts::default() }, baseline: PairCounts { exactly_restored: baseline, ..PairCounts::default() } };
        let held = || Gates {
            correct_text_preserved: true,
            length_preserved: true,
            net_restorations_at_least_baseline: true,
            enough_documents_us: true,
            enough_documents_ru: true,
            execution_succeeded: true,
            correction_layouts_match: true,
        };
        let profile = |sequences: Gated<PairCounts>, first: Gated<PairCounts>, control: Gated<PairCounts>| {
            let by_pair = |pairs: Gated<PairCounts>| AllPairs { baseline: pairs.baseline.clone(), candidate: pairs.candidate.clone(), candidate_context_baseline_prefix: pairs.candidate, installed: pairs.baseline };
            let none = || Gated { baseline: Vec::new(), candidate: Vec::new() };
            Profile {
                counts: sequences,
                cases: none(),
                gates: held(),
                ablation: None,
                installed: None,
                first: Some(FirstBlock {
                    counts: by_pair(first),
                    earliness: AllPairs { baseline: Earliness::default(), candidate: Earliness::default(), candidate_context_baseline_prefix: Earliness::default(), installed: Earliness::default() },
                    cases: AllPairs { baseline: Vec::new(), candidate: Vec::new(), candidate_context_baseline_prefix: Vec::new(), installed: Vec::new() },
                    gates: FirstGates { net_restorations_at_least_baseline: true, correct_text_preserved: true, length_preserved: true },
                    earliness_by_layout: None,
                    against_installed: None,
                }),
                early_off: EarlyOff { counts: control, cases: none(), gates: held() },
            }
        };
        let report = |sequences: Gated<PairCounts>, first: Gated<PairCounts>| {
            let same = || profile(sequences.clone(), first.clone(), counts(10, 9));
            Report {
                schema_version: 1,
                split: "test".to_owned(),
                identity: ks_text::json::loads(r#"{"unsealed": true}"#).expect("a tree"),
                protocol: ks_text::json::loads(r#"{"version": 5}"#).expect("a tree"),
                gate_policy: ks_text::json::loads("{}").expect("a tree"),
                promotion_passed: true,
                installed_reference: None,
                selection: None,
                profiles: Some(Profiles { portable: same(), reference_hunspell: same() }),
                execution_error: None,
                scope: None,
            }
        };
        let short = |profile: &str| vec![format!("{profile}/default: the margin over the baseline pair")];
        let mut names = short("portable");
        names.extend(short("reference_hunspell"));
        assert_eq!(restoration_shortfall(&report(counts(9, 9), counts(5, 6))).expect("first plans"), names);
        assert!(restoration_shortfall(&report(counts(5, 6), counts(6, 6))).expect("first plans").is_empty());
        // early_off keeps its margin of one row and its share.
        let mut behind = report(counts(9, 9), counts(6, 6));
        for (_, profile) in behind.profiles.iter_mut().flat_map(Profiles::each_mut) {
            profile.early_off.counts = counts(9, 9);
        }
        assert_eq!(restoration_shortfall(&behind).expect("first plans"), ["portable/early_off: the margin over the baseline pair", "reference_hunspell/early_off: the margin over the baseline pair"]);
        // No first plans: not zeros that would hold the floor of no margin.
        let mut without = report(counts(6, 6), counts(6, 6));
        without.profiles.as_mut().expect("the profiles").reference_hunspell.first = None;
        assert!(restoration_shortfall(&without).expect_err("no first plans").starts_with("reference_hunspell: the report holds no first plans"));
        // Every gate of a profile: the two blocks of protocol-4 plans, the first plans and, where the profile states it,
        // the candidate pair against the installed pair. A profile without first plans holds none.
        let whole = report(counts(6, 6), counts(6, 6));
        let gated = &whole.profiles.as_ref().expect("the profiles").portable;
        assert!(gated.every_gate_held());
        assert!(!without.profiles.as_ref().expect("the profiles").reference_hunspell.every_gate_held());
        let held_after = |edit: &dyn Fn(&mut Profile)| {
            let mut changed = gated.clone();
            edit(&mut changed);
            changed.every_gate_held()
        };
        assert!(!held_after(&|profile| profile.gates.length_preserved = false));
        assert!(!held_after(&|profile| profile.early_off.gates.execution_succeeded = false));
        assert!(!held_after(&|profile| profile.first.as_mut().expect("the first plans").gates.correct_text_preserved = false));
        let against = |left: i64| crate::evaluate::against_installed(EarlySwitches { false_early_left: left, ..EarlySwitches::default() }, EarlySwitches::default(), true);
        assert!(held_after(&|profile| profile.first.as_mut().expect("the first plans").against_installed = Some(against(0))));
        assert!(!held_after(&|profile| profile.first.as_mut().expect("the first plans").against_installed = Some(against(1))));
        // The damage the quality floors allow, by default and with the early switch off.
        let mut floors = DamageFloors { corruptions: 1, next_corruptions: None, execution_errors: 0, length_mismatches: 0, correction_layout_mismatches: 0 };
        let mut spoiled = report(counts(6, 6), counts(6, 6));
        assert!(damage_shortfall(&spoiled, &floors).is_empty());
        let portable = &mut spoiled.profiles.as_mut().expect("the profiles").portable;
        portable.counts.candidate.correct_text_corruptions = 2;
        portable.counts.candidate.length_mismatches = 1;
        portable.early_off.counts.candidate.execution_errors = 1;
        portable.early_off.counts.candidate.correction_layout_mismatches = 1;
        assert_eq!(damage_shortfall(&spoiled, &floors), [
            "portable/default: 2 correct rows spoiled, the quality floor allows 1",
            "portable/default: 1 length mismatches, the quality floor allows 0",
            "portable/early_off: 1 execution errors, the quality floor allows 0",
            "portable/early_off: 1 correction layout mismatches, the quality floor allows 0",
        ]);
        // A floor for the next pair holds the candidate where the installed pair was let through with more.
        floors.next_corruptions = Some(2);
        assert_eq!(damage_shortfall(&spoiled, &floors).len(), 3);
        // The tree's own floors are read; a file that is not the floors is refused.
        assert!(damage_floors(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).is_ok());
        let folder = std::env::temp_dir().join(format!("ks-floors-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("crates/ks-train/tests/data")).expect("a folder");
        std::fs::write(folder.join(QUALITY_FLOORS), "{}").expect("a file");
        assert!(damage_floors(&folder).is_err_and(|error| error.starts_with(QUALITY_FLOORS)));
        std::fs::remove_dir_all(&folder).expect("cleaned");
    }
}
