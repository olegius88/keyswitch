//! Typo correction at a word's boundary: one keyboard slip, undone where a counted word list makes it clear.
//!
//! A word is corrected only when nothing reads it as a word: its form never occurs in the counted list of its language
//! (`OpenSubtitles` 2018 via `FrequencyWords`, every form down to one occurrence, so a rare inflected form survives), its
//! other layout's reading occurs in neither list, and the engine knows it from nowhere else (its lexicons, the term
//! tables, the identifier index, the user's exclusions). The Russian list has the words of the term tables too, of two
//! dictionaries and of web pages, and none of the slips that stand in all such lists beside their words (`known_word`,
//! `ks-train typo-frequency`). The candidates are the words one slip away: two neighbouring
//! letters swapped, a letter left out, a letter typed in excess, a letter typed with a neighbouring key. Each is scored as
//! a noisy channel, the logarithm of its count plus that of its slip, and the best one is taken only when it is frequent
//! enough and far more likely than every other candidate together. The decision reads nothing a platform provides (no
//! spell checker), so it is the same on every system.
//!
//! The subtitle list alone is not enough to type over the user's word. It holds stumps of words a line's end cut
//! (`кажетс`, `сегодн`) and names films say (`форман`), and its counts are those of films: `сьрока` is one slip from
//! `сорока` and from `строка`, and films say `сорока` more often, though written text says `строка` far more often. So
//! the choice is confirmed in a second, independent list, the words of written text the term tables count
//! (`confirm_in_writing`): the word must be counted there often enough, and the same noisy channel over the words one
//! slip away that written text counts must choose it as clearly. A choice the two lists do not make together is left.
//!
//! The correction types keys, not text: a swap or a deletion reuses the keys the user typed, with their Shift and Caps
//! Lock, and a letter not pressed in the word takes the key of the last press that typed it (`KeyTemplates`). A letter no
//! key has typed yet cannot be typed, and its candidate is not made.

use ks_cast::To as _;
use crate::constants::{
    KEYBOARD_ROW_LENGTHS, TYPO_ALIKE_LETTERS, TYPO_ALPHABETS, TYPO_BLOCK_FORMS, TYPO_CANDIDATE_MIN_COUNT, TYPO_COUNT_LOG_SCALE, TYPO_DELETION_LOG_PROBABILITY, TYPO_FORM_SEPARATOR,
    TYPO_FOUR_LETTER_MIN_LETTERS, TYPO_FOUR_LETTER_MIN_WRITTEN, TYPO_FREQUENCY_MAX_BYTES, TYPO_FREQUENCY_SCHEMA_VERSION, TYPO_INSERTION_LOG_PROBABILITY,
    TYPO_MIN_LETTERS, TYPO_OCCURRENCE_HASH_BYTES, TYPO_POSTERIOR_RATIO, TYPO_RUSSIAN_LOCALE, TYPO_SECTIONS, TYPO_SHIFTED_SPACE_MIN_WEIGHT,
    TYPO_SHIFTED_SPACE_MIN_WORD_LETTERS, TYPO_SHIFTED_SPACE_RARE_WRITTEN_MAX, TYPO_SHIFTED_SPACE_WRITTEN_MIN_COUNT,
    TYPO_SHORT_FOUR_LETTER_SUB_MIN_WEIGHT, TYPO_SHORT_RIVAL_RATIO, TYPO_SHORT_TRANSPOSITION_MAX_TYPED_WRITTEN, TYPO_SHORT_TRANSPOSITION_MIN_LETTERS,
    TYPO_SHORT_TRANSPOSITION_MIN_WRITTEN, TYPO_SHORT_TRANSPOSITION_TYPED_RATIO, TYPO_SUBSTITUTION_LOG_PROBABILITY, TYPO_TRANSPOSED_LETTERS,
    TYPO_TRANSPOSITION_LOG_PROBABILITY, TYPO_WRITTEN_MIN_COUNT, TYPO_WRITTEN_SECTIONS, VERSION_HASH_CHARACTERS,
};
use crate::context_model::TermTables;
use ks_backend::KeyEvent;
use ks_lang::constants::{SYNTHETIC_FREQUENCY_DIVISOR, SYNTHETIC_FREQUENCY_FLOOR};
use ks_lang::detector::{is_protected_token, ProtectedTokens};
use ks_lang::identifier_lexicon::IdentifierLexicon;
use ks_lang::language_model::locale_fallbacks;
use ks_lang::packaged::packaged;
use ks_lang::{py_sum, LanguageModel, LoadError, WordTable};
use ks_stored::{stored, Slab};
use ks_text::layouts::{RU_KEYS, US_KEYS};
use ks_text::russian_text::{quantity, LETTERS};
use ks_text::{pystr, ucd};
use indexmap::map::Entry;
use indexmap::IndexMap;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// What both settings windows say of `detection.correct_typos`.
pub const CORRECT_TYPOS_TITLE: &str = "Исправлять опечатки";
pub const CORRECT_TYPOS_ENGLISH_TITLE: &str = "Исправлять опечатки и в английских словах";
pub const CORRECT_TYPOS_ENGLISH_DESCRIPTION: &str = "По умолчанию исправляются только русские слова: в технических текстах и коде незнакомое английское слово чаще оказывается именем переменной или термином, чем опечаткой";

/// `CORRECT_TYPOS_DESCRIPTION`.
#[must_use]
pub fn correct_typos_description() -> String {
    format!(
        "Исправлять в слове одну опечатку: переставленные буквы, лишнюю, пропущенную или соседнюю клавишу. Только если ни один словарь не знает слово, а одно частое слово намного вероятнее других; в словах, где меньше {}, исправляются только переставленные буквы и буква, пропущенная в слове из четырёх; имена в середине предложения не трогаются. Pause или сочетание отмены сразу после исправления возвращает слово как набрано, и больше оно не исправляется; не исправляется и слово, которое не раз оставлено как набрано. Такие слова хранятся только как хеши и только при включённой истории",
        quantity(TYPO_MIN_LETTERS.to::<f64>(), LETTERS)
    )
}

/// The physical keys each locale's letters are typed with, in the order of `layouts.US_KEYS`.
#[must_use]
pub fn locale_keys(locale: &str) -> Option<&'static str> {
    match locale {
        "en_US" => Some(US_KEYS),
        "ru_RU" => Some(RU_KEYS),
        _ => None,
    }
}

/// Russian prints `ё` as `е` as often as not: a form occurs if either spelling does.
const YO: char = 'ё';
const YE: char = 'е';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Transposition,
    Deletion,
    Insertion,
    Substitution,
}

pub const OPERATIONS: [Operation; 4] = [Operation::Transposition, Operation::Deletion, Operation::Insertion, Operation::Substitution];

impl Operation {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Operation::Transposition => "transposition",
            Operation::Deletion => "deletion",
            Operation::Insertion => "insertion",
            Operation::Substitution => "substitution",
        }
    }
}

/// The decision's parameters; the shipped ones are the constants, and the measurement tool tries others.
#[derive(Clone, Debug, PartialEq)]
pub struct TypoPolicy {
    pub candidate_min_count: i64,
    pub posterior_ratio: f64,
    pub log_probabilities: [(Operation, f64); 4],
    /// The fewest times the written list must count a corrected word (`confirm_in_writing`).
    pub written_min_count: u64,
    /// How many times the chosen word's posterior in the written list must exceed the others' there together.
    pub written_posterior_ratio: f64,
}

impl Default for TypoPolicy {
    fn default() -> Self {
        TypoPolicy {
            candidate_min_count: TYPO_CANDIDATE_MIN_COUNT.to::<i64>(),
            posterior_ratio: TYPO_POSTERIOR_RATIO,
            log_probabilities: [
                (Operation::Transposition, TYPO_TRANSPOSITION_LOG_PROBABILITY),
                (Operation::Deletion, TYPO_DELETION_LOG_PROBABILITY),
                (Operation::Insertion, TYPO_INSERTION_LOG_PROBABILITY),
                (Operation::Substitution, TYPO_SUBSTITUTION_LOG_PROBABILITY),
            ],
            written_min_count: TYPO_WRITTEN_MIN_COUNT.to::<u64>(),
            written_posterior_ratio: TYPO_POSTERIOR_RATIO,
        }
    }
}

impl TypoPolicy {
    /// The stored weight of `candidate_min_count`, the least a corrected word may have.
    #[must_use]
    pub fn minimum_weight(&self) -> i64 {
        let scaled = ks_text::log(self.candidate_min_count.to::<f64>()).expect("a positive count") * TYPO_COUNT_LOG_SCALE.to::<f64>();
        ks_text::py_round_to_int(scaled).expect("a finite weight").to::<i64>()
    }

    fn log_probability(&self, operation: Operation) -> f64 {
        self.log_probabilities.iter().find(|entry| entry.0 == operation).map_or(0.0, |entry| entry.1)
    }
}

/// `typo_resource_path(locale)`.
#[must_use]
pub fn typo_resource_path(resource_dir: &Path, locale: &str) -> PathBuf {
    resource_dir.join(format!("typo-frequency-{locale}.bin"))
}

/// The letters of the keys around each letter's key, in a layout whose keys `keys` lists (`layouts.US_KEYS` order).
///
/// Keys of one row touch their left and right neighbours. A lower row sits half a key to the right of the row above it,
/// so a key touches the key right above it and the one after that, and the key right below it and the one before that. The
/// key of the top row (left of `1`) touches no letter. ЙЦУКЕН and QWERTY are the same keys, so one table of positions
/// serves both layouts.
pub fn keyboard_neighbours(keys: &str) -> Result<HashMap<char, String>, LoadError> {
    let chars: Vec<char> = keys.chars().collect();
    let mut rows: Vec<&[char]> = Vec::new();
    let mut start = 0;
    for &length in KEYBOARD_ROW_LENGTHS {
        rows.push(&chars[start.min(chars.len())..(start + length).min(chars.len())]);
        start += length;
    }
    if start != chars.len() {
        return Err(LoadError::value("the key rows do not cover the layout's keys"));
    }
    let letter_rows = &rows[1..];
    let mut neighbours = HashMap::new();
    for (row_index, row) in letter_rows.iter().enumerate() {
        for (index, &key) in row.iter().enumerate() {
            let mut near: Vec<char> = Vec::new();
            for position in [index.to::<i64>() - 1, index.to::<i64>() + 1] {
                if 0 <= position && position.to::<usize>() < row.len() {
                    near.push(row[position.to::<usize>()]);
                }
            }
            if row_index > 0 {
                let above = letter_rows[row_index - 1];
                near.extend([index, index + 1].into_iter().filter(|&position| position < above.len()).map(|position| above[position]));
            }
            if row_index + 1 < letter_rows.len() {
                let below = letter_rows[row_index + 1];
                near.extend([index.to::<i64>() - 1, index.to::<i64>()].into_iter().filter(|&position| 0 <= position && position.to::<usize>() < below.len()).map(|position| below[position.to::<usize>()]));
            }
            if ucd::isalpha(key) {
                let mut letters: Vec<char> = near.into_iter().filter(|&c| ucd::isalpha(c)).collect();
                letters.sort_unstable();
                neighbours.insert(key, letters.into_iter().collect());
            }
        }
    }
    Ok(neighbours)
}

/// A counted word list of one language: forms with their counts, and a membership filter for the rarer forms.
///
/// `forms` holds the stored forms sorted, each coded one byte per letter (its place in `alphabet`, from one up), in blocks
/// of `TYPO_BLOCK_FORMS`: the first form of a block whole, each other as the number of bytes it shares with the form
/// before it and the bytes after them, every form ended by `TYPO_FORM_SEPARATOR` (sorted forms share long beginnings:
/// this keeps the lists in half the bytes); `blocks` the offset of each block; `weights` each form's count as
/// `round(ln(count) * TYPO_COUNT_LOG_SCALE)`. `seen` is a Bloom filter of `seen_bits` bits and `seen_hashes` positions over
/// the forms too rare to be stored: it may hold a form it was not given, never miss one it was.
const INVALID_TYPO_CODE: u8 = u8::MAX;
const TYPO_STACK_CAP: usize = 64;
/// Trailing zero pad bytes on bit-packed buffers so `u64::from_le_bytes` never reads past the slice.
const TYPO_BIT_PAD_BYTES: usize = 8;
/// Bit width of head-form lengths in a block before spilling to an extension varint (`0..=30` inline, `31` escape).
const TYPO_HEAD_LEN_BITS: u32 = 5;
const TYPO_HEAD_LEN_ESCAPE: usize = (1 << TYPO_HEAD_LEN_BITS) - 1;
/// Bit width of `(shared, suffix_len)` fields in non-head forms (`0..=14` inline, `15` escape).
const TYPO_DELTA_BITS: u32 = 4;
const TYPO_DELTA_ESCAPE: usize = (1 << TYPO_DELTA_BITS) - 1;

enum CodeBuf {
    Stack([u8; TYPO_STACK_CAP], usize),
    Heap(Vec<u8>),
}

impl CodeBuf {
    fn new() -> Self {
        CodeBuf::Stack([0; TYPO_STACK_CAP], 0)
    }

    fn as_slice(&self) -> &[u8] {
        match self {
            CodeBuf::Stack(buf, len) => &buf[..*len],
            CodeBuf::Heap(vec) => vec,
        }
    }

    fn push(&mut self, byte: u8) {
        match self {
            CodeBuf::Stack(buf, len) if *len < TYPO_STACK_CAP => {
                buf[*len] = byte;
                *len += 1;
            }
            CodeBuf::Stack(buf, len) => {
                let mut vec = Vec::with_capacity(*len + 16);
                vec.extend_from_slice(&buf[..*len]);
                vec.push(byte);
                *self = CodeBuf::Heap(vec);
            }
            CodeBuf::Heap(vec) => vec.push(byte),
        }
    }
}

struct BitWriter {
    data: Vec<u8>,
    acc: u64,
    bits: u32,
}

impl BitWriter {
    fn new(capacity: usize) -> Self {
        BitWriter { data: Vec::with_capacity(capacity), acc: 0, bits: 0 }
    }

    #[inline]
    fn write(&mut self, value: u64, width: u32) {
        self.acc |= value << self.bits;
        self.bits += width;
        while self.bits >= 8 {
            self.data.push((self.acc & 0xFF).to::<u8>());
            self.acc >>= 8;
            self.bits -= 8;
        }
    }

    #[inline]
    fn write_len(&mut self, value: usize, inline_bits: u32, escape: usize) {
        if value < escape {
            self.write(value.to::<u64>(), inline_bits);
            return;
        }
        self.write(escape.to::<u64>(), inline_bits);
        let mut rem = value - escape;
        while rem >= 0x80 {
            self.write(((rem & 0x7F) | 0x80).to::<u64>(), 8);
            rem >>= 7;
        }
        self.write(rem.to::<u64>(), 8);
    }

    fn align_byte(&mut self) {
        if self.bits > 0 {
            self.data.push((self.acc & 0xFF).to::<u8>());
            self.acc = 0;
            self.bits = 0;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        self.align_byte();
        self.data.resize(self.data.len() + TYPO_BIT_PAD_BYTES, 0);
        self.data.shrink_to_fit();
        self.data
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    #[inline]
    fn at_byte(data: &'a [u8], byte_offset: usize) -> Self {
        BitReader { data, bit_pos: byte_offset * 8 }
    }

    #[inline]
    fn read(&mut self, width: u32) -> u64 {
        let byte_pos = self.bit_pos >> 3;
        let shift = self.bit_pos & 7;
        let word = u64::from_le_bytes(self.data[byte_pos..byte_pos + 8].try_into().expect("bit buffer is padded"));
        self.bit_pos += width.to::<usize>();
        (word >> shift) & ((1_u64 << width) - 1)
    }

    #[inline]
    fn read_len(&mut self, inline_bits: u32, escape: usize) -> usize {
        let head = self.read(inline_bits).to::<usize>();
        if head < escape {
            return head;
        }
        let mut extra = 0usize;
        let mut shift = 0u32;
        loop {
            let byte = self.read(8).to::<usize>();
            extra |= (byte & 0x7F) << shift;
            if byte < 0x80 {
                return escape + extra;
            }
            shift += 7;
        }
    }

    #[inline]
    fn skip(&mut self, bits: usize) {
        self.bit_pos += bits;
    }
}

/// Bit-packed `u8` weights: `en_US` (`13..=129`) and `ru_RU` (`13..=111`) both fit in 7 bits per entry.
struct PackedWeights {
    len: usize,
    min: u8,
    bits: u8,
    data: Slab<u8>,
}

stored!(struct PackedWeights { len, min, bits, data });

impl PackedWeights {
    fn pack(raw: &[u8]) -> Self {
        if raw.is_empty() {
            return PackedWeights { len: 0, min: 0, bits: 1, data: Slab::default() };
        }
        let (mut min_v, mut max_v) = (u8::MAX, 0_u8);
        for &v in raw {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
        let span = u32::from(max_v - min_v);
        let bits = if span == 0 { 1_u8 } else { span.bit_width().to::<u8>() };
        if bits < 8 {
            let mut writer = BitWriter::new((raw.len() * usize::from(bits)).div_ceil(8) + TYPO_BIT_PAD_BYTES);
            for &v in raw {
                writer.write(u64::from(v - min_v), u32::from(bits));
            }
            PackedWeights { len: raw.len(), min: min_v, bits, data: writer.finish().into() }
        } else {
            PackedWeights { len: raw.len(), min: 0, bits: 8, data: raw.to_vec().into() }
        }
    }

    #[inline]
    fn get(&self, index: usize) -> i64 {
        if self.bits == 8 {
            return i64::from(self.data[index]);
        }
        let width = usize::from(self.bits);
        let bit_pos = index * width;
        let byte_pos = bit_pos >> 3;
        let shift = bit_pos & 7;
        let word = u64::from_le_bytes(self.data[byte_pos..byte_pos + 8].try_into().expect("weight buffer is padded"));
        let mask = (1_u64 << width) - 1;
        i64::from(self.min) + ((word >> shift) & mask).to::<i64>()
    }
}

/// Streams zero-separated forms straight from a zlib stream into bit-packed front-coded blocks without allocating the
/// full uncompressed forms buffer.
struct PackedFormsBuilder {
    code_bits: u32,
    alpha_len: usize,
    writer: BitWriter,
    blocks: Vec<u32>,
    previous: Vec<u8>,
    current: Vec<u8>,
    count: usize,
}

impl PackedFormsBuilder {
    fn new(code_bits: u32, alpha_len: usize, expected_forms: usize) -> Self {
        PackedFormsBuilder {
            code_bits,
            alpha_len,
            writer: BitWriter::new((expected_forms * 3).max(64)),
            blocks: Vec::with_capacity(expected_forms.div_ceil(TYPO_BLOCK_FORMS)),
            previous: Vec::with_capacity(32),
            current: Vec::with_capacity(32),
            count: 0,
        }
    }

    fn push_bytes(&mut self, bytes: &[u8]) -> Result<(), LoadError> {
        let separator = TYPO_FORM_SEPARATOR.to::<u8>();
        for &byte in bytes {
            if byte == separator {
                self.finish_form();
            } else {
                if usize::from(byte) > self.alpha_len {
                    return Err(LoadError::value("invalid typo frequency payload"));
                }
                self.current.push(byte);
            }
        }
        Ok(())
    }

    fn finish_form(&mut self) {
        if self.count.is_multiple_of(TYPO_BLOCK_FORMS) {
            self.writer.align_byte();
            self.blocks.push(self.writer.data.len().to::<u32>());
            self.writer.write_len(self.current.len(), TYPO_HEAD_LEN_BITS, TYPO_HEAD_LEN_ESCAPE);
            for &byte in &self.current {
                self.writer.write(u64::from(byte - 1), self.code_bits);
            }
        } else {
            let shared = self.previous.iter().zip(&self.current).take_while(|(a, b)| a == b).count();
            let suffix = &self.current[shared..];
            self.writer.write_len(shared, TYPO_DELTA_BITS, TYPO_DELTA_ESCAPE);
            self.writer.write_len(suffix.len(), TYPO_DELTA_BITS, TYPO_DELTA_ESCAPE);
            for &byte in suffix {
                self.writer.write(u64::from(byte - 1), self.code_bits);
            }
        }
        std::mem::swap(&mut self.previous, &mut self.current);
        self.current.clear();
        self.count += 1;
    }

    fn finish(mut self, expected_count: usize) -> Result<(Vec<u8>, Vec<u32>), LoadError> {
        if !self.current.is_empty() || self.count != expected_count {
            return Err(LoadError::value("invalid typo frequency payload"));
        }
        self.blocks.shrink_to_fit();
        Ok((self.writer.finish(), self.blocks))
    }
}

pub struct TypoLexicon {
    pub locale: String,
    pub alphabet: String,
    /// Direct codepoint-to-byte table built from `alphabet`: every valid character of `TYPO_ALPHABETS` fits below 0x500.
    fast_lut: Vec<u8>,
    code_bits: u32,
    forms: Slab<u8>,
    blocks: Slab<u32>,
    weights: PackedWeights,
    seen: Slab<u8>,
    seen_bits: u64,
    seen_hashes: u64,
    pub version: String,
}

stored!(struct TypoLexicon { locale, alphabet, fast_lut, code_bits, forms, blocks, weights, seen, seen_bits, seen_hashes, version });

fn int_member(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(number)) => number.as_i64(),
        _ => None,
    }
}

/// `header.get(name) == number` as Python compares an int with a JSON number or flag.
fn equals_int(value: Option<&Value>, wanted: i64) -> bool {
    match value {
        Some(Value::Number(number)) => number.as_i64().map_or_else(|| number.as_f64() == Some(wanted.to::<f64>()), |found| found == wanted),
        Some(Value::Bool(flag)) => i64::from(*flag) == wanted,
        _ => false,
    }
}

impl TypoLexicon {
    #[must_use]
    pub fn size(&self) -> usize {
        self.weights.len
    }

    /// The form as stored: one byte per letter, or None when a character cannot be coded.
    fn coded(&self, form: &str) -> Option<CodeBuf> {
        if form.is_empty() {
            return None;
        }
        let mut coded = CodeBuf::new();
        for c in form.chars() {
            let cp = c.to::<usize>();
            let byte = *self.fast_lut.get(cp)?;
            if byte == INVALID_TYPO_CODE {
                return None;
            }
            coded.push(byte);
        }
        Some(coded)
    }

    /// Compare the head form stored at byte offset `at` against `coded`, exiting on the first differing letter.
    fn compare_head(&self, at: usize, coded: &[u8]) -> std::cmp::Ordering {
        let mut reader = BitReader::at_byte(&self.forms, at);
        let len = reader.read_len(TYPO_HEAD_LEN_BITS, TYPO_HEAD_LEN_ESCAPE);
        let common = len.min(coded.len());
        for &wanted in &coded[..common] {
            let stored = reader.read(self.code_bits).to::<u8>() + 1;
            match stored.cmp(&wanted) {
                std::cmp::Ordering::Equal => {}
                other @ (std::cmp::Ordering::Less | std::cmp::Ordering::Greater) => return other,
            }
        }
        len.cmp(&coded.len())
    }

    fn weight_coded(&self, coded: &[u8]) -> Option<i64> {
        let (mut low, mut high) = (0, self.blocks.len());
        while low < high {
            let middle = usize::midpoint(low, high);
            if self.compare_head(self.blocks[middle].to::<usize>(), coded) == std::cmp::Ordering::Greater {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        let block = low.checked_sub(1)?;
        let base_index = block * TYPO_BLOCK_FORMS;
        let block_count = TYPO_BLOCK_FORMS.min(self.weights.len - base_index);
        let code_bits_usize = self.code_bits.to::<usize>();
        let mut reader = BitReader::at_byte(&self.forms, self.blocks[block].to::<usize>());
        let head_len = reader.read_len(TYPO_HEAD_LEN_BITS, TYPO_HEAD_LEN_ESCAPE);
        let mut lcp = 0usize;
        for step in 0..head_len {
            let stored = reader.read(self.code_bits).to::<u8>() + 1;
            // Binary search guarantees `head <= coded`, so `lcp == step < head_len` implies `lcp < coded.len()`.
            if lcp == step && stored == coded[lcp] {
                lcp += 1;
            }
        }
        if lcp == head_len && lcp == coded.len() {
            return Some(self.weights.get(base_index));
        }
        for offset in 1..block_count {
            let shared = reader.read_len(TYPO_DELTA_BITS, TYPO_DELTA_ESCAPE);
            let suffix_len = reader.read_len(TYPO_DELTA_BITS, TYPO_DELTA_ESCAPE);
            match shared.cmp(&lcp) {
                std::cmp::Ordering::Greater => reader.skip(suffix_len * code_bits_usize),
                std::cmp::Ordering::Less => return None,
                std::cmp::Ordering::Equal => {
                    let mut matched = true;
                    for step in 0..suffix_len {
                        let stored = reader.read(self.code_bits).to::<u8>() + 1;
                        if lcp == coded.len() {
                            return None;
                        }
                        match stored.cmp(&coded[lcp]) {
                            std::cmp::Ordering::Equal => lcp += 1,
                            std::cmp::Ordering::Less => {
                                reader.skip((suffix_len - 1 - step) * code_bits_usize);
                                matched = false;
                                break;
                            }
                            std::cmp::Ordering::Greater => return None,
                        }
                    }
                    if matched && lcp == coded.len() {
                        return Some(self.weights.get(base_index + offset));
                    }
                }
            }
        }
        None
    }

    /// The stored count of a lowercase form as its scaled logarithm, or None when it is not stored.
    #[must_use]
    pub fn weight(&self, form: &str) -> Option<i64> {
        let coded = self.coded(form)?;
        self.weight_coded(coded.as_slice())
    }

    /// Whether a lowercase form occurs in the list at all, written with `ё` or with `е`.
    #[must_use]
    pub fn occurs(&self, form: &str) -> bool {
        if self.occurs_spelling(form) {
            return true;
        }
        form.contains(YO) && self.occurs_spelling(&plain_spelling(form))
    }

    fn occurs_spelling(&self, form: &str) -> bool {
        let Some(coded) = self.coded(form) else {
            return false;
        };
        if self.weight_coded(coded.as_slice()).is_some() {
            return true;
        }
        occurrence_positions(form, self.seen_bits, self.seen_hashes).all(|position| self.seen[(position / 8).to::<usize>()] & (1 << (position % 8)) != 0)
    }

    /// `TypoLexicon.load(path, locale)`.
    pub fn load(path: &Path, locale: &str) -> Result<TypoLexicon, LoadError> {
        use miniz_oxide::inflate::stream::{inflate as stream_inflate, InflateState};
        use miniz_oxide::{DataFormat, MZFlush, MZStatus};
        use std::io::Read;
        let file = std::fs::File::open(path).map_err(|error| LoadError::os(&error, path))?;
        let mut raw = Vec::new();
        file.take(TYPO_FREQUENCY_MAX_BYTES.to::<u64>() + 1).read_to_end(&mut raw).map_err(|error| LoadError::os(&error, path))?;
        if raw.len() > TYPO_FREQUENCY_MAX_BYTES {
            return Err(LoadError::value("typo frequency file is too large"));
        }
        let Some(split) = raw.iter().position(|&byte| byte == b'\n') else {
            return Err(LoadError::value("typo frequency file has no header"));
        };
        let (header_line, payload) = (&raw[..split], &raw[split + 1..]);
        let header: Value = serde_json::from_slice(header_line).map_err(|error| LoadError { name: "JSONDecodeError", message: error.to_string() })?;
        let invalid_header = || LoadError::value("invalid typo frequency header");
        let header = header.as_object().ok_or_else(invalid_header)?;
        let alphabet = TYPO_ALPHABETS.iter().find(|entry| entry.0 == locale).map(|entry| entry.1);
        let digest: String = Sha256::digest(payload).iter().map(|byte| format!("{byte:02x}")).collect();
        if !equals_int(header.get("schema_version"), TYPO_FREQUENCY_SCHEMA_VERSION.to::<i64>())
            || header.get("locale").and_then(Value::as_str) != Some(locale)
            || alphabet.is_none()
            || header.get("alphabet").and_then(Value::as_str) != alphabet
            || !equals_int(header.get("count_log_scale"), TYPO_COUNT_LOG_SCALE.to::<i64>())
            || header.get("payload_sha256").and_then(Value::as_str) != Some(digest.as_str())
        {
            return Err(invalid_header());
        }
        let (Some(sections), Some(seen)) = (header.get("sections").and_then(Value::as_object), header.get("seen").and_then(Value::as_object)) else {
            return Err(invalid_header());
        };
        let sizes: Vec<i64> = TYPO_SECTIONS.iter().filter_map(|name| int_member(sections.get(*name)).filter(|&size| size >= 0)).collect();
        let (bits, hashes) = (int_member(seen.get("bits")), int_member(seen.get("hashes")));
        let (Some(bits), Some(hashes)) = (bits, hashes) else {
            return Err(LoadError::value("invalid typo frequency sections"));
        };
        if sizes.len() != TYPO_SECTIONS.len() || sizes.iter().sum::<i64>() != payload.len().to::<i64>() || bits < 1 || hashes < 1 {
            return Err(LoadError::value("invalid typo frequency sections"));
        }
        let ends: Vec<usize> = sizes.iter().scan(0, |total, &size| { *total += size.to::<usize>(); Some(*total) }).collect();
        let version_digest: String = Sha256::digest(&raw).iter().map(|byte| format!("{byte:02x}")).collect();
        let alphabet = header.get("alphabet").and_then(Value::as_str).unwrap_or_default().to_string();
        let letters: Vec<char> = alphabet.chars().collect();
        let code_bits = (letters.len() - 1).bit_width();
        let filter_bits = payload[ends[1]..].to_vec();
        if filter_bits.len().to::<i64>() * 8 < bits {
            return Err(LoadError::value("invalid typo frequency payload"));
        }
        let raw_weights = miniz_oxide::inflate::decompress_to_vec_zlib(&payload[ends[0]..ends[1]])
            .map_err(|error| LoadError::value(format!("Error -3 while decompressing data: {error:?}")))?;
        let weights = PackedWeights::pack(&raw_weights);
        drop(raw_weights);
        // Stream-inflate forms straight into bit-packed front-coded blocks so the full ~3 MiB uncompressed forms buffer
        // is never allocated.
        let mut builder = PackedFormsBuilder::new(code_bits, letters.len(), weights.len);
        let compressed_forms = &payload[..ends[0]];
        let mut state = InflateState::new_boxed(DataFormat::Zlib);
        let mut out = vec![0_u8; 32 * 1024];
        let mut offset = 0usize;
        loop {
            let result = stream_inflate(&mut state, &compressed_forms[offset..], &mut out, MZFlush::None);
            offset += result.bytes_consumed;
            if result.bytes_written > 0 {
                builder.push_bytes(&out[..result.bytes_written])?;
            }
            match result.status {
                Ok(MZStatus::Ok) => {}
                Ok(MZStatus::StreamEnd) => break,
                other => return Err(LoadError::value(format!("Error -3 while decompressing data: {other:?}"))),
            }
        }
        drop(out);
        drop(state);
        drop(raw);
        let (forms, blocks) = builder.finish(weights.len)?;
        let max_cp = letters.iter().map(|c| c.to::<usize>()).max().unwrap_or(0).max(255);
        let mut fast_lut = vec![INVALID_TYPO_CODE; max_cp + 1];
        for cp in 0..=letters.len().min(255) {
            fast_lut[cp] = cp.to::<u8>();
        }
        for (place, &c) in letters.iter().enumerate() {
            fast_lut[c.to::<usize>()] = (place + 1).to::<u8>();
        }
        Ok(TypoLexicon {
            locale: locale.to_string(),
            fast_lut,
            alphabet,
            code_bits,
            forms: forms.into(),
            blocks: blocks.into(),
            weights,
            seen: filter_bits.into(),
            seen_bits: bits.to::<u64>(),
            seen_hashes: hashes.to::<u64>(),
            version: format!("typo-frequency-{}", version_digest.get(..VERSION_HASH_CHARACTERS).unwrap_or_default()),
        })
    }
}

/// The filter positions of a form: two hashes from its SHA-256, combined (Kirsch and Mitzenmacher).
pub fn occurrence_positions(form: &str, bits: u64, hashes: u64) -> impl Iterator<Item = u64> {
    let digest = Sha256::digest(form.as_bytes());
    let width = TYPO_OCCURRENCE_HASH_BYTES;
    let read = |bytes: &[u8]| bytes.iter().rev().fold(0_u128, |total, &byte| (total << 8) | u128::from(byte));
    let first = read(&digest[..width]);
    let step = read(&digest[width..2 * width]) | 1;
    (0..hashes).map(move |index| ((first + u128::from(index) * step) % u128::from(bits)).to::<u64>())
}

/// `packaged_lexicon(locale)`: the shipped list of a locale; None when none is shipped or it does not load.
#[must_use]
pub fn packaged_lexicon(resource_dir: &Path, locale: &str) -> Option<TypoLexicon> {
    let path = typo_resource_path(resource_dir, locale);
    if !TYPO_ALPHABETS.iter().any(|entry| entry.0 == locale) {
        return None;
    }
    match packaged(&path) {
        Ok(None) if path.is_file() => TypoLexicon::load(&path, locale).ok(),
        table => table.ok().flatten(),
    }
}

/// One slip undone: the operation, where it applies in the typed word, and the letter it brings, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    pub operation: Operation,
    pub position: usize,
    pub letter: Option<char>,
}

impl Edit {
    #[must_use]
    pub fn apply(&self, word: &str) -> String {
        let chars: Vec<char> = word.chars().collect();
        let position = self.position;
        let mut result: String = chars[..position].iter().collect();
        match self.operation {
            Operation::Transposition => {
                result.push(chars[position + 1]);
                result.push(chars[position]);
                result.extend(&chars[(position + TYPO_TRANSPOSED_LETTERS).min(chars.len())..]);
            }
            Operation::Deletion => result.extend(&chars[position + 1..]),
            Operation::Insertion => {
                result.extend(self.letter);
                result.extend(&chars[position..]);
            }
            Operation::Substitution => {
                result.extend(self.letter);
                result.extend(&chars[position + 1..]);
            }
        }
        result
    }

    /// For each letter of the corrected word, the typed letter it is, or None for the letter the edit brings.
    pub fn sources(&self, length: usize) -> Vec<Option<usize>> {
        let mut order: Vec<Option<usize>> = (0..length).map(Some).collect();
        let position = self.position;
        match self.operation {
            Operation::Transposition => order.swap(position, position + 1),
            Operation::Deletion => {
                order.remove(position);
            }
            Operation::Insertion => order.insert(position, None),
            Operation::Substitution => order[position] = None,
        }
        order
    }
}

/// Every single slip that could have turned another word into `word` (lowercase), each undone once.
///
/// A letter typed in excess is a key pressed twice or one brushed beside the key meant: it repeats a letter next to it or
/// lies on a key next to that letter's. Any other extra letter is no slip of the fingers but part of the word: an
/// identifier's prefix (`nlevel`, `bweight`) or a rare inflection (`эстафетах`), which the development texts showed
/// corrected away. A letter left out may be any letter, and a letter typed for another lies on a neighbouring key.
pub fn edits<S: ::std::hash::BuildHasher>(word: &str, alphabet: &str, neighbours: &HashMap<char, String, S>) -> Vec<Edit> {
    let chars: Vec<char> = word.chars().collect();
    let mut found = Vec::new();
    for position in 0..chars.len().saturating_sub(1) {
        if chars[position] != chars[position + 1] {
            found.push(Edit { operation: Operation::Transposition, position, letter: None });
        }
    }
    for (position, &extra) in chars.iter().enumerate() {
        let around = [position.to::<i64>() - 1, position.to::<i64>() + 1].into_iter().filter(|&index| 0 <= index && index.to::<usize>() < chars.len()).map(|index| chars[index.to::<usize>()]);
        if around.into_iter().any(|letter| extra == letter || neighbours.get(&letter).is_some_and(|near| near.contains(extra))) {
            found.push(Edit { operation: Operation::Deletion, position, letter: None });
        }
    }
    for position in 0..=chars.len() {
        for letter in alphabet.chars() {
            found.push(Edit { operation: Operation::Insertion, position, letter: Some(letter) });
        }
    }
    for (position, typed) in chars.iter().enumerate() {
        for letter in neighbours.get(typed).map_or("", String::as_str).chars() {
            found.push(Edit { operation: Operation::Substitution, position, letter: Some(letter) });
        }
    }
    found
}

/// Every letter of `word` that is written for another by ear, put right once each: `TYPO_ALIKE_LETTERS`.
fn misspellings(word: &str, locale: &str) -> Vec<Edit> {
    let alike = TYPO_ALIKE_LETTERS.iter().filter(|entry| entry.0 == locale).flat_map(|entry| entry.1);
    let either_way: Vec<(char, char)> = alike.flat_map(|&(one, other)| [(one, other), (other, one)]).collect();
    let put_right = |position: usize, typed: char| either_way.iter().filter(move |pair| pair.0 == typed).map(move |pair| Edit { operation: Operation::Substitution, position, letter: Some(pair.1) });
    word.chars().enumerate().flat_map(|(position, typed)| put_right(position, typed)).collect()
}

/// A stored word one slip away from the typed one: its weight and every slip that turns it into the typed word. Its two
/// spellings with `ё` and `е` are one word.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub word: String,
    pub weight: i64,
    pub edits: Vec<Edit>,
}

/// A word one slip away from the typed one that the written list counts: its plain spelling (`е` for `ё`), its count there
/// (both spellings) and every slip that turns it into the typed word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenCandidate {
    pub word: String,
    pub count: u64,
    pub edits: Vec<Edit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Shape,
    Capital,
    Occurs,
    OtherReading,
    Known,
    NoCandidate,
    Rare,
    Ambiguous,
    /// The subtitle list's choice is no word written text counts often enough: a stump or noise of the subtitles.
    Unwritten,
    /// Written text prefers another word one slip away, or does not prefer the choice clearly: a near tie.
    Contested,
    Corrected,
}

impl Reason {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Shape => "shape",
            Reason::Capital => "capital",
            Reason::Occurs => "occurs",
            Reason::OtherReading => "other_reading",
            Reason::Known => "known",
            Reason::NoCandidate => "no_candidate",
            Reason::Rare => "rare",
            Reason::Ambiguous => "ambiguous",
            Reason::Unwritten => "unwritten",
            Reason::Contested => "contested",
            Reason::Corrected => "corrected",
        }
    }
}

/// The candidate a word is corrected to (cased as the word was), how, and how clearly.
///
/// `weight` is the stored count's scaled logarithm, `candidates` how many words one slip away the list holds, and `margin`
/// the natural logarithm of the best candidate's posterior over the sum of all the others' (infinite when there are none).
#[derive(Clone, Debug, PartialEq)]
pub struct TypoChoice {
    pub word: String,
    pub edit: Edit,
    pub weight: i64,
    pub candidates: usize,
    pub margin: f64,
}

/// What the written list says of a choice: how often it counts the chosen word, and the natural logarithm of that word's
/// posterior over the sum of the others' in the written list (infinite when it counts no other word one slip away,
/// negative when it prefers another).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WrittenEvidence {
    pub count: u64,
    pub margin: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypoJudgement {
    pub reason: Reason,
    pub choice: Option<TypoChoice>,
    pub candidates: usize,
    /// The written list's view of the choice, once it was asked (`confirm_in_writing`).
    pub written: Option<WrittenEvidence>,
}

impl TypoJudgement {
    fn bare(reason: Reason) -> Self {
        TypoJudgement { reason, choice: None, candidates: 0, written: None }
    }

    /// The decimal order of magnitude of the chosen candidate's count, for the log; -1 without one.
    #[must_use]
    pub fn count_order(&self) -> i64 {
        match &self.choice {
            None => -1,
            Some(choice) => ((choice.weight.to::<f64>() / TYPO_COUNT_LOG_SCALE.to::<f64>()).exp().log10().floor()).to::<i64>(),
        }
    }
}

/// Letters of the alphabet only, at least `TYPO_MIN_LETTERS` of them, lowercase or with one leading capital.
#[must_use]
pub fn word_shape(word: &str, alphabet: &str) -> bool {
    let lower = pystr::casefold(word);
    pystr::len(word) >= TYPO_MIN_LETTERS
        && lower.chars().all(|c| alphabet.contains(c))
        && pystr::slice(word, Some(1), None) == pystr::slice(&lower, Some(1), None)
        && pystr::len(&lower) == pystr::len(word)
}

/// Judges words of the languages it has lists for; the engine asks it at a word's boundary.
pub struct TypoCorrector {
    pub lexicons: Vec<(String, TypoLexicon)>,
    pub policy: TypoPolicy,
    neighbours: Vec<(String, HashMap<char, String>)>,
}

/// The correctors this process has read, by the folder of their lists and the locales (`TypoCorrector::shared`).
static SHARED: Mutex<BTreeMap<(PathBuf, Vec<String>), Arc<TypoCorrector>>> = Mutex::new(BTreeMap::new());

impl TypoCorrector {
    pub fn new(lexicons: Vec<(String, TypoLexicon)>, policy: TypoPolicy) -> Result<Self, LoadError> {
        let mut neighbours = Vec::new();
        for (locale, _) in &lexicons {
            let keys = locale_keys(locale).ok_or_else(|| LoadError { name: "KeyError", message: locale.clone() })?;
            neighbours.push((locale.clone(), keyboard_neighbours(keys)?));
        }
        Ok(TypoCorrector { lexicons, policy, neighbours })
    }

    /// `TypoCorrector.packaged(locales)`.
    pub fn packaged(resource_dir: &Path, locales: &[&str]) -> Result<Self, LoadError> {
        let lexicons = locales.iter().filter_map(|locale| packaged_lexicon(resource_dir, locale).map(|lexicon| ((*locale).to_string(), lexicon))).collect();
        Self::new(lexicons, TypoPolicy::default())
    }

    /// `packaged`, read once per process: every engine over one folder of lists takes the same corrector. Reading the lists
    /// takes about 0.2 s, and the tools that type public text build an engine for every message: reading them again each
    /// time was 83 % of a capture's work.
    pub fn shared(resource_dir: &Path, locales: &[&str]) -> Result<Arc<Self>, LoadError> {
        let key = (resource_dir.to_path_buf(), locales.iter().map(|&locale| locale.to_owned()).collect());
        let mut read = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(corrector) = read.get(&key) {
            return Ok(corrector.clone());
        }
        let corrector = Arc::new(Self::packaged(resource_dir, locales)?);
        read.insert(key, corrector.clone());
        Ok(corrector)
    }

    /// The keys beside each key of a locale's layout.
    #[must_use]
    pub fn neighbours_of(&self, locale: &str) -> &HashMap<char, String> {
        &self.neighbours.iter().find(|entry| entry.0 == locale).expect("neighbours of every list").1
    }

    #[must_use]
    pub fn lexicon(&self, locale: &str) -> Option<&TypoLexicon> {
        self.lexicons.iter().find(|entry| entry.0 == locale).map(|entry| &entry.1)
    }

    /// Whether to correct `word`, typed in the layout of `locale`, and to what.
    ///
    /// `readings` are the same keys read in the other layouts, by locale; `capital_allowed` says whether a capital may open
    /// the word here (the start of a message or of a sentence; a capital in the middle of one is a name); `known_word` says
    /// whether the engine knows the word itself from elsewhere (`known_word`), `known` whether it knows a reading of it;
    /// `written` is how often the written list of `locale` counts a lowercase form (`written_section`), 0 for one it does
    /// not count. The subtitle list chooses (`judge_counted`) and written text confirms the choice (`confirm_in_writing`).
    pub fn judge(
        &self, word: &str, locale: &str, readings: &[(&str, &str)], capital_allowed: bool, known_word: &dyn Fn(&str) -> bool, known: &dyn Fn(&str) -> bool,
        written: &dyn Fn(&str) -> u64,
    ) -> TypoJudgement {
        let judgement = self.judge_counted(word, locale, readings, capital_allowed, known_word, known);
        if judgement.reason != Reason::Corrected {
            return judgement;
        }
        let rivals = self.written_candidates(&pystr::casefold(word), locale, written);
        confirm_in_writing(&self.policy, judgement, &rivals)
    }

    /// The choice of the subtitle list alone: `judge` before written text confirms it.
    pub fn judge_counted(
        &self, word: &str, locale: &str, readings: &[(&str, &str)], capital_allowed: bool, known_word: &dyn Fn(&str) -> bool, known: &dyn Fn(&str) -> bool,
    ) -> TypoJudgement {
        let Some(lexicon) = self.lexicon(locale).filter(|lexicon| word_shape(word, &lexicon.alphabet)) else {
            return TypoJudgement::bare(Reason::Shape);
        };
        let lower = pystr::casefold(word);
        let capital = lower != word;
        if capital && !capital_allowed {
            return TypoJudgement::bare(Reason::Capital);
        }
        if lexicon.occurs(&lower) {
            return TypoJudgement::bare(Reason::Occurs);
        }
        for (other, reading) in readings {
            if self.lexicon(other).is_some_and(|other_lexicon| other_lexicon.occurs(&pystr::casefold(reading))) {
                return TypoJudgement::bare(Reason::OtherReading);
            }
        }
        if known_word(word) || readings.iter().any(|(_, reading)| known(reading)) {
            return TypoJudgement::bare(Reason::Known);
        }
        self.decide(&self.candidates(&lower, locale), capital)
    }

    /// The stored words one slip away from a lowercase word, each with every slip that leads to it.
    ///
    /// They do not depend on the policy, so the measurement tool scores one list under many policies.
    #[must_use]
    pub fn candidates(&self, lower: &str, locale: &str) -> Vec<Candidate> {
        let lexicon = self.lexicon(locale).expect("a locale the corrector has a list for");
        let neighbours = &self.neighbours.iter().find(|entry| entry.0 == locale).expect("neighbours of every list").1;
        let mut found: IndexMap<String, Vec<Edit>> = IndexMap::new();
        let mut looked: IndexMap<String, Option<i64>> = IndexMap::new();
        for edit in edits(lower, &lexicon.alphabet, neighbours) {
            let candidate = edit.apply(lower);
            let weight = if let Some(&weight) = looked.get(&candidate) { weight } else {
                let weight = lexicon.weight(&candidate);
                looked.insert(candidate.clone(), weight);
                weight
            };
            if weight.is_some() {
                found.entry(candidate).or_default().push(edit);
            }
        }
        let stored = looked.into_iter().filter_map(|(word, weight)| weight.map(|weight| Candidate { edits: found.swap_remove(&word).unwrap_or_default(), word, weight }));
        one_entry_a_word(stored)
    }

    /// The words one slip away from a lowercase word that the written list counts, each with every slip that leads to it.
    ///
    /// Not only the subtitle list's candidates: a word written text counts and films hardly say (`скрипт`) may be the
    /// clear second the subtitle list does not see. A word spelt with `ё` and with `е` is one, named by its plain spelling:
    /// a missing `е` can be put back as either, and the two stood against each other as rivals of one count, so no word
    /// whose `е` was left out was ever corrected.
    ///
    /// The words one misspelling away stand among them (`misspellings`): the correction undoes no misspelling, but the word meant
    /// may be such a one, and then no slip was made (`выглядет` is `выглядит` sooner than `выглядеть`).
    #[must_use]
    pub fn written_candidates(&self, lower: &str, locale: &str, written: &dyn Fn(&str) -> u64) -> Vec<WrittenCandidate> {
        let lexicon = self.lexicon(locale).expect("a locale the corrector has a list for");
        let mut found: IndexMap<String, (u64, Vec<Edit>)> = IndexMap::new();
        for edit in edits(lower, &lexicon.alphabet, self.neighbours_of(locale)).into_iter().chain(misspellings(lower, locale)) {
            let candidate = edit.apply(lower);
            let count = written_count(&candidate, written);
            let entry = found.entry(plain_spelling(&candidate)).or_default();
            entry.0 = entry.0.max(count);
            add_slip(&mut entry.1, edit);
        }
        found.into_iter().filter(|(_, (count, _))| *count > 0).map(|(word, (count, edits))| WrittenCandidate { word, count, edits }).collect()
    }

    /// The noisy-channel choice among the candidates: each scores the logarithm of its count plus that of the sum of its
    /// slips' probabilities; the best is taken when it is frequent enough and clear enough of the rest.
    #[must_use]
    pub fn decide(&self, candidates: &[Candidate], capital: bool) -> TypoJudgement {
        decide_under(&self.policy, candidates, capital)
    }

    /// Strict typo correction for short Russian words below `TYPO_MIN_LETTERS` (2-4 letters):
    ///
    /// 1. Adjacent-letter transpositions (2-4 letters, e.g. `ен` -> `не`, `тчо` -> `что`, `елси` -> `если`,
    ///    `блыо` -> `было`, `андо` -> `надо`), where the typed form is absent from the core lexicons and
    ///    negligibly rare in written text compared to the target word.
    /// 2. Single missing-letter insertions in 4-letter words (`бдут` -> `будут`, `тгда` -> `тогда`), where the
    ///    typed form is no word of the counted list, which holds the words of written text too.
    ///
    /// Every candidate must dominate all competing one-edit written words by at least `TYPO_SHORT_RIVAL_RATIO`.
    pub fn judge_short_russian(
        &self,
        word: &str,
        locale: &str,
        readings: &[(&str, &str)],
        capital_allowed: bool,
        known_core: &dyn Fn(&str) -> bool,
        in_russian_lexicon: &dyn Fn(&str) -> bool,
        other_reading_known: &dyn Fn(&str) -> bool,
        written: &dyn Fn(&str) -> u64,
    ) -> Option<TypoJudgement> {
        if locale != TYPO_RUSSIAN_LOCALE {
            return None;
        }
        let lexicon = self.lexicon(locale)?;
        let length = pystr::len(word);
        if !(TYPO_SHORT_TRANSPOSITION_MIN_LETTERS..TYPO_MIN_LETTERS).contains(&length) {
            return None;
        }
        let lower = pystr::casefold(word);
        if !lower.chars().all(|c| lexicon.alphabet.contains(c))
            || pystr::slice(word, Some(1), None) != pystr::slice(&lower, Some(1), None)
        {
            return None;
        }
        let capital = lower != word;
        if capital && !capital_allowed {
            return None;
        }
        if known_core(word)
            || readings.iter().any(|(other, reading)| {
                self.lexicon(other).is_some_and(|other_lexicon| other_lexicon.occurs(&pystr::casefold(reading)))
                    || other_reading_known(reading)
            })
        {
            return None;
        }
        let typed_written = written_count(&lower, written);
        let chars: Vec<char> = lower.chars().collect();
        let mut best: Option<(String, Edit, u64)> = None;
        if typed_written <= TYPO_SHORT_TRANSPOSITION_MAX_TYPED_WRITTEN {
            let min_written = if length < TYPO_FOUR_LETTER_MIN_LETTERS {
                TYPO_SHORT_TRANSPOSITION_MIN_WRITTEN
            } else {
                TYPO_FOUR_LETTER_MIN_WRITTEN
            };
            for position in 0..chars.len() - 1 {
                if chars[position] == chars[position + 1] {
                    continue;
                }
                let edit = Edit { operation: Operation::Transposition, position, letter: None };
                let candidate = edit.apply(&lower);
                if !in_russian_lexicon(&candidate) {
                    continue;
                }
                if length >= TYPO_FOUR_LETTER_MIN_LETTERS
                    && lexicon.weight(&candidate).is_none_or(|weight| weight < TYPO_SHORT_FOUR_LETTER_SUB_MIN_WEIGHT)
                {
                    continue;
                }
                let count = written_count(&candidate, written);
                if count >= min_written
                    && (typed_written == 0 || count >= typed_written.saturating_mul(TYPO_SHORT_TRANSPOSITION_TYPED_RATIO))
                    && best.as_ref().is_none_or(|(_, _, prev)| count > *prev)
                {
                    best = Some((candidate, edit, count));
                }
            }
        }
        if best.is_none() && length == TYPO_FOUR_LETTER_MIN_LETTERS && !lexicon.occurs(&lower) {
            for position in 0..=chars.len() {
                for letter in lexicon.alphabet.chars() {
                    let edit = Edit { operation: Operation::Insertion, position, letter: Some(letter) };
                    let candidate = edit.apply(&lower);
                    if !in_russian_lexicon(&candidate)
                        || lexicon.weight(&candidate).is_none_or(|weight| weight < TYPO_SHORT_FOUR_LETTER_SUB_MIN_WEIGHT)
                    {
                        continue;
                    }
                    let count = written_count(&candidate, written);
                    if count >= TYPO_FOUR_LETTER_MIN_WRITTEN && best.as_ref().is_none_or(|(_, _, prev)| count > *prev) {
                        best = Some((candidate, edit, count));
                    }
                }
            }
        }
        let (candidate, edit, _) = best?;
        let rivals = self.written_candidates(&lower, locale, written);
        let evidence = written_evidence(&self.policy, &candidate, &rivals);
        if evidence.margin < ks_text::log(TYPO_SHORT_RIVAL_RATIO).expect("a positive ratio") {
            return None;
        }
        let cased = if capital {
            format!("{}{}", pystr::upper(pystr::slice(&candidate, None, Some(1))), pystr::slice(&candidate, Some(1), None))
        } else {
            candidate.clone()
        };
        let weight = lexicon.weight(&candidate).unwrap_or_else(|| {
            ks_text::py_round_to_int(evidence.count.to::<f64>().ln() * TYPO_COUNT_LOG_SCALE.to::<f64>()).expect("finite weight").to::<i64>()
        });
        Some(TypoJudgement {
            reason: Reason::Corrected,
            choice: Some(TypoChoice { word: cased, edit, weight, candidates: rivals.len(), margin: evidence.margin }),
            candidates: rivals.len(),
            written: Some(evidence),
        })
    }

    /// Judge whether a space between two Russian words was typed one letter too early (`ест ьвремя` -> `есть время`)
    /// or one letter too late (`естьв ремя` -> `есть время`).
    pub fn judge_shifted_space(
        &self,
        first: &str,
        second: &str,
        locale: &str,
        first_known: bool,
        second_known: bool,
        in_russian_lexicon: &dyn Fn(&str) -> bool,
        written: &dyn Fn(&str) -> u64,
    ) -> Option<ShiftedSpaceChoice> {
        if locale != TYPO_RUSSIAN_LOCALE {
            return None;
        }
        let lexicon = self.lexicon(locale)?;
        let first_lower = pystr::casefold(first);
        let second_lower = pystr::casefold(second);
        let first_len = pystr::len(first);
        let second_len = pystr::len(second);
        if first_len == 0
            || second_len == 0
            || second_lower != second
            || !first_lower.chars().all(|c| lexicon.alphabet.contains(c))
            || !second_lower.chars().all(|c| lexicon.alphabet.contains(c))
            || pystr::slice(first, Some(1), None) != pystr::slice(&first_lower, Some(1), None)
        {
            return None;
        }
        let first_capital = first_lower != first;
        let strong = |word: &str| {
            let len = pystr::len(word);
            in_russian_lexicon(word)
                && written_count(word, written) >= TYPO_SHIFTED_SPACE_WRITTEN_MIN_COUNT
                && (len < TYPO_FOUR_LETTER_MIN_LETTERS || lexicon.weight(word).is_some_and(|weight| weight >= TYPO_SHIFTED_SPACE_MIN_WEIGHT))
        };
        let first_chars: Vec<char> = first_lower.chars().collect();
        let second_chars: Vec<char> = second_lower.chars().collect();
        let right = if second_chars.len() > TYPO_SHIFTED_SPACE_MIN_WORD_LETTERS && !lexicon.occurs(&second_lower) && !second_known {
            let mut new_first = first_lower.clone();
            new_first.push(second_chars[0]);
            let new_second: String = second_chars[1..].iter().collect();
            (strong(&new_first) && strong(&new_second)).then_some((new_first, new_second))
        } else {
            None
        };
        let left = if first_chars.len() > TYPO_SHIFTED_SPACE_MIN_WORD_LETTERS
            && !lexicon.occurs(&first_lower)
            && !first_known
            && !in_russian_lexicon(&second_lower)
            && written_count(&second_lower, written) <= TYPO_SHIFTED_SPACE_RARE_WRITTEN_MAX
        {
            let new_first: String = first_chars[..first_chars.len() - 1].iter().collect();
            let mut new_second = String::with_capacity(second_lower.len() + 4);
            new_second.push(first_chars[first_chars.len() - 1]);
            new_second.push_str(&second_lower);
            (strong(&new_first) && strong(&new_second)).then_some((new_first, new_second))
        } else {
            None
        };
        let (direction, new_first, new_second) = match (right, left) {
            (Some((a, b)), None) => (ShiftDirection::Right, a, b),
            (None, Some((a, b))) => (ShiftDirection::Left, a, b),
            _ => return None,
        };
        let first_cased = if first_capital {
            format!("{}{}", pystr::upper(pystr::slice(&new_first, None, Some(1))), pystr::slice(&new_first, Some(1), None))
        } else {
            new_first
        };
        Some(ShiftedSpaceChoice { direction, first: first_cased, second: new_second })
    }
}

/// Which way the space moves in a shifted-space typo fix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftDirection {
    /// Space was typed one letter too early (`ест ьвремя` -> `есть время`): move space right.
    Right,
    /// Space was typed one letter too late (`естьв ремя` -> `есть время`): move space left.
    Left,
}

impl ShiftDirection {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ShiftDirection::Right => "shifted_space_right",
            ShiftDirection::Left => "shifted_space_left",
        }
    }
}

/// The corrected pair for a shifted-space typo (`ест ьвремя` -> `есть` + `время`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShiftedSpaceChoice {
    pub direction: ShiftDirection,
    pub first: String,
    pub second: String,
}

/// The section of the written list (`TermTables::term`) that counts the words of a locale's text, if it has one.
#[must_use]
pub fn written_section(locale: &str) -> Option<&'static str> {
    TYPO_WRITTEN_SECTIONS.iter().find(|entry| entry.0 == locale).map(|entry| entry.1)
}

/// How often the written list counts a lowercase form, spelt with `ё` or with `е`: written text stores the two apart
/// (`ещё`, `еще`), and either is the word.
fn written_count(form: &str, written: &dyn Fn(&str) -> u64) -> u64 {
    let plain = plain_spelling(form);
    written(form) + if plain == form { 0 } else { written(&plain) }
}

/// A form as it is printed with `е` for `ё`: the name of a word its two spellings share.
#[must_use]
pub fn plain_spelling(form: &str) -> String {
    form.chars().map(plain_letter).collect()
}

fn plain_letter(letter: char) -> char {
    if letter == YO { YE } else { letter }
}

/// One more slip that leads to a word, unless the same one is there: a letter left out is put back in its place once,
/// though it may be put back as `е` and as `ё`.
fn add_slip(slips: &mut Vec<Edit>, edit: Edit) {
    let as_plain = |edit: &Edit| Edit { letter: edit.letter.map(plain_letter), ..*edit };
    if !slips.iter().any(|slip| as_plain(slip) == as_plain(&edit)) {
        slips.push(edit);
    }
}

/// The candidates with a word's two spellings (`пойдет`, `пойдёт`) in one entry, its counts together: apart, neither was
/// clear of the other. The spelling with `е` comes first, as the letters are put back in the order of the alphabet, and
/// stays: printed text writes it for both.
fn one_entry_a_word(candidates: impl Iterator<Item = Candidate>) -> Vec<Candidate> {
    let mut words: IndexMap<String, Candidate> = IndexMap::new();
    for candidate in candidates {
        match words.entry(plain_spelling(&candidate.word)) {
            Entry::Vacant(place) => {
                place.insert(candidate);
            }
            Entry::Occupied(mut place) => {
                let (scale, word) = (TYPO_COUNT_LOG_SCALE.to::<f64>(), place.get_mut());
                let together = log_sum(&[word.weight.to::<f64>() / scale, candidate.weight.to::<f64>() / scale]) * scale;
                word.weight = ks_text::py_round_to_int(together).expect("a finite weight").to::<i64>();
                for edit in candidate.edits {
                    add_slip(&mut word.edits, edit);
                }
            }
        }
    }
    words.into_values().collect()
}

/// A `Corrected` judgement held to written text: the chosen word must be counted there `written_min_count` times or more
/// (`Unwritten` otherwise), and the same noisy channel over the words one slip away that written text counts (`rivals`)
/// must choose it, clear of the others by the posterior ratio (`Contested` otherwise). Any other judgement is returned as
/// it is. Two lists of different texts agree on a slip when its correction is plain; where films and written text choose
/// differently (`сьрока`: `сорока` or `строка`), or one of them sees a near tie, the word is the user's to fix.
#[must_use]
pub fn confirm_in_writing(policy: &TypoPolicy, judgement: TypoJudgement, rivals: &[WrittenCandidate]) -> TypoJudgement {
    let Some(choice) = judgement.choice.as_ref().filter(|_| judgement.reason == Reason::Corrected) else {
        return judgement;
    };
    let written = written_evidence(policy, &choice.word, rivals);
    let reason = if written.count < policy.written_min_count {
        Reason::Unwritten
    } else if written.margin < ks_text::log(policy.written_posterior_ratio).expect("a positive ratio") {
        Reason::Contested
    } else {
        Reason::Corrected
    };
    TypoJudgement { reason, written: Some(written), ..judgement }
}

/// What the written list says of `chosen` among the words one slip away it counts: the chosen word's count, and its
/// noisy-channel margin there under the slips of `policy`. A rival scored as high as the choice or higher makes the margin
/// zero or less, below any ratio above one; a choice written text does not count has no margin at all.
#[must_use]
pub fn written_evidence(policy: &TypoPolicy, chosen: &str, rivals: &[WrittenCandidate]) -> WrittenEvidence {
    let chosen = plain_spelling(&pystr::casefold(chosen));
    let Some(place) = rivals.iter().position(|rival| rival.word == chosen) else {
        return WrittenEvidence { count: 0, margin: f64::NEG_INFINITY };
    };
    let totals: Vec<f64> = rivals
        .iter()
        .map(|rival| {
            let slips: Vec<f64> = rival.edits.iter().map(|edit| policy.log_probability(edit.operation)).collect();
            rival.count.to::<f64>().ln() + log_sum(&slips)
        })
        .collect();
    let others: Vec<f64> = totals.iter().enumerate().filter(|(index, _)| *index != place).map(|(_, &total)| total).collect();
    WrittenEvidence { count: rivals[place].count, margin: if others.is_empty() { f64::INFINITY } else { totals[place] - log_sum(&others) } }
}

/// `TypoCorrector.decide` under any policy: the candidates do not depend on it, so the measurement tool scores one list under many.
#[must_use]
#[expect(clippy::float_cmp, reason = "the exact double is the meaning here, as it is in the Python this was checked against")]
pub fn decide_under(policy: &TypoPolicy, candidates: &[Candidate], capital: bool) -> TypoJudgement {
    if candidates.is_empty() {
        return TypoJudgement::bare(Reason::NoCandidate);
    }
    let totals: Vec<f64> = candidates
        .iter()
        .map(|candidate| {
            let slips: Vec<f64> = candidate.edits.iter().map(|edit| policy.log_probability(edit.operation)).collect();
            candidate.weight.to::<f64>() / TYPO_COUNT_LOG_SCALE.to::<f64>() + log_sum(&slips)
        })
        .collect();
    // `max(range(n), key=lambda index: (totals[index], candidates[index].word))`: the first of equal keys.
    let mut best = 0;
    for index in 1..candidates.len() {
        let better = totals[index] > totals[best] || (totals[index] == totals[best] && candidates[index].word > candidates[best].word);
        if better {
            best = index;
        }
    }
    let others: Vec<f64> = totals.iter().enumerate().filter(|(index, _)| *index != best).map(|(_, &total)| total).collect();
    let margin = if others.is_empty() { f64::INFINITY } else { totals[best] - log_sum(&others) };
    let chosen = &candidates[best];
    let edit = ks_text::max_by_key_first(chosen.edits.iter(), |edit| policy.log_probability(edit.operation)).copied().expect("a candidate has an edit");
    let word = if capital { format!("{}{}", pystr::upper(pystr::slice(&chosen.word, None, Some(1))), pystr::slice(&chosen.word, Some(1), None)) } else { chosen.word.clone() };
    let choice = TypoChoice { word, edit, weight: chosen.weight, candidates: candidates.len(), margin };
    let reason = if chosen.weight < policy.minimum_weight() {
        Reason::Rare
    } else if margin < ks_text::log(policy.posterior_ratio).expect("a positive ratio") {
        Reason::Ambiguous
    } else {
        Reason::Corrected
    };
    TypoJudgement { reason, choice: Some(choice), candidates: candidates.len(), written: None }
}

fn log_sum(values: &[f64]) -> f64 {
    let high = ks_text::max_first(values.iter().copied()).expect("values");
    high + py_sum(values.iter().map(|&value| (value - high).exp())).ln()
}

/// Whether a form, spelt with `ё` or `е`, is of the own vocabulary of a language's lexicon and not of the supplement: the
/// supplement holds what the subtitles count ten times, their slips too, and gives each of its words one synthetic count.
/// The words the model names itself (`locale_fallbacks`) have that count as well: `нужно`, `очень` and `когда` among them,
/// which for that were no words a slip could be undone into.
#[must_use]
pub fn in_own_vocabulary(lexicon: &WordTable, locale: &str, form: &str) -> bool {
    let synthetic = lexicon.max_value().unwrap_or(0).div_euclid(SYNTHETIC_FREQUENCY_DIVISOR).max(SYNTHETIC_FREQUENCY_FLOOR);
    [LanguageModel::normalize(form), LanguageModel::normalize(&plain_spelling(form))]
        .iter()
        .any(|spelling| lexicon.get(spelling).is_some_and(|count| count != synthetic) || locale_fallbacks(locale).contains(&spelling.as_str()))
}

/// Whether the engine knows the word it judges in the language of `locale` from anything but that language's counted list.
///
/// The Russian list has read the other lists of the program: it holds what they count and leaves out the slips they hold
/// (`ks-train typo-frequency`). Asked again, each of them would name its slips words, so of Russian only what counts no
/// texts is asked: the vocabulary of the language model (`own`), the identifiers, the code guard and the user's exclusions.
/// A word of another language is asked about everywhere (`known_elsewhere`).
pub fn known_word(
    text: &str, locale: &str, own: &WordTable, lexicons: &[&WordTable], terms: &TermTables, identifiers: Option<&IdentifierLexicon>,
    protected: &ProtectedTokens, excluded: &dyn Fn(&str) -> bool,
) -> bool {
    if locale == TYPO_RUSSIAN_LOCALE {
        in_own_vocabulary(own, locale, text) || known_in_core(text, &[], identifiers, protected, excluded)
    } else {
        known_elsewhere(text, lexicons, terms, identifiers, protected, excluded)
    }
}

/// Whether the engine knows a reading from its core lexicons (spelt with `ё` or `е`), the identifier index,
/// the code guard's protected tokens, or the user's exclusions — excluding raw web term tables that may hold typos.
pub fn known_in_core(
    text: &str, lexicons: &[&WordTable], identifiers: Option<&IdentifierLexicon>, protected: &ProtectedTokens,
    excluded: &dyn Fn(&str) -> bool,
) -> bool {
    let lower = pystr::casefold(text);
    let spellings = [LanguageModel::normalize(text), LanguageModel::normalize(&plain_spelling(text))];
    lexicons.iter().any(|lexicon| spellings.iter().any(|spelling| lexicon.contains(spelling)))
        || identifiers.is_some_and(|lexicon| lexicon.contains(text))
        || is_protected_token(text, protected)
        || excluded(&lower)
}

/// Whether the engine knows a reading from anything but the counted lists: a word of its lexicons (spelt with `ё` or `е`,
/// no spell checker), a word the term tables count in any alphabet, a name of the identifier index, a token the code guard
/// protects, or a word the user excluded.
pub fn known_elsewhere(
    text: &str, lexicons: &[&WordTable], terms: &TermTables, identifiers: Option<&IdentifierLexicon>, protected: &ProtectedTokens,
    excluded: &dyn Fn(&str) -> bool,
) -> bool {
    let lower = pystr::casefold(text);
    known_in_core(text, lexicons, identifiers, protected, excluded)
        || crate::context_model::TERM_ALPHABETS.iter().any(|alphabet| terms.term(alphabet).contains(&lower))
}

/// The last key press that typed each letter, by layout: the key a correction types for a letter not in the word.
///
/// Every press carries its character in every layout (KeyEvent.characters), so one press teaches a letter of each.
#[derive(Default)]
pub struct KeyTemplates {
    keys: HashMap<(i32, char), KeyEvent>,
}

impl KeyTemplates {
    #[must_use]
    pub fn new() -> Self {
        KeyTemplates::default()
    }

    pub fn observe(&mut self, event: &KeyEvent) {
        if !event.pressed || event.synthetic || event.control() || event.alt() || event.super_key() {
            return;
        }
        for (group, character) in event.characters.iter().enumerate() {
            let mut chars = character.chars();
            if let (Some(c), None) = (chars.next(), chars.next())
                && ucd::isalpha(c)
            {
                self.keys.insert((group.to::<i32>(), c), event.clone());
            }
        }
    }

    /// A press of the key that types `character` in `group`, as if typed in `typed_group` like the word's keys.
    #[must_use]
    pub fn key(&self, group: i32, character: char, typed_group: i32) -> Option<KeyEvent> {
        let template = self.keys.get(&(group, character))?;
        let mut key = template.clone();
        key.pressed = true;
        key.group = typed_group;
        key.character = template.character_for(typed_group).to_string();
        key.synthetic = false;
        key.deferred = false;
        key.foreign = false;
        // The template was pressed in whatever window it was last seen in; this key is typed where the word is.
        key.window = 0;
        Some(key)
    }
}

/// The keys that type `choice.word` in `group`, from the keys typed: each letter the user typed is reused as it was pressed
/// when it still types the right letter (case included), and any other letter takes a template; None when a letter has
/// none.
#[must_use]
pub fn corrected_keys(typed: &[KeyEvent], group: i32, choice: &TypoChoice, templates: &KeyTemplates) -> Option<Vec<KeyEvent>> {
    let mut keys = Vec::new();
    let typed_group = typed.first().map_or(group, |first| first.group);
    let sources = choice.edit.sources(typed.len());
    let wanted: Vec<char> = choice.word.chars().collect();
    assert_eq!(wanted.len(), sources.len(), "zip() argument 2 is shorter than argument 1");
    for (wanted, source) in wanted.into_iter().zip(sources) {
        if let Some(source) = source
            && typed[source].character_for(group) == wanted.to_string()
        {
            keys.push(typed[source].clone());
            continue;
        }
        keys.push(templates.key(group, wanted, typed_group)?);
    }
    Some(keys)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn code_buf_and_bit_packing_edges() {
        let mut buf = CodeBuf::new();
        for i in 0..=TYPO_STACK_CAP {
            buf.push((i % 200).to::<u8>());
        }
        buf.push(7);
        assert_eq!(buf.as_slice().len(), TYPO_STACK_CAP + 2);
        // PackedWeights 0-span, 7-bit, and full 8-bit paths + BitWriter/BitReader varint lengths.
        let flat = PackedWeights::pack(&[5, 5, 5]);
        assert_eq!((flat.get(0), flat.get(2)), (5, 5));
        let full = PackedWeights::pack(&[0, 255]);
        assert_eq!((full.get(0), full.get(1)), (0, 255));
        let mut w = BitWriter::new(16);
        w.write_len(200, TYPO_HEAD_LEN_BITS, TYPO_HEAD_LEN_ESCAPE);
        w.write_len(300, TYPO_DELTA_BITS, TYPO_DELTA_ESCAPE);
        let data = w.finish();
        let mut r = BitReader::at_byte(&data, 0);
        assert_eq!(r.read_len(TYPO_HEAD_LEN_BITS, TYPO_HEAD_LEN_ESCAPE), 200);
        assert_eq!(r.read_len(TYPO_DELTA_BITS, TYPO_DELTA_ESCAPE), 300);
        // Out-of-range alphabet code in PackedFormsBuilder::push_bytes.
        let mut bad_builder = PackedFormsBuilder::new(4, 3, 1);
        assert!(bad_builder.push_bytes(&[4]).is_err());
        // Valid small TypoLexicon (block head "abc") queried with shorter prefix "ab" (`lcp < coded.len()` false),
        // plus corrupted weights zlib, corrupted forms zlib, and truncated forms zlib streams in TypoLexicon::load.
        let alpha = TYPO_ALPHABETS.iter().find(|e| e.0 == "en_US").unwrap().1;
        let make_blob = |forms_z: &[u8], weights_z: &[u8]| {
            let mut payload = Vec::new();
            payload.extend_from_slice(forms_z);
            payload.extend_from_slice(weights_z);
            payload.push(0);
            let digest: String = Sha256::digest(&payload).iter().map(|b| format!("{b:02x}")).collect();
            let header = serde_json::json!({
                "schema_version": TYPO_FREQUENCY_SCHEMA_VERSION,
                "locale": "en_US",
                "alphabet": alpha,
                "count_log_scale": TYPO_COUNT_LOG_SCALE,
                "payload_sha256": digest,
                "sections": { "forms": forms_z.len(), "weights": weights_z.len(), "seen": 1 },
                "seen": { "bits": 8, "hashes": 1 },
            });
            let mut blob = header.to_string().into_bytes();
            blob.push(b'\n');
            blob.extend_from_slice(&payload);
            blob
        };
        let good_z = miniz_oxide::deflate::compress_to_vec_zlib(&[1, 2, 3, 0, 1, 2, 3, 4, 0], 6);
        let good_w = miniz_oxide::deflate::compress_to_vec_zlib(&[10_u8, 20], 6);
        let path = std::env::temp_dir().join(format!("ks-typo-cov-{}.bin", std::process::id()));
        std::fs::write(&path, make_blob(&good_z, &good_w)).unwrap();
        let lex = TypoLexicon::load(&path, "en_US").unwrap();
        assert_eq!(lex.weight("ab"), None);
        assert_eq!(lex.weight("abc"), Some(10));
        for (forms_z, weights_z) in [
            (good_z.as_slice(), b"not-zlib".as_slice()),
            (b"not-zlib".as_slice(), good_w.as_slice()),
            (&good_z[..2], good_w.as_slice()),
        ] {
            std::fs::write(&path, make_blob(forms_z, weights_z)).unwrap();
            assert!(TypoLexicon::load(&path, "en_US").is_err());
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn short_russian_and_shifted_space_judgements() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources");
        let corrector = TypoCorrector::packaged(&dir, &["en_US", "ru_RU"]).expect("packaged typo lexicons");
        let tables = TermTables::load(&dir.join("models")).expect("term tables");
        let ru_words: std::collections::HashSet<&str> = [
            "не", "что", "если", "меня", "было", "надо", "ты", "вы", "будут", "тогда", "есть", "время", "ест",
            "уже", "лучше", "знаю", "ил", "ан", "ряд", "кода",
        ]
        .into_iter()
        .collect();
        let in_ru = |form: &str| ru_words.contains(form);
        let written = |form: &str| tables.term("russian").count(form);
        let other_known = |reading: &str| {
            let lower = pystr::casefold(reading);
            tables.term("english").count(&lower) > 0 || tables.term("latin").count(&lower) >= crate::constants::TYPO_SHORT_OTHER_LATIN_MIN_COUNT
        };
        // Short transpositions: 2-4 letters.
        let hit = corrector
            .judge_short_russian("ен", "ru_RU", &[("en_US", "ty")], false, &in_ru, &in_ru, &other_known, &written)
            .expect("ен -> не");
        assert_eq!(hit.choice.as_ref().map(|c| c.word.as_str()), Some("не"));
        let cap_hit = corrector
            .judge_short_russian("Ен", "ru_RU", &[("en_US", "Ty")], true, &in_ru, &in_ru, &other_known, &written)
            .expect("Ен -> Не at sentence start");
        assert_eq!(cap_hit.choice.as_ref().map(|c| c.word.as_str()), Some("Не"));
        assert!(corrector.judge_short_russian("Ен", "ru_RU", &[("en_US", "Ty")], false, &in_ru, &in_ru, &other_known, &written).is_none());
        assert_eq!(
            corrector
                .judge_short_russian("тчо", "ru_RU", &[("en_US", "nxj")], false, &in_ru, &in_ru, &other_known, &written)
                .and_then(|j| j.choice.map(|c| c.word)),
            Some("что".to_owned()),
        );
        assert_eq!(
            corrector
                .judge_short_russian("елси", "ru_RU", &[("en_US", "tkcb")], false, &in_ru, &in_ru, &other_known, &written)
                .and_then(|j| j.choice.map(|c| c.word)),
            Some("если".to_owned()),
        );
        // 4-letter single insertion.
        assert_eq!(
            corrector
                .judge_short_russian("бдут", "ru_RU", &[("en_US", ",len")], false, &in_ru, &in_ru, &other_known, &written)
                .and_then(|j| j.choice.map(|c| c.word)),
            Some("будут".to_owned()),
        );
        // Guards: non-Russian, too short/long, non-alphabet/inner capital, known word, other reading (sd/English), slang, rare target.
        assert!(corrector.lexicon("ru_RU").unwrap().size() > 0);
        assert!(corrector.judge_short_russian("ен", "en_US", &[], false, &in_ru, &in_ru, &other_known, &written).is_none());
        assert!(corrector.judge_short_russian("е", "ru_RU", &[], false, &in_ru, &in_ru, &other_known, &written).is_none());
        assert!(corrector.judge_short_russian("ab", "ru_RU", &[], false, &in_ru, &in_ru, &other_known, &written).is_none());
        assert!(corrector.judge_short_russian("еН", "ru_RU", &[], true, &in_ru, &in_ru, &other_known, &written).is_none());
        assert!(corrector.judge_short_russian("ил", "ru_RU", &[], false, &in_ru, &in_ru, &other_known, &written).is_none());
        assert!(corrector.judge_short_russian("ыв", "ru_RU", &[("en_US", "sd")], false, &in_ru, &in_ru, &other_known, &written).is_none());
        assert!(corrector.judge_short_russian("ешьу", "ru_RU", &[("en_US", "time")], false, &in_ru, &in_ru, &|_| false, &written).is_none());
        assert!(corrector.judge_short_russian("чот", "ru_RU", &[], false, &in_ru, &in_ru, &other_known, &written).is_none());
        assert!(corrector.judge_short_russian("ярд", "ru_RU", &[], false, &in_ru, &in_ru, &other_known, &written).is_none());
        assert!(corrector.judge_short_russian("окда", "ru_RU", &[], false, &in_ru, &in_ru, &other_known, &written).is_none());
        assert!(corrector.judge_short_russian("особ", "ru_RU", &[], false, &in_ru, &in_ru, &other_known, &written).is_none());
        // Typed-to-candidate ratio guard when typed_written > 0, and 4-letter form already present in subtitle lexicon.
        let low_ratio_written = |form: &str| match form {
            "ен" => 10,
            "не" => 50_000,
            _ => written(form),
        };
        assert!(corrector.judge_short_russian("ен", "ru_RU", &[], false, &in_ru, &in_ru, &other_known, &low_ratio_written).is_none());
        assert!(corrector.judge_short_russian("мама", "ru_RU", &[], false, &|_| false, &in_ru, &other_known, &|_| 0).is_none());
        assert!(corrector.judge_short_russian("бдут", "ru_RU", &[], false, &|_| false, &in_ru, &other_known, &|_| 1).is_none());
        // 4-letter insertion: competing candidates (below threshold, higher, lower) and a low-weight candidate skipped.
        let multi_insert_in_ru = |form: &str| in_ru(form) || matches!(form, "слава" | "слова");
        let prefer_first = |form: &str| match form {
            "слва" => 0,
            "слава" => 1_000_000,
            "слова" => 10_000,
            _ => written(form),
        };
        assert_eq!(
            corrector
                .judge_short_russian("слва", "ru_RU", &[], false, &|_| false, &multi_insert_in_ru, &|_| false, &prefer_first)
                .and_then(|j| j.choice.map(|c| c.word)),
            Some("слава".to_owned()),
        );
        let skip_low = |form: &str| match form {
            "слва" => 0,
            "слава" => 1,
            "слова" => 1_000_000,
            _ => written(form),
        };
        assert_eq!(
            corrector
                .judge_short_russian("слва", "ru_RU", &[], false, &|_| false, &multi_insert_in_ru, &|_| false, &skip_low)
                .and_then(|j| j.choice.map(|c| c.word)),
            Some("слова".to_owned()),
        );
        let low_weight_in_ru = |form: &str| form == "бдута" || in_ru(form);
        let _ = corrector.judge_short_russian("бдут", "ru_RU", &[], false, &|_| false, &low_weight_in_ru, &|_| false, &written);

        // Shifted-space judgements: early space (Right) and late space (Left).
        assert_eq!(
            corrector.judge_shifted_space("ест", "ьвремя", "ru_RU", true, false, &in_ru, &written),
            Some(ShiftedSpaceChoice { direction: ShiftDirection::Right, first: "есть".to_owned(), second: "время".to_owned() }),
        );
        assert_eq!(
            corrector.judge_shifted_space("Ест", "ьвремя", "ru_RU", true, false, &in_ru, &written),
            Some(ShiftedSpaceChoice { direction: ShiftDirection::Right, first: "Есть".to_owned(), second: "время".to_owned() }),
        );
        assert_eq!(
            corrector.judge_shifted_space("естьв", "ремя", "ru_RU", false, false, &in_ru, &written),
            Some(ShiftedSpaceChoice { direction: ShiftDirection::Left, first: "есть".to_owned(), second: "время".to_owned() }),
        );
        assert_eq!(ShiftDirection::Right.as_str(), "shifted_space_right");
        assert_eq!(ShiftDirection::Left.as_str(), "shifted_space_left");
        // Guards: non-Russian, capitalized/empty/non-Russian words, inner capital, short shifted word, known/written second on Left.
        assert!(corrector.judge_shifted_space("ест", "ьвремя", "en_US", true, false, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("ест", "Ьвремя", "ru_RU", true, false, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("есть", "время", "ru_RU", true, true, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("", "ьвремя", "ru_RU", false, false, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("ест", "", "ru_RU", false, false, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("abc", "ьвремя", "ru_RU", false, false, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("ест", "abc", "ru_RU", false, false, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("еСт", "ьвремя", "ru_RU", false, false, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("и", "время", "ru_RU", false, false, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("дв", "я", "ru_RU", false, false, &in_ru, &written).is_none());
        assert!(corrector.judge_shifted_space("естьв", "время", "ru_RU", false, false, &in_ru, &written).is_none());
        let high_second_written = |form: &str| if form == "ремя" { 100 } else { written(form) };
        assert!(corrector.judge_shifted_space("естьв", "ремя", "ru_RU", false, false, &in_ru, &high_second_written).is_none());
    }
}
