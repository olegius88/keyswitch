//! The counted word lists the typo correction reads (`resources/typo-frequency-<locale>.bin`), from the frequency lists of
//! `OpenSubtitles` 2018 and the technical vocabulary of the ru.stackoverflow training split (`build_typo_frequency`). The
//! Russian one is the program's whole knowledge of what is a word: it holds besides every word the program's other lists
//! count, the forms of two dictionaries and the words Russian web pages write that a correction could take for a slip, and
//! it leaves out the slips all those lists hold (`typo_slips`). The receipt records the digest of every decompressed
//! section, so another deflate that compresses the same bytes otherwise still verifies.
use ks_cast::To as _;
use crate::corpus::{checksum, read_json};
use crate::physical::hex;
use crate::typo_slips::{Documents, Usage, chosen};
use flate2::Compression;
use flate2::read::{MultiGzDecoder, ZlibDecoder};
use flate2::write::ZlibEncoder;
use ks_context::constants::TYPO_RUSSIAN_LOCALE;
use ks_context::typo_correction::{TypoPolicy, edits, keyboard_neighbours, locale_keys, occurrence_positions};
use ks_text::{Indent, JsonOptions, json_dumps, pystr};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MIN_LETTERS: usize = 5;
/// The shortest forms kept: a word of four letters may be one of five with a letter left out.
const STORED_MIN_LETTERS: usize = MIN_LETTERS - 1;
const VOCABULARY_MIN_COUNT: i64 = 20;
const SCHEMA_VERSION: i64 = 1;
const STORED_MIN_COUNT: i64 = 5;
const OCCURRENCE_MIN_COUNT: i64 = 1;
const COUNT_LOG_SCALE: f64 = 8.0;
const COUNT_LOG_SCALE_STORED: i64 = 8;
const COUNT_MAX_STORED: i64 = 255;
const FALSE_POSITIVE_RATE: f64 = 0.01;
/// The fewest documents that make a word of a form no list and no dictionary holds.
const WORD_MIN_DOCUMENTS: i64 = 10;
const FORM_SEPARATOR: u8 = 0;
const ZLIB_LEVEL: u32 = 9;
const BITS_PER_BYTE: u64 = 8;
pub(crate) const REPOSITORY: &str = "https://github.com/hermitdave/FrequencyWords";
pub(crate) const COMMIT: &str = "525f9b560de45753a5ea01069454e72e9aa541c6";
pub(crate) const ATTRIBUTION: &str = "Hermit Dave, FrequencyWords, from OpenSubtitles 2018 (OPUS, http://opus.nlpl.eu/OpenSubtitles2018.php)";
pub(crate) const LICENSE: &str = "CC BY-SA 4.0 (content), MIT (code), per the repository README at the commit";
const VOCABULARY_ATTRIBUTION: &str = "ru.stackoverflow.com posts and their code, training split, CC BY-SA 4.0";
const MESSAGES_SHA256: &str = "b22ec01e8e62931f35b171814b68a2192014abb097ed0feffa4eb42d7109b9cd";
const CODE_SHA256: &str = "8ae3f9d850fb712b78d00aaed1a04d22037a6dd8405909fed0bb4472ea587066";
/// The dictionary whose words are left as typed though no list counts them: Russian alone, since English slips are
/// corrected only on request.
const DICTIONARY: &str = "model/intent_v1/sources/hunspell/ru_RU";
const DICTIONARY_ATTRIBUTION: &str = "the Hunspell dictionary ru_RU, model/intent_v1/sources/COPYRIGHT.hunspell";
const TERMS: &str = "resources/models/context-term-frequency.json";
const RECEIPT: &str = "resources/typo-frequency.receipt.json";
const TOOL: &str = "crates/ks-train/src/typo_frequency.rs";

/// A file made beforehand of a collection too large to be read here, or of a dictionary kept in a form of its own.
struct Extract {
    file: &'static str,
    sha256: &'static str,
    attribution: &'static str,
}

/// How many documents write a form, and how many write apart the two words a form is made of: both counted in the parts of
/// `FineWeb2` the table of capitals counts too.
const DOCUMENTS: Extract = Extract {
    file: "missing-letter/extracts/web-words.tsv.gz",
    sha256: "e44f7dca141386bf3a926cef84df184928a388ddbe313ea3a9f3f50d41982af4",
    attribution: "FineWeb2, subset rus_Cyrl (Hugging Face HuggingFaceFW/fineweb-2, ODC-By 1.0), parts 000_00000, 000_00003 and 001_00000: the documents of Russian text (language_score 0.9 and more) that write a word in small letters, and that write it with a capital inside a sentence",
};
const TOGETHER: Extract = Extract {
    file: "missing-letter/extracts/web-together.tsv.gz",
    sha256: "9eb342cbebb3e94326c23af0d9e61ca881f24b1fd0d92cd18e34a3bfc44dab7c",
    attribution: "part 000_00000 of the same: for a listed form made of two words of a dictionary, the documents that write the two apart in small letters",
};
const FORMS: Extract = Extract {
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

/// `vocabulary_counts`: forms of at least `STORED_MIN_LETTERS` letters, lowercase or with one leading capital, by locale.
pub(crate) fn vocabulary_counts(messages: &str, code: &str) -> Result<BTreeMap<&'static str, HashMap<String, i64>>, String> {
    let mut counts: BTreeMap<&'static str, HashMap<String, i64>> = SOURCES.iter().map(|source| (source.locale, HashMap::new())).collect();
    let mut add = |text: &str| {
        for word in text.split(|character| !is_token_letter(character)).filter(|word| !word.is_empty()) {
            let lower = pystr::casefold(word);
            if word.chars().count() < STORED_MIN_LETTERS || !word.chars().skip(1).eq(lower.chars().skip(1)) {
                continue;
            }
            for source in &SOURCES {
                let letters = alphabet(source.locale);
                if lower.chars().all(|character| letters.contains(character)) {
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

/// `bloom`: the filter's bits, its size in bits and its number of positions per form.
fn bloom(forms: &[String]) -> (Vec<u8>, u64, u64) {
    // The optimal Bloom filter: ln(1 / p) / ln(2)^2 bits per form, ln(2) bits per form and position.
    let ln_two = 1.0 / std::f64::consts::E.log2();
    let bits = ((-forms.len().to::<f64>() * FALSE_POSITIVE_RATE.ln() / ln_two / ln_two).ceil()).to::<u64>().max(1);
    let hashes = (ks_text::py_round(bits.to::<f64>() / forms.len().max(1).to::<f64>() * ln_two)).to::<u64>().max(1);
    let mut filter = vec![0_u8; bits.div_ceil(BITS_PER_BYTE).to::<usize>()];
    for form in forms {
        for position in occurrence_positions(form, bits, hashes) {
            filter[(position / BITS_PER_BYTE).to::<usize>()] |= 1 << (position % BITS_PER_BYTE);
        }
    }
    (filter, bits, hashes)
}

pub(crate) struct Built {
    pub(crate) file: Vec<u8>,
    sections: BTreeMap<&'static str, Vec<u8>>,
    selection: Value,
    seen: Value,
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

/// A count as the table stores it.
fn stored_weight(count: i64) -> i64 {
    COUNT_MAX_STORED.min(ks_text::py_round(count.to::<f64>().ln() * COUNT_LOG_SCALE).to::<i64>())
}

/// `word` without one of its letters, each in turn.
fn shortened(word: &str) -> impl Iterator<Item = String> + '_ {
    (0..word.chars().count()).map(|dropped| word.chars().enumerate().filter(|(at, _)| *at != dropped).map(|(_, letter)| letter).collect())
}

/// The forms of `forms` that the list does not hold and that a correction could take for a slip in a counted word: the others
/// are left as typed in any case, and would only make the table larger.
fn at_risk<'a>(forms: impl Iterator<Item = &'a String>, counts: &HashMap<String, i64>, locale: &str) -> Result<BTreeSet<String>, String> {
    let letters = alphabet(locale);
    let neighbours = keyboard_neighbours(locale_keys(locale).unwrap_or_default()).map_err(|error| error.message)?;
    let least = TypoPolicy::default().minimum_weight();
    let taken: HashSet<&str> = counts.iter().filter(|(_, count)| stored_weight(**count) >= least).map(|(word, _)| word.as_str()).collect();
    // A slip keeps all the letters but one, so two words a slip apart are the same word once a letter is taken off one of
    // them or off both. That is quick to look at, and leaves few words to try every slip on.
    let without_one: HashSet<String> = taken.iter().flat_map(|word| shortened(word)).collect();
    let near = |form: &str| without_one.contains(form) || shortened(form).any(|short| taken.contains(short.as_str()) || without_one.contains(&short));
    let uncounted = forms.filter(|form| form.chars().count() >= STORED_MIN_LETTERS && !counts.contains_key(*form) && form.chars().all(|letter| letters.contains(letter)));
    let one_slip = |form: &str| edits(form, letters, &neighbours).iter().any(|edit| taken.contains(edit.apply(form).as_str()));
    Ok(chosen(&uncounted.collect::<Vec<_>>(), |form| near(form) && one_slip(form)).into_iter().cloned().collect())
}

/// What tells the words of Russian from slips, beyond the subtitles and the technical texts.
pub(crate) struct Words {
    dictionary: HashSet<String>,
    /// The forms the program's term tables count.
    listed: HashSet<String>,
    documents: HashMap<String, Documents>,
    together: HashMap<String, i64>,
}

/// The forms a list holds beside those the subtitles count, and how many of each kind there are.
struct Beside {
    forms: BTreeSet<String>,
    selection: Map<String, Value>,
}

/// Leaves the slips out of `counts`, and gathers what the subtitles do not count: the words of the other lists, and the words of the
/// dictionaries and of web pages that a correction could take for a slip.
fn told_from_slips(words: &Words, counts: &mut HashMap<String, i64>, vocabulary: &HashMap<String, i64>, technical: &BTreeSet<String>) -> Result<Beside, String> {
    let usage = Usage::new(&words.dictionary, &words.documents, &[counts, vocabulary], &words.together)?;
    let listed: BTreeSet<&String> = counts.keys().chain(technical).chain(&words.listed).filter(|form| form.chars().count() >= STORED_MIN_LETTERS).collect();
    let slips: HashSet<String> = chosen(&listed.into_iter().collect::<Vec<_>>(), |form| usage.is_slip(form)).into_iter().cloned().collect();
    counts.retain(|form, _| !slips.contains(form));
    let mut forms: BTreeSet<String> = technical.iter().chain(&words.listed).filter(|form| form.chars().count() >= STORED_MIN_LETTERS && !slips.contains(*form) && !counts.contains_key(*form)).cloned().collect();
    let listed = forms.len();
    let spelled = at_risk(words.dictionary.iter(), counts, TYPO_RUSSIAN_LOCALE)?;
    // Written by enough pages, a form no list holds is a word unless it is as rare beside its neighbour as a slip.
    let written = words.documents.iter().filter(|(form, documents)| documents.all() >= WORD_MIN_DOCUMENTS && !slips.contains(*form) && !forms.contains(*form) && !spelled.contains(*form));
    let written = at_risk(written.map(|(form, _)| form), counts, TYPO_RUSSIAN_LOCALE)?;
    let web: Vec<String> = chosen(&written.iter().collect::<Vec<_>>(), |form| !usage.is_slip(form)).into_iter().cloned().collect();
    let selection = [("slips", slips.len()), ("listed_forms", listed), ("dictionary_forms", spelled.len()), ("web_forms", web.len())].map(|(name, count)| (name.to_owned(), json!(count)));
    forms.extend(spelled);
    forms.extend(web);
    Ok(Beside { forms, selection: selection.into_iter().collect() })
}

/// `build`: the file of one locale. `words` is what is known of the words of Russian.
pub(crate) fn build(source: &Source, text: &str, vocabulary: &HashMap<String, i64>, words: Option<&Words>) -> Result<Built, String> {
    let letters = alphabet(source.locale);
    let (mut counts, total) = read_counts(text, letters);
    let letter_forms = counts.len();
    let codes: HashMap<char, u8> = letters.chars().enumerate().map(|(index, letter)| (letter, index.to::<u8>() + 1)).collect();
    // The English list is asked only about words of five letters and more: a shorter English word is not corrected.
    let least = if words.is_some() { STORED_MIN_LETTERS } else { MIN_LETTERS };
    let technical: BTreeSet<String> = vocabulary.iter().filter(|(form, count)| **count >= VOCABULARY_MIN_COUNT && form.chars().count() >= least && counts.get(*form).copied().unwrap_or(0) < OCCURRENCE_MIN_COUNT).map(|(form, _)| form.clone()).collect();
    let beside = match words {
        Some(words) => told_from_slips(words, &mut counts, vocabulary, &technical)?,
        None => Beside { forms: technical.clone(), selection: Map::new() },
    };
    let mut stored: Vec<(Vec<u8>, i64)> = counts.iter().filter(|(form, count)| **count >= STORED_MIN_COUNT && form.chars().count() >= STORED_MIN_LETTERS).map(|(form, count)| (form.chars().map(|letter| codes[&letter]).collect(), *count)).collect();
    stored.sort();
    let mut rare: BTreeSet<String> = counts.iter().filter(|(form, count)| (OCCURRENCE_MIN_COUNT..STORED_MIN_COUNT).contains(*count) && form.chars().count() >= least).map(|(form, _)| form.clone()).collect();
    rare.extend(beside.forms);
    let rare: Vec<String> = rare.into_iter().collect();
    let mut forms = Vec::new();
    for (form, _) in &stored {
        forms.extend_from_slice(form);
        forms.push(FORM_SEPARATOR);
    }
    let weights: Vec<u8> = stored.iter().map(|(_, count)| stored_weight(*count).to::<u8>()).collect();
    let (filter, bits, hashes) = bloom(&rare);
    let (packed_forms, packed_weights) = (deflate(&forms)?, deflate(&weights)?);
    let mut payload = packed_forms.clone();
    payload.extend_from_slice(&packed_weights);
    payload.extend_from_slice(&filter);
    let mut selection = json!({"list_entries": total, "letter_forms": letter_forms, "stored": stored.len(), "seen_items": rare.len(), "vocabulary_forms": technical.len()});
    for (name, count) in beside.selection {
        selection[name] = count;
    }
    let rate = (1.0 - (-hashes.to::<f64>() * rare.len().to::<f64>() / bits.to::<f64>()).exp()).powf(hashes.to::<f64>());
    let seen = json!({"bits": bits, "hashes": hashes, "items": rare.len(), "false_positive_rate": rate});
    let mut header = json!({
        "schema_version": SCHEMA_VERSION, "name": format!("opensubtitles-2018-{}-typo-frequency", source.locale), "locale": source.locale, "alphabet": letters, "count_log_scale": COUNT_LOG_SCALE_STORED,
        "stored_min_count": STORED_MIN_COUNT, "occurrence_min_count": OCCURRENCE_MIN_COUNT, "selection": selection, "seen": seen,
        "sections": {"forms": packed_forms.len(), "weights": packed_weights.len(), "seen": filter.len()}, "payload_sha256": digest(&payload),
        "source": {"attribution": ATTRIBUTION, "repository": REPOSITORY, "commit": COMMIT, "path": source.path_in_repository, "sha256": source.sha256, "license": LICENSE},
        "vocabulary": {"attribution": VOCABULARY_ATTRIBUTION, "min_count": VOCABULARY_MIN_COUNT, "messages_sha256": MESSAGES_SHA256, "code_sha256": CODE_SHA256},
    });
    if words.is_some() {
        header["dictionary"] = json!({"attribution": DICTIONARY_ATTRIBUTION, "path": DICTIONARY});
        header["forms"] = json!(FORMS.attribution);
        header["documents"] = json!(DOCUMENTS.attribution);
        header["together"] = json!(TOGETHER.attribution);
    }
    let mut file = json_dumps(&header, &compact()).into_bytes();
    file.push(b'\n');
    file.extend_from_slice(&payload);
    Ok(Built { file, sections: BTreeMap::from([("forms", forms), ("weights", weights), ("seen", filter)]), selection, seen })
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

fn gz_text(bytes: &[u8]) -> Result<String, String> {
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
    /// `DOCUMENTS`, `TOGETHER` and `FORMS`.
    pub documents: PathBuf,
    pub together: PathBuf,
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
            together: private.join(TOGETHER.file),
            forms: private.join(FORMS.file),
            pins: [SOURCES[0].sha256, SOURCES[1].sha256, MESSAGES_SHA256, CODE_SHA256, DOCUMENTS.sha256, TOGETHER.sha256, FORMS.sha256].map(str::to_owned),
        }
    }
}

/// The numbers after the form in each line of a table of forms, `COLUMNS` of them.
fn table<const COLUMNS: usize>(text: &str) -> Result<HashMap<String, [i64; COLUMNS]>, String> {
    text.lines()
        .map(|line| {
            let mut fields = line.split('\t');
            let form = fields.next().unwrap_or_default().to_owned();
            let mut numbers = [0; COLUMNS];
            for number in &mut numbers {
                *number = fields.next().and_then(|field| field.parse().ok()).ok_or_else(|| format!("a line without its counts: {line}"))?;
            }
            Ok((form, numbers))
        })
        .collect()
}

/// The words of `root`'s dictionary and term tables, and those of the extracts.
fn words_of(root: &Path, paths: &Paths) -> Result<Words, String> {
    let read_text = |path: &Path| std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()));
    let mut dictionary = inflected(&read_text(&root.join(format!("{DICTIONARY}.aff")))?, &read_text(&root.join(format!("{DICTIONARY}.dic")))?)?;
    dictionary.extend(gz_text(&pinned_text(&paths.forms, &paths.pins[6])?)?.lines().map(str::to_owned));
    let terms = read_json(&root.join(TERMS))?;
    let letters = alphabet(TYPO_RUSSIAN_LOCALE);
    let listed = terms.as_object().ok_or("the term tables")?.values().filter_map(Value::as_object).flat_map(Map::keys).filter(|form| form.chars().all(|letter| letters.contains(letter))).cloned().collect();
    let documents = table(&gz_text(&pinned_text(&paths.documents, &paths.pins[4])?)?)?.into_iter().map(|(form, [small, capital])| (form, Documents { small, capital })).collect();
    let together = table(&gz_text(&pinned_text(&paths.together, &paths.pins[5])?)?)?.into_iter().map(|(form, [documents])| (form, documents)).collect();
    Ok(Words { dictionary, listed, documents, together })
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
            "source": {"repository": REPOSITORY, "commit": COMMIT, "path": source.path_in_repository, "sha256": source.sha256, "license": LICENSE, "attribution": ATTRIBUTION},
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
    let extracts = [&DOCUMENTS, &TOGETHER, &FORMS].map(|extract| json!({"file": extract.file, "sha256": extract.sha256, "attribution": extract.attribution}));
    let receipt = json!({
        "schema_version": SCHEMA_VERSION, "tool": TOOL,
        "parameters": {"stored_min_count": STORED_MIN_COUNT, "occurrence_min_count": OCCURRENCE_MIN_COUNT, "min_letters": MIN_LETTERS, "count_log_scale": COUNT_LOG_SCALE_STORED, "occurrence_false_positive_rate": FALSE_POSITIVE_RATE, "zlib_level": ZLIB_LEVEL, "vocabulary_min_count": VOCABULARY_MIN_COUNT},
        "vocabulary": {"attribution": VOCABULARY_ATTRIBUTION, "messages": {"file": "so-train.jsonl.gz", "sha256": MESSAGES_SHA256}, "code": {"file": "code-train.txt.gz", "sha256": CODE_SHA256}, "forms_counted": forms_counted},
        "dictionary": {"attribution": DICTIONARY_ATTRIBUTION, "path": DICTIONARY, "affix_sha256": checksum(&root.join(format!("{DICTIONARY}.aff")))?, "words_sha256": checksum(&root.join(format!("{DICTIONARY}.dic")))?},
        "terms": {"path": TERMS, "sha256": checksum(&root.join(TERMS))?},
        "extracts": extracts,
        "locales": entries,
    });
    std::fs::write(&receipt_path, json_dumps(&receipt, &JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(2)), ..JsonOptions::default() }) + "\n").map_err(|error| error.to_string())?;
    let _ = checksum(&receipt_path)?;
    Ok(true)
}

#[cfg(test)]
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
    fn only_words_a_slip_from_a_counted_one_go_into_the_table() {
        let counts: HashMap<String, i64> = [("помечены", 5000), ("окошки", 3000), ("редкое", 7)].map(|(word, count)| (word.to_owned(), count)).into();
        let words: HashSet<String> = ["посечены", "окрошки", "помечены", "далекое", "редкие", "окот", "помеtены"].map(str::to_owned).into();
        // A counted word is in the table already; «редкие» is a slip from a word too rare to be a correction; «окот» is no slip of any.
        let found = at_risk(words.iter(), &counts, TYPO_RUSSIAN_LOCALE).expect("found");
        assert_eq!(found.iter().map(String::as_str).collect::<Vec<_>>(), ["окрошки", "посечены"]);
    }
}
