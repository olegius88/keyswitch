//! Bounded experimental action features shared by training and inference.
//!
//! The features of a word are an ordered map from names to values: the order is part of the sum the model takes, and a
//! name set twice keeps its first place, as in a Python `dict`. `FeatureMap` is an `IndexMap` for that.

use ks_cast::To as _;
use crate::constants::{FEW_KEYS_FEATURE_PREFIX, LATIN_FAR_COMMONER, NAME_KIND_MIN_COUNT, NAME_KNOWN_ALONE_MIN_CHARACTERS, RARE_NAME_KINDS, RUSSIAN_FAR_COMMONER, RUSSIAN_KEYS_OF_A_NAME, NO_SCRIPT, DIGIT_KEYS_FEATURE_PREFIX, LONE_KEYS_FEATURE_PREFIX, LATIN_KEYS_FEATURE_PREFIX, CLIPPED_FEATURE_PREFIX, KEYS_FEATURE_PREFIX, SIGN_KEY_FEATURE_PREFIX, SIGN_TAIL_FEATURE_PREFIX, REPLY_FEATURE_PREFIX, REPLY_HEAD_TRIGGERS, SERIAL_FEATURE_PREFIX, UPPER_RUSSIAN_FEATURE_PREFIX, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS, ACTION_FEATURE_NGRAM_ORDERS, ACTION_FEATURE_CHARACTER_WEIGHT_CAP, ACTION_FEATURE_WORD_SCORE_BOUND, ACTION_FEATURE_RAW_NGRAM_SCORE_BOUND, ACTION_FEATURE_FREQUENCY_CAP, ACTION_FEATURE_AFTER_CONTEXT_CHARACTERS, ACTION_FEATURE_CAPITALS_MIN_LETTERS, KEPT_CONTEXT_WORD_MAX_CHARACTERS, PLANNED_CONTEXT_AFTER_MAX_CHARACTERS, PLANNED_CONTEXT_WORD_MAX_CHARACTERS, ACTION_FEATURE_LENGTH_BUCKET_MAX_CHARACTERS, ACTION_FEATURE_FIELD_LABEL_MAX_CHARACTERS, ACTION_FEATURE_WORD_MAX_CHARACTERS, ACTION_FEATURE_NEIGHBOUR_WORD_COUNT, ACTION_FEATURE_NEIGHBOUR_WORD_MAX_CHARACTERS, ACTION_FEATURE_WHITESPACE_MAX_CHARACTERS, ACTION_FEATURE_SHORT_TEXT_CHARACTERS, ACTION_FEATURE_APPLICATION_NAME_CHARACTERS, ACTION_FEATURE_APPLICATION_TOKEN_COUNT, ACTION_FEATURE_ORTHO_SCORE_BOUND, KEPT_FEATURE_PREFIX, LETTER_FEATURE_PREFIX, NEIGHBOUR_HYPHENS, LETTER_VERSION_SIGNS, LETTER_SENTENCE_END_SIGNS, LETTER_SPAN_LEN_CAP, LETTER_PROSE_MIN_COUNT, LETTER_ENGLISH_WORDS, LETTER_DOMINANCE_HIGH, LETTER_WORD_LEN_CAP, CAPITALS_FEATURE_PREFIX, ALONE_FEATURE_PREFIX, START_FEATURE_PREFIX, ABBREVIATION_FEATURE_PREFIX, UNKNOWN_FEATURE_PREFIX, JOINED_FEATURE_PREFIX, CAPITALS_HEAD_MIN_LETTERS, CAPITALS_HEAD_MAX_LETTERS, ALONE_COUNT_RATIO_BOUND, ABBREVIATION_NON_INITIAL_LETTERS, LATIN_ABBREVIATION_FEATURE_PREFIX, ALONE_HEAD_LETTERS, START_HEAD_MIN_LETTERS, START_DELTA_BAND_WIDTH, START_DELTA_BANDS, RESUME_LEADING_SIGNS, OPENING_SHORT_MAX_LETTERS, RESUME_FEATURE_PREFIX, UNKNOWN_HEAD_MIN_CHARACTERS, UNKNOWN_HEAD_SIGN_KEY_LETTERS, TERM_HEAD_MIN_LETTERS, TERM_HEAD_TRAILING_SIGNS, TERM_HEAD_LEADING_SIGN, TERM_HEAD_MIN_LATIN_BUCKET, TERM_FEATURE_PREFIX, TERM_HEAD_ENDING_LETTERS, TERM_HEAD_ENDING_BUCKET_MAX, TERM_FRAGMENT_MIN_ENDING_BUCKET, FIRST_FEATURE_PREFIX, VARIABLE_HEAD_TRIGGERS, VARIABLE_CODE_CONTEXT_CHARACTERS, VARIABLE_CODE_SIGNS, VARIABLE_FEATURE_PREFIX, CYRLETTER_HEAD_TRIGGERS, CYRLETTER_FEATURE_PREFIX, DIGIT_DOT_HEAD_TRIGGERS, DIGIT_DOT_SIGN_LETTERS, DIGIT_DOT_SIGNS, DIGIT_DOT_FEATURE_PREFIX, QUOTE_HEAD_TRIGGERS, QUOTE_HEAD_SIGNS, QUOTE_FEATURE_PREFIX, DASH_HEAD_TRIGGERS, DASH_HEAD_MAX_DASHES, DASH_FEATURE_PREFIX, SIGN_DASH, SIGN_TOKEN_MAX_CHARACTERS, SIGN_OPERATOR_SIGNS, SIGN_FEATURE_PREFIX, DOTTED_PART_MAX_LETTERS, DOTTED_FEATURE_PREFIX, ALNUM_HEAD_MAX_CHARACTERS, ALNUM_SHAPE_MAX_RUNS, ALNUM_RUN_LENGTH_MAX, ALNUM_RATIO_BOUND, ALNUM_FEATURE_PREFIX, ALNUM_PATTERN_DIGIT, ALNUM_CAPITAL_NAME_SUFFIX, NUMBERED_FEATURE_PREFIX, NUMBERED_LATIN_LETTERS_MIN_LEAN, ALNUM_COMMON_LATIN_BUCKET, BRIEF_HEAD_LETTERS, BRIEF_SETTLED_MIN_COUNT, BRIEF_SETTLED_OTHER_MAXIMUM, BRIEF_SETTLED_DOMINANCE, BRIEF_KNOWN_MIN_COUNT, BRIEF_KNOWN_DOMINANCE, KNOWN_REPLY_FEATURE_PREFIX, BRIEF_RATIO_BOUND, BRIEF_FEATURE_PREFIX, HYPOTHESIS_MAGNITUDE_MAX, HYPOTHESIS_RATIO_BOUND, HYPOTHESIS_FEATURE_PREFIX, SHORT_HEAD_LETTERS, SHORT_HEAD_MIN_RUSSIAN_BUCKET, SHORT_HEAD_MAX_LATIN_BUCKET, SHORT_MAGNITUDE_MAX, SHORT_RATIO_BOUND, SHORT_FEATURE_PREFIX, SLIP_HEAD_MIN_LETTERS, SLIP_HEAD_MAX_LATIN_BUCKET, SLIP_PROBABILITY_BANDS, SLIP_ORTHO_BAND_WIDTH, SLIP_ORTHO_BANDS, SLIP_BEFORE_MAGNITUDE_STEP, SLIP_FEATURE_PREFIX, UPPER_FEATURE_PREFIX, UPPER_HEAD_MIN_LETTERS, UPPER_HEAD_MAX_LETTERS, UPPER_MAGNITUDE_MAX, UPPER_RATIO_BOUND, OWN_CLASS_DELTA_BOUND, OWN_CLASS_DELTA_UNIT, OWN_CLASS_ORDERS_UNIT, OWN_CLASS_LEAN_BAND_WIDTH, OWN_CLASS_LEAN_BANDS, OWN_CLASS_LEAN_BOUND, OWN_CLASS_LEAN_UNIT, LATIN_WORDS_BEFORE_MAX, UPPER_ALIVE_MIN_CAPITALS, UPPER_ALIVE_MAX_ORDERS, UPPER_WORD_MIN_PROSE, COMMON_FEATURE_PREFIX, COMMON_HEAD_TRIGGERS, COMMON_HEAD_MIN_FOLLOWING_LEAN, FEEL_FEATURE_PREFIX, FEEL_DECISIVE_GAP, FEEL_GAP_BAND_WIDTH, FEEL_GAP_BANDS, FEEL_TYPED_BAND_WIDTH, FEEL_TYPED_BANDS};
use crate::context_model::{bucket_of, term_bucket, AfterOrigin, BeforeOrigin, ContextEvidence, TermTables, ALNUM_APART_CYRILLIC, ALNUM_APART_LATIN, ALNUM_CYRILLIC_PATTERNS, ALNUM_GENERAL_CYRILLIC, ALNUM_GENERAL_CYRILLIC_PATTERNS, ALNUM_GENERAL_LATIN, ALNUM_GENERAL_LATIN_PATTERNS, ALNUM_LATIN_PATTERNS, SHORT_AFTER_CYRILLIC, TERM_EDGE_SIGNS};
use crate::feature_arena::{with_two_arenas, FeatureArena, StackStr};
use indexmap::IndexMap;
use ks_text::layouts::{LayoutPair, RU_KEYS, US_KEYS};
use ks_text::{pystr, ucd};
use std::borrow::Cow;
use std::collections::HashSet;

mod capitals;
mod clipped;
mod digit_keys;
mod latin_keys;
mod few_keys;
mod lone_keys;
mod reply;
mod second;
mod serial;
mod sign_key;
mod tail;
mod take_back;
mod whole;
use capitals::capitals_evidence;
pub use capitals::{upper_russian_question, upper_russian_shape};
use clipped::clipped_evidence;
pub use clipped::{clipped_question, clipped_shape};
use digit_keys::digit_keys_evidence;
pub use digit_keys::digit_keys_question;
use latin_keys::latin_keys_evidence;
pub use latin_keys::latin_keys_question;
use few_keys::few_keys_evidence;
use lone_keys::lone_keys_evidence;
pub use few_keys::few_keys_question;
pub use lone_keys::lone_keys_question;
use reply::reply_evidence;
use second::second_evidence;
pub use second::{in_code_brackets, second_question};
use serial::serial_evidence;
pub use serial::{serial_pattern, serial_question, serial_token};
use sign_key::{keys_evidence, sign_key_evidence, sign_tail_evidence};
pub use sign_key::{keys_question, sign_key_question, sign_tail_keys, sign_tail_question};
use tail::tail_evidence;
use take_back::{slip_back_evidence, take_back_evidence};
pub use take_back::{learned_both_ways, slip_back_question, take_back_question, turns};
use whole::whole_evidence;
pub use whole::{typed_reading_is_held, whole_question, whole_token};
pub use tail::{sign_key_ending, tail_question, word_goes_on};

pub type FeatureMap = IndexMap<String, f64>;

/// Features in the order a head adds them to a map.
type Pairs = Vec<(String, f64)>;

/// A `ValueError` of the extractor: the model then answers "unsupported".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeatureError(pub &'static str);

impl std::fmt::Display for FeatureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for FeatureError {}

type Checked<T> = Result<T, FeatureError>;

// ---------------------------------------------------------------- small Python helpers

/// `max(lower, min(upper, value))` on floats, with the choices Python's `min` and `max` make for equal values.
fn clamp(value: f64, lower: f64, upper: f64) -> f64 {
    let capped = if value < upper { value } else { upper };
    if capped > lower { capped } else { lower }
}

fn bounded(value: f64, lower: f64, upper: f64) -> Checked<f64> {
    if !value.is_finite() {
        return Err(FeatureError("nonfinite context action evidence"));
    }
    Ok(clamp(value, lower, upper))
}

/// `min(a, b)` of floats: `b` only if it is smaller.
fn py_min(first: f64, second: f64) -> f64 {
    if second < first { second } else { first }
}

/// `max(a, b)` of floats: `b` only if it is greater.
fn py_max(first: f64, second: f64) -> f64 {
    if second > first { second } else { first }
}

fn flag(value: bool) -> u8 {
    u8::from(value)
}

fn count(text: &str) -> usize {
    pystr::len(text)
}

/// `text[-n:]`.
fn last(text: &str, n: usize) -> &str {
    pystr::slice(text, Some(-n.to::<i64>()), None)
}

/// `text[:n]`.
fn first(text: &str, n: usize) -> &str {
    pystr::slice(text, None, Some(n.to::<i64>()))
}

fn first_char(text: &str) -> &str {
    first(text, 1)
}

/// `int.bit_length()`.
fn bit_length(value: u64) -> i64 {
    i64::from(64 - value.leading_zeros())
}

fn clamp_int(value: i64, bound: i64) -> i64 {
    value.clamp(-bound, bound)
}

/// `max(-bands, min(bands, math.floor(delta / width)))`.
fn band(delta: f64, width: f64, bands: i64) -> i64 {
    ((delta / width).floor().clamp(-bands.to::<f64>(), bands.to::<f64>())).to::<i64>()
}

fn translate(text: &str, from: &str, to: &str) -> String {
    LayoutPair::default().translate(text, from, to).expect("the default layouts hold both names")
}

fn has_alpha(text: &str) -> bool {
    text.chars().any(ucd::isalpha)
}

/// Every Unicode character whose Python `casefold()` lies in `'а'..='я'` or equals `'ё'`.
fn cyrillic_letter(c: char) -> bool {
    matches!(c, 'А'..='я' | 'Ё' | 'ё' | '\u{1c80}'..='\u{1c86}')
}

/// Every Unicode character whose Python `casefold()` lies in `'а'..='я'`.
fn fold_cyrillic_plain(c: char) -> bool {
    matches!(c, 'А'..='я' | '\u{1c80}'..='\u{1c86}')
}

/// Every Unicode character whose Python `casefold()` lies in `'a'..='z'`.
fn fold_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, 'ß' | 'İ' | 'ſ' | 'ǰ' | '\u{1e96}'..='\u{1e9a}' | 'ẞ' | 'K' | '\u{fb00}'..='\u{fb06}')
}

fn all_cyrillic(text: &str) -> bool {
    text.chars().all(cyrillic_letter)
}

/// `"а" <= char <= "я" or char == "ё"` of a character already casefolded.
fn russian_letter(c: char) -> bool {
    ('а'..='я').contains(&c) || c == 'ё'
}

fn english_letter(c: char) -> bool {
    c.is_ascii_lowercase()
}

/// The words of `_WORDS = [^\W\d_]+(?:['’\-][^\W\d_]+)*`.
#[must_use]
pub fn words_of(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut iter = text.char_indices().peekable();
    while let Some((start, ch)) = iter.next() {
        if !ucd::re_letter(ch) {
            continue;
        }
        let mut end = start + ch.len_utf8();
        loop {
            while let Some(&(pos, next_ch)) = iter.peek() {
                if ucd::re_letter(next_ch) {
                    end = pos + next_ch.len_utf8();
                    iter.next();
                } else {
                    break;
                }
            }
            let Some(&(join_pos, join_ch)) = iter.peek() else {
                break;
            };
            if !matches!(join_ch, '\'' | '’' | '-') {
                break;
            }
            let after_join = join_pos + join_ch.len_utf8();
            let Some(next_ch) = text.get(after_join..).and_then(|rest| rest.chars().next()) else {
                break;
            };
            if !ucd::re_letter(next_ch) {
                break;
            }
            iter.next();
            iter.next();
            end = after_join + next_ch.len_utf8();
        }
        words.push(text.get(start..end).unwrap_or_default());
    }
    words
}

/// `re.findall("[a-z0-9]+", text)`.
fn ascii_tokens(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit())).filter(|part| !part.is_empty()).collect()
}

/// `re.findall(r"[^\W_]+", text)`.
fn alnum_tokens(text: &str) -> Vec<&str> {
    text.split(|c: char| !(ucd::re_w(c) && c != '_')).filter(|part| !part.is_empty()).collect()
}

/// `(text.split() or [""])[0]`.
fn first_word(text: &str) -> &str {
    pystr::split(text).first().copied().unwrap_or("")
}

/// `sorted(set(text))`.
fn sorted_chars(text: &str) -> Vec<char> {
    let mut chars: Vec<char> = text.chars().collect();
    chars.sort_unstable();
    chars.dedup();
    chars
}

fn char_count(text: &str, wanted: char) -> usize {
    text.chars().filter(|&c| c == wanted).count()
}

fn any_in(signs: &str, text: &str) -> bool {
    text.chars().any(|c| signs.contains(c))
}

fn script(text: &str) -> &'static str {
    let ru = text.chars().any(russian_letter);
    let en = text.chars().any(english_letter);
    if ru && en { "mixed" } else if ru { "ru" } else if en { "en" } else { NO_SCRIPT }
}

/// The script with more letters in `text`, as the line and context evidence names it.
fn dominant(text: &str) -> &'static str {
    let ru = text.chars().filter(|&c| russian_letter(c)).count();
    let en = text.chars().filter(|&c| english_letter(c)).count();
    if ru > en { "ru" } else if en > ru { "en" } else { NO_SCRIPT }
}

fn before_tail(item: &ContextEvidence) -> Cow<'_, str> {
    pystr::casefold_cow(last(&item.field.before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))
}

/// A dot between two Latin letters: the Latin reading is a domain or a file name (`sefan.ru`).
fn latin_dot(text: &str) -> bool {
    let mut prev2 = '\0';
    let mut prev1 = '\0';
    for c in text.chars() {
        if prev2.is_ascii_alphabetic() && prev1 == '.' && c.is_ascii_alphabetic() {
            return true;
        }
        prev2 = prev1;
        prev1 = c;
    }
    false
}

/// The names of a head, each as a feature of value 1 under the head's prefix and a suffix.
fn head_pairs<S: AsRef<str>>(prefix: &str, names: &[S], suffix: &str) -> Pairs {
    names.iter().map(|name| (format!("{prefix}{}{suffix}", name.as_ref()), 1.0)).collect()
}

/// What a head that answers its class alone measures, as features of that value under the head's prefix and a suffix: binary
/// orders between the counts of the two readings, and by how much the letters of one read better. Beside the same measures in
/// bands, each with a weight of its own, one weight for a whole measure is fitted by every question of the class, and a pair
/// far apart (`США` 17 orders, `CIF` 5) is answered surer than one the bands were cut at.
fn measures(prefix: &str, suffix: &str, orders: &[(&str, i64)], score_delta: f64) -> Checked<Pairs> {
    let mut pairs: Pairs = orders.iter().map(|&(name, order)| (format!("{prefix}measure:{name}{suffix}"), order.to::<f64>() / OWN_CLASS_ORDERS_UNIT)).collect();
    let score = bounded(score_delta, -OWN_CLASS_DELTA_BOUND, OWN_CLASS_DELTA_BOUND)? / OWN_CLASS_DELTA_UNIT;
    pairs.push((format!("{prefix}measure:score{suffix}"), score));
    Ok(pairs)
}

// ---------------------------------------------------------------- the shared features

fn characters(features: &mut FeatureArena, label: &str, text: &str, direction: &str) {
    use std::fmt::Write as _;
    if text.is_empty() {
        return;
    }
    // Callers slice `text` to at most `ACTION_FEATURE_WORD_MAX_CHARACTERS` (64) code points (`<= 256` UTF-8 bytes).
    let mut buf = [0_u8; ACTION_FEATURE_WORD_MAX_CHARACTERS * 4 + 2];
    buf[0] = b'^';
    buf[1..=text.len()].copy_from_slice(text.as_bytes());
    let total_bytes = 1 + text.len() + 1;
    buf[1 + text.len()] = b'$';
    let padded = std::str::from_utf8(&buf[..total_bytes]).expect("valid UTF-8");
    let mut offsets = [0usize; ACTION_FEATURE_WORD_MAX_CHARACTERS + 3];
    let mut char_len = 0usize;
    for (offset, _) in padded.char_indices() {
        offsets[char_len] = offset;
        char_len += 1;
    }
    offsets[char_len] = total_bytes;
    let mut prefix = StackStr::<24>::new();
    for &order in ACTION_FEATURE_NGRAM_ORDERS {
        let grams = (char_len + 1).saturating_sub(order);
        if grams == 0 {
            continue;
        }
        let step = 1.0 / grams.to::<f64>().sqrt();
        prefix.clear();
        write!(prefix, "{label}:char:{direction}:{order}:").expect("fits in StackStr<24>");
        for index in 0..grams {
            let gram = padded.get(offsets[index]..offsets[index + order]).unwrap_or_default();
            features.add_capped_parts(prefix.as_str(), gram, step, ACTION_FEATURE_CHARACTER_WEIGHT_CAP);
        }
    }
}

fn word_score(features: &mut FeatureArena, label: &str, score: Option<&ks_lang::WordScore>, known: bool) -> Checked<()> {
    features.insert_fmt(format_args!("{label}:known:{}", flag(known)), 1.0);
    let Some(score) = score else {
        features.insert_fmt(format_args!("{label}:score_missing"), 1.0);
        return Ok(());
    };
    if score.frequency < 0 {
        return Err(FeatureError("invalid context action frequency"));
    }
    let bound = ACTION_FEATURE_WORD_SCORE_BOUND;
    let value = bounded(score.value, -bound, bound)? / bound;
    let gram_ratio = bounded(score.gram_ratio, 0.0, 1.0)?;
    let ngram_score = bounded(score.ngram_score, -bound, bound)? / bound;
    let invalid_ratio = bounded(score.invalid_ratio, 0.0, 1.0)?;
    let raw_ngram_score = bounded(score.raw_ngram_score, -ACTION_FEATURE_RAW_NGRAM_SCORE_BOUND, 0.0)? / ACTION_FEATURE_RAW_NGRAM_SCORE_BOUND;
    let logfrequency = score.frequency.min(ACTION_FEATURE_FREQUENCY_CAP).to::<f64>().ln_1p() / ACTION_FEATURE_FREQUENCY_CAP.to::<f64>().ln_1p();
    features.insert_fmt(format_args!("{label}:value"), value);
    features.insert_fmt(format_args!("{label}:gram_ratio"), gram_ratio);
    features.insert_fmt(format_args!("{label}:ngram_score"), ngram_score);
    features.insert_fmt(format_args!("{label}:invalid_ratio"), invalid_ratio);
    features.insert_fmt(format_args!("{label}:raw_ngram_score"), raw_ngram_score);
    features.insert_fmt(format_args!("{label}:logfrequency"), logfrequency);
    features.insert_fmt(format_args!("{label}:exact:{}", flag(score.exact)), 1.0);
    features.insert_fmt(format_args!("{label}:spell_known:{}", flag(score.spell_known)), 1.0);
    Ok(())
}

/// How often a reading of the decided token occurs in one term table (`context_model.term_bucket`).
///
/// A training frame drawn with its counts dropped (`ContextEvidence.term_counts_dropped`) reads as uncounted: a term no
/// table holds (`webjs`) is what such a frame stands for, and its shape and context must decide it. The counts of the
/// words around the token are never dropped.
pub fn own_bucket(item: &ContextEvidence, text: &str, alphabet: &str, tables: &TermTables) -> &'static str {
    let bucket = term_bucket(text, alphabet, tables);
    if item.term_counts_dropped && bucket != "na" { "0" } else { bucket }
}

/// The words of a token of letters joined by hyphens, its edge signs aside (`ку-ку`, `pre-order`); None otherwise.
#[must_use]
pub fn joined_parts(text: &str) -> Option<Vec<&str>> {
    let stripped = pystr::strip_chars(text, TERM_EDGE_SIGNS);
    if !stripped.contains('-') {
        return None;
    }
    let parts: Vec<&str> = stripped.split('-').collect();
    parts.iter().all(|part| pystr::isalpha(part)).then_some(parts)
}

/// Where the word stands on its line, whether a reading opens sentences, how often each occurs.
///
/// context-v1 schema 7 decided by this evidence (`context_model.extract_context_features`), and the action scheme had
/// none of it. Replayed through the engine, the owner's own typing (field logs of 0.26-0.36.3) showed what that cost:
/// 0.37.0 left words in the other layout about twice as often as 0.36.3, and nearly all of them were what the term
/// tables tell apart - an English term typed in the Russian layout amid Russian prose (`зк` is never seen inside Russian
/// text, `pr` often), a common Russian word typed in the English layout after an English term (`dct` is no term, `все`
/// the commonest word), a Russian abbreviation that stays (`тз` is frequent in Russian text). The tables are the
/// packaged ones schema 7 reads (context-term-frequency.json), counted on public text; an artifact trained before these
/// features carries no weight for them and scores as it did.
fn term_features(features: &mut FeatureArena, item: &ContextEvidence, direction: &str, before: &str, after: &str, tables: &TermTables) {
    let (sk, tk) = (flag(item.source_known), flag(item.target_known));
    let (earlier, line) = match item.field.before.rfind('\n') {
        Some(at) => (Some(item.field.before.get(..at).unwrap_or_default()), item.field.before.get(at + 1..).unwrap_or_default()),
        None => (None, item.field.before.as_str()),
    };
    let state = if has_alpha(line) { "same" } else if earlier.is_some() { "newline" } else { "empty" };
    features.insert_fmt(format_args!("line:{state}:direction:{direction}"), 1.0);
    features.insert_fmt(format_args!("line:{state}:known:{sk}:{tk}:direction:{direction}"), 1.0);
    if state == "newline" {
        let previous_line = earlier.map_or("", |text| text.rsplit('\n').next().unwrap_or(""));
        let previous = pystr::casefold_cow(previous_line);
        features.insert_fmt(format_args!("line:newline:previous:{}:direction:{direction}", dominant(&previous)), 1.0);
    }
    if item.source_opening || item.target_opening {
        let (so, to) = (flag(item.source_opening), flag(item.target_opening));
        let alone = flag(pystr::strip(before).is_empty() && pystr::strip(after).is_empty());
        features.insert_fmt(format_args!("opening:{so}:{to}:direction:{direction}"), 1.0);
        features.insert_fmt(format_args!("opening:{so}:{to}:alone:{alone}:direction:{direction}"), 1.0);
        features.insert_fmt(format_args!("opening:{so}:{to}:line:{state}:direction:{direction}"), 1.0);
    }
    let (latin, cyrillic) = if item.source_group == 0 { (&item.original, &item.alternative) } else { (&item.alternative, &item.original) };
    if latin_dot(latin) {
        features.insert_fmt(format_args!("latin:dot:direction:{direction}"), 1.0);
    }
    if pystr::strip_chars(latin, "_").contains('_') {
        features.insert_fmt(format_args!("latin:underscore:direction:{direction}"), 1.0);
    }
    let cyrillic_known = if item.source_group == 1 { item.source_known } else { item.target_known };
    let latin_bucket = own_bucket(item, latin, "latin", tables);
    let cyrillic_bucket = if cyrillic_known { "lexicon" } else { own_bucket(item, cyrillic, "cyrillic", tables) };
    capitals_features(features, item, direction, before, cyrillic, cyrillic_known, tables);
    if latin_bucket != "na" || cyrillic_bucket != "na" {
        frequency_features(features, item, direction, (before, after, state), (latin, cyrillic), (latin_bucket, cyrillic_bucket), cyrillic_known, tables);
    }
    if !has_alpha(&item.original) {
        let digits = flag(item.original.chars().any(ucd::isdigit));
        let kind = if has_alpha(&item.alternative) { "letters" } else { "only" };
        features.insert_fmt(format_args!("signs:{kind}:direction:{direction}"), 1.0);
        features.insert_fmt(format_args!("signs:{kind}:digits:{digits}:direction:{direction}"), 1.0);
    }
}

/// A token of letters only, all capitals, three or more: whether its Cyrillic reading is a known word, how often
/// Russian text uses it, and the script of the text before it.
///
/// `WBC` after Russian prose reads `ЦИС`, which the lexicon knows (the `OpenSubtitles` supplement) and Russian text never
/// uses; `CIF` reads `США`, which Russian text uses all the time. Without a feature of their own, the frames teaching
/// that such a citation stays moved the weights every Latin token after Russian text shares, and short Latin keys of
/// Russian words (`f` for `а`) stayed with them.
fn capitals_features(features: &mut FeatureArena, item: &ContextEvidence, direction: &str, before: &str, cyrillic: &str, cyrillic_known: bool, tables: &TermTables) {
    let letters = &item.original;
    if count(letters) < ACTION_FEATURE_CAPITALS_MIN_LETTERS || !pystr::isalpha(letters) || !pystr::isupper(letters) {
        return;
    }
    let russian = own_bucket(item, cyrillic, "russian", tables);
    let known = flag(cyrillic_known);
    features.insert_fmt(format_args!("capitals:known:{known}:russian:{russian}:direction:{direction}"), 1.0);
    features.insert_fmt(format_args!("capitals:known:{known}:russian:{russian}:before:{}:direction:{direction}", dominant(before)), 1.0);
}

/// How often each reading occurs inside Russian text and in text of its own language.
///
/// Only for a token at least one of whose readings is a word the tables could count. A token with digits or inner signs
/// in both readings has no entry in either, and as one shared bucket such tokens all read like the Latin ones with
/// digits the corpus restores (`зь2` is `pm2`): `1С`, `2фа` and `а1` in Russian prose became `1C`, `2af` and `f1`. An
/// absent count is no evidence.
fn frequency_features(
    features: &mut FeatureArena, item: &ContextEvidence, direction: &str, surroundings: (&str, &str, &str), readings: (&str, &str),
    buckets: (&str, &str), cyrillic_known: bool, tables: &TermTables,
) {
    let (before, after, state) = surroundings;
    let (latin, cyrillic) = readings;
    let planned = item.after_origin == AfterOrigin::PlannedNextConversion;
    let dom_before = dominant(before);
    let dom_after = dominant(after);
    let after_kind = if planned { "next" } else { "after" };
    let mut latin_extra: Option<&'static str> = None;
    let mut cyrillic_extra: Option<&'static str> = None;
    if !item.inside && (!pystr::strip(before).is_empty() || !pystr::strip(after).is_empty()) {
        let english_bucket = own_bucket(item, latin, "english", tables);
        let russian_bucket = own_bucket(item, cyrillic, "russian", tables);
        if buckets.0 == "0" {
            latin_extra = Some(english_bucket);
        }
        if cyrillic_known {
            cyrillic_extra = Some(russian_bucket);
        }
        features.insert_fmt(format_args!("freq:english:{english_bucket}:direction:{direction}"), 1.0);
        features.insert_fmt(format_args!("freq:russian:{russian_bucket}:direction:{direction}"), 1.0);
        features.insert_fmt(format_args!("freq:english:{english_bucket}:russian:{russian_bucket}:direction:{direction}"), 1.0);
        features.insert_fmt(format_args!("freq:english:{english_bucket}:russian:{russian_bucket}:before:{dom_before}:{after_kind}:{dom_after}:direction:{direction}"), 1.0);
        features.insert_fmt(format_args!("freq:english:{english_bucket}:russian:{russian_bucket}:line:{state}:direction:{direction}"), 1.0);
    }
    let frequency = if item.inside { "inside:freq" } else { "freq" };
    let (l_sep, l_sub) = latin_extra.map_or(("", ""), |extra| (":", extra));
    let (c_sep, c_sub) = cyrillic_extra.map_or(("", ""), |extra| (":", extra));
    let (lb, cb) = buckets;
    features.insert_fmt(format_args!("{frequency}:latin:{lb}{l_sep}{l_sub}:direction:{direction}"), 1.0);
    features.insert_fmt(format_args!("{frequency}:cyrillic:{cb}{c_sep}{c_sub}:direction:{direction}"), 1.0);
    features.insert_fmt(format_args!("{frequency}:{lb}{l_sep}{l_sub}:{cb}{c_sep}{c_sub}:direction:{direction}"), 1.0);
    features.insert_fmt(format_args!("{frequency}:{lb}{l_sep}{l_sub}:{cb}{c_sep}{c_sub}:before:{dom_before}:{after_kind}:{dom_after}:direction:{direction}"), 1.0);
}

/// Whether a word can be asked again beside a next word kept as typed: a short word ended by a space, and a next word
/// of at most `PLANNED_CONTEXT_AFTER_MAX_CHARACTERS` with no space in it.
pub fn kept_context_reachable(original: &str, trigger: &str, boundary_text: &str, after: &str) -> bool {
    let length = count(original);
    0 < length
        && length <= KEPT_CONTEXT_WORD_MAX_CHARACTERS
        && trigger == "space"
        && boundary_text == " "
        && !after.is_empty()
        && count(after) <= PLANNED_CONTEXT_AFTER_MAX_CHARACTERS
        && !after.chars().any(ucd::isspace)
}

/// Describe each reading separately; no token-specific conversion rules.
pub fn extract_action_features(item: &ContextEvidence, tables: &TermTables) -> Checked<FeatureMap> {
    extract_action_features_with(item, tables, FeatureArena::to_index_map)
}

/// Extract action features into a reusable thread-local [`FeatureArena`] and pass the finished arena to `consume`.
pub(crate) fn extract_action_features_with<R>(
    item: &ContextEvidence, tables: &TermTables, consume: impl FnOnce(&FeatureArena) -> R,
) -> Checked<R> {
    extract_action_features_for(item, tables, FittedHeads::TODAY, consume)
}

/// What the heads of a model were fitted to read, where that changed: a model fitted before reads what it was fitted on.
#[derive(Clone, Copy)]
pub(crate) struct FittedHeads {
    /// The single-letter head is compact (`v92+`, no shared-feature copy) and not legacy (`v88` and earlier, shared-feature
    /// copy + `previous_word`/`next_word` buckets).
    pub(crate) compact_letter: bool,
    pub(crate) own_classes: OwnClasses,
    /// The second look is taken (`second_question`) with this lean of the rest of the model; None where the model has none, or
    /// the question is of an own class.
    pub(crate) second: Option<f64>,
    /// The head that speaks last is asked (`last_class`), which reads its own evidence alone, with this lean of what was answered
    /// before it; None where it is not.
    pub(crate) last: Option<f64>,
    /// The head that takes a conversion back is asked (`take_back_question`), which reads its own evidence alone, with this lean of the
    /// conversion; None where it is not.
    pub(crate) take_back: Option<f64>,
    /// The head of a word that is a whole message is asked (`whole_question`), after that one, which reads its own evidence alone, with this lean of
    /// what was answered; None where it is not.
    pub(crate) whole: Option<f64>,
    /// The head that knows slips is asked (`slip_back_question`), last of all, which reads its own evidence alone, with this lean of what was answered;
    /// None where it is not.
    pub(crate) slip_back: Option<f64>,
}

/// How a model answers a token in capitals typed in Russian letters (`upper_russian_question`), one whose parts a hyphen or a
/// slash joins (`serial_question`), one of two or three letters that is no common word (`clipped_question`), a short reply
/// typed in the English layout ended by a space (`reply_question`) and the keys of a Russian word with a sign among them typed with
/// the English layout on after Russian text (`sign_key_question`), the own classes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum OwnClasses {
    /// By all the rest of the model, as the models before v104 answer them, and as the lean below is read.
    Shared,
    /// By their heads alone, which read how far the rest of the model leans to the other reading (`Shared`), where that is
    /// known (`lean`): converting against keeping, in the exponent. Without `sign_tails` a question of the sign-tail head is one
    /// of the class it was of before that head.
    Alone { lean: Option<f64>, sign_tails: bool },
}

impl FittedHeads {
    pub(crate) const TODAY: FittedHeads = FittedHeads { compact_letter: true, own_classes: OwnClasses::Alone { lean: None, sign_tails: true }, second: None, last: None, take_back: None, whole: None, slip_back: None };
}

/// Extract action features as the heads of a model were fitted to read them.
pub(crate) fn extract_action_features_for<R>(
    item: &ContextEvidence, tables: &TermTables, heads: FittedHeads, consume: impl FnOnce(&FeatureArena) -> R,
) -> Checked<R> {
    with_two_arenas(|features, kept| {
        if let Some(lean) = heads.slip_back {
            reachable_direction(item)?;
            features.extend_pairs(slip_back_evidence(item, tables, Some(lean))?);
            return Ok(consume(features));
        }
        if let Some(lean) = heads.whole {
            reachable_direction(item)?;
            features.extend_pairs(whole_evidence(item, tables, Some(lean))?);
            return Ok(consume(features));
        }
        if let Some(lean) = heads.take_back {
            reachable_direction(item)?;
            features.extend_pairs(take_back_evidence(item, tables, Some(lean))?);
            return Ok(consume(features));
        }
        if let Some(lean) = heads.last {
            reachable_direction(item)?;
            let evidence = match last_class(&item.original, &item.alternative, item.source_group, [&item.field.before, &item.field.after], tables) {
                Some(DIGIT_KEYS_FEATURE_PREFIX) => digit_keys_evidence,
                Some(LONE_KEYS_FEATURE_PREFIX) => lone_keys_evidence,
                Some(FEW_KEYS_FEATURE_PREFIX) => few_keys_evidence,
                _ => latin_keys_evidence,
            };
            features.extend_pairs(evidence(item, tables, Some(lean))?);
            return Ok(consume(features));
        }
        if let OwnClasses::Alone { lean, sign_tails } = heads.own_classes
            && let Some(evidence) = own_class_evidence(item, tables, lean, sign_tails)?
        {
            features.extend_pairs(evidence);
            return Ok(consume(features));
        }
        let used_kept = fill_action_features(item, tables, heads.compact_letter, features, kept)?;
        let filled = if used_kept { kept } else { features };
        if let Some(lean) = heads.second {
            let evidence = second_evidence(item, filled, tables, lean)?;
            filled.extend_pairs(evidence);
        }
        Ok(consume(filled))
    })
}

/// The direction of a question the engine can ask, as its features name it; an error for any other question.
fn reachable_direction(item: &ContextEvidence) -> Checked<&'static str> {
    if item.source_group != 0 && item.source_group != 1 {
        return Err(FeatureError("invalid context action direction"));
    }
    let origin = item.after_origin;
    if item.before_origin == BeforeOrigin::PlannedPreviousReading && !matches!(origin, AfterOrigin::None | AfterOrigin::Field) {
        return Err(FeatureError("invalid left-context origin"));
    }
    if origin == AfterOrigin::KeptNextWord && !kept_context_reachable(&item.original, &item.trigger, &item.boundary_text, &item.field.after) {
        return Err(FeatureError("unreachable kept right context"));
    }
    if origin == AfterOrigin::PlannedNextConversion {
        let length = count(&item.original);
        if !(0 < length && length <= PLANNED_CONTEXT_WORD_MAX_CHARACTERS)
            || item.trigger != "space"
            || item.boundary_text != " "
            || item.field.after.is_empty()
            || count(&item.field.after) > PLANNED_CONTEXT_AFTER_MAX_CHARACTERS
            || item.field.after.chars().any(ucd::isspace)
        {
            return Err(FeatureError("unreachable planned right context"));
        }
    }
    Ok(if item.source_group == 0 { "0" } else { "1" })
}

/// The prefix of the head of the own class (`OwnClasses`) a question is of, None outside them.
pub fn own_class(item: &ContextEvidence, tables: &TermTables) -> Result<Option<&'static str>, FeatureError> {
    own_class_among(item, tables, true)
}

/// `own_class`, the sign-tail head's class among them or not (`sign_tails`): what it does not convert is of the class it was of
/// before that head.
pub(crate) fn own_class_among(item: &ContextEvidence, tables: &TermTables, sign_tails: bool) -> Result<Option<&'static str>, FeatureError> {
    let (original, alternative, before) = (&item.original, &item.alternative, &item.field.before);
    Ok(if upper_russian_question(original, alternative, before, tables)? {
        Some(UPPER_RUSSIAN_FEATURE_PREFIX)
    } else if clipped_question(original, alternative, before, tables)? {
        Some(CLIPPED_FEATURE_PREFIX)
    } else if serial_question(original, before) {
        Some(SERIAL_FEATURE_PREFIX)
    } else if reply_question(original, alternative, before, &item.field.after, &item.trigger, &item.literal_tail, tables)? {
        Some(REPLY_FEATURE_PREFIX)
    } else if sign_tails && sign_tail_question(original, alternative, item.source_group, before, sign_tail_keys(&item.literal_tail, &item.boundary_text), tables) {
        Some(SIGN_TAIL_FEATURE_PREFIX)
    } else if sign_key_question(original, alternative, before, tables) {
        Some(SIGN_KEY_FEATURE_PREFIX)
    } else if keys_question(original, alternative, before, tables) {
        Some(KEYS_FEATURE_PREFIX)
    } else {
        None
    })
}

/// The prefix of the head that speaks last in a question, after all the rest of the model: that of the keys of a Latin name
/// (`latin_keys_question`), that of letters and digits typed in the other layout (`digit_keys_question`), that of a letter alone
/// (`lone_keys_question`) or that of a short word of both languages (`few_keys_question`), between the text before and after; None outside them.
pub fn last_class(original: &str, alternative: &str, group: i64, [before, after]: [&str; 2], tables: &TermTables) -> Option<&'static str> {
    if digit_keys_question(original, alternative, group, before) {
        Some(DIGIT_KEYS_FEATURE_PREFIX)
    } else if latin_keys_question(original, alternative, group, before, tables) {
        Some(LATIN_KEYS_FEATURE_PREFIX)
    } else if lone_keys_question(original, alternative, group, before) {
        Some(LONE_KEYS_FEATURE_PREFIX)
    } else if few_keys_question(original, alternative, group, [before, after], tables) == Ok(true) {
        Some(FEW_KEYS_FEATURE_PREFIX)
    } else {
        None
    }
}

/// Whether a head of the keys of words may be asked of a token (`own_class_among`, `latin_keys_question`), which reads the two
/// readings that are one typo from a word (`ContextEvidence::source_typo`, `target_typo`). `keys_after` is `sign_tail_keys`.
pub fn reads_typos(original: &str, alternative: &str, group: i64, before: &str, keys_after: &str, tables: &TermTables) -> bool {
    sign_tail_question(original, alternative, group, before, keys_after, tables)
        || sign_key_question(original, alternative, before, tables)
        || keys_question(original, alternative, before, tables)
        || latin_keys_question(original, alternative, group, before, tables)
}

/// The evidence of the classes whose heads answer alone, or None outside them. Beside the shared features a head has to
/// outvote weights that know words by their letters and not abbreviations: `президент ФК` and `страны ЕС` leaned to `AR` and
/// `TC` by 11 in the exponent, `в США` to `США` by 6, and weights that outvoted the one turned the other. The lean is a piece
/// of evidence instead, worth what the counts beside it say it is.
fn own_class_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>, sign_tails: bool) -> Checked<Option<Pairs>> {
    let evidence = match own_class_among(item, tables, sign_tails)? {
        Some(UPPER_RUSSIAN_FEATURE_PREFIX) => capitals_evidence,
        // The head of clipped words answers after the rest of the model, which it takes back: with no lean there is nothing to.
        Some(CLIPPED_FEATURE_PREFIX) if lean.is_none() => return Ok(None),
        Some(CLIPPED_FEATURE_PREFIX) => clipped_evidence,
        Some(REPLY_FEATURE_PREFIX) => reply_evidence,
        // The heads of the keys of signs answer where the rest of the model does not convert: with no lean they are not asked.
        Some(SIGN_KEY_FEATURE_PREFIX | KEYS_FEATURE_PREFIX | SIGN_TAIL_FEATURE_PREFIX) if lean.is_none() => return Ok(None),
        Some(SIGN_KEY_FEATURE_PREFIX) => sign_key_evidence,
        Some(KEYS_FEATURE_PREFIX) => keys_evidence,
        Some(SIGN_TAIL_FEATURE_PREFIX) => sign_tail_evidence,
        Some(_) => serial_evidence,
        None => return Ok(None),
    };
    reachable_direction(item)?;
    evidence(item, tables, lean).map(Some)
}

/// The lean of the rest of the model as evidence of an own class under the head's prefix and a suffix: in bands, alone and
/// beside each of the names given, and as a measure.
fn lean_evidence(prefix: &str, suffix: &str, lean: Option<f64>, beside: &[&String]) -> Checked<Pairs> {
    let Some(lean) = lean else { return Ok(Vec::new()) };
    let banded = format!("lean:{}", band(lean, OWN_CLASS_LEAN_BAND_WIDTH, OWN_CLASS_LEAN_BANDS));
    let names: Vec<String> = beside.iter().map(|name| format!("{banded}:{name}")).chain([banded.clone()]).collect();
    let mut pairs = head_pairs(prefix, &names, suffix);
    pairs.push((format!("{prefix}measure:lean{suffix}"), bounded(lean, -OWN_CLASS_LEAN_BOUND, OWN_CLASS_LEAN_BOUND)? / OWN_CLASS_LEAN_UNIT));
    Ok(pairs)
}

fn fill_action_features(
    item: &ContextEvidence, tables: &TermTables, compact_letter_head: bool, features: &mut FeatureArena, kept: &mut FeatureArena,
) -> Checked<bool> {
    let direction = reachable_direction(item)?;
    let origin = item.after_origin;
    let origin_name = origin.as_str();
    let length = ACTION_FEATURE_LENGTH_BUCKET_MAX_CHARACTERS.min(count(&item.original).max(count(&item.alternative)));
    let baseline = flag(item.baseline_convert);
    let bound = ACTION_FEATURE_WORD_SCORE_BOUND;
    let before_raw = last(&item.field.before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS);
    let after_raw = first(&item.field.after, ACTION_FEATURE_AFTER_CONTEXT_CHARACTERS);
    let before_folded = pystr::casefold_cow(before_raw);
    let after_folded = pystr::casefold_cow(after_raw);
    let score_delta = bounded(item.score_delta, -bound, bound)? / bound;
    features.insert("bias", 1.0);
    features.insert_fmt(format_args!("direction:{direction}"), 1.0);
    features.insert_fmt(format_args!("baseline:{baseline}"), 1.0);
    features.insert_fmt(format_args!("length:{length}"), 1.0);
    features.insert_fmt(format_args!("baseline:{baseline}:length:{length}"), 1.0);
    features.insert_fmt(format_args!("known:{}:{}:length:{length}", flag(item.source_known), flag(item.target_known)), 1.0);
    features.insert_fmt(format_args!("identifier:{}:{}", flag(item.source_identifier), flag(item.target_identifier)), 1.0);
    features.insert_fmt(format_args!("role:{}", first(item.field.role.as_str(), ACTION_FEATURE_FIELD_LABEL_MAX_CHARACTERS)), 1.0);
    features.insert_fmt(format_args!("trigger:{}", first(&item.trigger, ACTION_FEATURE_FIELD_LABEL_MAX_CHARACTERS)), 1.0);
    features.insert("score_delta", score_delta);
    features.insert_fmt(format_args!("after_origin:{origin_name}"), 1.0);
    features.insert_fmt(format_args!("after_origin:{origin_name}:direction:{direction}:length:{length}"), 1.0);
    features.insert_fmt(format_args!("after_origin:{origin_name}:script:{}:direction:{direction}:length:{length}", script(&after_folded)), 1.0);
    if item.source_identifier || item.target_identifier {
        // Only an identifier reading carries new information; without one these combinations would merely duplicate the
        // length, direction and left-context evidence and double their learned weight.
        let (si, ti) = (flag(item.source_identifier), flag(item.target_identifier));
        features.insert_fmt(format_args!("identifier:{si}:{ti}:direction:{direction}"), 1.0);
        features.insert_fmt(format_args!("identifier:{si}:{ti}:length:{length}"), 1.0);
        features.insert_fmt(format_args!("identifier:{si}:{ti}:before:{}", script(&before_folded)), 1.0);
    }
    let mut source_case = "none";
    for (label, raw, score, known, identifier) in [
        ("source", &item.original, item.source_score.as_ref(), item.source_known, item.source_identifier),
        ("target", &item.alternative, item.target_score.as_ref(), item.target_known, item.target_identifier),
    ] {
        let raw = first(raw, ACTION_FEATURE_WORD_MAX_CHARACTERS);
        let folded = pystr::casefold_cow(raw);
        let normalized = ks_text::normalize::nfc_cow(&folded);
        let text = first(&normalized, ACTION_FEATURE_WORD_MAX_CHARACTERS);
        characters(features, label, text, direction);
        word_score(features, label, score, known)?;
        features.insert_fmt(format_args!("{label}:identifier:{}", flag(identifier)), 1.0);
        let all_alpha = pystr::isalpha(raw);
        let case_of = |letters: &str| {
            if letters.is_empty() {
                "none"
            } else if pystr::isupper(letters) {
                "upper"
            } else if pystr::islower(letters) {
                "lower"
            } else if pystr::istitle(letters) {
                "title"
            } else {
                "mixed"
            }
        };
        let case = if all_alpha {
            case_of(raw)
        } else {
            let letters: String = raw.chars().filter(|&c| ucd::isalpha(c)).collect();
            case_of(&letters)
        };
        if label == "source" {
            source_case = case;
        }
        let raw_length = count(raw).max(1).to::<f64>();
        features.insert_fmt(format_args!("{label}:case:{case}"), 1.0);
        features.insert_fmt(format_args!("{label}:script:{}", script(text)), 1.0);
        let text_len = count(text);
        if text_len != 0 {
            features.insert_fmt(format_args!("{label}:length"), text_len.to::<f64>() / ACTION_FEATURE_WORD_MAX_CHARACTERS.to::<f64>());
        }
        if !all_alpha {
            let digit_count = raw.chars().filter(|&c| ucd::isdigit(c)).count();
            if digit_count != 0 {
                features.insert_fmt(format_args!("{label}:digits"), digit_count.to::<f64>() / raw_length);
            }
            for mark in ",.;[]'’`-_/@\\=<>\"".chars() {
                let n = char_count(raw, mark);
                if n != 0 {
                    features.insert_fmt(format_args!("{label}:mark:{:04x}", mark.to::<u32>()), n.to::<f64>() / raw_length);
                }
            }
        }
    }
    for (label, raw, folded) in [("before", before_raw, before_folded.as_ref()), ("after", after_raw, after_folded.as_ref())] {
        let text = ks_text::normalize::nfc_cow(folded);
        let kind = script(&text);
        features.insert_fmt(format_args!("{label}:script:{kind}:direction:{direction}"), 1.0);
        features.insert_fmt(format_args!("{label}:script:{kind}:direction:{direction}:length:{length}"), 1.0);
        let words = words_of(&text);
        let neighbours: &[&str] = if label == "before" {
            &words[words.len().saturating_sub(ACTION_FEATURE_NEIGHBOUR_WORD_COUNT)..]
        } else {
            &words[..words.len().min(ACTION_FEATURE_NEIGHBOUR_WORD_COUNT)]
        };
        for word in neighbours {
            characters(features, label, first(word, ACTION_FEATURE_NEIGHBOUR_WORD_MAX_CHARACTERS), direction);
        }
        let whitespace = if label == "before" {
            raw.get(pystr::rstrip(raw).len()..).unwrap_or_default()
        } else {
            raw.get(..raw.len() - pystr::lstrip(raw).len()).unwrap_or_default()
        };
        let whitespace = first(whitespace, ACTION_FEATURE_WHITESPACE_MAX_CHARACTERS);
        let ws_len = count(whitespace);
        if ws_len != 0 {
            let limit = ACTION_FEATURE_WHITESPACE_MAX_CHARACTERS.to::<f64>();
            features.insert_fmt(format_args!("{label}:space_count"), ws_len.to::<f64>() / limit);
            for c in sorted_chars(whitespace) {
                features.insert_fmt(format_args!("{label}:space:{:04x}", c.to::<u32>()), char_count(whitespace, c).to::<f64>() / limit);
            }
        }
    }
    let short = ACTION_FEATURE_SHORT_TEXT_CHARACTERS.to::<f64>();
    let tail = first(&item.literal_tail, ACTION_FEATURE_SHORT_TEXT_CHARACTERS);
    let tail_len = count(tail);
    if tail_len != 0 {
        features.insert("tail:length", tail_len.to::<f64>() / short);
    }
    if count(&item.literal_tail) > ACTION_FEATURE_SHORT_TEXT_CHARACTERS {
        features.insert("tail:overflow", 1.0);
    }
    for c in sorted_chars(tail) {
        features.insert_fmt(format_args!("tail:char:{:04x}", c.to::<u32>()), char_count(tail, c).to::<f64>() / short);
    }
    let boundary = first(&item.boundary_text, ACTION_FEATURE_SHORT_TEXT_CHARACTERS);
    let boundary_len = count(boundary);
    if boundary_len != 0 {
        features.insert("boundary:length", boundary_len.to::<f64>() / short);
    }
    if count(&item.boundary_text) > ACTION_FEATURE_SHORT_TEXT_CHARACTERS {
        features.insert("boundary:overflow", 1.0);
    }
    if pystr::isspace(boundary) {
        features.insert("boundary:isspace", 1.0);
    }
    for c in sorted_chars(boundary) {
        features.insert_fmt(format_args!("boundary:char:{:04x}", c.to::<u32>()), char_count(boundary, c).to::<f64>() / short);
    }
    let application = pystr::casefold_cow(&item.field.application);
    for part in ascii_tokens(first(&application, ACTION_FEATURE_APPLICATION_NAME_CHARACTERS)).into_iter().take(ACTION_FEATURE_APPLICATION_TOKEN_COUNT) {
        features.insert_fmt(format_args!("app:{part}"), 1.0);
    }
    for (label, value) in [("baseline:probability", item.model_probability), ("baseline:threshold", item.model_threshold)] {
        if let Some(value) = value {
            features.insert(label, bounded(value, 0.0, 1.0)?);
            features.insert_fmt(format_args!("{label}:present"), 1.0);
        }
    }
    if let (Some(probability), Some(threshold)) = (item.model_probability, item.model_threshold) {
        features.insert("baseline:margin", bounded(probability - threshold, -1.0, 1.0)?);
    }
    let ortho_bound = ACTION_FEATURE_ORTHO_SCORE_BOUND;
    for (label, value) in [("ortho:score", item.ortho_score), ("ortho:threshold", item.ortho_threshold)] {
        if let Some(value) = value {
            features.insert(label, bounded(value, -ortho_bound, ortho_bound)? / ortho_bound);
            features.insert_fmt(format_args!("{label}:present"), 1.0);
        }
    }
    if let (Some(score), Some(threshold)) = (item.ortho_score, item.ortho_threshold) {
        let margin = bounded(score - threshold, -ortho_bound, ortho_bound)? / ortho_bound;
        features.insert("ortho:margin", margin);
        // The threshold belongs to the frozen orthographic model. Its side is evidence with learned coefficients,
        // alongside the continuous margin.
        let side = if margin > 0.0 { "positive" } else if margin < 0.0 { "negative" } else { "zero" };
        let sk = flag(item.source_known);
        features.insert_fmt(format_args!("ortho:side:{side}:direction:{direction}:source_known:{sk}"), 1.0);
        features.insert_fmt(format_args!("ortho:side:{side}:direction:{direction}:source_known:{sk}:case:{source_case}"), 1.0);
        let context_script = script(&before_folded);
        // Orthographic evidence may differ by language and lexical support. Both slopes are learned; neither licenses a
        // conversion by itself.
        for (sign, value) in [("positive", py_max(0.0, margin)), ("negative", py_min(0.0, margin))] {
            features.insert_fmt(format_args!("ortho:{sign}:direction:{direction}"), value);
            features.insert_fmt(format_args!("ortho:{sign}:direction:{direction}:source_known:{sk}:context:{context_script}"), value);
        }
    }
    term_features(features, item, direction, &before_folded, &after_folded, tables);
    heads(item, direction, compact_letter_head, features, kept, tables)
}

/// The heads' questions, in the order the Python asks them, over the shared features.
/// Returns `true` when the result lives in `kept` (`AfterOrigin::KeptNextWord`), `false` when it lives in `features`.
fn heads(
    item: &ContextEvidence, direction: &str, compact_letter_head: bool, features: &mut FeatureArena, kept: &mut FeatureArena, tables: &TermTables,
) -> Checked<bool> {
    let origin = item.after_origin;
    let letter = compact_letter_head.then(|| letter_anchor_for(&item.original, &item.alternative, &item.field.before)).flatten();
    let legacy_letter = !compact_letter_head && letter_question_legacy(&item.original, &item.alternative, &item.field.before);
    if origin == AfterOrigin::KeptNextWord {
        // A waiting word whose next word stayed as typed is a question of its own: the same evidence, its own weights
        // (KEPT_FEATURE_PREFIX). Sharing them, the question took the weights of the converted-neighbour frames and
        // turned `еще` before `поищу` into `tot`.
        features.copy_prefixed_nonzero_into(KEPT_FEATURE_PREFIX, kept);
        if let Some((anchor, last_word, after_version)) = letter {
            // The kept-neighbour frames hold no word of one letter, and the question answered `keep` at p=1.00 for `b`
            // before `redis` in `nats b redis` (`nats и redis`, the owner's typing). No full copy of the shared lexical
            // word features, so the head generalizes across unseen names instead of memorizing training contexts.
            kept.extend_pairs(letter_evidence(item, anchor, last_word, after_version, direction, tables));
        } else if legacy_letter {
            kept.push_prefixed_nonzero(LETTER_FEATURE_PREFIX, kept.len());
            kept.extend_pairs(letter_evidence_legacy(item, direction, tables));
        }
        if variable_question(&item.original, &item.alternative, &item.field.before, &item.trigger) {
            // Nor a letter after a word of Cyrillic letters: the variable head answers there too.
            kept.extend_pairs(variable_evidence(item, tables));
        }
        if sign_question(&item.original, &item.alternative, &item.field.before, &item.field.after, &item.trigger, origin) {
            // And a sign after such a letter is evidence the variable head reads as no script at all: asked with `=`
            // after it, `ч` of `для ч = 0` was kept at p=0.95 (the sign head).
            kept.extend_pairs(sign_evidence(item, tables));
        }
        if alnum_question(&item.original, &item.alternative, &item.field.before, tables)? {
            // Nor a token of letters and digits: asked again with `как` kept after it, the question kept `м67` at p=1.00
            // where `v67` was meant (the owner's typing).
            kept.extend_pairs(alnum_evidence(item, tables)?);
        } else if numbered_question(&item.original, &item.alternative, &item.field.before, tables)? {
            kept.extend_pairs(numbered_evidence(item, tables)?);
        }
        if cyrletter_question(&item.original, &item.alternative, &item.field.before, &item.trigger) {
            // Nor a Latin letter meant as a Russian word of one letter after Russian text, waiting before a word typed in
            // the Russian layout (`d когда`): the Cyrillic-letter head answers it beside every next word.
            kept.push_prefixed_nonzero(CYRLETTER_FEATURE_PREFIX, kept.len());
            kept.extend_pairs(cyrletter_evidence(item, direction, tables));
        }
        if digit_dot_question(&item.original, &item.alternative, &item.trigger) {
            // Nor digits with `ю` waiting before a word kept as typed (`2ю потом`, `1ю5ю3 и`): the digit-dot head answers
            // there too.
            kept.push_prefixed_nonzero(DIGIT_DOT_FEATURE_PREFIX, kept.len());
            kept.extend_pairs(digit_dot_evidence(item, direction, tables));
        }
        if upper_question(&item.original, &item.alternative, &item.field.before, tables)? {
            // Nor a token in capitals waiting before a word kept as typed: `ФШ` (`AI`) before `курс` was left a suggestion
            // at p=0.53 by the kept-neighbour weights alone. The upper-case head answers it beside every next word.
            kept.extend_pairs(upper_evidence(item, direction, tables)?);
        }
        return Ok(true);
    }
    let result = features;
    result.retain(|_, value| value != 0.0);
    let base_len = result.len();
    if capitals_question(&item.original, &item.field.before) {
        // The class the capitals head answers: its features once more under their own names, beside the shared ones, so
        // a head fitted onto a frozen model moves no decision outside the class. `BP` in English prose read `ИЗ` at
        // p=0.997, and the frames that kept it moved the weights the Latin keys of `не` and `что` share (`yt`, `xnj`
        // stayed as typed).
        result.push_prefixed_nonzero(CAPITALS_FEATURE_PREFIX, result.len());
    }
    if cyrletter_question(&item.original, &item.alternative, &item.field.before, &item.trigger) {
        // A Latin letter whose Cyrillic reading is a Russian word of one letter, after Russian text: every one-letter
        // row of the corpus sits in quarantine, and the frozen model's verdict on `d` in `разрабатывал и d документ` was
        // no opinion (convert at p=0.998 in the owner's field, keep at 0.93 on public text). The Cyrillic-letter head
        // answers it.
        result.push_prefixed_nonzero(CYRLETTER_FEATURE_PREFIX, base_len);
        result.extend_pairs(cyrletter_evidence(item, direction, tables));
    }
    if digit_dot_question(&item.original, &item.alternative, &item.trigger) {
        // Digits with `ю` typed in the Russian layout: a lone letter to the frozen model, which waited on `2ю` at p=0.999
        // where `2.` was meant (the owner's typing), and left `1ю5ю3` a suggestion, its reading `1.5.3` holding no letter the
        // weights know. The digit-dot head answers it.
        result.push_prefixed_nonzero(DIGIT_DOT_FEATURE_PREFIX, base_len);
        result.extend_pairs(digit_dot_evidence(item, direction, tables));
    }
    if quote_question(&item.original, &item.alternative, &item.trigger) {
        // `@` and Latin letters whose other reading is a quotation mark and Cyrillic letters: the frozen model left `@Z`
        // where `"Я` opened a Russian message begun in the other layout. The quote head answers it.
        result.push_prefixed_nonzero(QUOTE_FEATURE_PREFIX, base_len);
        result.extend_pairs(quote_evidence(item, direction, tables));
    }
    if dash_question(&item.original, &item.alternative, &item.trigger) {
        // A command-line flag in either layout: the frozen model read its leading sign, and `-v` after `git` became `-м`
        // at p=0.9995 (the owner's typing). The dash head answers it.
        result.push_prefixed_nonzero(DASH_FEATURE_PREFIX, base_len);
        result.extend_pairs(dash_evidence(item, direction, tables));
    }
    if resume_question_for(&item.original, &item.alternative, &item.field.before, &item.field.after, origin, compact_letter_head) {
        // A short word right after Latin text asked again once its next word is planned for conversion: no head answered
        // it, and with Hunspell, which knows `f` and `z` as English words, the frozen model kept `а` in `seek() , f там`
        // and `я` in `TSet - z использовал` (the resume head).
        result.push_prefixed_nonzero(RESUME_FEATURE_PREFIX, base_len);
        result.extend_pairs(resume_evidence(item, direction, tables));
    }
    if alone_question(&item.original, &item.alternative, &item.field.before, &item.field.after, &item.trigger, tables)? {
        // The class the lone-word head answers, in the same way: every corpus frame of it was deferred, so the frozen
        // model waits on `гш` alone and never converts it to `ui`. The head also reads how often each reading occurs,
        // which the shared features leave out for a word with nothing around it: `ой` (Russian prose, 1298 times) and
        // `гш` (never) were the same to it.
        result.push_prefixed_nonzero(ALONE_FEATURE_PREFIX, result.len());
        result.extend_pairs(alone_counts(item, direction, tables));
    }
    if start_question(&item.original, &item.alternative, &item.field.before, &item.field.after) {
        // The class the message-start head answers, in the same way. With nothing around the word the shared features
        // leave out how often each reading occurs in prose, and a rare Russian word opening a message was converted on
        // its letters alone; the head reads both prose counts and the score delta beyond the shared feature's bound.
        result.push_prefixed_nonzero(START_FEATURE_PREFIX, result.len());
        result.extend_pairs(start_evidence(item, direction, tables));
    }
    if let Some(means) = feel_question(item, tables) {
        // The class the feel head answers: a word of that class no lexicon and no identifier index knows in either
        // reading, which a person reads by its letters. The frozen model read the letters only as the orthotactic total,
        // the sum of the keys: `гупшуп` typed as meant became `uegieg`, and made-up Russian words typed in the English
        // layout at text start stayed Latin where their Russian reading fit Russian better a key at a time.
        result.extend_pairs(feel_evidence(means, direction));
    }
    if let Some((anchor, last_word, after_version)) = letter {
        // The class the single-letter head answers, without copying noisy lexical word features from the shared set.
        result.extend_pairs(letter_evidence(item, anchor, last_word, after_version, direction, tables));
    } else if legacy_letter {
        result.push_prefixed_nonzero(LETTER_FEATURE_PREFIX, result.len());
        result.extend_pairs(letter_evidence_legacy(item, direction, tables));
    }
    if abbreviation_question(&item.original, &item.alternative, &item.field.before, tables) {
        // The class the abbreviation head answers. After Russian prose the frozen model turned abbreviations Russian text
        // uses into the Latin readings they spell (`страны ЕС приняли` became `страны TC приняли`). Unlike the other heads
        // it reads no copy of the shared features: the corpus holds a few hundred kinds of abbreviation, and a head
        // reading their letter n-grams learned those kinds by heart and turned `ТЗ` into `NP`. It reads what tells the
        // kinds apart instead: how often each reading occurs.
        result.extend_pairs(head_pairs(ABBREVIATION_FEATURE_PREFIX, &abbreviation_names(item, tables), &format!(":direction:{direction}")));
    }
    if latin_abbreviation_question(&item.original, &item.alternative, &item.field.before, tables) {
        // The same abbreviation after Latin text, the Latin-context abbreviation head's class: the same counts, and how
        // often the word before it occurs in English prose and in Russian technical text, which tell a sentence of English
        // prose from a command or an identifier (`/designv2 ТЗ`, the owner's typing).
        result.extend_pairs(latin_abbreviation_evidence(item, direction, tables));
    }
    if !item.source_known && unknown_question(&item.original, &item.field.before, tables) {
        // The class the unknown-token head answers: its features once more under their own names, beside the shared
        // ones, and evidence of its own. After Russian prose the frozen model kept a token no table counts as Russian
        // slang or a Latin citation, and the words typed in the wrong layout with it: `цуиоы` (`webjs`) at p=0.94 with
        // `webjs` typed right earlier in the same field, `мгуоы` (`vuejs`), `реьч` (`htmx`) (the owner's typing,
        // 13.10.2026), and the last word of a short Russian message, a word no table counts, typed in the English layout
        // (test v56).
        result.push_prefixed_nonzero(UNKNOWN_FEATURE_PREFIX, base_len);
        result.extend_pairs(unknown_evidence(item));
    }
    if joined_question(&item.original) {
        // The class the joined-token head answers: its features once more under their own names, beside the shared ones,
        // and evidence of its own. No term table counts such a token, so the shared features read no count of it at all,
        // and the frozen model kept `Re-re!` after a Russian sentence, meant as `Ку-ку!`, at p=0.99 (sealed test v58,
        // both pairs); the head reads the counts of its words.
        result.push_prefixed_nonzero(JOINED_FEATURE_PREFIX, base_len);
        result.extend_pairs(joined_evidence(item, tables));
    }
    if brief_question(&item.original, &item.alternative, &item.field.before, &item.field.after, tables)?
        && (if item.source_known { brief_dominant(&item.original, &item.alternative, tables) } else { brief_settled(&item.original, &item.alternative, tables) })
    {
        // The class the short-message head answers: a short reply typed in the English layout, which the frozen model kept
        // or left waiting for a next word that never came (`ytn` for `нет`). The head reads how often each reading
        // occurs, the boundary and the case, and no copy of the shared features: with one it learned that a known Latin
        // word stays, and kept `vs` sent alone for `мы` (experiment E6). It answers only a token whose counts settle it:
        // a pair both readings count (`ij` and `шо`, `ds` and `вы`) stays with the frozen model, which turned no Russian
        // reply into Latin (candidate v63e), and so does a token a lexicon of the profile knows as typed, unless its
        // Russian reading outnumbers it by far (`jr` and `ок`, brief_dominant).
        result.extend_pairs(brief_evidence(item, tables));
    }
    if known_reply_question(&item.original, &item.alternative, &item.field.before, &item.field.after, tables)? {
        // A short message whose Russian reading outnumbers its keys by far: the frozen model suggested a look at `jr` sent
        // alone in Telegram for `ок`, the short-message head answering it or not. The known-reply head answers it.
        result.extend_pairs(known_reply_evidence(item));
    }
    if tail_question(&item.original, &item.literal_tail, item.source_group) {
        // A word asked with the signs typed after it: the frozen model kept `idf` with `/` after it, typed for `шва.`, at
        // p 0.91, and converted `B` with `".` and `Br` with `.` after a Russian word, signs whose keys type letters in the
        // other layout (rehearsals of cycle v104). The tail head reads what the keys of the signs type there.
        result.extend_pairs(tail_evidence(item));
    }
    if variable_question(&item.original, &item.alternative, &item.field.before, &item.trigger) {
        // The class the variable head answers: a letter of the Russian layout after a word of Cyrillic letters that is no
        // Russian word of one letter. Every single-letter row of the corpus sits in quarantine, and the frozen model's
        // verdict on such a letter is no opinion: it turned `ч` into `x` in the owner's chat and kept `т` for `n` in
        // `результат n - 1`; the lone-letter refusal (context_policy) kept the conversions it got right too.
        result.extend_pairs(variable_evidence(item, tables));
    }
    if dotted_question(&item.original, &item.alternative) {
        // The class the dotted-abbreviation head answers: no frame of the corpus types `т.к.` in the English layout, and
        // the frozen model kept `n/r/` at p=1.00 as a path would be kept (the developer-chat development set).
        result.extend_pairs(dotted_evidence(item, tables)?);
    }
    if alnum_question(&item.original, &item.alternative, &item.field.before, tables)? {
        // The class the letters-and-digits head answers: the shared features read every digit as one class, and the
        // frozen model left `м67` for `v67` a suggestion and kept `x64` typed in the Russian layout as `ч64`; its
        // conversions of a token of one letter the lone-letter refusal kept as well (context_policy).
        result.extend_pairs(alnum_evidence(item, tables)?);
    } else if numbered_question(&item.original, &item.alternative, &item.field.before, tables)? {
        // The same with two letters or more, a class of its own: the frozen model turned `100мс` into `100vc`.
        result.extend_pairs(numbered_evidence(item, tables)?);
    }
    if hypothesis_question(item) {
        // The class the hypothesis head answers: the next word of a waiting word asked with that word's other reading
        // before it. The frozen model read the reading as typed text, and a word that is no word of either layout went the
        // reading's way: `тыв` (a typo of `ты`) after `tot ` became `nsd` at p=1.00, and `еще тыв` became `tot nsd` (the
        // owner's typing, 22.10.2026).
        result.extend_pairs(hypothesis_evidence(item, tables));
    } else if !item.source_known && !item.source_identifier && slip_question(&item.original, &item.field.before, tables) {
        // The class the slip head answers: a word of Russian prose typed with the English layout on after a line of
        // Russian text, whose Latin reading no lexicon, identifier index or table of Latin text supports. The frozen model
        // left such a word a suggestion just under the threshold, which no pause settles (`я cgtie` for `я спешу`), or
        // kept it (`волк pfdsk` for `волк завыл`): its keep weights for unknown Latin tokens after Russian prose pulled
        // them down.
        result.extend_pairs(slip_evidence(item, tables));
    } else if short_question(&item.original, &item.field.before, tables)? && !item.source_known {
        // The class the short-token head answers: a token of two or three Russian letters after Russian text that no table
        // of Russian text counted, whose Latin reading the English lexicon knows. The frozen model turned `кз` after
        // `говорит он ` into `rp` at p=0.997 (the owner's typing, 22.10.2026), and `дз` and `ср` into `lp` and `ch` in
        // Russian phrases; the head reads how often Russian web and news text writes the token.
        result.extend_pairs(short_evidence(item, tables)?);
    } else if common_question(&item.original, &item.field.before, &item.trigger, tables)? && !item.source_known {
        // The class the common-reading head answers: the same shape, whose Latin reading is a common word. The frozen model
        // turned `ру` after a Russian word into `he` at p=1.00 (14 times in two days of a user's typing), having learned `ру` from
        // English sentences typed in the Russian layout, where it opens the line; the head reads where the token stands
        // and how often each reading follows a Russian word.
        result.extend_pairs(common_evidence(item, tables));
    }
    let known = item.source_known && !tail_like(&item.original, tables);
    if !known && item.field.role != ks_backend::FieldRole::Unknown && first_question(&item.original, &item.field.before, &item.field.after, tables) {
        // The class the first-term head answers: a term of up to three letters alone in a field a reader read empty, where
        // it opens a message (`йк ` for `qr`: the owner's requirement of 16.10.2026 that it convert at once, where the
        // frozen model waited for a pause). The term head, which chooses an early epoch for its other frames, stopped
        // short of the threshold there: `зк` and `йк` became suggestions at p 0.98, which no pause settles (candidates
        // v64b to v64e). The tail of a Russian word is no token of this class: an edit that leaves one as a token leaves
        // letters before it, or reopens the word and asks the whole of it.
        result.extend_pairs(first_evidence(item, tables));
    } else if !known && term_question(&item.original, &item.field.before, tables) {
        // The class the term head answers: a term typed in the Russian layout, which the frozen model left at p 0.92-0.98
        // the first time a message held it (`сымю` for `csv.`, `сш` for `ci`). The head reads evidence of its own alone:
        // with a copy of the shared features it learned that two letters and a known Latin reading stay, and kept `зк` for
        // `pr` after `принимай все` (experiment E6); the frozen model reads the context. A word the profile's lexicon
        // knows is a Russian word however rare in the tables, and stays with the frozen model: a word of four letters
        // opening a correct Russian sentence, known to Hunspell, went to its Latin reading, a term of 58 counts (sealed
        // test v62, the reference profile). A tail of Russian words the lexicon knows (`ев`, `ась`) stays the head's: the
        // head learns to keep tails from such frames, and without them it stopped learning after its first epoch, as it
        // did reading whether the lexicon knows the token (corpora v62 and v63).
        result.extend_pairs(term_evidence(item, tables));
    }
    if upper_question(&item.original, &item.alternative, &item.field.before, tables)? {
        // The class the upper-case head answers: a token in capitals alone or after Russian text. Every count the shared
        // features and the other heads read is caseless: `ЛЯЕ` (`KZT`) stayed at p=0.992, `BYN` typed as meant became
        // `ИНТ` and `CCCH` (`СССР`) stayed. The head reads how often each reading is spelled in capitals.
        result.extend_pairs(upper_evidence(item, direction, tables)?);
    }
    Ok(false)
}

/// An attested Cyrillic abbreviation (`attested_abbreviation`) whose Latin reading is letters too, after text with more
/// Cyrillic letters than Latin ones: the abbreviation as written (`страны ЕС`) or a Latin one typed in the Russian
/// layout whose keys spell it (`TC`). After Latin text the capitals head answers the same shape (`capitals_question`); an
/// abbreviation Russian text does not use is the frozen model's.
pub fn abbreviation_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> bool {
    attested_abbreviation(original, tables)
        && pystr::isalpha(alternative)
        && dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) == "ru"
}

/// A token of letters only, all capitals, of `CAPITALS_HEAD_MIN_LETTERS` to `CAPITALS_HEAD_MAX_LETTERS`, in Cyrillic, that
/// Russian technical text uses and the lexicon does not hold: counted among the Cyrillic words of Russian technical
/// text, which the term table keeps for words outside the lexicon (`ЕС`, `ТЗ`, `ИД`). A lexicon word in capitals
/// (`ЛУНЫ`) is a word typed with Caps Lock, which the frozen model keeps.
pub fn attested_abbreviation(original: &str, tables: &TermTables) -> bool {
    let length = count(original);
    if !((CAPITALS_HEAD_MIN_LETTERS..=CAPITALS_HEAD_MAX_LETTERS).contains(&length)
        && pystr::isalpha(original)
        && pystr::isupper(original)
        )
    {
        return false;
    }
    // `not any(char.isascii() ...)`: no character is ASCII.
    if original.chars().any(|c| c.is_ascii()) {
        return false;
    }
    tables.term("cyrillic").count(&pystr::casefold(original)) > 0
}

/// The evidence both abbreviation heads read (abbreviation evidence), without their prefix: the binary order of
/// magnitude of how often the Latin reading occurs among the Latin words of Russian technical text and in English prose,
/// and the Cyrillic one in Russian prose and among the Cyrillic words of Russian technical text, and of their ratio;
/// whether the lexicons and the identifier index know each reading; the length; whether the Cyrillic reading has a
/// letter no Russian word starts with (`ABBREVIATION_NON_INITIAL_LETTERS`), which no abbreviation of Russian words has;
/// the boundary. No letter of its own: a head reading them learned the corpus's kinds of abbreviation and turned `ДТП`
/// into `LNG`.
fn abbreviation_names(item: &ContextEvidence, tables: &TermTables) -> Vec<String> {
    let latin = pystr::casefold(&item.alternative);
    let cyrillic = pystr::casefold(&item.original);
    let magnitudes = [
        ("latin", bit_length(tables.term("latin").count(&latin))),
        ("english", bit_length(tables.term("english").count(&latin))),
        ("russian", bit_length(tables.term("russian").count(&cyrillic))),
        ("cyrillic", bit_length(tables.term("cyrillic").count(&cyrillic))),
    ];
    let latin_side = magnitudes[0].1.max(magnitudes[1].1);
    let cyrillic_side = magnitudes[2].1.max(magnitudes[3].1);
    let ratio = clamp_int(latin_side - cyrillic_side, ALONE_COUNT_RATIO_BOUND);
    let mut names = vec!["bias".to_string()];
    names.extend(magnitudes.iter().map(|(name, value)| format!("count:{name}:{value}")));
    names.push(format!("count:ratio:{ratio}"));
    names.push(format!("count:{latin_side}:{cyrillic_side}"));
    names.push(format!("letters:{}", count(&item.original)));
    names.push(format!("known:{}:{}", flag(item.source_known), flag(item.target_known)));
    names.push(format!("identifier:{}:{}", flag(item.source_identifier), flag(item.target_identifier)));
    names.push(format!("non_initial:{}", flag(item.original.chars().any(|c| ABBREVIATION_NON_INITIAL_LETTERS.contains(&c)))));
    names.push(format!("trigger:{}", first(&item.trigger, ACTION_FEATURE_FIELD_LABEL_MAX_CHARACTERS)));
    names
}

/// An attested Cyrillic abbreviation (`attested_abbreviation`) whose Latin reading is letters too, after text with more
/// Latin letters than Cyrillic ones: `ТЗ` after `/designv2 `, or `US` after English prose typed in the Russian layout
/// (`ГЫ`). The capitals head answers the same shape with a copy of the shared features, and both turned abbreviations
/// the Latin reading of which nobody writes into it (`ТЗ` into `NP`, `НГ` into `YU`).
pub fn latin_abbreviation_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> bool {
    attested_abbreviation(original, tables)
        && pystr::isalpha(alternative)
        && dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) == "en"
}

/// The Latin-context abbreviation head's evidence: the abbreviation head's (`abbreviation_names`), and the binary order of
/// magnitude of how often the word before it occurs in English prose and among the Latin words of Russian technical text
/// (`neighbour_names`).
fn latin_abbreviation_evidence(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Pairs {
    let words = pystr::split(&item.field.before);
    let mut names = abbreviation_names(item, tables);
    names.extend(neighbour_names("previous_word", words.last().copied().unwrap_or(""), tables));
    head_pairs(LATIN_ABBREVIATION_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

/// A token of `ALONE_HEAD_LETTERS` letters, letters in both layouts, with no letter before or after it in the field, at a
/// boundary that ends it for good: a message of one such word (`гш` for `ui`) sent, or left at a pause. At a space the
/// next word may still come and decide it with its neighbour, so the frozen model's wait stands there. `хз` is no member:
/// its Latin keys `[p` are no word. Nor is a token the upper-case head answers (`upper_question`): the head read caseless
/// counts and turned `ЦА` sent alone into `WF`. A token in capitals of a pair the counts leave alive (`ФЗ` and `AP`, `VS`
/// typed with Caps Lock for `МЫ`) stays with this head, as before the upper-case head.
pub fn alone_question(original: &str, alternative: &str, before: &str, after: &str, trigger: &str, tables: &TermTables) -> Checked<bool> {
    let shaped = count(original) == ALONE_HEAD_LETTERS && pystr::isalpha(original) && pystr::isalpha(alternative) && trigger != "space" && !has_alpha(before) && !has_alpha(after);
    Ok(shaped && !upper_question(original, alternative, before, tables)?)
}

/// The lone-word head's own count evidence: the order of magnitude of each reading's count in the term table (`latin`;
/// `cyrillic` or `russian`, whichever is larger) and of their ratio.
fn alone_counts(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Pairs {
    let (latin, cyrillic) = if item.source_group == 0 { (&item.original, &item.alternative) } else { (&item.alternative, &item.original) };
    let (latin, cyrillic) = (pystr::casefold(latin), pystr::casefold(cyrillic));
    let latin_count = tables.term("latin").count(&latin);
    let cyrillic_count = tables.term("cyrillic").count(&cyrillic).max(tables.term("russian").count(&cyrillic));
    let magnitudes = (bit_length(latin_count), bit_length(cyrillic_count));
    let ratio = clamp_int(magnitudes.0 - magnitudes.1, ALONE_COUNT_RATIO_BOUND);
    let names = [format!("count:latin:{}", magnitudes.0), format!("count:cyrillic:{}", magnitudes.1), format!("count:ratio:{ratio}"), format!("count:{}:{}", magnitudes.0, magnitudes.1)];
    head_pairs(ALONE_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

/// A word of at least `START_HEAD_MIN_LETTERS` letters, letters in both layouts, with no letter before or after it in the
/// field: the first word of a message, at any boundary. Two letters are the lone-word head's (`alone_question`) or wait for
/// the next word; a word whose other reading has signs (`J,thyed`) is no member.
#[must_use]
pub fn start_question(original: &str, alternative: &str, before: &str, after: &str) -> bool {
    count(original) >= START_HEAD_MIN_LETTERS && pystr::isalpha(original) && pystr::isalpha(alternative) && !has_alpha(before) && !has_alpha(after)
}

/// The message-start head's own evidence: the binary order of magnitude of how often the Latin reading occurs in English
/// prose and the Cyrillic one in Russian prose, and of their ratio; and the band of the detector's score delta
/// (`START_DELTA_BAND_WIDTH` wide, `START_DELTA_BANDS` either way).
fn start_evidence(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Pairs {
    let (latin, cyrillic) = if item.source_group == 0 { (&item.original, &item.alternative) } else { (&item.alternative, &item.original) };
    let magnitudes = (bit_length(tables.term("english").count(&pystr::casefold(latin))), bit_length(tables.term("russian").count(&pystr::casefold(cyrillic))));
    let ratio = clamp_int(magnitudes.0 - magnitudes.1, ALONE_COUNT_RATIO_BOUND);
    let band = band(item.score_delta, START_DELTA_BAND_WIDTH, START_DELTA_BANDS);
    let names = [
        format!("count:english:{}", magnitudes.0),
        format!("count:russian:{}", magnitudes.1),
        format!("count:ratio:{ratio}"),
        format!("count:{}:{}", magnitudes.0, magnitudes.1),
        format!("delta:{band}"),
    ];
    head_pairs(START_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

/// A word of the message-start head's class (`start_question`) that neither reading's lexicon, the identifier index,
/// nor the shipped term frequency tables know, typed no edit from an identifier (a mistyped command stays as typed),
/// with both readings scored by the orthotactic model: its mean log-probability a key as typed and in the other
/// layout (`ContextEvidence::ortho_typed_mean`, `ortho_other_mean`), or `None` when the word is no member.
#[must_use]
pub fn feel_question(item: &ContextEvidence, tables: &TermTables) -> Option<(f64, f64)> {
    let (latin, cyrillic) = if item.source_group == 0 { (&item.original, &item.alternative) } else { (&item.alternative, &item.original) };
    let member = start_question(&item.original, &item.alternative, &item.field.before, &item.field.after)
        && !item.source_known
        && !item.target_known
        && !item.source_identifier
        && !item.target_identifier
        && !item.source_near_identifier
        && tables.term("latin").count(&pystr::casefold(latin)) == 0
        && tables.term("cyrillic").count(&pystr::casefold(cyrillic)) == 0;
    if member { item.ortho_typed_mean.zip(item.ortho_other_mean) } else { None }
}

/// The feel head's evidence, where the gap of the two readings a key decides (`FEEL_DECISIVE_GAP` or more either way): the
/// band of how much better a key the other reading fits its language than the reading as typed fits its own
/// (`FEEL_GAP_BAND_WIDTH` wide, `FEEL_GAP_BANDS` either way), and that band with the band of the typed reading's own fit
/// (`FEEL_TYPED_BAND_WIDTH`, `FEEL_TYPED_BANDS`), by direction. A word whose readings fit their languages about as well
/// leaves the head nothing to read, and the frozen model decides it.
fn feel_evidence((typed, other): (f64, f64), direction: &str) -> Pairs {
    if (other - typed).abs() < FEEL_DECISIVE_GAP {
        return Vec::new();
    }
    let gap = band(other - typed, FEEL_GAP_BAND_WIDTH, FEEL_GAP_BANDS);
    let fit = band(typed, FEEL_TYPED_BAND_WIDTH, FEEL_TYPED_BANDS);
    let names = [format!("gap:{gap}"), format!("gap:{gap}:typed:{fit}")];
    head_pairs(FEEL_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

/// A short word right after Latin text asked again once the word after it is planned for conversion (`after_origin`
/// `planned_next_conversion)`: the nearest letter before it is Latin, a word follows it, and in either reading it has at
/// most `OPENING_SHORT_MAX_LETTERS` letters once one leading sign of `RESUME_LEADING_SIGNS` is set aside (`f`/`а` in
/// `seek() , f там`, `ds`/`вы` in `Shift+Tab ds`, `(b`/`(и`). That is where a person who forgot to switch back to Russian
/// after a Latin token resumes Russian text, and where a Latin token is followed by Russian text typed in the English
/// layout. A word of one letter right after a Latin word and a space is the single-letter head's (`letter_question`). The
/// question reads only the token, the text around it and the origin, as the trainer and the GPU path route frames by
/// them.
#[must_use]
pub fn resume_question(original: &str, alternative: &str, before: &str, after: &str, origin: AfterOrigin) -> bool {
    resume_question_for(original, alternative, before, after, origin, true)
}

pub(crate) fn resume_question_for(original: &str, alternative: &str, before: &str, after: &str, origin: AfterOrigin, compact_letter_head: bool) -> bool {
    let nearest = last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS).chars().rev().find(|&c| ucd::isalpha(c));
    let is_letter = if compact_letter_head {
        letter_question(original, alternative, before)
    } else {
        letter_question_legacy(original, alternative, before)
    };
    origin == AfterOrigin::PlannedNextConversion
        && nearest.is_some_and(|c| c.is_ascii())
        && has_alpha(after)
        && !resume_word(original).is_empty()
        && !resume_word(alternative).is_empty()
        && !is_letter
}

/// The letters of a short word without its one leading sign, or "" when it is no such word.
fn resume_word(token: &str) -> &str {
    let lead = first_char(token);
    let word = if RESUME_LEADING_SIGNS.contains(lead) { pystr::slice(token, Some(1), None) } else { token };
    if pystr::isalpha(word) && count(word) <= OPENING_SHORT_MAX_LETTERS { word } else { "" }
}

/// The resume head's evidence: the shared features once more under its own names, so that it weighs the lexicons' and
/// Hunspell's verdicts in its class apart (Hunspell knows `f`, and the detector's score delta, which converted `f`
/// without it, is gone), and evidence of its own: how often the Latin word before it occurs in English prose and among
/// the Latin words of Russian technical text, how often the next word as planned occurs, the signs between the Latin
/// word and it, whether Hunspell knows each reading, the leading sign, the number of letters and their case.
fn resume_evidence(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Pairs {
    let before = last(&item.field.before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS);
    let chars: Vec<char> = before.chars().collect();
    let at = chars.iter().rposition(|&c| ucd::isalpha(c)).expect("the question found a letter");
    let mut gap_chars = sorted_chars(&chars[at + 1..].iter().collect::<String>());
    gap_chars.retain(|&c| c != ' ');
    let gap: String = gap_chars.into_iter().collect();
    let gap = if gap.is_empty() { "space".to_string() } else { gap };
    let previous = before.split(|c: char| !c.is_ascii_alphabetic()).rfind(|part| !part.is_empty()).unwrap_or("");
    let word = resume_word(&item.original);
    let case = if pystr::isupper(word) && count(word) > 1 {
        "upper"
    } else if pystr::isupper(first_char(word)) {
        "title"
    } else {
        "lower"
    };
    let sign = if RESUME_LEADING_SIGNS.contains(first_char(&item.original)) { first_char(&item.original) } else { "none" };
    let spelled = (
        flag(item.source_score.as_ref().is_some_and(|score| score.spell_known)),
        flag(item.target_score.as_ref().is_some_and(|score| score.spell_known)),
    );
    let mut names = vec![
        "bias".to_string(),
        format!("gap:{gap}"),
        format!("spell:{}:{}", spelled.0, spelled.1),
        format!("sign:{sign}"),
        format!("letters:{}", count(word)),
        format!("case:{case}"),
        format!("letters:{}:spell:{}:{}", count(word), spelled.0, spelled.1),
    ];
    names.extend(neighbour_names("previous_word", previous, tables));
    names.extend(neighbour_names("next_word", first_word(&item.field.after), tables));
    head_pairs(RESUME_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

fn ascii_letter_token(word: &str) -> bool {
    let mut letters = word.chars().filter(|&c| ucd::isalpha(c)).peekable();
    letters.peek().is_some() && letters.all(|c| c.is_ascii())
}

/// Whether `word` is a numeric or version token (`4`, `5.4`, `18.04.2`, `3.12-1`) without sentence-ending punctuation.
#[must_use]
pub fn version_term_token(word: &str) -> bool {
    !word.ends_with(LETTER_SENTENCE_END_SIGNS)
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().all(|c| c.is_ascii_digit() || LETTER_VERSION_SIGNS.contains(c))
}

fn letter_anchor(before: &str) -> Option<(&str, &str, bool)> {
    if !pystr::isspace(last(before, 1)) {
        return None;
    }
    let last_word = pystr::split(before).last().copied()?;
    if ascii_letter_token(last_word) {
        return Some((last_word, last_word, false));
    }
    if !version_term_token(last_word) {
        return None;
    }
    let line = before.rsplit_once('\n').map_or(before, |(_, tail)| tail);
    let line_words = pystr::split(line);
    let prev = line_words.iter().rev().copied().find(|word| !version_term_token(word))?;
    (ascii_letter_token(prev) && !prev.ends_with(LETTER_SENTENCE_END_SIGNS)).then_some((prev, last_word, true))
}

/// What a Latin word before a single letter says of a list of names of one letter: `list` after a letter and a comma
/// (`x, y`), `letter` after a letter alone (`x y`), `none` after any other word, one that ends a sentence and a name with a
/// sign of its own (`C#`, `C++`) among them. In a list the next letter is a name too, though it is a Russian word by its
/// keys (`координаты x, y, z точки`, `z` is `я`).
#[must_use]
pub fn letter_list(last_word: &str) -> &'static str {
    let core = pystr::strip_chars(last_word, TERM_EDGE_SIGNS);
    if count(core) != 1 || !ascii_letter_token(core) || last_word.ends_with(LETTER_SENTENCE_END_SIGNS) {
        "none"
    } else if last_word.ends_with(',') {
        "list"
    } else {
        "letter"
    }
}

fn letter_anchor_for<'a>(original: &str, alternative: &str, before: &'a str) -> Option<(&'a str, &'a str, bool)> {
    if count(original) != 1 || !pystr::isalpha(original) || !pystr::isalpha(alternative) {
        return None;
    }
    letter_anchor(before)
}

/// A word of one letter, a letter in both layouts, right after a word whose letters are all Latin — or after a
/// Latin word followed by numeric/version tokens on the same line (`glm 5.4 c`, `python 3.12 b`, `nats b redis`,
/// `lid f номер`, `a` after `use `). The engine asks it at the letter's boundary and again beside the next word,
/// converted or kept as typed. After Cyrillic, after a sign or with nothing before it the other heads and frozen
/// model decide alone.
#[must_use]
pub fn letter_question(original: &str, alternative: &str, before: &str) -> bool {
    letter_anchor_for(original, alternative, before).is_some()
}

/// Legacy single-letter question for pre-v92 context-v3 artifacts whose `letter|` head only covers a letter
/// directly after an ASCII-letter word and copies shared features under `letter|`.
#[must_use]
pub fn letter_question_legacy(original: &str, alternative: &str, before: &str) -> bool {
    if count(original) != 1 || !pystr::isalpha(original) || !pystr::isalpha(alternative) || !pystr::isspace(last(before, 1)) {
        return false;
    }
    let words = pystr::split(before);
    let Some(word) = words.last() else { return false };
    let mut letters = word.chars().filter(|&c| ucd::isalpha(c)).peekable();
    letters.peek().is_some() && letters.all(|c| c.is_ascii())
}

fn letter_evidence_legacy(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Pairs {
    let word = pystr::split(&item.field.before).last().copied().unwrap_or("");
    let mut names = neighbour_names("previous_word", counted_neighbour(word, tables), tables);
    names.extend(neighbour_names("next_word", first_word(&item.field.after), tables));
    head_pairs(LETTER_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

fn ascii_term_counts(token: &str, tables: &TermTables) -> (u64, u64) {
    let word = pystr::casefold(&counted_neighbour(token, tables).chars().filter(|&c| ucd::isalpha(c)).collect::<String>());
    (tables.term("english").count(&word), tables.term("latin").count(&word))
}

fn diff_band(diff: i64) -> &'static str {
    if diff >= LETTER_DOMINANCE_HIGH {
        "en_hi"
    } else if diff > 0 {
        "en_lo"
    } else if diff == 0 {
        "even"
    } else if diff <= -LETTER_DOMINANCE_HIGH {
        "la_hi"
    } else {
        "la_lo"
    }
}

fn dominance_band(english: u64, latin: u64) -> &'static str {
    if english == 0 && latin == 0 { "oov" } else { diff_band(bit_length(english) - bit_length(latin)) }
}

fn word_case_kind(token: &str) -> &'static str {
    let mut upper = 0_usize;
    let mut lower = 0_usize;
    for ch in token.chars().filter(|&ch| ucd::isalpha(ch)) {
        if ch.is_uppercase() {
            upper += 1;
        } else {
            lower += 1;
        }
    }
    if upper >= 2 && lower == 0 {
        "upper"
    } else if upper > 0 {
        "mixed"
    } else {
        "lower"
    }
}

fn letter_count_cap(token: &str) -> usize {
    token.chars().filter(|&ch| ucd::isalpha(ch)).count().min(LETTER_WORD_LEN_CAP)
}

/// How often Russian text writes the word a letter and the sign right after it are typed in the other layout (`j,` is `об`,
/// `R[` is `Кх`), as a binary order of magnitude; nothing where the sign's key has no letter (`b?` is `и,`).
fn letter_pair(item: &ContextEvidence, sign: Option<char>, tables: &TermTables) -> String {
    let Some(letter) = sign.and_then(|sign| US_KEYS.chars().zip(RU_KEYS.chars()).find(|&(key, letter)| key == sign && ucd::isalpha(letter))) else {
        return String::new();
    };
    bit_length(tables.term("russian").count(&format!("{}{}", pystr::casefold(&item.alternative), letter.1))).to_string()
}

/// The single-letter head's own compact, non-memorizing evidence: 1D neighbour frequency marginals and coarse
/// English-vs-Latin dominance bands (reading the Latin anchor behind any version token and the final hyphenated part
/// of compound names), case, Russian single-letter and English prose word indicators (without per-letter biases, so
/// rarer Russian prepositions like `к`/`о`/`у` are not penalized against `и`/`в`), next-word origin/script/ASCII-only
/// length/case/digits, surrounding line/clause script across the whole preceding Latin and version span, version
/// markers, OOV/digit markers, comma/code signs, a list of names of one letter before it (`letter_list`) and which
/// letter follows there, the sign after it and the word the two keys are (`letter_pair`), lexicon support,
/// trigger and `(origin, case, trusted_ru, clause_cyr)` interactions.
fn letter_evidence(item: &ContextEvidence, anchor: &str, last_word: &str, after_version: bool, direction: &str, tables: &TermTables) -> Pairs {
    let before = &item.field.before;
    let following = first_word(&item.field.after);
    let (above, line) = before.rsplit_once('\n').unwrap_or(("", before));
    let line_words = pystr::split(line);
    let mut rest_words = line_words.as_slice();
    let mut span_len = 0_usize;
    let mut span_has_version = after_version;
    let mut span_max_en = 0_i64;
    let mut span_max_diff: Option<i64> = None;
    let mut span_prose_en = false;
    let mut span_term_la = false;
    let mut span_before = "line_start";
    while let Some((&token, head)) = rest_words.split_last() {
        if version_term_token(token) {
            span_has_version = true;
        } else if ascii_letter_token(token) && !token.ends_with(LETTER_SENTENCE_END_SIGNS) {
            span_has_version |= token.chars().any(|c| c.is_ascii_digit());
            let (en, la) = ascii_term_counts(token, tables);
            span_max_en = span_max_en.max(bit_length(en));
            if en > 0 || la > 0 {
                let diff = bit_length(en) - bit_length(la);
                span_max_diff = Some(span_max_diff.map_or(diff, |cur| cur.max(diff)));
            }
            span_prose_en |= en > la && en >= LETTER_PROSE_MIN_COUNT;
            span_term_la |= la > en;
        } else {
            span_before = if token.chars().any(cyrillic_letter) {
                if token.ends_with(LETTER_SENTENCE_END_SIGNS) { "cyrillic_end" } else { "cyrillic" }
            } else if token.ends_with(LETTER_SENTENCE_END_SIGNS) {
                "latin_end"
            } else {
                "other"
            };
            break;
        }
        span_len += 1;
        rest_words = head;
    }
    let clause_cyrillic = rest_words
        .iter()
        .rev()
        .take_while(|word| !word.ends_with(LETTER_SENTENCE_END_SIGNS))
        .any(|word| word.chars().any(cyrillic_letter));
    let line_cyrillic = rest_words.iter().any(|word| word.chars().any(cyrillic_letter));
    let above_cyrillic = above.chars().any(cyrillic_letter);
    let (prev_en, prev_la) = ascii_term_counts(anchor, tables);
    let prev_dom = dominance_band(prev_en, prev_la);
    let span_max_dom = span_max_diff.map_or("oov", diff_band);
    let (next_is_ascii, next_en, next_la) = if ascii_letter_token(following) {
        let (en, la) = ascii_term_counts(following, tables);
        (true, en, la)
    } else {
        (false, 0, 0)
    };
    let next_dom = if next_is_ascii { dominance_band(next_en, next_la) } else { "non_ascii" };
    let next_len = if next_is_ascii { letter_count_cap(following) } else { 0 };
    let next_cap = if next_is_ascii { word_case_kind(following) } else { "non_ascii" };
    let trusted = ks_lang::short_words::TRUSTED_SINGLE_LETTER_WORDS;
    let orig_fold = pystr::casefold(&item.original);
    let alt_fold = pystr::casefold(&item.alternative);
    let is_trusted_ru = if direction == "0" { trusted.contains(&alt_fold.as_str()) } else { trusted.contains(&orig_fold.as_str()) };
    let is_en_word = direction == "0" && LETTER_ENGLISH_WORDS.contains(&orig_fold.as_str());
    let next_prose_en = next_is_ascii && next_en > next_la && next_en >= LETTER_PROSE_MIN_COUNT;
    let next_term_la = next_is_ascii && next_la > next_en;
    let prev_oov = prev_en == 0 && prev_la == 0;
    let next_oov = next_is_ascii && next_en == 0 && next_la == 0;
    let prev_has_digit = anchor.chars().any(|c| c.is_ascii_digit());
    let next_has_digit = following.chars().any(|c| c.is_ascii_digit());
    let after_script_name = if version_term_token(following) { "digits" } else { script(&pystr::casefold(following)) };

    let case = format!("case:{}", if pystr::isupper(&item.original) { "upper" } else { "lower" });
    let trusted_ru = format!("trusted_ru:{}", flag(is_trusted_ru));
    let span_before_feat = format!("span_before:{span_before}");
    let clause_cyr = format!("clause_cyr:{}", flag(clause_cyrillic));
    let line_cyr = format!("line_cyr:{}", flag(line_cyrillic));
    let list_before = format!("list_before:{}", if after_version { "none" } else { letter_list(last_word) });
    let sign = item.literal_tail.chars().chain(item.boundary_text.chars()).next().filter(|sign| !sign.is_whitespace());
    let sign_after = format!("sign_after:{}", sign.map_or_else(String::new, String::from));
    let pair = format!("pair:{}", letter_pair(item, sign, tables));
    let listed = format!("{clause_cyr}:{trusted_ru}:{list_before}");
    // Which letter it is says something in a list alone: `x, а` is the Russian conjunction, `x, y` a name.
    let list_letter = match list_before.trim_start_matches("list_before:") {
        "none" => "list_letter:".to_owned(),
        kind => format!("list_letter:{kind}:{}", if direction == "0" { &orig_fold } else { &alt_fold }),
    };
    let span_prose = format!("span_prose_en:{}", flag(span_prose_en));
    let next_prose = format!("next_prose_en:{}", flag(next_prose_en));
    let suffix = format!(":o:{}:d:{direction}", item.after_origin.as_str());
    let mut names = vec!["bias".to_string(), case.clone(), trusted_ru.clone(), format!("{case}:{trusted_ru}")];
    if item.after_origin == AfterOrigin::None {
        // At the letter's own boundary or pause (no next word yet), decide Wait vs Keep without aliasing neighbour
        // count buckets onto the KeptNextWord / PlannedNextConversion questions. The baseline's verdict is left out: here
        // it is the engine's rule for a letter after a term (`stranded_letter`) and nothing else, which no frame carries,
        // and beside it the model kept letters it answers `wait` for without it.
        let own = [
            span_before_feat,
            clause_cyr,
            format!("after_ver:{}", flag(after_version)),
            format!("en_word:{}", flag(is_en_word)),
            format!("comma_before:{}", flag(last_word.ends_with(','))),
            list_before,
            format!("code_before:{}", flag(any_in(VARIABLE_CODE_SIGNS, last_word))),
            format!("known:{}:{}", flag(item.source_known), flag(item.target_known)),
            format!("trig:{}", item.trigger),
            format!("punct_tail:{}", flag(!item.literal_tail.is_empty())),
            list_letter,
            pair,
            sign_after,
        ];
        names.push(format!("{listed}:{}", own[own.len() - 1]));
        names.push(format!("{case}:{listed}:{}", own[own.len() - 1]));
        names.extend(own.iter().cloned());
        for head in [&case, &trusted_ru] {
            names.extend(own.iter().map(|feat| format!("{head}:{feat}")));
        }
    } else {
        let mut marginals = vec![
            format!("prev_en:{}", bit_length(prev_en)),
            format!("prev_la:{}", bit_length(prev_la)),
        ];
        if next_is_ascii {
            marginals.push(format!("next_en:{}", bit_length(next_en)));
            marginals.push(format!("next_la:{}", bit_length(next_la)));
        }
        names.extend(marginals.iter().cloned());
        names.extend(marginals.iter().map(|feat| format!("{clause_cyr}:{feat}")));
        let shared = [
            span_before_feat.clone(),
            clause_cyr.clone(),
            line_cyr,
            format!("above_cyr:{}", flag(above_cyrillic)),
            format!("after_ver:{}", flag(after_version)),
            format!("span_ver:{}", flag(span_has_version)),
            format!("span_len:{}", span_len.min(LETTER_SPAN_LEN_CAP)),
            format!("span_max_en:{span_max_en}"),
            format!("span_max_dom:{span_max_dom}"),
            format!("prev_dom:{prev_dom}"),
            format!("next_dom:{next_dom}"),
            format!("prev_len:{}", letter_count_cap(anchor)),
            format!("next_len:{next_len}"),
            format!("prev_cap:{}", word_case_kind(anchor)),
            format!("next_cap:{next_cap}"),
            format!("prev_digit:{}", flag(prev_has_digit)),
            format!("next_digit:{}", flag(next_has_digit)),
            span_prose.clone(),
            format!("span_term_la:{}", flag(span_term_la)),
            next_prose.clone(),
            format!("next_term_la:{}", flag(next_term_la)),
            format!("prev_oov:{}", flag(prev_oov)),
            format!("next_oov:{}", flag(next_oov)),
            format!("both_oov:{}", flag(prev_oov && next_oov)),
            format!("en_word:{}", flag(is_en_word)),
            format!("prev_en_word:{}", flag(anchor.chars().count() == 1 && LETTER_ENGLISH_WORDS.contains(&pystr::casefold(anchor).as_str()))),
            format!("both_en_common:{}", flag(next_is_ascii && prev_en >= LETTER_PROSE_MIN_COUNT && next_en >= LETTER_PROSE_MIN_COUNT)),
            format!("after_script:{after_script_name}"),
            format!("comma_before:{}", flag(last_word.ends_with(','))),
            list_before,
            format!("code_before:{}", flag(any_in(VARIABLE_CODE_SIGNS, last_word))),
            format!("known:{}:{}", flag(item.source_known), flag(item.target_known)),
            format!("baseline:{}", flag(item.baseline_convert)),
            format!("trig:{}", item.trigger),
            format!("punct_tail:{}", flag(!item.literal_tail.is_empty())),
            list_letter,
            pair,
            sign_after,
        ];
        names.push(format!("{listed}:after_script:{after_script_name}"));
        names.extend(shared.iter().cloned());
        names.push(format!("{case}:{span_prose}:{next_prose}"));
        names.push(format!("{case}:{clause_cyr}:{span_prose}:{next_prose}"));
        names.push(format!("{case}:{span_before_feat}:{trusted_ru}"));
        for head in [&case, &trusted_ru, &clause_cyr] {
            names.extend(shared.iter().map(|feat| format!("{head}:{feat}")));
        }
    }
    head_pairs(LETTER_FEATURE_PREFIX, &names, &suffix)
}

/// The word before a letter as the term tables can count it. A name of words joined by hyphens (`node-exporter`,
/// `fast-ws-multi-node-debug`) is counted by no table, and its letters read together are no word either, so the head read
/// it as a Latin word nobody writes and left `d` before `pm2` a suggestion (p=0.62), where `в` was meant. The letters
/// read together stand when a table counts them (`front-end` is `frontend`); otherwise the part after the last hyphen
/// (`debug`) speaks for the name. Other signs inside a token keep it whole as before: the last letters of `doesn't` or of
/// `https://x.y/` are no word that speaks for it.
fn counted_neighbour<'a>(token: &'a str, tables: &TermTables) -> &'a str {
    let letters = pystr::casefold(&token.chars().filter(|&c| ucd::isalpha(c)).collect::<String>());
    if tables.term("english").count(&letters) > 0 || tables.term("latin").count(&letters) > 0 {
        return token;
    }
    token.rsplit(NEIGHBOUR_HYPHENS).find(|part| part.chars().any(ucd::isalpha)).unwrap_or(token)
}

/// How often a neighbouring word occurs: a Latin one in English prose and among the Latin words of Russian technical
/// text, a Cyrillic one in Russian prose, each as a binary order of magnitude; `none` without letters.
fn neighbour_names(side: &str, text: &str, tables: &TermTables) -> Vec<String> {
    let word = pystr::casefold(&text.chars().filter(|&c| ucd::isalpha(c)).collect::<String>());
    if word.is_empty() {
        return vec![format!("{side}:none")];
    }
    if word.is_ascii() {
        let english = bit_length(tables.term("english").count(&word));
        let latin = bit_length(tables.term("latin").count(&word));
        return vec![format!("{side}:english:{english}"), format!("{side}:latin:{latin}"), format!("{side}:{english}:{latin}")];
    }
    vec![format!("{side}:russian:{}", bit_length(tables.term("russian").count(&word)))]
}

/// A token of letters only, all capitals, of `CAPITALS_HEAD_MIN_LETTERS` to `CAPITALS_HEAD_MAX_LETTERS`, after text with more
/// Latin letters than Cyrillic ones (`according to the BP`).
///
/// After Russian prose the same shape is as often a word typed with Caps Lock (`я YT` for `я НЕ`) as a cited
/// abbreviation (`по версии WBC`), and a head fitted there kept 54 of 72 such words the corpus v26 pair converts, or
/// converted the abbreviations; there the frozen model decides alone.
#[must_use]
pub fn capitals_question(original: &str, before: &str) -> bool {
    (CAPITALS_HEAD_MIN_LETTERS..=CAPITALS_HEAD_MAX_LETTERS).contains(&count(original))
        && pystr::isalpha(original)
        && pystr::isupper(original)
        && dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) == "en"
}

/// A token the unknown-token head's class may hold (`unknown_question)`: `UNKNOWN_HEAD_MIN_CHARACTERS` long or more, not all
/// capitals, of digits and of letters of one script - Russian letters whose keys are letters too, or Latin ones. Capitals
/// are the abbreviation heads' shapes; a Russian letter whose key is a sign (`UNKNOWN_HEAD_SIGN_KEY_LETTERS`) makes the Latin
/// reading no term (`фолбек` is `ajk,tr`), and a Latin token's keys are such letters in no case.
#[must_use]
pub fn unknown_shape(original: &str) -> bool {
    if count(original) < UNKNOWN_HEAD_MIN_CHARACTERS || !pystr::isalnum(original) || pystr::isupper(original) {
        return false;
    }
    let letters: Vec<String> = original.chars().filter(|&c| ucd::isalpha(c)).map(|c| pystr::casefold(c.encode_utf8(&mut [0_u8; 4]))).collect();
    let single = |letter: &str| -> Option<char> {
        let mut chars = letter.chars();
        chars.next().filter(|_| chars.next().is_none())
    };
    !letters.is_empty()
        && (letters.iter().all(|letter| letter.as_str() <= "z")
            || letters.iter().all(|letter| {
                "а" <= letter.as_str() && letter.as_str() <= "я" && !single(letter).is_some_and(|c| UNKNOWN_HEAD_SIGN_KEY_LETTERS.contains(&c))
            }))
}

/// The Cyrillic reading of a token of the head's shape: the token itself, or the Russian letters of its keys.
#[must_use]
pub fn unknown_cyrillic(original: &str) -> String {
    if original.chars().any(fold_cyrillic_plain) { original.to_string() } else { translate(original, "us", "ru") }
}

/// The words of the text before a token, as the unknown-token head compares readings with them.
fn earlier_words(before: &str) -> HashSet<String> {
    alnum_tokens(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS)).into_iter().map(pystr::casefold).collect()
}

/// A token of the unknown-token head's shape (`unknown_shape`) whose Cyrillic reading Russian prose does not use, after text
/// with more Cyrillic letters than Latin ones: Latin letters typed in either layout (a Russian word no table counts typed
/// in the English layout, which test v56 found kept, or a Latin term typed as meant), or Russian letters whose Latin
/// reading the text before already holds as a word (`цуиоы` after `webjs` typed right earlier in the same message). With
/// its typed reading no lexicon word of its layout it is the head's class (`extract_action_features`). Russian letters
/// without that echo stay with the frozen model: there the class is Russian slang, truncations and brands in Cyrillic as
/// often as terms, and the head fitted on them converted `пукты` and `иишку` in the owner's typing. The question reads only
/// the typed token, the text before it and the packaged term table, as the trainer and the GPU path route frames by them.
pub fn unknown_question(original: &str, before: &str, tables: &TermTables) -> bool {
    let cyrillic = unknown_cyrillic(original);
    if !(unknown_shape(original)
        && matches!(term_bucket(&cyrillic, "russian", tables), "0" | "na")
        && dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) == "ru")
    {
        return false;
    }
    let latin = cyrillic != original;
    latin || earlier_words(before).contains(&pystr::casefold(&translate(original, "ru", "us")))
}

/// The unknown-token head's evidence beside its copy of the shared features.
///
/// Whether either reading occurs as a whole word earlier in the field: a term typed right earlier in the same message is
/// the term typed again (`webjs не дает информацию о номерах ... дело в цуиоы`), while the shared features read only the
/// two words next to the token. Whether a reading is no word but one typo from one (`вляется`), which the shared features
/// do not read either. And the token's length.
fn unknown_evidence(item: &ContextEvidence) -> Pairs {
    let words = earlier_words(&item.field.before);
    let echo = format!("echo:{}:{}", flag(words.contains(&pystr::casefold(&item.alternative))), flag(words.contains(&pystr::casefold(&item.original))));
    let letters = format!("letters:{}", count(&item.original).min(ACTION_FEATURE_LENGTH_BUCKET_MAX_CHARACTERS));
    let names = [echo.clone(), format!("typo:{}:{}", flag(item.source_typo), flag(item.target_typo)), letters.clone(), format!("{echo}:{letters}")];
    // Each layout learns its own weights: an echo converts `цуиоы` after `webjs`, while `vscode` typed right after its
    // keys left as `мысщву` by a miss stays.
    head_pairs(UNKNOWN_FEATURE_PREFIX, &names, &format!(":direction:{}", item.source_group))
}

/// A token one of whose readings is words joined by hyphens (`joined_parts)`: the joined-token head's class.
///
/// The other reading is the same keys in the other layout: `j,sxyj-nfr` is `обычно-так`. The question reads only the typed
/// token, as the trainer and the GPU path route frames by it (`head_question`, `context_action_cuda.heads_question`).
#[must_use]
pub fn joined_question(original: &str) -> bool {
    // `-` is unchanged by the default US/RU layout map, so a token without `-` cannot have hyphen-joined parts.
    if !original.contains('-') {
        return false;
    }
    if joined_parts(original).is_some() {
        return true;
    }
    let latin = original.chars().any(fold_latin);
    let other = if latin { translate(original, "us", "ru") } else { translate(original, "ru", "us") };
    joined_parts(&other).is_some()
}

/// The joined-token head's evidence beside its copy of the shared features: how often the most and the least frequent word
/// of each reading occurs in its language's prose, and whether the token repeats one word.
///
/// No term table counts a token of words joined by hyphens, and the shared features read no count of it, while its words
/// tell the language: `ку` occurs in Russian prose and `re` nowhere in English (`Re-re!` is `Ку-ку!`), and `pre-order` is
/// English by `order` though `pre` is no word of either prose. The shared features stay as the frozen model read them: fed
/// these counts, its weights for single words turned `bye-bye` typed as meant into `ину-ину`.
pub fn joined_evidence(item: &ContextEvidence, tables: &TermTables) -> Pairs {
    let (latin, cyrillic) = if item.source_group == 0 { (&item.original, &item.alternative) } else { (&item.alternative, &item.original) };
    let mut names: Vec<String> = Vec::new();
    for (reading, alphabet) in [(latin, "english"), (cyrillic, "russian")] {
        let mut buckets: Vec<&str> = match joined_parts(reading) {
            None => vec!["na"],
            Some(parts) => {
                let mut buckets: Vec<&str> = parts.iter().map(|part| term_bucket(part, alphabet, tables)).collect();
                buckets.sort_by_key(|bucket| bucket.parse::<i64>().unwrap_or(0));
                buckets
            }
        };
        if item.term_counts_dropped {
            for bucket in &mut buckets {
                if *bucket != "na" {
                    *bucket = "0";
                }
            }
        }
        names.push(format!("{alphabet}:most:{}:least:{}", buckets[buckets.len() - 1], buckets[0]));
    }
    let words = joined_parts(&item.original).or_else(|| joined_parts(&item.alternative)).unwrap_or_default();
    let distinct: HashSet<String> = words.iter().map(|word| pystr::casefold(word)).collect();
    let repeat = format!("repeat:{}", flag(distinct.len() == 1));
    let counts = format!("{}:{}", names[0], names[1]);
    let all = [names[0].clone(), names[1].clone(), counts.clone(), repeat.clone(), format!("{repeat}:{counts}")];
    head_pairs(JOINED_FEATURE_PREFIX, &all, &format!(":direction:{}", item.source_group))
}

/// A token of Russian letters whose Latin reading is Latin letters, a trailing sign (`TERM_HEAD_TRAILING_SIGNS`) and the
/// leading dot of an extension aside, that Russian technical text uses at least in bucket `TERM_HEAD_MIN_LATIN_BUCKET` of
/// the term table, while its Cyrillic reading occurs in no Russian text the tables count (`сымю` is `csv.`, `сш` is `ci`,
/// `рвьш` is `hdmi`): the term head's class. A token the unknown-token head answers (a term typed right earlier in the
/// text) is that head's, words joined by hyphens are the joined-token head's, and an attested abbreviation is counted
/// among Cyrillic words. The question reads only the typed token, the text before it and the packaged term table, as the
/// trainer and the GPU path route frames by them (`head_question`, `context_action_cuda.heads_question`).
pub fn term_question(original: &str, before: &str, tables: &TermTables) -> bool {
    if count(original) < TERM_HEAD_MIN_LETTERS || !all_cyrillic(original) {
        return false;
    }
    let latin_reading = translate(original, "ru", "us");
    let core = pystr::rstrip_chars(&latin_reading, TERM_HEAD_TRAILING_SIGNS);
    let core = core.strip_prefix(TERM_HEAD_LEADING_SIGN).unwrap_or(core);
    if count(core) < TERM_HEAD_MIN_LETTERS || !(core.is_ascii() && pystr::isalpha(core)) {
        return false;
    }
    let latin = term_bucket(core, "latin", tables);
    latin.parse::<usize>().is_ok_and(|bucket| bucket >= TERM_HEAD_MIN_LATIN_BUCKET)
        && term_bucket(original, "cyrillic", tables) == "0"
        && term_bucket(original, "russian", tables) == "0"
        && !unknown_question(original, before, tables)
}

/// The term head's evidence, all it reads (it has no copy of the shared features): how often Russian technical text and
/// English text use the Latin reading, whether it ends in a sign typed on a Russian letter's key (`сымю` is `csv.`) or
/// opens with the dot of an extension (`юучу` is `.exe`), how many Russian words end with it (`russian_ending_bucket`) with
/// the token's length, which script the text before it is in, the band of the detector's score delta (as the message-start
/// head reads it), how the text after it was given (asked again with its converted neighbour after it, or not) and, for a
/// token alone in the field, whether a space or an end (Enter, a pause, a sign) ended it, with its letters: a term of two
/// letters alone at a space waits, a longer one converts, and read without the letters the wait pulled the longer ones and
/// the convert the shorter (`гш` became a suggestion, experiment E9f). A term of up to three letters alone in a field a
/// reader read empty is the first-term head's (`first_question`), not this head's.
/// Without the endings the head could tell the tail of a Russian word an edit left (`ев`) from a term's keys (`зк`) by the
/// length alone, and it kept short terms; the length is read with the ending only, for the same reason. Alone at a space
/// the frozen model waits, and a wait stands until a pause of one and a half seconds settles it: the head converts there
/// by its own weights (`йк` for `qr`, the owner's typing of 15.10.2026). Asked again once the Russian word after it went
/// back to Russian, the term is the same term: `зк` became `pr` in `займись зк и тз`, the layout followed, `и` came out as
/// `b`, and asked again with `и` after it the frozen model leaned to keeping `зк`, and the engine took both back.
fn term_evidence(item: &ContextEvidence, tables: &TermTables) -> Pairs {
    let latin = item.alternative.as_str();
    let counts = format!("latin:{}:english:{}", term_bucket(latin, "latin", tables), term_bucket(latin, "english", tables));
    let signed = format!("signed:{}", flag(latin.chars().next_back().is_some_and(|c| TERM_HEAD_TRAILING_SIGNS.contains(c))));
    let extension = format!("extension:{}", flag(latin.starts_with(TERM_HEAD_LEADING_SIGN)));
    let letters = format!("letters:{}", latin.chars().filter(|&c| ucd::isalpha(c)).count().min(ACTION_FEATURE_LENGTH_BUCKET_MAX_CHARACTERS));
    let before = format!("before:{}", dominant(&before_tail(item)));
    let ending = format!("ending:{}", russian_ending_bucket(&item.original, tables));
    let delta = format!("delta:{}", band(item.score_delta, START_DELTA_BAND_WIDTH, START_DELTA_BANDS));
    let boundary = format!("{before}:boundary:{}", boundary_name(&item.trigger));
    let after = format!("after:{}", item.after_origin.as_str());
    let names = [
        "bias".to_string(),
        counts.clone(),
        signed.clone(),
        extension,
        before.clone(),
        ending.clone(),
        delta.clone(),
        boundary.clone(),
        after.clone(),
        format!("{counts}:{before}"),
        format!("{signed}:{before}"),
        format!("{ending}:{letters}"),
        format!("{ending}:{before}"),
        format!("{ending}:{counts}"),
        format!("{ending}:{letters}:{counts}"),
        format!("{delta}:{before}"),
        format!("{boundary}:{ending}:{letters}"),
        format!("{boundary}:{letters}"),
        format!("{after}:{ending}"),
        format!("{after}:{counts}"),
    ];
    head_pairs(TERM_FEATURE_PREFIX, &names, "")
}

/// How many words of Russian prose end with the token, as the binary order of magnitude of their number
/// (`TERM_HEAD_ENDING_BUCKET_MAX` at most); `na` for a token of another length than `TERM_HEAD_ENDING_LETTERS`.
pub fn russian_ending_bucket(token: &str, tables: &TermTables) -> String {
    let word = pystr::casefold(token);
    if !TERM_HEAD_ENDING_LETTERS.contains(&count(&word)) {
        return "na".to_string();
    }
    bit_length(tables.russian_endings().count(&word)).min(TERM_HEAD_ENDING_BUCKET_MAX.to::<i64>()).to_string()
}

/// How many words of Russian prose begin with the token, as the binary order of magnitude of their number
/// (`TERM_HEAD_ENDING_BUCKET_MAX` at most); `na` for a token of another length than `TERM_HEAD_ENDING_LETTERS`.
pub fn russian_start_bucket(token: &str, tables: &TermTables) -> String {
    let word = pystr::casefold(token);
    if !TERM_HEAD_ENDING_LETTERS.contains(&count(&word)) {
        return "na".to_string();
    }
    bit_length(tables.russian_starts().count(&word)).min(TERM_HEAD_ENDING_BUCKET_MAX.to::<i64>()).to_string()
}

/// Whether a token ends as many Russian words as a tail the term head keeps does (`TERM_FRAGMENT_MIN_ENDING_BUCKET`).
fn tail_like(token: &str, tables: &TermTables) -> bool {
    if !TERM_HEAD_ENDING_LETTERS.contains(&count(token)) {
        return false;
    }
    let ending = russian_ending_bucket(token, tables);
    ending.parse::<usize>().is_ok_and(|bucket| bucket >= TERM_FRAGMENT_MIN_ENDING_BUCKET)
}

/// A token of the term head's class (`term_question`) of up to three letters, the most a term's ending is read for
/// (`TERM_HEAD_ENDING_LETTERS`), with no letter before it in the field: the first-term head's class when a field reader read
/// the field (the role, which the trainer's and the GPU path's routing do not see, is checked where the features are
/// made). The word after it is the one the engine asks it again with: a term converted there once a Russian word followed,
/// a token that waited once its next word was converted. The question reads only the typed token and the text before it.
pub fn first_question(original: &str, before: &str, _after: &str, tables: &TermTables) -> bool {
    count(original) <= *TERM_HEAD_ENDING_LETTERS.iter().max().expect("letters are listed") && !has_alpha(before) && term_question(original, before, tables)
}

/// The first-term head's evidence, every piece read with the boundary that ended the token (a space, or an end such as a
/// pause): its letters, how often Russian technical text and English prose use its Latin reading, how many Russian words
/// end and begin with it, and how the word after it was given (none, or the next word it is asked again with). Ended by a
/// pause, a token many Russian words begin with may be a word stopped in the middle (`уче` of `учеб`), and that answer
/// must not reach the space: evidence shared by both took the pause's answer to the space too and left `ци`, `пя` and `мц`
/// suggestions there at p 0.95-0.985 (candidate v67b). Asked again by the term head, a term converted there went back with
/// the Russian word after it on one corpus and stayed on another (`йк истек`, p 0.981 and 0.995, candidates v65 and v64f).
fn first_evidence(item: &ContextEvidence, tables: &TermTables) -> Pairs {
    let latin = item.alternative.as_str();
    let letters = format!("letters:{}", item.original.chars().filter(|&c| ucd::isalpha(c)).count());
    let boundary = format!("boundary:{}", boundary_name(&item.trigger));
    let counts = format!("latin:{}:english:{}", term_bucket(latin, "latin", tables), term_bucket(latin, "english", tables));
    let ending = format!("ending:{}", russian_ending_bucket(&item.original, tables));
    let start = format!("start:{}", russian_start_bucket(&item.original, tables));
    let after = format!("after:{}", item.after_origin.as_str());
    let names = [String::new(), letters.clone(), counts.clone(), format!("{ending}:{letters}"), start.clone(), format!("{start}:{letters}"), after.clone(), format!("{after}:{letters}"), format!("{after}:{counts}")];
    names.iter().map(|name| (format!("{FIRST_FEATURE_PREFIX}{boundary}{}{name}", if name.is_empty() { "" } else { ":" }), 1.0)).collect()
}

/// One letter typed in the Russian layout that is no Russian word of one letter (`short_words.TRUSTED_SINGLE_LETTER_WORDS`),
/// whose Latin reading is a letter too, right after a word of Cyrillic letters and a space, ended by a space or a sign
/// (`VARIABLE_HEAD_TRIGGERS)`: a Latin variable typed in the Russian layout in technical prose (`т` for `n` in `результат n -
/// 1`, `ч` for `x`), or a letter meant as written (`т.` of `и т. д.`, a word broken off in chat). After a word of Latin
/// letters the single-letter head answers (`letter_question`); with no word before it, or at a pause, the frozen model.
pub fn variable_question(original: &str, alternative: &str, before: &str, trigger: &str) -> bool {
    let trusted = ks_lang::short_words::TRUSTED_SINGLE_LETTER_WORDS;
    if count(original) != 1
        || !original.chars().all(cyrillic_letter)
        || count(alternative) != 1
        || !pystr::isalpha(alternative)
        || trusted.contains(&pystr::casefold(original).as_str())
        || !pystr::isspace(last(before, 1))
        || !VARIABLE_HEAD_TRIGGERS.contains(&trigger)
    {
        return false;
    }
    pystr::split(before).last().is_some_and(|word| all_cyrillic(word))
}

/// The variable head's evidence: the letter and its case, the boundary (a space, or the sign that ended it), the word
/// before it and how often Russian prose uses that word, whether the text before holds signs of code
/// (`VARIABLE_CODE_SIGNS`), Latin letters or digits, and how the word after it was given; the letter and the boundary are
/// each read with the rest. In chat such a letter is meant as written (`да я про то ч`), in a question about code it is a
/// variable (`для ч = 0.3`).
fn variable_evidence(item: &ContextEvidence, tables: &TermTables) -> Pairs {
    let tail = last(&item.field.before, VARIABLE_CODE_CONTEXT_CHARACTERS);
    let previous = pystr::casefold(pystr::split(&item.field.before).last().copied().unwrap_or(""));
    let following = pystr::casefold(first_word(&item.field.after));
    let letter = format!("letter:{}", pystr::casefold(&item.original));
    let boundary = punctuation_boundary(item);
    let rest = [
        format!("case:{}", if pystr::isupper(&item.original) { "upper" } else { "lower" }),
        format!("previous:{}", term_bucket(&previous, "russian", tables)),
        format!("code:{}", flag(any_in(VARIABLE_CODE_SIGNS, tail))),
        format!("latin:{}", flag(tail.chars().any(fold_latin))),
        format!("digit:{}", flag(tail.chars().any(ucd::isdigit))),
        format!("after:{}:{}", item.after_origin.as_str(), script(&following)),
    ];
    let mut names = vec!["bias".to_string(), letter.clone(), boundary.clone(), format!("word:{previous}")];
    names.extend(rest.iter().cloned());
    names.push(format!("{letter}:{boundary}"));
    for head in [&letter, &boundary] {
        names.extend(rest.iter().map(|name| format!("{head}:{name}")));
    }
    head_pairs(VARIABLE_FEATURE_PREFIX, &names, "")
}

/// `boundary:{trigger}:{boundary_text.strip() if trigger == 'punctuation' else ''}`.
fn punctuation_boundary(item: &ContextEvidence) -> String {
    format!("boundary:{}:{}", item.trigger, if item.trigger == "punctuation" { pystr::strip(&item.boundary_text) } else { "" })
}

/// One Latin letter whose Cyrillic reading is a Russian word of one letter (`short_words.TRUSTED_SINGLE_LETTER_WORDS`,
/// either case), the nearest letter before it Cyrillic, ended by a space or a sign (`CYRLETTER_HEAD_TRIGGERS)`: `в` typed `d`
/// in `разрабатывал и d документ` and `и` typed `b` in `посмотри b добавь`, where the English layout came on in the middle
/// of Russian text, and a Latin letter meant as written after Russian text (`язык C`, `витамин D`, `функция f`). The mirror
/// of the variable head's class. Any origin of the next word: the engine asks the letter at its own boundary, again beside
/// its next word once that is planned for conversion, and beside a next word kept as typed. With no letter before it the
/// message-start rule speaks; after Latin text the single-letter and resume heads answer.
pub fn cyrletter_question(original: &str, alternative: &str, before: &str, trigger: &str) -> bool {
    let trusted = ks_lang::short_words::TRUSTED_SINGLE_LETTER_WORDS;
    if count(original) != 1
        || !original.is_ascii()
        || !pystr::isalpha(original)
        || count(alternative) != 1
        || !trusted.contains(&pystr::casefold(alternative).as_str())
        || !CYRLETTER_HEAD_TRIGGERS.contains(&trigger)
    {
        return false;
    }
    last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS).chars().rev().find(|&c| ucd::isalpha(c)).is_some_and(cyrillic_letter)
}

/// The Cyrillic-letter head's evidence: the features it is asked with once more under its own names, so that it weighs the
/// lexicons' and Hunspell's verdicts in its class apart, and evidence of its own: the letter and its case, the boundary (a
/// space, or the sign that ended it), how often the word before it and the word after it occur, how the word after it was
/// given, whether the text before holds signs of code (`VARIABLE_CODE_SIGNS`), Latin letters or digits, and whether Hunspell
/// knows each reading; the letter, its case and the next word's origin are each read with the rest. In Russian prose the
/// letter is a word of it typed in the English layout (`и d документ`); in technical prose a Latin letter is meant as
/// written (`язык C`, `от a до b`).
fn cyrletter_evidence(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Pairs {
    let previous = pystr::split(&item.field.before).last().copied().unwrap_or("");
    // Signs of code, Latin letters and digits in the word right before it: a Latin letter is named right after them (`x =
    // 2 C`), and a digit two words back said nothing of `если d` (`в 2 1 если d документ`, the owner's typing).
    let tail = previous;
    let following = first_word(&item.field.after);
    let letter = format!("letter:{}", pystr::casefold(&item.original));
    let case = format!("case:{}", if pystr::isupper(&item.original) { "upper" } else { "lower" });
    let after = format!("after:{}:{}", item.after_origin.as_str(), script(&pystr::casefold(following)));
    let spelled = (
        flag(item.source_score.as_ref().is_some_and(|score| score.spell_known)),
        flag(item.target_score.as_ref().is_some_and(|score| score.spell_known)),
    );
    let mut rest = vec![
        punctuation_boundary(item),
        format!("code:{}", flag(any_in(VARIABLE_CODE_SIGNS, tail))),
        format!("latin:{}", flag(tail.chars().any(fold_latin))),
        format!("digit:{}", flag(tail.chars().any(ucd::isdigit))),
        format!("spell:{}:{}", spelled.0, spelled.1),
    ];
    rest.extend(neighbour_names("previous_word", previous, tables));
    rest.extend(neighbour_names("next_word", following, tables));
    // The word before it as such: after `и` or `что` a Russian word of one letter comes often, after `язык` or `функция` a
    // Latin letter named by it (candidate v81 e1, which read only how often that word occurs, left three in four of its
    // converted development frames a suggestion at the letter's own space).
    let spoken = pystr::casefold(&previous.chars().filter(|&c| ucd::isalpha(c)).collect::<String>());
    let word = format!("word:{}", if spoken.is_empty() { "none" } else { spoken.as_str() });
    let mut names = vec!["bias".to_string(), letter.clone(), case.clone(), after.clone(), word.clone()];
    names.extend(rest.iter().cloned());
    names.push(format!("{letter}:{case}"));
    names.push(format!("{letter}:{after}"));
    names.push(format!("{letter}:{word}"));
    for head in [&letter, &case, &after] {
        names.extend(rest.iter().map(|name| format!("{head}:{name}")));
    }
    head_pairs(CYRLETTER_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

/// Digits, then one or more groups of `ю` typed in the Russian layout (`DIGIT_DOT_SIGN_LETTERS`) and digits, the last group's
/// digits allowed to be none, whose other reading has the dot in place of each sign (`DIGIT_DOT_SIGNS`), at a space
/// (`DIGIT_DOT_HEAD_TRIGGERS)`: `2ю` for `2.`, `5ю2` for `5.2`, `1ю5ю3` for `1.5.3`, `192ю168ю1ю1` for `192.168.1.1` and
/// `1ю2ю` for `1.2.` where a person used to the English layout pressed its dot key in Russian text. Two signs side by side
/// (`1юю2`) and a token that opens with a sign are no number.
#[must_use]
pub fn digit_dot_question(original: &str, alternative: &str, trigger: &str) -> bool {
    if !DIGIT_DOT_HEAD_TRIGGERS.contains(&trigger) || count(original) != count(alternative) || leading_digits(original) == 0 {
        return false;
    }
    let groups: Vec<&str> = original.split(|c| DIGIT_DOT_SIGN_LETTERS.contains(c)).collect();
    let (last, inner) = groups.split_last().expect("split gives a part");
    !inner.is_empty()
        && inner.iter().all(|group| !group.is_empty() && group.chars().all(ucd::isdigit))
        && last.chars().all(ucd::isdigit)
        && original.chars().zip(alternative.chars()).all(|(typed, other)| if DIGIT_DOT_SIGN_LETTERS.contains(typed) { DIGIT_DOT_SIGNS.contains(other) } else { other == typed })
}

fn leading_digits(token: &str) -> usize {
    token.chars().position(|c| !ucd::isdigit(c)).unwrap_or_else(|| count(token))
}

/// The digit-dot head's evidence: the features it is asked with once more under its own names, and evidence of its own:
/// the sign letter, how many digits stand before the first sign and whether anything follows it, how often the word before
/// it occurs, the script of the word after it and how it was given, and whether the text before holds signs of code or Latin
/// letters; the sign letter is read with the rest. `пункт 2ю`, `версии 5ю2` and `версии 1ю5ю3` are dots. How many signs the
/// token holds is no evidence: every frame of the class typed from public text is a dot, whatever the count.
fn digit_dot_evidence(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Pairs {
    let head = leading_digits(&item.original);
    let sign = format!("sign:{}", pystr::slice(&item.original, Some(head.to::<i64>()), Some(head.to::<i64>() + 1)));
    let previous = pystr::split(&item.field.before).last().copied().unwrap_or("");
    let following = first_word(&item.field.after);
    let tail = last(&item.field.before, VARIABLE_CODE_CONTEXT_CHARACTERS);
    let mut rest = vec![
        format!("digits:{}", head.min(OPENING_SHORT_MAX_LETTERS)),
        format!("after_digits:{}", flag(head + 1 < count(&item.original))),
        format!("after:{}:{}", item.after_origin.as_str(), script(&pystr::casefold(following))),
        format!("code:{}", flag(any_in(VARIABLE_CODE_SIGNS, tail))),
        format!("latin:{}", flag(tail.chars().any(fold_latin))),
    ];
    rest.extend(neighbour_names("previous_word", previous, tables));
    let mut names = vec!["bias".to_string(), sign.clone()];
    names.extend(rest.iter().cloned());
    names.extend(rest.iter().map(|name| format!("{sign}:{name}")));
    head_pairs(DIGIT_DOT_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

/// A token of one sign of `QUOTE_HEAD_SIGNS` and letters of one script whose other reading is the other sign and letters, at
/// a space or a sign (`QUOTE_HEAD_TRIGGERS)`: `@Z` typed for `"Я` where a Russian message was begun in the English layout with
/// a quotation mark, and `@media`, `@property`, a mention or `"Я` meant as typed.
#[must_use]
pub fn quote_question(original: &str, alternative: &str, trigger: &str) -> bool {
    if !QUOTE_HEAD_TRIGGERS.contains(&trigger) || original.is_empty() || count(original) != count(alternative) {
        return false;
    }
    let (a, b) = (original.chars().next().expect("not empty"), alternative.chars().next().expect("not empty"));
    if !QUOTE_HEAD_SIGNS.contains(a) || !QUOTE_HEAD_SIGNS.contains(b) || a == b {
        return false;
    }
    [original, alternative].iter().all(|part| one_script_letters(pystr::slice(part, Some(1), None)))
}

fn one_script_letters(text: &str) -> bool {
    pystr::isalpha(text) && (text.is_ascii() || all_cyrillic(text))
}

/// The quote head's evidence: the features it is asked with once more under its own names, and evidence of its own: the
/// sign typed, the number of letters and their case, how often the letters occur as a Latin word in English prose and among
/// the Latin words of Russian technical text and as a Cyrillic one in Russian prose, whether text stands before it, how the
/// word after it was given and its script, and whether the text before holds signs of code; the sign is read with the rest.
/// `@Z сейчас` opens a Russian sentence; `@media (max-width` and `@property` open code.
fn quote_evidence(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Pairs {
    let word = pystr::slice(&item.original, Some(1), None);
    let other = pystr::slice(&item.alternative, Some(1), None);
    let (latin, cyrillic) = if word.is_ascii() { (word, other) } else { (other, word) };
    let case = if pystr::isupper(word) && count(word) > 1 {
        "upper"
    } else if pystr::isupper(first_char(word)) {
        "title"
    } else {
        "lower"
    };
    let following = first_word(&item.field.after);
    let tail = last(&item.field.before, VARIABLE_CODE_CONTEXT_CHARACTERS);
    let sign = format!("sign:{}", first_char(&item.original));
    let mut rest = vec![
        format!("letters:{}", count(word).min(OPENING_SHORT_MAX_LETTERS + 1)),
        format!("case:{case}"),
        format!("start:{}", flag(!has_alpha(&item.field.before))),
        format!("after:{}:{}", item.after_origin.as_str(), script(&pystr::casefold(following))),
        format!("code:{}", flag(any_in(VARIABLE_CODE_SIGNS, tail))),
    ];
    rest.extend(neighbour_names("letters", latin, tables));
    rest.extend(neighbour_names("reading", cyrillic, tables));
    let mut names = vec!["bias".to_string(), sign.clone()];
    names.extend(rest.iter().cloned());
    names.extend(rest.iter().map(|name| format!("{sign}:{name}")));
    head_pairs(QUOTE_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

/// One or two leading dashes (`DASH_HEAD_MAX_DASHES`) and letters of one script, digits after them allowed, in either
/// reading, at a space, a sign or the end of a line (`DASH_HEAD_TRIGGERS)`: a command-line flag typed in either layout, `-v`
/// meant as typed after `git` and `-м` typed for it with the Russian layout on, `--force`, `-v2`, `-цфеср` for `-watch`.
#[must_use]
pub fn dash_question(original: &str, alternative: &str, trigger: &str) -> bool {
    DASH_HEAD_TRIGGERS.contains(&trigger) && dash_shape(original) && dash_shape(alternative)
}

fn dash_shape(token: &str) -> bool {
    let dashes = count(token) - count(pystr::lstrip_chars(token, "-"));
    let letters = letters_of_flag(pystr::slice(token, Some(dashes.to::<i64>()), None));
    (1..=DASH_HEAD_MAX_DASHES).contains(&dashes) && pystr::isalpha(letters) && (letters.is_ascii() || all_cyrillic(letters))
}

/// The letters of a flag without the digits after them (`v` of `v2`).
fn letters_of_flag(rest: &str) -> &str {
    let mut end = rest.len();
    while let Some(c) = rest.get(..end).unwrap_or_default().chars().next_back() {
        if !ucd::isdigit(c) {
            break;
        }
        end -= c.len_utf8();
    }
    rest.get(..end).unwrap_or_default()
}

/// The dash head's evidence: the features it is asked with once more under its own names, and evidence of its own: the
/// number of dashes and of letters, their case, whether digits follow them, how often the letters occur as a Latin word in
/// English prose and among the Latin words of Russian technical text and as a Cyrillic one in Russian prose, how often the
/// word before the flag occurs, and whether the text before holds signs of code (`VARIABLE_CODE_SIGNS`). A flag follows a
/// command (`git -v`, `npm i --save`); a Russian word after a dash is rarely typed so.
fn dash_evidence(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Pairs {
    let dashes = count(&item.original) - count(pystr::lstrip_chars(&item.original, "-"));
    let letters = letters_of_flag(pystr::slice(&item.original, Some(dashes.to::<i64>()), None));
    let other = letters_of_flag(pystr::slice(&item.alternative, Some(dashes.to::<i64>()), None));
    let (latin, cyrillic) = if letters.is_ascii() { (letters, other) } else { (other, letters) };
    let case = if pystr::isupper(letters) {
        "upper"
    } else if pystr::isupper(first_char(letters)) {
        "title"
    } else {
        "lower"
    };
    let previous = pystr::split(&item.field.before).last().copied().unwrap_or("");
    let tail = last(&item.field.before, VARIABLE_CODE_CONTEXT_CHARACTERS);
    let mut rest = vec![
        format!("dashes:{dashes}"),
        format!("letters:{}", count(letters).min(OPENING_SHORT_MAX_LETTERS + 1)),
        format!("case:{case}"),
        format!("digits:{}", flag(count(letters) < count(&item.original) - dashes)),
        format!("code:{}", flag(any_in(VARIABLE_CODE_SIGNS, tail))),
    ];
    rest.extend(neighbour_names("letters", latin, tables));
    rest.extend(neighbour_names("reading", cyrillic, tables));
    rest.extend(neighbour_names("previous_word", previous, tables));
    let mut names = vec!["bias".to_string()];
    names.extend(rest.iter().cloned());
    names.extend(rest.iter().map(|name| format!("dashes:{dashes}:{name}")));
    head_pairs(DASH_FEATURE_PREFIX, &names, &format!(":direction:{direction}"))
}

/// A letter of the variable head's class (`variable_question`) asked once more with the token after it given as kept text
/// (`after_origin` `kept_next_word`), that token holding no letter and no dash alone (`sign_token_asked)`: a sign, signs or
/// digits (`ч =`, `м +`, `ч 2`). The engine asks a kept letter so when a token that reads alike in both layouts follows it
/// (`decide_letter_before_sign`), and a waiting one before any token kept as typed (`decide_with_kept_neighbour`). In a
/// question about code the letter is a Latin variable; before a number in Russian prose it is meant as written (`ГОСТ Р
/// 54960`). The question reads only the letter, the text around it and the origin, as the trainer and the GPU path route
/// frames by them.
#[must_use]
pub fn sign_question(original: &str, alternative: &str, before: &str, after: &str, trigger: &str, origin: AfterOrigin) -> bool {
    origin == AfterOrigin::KeptNextWord && sign_token_asked(first_word(after)) && variable_question(original, alternative, before, trigger)
}

/// Whether a letter is asked again with this token after it: one holding no letter that is no dash alone (`SIGN_DASH`).
#[must_use]
pub fn sign_token_asked(token: &str) -> bool {
    !pystr::strip_chars(token, SIGN_DASH).is_empty() && !has_alpha(token)
}

fn sign_token(after: &str) -> String {
    let token = first_word(after);
    if pystr::isdigit(token) {
        return "digits".to_string();
    }
    if count(token) <= SIGN_TOKEN_MAX_CHARACTERS { token.to_string() } else { "other".to_string() }
}

fn sign_kind(after: &str) -> &'static str {
    let token = first_word(after);
    if pystr::isdigit(token) {
        return "digits";
    }
    if token.chars().all(|c| SIGN_OPERATOR_SIGNS.contains(c)) { "operator" } else { "other" }
}

/// The sign head's evidence, all it reads beside the kept-neighbour question's: the token after the letter itself (up to
/// `SIGN_TOKEN_MAX_CHARACTERS` signs, or digits, or longer) and its kind (an operator, digits, other), the letter, its case,
/// how often Russian prose uses the word before it, and whether the text before holds signs of code (`VARIABLE_CODE_SIGNS`),
/// Latin letters or digits, each also read with the token and with its kind; the letter alone, as the two Russian `м +` of
/// the Leipzig sentences (`50 кв м + балкон`) outweighed every `м` before a formula sign once read with the sign
/// (candidate v76 e3). The variable head reads every such token as the same script: `=` after `для ч` went the way of the
/// dash in `е - все то, что`.
fn sign_evidence(item: &ContextEvidence, tables: &TermTables) -> Pairs {
    let tail = last(&item.field.before, VARIABLE_CODE_CONTEXT_CHARACTERS);
    let previous = pystr::casefold(pystr::split(&item.field.before).last().copied().unwrap_or(""));
    let token = format!("token:{}", sign_token(&item.field.after));
    let kind = format!("kind:{}", sign_kind(&item.field.after));
    let letter = format!("letter:{}", pystr::casefold(&item.original));
    let rest = [
        format!("case:{}", if pystr::isupper(&item.original) { "upper" } else { "lower" }),
        format!("previous:{}", term_bucket(&previous, "russian", tables)),
        format!("code:{}", flag(any_in(VARIABLE_CODE_SIGNS, tail))),
        format!("latin:{}", flag(tail.chars().any(fold_latin))),
        format!("digit:{}", flag(tail.chars().any(ucd::isdigit))),
    ];
    let mut names = vec!["bias".to_string(), token.clone(), kind.clone(), letter];
    names.extend(rest.iter().cloned());
    for head in [&token, &kind] {
        names.extend(rest.iter().map(|name| format!("{head}:{name}")));
    }
    head_pairs(SIGN_FEATURE_PREFIX, &names, "")
}

/// `[а-яё]` with `re.IGNORECASE`: the letter in either case, and the old Cyrillic letters that fold to `в`, `д`, `о`, `с`,
/// `т` and `ъ`.
fn cyrillic_ignore_case(c: char) -> bool {
    matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё' | '\u{1C80}'..='\u{1C86}')
}

/// `_DOTTED_READING.fullmatch(text)`: `[а-яё]{1,3}(?:\.[а-яё]{1,3})+\.?`, ignoring case.
fn dotted_reading(text: &str) -> bool {
    let mut parts: Vec<&str> = text.split('.').collect();
    if parts.last() == Some(&"") {
        parts.pop();
    }
    parts.len() >= 2 && parts.iter().all(|part| (1..=DOTTED_PART_MAX_LETTERS).contains(&count(part)) && part.chars().all(cyrillic_ignore_case))
}

/// A token typed in the English layout with `/`, the key of the Russian dot, whose Cyrillic reading is two or more groups of
/// up to `DOTTED_PART_MAX_LETTERS` letters joined by dots: a Russian abbreviation typed in the wrong layout (`n/r/` for
/// `т.к.`, `l/,/` for `д.б.`), or a Latin token of short parts meant as typed (`n/a`, `I/O`, `usr/bin`). A reading of one
/// group (`cv/` for `см.`, `dev/` for `вум.`) is no member: a word with the key of a dot after it is as often a part of a
/// path as a short Russian word ending a sentence, and the frozen model decides it.
#[must_use]
pub fn dotted_question(original: &str, alternative: &str) -> bool {
    original.is_ascii() && original.contains('/') && dotted_reading(alternative)
}

/// The term-table bucket (`term_bucket`) of the rarest part of a token in one table; a part that is no word at all (`,` of
/// `l/,/`, typed for `д.б.`) is rarer than any word: `na`.
fn rarest_part(parts: &[&str], alphabet: &str, tables: &TermTables) -> Checked<&'static str> {
    let buckets: Vec<&str> = parts.iter().filter(|part| !part.is_empty()).map(|part| term_bucket(part, alphabet, tables)).collect();
    if buckets.contains(&"na") {
        return Ok("na");
    }
    buckets.iter().copied().min_by_key(|bucket| bucket.parse::<i64>().unwrap_or(0)).ok_or(FeatureError("min() iterable argument is empty"))
}

/// The dotted-abbreviation head's evidence: the Cyrillic reading itself (the abbreviations are few: `т.к.`, `т.е.`, `т.д.`,
/// `т.п.`, `д.б.`), the lengths of its parts and its final dot, its case, the script of the word before and after it, and
/// how often the parts occur as words: the rarest part of the reading in Russian prose and the rarest part typed among the
/// Latin words of Russian technical text (`term_bucket`). Each part of `т.к.` is a Russian word of the table, no part of
/// `гык.ишт` (`usr/bin`) is. The reading, its shape and the two counts are read with each of the rest.
fn dotted_evidence(item: &ContextEvidence, tables: &TermTables) -> Checked<Pairs> {
    let reading = pystr::casefold(&item.alternative);
    let words = pystr::split(&item.field.before);
    let following = pystr::split(&item.field.after);
    let lengths: Vec<String> = reading.split('.').filter(|part| !part.is_empty()).map(|part| count(part).to_string()).collect();
    let shape = format!("shape:{}:{}", lengths.join("-"), flag(reading.ends_with('.')));
    let case = format!("case:{}", if pystr::isupper(first_char(&item.original)) { "upper" } else { "lower" });
    let before = format!("before:{}", words.last().map_or("start", |word| script(&pystr::casefold(word))));
    let after = format!("after:{}:{}", item.after_origin.as_str(), following.first().map_or("none", |word| script(&pystr::casefold(word))));
    let russian = rarest_part(&reading.split('.').collect::<Vec<_>>(), "russian", tables)?;
    let latin = rarest_part(&pystr::casefold(&item.original).split('/').collect::<Vec<_>>(), "latin", tables)?;
    let counts = format!("russian:{russian}:latin:{latin}");
    let reading_name = format!("reading:{reading}");
    let mut names = vec!["bias".to_string(), reading_name.clone(), shape.clone(), case.clone(), before.clone(), after.clone(), format!("russian:{russian}"), format!("latin:{latin}"), counts.clone()];
    for head in [&reading_name, &shape, &counts] {
        for name in [&case, &before, &after] {
            names.push(format!("{head}:{name}"));
        }
    }
    Ok(head_pairs(DOTTED_FEATURE_PREFIX, &names, ""))
}

/// Letters and ASCII digits alone, at least one of each, the letters all Latin or all Cyrillic.
pub fn letters_and_digits(token: &str) -> bool {
    let mut letters = token.chars().filter(|&c| ucd::isalpha(c)).peekable();
    let has_letters = letters.peek().is_some();
    has_letters
        && token.chars().any(|c| c.is_ascii_digit())
        && token.chars().all(|c| ucd::isalpha(c) || c.is_ascii_digit())
        && (token.chars().filter(|&c| ucd::isalpha(c)).all(|c| c.is_ascii()) || token.chars().filter(|&c| ucd::isalpha(c)).all(cyrillic_letter))
}

/// A token typed in Russian letters and digits, of at most `ALNUM_HEAD_MAX_CHARACTERS`, whose keys in the English layout are
/// Latin letters and digits, after text that is Russian or none: a Latin token typed in the Russian layout in Russian text
/// (`шзм6` for `ipv6`, `ч64` for `x64`), or a Russian one meant as typed (`1с`, `100мс`). How many letters it holds
/// besides its digits; `None` for any other token.
///
/// A comma or a full stop at the end of the Latin reading is set aside (`without_trailing_sign`: `шзм6б` for `ipv6,` before
/// the rest of a Russian sentence); any other reading with a sign is none (`2х` reads `2[`), nor a token with a sign inside (`-v2`,
/// `5ю2`): the frozen model decides those, and the lone-letter refusal (`context_policy`) a token of one letter. After
/// English text the frozen model decides too, and for a token typed in Latin letters, whose typed questions label `1c` of
/// Russian prose a conversion to `1с`.
fn letters_beside_digits(original: &str, alternative: &str, before: &str) -> Option<usize> {
    let (original, alternative) = without_trailing_sign(original, alternative);
    (count(original) <= ALNUM_HEAD_MAX_CHARACTERS
        && !original.is_ascii()
        && letters_and_digits(original)
        && alternative.is_ascii()
        && letters_and_digits(alternative)
        && dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) != "en")
        .then(|| original.chars().filter(|&c| ucd::isalpha(c)).count())
}

/// A token of two letters or more and digits, typed in Russian letters after text that is Russian or none
/// (`letters_beside_digits`): the class of the head of numbered names and units. `ту144` and `140кг` are meant as typed,
/// `ко45` is `rj45` typed in the Russian layout and `2аф` `2fa`.
///
/// It is asked when a text counts the token or its pattern in either reading (`TokenCounts::joined`), or speaks for one
/// reading of the two: their rarest parts with other numbers, or their letters alone, are counted in different orders
/// (`weakest_part`, `letters_in_text`), or either reading stands earlier in the text. Where no text writes the letters with a
/// number, letters alone a little commoner in the Latin reading ask nothing (`NUMBERED_LATIN_LETTERS_MIN_LEAN`).
///
/// Until cycle v101 the head of `alnum_question` answered the tokens the table counted, and the frozen model, fitted before
/// that head was, the rest: on the sets read in that cycle it turned 155 of 1 636 such Russian tokens into Latin letters
/// (`вл80`, `140кг`, `кв17`) and left 252 of 447 Latin ones in Russian letters (`ьш11` for `mi11`), while general text writes
/// their letters apart from a number. Of a token nothing is known of (`7йцв` for `7qwd`), and of one known alike in both
/// readings (`ТЧ3` and `NX3`: general text writes `ТЧ` before a number 9 times and `NX` 5), the head has nothing to say but
/// how often such tokens are Russian, and the frozen model, which reads the letters themselves, answers as before.
///
/// It is a head of its own because nine questions about such a token are asked for one about a token of one letter: fitted
/// together at any weight, they taught `м4`, `12р` and `а7` what holds for `rj45` and `ту144`, and more tokens of one letter
/// were typed wrong than had been typed right before (experiments e1 to g6 of cycle v101).
pub fn numbered_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> Checked<bool> {
    if letters_beside_digits(original, alternative, before).is_none_or(|letters| letters < 2) {
        return Ok(false);
    }
    let tokens = tables.alnum().map_err(|_| FeatureError("invalid term frequency table"))?;
    let alternative = without_trailing_sign(original, alternative).1;
    let (written, latin) = (pystr::casefold(original), pystr::casefold(alternative));
    let counts = TokenCounts::of(original, alternative, tokens, true);
    let (russian, english) = (bucket_of(counts.parts.0), bucket_of(counts.parts.1));
    let (typed_letters, read_letters) = letters_in_text(&written, &latin, tables, true)?;
    let lean = ratio_of(typed_letters, read_letters);
    let latin_lean = if counts.parts == (0, 0) { NUMBERED_LATIN_LETTERS_MIN_LEAN } else { 1 };
    Ok(counts.joined() || russian != english || lean > 0 || -lean >= latin_lean || {
        let words = earlier_words(before);
        words.contains(&written) || words.contains(&latin)
    })
}

/// A token of one letter and digits, typed in Russian letters after text that is Russian or none
/// (`letters_beside_digits`), that Russian text is known to write one way or the other: the letters-and-digits head's class.
/// `з67` is `p67` and `ч64` `x64` typed in the Russian layout, `1с` and `3д` are meant as typed.
///
/// Known is a token context-alnum-frequency.json counts whole as typed or in its Latin reading, or whose pattern
/// (`alnum_pattern`) it counts in either script, or whose either reading the text before already holds as a word (`ы3` after
/// `s3` typed right earlier): a version or model name is too rare to be counted whole, and its pattern is not (`ы3` is
/// `ы#` for `s#`).
///
/// One not asked here stays as typed (the lone-letter refusal of `context_policy`), and the questions about names and
/// units Russian text writes took that refusal from them, so three kinds are not asked by the Latin side alone, only by a
/// Russian count of their own or by an earlier word:
/// - by its pattern, a token of one letter that Russian text writes before or after some digits (`alnum_lead`, `alnum_trail`):
///   `т34` and `к31` beside `т1` and `к2`, `90л` and `21ч` beside `5л` and `2ч`, while `з67` and `ы23` are asked;
/// - by a Latin whole count, a token whose letter Russian text writes after other numbers of digits and not after this one:
///   `10л` by 40 of `10k`, `5т` by 6 of `5n` (the first candidate of cycle v100 turned `купил 30л` into `30k`);
/// - by a Latin whole count rarer than its letter is with other numbers of digits and below `ALNUM_COMMON_LATIN_BUCKET`:
///   the bolt `м10` by 6 of `v10`, while `р264` by 54 of `h264` is asked.
///
/// The question reads only the token, its other reading, the text before it and the packaged table, as the trainer and the
/// GPU path route frames by them.
pub fn alnum_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> Checked<bool> {
    if letters_beside_digits(original, alternative, before) != Some(1) {
        return Ok(false);
    }
    let (original, alternative) = without_trailing_sign(original, alternative);
    let tokens = tables.alnum().map_err(|_| FeatureError("invalid term frequency table"))?;
    let (cyrillic, latin) = (pystr::casefold(original), pystr::casefold(alternative));
    let patterns = tokens.alphabet(ALNUM_CYRILLIC_PATTERNS);
    let latin_count = tokens.alphabet("latin").count(&latin);
    let own_pattern = patterns.count(&alnum_pattern(&cyrillic)) > 0;
    let russian_name = alnum_lead(&cyrillic, patterns).unwrap_or(0);
    let russian_unit = alnum_trail(&cyrillic, patterns).is_some_and(|family| family > 0);
    // The letters Russian text writes with other numbers of digits alone: a unit (`10л`), or a name whose Latin reading is
    // rare beside them (`м10`).
    let foreign_length = !own_pattern && (russian_unit || (latin_count < russian_name && bucket_of(latin_count) < ALNUM_COMMON_LATIN_BUCKET));
    let by_pattern = russian_name == 0 && !russian_unit && (own_pattern || tokens.alphabet(ALNUM_LATIN_PATTERNS).count(&alnum_pattern(&latin)) > 0);
    Ok(tokens.alphabet("cyrillic").count(&cyrillic) > 0 || ((latin_count > 0 || by_pattern) && !foreign_length) || {
        let words = earlier_words(before);
        words.contains(&cyrillic) || words.contains(&latin)
    })
}

/// A token's pattern: its letters casefolded, each ASCII digit read as `ALNUM_PATTERN_DIGIT` (`З67` is `з##`, `p67` `p##`).
#[must_use]
pub fn alnum_pattern(token: &str) -> String {
    digits_as_one(&pystr::casefold(token))
}

/// The text with each ASCII digit read as `ALNUM_PATTERN_DIGIT`.
fn digits_as_one(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_digit() { ALNUM_PATTERN_DIGIT } else { c }).collect()
}

/// A token as the general sections of the letters-and-digits table count it: casefolded, but a name of one capital letter
/// and digits (`capital_name`) as it is written. General text writes the road `М4` 91 times and `м4` 3, so counted
/// together the road would speak for `м4` typed for `v4`.
#[must_use]
pub fn general_token(token: &str) -> String {
    if capital_name(token) { token.to_owned() } else { pystr::casefold(token) }
}

/// The pattern of `general_token`: `М4` is `М#`, `м4` is `м#`.
#[must_use]
pub fn general_pattern(token: &str) -> String {
    digits_as_one(&general_token(token))
}

/// A name of two letters or more before its number, as the sections of names and units written apart key it: `ту#`.
#[must_use]
pub fn apart_name(letters: &str) -> String {
    format!("{letters}{ALNUM_PATTERN_DIGIT}")
}

/// A unit of two letters or more after its number, as those sections key it: `#см`.
#[must_use]
pub fn apart_unit(letters: &str) -> String {
    format!("{ALNUM_PATTERN_DIGIT}{letters}")
}

/// How often the table counts the patterns of a token's letter followed by digits alone, of every length (`з#`, `з##`, ...
/// for `з67`), in a section: the family of a token that opens with one letter and goes on in digits; `None` for a token of
/// another shape.
fn alnum_lead(token: &str, section: &crate::flat_table::CountTable) -> Option<u64> {
    let mut characters = token.chars();
    let lead = characters.next().filter(|&c| ucd::isalpha(c))?;
    let digits = characters.as_str();
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((1..ALNUM_HEAD_MAX_CHARACTERS).map(|length| section.count(&format!("{lead}{}", ALNUM_PATTERN_DIGIT.to_string().repeat(length)))).sum())
}

/// How often the table counts the patterns of a token's letters after digits alone, of every number of digits (`#л`,
/// `##л`, ... for `90л`), in a section: the family of a token that opens in digits and ends in letters, as `alnum_lead` is
/// of one that opens with a letter; `None` for a token of another shape.
fn alnum_trail(token: &str, section: &crate::flat_table::CountTable) -> Option<u64> {
    let letters = token.trim_start_matches(|c: char| c.is_ascii_digit());
    if letters.len() == token.len() || !letters.chars().all(ucd::isalpha) {
        return None;
    }
    Some((1..ALNUM_HEAD_MAX_CHARACTERS).map(|length| section.count(&format!("{}{letters}", ALNUM_PATTERN_DIGIT.to_string().repeat(length)))).sum())
}

/// How often a section counts a pattern of one digit beyond the number it is written with most: English text writes `#nd` 22
/// times, 20 of them `2nd`, which says nothing of `6nd`, the keys of `6тв`. A pattern of more digits is counted as it is.
fn beyond_one_number(pattern: &str, whole: &crate::flat_table::CountTable, patterns: &crate::flat_table::CountTable) -> u64 {
    let counted = patterns.count(pattern);
    let Some((before, after)) = pattern.split_once(ALNUM_PATTERN_DIGIT).filter(|(_, after)| counted > 0 && !after.contains(ALNUM_PATTERN_DIGIT)) else {
        return counted;
    };
    let most = ('0'..='9').map(|digit| whole.count(&format!("{before}{digit}{after}"))).max().unwrap_or(0);
    counted.saturating_sub(most)
}

/// How often the table knows the rarest part of a token: each number with the letters after it in a token that opens in
/// digits (`1ч` and `30м` of `1ч30м`, `250см` of `250см3`), each name with the number after it in another one (`н2` and `о2`
/// of `н2о2`) and the letters that end it with the number before them (`д16` and `16т` of `д16т`). A part is counted with a
/// number of any length: joined to it, in the sections of whole tokens and of patterns given, and, of two letters or more,
/// `apart` from it. A section that counts the token itself counts its part with every number (`beyond_one_number`): it
/// writes `2nd` for what it is.
fn weakest_part(token: &str, tokens: &crate::flat_table::CountTables, joined: [(&str, &str); 2], apart: &str) -> u64 {
    let digit = |c: char| c.is_ascii_digit();
    // The names, each before a number, and the units, each after one.
    let (names, units) = if token.starts_with(digit) { ("", token) } else { token.split_at(token.rfind(digit).map_or(0, |place| place + 1)) };
    let known = |(letters, unit): (&str, bool)| -> u64 {
        let with_number = |length: usize| {
            let number = ALNUM_PATTERN_DIGIT.to_string().repeat(length);
            let part = if unit { format!("{number}{letters}") } else { format!("{letters}{number}") };
            let counted = |(whole, patterns): &(&str, &str)| {
                let (whole, patterns) = (tokens.alphabet(whole), tokens.alphabet(patterns));
                if whole.count(token) > 0 { patterns.count(&part) } else { beyond_one_number(&part, whole, patterns) }
            };
            joined.iter().map(counted).sum::<u64>()
        };
        let set_apart = if count(letters) > 1 { tokens.alphabet(apart).count(&if unit { apart_unit(letters) } else { apart_name(letters) }) } else { 0 };
        (1..ALNUM_HEAD_MAX_CHARACTERS).map(with_number).sum::<u64>() + set_apart
    };
    let parts = names.split(digit).map(|letters| (letters, false)).chain(units.split(digit).map(|letters| (letters, true)));
    parts.filter(|(letters, _)| !letters.is_empty()).map(known).min().unwrap_or(0)
}

/// `weakest_part` of a token typed in Russian letters, as Russian text counts it, and of its Latin reading, as English does.
fn weakest_parts(written: &str, latin: &str, tokens: &crate::flat_table::CountTables) -> (u64, u64) {
    (
        weakest_part(written, tokens, [("cyrillic", ALNUM_CYRILLIC_PATTERNS), (ALNUM_GENERAL_CYRILLIC, ALNUM_GENERAL_CYRILLIC_PATTERNS)], ALNUM_APART_CYRILLIC),
        weakest_part(latin, tokens, [("latin", ALNUM_LATIN_PATTERNS), (ALNUM_GENERAL_LATIN, ALNUM_GENERAL_LATIN_PATTERNS)], ALNUM_APART_LATIN),
    )
}

/// How often the texts of context-alnum-frequency.json write a token of letters and digits typed in Russian letters, the
/// first of each pair, and its Latin reading, the second. Russian text writes the token with its last letter, also where the
/// Latin reading sets that key aside as a sign (`without_trailing_sign`).
struct TokenCounts {
    /// The whole token in Russian technical text, and its pattern there.
    whole: (u64, u64),
    pattern: (u64, u64),
    /// The same in general text.
    whole_there: (u64, u64),
    pattern_there: (u64, u64),
    /// The rarest part of a token of two letters or more (`weakest_parts`), nothing for a token of one.
    parts: (u64, u64),
}

impl TokenCounts {
    /// The counts of `original` and of its Latin reading without a sign at its end. A pattern of one digit counts for a token
    /// of two letters or more (`numbered`) as far as it is written with more numbers than one.
    fn of(original: &str, alternative: &str, tokens: &crate::flat_table::CountTables, numbered: bool) -> Self {
        let (written, latin) = (pystr::casefold(original), pystr::casefold(alternative));
        let (general_written, general_latin) = (general_token(original), general_token(alternative));
        let count = |section: &str, key: &str| tokens.alphabet(section).count(key);
        let pattern = |token: &str, counted: u64, whole: &str, patterns: &str| {
            let (pattern, patterns) = (digits_as_one(token), tokens.alphabet(patterns));
            if numbered && counted == 0 { beyond_one_number(&pattern, tokens.alphabet(whole), patterns) } else { patterns.count(&pattern) }
        };
        let whole = (count("cyrillic", &written), count("latin", &latin));
        let whole_there = (count(ALNUM_GENERAL_CYRILLIC, &general_written), count(ALNUM_GENERAL_LATIN, &general_latin));
        TokenCounts {
            whole,
            pattern: (pattern(&written, whole.0, "cyrillic", ALNUM_CYRILLIC_PATTERNS), pattern(&latin, whole.1, "latin", ALNUM_LATIN_PATTERNS)),
            whole_there,
            pattern_there: (
                pattern(&general_written, whole_there.0, ALNUM_GENERAL_CYRILLIC, ALNUM_GENERAL_CYRILLIC_PATTERNS),
                pattern(&general_latin, whole_there.1, ALNUM_GENERAL_LATIN, ALNUM_GENERAL_LATIN_PATTERNS),
            ),
            parts: if numbered { weakest_parts(&written, &latin, tokens) } else { (0, 0) },
        }
    }

    /// Whether a text writes the token itself, or another with its pattern, in either reading.
    fn joined(&self) -> bool {
        [self.whole, self.pattern, self.whole_there, self.pattern_there] != [(0, 0); 4]
    }

    /// Everything any text knows of each reading, summed.
    fn sides(&self) -> (u64, u64) {
        let all = [self.whole, self.pattern, self.whole_there, self.pattern_there, self.parts];
        all.iter().fold((0, 0), |(russian, english), counted| (russian + counted.0, english + counted.1))
    }
}

/// How often prose and terms hold the longest run of letters of a token typed in Russian letters, and of its Latin reading.
/// Of a token of two letters or more (`numbered`) a run of one letter is not counted: English text writes `x` alone a
/// hundred times as often as Russian text `ч`, which says nothing of `1ч30м` (it became `1x30v`).
fn letters_in_text(written: &str, latin: &str, tables: &TermTables, numbered: bool) -> Checked<(u64, u64)> {
    let (cyrillic, english) = (longest_run(written, russian_letter)?, longest_run(latin, english_letter)?);
    if numbered && count(cyrillic) < 2 {
        return Ok((0, 0));
    }
    Ok((
        tables.term("russian").count(cyrillic).max(tables.term("cyrillic").count(cyrillic)),
        tables.term("english").count(english).max(tables.term("latin").count(english)),
    ))
}

/// A token typed in the Russian layout and its Latin reading without the one comma or full stop that reading ends in, typed
/// with `б` or `ю` (`TERM_HEAD_TRAILING_SIGNS`): `шзм6б` for `ipv6,` is asked and read as `шзм6` for `ipv6`, as the term head
/// sets aside the sign after `сымю` for `csv.`. Any other pair stays as it is.
#[must_use]
pub fn without_trailing_sign<'a>(original: &'a str, alternative: &'a str) -> (&'a str, &'a str) {
    let last_sign = alternative.chars().last().is_some_and(|sign| TERM_HEAD_TRAILING_SIGNS.contains(sign));
    let last_letter = original.chars().last().is_some_and(cyrillic_letter);
    if last_sign && last_letter { (pystr::slice(original, None, Some(-1)), pystr::slice(alternative, None, Some(-1))) } else { (original, alternative) }
}

/// The runs of letters (`L`) and digits (`D`) of a token, each with its length up to `ALNUM_RUN_LENGTH_MAX`: `м12` is `L1D2`,
/// `и2с` `L1D1L1`, `100мс` `D3L2`; a token of more than `ALNUM_SHAPE_MAX_RUNS` runs is `many`.
#[must_use]
pub fn alnum_shape(token: &str) -> String {
    let mut runs: Vec<(char, usize)> = Vec::new();
    for c in token.chars() {
        let kind = if ucd::isdigit(c) { 'D' } else { 'L' };
        match runs.last_mut() {
            Some(run) if run.0 == kind => run.1 += 1,
            _ => runs.push((kind, 1)),
        }
    }
    if runs.len() > ALNUM_SHAPE_MAX_RUNS {
        return "many".to_string();
    }
    runs.iter().map(|(kind, size)| format!("{kind}{}", (*size).min(ALNUM_RUN_LENGTH_MAX))).collect()
}

/// A name of digits and one capital letter before or after them (`М4`, `А4`, `Т34`, the house `3А`), which the
/// letters-and-digits head reads apart from the same keys typed small: `м4` is `v4` typed in the Russian layout and `М4` a
/// road. Text about programs writes `V4` and no road, so the head learns these names from news and web text as well, and
/// the lessons must not reach `м4` (experiments e18, e20 and e28 of cycle v100, where they did and `м4` meant `v4` stayed:
/// the owner's typing).
#[must_use]
pub fn capital_name(token: &str) -> bool {
    let digits = token.strip_prefix(ucd::isupper).or_else(|| token.strip_suffix(ucd::isupper)).unwrap_or("");
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

/// The binary order of magnitude by which a Cyrillic count outnumbers a Latin one, `ALNUM_RATIO_BOUND` at most either way.
fn ratio_of(cyrillic: u64, latin: u64) -> i64 {
    clamp_int(bit_length(cyrillic) - bit_length(latin), ALNUM_RATIO_BOUND)
}

/// The longest run of the characters `wanted` accepts, the first of equals: `max(re.findall(..), key=len)`.
fn longest_run(text: &str, wanted: fn(char) -> bool) -> Checked<&str> {
    let mut best: Option<&str> = None;
    for run in text.split(|c: char| !wanted(c)).filter(|part| !part.is_empty()) {
        if best.is_none_or(|found| count(run) > count(found)) {
            best = Some(run);
        }
    }
    best.ok_or(FeatureError("max() iterable argument is empty"))
}

/// The letters-and-digits head's evidence: how often Russian text writes the token as typed and its Latin reading as whole
/// tokens (context-alnum-frequency.json: `1с` 1 363 times and `1c` 134, `ipv6` 351 and `шзм6` never), each as a bucket of
/// the term tables' bounds, with the binary order of magnitude by which one outnumbers the other (`ALNUM_RATIO_BOUND` at most
/// either way); the same order for the longest run of letters of each reading in the term tables (Russian text for the
/// Cyrillic run, English prose or Russian technical text for the Latin one) and whether either occurs; its shape (runs of
/// letters and digits), the case of its letters, the script of the text and of the word before it, whether that text holds
/// signs of code (`VARIABLE_CODE_SIGNS`) or digits, the boundary and how the word after it was given; the shape and both
/// orders are read with the rest. The shared features read every digit as one class: `1С` became `1C` in Russian prose and
/// `2фа` `2af`, while `м67` for `v67` stayed a suggestion and `x64` typed in the Russian layout stayed `ч64` (the owner's
/// typing, ru.stackoverflow messages of 2023). A token too rare to be counted whole is read by its pattern
/// (`alnum_pattern`), counted in each script as the token is and with its order; by the family of its letter if it is one
/// letter and digits (how often Russian text and Latin text write that letter followed by digits at all: Russian text
/// writes `а1` and `п2`, and a Russian letter no such token opens is a Latin token's key), or of its letters after the digits
/// (`л` of `90л`, `гб` of `500гб`: Russian text writes litres after any number, and no token of digits ends in `пи`, the keys
/// of `gb`); and by whether the text before holds either reading as a word, the Latin one a sign of a term typed in the
/// other layout, the typed one of a token meant as typed. Each of the three is read with how the word after it was given: a Russian word converted after the token is
/// what a Russian phrase holds around a term and around a Russian token alike. The pattern is also read with the family:
/// a pattern Russian text never writes is a Latin token's key when no Russian token opens with its letter (`з67` for
/// `p67`), and only half the evidence when Russian text writes that letter with digits (`т34`, `к31`). A token whose last
/// letter is read as a sign (`2тб` as `2n,`) is counted on its Russian side whole, sign letter included, as Russian text
/// writes it: `2тб` and `#тб` are counted where `2т` is not, and read without that letter `диск на 2тб` became `2n,`. A name
/// of one capital letter and digits (`capital_name`: `М4`) is read apart: each of its features ends in
/// `ALNUM_CAPITAL_NAME_SUFFIX`. A question asked again about a token the engine converted, once the word after it
/// went the other way (`ContextEvidence::revisit`), is read as such, with both orders: a Latin token in a Russian phrase is
/// followed by Russian words, and the person who forgot the change to English types them in English letters, while the
/// change after a Russian token converted by mistake is the engine's own (the captured questions asked again: 4 118 kept
/// converted, 148 taken back). Read as a first question, `м4` for `v4` asked again before `для` fell under the threshold
/// and went back (the owner's typing).
///
/// The counts above are those of ru.stackoverflow, which writes neither the console `пс5` nor its keys `зы5`: both had no
/// Russian count, and the head could not tell a name meant as typed from a Latin one. The table counts the token and its
/// pattern in general text as well (the Leipzig corpora: news, web, Wikipedia; `general_token`), each side with its order
/// (`there`, `pattern_there`), and the family of its letters there (`letters_there`), each read with the shape, the case and
/// the word after. What no count of either text knows in Russian letters, the token or its pattern, is said at once
/// (`nowhere`), beside how often they write its Latin reading: each count alone is a weak sign of a Latin token's keys, and
/// all of them empty a strong one (`фь5` for `am5`). The orders of the two texts are not read with each other: the head that
/// read them so kept and converted no better (experiments e40 and e41 of cycle v100), and the pair made for `20р`, counted in
/// Latin and a unit of general text, was too rare to be among the features chosen (e44).
pub fn alnum_evidence(item: &ContextEvidence, tables: &TermTables) -> Checked<Pairs> {
    let original = without_trailing_sign(&item.original, &item.alternative).0;
    Ok(head_pairs(ALNUM_FEATURE_PREFIX, &letters_and_digits_names(item, tables, false)?, if capital_name(original) { ALNUM_CAPITAL_NAME_SUFFIX } else { "" }))
}

/// The evidence of the head of numbered names and units (`numbered_question`): that of the letters-and-digits head
/// (`alnum_evidence`), under a prefix of its own, and two things more.
///
/// How often each text writes the letters of the token with another number, joined or apart (`parts`, `weakest_part`).
/// General text writes most names and units of two letters or more apart from their number (`Ту-144`, `кв. 17`, `172 см`,
/// `GTX 1050`), where none of the table's other sections counts them, and a chat writes them joined: `ту144` and `140кг` were
/// typed by no text of the table and became `ne144` and `140ru`. A token of several numbers is read by its rarest part: none
/// counts `5ч40м` or `250см3`, and each counts hours, minutes and centimetres (they became `5x40v` and `250cv3` in experiments
/// i1 to i4 of cycle v101).
///
/// Everything any text knows of either reading, summed (`sides`) and read with the rest: each count alone says little of
/// `гы9` for `us9`, and no Russian count of any kind beside letters English text writes says it is a Latin token's keys.
pub fn numbered_evidence(item: &ContextEvidence, tables: &TermTables) -> Checked<Pairs> {
    Ok(head_pairs(NUMBERED_FEATURE_PREFIX, &letters_and_digits_names(item, tables, true)?, ""))
}

/// The names of the features of a token of letters and digits, without a head's prefix: those of `alnum_evidence`, and for
/// a token of two letters or more those `numbered_evidence` adds.
fn letters_and_digits_names(item: &ContextEvidence, tables: &TermTables, numbered: bool) -> Checked<Vec<String>> {
    let tokens = tables.alnum().map_err(|_| FeatureError("invalid term frequency table"))?;
    let (original, alternative) = without_trailing_sign(&item.original, &item.alternative);
    let cyrillic = pystr::casefold(original);
    let latin = pystr::casefold(alternative);
    // What Russian text would have to write: the token with its last letter, also where the Latin reading sets that key
    // aside as a sign.
    let written = pystr::casefold(&item.original);
    let counts = TokenCounts::of(&item.original, alternative, tokens, numbered);
    let ((typed, other), (typed_pattern, other_pattern)) = (counts.whole, counts.pattern);
    let token = format!("token:{}:{}", bucket_of(typed), bucket_of(other));
    let whole = format!("whole:{}", ratio_of(typed, other));
    let pattern = format!("pattern:{}:{}", bucket_of(typed_pattern), bucket_of(other_pattern));
    let signed = if original == item.original { "signed:none".to_string() } else { format!("signed:{}:{}", bucket_of(typed), bucket_of(typed_pattern)) };
    let pattern_ratio = format!("pattern_ratio:{}", ratio_of(typed_pattern, other_pattern));
    let lead = match (alnum_lead(&cyrillic, tokens.alphabet(ALNUM_CYRILLIC_PATTERNS)), alnum_lead(&latin, tokens.alphabet(ALNUM_LATIN_PATTERNS))) {
        (Some(russian), Some(english)) => format!("lead:{}:{}", bucket_of(russian), bucket_of(english)),
        _ => match (alnum_trail(&written, tokens.alphabet(ALNUM_CYRILLIC_PATTERNS)), alnum_trail(&latin, tokens.alphabet(ALNUM_LATIN_PATTERNS))) {
            (Some(russian), Some(english)) => format!("trail:{}:{}", bucket_of(russian), bucket_of(english)),
            _ => "lead:none".to_string(),
        },
    };
    let earlier = earlier_words(&item.field.before);
    let echo = format!("echo:{}:{}", flag(earlier.contains(&latin)), flag(earlier.contains(&cyrillic) || earlier.contains(&written)));
    let (russian, english) = letters_in_text(&written, &latin, tables, numbered)?;
    let ratio = format!("ratio:{}", ratio_of(russian, english));
    let seen = format!("seen:{}:{}", flag(russian > 0), flag(english > 0));
    let shape = format!("shape:{}", alnum_shape(original));
    let letters: Vec<char> = original.chars().filter(|&c| ucd::isalpha(c)).collect();
    let case = format!(
        "case:{}",
        if letters.iter().all(|&c| ucd::isupper(c)) {
            "upper"
        } else if !letters.iter().any(|&c| ucd::isupper(c)) {
            "lower"
        } else {
            "mixed"
        }
    );
    let tail = last(&item.field.before, VARIABLE_CODE_CONTEXT_CHARACTERS);
    let words = pystr::split(&item.field.before);
    let following = pystr::casefold(first_word(&item.field.after));
    let before = format!("before:{}:{}", dominant(&pystr::casefold(tail)), words.last().map_or("start", |word| script(&pystr::casefold(word))));
    let code = format!("code:{}:digit:{}", flag(any_in(VARIABLE_CODE_SIGNS, tail)), flag(tail.chars().any(ucd::isdigit)));
    let boundary = punctuation_boundary(item);
    // The head of numbered names is told of the next word and not of how the engine came to ask beside it, whether it waited
    // for that word or asks again about a token it converted. Those second questions were captured from another model's
    // conversions, a third of them wrong, which says nothing of the tokens this head converts itself: told of them, it took
    // back a name in capitals beside the next word (0.979 where the space had converted it at 0.9998).
    let origin = if numbered && item.after_origin != AfterOrigin::None { "next" } else { item.after_origin.as_str() };
    let after = format!("after:{origin}:{}", script(&following));
    let read_with_after = [&pattern, &lead, &echo].map(|name| format!("{name}:{after}"));
    let pattern_with_lead = format!("{pattern}:{lead}");
    // The same counts of general text, the Russian side whole again. What neither text writes in Russian (`4пи` for `4gb`,
    // `фь5` for `am5`) and what general text alone writes (`пс5`, `20кг`) are told apart by them alone.
    let ((written_there, read_there), (family_there, other_family_there)) = (counts.whole_there, counts.pattern_there);
    let there = format!("there:{}", ratio_of(written_there, read_there));
    let pattern_there = format!("pattern_there:{}", ratio_of(family_there, other_family_there));
    // The family of the letters there, before the digits or after them: volts (`в` of `3в`) are written after many numbers.
    let letters = |token: &str, section: &str| alnum_lead(token, tokens.alphabet(section)).or_else(|| alnum_trail(token, tokens.alphabet(section)));
    let letters_there = match (letters(&general_token(&item.original), ALNUM_GENERAL_CYRILLIC_PATTERNS), letters(&general_token(alternative), ALNUM_GENERAL_LATIN_PATTERNS)) {
        (Some(russian), Some(english)) => format!("letters_there:{}", ratio_of(russian, english)),
        _ => "letters_there:none".to_string(),
    };
    // Whether no text counts the token or its pattern in Russian letters, beside how often they count the Latin reading.
    let nowhere = format!("nowhere:{}", flag(typed + typed_pattern + written_there + family_there == 0));
    let nowhere_read = format!("{nowhere}:{}", bucket_of(other + other_pattern + read_there + other_family_there));
    let revisit = if item.revisit && !numbered {
        let mut read = vec!["revisit".to_string()];
        read.extend([&whole, &pattern_ratio, &there, &pattern_there].map(|name| format!("revisit:{name}")));
        read
    } else {
        Vec::new()
    };
    let rest = [case, before, code, boundary, after];
    let mut names = vec!["bias".to_string(), token, whole.clone(), shape.clone(), ratio.clone(), seen.clone()];
    names.extend(rest.iter().cloned());
    names.push(format!("{shape}:{whole}"));
    names.push(format!("{shape}:{ratio}"));
    names.push(format!("{whole}:{ratio}"));
    names.push(format!("{ratio}:{seen}"));
    for head in [&shape, &whole, &ratio] {
        names.extend(rest.iter().map(|name| format!("{head}:{name}")));
    }
    let [case, .., after] = &rest;
    for counted in [&there, &pattern_there, &letters_there, &nowhere] {
        names.extend([&shape, case, after].map(|name| format!("{counted}:{name}")));
    }
    names.push(format!("token_there:{}:{}", bucket_of(written_there), bucket_of(read_there)));
    names.push(format!("family_there:{}:{}", bucket_of(family_there), bucket_of(other_family_there)));
    if numbered {
        // The parts of the token, with any number and apart from it as well: general text writes `Ту-144` and `172 см`, a chat
        // `ту144` and `172см`.
        let ((russian, english), (all_russian, all_english)) = (counts.parts, counts.sides());
        let parts_ratio = format!("parts_ratio:{}", ratio_of(russian, english));
        let sides = format!("sides:{}:{}", bucket_of(all_russian), bucket_of(all_english));
        names.extend([&shape, after].map(|name| format!("{parts_ratio}:{name}")));
        names.extend([&shape, &ratio, case, after].map(|name| format!("{sides}:{name}")));
        names.push(format!("{sides}:{shape}:{ratio}"));
        names.push(format!("{nowhere}:{parts_ratio}"));
        names.extend([parts_ratio, format!("parts:{}:{}", bucket_of(russian), bucket_of(english)), sides]);
    }
    names.extend([there, pattern_there, letters_there, nowhere, nowhere_read]);
    names.extend([pattern, pattern_ratio, lead, echo]);
    names.extend(read_with_after);
    names.extend([pattern_with_lead, signed]);
    names.extend(revisit);
    Ok(names)
}

/// A token of `BRIEF_HEAD_LETTERS` Latin letters with no letter before or after it in the field, whose keys in the Russian
/// layout are Russian letters: a short message typed in the English layout, `ytn` for `нет`, `jr` for `ок`, `tot` for
/// `еще`. The message-start head starts at four letters, because at three it turned Russian words typed as meant into Latin
/// (`чук`, `дес`): this head answers Latin letters alone, and a Russian token stays with the frozen model. A token the
/// upper-case head answers (`upper_question`) is no member: counted without case, `BYN` typed as meant became `ИНТ`; and so
/// the known-reply head, whose class is a part of this one, does not answer it either. A token in capitals of a pair the
/// counts leave alive stays (`TOT` sent alone for `ЕЩЕ`). The question reads only the typed token, its other reading, the
/// text around it and the tables, as the trainer routes frames by them (`head_question`).
pub fn brief_question(original: &str, alternative: &str, before: &str, after: &str, tables: &TermTables) -> Checked<bool> {
    if !(BRIEF_HEAD_LETTERS.contains(&count(original)) && original.is_ascii() && pystr::isalpha(original)) {
        return Ok(false);
    }
    Ok(!has_alpha(before) && !has_alpha(after) && !upper_question(original, alternative, before, tables)?)
}

/// The larger of two counts of the Russian reading and of the Latin one, as the brief heads read them.
fn brief_counts(latin: &str, cyrillic: &str, tables: &TermTables) -> (i64, i64) {
    let (latin, cyrillic) = (pystr::casefold(latin), pystr::casefold(cyrillic));
    let russian = tables.term("russian").count(&cyrillic).max(tables.term("cyrillic").count(&cyrillic));
    let other = tables.term("english").count(&latin).max(tables.term("latin").count(&latin));
    (russian.to::<i64>(), other.to::<i64>())
}

/// Whether the counts settle a short Latin token as the keys of a Russian word: its Cyrillic reading counted in Russian
/// text at least `BRIEF_SETTLED_MIN_COUNT` times and `BRIEF_SETTLED_DOMINANCE` times as often as the token in English prose or
/// Russian technical text, where it occurs fewer than `BRIEF_SETTLED_OTHER_MAXIMUM` times (`ytn` and `нет`, `gy` and `пн`), as
/// `context_deferral.counted_reading` settles the calibration's lone words with the Latin count of English prose added. `ds`
/// (`вы`, 108 Latin counts), `ij` (`шо`, 84 against 29) are not settled.
pub fn brief_settled(latin: &str, cyrillic: &str, tables: &TermTables) -> bool {
    let (russian, other) = brief_counts(latin, cyrillic, tables);
    russian >= BRIEF_SETTLED_MIN_COUNT && other < BRIEF_SETTLED_OTHER_MAXIMUM && russian >= BRIEF_SETTLED_DOMINANCE * other
}

/// Whether the counts settle a short Latin token a lexicon knows as the keys of a Russian word all the same: its Cyrillic
/// reading counted in Russian text at least `BRIEF_KNOWN_MIN_COUNT` times and `BRIEF_KNOWN_DOMINANCE` times as often as the
/// token in English prose or Russian technical text. The English lexicon knows `jr` (`Jr`), which English prose uses 13
/// times and Russian text `ок` 7 180 times; `ha` (28 against 273) stays a word.
pub fn brief_dominant(latin: &str, cyrillic: &str, tables: &TermTables) -> bool {
    let (russian, other) = brief_counts(latin, cyrillic, tables);
    russian >= BRIEF_KNOWN_MIN_COUNT && russian >= BRIEF_KNOWN_DOMINANCE * other && other < BRIEF_SETTLED_OTHER_MAXIMUM
}

/// A short message typed in the English layout (`brief_question`) whose Russian reading outnumbers its keys by far
/// (`brief_dominant)`: `ytn` for `нет`, and `jr` for `ок`, which the English lexicon knows as `Jr`. The question reads only
/// the typed token, its other reading, the text around it and the tables, as the trainer routes frames by them.
pub fn known_reply_question(original: &str, alternative: &str, before: &str, after: &str, tables: &TermTables) -> Checked<bool> {
    Ok(brief_question(original, alternative, before, after, tables)? && brief_dominant(original, alternative, tables))
}

/// A short reply (`known_reply_question`) ended by a space or by Enter, which sends a message: the question the reply head
/// answers alone. Of the 115 tokens of the class, 0.82.1 waited 1.5 s on seven at a space (`jr` for `ок`, `tot` for `еще`,
/// `xtv` for `чем`) and kept two, and suggested `tot` sent with Enter, at p 0.989, which leaves it Latin; at a pause and at a
/// sign the rest of the model answers, as before: a pause in the middle of an English word (`gr` of `great`) is no reply. So
/// does it at the space or Enter after a sign typed right after the token (`literal_tail`): the head converts every token it
/// is asked, and `Jr.` of a signature in English, asked at the space after the dot, became `Ок.` in the development split.
pub fn reply_question(original: &str, alternative: &str, before: &str, after: &str, trigger: &str, literal_tail: &str, tables: &TermTables) -> Checked<bool> {
    Ok(REPLY_HEAD_TRIGGERS.contains(&trigger) && literal_tail.is_empty() && known_reply_question(original, alternative, before, after, tables)?)
}

/// The known-reply head's evidence: whether a lexicon of the profile knows the token as typed, the boundary that ended it,
/// its case and the application, the first read with each of the others. No count: every token of the class is counted far
/// more often in its Russian reading, and the frozen model's lone-word head, which reads the application, suggested such a
/// token sent alone where the lexicon knew it.
fn known_reply_evidence(item: &ContextEvidence) -> Pairs {
    let application = pystr::casefold(&item.field.application);
    let application = ascii_tokens(first(&application, ACTION_FEATURE_APPLICATION_NAME_CHARACTERS)).first().copied().unwrap_or("none").to_string();
    let known = format!("known:{}", flag(item.source_known));
    let rest = [format!("trigger:{}", item.trigger), format!("case:{}", short_case(&item.original)), format!("app:{application}")];
    let mut names = vec!["bias".to_string(), known.clone()];
    names.extend(rest.iter().cloned());
    names.extend(rest.iter().map(|name| format!("{known}:{name}")));
    head_pairs(KNOWN_REPLY_FEATURE_PREFIX, &names, "")
}

/// `"upper" if text.isupper() else "title" if text[:1].isupper() else "lower"`.
fn short_case(text: &str) -> &'static str {
    if pystr::isupper(text) { "upper" } else if pystr::isupper(first_char(text)) { "title" } else { "lower" }
}

/// The short-message head's evidence: the binary order of magnitude by which how often Russian prose uses the Cyrillic
/// reading outnumbers how often English prose or Russian technical text uses the Latin one (`BRIEF_RATIO_BOUND` at most
/// either way), whether either reading occurs at all, the boundary that ended the token and its case. The orders of each
/// count on their own told few tokens apart, and the head learnt them by heart: its development loss rose from the second
/// epoch on, and it turned `ye` sent alone, which the frozen model converted to `ну`, into a suggestion (experiment E9).
fn brief_evidence(item: &ContextEvidence, tables: &TermTables) -> Pairs {
    let latin = pystr::casefold(&item.original);
    let cyrillic = pystr::casefold(&item.alternative);
    let russian = bit_length(tables.term("russian").count(&cyrillic));
    let other = bit_length(tables.term("english").count(&latin).max(tables.term("latin").count(&latin)));
    let ratio = clamp_int(russian - other, BRIEF_RATIO_BOUND);
    let seen = format!("seen:{}:{}", flag(russian > 0), flag(other > 0));
    let case = short_case(&item.original);
    let names = [
        "bias".to_string(),
        format!("ratio:{ratio}"),
        seen.clone(),
        format!("trigger:{}", item.trigger),
        format!("case:{case}"),
        format!("ratio:{ratio}:trigger:{}", item.trigger),
        format!("ratio:{ratio}:case:{case}"),
        format!("{seen}:trigger:{}", item.trigger),
    ];
    head_pairs(BRIEF_FEATURE_PREFIX, &names, "")
}

/// A token of `UPPER_HEAD_MIN_LETTERS` to `UPPER_HEAD_MAX_LETTERS` letters, all capitals, all Latin or all Cyrillic, whose
/// other reading is letters too, with no letter before it in the field or with more Cyrillic letters than Latin ones in
/// the text before it: the shape of the upper-case head's class (`upper_question`). It is an abbreviation typed in either
/// layout (`ЛЯЕ` for `KZT`, `CCCH` for `СССР`) or as meant (`USD`, `США`, `OK`), or a word typed with Caps Lock (`YTN` for
/// `НЕТ`). After Latin text the capitals and Latin-context abbreviation heads answer the same shape. A Russian abbreviation
/// with a letter whose key is a sign (`ФСБ` is `AC<`) is no member: the boundary model cuts such a token at the sign before
/// any question is asked. The lone-word and short-message heads answer no token of this shape.
#[must_use]
pub fn upper_shape(original: &str, alternative: &str, before: &str) -> bool {
    (UPPER_HEAD_MIN_LETTERS..=UPPER_HEAD_MAX_LETTERS).contains(&count(original))
        && pystr::isalpha(original)
        && pystr::isupper(original)
        && (original.is_ascii() || all_cyrillic(original))
        && pystr::isalpha(alternative)
        && (!has_alpha(before) || dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) == "ru")
}

/// The Latin and the Cyrillic reading of a token in capitals, each in capitals.
fn capital_readings(original: &str, alternative: &str) -> (String, String) {
    let (latin, cyrillic) = if original.is_ascii() { (original, alternative) } else { (alternative, original) };
    (pystr::upper(latin), pystr::upper(cyrillic))
}

/// A token of the upper-case head's shape (`upper_shape`) one of whose readings a source of the capitals table spells in
/// capitals, a Latin one a currency code of ISO 4217 or a Cyrillic one a form the Russian lexicon writes in capitals, and
/// whose counts settle which reading is meant (`upper_settled`): the upper-case head's class. A token no source spells so is
/// the frozen model's, as an abbreviation Russian text does not use is for the abbreviation head: fitted on it, the head
/// read no counts as a reason to keep the token as typed and kept `ДПЕЬ` meant as `LGTM` and `ФАЛ` meant as `AFK` (the
/// battery of words in capitals; candidate a0f89d4b1acd of corpus v86), where the frozen model read the letters and
/// converted them. So is a pair both of whose readings are alive (`СШ` and `CI`, `МЫ` and `VS`). The question reads the
/// token, its other reading, the text before it and the tables, as the trainer routes frames by them; a table that does
/// not load is an error.
pub fn upper_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> Checked<bool> {
    if !upper_shape(original, alternative, before) {
        return Ok(false);
    }
    let capitals = tables.capitals().map_err(|_| FeatureError("invalid capitals frequency table"))?;
    let (latin, cyrillic) = capital_readings(original, alternative);
    let spelled = [&latin, &cyrillic].iter().any(|reading| capitals.web(reading) > 0 || capitals.technical(reading) > 0) || capitals.currency(&latin) || capitals.lexicon(&cyrillic);
    Ok(spelled && upper_settled(&latin, &cyrillic, tables)?)
}

/// Whether the counts settle a pair of readings in capitals (`capital_readings`), as the abbreviation and short-message
/// heads answer only what theirs settle. A pair is alive, and so not settled, when Russian text spells both readings in
/// capitals at least `UPPER_ALIVE_MIN_CAPITALS` times in one source of the capitals table and the larger count is within
/// `UPPER_ALIVE_MAX_ORDERS` binary orders of the smaller (`СШ` 214 and `CI` 389, `ЗК` 121 and `PR` 393), or when Russian
/// prose uses the Cyrillic reading at least `UPPER_WORD_MIN_PROSE` times in any case: a word that common may be typed with
/// Caps Lock, which the capitals table does not count (`МЫ` and `VS`, `ЕЩЕ` and `TOT`). `ЛС` (116) and `KC` (7) stay settled.
/// An alive pair stays with the frozen model and the lone-word, short-message and known-reply heads, as before the head.
pub fn upper_settled(latin: &str, cyrillic: &str, tables: &TermTables) -> Checked<bool> {
    let (latin_count, cyrillic_count) = spelled_counts(latin, cyrillic, tables)?;
    let both = latin_count.min(cyrillic_count) >= UPPER_ALIVE_MIN_CAPITALS && (bit_length(latin_count) - bit_length(cyrillic_count)).abs() <= UPPER_ALIVE_MAX_ORDERS;
    Ok(!both && !shouted_word(cyrillic, tables))
}

/// How often the source that spells it more often spells each reading in capitals, the Latin one first.
fn spelled_counts(latin: &str, cyrillic: &str, tables: &TermTables) -> Checked<(u64, u64)> {
    let capitals = tables.capitals().map_err(|_| FeatureError("invalid capitals frequency table"))?;
    let spelled = |reading: &str| capitals.web(reading).max(capitals.technical(reading));
    Ok((spelled(latin), spelled(cyrillic)))
}

/// Whether a reading in capitals is a word Russian prose uses at least `UPPER_WORD_MIN_PROSE` times in any case, which is
/// that word typed with Caps Lock (`МЫ`) far more often than an abbreviation.
fn shouted_word(cyrillic: &str, tables: &TermTables) -> bool {
    tables.term("russian").count(&pystr::casefold(cyrillic)) >= UPPER_WORD_MIN_PROSE
}

/// The upper-case head's evidence, all it reads: the binary order of magnitude (`UPPER_MAGNITUDE_MAX` at most) of how often
/// Russian web and news text and Russian technical text spell each reading in capitals, and by how many orders the Latin
/// reading's larger count outnumbers the Cyrillic one's (`UPPER_RATIO_BOUND` either way); whether either reading is spelled
/// so anywhere; how often Russian prose uses the Cyrillic reading in any case, and by how many orders that outnumbers how
/// often English prose or Russian technical text use the Latin one in any case: a word typed with Caps Lock is the word
/// typed in lower case (`YTN` is `нет`, 123 712 times against none), which the counts in capitals alone left a suggestion at
/// p=0.94 where the short-message head had converted it (candidate 937ccc525c13 of corpus v86); whether the lexicons know
/// each reading; whether the Latin reading is a currency code of ISO 4217 and the Cyrillic one a form the Russian lexicon
/// writes in capitals; the letters; whether the Cyrillic reading has a letter no Russian word starts with
/// (`ABBREVIATION_NON_INITIAL_LETTERS`), which no abbreviation of Russian words has; the boundary and how the word after it
/// was given. Every piece is read with where the token stands, alone or after Russian text: the head's weights are what
/// the frozen model's verdict lacks, and that verdict differs there. Read without it, weights learned after Russian text,
/// where the frozen model converts a token whose Latin reading the lexicon knows, pushed such a token sent alone to stay
/// as typed, where the frozen model waits (candidate a0f89d4b1acd). The orders of magnitude and the differences are read
/// with the rest. No letter of its own and no copy of the shared features: a head reading the letters of abbreviations
/// learned the corpus's kinds by heart and turned `ТЗ` into `NP` (the abbreviation head).
fn upper_evidence(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Checked<Pairs> {
    let capitals = tables.capitals().map_err(|_| FeatureError("invalid capitals frequency table"))?;
    let (latin, cyrillic) = capital_readings(&item.original, &item.alternative);
    let (latin_known, cyrillic_known) = if item.original.is_ascii() { (item.source_known, item.target_known) } else { (item.target_known, item.source_known) };
    let order = |value: u64| magnitude(value, UPPER_MAGNITUDE_MAX);
    let web = (order(capitals.web(&latin)), order(capitals.web(&cyrillic)));
    let technical = (order(capitals.technical(&latin)), order(capitals.technical(&cyrillic)));
    let sides = (web.0.max(technical.0), web.1.max(technical.1));
    let ratio = format!("ratio:{}", clamp_int(sides.0 - sides.1, UPPER_RATIO_BOUND));
    let seen = format!("seen:{}:{}", flag(sides.0 > 0), flag(sides.1 > 0));
    let russian = order(tables.term("russian").count(&pystr::casefold(&cyrillic)));
    let folded = pystr::casefold(&latin);
    let english = order(tables.term("english").count(&folded).max(tables.term("latin").count(&folded)));
    let prose = format!("prose:{russian}");
    let caseless = format!("caseless:{}", clamp_int(russian - english, UPPER_RATIO_BOUND));
    let non_initial = format!("non_initial:{}", flag(cyrillic.chars().any(|c| ABBREVIATION_NON_INITIAL_LETTERS.contains(&c))));
    let known = format!("known:{}:{}", flag(latin_known), flag(cyrillic_known));
    let listed = format!("iso:{}:lexicon:{}", flag(capitals.currency(&latin)), flag(capitals.lexicon(&cyrillic)));
    let letters = format!("letters:{}", count(&item.original));
    let trigger = format!("trigger:{}", first(&item.trigger, ACTION_FEATURE_FIELD_LABEL_MAX_CHARACTERS));
    let after = format!("after:{}", item.after_origin.as_str());
    let place = format!("before:{}", if has_alpha(&item.field.before) { "ru" } else { "none" });
    let mut names = vec![
        format!("web:latin:{}", web.0),
        format!("web:cyrillic:{}", web.1),
        format!("technical:latin:{}", technical.0),
        format!("technical:cyrillic:{}", technical.1),
        ratio.clone(),
        seen.clone(),
        prose.clone(),
        caseless.clone(),
        known.clone(),
        listed.clone(),
        letters.clone(),
        non_initial.clone(),
        trigger.clone(),
        after.clone(),
    ];
    for head in [&ratio, &caseless] {
        names.extend([&prose, &known, &listed, &letters, &after].iter().map(|name| format!("{head}:{name}")));
    }
    names.push(format!("{ratio}:{caseless}"));
    names.push(format!("{seen}:{known}"));
    names.push(format!("{non_initial}:{seen}"));
    let mut pairs = head_pairs(UPPER_FEATURE_PREFIX, &["bias".to_owned(), place.clone()], &format!(":direction:{direction}"));
    pairs.extend(head_pairs(UPPER_FEATURE_PREFIX, &names, &format!(":{place}:direction:{direction}")));
    Ok(pairs)
}

/// How many of the words right before a token (`ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS`) are of Latin letters, up to
/// `LATIN_WORDS_BEFORE_MAX`.
fn latin_words_before(before: &str) -> usize {
    pystr::split(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS)).into_iter().filter(|word| word.contains(|c: char| c.is_ascii_alphabetic())).count().min(LATIN_WORDS_BEFORE_MAX)
}

const RUSSIAN_LETTERS: &str = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя";
const ENGLISH_LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";
/// Signs stripped off both ends of a reading before it is looked up, as the term tables were counted.
const EDGE_SIGNS: &str = ".,!?:;\"'()[]{}<>«»-";

fn magnitude(count: u64, bound: i64) -> i64 {
    bit_length(count).min(bound)
}

/// How often the commonest word one edit from `word` occurs in the prose of its language (the term table's `russian` or
/// `english`): a letter missed, one extra, one wrong, or two neighbours swapped; 0 for a word of anything but letters.
/// `тыв` is `ты` with a letter extra, which Russian prose uses 99 523 times. The words a word of three letters or more is
/// one typo from are read for the readings of the hypothesis question only: almost every short string has some neighbour,
/// and how common the commonest is tells a typo of a common word from a string of keys.
pub fn nearest_count(word: &str, language: &str, tables: &TermTables) -> u64 {
    let table = tables.term(language);
    let letters: Vec<char> = if language == "russian" { RUSSIAN_LETTERS } else { ENGLISH_LETTERS }.chars().collect();
    let word = pystr::casefold(pystr::strip_chars(word, EDGE_SIGNS));
    if word.is_empty() || !word.chars().all(|c| letters.contains(&c)) {
        return 0;
    }
    let chars: Vec<char> = word.chars().collect();
    let mut best = 0;
    let mut candidate = String::new();
    let mut look = |head: &[char], middle: &[char], tail: &[char]| {
        candidate.clear();
        candidate.extend(head);
        candidate.extend(middle);
        candidate.extend(tail);
        best = best.max(table.count(&candidate));
    };
    for index in 0..=chars.len() {
        let (head, tail) = (&chars[..index], &chars[index..]);
        for &letter in &letters {
            look(head, &[letter], tail);
        }
        if let Some(&first_tail) = tail.first() {
            look(head, &[], &tail[1..]);
            for &letter in &letters {
                if letter != first_tail {
                    look(head, &[letter], &tail[1..]);
                }
            }
            // swapped = tail[1:][:1] + tail[:1]
            if tail.len() > 1 {
                let swapped = [tail[1], tail[0]];
                if swapped != tail[..2] {
                    look(head, &swapped, &tail[2..]);
                }
            }
        }
    }
    best
}

fn prose_count(word: &str, language: &str, tables: &TermTables) -> u64 {
    tables.term(language).count(&pystr::casefold(pystr::strip_chars(word, EDGE_SIGNS)))
}

/// The question the engine asks about the next word of a waiting word with that word's other reading before it
/// (`engine.decide_after_waiting_word)`: the hypothesis head's class. Only the question says so (`before_origin`); the same
/// text before a word is typed when the layout was switched by hand after a word of the other script, and that word is the
/// frozen model's.
#[must_use]
pub fn hypothesis_question(item: &ContextEvidence) -> bool {
    item.before_origin == BeforeOrigin::PlannedPreviousReading
}

fn magnitude_ratio(first: u64, second: u64) -> i64 {
    clamp_int(magnitude(first, HYPOTHESIS_MAGNITUDE_MAX) - magnitude(second, HYPOTHESIS_MAGNITUDE_MAX), HYPOTHESIS_RATIO_BOUND)
}

/// The hypothesis head's evidence, all it reads (no copy of the shared features, which read the reading before the word as
/// typed text: `before:script:en` and the identifier `nsd` turned `тыв` after `tot ` into `nsd`): by how many binary orders
/// of magnitude the prose of each reading's language uses the word as typed more than the other reading, and the commonest
/// word one edit from each (`nearest_count`) more than the other's; whether either reading is a known identifier; by how much
/// the waiting word as typed is commoner in its language than the reading put before the word (`еще` against `tot`); the
/// token's letters, the band of the detector's score delta and the boundary.
fn hypothesis_evidence(item: &ContextEvidence, tables: &TermTables) -> Pairs {
    let (typed_language, other_language) = if item.source_group == 1 { ("russian", "english") } else { ("english", "russian") };
    let typed_count = prose_count(&item.original, typed_language, tables);
    let other_count = prose_count(&item.alternative, other_language, tables);
    let typed_near = typed_count.max(nearest_count(&item.original, typed_language, tables));
    let other_near = other_count.max(nearest_count(&item.alternative, other_language, tables));
    let words = words_of(&item.field.before);
    let reading = words.last().copied().unwrap_or("");
    let waiting = if item.source_group == 1 { translate(reading, "us", "ru") } else { translate(reading, "ru", "us") };
    let word = format!("word:{}", magnitude_ratio(typed_count, other_count));
    let near = format!("near:{}", magnitude_ratio(typed_near, other_near));
    let seen = format!("seen:{}:{}", flag(typed_count > 0), flag(other_count > 0));
    let identifier = format!("identifier:{}:{}", flag(item.source_identifier), flag(item.target_identifier));
    let held = format!("waiting:{}", magnitude_ratio(prose_count(&waiting, typed_language, tables), prose_count(reading, other_language, tables)));
    let letters = format!("letters:{}", item.original.chars().filter(|&c| ucd::isalpha(c)).count().min(ACTION_FEATURE_LENGTH_BUCKET_MAX_CHARACTERS));
    let delta = format!("delta:{}", band(item.score_delta, START_DELTA_BAND_WIDTH, START_DELTA_BANDS));
    let boundary = format!("boundary:{}", boundary_name(&item.trigger));
    let names = [
        "bias".to_string(),
        word.clone(),
        near.clone(),
        seen.clone(),
        identifier.clone(),
        held.clone(),
        letters.clone(),
        delta,
        boundary,
        format!("{word}:{near}"),
        format!("{near}:{identifier}"),
        format!("{near}:{held}"),
        format!("{near}:{letters}"),
        format!("{seen}:{identifier}"),
    ];
    head_pairs(HYPOTHESIS_FEATURE_PREFIX, &names, &format!(":direction:{}", item.source_group))
}

/// A token of `SHORT_HEAD_LETTERS` Russian letters, not all capitals, whose keys are Latin letters, after text with more
/// Cyrillic letters than Latin ones, whose Latin reading English prose and Russian technical text use at most in bucket
/// `SHORT_HEAD_MAX_LATIN_BUCKET` and that Russian text (web and news text, prose or technical text) uses in a higher bucket
/// than that: the short-token head's class (the lexicon's own words are left out where the features are made). `кз` (68 in
/// web and news text, `rp` 23 in technical text) and `дз` are, and so is a token Russian text writes a few times whose Latin
/// reading no text counts at all (`ккм` 48, `двп` 46, `цпу` 49 against `rrv`, `ldg` and `wge` none): the frozen model only
/// suggested such a token after a Russian word, and the orthotactic licence turned it Latin. `ьк` (`mr`), `ин` (`by`), `сс`
/// (`cc`) and `ср` (`ch`), whose Latin readings are common, are not, and neither is a token both readings count alike (`ге`
/// 26, `ut` 12) or one Russian text hardly uses (`сщ`). Capitals are the abbreviation head's, a word of one letter the
/// letter heads', a term of Russian technical text the term head's. The question reads only the typed token, the text
/// before it and the packaged tables, as the trainer and the GPU path route frames by them (`head_question`,
/// `context_action_cuda.heads_question`).
pub fn short_question(original: &str, before: &str, tables: &TermTables) -> Checked<bool> {
    if !(SHORT_HEAD_LETTERS.contains(&count(original)) && all_cyrillic(original) && !pystr::isupper(original)) {
        return Ok(false);
    }
    let latin = translate(original, "ru", "us");
    if !(latin.is_ascii() && pystr::isalpha(&latin) && dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) == "ru") {
        return Ok(false);
    }
    let (russian, other) = short_counts(original, &latin, tables)?;
    let latin_bucket = bucket_of(other);
    Ok(latin_bucket <= SHORT_HEAD_MAX_LATIN_BUCKET && bucket_of(russian) > latin_bucket && !term_question(original, before, tables))
}

/// How often Russian text writes a short token (web and news text, prose or technical text, whichever counts it most) and
/// how often English prose or Russian technical text use its Latin reading: what decides the classes of the short-token
/// and common-reading heads.
fn short_counts(original: &str, latin: &str, tables: &TermTables) -> Checked<(u64, u64)> {
    let cyrillic = pystr::casefold(original);
    let short = tables.short().map_err(|_| FeatureError("invalid term frequency table"))?;
    let russian = short.alphabet("cyrillic").count(&cyrillic).max(tables.term("russian").count(&cyrillic)).max(tables.term("cyrillic").count(&cyrillic));
    let folded = pystr::casefold(latin);
    Ok((russian, tables.term("latin").count(&folded).max(tables.term("english").count(&folded))))
}

/// Whether a token typed in the Russian layout is the keys of a short Latin name: letters with a digit (`м4` is `v4`, `з67`
/// `p67`), or two letters or more that no Russian text counted writes, whose Latin reading technical or English text does
/// (`ьк` is `mr`). What Russian text writes as typed (`ге`, `ексепшен`), a letter alone and a reading that is no word of either
/// kind (`гупшуп` is `uegieg`, `эе` `'t`) are none.
pub fn latin_name_keys(original: &str, alternative: &str, tables: &TermTables) -> Checked<bool> {
    if alternative.chars().any(|character| character.is_ascii_digit()) {
        return Ok(alternative.chars().any(|character| character.is_ascii_alphabetic()));
    }
    if count(original) < TERM_HEAD_MIN_LETTERS || !pystr::isalpha(alternative) {
        return Ok(false);
    }
    let (russian, latin) = short_counts(original, alternative, tables)?;
    Ok(russian == 0 && latin > 0)
}

/// Whether texts write the Latin reading of a token typed in the Russian layout `LATIN_FAR_COMMONER` times as often as Russian text the
/// keys: `if` and `ша`, not `rgb` and `кпи`.
pub fn latin_far_commoner(original: &str, alternative: &str, tables: &TermTables) -> Checked<bool> {
    let (russian, latin) = short_counts(original, alternative, tables)?;
    Ok(latin >= LATIN_FAR_COMMONER * (russian + 1))
}

/// Whether `next` goes on with an English sentence rather than names a thing in a Russian one: a word English prose writes more
/// often than Russian technical text does (`at`, `who`, `immediately`; `wifi`, `code` and `Windows` are the other way about), or
/// a contraction, with no Russian text before the pair (`before`).
pub fn english_goes_on(before: &str, next: &str, tables: &TermTables) -> bool {
    let word = pystr::casefold(pystr::strip_chars(first_word(next), TERM_EDGE_SIGNS));
    (word.contains('\'') || tables.term("english").count(&word) > tables.term("latin").count(&word))
        && !russian_before(before)
}

fn russian_before(before: &str) -> bool {
    dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) == "ru"
}

/// Whether the keys `typed` in the English layout are the Russian word `read` whatever stands beside them: no text writes them as they are
/// (`gj` is `по`), or they are written `RUSSIAN_FAR_COMMONER` times as seldom as the word. Two letters are a name often enough (`yt`, `pf`) and need
/// Russian text before them for that (`yt` and `не`, not `vs` and `мы`); three seldom are, and what the table counts is the same slip: `rfr` for `как`.
#[must_use]
pub fn russian_far_commoner(typed: &str, read: &str, before: &str, tables: &TermTables) -> bool {
    let count = |word: &str, texts: [&str; 2]| -> u64 { let word = pystr::casefold(word); texts.iter().map(|text| tables.term(text).count(&word)).sum() };
    let keys = count(typed, ["latin", "english"]);
    keys == 0 || (pystr::len(typed) > RUSSIAN_KEYS_OF_A_NAME || russian_before(before)) && count(read, ["russian", "cyrillic"]) >= RUSSIAN_FAR_COMMONER * keys
}

/// Whether the letters `typed` in the Russian layout are the Latin name `read` by what texts hold: the name is in the table of terms, and no
/// Russian text writes the letters (`зтзь` is `pnpm`). Shorter than `NAME_KNOWN_ALONE_MIN_CHARACTERS` the keys of a name are as often a word
/// of chat or an abbreviation that no table has met.
#[must_use]
pub fn name_known_alone(typed: &str, read: &str, tables: &TermTables) -> bool {
    let count = |word: &str, texts: [&str; 2]| -> u64 { let word = pystr::casefold(word); texts.iter().map(|text| tables.term(text).count(&word)).sum() };
    pystr::len(typed) >= NAME_KNOWN_ALONE_MIN_CHARACTERS
        && pystr::isalpha(typed)
        && read.chars().all(|letter| letter.is_ascii_alphabetic())
        && tables.term("latin").count(&pystr::casefold(read)) > 0
        && count(typed, ["russian", "cyrillic"]) == 0
}

/// Whether the letters `typed` in the Russian layout are a known name with a full stop and the kind of a file or a site after it (`мгуюоы` is
/// `vue.js`, `ьфшдюкг` `mail.ru`): the full stop is the key of `ю`, and no Russian text writes the letters. In 330 thousand open messages names
/// of two parts stand 2177 times, and a Russian word no table has met reads as two known names 8 times; what would stand after the full stop
/// of those is seldom written (`cm`, `yz`, `re`), and the kinds are common (`NAME_KIND_MIN_COUNT`) or listed (`RARE_NAME_KINDS`).
#[must_use]
pub fn dotted_name_known(typed: &str, read: &str, tables: &TermTables) -> bool {
    let written = |part: &str| tables.term("latin").count(&pystr::casefold(part));
    let common = |kind: &str| pystr::len(kind) > 1 && (written(kind) >= NAME_KIND_MIN_COUNT || RARE_NAME_KINDS.contains(&pystr::casefold(kind).as_str()));
    pystr::isalpha(typed)
        && read.split_once('.').is_some_and(|(name, kind)| pystr::len(name) > 1 && written(name) > 0 && common(kind))
        && ["russian", "cyrillic"].iter().all(|text| tables.term(text).count(&pystr::casefold(typed)) == 0)
}

/// The name of a boundary as the heads read it: the space after a token, or any other end (Enter, a pause, a sign).
fn boundary_name(trigger: &str) -> &'static str {
    if trigger == "space" { "space" } else { "end" }
}

/// Where a token stands on its line: first on it, under a line of text (`Line`), or right after a word of Cyrillic
/// letters, of Latin letters or of both (`Cyrillic`, `Latin`, `Mixed`), digits and signs between them aside (`купил 5 шт`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinePlace {
    Line,
    Cyrillic,
    Latin,
    Mixed,
}

impl LinePlace {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            LinePlace::Line => "line",
            LinePlace::Cyrillic => "cyrillic",
            LinePlace::Latin => "latin",
            LinePlace::Mixed => "mixed",
        }
    }
}

/// The place of a token on its line (`LinePlace`) and the word before it there, "" first on the line.
#[must_use]
pub fn line_place(before: &str) -> (LinePlace, &str) {
    let line = before.rsplit('\n').next().unwrap_or("");
    let Some(&word) = words_of(line).last() else { return (LinePlace::Line, "") };
    let place = if all_cyrillic(word) {
        LinePlace::Cyrillic
    } else if word.is_ascii() {
        LinePlace::Latin
    } else {
        LinePlace::Mixed
    };
    (place, word)
}

/// A token of `SHORT_HEAD_LETTERS` Russian letters, not all capitals, whose keys are Latin letters, with a letter before it
/// in the field, ended by a space or a sign (`COMMON_HEAD_TRIGGERS`), that Russian text uses at least in bucket
/// `SHORT_HEAD_MIN_RUSSIAN_BUCKET` while English prose or Russian technical text use its Latin reading above bucket
/// `SHORT_HEAD_MAX_LATIN_BUCKET`: the rest of the short-token head's shape, of which the common-reading head answers the
/// tokens its counts settle (`common_question`). `ру` (`he`), `ща` (`of`), `ин` (`by`) and `сс` (`cc`) are of the shape;
/// a token with nothing before it is the lone-word, message-start and short-message heads', a term of Russian technical text
/// the term head's, and one left at a pause or ended by Enter the frozen model's. The engine's questions about such tokens
/// were captured for the head (`ks-train select --class common`, `capture`), and the question reads only the typed token,
/// the text before it, the boundary and the packaged tables.
pub fn common_shape(original: &str, before: &str, trigger: &str, tables: &TermTables) -> Checked<bool> {
    if !(COMMON_HEAD_TRIGGERS.contains(&trigger) && SHORT_HEAD_LETTERS.contains(&count(original)) && all_cyrillic(original) && !pystr::isupper(original) && has_alpha(before)) {
        return Ok(false);
    }
    let latin = translate(original, "ru", "us");
    if !(latin.is_ascii() && pystr::isalpha(&latin)) {
        return Ok(false);
    }
    let (russian, other) = short_counts(original, &latin, tables)?;
    Ok(bucket_of(russian) >= SHORT_HEAD_MIN_RUSSIAN_BUCKET && bucket_of(other) > SHORT_HEAD_MAX_LATIN_BUCKET && !term_question(original, before, tables))
}

/// By how many binary orders of magnitude (`SHORT_MAGNITUDE_MAX` at most, `SHORT_RATIO_BOUND` either way) the Cyrillic
/// reading comes right after a word of Cyrillic letters in Russian technical text more often than the Latin one
/// (`SHORT_AFTER_CYRILLIC`).
fn following_lean(cyrillic: &str, latin: &str, tables: &TermTables) -> i64 {
    let after = tables.short().expect("the shape has read the table").alphabet(SHORT_AFTER_CYRILLIC);
    let order = |text: &str| magnitude(after.count(&pystr::casefold(text)), SHORT_MAGNITUDE_MAX);
    clamp_int(order(cyrillic) - order(latin), SHORT_RATIO_BOUND)
}

/// A token of the common-reading head's shape (`common_shape`) whose Cyrillic reading comes right after a Russian word at
/// least `COMMON_HEAD_MIN_FOLLOWING_LEAN` binary orders more often than its Latin one (`following_lean`): the head's class.
/// `ру` (276 against `he` 15) and `ща` (242 against `of` 57) are; `сс` (232 against `cc` 151) and `ин` (23 against `by`
/// 154) stay with the frozen model, which converts them where they are meant so.
pub fn common_question(original: &str, before: &str, trigger: &str, tables: &TermTables) -> Checked<bool> {
    Ok(common_shape(original, before, trigger, tables)? && following_lean(original, &translate(original, "ru", "us"), tables) >= COMMON_HEAD_MIN_FOLLOWING_LEAN)
}

/// The sign of a difference of two readings' orders of magnitude, as the pairs of the common-reading head read it.
fn lean(difference: i64) -> &'static str {
    match difference.signum() {
        1 => "ru",
        -1 => "en",
        _ => "even",
    }
}

/// By how many binary orders of magnitude (`SHORT_MAGNITUDE_MAX` at most, `SHORT_RATIO_BOUND` either way) Russian prose uses
/// the Cyrillic reading of a word more than English prose uses its Latin one: how Russian the word before a token reads
/// (`майл` +6; `шы`, the keys of `is`, −8).
fn russian_lean(word: &str, tables: &TermTables) -> i64 {
    let (cyrillic, latin) = if word.is_ascii() { (translate(word, "us", "ru"), word.to_owned()) } else { (word.to_owned(), translate(word, "ru", "us")) };
    let russian = magnitude(prose_count(&cyrillic, "russian", tables), SHORT_MAGNITUDE_MAX);
    clamp_int(russian - magnitude(prose_count(&latin, "english", tables), SHORT_MAGNITUDE_MAX), SHORT_RATIO_BOUND)
}

/// The common-reading head's evidence, all it reads, every piece with where the token stands on its line (`line_place`):
/// by how many binary orders of magnitude Russian text uses the token more than English prose or Russian technical text use
/// its Latin reading (the short-token head's counts); how often each reading comes right after a word of Cyrillic letters
/// in Russian technical text (`SHORT_AFTER_CYRILLIC`: `ру` 276 times, `he` 15; `ин` 23, `by` 154) and by how many orders
/// one outnumbers the other; how Russian the word before it reads (`russian_lean`): after a word of the Russian layout that
/// is the keys of an English word (`шы ру` for `is he`) the token is English too; whether the English lexicon knows the
/// Latin reading and the identifier index holds it; the letters, the boundary, how the text after it was given and the
/// script of its first word (`Ща` asked again beside a converted `попробую` stays, beside a converted `course` it opens
/// `Of course`: without the script both read alike, and the frames of the first taught the second, cycle v87); and the
/// pairs of these that decide together. First on its line under a Russian line the token opens an English sentence typed
/// in the Russian layout (`He …`), which the frozen model converts, and after a Russian word it is a Russian token
/// (`сайт майл ру`, `у нас ща`), which it converted as well: the place tells the two apart. No letter of its own and no copy of
/// the shared features: the unknown-token head, reading a copy, learned the corpus's tokens by heart (cycle v57). Nor a
/// weight every place shares: what the frames of one place teach would move the others.
fn common_evidence(item: &ContextEvidence, tables: &TermTables) -> Pairs {
    let short = tables.short().expect("the question has read the table");
    let (cyrillic, latin) = (pystr::casefold(&item.original), pystr::casefold(&item.alternative));
    let order = |value: u64| magnitude(value, SHORT_MAGNITUDE_MAX);
    let russian = order(short.alphabet("cyrillic").count(&cyrillic)).max(order(tables.term("russian").count(&cyrillic))).max(order(tables.term("cyrillic").count(&cyrillic)));
    let english = order(tables.term("latin").count(&latin)).max(order(tables.term("english").count(&latin)));
    let after = short.alphabet(SHORT_AFTER_CYRILLIC);
    let follows_counts = (order(after.count(&cyrillic)), order(after.count(&latin)));
    let difference = clamp_int(russian - english, SHORT_RATIO_BOUND);
    let following = following_lean(&cyrillic, &latin, tables);
    let (place, word) = line_place(&item.field.before);
    let reading = match place {
        LinePlace::Cyrillic | LinePlace::Latin => Some(russian_lean(word, tables)),
        LinePlace::Line | LinePlace::Mixed => None,
    };
    let ratio = format!("ratio:{difference}");
    let follows = format!("follows:{following}");
    let previous = format!("previous:{}", reading.map_or_else(|| "na".to_owned(), |value| value.to_string()));
    let leaning = format!("follows:{}:previous:{}", lean(following), reading.map_or("na", lean));
    let known = format!("known:{}:identifier:{}", flag(item.target_known), flag(item.target_identifier));
    let after_origin = format!("after:{}:{}", item.after_origin.as_str(), script(&pystr::casefold(first_word(&item.field.after))));
    let names = [
        ratio.clone(),
        follows.clone(),
        format!("follows:cyrillic:{}", follows_counts.0),
        format!("follows:latin:{}", follows_counts.1),
        previous.clone(),
        known.clone(),
        after_origin.clone(),
        format!("letters:{}", count(&item.original)),
        format!("boundary:{}", boundary_name(&item.trigger)),
        leaning.clone(),
        format!("{ratio}:{follows}"),
        format!("{ratio}:{known}"),
        format!("{leaning}:{after_origin}"),
        format!("{previous}:{after_origin}"),
    ];
    let mut pairs = head_pairs(COMMON_FEATURE_PREFIX, &[format!("place:{}", place.as_str())], "");
    pairs.extend(head_pairs(COMMON_FEATURE_PREFIX, &names, &format!(":place:{}", place.as_str())));
    pairs
}

/// The short-token head's evidence, all it reads: the binary order of magnitude of how often Russian web and news text
/// writes the token (a table of its own, context-short-frequency.json), Russian prose and technical text write it, Russian
/// technical text writes its Latin reading and English prose uses it, and by how much the larger Russian count outnumbers
/// the larger Latin one; whether the English lexicon knows the Latin reading and the identifier index holds it (`rp` is a
/// word to it); the token's letters, the boundary, how the text after it was given and the band of the detector's score
/// delta. No letter of its own: an abbreviation head reading the letters learned the corpus's tokens by heart and turned
/// `ТЗ` into `NP`.
fn short_evidence(item: &ContextEvidence, tables: &TermTables) -> Checked<Pairs> {
    let cyrillic = pystr::casefold(&item.original);
    let latin = pystr::casefold(&item.alternative);
    let web = tables.short().map_err(|_| FeatureError("invalid term frequency table"))?.alphabet("cyrillic").count(&cyrillic);
    let russian = tables.term("russian").count(&cyrillic).max(tables.term("cyrillic").count(&cyrillic));
    let (technical, english) = (tables.term("latin").count(&latin), tables.term("english").count(&latin));
    let magnitudes = [
        ("web", magnitude(web, SHORT_MAGNITUDE_MAX)),
        ("russian", magnitude(russian, SHORT_MAGNITUDE_MAX)),
        ("latin", magnitude(technical, SHORT_MAGNITUDE_MAX)),
        ("english", magnitude(english, SHORT_MAGNITUDE_MAX)),
    ];
    let difference = magnitudes[0].1.max(magnitudes[1].1) - magnitudes[2].1.max(magnitudes[3].1);
    let ratio = format!("ratio:{}", clamp_int(difference, SHORT_RATIO_BOUND));
    let known = format!("known:{}:identifier:{}", flag(item.target_known), flag(item.target_identifier));
    let letters = format!("letters:{}", count(&item.original));
    let seen = format!("seen:{}", [web, russian, technical, english].iter().map(|&value| flag(value > 0).to_string()).collect::<Vec<_>>().join(":"));
    let boundary = format!("boundary:{}", boundary_name(&item.trigger));
    let mut names = vec!["bias".to_string()];
    names.extend(magnitudes.iter().map(|(name, value)| format!("{name}:{value}")));
    names.push(ratio.clone());
    names.push(seen.clone());
    names.push(known.clone());
    names.push(letters.clone());
    names.push(boundary.clone());
    names.push(format!("after:{}", item.after_origin.as_str()));
    names.push(format!("delta:{}", band(item.score_delta, START_DELTA_BAND_WIDTH, START_DELTA_BANDS)));
    names.push(format!("{ratio}:{known}"));
    names.push(format!("{ratio}:{letters}"));
    names.push(format!("{ratio}:{boundary}"));
    names.push(format!("web:{}:latin:{}", magnitudes[0].1, magnitudes[2].1));
    names.push(format!("{seen}:{known}"));
    Ok(head_pairs(SHORT_FEATURE_PREFIX, &names, ""))
}

/// A token of at least `SLIP_HEAD_MIN_LETTERS` Latin letters after a line with more Cyrillic letters than Latin ones, whose
/// Latin reading English prose and Russian technical text use at most in bucket `SLIP_HEAD_MAX_LATIN_BUCKET` and whose
/// Cyrillic reading Russian prose uses: the slip head's class (a word the lexicon knows or the identifier index holds is
/// left out where the features are made). It is a word of Russian prose typed with the English layout on, the layout having
/// slipped with no language boundary (`cgtie` for `спешу` after `я `); a term Russian technical text writes in Latin letters
/// (`gtk`, `env`) stays with the frozen model. The question reads only the typed token, the text before it and the packaged
/// term table, as the trainer and the GPU path route frames by them (`head_question`, `context_action_cuda.heads_question`).
pub fn slip_question(original: &str, before: &str, tables: &TermTables) -> bool {
    if !(count(original) >= SLIP_HEAD_MIN_LETTERS && original.is_ascii() && pystr::isalpha(original)) {
        return false;
    }
    let line = before.rsplit('\n').next().unwrap_or("");
    if dominant(&pystr::casefold(last(line, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) != "ru" {
        return false;
    }
    let cyrillic = pystr::casefold(&translate(original, "us", "ru"));
    let small = |alphabet: &str| term_bucket(original, alphabet, tables).parse::<usize>().is_ok_and(|bucket| bucket <= SLIP_HEAD_MAX_LATIN_BUCKET);
    tables.term("russian").count(&cyrillic) > 0 && small("latin") && small("english")
}

/// The slip head's evidence, all it reads (no copy of the shared features, which hold the frozen model's keep weights for
/// unknown Latin tokens after Russian prose): by how many binary orders of magnitude Russian prose uses the Cyrillic
/// reading more than English prose or Russian technical text use the Latin one, and the commonest word one edit from each
/// more than the other's (`nearest_count`); whether the Russian lexicon knows the Cyrillic reading; the detector's verdict and
/// the band of its probability; the band of the orthotactic margin; how often Russian prose uses the word before the token
/// (`я` against a technical word); the token's letters and case, the band of the score delta and how the text after it was
/// given. Nothing of the boundary: the same word asked at a pause and at its space gets the same answer.
fn slip_evidence(item: &ContextEvidence, tables: &TermTables) -> Pairs {
    let latin = pystr::casefold(&item.original);
    let cyrillic = pystr::casefold(&item.alternative);
    let russian = tables.term("russian").count(&cyrillic);
    let english = tables.term("english").count(&latin).max(tables.term("latin").count(&latin));
    let russian_near = russian.max(nearest_count(&cyrillic, "russian", tables));
    let english_near = english.max(nearest_count(&latin, "english", tables));
    let probability = match item.model_probability {
        None => "na".to_string(),
        Some(probability) => (((probability * SLIP_PROBABILITY_BANDS.to::<f64>()).floor()).clamp(0.0, (SLIP_PROBABILITY_BANDS - 1).to::<f64>())).to::<i64>().to_string(),
    };
    let margin = match (item.ortho_score, item.ortho_threshold) {
        (Some(score), Some(threshold)) => band(score - threshold, SLIP_ORTHO_BAND_WIDTH, SLIP_ORTHO_BANDS).to_string(),
        _ => "na".to_string(),
    };
    let line = item.field.before.rsplit('\n').next().unwrap_or("");
    let words = words_of(line);
    let previous = words.last().map_or(0, |word| magnitude(tables.term("russian").count(&pystr::casefold(word)), HYPOTHESIS_MAGNITUDE_MAX));
    let word = format!("word:{}", magnitude_ratio(russian, english));
    let near = format!("near:{}", magnitude_ratio(russian_near, english_near));
    let known = format!("known:{}", flag(item.target_known));
    let detector = format!("detector:{}:{}", flag(item.baseline_convert), probability);
    let ortho = format!("ortho:{margin}");
    let before = format!("before:{}", previous.div_euclid(SLIP_BEFORE_MAGNITUDE_STEP));
    let letters = format!("letters:{}", count(&item.original).min(ACTION_FEATURE_LENGTH_BUCKET_MAX_CHARACTERS));
    let case = format!("case:{}", short_case(&item.original));
    let names = [
        "bias".to_string(),
        word.clone(),
        near.clone(),
        known.clone(),
        detector.clone(),
        ortho.clone(),
        before.clone(),
        letters.clone(),
        format!("delta:{}", band(item.score_delta, START_DELTA_BAND_WIDTH, START_DELTA_BANDS)),
        case,
        format!("after:{}", item.after_origin.as_str()),
        format!("{word}:{near}"),
        format!("{word}:{known}"),
        format!("{near}:{detector}"),
        format!("{word}:{before}"),
        format!("{near}:{letters}"),
        format!("{ortho}:{known}"),
    ];
    head_pairs(SLIP_FEATURE_PREFIX, &names, "")
}

/// `extract_context_features(item, 2)`: the bounded features of the frozen baseline model the sealed tests compare a
/// candidate with. No shipped model reads them.
pub fn extract_baseline_features(item: &ContextEvidence) -> FeatureMap {
    use crate::context_model::normalized;
    const BEFORE_WORDS: usize = 6;
    const AFTER_WORDS: usize = 3;
    const ORDERS: [usize; 3] = [1, 2, 3];
    let original = normalized(pystr::slice(&item.original, None, Some(ACTION_FEATURE_WORD_MAX_CHARACTERS.to::<i64>())));
    let alternative = normalized(pystr::slice(&item.alternative, None, Some(ACTION_FEATURE_WORD_MAX_CHARACTERS.to::<i64>())));
    let before = normalized(pystr::slice(&item.field.before, Some(-ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS.to::<i64>()), None));
    let after = normalized(pystr::slice(&item.field.after, None, Some(ACTION_FEATURE_AFTER_CONTEXT_CHARACTERS.to::<i64>())));
    let length = ACTION_FEATURE_LENGTH_BUCKET_MAX_CHARACTERS.min(pystr::len(&original).max(pystr::len(&alternative)));
    let direction = item.source_group;
    let baseline = i32::from(item.baseline_convert);
    let role = item.field.role.as_str();
    let mut features = FeatureMap::with_capacity(256);
    let bound = ACTION_FEATURE_WORD_SCORE_BOUND;
    for (name, value) in [
        ("bias".to_owned(), 1.0),
        (format!("baseline:{baseline}"), 1.0),
        (format!("direction:{direction}"), 1.0),
        (format!("length:{length}"), 1.0),
        (format!("baseline:{baseline}:length:{length}"), 1.0),
        (format!("role:{role}"), 1.0),
        (format!("trigger:{}", item.trigger), 1.0),
        (format!("known:{}:{}", i32::from(item.source_known), i32::from(item.target_known)), 1.0),
        ("score_delta".to_owned(), item.score_delta.min(bound).max(-bound) / bound),
    ] {
        features.insert(name, value);
    }
    let application = pystr::casefold(&item.field.application);
    let application = pystr::slice(&application, None, Some(ACTION_FEATURE_APPLICATION_NAME_CHARACTERS.to::<i64>()));
    let parts = application.split(|character: char| !(character.is_ascii_lowercase() || character.is_ascii_digit())).filter(|part| !part.is_empty());
    for part in parts.take(ACTION_FEATURE_APPLICATION_TOKEN_COUNT) {
        features.insert(format!("app:{part}"), 1.0);
        features.insert(format!("app:{part}:length:{length}"), 1.0);
    }
    let mut scripts: Vec<&str> = Vec::new();
    for (label, text) in [("before", before.as_str()), ("after", after.as_str())] {
        let all_words = words_of(text);
        let words: &[&str] = if label == "before" { &all_words[all_words.len().saturating_sub(BEFORE_WORDS)..] } else { &all_words[..all_words.len().min(AFTER_WORDS)] };
        let ru = text.chars().filter(|character| ('а'..='я').contains(character) || *character == 'ё').count();
        let en = text.chars().filter(char::is_ascii_lowercase).count();
        let dominant = match ru.cmp(&en) {
            std::cmp::Ordering::Greater => "ru",
            std::cmp::Ordering::Less => "en",
            std::cmp::Ordering::Equal => "none",
        };
        scripts.push(dominant);
        features.insert(format!("{label}:script:{dominant}:length:{length}"), 1.0);
        features.insert(format!("{label}:script:{dominant}:direction:{direction}"), 1.0);
        features.insert(format!("{label}:script:{dominant}:baseline:{baseline}"), 1.0);
        for word in words {
            features.insert(format!("{label}:word:{word}"), 1.0);
        }
        let neighbour = if label == "before" { words.last() } else { words.first() };
        if let Some(neighbour) = neighbour {
            for (token, sign) in [(&original, -1.0), (&alternative, 1.0)] {
                *features.entry(format!("pair:{label}:{neighbour}:{token}")).or_insert(0.0) += sign;
            }
        }
        if label == "before" {
            let holds = |marks: &[&str]| f64::from(u8::from(marks.iter().any(|mark| text.contains(mark))));
            features.insert("before:code".to_owned(), holds(&["=", "(`", "::", "=>", "{", "```"]));
            features.insert("before:comment".to_owned(), holds(&["//", "#", "/*"]));
        }
    }
    for (token, sign) in [(&original, -1.0_f64), (&alternative, 1.0)] {
        let padded: Vec<char> = std::iter::once('^').chain(token.chars()).chain(std::iter::once('$')).collect();
        for order in ORDERS {
            let scale = sign / padded.len().saturating_sub(order).saturating_add(1).max(1).to::<f64>().sqrt();
            for start in 0..(padded.len() + 1).saturating_sub(order) {
                let gram: String = padded[start..start + order].iter().collect();
                *features.entry(format!("char:{gram}")).or_insert(0.0) += scale;
            }
        }
    }
    features.insert("token:digits".to_owned(), f64::from(u8::from(original.chars().any(|character| pystr::isdigit(character.encode_utf8(&mut [0_u8; 4]))))));
    features.insert("token:technical".to_owned(), f64::from(u8::from(original.chars().any(|character| crate::context_model::TECHNICAL_MARKS.contains(character)))));
    features.insert(format!("context:{}:{}:{role}:{direction}:{length}", scripts[0], scripts[1]), 1.0);
    features.insert(format!("context:{}:{}:baseline:{baseline}:length:{length}", scripts[0], scripts[1]), 1.0);
    features.retain(|_, value| *value != 0.0);
    features
}
