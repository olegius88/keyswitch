//! The pairs of a prefix model of schema six: at the second letter of a word its two keys are all there is to read, and what they
//! say is how much oftener words of the other layout begin with them than words of the typed one. No fit is needed for that. The
//! weight of a pair is the log odds that a word begun so is meant in the other layout, one word in twenty being typed in the wrong
//! one: how often the words of the other language begin with the keys, against how often those of the typed language do, or come to
//! by a slip of the finger.
//!
//! The first three and four keys say the same, and more of them: `агт` begins no Russian word, where the fitted weights waited for a
//! fourth letter with every word (cycle v117). Such a start stands beside the fitted weights and only switches. Words in capitals have
//! rows of their own, since abbreviations begin as no word does, and so has a name led by a sign whose key is a Russian letter
//! (`.net`, `[code]`).
//!
//! Each count is taken where it speaks most against the switch. Words as meant are counted in messages of developers, in film
//! subtitles, which hold what people say to each other, and in the term tables; the words of the other language where they are typed
//! into a text beside the first, in the messages and the table of its technical terms. A start met in none of them is a fifth of a
//! word in all of them together. A start whose odds fall short of the threshold of its length gets no row, and the model waits for the
//! next letter.
//!
//! `prefix-pairs` counts the texts (`count`), and a fit whose recipe names the counts adds the rows (`rows`) and measures them on
//! messages kept apart (`measured`).
use ks_cast::To as _;
use crate::DETERMINISTIC_ROUNDING_DECIMALS;
use crate::artifact::canonical_of;
use crate::evaluate::script_group;
use crate::physical::{hex, pair};
use flate2::read::MultiGzDecoder;
use ks_context::constants::{
    EARLY_PREFIX_FEATURE_VERSION, PAIR_PREFIX_FEATURE_VERSION, PREFIX_LENGTH_THRESHOLD_BUCKETS, PREFIX_PAIR_CHARACTERS, PREFIX_START_MAX_CHARACTERS,
};
use ks_context::prefix_schema::{length_threshold_bucket, start_feature};
use ks_context::typo_correction::keyboard_neighbours;
use ks_text::layouts::{RU_KEYS, US_KEYS};
use ks_text::{Indent, JsonOptions, py_round_ndigits, pystr};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: u32 = 2;
const KIND: &str = "prefix-pairs";
const VERSION_HASH_CHARACTERS: usize = 12;
const NEWS_ORIGIN: &str = "Leipzig Corpora Collection, word lists of its Russian corpora (D. Goldhahn, T. Eckart, U. Quasthoff, LREC 2012)";
const NEWS_LICENSE: &str = "CC BY 4.0";
const TERM_TABLE: &str = "resources/models/context-term-frequency.json";
const CAPITALS_TABLE: &str = "resources/models/context-capitals-frequency.json";
/// The share of a softmax a row leaves to keeping the word and to suggesting: none.
const RULED_OUT: f64 = -20.0;
const MILLION: f64 = 1e6;

/// The words of one language, and how many of them begin with each two, three and four letters.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Starts {
    pub words: u64,
    pub starts: BTreeMap<String, u64>,
}

impl Starts {
    fn add(&mut self, letters: &str, count: u64) {
        self.words += count;
        self.begin(letters, count);
    }

    /// Counts the starts of `keys`, and no word.
    fn begin(&mut self, keys: &str, count: u64) {
        for length in PREFIX_PAIR_CHARACTERS..=PREFIX_START_MAX_CHARACTERS.min(pystr::len(keys)) {
            *self.starts.entry(first(keys, length)).or_insert(0) += count;
        }
    }

    /// The share of the words that begin with one of the starts, none of which begins with another.
    fn share_of(&self, starts: impl IntoIterator<Item = String>) -> f64 {
        let met: u64 = starts.into_iter().map(|start| self.starts.get(&start).copied().unwrap_or(0)).sum();
        met.to::<f64>() / self.words.max(1).to::<f64>()
    }

    fn share(&self, start: &str) -> f64 {
        self.share_of([start.to_owned()])
    }
}

/// The first letters of a word, as many as `length`.
fn first(word: &str, length: usize) -> String {
    word.chars().take(length).collect()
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
    /// Words written in capitals, by their letters in small ones.
    #[serde(default)]
    pub latin_capitals: Starts,
    #[serde(default)]
    pub russian_capitals: Starts,
    /// Words with two capitals before small letters, by their letters in small ones: names (`QString`), and words Shift was held too
    /// long for (`НАшли`).
    #[serde(default)]
    pub latin_names: Starts,
    #[serde(default)]
    pub russian_names: Starts,
}

/// How a word is written: as words are, a capital at its start at most, in capitals, or with two of them before small letters.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Written {
    Word,
    Capitals,
    Name,
}

impl Written {
    /// None for a word with a capital further in (`iOS`, `jQuery`).
    fn of(word: &str) -> Option<Written> {
        let capitals: Vec<bool> = word.chars().map(ks_text::ucd::isupper).collect();
        match capitals.as_slice() {
            all if all.iter().all(|capital| *capital) => Some(Written::Capitals),
            [_, small @ ..] if small.iter().all(|capital| !capital) => Some(Written::Word),
            // One more small letter than the rows read: `IDs` is an abbreviation and its ending.
            [true, true, false, false, ..] => Some(Written::Name),
            _ => None,
        }
    }

    /// The keys of a start written so.
    fn keys(self, small: &str) -> String {
        let capitals = match self {
            Written::Word => 0,
            Written::Capitals => usize::MAX,
            Written::Name => PREFIX_PAIR_CHARACTERS,
        };
        small.chars().enumerate().flat_map(|(place, letter)| if place < capitals { letter.to_uppercase().collect::<Vec<_>>() } else { vec![letter] }).collect()
    }
}

impl Counted {
    fn of(&self, group: i64, written: Written) -> &Starts {
        match (group == 1, written) {
            (true, Written::Word) => &self.russian,
            (false, Written::Word) => &self.latin,
            (true, Written::Capitals) => &self.russian_capitals,
            (false, Written::Capitals) => &self.latin_capitals,
            (true, Written::Name) => &self.russian_names,
            (false, Written::Name) => &self.latin_names,
        }
    }

    /// Counts a word of letters of one layout that is written as a word is, a capital at its start at most, or in capitals. `led`: the key
    /// of the sign right before a Latin one, as the English layout types it without Shift; the keys begin a word of their own with it.
    fn add(&mut self, word: &str, led: Option<char>, count: u64) {
        let folded = pystr::casefold(word);
        let mut letters = folded.chars();
        let (Some(one), Some(two)) = (letters.next(), letters.next()) else { return };
        let (Some(group), other) = (script_group(one), script_group(two)) else { return };
        if other != Some(group) {
            return;
        }
        match (Written::of(word), group) {
            (Some(Written::Capitals), 1) => self.russian_capitals.add(&folded, count),
            (Some(Written::Capitals), _) => self.latin_capitals.add(&folded, count),
            (Some(Written::Name), 1) => self.russian_names.add(&folded, count),
            (Some(Written::Name), _) => self.latin_names.add(&folded, count),
            (Some(Written::Word), 1) => self.russian.add(&folded, count),
            (Some(Written::Word), _) => {
                self.latin.add(&folded, count);
                if let Some(sign) = led {
                    self.latin.begin(&format!("{sign}{folded}"), count);
                }
            }
            (None, _) => {}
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
    /// The words in capitals of news, web pages and the encyclopedia: abbreviations messages hold few of.
    #[serde(default)]
    pub news: Counted,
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
    /// Of a million words typed as meant the pairs may turn so many in the messages held out, in either direction.
    pub most_turned_per_million: f64,
    /// The same for the starts of three and four keys, over what the pairs turn, by the layout group of the keys. The messages hold
    /// Russian words typed in the wrong layout too (`ghbd`), and those are counted here as turned.
    pub starts_turned_per_million: [f64; 2],
}

/// What the rows of a direction do to the messages held out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Measured {
    pub pairs: usize,
    /// The share of the words of the other language switched at their second letter; for the longer starts, by their fourth.
    pub switched: f64,
    /// The words of the typed language that begin with a row that switches, of a million; for the longer starts, those no pair turns.
    pub turned_per_million: f64,
}

/// What a fit seals of its pairs, and of the longer starts and those in capitals.
#[derive(Clone, Debug, Serialize)]
pub struct PairSeal {
    pub counts: String,
    pub counts_sha256: String,
    pub thresholds: [f64; 2],
    pub held_out: [Measured; 2],
    pub starts: [Measured; 2],
    /// Those of words in capitals, typed in the Russian layout.
    pub capitals: Measured,
    /// Those of names with two capitals before small letters, typed in the Russian layout.
    pub names: Measured,
}

/// The starts of one direction that switch, with their log odds.
type Odds = BTreeMap<String, f64>;
/// The thresholds of an artifact by the length of the start and the layout group of its keys.
type Thresholds = [[f64; 2]; PREFIX_LENGTH_THRESHOLD_BUCKETS];

/// The words of a table of terms, whole, for the slips and for the counts of texts of its kind.
type Words = BTreeMap<String, u64>;

#[derive(Deserialize)]
struct TermTable {
    russian: Words,
    cyrillic: Words,
    latin: Words,
    english: Words,
}

/// The words of the texts in capitals (`context-capitals-frequency.json`), as far as the starts read them.
#[derive(Deserialize)]
struct CapitalsTable {
    technical_cyrillic: Words,
    technical_latin: Words,
    web_cyrillic: Words,
    web_latin: Words,
}

fn starts_of(words: &Words) -> Counted {
    let mut counted = Counted::default();
    for (word, count) in words {
        counted.add(word, None, *count);
    }
    counted
}

/// The share of the words of a language a slip makes begin with each start of `length` keys.
fn slipped(words: &Words, keys: &str, slips: SlipShares, length: usize) -> Result<Odds, String> {
    let neighbours = keyboard_neighbours(keys).map_err(|error| error.name.to_string())?;
    let beside = |letter: char| neighbours.get(&letter).map_or("", String::as_str).chars().filter(|key| key.is_alphabetic()).collect::<Vec<char>>();
    let (mut heads, mut total): (BTreeMap<Vec<char>, u64>, u64) = (BTreeMap::new(), 0);
    for (word, count) in words {
        let head: Vec<char> = word.chars().take(length + 1).collect();
        if head.len() >= length && head[..length].iter().all(|letter| letter.is_alphabetic()) {
            *heads.entry(head).or_insert(0) += count;
            total += count;
        }
    }
    let mut out = Odds::new();
    for (head, count) in &heads {
        let share = count.to::<f64>() / total.to::<f64>();
        let start = &head[..length];
        let mut add = |keys: &[char], slip: f64| *out.entry(keys.iter().take(length).collect()).or_insert(0.0) += share * slip;
        for place in 0..length {
            let (before, letter, after) = (&start[..place], start[place], &start[place + 1..]);
            if let Some((next, rest)) = after.split_first() {
                if *next != letter {
                    add(&[before, &[*next, letter], rest].concat(), slips.swapped);
                }
                add(&[before, &[letter, letter], after].concat(), slips.doubled);
            }
            let near = beside(letter);
            for key in &near {
                add(&[before, &[*key], after].concat(), slips.neighbour / near.len().to::<f64>());
            }
            if let Some(next) = head.get(length) {
                add(&[before, after, &[*next]].concat(), slips.missed);
            }
        }
    }
    Ok(out)
}

/// The log odds that a word begun with each start of keys, typed in the layout of `group`, is meant in the other; for words in
/// capitals, against the abbreviations of the typed language and its words alike, which are typed under Caps Lock too, and for names
/// with two of them, against its words with two and all the rest, any of which Shift may be held too long for.
fn log_odds(counts: &PairCounts, tables: &(TermTable, CapitalsTable), options: &PairOptions, group: i64, written: Written) -> Result<Odds, String> {
    let (terms, upper) = tables;
    let (keys, prose, technical, beside) =
        if group == 1 { (RU_KEYS, &terms.russian, &terms.cyrillic, &terms.latin) } else { (US_KEYS, &terms.english, &terms.latin, &terms.russian) };
    let (named, web) = if group == 1 { (&upper.technical_cyrillic, &upper.web_cyrillic) } else { (&upper.technical_latin, &upper.web_latin) };
    let mut slips = Odds::new();
    for length in PREFIX_PAIR_CHARACTERS..=PREFIX_START_MAX_CHARACTERS {
        slips.extend(slipped(prose, keys, options.slips, length)?);
    }
    let (prose, technical, beside) = (starts_of(prose), starts_of(technical), starts_of(beside));
    let (named, web) = (starts_of(named), starts_of(web));
    let words = [&counts.messages, &counts.subtitles, &prose, &technical].map(|source| source.of(group, Written::Word));
    let abbreviations = [&counts.messages, &counts.news, &named, &web].map(|source| source.of(group, Written::Capitals));
    let names = [counts.messages.of(group, Written::Name)];
    let own = match written {
        Written::Word => &[][..],
        Written::Capitals => &abbreviations[..],
        Written::Name => &names[..],
    };
    let counted: u64 = if written == Written::Capitals { own } else { &words[..] }.iter().map(|source| source.words).sum();
    let unseen = options.unseen_words / counted.max(1).to::<f64>();
    let turned = [&counts.messages, &beside].map(|source| source.of(1 - group, written));
    let messages = |group: i64, written: Written| counts.messages.of(group, written).words.max(1).to::<f64>();
    // Of the words in capitals more are of the other language than of all words: in messages of developers one Latin word of seven is
    // written so, and one Russian word of three hundred.
    let capitals = messages(1 - group, Written::Capitals) / messages(1 - group, Written::Word) * messages(group, Written::Word) / messages(group, Written::Capitals);
    let prior = (options.wrong_layout_share / (1.0 - options.wrong_layout_share)).ln() + if written == Written::Capitals { capitals.ln() } else { 0.0 };
    let (from, to) = if group == 1 { ("ru", "us") } else { ("us", "ru") };
    let mut out = Odds::new();
    for start in turned[0].starts.keys() {
        let typed = pair().translate(start, to, from).expect("the pair of layouts");
        if !typed.chars().all(char::is_alphabetic) {
            continue;
        }
        // The tables hold words alone, and of those in capitals abbreviations (`SELECT` is none): the rest are counted in the messages.
        let sources = if start.starts_with(char::is_alphabetic) && written == Written::Word { &turned[..] } else { &turned[..1] };
        let least = sources.iter().map(|source| source.share(start)).fold(f64::INFINITY, f64::min);
        let most = words.iter().chain(own).map(|source| source.share(&typed)).fold(0.0, f64::max);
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

/// The starts of `rows` a word is switched at: those no shorter one of them begins.
fn soonest(rows: &Odds) -> impl Iterator<Item = &String> {
    rows.keys().filter(|keys| (PREFIX_PAIR_CHARACTERS..pystr::len(keys)).all(|length| !rows.contains_key(&first(keys, length))))
}

/// The rows of a recipe's counts, by name, and what they do to the messages held out: none that turn more of the words typed as meant
/// than the recipe lets them. `lengths`: the thresholds the fitted weights were calibrated at, by length; a start of three keys and more
/// switches at the same, and a pair at the recipe's own.
pub fn rows(root: &Path, options: &PairOptions, lengths: Thresholds) -> Result<(BTreeMap<String, [f64; crate::ACTIONS]>, PairSeal), String> {
    let read = |path: &Path| std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()));
    let path = root.join(&options.counts);
    let bytes = read(&path)?;
    let counts: PairCounts = ks_text::json::loads(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    if (counts.schema_version, counts.kind.as_str()) != (SCHEMA_VERSION, KIND) {
        return Err(format!("{}: not the counts of pairs", path.display()));
    }
    let (terms, upper) = (root.join(TERM_TABLE), root.join(CAPITALS_TABLE));
    let tables: (TermTable, CapitalsTable) = (
        ks_text::json::loads(read(&terms)?).map_err(|error| format!("{}: {error}", terms.display()))?,
        ks_text::json::loads(read(&upper)?).map_err(|error| format!("{}: {error}", upper.display()))?,
    );
    let most = options.most_turned_per_million;
    let held = |measured: Measured, most: f64| if measured.turned_per_million > most {
        Err(format!("the starts of words turn {} words of a million typed as meant, and the recipe lets them turn {most}", measured.turned_per_million))
    } else {
        Ok(measured)
    };
    let mut out = BTreeMap::new();
    let mut switching = |group: i64, written: Written| -> Result<Odds, String> {
        let side = usize::from(group == 1);
        let mut found = log_odds(&counts, &tables, options, group, written)?;
        // Two capitals may be Shift held one letter too long (`ЦЩкдв` is `World`), whose case is fixed as the word ends.
        found.retain(|keys, _| written == Written::Word || pystr::len(keys) > PREFIX_PAIR_CHARACTERS);
        found.retain(|keys, odds| *odds >= bound(if pystr::len(keys) == PREFIX_PAIR_CHARACTERS { options.thresholds[side] } else { lengths[length_threshold_bucket(pystr::len(keys))][side] }));
        out.extend(found.iter().map(|(keys, odds)| {
            (start_feature(&written.keys(keys), group), [RULED_OUT, py_round_ndigits(*odds, DETERMINISTIC_ROUNDING_DECIMALS).expect("finite odds"), 0.0, RULED_OUT])
        }));
        Ok(found)
    };
    let (mut pairs, mut starts) = (Vec::new(), Vec::new());
    for (group, turned) in [0, 1].into_iter().zip(options.starts_turned_per_million) {
        let found = switching(group, Written::Word)?;
        let (short, soon) = (found.keys().filter(|keys| pystr::len(keys) == PREFIX_PAIR_CHARACTERS).collect::<Vec<_>>(), soonest(&found).collect::<Vec<_>>());
        let longer = soon.iter().copied().filter(|keys| pystr::len(keys) > PREFIX_PAIR_CHARACTERS).collect::<Vec<_>>();
        let text = [counts.held_out.of(1 - group, Written::Word), counts.held_out.of(group, Written::Word)];
        pairs.push(held(measured(text, &short, &short, short.len(), group), most)?);
        starts.push(held(measured(text, &soon, &longer, found.len() - short.len(), group), turned)?);
    }
    // Capitals of the English layout tell one word of sixteen from a Russian one: they are left to the end of the word.
    let upper = switching(1, Written::Capitals)?;
    let soon = soonest(&upper).collect::<Vec<_>>();
    let capitals = held(measured([counts.held_out.of(0, Written::Capitals), counts.held_out.of(1, Written::Capitals)], &soon, &soon, upper.len(), 1), most)?;
    let inner = switching(1, Written::Name)?;
    let soon = soonest(&inner).collect::<Vec<_>>();
    // Against every Russian word: Shift may be held too long for any.
    let names = held(measured([counts.held_out.of(0, Written::Name), counts.held_out.of(1, Written::Word)], &soon, &soon, inner.len(), 1), most)?;
    let seal = PairSeal { counts: options.counts.clone(), counts_sha256: hex(&Sha256::digest(&bytes)), thresholds: options.thresholds, held_out: [pairs[0], pairs[1]], starts: [starts[0], starts[1]], capitals, names };
    Ok((out, seal))
}

/// What starts typed in the layout of `group` do to a text (`others`, `own`: how the words of the other language and of this one begin): which
/// share of the other language's words `switching` ones begin, and how many of this one's `turning` ones do.
fn measured([others, own]: [&Starts; 2], switching: &[&String], turning: &[&String], pairs: usize, group: i64) -> Measured {
    let (from, to) = if group == 1 { ("ru", "us") } else { ("us", "ru") };
    let read = switching.iter().map(|keys| pair().translate(keys, from, to).expect("the pair of layouts"));
    Measured {
        pairs,
        // A name led by a sign is counted as a word without it.
        switched: others.share_of(read.filter(|start| start.starts_with(char::is_alphabetic))),
        turned_per_million: own.share_of(turning.iter().map(|keys| (*keys).clone())) * MILLION,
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
    length_conversion_thresholds: Thresholds,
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

/// A run of letters of one layout in a text, a word by itself, and the key of the sign that leads it (`led_by`).
struct Run<'a> {
    text: &'a str,
    led: Option<char>,
}

/// The key of `sign`, as the English layout types it without Shift, where it leads a name and types a letter of the Russian layout: `.net`,
/// `(<div`, not `end.net`. A double quote is closed at the end of its word, and is left to it.
fn led_by(before: Option<char>, sign: Option<char>) -> Option<char> {
    let sign = sign.filter(|sign| sign.is_ascii_punctuation() && *sign != '"' && before.is_none_or(|character| character.is_whitespace() || character == '('))?;
    let letter = pair().translate(&sign.to_string(), "us", "ru").ok().filter(|letter| letter.chars().all(char::is_alphabetic))?;
    pair().translate(&pystr::casefold(&letter), "ru", "us").ok()?.chars().next()
}

/// The letters of a text that stand together, each run of them a word unless a letter, a digit or an underscore is right before it.
fn words_of(text: &str) -> Vec<Run<'_>> {
    let mut out = Vec::new();
    let mut start: Option<(usize, i64, Option<char>)> = None;
    let (mut before, mut last): (Option<char>, Option<char>) = (None, None);
    let joined = |before: Option<char>| before.is_some_and(|character| character.is_alphanumeric() || character == '_');
    for (at, character) in text.char_indices().chain([(text.len(), ' ')]) {
        let group = script_group(character);
        if let Some((from, held, led)) = start
            && group != Some(held)
        {
            out.push(Run { text: text.get(from..at).unwrap_or_default(), led });
            start = None;
        }
        if start.is_none()
            && let Some(group) = group
            && !joined(last)
        {
            start = Some((at, group, led_by(before, last)));
        }
        (before, last) = (last, Some(character));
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
    /// Lists of the words of the Leipzig Corpora Collection, `<number> <word> <count>` a line, by tabs.
    pub news: &'a [PathBuf],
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
            out.add(word.text, word.led, 1);
        }
        Ok(())
    };
    let (origin, license) = (request.messages_origin, request.messages_license);
    let subtitles = counted(request.subtitles, crate::typo_frequency::ATTRIBUTION, crate::typo_frequency::LICENSE, |line, out| {
        let (word, count) = line.rsplit_once(' ').ok_or_else(|| format!("no count in {line:?}"))?;
        let count: u64 = count.parse().map_err(|_| format!("no count in {line:?}"))?;
        if count >= request.subtitles_least {
            out.add(word, None, count);
        }
        Ok(())
    })?;
    let news = counted(request.news, NEWS_ORIGIN, NEWS_LICENSE, |line, out| {
        let mut fields = line.split('\t').skip(1);
        let (Some(word), Some(count)) = (fields.next(), fields.next()) else { return Err(format!("no count in {line:?}")) };
        let count: u64 = count.parse().map_err(|_| format!("no count in {line:?}"))?;
        if Written::of(word) == Some(Written::Capitals) {
            out.add(word, None, count);
        }
        Ok(())
    })?;
    let counts = PairCounts {
        schema_version: SCHEMA_VERSION, kind: KIND.to_owned(), messages: counted(request.messages, origin, license, message)?, subtitles, news,
        held_out: counted(request.held_out, origin, license, message)?,
    };
    let options = JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(1)), sort_keys: true, ..JsonOptions::default() };
    std::fs::write(request.output, ks_text::json::dumps(&counts, &options) + "\n").map_err(|error| format!("{}: {error}", request.output.display()))?;
    Ok(counts)
}
