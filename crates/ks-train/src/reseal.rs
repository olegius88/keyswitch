//! The installed pair taken over to changed sources of the program, where the program types as it did (`reseal`).
//!
//! The receipt of a pair pins the sources its sealed test was typed by, so a change of them waits for the next pair, and a
//! repair that has nothing to do with the models waited days. A sealed test may be read once, and what it says of a pair it
//! says of the program too: a program that types otherwise needs a test of its own (`promote`). One that types the same does
//! not, and that is what this checks, against the answers the program of the receipt left (`answers`): the development
//! sequences in both modes, the development messages of the developer chat in every way of typing them, every stream of the
//! owner's typing with and without Hunspell. Not one line may differ, right or wrong. The two models are fitted again as
//! well and must come out byte for byte.
//!
//! What is written (`RECORD`) stands beside the receipt and never in it: the receipt stays what the test said and by which
//! sources. The answers hold what people typed and stay on this machine; the record keeps their counts.
use crate::corpus::{LOCK_PIN, checksum};
use crate::evaluate::{EvaluationRequest, evaluate};
use crate::fit::{FitRequest, NoStages, fit, provenance};
use crate::prefix::PrefixRequest;
use ks_replay::harness::{Bundle, reference_tree};
use ks_replay::runner::replay_batteries;
use ks_text::{Indent, JsonOptions, json};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The record of a pair taken over, beside its receipt; `promote` removes it with the receipt of the pair it replaces.
pub const RECORD: &str = "model/context_v3/reseal.json";
const RECEIPT: &str = "model/context_v3/release-receipt.json";
const RECIPE: &str = "model/context_v3/recipe.json";
const CONTEXT: &str = "resources/models/context_policy_v1.json";
const CONTEXT_SEAL: &str = "model/context_v3/candidate-seal.json";
const PREFIX: &str = "resources/models/prefix_policy_v1.json";
const PREFIX_SEAL: &str = "model/prefix_v2/candidate-seal.json";
const FIELD_MANIFEST: &str = ".t/field/manifest.json";
const SCHEMA: i64 = 1;

/// The files of a folder of answers: the sources of the program that gave them, then the answers.
const PROGRAM: &str = "program.json";
const SEQUENCES: &str = "sequences.json";
const MESSAGES: &str = "messages.json";
const FIELD: &str = "field.json";
const FIELD_SPELLED: &str = "field-speller.json";
const ANSWERS: [&str; 4] = [SEQUENCES, MESSAGES, FIELD, FIELD_SPELLED];

/// The development messages of the developer chat are typed as its development exam types them.
const MESSAGES_RECIPE: &str = r#"{"seed": "reseal-v1", "kinds": ["comment"], "count": 1000000, "russian_share": 0.25}"#;

type Pins = BTreeMap<String, String>;

/// What a program is asked, and the tree it is.
pub struct AnswersRequest<'a> {
    pub root: &'a Path,
    /// The corpus the pair was fitted on: its development sequences are typed, and the refit reads it.
    pub corpus: &'a Path,
    /// The development messages of the developer chat.
    pub messages: &'a Path,
    /// The tree whose private folder holds the owner's typing.
    pub field_root: &'a Path,
    pub ledger: &'a Path,
    pub jobs: usize,
}

pub struct ResealRequest<'a> {
    pub answers: AnswersRequest<'a>,
    /// The folder `answers` wrote in the tree the pair was released from.
    pub released: &'a Path,
    /// The recipe the installed prefix model was fitted by.
    pub prefix_recipe: &'a Path,
}

/// A source whose bytes are not the receipt's: none before, or none now, where the file was added or removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub was: Option<String>,
    pub now: Option<String>,
}

/// How much was typed by both programs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub sequences: i64,
    pub messages: i64,
    pub field_words: i64,
    pub field_words_with_hunspell: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub schema_version: i64,
    pub scope: String,
    /// The receipt this record stands beside.
    pub receipt_sha256: String,
    /// What both fits gave again, as the receipt names them.
    pub context_sha256: String,
    pub prefix_sha256: String,
    pub changed: BTreeMap<String, Change>,
    pub typed_alike: Counts,
}

#[derive(Deserialize)]
struct Receipt {
    artifact_sha256: String,
    prefix_artifact_sha256: String,
    provenance: Pins,
}

#[derive(Deserialize)]
struct FieldManifest {
    batteries: BTreeMap<String, PathBuf>,
}

/// The rows of a file of answers, for their number.
#[derive(Deserialize)]
struct Rows {
    rows: Vec<IgnoredAny>,
}

const SCOPE: &str = "The pair of the receipt beside this record, with the changed sources named here in the place of the ones its sealed test was typed by. The test was not read again and says nothing of these sources itself: the program of the receipt and the program of this tree typed the same development sequences, development messages and recorded typing, and every line came out the same; both models were fitted again from this tree byte for byte.";

fn read<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    json::loads(bytes).map_err(|error| format!("{}: {error}", path.display()))
}

fn write<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let text = json::dumps(value, &JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(1)), ..JsonOptions::default() }) + "\n";
    std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

/// A new folder only this user can open: the answers hold what people typed.
fn private_folder(path: &Path) -> Result<(), String> {
    let mut folder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    folder.create(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// `answers`: everything the program of a tree is asked, typed and written to the new folder `output`.
pub fn answers(request: &AnswersRequest<'_>, output: &Path) -> Result<Counts, String> {
    let (root, resource_dir) = (request.root, request.root.join("resources"));
    // The owner's typing is replayed with the models of the tree this program was built in.
    if root.canonicalize().map_err(|error| format!("{}: {error}", root.display()))? != reference_tree().canonicalize().unwrap_or_default() {
        return Err(format!("this program was built in {}, not in the tree it is asked about", reference_tree().display()));
    }
    private_folder(output)?;
    write(&output.join(PROGRAM), &provenance(root, &root.join(RECIPE))?)?;
    let (context, seal, prefix, prefix_seal, whole) = (root.join(CONTEXT), root.join(CONTEXT_SEAL), root.join(PREFIX), root.join(PREFIX_SEAL), output.join("report.json"));
    let report = evaluate(&EvaluationRequest {
        root,
        resource_dir: &resource_dir,
        artifact: &context,
        seal: &seal,
        prefix: &prefix,
        prefix_seal: &prefix_seal,
        corpus: request.corpus,
        split: "development",
        output: &whole,
        ledger: request.ledger,
        jobs: request.jobs,
        unsealed: true,
        cache: None,
    })?;
    // The report names itself and its protocol; its profiles are what was typed.
    std::fs::remove_file(&whole).map_err(|error| error.to_string())?;
    write(&output.join(SEQUENCES), &report.profiles)?;
    let recipe = json::loads(MESSAGES_RECIPE).map_err(|error| error.to_string())?;
    crate::mixed::evaluate(&resource_dir, request.messages, &recipe, None, &context, &output.join(MESSAGES), request.jobs)?;
    let manifest: FieldManifest = read(&request.field_root.join(FIELD_MANIFEST))?;
    let batteries: Vec<(String, PathBuf)> = manifest.batteries.into_iter().map(|(name, path)| (name, request.field_root.join(path))).collect();
    let spellers = ks_hunspell::hunspell_speller(ks_config::history::data_dir());
    let mut words = [0; 2];
    for (count, (file, shared)) in words.iter_mut().zip([(FIELD, Bundle::load(None)), (FIELD_SPELLED, Bundle::with_speller(None, &spellers)?)]) {
        let reports = replay_batteries(&shared, &batteries, request.jobs);
        shared.clean();
        *count = reports.values().map(|report| i64::try_from(report.rows.len()).unwrap_or(i64::MAX)).sum();
        write(&output.join(file), &reports)?;
    }
    let messages: Rows = read(&output.join(MESSAGES))?;
    Ok(Counts {
        sequences: report.selection.map_or(0, |selection| selection.selected_rows),
        messages: i64::try_from(messages.rows.len()).unwrap_or(i64::MAX),
        field_words: words[0],
        field_words_with_hunspell: words[1],
    })
}

/// A source of the program, the only thing that may change under an installed pair: its code, and the versions of the
/// libraries it is built with. The data and the recipes a pair is fitted on make another pair.
fn is_source(name: &str) -> bool {
    name == LOCK_PIN || (name.starts_with("crates/") && name.contains("/src/"))
}

/// The sources of `program` that are not the ones `receipt` pins; an error names a pinned file of another kind that differs.
/// A file the receipt pins and the program's own list leaves out is data, held to its bytes by the receipt's check.
fn changes(receipt: &Pins, program: &Pins) -> Result<BTreeMap<String, Change>, String> {
    let names: BTreeSet<&String> = receipt.keys().chain(program.keys()).collect();
    let mut changed = BTreeMap::new();
    for name in names {
        let (was, now) = (receipt.get(name), program.get(name));
        if was == now || (now.is_none() && !is_source(name)) {
            continue;
        }
        if !is_source(name) {
            return Err(format!("{name} is not the one the receipt pins: that is another pair, to be fitted and tested"));
        }
        changed.insert(name.clone(), Change { was: was.cloned(), now: now.cloned() });
    }
    Ok(changed)
}

/// The files of answers that differ, each with the number of lines that do.
fn differences(released: &Path, candidate: &Path) -> Result<Vec<String>, String> {
    let text = |path: PathBuf| std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()));
    let mut differing = Vec::new();
    for file in ANSWERS {
        let (theirs, ours) = (text(released.join(file))?, text(candidate.join(file))?);
        if theirs != ours {
            let lines = theirs.lines().zip(ours.lines()).filter(|(theirs, ours)| theirs != ours).count() + theirs.lines().count().abs_diff(ours.lines().count());
            differing.push(format!("{file}: {lines} lines"));
        }
    }
    Ok(differing)
}

/// Both models fitted again from the tree: each must be the installed one byte for byte.
fn refitted(request: &ResealRequest<'_>, receipt: &Receipt, scratch: &Path) -> Result<(), String> {
    let AnswersRequest { root, corpus, ledger, jobs, .. } = request.answers;
    let (resource_dir, recipe) = (root.join("resources"), root.join(RECIPE));
    let (context, prefix) = (scratch.join("context"), scratch.join("prefix"));
    fit(&FitRequest { root, resource_dir: &resource_dir, recipe: &recipe, corpus, output: &context, ledger, jobs }, &mut NoStages)?;
    crate::prefix::fit(&PrefixRequest { root, resource_dir: &resource_dir, recipe: request.prefix_recipe, output: &prefix, jobs, reuse_installed: false, frames_cache: None, development_only: false })?;
    for (file, installed) in [(context.join("context-action.json"), &receipt.artifact_sha256), (prefix.join("prefix-candidate.json"), &receipt.prefix_artifact_sha256)] {
        if &checksum(&file)? != installed {
            return Err(format!("{} fitted by this tree is not the installed model: that is another pair, to be tested", file.file_name().unwrap_or_default().display()));
        }
    }
    Ok(())
}

/// `reseal`: the checks above, and the record beside the receipt.
pub fn reseal(request: &ResealRequest<'_>) -> Result<Record, String> {
    let root = request.answers.root;
    let receipt: Receipt = read(&root.join(RECEIPT))?;
    let released: Pins = read(&request.released.join(PROGRAM))?;
    if released.is_empty() || !changes(&receipt.provenance, &released)?.is_empty() {
        return Err("the released answers were not given by the program the receipt names".to_owned());
    }
    let changed = changes(&receipt.provenance, &provenance(root, &root.join(RECIPE))?)?;
    if changed.is_empty() {
        return Err("the sources are the ones the receipt pins: there is nothing to take the pair over to".to_owned());
    }
    let scratch = std::env::temp_dir().join(format!("keyswitch-reseal-{}", std::process::id()));
    private_folder(&scratch)?;
    let typed = scratch.join("answers");
    let checked = answers(&request.answers, &typed).and_then(|counts| {
        let differing = differences(request.released, &typed)?;
        if !differing.is_empty() {
            return Err(format!("this program types otherwise than the one the sealed test was typed by ({}): it needs a sealed test of its own", differing.join(", ")));
        }
        refitted(request, &receipt, &scratch).map(|()| counts)
    });
    let _ = std::fs::remove_dir_all(&scratch);
    let record = Record {
        schema_version: SCHEMA,
        scope: SCOPE.to_owned(),
        receipt_sha256: checksum(&root.join(RECEIPT))?,
        context_sha256: receipt.artifact_sha256,
        prefix_sha256: receipt.prefix_artifact_sha256,
        changed,
        typed_alike: checked?,
    };
    write(&root.join(RECORD), &record)?;
    Ok(record)
}

/// The sources the installed pair is held to: the receipt's, with the ones its record of a takeover names in their place.
/// None when the tree holds no record, or when the receipt asked about (`provenance`, the sources it pins) is not the tree's:
/// the record stands beside the one receipt, and any other is held to its own sources.
pub fn pinned_sources(root: &Path, provenance: &Pins) -> Result<Option<Pins>, String> {
    let path = root.join(RECORD);
    if !path.exists() {
        return Ok(None);
    }
    let (record, receipt): (Record, Receipt) = (read(&path)?, read(&root.join(RECEIPT))?);
    let Counts { sequences, messages, field_words, field_words_with_hunspell } = record.typed_alike;
    if record.schema_version != SCHEMA || record.scope != SCOPE || [sequences, messages, field_words, field_words_with_hunspell].iter().any(|count| *count <= 0) {
        return Err("unsupported record of a pair taken over to changed sources".to_owned());
    }
    if record.receipt_sha256 != checksum(&root.join(RECEIPT))? || record.context_sha256 != receipt.artifact_sha256 || record.prefix_sha256 != receipt.prefix_artifact_sha256 {
        return Err("the record of changed sources stands beside another receipt".to_owned());
    }
    if &receipt.provenance != provenance {
        return Ok(None);
    }
    let mut pins = receipt.provenance;
    for (name, Change { was, now }) in record.changed {
        if !is_source(&name) || was == now || pins.get(&name) != was.as_ref() {
            return Err(format!("the record of changed sources names {name} otherwise than the receipt does"));
        }
        match now {
            Some(digest) => pins.insert(name, digest),
            None => pins.remove(&name),
        };
    }
    Ok(Some(pins))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn pins(entries: &[(&str, &str)]) -> Pins {
        entries.iter().map(|(name, digest)| ((*name).to_owned(), (*digest).to_owned())).collect()
    }

    fn change(was: Option<&str>, now: Option<&str>) -> Change {
        Change { was: was.map(str::to_owned), now: now.map(str::to_owned) }
    }

    #[test]
    fn only_code_and_library_versions_may_change_under_a_pair() {
        let receipt = pins(&[("crates/ks-engine/src/a.rs", "1"), ("crates/ks-engine/src/gone.rs", "2"), (LOCK_PIN, "3"), ("resources/identifiers.json", "4"), ("model/context_v3/recipe.json", "5"), ("a/corpus.json", "6")]);
        // A pinned file the program's own list leaves out is left to the receipt's check; the same sources change nothing.
        let same: Pins = receipt.iter().filter(|(name, _)| name.as_str() != "a/corpus.json").map(|(name, digest)| (name.clone(), digest.clone())).collect();
        assert_eq!(changes(&receipt, &same), Ok(BTreeMap::new()));
        let mut program = same.clone();
        program.insert("crates/ks-engine/src/a.rs".to_owned(), "9".to_owned());
        program.remove("crates/ks-engine/src/gone.rs");
        program.insert("crates/ks-engine/src/new.rs".to_owned(), "8".to_owned());
        program.insert(LOCK_PIN.to_owned(), "7".to_owned());
        let expected = BTreeMap::from([
            ("crates/ks-engine/src/a.rs".to_owned(), change(Some("1"), Some("9"))),
            ("crates/ks-engine/src/gone.rs".to_owned(), change(Some("2"), None)),
            ("crates/ks-engine/src/new.rs".to_owned(), change(None, Some("8"))),
            (LOCK_PIN.to_owned(), change(Some("3"), Some("7"))),
        ]);
        assert_eq!(changes(&receipt, &program), Ok(expected));
        // Data, a recipe, a table the receipt does not know: another pair.
        for (name, digest) in [("resources/identifiers.json", "9"), ("model/context_v3/recipe.json", "9"), ("resources/models/new-table.json", "9"), ("crates/ks-engine/Cargo.toml", "9")] {
            let mut other = same.clone();
            other.insert(name.to_owned(), digest.to_owned());
            assert!(changes(&receipt, &other).is_err_and(|error| error.starts_with(name) && error.contains("another pair")));
        }
    }

    #[test]
    fn answers_that_differ_are_named_with_the_lines_that_do() {
        let folder = std::env::temp_dir().join(format!("ks-reseal-{}", std::process::id()));
        let (released, candidate) = (folder.join("released"), folder.join("candidate"));
        for side in [&released, &candidate] {
            std::fs::create_dir_all(side).expect("a folder");
            for file in ANSWERS {
                std::fs::write(side.join(file), "one\ntwo\n").expect("a file");
            }
        }
        assert_eq!(differences(&released, &candidate), Ok(Vec::new()));
        std::fs::write(candidate.join(FIELD), "one\nother\n").expect("a file");
        std::fs::write(candidate.join(MESSAGES), "one\ntwo\nthree\nfour\n").expect("a file");
        assert_eq!(differences(&released, &candidate), Ok(vec![format!("{MESSAGES}: 2 lines"), format!("{FIELD}: 1 lines")]));
        std::fs::remove_file(released.join(SEQUENCES)).expect("the file goes");
        assert!(differences(&released, &candidate).is_err_and(|error| error.contains(SEQUENCES)));
        std::fs::remove_dir_all(&folder).expect("cleaned");
    }

    #[test]
    fn a_record_holds_only_beside_its_receipt_and_only_for_what_it_names() {
        let root = std::env::temp_dir().join(format!("ks-reseal-record-{}", std::process::id()));
        std::fs::create_dir_all(root.join("model/context_v3")).expect("a folder");
        let source = "crates/ks-engine/src/a.rs";
        std::fs::write(root.join(RECEIPT), format!(r#"{{"artifact_sha256": "c", "prefix_artifact_sha256": "p", "provenance": {{"{source}": "1", "crates/ks-engine/src/gone.rs": "2", "resources/identifiers.json": "4"}}}}"#)).expect("a receipt");
        let theirs = pins(&[(source, "1"), ("crates/ks-engine/src/gone.rs", "2"), ("resources/identifiers.json", "4")]);
        assert_eq!(pinned_sources(&root, &theirs), Ok(None));
        let held = || Record {
            schema_version: SCHEMA,
            scope: SCOPE.to_owned(),
            receipt_sha256: checksum(&root.join(RECEIPT)).expect("a checksum"),
            context_sha256: "c".to_owned(),
            prefix_sha256: "p".to_owned(),
            changed: BTreeMap::from([(source.to_owned(), change(Some("1"), Some("9"))), ("crates/ks-engine/src/gone.rs".to_owned(), change(Some("2"), None)), ("crates/ks-engine/src/new.rs".to_owned(), change(None, Some("8")))]),
            typed_alike: Counts { sequences: 1, messages: 1, field_words: 1, field_words_with_hunspell: 1 },
        };
        let told = |record: &Record| {
            write(&root.join(RECORD), record).expect("a record");
            pinned_sources(&root, &theirs)
        };
        assert_eq!(told(&held()), Ok(Some(pins(&[(source, "9"), ("crates/ks-engine/src/new.rs", "8"), ("resources/identifiers.json", "4")]))));
        // A receipt that pins other sources than the tree's is not the one the record stands beside: it keeps its own.
        assert_eq!(pinned_sources(&root, &pins(&[(source, "1")])), Ok(None));
        // Another version, a comparison that typed nothing, another receipt or another model.
        assert!(told(&Record { schema_version: 2, ..held() }).is_err_and(|error| error.starts_with("unsupported record")));
        assert!(told(&Record { scope: "a sealed test".to_owned(), ..held() }).is_err_and(|error| error.starts_with("unsupported record")));
        assert!(told(&Record { typed_alike: Counts { field_words: 0, ..held().typed_alike }, ..held() }).is_err_and(|error| error.starts_with("unsupported record")));
        for other in [Record { receipt_sha256: "x".to_owned(), ..held() }, Record { context_sha256: "x".to_owned(), ..held() }, Record { prefix_sha256: "x".to_owned(), ..held() }] {
            assert!(told(&other).is_err_and(|error| error.contains("another receipt")));
        }
        // A change of what is no source, a change of nothing, a change from what the receipt does not pin.
        for (name, named) in [("resources/identifiers.json", change(Some("4"), Some("5"))), (source, change(Some("1"), Some("1"))), (source, change(Some("7"), Some("9")))] {
            assert!(told(&Record { changed: BTreeMap::from([(name.to_owned(), named)]), ..held() }).is_err_and(|error| error.contains("otherwise than the receipt")));
        }
        std::fs::remove_dir_all(&root).expect("cleaned");
    }
}
