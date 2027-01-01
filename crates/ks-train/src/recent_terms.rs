//! The Latin words of technical text the table of terms does not hold (`resources/models/context-recent-terms.json`): the names of 2024
//! to 2026 (`ollama`, `vllm`), for the messages that table is counted from end in 2022, and those the messages write less than five times.
//!
//! They stand in a file of their own: the model of the starts of words was fitted on the table of terms as it is, and its seal pins
//! that file. No count of the table is touched, and no word of it is here.
//!
//! Read are the same messages, the training part of ru.stackoverflow, and two counts made beforehand: of the pages of Russian technical
//! sites in the crawl of December 2026, and of Hacker News of 2026. What ru.stackoverflow wrote after 04.12.2022 is not counted: those
//! are messages reserved for the closed tests.
//!
//! - A word that comes to five on the pages (`TERM_FREQUENCY_LEAST`), brought to the scale of the table, is taken when three sites write
//!   it. A site adds to the count so many times at most (`MOST_OF_A_SITE`): three sites on one subject made `fhir` commoner than `vllm`.
//! - A rarer one is taken with the count it has when five people write it on Hacker News too: a name or a word then, and not somebody's
//!   variable. A slip of an English word far more people write is left out (`acount`, `recieve`).
//! - The keys of a word are typed on the Russian layout too. Left out is a word whose keys there are a Russian word not ten times rarer, a
//!   form of the dictionary, or a usual slip of a common word: `vpls` is the keys of `мзды`, and `htmx` those of `реьч`, from `речь`.
//! - The program also decides at a pause inside a word. Left out is a word whose keys begin longer Russian words that are written more
//!   often than it, all together: `ceo` is the keys of `сущ`, where `существует` is on its way.
use crate::hyphen_parts::MESSAGES_ORIGIN;
use crate::messages::{LETTER_SO_LICENSE, TERM_EDGE_SIGNS, TERM_FREQUENCY_LEAST, indented_json};
use crate::physical::reading;
use crate::typo_frequency::{DOCUMENTS, Extract, FORMS, MESSAGES_SHA256, SHORT, counted_twice, digest, gz_text, pinned_text};
use ks_cast::To as _;
use ks_context::constants::{LATIN_KEYS_MIN_COMMONER, TYPO_MIN_LETTERS};
use ks_context::typo_correction::keyboard_neighbours;
use ks_text::layouts::RU_KEYS;
use ks_text::{Indent, JsonOptions, json, py_round, pystr};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Bound;
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: i64 = 1;
const TOOL: &str = "crates/ks-train/src/recent_terms.rs";
const TABLE: &str = "resources/models/context-recent-terms.json";
const RECEIPT: &str = "resources/context-recent-terms.receipt.json";
const TERMS: &str = "resources/models/context-term-frequency.json";
const SHORT_WORDS: &str = "resources/models/context-short-frequency.json";
const CAPITALS: &str = "resources/models/context-capitals-frequency.json";
const ENGLISH_LEXICON: &str = "model/intent_v1/sources/en_US.lm";
/// The layout of Latin letters, as `reading` names it.
const ENGLISH: i64 = 0;
/// How many times at most one site adds to the count of a word.
const MOST_OF_A_SITE: i64 = 3;
/// The fewest sites that write a word of the pages.
const LEAST_SITES: i64 = 3;
/// The fewest people who write a rarer word on Hacker News.
const LEAST_PEOPLE: i64 = 5;
/// How often two sources have to write a word for the ratio of its counts to tell of their scales.
const OFTEN: i64 = 50;
/// How many times as often as a word people write the English one it is a slip of.
const SLIP_RARER: i64 = 500;
/// A Russian word whose usual slips are met every day: how often the table counts it, and its fewest letters.
const COMMON_RUSSIAN: i64 = 5_000;
const COMMON_RUSSIAN_LETTERS: usize = 3;

const LATER_MESSAGES: &str = "what ru.stackoverflow.com wrote after 2022-12-04: messages reserved for the closed tests";

/// A count made beforehand of a source too large to be read here, a word in each line.
#[derive(Serialize)]
struct Collection {
    file: &'static str,
    sha256: &'static str,
    origin: &'static str,
    license: &'static str,
    counted: &'static str,
    /// The files read, or the list of them, with the digest of each.
    read: &'static [(&'static str, &'static str)],
}

const PAGES: Collection = Collection {
    file: "terms/extracts/crawl-words.tsv.gz",
    sha256: "8fa5f86c263b68b392daaff4f3035c0a1b3a028355ab0a1208d0ff64587a0897",
    origin: "Common Crawl, December 2026, CC-MAIN-2026-51, https://data.commoncrawl.org/crawl-data/CC-MAIN-2026-51/index.html",
    license: "Common Crawl Terms of Use, https://commoncrawl.org/terms-of-use; the texts are their authors', and only words with their counts are taken of them",
    counted: "21 107 pages the crawl marks as Russian, of 356 sites where a page in twenty and more is technical by the three parts of FineWeb2 named below, two at least, and 200 pages of a site at most, by the digest of their addresses; no site of Stack Exchange or its copies, nor Habr; their messages as `ks-train messages` cuts them, each once: word, and how often each site writes it, the most first",
    read: &[("the list of the pages: site, date, file of the crawl, offset", "a10d7a3793622b05b302d824081919ddfff93aab899f4a1bc6d2c46ea120cbf1")],
};
const PEOPLE: Collection = Collection {
    file: "terms/extracts/hacker-news-words.tsv.gz",
    sha256: "995c7fbe689ae45e916cd230a9c459e7451ba78196946bda13f5a446a97be1ff",
    origin: "Hacker News, 2026, https://huggingface.co/datasets/open-index/hacker-news, revision 73f31385a49c2b5502bf4d810839b5a09d010518",
    license: "ODC-By 1.0",
    counted: "4 209 014 titles and comments with no code: word, times, people up to fifty and a few more; three times and more",
    read: &[
        ("data/2026/2026-01.parquet", "165128bdfdcd92af42dc1196d27db86138adae6c4c717525c8108db1e4184420"),
        ("data/2026/2026-02.parquet", "fb5ded2c30989b19bf698fa3339714c9c5ef343290aa6750ea61daa7a30c4c99"),
        ("data/2026/2026-03.parquet", "4a45743bb2e7bfebc8daa8959d0442c1945bf93180830b602fbacb7d425ae3ce"),
        ("data/2026/2026-04.parquet", "b0f3c5428494423fb114b5f14a85da07b051e33f8289506747b9b7fb926fc292"),
        ("data/2026/2026-05.parquet", "208383e221bcfab7325349f74ec8bff40b0a25b3823ff01e19522e50a69c12f4"),
        ("data/2026/2026-06.parquet", "ba155e547d9b56335edf2d661748c136da5235b67f00b62dc4761b622efc79a9"),
        ("data/2026/2026-07.parquet", "f53644e0bcc95b5fd5017c66453c54eab34561f2fe1ddd1712fd1df0e1477b5f"),
        ("data/2026/2026-08.parquet", "b641ff881168377558bdeb8c35694bab304a4926d9b8a8b2086f73caf5f5d27e"),
        ("data/2026/2026-09.parquet", "d856146d75b214da344e733327cc7b4ff05b631b7e3f57f228de1f363e8dacf9"),
        ("data/2026/2026-10.parquet", "54df7bee26abdf09fd112f44a6f4ae7d4cf8e919686c717c2b56fce106cf3e70"),
        ("data/2026/2026-11.parquet", "318006f4ad15f48ca487e3ba87895f6eec216481f2ee4ca662d06af2f2ba1cea"),
        ("data/2026/2026-12.parquet", "d8c31f7b2e903ca8387e0dd71914cab5553e72c201267243e6b0bc1027fa9edb"),
    ],
};

/// The table of terms. The files of the tree are read as they are: the program's loader joins these words to them.
#[derive(Default, Deserialize)]
struct Terms {
    latin: HashMap<String, i64>,
    english: HashMap<String, i64>,
    russian: HashMap<String, i64>,
    cyrillic: HashMap<String, i64>,
}

#[derive(Default, Deserialize)]
struct ShortWords {
    cyrillic: HashMap<String, i64>,
}

#[derive(Default, Deserialize)]
struct Capitals {
    documents: HashMap<String, i64>,
    web_cyrillic: HashMap<String, i64>,
    technical_cyrillic: HashMap<String, i64>,
}

/// Everything the words are chosen by.
#[derive(Default)]
struct Sources {
    terms: Terms,
    short: ShortWords,
    capitals: Capitals,
    /// The words of the English lexicon, in lower case.
    lexicon: HashSet<String>,
    /// How often the messages write a Latin word.
    messages: HashMap<String, i64>,
    /// How often the pages do, no site adding more than `MOST_OF_A_SITE`, and how many sites; how often Hacker News does, and how many
    /// people.
    pages: HashMap<String, [i64; 2]>,
    people: HashMap<String, [i64; 2]>,
    /// The documents of `FineWeb2` that write a Russian form, small or with a capital.
    documents: BTreeMap<String, i64>,
    /// The forms of the dictionary of `OpenCorpora`, `ё` written as `е`.
    forms: HashSet<String>,
}

/// What one count of a source is in the table of terms.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Scales {
    /// A time on the pages, by the names both write often.
    page: f64,
    /// A time in the messages and on the pages together, by all their Latin words.
    together: f64,
    /// A document that writes a Russian word, by the words both write often.
    document: f64,
}

/// How many words each step took or left out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
struct Selection {
    of_the_pages: usize,
    rarer: usize,
    english_slips: usize,
    keys_of_russian_words: usize,
    keys_of_dictionary_forms: usize,
    keys_of_russian_slips: usize,
    keys_of_russian_beginnings: usize,
    words: usize,
}

/// The file the program reads.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct RecentTerms {
    latin: BTreeMap<String, i64>,
}

fn middle(mut numbers: Vec<f64>) -> Option<f64> {
    numbers.sort_by(f64::total_cmp);
    let half = numbers.len() / 2;
    let upper = *numbers.get(half)?;
    Some(if numbers.len().is_multiple_of(2) { f64::midpoint(numbers[half - 1], upper) } else { upper })
}

/// A word with some letters from a place on taken out and others put there.
fn with(letters: &[char], place: usize, taken: usize, put: &[char]) -> String {
    letters[..place].iter().chain(put).chain(&letters[place + taken..]).collect()
}

/// The words one letter left out of a word makes, and those two swapped make.
fn left_out_or_swapped(letters: &[char]) -> impl Iterator<Item = String> {
    let left_out = (0..letters.len()).map(|place| with(letters, place, 1, &[]));
    left_out.chain(letters.windows(2).enumerate().map(|(place, two)| with(letters, place, 2, &[two[1], two[0]])))
}

/// The usual slips of a word of the Russian layout: a letter left out, doubled, swapped with the next or typed by a key beside.
fn usual_slips(word: &str, beside: &HashMap<char, String>) -> HashSet<String> {
    let letters: Vec<char> = word.chars().collect();
    let mut slips: HashSet<String> = left_out_or_swapped(&letters).collect();
    for (place, letter) in letters.iter().enumerate() {
        slips.insert(with(&letters, place, 0, &[*letter]));
        slips.extend(beside.get(letter).into_iter().flat_map(|near| near.chars()).map(|near| with(&letters, place, 1, &[near])));
    }
    slips
}

impl Sources {
    fn scales(&self) -> Result<Scales, String> {
        let often = |words: &HashMap<String, i64>, times: &dyn Fn(&str) -> i64| -> Vec<f64> {
            words.iter().map(|(word, count)| (*count, times(word))).filter(|(count, times)| *count >= OFTEN && *times >= OFTEN).map(|(count, times)| count.to::<f64>() / times.to::<f64>()).collect()
        };
        // A word of everyday English is as common anywhere, and tells nothing of how technical the text is.
        let on_pages = |word: &str| if self.terms.english.contains_key(word) { 0 } else { self.pages.get(word).map_or(0, |written| written[0]) };
        let page = middle(often(&self.terms.latin, &on_pages)).ok_or("no name both the table and the pages write often")?;
        let document = middle(often(&self.terms.russian, &|word| self.documents.get(word).copied().unwrap_or(0))).ok_or("no Russian word both the table and the documents write often")?;
        let messages: i64 = self.messages.values().sum();
        let pages: i64 = self.pages.values().map(|written| written[0]).sum();
        Ok(Scales { page, together: messages.to::<f64>() / (messages + pages).to::<f64>(), document })
    }

    /// Whether a word no English list holds is one letter away from an English word people write hundreds of times as often. The program
    /// corrects English words from `TYPO_MIN_LETTERS` letters on, so a shorter one is no slip to it.
    fn english_slip(&self, word: &str) -> bool {
        let english = |word: &str| self.lexicon.contains(word) || self.terms.english.contains_key(word);
        let written = |word: &str| self.people.get(word).map_or(0, |written| written[0]);
        let letters: Vec<char> = word.chars().collect();
        if letters.len() < TYPO_MIN_LETTERS || english(word) {
            return false;
        }
        let meant = |near: &str| english(near) && written(near) >= SLIP_RARER * written(word);
        let other = |place: usize, taken: usize| ('a'..='z').any(|letter| meant(&with(&letters, place, taken, &[letter])));
        left_out_or_swapped(&letters).any(|near| meant(&near)) || (0..=letters.len()).any(|place| other(place, 0)) || (0..letters.len()).any(|place| other(place, 1))
    }

    /// How often a Russian word is written, by whichever table or count says the most: in prose and technical text, among the short words
    /// of news and web pages, in capitals, and by the documents.
    fn russian(&self, word: &str, scales: Scales) -> f64 {
        let capitals = pystr::upper(word);
        let tables = [
            self.terms.russian.get(word), self.terms.cyrillic.get(word), self.short.cyrillic.get(word),
            self.capitals.documents.get(&capitals), self.capitals.web_cyrillic.get(&capitals), self.capitals.technical_cyrillic.get(&capitals),
        ];
        let counted = tables.into_iter().flatten().max().copied().unwrap_or(0).to::<f64>();
        counted.max(self.documents.get(word).copied().unwrap_or(0).to::<f64>() * scales.document)
    }

    /// How many documents write the longer words a Russian word begins, all together.
    fn begun(&self, word: &str) -> i64 {
        let from = (Bound::Excluded(word), Bound::Unbounded);
        self.documents.range::<str, _>(from).take_while(|(longer, _)| longer.starts_with(word)).map(|(_, documents)| documents).sum()
    }

    /// The words with their counts.
    fn chosen(&self, scales: Scales) -> (BTreeMap<String, i64>, Selection) {
        let scaled = |times: i64, scale: f64| py_round(times.to::<f64>() * scale).to::<i64>();
        let unknown = |word: &str| !self.terms.latin.contains_key(word);
        let mut words: BTreeMap<&str, i64> = BTreeMap::new();
        for (word, [times, sites]) in self.pages.iter().filter(|(word, _)| unknown(word)) {
            let count = scaled(*times, scales.page);
            if count >= TERM_FREQUENCY_LEAST && *sites >= LEAST_SITES {
                words.insert(word, count);
            }
        }
        let mut selection = Selection { of_the_pages: words.len(), ..Selection::default() };
        let mut together: HashMap<&str, i64> = HashMap::new();
        for (word, times) in self.messages.iter().map(|(word, times)| (word, *times)).chain(self.pages.iter().map(|(word, [times, _])| (word, *times))) {
            *together.entry(word).or_insert(0) += times;
        }
        let known_to_people = |word: &str| self.people.get(word).is_some_and(|[_, people]| *people >= LEAST_PEOPLE);
        together.retain(|word, _| unknown(word) && !words.contains_key(word) && known_to_people(word));
        selection.rarer = together.len();
        together.retain(|word, _| !self.english_slip(word));
        selection.english_slips = selection.rarer - together.len();
        words.extend(together.into_iter().map(|(word, times)| (word, scaled(times, scales.together).max(1))));

        let beside = keyboard_neighbours(RU_KEYS).expect("the rows of the keyboard cover the keys of its own layout");
        let common = self.terms.russian.iter().filter(|(word, count)| **count >= COMMON_RUSSIAN && word.chars().count() >= COMMON_RUSSIAN_LETTERS);
        let slips: HashSet<String> = common.flat_map(|(word, _)| usual_slips(word, &beside)).collect();
        words.retain(|word, count| {
            let keys = reading(word, ENGLISH);
            let left_out = if count.to::<f64>() <= LATIN_KEYS_MIN_COMMONER.to::<f64>() * self.russian(&keys, scales) {
                &mut selection.keys_of_russian_words
            } else if self.forms.contains(&keys) {
                &mut selection.keys_of_dictionary_forms
            } else if slips.contains(&keys) {
                &mut selection.keys_of_russian_slips
            } else if self.begun(&keys).to::<f64>() * scales.document > count.to::<f64>() {
                &mut selection.keys_of_russian_beginnings
            } else {
                return true;
            };
            *left_out += 1;
            false
        });
        selection.words = words.len();
        (words.into_iter().map(|(word, count)| (word.to_owned(), count)).collect(), selection)
    }
}

#[derive(Deserialize)]
struct Message {
    text: String,
}

/// How often the messages write each word of Latin letters alone, counted as the table of terms counts it (`build_terms`).
fn latin_words(messages: &str) -> Result<HashMap<String, i64>, String> {
    let mut words = HashMap::new();
    for line in messages.lines() {
        let message: Message = json::loads(line).map_err(|error| format!("a message: {error}"))?;
        for token in pystr::split(&message.text) {
            let word = pystr::strip_chars(token, TERM_EDGE_SIGNS);
            if !word.is_empty() && word.bytes().all(|letter| letter.is_ascii_alphabetic()) {
                *words.entry(word.to_ascii_lowercase()).or_insert(0) += 1;
            }
        }
    }
    Ok(words)
}

/// The words of the pages: how often they are written, with no more of a site than `MOST_OF_A_SITE`, and how many sites write them.
fn of_sites(text: &str) -> Result<HashMap<String, [i64; 2]>, String> {
    let read = |line: &str| {
        let (word, sites) = line.split_once('\t')?;
        let sites: Vec<i64> = sites.split(' ').map(|times| times.parse().ok()).collect::<Option<_>>()?;
        Some((word.to_owned(), [sites.iter().map(|times| MOST_OF_A_SITE.min(*times)).sum(), sites.len().to::<i64>()]))
    };
    text.lines().map(|line| read(line).ok_or_else(|| format!("a line without its counts: {line}"))).collect()
}

/// The words of the lexicon, in lower case: a line of a count and one word.
fn lexicon(text: &str) -> HashSet<String> {
    let word = |line: &str| match line.split_whitespace().collect::<Vec<_>>()[..] {
        [_, word] => Some(pystr::lower(word)),
        _ => None,
    };
    text.lines().filter_map(word).collect()
}

pub struct Paths {
    /// The messages the table of terms is counted from.
    pub messages: PathBuf,
    /// `PAGES`, `PEOPLE`, `DOCUMENTS`, `SHORT` and `FORMS`.
    pub pages: PathBuf,
    pub people: PathBuf,
    pub documents: PathBuf,
    pub short: PathBuf,
    pub forms: PathBuf,
    /// What each must be, in that order.
    pub pins: [String; 6],
}

impl Paths {
    /// Where the sources lie in a private folder of the working tree.
    #[must_use]
    pub fn in_private(private: &Path) -> Paths {
        Paths {
            messages: private.join("research-2026-09-29/messages-tool/so-train.jsonl.gz"),
            pages: private.join(PAGES.file),
            people: private.join(PEOPLE.file),
            documents: private.join(DOCUMENTS.file),
            short: private.join(SHORT.file),
            forms: private.join(FORMS.file),
            pins: [MESSAGES_SHA256, PAGES.sha256, PEOPLE.sha256, DOCUMENTS.sha256, SHORT.sha256, FORMS.sha256].map(str::to_owned),
        }
    }
}

/// A file of the tree, its text and what it was.
#[derive(Serialize)]
struct Pinned {
    path: &'static str,
    sha256: String,
}

impl Pinned {
    fn read(root: &Path, path: &'static str) -> Result<(String, Pinned), String> {
        let text = std::fs::read_to_string(root.join(path)).map_err(|error| format!("{path}: {error}"))?;
        let sha256 = digest(text.as_bytes());
        Ok((text, Pinned { path, sha256 }))
    }
}

impl Sources {
    fn read(root: &Path, paths: &Paths) -> Result<(Sources, [Pinned; 4]), String> {
        let packed = |path: &Path, pin: &str| gz_text(&pinned_text(path, pin)?);
        let counted = |path: &Path, pin: &str| counted_twice(&packed(path, pin)?).collect::<Result<HashMap<String, [i64; 2]>, String>>();
        let wrong = |path: &str, error: json::JsonError| format!("{path}: {error}");
        let (terms, first) = Pinned::read(root, TERMS)?;
        let (short, second) = Pinned::read(root, SHORT_WORDS)?;
        let (capitals, third) = Pinned::read(root, CAPITALS)?;
        let (english, fourth) = Pinned::read(root, ENGLISH_LEXICON)?;
        let sources = Sources {
            terms: json::loads(&terms).map_err(|error| wrong(TERMS, error))?,
            short: json::loads(&short).map_err(|error| wrong(SHORT_WORDS, error))?,
            capitals: json::loads(&capitals).map_err(|error| wrong(CAPITALS, error))?,
            lexicon: lexicon(&english),
            messages: latin_words(&packed(&paths.messages, &paths.pins[0])?)?,
            pages: of_sites(&packed(&paths.pages, &paths.pins[1])?)?,
            people: counted(&paths.people, &paths.pins[2])?,
            documents: counted(&paths.documents, &paths.pins[3])?.into_iter().chain(counted(&paths.short, &paths.pins[4])?).map(|(form, [small, capital])| (form, small + capital)).collect(),
            forms: packed(&paths.forms, &paths.pins[5])?.lines().map(|form| form.replace('ё', "е")).collect(),
        };
        Ok((sources, [first, second, third, fourth]))
    }
}

/// The numbers of the rule.
#[derive(Serialize)]
struct Parameters {
    least: i64,
    most_of_a_site: i64,
    least_sites: i64,
    least_people: i64,
    often: i64,
    slip_rarer: i64,
    min_commoner_than_russian: u64,
    common_russian: i64,
}

#[derive(Serialize)]
struct Messages {
    file: &'static str,
    sha256: &'static str,
    origin: &'static str,
    license: &'static str,
    left_out: &'static str,
}

#[derive(Serialize)]
struct File {
    path: &'static str,
    bytes: usize,
    sha256: String,
}

#[derive(Serialize)]
struct Receipt {
    schema_version: i64,
    tool: &'static str,
    parameters: Parameters,
    messages: Messages,
    pages: Collection,
    people: Collection,
    extracts: [Extract; 3],
    tree: [Pinned; 4],
    scales: Scales,
    selection: Selection,
    file: File,
}

/// What the command does with the table it makes.
pub enum Done<'a> {
    /// The table and its receipt are written into the tree.
    Written,
    /// Those of the tree are compared with them.
    Verified,
    /// The table alone is written to another file.
    To(&'a Path),
}

/// The command: make the table of the sources, and write it or check the one of the tree.
pub fn command(root: &Path, paths: &Paths, done: &Done<'_>) -> Result<bool, String> {
    let (sources, tree) = Sources::read(root, paths)?;
    let scales = sources.scales()?;
    let (latin, selection) = sources.chosen(scales);
    let table = json::dumps(&RecentTerms { latin }, &indented_json()) + "\n";
    let receipt = Receipt {
        schema_version: SCHEMA_VERSION,
        tool: TOOL,
        parameters: Parameters {
            least: TERM_FREQUENCY_LEAST,
            most_of_a_site: MOST_OF_A_SITE,
            least_sites: LEAST_SITES,
            least_people: LEAST_PEOPLE,
            often: OFTEN,
            slip_rarer: SLIP_RARER,
            min_commoner_than_russian: LATIN_KEYS_MIN_COMMONER,
            common_russian: COMMON_RUSSIAN,
        },
        messages: Messages { file: "so-train.jsonl.gz", sha256: MESSAGES_SHA256, origin: MESSAGES_ORIGIN, license: LETTER_SO_LICENSE, left_out: LATER_MESSAGES },
        pages: PAGES,
        people: PEOPLE,
        extracts: [DOCUMENTS, SHORT, FORMS],
        tree,
        scales,
        selection,
        file: File { path: TABLE, bytes: table.len(), sha256: digest(table.as_bytes()) },
    };
    let readable = JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(2)), ..JsonOptions::default() };
    let receipt = json::dumps(&receipt, &readable) + "\n";
    let write = |path: &Path, text: &str| std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()));
    println!("{}", json::dumps(&selection, &JsonOptions::default()));
    match done {
        Done::Verified => {
            let files = [(TABLE, &table), (RECEIPT, &receipt)];
            let differ: Vec<&str> = files.iter().filter(|(name, text)| std::fs::read(root.join(name)).map_or(true, |bytes| bytes != text.as_bytes())).map(|(name, _)| *name).collect();
            println!("{}", if differ.is_empty() { "verified".to_owned() } else { format!("differs: {}", differ.join(", ")) });
            return Ok(differ.is_empty());
        }
        Done::Written => {
            write(&root.join(TABLE), &table)?;
            write(&root.join(RECEIPT), &receipt)?;
        }
        Done::To(path) => write(path, &table)?,
    }
    Ok(true)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Write as _;

    fn counts(words: &[(&str, i64)]) -> HashMap<String, i64> {
        words.iter().map(|(word, count)| ((*word).to_owned(), *count)).collect()
    }

    fn documents(words: &[(&str, i64)]) -> BTreeMap<String, i64> {
        counts(words).into_iter().collect()
    }

    fn places(words: &[(&str, i64, i64)]) -> HashMap<String, [i64; 2]> {
        words.iter().map(|(word, times, places)| ((*word).to_owned(), [*times, *places])).collect()
    }

    fn set(words: &[&str]) -> HashSet<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    /// Sources where a time on the pages is two in the table and a document is a tenth of a time. `reading` of `gj` is `по`.
    fn small() -> Sources {
        Sources {
            terms: Terms { latin: counts(&[("docker", 100), ("server", 900), ("seldom", 5)]), english: counts(&[("server", 50)]), russian: counts(&[("слово", 100), ("речь", 5_000), ("да", 9_000)]), cyrillic: counts(&[]) },
            messages: counts(&[("docker", 100), ("server", 900), ("seldom", 5)]),
            pages: places(&[("docker", 50, 9), ("server", 80, 9), ("seldom", 1, 1)]),
            documents: documents(&[("слово", 1_000), ("речь", 9)]),
            ..Sources::default()
        }
    }

    fn chosen(sources: &Sources) -> (Vec<(String, i64)>, Selection) {
        let (words, selection) = sources.chosen(sources.scales().unwrap());
        assert_eq!(selection.words, words.len());
        (words.into_iter().collect(), selection)
    }

    fn words(sources: &Sources) -> Vec<String> {
        chosen(sources).0.into_iter().map(|(word, _)| word).collect()
    }

    #[test]
    fn a_word_is_cut_and_mended_by_its_letters() {
        assert_eq!((middle(vec![]), middle(vec![3.0, 1.0, 2.0]), middle(vec![4.0, 1.0])), (None, Some(2.0), Some(2.5)));
        let beside = HashMap::from([('к', "ае".to_owned())]);
        assert_eq!(usual_slips("кот", &beside), set(&["от", "кт", "ко", "окт", "кто", "ккот", "коот", "котт", "аот", "еот"]));
        assert_eq!(lexicon("\\data\\\nngram 1=2\n\n\\1-grams:\n9376 AA\n5 word\n\\2-grams:\n3 of the\n"), set(&["1=2", "aa", "word"]));
        let messages = "{\"qid\": 1, \"text\": \"Ставлю Docker, (docker) и docker2 - на api.\"}\n{\"text\": \"api\"}\n";
        assert_eq!(latin_words(messages).unwrap(), counts(&[("docker", 2), ("api", 2)]));
        assert!(latin_words("{}").unwrap_err().starts_with("a message: "));
        // However often one site writes a word, so many times are counted.
        assert_eq!(of_sites("fhir\t22 18 1\nvllm\t2\n").unwrap(), places(&[("fhir", 2 * MOST_OF_A_SITE + 1, 3), ("vllm", 2, 1)]));
        assert!(["fhir", "fhir\t", "fhir\t5 x"].iter().all(|line| of_sites(line).unwrap_err().contains("without its counts")));
    }

    #[test]
    fn the_scales_are_those_of_the_words_both_sources_write_often() {
        let sources = small();
        // `server` is an English word and `seldom` is written too seldom: `docker` alone tells of the pages.
        assert_eq!(sources.scales().unwrap(), Scales { page: 2.0, together: 1005.0 / 1136.0, document: 0.1 });
        let no_names = Sources { pages: places(&[("server", 80, 9)]), ..small() };
        assert!(no_names.scales().unwrap_err().contains("no name"));
        let no_words = Sources { documents: documents(&[("слово", OFTEN - 1)]), ..small() };
        assert!(no_words.scales().unwrap_err().contains("no Russian word"));
    }

    #[test]
    fn a_word_of_the_pages_is_taken_when_it_comes_to_five_and_three_sites_write_it() {
        let mut sources = small();
        sources.pages.extend(places(&[("ollama", 3, 3), ("onesite", 90, 2), ("rarely", 2, 3), ("docker", 50, 9)]));
        assert_eq!(chosen(&sources), (vec![("ollama".to_owned(), 6)], Selection { of_the_pages: 1, words: 1, ..Selection::default() }));
    }

    #[test]
    fn a_rarer_word_is_taken_with_its_count_when_five_people_write_it() {
        let mut sources = small();
        sources.messages.extend(counts(&[("fzf", 1), ("qwik", 2), ("myvar", 3)]));
        sources.pages.extend(places(&[("qwik", 2, 1)]));
        sources.people = places(&[("fzf", 200, 70), ("qwik", 20, 5), ("myvar", 9, 4), ("docker", 900, 50), ("elsewhere", 900, 50)]);
        // 4 times in 1144, of which the messages are 1011, are 3.53 there.
        assert_eq!(chosen(&sources), (vec![("fzf".to_owned(), 1), ("qwik".to_owned(), 4)], Selection { rarer: 2, words: 2, ..Selection::default() }));
    }

    #[test]
    fn a_slip_of_an_english_word_is_left_out() {
        let taken = |word: &str, english: &str, times: i64| {
            let mut sources = small();
            sources.messages.insert(word.to_owned(), 1);
            sources.lexicon = set(&[english]);
            sources.people = places(&[(word, 10, 5), (english, times, 50)]);
            let (words, selection) = chosen(&sources);
            assert_eq!(words.len() + selection.english_slips, 1, "{word}");
            words.len() == 1
        };
        // A letter left out, one too many, two swapped and another one; then a word not so much rarer, a short one and another word.
        for (word, english) in [("acount", "account"), ("accouunt", "account"), ("recieve", "receive"), ("sofzware", "software")] {
            assert!(!taken(word, english, 5_000), "{word}");
            assert!(taken(word, english, 4_999), "{word}");
        }
        assert!(taken("teh", "the", 5_000) && taken("vitest", "account", 5_000));
        // A word of the lists is itself, however near to another: `quite` and `quiet`.
        let mut sources = Sources { lexicon: set(&["quite", "quiet"]), people: places(&[("quite", 10, 5), ("quiet", 9_000, 50)]), ..small() };
        sources.messages.insert("quite".to_owned(), 1);
        assert_eq!(words(&sources), ["quite"]);
        sources.lexicon = set(&["quiet"]);
        assert_eq!(words(&sources), Vec::<String>::new());
        sources.terms.english.insert("quite".to_owned(), 1);
        assert_eq!(words(&sources), ["quite"]);
    }

    #[test]
    fn a_word_whose_keys_are_russian_is_left_out() {
        // `cifra` is the keys of `сшакф`: twenty times is not more than ten times as often as the two some table counts.
        type Tell = fn(&mut Sources, &str, i64);
        let tables: [(Tell, &str, i64); 7] = [
            (|sources, form, count| *sources.terms.russian.entry(form.to_owned()).or_default() = count, "сшакф", 2),
            (|sources, form, count| *sources.terms.cyrillic.entry(form.to_owned()).or_default() = count, "сшакф", 2),
            (|sources, form, count| *sources.short.cyrillic.entry(form.to_owned()).or_default() = count, "сшакф", 2),
            (|sources, form, count| *sources.capitals.documents.entry(form.to_owned()).or_default() = count, "СШАКФ", 2),
            (|sources, form, count| *sources.capitals.web_cyrillic.entry(form.to_owned()).or_default() = count, "СШАКФ", 2),
            (|sources, form, count| *sources.capitals.technical_cyrillic.entry(form.to_owned()).or_default() = count, "СШАКФ", 2),
            (|sources, form, count| *sources.documents.entry(form.to_owned()).or_default() = count, "сшакф", 20),
        ];
        for (place, (tell, form, count)) in tables.into_iter().enumerate() {
            let taken = |count: i64| {
                let mut sources = small();
                sources.pages.insert("cifra".to_owned(), [10, 3]);
                tell(&mut sources, form, count);
                let (words, selection) = chosen(&sources);
                assert_eq!(words.len() + selection.keys_of_russian_words, 1);
                words.len() == 1
            };
            assert!(!taken(count) && taken(count / 2), "{place}");
        }
        // The keys of `мзды`, a form of the dictionary no table counts, of `реьч`, a slip of `речь`, and of `да`.
        let mut sources = small();
        sources.pages.extend(places(&[("vpls", 90, 9), ("htmx", 90, 9), ("lf", 90, 9)]));
        assert_eq!(chosen(&sources), (vec![("vpls".to_owned(), 180)], Selection { of_the_pages: 3, keys_of_russian_words: 1, keys_of_russian_slips: 1, words: 1, ..Selection::default() }));
        // A dictionary that has the form, a word not common enough to be slipped in every day, and no `да`.
        sources.forms = set(&["мзды"]);
        sources.terms.russian = counts(&[("слово", 100), ("речь", COMMON_RUSSIAN - 1)]);
        assert_eq!(chosen(&sources), (vec![("htmx".to_owned(), 180), ("lf".to_owned(), 180)], Selection { of_the_pages: 3, keys_of_dictionary_forms: 1, words: 2, ..Selection::default() }));
    }

    #[test]
    fn a_word_whose_keys_begin_commoner_russian_words_is_left_out() {
        // `ceo` is the keys of `сущ`, and sixty times those of six hundred documents; the word itself and its neighbours do not count.
        let chosen_beside = |words: &[(&str, i64)]| {
            let mut sources = small();
            sources.pages.insert("ceo".to_owned(), [30, 9]);
            sources.documents.extend(documents(words));
            chosen(&sources)
        };
        let all = [("сущ", 59), ("сустав", 9_000), ("существо", 300), ("существует", 300), ("сфера", 9_000)];
        assert_eq!(chosen_beside(&all), (vec![("ceo".to_owned(), 60)], Selection { of_the_pages: 1, words: 1, ..Selection::default() }));
        assert_eq!(chosen_beside(&[all.as_slice(), &[("сущий", 1)]].concat()), (vec![], Selection { of_the_pages: 1, keys_of_russian_beginnings: 1, ..Selection::default() }));
    }

    fn gz(text: &str) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(text.as_bytes()).unwrap();
        encoder.finish().unwrap()
    }

    /// The files of `small`, in a tree and a private folder under it.
    fn small_tree(name: &str) -> (PathBuf, Paths) {
        let root = std::env::temp_dir().join(format!("ks-train-recent-terms-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut paths = Paths::in_private(&root.join("private"));
        let tree = [
            (TERMS, r#"{"latin": {"docker": 150}, "english": {"server": 50}, "russian": {"слово": 100}, "cyrillic": {}}"#),
            (SHORT_WORDS, r#"{"cyrillic": {"на": 9}, "after_cyrillic": {}}"#),
            (CAPITALS, r#"{"documents": {"СССР": 9}, "web_cyrillic": {}, "technical_cyrillic": {}, "minimum_count": 5}"#),
            (ENGLISH_LEXICON, "\\1-grams:\n5 account\n"),
        ];
        for (path, text) in tree {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), text).unwrap();
        }
        let packed = [
            (&paths.messages, "{\"qid\": 1, \"text\": \"ставлю docker и acount, там fzf\"}\n"),
            (&paths.pages, &format!("docker\t{site}\nollama\t9 5 1\nvpls\t9 9 9\n", site = ["9"; 25].join(" "))),
            (&paths.people, "account\t5000\t50\nacount\t10\t6\nfzf\t200\t70\n"),
            (&paths.documents, "слово\t900\t100\n"),
            (&paths.short, "на\t9\t1\n"),
            (&paths.forms, "мзды\nёлка\n"),
        ];
        for ((path, text), pin) in packed.into_iter().zip(&mut paths.pins) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, gz(text)).unwrap();
            *pin = digest(&gz(text));
        }
        (root, paths)
    }

    #[test]
    fn the_command_writes_the_table_and_its_receipt_and_checks_them() {
        let (root, paths) = small_tree("command");
        let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
        assert!(!command(&root, &paths, &Done::Verified).unwrap(), "there is none yet");
        assert!(command(&root, &paths, &Done::Written).unwrap() && command(&root, &paths, &Done::Verified).unwrap());
        assert_eq!(read(TABLE), "{\n  \"latin\": {\n    \"fzf\": 1,\n    \"ollama\": 14\n  }\n}\n");
        assert!(read(RECEIPT).contains(&digest(read(TABLE).as_bytes())) && read(RECEIPT).contains(&digest(read(TERMS).as_bytes())));
        let elsewhere = root.join("table.json");
        assert!(command(&root, &paths, &Done::To(&elsewhere)).unwrap());
        assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), read(TABLE));
        assert!(command(&root, &paths, &Done::To(&root.join("no/folder"))).is_err());
        // A table made by hand, and a receipt of other tables of the tree.
        std::fs::write(root.join(TABLE), read(TABLE).replace("14", "15")).unwrap();
        assert!(!command(&root, &paths, &Done::Verified).unwrap());
        assert!(command(&root, &paths, &Done::Written).unwrap());
        std::fs::write(root.join(SHORT_WORDS), r#"{"cyrillic": {}}"#).unwrap();
        assert!(!command(&root, &paths, &Done::Verified).unwrap());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn sources_that_are_not_those_pinned_stop_the_command() {
        let (root, mut paths) = small_tree("sources");
        let refused = |paths: &Paths| command(&root, paths, &Done::Verified).unwrap_err();
        for place in 0..paths.pins.len() {
            let pin = std::mem::take(&mut paths.pins[place]);
            assert!(refused(&paths).contains("differs from the pinned"), "{place}");
            paths.pins[place] = pin;
        }
        for path in [TERMS, SHORT_WORDS, CAPITALS] {
            let text = std::fs::read(root.join(path)).unwrap();
            std::fs::write(root.join(path), "{}").unwrap();
            assert!(refused(&paths).starts_with(path));
            std::fs::write(root.join(path), text).unwrap();
        }
        for path in [TERMS, SHORT_WORDS, CAPITALS, ENGLISH_LEXICON] {
            let text = std::fs::read(root.join(path)).unwrap();
            std::fs::remove_file(root.join(path)).unwrap();
            assert!(refused(&paths).starts_with(path));
            std::fs::write(root.join(path), text).unwrap();
        }
        // Pages that share no word with the table, or hold a word alone, and a message with no text.
        for (place, text, said) in [(1, "docker\t1\n", "no name"), (1, "docker\n", "without its counts"), (0, "{}\n", "a message")] {
            std::fs::write([&paths.messages, &paths.pages][place], gz(text)).unwrap();
            paths.pins[place] = digest(&gz(text));
            assert!(refused(&paths).contains(said), "{said}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[derive(Deserialize)]
    struct Recorded {
        tree: Vec<RecordedFile>,
        file: RecordedFile,
    }

    #[derive(Deserialize)]
    struct RecordedFile {
        path: String,
        sha256: String,
    }

    /// Made beside other tables, it would hold words they hold, or keys they count as Russian words.
    #[test]
    fn the_table_of_the_tree_was_made_beside_the_tables_of_the_tree() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let recorded: Recorded = json::loads(std::fs::read(root.join(RECEIPT)).unwrap()).unwrap();
        for file in recorded.tree.iter().chain([&recorded.file]) {
            assert_eq!(file.sha256, crate::corpus::checksum(&root.join(&file.path)).unwrap(), "{}: run `ks-train recent-terms`", file.path);
        }
        let terms: Terms = json::loads(std::fs::read(root.join(TERMS)).unwrap()).unwrap();
        let recent: RecentTerms = json::loads(std::fs::read(root.join(TABLE)).unwrap()).unwrap();
        assert!(recent.latin.iter().all(|(word, count)| *count > 0 && !terms.latin.contains_key(word)));
        for name in ["chatgpt", "openai", "deepseek", "ollama", "vllm", "pnpm", "qwik", "trpc"] {
            assert!(recent.latin.contains_key(name), "{name}");
        }
    }
}
