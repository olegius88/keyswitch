//! The pairs of a prefix model of schema six and the starts of three and four keys: how the texts are counted, what the counts make of
//! a start, and the artifact with their rows (`ks_train::prefix_pairs`).
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use flate2::Compression;
use flate2::write::GzEncoder;
use ks_context::prefix_schema::VersionedPrefixModel;
use ks_train::artifact::canonical_of;
use ks_train::prefix_pairs::{CountRequest, Counted, PairCounts, PairOptions, SlipShares, Starts, added, count, rows};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

fn scratch(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("prefix-pairs-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

fn messages(path: &Path, texts: &[&str]) -> PathBuf {
    #[derive(Serialize)]
    struct Message<'a> {
        qid: u32,
        text: &'a str,
    }
    let mut packed = GzEncoder::new(Vec::new(), Compression::default());
    for (qid, text) in (0..).zip(texts) {
        writeln!(packed, "{}", ks_text::json::dumps(&Message { qid, text }, &ks_text::JsonOptions::default())).expect("in memory");
    }
    std::fs::write(path, packed.finish().expect("in memory")).expect("a file");
    path.to_path_buf()
}

fn trainer(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ks-train")).arg("prefix-pairs").args(arguments).output().expect("the trainer starts")
}

fn starts(words: u64, pairs: &[(&str, u64)]) -> Starts {
    Starts { words, starts: pairs.iter().map(|(pair, count)| ((*pair).to_owned(), *count)).collect() }
}

#[test]
fn words_are_counted_by_their_first_letters_as_they_are_typed() {
    let folder = scratch("count");
    let first = messages(&folder.join("first.jsonl.gz"), &["Поставь qr-код и QRCode, поставь_x x_qr", "mp3 3mp ёлка qrкод Ёж а I 'qr' \"awk\" HTTP ФНС end.zip", "QString НАшли IDs iOS"]);
    let held = messages(&folder.join("held.jsonl.gz"), &["Order кода"]);
    let list = folder.join("list.txt");
    let news = folder.join("news-words.txt");
    std::fs::write(&news, "1\t!\t9\n2\tМВД\t40\n3\tМосква\t30\n4\tNASA\t20\n").expect("a list");
    std::fs::write(&list, "просто 700\nйкъмсяэ 23\nпока 50\nthe 900\n— 900\nда 60\n").expect("a list");
    let output = folder.join("pairs.json");
    let said = trainer(&[
        "--messages", first.to_str().expect("a path"), "--held-out", held.to_str().expect("a path"), "--subtitles", list.to_str().expect("a path"), "--least", "50", "--news", news.to_str().expect("a path"), "--origin", "the test", "--license",
        "CC0", "--output", output.to_str().expect("a path"),
    ]);
    assert!(said.status.success(), "{}", String::from_utf8_lossy(&said.stderr));
    assert!(String::from_utf8_lossy(&said.stdout).contains("messages: 7 Latin words, 5 Russian ones"), "{}", String::from_utf8_lossy(&said.stdout));
    let counts: PairCounts = ks_text::json::loads(std::fs::read(&output).expect("the counts")).expect("the counts");
    // Counted: `qr` of `qr-код`, `qrкод` and `'qr'`, and `mp` of `mp3`; not a word with capitals inside it (`QRCode`), one after a
    // letter of the other layout, a digit or an underscore (`код` of `qrкод`, `3mp`, `x_qr`), nor a letter by itself.
    // The quote that leads `'qr'` begins the keys of a name, and no word of its own; a double quote, which the end of its word closes, and the full stop inside `end.zip` lead none.
    assert_eq!(counts.messages.latin, starts(7, &[("mp", 1), ("qr", 3), ("aw", 1), ("awk", 1), ("'q", 1), ("'qr", 1), ("en", 1), ("end", 1), ("zi", 1), ("zip", 1)]));
    assert_eq!(counts.messages.russian, starts(5, &[("по", 2), ("пос", 2), ("пост", 2), ("ко", 1), ("код", 1), ("ёл", 1), ("ёлк", 1), ("ёлка", 1), ("ёж", 1)]));
    assert_eq!((counts.messages.latin_capitals, counts.messages.russian_capitals), (starts(1, &[("ht", 1), ("htt", 1), ("http", 1)]), starts(1, &[("фн", 1), ("фнс", 1)])));
    // Two capitals before two small letters: a name, and a word Shift was held too long for; an abbreviation with its ending is neither.
    assert_eq!((counts.messages.latin_names, counts.messages.russian_names), (starts(1, &[("qs", 1), ("qst", 1), ("qstr", 1)]), starts(1, &[("на", 1), ("наш", 1), ("нашл", 1)])));
    assert_eq!((counts.held_out.latin, counts.held_out.russian), (starts(1, &[("or", 1), ("ord", 1), ("orde", 1)]), starts(1, &[("ко", 1), ("код", 1), ("кода", 1)])));
    // A list is read by its counts, and what it holds fewer times than asked is left out.
    let listed = starts(810, &[("пр", 700), ("про", 700), ("прос", 700), ("по", 50), ("пок", 50), ("пока", 50), ("да", 60)]);
    assert_eq!((counts.subtitles.russian.clone(), counts.subtitles.latin.clone()), (listed, starts(900, &[("th", 900), ("the", 900)])));
    // Of the news the words in capitals alone.
    assert_eq!((counts.news.russian_capitals, counts.news.latin_capitals), (starts(40, &[("мв", 40), ("мвд", 40)]), starts(20, &[("na", 20), ("nas", 20), ("nasa", 20)])));
    assert_eq!((counts.news.russian.words, counts.news.license.as_str()), (0, "CC BY 4.0"));
    assert_eq!((counts.messages.license.as_str(), counts.messages.files.len()), ("CC0", 1));
    assert!(counts.subtitles.license.contains("CC BY-SA 4.0"));

    let refused = |messages: &[PathBuf], subtitles: &[PathBuf]| {
        let request = CountRequest { messages, held_out: &[], messages_origin: "", messages_license: "", subtitles, subtitles_least: 1, news: &[], output: &folder.join("none.json") };
        count(&request).expect_err("refused")
    };
    let (broken, bare, wordless) = (folder.join("broken.jsonl"), folder.join("bare.txt"), folder.join("wordless.txt"));
    std::fs::write(&broken, "{\"qid\": 1}\n").expect("a file");
    std::fs::write(&bare, "просто\n").expect("a file");
    std::fs::write(&wordless, "просто много\n").expect("a file");
    assert!(refused(std::slice::from_ref(&broken), &[]).contains("broken.jsonl"));
    for list in [&bare, &wordless] {
        assert!(refused(&[], std::slice::from_ref(list)).contains("no count in"));
    }
    assert!(refused(&[folder.join("absent.jsonl.gz")], &[]).contains("absent.jsonl.gz"));
    for wrong in ["1\tМВД\n", "1\tМВД\tмного\n"] {
        std::fs::write(&bare, wrong).expect("a file");
        let request = CountRequest { messages: &[], held_out: &[], messages_origin: "", messages_license: "", subtitles: &[], subtitles_least: 1, news: std::slice::from_ref(&bare), output: &folder.join("none.json") };
        assert!(count(&request).expect_err("refused").contains("no count in"));
    }
    let nowhere = CountRequest { messages: &[], held_out: &[], messages_origin: "", messages_license: "", subtitles: &[], subtitles_least: 1, news: &[], output: &folder.join("no/such/folder.json") };
    assert!(count(&nowhere).is_err());
    let failed = trainer(&["--messages", broken.to_str().expect("a path"), "--least", "1", "--origin", "", "--license", "", "--output", output.to_str().expect("a path")]);
    assert!(!failed.status.success() && String::from_utf8_lossy(&failed.stderr).contains("broken.jsonl"));
}

/// The words of a tree's term table, whose first letters stand beside the counts.
#[derive(Default, Serialize)]
struct Table {
    russian: BTreeMap<&'static str, u64>,
    cyrillic: BTreeMap<&'static str, u64>,
    latin: BTreeMap<&'static str, u64>,
    english: BTreeMap<&'static str, u64>,
}

/// The words texts write in capitals, by the kind of the texts.
#[derive(Default, Serialize)]
struct Capitals {
    technical_cyrillic: BTreeMap<&'static str, u64>,
    technical_latin: BTreeMap<&'static str, u64>,
    web_cyrillic: BTreeMap<&'static str, u64>,
    web_latin: BTreeMap<&'static str, u64>,
}

fn tree(name: &str, counts: &PairCounts, table: &Table) -> PathBuf {
    let root = scratch(name);
    std::fs::create_dir_all(root.join("resources/models")).expect("a folder");
    std::fs::write(root.join("resources/models/context-term-frequency.json"), canonical_of(table)).expect("a table");
    let capitals = Capitals {
        technical_cyrillic: [("ФНС", 90), ("ЗРЕ", 1)].into(),
        technical_latin: [("PHP", 900), ("API", 900), ("AYC", 9)].into(),
        web_cyrillic: [("ФНС", 90)].into(),
        ..Capitals::default()
    };
    std::fs::write(root.join("resources/models/context-capitals-frequency.json"), canonical_of(&capitals)).expect("a table");
    std::fs::write(root.join("pairs.json"), canonical_of(counts)).expect("the counts");
    root
}

fn counted(latin: Starts, russian: Starts) -> Counted {
    Counted { latin, russian, ..Counted::default() }
}

fn counts() -> PairCounts {
    PairCounts {
        schema_version: 2,
        kind: "prefix-pairs".to_owned(),
        messages: counted(starts(100_000, &[("qr", 900), ("or", 900), ("li", 900), ("vs", 900), ("a;", 0), ("gh", 1)]), starts(1_000_000, &[("пр", 50_000), ("мы", 9_000), ("эт", 9_000)])),
        subtitles: counted(starts(1_000_000, &[("th", 90_000)]), starts(1_000_000, &[("пр", 40_000), ("щк", 2_000)])),
        news: Counted::default(),
        held_out: counted(starts(1_000, &[("qr", 30), ("li", 5)]), starts(2_000_000, &[("йк", 4), ("дш", 1)])),
    }
}

fn options() -> PairOptions {
    PairOptions {
        counts: "pairs.json".to_owned(),
        wrong_layout_share: 0.05,
        unseen_words: 0.2,
        slips: SlipShares { neighbour: 0.0, missed: 0.0, swapped: 0.0, doubled: 0.0 },
        thresholds: [0.99, 0.99],
        most_turned_per_million: 10.0,
        starts_turned_per_million: [10.0, 10.0],
    }
}

/// The thresholds by length of the model the rows are added to.
const LENGTHS: [[f64; 2]; 3] = [[0.5, 0.5], [0.994, 0.9985], [0.994, 0.9985]];

fn table() -> Table {
    Table {
        russian: [("для", 900_000), ("простой", 100_000), ("мы", 10), ("ссора", 10), ("я", 10)].into(),
        cyrillic: [("простой", 1_000)].into(),
        latin: [("qr", 90), ("order", 90), ("list", 90), ("vs", 90), ("ghost", 700), ("c#", 10)].into(),
        english: [("order", 900), ("the", 90_000), ("3d", 10)].into(),
    }
}

#[test]
fn a_pair_switches_where_the_other_language_begins_words_so_and_the_typed_one_does_not() {
    let root = tree("rows", &counts(), &table());
    let (found, seal) = rows(&root, &options(), LENGTHS).expect("rows");
    let named = |found: &BTreeMap<String, [f64; 4]>| found.keys().map(String::as_str).filter(|name| name.starts_with("pair:1:")).collect::<Vec<_>>().join(" ");
    // `or` begins as many Latin words as `qr`, but people say `щк…` in films; `vs` is `мы`; `gh` begins words of the English layout.
    assert_eq!(named(&found), "pair:1:дш pair:1:йк");
    let [keep, odds, wait, suggest] = found.get("pair:1:йк").copied().expect("a row");
    // One word in twenty is typed in the wrong layout, 9 Latin words in 1 000 begin with `qr`, and a fifth of a word of all counted with `йк`.
    let words = 1_000_000.0 + 1_000_000.0 + 1_000_020.0 + 1_000.0;
    let expected = (0.05_f64 / 0.95).ln() + 0.009_f64.ln() - (0.2_f64 / words).ln();
    assert!((odds - expected).abs() < 1e-8 && (keep, wait, suggest) == (-20.0, 0.0, -20.0), "{odds} {expected}");
    // Typed in the English layout none does: `ghost` begins with the keys of `пр`, `vs` is as common as `мы`, and those of `эт` hold a sign.
    assert_eq!(found.keys().filter(|name| name.starts_with("pair:0:")).count(), 0);
    // On the messages held out: 35 Latin words of 1 000 switched, 5 Russian ones of two million turned.
    assert_eq!((seal.held_out[1].pairs, seal.held_out[1].switched, seal.held_out[1].turned_per_million), (2, 0.035, 2.5));
    assert!(rows(&root, &PairOptions { most_turned_per_million: 2.0, ..options() }, LENGTHS).expect_err("refused").contains("turn 2.5 words of a million"));
    assert_eq!((seal.counts.as_str(), seal.counts_sha256.len(), seal.thresholds), ("pairs.json", 64, [0.99, 0.99]));

    // A slip of `для`, one of nine words in ten of the table, begins with `дш`: the keys of `л` and `ш` are neighbours.
    let slips = |slips: SlipShares| named(&rows(&root, &PairOptions { slips, ..options() }, LENGTHS).expect("rows").0);
    let none = options().slips;
    assert_eq!(slips(SlipShares { neighbour: 0.01, ..none }), "pair:1:йк");
    for other in [SlipShares { missed: 0.01, ..none }, SlipShares { swapped: 0.01, ..none }, SlipShares { doubled: 0.01, ..none }] {
        assert_eq!(slips(other), "pair:1:дш pair:1:йк");
    }
    assert!(rows(&root, &PairOptions { counts: "absent.json".to_owned(), ..options() }, LENGTHS).expect_err("refused").contains("absent.json"));
    let foreign = tree("foreign", &PairCounts { kind: "other".to_owned(), ..counts() }, &table());
    assert!(rows(&foreign, &options(), LENGTHS).expect_err("refused").contains("not the counts of pairs"));
    std::fs::write(foreign.join("pairs.json"), "{}").expect("a file");
    assert!(rows(&foreign, &options(), LENGTHS).is_err());
    std::fs::write(root.join("resources/models/context-term-frequency.json"), "{}").expect("a file");
    assert!(rows(&root, &options(), LENGTHS).expect_err("refused").contains("context-term-frequency.json"));
    let bare = tree("bare", &counts(), &table());
    std::fs::write(bare.join("resources/models/context-capitals-frequency.json"), "{}").expect("a file");
    assert!(rows(&bare, &options(), LENGTHS).expect_err("refused").contains("context-capitals-frequency.json"));
}

#[test]
fn a_start_of_more_keys_switches_at_the_threshold_of_its_length() {
    let mut counts = counts();
    counts.messages.latin.starts.extend([("fun", 900), ("func", 700), ("qrc", 90), ("dep", 900), (".gi", 90), (".git", 90)].map(|(start, count)| (start.to_owned(), count)));
    counts.messages.russian.starts.extend([("вуз".to_owned(), 9), ("вузо".to_owned(), 9)]);
    counts.messages.latin_capitals = starts(1_000, &[("ph", 90), ("php", 90), ("ap", 90), ("api", 90), ("ay", 9), ("ayc", 9)]);
    // One word of a hundred is in capitals in either language; the news hold more of the Russian ones.
    counts.messages.russian_capitals = starts(10_000, &[]);
    counts.news.russian_capitals = starts(1_000_000, &[("зр", 5_000), ("зри", 5_000)]);
    counts.held_out.latin.starts.extend([("fun", 20), ("func", 15), ("qrc", 5), (".gi", 3)].map(|(start, count)| (start.to_owned(), count)));
    counts.held_out.russian.starts.extend([("агт".to_owned(), 6), ("йкс".to_owned(), 4)]);
    counts.held_out.latin_capitals = starts(100, &[("ph", 9), ("php", 9), ("ap", 11), ("api", 11)]);
    counts.held_out.russian_capitals = starts(1_000_000, &[("фз", 0)]);
    let mut table = table();
    table.latin.extend([("function", 900), ("qrcode", 90), ("deploy", 90)]);
    let root = tree("starts", &counts, &table);
    let (found, seal) = rows(&root, &options(), LENGTHS).expect("rows");
    let named = |upper: bool| found.keys().filter_map(|name| name.strip_prefix("pair:1:")).filter(|keys| keys.chars().all(char::is_uppercase) == upper).collect::<Vec<_>>().join(" ");
    // `вуз` begins Russian words, so `dep` has no row; the full stop leads `.git` in the messages alone, and that is where it is counted.
    assert_eq!(named(false), "агт агтс дш йк йкс юпш юпше");
    // `ФНС` is an abbreviation, and `AYC` its keys; `ЗРЗ` begins nothing. Two capitals have no row: Shift may have been held too long.
    assert_eq!(named(true), "ЗРЗ ФЗШ");
    // A start is measured where no shorter one switches the word: `qrc` begins with a pair, and 6 of the Russian words of two million turn
    // at `агт`. The pairs switch 35 Latin words of 1 000, and the starts 20 more.
    assert_eq!((seal.starts[1].pairs, seal.starts[1].switched, seal.starts[1].turned_per_million), (5, 0.055, 3.0));
    assert_eq!((seal.capitals.pairs, seal.capitals.switched, seal.capitals.turned_per_million), (2, 0.2, 0.0));
    // Ten times as few Russian words in capitals: one met is ten times as likely of the other language (less what fewer
    // words say of those never met), and `fun` as before.
    counts.messages.russian_capitals = starts(1_000, &[]);
    let (likelier, _) = rows(&tree("likelier", &counts, &table), &options(), LENGTHS).expect("rows");
    let odds = |found: &BTreeMap<String, [f64; 4]>, name: &str| found.get(name).expect("a row")[1];
    assert!((odds(&likelier, "pair:1:ЗРЗ") - odds(&found, "pair:1:ЗРЗ") - 10_f64.ln()).abs() < 1e-2);
    assert!((odds(&likelier, "pair:1:агт") - odds(&found, "pair:1:агт")).abs() < 1e-9);
    let strict = PairOptions { starts_turned_per_million: [10.0, 2.0], ..options() };
    assert!(rows(&root, &strict, LENGTHS).expect_err("refused").contains("turn 3 words of a million"));
}

/// Names with two capitals before small letters (`QString`): against every Russian word, since Shift may be held too long for any.
#[test]
fn a_name_with_two_capitals_has_starts_of_its_own() {
    let mut counts = counts();
    counts.messages.latin_names = starts(1_000, &[("qs", 90), ("qst", 90), ("qstr", 90), ("vs", 90), ("vsc", 90), ("gh", 90), ("gha", 90)]);
    counts.messages.russian_names = starts(100, &[("пр", 3), ("прф", 3)]);
    counts.messages.russian.starts.insert("мыс".to_owned(), 9_000);
    counts.held_out.latin_names = starts(100, &[("qs", 9), ("qst", 9), ("vs", 11), ("vsc", 11)]);
    counts.held_out.russian.starts.insert("йые".to_owned(), 2);
    let root = tree("names", &counts, &table());
    let (found, seal) = rows(&root, &options(), LENGTHS).expect("rows");
    let names: Vec<&str> = found.keys().filter_map(|name| name.strip_prefix("pair:1:")).filter(|keys| keys.starts_with(char::is_uppercase)).collect();
    // Two keys are capitals alone; `мыс` begins Russian words, and `прф` one of those with two capitals.
    assert_eq!(names, ["ЙЫе", "ЙЫек"]);
    assert_eq!((seal.names.pairs, seal.names.switched, seal.names.turned_per_million), (2, 0.09, 1.0));
    let strict = PairOptions { most_turned_per_million: 0.5, starts_turned_per_million: [10.0, 10.0], ..options() };
    assert!(rows(&root, &strict, LENGTHS).is_err());
}

#[test]
fn the_rows_make_an_artifact_of_schema_six_that_is_the_fitted_one_from_the_third_letter() {
    /// The installed artifact, as far as a test changes it.
    #[derive(Clone, Serialize, Deserialize)]
    struct Artifact {
        actions: Vec<String>,
        conversion_threshold: f64,
        conversion_thresholds: [f64; 2],
        feature_version: u32,
        kind: String,
        length_conversion_thresholds: [[f64; 2]; 3],
        minimum_prefix_characters: u32,
        prefix_feature_version: u32,
        prefix_lexicon: String,
        version: String,
        weights: BTreeMap<String, [f64; 4]>,
        weights_sha256: String,
    }
    let installed = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/models/prefix_policy_v1.json")).expect("the installed model");
    let mut fitted: Artifact = ks_text::json::loads(installed).expect("a model with thresholds by length");
    fitted.weights.retain(|name, _| !name.starts_with("pair:"));
    (fitted.feature_version, fitted.prefix_feature_version, fitted.minimum_prefix_characters) = (5, 5, 3);
    fitted.weights_sha256 = Sha256::digest(canonical_of(&fitted.weights).trim_ascii_end()).iter().fold(String::new(), |text, byte| text + &format!("{byte:02x}"));
    fitted.version = format!("prefix-v5-{}", fitted.weights_sha256.get(..12).expect("a digest"));

    let rows: BTreeMap<String, [f64; 4]> = [("pair:1:йк".to_owned(), [-20.0, 7.5, 0.0, -20.0])].into();
    let (bytes, version) = added(&canonical_of(&fitted), rows.clone(), [0.99, 0.991]).expect("an artifact");
    let path = scratch("added").join("prefix-candidate.json");
    std::fs::write(&path, &bytes).expect("a file");
    let model = VersionedPrefixModel::load(&path).unwrap_or_else(|error| panic!("{}", error.name));
    assert_eq!((model.version(), model.feature_version, model.minimum_characters()), (version.as_str(), 6, 2));
    assert!(version.starts_with("prefix-v6-"));
    assert_eq!((model.threshold_for_length(1, 2), model.threshold_for_length(1, 3)), (0.991, fitted.length_conversion_thresholds[1][1]));
    assert_eq!((model.pair_converts("Йк", 1), model.pair_converts("ок", 1), model.pair_converts("йка", 1)), (Some(true), Some(false), None));
    let mut written: Artifact = ks_text::json::loads(&bytes).expect("an artifact");
    assert!(written.weights.remove("pair:1:йк").is_some());
    assert_eq!(canonical_of(&written.weights), canonical_of(&fitted.weights));

    // Rows are added once, to a model of schema five with a threshold for each length.
    assert!(added(&bytes, rows.clone(), [0.99, 0.99]).expect_err("refused").contains("schema 5"));
    assert!(added(b"{}", rows, [0.99, 0.99]).is_err());
}
