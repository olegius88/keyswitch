//! The counted word lists the typo correction reads (`resources/typo-frequency-<locale>.bin`). The English one is the frequency
//! list of `OpenSubtitles` 2018 and the technical vocabulary of the ru.stackoverflow training split (`build_typo_frequency`). The
//! Russian one is the program's whole knowledge of what is a word. It weighs the words a slip may be undone into by the web pages,
//! the subtitles and the forum texts that write them, and holds besides every word the program's other lists count and the words of
//! two dictionaries and of web pages that a correction would change; the slips all those lists hold it leaves out (`typo_slips`).
//! The receipt records the digest of every decompressed section, so another deflate that compresses the same bytes otherwise still
//! verifies.
use ks_cast::To as _;
use crate::corpus::{checksum, read_json};
use crate::physical::hex;
use crate::typo_slips::{SLIPS_TOLD_BY, Told, told, written};
use flate2::Compression;
use flate2::read::{MultiGzDecoder, ZlibDecoder};
use flate2::write::ZlibEncoder;
use ks_context::constants::TYPO_RUSSIAN_LOCALE;
use ks_context::typo_correction::{TypoLexicon, occurrence_positions, plain_spelling};
use ks_text::{Indent, JsonOptions, json_dumps, pystr};
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MIN_LETTERS: usize = 5;
/// The shortest forms kept of the subtitles: a word of four letters may be one of five with a letter left out.
const STORED_MIN_LETTERS: usize = MIN_LETTERS - 1;
/// The shortest words a Russian slip may be undone into: `не` of `нне`.
const MEANT_MIN_LETTERS: usize = 2;
const VOCABULARY_MIN_COUNT: i64 = 20;
const SCHEMA_VERSION: i64 = 1;
const STORED_MIN_COUNT: i64 = 5;
const OCCURRENCE_MIN_COUNT: i64 = 1;
const COUNT_LOG_SCALE: f64 = 8.0;
const COUNT_LOG_SCALE_STORED: i64 = 8;
const COUNT_MAX_STORED: i64 = 255;
const FALSE_POSITIVE_RATE: f64 = 0.01;
const FORM_SEPARATOR: u8 = 0;
const ZLIB_LEVEL: u32 = 9;
const BITS_PER_BYTE: u64 = 8;
pub(crate) const REPOSITORY: &str = "https://github.com/hermitdave/FrequencyWords";
pub(crate) const COMMIT: &str = "525f9b560de45753a5ea01069454e72e9aa541c6";
pub(crate) const ATTRIBUTION: &str = "Hermit Dave, FrequencyWords, from OpenSubtitles 2018 (OPUS, http://opus.nlpl.eu/OpenSubtitles2018.php)";
pub(crate) const LICENSE: &str = "CC BY-SA 4.0 (content), MIT (code), per the repository README at the commit";
const VOCABULARY_ATTRIBUTION: &str = "ru.stackoverflow.com posts and their code, training split, CC BY-SA 4.0";
pub(crate) const MESSAGES_SHA256: &str = "b22ec01e8e62931f35b171814b68a2192014abb097ed0feffa4eb42d7109b9cd";
const CODE_SHA256: &str = "8ae3f9d850fb712b78d00aaed1a04d22037a6dd8405909fed0bb4472ea587066";
/// The dictionary whose words are left as typed though no list counts them: Russian alone, since English slips are
/// corrected only on request.
const DICTIONARY: &str = "model/intent_v1/sources/hunspell/ru_RU";
const DICTIONARY_ATTRIBUTION: &str = "the Hunspell dictionary ru_RU, model/intent_v1/sources/COPYRIGHT.hunspell";
const TERMS: &str = "resources/models/context-term-frequency.json";
const RECEIPT: &str = "resources/typo-frequency.receipt.json";
const TOOL: &str = "crates/ks-train/src/typo_frequency.rs";

/// A file made beforehand of a collection too large to be read here, or of a dictionary kept in a form of its own.
#[derive(Serialize)]
pub(crate) struct Extract {
    pub(crate) file: &'static str,
    pub(crate) sha256: &'static str,
    attribution: &'static str,
}

/// How many documents write a form, counted in the parts of `FineWeb2` the table of capitals counts too: the words of three letters
/// and more, and the shorter ones.
pub(crate) const DOCUMENTS: Extract = Extract {
    file: "missing-letter/extracts/web-words.tsv.gz",
    sha256: "e44f7dca141386bf3a926cef84df184928a388ddbe313ea3a9f3f50d41982af4",
    attribution: "FineWeb2, subset rus_Cyrl (Hugging Face HuggingFaceFW/fineweb-2, ODC-By 1.0), parts 000_00000, 000_00003 and 001_00000: the documents of Russian text (language_score 0.9 and more) that write a word in small letters, and that write it with a capital inside a sentence",
};
pub(crate) const SHORT: Extract = Extract {
    file: "more-slips/extracts/web-short.tsv.gz",
    sha256: "bc827c857fa33b2f273d01aac8a9332522d538b243d2074fd0de6690118609c7",
    attribution: "the same documents: those that write a word of one or two letters",
};
pub(crate) const FORMS: Extract = Extract {
    file: "missing-letter/extracts/opencorpora-forms.txt.gz",
    sha256: "747e5ed6a04b7dd7a0977d372d2a7ff77033b18fd9999317b0585b55a5f9388c",
    attribution: "the word forms of the OpenCorpora dictionary, revision 417150 (opencorpora.org, CC BY-SA 3.0), as pymorphy3-dicts-ru 2.4.417150.4580142 packs them",
};

pub(crate) struct Source {
    pub(crate) locale: &'static str,
    pub(crate) path_in_repository: &'static str,
    pub(crate) default: &'static str,
    pub(crate) sha256: &'static str,
}

pub(crate) const SOURCES: [Source; 2] = [
    Source { locale: "ru_RU", path_in_repository: "content/2018/ru/ru_full.txt", default: "reliable-release-2026-09-12/lexicon-sources/FrequencyWords-full/ru_full.txt", sha256: "32dfd94138aea2667ec455dcc8512029e39bd4b8ea70b09410d569b69d511a30" },
    Source { locale: "en_US", path_in_repository: "content/2018/en/en_full.txt", default: "typo/FrequencyWords-en/en_full.txt", sha256: "7fea67ab954e2c01df6c608c9826e594cf36f8823b3243554f88245fb75dc506" },
];

pub(crate) fn alphabet(locale: &str) -> &'static str {
    ks_context::constants::TYPO_ALPHABETS.iter().find(|entry| entry.0 == locale).map_or("", |entry| entry.1)
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// `read_counts`: the forms written in the alphabet alone, and how many lines the list has.
pub(crate) fn read_counts(text: &str, letters: &str) -> (HashMap<String, i64>, i64) {
    let mut counts: HashMap<String, i64> = HashMap::new();
    let mut total = 0;
    for line in pystr::splitlines(text, false) {
        total += 1;
        let line = line.trim_end_matches('\n');
        if let Some((form, count)) = line.rsplit_once(' ')
            && !form.is_empty()
            && form.chars().all(|character| letters.contains(character))
        {
            *counts.entry(form.to_owned()).or_insert(0) += pystr::strip(count).parse::<i64>().unwrap_or(0);
        }
    }
    (counts, total)
}

fn is_token_letter(character: char) -> bool {
    character.is_ascii_alphabetic() || ('А'..='я').contains(&character) || character == 'Ё' || character == 'ё'
}

/// `vocabulary_counts`: forms lowercase or with one leading capital, by locale; English ones of at least `STORED_MIN_LETTERS` letters.
pub(crate) fn vocabulary_counts(messages: &str, code: &str) -> Result<BTreeMap<&'static str, HashMap<String, i64>>, String> {
    let mut counts: BTreeMap<&'static str, HashMap<String, i64>> = SOURCES.iter().map(|source| (source.locale, HashMap::new())).collect();
    let mut add = |text: &str| {
        for word in text.split(|character| !is_token_letter(character)).filter(|word| !word.is_empty()) {
            let lower = pystr::casefold(word);
            if !word.chars().skip(1).eq(lower.chars().skip(1)) {
                continue;
            }
            for source in &SOURCES {
                let letters = alphabet(source.locale);
                let least = if source.locale == TYPO_RUSSIAN_LOCALE { MEANT_MIN_LETTERS } else { STORED_MIN_LETTERS };
                if word.chars().count() >= least && lower.chars().all(|character| letters.contains(character)) {
                    *counts.get_mut(source.locale).expect("a locale").entry(lower.clone()).or_insert(0) += 1;
                }
            }
        }
    };
    for line in messages.lines() {
        let row: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
        add(row["text"].as_str().ok_or("a message without text")?);
    }
    for line in code.lines() {
        add(line);
    }
    Ok(counts)
}

/// One rule of a class of suffixes: what it takes off a word, what it puts there, and the letters the word must end with,
/// each a set and whether the letter is to be in it.
struct Suffix {
    strip: String,
    add: String,
    ends: Vec<(String, bool)>,
}

impl Suffix {
    /// `SFX <class> <strip> <add> <ends>`: a `0` is nothing, and the ends are letters, `[sets]`, `[^sets]` and `.` for any.
    fn read(fields: &[&str]) -> Suffix {
        let part = |field: &str| if field == "0" { String::new() } else { field.to_owned() };
        let mut ends = Vec::new();
        let mut rest = fields[4].chars();
        while let Some(character) = rest.next() {
            ends.push(match character {
                '.' => (String::new(), false),
                '[' => {
                    let set: String = rest.by_ref().take_while(|letter| *letter != ']').collect();
                    set.strip_prefix('^').map_or_else(|| (set.clone(), true), |others| (others.to_owned(), false))
                }
                letter => (letter.to_string(), true),
            });
        }
        Suffix { strip: part(fields[2]), add: part(fields[3]), ends }
    }

    fn of(&self, word: &str) -> Option<String> {
        let letters: Vec<char> = word.chars().collect();
        let end = letters.len().checked_sub(self.ends.len()).map(|start| &letters[start..])?;
        let fits = end.iter().zip(&self.ends).all(|(letter, (set, inside))| set.contains(*letter) == *inside);
        word.strip_suffix(self.strip.as_str()).filter(|_| fits).map(|stem| format!("{stem}{}", self.add))
    }
}

/// `inflected`: the forms of a Hunspell dictionary in lower case, those with `ё` written with `е` too. The affix file is
/// one of suffixes alone, as the Russian one is: any other directive would change the forms, and is refused.
fn inflected(affix: &str, dictionary: &str) -> Result<HashSet<String>, String> {
    let mut classes: HashMap<char, Vec<Suffix>> = HashMap::new();
    for line in affix.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        match fields.as_slice() {
            [] | ["SET" | "TRY", ..] | ["SFX", _, _, _] => {}
            ["SFX", class, _, _, _] => classes.entry(class.chars().next().unwrap_or_default()).or_default().push(Suffix::read(&fields)),
            _ => return Err(format!("an affix rule this reading does not know: {line}")),
        }
    }
    let mut forms = HashSet::new();
    for line in dictionary.lines().skip(1) {
        let (word, flags) = line.split_once('/').unwrap_or((line, ""));
        let made = flags.chars().filter_map(|flag| classes.get(&flag)).flatten().filter_map(|suffix| suffix.of(word));
        for form in made.chain([word.to_owned()]) {
            let lower = pystr::casefold(&form);
            forms.insert(lower.replace('ё', "е"));
            forms.insert(lower);
        }
    }
    Ok(forms)
}

/// How many sizes of the filter are tried, each a bit larger than the one before.
const FILTERS_TRIED: u64 = 256;

/// `bloom`: the filter's bits, its size in bits and its number of positions per form.
///
/// A filter holds by chance some forms it was not made of, one in a hundred, and which ones they are its size decides. A slip held so
/// is left as typed, and the commonest are met every day, so of `FILTERS_TRIED` sizes the one is taken whose `slips` held by chance are
/// written by the fewest texts together.
fn bloom(forms: &[String], slips: &[(String, f64)]) -> (Vec<u8>, u64, u64) {
    // The optimal Bloom filter: ln(1 / p) / ln(2)^2 bits per form, ln(2) bits per form and position.
    let ln_two = 1.0 / std::f64::consts::E.log2();
    let bits = ((-forms.len().to::<f64>() * FALSE_POSITIVE_RATE.ln() / ln_two / ln_two).ceil()).to::<u64>().max(1);
    let hashes = (ks_text::py_round(bits.to::<f64>() / forms.len().max(1).to::<f64>() * ln_two)).to::<u64>().max(1);
    let filled = |bits: u64| {
        let mut filter = vec![0_u8; bits.div_ceil(BITS_PER_BYTE).to::<usize>()];
        for form in forms {
            for position in occurrence_positions(form, bits, hashes) {
                filter[(position / BITS_PER_BYTE).to::<usize>()] |= 1 << (position % BITS_PER_BYTE);
            }
        }
        filter
    };
    let written_in_vain = |bits: u64| -> f64 {
        let filter = filled(bits);
        let held = |form: &str| occurrence_positions(form, bits, hashes).all(|position| filter[(position / BITS_PER_BYTE).to::<usize>()] & (1 << (position % BITS_PER_BYTE)) != 0);
        slips.iter().filter(|(form, _)| held(form)).map(|(_, texts)| texts).sum()
    };
    let sizes: Vec<u64> = (bits..bits + if slips.is_empty() { 1 } else { FILTERS_TRIED }).collect();
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let costs: Vec<f64> = std::thread::scope(|scope| {
        let parts: Vec<_> = sizes.chunks(sizes.len().div_ceil(threads)).map(|part| scope.spawn(|| part.iter().map(|&bits| written_in_vain(bits)).collect::<Vec<f64>>())).collect();
        parts.into_iter().flat_map(|part| part.join().expect("a filter is filled without a panic")).collect()
    });
    let bits = sizes.iter().zip(&costs).min_by(|one, other| one.1.total_cmp(other.1)).map_or(bits, |(&bits, _)| bits);
    (filled(bits), bits, hashes)
}

/// The filter over the forms a table holds no weight of, as its header describes it.
#[derive(Clone, Copy, Serialize)]
struct Seen {
    bits: u64,
    hashes: u64,
    items: usize,
    false_positive_rate: f64,
}

/// How many forms were read and what was made of them.
#[derive(Clone, Copy, Default, Serialize)]
struct Selection {
    list_entries: i64,
    letter_forms: usize,
    stored: usize,
    seen_items: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    vocabulary_forms: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    kept_forms: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slips: Option<usize>,
}

/// The list of subtitles a table was made of.
#[derive(Serialize)]
struct Subtitles {
    repository: &'static str,
    commit: &'static str,
    path: &'static str,
    sha256: &'static str,
    license: &'static str,
    attribution: &'static str,
}

impl Subtitles {
    fn of(source: &Source) -> Subtitles {
        Subtitles { repository: REPOSITORY, commit: COMMIT, path: source.path_in_repository, sha256: source.sha256, license: LICENSE, attribution: ATTRIBUTION }
    }
}

#[derive(Serialize)]
struct Vocabulary {
    attribution: &'static str,
    min_count: i64,
    messages_sha256: &'static str,
    code_sha256: &'static str,
}

#[derive(Serialize)]
struct Dictionary {
    attribution: &'static str,
    path: &'static str,
}

/// What the Russian table is made of besides the subtitles and the forum.
#[derive(Serialize)]
struct Pages {
    dictionary: Dictionary,
    forms: &'static str,
    documents: &'static str,
    short: &'static str,
}

/// The fewest times the subtitles write a form the English table weighs, and one it knows.
#[derive(Serialize)]
struct Counted {
    stored_min_count: i64,
    occurrence_min_count: i64,
}

/// Where a table is from, for whoever looks into its header: the program reads none of it.
#[derive(Serialize)]
struct Origin {
    name: String,
    source: Subtitles,
    vocabulary: Vocabulary,
    selection: Selection,
    #[serde(flatten)]
    pages: Option<Pages>,
    #[serde(flatten)]
    counted: Option<Counted>,
}

#[derive(Clone, Copy, Serialize)]
struct Sizes {
    forms: usize,
    weights: usize,
    seen: usize,
}

#[derive(Serialize)]
struct Header<'a> {
    schema_version: i64,
    locale: &'a str,
    alphabet: &'a str,
    count_log_scale: i64,
    seen: Seen,
    sections: Sizes,
    payload_sha256: String,
    #[serde(flatten)]
    origin: Option<Origin>,
}

pub(crate) struct Built {
    pub(crate) file: Vec<u8>,
    sections: BTreeMap<&'static str, Vec<u8>>,
    selection: Selection,
    seen: Seen,
}

fn deflate(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(ZLIB_LEVEL));
    encoder.write_all(bytes).map_err(|error| error.to_string())?;
    encoder.finish().map_err(|error| error.to_string())
}

fn inflate(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    ZlibDecoder::new(bytes).read_to_end(&mut output).map_err(|error| error.to_string())?;
    Ok(output)
}

fn compact() -> JsonOptions {
    JsonOptions { ensure_ascii: false, sort_keys: true, separators: Some((",".to_owned(), ":".to_owned())), ..JsonOptions::default() }
}

/// The logarithm of a count as the table stores it.
fn stored_weight(count: f64) -> u8 {
    COUNT_MAX_STORED.min(ks_text::py_round(count * COUNT_LOG_SCALE).to::<i64>()).to::<u8>()
}

/// What tells the words of Russian from slips, beyond the subtitles and the technical texts, each form in its plain spelling.
pub(crate) struct Words {
    dictionary: HashSet<String>,
    /// The forms the program's term tables count.
    listed: HashSet<String>,
    /// The documents that write a form in small letters, and those that write it with a capital.
    documents: HashMap<String, [i64; 2]>,
}

/// The sections of a table, packed: the forms with their weights, and the filter over the forms that have none.
struct Packed {
    payload: Vec<u8>,
    sizes: Sizes,
    sections: BTreeMap<&'static str, Vec<u8>>,
    seen: Seen,
}

fn packed(letters: &str, stored: &[(String, u8)], rare: &[String], slips: &[(String, f64)]) -> Result<Packed, String> {
    let codes: HashMap<char, u8> = letters.chars().enumerate().map(|(index, letter)| (letter, index.to::<u8>() + 1)).collect();
    let mut coded: Vec<(Vec<u8>, u8)> = stored.iter().map(|(form, weight)| (form.chars().map(|letter| codes[&letter]).collect(), *weight)).collect();
    coded.sort();
    let mut forms = Vec::new();
    for (form, _) in &coded {
        forms.extend_from_slice(form);
        forms.push(FORM_SEPARATOR);
    }
    let weights: Vec<u8> = coded.iter().map(|(_, weight)| *weight).collect();
    let (filter, bits, hashes) = bloom(rare, slips);
    let (packed_forms, packed_weights) = (deflate(&forms)?, deflate(&weights)?);
    let sizes = Sizes { forms: packed_forms.len(), weights: packed_weights.len(), seen: filter.len() };
    let payload = [packed_forms, packed_weights, filter.clone()].concat();
    let false_positive_rate = (1.0 - (-hashes.to::<f64>() * rare.len().to::<f64>() / bits.to::<f64>()).exp()).powf(hashes.to::<f64>());
    let seen = Seen { bits, hashes, items: rare.len(), false_positive_rate };
    Ok(Packed { payload, sizes, sections: BTreeMap::from([("forms", forms), ("weights", weights), ("seen", filter)]), seen })
}

/// The bytes of a table.
fn file_with(packed: &Packed, locale: &str, letters: &str, origin: Option<Origin>) -> Vec<u8> {
    let payload_sha256 = digest(&packed.payload);
    let header = Header { schema_version: SCHEMA_VERSION, locale, alphabet: letters, count_log_scale: COUNT_LOG_SCALE_STORED, seen: packed.seen, sections: packed.sizes, payload_sha256, origin };
    let mut file = ks_text::json::dumps(&header, &compact()).into_bytes();
    file.push(b'\n');
    file.extend_from_slice(&packed.payload);
    file
}

/// The words as the table stores them, each with the logarithm it weighs by.
fn stored(meant: &[(String, f64)]) -> Vec<(String, u8)> {
    meant.iter().map(|(word, weight)| (word.clone(), stored_weight(*weight))).collect()
}

/// The list the program would make of Russian words, that has seen no other form.
pub(crate) fn list_of(meant: &[(String, f64)]) -> Result<TypoLexicon, String> {
    let letters = alphabet(TYPO_RUSSIAN_LOCALE);
    TypoLexicon::read(file_with(&packed(letters, &stored(meant), &[], &[])?, TYPO_RUSSIAN_LOCALE, letters, None), TYPO_RUSSIAN_LOCALE).map_err(|error| error.message)
}

/// The Russian words with their weights, the forms that are words without one, and the slips with how many texts write each.
fn told_from_slips(words: &Words, counts: &HashMap<String, i64>, vocabulary: &HashMap<String, i64>) -> Result<(Told, Vec<String>, Vec<(String, f64)>), String> {
    let written = written(&words.documents, counts, vocabulary);
    let told = told(&words.dictionary, &written, list_of)?;
    let meant: HashSet<&str> = told.meant.iter().map(|(word, _)| word.as_str()).collect();
    let counted = counts.iter().filter(|(_, count)| **count >= OCCURRENCE_MIN_COUNT).chain(vocabulary.iter().filter(|(_, count)| **count >= VOCABULARY_MIN_COUNT)).map(|(form, _)| form);
    let counted = counted.map(|form| plain_spelling(form)).chain(words.listed.iter().cloned()).filter(|form| form.chars().count() >= STORED_MIN_LETTERS && !told.slips.contains(form));
    let known: BTreeSet<String> = counted.chain(told.kept.iter().cloned()).filter(|form| !meant.contains(form.as_str())).collect();
    let mut slips: Vec<(String, f64)> = told.slips.iter().map(|form| (form.clone(), written[form].texts)).collect();
    slips.sort_by(|one, other| one.0.cmp(&other.0));
    Ok((told, known.into_iter().collect(), slips))
}

/// `build`: the file of one locale. `words` is what is known of the words of Russian.
pub(crate) fn build(source: &Source, text: &str, vocabulary: &HashMap<String, i64>, words: Option<&Words>) -> Result<Built, String> {
    let letters = alphabet(source.locale);
    let (counts, total) = read_counts(text, letters);
    let read = Selection { list_entries: total, letter_forms: counts.len(), ..Selection::default() };
    let (packed, name, selection, pages, counted) = if let Some(words) = words {
        let (told, known, slips) = told_from_slips(words, &counts, vocabulary)?;
        let stored = stored(&told.meant);
        let selection = Selection { stored: stored.len(), seen_items: known.len(), kept_forms: Some(told.kept.len()), slips: Some(told.slips.len()), ..read };
        let dictionary = Dictionary { attribution: DICTIONARY_ATTRIBUTION, path: DICTIONARY };
        let pages = Pages { dictionary, forms: FORMS.attribution, documents: DOCUMENTS.attribution, short: SHORT.attribution };
        (packed(letters, &stored, &known, &slips)?, "pages", selection, Some(pages), None)
    } else {
        // The English list is asked only about words of five letters and more: a shorter English word is not corrected.
        let uncounted = |form: &str| counts.get(form).copied().unwrap_or(0) < OCCURRENCE_MIN_COUNT;
        let technical: BTreeSet<String> = vocabulary.iter().filter(|(form, count)| **count >= VOCABULARY_MIN_COUNT && form.chars().count() >= MIN_LETTERS && uncounted(form)).map(|(form, _)| form.clone()).collect();
        let stored: Vec<(String, u8)> = counts.iter().filter(|(form, count)| **count >= STORED_MIN_COUNT && form.chars().count() >= STORED_MIN_LETTERS).map(|(form, count)| (form.clone(), stored_weight(count.to::<f64>().ln()))).collect();
        let mut rare: BTreeSet<String> = counts.iter().filter(|(form, count)| (OCCURRENCE_MIN_COUNT..STORED_MIN_COUNT).contains(*count) && form.chars().count() >= MIN_LETTERS).map(|(form, _)| form.clone()).collect();
        rare.extend(technical.iter().cloned());
        let rare: Vec<String> = rare.into_iter().collect();
        let selection = Selection { stored: stored.len(), seen_items: rare.len(), vocabulary_forms: Some(technical.len()), ..read };
        let counted = Counted { stored_min_count: STORED_MIN_COUNT, occurrence_min_count: OCCURRENCE_MIN_COUNT };
        (packed(letters, &stored, &rare, &[])?, "opensubtitles-2018", selection, None, Some(counted))
    };
    let vocabulary = Vocabulary { attribution: VOCABULARY_ATTRIBUTION, min_count: VOCABULARY_MIN_COUNT, messages_sha256: MESSAGES_SHA256, code_sha256: CODE_SHA256 };
    let origin = Origin { name: format!("{name}-{}-typo-frequency", source.locale), source: Subtitles::of(source), vocabulary, selection, pages, counted };
    Ok(Built { file: file_with(&packed, source.locale, letters, Some(origin)), sections: packed.sections, selection, seen: packed.seen })
}

fn file_of(locale: &str) -> String {
    format!("resources/typo-frequency-{locale}.bin")
}

pub(crate) fn pinned_text(path: &Path, pin: &str) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if digest(&bytes) != pin {
        return Err(format!("{}: SHA-256 differs from the pinned {pin}", path.display()));
    }
    Ok(bytes)
}

pub(crate) fn gz_text(bytes: &[u8]) -> Result<String, String> {
    let mut text = String::new();
    MultiGzDecoder::new(bytes).read_to_string(&mut text).map_err(|error| error.to_string())?;
    Ok(text)
}

#[derive(Clone)]
pub struct Paths {
    pub ru: PathBuf,
    pub en: PathBuf,
    pub messages: PathBuf,
    pub code: PathBuf,
    /// `DOCUMENTS`, `SHORT` and `FORMS`.
    pub documents: PathBuf,
    pub short: PathBuf,
    pub forms: PathBuf,
    /// What each must be, in that order.
    pub pins: [String; 7],
}

impl Paths {
    /// Where the sources lie in a private folder of the working tree.
    #[must_use]
    pub fn in_private(private: &Path) -> Paths {
        Paths {
            ru: private.join(SOURCES[0].default),
            en: private.join(SOURCES[1].default),
            messages: private.join("research-2026-09-29/messages-tool/so-train.jsonl.gz"),
            code: private.join("research-2026-09-29/messages-tool/code-train.txt.gz"),
            documents: private.join(DOCUMENTS.file),
            short: private.join(SHORT.file),
            forms: private.join(FORMS.file),
            pins: [SOURCES[0].sha256, SOURCES[1].sha256, MESSAGES_SHA256, CODE_SHA256, DOCUMENTS.sha256, SHORT.sha256, FORMS.sha256].map(str::to_owned),
        }
    }
}

/// The two counts after the form in each line of a table of forms.
pub(crate) fn counted_twice(text: &str) -> impl Iterator<Item = Result<(String, [i64; 2]), String>> {
    text.lines().map(|line| {
        let mut fields = line.split('\t');
        let form = fields.next().unwrap_or_default().to_owned();
        let mut count = || fields.next().and_then(|field| field.parse().ok()).ok_or_else(|| format!("a line without its counts: {line}"));
        Ok((form, [count()?, count()?]))
    })
}

/// The words of `root`'s dictionary and term tables, and those of the extracts.
fn words_of(root: &Path, paths: &Paths) -> Result<Words, String> {
    let read_text = |path: &Path| std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()));
    let mut dictionary = inflected(&read_text(&root.join(format!("{DICTIONARY}.aff")))?, &read_text(&root.join(format!("{DICTIONARY}.dic")))?)?;
    dictionary.extend(gz_text(&pinned_text(&paths.forms, &paths.pins[6])?)?.lines().map(str::to_owned));
    let terms: HashMap<String, HashMap<String, u64>> = serde_json::from_str(&read_text(&root.join(TERMS))?).map_err(|error| format!("the term tables: {error}"))?;
    let letters = alphabet(TYPO_RUSSIAN_LOCALE);
    let russian = |form: &str| form.chars().all(|letter| letters.contains(letter));
    let listed = terms.values().flat_map(HashMap::keys).filter(|form| russian(form)).map(|form| plain_spelling(form)).collect();
    let (long, short) = (gz_text(&pinned_text(&paths.documents, &paths.pins[4])?)?, gz_text(&pinned_text(&paths.short, &paths.pins[5])?)?);
    let documents = counted_twice(&long).chain(counted_twice(&short)).collect::<Result<_, _>>()?;
    let dictionary = dictionary.iter().filter(|form| russian(form) && form.chars().count() >= MEANT_MIN_LETTERS).map(|form| plain_spelling(form)).collect();
    Ok(Words { dictionary, listed, documents })
}

fn map_of_sections(built: &Built) -> Value {
    Value::Object(built.sections.iter().map(|(name, bytes)| ((*name).to_owned(), Value::String(digest(bytes)))).collect())
}

/// The command: rebuild the files and the receipt, or with `verify` check the shipped ones against the sources.
pub fn command(root: &Path, paths: &Paths, verify: bool) -> Result<bool, String> {
    let messages = gz_text(&pinned_text(&paths.messages, &paths.pins[2])?)?;
    let code = gz_text(&pinned_text(&paths.code, &paths.pins[3])?)?;
    let vocabulary = vocabulary_counts(&messages, &code)?;
    let words = words_of(root, paths)?;
    let mut entries = Map::new();
    let mut failures = Vec::new();
    for source in &SOURCES {
        let (path, pin) = if source.locale == "ru_RU" { (&paths.ru, &paths.pins[0]) } else { (&paths.en, &paths.pins[1]) };
        let raw = pinned_text(path, pin)?;
        let text = String::from_utf8(raw).map_err(|error| error.to_string())?;
        let built = build(source, &text, &vocabulary[source.locale], (source.locale == TYPO_RUSSIAN_LOCALE).then_some(&words))?;
        let target = root.join(file_of(source.locale));
        if verify {
            let shipped = std::fs::read(&target).map_err(|error| error.to_string())?;
            let cut = shipped.iter().position(|byte| *byte == b'\n').ok_or("a typo table without a header")?;
            let header: Value = serde_json::from_slice(&shipped[..cut]).map_err(|error| error.to_string())?;
            let payload = &shipped[cut + 1..];
            let size = |name: &str| (header["sections"][name].as_u64().unwrap_or(0)).to::<usize>();
            let (forms, weights) = (inflate(&payload[..size("forms")])?, inflate(&payload[size("forms")..size("forms") + size("weights")])?);
            let filter = &payload[size("forms") + size("weights")..];
            if forms != built.sections["forms"] || weights != built.sections["weights"] || filter != built.sections["seen"].as_slice() {
                failures.push(source.locale.to_owned());
            }
        } else {
            std::fs::write(&target, &built.file).map_err(|error| error.to_string())?;
        }
        entries.insert(source.locale.to_owned(), json!({
            "source": Subtitles::of(source),
            "selection": built.selection, "seen": built.seen, "sections_sha256": map_of_sections(&built),
            "file": {"path": file_of(source.locale), "bytes": built.file.len(), "sha256": digest(&built.file)},
        }));
    }
    let receipt_path = root.join(RECEIPT);
    if verify {
        let shipped = read_json(&receipt_path)?;
        for (locale, entry) in &entries {
            let recorded = &shipped["locales"][locale];
            if recorded["sections_sha256"] != entry["sections_sha256"] || recorded["selection"] != entry["selection"] {
                failures.push(format!("{locale} receipt"));
            }
        }
        println!("{}", if failures.is_empty() { "verified".to_owned() } else { format!("differs: {}", failures.join(", ")) });
        return Ok(failures.is_empty());
    }
    let forms_counted: BTreeMap<&str, usize> = vocabulary.iter().map(|(locale, table)| (*locale, table.len())).collect();
    let receipt = json!({
        "schema_version": SCHEMA_VERSION, "tool": TOOL,
        "parameters": {"stored_min_count": STORED_MIN_COUNT, "occurrence_min_count": OCCURRENCE_MIN_COUNT, "min_letters": MIN_LETTERS, "count_log_scale": COUNT_LOG_SCALE_STORED, "occurrence_false_positive_rate": FALSE_POSITIVE_RATE, "zlib_level": ZLIB_LEVEL, "vocabulary_min_count": VOCABULARY_MIN_COUNT, "slips": SLIPS_TOLD_BY},
        "vocabulary": {"attribution": VOCABULARY_ATTRIBUTION, "messages": {"file": "so-train.jsonl.gz", "sha256": MESSAGES_SHA256}, "code": {"file": "code-train.txt.gz", "sha256": CODE_SHA256}, "forms_counted": forms_counted},
        "dictionary": {"attribution": DICTIONARY_ATTRIBUTION, "path": DICTIONARY, "affix_sha256": checksum(&root.join(format!("{DICTIONARY}.aff")))?, "words_sha256": checksum(&root.join(format!("{DICTIONARY}.dic")))?},
        "terms": {"path": TERMS, "sha256": checksum(&root.join(TERMS))?},
        "extracts": [&DOCUMENTS, &SHORT, &FORMS],
        "locales": entries,
    });
    std::fs::write(&receipt_path, json_dumps(&receipt, &JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(2)), ..JsonOptions::default() }) + "\n").map_err(|error| error.to_string())?;
    let _ = checksum(&receipt_path)?;
    Ok(true)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    const AFFIX: &str = "SET UTF-8\nTRY оаи\n\nSFX A Y 3\nSFX A   ть  л   [^с]ть\nSFX A   0   ся  [тл]\nSFX A   сти  ла  сти\nSFX B Y 1\nSFX B   0  а  .\n";

    #[test]
    fn a_dictionary_gives_every_form_its_rules_make() {
        let forms = inflected(AFFIX, "5\nдуть/A\nместь/A\nНил/AB\nёж\nя/A\n").expect("read");
        let mut read: Vec<&str> = forms.iter().map(String::as_str).collect();
        read.sort_unstable();
        // «месть» ends as the first rule refuses, «я» is shorter than what the rules ask for.
        assert_eq!(read, ["дул", "дуть", "еж", "месть", "нил", "нила", "нился", "я", "ёж"]);
        // A prefix or another directive makes forms this reading would miss.
        assert!(inflected("PFX A Y 1", "1\nслово").expect_err("refused").contains("PFX A Y 1"));
    }

    #[test]
    fn the_filter_has_the_size_that_hides_the_fewest_slips() {
        let forms: Vec<String> = (0..3000).map(|number| number.to_string()).collect();
        let slips: Vec<(String, f64)> = (3000..6000).map(|number| (number.to_string(), f64::from(number))).collect();
        let held = |(filter, bits, hashes): &(Vec<u8>, u64, u64), form: &str| {
            occurrence_positions(form, *bits, *hashes).all(|position| filter[(position / BITS_PER_BYTE).to::<usize>()] & (1 << (position % BITS_PER_BYTE)) != 0)
        };
        let hidden = |filter: &(Vec<u8>, u64, u64)| -> f64 { slips.iter().filter(|(form, _)| held(filter, form)).map(|(_, texts)| texts).sum() };
        let (first, chosen) = (bloom(&forms, &[]), bloom(&forms, &slips));
        assert!(hidden(&chosen) < hidden(&first), "{} {}", hidden(&chosen), hidden(&first));
        assert!((first.1..first.1 + FILTERS_TRIED).contains(&chosen.1) && first.2 == chosen.2);
        assert!([&first, &chosen].into_iter().all(|filter| forms.iter().all(|form| held(filter, form))), "every form is held");
        assert_eq!(bloom(&forms, &slips), chosen, "the same size each time");
    }
}
