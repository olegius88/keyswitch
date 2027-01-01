//! The public text the typing bench types and the tables counted from it: messages of ru.stackoverflow, Tatoeba and
//! UD Russian-Taiga (`mixed_typing messages`), how often words occur (`terms`, `alnum`, `short`), whose text the captured
//! files hold (`sources`), the messages of a class for one capture (`select_capture_messages`) and the fresh comments of
//! the developer-chat test (`build_devchat_messages`).
use ks_cast::To as _;
use crate::apart::Apart;
use crate::corpus::{checksum, read_json};
use crate::mixed::{jobs_recipe_messages, recipe_lines_above, recipe_previous_line, RUSSIAN_SIGN_LETTERS};
use crate::physical::{hex, hex_digest, pair};
use flate2::Compression;
use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use indexmap::IndexMap;
use ks_context::constants::{ALNUM_PATTERN_DIGIT, ALNUM_HEAD_MAX_CHARACTERS, OPENING_SHORT_MAX_LETTERS, RESUME_LEADING_SIGNS, UPPER_HEAD_MAX_LETTERS, UPPER_HEAD_MIN_LETTERS, WHOLE_MOST_LETTERS};
use ks_context::context_action_features::{alnum_pattern, clipped_shape, common_shape, dotted_question, general_pattern, general_token, kept_context_reachable, letter_list, letter_question, letters_and_digits, serial_pattern, serial_token, sign_token_asked, version_term_token, without_trailing_sign, words_of};
use ks_context::context_model::{TermTables, ALNUM_APART_CYRILLIC, ALNUM_APART_LATIN, ALNUM_CYRILLIC_PATTERNS, ALNUM_GENERAL_CYRILLIC, ALNUM_GENERAL_CYRILLIC_PATTERNS, ALNUM_GENERAL_LATIN, ALNUM_GENERAL_LATIN_PATTERNS, ALNUM_LATIN_PATTERNS, ALNUM_SERIAL_CYRILLIC, ALNUM_SERIAL_LATIN};
use ks_engine::constants::{DOUBLE_CAPITALS, DOUBLE_CAPITALS_MIN_LETTERS};
use ks_lang::short_words::TRUSTED_SINGLE_LETTER_WORDS;
use ks_lang::Resources;
use ks_text::{Indent, JsonOptions, json_dumps, pystr};
use regex::Regex;
use serde_json::{Map, Value, json};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const MIN_TOKENS: usize = 3;
const MAX_TOKENS: usize = 24;
const SPLIT_HEX_DIGITS: usize = 8;
const SPLIT_BUCKET_COUNT: u64 = 100;
const TEST_SPLIT_BUCKETS: u64 = 10;
const DEVELOPMENT_SPLIT_BUCKETS: u64 = 20;
const CODE_LINE_MIN_CHARACTERS: usize = 10;
const CODE_LINE_MAX_CHARACTERS: usize = 100;
const TATOEBA_AUTHOR_COLUMN: usize = 3;
const TATOEBA_MIN_TOKENS: usize = 2;
const TATOEBA_MAX_TOKENS: usize = 12;
const LEIPZIG_WORDS_COLUMNS: usize = 3;
const SHORT_HEAD_LETTERS: [usize; 2] = [2, 3];
pub(crate) const TERM_FREQUENCY_LEAST: i64 = 5;
/// What the share of Latin words after a Russian one (`Following::shares`) is told of: a word seen so often with a word after
/// it, whose odds of a Latin one are so many times more or less than after any word (one and a half binary orders); the words
/// added to each count, and how many the share is of.
const FOLLOWS_LEAST_SEEN: i64 = 100;
const FOLLOWS_LEAST_ODDS: f64 = 2.0 * std::f64::consts::SQRT_2;
const FOLLOWS_ADDED: f64 = 2.0;
const FOLLOWS_OF: f64 = 1_000.0;
pub(crate) const TERM_EDGE_SIGNS: &str = ".,!?:;\"'()[]{}<>«»-";
/// The line a capture types above a message of the class `common-opening` (`opens_with_common`), as the class sees it: a
/// letter before the token, which any line of text gives.
const OPENING_LINE_ABOVE: &str = "текст\n";
const TRAILING_SIGNS: &str = ".,;:!?)";
/// The classes of `select` of the messages with a token of the clipped-word head's shape (`clipped_token`).
const CLIPPED_RUSSIAN_CLASS: &str = "clipped-russian";
const CLIPPED_LATIN_CLASS: &str = "clipped-latin";
/// Signs stripped off both ends of a token before `spread` counts it.
const SPREAD_EDGE_SIGNS: &str = ".,:;!?()\"'«»-";
const ALNUM_EDGE_SIGNS: &str = ".,;:!?()\"'«»";
const LAYOUT_ALIKE_SIGNS: &str = "-=!%*()_+";
const CHOICE_HEX_DIGITS: usize = 8;
const XZ_PRESET: u32 = 9;
const SPLITS: [&str; 3] = ["train", "dev", "test"];
const DEVCHAT_NAMESPACE: &str = "keyswitch:devchat-2026-10-15:question";
const DEVCHAT_CODE_SIGNS: &str = "\\{}|^$";
const DEVCHAT_PROSE_SIGNS: &str = ".,!?():-\"'";
const DEVCHAT_SIGN_RUN: usize = 3;
pub(crate) const SO_NAMESPACE: &str = "keyswitch:research-2026-09-29:ru_stackoverflow";
const TATOEBA_NAMESPACE: &str = "keyswitch:research-2026-09-29:tatoeba";
const ENTITIES: &str = include_str!("../data/html-entities.json");
/// The ISO 4217 code list the capitals table reads its currency codes from: SIX Financial Information's list one, published
/// 2026-09-17 and fetched 2026-11-10 from ISO_4217_LIST_URL. SIX publishes no signature: the digest is the only pin.
pub const ISO_4217_LIST_SHA256: &str = "33139b438657d1cee116ba737807ea71d19d6de4b90f799a09c56f0cc6a1b0ff";
const ISO_4217_LIST_URL: &str = "https://www.six-group.com/dam/download/financial-information/data-center/iso-currrency/lists/list-one.xml";
const ISO_4217_RETRIEVED: &str = "2026-11-10";
/// A Leipzig sentence's question number: the corpus's place in the sorted list of corpora times this, plus its sentence
/// number (a corpus holds a million sentences).
const LEIPZIG_QUESTION_STRIDE: i64 = 10_000_000;
const LEIPZIG_KIND: &str = "prose";
/// The Leipzig word lists the tables of capitals count, as their sources name them.
const LEIPZIG_ORIGIN: &str = "Leipzig Corpora Collection, Russian corpora of 1M sentences each: news 2019-2024, newscrawl-public 2018, web 2002, ru web-public 2019, Wikipedia 2021";
pub(crate) const LEIPZIG_LICENSE: &str = "CC BY (the Leipzig Corpora Collection's terms for downloaded corpora)";
const LEXICON_PATH: &str = "model/intent_v1/sources/ru_RU.lm";

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

static CODE_FENCE: LazyLock<Regex> = LazyLock::new(|| regex(r"(?s)```.*?```"));
static CODE_FENCE_BODY: LazyLock<Regex> = LazyLock::new(|| regex(r"(?s)```[^\n]*\n(.*?)```"));
static INDENTED: LazyLock<Regex> = LazyLock::new(|| regex(r"(?m)^(?: {4}|\t).*$"));
static LINK: LazyLock<Regex> = LazyLock::new(|| regex(r"!?\[([^\]]*)\]\([^)]*\)"));
static URL: LazyLock<Regex> = LazyLock::new(|| regex(r"(?:https?://|www\.)[^\s\x1c-\x1f]+"));
static TAG: LazyLock<Regex> = LazyLock::new(|| regex(r"<[^>]+>"));
static PARAGRAPH: LazyLock<Regex> = LazyLock::new(|| regex(r"\n[\s\x1c-\x1f]*\n|\n"));
static CHARREF: LazyLock<Regex> = LazyLock::new(|| regex(r"&(#[0-9]+;?|#[xX][0-9a-fA-F]+;?|[^\t\n\x0c <&#;]{1,32};?)"));
static LATIN_PAIR: LazyLock<Regex> = LazyLock::new(|| regex(r"[A-Za-z]{2}"));
static DASH_TOKEN: LazyLock<Regex> = LazyLock::new(|| regex(r"^-{1,2}(?:[A-Za-z]+|[а-яёА-ЯЁ]+)[0-9]*$"));
static DIGIT_DOT_TOKEN: LazyLock<Regex> = LazyLock::new(|| regex(r"^[0-9]+(?:[.,][0-9]+)*[.,][0-9]*$"));
static DIGIT_LETTER_TOKEN: LazyLock<Regex> = LazyLock::new(|| regex(r"^[0-9]+б$"));
static CURRENCY_CODE: LazyLock<Regex> = LazyLock::new(|| regex(r"<Ccy>([A-Z]{3})</Ccy>"));
static PUBLISHED: LazyLock<Regex> = LazyLock::new(|| regex(r#"<ISO_4217 Pblshd="([0-9-]+)""#));
static SIGN_RUN: LazyLock<Regex> = LazyLock::new(|| regex(&format!(r"[!-/:-@\[-`{{-~]{{{DEVCHAT_SIGN_RUN},}}")));

struct Entities {
    named: HashMap<String, String>,
    invalid_charrefs: HashMap<u32, String>,
    invalid_codepoints: HashSet<u32>,
}

static HTML: LazyLock<Entities> = LazyLock::new(|| {
    let value: Value = serde_json::from_str(ENTITIES).expect("the entities table");
    let text = |value: &Value| value.as_str().unwrap_or("").to_owned();
    Entities {
        named: value["html5"].as_object().expect("names").iter().map(|(name, value)| (name.clone(), text(value))).collect(),
        invalid_charrefs: value["invalid_charrefs"].as_object().expect("charrefs").iter().map(|(name, value)| (name.parse().expect("a number"), text(value))).collect(),
        invalid_codepoints: value["invalid_codepoints"].as_array().expect("codepoints").iter().filter_map(Value::as_u64).map(ks_cast::To::to::<u32>).collect(),
    }
});

/// `html.unescape`.
pub fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    CHARREF
        .replace_all(text, |captures: &regex::Captures<'_>| {
            let reference = &captures[1];
            if let Some(number) = reference.strip_prefix('#') {
                let core = number.trim_end_matches(';');
                let value = match core.strip_prefix(['x', 'X']) {
                    Some(digits) => u64::from_str_radix(digits, 16),
                    None => core.parse::<u64>(),
                };
                let Ok(value) = value else { return "\u{fffd}".to_owned() };
                let Ok(code) = u32::try_from(value) else { return "\u{fffd}".to_owned() };
                if let Some(replacement) = HTML.invalid_charrefs.get(&code) {
                    return replacement.clone();
                }
                if (0xD800..=0xDFFF).contains(&code) || code > 0x0010_FFFF {
                    return "\u{fffd}".to_owned();
                }
                if HTML.invalid_codepoints.contains(&code) {
                    return String::new();
                }
                return char::from_u32(code).map_or_else(String::new, String::from);
            }
            if let Some(found) = HTML.named.get(reference) {
                return found.clone();
            }
            let characters: Vec<char> = reference.chars().collect();
            for end in (2..characters.len()).rev() {
                let name: String = characters[..end].iter().collect();
                if let Some(found) = HTML.named.get(&name) {
                    let rest: String = characters[end..].iter().collect();
                    return format!("{found}{rest}");
                }
            }
            format!("&{reference}")
        })
        .into_owned()
}

fn text_of(character: char) -> String {
    character.to_string()
}

fn is_space(character: char) -> bool {
    pystr::isspace(&text_of(character))
}

/// `\w` of a Python pattern over text.
fn is_word(character: char) -> bool {
    character == '_' || pystr::isalnum(&text_of(character))
}

fn is_cyrillic_letter(character: char) -> bool {
    ('а'..='я').contains(&character) || ('А'..='Я').contains(&character) || character == 'ё' || character == 'Ё'
}

/// `(?:^|\s)@[\w.\-]+`, each replaced by a space.
fn without_mentions(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let body = |character: char| is_word(character) || character == '.' || character == '-';
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < characters.len() {
        let start = if index == 0 && characters[0] == '@' {
            Some(0)
        } else if is_space(characters[index]) && characters.get(index + 1) == Some(&'@') {
            Some(index + 1)
        } else {
            None
        };
        if let Some(at) = start
            && characters.get(at + 1).is_some_and(|character| body(*character))
        {
            let mut end = at + 1;
            while end < characters.len() && body(characters[end]) {
                end += 1;
            }
            output.push(' ');
            index = end;
            continue;
        }
        output.push(characters[index]);
        index += 1;
    }
    output
}

/// `text.translate(TYPEABLE)`.
fn typeable(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '«' | '»' | '“' | '”' | '„' => output.push('"'),
            '’' | '‘' => output.push('\''),
            '—' | '–' => output.push('-'),
            '…' => output.push_str("..."),
            '\u{a0}' | '\u{2009}' | '\u{202f}' => output.push(' '),
            other => output.push(other),
        }
    }
    output
}

/// `clean`.
fn clean(text: &str) -> String {
    let text = CODE_FENCE.replace_all(text, " ");
    let text = INDENTED.replace_all(&text, " ");
    let text = LINK.replace_all(&text, "$1");
    let text = URL.replace_all(&text, " ");
    let unescaped = unescape(&text);
    let text = TAG.replace_all(&unescaped, " ");
    let text = without_mentions(&text);
    let text = text.replace('`', "").replace("**", "").replace("__", " ");
    typeable(&text)
}

fn token_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || is_cyrillic_letter(character) || ".,!?:;-()'\"/_=+*<>[]{}#@$%&|\\~^`".contains(character)
}

fn has_cyrillic(text: &str) -> bool {
    text.chars().any(is_cyrillic_letter)
}

fn has_latin(text: &str) -> bool {
    text.chars().any(|character| character.is_ascii_alphabetic())
}

fn typeable_tokens(tokens: &[&str]) -> bool {
    tokens.iter().all(|token| token.chars().all(token_character) && !(has_cyrillic(token) && has_latin(token)))
}

/// `SENTENCE.split`: at the white space after a sentence's last sign.
fn sentences(text: &str) -> Vec<String> {
    let characters: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let (mut start, mut index) = (0, 0);
    while index < characters.len() {
        // The text is stripped: it opens and ends with no space.
        if is_space(characters[index]) && matches!(characters[index - 1], '.' | '!' | '?') {
            parts.push(characters[start..index].iter().collect());
            while is_space(characters[index]) {
                index += 1;
            }
            start = index;
        } else {
            index += 1;
        }
    }
    parts.push(characters[start..].iter().collect());
    parts
}

/// `post_messages`: messages of one post: typeable, with Cyrillic, of a chat message's length.
pub fn post_messages(text: &str) -> Vec<Vec<String>> {
    let cleaned = clean(text);
    let mut output = Vec::new();
    for paragraph in PARAGRAPH.split(&cleaned) {
        let paragraph = pystr::strip(pystr::lstrip_chars(pystr::strip(paragraph), "#>*- "));
        if paragraph.is_empty() {
            continue;
        }
        let parts = if pystr::split(paragraph).len() <= MAX_TOKENS { vec![paragraph.to_owned()] } else { sentences(paragraph) };
        for part in &parts {
            let tokens = pystr::split(part);
            if (MIN_TOKENS..=MAX_TOKENS).contains(&tokens.len()) && typeable_tokens(&tokens) && tokens.iter().any(|token| has_cyrillic(token)) {
                output.push(tokens.iter().map(|token| (*token).to_owned()).collect());
            }
        }
    }
    output
}

fn code_lines(markdown: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for captures in CODE_FENCE_BODY.captures_iter(markdown) {
        lines.extend(captures[1].split('\n').map(str::to_owned));
    }
    lines.extend(markdown.split('\n').filter_map(|line| line.strip_prefix("    ")).map(str::to_owned));
    lines
        .into_iter()
        .filter_map(|line| {
            let stripped = pystr::strip(&line);
            let length = stripped.chars().count();
            let printable = !stripped.is_empty() && stripped.chars().all(|character| (' '..='~').contains(&character));
            ((CODE_LINE_MIN_CHARACTERS..=CODE_LINE_MAX_CHARACTERS).contains(&length) && printable && LATIN_PAIR.is_match(&line)).then(|| stripped.to_owned())
        })
        .collect()
}

pub(crate) fn split_of(namespace: &str, identifier: &str) -> &'static str {
    let digest = hex_digest(&format!("{namespace}:{identifier}"));
    let bucket = u64::from_str_radix(digest.get(..SPLIT_HEX_DIGITS).unwrap_or_default(), 16).expect("a digest") % SPLIT_BUCKET_COUNT;
    if bucket < TEST_SPLIT_BUCKETS {
        "test"
    } else if bucket < DEVELOPMENT_SPLIT_BUCKETS {
        "dev"
    } else {
        "train"
    }
}

/// Lines as a text-mode read gives them: `\r\n` and `\r` are `\n`.
fn universal_lines(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n").replace('\r', "\n").split_inclusive('\n').map(|line| line.strip_suffix('\n').unwrap_or(line).to_owned()).collect()
}

struct GzWriter {
    encoder: GzEncoder<std::fs::File>,
}

impl GzWriter {
    fn create(path: &Path) -> Result<GzWriter, String> {
        Ok(GzWriter { encoder: GzEncoder::new(std::fs::File::create(path).map_err(|error| format!("{}: {error}", path.display()))?, Compression::new(9)) })
    }

    fn line(&mut self, line: &str) -> Result<(), String> {
        self.encoder.write_all(line.as_bytes()).and_then(|()| self.encoder.write_all(b"\n")).map_err(|error| error.to_string())
    }

    fn close(self) -> Result<(), String> {
        self.encoder.finish().map(|_| ()).map_err(|error| error.to_string())
    }
}

fn gz_text(path: &Path) -> Result<String, String> {
    let mut text = String::new();
    MultiGzDecoder::new(std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?).read_to_string(&mut text).map_err(|error| error.to_string())?;
    Ok(text)
}

fn bz2_text(path: &Path) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut text = String::new();
    bzip2_rs::DecoderReader::new(BufReader::new(file)).read_to_string(&mut text).map_err(|error| error.to_string())?;
    Ok(text)
}

fn row_line(value: &Value) -> String {
    json_dumps(value, &JsonOptions { ensure_ascii: false, ..JsonOptions::default() })
}

fn mix_of(tokens: &[&str]) -> &'static str {
    if tokens.iter().any(|token| has_latin(token)) { "mixed" } else { "russian" }
}

fn count_up(counts: &mut BTreeMap<String, i64>, key: String) {
    *counts.entry(key).or_insert(0) += 1;
}

/// `build_taiga`: sentences of UD Russian-Taiga by its own parts.
pub fn build_taiga(taiga: &Path, out: &Path) -> Result<BTreeMap<String, i64>, String> {
    let mut counts = BTreeMap::new();
    let mut train: Vec<PathBuf> = std::fs::read_dir(taiga).map_err(|error| error.to_string())?.filter_map(|entry| entry.ok().map(|entry| entry.path())).filter(|path| {
        let name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        name.starts_with("ru_taiga-ud-train-") && name.ends_with(".conllu")
    }).collect();
    train.sort();
    for lower in [false, true] {
        let name = if lower { "taiga-chat" } else { "taiga" };
        let kind = name.replace('-', "_");
        for (part, files) in [("train", train.clone()), ("dev", vec![taiga.join("ru_taiga-ud-dev.conllu")]), ("test", vec![taiga.join("ru_taiga-ud-test.conllu")])] {
            let mut number = 0;
            let mut writer = GzWriter::create(&out.join(format!("{name}-{part}.jsonl.gz")))?;
            for path in files {
                let mut sentence_id = String::new();
                for line in universal_lines(&std::fs::read_to_string(&path).map_err(|error| error.to_string())?) {
                    if let Some(rest) = line.strip_prefix("# sent_id = ") {
                        pystr::strip(rest).clone_into(&mut sentence_id);
                    }
                    let Some(rest) = line.strip_prefix("# text = ") else { continue };
                    number += 1;
                    let translated = typeable(rest);
                    let mut joined = pystr::split(&translated).join(" ");
                    if lower {
                        pystr::strip(pystr::rstrip_chars(&pystr::lower(&joined), ".!?…")).clone_into(&mut joined);
                    }
                    let tokens = pystr::split(&joined);
                    if !(MIN_TOKENS..=MAX_TOKENS).contains(&tokens.len()) || !typeable_tokens(&tokens) || !tokens.iter().any(|token| has_cyrillic(token)) {
                        continue;
                    }
                    writer.line(&row_line(&json!({"qid": number, "sid": sentence_id, "kind": kind, "mix": mix_of(&tokens), "text": joined})))?;
                    count_up(&mut counts, format!("{name}:{part}"));
                }
            }
            writer.close()?;
        }
    }
    Ok(counts)
}

/// `BARE_SIGNS.sub(" ", text)`: `[,.!?…:;"()]|(?<!\w)-|-(?!\w)`.
fn without_bare_signs(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    for (index, character) in characters.iter().enumerate() {
        let sign = ",.!?…:;\"()".contains(*character)
            || (*character == '-' && (index == 0 || !is_word(characters[index - 1]) || !characters.get(index + 1).is_some_and(|next| is_word(*next))));
        output.push(if sign { ' ' } else { *character });
    }
    output
}

fn tatoeba_rows(tatoeba: &Path, language: &str) -> Result<Vec<(String, String)>, String> {
    let mut rows = Vec::new();
    for line in universal_lines(&bz2_text(&tatoeba.join(format!("{language}_sentences.tsv.bz2")))?) {
        let mut fields = line.split('\t');
        let (Some(identifier), Some(_), Some(text)) = (fields.next(), fields.next(), fields.next()) else { continue };
        rows.push((identifier.to_owned(), text.to_owned()));
    }
    Ok(rows)
}

/// `build_tatoeba_bare`: sentences as chat lines are often typed: lowercase, no signs, only words of the language.
pub fn build_tatoeba_bare(tatoeba: &Path, out: &Path) -> Result<BTreeMap<String, i64>, String> {
    let mut counts = BTreeMap::new();
    let mut files: HashMap<&str, GzWriter> = SPLITS.iter().map(|part| Ok((*part, GzWriter::create(&out.join(format!("tatoeba-bare-{part}.jsonl.gz")))?))).collect::<Result<_, String>>()?;
    for (language, cyrillic) in [("rus", true), ("eng", false)] {
        for (identifier, text) in tatoeba_rows(tatoeba, language)? {
            let lowered = without_bare_signs(&pystr::lower(&typeable(&text)));
            let tokens = pystr::split(&lowered);
            let word = |token: &&str| token.chars().all(|character| if cyrillic { is_cyrillic_letter(character) } else { character.is_ascii_alphabetic() });
            if !(TATOEBA_MIN_TOKENS..=TATOEBA_MAX_TOKENS).contains(&tokens.len()) || !tokens.iter().all(word) {
                continue;
            }
            let part = split_of(&format!("{TATOEBA_NAMESPACE}:{language}"), &identifier);
            let number: i64 = identifier.parse().map_err(|_| "a sentence id")?;
            files.get_mut(part).expect("a part").line(&row_line(&json!({"qid": number, "kind": "tatoeba_bare", "mix": if cyrillic { "russian" } else { "mixed" }, "text": tokens.join(" ")})))?;
            count_up(&mut counts, format!("tatoeba-bare:{part}"));
        }
    }
    for (_, writer) in files {
        writer.close()?;
    }
    Ok(counts)
}

pub(crate) fn zstd_lines(path: &Path, mut each: impl FnMut(&Value) -> Result<(), String>) -> Result<(), String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let decoder = ruzstd::decoding::StreamingDecoder::new(BufReader::new(file)).map_err(|error| format!("{error:?}"))?;
    for line in BufReader::with_capacity(1 << 20, decoder).split(b'\n') {
        let line = line.map_err(|error| error.to_string())?;
        let record: Value = serde_json::from_slice(&line).map_err(|error| error.to_string())?;
        each(&record)?;
    }
    Ok(())
}

pub(crate) fn or_empty<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or("")
}

pub(crate) fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value.get(name).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `build_messages`: the three styles of the sources, split by thread or sentence id.
pub fn build_messages(so: &Path, tatoeba: &Path, out: &Path) -> Result<BTreeMap<String, i64>, String> {
    std::fs::create_dir_all(out).map_err(|error| error.to_string())?;
    let mut counts = BTreeMap::new();
    let open = |pattern: &str| -> Result<HashMap<&'static str, GzWriter>, String> { SPLITS.iter().map(|part| Ok((*part, GzWriter::create(&out.join(pattern.replace('*', part)))?))).collect() };
    let (mut handles, mut code, mut code_ids) = (open("so-*.jsonl.gz")?, open("code-*.txt.gz")?, open("code-*.qids.txt.gz")?);
    let (mut seen, mut seen_code): (HashSet<String>, HashSet<String>) = (HashSet::new(), HashSet::new());
    zstd_lines(so, |record| {
        let question = record["question_id"].as_i64().ok_or("a question id")?;
        let part = split_of(SO_NAMESPACE, &question.to_string());
        let mut pieces: Vec<(&str, &str)> = vec![("title", or_empty(record, "title"))];
        pieces.extend(list(record, "comments").iter().map(|comment| ("comment", or_empty(comment, "text"))));
        pieces.push(("prose", or_empty(record, "text_markdown")));
        let mut markdowns = vec![or_empty(record, "text_markdown")];
        for answer in list(record, "answers") {
            pieces.push(("prose", or_empty(answer, "text_markdown")));
            pieces.extend(list(answer, "comments").iter().map(|comment| ("comment", or_empty(comment, "text"))));
            markdowns.push(or_empty(answer, "text_markdown"));
        }
        for (kind, text) in pieces {
            for tokens in post_messages(text) {
                let joined = tokens.join(" ");
                if seen.insert(joined.clone()) {
                    let references: Vec<&str> = tokens.iter().map(String::as_str).collect();
                    handles.get_mut(part).expect("a part").line(&row_line(&json!({"qid": question, "kind": kind, "mix": mix_of(&references), "text": joined})))?;
                    count_up(&mut counts, format!("so:{part}"));
                }
            }
        }
        for markdown in markdowns {
            for line in code_lines(markdown) {
                if seen_code.insert(line.clone()) {
                    code.get_mut(part).expect("a part").line(&line)?;
                    code_ids.get_mut(part).expect("a part").line(&question.to_string())?;
                    count_up(&mut counts, format!("code:{part}"));
                }
            }
        }
        Ok(())
    })?;
    for writer in handles.into_values().chain(code.into_values()).chain(code_ids.into_values()) {
        writer.close()?;
    }
    for lower in [false, true] {
        let name = if lower { "tatoeba-chat" } else { "tatoeba" };
        let kind = name.replace('-', "_");
        let mut files: HashMap<&str, GzWriter> = SPLITS.iter().map(|part| Ok((*part, GzWriter::create(&out.join(format!("{name}-{part}.jsonl.gz")))?))).collect::<Result<_, String>>()?;
        for (language, cyrillic) in [("rus", true), ("eng", false)] {
            for (identifier, text) in tatoeba_rows(tatoeba, language)? {
                let translated = typeable(&text);
                let stripped = pystr::strip(&translated);
                let tokens = pystr::split(stripped);
                if !(TATOEBA_MIN_TOKENS..=TATOEBA_MAX_TOKENS).contains(&tokens.len()) || !typeable_tokens(&tokens) {
                    continue;
                }
                if tokens.iter().any(|token| if cyrillic { has_latin(token) } else { has_cyrillic(token) }) || !tokens.iter().any(|token| if cyrillic { has_cyrillic(token) } else { has_latin(token) }) {
                    continue;
                }
                let part = split_of(&format!("{TATOEBA_NAMESPACE}:{language}"), &identifier);
                let mut joined = tokens.join(" ");
                if lower {
                    pystr::strip(pystr::rstrip_chars(&pystr::lower(&joined), ".!?…")).clone_into(&mut joined);
                    if pystr::split(&joined).len() < TATOEBA_MIN_TOKENS {
                        continue;
                    }
                }
                let number: i64 = identifier.parse().map_err(|_| "a sentence id")?;
                files.get_mut(part).expect("a part").line(&row_line(&json!({"qid": number, "kind": kind, "mix": if cyrillic { "russian" } else { "mixed" }, "text": joined})))?;
                count_up(&mut counts, format!("{name}:{part}"));
            }
        }
        for (_, writer) in files {
            writer.close()?;
        }
    }
    Ok(counts)
}

/// `build_terms`: how often plain words occur in the training parts, in the order they first occur.
pub fn build_terms(messages: &Path, known: impl Fn(&str) -> bool) -> Result<Value, String> {
    let (mut latin, mut cyrillic, mut english, mut russian): (IndexMap<String, i64>, IndexMap<String, i64>, IndexMap<String, i64>, IndexMap<String, i64>) = Default::default();
    for name in ["so-train.jsonl.gz", "tatoeba-train.jsonl.gz", "taiga-train.jsonl.gz"] {
        for line in gz_text(&messages.join(name))?.lines() {
            let row: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
            let english_sentence = name.starts_with("tatoeba") && row["mix"] != json!("russian");
            for token in pystr::split(row["text"].as_str().ok_or("a text")?) {
                let core = pystr::lower(pystr::strip_chars(token, TERM_EDGE_SIGNS));
                if !core.is_empty() && core.chars().all(|character| character.is_ascii_lowercase()) {
                    if name.starts_with("so") {
                        *latin.entry(core).or_insert(0) += 1;
                    } else if english_sentence {
                        *english.entry(core).or_insert(0) += 1;
                    }
                } else if !core.is_empty() && core.chars().all(|character| ('а'..='я').contains(&character) || character == 'ё') {
                    *russian.entry(core.clone()).or_insert(0) += 1;
                    if !name.starts_with("taiga") {
                        *cyrillic.entry(core).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    let frequent = |counts: &IndexMap<String, i64>, keep: &dyn Fn(&str) -> bool| -> Value {
        Value::Object(counts.iter().filter(|(word, count)| **count >= TERM_FREQUENCY_LEAST && keep(word)).map(|(word, count)| (word.clone(), json!(count))).collect())
    };
    let all = |_: &str| true;
    Ok(json!({"latin": frequent(&latin, &all), "cyrillic": frequent(&cyrillic, &|word| !known(word)), "english": frequent(&english, &all), "russian": frequent(&russian, &all)}))
}

/// The question of every developer-chat message: none of them is typed for training.
fn excluded_questions(members: &[PathBuf]) -> Result<HashSet<i64>, String> {
    let mut questions = HashSet::new();
    for path in members {
        for line in gz_text(path)?.lines() {
            let row: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
            questions.insert(row["question"].as_i64().ok_or("a question")?);
        }
    }
    Ok(questions)
}

/// `build_alnum`: whole tokens of letters and digits in the SO training messages, by script, and their patterns
/// (`alnum_pattern`: `p67` and `p12` are both `p##`), each counted over every such token, the rare ones too; and the same
/// of the sentences of the Leipzig corpora unpacked under `leipzig`, in sections of their own (`general_token`); and the
/// tokens whose parts a hyphen or a slash joins (`serial_pattern`), of both kinds of text together.
pub fn build_alnum(messages: &Path, members: &[PathBuf], leipzig: &Path) -> Result<BTreeMap<&'static str, BTreeMap<String, i64>>, String> {
    let left_out = excluded_questions(members)?;
    let (mut technical, mut general) = (AlnumCounts::default(), AlnumCounts::default());
    let mut serial = [BTreeMap::new(), BTreeMap::new()];
    for line in gz_text(&messages.join("so-train.jsonl.gz"))?.lines() {
        let row: QuestionText = ks_text::json::loads(line).map_err(|error| error.to_string())?;
        if !left_out.contains(&row.qid) {
            technical.add(&row.text, &pystr::casefold, &alnum_pattern);
            count_serial(&row.text, &mut serial);
        }
    }
    let mut apart = Apart::default();
    leipzig_messages(leipzig, &mut |line| {
        let row: QuestionText = ks_text::json::loads(line).map_err(|error| error.to_string())?;
        general.add(&row.text, &general_token, &general_pattern);
        apart.add(&row.text);
        count_serial(&row.text, &mut serial);
        Ok(())
    })?;
    let ([latin, cyrillic], [latin_patterns, cyrillic_patterns]) = technical.frequent();
    let ([general_latin, general_cyrillic], [general_latin_patterns, general_cyrillic_patterns]) = general.frequent();
    let frequent = |section: BTreeMap<String, i64>| -> BTreeMap<String, i64> { section.into_iter().filter(|(_, count)| *count >= TERM_FREQUENCY_LEAST).collect() };
    let [apart_latin, apart_cyrillic] = apart.table().map(frequent);
    let [serial_latin, serial_cyrillic] = serial_sections(serial.map(frequent));
    Ok(BTreeMap::from([
        (ALNUM_SERIAL_CYRILLIC, serial_cyrillic), (ALNUM_SERIAL_LATIN, serial_latin),
        (ALNUM_APART_CYRILLIC, apart_cyrillic), (ALNUM_APART_LATIN, apart_latin),
        ("cyrillic", cyrillic), (ALNUM_CYRILLIC_PATTERNS, cyrillic_patterns), ("latin", latin), (ALNUM_LATIN_PATTERNS, latin_patterns),
        (ALNUM_GENERAL_CYRILLIC, general_cyrillic), (ALNUM_GENERAL_CYRILLIC_PATTERNS, general_cyrillic_patterns),
        (ALNUM_GENERAL_LATIN, general_latin), (ALNUM_GENERAL_LATIN_PATTERNS, general_latin_patterns),
    ]))
}

/// Counts the tokens of a text whose parts a hyphen or a slash joins by their patterns, those in Latin letters first. The
/// slash of a Latin one is the sign its key types (`a|b`), as the Latin reading of a Russian token is asked for.
fn count_serial(text: &str, counts: &mut [BTreeMap<String, i64>; 2]) {
    for token in pystr::split(text) {
        let core = pystr::strip_chars(token, TERM_EDGE_SIGNS);
        if serial_token(core) {
            let (pattern, token) = (serial_pattern(core), pystr::casefold(core));
            let section = &mut counts[usize::from(!pystr::isascii(core))];
            if pattern != token {
                *section.entry(token).or_insert(0) += 1;
            }
            *section.entry(pattern).or_insert(0) += 1;
        }
    }
}

/// The two sections of such tokens, Latin first: every pattern, and of the tokens with their numbers those whose keys in the
/// other layout type a pattern the other section counts too (`f-16`, as Russian text writes `а-#`): only there does the
/// number tell the readings apart.
fn serial_sections(counted: [BTreeMap<String, i64>; 2]) -> [BTreeMap<String, i64>; 2] {
    let patterns: Vec<BTreeSet<String>> = counted.iter().map(|section| section.keys().filter(|name| name.contains(ALNUM_PATTERN_DIGIT)).cloned().collect()).collect();
    let mut group = 0;
    counted.map(|mut section| {
        let other = &patterns[1 - group];
        section.retain(|name, _| {
            !name.contains(|c: char| c.is_ascii_digit())
                || crate::physical::translated(name, group.to::<i64>()).is_ok_and(|reading| other.contains(&serial_pattern(&reading)))
        });
        group += 1;
        section
    })
}

/// Whole tokens of letters and digits and their patterns in one kind of text: those in Latin letters first, then those in
/// Cyrillic ones.
#[derive(Default)]
struct AlnumCounts {
    tokens: [BTreeMap<String, i64>; 2],
    patterns: [BTreeMap<String, i64>; 2],
}

impl AlnumCounts {
    /// Counts the tokens of a text, each written by `named` and its pattern by `pattern`.
    fn add(&mut self, text: &str, named: &dyn Fn(&str) -> String, pattern: &dyn Fn(&str) -> String) {
        for token in pystr::split(text) {
            let core = pystr::strip_chars(token, TERM_EDGE_SIGNS);
            if core.chars().count() <= ALNUM_HEAD_MAX_CHARACTERS && letters_and_digits(core) {
                let script = usize::from(!pystr::isascii(core));
                *self.patterns[script].entry(pattern(core)).or_insert(0) += 1;
                *self.tokens[script].entry(named(core)).or_insert(0) += 1;
            }
        }
    }

    /// The tokens and the patterns counted often enough to be kept in the table.
    fn frequent(self) -> ([BTreeMap<String, i64>; 2], [BTreeMap<String, i64>; 2]) {
        let kept = |counts: BTreeMap<String, i64>| counts.into_iter().filter(|(_, count)| *count >= TERM_FREQUENCY_LEAST).collect();
        (self.tokens.map(kept), self.patterns.map(kept))
    }
}

/// The files ending in `suffix` of the Leipzig corpora unpacked under the directory, each in a folder `x-<corpus>`, in
/// sorted order: in the folder itself (`nested` false) or one level down, as each archive unpacked.
fn leipzig_files(leipzig: &Path, suffix: &str, nested: bool) -> Result<Vec<PathBuf>, String> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let listed = |folder: &Path, paths: &mut Vec<PathBuf>| -> Result<(), String> {
        for file in std::fs::read_dir(folder).map_err(|error| error.to_string())?.flatten() {
            if file.path().is_file() && file.file_name().to_string_lossy().ends_with(suffix) {
                paths.push(file.path());
            }
        }
        Ok(())
    };
    for outer in std::fs::read_dir(leipzig).map_err(|error| error.to_string())?.flatten() {
        if !outer.file_name().to_string_lossy().starts_with("x-") || !outer.path().is_dir() {
            continue;
        }
        if !nested {
            listed(&outer.path(), &mut paths)?;
        }
        for inner in std::fs::read_dir(outer.path()).map_err(|error| error.to_string())?.flatten() {
            if inner.path().is_dir() {
                listed(&inner.path(), &mut paths)?;
            }
        }
    }
    paths.sort();
    Ok(paths)
}

/// The table `ks-train short` writes (`context-short-frequency.json`): how often Russian web and news text writes each token
/// of two or three Russian letters (`cyrillic`, the short-token head's counts), and how often each token of two or three
/// letters, Cyrillic or Latin, comes right after a word of Cyrillic letters on a line of Russian technical text
/// (`after_cyrillic`, the common-reading head's counts: `ру` 291 times, `he` 16); and how often the first of these texts writes
/// the token in small letters (`small_cyrillic`) and with a capital at its start (`title_cyrillic`), and of a thousand words
/// right after a Russian one how many the technical text writes in Latin letters (`latin_follows`), the clipped-word head's. How often
/// a word of a few letters is said alone in film subtitles (`alone_cyrillic`, `alone_latin`; OpenSubtitles 2018, http://www.opensubtitles.org/)
/// tells the head of a whole message which reading of one was meant.
#[derive(Serialize, Debug)]
pub struct ShortTable {
    pub after_cyrillic: BTreeMap<String, i64>,
    pub alone_cyrillic: BTreeMap<String, i64>,
    pub alone_latin: BTreeMap<String, i64>,
    pub cyrillic: BTreeMap<String, i64>,
    pub latin_follows: BTreeMap<String, i64>,
    pub small_cyrillic: BTreeMap<String, i64>,
    pub title_cyrillic: BTreeMap<String, i64>,
}

/// Two or three letters of one script, casefolded: a token whose counts the short-token and common-reading heads read.
fn short_token(core: &str) -> bool {
    SHORT_HEAD_LETTERS.contains(&core.chars().count()) && (core.chars().all(russian_letter) || core.chars().all(|character| character.is_ascii_lowercase()))
}

/// `а` to `я` or `ё`: a letter of a casefolded Russian word.
fn russian_letter(character: char) -> bool {
    ('а'..='я').contains(&character) || character == 'ё'
}

/// The words right after a Russian one, by that word: how many are Russian and how many Latin.
#[derive(Default)]
struct Following(BTreeMap<String, [i64; 2]>);

impl Following {
    fn add(&mut self, word: &str, latin: bool) {
        if let Some(counts) = self.0.get_mut(word) {
            counts[usize::from(latin)] += 1;
        } else {
            self.0.insert(word.to_owned(), [i64::from(!latin), i64::from(latin)]);
        }
    }

    /// Of a thousand words after each, how many are Latin ones (at least 1), of the words seen with one after them
    /// `FOLLOWS_LEAST_SEEN` times whose odds of a Latin word are `FOLLOWS_LEAST_ODDS` times those after any word, or so
    /// many times less. Two words shared as after any word are counted to each, so that a word that never had a Latin one
    /// after it has a share all the same.
    fn shares(self) -> BTreeMap<String, i64> {
        let [russian, latin] = self.0.values().fold([0, 0], |[russian, latin], counts| [russian + counts[0], latin + counts[1]]).map(|count: i64| count.to::<f64>());
        let any = latin / (russian + latin);
        let share = |[russian, latin]: [i64; 2]| (latin.to::<f64>() + FOLLOWS_ADDED * any) / ((russian + latin).to::<f64>() + FOLLOWS_ADDED);
        let times = |share: f64| (share / (1.0 - share)) / (any / (1.0 - any));
        self.0
            .into_iter()
            .filter(|(_, counts)| counts[0] + counts[1] >= FOLLOWS_LEAST_SEEN)
            .map(|(word, counts)| (word, share(counts)))
            .filter(|(_, share)| times(*share) >= FOLLOWS_LEAST_ODDS || times(*share) <= FOLLOWS_LEAST_ODDS.recip())
            .map(|(word, share)| (word, (share * FOLLOWS_OF).round().to::<i64>().max(1)))
            .collect()
    }
}

/// The signs a line of subtitles opens with before its first word: the dash of a speaker, a quote, the stops of a sentence that goes on.
const SUBTITLE_OPENING: &[char] = &['-', '–', '—', '_', '"', '«', '“', '\'', '…', '.', ' '];
/// The signs after which a word that opens a line stands alone. A colon is none: a speaker is named before it. Nor is one full stop: `Dr.` stands before a name.
const ALONE_BEFORE: &[char] = &[',', '!', '?', ';', '…'];

/// The word a line of subtitles is, or opens with before a sign, if it is one of `WHOLE_MOST_LETTERS` letters at most: casefolded, a hyphen or an
/// apostrophe inside it (`а-а`, `it's`), its letters of the language of the file.
fn said_alone(line: &str, letter: fn(char) -> bool) -> Option<String> {
    let line = line.trim_start_matches(SUBTITLE_OPENING);
    let (token, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    if !(rest.trim().is_empty() || token.ends_with(ALONE_BEFORE) || token.ends_with("..")) {
        return None;
    }
    let word = pystr::casefold(pystr::strip_chars(token.trim_matches('…'), TERM_EDGE_SIGNS));
    let letters = word.chars().filter(|&character| letter(character)).count();
    ((1..=WHOLE_MOST_LETTERS).contains(&letters) && word.chars().all(|character| letter(character) || matches!(character, '-' | '\''))).then_some(word)
}

/// How often each such word is said alone in the subtitles of one language: the beginning of the file OPUS keeps them in, cut anywhere.
fn alone_in(subtitles: &Path, letter: fn(char) -> bool) -> Result<BTreeMap<String, i64>, String> {
    let file = std::fs::File::open(subtitles).map_err(|error| format!("{}: {error}", subtitles.display()))?;
    let mut lines = BufReader::new(MultiGzDecoder::new(file));
    let (mut counts, mut line): (BTreeMap<String, i64>, Vec<u8>) = Default::default();
    // The cut ends the stream in the middle of a line, which is no line of the text.
    while lines.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
        if let Some(word) = said_alone(&String::from_utf8_lossy(&line), letter) {
            *counts.entry(word).or_insert(0) += 1;
        }
        line.clear();
    }
    Ok(at_least(counts, TERM_FREQUENCY_LEAST))
}

/// `build_short`: tokens of two or three Russian letters in the Leipzig word lists unpacked under the directory, and the
/// words of two or three letters that come right after a word of Cyrillic letters on a line of the ru.stackoverflow
/// training messages, every developer-chat question left out (`members`). The words of a line are its runs of letters
/// (`words_of`), digits and signs between them aside, as the head reads the last word of the line before a token (`купил 5
/// шт`); a count under `TERM_FREQUENCY_LEAST` is cut, as in the other tables. What comes after each Russian word is counted
/// on the same lines without the questions of `later` too: the batches of the developer chat made since the heads that read
/// `after_cyrillic` were fitted, whose counts stand as they were. The words said alone are counted in the subtitles of either language
/// (`ru.part.gz` and `en.part.gz` of `subtitles`).
pub fn build_short(leipzig: &Path, messages: &Path, members: &[PathBuf], later: &[PathBuf], subtitles: &Path) -> Result<ShortTable, String> {
    let [alone_cyrillic, alone_latin] = [alone_in(&subtitles.join("ru.part.gz"), russian_letter)?, alone_in(&subtitles.join("en.part.gz"), |character| character.is_ascii_lowercase())?];
    let paths = leipzig_files(leipzig, "-words.txt", true)?;
    let [mut counts, mut small, mut title]: [BTreeMap<String, i64>; 3] = Default::default();
    for path in paths {
        let text = String::from_utf8_lossy(&std::fs::read(&path).map_err(|error| error.to_string())?).into_owned();
        for line in universal_lines(&text) {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < LEIPZIG_WORDS_COLUMNS {
                continue;
            }
            let word = pystr::casefold(parts[1]);
            if SHORT_HEAD_LETTERS.contains(&word.chars().count()) && word.chars().all(russian_letter) {
                let count = parts[2].trim().parse::<i64>().map_err(|_| "a count")?;
                if parts[1] == word {
                    *small.entry(word.clone()).or_insert(0) += count;
                } else if pystr::slice(parts[1], Some(1), None) == pystr::slice(&word, Some(1), None) {
                    *title.entry(word.clone()).or_insert(0) += count;
                }
                *counts.entry(word).or_insert(0) += count;
            }
        }
    }
    let (left_out, left_out_later) = (excluded_questions(members)?, excluded_questions(later)?);
    let mut after: BTreeMap<String, i64> = BTreeMap::new();
    let mut following = Following::default();
    for line in gz_text(&messages.join("so-train.jsonl.gz"))?.lines() {
        let row: QuestionText = ks_text::json::loads(line).map_err(|error| error.to_string())?;
        if left_out.contains(&row.qid) {
            continue;
        }
        let counted = !left_out_later.contains(&row.qid);
        for text_line in row.text.split('\n') {
            let mut previous: Option<String> = None;
            for word in words_of(text_line) {
                let word = pystr::casefold(word);
                let russian = word.chars().all(russian_letter);
                if let Some(previous) = &previous {
                    if short_token(&word) {
                        *after.entry(word.clone()).or_insert(0) += 1;
                    }
                    let latin = word.chars().all(|character| character.is_ascii_lowercase());
                    if counted && (russian || latin) {
                        following.add(previous, latin);
                    }
                }
                previous = russian.then_some(word);
            }
        }
    }
    let [cyrillic, small_cyrillic, title_cyrillic] = [counts, small, title].map(|counts| at_least(counts, TERM_FREQUENCY_LEAST));
    Ok(ShortTable { after_cyrillic: at_least(after, TERM_FREQUENCY_LEAST), alone_cyrillic, alone_latin, cyrillic, latin_follows: following.shares(), small_cyrillic, title_cyrillic })
}

/// A token the upper-case head may be asked about, spelled as written: `UPPER_HEAD_MIN_LETTERS` to `UPPER_HEAD_MAX_LETTERS`
/// letters, all capitals, all Latin or all Cyrillic.
fn capital_token(token: &str) -> bool {
    (UPPER_HEAD_MIN_LETTERS..=UPPER_HEAD_MAX_LETTERS).contains(&token.chars().count())
        && pystr::isalpha(token)
        && pystr::isupper(token)
        && (pystr::isascii(token) || token.chars().all(is_cyrillic_letter))
}

/// The counts of a table at least `minimum`, sorted by token.
fn at_least(counts: BTreeMap<String, i64>, minimum: i64) -> BTreeMap<String, i64> {
    counts.into_iter().filter(|(_, count)| *count >= minimum).collect()
}

/// The capitals table `ks-train capitals` writes (`context-capitals-frequency.json`): each source a section of its own.
#[derive(Serialize, Debug)]
pub struct CapitalsTable {
    pub scope: String,
    pub sources: CapitalsSources,
    pub minimum_count: i64,
    pub web_cyrillic: BTreeMap<String, i64>,
    pub web_latin: BTreeMap<String, i64>,
    pub technical_cyrillic: BTreeMap<String, i64>,
    pub technical_latin: BTreeMap<String, i64>,
    pub iso4217: Vec<String>,
    pub lexicon_capitals: Vec<String>,
    /// How many documents of a large collection hold a token as it is spelled (`DocumentCounts`).
    pub documents: BTreeMap<String, i64>,
}

/// Where each section of the capitals table comes from.
#[derive(Serialize, Debug)]
pub struct CapitalsSources {
    pub documents: DocumentsSource,
    pub web: WebSource,
    pub technical: TechnicalSource,
    pub iso4217: CurrencySource,
    pub lexicon: LexiconSource,
}

/// The collection the documents were counted in: its parts, each with its digest, and what was counted as what.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DocumentsSource {
    pub origin: String,
    pub license: String,
    pub parts_sha256: BTreeMap<String, String>,
    pub documents: i64,
    pub scope: String,
}

/// The counts of a collection too large to be read with the rest, made beforehand: its source and the documents each token was met in, those the table takes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DocumentCounts {
    source: DocumentsSource,
    counts: BTreeMap<String, i64>,
}

/// The Leipzig word lists the web counts are read from, each with its digest.
#[derive(Serialize, Debug)]
pub struct WebSource {
    pub origin: String,
    pub license: String,
    pub word_lists_sha256: BTreeMap<String, String>,
}

/// The training messages of ru.stackoverflow the technical counts are read from.
#[derive(Serialize, Debug)]
pub struct TechnicalSource {
    pub origin: String,
    pub license: String,
    pub file: String,
    pub sha256: String,
    pub questions_left_out: usize,
}

/// The ISO 4217 list the currency codes are read from.
#[derive(Serialize, Debug)]
pub struct CurrencySource {
    pub origin: String,
    pub published: String,
    pub retrieved: String,
    pub sha256: String,
    pub codes: usize,
}

/// The Russian lexicon whose capital forms the table lists.
#[derive(Serialize, Debug)]
pub struct LexiconSource {
    pub file: String,
    pub sha256: String,
}

/// A message of a source as the capitals table reads it: its question and its text.
#[derive(Deserialize)]
struct QuestionText {
    qid: i64,
    text: String,
}

/// A Leipzig sentence as a message: the fields of a message of ru.stackoverflow that `select` reads and writes.
#[derive(Serialize)]
struct SentenceMessage<'a> {
    qid: i64,
    kind: &'a str,
    mix: &'a str,
    text: String,
}

/// What `build_capitals` reads.
pub struct CapitalsRequest<'a> {
    pub root: &'a Path,
    pub leipzig: &'a Path,
    pub messages: &'a Path,
    pub members: &'a [PathBuf],
    pub iso4217: &'a Path,
    /// The digest the list must have: `ISO_4217_LIST_SHA256`.
    pub iso4217_sha256: &'a str,
    /// The counts of a large collection (`DocumentCounts`).
    pub documents: &'a Path,
    pub minimum: i64,
}

/// `capitals`: how often each token of the upper-case head's shape is spelled in capitals in Russian web and news text (the
/// Leipzig word lists, which keep a word's case) and in Russian technical text (the ru.stackoverflow training messages,
/// every developer-chat question left out), Cyrillic and Latin tokens apart, at least `minimum` times; the currency codes
/// of the pinned ISO 4217 list; the forms of two to five letters the Russian lexicon writes in capitals. Each source stays a
/// section of its own.
pub fn build_capitals(request: &CapitalsRequest<'_>) -> Result<CapitalsTable, String> {
    let words = leipzig_files(request.leipzig, "-words.txt", false)?;
    let (mut web_latin, mut web_cyrillic): (BTreeMap<String, i64>, BTreeMap<String, i64>) = Default::default();
    let mut word_files = BTreeMap::new();
    for path in &words {
        let text = String::from_utf8_lossy(&std::fs::read(path).map_err(|error| error.to_string())?).into_owned();
        for line in universal_lines(&text) {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < LEIPZIG_WORDS_COLUMNS || !capital_token(parts[1]) {
                continue;
            }
            let count = parts[2].trim().parse::<i64>().map_err(|_| "a count")?;
            *(if pystr::isascii(parts[1]) { &mut web_latin } else { &mut web_cyrillic }).entry(parts[1].to_owned()).or_insert(0) += count;
        }
        word_files.insert(path.file_name().map_or_default(|name| name.to_string_lossy().into_owned()), checksum(path)?);
    }
    let left_out = excluded_questions(request.members)?;
    let (mut technical_latin, mut technical_cyrillic): (BTreeMap<String, i64>, BTreeMap<String, i64>) = Default::default();
    let so = request.messages.join("so-train.jsonl.gz");
    for line in gz_text(&so)?.lines() {
        let row: QuestionText = ks_text::json::loads(line).map_err(|error| error.to_string())?;
        if left_out.contains(&row.qid) {
            continue;
        }
        for token in pystr::split(&row.text) {
            let core = pystr::strip_chars(token, TERM_EDGE_SIGNS);
            if capital_token(core) {
                *(if pystr::isascii(core) { &mut technical_latin } else { &mut technical_cyrillic }).entry(core.to_owned()).or_insert(0) += 1;
            }
        }
    }
    let list = std::fs::read_to_string(request.iso4217).map_err(|error| error.to_string())?;
    if checksum(request.iso4217)? != request.iso4217_sha256 {
        return Err("the ISO 4217 list differs from the pinned one".to_owned());
    }
    let currencies: BTreeSet<String> = CURRENCY_CODE.captures_iter(&list).map(|captures| captures[1].to_owned()).collect();
    let published = PUBLISHED.captures(&list).map(|captures| captures[1].to_owned()).ok_or("the list names no publication date")?;
    let lexicon_path = request.root.join(LEXICON_PATH);
    let lexicon_text = std::fs::read_to_string(&lexicon_path).map_err(|error| error.to_string())?;
    let lexicon: BTreeSet<String> =
        crate::tools::arpa_unigrams(&lexicon_text).into_iter().filter(|word| capital_token(word) && !pystr::isascii(word)).map(str::to_owned).collect();
    let minimum = request.minimum;
    let documents: DocumentCounts = ks_text::json::loads(std::fs::read(request.documents).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    let scope = format!(
        "How often Russian text spells each token of {UPPER_HEAD_MIN_LETTERS} to {UPPER_HEAD_MAX_LETTERS} letters in capitals, all Latin or all Cyrillic: \
         web_cyrillic and web_latin in the Leipzig word lists of Russian news, web and Wikipedia text, which keep a word's case; technical_cyrillic and \
         technical_latin among the tokens of the ru.stackoverflow training messages, edge signs stripped, every developer-chat question left out. \
         A count under {minimum} is cut: below it a spelling is chance (`ВШМ` 2, `DIV` 4). iso4217: the alphabetic codes of ISO 4217 list one. \
         lexicon_capitals: the forms the Russian lexicon of the intent model writes in capitals. The upper-case head reads each section apart \
         (ks-train capitals). documents: how many documents of a large collection of Russian pages hold a token as it is spelled, which the head \
         that takes conversions back reads."
    );
    Ok(CapitalsTable {
        scope,
        sources: CapitalsSources {
            documents: documents.source,
            web: WebSource { origin: LEIPZIG_ORIGIN.to_owned(), license: LEIPZIG_LICENSE.to_owned(), word_lists_sha256: word_files },
            technical: TechnicalSource {
                origin: "ru.stackoverflow.com via Hugging Face IlyaGusev/ru_stackoverflow@3bfd79e5, the training split of ks-train messages".to_owned(),
                license: "CC BY-SA 4.0 (ru.stackoverflow.com texts: CC BY-SA 2.5, 3.0 or 4.0 by publication date)".to_owned(),
                file: "so-train.jsonl.gz".to_owned(),
                sha256: checksum(&so)?,
                questions_left_out: left_out.len(),
            },
            iso4217: CurrencySource { origin: ISO_4217_LIST_URL.to_owned(), published, retrieved: ISO_4217_RETRIEVED.to_owned(), sha256: request.iso4217_sha256.to_owned(), codes: currencies.len() },
            lexicon: LexiconSource { file: LEXICON_PATH.to_owned(), sha256: checksum(&lexicon_path)? },
        },
        minimum_count: minimum,
        web_cyrillic: at_least(web_cyrillic, minimum),
        web_latin: at_least(web_latin, minimum),
        technical_cyrillic: at_least(technical_cyrillic, minimum),
        technical_latin: at_least(technical_latin, minimum),
        iso4217: currencies.into_iter().collect(),
        lexicon_capitals: lexicon.into_iter().collect(),
        documents: at_least(documents.counts, minimum),
    })
}

/// How the tables of the command are written: sorted, indented, letters as they are.
pub(crate) fn indented_json() -> JsonOptions {
    JsonOptions { ensure_ascii: false, sort_keys: true, indent: Some(Indent::Spaces(2)), ..JsonOptions::default() }
}

/// How many tokens each section of a table `write_capitals` wrote holds.
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
pub struct CapitalsWritten {
    pub web_cyrillic: usize,
    pub web_latin: usize,
    pub technical_cyrillic: usize,
    pub technical_latin: usize,
    pub iso4217: usize,
    pub lexicon_capitals: usize,
    pub documents: usize,
    /// How many words the table of two capitals at a word's start holds.
    pub double_capitals: usize,
}

/// `capitals` of the command: the table `build_capitals` makes, written to `out`, and the words the same word lists write
/// with two capitals at their start on purpose (`build_double_capitals`), written to `double_out`, as the other tables of
/// the command are.
pub fn write_capitals(request: &CapitalsRequest<'_>, out: &Path, double_out: &Path) -> Result<CapitalsWritten, String> {
    let table = build_capitals(request)?;
    let double = build_double_capitals(request.leipzig, request.minimum)?;
    std::fs::write(out, ks_text::json::dumps(&table, &indented_json()) + "\n").map_err(|error| error.to_string())?;
    std::fs::write(double_out, ks_text::json::dumps(&double, &indented_json()) + "\n").map_err(|error| error.to_string())?;
    Ok(CapitalsWritten {
        web_cyrillic: table.web_cyrillic.len(),
        web_latin: table.web_latin.len(),
        technical_cyrillic: table.technical_cyrillic.len(),
        technical_latin: table.technical_latin.len(),
        iso4217: table.iso4217.len(),
        lexicon_capitals: table.lexicon_capitals.len(),
        documents: table.documents.len(),
        double_capitals: double.tokens.len(),
    })
}

/// The table of words Russian text writes with two capitals at their start on purpose (`double-capitals-frequency.json`):
/// the engine keeps such a word as typed where it fixes Shift held one letter too long.
#[derive(Serialize, Debug)]
pub struct DoubleCapitalsTable {
    pub scope: String,
    pub sources: DoubleCapitalsSources,
    pub minimum_count: i64,
    pub tokens: BTreeMap<String, WrittenCounts>,
}

/// Where the words of the table of two capitals are counted.
#[derive(Serialize, Debug)]
pub struct DoubleCapitalsSources {
    pub web: WebSource,
}

/// How often the word lists write a word with two capitals at its start, and with only its first letter a capital.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct WrittenCounts {
    pub written: i64,
    pub capitalised: i64,
}

/// A token of the shape of Shift held one letter too long, spelled as written: `DOUBLE_CAPITALS_MIN_LETTERS` letters or
/// more, all Latin or all Cyrillic, the first `DOUBLE_CAPITALS` of them capitals and the rest lowercase (`ВКонтакте`,
/// `ЧТо`).
fn double_capitals_token(token: &str) -> bool {
    let split = token.char_indices().nth(DOUBLE_CAPITALS).map_or(token.len(), |(index, _)| index);
    let (capitals, rest) = token.split_at(split);
    token.chars().count() >= DOUBLE_CAPITALS_MIN_LETTERS
        && pystr::isalpha(token)
        && (pystr::isascii(token) || token.chars().all(is_cyrillic_letter))
        && pystr::isupper(capitals)
        && pystr::islower(rest)
}

/// `token` with only its first letter a capital: the word Shift held one letter too long would have typed.
fn capitalised_form(token: &str) -> String {
    let (first, rest) = token.split_at(token.chars().next().map_or(0, char::len_utf8));
    format!("{first}{}", pystr::lower(rest))
}

/// Each row of a Leipzig word list, its word and its count as written, handed to `each` in the order of the list.
fn leipzig_rows(path: &Path, each: &mut dyn FnMut(&str, &str) -> Result<(), String>) -> Result<(), String> {
    let text = String::from_utf8_lossy(&std::fs::read(path).map_err(|error| error.to_string())?).into_owned();
    for line in universal_lines(&text) {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() >= LEIPZIG_WORDS_COLUMNS {
            each(parts[1], parts[2])?;
        }
    }
    Ok(())
}

/// A count of a Leipzig word list.
fn leipzig_count(text: &str) -> Result<i64, String> {
    text.trim().parse::<i64>().map_err(|_| "a count".to_owned())
}

/// `capitals`, the second table: the tokens of the shape of Shift held one letter too long (`double_capitals_token`) that
/// the Leipzig word lists unpacked under the directory write at least `minimum` times and at least as often as the same
/// word with only its first letter a capital, each with both counts. Prose writes such a token so on purpose
/// (`ВКонтакте`, `CMake`, `МВт`); a slip is written far less often than the word it slipped from (`ЧТо`, `КАк`). The word
/// lists keep a word's case. The words with one capital are counted in a second reading of the lists: there are millions
/// of them, and only the ones of the tokens found are kept.
pub fn build_double_capitals(leipzig: &Path, minimum: i64) -> Result<DoubleCapitalsTable, String> {
    let paths = leipzig_files(leipzig, "-words.txt", false)?;
    let mut written: BTreeMap<String, i64> = BTreeMap::new();
    let mut word_files = BTreeMap::new();
    for path in &paths {
        leipzig_rows(path, &mut |token, count| {
            if double_capitals_token(token) {
                *written.entry(token.to_owned()).or_insert(0) += leipzig_count(count)?;
            }
            Ok(())
        })?;
        word_files.insert(path.file_name().map_or_default(|name| name.to_string_lossy().into_owned()), checksum(path)?);
    }
    let mut capitalised: BTreeMap<String, i64> = written.keys().map(|token| (capitalised_form(token), 0)).collect();
    for path in &paths {
        leipzig_rows(path, &mut |token, count| {
            if let Some(total) = capitalised.get_mut(token) {
                *total += leipzig_count(count)?;
            }
            Ok(())
        })?;
    }
    let tokens = written
        .into_iter()
        .filter_map(|(token, written)| {
            let capitalised = capitalised.get(&capitalised_form(&token)).copied().unwrap_or_default();
            (written >= minimum && written >= capitalised).then_some((token, WrittenCounts { written, capitalised }))
        })
        .collect();
    let scope = format!(
        "Tokens of {DOUBLE_CAPITALS_MIN_LETTERS} letters or more, all Latin or all Cyrillic, written with {DOUBLE_CAPITALS} capitals at their start and \
         lowercase letters after them, that the Leipzig word lists of Russian news, web and Wikipedia text, which keep a word's case, write at least \
         {minimum} times and at least as often as the same word with only its first letter a capital: written counts the token as it stands, \
         capitalised the word with one capital. Russian text writes such a token so on purpose (`ВКонтакте`, `CMake`, units as `МВт`); Shift held one \
         letter too long writes a word far less often so than with one capital (`ЧТо`, `КАк`), and such a word is not here. The engine keeps a word \
         of the table as typed where it fixes the case of one typed with Shift held one letter too long (ks-train capitals)."
    );
    Ok(DoubleCapitalsTable {
        scope,
        sources: DoubleCapitalsSources { web: WebSource { origin: LEIPZIG_ORIGIN.to_owned(), license: LEIPZIG_LICENSE.to_owned(), word_lists_sha256: word_files } },
        minimum_count: minimum,
        tokens,
    })
}

/// The sentences of the Leipzig corpora unpacked under the directory, as messages: a typeable sentence of `MIN_TOKENS` to
/// `MAX_TOKENS` tokens with Cyrillic, its question the corpus's place in their sorted list times `LEIPZIG_QUESTION_STRIDE`
/// plus its number, each handed to `each` as it is read, as a line of JSON like a line of the messages' files.
fn leipzig_messages(leipzig: &Path, each: &mut dyn FnMut(&str) -> Result<(), String>) -> Result<(), String> {
    for (corpus, path) in (0_i64..).zip(leipzig_files(leipzig, "-sentences.txt", false)?) {
        let reader = BufReader::new(std::fs::File::open(&path).map_err(|error| format!("{}: {error}", path.display()))?);
        for line in reader.lines() {
            let line = line.map_err(|error| error.to_string())?;
            let Some((number, text)) = line.split_once('\t') else { continue };
            let Ok(number) = number.parse::<i64>() else { continue };
            let translated = typeable(text);
            let tokens = pystr::split(&translated);
            if !(MIN_TOKENS..=MAX_TOKENS).contains(&tokens.len()) || !typeable_tokens(&tokens) || !tokens.iter().any(|token| has_cyrillic(token)) {
                continue;
            }
            let message = SentenceMessage { qid: corpus * LEIPZIG_QUESTION_STRIDE + number, kind: LEIPZIG_KIND, mix: mix_of(&tokens), text: tokens.join(" ") };
            each(&ks_text::json::dumps(&message, &JsonOptions { ensure_ascii: false, ..JsonOptions::default() }))?;
        }
    }
    Ok(())
}

/// `build_sources`: whose text the captured files hold, written next to the manifest for attribution.
pub fn build_sources(manifest: &Path, messages: &Path, tatoeba: &Path) -> Result<Value, String> {
    let payload = read_json(manifest)?;
    let (mut questions, mut sentences): (BTreeSet<i64>, BTreeSet<i64>) = Default::default();
    let mut treebank: BTreeSet<String> = BTreeSet::new();
    for source in payload["sources"].as_array().ok_or("sources")? {
        let recipe = &source["recipe"];
        let name = recipe["messages"].as_str().ok_or("a recipe's messages")?;
        let file = messages.join(name);
        let code = recipe.get("code").and_then(Value::as_str).filter(|code| !code.is_empty()).map(|code| messages.join(code));
        let chosen = jobs_recipe_messages(&file, recipe)?;
        let (above, code_lines) = recipe_lines_above(&file, recipe, code.as_deref())?;
        let mut ids: HashSet<i64> = chosen.iter().map(|entry| entry.1).collect();
        let mut lines: HashSet<usize> = HashSet::new();
        for (index, (text, _)) in chosen.iter().enumerate() {
            match recipe_previous_line(recipe, text, index, chosen.len(), code_lines, above.len()) {
                Some(("code", line)) => {
                    lines.insert(line);
                }
                Some(("above", line)) => {
                    ids.insert(above[line].1);
                }
                _ => {}
            }
        }
        if let (false, Some(code)) = (lines.is_empty(), &code) {
            let path = code.with_file_name(code.file_name().map_or_default(|name| name.to_string_lossy().replace(".txt.gz", ".qids.txt.gz")));
            for (number, line) in gz_text(&path)?.lines().enumerate() {
                if lines.contains(&number) {
                    questions.insert(line.parse().map_err(|_| "a question")?);
                }
            }
        }
        if name.starts_with("taiga") {
            let mut names = HashMap::new();
            for line in gz_text(&file)?.lines() {
                let row: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
                names.insert(row["qid"].as_i64().ok_or("a sentence")?, row["sid"].as_str().unwrap_or("").to_owned());
            }
            treebank.extend(ids.iter().filter_map(|number| names.get(number).cloned()));
        } else if name.starts_with("tatoeba") {
            sentences.extend(ids);
        } else {
            questions.extend(ids);
        }
    }
    let mut authors: BTreeMap<i64, String> = BTreeMap::new();
    for language in ["rus", "eng"] {
        for line in universal_lines(&bz2_text(&tatoeba.join(format!("{language}_sentences_detailed.tsv.bz2")))?) {
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() > TATOEBA_AUTHOR_COLUMN {
                let number: i64 = fields[0].parse().map_err(|_| "a sentence id")?;
                if sentences.contains(&number) {
                    authors.insert(number, fields[TATOEBA_AUTHOR_COLUMN].to_owned());
                }
            }
        }
    }
    if authors.len() != sentences.len() {
        return Err("a typed sentence is missing from the detailed export".to_owned());
    }
    let folder = manifest.parent().ok_or("a manifest outside a folder")?;
    let write = |name: &str, bytes: &[u8]| std::fs::write(folder.join(name), bytes).map_err(|error| error.to_string());
    let mut text = "# ru.stackoverflow.com questions whose messages or code lines the captured files hold;\n# https://ru.stackoverflow.com/questions/<id> names the authors of the question, its answers and comments.\n".to_owned();
    for question in &questions {
        text.push_str(&format!("{question}\n"));
    }
    write("so-questions.txt", text.as_bytes())?;
    let mut text = "# Tatoeba sentences the captured files hold and their authors (\\N: no owner);\n# https://tatoeba.org/sentences/show/<id>\n".to_owned();
    for (sentence, author) in &authors {
        text.push_str(&format!("{sentence}\t{author}\n"));
    }
    let mut encoder = xz2::write::XzEncoder::new(Vec::new(), XZ_PRESET);
    encoder.write_all(text.as_bytes()).map_err(|error| error.to_string())?;
    write("tatoeba-authors.tsv.xz", &encoder.finish().map_err(|error| error.to_string())?)?;
    if !treebank.is_empty() {
        let mut text = "# UD Russian-Taiga r2.18 sentences the captured files hold, by `sent_id`;\n# https://github.com/UniversalDependencies/UD_Russian-Taiga names their sources.\n".to_owned();
        for name in &treebank {
            text.push_str(&format!("{name}\n"));
        }
        write("taiga-sentences.txt", text.as_bytes())?;
    }
    let unique: HashSet<&String> = authors.values().collect();
    Ok(json!({"questions": questions.len(), "sentences": sentences.len(), "authors": unique.len(), "taiga": treebank.len()}))
}

/// `cyrillic` of the class predicates: `"а" <= char.casefold() <= "я" or char.casefold() == "ё"`.
fn cyrillic(character: char) -> bool {
    let folded = pystr::casefold(&text_of(character));
    ("а"..="я").contains(&folded.as_str()) || folded == "ё"
}

fn latin_letter(character: char) -> bool {
    let lowered = pystr::lower(&text_of(character));
    ("a"..="z").contains(&lowered.as_str())
}

fn is_alpha(character: char) -> bool {
    pystr::isalpha(&text_of(character))
}

fn trusted_letter(text: &str) -> bool {
    TRUSTED_SINGLE_LETTER_WORDS.contains(&pystr::casefold(text).as_str())
}

fn variable_token(previous: &str, token: &str) -> bool {
    let core = pystr::rstrip_chars(token, TRAILING_SIGNS);
    if core.chars().count() != 1 || !pystr::isalpha(core) || previous.is_empty() || !previous.chars().all(cyrillic) {
        return false;
    }
    pystr::isascii(core) || (core.chars().all(cyrillic) && !trusted_letter(core))
}

fn translate(text: &str, source: &str, target: &str) -> String {
    pair().translate(text, source, target).expect("known layouts")
}

fn cyrletter_latin_token(previous: &str, token: &str) -> bool {
    let core = pystr::rstrip_chars(token, TRAILING_SIGNS);
    variable_token(previous, token) && pystr::isascii(core) && trusted_letter(&translate(core, "us", "ru"))
}

/// A word of one letter after a Latin word that the files of `letter-frames` hold none of: with a sign after it (`int a,`)
/// or after a letter alone (`x, y и z`).
fn listed_letter_token(previous: &str, token: &str) -> bool {
    let core = pystr::rstrip_chars(token, TRAILING_SIGNS);
    core.chars().count() == 1 && pystr::isalpha(core) && is_ascii_word(previous) && (core.len() < token.len() || letter_list(previous) != "none")
}

fn letter_latin_token(previous: &str, token: &str) -> bool {
    listed_letter_token(previous, token) && is_ascii_word(token)
}

fn letter_russian_token(previous: &str, token: &str) -> bool {
    listed_letter_token(previous, token) && trusted_letter(pystr::rstrip_chars(token, TRAILING_SIGNS))
}

/// A Russian word of two letters after a Latin word whose second key is a sign of the Latin layout (`их` is `b[`, `об` is `j,`):
/// the engine asks the head about its first letter, with the sign after it.
fn letter_sign_token(previous: &str, token: &str) -> bool {
    let core = pystr::casefold(pystr::rstrip_chars(token, TRAILING_SIGNS));
    let mut letters = core.chars();
    let (Some(first), Some(second), None) = (letters.next(), letters.next(), letters.next()) else { return false };
    is_ascii_word(previous) && cyrillic(first) && !RUSSIAN_SIGN_LETTERS.contains(first) && RUSSIAN_SIGN_LETTERS.contains(second)
}

fn dash_token(_previous: &str, token: &str) -> bool {
    DASH_TOKEN.is_match(pystr::rstrip_chars(token, TRAILING_SIGNS))
}

fn russian_word(text: &str) -> bool {
    text.chars().any(cyrillic) && !text.chars().any(latin_letter)
}

fn digit_dot_token(previous: &str, token: &str) -> bool {
    russian_word(previous) && DIGIT_DOT_TOKEN.is_match(token)
}

fn digit_letter_token(previous: &str, token: &str) -> bool {
    russian_word(previous) && DIGIT_LETTER_TOKEN.is_match(&pystr::casefold(pystr::rstrip_chars(token, TRAILING_SIGNS)))
}

fn dotted_token(_previous: &str, token: &str) -> bool {
    let core = pystr::rstrip_chars(pystr::lstrip_chars(token, "("), ",;:)!?");
    if pystr::isascii(core) {
        return dotted_question(core, &translate(core, "us", "ru").replace('/', ".").replace('?', ","));
    }
    dotted_question(&translate(&core.replace('.', "/").replace(',', "?"), "ru", "us"), core)
}

fn latin_dotted_token(previous: &str, token: &str) -> bool {
    pystr::isascii(token) && dotted_token(previous, token)
}

fn russian_dotted_token(previous: &str, token: &str) -> bool {
    !pystr::isascii(token) && dotted_token(previous, token)
}

/// A token of the letters-and-digits head's class: letters and digits in both readings, a Cyrillic one also once a last
/// letter whose key is a sign in the English layout is set aside as the engine sets it aside (`5гб` is asked as `5г` with
/// the `,` of `5u,` after it), so that Russian units on `б` and `ю` are typed and asked as the engine asks them.
fn alnum_token(_previous: &str, token: &str) -> bool {
    let core = pystr::strip_chars(token, ALNUM_EDGE_SIGNS);
    let other = if pystr::isascii(core) { translate(core, "us", "ru") } else { translate(core, "ru", "us") };
    let (asked, read) = if pystr::isascii(core) { (core, other.as_str()) } else { without_trailing_sign(core, &other) };
    core.chars().count() <= ALNUM_HEAD_MAX_CHARACTERS && letters_and_digits(asked) && letters_and_digits(read)
}

fn latin_alnum_token(previous: &str, token: &str) -> bool {
    pystr::isascii(pystr::strip_chars(token, ALNUM_EDGE_SIGNS)) && alnum_token(previous, token)
}

fn russian_alnum_token(previous: &str, token: &str) -> bool {
    !pystr::isascii(pystr::strip_chars(token, ALNUM_EDGE_SIGNS)) && alnum_token(previous, token)
}

/// A name with a hyphen before its number or words with a slash between them, once its edge signs are stripped
/// (`serial_token`), in Latin letters: `utf-8`.
fn serial_latin_token(_previous: &str, token: &str) -> bool {
    let core = pystr::strip_chars(token, TERM_EDGE_SIGNS);
    pystr::isascii(core) && serial_token(core)
}

/// The same in Russian letters: `С-300`, `км/ч`.
fn serial_russian_token(_previous: &str, token: &str) -> bool {
    let core = pystr::strip_chars(token, TERM_EDGE_SIGNS);
    !pystr::isascii(core) && serial_token(core)
}

/// A token of the upper-case head's shape (`capital_token`) once its edge signs are stripped, opening the message or after a
/// word of Cyrillic letters: `USD` in `курс USD`, `США` in `в США`, `ФСБ` (`AC<`).
fn capitals_token(previous: &str, token: &str) -> bool {
    capital_token(pystr::strip_chars(token, TERM_EDGE_SIGNS)) && (previous.is_empty() || (has_cyrillic(previous) && !has_latin(previous)))
}

/// A token of the clipped-word head's shape once its edge signs are stripped (`clipped_shape`), right after a word of Cyrillic
/// letters or a number: typed in Russian letters (`5 шт`), or the Latin word of the same keys (`слово in`).
fn clipped_token(previous: &str, token: &str, latin: bool, tables: &TermTables) -> bool {
    let core = pystr::strip_chars(token, TERM_EDGE_SIGNS);
    if pystr::isascii(core) != latin || has_latin(previous) || !previous.chars().any(char::is_alphanumeric) {
        return false;
    }
    let other = crate::physical::translated(core, i64::from(!latin)).unwrap_or_default();
    let (russian, keys) = if latin { (other.as_str(), core) } else { (core, other.as_str()) };
    !(latin && pystr::isupper(core)) && clipped_shape(russian, keys, tables).unwrap_or(false)
}

/// The tokens of a text of one of the classes `clipped-russian` and `clipped-latin` (`clipped_token`), without their edge signs.
fn clipped_tokens<'t>(text: &'t str, latin: bool, tables: &TermTables) -> Vec<&'t str> {
    pystr::split(text).windows(2).filter(|pair| clipped_token(pair[0], pair[1], latin, tables)).map(|pair| pystr::strip_chars(pair[1], TERM_EDGE_SIGNS)).collect()
}

fn opening_short(text: &str) -> bool {
    pystr::split(text).first().is_some_and(|first| pystr::isalpha(first) && first.chars().count() <= OPENING_SHORT_MAX_LETTERS)
}

fn resumes(text: &str) -> bool {
    let tokens = pystr::split(text);
    if tokens.len() < 3 {
        return false;
    }
    for index in 1..tokens.len() - 1 {
        let token = tokens[index];
        let word = if token.chars().next().is_some_and(|first| RESUME_LEADING_SIGNS.contains(first)) { pystr::slice(token, Some(1), None) } else { token };
        if pystr::isalpha(word) && word.chars().count() <= OPENING_SHORT_MAX_LETTERS && tokens[index + 1].chars().any(cyrillic) {
            let before = tokens[..index].join(" ");
            if before.chars().rfind(|character| is_alpha(*character)).is_some_and(|last| last.is_ascii()) {
                return true;
            }
        }
    }
    false
}

fn letter_slippable(text: &str) -> bool {
    let tokens = pystr::split(text);
    tokens.windows(2).any(|pair| trusted_letter(pair[1]) && pair[0].chars().any(cyrillic) && !pair[0].chars().any(latin_letter))
}

fn quote_opener(text: &str) -> bool {
    pystr::split(text).first().is_some_and(|first| {
        let mut characters = first.chars();
        characters.next() == Some('"') && characters.next().is_some_and(cyrillic)
    })
}

fn slippable(text: &str) -> bool {
    pystr::split(text).windows(2).any(|pair| pair[0].chars().filter(|character| is_alpha(*character)).all(cyrillic) && pair[0].chars().any(cyrillic) && pair[1].chars().any(cyrillic) && !pair[1].chars().any(latin_letter))
}

fn reads_alike(token: &str) -> bool {
    token.chars().all(|character| pystr::isdigit(&text_of(character)) || LAYOUT_ALIKE_SIGNS.contains(character))
}

fn formula(text: &str) -> bool {
    let tokens = pystr::split(text);
    (0..tokens.len().saturating_sub(1)).any(|index| {
        let previous = if index == 0 { "" } else { tokens[index - 1] };
        tokens[index].chars().count() == 1 && variable_token(previous, tokens[index]) && reads_alike(tokens[index + 1]) && sign_token_asked(tokens[index + 1])
    })
}

type TokenClass = fn(&str, &str) -> bool;

fn message_class(name: &str) -> Option<fn(&str) -> bool> {
    Some(match name {
        "opening-short" => opening_short,
        "slippable" => slippable,
        "formula" => formula,
        "resume" => resumes,
        "cyrletter-russian" => letter_slippable,
        "quote-opener" => quote_opener,
        _ => return None,
    })
}

fn token_class(name: &str) -> Option<TokenClass> {
    Some(match name {
        "variable" => variable_token,
        "dotted" => dotted_token,
        "dotted-latin" => latin_dotted_token,
        "dotted-russian" => russian_dotted_token,
        "alnum-latin" | "alnum-apart-latin" => latin_alnum_token,
        "alnum-russian" | "alnum-apart-russian" => russian_alnum_token,
        "cyrletter-latin" => cyrletter_latin_token,
        "letter-latin" => letter_latin_token,
        "letter-russian" => letter_russian_token,
        "letter-sign" => letter_sign_token,
        "dash" => dash_token,
        "digitdot" => digit_dot_token,
        "digitdot-letter" => digit_letter_token,
        "capitals" => capitals_token,
        "serial-latin" => serial_latin_token,
        "serial-russian" => serial_russian_token,
        _ => return None,
    })
}

/// A class of the common-reading head's messages: `holds_common` or `opens_with_common`.
type CommonClass = fn(&str, &CommonReadings<'_>) -> bool;

fn holds(text: &str, class: TokenClass) -> bool {
    let tokens = pystr::split(text);
    tokens.iter().enumerate().any(|(index, token)| class(if index == 0 { "" } else { tokens[index - 1] }, token))
}

/// What the classes `common` and `common-opening` of `select` read: the packaged count tables and whether the Russian
/// lexicon knows a word.
pub struct CommonReadings<'a> {
    pub tables: &'a TermTables,
    pub known: &'a dyn Fn(&str) -> bool,
}

/// Whether a token's Cyrillic reading (the token itself, or the keys of a Latin one in the Russian layout) is of the
/// common-reading head's shape after the text before it (`common_shape`) and no word the Russian lexicon knows, which the
/// head leaves to the frozen model.
fn common_token(token: &str, before: &str, readings: &CommonReadings<'_>) -> bool {
    let core = pystr::strip_chars(token, TERM_EDGE_SIGNS);
    let cyrillic = if pystr::isascii(core) { crate::physical::translated(core, 0).unwrap_or_default() } else { core.to_owned() };
    !(readings.known)(&pystr::casefold(&cyrillic)) && common_shape(&cyrillic, before, "space", readings.tables).unwrap_or(false)
}

/// A token of the class after another word of the message (`common_token`): `ру` in `майл ру`, `he` in `and he`, not
/// `вы` in `а вы`.
fn holds_common(text: &str, readings: &CommonReadings<'_>) -> bool {
    let tokens = pystr::split(text);
    tokens.iter().enumerate().skip(1).any(|(index, token)| common_token(token, tokens[index - 1], readings))
}

/// The class `common-opening`: a message that opens with a token of the class (`common_token`), `Ой, всё` or `Тс прав`,
/// which a capture types first on a line under a line of text (prefix_rate 1): the shape asks only for a letter before
/// the token, and `OPENING_LINE_ABOVE` stands for that line.
fn opens_with_common(text: &str, readings: &CommonReadings<'_>) -> bool {
    pystr::split(text).first().is_some_and(|token| common_token(token, OPENING_LINE_ABOVE, readings))
}

fn capture_split(question: i64, development_share: f64) -> &'static str {
    let digest = hex_digest(&format!("capture-split:{question}"));
    let draw = u64::from_str_radix(digest.get(..CHOICE_HEX_DIGITS).unwrap_or_default(), 16).expect("a digest").to::<f64>() / 16_f64.powi(CHOICE_HEX_DIGITS.to::<i32>());
    if draw < development_share { "dev" } else { "train" }
}

fn listed_ids(path: &Path) -> Result<HashSet<i64>, String> {
    let mut text = String::new();
    xz2::read::XzDecoder::new(std::fs::File::open(path).map_err(|error| error.to_string())?).read_to_string(&mut text).map_err(|error| error.to_string())?;
    Ok(text.lines().filter(|line| line.starts_with(|first: char| pystr::isdigit(&text_of(first)))).filter_map(|line| line.split('\t').next()?.parse().ok()).collect())
}

pub struct SelectRequest<'a> {
    pub messages: &'a Path,
    /// The Leipzig corpora to read sentences from in place of `messages` (`leipzig_messages`).
    pub leipzig: Option<&'a Path>,
    pub members: &'a [PathBuf],
    pub name: &'a str,
    pub development_share: f64,
    pub out: &'a Path,
    pub prefix: &'a str,
    pub only: Option<&'a Path>,
    /// What the classes `common` and `common-opening` read (`holds_common`, `opens_with_common`).
    pub common: Option<&'a CommonReadings<'a>>,
}

/// `select`: the messages of a class, in two files by question.
pub fn select(request: &SelectRequest<'_>) -> Result<Value, String> {
    let (message, token) = (message_class(request.name), token_class(request.name));
    let class: Option<CommonClass> = match request.name {
        "common" => Some(holds_common),
        "common-opening" => Some(opens_with_common),
        CLIPPED_RUSSIAN_CLASS => Some(|text, readings| !clipped_tokens(text, false, readings.tables).is_empty()),
        CLIPPED_LATIN_CLASS => Some(|text, readings| !clipped_tokens(text, true, readings.tables).is_empty()),
        _ => None,
    };
    let common = request.common.zip(class);
    if message.is_none() && token.is_none() && common.is_none() {
        return Err(format!("unknown class: {}", request.name));
    }
    let other = match request.name {
        "dotted-russian" => token_class("dotted-latin"),
        "alnum-russian" | "alnum-apart-russian" => token_class("alnum-latin"),
        _ => None,
    };
    let apart = match (request.name, request.leipzig) {
        ("alnum-apart-latin" | "alnum-apart-russian", Some(leipzig)) => {
            let mut apart = Apart::default();
            leipzig_messages(leipzig, &mut |line| {
                let row: QuestionText = ks_text::json::loads(line).map_err(|error| error.to_string())?;
                apart.add(&row.text);
                Ok(())
            })?;
            Some(apart)
        }
        ("alnum-apart-latin" | "alnum-apart-russian", None) => return Err(format!("{} reads the Leipzig corpora", request.name)),
        _ => None,
    };
    let left_out = excluded_questions(request.members)?;
    let allowed = request.only.map(listed_ids).transpose()?;
    std::fs::create_dir_all(request.out).map_err(|error| error.to_string())?;
    let name_of = |split: &str| format!("{}-{}-{split}.jsonl.gz", request.prefix, request.name);
    let mut handles: HashMap<&str, GzWriter> = ["train", "dev"].iter().map(|split| Ok((*split, GzWriter::create(&request.out.join(name_of(split)))?))).collect::<Result<_, String>>()?;
    let (mut train, mut dev, mut dropped) = (0, 0, 0);
    let mut take = |line: &str| -> Result<(), String> {
        let mut row: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
        if let Some(apart) = &apart {
            let Some(joined) = row["text"].as_str().and_then(|text| apart.joined(text)) else { return Ok(()) };
            row["text"] = joined.into();
        }
        let text = row["text"].as_str().ok_or("a text")?;
        if message.is_some_and(|class| !class(text)) || token.is_some_and(|class| !holds(text, class)) || other.is_some_and(|class| holds(text, class)) || common.is_some_and(|(readings, class)| !class(text, readings)) {
            return Ok(());
        }
        let question = row["qid"].as_i64().ok_or("a question")?;
        if allowed.as_ref().is_some_and(|ids| !ids.contains(&question)) {
            return Ok(());
        }
        if left_out.contains(&question) {
            dropped += 1;
            return Ok(());
        }
        let split = capture_split(question, request.development_share);
        handles.get_mut(split).expect("a split").line(&row_line(&row))?;
        if split == "dev" {
            dev += 1;
        } else {
            train += 1;
        }
        Ok(())
    };
    match request.leipzig {
        Some(leipzig) => leipzig_messages(leipzig, &mut take)?,
        None => {
            for line in gz_text(request.messages)?.lines() {
                take(line)?;
            }
        }
    }
    for (_, writer) in handles {
        writer.close()?;
    }
    Ok(json!({"class": request.name, "messages": {"train": train, "dev": dev, "left_out": dropped}, "files": {"train": name_of("train"), "dev": name_of("dev")}, "excluded_questions": left_out.len()}))
}

fn text_key(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// The tokens of a message that `spread` counts, for the classes it knows.
type SpreadTokens<'a> = &'a dyn Fn(&str) -> HashSet<String>;

/// The tokens in capitals of a message (`select --class capitals`).
fn capitals_of(text: &str) -> HashSet<String> {
    pystr::split(text).into_iter().map(|word| pystr::strip_chars(word, SPREAD_EDGE_SIGNS)).filter(|word| capital_token(word)).map(str::to_owned).collect()
}

/// What `spread` did: the messages it read, those it took, the tokens they hold and the most messages a token was let into.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Spread {
    pub messages: usize,
    pub taken: usize,
    pub tokens: usize,
    pub most: usize,
}

/// `spread`: of messages with a token of a class of `select`, one in capitals or a clipped word, in the order of their digests, those with one
/// met in fewer than `most` of the messages taken before. Sentences of news write `США` a thousand times as often as a rare
/// abbreviation; a capture of the first of them taught the upper-case head the few common ones.
pub fn spread(messages: &Path, most: usize, out: &Path, tokens_of: SpreadTokens<'_>) -> Result<Spread, String> {
    let text = gz_text(messages)?;
    let mut rows: Vec<(String, &str, HashSet<String>)> = Vec::new();
    for line in text.lines() {
        let row: QuestionText = ks_text::json::loads(line).map_err(|error| error.to_string())?;
        rows.push((text_key(&row.text), line, tokens_of(&row.text)));
    }
    rows.sort_by(|one, other| (&one.0, one.1).cmp(&(&other.0, other.1)));
    let mut met: HashMap<String, usize> = HashMap::new();
    let mut writer = GzWriter::create(out)?;
    let mut taken = 0;
    for (_, line, tokens) in &rows {
        if !tokens.iter().any(|token| met.get(token).copied().unwrap_or(0) < most) {
            continue;
        }
        for token in tokens {
            *met.entry(token.clone()).or_default() += 1;
        }
        writer.line(line)?;
        taken += 1;
    }
    writer.close()?;
    Ok(Spread { messages: rows.len(), taken, tokens: met.len(), most })
}

fn code_like(token: &str) -> bool {
    token.chars().any(|character| DEVCHAT_CODE_SIGNS.contains(character)) || SIGN_RUN.find_iter(token).any(|run| run.as_str().chars().any(|character| !DEVCHAT_PROSE_SIGNS.contains(character)))
}

fn lookalike(tokens: &[&str]) -> bool {
    for (index, token) in tokens.iter().enumerate() {
        let neighbours: Vec<&str> = [index.checked_sub(1).map(|at| tokens[at]), tokens.get(index + 1).copied()].into_iter().flatten().collect();
        if matches!(*token, "c" | "C") && neighbours.iter().all(|word| has_cyrillic(word)) {
            return true;
        }
        if matches!(*token, "с" | "С") && neighbours.iter().all(|word| has_latin(word) && !has_cyrillic(word)) {
            return true;
        }
    }
    false
}

fn messages_of(text: &str) -> Vec<String> {
    post_messages(&TAG.replace_all(text, " ")).into_iter().map(|tokens| tokens.join(" ")).collect()
}

fn devchat_split(question: i64) -> &'static str {
    let digest = hex_digest(&format!("{DEVCHAT_NAMESPACE}:{question}"));
    if u64::from_str_radix(digest.get(..8).unwrap_or_default(), 16).expect("a digest").is_multiple_of(2) { "dev" } else { "test" }
}

fn content_checksum(path: &Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    MultiGzDecoder::new(std::fs::File::open(path).map_err(|error| error.to_string())?).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    Ok(hex(&Sha256::digest(&bytes)))
}

/// `build_devchat_messages`: messages of fresh comments, by the question they discuss; a members file beside each split.
pub fn build_devchat(root: &Path, comments: &Path, dump: &Path, out: &Path, earlier_files: &[PathBuf]) -> Result<Value, String> {
    let pinned = read_json(&root.join("model/context_v3/devchat-test-batches.json"))?["dump_sha256"].as_str().unwrap_or("").to_owned();
    if checksum(dump)? != pinned {
        return Err("the 2023 dump differs from the pinned one".to_owned());
    }
    let mut known: HashSet<String> = HashSet::new();
    zstd_lines(dump, |record| {
        let mut add = |text: &str| known.extend(messages_of(text).iter().map(|message| text_key(message)));
        add(or_empty(record, "text_markdown"));
        for answer in list(record, "answers") {
            add(or_empty(answer, "text_markdown"));
        }
        for comment in list(record, "comments") {
            add(or_empty(comment, "text"));
        }
        for answer in list(record, "answers") {
            for comment in list(answer, "comments") {
                add(or_empty(comment, "text"));
            }
        }
        Ok(())
    })?;
    let posts = comments.join("posts/question-of-post.json");
    let question_of: HashMap<i64, i64> = read_json(&posts)?.as_object().ok_or("posts")?.iter().filter_map(|(post, question)| Some((post.parse().ok()?, question.as_i64()?))).collect();
    let mut files: Vec<PathBuf> = std::fs::read_dir(comments).map_err(|error| error.to_string())?.flatten().map(|entry| entry.path()).filter(|path| {
        let name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        name.starts_with("comments-") && name.ends_with(".json.gz")
    }).collect();
    files.sort();
    let mut earlier: HashSet<String> = HashSet::new();
    for path in earlier_files {
        for line in gz_text(path)?.lines() {
            let row: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
            earlier.insert(row["text"].as_str().unwrap_or("").to_owned());
        }
    }
    std::fs::create_dir_all(out).map_err(|error| error.to_string())?;
    let mut handles: HashMap<(&str, &str), GzWriter> = HashMap::new();
    for split in ["dev", "test"] {
        for kind in ["messages", "members"] {
            handles.insert((split, kind), GzWriter::create(&out.join(format!("devchat-{split}.{kind}.jsonl.gz")))?);
        }
    }
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    for path in &files {
        let batch: Value = serde_json::from_str(&gz_text(path)?).map_err(|error| error.to_string())?;
        for comment in batch.as_array().ok_or("comments")? {
            let post = match &comment["post_id"] {
                Value::String(text) => text.parse().map_err(|_| "a post")?,
                value @ (Value::Null | Value::Bool(_) | Value::Number(_) | Value::Array(_) |
Value::Object(_)) => value.as_i64().ok_or("a post")?,
            };
            let question = question_of.get(&post).copied().unwrap_or(post);
            for text in messages_of(or_empty(comment, "body")) {
                if !seen.insert(text.clone()) {
                    continue;
                }
                let tokens = pystr::split(&text);
                let key = text_key(&text);
                let reason = if tokens.iter().any(|token| code_like(token)) {
                    Some("code")
                } else if known.contains(&key) {
                    Some("dump")
                } else if earlier.contains(&key) {
                    Some("earlier")
                } else if lookalike(&tokens) {
                    Some("lookalike")
                } else {
                    None
                };
                if let Some(reason) = reason {
                    count_up(&mut counts, format!("dropped:{reason}"));
                    continue;
                }
                let split = devchat_split(question);
                let mix = mix_of(&tokens);
                handles.get_mut(&(split, "messages")).expect("a file").line(&row_line(&json!({"qid": question, "kind": "comment", "mix": mix, "text": text})))?;
                handles.get_mut(&(split, "members")).expect("a file").line(&json_dumps(&json!({"text": key, "question": question, "mix": mix}), &JsonOptions::default()))?;
                count_up(&mut counts, format!("{split}:{mix}"));
            }
        }
    }
    for (_, writer) in handles {
        writer.close()?;
    }
    let mut written: Vec<PathBuf> = std::fs::read_dir(out).map_err(|error| error.to_string())?.flatten().map(|entry| entry.path()).filter(|path| {
        let name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        name.starts_with("devchat-") && name.ends_with(".jsonl.gz")
    }).collect();
    written.sort();
    let hashes = |paths: &[PathBuf], hash: &dyn Fn(&Path) -> Result<String, String>| -> Result<Map<String, Value>, String> {
        paths.iter().map(|path| Ok((path.file_name().map_or_default(|name| name.to_string_lossy().into_owned()), Value::String(hash(path)?)))).collect()
    };
    let receipt = json!({"namespace": DEVCHAT_NAMESPACE, "split": "by question", "counts": counts, "content_sha256": hashes(&written, &content_checksum)?, "comments_sha256": hashes(&files, &checksum)?,
        "posts_sha256": checksum(&posts)?, "dump_sha256": pinned, "builder_sha256": checksum(&root.join("crates/ks-train/src/messages.rs"))?, "earlier_members_sha256": hashes(earlier_files, &content_checksum)?});
    std::fs::write(out.join("receipt.json"), json_dumps(&receipt, &JsonOptions { indent: Some(Indent::Spaces(1)), ..JsonOptions::default() }) + "\n").map_err(|error| error.to_string())?;
    Ok(json!(counts))
}

const LETTER_RARE_TERM_MAX_COUNT: u64 = 50;
const LETTER_BEFORE_WINDOW_CHARS: usize = 512;
// Operator/opening code signs (excluding closing brackets and `_` inside snake_case identifiers) that mark
// a genuinely code-embedded lowercase ASCII variable when not followed by Cyrillic prose.
const LETTER_CODE_OPERATOR_SIGNS: &str = "=<>+*/([{^%";
const LETTER_DEV_HOLDOUT_PREFIX: &str = "letter-dev-holdout:";
const LETTER_MANIFEST_COLUMNS: [&str; 22] = [
    "count", "original", "alternative", "source_group", "trigger", "baseline_convert", "source_known", "target_known", "score_delta", "literal_tail", "boundary_text",
    "after_origin", "before_origin", "source_typo", "target_typo", "source_opening", "target_opening", "inside", "before", "after", "role", "label",
];
const LETTER_SO_ORIGIN: &str = "ru.stackoverflow.com questions, answers and comments (so-train / so-dev of research-2026-09-29, every developer-chat question left out; dev split takes the half whose letter-dev-holdout SHA-256 begins with 0..7)";
pub(crate) const LETTER_SO_LICENSE: &str = "CC BY-SA 4.0 (ru.stackoverflow.com texts: CC BY-SA 2.5, 3.0 or 4.0 by publication date)";
const LETTER_CODE_ORIGIN: &str = "ru.stackoverflow.com fenced code blocks (code-train / code-dev of research-2026-09-29)";
const LETTER_RU_STRATA: [&str; 13] = [
    "ver_next_lat",
    "ver_next_ru",
    "lat_ver_lat",
    "rare_next_lat",
    "rare_next_ru",
    "oov_next_lat",
    "freq_next_lat",
    "start_next_lat",
    "start_next_ru",
    "freq_next_ru",
    "upper_end_ru",
    "upper_mid_ru",
    "upper_end_lat",
];
const LETTER_LAT_STRATA: [&str; 4] = ["upper", "en_ai", "other_lower", "comma_or_code"];

/// The signs a letter of a code line may have after it (`signed_code_letter`), and how many such lines are kept for each line
/// with a letter alone.
const LETTER_CODE_TAIL_SIGNS: &str = ",.;:?!)]}";
const CODE_SIGNED_LETTERS_SHARE: usize = 4;

struct LetterFrameRow {
    original: String,
    alternative: String,
    /// The signs typed right after the letter (`int a,`).
    tail: String,
    source_group: i64,
    trigger: &'static str,
    boundary: &'static str,
    after_origin: &'static str,
    before: String,
    after: String,
    role: &'static str,
    label: &'static str,
}

type RankedLetterItem = (String, (String, String, String, String, bool));

fn is_ascii_word(token: &str) -> bool {
    let mut letters = token.chars().filter(|&ch| ch.is_alphabetic()).peekable();
    letters.peek().is_some() && letters.all(|ch| ch.is_ascii())
}

fn tail_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars { text.to_owned() } else { text.chars().skip(count - max_chars).collect() }
}

fn token_latin_key(token: &str) -> String {
    pystr::casefold(&token.chars().filter(char::is_ascii_alphabetic).collect::<String>())
}

fn token_offsets(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (byte, ch) in text.char_indices() {
        if ch.is_whitespace() {
            if let Some(begin) = start.take() {
                out.push((begin, text.get(begin..byte).expect("char boundary from char_indices")));
            }
        } else if start.is_none() {
            start = Some(byte);
        }
    }
    if let Some(begin) = start {
        out.push((begin, text.get(begin..).expect("char boundary from char_indices")));
    }
    out
}

#[derive(serde::Deserialize)]
struct SoLetterRow {
    qid: i64,
    text: Option<String>,
}

#[derive(serde::Serialize)]
struct LetterStratumCount {
    available: usize,
    kept: usize,
}

#[derive(serde::Serialize)]
struct LetterSourceEntry {
    file: String,
    weight: f64,
    license: &'static str,
    origin: &'static str,
    typing: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    strata: Option<BTreeMap<String, LetterStratumCount>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    available: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    kept: Option<usize>,
    sha256: String,
    rows: usize,
    unique: usize,
}

#[derive(serde::Serialize)]
struct LetterManifest {
    schema_version: u8,
    columns: [&'static str; 22],
    sources: Vec<LetterSourceEntry>,
}

#[derive(serde::Serialize)]
struct LetterSplitSummary {
    russian_rows: usize,
    latin_rows: usize,
    code_rows: usize,
    skipped_devchat: usize,
    skipped_holdout: usize,
}

/// Typed summary returned by `build_letter_frames`.
#[derive(serde::Serialize)]
pub struct LetterFramesReport {
    manifest: String,
    excluded_questions: usize,
    splits: BTreeMap<String, LetterSplitSummary>,
}

#[derive(serde::Serialize)]
struct LetterFrameTuple<'a>(
    &'a str, &'a str, i64, &'a str, bool, bool, bool, f64, &'a str, &'a str,
    &'a str, &'a str, bool, bool, bool, bool, bool, &'a str, &'a str, &'a str, &'a str,
);

fn write_letter_xz(path: &Path, frames: &[LetterFrameRow]) -> Result<(String, usize, usize), String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for row in frames {
        let tuple = LetterFrameTuple(
            row.original.as_str(), row.alternative.as_str(), row.source_group, row.trigger, false, false, false, 0.0_f64, row.tail.as_str(), row.boundary,
            row.after_origin, "field", false, false, false, false, false, row.before.as_str(), row.after.as_str(), row.role, row.label,
        );
        let key = ks_text::json::dumps(
            &tuple,
            &JsonOptions { ensure_ascii: false, separators: Some((",".to_owned(), ":".to_owned())), ..JsonOptions::default() },
        );
        *counts.entry(key).or_insert(0) += 1;
    }
    let mut encoder = xz2::write::XzEncoder::new(Vec::new(), XZ_PRESET);
    for (rest, count) in &counts {
        let body = rest.strip_prefix('[').expect("serialized tuple begins with '['");
        encoder.write_all(format!("[{count},{body}\n").as_bytes()).map_err(|error| error.to_string())?;
    }
    let bytes = encoder.finish().map_err(|error| error.to_string())?;
    std::fs::write(path, &bytes).map_err(|error| error.to_string())?;
    Ok((hex(&Sha256::digest(&bytes)), frames.len(), counts.len()))
}

fn letter_dev_in_fit(question: i64) -> bool {
    let digest = hex_digest(&format!("{LETTER_DEV_HOLDOUT_PREFIX}{question}"));
    matches!(digest.as_bytes().first().expect("SHA-256 hex digest is non-empty"), b'0'..=b'7')
}

fn emit_russian_letter(out: &mut Vec<LetterFrameRow>, before: &str, ru_word: &str, en_keys: &str, next_word: &str, keep_cyr: bool, convert_kept: bool) {
    let before_win = tail_chars(before, LETTER_BEFORE_WINDOW_CHARS);
    out.push(LetterFrameRow { original: en_keys.to_owned(), alternative: ru_word.to_owned(), tail: String::new(), source_group: 0, trigger: "space", boundary: " ", after_origin: "none", before: before_win.clone(), after: String::new(), role: "text", label: "wait" });
    out.push(LetterFrameRow { original: en_keys.to_owned(), alternative: ru_word.to_owned(), tail: String::new(), source_group: 0, trigger: "pause", boundary: "", after_origin: "none", before: before_win.clone(), after: String::new(), role: "text", label: "wait" });
    if has_cyrillic(next_word) {
        out.push(LetterFrameRow { original: en_keys.to_owned(), alternative: ru_word.to_owned(), tail: String::new(), source_group: 0, trigger: "space", boundary: " ", after_origin: "planned_next_conversion", before: before_win.clone(), after: next_word.to_owned(), role: "text", label: "convert" });
        if convert_kept {
            if kept_context_reachable(en_keys, "space", " ", next_word) {
                out.push(LetterFrameRow { original: en_keys.to_owned(), alternative: ru_word.to_owned(), tail: String::new(), source_group: 0, trigger: "space", boundary: " ", after_origin: "kept_next_word", before: before_win.clone(), after: next_word.to_owned(), role: "text", label: "convert" });
            }
            if TRUSTED_SINGLE_LETTER_WORDS.contains(&next_word) {
                let next_en = crate::physical::translated(next_word, 1).expect("trusted Russian single-letter word translates");
                out.push(LetterFrameRow { original: en_keys.to_owned(), alternative: ru_word.to_owned(), tail: String::new(), source_group: 0, trigger: "space", boundary: " ", after_origin: "kept_next_word", before: before_win.clone(), after: next_en, role: "text", label: "convert" });
            }
        }
    } else if convert_kept && kept_context_reachable(en_keys, "space", " ", next_word) {
        out.push(LetterFrameRow { original: en_keys.to_owned(), alternative: ru_word.to_owned(), tail: String::new(), source_group: 0, trigger: "space", boundary: " ", after_origin: "kept_next_word", before: before_win.clone(), after: next_word.to_owned(), role: "text", label: "convert" });
    }
    if keep_cyr {
        out.push(LetterFrameRow { original: ru_word.to_owned(), alternative: en_keys.to_owned(), tail: String::new(), source_group: 1, trigger: "space", boundary: " ", after_origin: "none", before: before_win.clone(), after: String::new(), role: "text", label: "keep" });
        out.push(LetterFrameRow { original: ru_word.to_owned(), alternative: en_keys.to_owned(), tail: String::new(), source_group: 1, trigger: "pause", boundary: "", after_origin: "none", before: before_win.clone(), after: String::new(), role: "text", label: "keep" });
        if has_cyrillic(next_word) {
            out.push(LetterFrameRow { original: ru_word.to_owned(), alternative: en_keys.to_owned(), tail: String::new(), source_group: 1, trigger: "space", boundary: " ", after_origin: "planned_next_conversion", before: before_win.clone(), after: next_word.to_owned(), role: "text", label: "keep" });
            if kept_context_reachable(ru_word, "space", " ", next_word) {
                out.push(LetterFrameRow { original: ru_word.to_owned(), alternative: en_keys.to_owned(), tail: String::new(), source_group: 1, trigger: "space", boundary: " ", after_origin: "kept_next_word", before: before_win, after: next_word.to_owned(), role: "text", label: "keep" });
            }
        } else if kept_context_reachable(ru_word, "space", " ", next_word) {
            out.push(LetterFrameRow { original: ru_word.to_owned(), alternative: en_keys.to_owned(), tail: String::new(), source_group: 1, trigger: "space", boundary: " ", after_origin: "kept_next_word", before: before_win, after: next_word.to_owned(), role: "text", label: "keep" });
        }
    }
}

fn emit_latin_keep(out: &mut Vec<LetterFrameRow>, before: &str, lat_word: &str, ru_alt: &str, next_word: &str, role: &'static str, wait_at_space: bool, emit_planned: bool) {
    let before_win = tail_chars(before, LETTER_BEFORE_WINDOW_CHARS);
    // After a letter and a comma the next one is a name too (`a, b`), and the head keeps it at once.
    let listed = pystr::split(before).last().is_some_and(|word| letter_list(word) == "list");
    let own_label = if wait_at_space && !listed { "wait" } else { "keep" };
    out.push(LetterFrameRow { original: lat_word.to_owned(), alternative: ru_alt.to_owned(), tail: String::new(), source_group: 0, trigger: "space", boundary: " ", after_origin: "none", before: before_win.clone(), after: String::new(), role, label: own_label });
    out.push(LetterFrameRow { original: lat_word.to_owned(), alternative: ru_alt.to_owned(), tail: String::new(), source_group: 0, trigger: "pause", boundary: "", after_origin: "none", before: before_win.clone(), after: String::new(), role, label: own_label });
    if !wait_at_space {
        // The same key in the Russian layout, no Russian word by itself: on a pause it is as likely the start of one
        // (`п` of `api_id принадлежит`), so it waits. At its space the captures tell.
        out.push(LetterFrameRow { original: ru_alt.to_owned(), alternative: lat_word.to_owned(), tail: String::new(), source_group: 1, trigger: "pause", boundary: "", after_origin: "none", before: before_win.clone(), after: String::new(), role, label: "wait" });
    }
    if has_cyrillic(next_word) {
        if emit_planned {
            out.push(LetterFrameRow { original: lat_word.to_owned(), alternative: ru_alt.to_owned(), tail: String::new(), source_group: 0, trigger: "space", boundary: " ", after_origin: "planned_next_conversion", before: before_win.clone(), after: next_word.to_owned(), role, label: "keep" });
        }
        if kept_context_reachable(lat_word, "space", " ", next_word) {
            out.push(LetterFrameRow { original: lat_word.to_owned(), alternative: ru_alt.to_owned(), tail: String::new(), source_group: 0, trigger: "space", boundary: " ", after_origin: "kept_next_word", before: before_win, after: next_word.to_owned(), role, label: "keep" });
        }
    } else if kept_context_reachable(lat_word, "space", " ", next_word) {
        out.push(LetterFrameRow { original: lat_word.to_owned(), alternative: ru_alt.to_owned(), tail: String::new(), source_group: 0, trigger: "space", boundary: " ", after_origin: "kept_next_word", before: before_win, after: next_word.to_owned(), role, label: "keep" });
    }
}

fn classify_ru_letter(toks: &[(usize, &str)], idx: usize, tables: &TermTables) -> Option<usize> {
    let prev = toks[idx - 1].1;
    let next = toks[idx + 1].1;
    let prev2 = if idx >= 2 { toks[idx - 2].1 } else { "" };
    let prev3 = if idx >= 3 { toks[idx - 3].1 } else { "" };
    let next_cyr = has_cyrillic(next);
    let next_lat_or_ver = is_ascii_word(next) || version_term_token(next);
    if version_term_token(prev) && idx >= 2 && is_ascii_word(prev2) && !prev2.ends_with(['.', '!', '?', '…']) {
        return if next_lat_or_ver { Some(0) } else if next_cyr { Some(1) } else { None };
    }
    if !is_ascii_word(prev) || prev.ends_with(['.', '!', '?', '…']) {
        return None;
    }
    if idx >= 3 && version_term_token(prev2) && is_ascii_word(prev3) {
        return Some(2);
    }
    let has_cyr_before = toks[..idx].iter().any(|entry| has_cyrillic(entry.1));
    if !has_cyr_before {
        return if next_lat_or_ver { Some(7) } else if next_cyr { Some(8) } else { None };
    }
    let pk = token_latin_key(prev);
    let nk = token_latin_key(next);
    let next_oov = is_ascii_word(next) && tables.term("english").count(&nk) == 0 && tables.term("latin").count(&nk) == 0;
    let prev_rare = tables.term("latin").count(&pk) < LETTER_RARE_TERM_MAX_COUNT;
    if next_oov {
        Some(5)
    } else if prev_rare && next_lat_or_ver {
        Some(3)
    } else if prev_rare && next_cyr {
        Some(4)
    } else if next_lat_or_ver {
        Some(6)
    } else if next_cyr {
        Some(9)
    } else {
        None
    }
}

fn classify_upper_ru_letter(toks: &[(usize, &str)], idx: usize) -> Option<usize> {
    let prev = toks[idx - 1].1;
    let next = toks[idx + 1].1;
    let prev2 = if idx >= 2 { toks[idx - 2].1 } else { "" };
    let next_cyr = has_cyrillic(next);
    let next_lat_or_ver = is_ascii_word(next) || version_term_token(next);
    if is_ascii_word(prev) && prev.ends_with(['.', '!', '?', '…']) {
        return if next_cyr { Some(10) } else if next_lat_or_ver { Some(12) } else { None };
    }
    let after_latin_or_ver = is_ascii_word(prev)
        || (version_term_token(prev) && idx >= 2 && is_ascii_word(prev2) && !prev2.ends_with(['.', '!', '?', '…']));
    if after_latin_or_ver && next_cyr { Some(11) } else { None }
}

fn collect_so_letter_strata(
    path: &Path, split: &str, holdout_dev: bool, excluded: &HashSet<i64>, trusted_en: &HashSet<String>, tables: &TermTables,
) -> Result<([Vec<RankedLetterItem>; 13], [Vec<RankedLetterItem>; 4], usize, usize), String> {
    let mut ru_strata: [Vec<RankedLetterItem>; 13] = Default::default();
    let mut lat_strata: [Vec<RankedLetterItem>; 4] = Default::default();
    let mut skipped_devchat = 0_usize;
    let mut skipped_holdout = 0_usize;
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    for line in BufReader::new(MultiGzDecoder::new(file)).lines() {
        let line = line.map_err(|error| error.to_string())?;
        let row: SoLetterRow = ks_text::json::loads(&line).map_err(|error| format!("a so message without numeric qid: {error}"))?;
        if excluded.contains(&row.qid) {
            skipped_devchat += 1;
            continue;
        }
        if holdout_dev && !letter_dev_in_fit(row.qid) {
            skipped_holdout += 1;
            continue;
        }
        let Some(text) = row.text.as_deref() else { continue };
        let toks = token_offsets(text);
        if toks.len() < 3 {
            continue;
        }
        let (mut picked_ru, mut picked_lat) = (false, false);
        for idx in 1..toks.len().saturating_sub(1) {
            let (cur_start, cur) = toks[idx];
            let before = text.get(..cur_start).expect("char boundary from token_offsets");
            let prev = toks[idx - 1].1;
            let next = toks[idx + 1].1;
            let cur_fold = pystr::casefold(cur);
            if !picked_ru && TRUSTED_SINGLE_LETTER_WORDS.contains(&cur_fold.as_str()) {
                let slot = if pystr::isupper(cur) { classify_upper_ru_letter(&toks, idx) } else { classify_ru_letter(&toks, idx, tables) };
                if let Some(slot) = slot {
                    let en = crate::physical::translated(cur, 1).expect("trusted Russian single-letter word translates");
                    if letter_question(&en, cur, before) {
                        let key = hex_digest(&format!("so-ru:{split}:{slot}:{text}"));
                        let keep_cyr = key.as_bytes().first().expect("SHA-256 hex digest is non-empty").is_multiple_of(3);
                        ru_strata[slot].push((key, (tail_chars(before, LETTER_BEFORE_WINDOW_CHARS), cur.to_owned(), en, next.to_owned(), keep_cyr)));
                        picked_ru = true;
                    }
                }
            } else if !picked_lat && cur.len() == 1 && cur.as_bytes()[0].is_ascii_alphabetic() {
                let fold = pystr::casefold(cur);
                let is_trusted = trusted_en.contains(&fold);
                let slot = if cur.as_bytes()[0].is_ascii_uppercase() {
                    // Sentence-ending punctuation before a trusted-key uppercase letter in ru.stackoverflow is almost
                    // always a mistyped Russian sentence opener (`downcast. B и` for `В`).
                    if is_trusted && prev.ends_with(['.', '!', '?', '…']) { None } else { Some((0_usize, is_trusted)) }
                } else if matches!(fold.as_str(), "a" | "i") {
                    // Russian homograph `a` before Cyrillic (`..., a просто`) is not the English article `a`.
                    if fold == "a" && has_cyrillic(next) { None } else { Some((1, false)) }
                } else if !is_trusted {
                    Some((2, false))
                } else if (prev.ends_with(',') && prev.trim_end_matches(',').chars().count() == 1)
                    || (!has_cyrillic(next) && prev.chars().any(|ch| LETTER_CODE_OPERATOR_SIGNS.contains(ch)))
                {
                    Some((3, true))
                } else {
                    None
                };
                if let Some((slot, wait_space)) = slot {
                    let ru_alt = crate::physical::translated(cur, 0).expect("ASCII letter translates");
                    if letter_question(cur, &ru_alt, before) {
                        let key = hex_digest(&format!("so-lat:{split}:{slot}:{text}"));
                        lat_strata[slot].push((key, (tail_chars(before, LETTER_BEFORE_WINDOW_CHARS), cur.to_owned(), ru_alt, next.to_owned(), wait_space)));
                        picked_lat = true;
                    }
                }
            }
            if picked_ru && picked_lat {
                break;
            }
        }
    }
    Ok((ru_strata, lat_strata, skipped_devchat, skipped_holdout))
}

/// The first letter of a code line that has a sign after it and a Latin word before it (`int a,`, `f(T x);`), as the head is
/// asked at its space.
fn signed_code_letter(line: &str, toks: &[(usize, &str)]) -> Option<LetterFrameRow> {
    (1..toks.len()).find_map(|idx| {
        let (start, token) = toks[idx];
        let letter = token.get(..1).filter(|letter| pystr::isalpha(letter))?;
        let tail = token.get(1..).filter(|tail| !tail.is_empty() && pystr::rstrip_chars(tail, LETTER_CODE_TAIL_SIGNS).is_empty())?;
        let before = line.get(..start)?;
        let alternative = crate::physical::translated(letter, 0).ok()?;
        letter_question(letter, &alternative, before).then(|| LetterFrameRow {
            original: letter.to_owned(), alternative, tail: tail.to_owned(), source_group: 0, trigger: "space", boundary: " ", after_origin: "none",
            before: tail_chars(before, LETTER_BEFORE_WINDOW_CHARS), after: String::new(), role: "code", label: "keep",
        })
    })
}

fn collect_code_letter_frames(path: &Path, split: &str, cap: usize, trusted_en: &HashSet<String>) -> Result<(usize, usize, Vec<LetterFrameRow>), String> {
    let mut items: Vec<(String, (String, String, String, String))> = Vec::new();
    let mut signed: Vec<(String, LetterFrameRow)> = Vec::new();
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    for line in BufReader::new(MultiGzDecoder::new(file)).lines() {
        let line = line.map_err(|error| error.to_string())?;
        if has_cyrillic(&line) {
            continue;
        }
        let toks = token_offsets(&line);
        for idx in 1..toks.len().saturating_sub(1) {
            let (cur_start, cur) = toks[idx];
            if cur.len() == 1 && cur.as_bytes()[0].is_ascii_alphabetic() {
                let before = line.get(..cur_start).expect("char boundary from token_offsets");
                let ru_alt = crate::physical::translated(cur, 0).expect("ASCII letter translates");
                if letter_question(cur, &ru_alt, before) {
                    items.push((hex_digest(&format!("code-lat:{split}:{line}")), (tail_chars(before, LETTER_BEFORE_WINDOW_CHARS), cur.to_owned(), ru_alt, toks[idx + 1].1.to_owned())));
                    break;
                }
            }
        }
        if let Some(row) = signed_code_letter(&line, &toks) {
            signed.push((hex_digest(&format!("code-signed:{split}:{line}")), row));
        }
    }
    let avail = items.len() + signed.len();
    items.sort_by(|left, right| left.0.cmp(&right.0));
    items.truncate(cap);
    signed.sort_by(|left, right| left.0.cmp(&right.0));
    signed.truncate(cap * CODE_SIGNED_LETTERS_SHARE);
    let kept = items.len() + signed.len();
    let mut frames: Vec<LetterFrameRow> = signed.into_iter().map(|(_, row)| row).collect();
    for (_, (before, cur, ru_alt, next)) in &items {
        let wait_at_space = trusted_en.contains(&pystr::casefold(cur));
        emit_latin_keep(&mut frames, before, cur, ru_alt, next, "code", wait_at_space, true);
    }
    Ok((avail, kept, frames))
}

/// Stratified real `ru.stackoverflow` and code frames for the single-letter head (`manifest-letter.json`, schema 2).
/// Excludes every developer-chat question in `members`, and keeps half of `so-dev` held out for independent checks.
pub fn build_letter_frames(messages: &Path, members: &[PathBuf], tables: &TermTables, out: &Path) -> Result<LetterFramesReport, String> {
    let excluded = excluded_questions(members)?;
    std::fs::create_dir_all(out).map_err(|error| error.to_string())?;
    let trusted_en: HashSet<String> = TRUSTED_SINGLE_LETTER_WORDS.iter().filter_map(|word| crate::physical::translated(word, 1).ok()).collect();
    let mut sources = Vec::new();
    let mut splits = BTreeMap::new();
    let specs: [(&str, bool, &str, &str, [usize; 13], [usize; 4], usize); 2] = [
        ("train", false, "so-train.jsonl.gz", "code-train.txt.gz", [2000, 1500, 1500, 2000, 1000, 2000, 1500, 2000, 800, 2000, 2000, 2000, 1000], [3000, 2000, 1500, 1500], 1500),
        ("dev", true, "so-dev.jsonl.gz", "code-dev.txt.gz", [400, 250, 250, 300, 150, 300, 250, 300, 150, 300, 300, 300, 150], [500, 300, 250, 250], 250),
    ];
    for (split, holdout_dev, so_file, code_file, ru_caps, lat_caps, code_cap) in specs {
        let (mut ru_strata, mut lat_strata, skipped_devchat, skipped_holdout) = collect_so_letter_strata(&messages.join(so_file), split, holdout_dev, &excluded, &trusted_en, tables)?;
        let (mut ru_frames, mut ru_counts) = (Vec::new(), BTreeMap::new());
        for (slot, bucket) in ru_strata.iter_mut().enumerate() {
            let available = bucket.len();
            bucket.sort_by(|left, right| left.0.cmp(&right.0));
            bucket.truncate(ru_caps[slot]);
            ru_counts.insert(LETTER_RU_STRATA[slot].to_owned(), LetterStratumCount { available, kept: bucket.len() });
            let convert_kept = slot != 11;
            for (_, (before, cur, en_keys, next, keep_cyr)) in bucket.iter() {
                emit_russian_letter(&mut ru_frames, before, cur, en_keys, next, *keep_cyr, convert_kept);
            }
        }
        let ru_name = format!("so-letter-russian-{split}.jsonl.xz");
        let (ru_sha, ru_rows, ru_uniq) = write_letter_xz(&out.join(&ru_name), &ru_frames)?;
        sources.push(LetterSourceEntry {
            file: ru_name, weight: 1.0, license: LETTER_SO_LICENSE, origin: LETTER_SO_ORIGIN,
            typing: format!("Stratified Russian one-letter words after Latin and versioned Latin tokens ({split})"),
            strata: Some(ru_counts), available: None, kept: None, sha256: ru_sha, rows: ru_rows, unique: ru_uniq,
        });

        let (mut lat_frames, mut lat_counts) = (Vec::new(), BTreeMap::new());
        for (slot, bucket) in lat_strata.iter_mut().enumerate() {
            let available = bucket.len();
            bucket.sort_by(|left, right| left.0.cmp(&right.0));
            bucket.truncate(lat_caps[slot]);
            lat_counts.insert(LETTER_LAT_STRATA[slot].to_owned(), LetterStratumCount { available, kept: bucket.len() });
            for (_, (before, cur, ru_alt, next, wait_space)) in bucket.iter() {
                let emit_planned = !(slot == 0 && *wait_space);
                emit_latin_keep(&mut lat_frames, before, cur, ru_alt, next, "text", *wait_space, emit_planned);
            }
        }
        let lat_name = format!("so-letter-latin-{split}.jsonl.xz");
        let (lat_sha, lat_rows, lat_uniq) = write_letter_xz(&out.join(&lat_name), &lat_frames)?;
        sources.push(LetterSourceEntry {
            file: lat_name, weight: 1.0, license: LETTER_SO_LICENSE, origin: LETTER_SO_ORIGIN,
            typing: format!("Stratified intentional Latin one-letter tokens (upper, a/i, non-trusted lower, comma/code) ({split})"),
            strata: Some(lat_counts), available: None, kept: None, sha256: lat_sha, rows: lat_rows, unique: lat_uniq,
        });

        let (code_avail, code_kept, code_frames) = collect_code_letter_frames(&messages.join(code_file), split, code_cap, &trusted_en)?;
        let code_name = format!("code-letter-{split}.jsonl.xz");
        let (code_sha, code_rows, code_uniq) = write_letter_xz(&out.join(&code_name), &code_frames)?;
        sources.push(LetterSourceEntry {
            file: code_name, weight: 1.0, license: LETTER_SO_LICENSE, origin: LETTER_CODE_ORIGIN,
            typing: format!("Code-block one-letter Latin identifiers after Latin and numeric tokens ({split})"),
            strata: None, available: Some(code_avail), kept: Some(code_kept), sha256: code_sha, rows: code_rows, unique: code_uniq,
        });
        splits.insert(split.to_owned(), LetterSplitSummary { russian_rows: ru_rows, latin_rows: lat_rows, code_rows, skipped_devchat, skipped_holdout });
    }
    let manifest = LetterManifest { schema_version: 2, columns: LETTER_MANIFEST_COLUMNS, sources };
    let manifest_path = out.join("manifest-letter.json");
    let text = ks_text::json::dumps(&manifest, &indented_json()) + "\n";
    std::fs::write(&manifest_path, text).map_err(|error| error.to_string())?;
    Ok(LetterFramesReport { manifest: manifest_path.to_string_lossy().into_owned(), excluded_questions: excluded.len(), splits })
}

/// The commands of this module.
pub fn command(arguments: &[String], root: &Path, resources: &std::sync::Arc<Resources>) -> Result<Value, String> {
    let option = |name: &str| arguments.iter().position(|argument| argument == name).and_then(|place| arguments.get(place + 1)).map(PathBuf::from);
    let required = |name: &str| option(name).ok_or_else(|| format!("{name} is required"));
    let repeated = |name: &str| -> Vec<PathBuf> { arguments.iter().enumerate().filter(|(_, argument)| *argument == name).filter_map(|(place, _)| arguments.get(place + 1)).map(PathBuf::from).collect() };
    let indented = indented_json();
    match arguments.first().map(String::as_str) {
        Some("messages") => {
            let out = required("--out")?;
            let mut built = BTreeMap::new();
            if let (Some(so), Some(tatoeba)) = (option("--so"), option("--tatoeba")) {
                built.extend(build_messages(&so, &tatoeba, &out)?);
            }
            if let Some(tatoeba) = option("--tatoeba") {
                std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
                built.extend(build_tatoeba_bare(&tatoeba, &out)?);
            }
            if let Some(taiga) = option("--taiga") {
                std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
                built.extend(build_taiga(&taiga, &out)?);
            }
            Ok(json!(built))
        }
        Some("terms") => {
            let russian = resources.engine_language_model("ru_RU").map_err(|error| error.name.to_string())?;
            let table = build_terms(&required("--messages")?, |word| russian.score(word).known)?;
            std::fs::write(required("--out")?, json_dumps(&table, &JsonOptions { ensure_ascii: false, ..JsonOptions::default() })).map_err(|error| error.to_string())?;
            Ok(Value::Object(table.as_object().ok_or("a table")?.iter().map(|(name, words)| (name.clone(), json!(words.as_object().map_or(0, Map::len)))).collect()))
        }
        Some("alnum") => {
            let table = build_alnum(&required("--messages")?, &repeated("--members"), &required("--leipzig")?)?;
            std::fs::write(required("--out")?, ks_text::json::dumps(&table, &indented) + "\n").map_err(|error| error.to_string())?;
            Ok(json!(table.iter().map(|(name, counts)| (*name, counts.len())).collect::<BTreeMap<&str, usize>>()))
        }
        Some("short") => {
            let table = build_short(&required("--leipzig")?, &required("--messages")?, &repeated("--members"), &repeated("--later-members"), &required("--subtitles")?)?;
            std::fs::write(required("--out")?, ks_text::json::dumps(&table, &indented) + "\n").map_err(|error| error.to_string())?;
            Ok(json!({"after_cyrillic": table.after_cyrillic.len(), "alone_cyrillic": table.alone_cyrillic.len(), "alone_latin": table.alone_latin.len(), "cyrillic": table.cyrillic.len(), "latin_follows": table.latin_follows.len(), "small_cyrillic": table.small_cyrillic.len(), "title_cyrillic": table.title_cyrillic.len()}))
        }
        Some("capitals") => {
            let minimum: i64 = required("--minimum-count")?.to_string_lossy().parse().map_err(|_| "--minimum-count is a number")?;
            let request = CapitalsRequest { root, leipzig: &required("--leipzig")?, messages: &required("--messages")?, members: &repeated("--members"), iso4217: &required("--iso4217")?, iso4217_sha256: ISO_4217_LIST_SHA256, documents: &required("--documents")?, minimum };
            Ok(json!(write_capitals(&request, &required("--out")?, &required("--double-capitals-out")?)?))
        }
        Some("sources") => build_sources(&required("--manifest")?, &required("--messages")?, &required("--tatoeba")?),
        Some("select") => {
            let share: f64 = arguments.iter().position(|argument| argument == "--development-share").and_then(|place| arguments.get(place + 1)).ok_or("--development-share is required")?.parse().map_err(|_| "--development-share is a number")?;
            let name = arguments.iter().position(|argument| argument == "--class").and_then(|place| arguments.get(place + 1)).ok_or("--class is required")?;
            let prefix = arguments.iter().position(|argument| argument == "--prefix").and_then(|place| arguments.get(place + 1)).map_or("so", String::as_str);
            let only = option("--only-ids");
            let leipzig = option("--leipzig");
            let messages = if leipzig.is_some() { PathBuf::new() } else { required("--messages")? };
            // The classes of the common-reading head read the packaged count tables and the Russian lexicon of the tree.
            let (tables, russian) = match name.as_str() {
                "common" | "common-opening" | CLIPPED_RUSSIAN_CLASS | CLIPPED_LATIN_CLASS => (Some(TermTables::load(&root.join("resources/models")).map_err(|error| error.message)?), Some(resources.engine_language_model("ru_RU").map_err(|error| error.message)?)),
                _ => (None, None),
            };
            let known = |word: &str| russian.as_ref().is_some_and(|model| model.score(word).known);
            let readings = tables.as_ref().map(|tables| CommonReadings { tables, known: &known });
            select(&SelectRequest { messages: &messages, leipzig: leipzig.as_deref(), members: &repeated("--members"), name, development_share: share, out: &required("--out")?, prefix, only: only.as_deref(), common: readings.as_ref() })
        }
        Some("spread") => {
            let most: usize = required("--most")?.to_string_lossy().parse().map_err(|_| "--most is a number")?;
            let name = option("--class").map(|name| name.to_string_lossy().into_owned());
            let (messages, out) = (required("--messages")?, required("--out")?);
            let report = match name.as_deref() {
                None | Some("capitals") => spread(&messages, most, &out, &capitals_of),
                Some(name @ (CLIPPED_RUSSIAN_CLASS | CLIPPED_LATIN_CLASS)) => {
                    let tables = TermTables::load(&root.join("resources/models")).map_err(|error| error.message)?;
                    spread(&messages, most, &out, &|text| clipped_tokens(text, name == CLIPPED_LATIN_CLASS, &tables).into_iter().map(str::to_owned).collect())
                }
                Some(name) => Err(format!("no tokens of the class {name} to spread")),
            }?;
            Ok(json!(report))
        }
        Some("devchat-messages") => build_devchat(root, &required("--comments")?, &required("--dump")?, &required("--out")?, &repeated("--earlier")),
        Some("letter-frames") => {
            let tables = TermTables::load(&root.join("resources/models")).map_err(|error| error.message)?;
            let report = build_letter_frames(&required("--messages")?, &repeated("--members"), &tables, &required("--out")?)?;
            ks_text::json::loads(ks_text::json::dumps(&report, &JsonOptions::default())).map_err(|error| error.to_string())
        }
        other => Err(format!("unknown command: {other:?}")),
    }
}

#[cfg(test)]
mod letter_tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;

    fn gz_write(path: &Path, lines: &[String]) {
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        for line in lines {
            enc.write_all(line.as_bytes()).unwrap();
            enc.write_all(b"\n").unwrap();
        }
        std::fs::write(path, enc.finish().unwrap()).unwrap();
    }

    #[test]
    fn letter_frame_helpers_and_builder_cover_all_strata_and_guards() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let tables = TermTables::load(&root.join("resources/models")).unwrap();
        // Helpers: `is_ascii_word`, `tail_chars`, `token_offsets`, `letter_dev_in_fit`.
        assert!(is_ascii_word("docker"));
        assert!(!is_ascii_word("123"));
        assert!(!is_ascii_word("дом"));
        assert_eq!(tail_chars("abc", 5), "abc");
        assert_eq!(tail_chars("abcdef", 3), "def");
        assert_eq!(token_offsets("  a  b "), vec![(2, "a"), (5, "b")]);
        assert_eq!(token_offsets("a b"), vec![(0, "a"), (2, "b")]);
        let kept_qid = (1_i64..200).find(|&q| letter_dev_in_fit(q)).unwrap();
        let held_qid = (1_i64..200).find(|&q| !letter_dev_in_fit(q)).unwrap();

        // Direct `emit_russian_letter` and `emit_latin_keep` coverage (all keep/wait/cyr/non-cyr/unreachable/convert_kept branches).
        let long_ru = "а".repeat(80);
        let long_en = "a".repeat(80);
        let mut out = Vec::new();
        emit_russian_letter(&mut out, "docker ", "в", "d", "дом", true, true);
        emit_russian_letter(&mut out, "docker ", "в", "d", "и", false, true);
        emit_russian_letter(&mut out, "docker ", "в", "d", &long_ru, true, true);
        emit_russian_letter(&mut out, "docker ", "в", "d", "дом", true, false);
        emit_russian_letter(&mut out, "docker ", "в", "d", "git", false, false);
        emit_russian_letter(&mut out, "docker ", "в", "d", "git", true, true);
        emit_russian_letter(&mut out, "docker ", "в", "d", &long_en, true, true);
        emit_latin_keep(&mut out, "docker ", "x", "ч", "дом", "text", false, true);
        emit_latin_keep(&mut out, "docker ", "x", "ч", &long_ru, "text", true, false);
        emit_latin_keep(&mut out, "docker ", "x", "ч", "git", "code", false, true);
        emit_latin_keep(&mut out, "docker ", "x", "ч", &long_en, "code", true, true);
        assert!(!out.is_empty());

        // A letter that may be a Russian word waits at its own space, and after a letter and a comma it is kept at once.
        let own_labels = |before: &str| {
            let mut frames = Vec::new();
            emit_latin_keep(&mut frames, before, "b", "и", "git", "code", true, true);
            frames.iter().filter(|row| row.after_origin == "none").map(|row| (row.trigger, row.label)).collect::<Vec<_>>()
        };
        assert_eq!(own_labels("docker "), [("space", "wait"), ("pause", "wait")]);
        assert_eq!(own_labels("int a, "), [("space", "keep"), ("pause", "keep")]);
        // The key of a letter that is no Russian word, typed in the Russian layout, waits on a pause.
        let mut frames = Vec::new();
        emit_latin_keep(&mut frames, "docker ", "x", "ч", "git", "text", false, true);
        let russian = frames.iter().filter(|row| row.source_group == 1).map(|row| (row.original.as_str(), row.trigger, row.label)).collect::<Vec<_>>();
        assert_eq!(russian, [("ч", "pause", "wait")]);

        // The first letter of a code line with a sign after it and a Latin word before it; a letter alone, one at the start of
        // the line and a word with a sign are none.
        let signed = |line: &str| signed_code_letter(line, &token_offsets(line)).map(|row| (row.before, row.original, row.alternative, row.tail, row.label));
        assert_eq!(signed("f(int a, int b);"), Some(("f(int ".to_owned(), "a".to_owned(), "ф".to_owned(), ",".to_owned(), "keep")));
        assert_eq!(signed("return x;"), Some(("return ".to_owned(), "x".to_owned(), "ч".to_owned(), ";".to_owned(), "keep")));
        for line in ["int a = 1", "a, b", "int value, other", "x"] {
            assert_eq!(signed(line), None, "{line}");
        }

        // Find a rare Latin term (`0 < count < 50`) and use a known frequent Latin term (`>= 50`).
        let mut rare_term = None;
        tables.term("latin").for_each(|w, c| {
            if w.len() >= 3 && c < LETTER_RARE_TERM_MAX_COUNT && rare_term.is_none() {
                rare_term = Some(w.to_owned());
            }
        });
        let rare = rare_term.unwrap();
        let freq = "docker";
        assert!(tables.term("latin").count(freq) >= LETTER_RARE_TERM_MAX_COUNT);

        // Direct `classify_ru_letter` across all lowercase strata (0..=9) plus all None exits,
        // and `classify_upper_ru_letter` across uppercase strata (10..=12) plus None exits.
        let classify = |s: &str, idx: usize| {
            let toks = token_offsets(s);
            classify_ru_letter(&toks, idx, &tables)
        };
        let classify_upper = |s: &str, idx: usize| {
            let toks = token_offsets(s);
            classify_upper_ru_letter(&toks, idx)
        };
        assert_eq!(classify("python 3.12 в git", 2), Some(0)); // ver_next_lat
        assert_eq!(classify("python 3.12 в дом", 2), Some(1)); // ver_next_ru
        assert_eq!(classify("python 3.12 в !!!", 2), None); // ver + punct
        assert_eq!(classify("3.12 в git", 1), None); // idx < 2 version
        assert_eq!(classify("дом 3.12 в git", 2), None); // non-ascii before version
        assert_eq!(classify("python. 3.12 в git", 2), None); // sentence-end before version
        assert_eq!(classify("дом в git", 1), None); // prev not ascii
        assert_eq!(classify("python. в git", 1), None); // prev ends with sentence-end
        assert_eq!(classify("gemini 4 neon в git", 3), Some(2)); // lat_ver_lat
        assert_eq!(classify("123 4 neon в git", 3), Some(7)); // prev2 version but prev3 not ascii -> start_next_lat
        assert_eq!(classify("docker в git", 1), Some(7)); // start_next_lat
        assert_eq!(classify("docker в дом", 1), Some(8)); // start_next_ru
        assert_eq!(classify("docker в !!!", 1), None); // start + punct
        assert_eq!(classify(&format!("текст {freq} в zzzqxv"), 2), Some(5)); // oov_next_lat
        assert_eq!(classify(&format!("текст {freq} в kubectl"), 2), Some(6)); // english==0 && latin>0 -> freq_next_lat
        assert_eq!(classify(&format!("текст {freq} в time"), 2), Some(6)); // english>0 -> freq_next_lat
        assert_eq!(classify(&format!("текст {rare} в {freq}"), 2), Some(3)); // rare_next_lat
        assert_eq!(classify(&format!("текст {rare} в дом"), 2), Some(4)); // rare_next_ru
        assert_eq!(classify(&format!("текст {freq} в {freq}"), 2), Some(6)); // freq_next_lat
        assert_eq!(classify(&format!("текст {freq} в дом"), 2), Some(9)); // freq_next_ru
        assert_eq!(classify(&format!("текст {rare} в !!!"), 2), None); // rare + punct
        assert_eq!(classify_upper("Oracle. С ним", 1), Some(10)); // upper_end_ru
        assert_eq!(classify_upper("Oracle. В Jquery", 1), Some(12)); // upper_end_lat
        assert_eq!(classify_upper("Oracle. В 3.12", 1), Some(12)); // upper_end_lat via version
        assert_eq!(classify_upper("Oracle. В !!!", 1), None); // upper_end + punct
        assert_eq!(classify_upper("MySQL 5.5 В принципе", 2), Some(11)); // upper_mid_ru after version
        assert_eq!(classify_upper("5.5 В принципе", 1), None); // idx < 2 version
        assert_eq!(classify_upper("дом 5.5 В принципе", 2), None); // non-ascii before version
        assert_eq!(classify_upper("MySQL. 5.5 В принципе", 2), None); // sentence-end before version
        assert_eq!(classify_upper("devuser У автора", 1), Some(11)); // upper_mid_ru after ascii
        assert_eq!(classify_upper("devuser У git", 1), None); // upper_mid + lat
        assert_eq!(classify_upper("дом В дом", 1), None); // upper after cyr

        // End-to-end `build_letter_frames` + `command("letter-frames")` covering all SO/code branches.
        let dir = std::env::temp_dir().join(format!("ks-letter-frames-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let msg_dir = dir.join("messages");
        let out_dir = dir.join("out");
        std::fs::create_dir_all(&msg_dir).unwrap();
        let members = dir.join("members.jsonl.gz");
        gz_write(&members, &["{\"question\": 999}".to_owned()]);

        let mut so_train = vec![
            r#"{"qid": 999, "text": "docker в git"}"#.to_owned(), // excluded devchat
            r#"{"qid": 1, "text": null}"#.to_owned(), // text None
            r#"{"qid": 2, "text": "a b"}"#.to_owned(), // toks < 3
            r#"{"qid": 3, "text": "python 3.12 в git и foo X bar"}"#.to_owned(), // both RU (slot 0) and Latin upper (slot 0) -> picked_ru && picked_lat break
            r#"{"qid": 4, "text": "foo\n3.12 в git и foo a bar"}"#.to_owned(), // RU fails letter_question across newline, Latin `a` (slot 1)
            format!(r#"{{"qid": 5, "text": "текст {rare} в дом"}}"#), // RU slot 4
            r#"{"qid": 6, "text": "foo x bar"}"#.to_owned(), // Latin non-trusted lower (slot 2)
            r#"{"qid": 7, "text": "a, b c"}"#.to_owned(), // Latin comma_or_code via single-char comma (slot 3)
            r#"{"qid": 8, "text": "x= b c"}"#.to_owned(), // Latin comma_or_code via operator + non-cyr next (slot 3)
            r#"{"qid": 9, "text": "foo b bar"}"#.to_owned(), // trusted lower not matching comma/code (None)
            r#"{"qid": 10, "text": "x= b дом"}"#.to_owned(), // operator with cyr next (None)
            r#"{"qid": 11, "text": "123 a bar"}"#.to_owned(), // Latin `a` failing letter_question (digits before)
            r#"{"qid": 12, "text": "foo ! bar"}"#.to_owned(), // non-alphabetic single char
            r#"{"qid": 13, "text": "дом в лес"}"#.to_owned(), // trusted RU failing classify_ru_letter
            r#"{"qid": 14, "text": "docker A foo B bar"}"#.to_owned(), // second Latin single letter after picked_lat
            r#"{"qid": 15, "text": "docker, b git"}"#.to_owned(), // multi-char comma prefix before trusted lower
            r#"{"qid": 16, "text": "Oracle. С ним и foo. D бар"}"#.to_owned(), // upper RU slot 10 + skipped upper Latin trusted after sentence-end
            r#"{"qid": 17, "text": "devuser У автора и foo, a просто"}"#.to_owned(), // upper RU slot 11 + skipped homograph `a` before cyr
            r#"{"qid": 18, "text": "View C без этого"}"#.to_owned(), // upper Latin trusted mid-sentence (wait_space=true, emit_planned=false)
            r#"{"qid": 19, "text": "foo i дом"}"#.to_owned(), // Latin `i` before cyr (not skipped homograph `a`)
        ];
        // Add extra RU messages so `key[0] % 3 == 0` hits both `keep_cyr == true` and `false`.
        for i in 0..12 {
            so_train.push(format!(r#"{{"qid": {}, "text": "текст {freq} в zzzqxv{i}"}}"#, 20 + i));
        }
        let so_dev = vec![
            format!(r#"{{"qid": {kept_qid}, "text": "docker в дом"}}"#),
            format!(r#"{{"qid": {held_qid}, "text": "docker в дом"}}"#),
        ];
        let code_lines = vec![
            "let x = 1; // кириллица".to_owned(), // skipped (has_cyrillic)
            "const value a = 1;".to_owned(), // multi-char token skipped before `a` (non-trusted) is picked
            "const value c = 1;".to_owned(), // trusted-key letter `c` (`wait_at_space = true`)
            "123 a 456".to_owned(), // single ascii failing letter_question
            "foo ! bar".to_owned(), // non-ascii-alpha single char
            "return x;".to_owned(), // a letter with a sign after it
        ];
        gz_write(&msg_dir.join("so-train.jsonl.gz"), &so_train);
        gz_write(&msg_dir.join("so-dev.jsonl.gz"), &so_dev);
        gz_write(&msg_dir.join("code-train.txt.gz"), &code_lines);
        gz_write(&msg_dir.join("code-dev.txt.gz"), &code_lines);

        let resources = Resources::new(root.join("resources"));
        let args: Vec<String> = [
            "letter-frames",
            "--messages",
            msg_dir.to_str().unwrap(),
            "--members",
            members.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let report = command(&args, &root, &resources).unwrap();
        assert!(out_dir.join("manifest-letter.json").is_file(), "{report}");
        assert!(report["splits"]["dev"]["skipped_holdout"].as_u64().unwrap() >= 1);
        assert!(report["splits"]["train"]["skipped_devchat"].as_u64().unwrap() >= 1);

        // Error paths: bad JSON line in so file & missing code file.
        let bad_so = dir.join("bad-so.jsonl.gz");
        gz_write(&bad_so, &["not json".to_owned()]);
        assert!(collect_so_letter_strata(&bad_so, "train", false, &HashSet::new(), &HashSet::new(), &tables).is_err());
        assert!(collect_code_letter_frames(&dir.join("missing.txt.gz"), "train", 10, &HashSet::new()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
