//! Small local, learned contextual action policy, separate from Layout Intent.
//!
//! The model is a four-class sparse softmax classifier. It receives the recent sentence, application/field evidence and
//! the existing detector's lexical evidence. The context action trainer produces feature3 weights, the one schema this
//! port reads (the Python still loads the context-v1 schemas 2, 5, 6 and 7 of old artifacts; no such artifact is
//! shipped, and `extract_context_features` is not ported). Probabilities are corpus scores, not a promise of
//! real-world correctness. Hard safety/explicit user intent live in the engine.
//!
//! `context_action_features` imports `ContextEvidence` and `term_bucket` from here and this module imports its
//! extractor; in Rust both are modules of one crate, so the cycle is only two `use` lines.

use ks_cast::To as _;
use crate::constants::{
    ACTION_FEATURE_CHARACTER_TEXT_FIELD_INDEX, ALNUM_FEATURE_PREFIX, BOUNDARY_MISSING_LETTERS, CLIPPED_FEATURE_PREFIX, COMMON_FEATURE_PREFIX, CONTEXT_ACTION_FEATURE_VERSION,
    CONTEXT_DOUBTFUL_KEEP_PROBABILITY, CONTEXT_SECOND_LOOK_DOUBTED_CONVERSION, CONTEXT_TERM_FREQUENCY_BUCKET_BOUNDS, CONTEXT_TYPO_MIN_CHARACTERS,
    TAKE_BACK_CAPITALS_DOUBT, CYRLETTER_FEATURE_PREFIX, DIGIT_DOT_FEATURE_PREFIX, DIGIT_KEYS_FEATURE_PREFIX, KEYS_FEATURE_PREFIX, LATIN_KEYS_FEATURE_PREFIX, LATIN_KEYS_FEW_LETTERS, FEW_KEYS_FEATURE_PREFIX, LONE_KEYS_FEATURE_PREFIX, REPLY_FEATURE_PREFIX, SECOND_FEATURE_PREFIX, SLIP_BACK_FEATURE_PREFIX, SIGN_KEY_FEATURE_PREFIX, SIGN_TAIL_FEATURE_PREFIX, SERIAL_FEATURE_PREFIX, KEPT_FEATURE_PREFIX, LETTER_FEATURE_PREFIX, TAKE_BACK_FEATURE_PREFIX, WHOLE_FEATURE_PREFIX, MAX_CONTEXT_ACTION_MODEL_BYTES,
    MAX_CONTEXT_ACTION_MODEL_FEATURES, MAX_CONTEXT_ALNUM_FREQUENCY_BYTES, MAX_CONTEXT_CAPITALS_FREQUENCY_BYTES,
    MAX_CONTEXT_FEATURE_NAME_CHARACTERS, MAX_CONTEXT_MODEL_BYTES, MAX_CONTEXT_MODEL_VERSION_CHARACTERS, MAX_CONTEXT_SHORT_FREQUENCY_BYTES,
    MAX_CONTEXT_RECENT_TERMS_BYTES, MAX_CONTEXT_TERM_FREQUENCY_BYTES, MAX_CONTEXT_WEIGHT_MAGNITUDE, MAX_DOUBLE_CAPITALS_FREQUENCY_BYTES, MIN_CONTEXT_CONVERSION_THRESHOLD, RESUME_FEATURE_PREFIX,
    SHORT_FEATURE_PREFIX, UPPER_FEATURE_PREFIX, UPPER_RUSSIAN_FEATURE_PREFIX, VARIABLE_FEATURE_PREFIX,
};
use crate::context_action_features::{extract_action_features_for, own_class_among, FeatureError, FittedHeads, OwnClasses, last_class, letter_question, letter_question_legacy, resume_question_for, second_question, learned_both_ways, slip_back_question, take_back_question, turns, typed_reading_is_held, whole_question, FeatureMap};
use crate::context_policy::reads_as_a_word;
use crate::feature_arena::FeatureArena;
use crate::flat_table::{load_artifact, load_term_frequency, CountTable, CountTables, WeightSpec, WeightTable, ACTION_COUNT};
use ks_lang::intent_model::CorrectionTrigger;
use ks_lang::packaged::{packaged, write_table};
use ks_lang::tables::{WordList, WordTable};
use ks_lang::{py_sum, LanguageModel, LoadError, WordScore};
use ks_stored::stored;
use ks_text::{pystr, ucd};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub use crate::input_context::FieldContext;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextAction {
    Keep,
    Convert,
    Wait,
    Suggest,
}

/// `ACTIONS`: the order of the four weights of a feature.
pub const ACTIONS: [ContextAction; ACTION_COUNT] = [ContextAction::Keep, ContextAction::Convert, ContextAction::Wait, ContextAction::Suggest];

impl ContextAction {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ContextAction::Keep => "keep",
            ContextAction::Convert => "convert",
            ContextAction::Wait => "wait",
            ContextAction::Suggest => "suggest",
        }
    }
}

/// Where the text after the word came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterOrigin {
    None,
    Field,
    PlannedNextConversion,
    KeptNextWord,
}

impl AfterOrigin {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            AfterOrigin::None => "none",
            AfterOrigin::Field => "field",
            AfterOrigin::PlannedNextConversion => "planned_next_conversion",
            AfterOrigin::KeptNextWord => "kept_next_word",
        }
    }
}

/// How the text before a word was given: as the field holds it, or ending in the other reading of a waiting word the
/// engine asks the next word after (`engine.decide_after_waiting_word)`: a hypothesis, not text that was typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeforeOrigin {
    Field,
    PlannedPreviousReading,
}

impl BeforeOrigin {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            BeforeOrigin::Field => "field",
            BeforeOrigin::PlannedPreviousReading => "planned_previous_reading",
        }
    }
}

/// Characters that mark a path, an address or an identifier inside a token.
pub const TECHNICAL_MARKS: &str = "_/@\\=<>";
/// Signs stripped off both ends of a token before its frequency is looked up, as when it was counted.
pub const TERM_EDGE_SIGNS: &str = ".,!?:;\"'()[]{}<>«»-";
/// The file names of the three count tables, in the `models` folder.
pub const TERM_FREQUENCY_FILE: &str = "context-term-frequency.json";
/// The names of programs and things that came into use after the text `TERM_FREQUENCY_FILE` counts was written (`vllm`, `chatgpt`), in the
/// `models` folder. They stand in a file of their own: the lists of the word-start model (`PrefixTerms`) are made without them, for that model
/// is fitted to the old table and, fitted again with them, switched words of both languages later.
pub const RECENT_TERMS_FILE: &str = "context-recent-terms.json";
pub const ALNUM_FREQUENCY_FILE: &str = "context-alnum-frequency.json";
pub const SHORT_FREQUENCY_FILE: &str = "context-short-frequency.json";
/// The table of tokens spelled in capitals the upper-case head reads, in the `models` folder.
pub const CAPITALS_FREQUENCY_FILE: &str = "context-capitals-frequency.json";
/// The table of words Russian text writes with two capitals at their start on purpose (`ВКонтакте`), in the `models`
/// folder: the engine keeps such a word as typed where it fixes Shift held one letter too long. The context model does
/// not read it.
pub const DOUBLE_CAPITALS_FREQUENCY_FILE: &str = "double-capitals-frequency.json";
pub const ARTIFACT_FILE: &str = "context_policy_v1.json";
/// The schema of the frozen baseline model the sealed tests compare a candidate with.
pub const BASELINE_FEATURE_VERSION: i64 = 2;
pub const TERM_ALPHABETS: [&str; 4] = ["cyrillic", "english", "latin", "russian"];
/// The sections of the letters-and-digits table that count patterns (`alnum_pattern`) of tokens in Russian letters and in
/// Latin ones, next to the sections that count whole tokens.
pub const ALNUM_CYRILLIC_PATTERNS: &str = "cyrillic_pattern";
pub const ALNUM_LATIN_PATTERNS: &str = "latin_pattern";
/// The sections that count the same in general Russian text (news, web and encyclopedia sentences), whose tokens the text
/// about programs of the sections above hardly writes: `пс5` and `20кг`, and `ps5` there too. A token is counted there as
/// `general_token` writes it. The head reads them (`alnum_evidence`), and whether it is asked does not depend on them.
pub const ALNUM_GENERAL_CYRILLIC: &str = "general_cyrillic";
pub const ALNUM_GENERAL_CYRILLIC_PATTERNS: &str = "general_cyrillic_pattern";
pub const ALNUM_GENERAL_LATIN: &str = "general_latin";
pub const ALNUM_GENERAL_LATIN_PATTERNS: &str = "general_latin_pattern";
/// The sections that count the names and the units general text writes apart from their number (`Ту-144`, `кв. 17`, `172 см`,
/// `GTX 1050`): the letters with one `ALNUM_PATTERN_DIGIT` after a name (`ту#`) or before a unit (`#см`). A chat writes them
/// joined, where the other sections hardly count them.
pub const ALNUM_APART_CYRILLIC: &str = "apart_cyrillic";
pub const ALNUM_APART_LATIN: &str = "apart_latin";
/// The sections that count the tokens whose parts a hyphen or a slash joins (`serial_pattern`: `с-#` for `С-300`, `#-й` for
/// `47-й`, `км/ч`, `utf-#`) in general text and in text about programs together, and beside the patterns the tokens
/// themselves where both alphabets write the pattern (`f-16`, whose keys are those of `а-16`).
pub const ALNUM_SERIAL_CYRILLIC: &str = "serial_cyrillic";
pub const ALNUM_SERIAL_LATIN: &str = "serial_latin";
pub const ALNUM_ALPHABETS: [&str; 12] = [
    ALNUM_APART_CYRILLIC, ALNUM_APART_LATIN, "cyrillic", ALNUM_CYRILLIC_PATTERNS, ALNUM_GENERAL_CYRILLIC, ALNUM_GENERAL_CYRILLIC_PATTERNS, ALNUM_GENERAL_LATIN,
    ALNUM_GENERAL_LATIN_PATTERNS, "latin", ALNUM_LATIN_PATTERNS, ALNUM_SERIAL_CYRILLIC, ALNUM_SERIAL_LATIN,
];
/// The section of the short-token table that counts the words of two or three letters, Cyrillic or Latin, right after a
/// word of Cyrillic letters on a line of Russian technical text: the common-reading head reads it. The short-token head
/// reads `cyrillic`.
pub const SHORT_AFTER_CYRILLIC: &str = "after_cyrillic";
/// The sections that count apart, of the words of two or three Russian letters that `cyrillic` counts in any spelling, those
/// written in small letters and those with a capital at their start: `шт` 498 times and 2, `уфе` 4 and 1 664, `дшв` never,
/// which text writes in capitals alone. The head of clipped words reads them.
pub const SHORT_SMALL: &str = "small_cyrillic";
pub const SHORT_TITLE: &str = "title_cyrillic";
/// The section that says of a Russian word how many of a thousand words right after it are Latin ones in Russian technical
/// text, where they are far more or far fewer than after any word (65): 231 after `запусти`, 16 after `пять`. The head of
/// clipped words reads it.
pub const SHORT_LATIN_FOLLOWS: &str = "latin_follows";
/// How often a word of up to `WHOLE_MOST_LETTERS` letters is a line of film subtitles by itself, or opens one before a sign, in Russian and in English.
pub const ALONE_CYRILLIC: &str = "alone_cyrillic";
pub const ALONE_LATIN: &str = "alone_latin";
pub const SHORT_ALPHABETS: [&str; 7] = [SHORT_AFTER_CYRILLIC, ALONE_CYRILLIC, ALONE_LATIN, "cyrillic", SHORT_LATIN_FOLLOWS, SHORT_SMALL, SHORT_TITLE];

#[derive(Clone, Debug, PartialEq)]
pub struct ContextEvidence {
    pub original: String,
    pub alternative: String,
    pub source_group: i64,
    pub field: FieldContext,
    pub trigger: String,
    pub baseline_convert: bool,
    pub source_known: bool,
    pub target_known: bool,
    pub score_delta: f64,
    pub source_score: Option<WordScore>,
    pub target_score: Option<WordScore>,
    pub model_probability: Option<f64>,
    pub model_threshold: Option<f64>,
    pub literal_tail: String,
    pub ortho_score: Option<f64>,
    pub ortho_threshold: Option<f64>,
    /// The orthotactic model's log-probability a key of the reading its total judged (`OrthoScore::reading`, the end of
    /// the word counted as a key, as the model's plausibility feature counts it): in the channel of the layout the token
    /// was typed in, and in the other layout's channel. A word no lexicon knows in either reading is told apart by them
    /// as a person tells it by its letters (the feel head).
    pub ortho_typed_mean: Option<f64>,
    pub ortho_other_mean: Option<f64>,
    pub boundary_text: String,
    pub after_origin: AfterOrigin,
    pub before_origin: BeforeOrigin,
    pub source_identifier: bool,
    pub target_identifier: bool,
    /// Whether the token as typed is a Latin word one edit from an identifier of the index and no identifier itself
    /// (`one_edit_from_identifier`): a command mistyped, which stays as typed.
    pub source_near_identifier: bool,
    /// Whether the reading is no word itself but one typo away from one (`one_typo_from_word`).
    pub source_typo: bool,
    pub target_typo: bool,
    /// How often what was typed with the Russian layout on (`typed_letters`) is written as a slip of a Russian word (`slip_weight`), told of the
    /// tokens the head that takes conversions back is asked about.
    pub slip_weight: Option<f64>,
    /// Whether the reading is a word that opens sentences of its language (`short_words.opens_sentences`).
    pub source_opening: bool,
    pub target_opening: bool,
    /// Whether letters were typed into the middle of a word whose other letters are all in the other layout
    /// (`engine.decide_inside_word)`: the question is then what the whole word is.
    pub inside: bool,
    /// Whether the word was converted already and is asked about again because the next word went the other way
    /// (`EngineCore.revert_with_next_word`). Of the features only the letters-and-digits head's read it (`alnum_evidence`);
    /// it also marks the question for the capture of mixed typing, whose rows of such questions are framed as the trainer
    /// frames a revisit.
    pub revisit: bool,
    /// The other reading is what the keys of the word were typed as: the program itself put it into the layout it stands in before it ended
    /// (an early switch, or a pause after its first letters), and a conversion only gives it back. No capture holds such a question.
    pub returns: bool,
    /// The caret was put where the word began (a click, another window), so the word before it was not typed just now, and the layout may be the one
    /// the last window left.
    pub placed: bool,
    /// A training frame whose token reads as uncounted in every term table, as a term no table holds does at serving
    /// (`context_action_features.own_bucket`); never set outside training.
    pub term_counts_dropped: bool,
}

impl ContextEvidence {
    /// The evidence with its defaults (`ContextEvidence(original, alternative, source_group, field)`).
    #[must_use]
    pub fn new(original: &str, alternative: &str, source_group: i64, field: FieldContext) -> Self {
        ContextEvidence {
            original: original.to_string(),
            alternative: alternative.to_string(),
            source_group,
            field,
            trigger: "space".to_string(),
            baseline_convert: false,
            source_known: false,
            target_known: false,
            score_delta: 0.0,
            source_score: None,
            target_score: None,
            model_probability: None,
            model_threshold: None,
            literal_tail: String::new(),
            ortho_score: None,
            ortho_threshold: None,
            ortho_typed_mean: None,
            ortho_other_mean: None,
            boundary_text: String::new(),
            after_origin: AfterOrigin::None,
            before_origin: BeforeOrigin::Field,
            source_identifier: false,
            target_identifier: false,
            source_near_identifier: false,
            source_typo: false,
            target_typo: false,
            slip_weight: None,
            source_opening: false,
            target_opening: false,
            inside: false,
            revisit: false,
            returns: false,
            placed: false,
            term_counts_dropped: false,
        }
        .finished()
    }

    /// The token as typed with the letters of the tail right after it: the key of `ё` types a sign with the English layout on, so `ещёё` is asked
    /// about as `ещ` with the tail `ёё`.
    #[must_use]
    pub fn typed_letters(&self) -> String {
        self.original.chars().chain(self.literal_tail.chars().take_while(|&character| ucd::isalpha(character))).collect()
    }

    /// `__post_init__`: replacing literal field contents must not retain a stale empty flag. A planned conversion is
    /// explicit and remains subject to validation. Call it again after changing `field` or `after_origin`.
    #[must_use]
    pub fn finished(mut self) -> Self {
        if matches!(self.after_origin, AfterOrigin::None | AfterOrigin::Field) {
            self.after_origin = if self.field.after.is_empty() { AfterOrigin::None } else { AfterOrigin::Field };
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContextPrediction {
    pub action: ContextAction,
    pub probability: f64,
    pub probabilities: [f64; ACTION_COUNT],
    pub model_version: String,
    pub supported: bool,
    /// Whether the rest of the model leaned to the other layout and the head of clipped words did not confirm it, or the second
    /// look leaned to the keys as typed: the token stays so, whatever the detector and the orthotactic model say of its keys.
    pub doubted: bool,
    /// Whether it is the head of the keys of a Latin name that converts the token: the policy's rule on a reading that is no word
    /// yields to it (`ContextPolicy::spelling_a_word`).
    pub latin_name: bool,
    /// Whether the word stays because the head that takes conversions back is sure it was meant as typed (`ContextModel::answered`): no curated rule for short words
    /// speaks over that.
    pub taken_back: bool,
}

#[must_use]
pub fn normalized(text: &str) -> String {
    ks_text::normalize::nfc(&pystr::casefold(text))
}

/// A reading that is no word of the lexicon but one typo away from one.
///
/// One letter extra, missing or wrong, or two neighbours swapped: `фпривет` is `привет` with a stray key in front. Only
/// the frequency lexicon is read, as for the boundary model's misspellings, so the check costs dictionary lookups and
/// no spell checker calls. Short readings are not checked: almost every short string has a neighbour in a lexicon this
/// large.
#[must_use]
pub fn one_typo_from_word(text: &str, model: &LanguageModel) -> bool {
    let word = LanguageModel::normalize(text);
    if pystr::len(&word) < CONTEXT_TYPO_MIN_CHARACTERS || word != pystr::casefold(text) || !pystr::isalpha(&word) || model.frequencies.get_or_zero(&word) != 0 {
        return false;
    }
    let letters = BOUNDARY_MISSING_LETTERS.iter().find(|entry| entry.0 == model.locale).map_or("", |entry| entry.1);
    let mut bounds: Vec<(usize, char)> = word.char_indices().collect();
    let count = bounds.len();
    bounds.push((word.len(), '\0'));
    let mut candidate = String::with_capacity(word.len() + 4);
    let words = model.frequencies.words();
    let mut insert_limit = bounds.len();
    for index in 0..count {
        let (start, current) = bounds[index];
        let next = bounds[index + 1].0;
        let head = word.get(..start).unwrap_or_default();
        // Every deletion, transposition, substitution, and insertion at or past `index` starts with `head`; if no
        // lexicon word starts with `head`, none of them can match.
        if index > 0 && !words.has_prefix(head) {
            insert_limit = index;
            break;
        }
        let tail = word.get(next..).unwrap_or_default();
        candidate.clear();
        candidate.push_str(head);
        candidate.push_str(tail);
        if model.frequencies.get_or_zero(&candidate) != 0 {
            return true;
        }
        if index + 1 < count {
            let first = bounds[index + 1].1;
            let after_swap = bounds[index + 2].0;
            candidate.clear();
            candidate.push_str(head);
            candidate.push(first);
            candidate.push(current);
            candidate.push_str(word.get(after_swap..).unwrap_or_default());
            if model.frequencies.get_or_zero(&candidate) != 0 {
                return true;
            }
        }
        for letter in letters.chars() {
            if letter != current {
                candidate.clear();
                candidate.push_str(head);
                candidate.push(letter);
                candidate.push_str(tail);
                if model.frequencies.get_or_zero(&candidate) != 0 {
                    return true;
                }
            }
        }
    }
    for &(split, _) in &bounds[..insert_limit] {
        let head = word.get(..split).unwrap_or_default();
        if split == word.len() && !words.has_prefix(head) {
            break;
        }
        let tail = word.get(split..).unwrap_or_default();
        for letter in letters.chars() {
            candidate.clear();
            candidate.push_str(head);
            candidate.push(letter);
            candidate.push_str(tail);
            if model.frequencies.get_or_zero(&candidate) != 0 {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------- the count tables

/// The endings (or beginnings) of two and three letters of the words of Russian prose, with how many words have each.
fn affix_counts(table: &CountTable, ending: bool) -> CountTable {
    let mut counts: HashMap<String, u32> = HashMap::new();
    // Built on the first word that asks, which then waited for it: a text for every affix of every word was half a
    // million allocations. An affix is copied once, when it is first met; the letters' places reuse one buffer.
    let mut chars: Vec<(usize, char)> = Vec::new();
    table.for_each(|word, _| {
        chars.clear();
        chars.extend(word.char_indices());
        for size in crate::constants::TERM_HEAD_ENDING_LETTERS {
            if chars.len() > *size {
                let affix = if ending { word.get(chars[chars.len() - size].0..).unwrap_or_default() } else { word.get(..chars[*size].0).unwrap_or_default() };
                match counts.get_mut(affix) {
                    Some(count) => *count += 1,
                    None => drop(counts.insert(affix.to_owned(), 1)),
                }
            }
        }
    });
    CountTable::of(counts)
}

/// The file of tokens spelled in capitals (`CAPITALS_FREQUENCY_FILE`), as `ks-train capitals` writes it: each source apart,
/// a token by its capital spelling. Its scope and its sources are read and set aside: they say where the counts come from.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CapitalsFile {
    #[serde(rename = "scope")]
    _scope: String,
    #[serde(rename = "sources")]
    _sources: serde::de::IgnoredAny,
    minimum_count: u64,
    web_cyrillic: BTreeMap<String, u64>,
    web_latin: BTreeMap<String, u64>,
    technical_cyrillic: BTreeMap<String, u64>,
    technical_latin: BTreeMap<String, u64>,
    iso4217: Vec<String>,
    lexicon_capitals: Vec<String>,
    /// How many documents of a large collection of Russian pages hold a token as it is spelled here; none in a file of before cycle v122.
    #[serde(default)]
    documents: BTreeMap<String, u64>,
}

/// How often a token is spelled in capitals: in Russian web and news text (the Leipzig word lists) and in Russian
/// technical text (ru.stackoverflow 2023), each for Cyrillic and Latin tokens apart; whether a Latin token is a currency
/// code of ISO 4217; whether the Russian lexicon writes a Cyrillic one in capitals. A token is looked up by its capital
/// spelling; one the file does not hold is counted nought times. The tokens lie in sorted tables of one arena each,
/// not in maps of `String`s: 14 000 tokens take a quarter of the memory so.
#[derive(Default)]
pub struct CapitalCounts {
    web: WordTable,
    technical: WordTable,
    currencies: WordList,
    lexicon: WordList,
    documents: WordTable,
}

stored!(struct CapitalCounts { web, technical, currencies, lexicon, documents });

impl CapitalCounts {
    /// How often Russian web and news text spells the token so.
    #[must_use]
    pub fn web(&self, capitals: &str) -> u64 {
        self.web.get(capitals).map_or(0, ks_cast::To::to::<u64>)
    }

    /// How often Russian technical text spells the token so.
    #[must_use]
    pub fn technical(&self, capitals: &str) -> u64 {
        self.technical.get(capitals).map_or(0, ks_cast::To::to::<u64>)
    }

    /// Whether the token is a currency code of ISO 4217.
    #[must_use]
    pub fn currency(&self, capitals: &str) -> bool {
        self.currencies.contains_sorted(capitals)
    }

    /// The currency codes of ISO 4217, in order.
    #[must_use]
    pub fn currencies(&self) -> Vec<&str> {
        self.currencies.iter().collect()
    }

    /// Whether the Russian lexicon writes the token in capitals.
    #[must_use]
    pub fn lexicon(&self, capitals: &str) -> bool {
        self.lexicon.contains_sorted(capitals)
    }

    /// How many documents of a large collection of Russian pages hold a token spelled exactly so: an abbreviation (`ПВ`), one with a number
    /// (`Щ-213`) or a short name (`Шу`).
    #[must_use]
    pub fn documents(&self, spelled: &str) -> u64 {
        self.documents.get(spelled).map_or(0, ks_cast::To::to::<u64>)
    }

    /// The file read and checked: every token letters of one script in capitals, every count at least the file's
    /// minimum; a Latin token among the Cyrillic ones, or the other way round, is refused with the rest.
    pub fn load(path: &Path) -> Result<CapitalCounts, LoadError> {
        let invalid = || LoadError::value("invalid capitals frequency table");
        let length = std::fs::metadata(path).map_err(|error| LoadError::os(&error, path))?.len();
        if length > MAX_CONTEXT_CAPITALS_FREQUENCY_BYTES.to::<u64>() {
            return Err(LoadError::value("capitals frequency table is too large"));
        }
        let bytes = std::fs::read(path).map_err(|error| LoadError::os(&error, path))?;
        let file: CapitalsFile = ks_text::json::loads(&bytes).map_err(|error| LoadError { name: "JSONDecodeError", message: error.to_string() })?;
        let spelled = |token: &str, latin: bool| pystr::isalpha(token) && pystr::isupper(token) && (if latin { token.is_ascii() } else { !token.chars().any(|c| c.is_ascii()) });
        let (mut web, mut technical): (Vec<(&str, i64)>, Vec<(&str, i64)>) = (Vec::new(), Vec::new());
        for (table, latin, into_web) in [(&file.web_cyrillic, false, true), (&file.web_latin, true, true), (&file.technical_cyrillic, false, false), (&file.technical_latin, true, false)] {
            for (token, &count) in table {
                if !spelled(token, latin) || count < file.minimum_count.max(1) {
                    return Err(invalid());
                }
                let target = if into_web { &mut web } else { &mut technical };
                target.push((token, count.to::<i64>()));
            }
        }
        let (mut currencies, mut lexicon) = (WordList::new(), WordList::new());
        for (list, latin, target) in [(&file.iso4217, true, &mut currencies), (&file.lexicon_capitals, false, &mut lexicon)] {
            for token in list {
                if !spelled(token, latin) {
                    return Err(invalid());
                }
                target.push(token);
            }
        }
        let mut documents = Vec::new();
        for (token, &count) in &file.documents {
            // Letters of one alphabet.
            let (latin, other): (Vec<char>, Vec<char>) = token.chars().filter(|&character| ucd::isalpha(character)).partition(char::is_ascii);
            if latin.is_empty() == other.is_empty() || count < file.minimum_count.max(1) {
                return Err(invalid());
            }
            documents.push((token.as_str(), count.to::<i64>()));
        }
        // A token given twice keeps its last count, as the map it was inserted into did (`from_pairs`).
        Ok(CapitalCounts { web: WordTable::from_pairs(web), technical: WordTable::from_pairs(technical), currencies: currencies.sorted_unique(), lexicon: lexicon.sorted_unique(), documents: WordTable::from_pairs(documents) })
    }
}

/// The file of words written with two capitals at their start (`DOUBLE_CAPITALS_FREQUENCY_FILE`), as `ks-train capitals`
/// writes it: each word with its counts in the Leipzig word lists. Its scope and its sources are read and set aside.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DoubleCapitalsFile {
    #[serde(rename = "scope")]
    _scope: String,
    #[serde(rename = "sources")]
    _sources: serde::de::IgnoredAny,
    minimum_count: u64,
    tokens: BTreeMap<String, WrittenCounts>,
}

/// How often the Leipzig word lists write a word as the table holds it, and with only its first letter a capital.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenCounts {
    written: u64,
    capitalised: u64,
}

/// The words Russian text writes with two capitals at their start on purpose: each written so at least the table's
/// minimum count of times and at least as often as with only its first letter a capital (`ВКонтакте` against
/// `Вконтакте`). Shift held one letter too long writes a word far less often so than with one capital (`ЧТо`, `КАк`),
/// and such a word is not in the table.
#[derive(Default)]
pub struct WrittenCapitals {
    words: WordList,
}

stored!(struct WrittenCapitals { words });

impl WrittenCapitals {
    /// Whether Russian text writes `word`, as it stands, with its two capitals on purpose.
    #[must_use]
    pub fn contains(&self, word: &str) -> bool {
        self.words.contains_sorted(word)
    }

    /// The file read and checked: every word letters of one script, written at least the file's minimum count of times
    /// and at least as often as with one capital; a word that is not is refused with the rest.
    pub fn load(path: &Path) -> Result<WrittenCapitals, LoadError> {
        let length = std::fs::metadata(path).map_err(|error| LoadError::os(&error, path))?.len();
        if length > MAX_DOUBLE_CAPITALS_FREQUENCY_BYTES.to::<u64>() {
            return Err(LoadError::value("double capitals frequency table is too large"));
        }
        let bytes = std::fs::read(path).map_err(|error| LoadError::os(&error, path))?;
        let file: DoubleCapitalsFile = ks_text::json::loads(&bytes).map_err(|error| LoadError { name: "JSONDecodeError", message: error.to_string() })?;
        let mut words = WordList::new();
        for (word, counts) in &file.tokens {
            let one_script = word.is_ascii() || !word.chars().any(|character| character.is_ascii());
            if !(pystr::isalpha(word) && one_script) || counts.written < file.minimum_count.max(1) || counts.written < counts.capitalised {
                return Err(LoadError::value("invalid double capitals frequency table"));
            }
            words.push(word);
        }
        // The words come sorted and once each, as the keys of the map they were read into.
        Ok(WrittenCapitals { words })
    }
}

/// How often plain words occur (schemas 7 and 3), read as a model that counts them loads: `latin` and `cyrillic` count
/// words inside Russian text, `english` and `russian` words in text of their own language. The letters-and-digits,
/// short-token and capitals tables are read on first use, as the Python reads them.
pub struct TermTables {
    dir: PathBuf,
    term: CountTables,
    recent: CountTable,
    alnum: OnceLock<Result<CountTables, LoadError>>,
    short: OnceLock<Result<CountTables, LoadError>>,
    capitals: OnceLock<Result<CapitalCounts, LoadError>>,
    written: OnceLock<Result<WrittenCapitals, LoadError>>,
    endings: OnceLock<CountTable>,
    starts: OnceLock<CountTable>,
}

/// The tables of `TermTables` as a package holds them, all in one file in the place of `TERM_FREQUENCY_FILE`. A package
/// opens them together: a table looked for on the word that first asks could by then be of the version that replaced the
/// running program.
struct PackagedTerms {
    term: CountTables,
    recent: CountTable,
    alnum: CountTables,
    short: CountTables,
    capitals: CapitalCounts,
    written: WrittenCapitals,
    endings: CountTable,
    starts: CountTable,
}

stored!(struct PackagedTerms { term, recent, alnum, short, capitals, written, endings, starts });

fn read_old_term(dir: &Path) -> Result<CountTables, LoadError> {
    load_term_frequency(&dir.join(TERM_FREQUENCY_FILE), &TERM_ALPHABETS, MAX_CONTEXT_TERM_FREQUENCY_BYTES)
}

/// The term table with the recent names among its Latin words, and those names apart. A folder without them has none: the trees of earlier
/// releases are loaded too, to be compared with.
fn read_term(dir: &Path) -> Result<(CountTables, CountTable), LoadError> {
    let term = read_old_term(dir)?;
    let path = dir.join(RECENT_TERMS_FILE);
    if !path.exists() {
        return Ok((term, CountTable::default()));
    }
    let recent = load_term_frequency(&path, &["latin"], MAX_CONTEXT_RECENT_TERMS_BYTES)?.into_alphabet("latin");
    Ok((term.with_added("latin", &recent), recent))
}

fn read_alnum(dir: &Path) -> Result<CountTables, LoadError> {
    load_term_frequency(&dir.join(ALNUM_FREQUENCY_FILE), &ALNUM_ALPHABETS, MAX_CONTEXT_ALNUM_FREQUENCY_BYTES)
}

fn read_short(dir: &Path) -> Result<CountTables, LoadError> {
    load_term_frequency(&dir.join(SHORT_FREQUENCY_FILE), &SHORT_ALPHABETS, MAX_CONTEXT_SHORT_FREQUENCY_BYTES)
}

impl TermTables {
    /// `term_frequency()`: read at once, before the keyboard hook starts.
    pub fn load(models_dir: &Path) -> Result<TermTables, LoadError> {
        let dir = models_dir.to_path_buf();
        if let Some(PackagedTerms { term, recent, alnum, short, capitals, written, endings, starts }) = packaged(&dir.join(TERM_FREQUENCY_FILE))? {
            return Ok(TermTables {
                dir,
                term,
                recent,
                alnum: Ok(alnum).into(),
                short: Ok(short).into(),
                capitals: Ok(capitals).into(),
                written: Ok(written).into(),
                endings: endings.into(),
                starts: starts.into(),
            });
        }
        let (term, recent) = read_term(&dir)?;
        Ok(Self::of_tree(dir, term, recent))
    }

    /// The tables of a tree without the recent names (`RECENT_TERMS_FILE`): what the weights of the context model were fitted with. Fitted again
    /// beside those names, its last head knew no more of them and turned over words that lay near its threshold.
    pub fn load_without_recent(models_dir: &Path) -> Result<TermTables, LoadError> {
        Ok(Self::of_tree(models_dir.to_path_buf(), read_old_term(models_dir)?, CountTable::default()))
    }

    const fn of_tree(dir: PathBuf, term: CountTables, recent: CountTable) -> TermTables {
        TermTables {
            dir,
            term,
            recent,
            alnum: OnceLock::new(),
            short: OnceLock::new(),
            capitals: OnceLock::new(),
            written: OnceLock::new(),
            endings: OnceLock::new(),
            starts: OnceLock::new(),
        }
    }

    /// Writes the table a package carries in `folder` in the place of the count tables of `models_dir`, all of which must
    /// read.
    pub fn write_table(models_dir: &Path, folder: &Path) -> Result<(), LoadError> {
        let (term, recent) = read_term(models_dir)?;
        let russian = term.alphabet("russian");
        let (endings, starts) = (affix_counts(russian, true), affix_counts(russian, false));
        let tables = PackagedTerms {
            term,
            recent,
            alnum: read_alnum(models_dir)?,
            short: read_short(models_dir)?,
            capitals: CapitalCounts::load(&models_dir.join(CAPITALS_FREQUENCY_FILE))?,
            written: WrittenCapitals::load(&models_dir.join(DOUBLE_CAPITALS_FREQUENCY_FILE))?,
            endings,
            starts,
        };
        write_table(folder, TERM_FREQUENCY_FILE, &tables)
    }

    /// `term_frequency()[alphabet]`.
    pub fn term(&self, alphabet: &str) -> &CountTable {
        self.term.alphabet(alphabet)
    }

    /// The Latin words of `term("latin")` that came from `RECENT_TERMS_FILE`.
    pub const fn recent(&self) -> &CountTable {
        &self.recent
    }

    /// `_alnum_frequency()`; a table that does not load is a `ValueError` where the Python reads it.
    pub fn alnum(&self) -> Result<&CountTables, LoadError> {
        self.alnum.get_or_init(|| read_alnum(&self.dir)).as_ref().map_err(Clone::clone)
    }

    /// `_short_frequency()`.
    pub fn short(&self) -> Result<&CountTables, LoadError> {
        self.short.get_or_init(|| read_short(&self.dir)).as_ref().map_err(Clone::clone)
    }

    /// The capitals table (`CAPITALS_FREQUENCY_FILE`), read on the first token in capitals the upper-case head is asked about.
    pub fn capitals(&self) -> Result<&CapitalCounts, LoadError> {
        self.capitals.get_or_init(|| CapitalCounts::load(&self.dir.join(CAPITALS_FREQUENCY_FILE))).as_ref().map_err(Clone::clone)
    }

    /// The table of words written with two capitals at their start on purpose (`DOUBLE_CAPITALS_FREQUENCY_FILE`), read on
    /// the first word whose case the engine would fix: a program that never fixes one never reads it.
    pub fn written_capitals(&self) -> Result<&WrittenCapitals, LoadError> {
        self.written.get_or_init(|| WrittenCapitals::load(&self.dir.join(DOUBLE_CAPITALS_FREQUENCY_FILE))).as_ref().map_err(Clone::clone)
    }

    /// `_russian_endings()`: built on the first term the head is asked about.
    pub fn russian_endings(&self) -> &CountTable {
        self.endings.get_or_init(|| affix_counts(self.term("russian"), true))
    }

    /// `_russian_starts()`.
    pub fn russian_starts(&self) -> &CountTable {
        self.starts.get_or_init(|| affix_counts(self.term("russian"), false))
    }

}

/// `bisect.bisect_right(CONTEXT_TERM_FREQUENCY_BUCKET_BOUNDS, count)`.
#[must_use]
pub fn bucket_of(count: u64) -> usize {
    CONTEXT_TERM_FREQUENCY_BUCKET_BOUNDS.partition_point(|&bound| bound.to::<u64>() <= count)
}

const BUCKET_NAMES: [&str; 6] = ["0", "1", "2", "3", "4", "5"];

/// The bucket of how often a plain word occurs in the text one table counts; `na` for anything else.
pub fn term_bucket(text: &str, alphabet: &str, tables: &TermTables) -> &'static str {
    let core = pystr::casefold_cow(pystr::strip_chars(text, TERM_EDGE_SIGNS));
    if core.is_empty() || !pystr::isalpha(&core) {
        return "na";
    }
    BUCKET_NAMES[bucket_of(tables.term(alphabet).count(&core))]
}

/// `softmax`: the sum of the exponentials is Python's `sum`.
#[must_use]
pub fn softmax(scores: &[f64]) -> [f64; ACTION_COUNT] {
    let maximum = ks_text::max_first(scores.iter().copied()).expect("four scores");
    let mut values = [0.0_f64; ACTION_COUNT];
    for (slot, &value) in values.iter_mut().zip(scores) {
        *slot = (value - maximum).exp();
    }
    let total = py_sum(values.iter().copied());
    for slot in &mut values {
        *slot /= total;
    }
    values
}

/// The index of the first greatest probability: `max(range(4), key=probabilities.__getitem__)`.
#[must_use]
pub fn first_greatest(probabilities: &[f64; ACTION_COUNT]) -> usize {
    let mut best = 0;
    for index in 1..ACTION_COUNT {
        if probabilities[index] > probabilities[best] {
            best = index;
        }
    }
    best
}

#[derive(Clone)]
pub struct ContextModel {
    pub weights: WeightTable,
    pub version: String,
    pub conversion_threshold: f64,
    pub feature_version: i64,
    /// Whether the single-letter head has weights here: its class is the one place a verdict on a letter is the
    /// model's own opinion (`context_policy`).
    pub answers_letters: bool,
    /// Whether the single-letter head uses the compact v92+ schema (`letter|bias:o:...`, no copy of shared features);
    /// false for earlier context-v3 artifacts whose `letter|` head copies shared features and uses `previous_word`/`next_word`.
    pub compact_letter_head: bool,
    /// Whether a token in capitals typed in Russian letters, one whose parts a hyphen or a slash joins and a clipped word are
    /// answered by their heads alone here: the head of the second has weights since v104 (`FittedHeads::own_classes`).
    pub own_classes: bool,
    /// Whether a short reply typed in the English layout (`known_reply_question`) is answered by its head alone here, which has
    /// weights since v105: a model fitted before answers it with the rest, as it was fitted to.
    pub answers_replies: bool,
    /// Whether the keys of a Russian word with a sign among them typed with the English layout on after Russian text
    /// (`sign_key_question`) that the rest of the model does not convert are put to their head here: the head has weights since
    /// cycle v108, and a model fitted before answers them with the rest.
    pub answers_sign_keys: bool,
    /// Whether the keys of a Russian word that are Latin letters no text writes (`keys_question`) are put to their head so too:
    /// it has weights since cycle v110.
    pub answers_keys: bool,
    /// Whether the keys of a Russian word with the key of a Russian sentence sign typed after them (`sign_tail_question`) are
    /// put to their head so too: it has weights since cycle v112.
    pub answers_sign_tails: bool,
    /// Whether the keys of a Latin name typed with the Russian layout on (`latin_keys_question`) are put to their head last here:
    /// it has weights since cycle v113. The policy's rule on a reading that is no word yields to its conversion alone.
    pub answers_latin_keys: bool,
    /// Whether a token of letters and digits typed in the other layout (`digit_keys_question`) is put to its head last so too: it has
    /// weights since cycle v114.
    pub answers_digit_keys: bool,
    /// Whether a letter alone typed in the Russian layout for a Latin one (`lone_keys_question`) is put to its head last so too: it has
    /// weights since cycle v115.
    pub answers_lone_keys: bool,
    /// Whether a word of two or three letters that both languages write (`few_keys_question`) is put to its head last so too: it has weights
    /// since cycle v116.
    pub answers_few_keys: bool,
    /// The head that takes a conversion back has weights here (models since cycle v121).
    pub takes_back: bool,
    /// The head of a word that is a whole message has weights here (models since cycle v123).
    pub answers_whole: bool,
    /// The head that knows slips has weights here (models since cycle v126).
    pub knows_slips: bool,
    /// Whether the second look has weights here: a word that opens with a capital letter or has a sign of a sentence at its end
    /// (`second_question`) is weighed again with them, unless a head answers it alone or the rest converts it surely (`looks_again`).
    pub looks_twice: bool,
    /// Whether the variable head has weights here: a letter after a word of Cyrillic letters is its class.
    pub answers_variables: bool,
    /// Whether the letters-and-digits head has weights here: a token of letters and digits in both readings is its class.
    pub answers_alnum: bool,
    /// Whether the resume head has weights here: a short word right after Latin text, asked again once its next word is
    /// planned for conversion, is its class, and the engine takes such a word along in the middle of a line on its
    /// verdict (`engine.take_along`).
    pub answers_resume: bool,
    /// Whether the Cyrillic-letter head has weights here: a Latin letter whose Cyrillic reading is a Russian word of one
    /// letter, after Russian text, is its class.
    pub answers_cyrletter: bool,
    /// Whether the digit-dot head has weights here: digits with one `ю` or more between them typed in the Russian layout
    /// (`2ю`, `1ю5ю3`) are its class.
    pub answers_digit_dot: bool,
    pub tables: std::sync::Arc<TermTables>,
    /// Answers in place of the weights: a replay asks the model's questions of a recorded run.
    pub answer: Option<PredictAnswer>,
}

/// What the loader checks of each weight of an artifact.
pub(crate) fn weight_spec() -> WeightSpec {
    WeightSpec {
        max_entries: MAX_CONTEXT_ACTION_MODEL_FEATURES,
        max_name_characters: MAX_CONTEXT_FEATURE_NAME_CHARACTERS,
        name_required: false,
        max_magnitude: Some(MAX_CONTEXT_WEIGHT_MAGNITUDE.to::<f64>()),
        entry_error: "invalid context feature",
        weight_error: "invalid context weight",
        table_error: "invalid context weights",
    }
}

/// What stands in for `predict` when the answers come from elsewhere.
pub type PredictAnswer = std::sync::Arc<dyn Fn(&ContextEvidence) -> ContextPrediction + Send + Sync>;

impl ContextModel {
    pub fn new(weights: WeightTable, version: &str, conversion_threshold: f64, tables: std::sync::Arc<TermTables>) -> Self {
        let answers = |prefix: &str| weights.has_prefix(prefix);
        let flags = (
            answers(LETTER_FEATURE_PREFIX),
            answers(VARIABLE_FEATURE_PREFIX),
            answers(ALNUM_FEATURE_PREFIX),
            answers(RESUME_FEATURE_PREFIX),
            answers(CYRLETTER_FEATURE_PREFIX),
            answers(DIGIT_DOT_FEATURE_PREFIX),
        );
        let compact_letter_head = weights.has_prefix("letter|bias:o:");
        let own_classes = weights.has_prefix(SERIAL_FEATURE_PREFIX);
        let answers_replies = weights.has_prefix(REPLY_FEATURE_PREFIX);
        let (answers_sign_keys, answers_keys) = (weights.has_prefix(SIGN_KEY_FEATURE_PREFIX), weights.has_prefix(KEYS_FEATURE_PREFIX));
        let (answers_sign_tails, answers_latin_keys) = (weights.has_prefix(SIGN_TAIL_FEATURE_PREFIX), weights.has_prefix(LATIN_KEYS_FEATURE_PREFIX));
        let (answers_digit_keys, answers_lone_keys) = (weights.has_prefix(DIGIT_KEYS_FEATURE_PREFIX), weights.has_prefix(LONE_KEYS_FEATURE_PREFIX));
        let answers_few_keys = weights.has_prefix(FEW_KEYS_FEATURE_PREFIX);
        let takes_back = weights.has_prefix(TAKE_BACK_FEATURE_PREFIX);
        let answers_whole = weights.has_prefix(WHOLE_FEATURE_PREFIX);
        let knows_slips = weights.has_prefix(SLIP_BACK_FEATURE_PREFIX);
        let looks_twice = weights.has_prefix(SECOND_FEATURE_PREFIX);
        ContextModel {
            weights,
            version: version.to_string(),
            conversion_threshold,
            feature_version: CONTEXT_ACTION_FEATURE_VERSION.to::<i64>(),
            answers_letters: flags.0,
            compact_letter_head,
            own_classes,
            answers_replies,
            answers_sign_keys,
            answers_keys,
            answers_sign_tails,
            answers_latin_keys,
            answers_digit_keys,
            answers_lone_keys,
            answers_few_keys,
            takes_back,
            answers_whole,
            knows_slips,
            looks_twice,
            answers_variables: flags.1,
            answers_alnum: flags.2,
            answers_resume: flags.3,
            answers_cyrletter: flags.4,
            answers_digit_dot: flags.5,
            tables,
            answer: None,
        }
    }

    /// `ContextModel.load(path)`: `models_dir` holds the artifact and the count tables.
    pub fn load(models_dir: &Path) -> Result<ContextModel, LoadError> {
        Self::load_artifact(&models_dir.join(ARTIFACT_FILE), models_dir)
    }

    pub fn load_artifact(path: &Path, models_dir: &Path) -> Result<ContextModel, LoadError> {
        let spec = weight_spec();
        let (loaded_artifact, loaded_tables) = std::thread::scope(|scope| {
            let tables_handle = scope.spawn(|| TermTables::load(models_dir));
            let artifact_result = load_artifact(path, MAX_CONTEXT_ACTION_MODEL_BYTES, "context model is too large", &spec);
            let tables_result = tables_handle.join().expect("term tables loader thread did not panic");
            (artifact_result, tables_result)
        });
        let (artifact, length) = loaded_artifact?;
        let artifact = artifact.ok_or_else(|| LoadError::value("context model must be an object"))?;
        let payload = &artifact.payload.0;
        // An action model (schema 3) is written one feature to a line and may be larger; every other schema keeps its limit.
        let feature_version = integer(payload.get("feature_version"));
        if length > MAX_CONTEXT_MODEL_BYTES.to::<u64>() && feature_version != Some(CONTEXT_ACTION_FEATURE_VERSION.to::<i64>()) {
            return Err(LoadError::value("context model is too large"));
        }
        let actions_match = payload.get("actions").and_then(Value::as_array).is_some_and(|actions| {
            actions.len() == ACTIONS.len() && actions.iter().zip(ACTIONS).all(|(found, wanted)| found.as_str() == Some(wanted.as_str()))
        });
        // Schema 2 is the frozen baseline the sealed tests compare a candidate with; no such model is shipped.
        if !matches!(feature_version, Some(version) if version == CONTEXT_ACTION_FEATURE_VERSION.to::<i64>() || version == BASELINE_FEATURE_VERSION) || !actions_match {
            return Err(LoadError::value("incompatible context model"));
        }
        let feature_version = feature_version.expect("checked above");
        // The model is not whole without the table of how often each reading occurs. It is read here, before the keyboard
        // hook starts, and not on the first word typed.
        let tables = loaded_tables?;
        let weights = artifact.weights.ok_or_else(|| LoadError::value(spec.table_error))?;
        // Up to six feature spaces, each with its own budget in the recipe (MAX_CONTEXT_ACTION_MODEL_FEATURES).
        if weights.entries == 0 || weights.entries > spec.max_entries {
            return Err(LoadError::value(spec.table_error));
        }
        if feature_version == BASELINE_FEATURE_VERSION && weights.entries > crate::constants::MAX_CONTEXT_MODEL_FEATURES {
            return Err(LoadError::value(spec.table_error));
        }
        if let Some(message) = weights.refusal {
            return Err(LoadError::value(message));
        }
        if payload.get("weights_sha256").and_then(Value::as_str) != Some(weights.digest.as_str()) {
            return Err(LoadError::value("context model checksum mismatch"));
        }
        let version = payload.get("version").and_then(Value::as_str);
        let version = match version {
            Some(version) if version.starts_with(if feature_version == BASELINE_FEATURE_VERSION { "context-v1-" } else { "context-v3-" }) && pystr::len(version) <= MAX_CONTEXT_MODEL_VERSION_CHARACTERS => version,
            _ => return Err(LoadError::value("invalid context version")),
        };
        let threshold = match payload.get("conversion_threshold") {
            Some(Value::Number(number)) => number.as_f64(),
            _ => None,
        };
        let threshold = match threshold {
            Some(threshold) if (MIN_CONTEXT_CONVERSION_THRESHOLD..=1.0).contains(&threshold) => threshold,
            _ => return Err(LoadError::value("unsafe context threshold")),
        };
        let table = weights.table;
        if table.has_prefix(SHORT_FEATURE_PREFIX) || table.has_prefix(COMMON_FEATURE_PREFIX) {
            // The short-token and common-reading heads ask their table about many a short word typed after text: it is
            // read here, before the keyboard hook starts, as the term table is.
            tables.short()?;
        }
        if table.has_prefix(UPPER_FEATURE_PREFIX) {
            // The upper-case head asks its table about every token in capitals: read before the hook starts too.
            tables.capitals()?;
        }
        let mut model = ContextModel::new(table, version, threshold, std::sync::Arc::new(tables));
        model.feature_version = feature_version;
        Ok(model)
    }

    /// `ContextModel.try_load()`: the model and its version, or nothing and why.
    #[must_use]
    pub fn try_load(models_dir: &Path) -> (Option<ContextModel>, String) {
        match Self::load(models_dir) {
            Ok(model) => {
                let version = model.version.clone();
                (Some(model), version)
            }
            Err(error) => (None, error.to_string()),
        }
    }

    /// Use the same language-support gate during calibration and inference.
    #[must_use]
    pub fn supports_features(&self, features: &FeatureMap) -> bool {
        if self.feature_version == BASELINE_FEATURE_VERSION {
            return features.keys().any(|name| (name.starts_with("pair:") || name.starts_with("before:word:") || name.starts_with("after:word:") || name.starts_with("app:")) && self.weights.get(name).is_some());
        }
        let text = ACTION_FEATURE_CHARACTER_TEXT_FIELD_INDEX;
        // The kept-neighbour question names its letters under its own prefix, and the single-letter head once more under
        // its own: the kept-neighbour frames hold no word of one letter, so only the head knows the letters of `b` before
        // a kept `redis`. In the digit-dot head's class a reading with no letter has none to know: `2.`, the other
        // reading of `2ю`, left the head's every conversion a suggestion (candidate v81 e5). Elsewhere a reading with no
        // letter stays unsupported: let through, `,` and `.` typed as meant became `б` and `ю` (candidate v81 e6). The heads
        // that answer their class alone read no letter in either reading (`reads_no_letters`).
        let signs_only = features.keys().any(|name| reads_no_letters(name));
        ["source", "target"].iter().all(|label| {
            let mut lettered = features.keys().filter(|name| {
                let bare = name.strip_prefix(LETTER_FEATURE_PREFIX).unwrap_or(name);
                let bare = bare.strip_prefix(KEPT_FEATURE_PREFIX).unwrap_or(bare);
                bare.strip_prefix(label).is_some_and(|rest| rest.starts_with(":char:"))
                    && bare.splitn(text + 1, ':').nth(text).is_some_and(|gram| gram.chars().any(ucd::isalpha))
            });
            if signs_only {
                // `(signs_only and not names) or any(name in weights)`: no name at all, or one the weights hold.
                let first = lettered.next();
                first.is_none() || std::iter::once(first).flatten().chain(lettered).any(|name| self.weights.get(name).is_some())
            } else {
                lettered.any(|name| self.weights.get(name).is_some())
            }
        })
    }


    fn unsupported(&self) -> ContextPrediction {
        ContextPrediction { action: ContextAction::Suggest, probability: 0.0, probabilities: [0.0, 0.0, 0.0, 1.0], model_version: self.version.clone(), supported: false, doubted: false, latin_name: false, taken_back: false }
    }

    /// The frozen baseline of the sealed tests answers on features of its own, with no check beyond its threshold.
    fn predict_baseline(&self, item: &ContextEvidence) -> ContextPrediction {
        let features = crate::context_action_features::extract_baseline_features(item);
        let mut scores = [0.0_f64; ACTION_COUNT];
        for (name, &value) in &features {
            if let Some(weights) = self.weights.get(name) {
                for (index, &weight) in weights.iter().enumerate() {
                    scores[index] += weight * value;
                }
            }
        }
        let probabilities = softmax(&scores);
        let selected = first_greatest(&probabilities);
        let mut action = ACTIONS[selected];
        if action == ContextAction::Convert && probabilities[selected] < self.conversion_threshold {
            action = ContextAction::Suggest;
        }
        ContextPrediction { action, probability: probabilities[selected], probabilities, model_version: self.version.clone(), supported: self.supports_features(&features), doubted: false, latin_name: false, taken_back: false }
    }

    /// Whether this model's single-letter head covers `(original, alternative, before)`.
    #[must_use]
    pub fn asks_letter(&self, original: &str, alternative: &str, before: &str) -> bool {
        if self.compact_letter_head {
            letter_question(original, alternative, before)
        } else {
            letter_question_legacy(original, alternative, before)
        }
    }

    /// Whether this model's resume head covers `(original, alternative, before, after, origin)`.
    #[must_use]
    pub fn asks_resume(&self, original: &str, alternative: &str, before: &str, after: &str, origin: AfterOrigin) -> bool {
        resume_question_for(original, alternative, before, after, origin, self.compact_letter_head)
    }

    #[must_use]
    pub fn predict(&self, item: &ContextEvidence) -> ContextPrediction {
        if let Some(answer) = &self.answer {
            return answer(item);
        }
        if self.feature_version == BASELINE_FEATURE_VERSION {
            return self.predict_baseline(item);
        }
        self.answered_by_all(item).unwrap_or_else(|_| self.unsupported())
    }

    fn heads(&self, own_classes: OwnClasses, second: Option<f64>) -> FittedHeads {
        FittedHeads { compact_letter: self.compact_letter_head, own_classes, second, last: None, take_back: None, whole: None, slip_back: None }
    }

    /// The answer of the model, and after it that of the head that speaks last, of the keys of a Latin name or of letters and digits,
    /// where it is asked (`last_lean`). The head only converts: any other answer of its leaves the one before, a conversion the policy then refuses
    /// among them; that of letters and digits refuses too. It learned on words of the dictionary of the layout they were typed in as well, and is
    /// not asked about one of more than `LATIN_KEYS_FEW_LETTERS` letters: of 130 thousand such it was taught one in two hundred was a Latin word, and `иудею`,
    /// the keys of `belt.`, which no text it counts writes, came out one.
    ///
    /// The heads of a letter alone and of letters and digits are asked whatever the rest answers (`asked_whatever`, models since cycle v116):
    /// the policy leaves a conversion of a token with one letter that no head confirms, for the rest, which never learned such tokens, is
    /// surest where it is wrong of them (`т.t.` for `т.е.`, `2020u.` for `2020г.`). That of a letter alone takes no conversion of the rest back:
    /// fitted to, it took back what the rest knew and it had not seen (`и` after a Latin word).
    ///
    /// That of letters and digits does, for a token of one letter typed in the Russian layout, since cycle v120, when it learned such tokens in
    /// news, web pages and plain speech beside messages of developers. The rest made `v3` of `м3` after a number and `F12` of `А12` after
    /// `трассы`, surely and against this head. It refuses whenever it does not reach its threshold, and not only where it is sure of the
    /// Russian token: in its fit a conversion weighs many times what a kept token does (`convert_weight` of the recipe), so the threshold
    /// stands about where the two readings are as likely. The token is kept at once and waits for no word after it. Of a name of more letters (`ш2с` for `i2c`) the rest knows more, and its conversion stays.
    ///
    /// Beside the answer, whether it is a conversion of a head fitted beside the one that takes conversions back (`answered`).
    fn answered_with_the_last(&self, item: &ContextEvidence) -> Result<(ContextPrediction, bool), FeatureError> {
        let answer = self.answered_before_the_last(item)?;
        let in_dictionary = item.source_known && pystr::len(&item.original) > LATIN_KEYS_FEW_LETTERS;
        let answers = |class: &str| match class {
            DIGIT_KEYS_FEATURE_PREFIX => self.answers_digit_keys,
            LONE_KEYS_FEATURE_PREFIX => self.answers_lone_keys,
            FEW_KEYS_FEATURE_PREFIX => self.answers_few_keys,
            _ => self.answers_latin_keys && !in_dictionary,
        };
        let Some(class) = self.asked_last(item).filter(|&class| answers(class)) else { return Ok((answer, false)) };
        let Some(lean) = last_lean(item, &answer, self.answers_few_keys && asked_whatever(class)) else { return Ok((answer, false)) };
        let heads = FittedHeads { last: Some(lean), ..self.heads(OwnClasses::Shared, None) };
        let (scores, supported) = extract_action_features_for(item, &self.tables, heads, |features| self.weighed(features))?;
        let own = self.finish_prediction(&scores, supported);
        if own.action == ContextAction::Convert {
            return Ok((ContextPrediction { latin_name: true, ..own }, class != LATIN_KEYS_FEATURE_PREFIX));
        }
        let one_letter = item.original.chars().filter(|&character| ucd::isalpha(character)).count() == 1;
        let refused = class == DIGIT_KEYS_FEATURE_PREFIX && item.source_group == 1 && one_letter && answer.action == ContextAction::Convert;
        Ok((if refused { ContextPrediction { action: ContextAction::Keep, ..own } } else { answer }, false))
    }

    /// The answer of the model, and to a word that is a whole message (`whole_question`) that of the head of such words, which reads how far the rest leans
    /// (models since cycle v123): it converts the word or keeps it, whatever the rest answers, and in a doubt of its the answer of the rest stands, as it does of a word typed
    /// that no text holds (`typed_reading_is_held`).
    fn answered(&self, item: &ContextEvidence) -> Result<ContextPrediction, FeatureError> {
        let answer = self.answered_in_a_text(item)?;
        if !(self.answers_whole && whole_question(item, &self.tables)?) {
            return Ok(answer);
        }
        let heads = FittedHeads { whole: Some(leaned(&answer)), ..self.heads(OwnClasses::Shared, None) };
        let (scores, supported) = extract_action_features_for(item, &self.tables, heads, |features| self.weighed(features))?;
        let own = self.finish_prediction(&scores, supported);
        Ok(match own.action {
            ContextAction::Convert => ContextPrediction { latin_name: true, ..own },
            ContextAction::Keep if typed_reading_is_held(item, &self.tables)? => ContextPrediction { doubted: true, taken_back: true, ..own },
            ContextAction::Keep | ContextAction::Wait | ContextAction::Suggest => answer,
        })
    }

    /// The answer of all the rest of the model, and where it turns a word typed with the Russian layout on that lies near a Russian one into the other layout
    /// (`slip_back_question`) that of the head that knows slips (models since cycle v126): the word stays where that head is sure it is one with a slip, and in
    /// a doubt of its the answer of the rest stands. It converts nothing. A suggestion is asked about like a conversion, which it comes to: by the order of the
    /// letters alone, which knows no slips, the orthotactic model makes one of it (`гдк` for `где` came out `ulr`, `ыаш` for `ваш` `sfi`). A word whose class
    /// has a head that learned both readings it leaves to that head.
    fn answered_by_all(&self, item: &ContextEvidence) -> Result<ContextPrediction, FeatureError> {
        let answer = self.answered(item)?;
        if !self.knows_slips || !self.asks_of_slips(item, &answer)? {
            return Ok(answer);
        }
        let heads = FittedHeads { slip_back: Some(leaned(&answer)), ..self.heads(OwnClasses::Shared, None) };
        let (scores, supported) = extract_action_features_for(item, &self.tables, heads, |features| self.weighed(features))?;
        let own = self.finish_prediction(&scores, supported);
        Ok(if own.action == ContextAction::Keep { stays(item, own) } else { answer })
    }

    /// Whether the head that knows slips is asked about an answer of the rest. One in capitals is a name or an abbreviation as often (`ОГЧК`), and its
    /// own heads have read how texts spell it.
    fn asks_of_slips(&self, item: &ContextEvidence, answer: &ContextPrediction) -> Result<bool, FeatureError> {
        let turns = matches!(answer.action, ContextAction::Convert | ContextAction::Suggest) && !answer.taken_back;
        // A conversion of a head that learned both readings of such words stands (`latin_name`), but for that of the keys of a Latin name, which learned none of slips.
        let learned = answer.latin_name && self.asked_last(item) != Some(LATIN_KEYS_FEATURE_PREFIX);
        Ok(turns && !learned && slip_back_question(item) && !pystr::isupper(&item.original) && !learned_both_ways(item, &self.tables)?)
    }

    /// The answer of the model in the middle of a text, and where it converts a word of two letters or more (`take_back_question`) that of the head that takes a
    /// conversion back (models since cycle v121): the word stays as typed where that head is sure it was meant so, for good or till the next word is
    /// typed, and in a doubt of its the conversion stands (of a word in capitals from `TAKE_BACK_CAPITALS_DOUBT` on). So does a conversion of a head fitted beside it, of a letter alone, of letters and digits or
    /// of a short word of both languages in small letters, which learned both readings itself, and one of a token of a class whose head did (`learned_both_ways`).
    fn answered_in_a_text(&self, item: &ContextEvidence) -> Result<ContextPrediction, FeatureError> {
        let (answer, beside) = self.answered_with_the_last(item)?;
        let Some(lean) = conversion_lean(item, &answer).filter(|_| self.takes_back && (!beside || pystr::isupper(&item.original))) else { return Ok(answer) };
        if learned_both_ways(item, &self.tables)? {
            return Ok(answer);
        }
        let heads = FittedHeads { take_back: Some(lean), ..self.heads(OwnClasses::Shared, None) };
        let (scores, supported) = extract_action_features_for(item, &self.tables, heads, |features| self.weighed(features))?;
        let own = self.finish_prediction(&scores, supported);
        let doubted = pystr::isupper(&item.original) && own.probabilities[1] >= TAKE_BACK_CAPITALS_DOUBT;
        if own.action != ContextAction::Keep || doubted {
            return Ok(answer);
        }
        Ok(stays(item, own))
    }

    /// The class a question is of whose head speaks last (`last_class`); None in one about letters typed inside a word that stood
    /// there, which those heads never learned, and in one about a letter alone or a short word of both languages at which typing stopped: a word
    /// begins with it as often.
    fn asked_last(&self, item: &ContextEvidence) -> Option<&'static str> {
        let stopped = item.trigger == CorrectionTrigger::Pause.as_str();
        last_class(&item.original, &item.alternative, item.source_group, [&item.field.before, &item.field.after], &self.tables)
            .filter(|&class| !(item.inside || stopped && [LONE_KEYS_FEATURE_PREFIX, FEW_KEYS_FEATURE_PREFIX].contains(&class)))
    }

    /// The answer of the whole model, and to a question of an own class that of its head (`leaning`). The head of clipped words
    /// only takes a leaning to the other layout back: one it confirms stands as the rest of the model gave it. The reply head
    /// only converts: any other answer of its leaves the rest's. So does the head of the keys of signs, and the rest's answer is
    /// then weighed again as that of a question of no own class. The sign-tail head only converts too, and a question it does not
    /// convert is asked of the head that answered it before: `leif&` for `душа?` is one the keys head converts. A question of no
    /// own class is weighed again with the second look at it, where it is one of its class and the rest does not convert it surely
    /// (`looks_again`).
    fn answered_before_the_last(&self, item: &ContextEvidence) -> Result<ContextPrediction, FeatureError> {
        let asked = |own_classes, second| extract_action_features_for(item, &self.tables, self.heads(own_classes, second), |features| self.weighed(features));
        let shared = asked(OwnClasses::Shared, None)?;
        let answer = self.finish_prediction(&shared.0, shared.1);
        for sign_tails in [self.answers_sign_tails, false] {
            let leaning = if self.own_classes { self.leaning(item, &shared.0, &answer, sign_tails)? } else { None };
            let Some((class, lean)) = leaning.filter(|&(class, _)| self.answers_alone(class)) else { break };
            let (scores, supported) = asked(OwnClasses::Alone { lean: Some(lean), sign_tails }, None)?;
            let own = self.finish_prediction(&scores, supported);
            match (class, own.action) {
                (CLIPPED_FEATURE_PREFIX, ContextAction::Convert) => return Ok(answer),
                (CLIPPED_FEATURE_PREFIX, _) => return Ok(ContextPrediction { doubted: true, ..own }),
                // The reply head only hastens a conversion. A suggestion of its at a space stayed for good: no pause asks a
                // suggested word again, and the rest of the model waits on it, which a pause converts (`gr` for `пк` in
                // experiment r1 of cycle v105, at p 0.959).
                (REPLY_FEATURE_PREFIX, action) if action != ContextAction::Convert => return Ok(answer),
                (SIGN_TAIL_FEATURE_PREFIX, action) if action != ContextAction::Convert => {}
                (SIGN_KEY_FEATURE_PREFIX | KEYS_FEATURE_PREFIX, action) if action != ContextAction::Convert => break,
                _ => return Ok(own),
            }
        }
        if !(self.looks_twice && looks_again(item, &answer)) {
            return Ok(answer);
        }
        let (scores, supported) = asked(OwnClasses::Shared, Some(shared.0[1] - shared.0[0]))?;
        let second = self.finish_prediction(&scores, supported);
        // The detector and the orthotactic model settle a suggestion that leans to the other layout. One that leans to the
        // keys as typed they do not, where the word was looked at twice: `Abu` opening an English sentence, kept at p 0.63,
        // came out `Фиг` at a pause (a rehearsal of the sealed test, cycle v106). Elsewhere they do: `xfn` for `чат`, kept
        // at less than p 0.7, is a word they know. The letter order alone settles none here: the second look reads it, and
        // the orthotactic model made `Rtew` of the surname `Кеуц`, suggested at p 0.94.
        let leans = second.probabilities[1] >= second.probabilities[0] && item.baseline_convert;
        let doubted = supported && second.action == ContextAction::Suggest && !leans;
        Ok(ContextPrediction { doubted, ..second })
    }

    /// Whether the head of an own class has weights here, where it came after the heads of v104 (`own_classes`).
    fn answers_alone(&self, class: &str) -> bool {
        match class {
            REPLY_FEATURE_PREFIX => self.answers_replies,
            SIGN_KEY_FEATURE_PREFIX => self.answers_sign_keys,
            KEYS_FEATURE_PREFIX => self.answers_keys,
            _ => true,
        }
    }

    /// The head that answers a question alone and how far the rest of the model, whose scores and answer are given, leans to
    /// the other reading in it; None in a question the rest answers itself. The head of clipped words is asked where the rest
    /// of the model converts or suggests it: what the rest leaves as typed stays so. The head of the keys of signs is asked where
    /// it does not convert. The sign-tail head is among the heads where `sign_tails` says so (`own_class_among`).
    fn leaning(&self, item: &ContextEvidence, scores: &[f64; ACTION_COUNT], answer: &ContextPrediction, sign_tails: bool) -> Result<Option<(&'static str, f64)>, FeatureError> {
        let converts = answer.action == ContextAction::Convert;
        let asked = |class: &str| match class {
            CLIPPED_FEATURE_PREFIX => converts || answer.action == ContextAction::Suggest,
            SIGN_KEY_FEATURE_PREFIX | KEYS_FEATURE_PREFIX | SIGN_TAIL_FEATURE_PREFIX => !converts,
            _ => true,
        };
        Ok(own_class_among(item, &self.tables, sign_tails)?.filter(|&class| asked(class)).map(|class| (class, scores[1] - scores[0])))
    }

    /// The scores the weights give the features, and whether they know the letters of both readings.
    fn weighed(&self, features: &FeatureArena) -> ([f64; ACTION_COUNT], bool) {
        let text_field = ACTION_FEATURE_CHARACTER_TEXT_FIELD_INDEX;
        let mut scores = [0.0_f64; ACTION_COUNT];
        let mut signs_only = false;
        let mut saw_lettered = [false; 2];
        let mut has_weight = [false; 2];
        for (name, value) in features.iter() {
            if reads_no_letters(name) {
                signs_only = true;
            }
            let found = self.weights.get(name);
            if let Some(weights) = found {
                for (index, &weight) in weights.iter().enumerate() {
                    scores[index] += weight * value;
                }
            }
            let bare = name.strip_prefix(LETTER_FEATURE_PREFIX).unwrap_or(name);
            let bare = bare.strip_prefix(KEPT_FEATURE_PREFIX).unwrap_or(bare);
            let side = if bare.starts_with("source:char:") {
                Some(0usize)
            } else if bare.starts_with("target:char:") {
                Some(1usize)
            } else {
                None
            };
            if let Some(side) = side
                && (!saw_lettered[side] || !has_weight[side])
                && bare.splitn(text_field + 1, ':').nth(text_field).is_some_and(|gram| gram.chars().any(ucd::isalpha))
            {
                saw_lettered[side] = true;
                if found.is_some() {
                    has_weight[side] = true;
                }
            }
        }
        let supported = (0..2).all(|side| has_weight[side] || (signs_only && !saw_lettered[side]));
        (scores, supported)
    }

    /// How far this model leans in a question that a head fitted onto it answers alone; None in any other (`leaning`).
    pub fn leaning_fitted_onto(&self, item: &ContextEvidence) -> Result<Option<f64>, FeatureError> {
        Ok(self.leanings_fitted_onto(item)?.0)
    }

    /// `leaning_fitted_onto`, how far this model leans whatever the question, and whether a second look fitted onto it is
    /// asked (`looks_again`).
    fn leanings_fitted_onto(&self, item: &ContextEvidence) -> Result<(Option<f64>, f64, bool), FeatureError> {
        let (scores, supported) = extract_action_features_for(item, &self.tables, self.heads(OwnClasses::Shared, None), |features| self.weighed(features))?;
        let answer = self.finish_prediction(&scores, supported);
        let own = self.leaning(item, &scores, &answer, true)?.map(|(_, lean)| lean);
        Ok((own, scores[1] - scores[0], own.is_none() && looks_again(item, &answer)))
    }

    /// How far this model leans in a question that a second look fitted onto it is asked (`looks_again`); None in any other.
    pub fn second_lean_fitted_onto(&self, item: &ContextEvidence) -> Result<Option<f64>, FeatureError> {
        let (_, lean, again) = self.leanings_fitted_onto(item)?;
        Ok(again.then_some(lean))
    }

    /// How far this model leans in a question that the last head of a class (`last_class`) fitted onto it is asked (`last_lean`); None
    /// in any other. Of the head that takes a conversion back, how far this model leans to a conversion of its it is asked about.
    pub fn last_lean_fitted_onto(&self, item: &ContextEvidence, class: &str) -> Result<Option<f64>, FeatureError> {
        if class == TAKE_BACK_FEATURE_PREFIX {
            return Ok(conversion_lean(item, &self.answered_with_the_last(item)?.0));
        }
        if class == SLIP_BACK_FEATURE_PREFIX {
            let answer = self.answered(item)?;
            return Ok(self.asks_of_slips(item, &answer)?.then(|| leaned(&answer)));
        }
        if class == WHOLE_FEATURE_PREFIX {
            return if whole_question(item, &self.tables)? { self.answered_in_a_text(item).map(|answer| Some(leaned(&answer))) } else { Ok(None) };
        }
        if self.asked_last(item) != Some(class) {
            return Ok(None);
        }
        Ok(last_lean(item, &self.answered_before_the_last(item)?, asked_whatever(class)))
    }

    /// The features of such a question as that head reads them, which reads it alone; None in any other. Apart from
    /// `features_fitted_onto`: a question of the class may be one of another head too, which is fitted on it as before.
    pub fn last_features_fitted_onto(&self, item: &ContextEvidence, class: &str) -> Result<Option<FeatureMap>, FeatureError> {
        let Some(lean) = self.last_lean_fitted_onto(item, class)? else { return Ok(None) };
        let heads = self.heads(OwnClasses::Shared, None);
        let heads = match class {
            TAKE_BACK_FEATURE_PREFIX => FittedHeads { take_back: Some(lean), ..heads },
            WHOLE_FEATURE_PREFIX => FittedHeads { whole: Some(lean), ..heads },
            SLIP_BACK_FEATURE_PREFIX => FittedHeads { slip_back: Some(lean), ..heads },
            _ => FittedHeads { last: Some(lean), ..heads },
        };
        extract_action_features_for(item, &self.tables, heads, FeatureArena::to_index_map).map(Some)
    }

    /// The features of a question as a model whose heads are fitted onto this one reads them, the heads of the own classes
    /// (`OwnClasses`) and the second look among them.
    pub fn features_fitted_onto(&self, item: &ContextEvidence) -> Result<FeatureMap, FeatureError> {
        let (own, lean, again) = self.leanings_fitted_onto(item)?;
        let second = again.then_some(lean);
        let own_classes = own.map_or(OwnClasses::Shared, |lean| OwnClasses::Alone { lean: Some(lean), sign_tails: true });
        extract_action_features_for(item, &self.tables, self.heads(own_classes, second), FeatureArena::to_index_map)
    }

    /// The answer of the scores; scores that are no numbers are no answer.
    #[must_use]
    pub fn prediction_of(&self, scores: &[f64; ACTION_COUNT], features: &FeatureMap) -> ContextPrediction {
        self.finish_prediction(scores, self.supports_features(features))
    }

    fn finish_prediction(&self, scores: &[f64; ACTION_COUNT], supported: bool) -> ContextPrediction {
        if !scores.iter().all(|score| score.is_finite()) {
            return self.unsupported();
        }
        let probabilities = softmax(scores);
        let selected = first_greatest(&probabilities);
        let mut action = ACTIONS[selected];
        if action == ContextAction::Convert && probabilities[selected] < self.conversion_threshold {
            action = ContextAction::Suggest;
        }
        if action == ContextAction::Keep && probabilities[1] >= CONTEXT_DOUBTFUL_KEEP_PROBABILITY {
            // A keep the model is unsure of, as sure as not of the other layout, is a suggestion too: nothing is
            // converted, and at a space the engine waits for the next word and asks again with it, the question the
            // model is trained on (the kept-neighbour question). `зк` after `принимай ` was kept at p=0.51 against 0.49
            // for `pr` and stayed; asked beside `и` the same model converts it at p=1.00.
            action = ContextAction::Suggest;
        }
        if !supported && matches!(action, ContextAction::Keep | ContextAction::Convert) {
            action = ContextAction::Suggest;
        }
        ContextPrediction { action, probability: probabilities[selected], probabilities, model_version: self.version.clone(), supported, doubted: false, latin_name: false, taken_back: false }
    }
}

/// Whether the second look is asked of a question that `answer`, the rest of the model's, is given: one of its class
/// (`second_question`) that the rest does not convert, or converts with doubt (`CONTEXT_SECOND_LOOK_DOUBTED_CONVERSION`).
/// Where the rest converts surely, the second look mostly took conversions back that were right: on the calibration of the
/// corpus of cycle v104 it left 100 conversions the pair of 0.82 makes (`Ds,` for `Вы,` alone in a field, `Fllbct` for the
/// name `Аддисе`), while the rehearsal rows it restored were words the rest had left as typed (`Oh.`, `Er,`, `UK.`) or
/// converted with doubt.
fn looks_again(item: &ContextEvidence, answer: &ContextPrediction) -> bool {
    (answer.action != ContextAction::Convert || answer.probability < CONTEXT_SECOND_LOOK_DOUBTED_CONVERSION)
        && second_question(&item.original, &item.alternative, &item.field.before, &item.literal_tail, &item.field.after, item.after_origin, item.revisit)
}

/// How far `answer`, what the rest of the model and the heads before it say, leans to the other reading in a question the head that
/// speaks last is asked: one that is not converted, or whose conversion the policy would refuse, its reading being no word
/// (`reads_as_a_word`), or any of a class whose head is asked `whatever` the answer; None in any other.
fn last_lean(item: &ContextEvidence, answer: &ContextPrediction, whatever: bool) -> Option<f64> {
    let asked = whatever || answer.action != ContextAction::Convert || !reads_as_a_word(&item.original, &item.alternative);
    asked.then(|| leaned(answer))
}

/// How far an answer leans to the other reading: converting against keeping, in the exponent.
fn leaned(answer: &ContextPrediction) -> f64 {
    let part = |place: usize| answer.probabilities[place].max(f64::MIN_POSITIVE).ln();
    part(1) - part(0)
}

/// The answer `own` of a head that leaves a word as typed. At its own space the word waits, and is asked about again beside the next one: the same keys are a
/// Russian word with a slip before a Russian one and a Latin word before a Latin one. Nothing but that settles it (`doubted`).
fn stays(item: &ContextEvidence, own: ContextPrediction) -> ContextPrediction {
    let waits = item.trigger == CorrectionTrigger::Space.as_str() && item.after_origin == AfterOrigin::None;
    ContextPrediction { action: if waits { ContextAction::Suggest } else { own.action }, doubted: waits, taken_back: true, ..own }
}

/// How far a conversion leans to the other reading that the head that takes one back is asked about (`take_back_question`); None where the
/// answer is no conversion or the question none of its own.
fn conversion_lean(item: &ContextEvidence, answer: &ContextPrediction) -> Option<f64> {
    (turns(answer.action, item) && take_back_question(item)).then(|| leaned(answer))
}

/// Whether the head that speaks last of a class is asked whatever the rest of the model answers.
fn asked_whatever(class: &str) -> bool {
    [LONE_KEYS_FEATURE_PREFIX, DIGIT_KEYS_FEATURE_PREFIX].contains(&class)
}

/// Whether the feature is of a head whose class may hold a reading with no letter the weights know.
fn reads_no_letters(name: &str) -> bool {
    [DIGIT_DOT_FEATURE_PREFIX, DIGIT_KEYS_FEATURE_PREFIX, LONE_KEYS_FEATURE_PREFIX, FEW_KEYS_FEATURE_PREFIX, UPPER_RUSSIAN_FEATURE_PREFIX, SERIAL_FEATURE_PREFIX, CLIPPED_FEATURE_PREFIX, REPLY_FEATURE_PREFIX, SIGN_KEY_FEATURE_PREFIX, KEYS_FEATURE_PREFIX, SIGN_TAIL_FEATURE_PREFIX, LATIN_KEYS_FEATURE_PREFIX, TAKE_BACK_FEATURE_PREFIX, WHOLE_FEATURE_PREFIX, SLIP_BACK_FEATURE_PREFIX].iter().any(|prefix| name.starts_with(prefix))
}

fn integer(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(number)) => number.as_i64(),
        _ => None,
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn prediction_of_and_supports_features_cover_all_paths() {
        let models_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/models");
        let tables = std::sync::Arc::new(TermTables::load(&models_dir).unwrap());
        let weights = WeightTable::from_entries([
            ("pair:a", [1.0, 0.0, 0.0, 0.0]),
            ("before:word:b", [1.0, 0.0, 0.0, 0.0]),
            ("after:word:c", [1.0, 0.0, 0.0, 0.0]),
            ("app:x", [1.0, 0.0, 0.0, 0.0]),
            ("source:char:0:1:a", [1.0, 0.0, 0.0, 0.0]),
            ("target:char:1:1:b", [1.0, 0.0, 0.0, 0.0]),
        ]);
        // v1 baseline support check.
        let mut v1 = ContextModel::new(weights.clone(), "context-v1-000000000000", 0.9, tables.clone());
        v1.feature_version = BASELINE_FEATURE_VERSION;
        for name in ["pair:a", "before:word:b", "after:word:c", "app:x"] {
            let mut f1 = FeatureMap::new();
            f1.insert(name.to_owned(), 1.0);
            assert!(v1.supports_features(&f1), "{name}");
        }
        assert!(!v1.supports_features(&FeatureMap::new()));
        // v3 regular & digit-dot signs_only support checks + NaN score handling.
        let v3 = ContextModel::new(weights, "context-v3-000000000000", 0.9, tables);
        let mut f3 = FeatureMap::new();
        f3.insert("source:char:0:1:a".to_owned(), 1.0);
        f3.insert("target:char:1:1:b".to_owned(), 1.0);
        assert!(v3.supports_features(&f3));
        assert!(v3.prediction_of(&[1.0, 0.0, 0.0, 0.0], &f3).supported);
        assert!(!v3.prediction_of(&[f64::NAN, 0.0, 0.0, 0.0], &f3).supported);
        let mut f_dd = FeatureMap::new();
        f_dd.insert(format!("{DIGIT_DOT_FEATURE_PREFIX}bias"), 1.0);
        f_dd.insert("source:char:0:1:a".to_owned(), 1.0);
        assert!(v3.supports_features(&f_dd));
        f_dd.insert("target:char:1:1:z".to_owned(), 1.0);
        assert!(!v3.supports_features(&f_dd));
        let (missing, _) = ContextModel::try_load(Path::new("/nonexistent-ks-context-models"));
        assert!(missing.is_none());
        // Direct `predict()` covering `DIGIT_DOT_FEATURE_PREFIX` (`signs_only`) path in arena loop.
        let mut dd_ev = ContextEvidence::new("2ю", "2.", 1, FieldContext::new("app", "1"));
        dd_ev.trigger = "space".to_owned();
        let _ = v3.predict(&dd_ev);
        // `one_typo_from_word` covering deletion, transposition, substitution, insertion, prefix-prune, and guards.
        let freqs = WordTable::from_pairs([("abcdefg", 100), ("planet", 100), ("world", 100)]);
        let lm = LanguageModel::new("en_US", freqs, "test", WordTable::default(), LanguageModel::disabled_speller());
        assert!(one_typo_from_word("planetz", &lm)); // deletion
        assert!(one_typo_from_word("palnet", &lm)); // transposition
        assert!(one_typo_from_word("plxnet", &lm)); // substitution
        assert!(one_typo_from_word("plane", &lm)); // trailing insertion (at end, len >= 5)
        assert!(one_typo_from_word("lanet", &lm)); // leading insertion (len >= 5)
        assert!(!one_typo_from_word("plzzz", &lm)); // prefix-prune break in loop 1
        assert!(!one_typo_from_word("abcdz", &lm)); // loop 2 trailing `split == word.len()` prune break
        assert!(!one_typo_from_word("abcde", &lm)); // loop 2 trailing `split == word.len()` continues (prefix of abcdefg)
        assert!(!one_typo_from_word("planet", &lm)); // already known
        assert!(!one_typo_from_word("pla'n", &lm)); // non-alpha kept by normalize
        assert!(!one_typo_from_word("Planet!", &lm)); // normalized differs from casefold
        assert!(!one_typo_from_word("hi", &lm)); // below CONTEXT_TYPO_MIN_CHARACTERS
    }
}
