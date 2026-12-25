//! The pairs of a prefix model of schema six: at the second letter of a word its two keys are all there is to read, and what they
//! say is how much oftener words of the other layout begin with them than words of the typed one. No fit is needed for that. The
//! weight of a pair is the log odds that a word begun so is meant in the other layout, one word in twenty being typed in the wrong
//! one: how often the words of the other language begin with the keys, against how often those of the typed language do, or come to
//! by a slip of the finger.
//!
//! Each count is taken where it speaks most against the switch. Words as meant are counted in messages of developers, in film
//! subtitles, which hold what people say to each other, and in the term tables; the words of the other language where they are typed
//! into a text beside the first, in the messages and the table of its technical terms. A pair met in none of them is a fifth of a
//! word in all of them together. A pair whose odds fall short of its threshold gets no row, and the model waits for the third letter.
//!
//! `prefix-pairs` counts the texts (`count`), and a fit whose recipe names the counts adds the rows (`rows`) and measures them on
//! messages kept apart (`measured`).
use ks_cast::To as _;
use crate::DETERMINISTIC_ROUNDING_DECIMALS;
use crate::artifact::canonical_of;
use crate::evaluate::script_group;
use crate::physical::{hex, pair};
use flate2::read::MultiGzDecoder;
use ks_context::constants::{EARLY_PREFIX_FEATURE_VERSION, PAIR_PREFIX_FEATURE_VERSION, PREFIX_LENGTH_THRESHOLD_BUCKETS, PREFIX_PAIR_CHARACTERS};
use ks_context::prefix_schema::pair_feature;
use ks_context::typo_correction::keyboard_neighbours;
use ks_text::layouts::{RU_KEYS, US_KEYS};
use ks_text::{Indent, JsonOptions, py_round_ndigits, pystr};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: u32 = 1;
const KIND: &str = "prefix-pairs";
const VERSION_HASH_CHARACTERS: usize = 12;
const TERM_TABLE: &str = "resources/models/context-term-frequency.json";
/// The share of a softmax a row leaves to keeping the word and to suggesting: none.
const RULED_OUT: f64 = -20.0;
const MILLION: f64 = 1e6;

/// The words of one language, and how many of them begin with each two letters.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Starts {
    pub words: u64,
    pub starts: BTreeMap<String, u64>,
}

impl Starts {
    fn add(&mut self, start: String, count: u64) {
        self.words += count;
        *self.starts.entry(start).or_insert(0) += count;
    }

    /// The share of the words that begin with one of the pairs.
    fn share_of(&self, pairs: impl IntoIterator<Item = String>) -> f64 {
        let met: u64 = pairs.into_iter().map(|start| self.starts.get(&start).copied().unwrap_or(0)).sum();
        met.to::<f64>() / self.words.max(1).to::<f64>()
    }

    fn share(&self, start: &str) -> f64 {
        self.share_of([start.to_owned()])
    }
}

/// The words of both languages in one kind of text, by the layout group they are typed in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counted {
    pub origin: String,
    pub license: String,
    /// The files counted, by name, with the checksum of each.
    pub files: BTreeMap<String, String>,
    pub latin: Starts,
    pub russian: Starts,
}

impl Counted {
    fn of(&self, group: i64) -> &Starts {
        if group == 1 { &self.russian } else { &self.latin }
    }

    /// Counts a word of letters of one layout that is written as a word is, a capital at its start at most.
    fn add(&mut self, word: &str, count: u64) {
        let folded = pystr::casefold(word);
        let mut letters = folded.chars();
        let (Some(first), Some(second)) = (letters.next(), letters.next()) else { return };
        let (Some(group), other) = (script_group(first), script_group(second)) else { return };
        if other == Some(group) && !word.chars().skip(1).any(ks_text::ucd::isupper) {
            if group == 1 { &mut self.russian } else { &mut self.latin }.add([first, second].iter().collect(), count);
        }
    }
}

/// The counts a recipe names (`PairOptions::counts`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairCounts {
    pub schema_version: u32,
    pub kind: String,
    pub messages: Counted,
    pub subtitles: Counted,
    /// Messages none of which is among `messages`: what the rows are measured on.
    pub held_out: Counted,
}

/// How often a key of a word goes wrong, by the slip. A switch made at a slip costs little, since the letters are erased anyway:
/// the recipe counts a tenth of the keys people mistype.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlipShares {
    pub neighbour: f64,
    pub missed: f64,
    pub swapped: f64,
    pub doubled: f64,
}

/// What a recipe says of the pairs.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairOptions {
    /// The counts, relative to the tree.
    pub counts: String,
    /// How many words are typed in the layout of the other language.
    pub wrong_layout_share: f64,
    /// How many words a pair no text holds stands for.
    pub unseen_words: f64,
    pub slips: SlipShares,
    /// The threshold of each direction, by the layout group of the keys: the artifact's for two letters.
    pub thresholds: [f64; 2],
    /// Of a million words typed as meant the rows may turn so many in the messages held out, in either direction.
    pub most_turned_per_million: f64,
}

/// What the rows of a direction do to the messages held out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Measured {
    pub pairs: usize,
    /// The share of the words of the other language switched at their second letter.
    pub switched: f64,
    /// The words of the typed language that begin with a pair that switches, of a million.
    pub turned_per_million: f64,
}

/// What a fit seals of its pairs.
#[derive(Clone, Debug, Serialize)]
pub struct PairSeal {
    pub counts: String,
    pub counts_sha256: String,
    pub thresholds: [f64; 2],
    pub held_out: [Measured; 2],
}

/// The words of a table of terms, whole, for the slips and for the counts of texts of its kind.
type Words = BTreeMap<String, u64>;

#[derive(Deserialize)]
struct TermTable {
    russian: Words,
    cyrillic: Words,
    latin: Words,
    english: Words,
}

fn starts_of(words: &Words) -> Counted {
    let mut counted = Counted::default();
    for (word, count) in words {
        counted.add(word, *count);
    }
    counted
}

/// The share of the words of a language a slip makes begin with each pair.
fn slipped(words: &Words, keys: &str, slips: SlipShares) -> Result<BTreeMap<String, f64>, String> {
    let neighbours = keyboard_neighbours(keys).map_err(|error| error.name.to_string())?;
    let beside = |letter: char| neighbours.get(&letter).map_or("", String::as_str).chars().filter(|key| key.is_alphabetic()).collect::<Vec<char>>();
    let (mut heads, mut total): (BTreeMap<Vec<char>, u64>, u64) = (BTreeMap::new(), 0);
    for (word, count) in words {
        let head: Vec<char> = word.chars().take(PREFIX_PAIR_CHARACTERS + 1).collect();
        if head.len() >= PREFIX_PAIR_CHARACTERS && head[..PREFIX_PAIR_CHARACTERS].iter().all(|letter| letter.is_alphabetic()) {
            *heads.entry(head).or_insert(0) += count;
            total += count;
        }
    }
    let mut out: BTreeMap<String, f64> = BTreeMap::new();
    for (head, count) in &heads {
        let share = count.to::<f64>() / total.to::<f64>();
        let (first, second, third) = (head[0], head[1], head.get(PREFIX_PAIR_CHARACTERS).copied());
        let mut add = |pair: [char; PREFIX_PAIR_CHARACTERS], slip: f64| *out.entry(pair.iter().collect()).or_insert(0.0) += share * slip;
        if first != second {
            add([second, first], slips.swapped);
        }
        add([first, first], slips.doubled);
        for (keys, turned) in [(beside(first), true), (beside(second), false)] {
            for key in &keys {
                add(if turned { [*key, second] } else { [first, *key] }, slips.neighbour / keys.len().to::<f64>());
            }
        }
        if let Some(third) = third {
            add([first, third], slips.missed);
            add([second, third], slips.missed);
        }
    }
    Ok(out)
}

/// The log odds that a word begun with each pair of keys, typed in the layout of `group`, is meant in the other.
fn log_odds(counts: &PairCounts, table: &TermTable, options: &PairOptions, group: i64) -> Result<BTreeMap<String, f64>, String> {
    let other = 1 - group;
    let (keys, prose, technical, beside) =
        if group == 1 { (RU_KEYS, &table.russian, &table.cyrillic, &table.latin) } else { (US_KEYS, &table.english, &table.latin, &table.russian) };
    let (prose, technical, beside, slips) = (starts_of(prose), starts_of(technical), starts_of(beside), slipped(prose, keys, options.slips)?);
    let meant = [&counts.messages, &counts.subtitles, &prose, &technical].map(|source| source.of(group));
    let turned = [&counts.messages, &beside].map(|source| source.of(other));
    let unseen = options.unseen_words / meant.iter().map(|source| source.words).sum::<u64>().max(1).to::<f64>();
    let prior = (options.wrong_layout_share / (1.0 - options.wrong_layout_share)).ln();
    let (from, to) = if group == 1 { ("ru", "us") } else { ("us", "ru") };
    let mut out = BTreeMap::new();
    for start in turned[0].starts.keys() {
        let typed = pair().translate(start, to, from).expect("the pair of layouts");
        if !typed.chars().all(char::is_alphabetic) {
            continue;
        }
        let least = turned.iter().map(|source| source.share(start)).fold(f64::INFINITY, f64::min);
        let most = meant.iter().map(|source| source.share(&typed)).fold(0.0, f64::max);
        if least > 0.0 {
            out.insert(typed.clone(), prior + least.ln() - (most + unseen + slips.get(&typed).copied().unwrap_or(0.0)).ln());
        }
    }
    Ok(out)
}

/// The threshold as log odds.
fn bound(threshold: f64) -> f64 {
    (threshold / (1.0 - threshold)).ln()
}

/// The rows of a recipe's pairs, by name, and what they do to the messages held out: none that turn more of the words typed as meant
/// than the recipe lets them.
pub fn rows(root: &Path, options: &PairOptions) -> Result<(BTreeMap<String, [f64; crate::ACTIONS]>, PairSeal), String> {
    let read = |path: &Path| std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()));
    let (path, terms) = (root.join(&options.counts), root.join(TERM_TABLE));
    let bytes = read(&path)?;
    let counts: PairCounts = ks_text::json::loads(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    if (counts.schema_version, counts.kind.as_str()) != (SCHEMA_VERSION, KIND) {
        return Err(format!("{}: not the counts of pairs", path.display()));
    }
    let table: TermTable = ks_text::json::loads(read(&terms)?).map_err(|error| format!("{}: {error}", terms.display()))?;
    let mut out = BTreeMap::new();
    let mut held_out = Vec::with_capacity(options.thresholds.len());
    for (group, threshold) in [0, 1].into_iter().zip(options.thresholds) {
        let mut pairs = log_odds(&counts, &table, options, group)?;
        pairs.retain(|_, odds| *odds >= bound(threshold));
        held_out.push(measured(&counts.held_out, &pairs, group));
        out.extend(pairs.iter().map(|(keys, odds)| (pair_feature(keys, group), [RULED_OUT, py_round_ndigits(*odds, DETERMINISTIC_ROUNDING_DECIMALS).expect("finite odds"), 0.0, RULED_OUT])));
    }
    if let Some(worst) = held_out.iter().find(|measured| measured.turned_per_million > options.most_turned_per_million) {
        return Err(format!("the pairs turn {} words of a million typed as meant, and the recipe lets them turn {}", worst.turned_per_million, options.most_turned_per_million));
    }
    let seal = PairSeal { counts: options.counts.clone(), counts_sha256: hex(&Sha256::digest(&bytes)), thresholds: options.thresholds, held_out: [held_out[0], held_out[1]] };
    Ok((out, seal))
}

/// What pairs typed in the layout of `group` do to a text.
fn measured(text: &Counted, pairs: &BTreeMap<String, f64>, group: i64) -> Measured {
    let (from, to) = if group == 1 { ("ru", "us") } else { ("us", "ru") };
    let read = |keys: &String| pair().translate(keys, from, to).expect("the pair of layouts");
    Measured {
        pairs: pairs.len(),
        switched: text.of(1 - group).share_of(pairs.keys().map(read)),
        turned_per_million: text.of(group).share_of(pairs.keys().cloned()) * MILLION,
    }
}

/// An artifact of schema five as the fit wrote it, and of schema six as `added` does.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    actions: Vec<String>,
    conversion_threshold: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    conversion_thresholds: Option<[f64; 2]>,
    feature_version: usize,
    kind: String,
    length_conversion_thresholds: [[f64; 2]; PREFIX_LENGTH_THRESHOLD_BUCKETS],
    #[serde(skip_serializing_if = "Option::is_none")]
    minimum_prefix_characters: Option<usize>,
    prefix_feature_version: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    prefix_lexicon: Option<String>,
    version: String,
    weights: BTreeMap<String, [f64; crate::ACTIONS]>,
    weights_sha256: String,
}

/// The fitted artifact with the rows of the pairs, and its version: schema six, asked from the second letter on at the thresholds
/// given, and the same as the fitted one from the third.
pub fn added(fitted: &[u8], rows: BTreeMap<String, [f64; crate::ACTIONS]>, thresholds: [f64; 2]) -> Result<(Vec<u8>, String), String> {
    let mut artifact: Artifact = ks_text::json::loads(fitted).map_err(|error| format!("pairs are added to a model with thresholds by length: {error}"))?;
    if artifact.feature_version != EARLY_PREFIX_FEATURE_VERSION {
        return Err(format!("pairs are added to a model of schema {EARLY_PREFIX_FEATURE_VERSION}"));
    }
    artifact.weights.extend(rows);
    let weights = canonical_of(&artifact.weights);
    artifact.weights_sha256 = hex(&Sha256::digest(weights.trim_ascii_end()));
    artifact.version = format!("prefix-v{PAIR_PREFIX_FEATURE_VERSION}-{}", artifact.weights_sha256.get(..VERSION_HASH_CHARACTERS).unwrap_or_default());
    (artifact.feature_version, artifact.prefix_feature_version) = (PAIR_PREFIX_FEATURE_VERSION, PAIR_PREFIX_FEATURE_VERSION);
    artifact.minimum_prefix_characters = Some(PREFIX_PAIR_CHARACTERS);
    artifact.length_conversion_thresholds[0] = thresholds;
    Ok((canonical_of(&artifact), artifact.version))
}

/// The letters of a text that stand together, each run of them a word unless a letter, a digit or an underscore is right before it.
fn words_of(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start: Option<(usize, i64)> = None;
    let mut last: Option<char> = None;
    let joined = |before: Option<char>| before.is_some_and(|character| character.is_alphanumeric() || character == '_');
    for (at, character) in text.char_indices().chain([(text.len(), ' ')]) {
        let group = script_group(character);
        if let Some((from, held)) = start
            && group != Some(held)
        {
            out.push(text.get(from..at).unwrap_or_default());
            start = None;
        }
        if start.is_none()
            && let Some(group) = group
            && !joined(last)
        {
            start = Some((at, group));
        }
        last = Some(character);
    }
    out
}

/// What the texts to count are and whose.
pub struct CountRequest<'a> {
    /// Messages, one JSON object a line with its `text`, gzipped.
    pub messages: &'a [PathBuf],
    pub held_out: &'a [PathBuf],
    pub messages_origin: &'a str,
    pub messages_license: &'a str,
    /// Lists of the words of subtitles, `<word> <count>` a line.
    pub subtitles: &'a [PathBuf],
    /// The fewest times a word of the subtitles is met: below it stand the wrecks of other encodings.
    pub subtitles_least: u64,
    pub output: &'a Path,
}

#[derive(Deserialize)]
struct Message {
    text: String,
}

fn counted<'a>(files: &[PathBuf], origin: &str, license: &str, mut line: impl FnMut(&str, &mut Counted) -> Result<(), String> + 'a) -> Result<Counted, String> {
    let mut out = Counted { origin: origin.to_owned(), license: license.to_owned(), ..Counted::default() };
    for path in files {
        let failed = |error: std::io::Error| format!("{}: {error}", path.display());
        let bytes = std::fs::read(path).map_err(failed)?;
        let name = path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        out.files.insert(name, hex(&Sha256::digest(&bytes)));
        let packed = path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("gz"));
        let reader: Box<dyn std::io::Read> = if packed { Box::new(MultiGzDecoder::new(bytes.as_slice())) } else { Box::new(bytes.as_slice()) };
        for text in BufReader::new(reader).lines() {
            line(&text.map_err(failed)?, &mut out).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    Ok(out)
}

/// `prefix-pairs`: counts how the words of the texts begin, for a recipe to name.
pub fn count(request: &CountRequest<'_>) -> Result<PairCounts, String> {
    let message = |line: &str, out: &mut Counted| {
        let message: Message = ks_text::json::loads(line).map_err(|error| error.to_string())?;
        for word in words_of(&message.text) {
            out.add(word, 1);
        }
        Ok(())
    };
    let (origin, license) = (request.messages_origin, request.messages_license);
    let subtitles = counted(request.subtitles, crate::typo_frequency::ATTRIBUTION, crate::typo_frequency::LICENSE, |line, out| {
        let (word, count) = line.rsplit_once(' ').ok_or_else(|| format!("no count in {line:?}"))?;
        let count: u64 = count.parse().map_err(|_| format!("no count in {line:?}"))?;
        if count >= request.subtitles_least {
            out.add(word, count);
        }
        Ok(())
    })?;
    let counts = PairCounts {
        schema_version: SCHEMA_VERSION, kind: KIND.to_owned(), messages: counted(request.messages, origin, license, message)?, subtitles,
        held_out: counted(request.held_out, origin, license, message)?,
    };
    let options = JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(1)), sort_keys: true, ..JsonOptions::default() };
    std::fs::write(request.output, ks_text::json::dumps(&counts, &options) + "\n").map_err(|error| format!("{}: {error}", request.output.display()))?;
    Ok(counts)
}
