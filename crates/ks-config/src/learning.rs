//! Switching rules the user added one by one in the rule window.
//!
//! A rule says what to do with a typed word that meets its condition: convert it to the other layout, or keep it as
//! typed. Nothing is written here unless the user pressed OK in the rule window, or erased a word the program converted
//! by itself and typed it again as first typed, which makes a "keep" rule of it (`detection.remember_retyped`): a manual
//! conversion, an undo or a cancelled correction teaches nothing on its own.

use crate::config::{UnreadFile, changeable};
use crate::constants::{
    LEARNING_FILE_NAME, LEARNING_STORE_BACKUP_SUFFIX, LEARNING_STORE_SCHEMA_VERSION, LEGACY_RULE_CONFIRMATIONS_REQUIRED, MAX_WORD_STROKES,
    USER_DATA_JSON_INDENT,
};
use crate::history::data_dir;
use crate::pycompat::create_parent;
use crate::pycompat::{decode_text, replace_text, with_name_suffix, with_suffix};
use indexmap::IndexMap;
use ks_text::json::{dumps, loads_lenient, ObjectOf, Tolerant};
use ks_text::pystr::{casefold, isdigit, isspace, strip};
use ks_text::{max_by_key_first, py_int, Indent, JsonOptions};
use serde::{Deserialize, Serialize};
use serde::de::IgnoredAny;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleMatch {
    Exact,
    Prefix,
    Contains,
}

impl RuleMatch {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            RuleMatch::Exact => "exact",
            RuleMatch::Prefix => "prefix",
            RuleMatch::Contains => "contains",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleAction {
    Convert,
    Keep,
}

impl RuleAction {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            RuleAction::Convert => "convert",
            RuleAction::Keep => "keep",
        }
    }
}

/// The order the rule window offers the conditions in, widest first. When several rules fit one word the most specific
/// decides, so the position is also the rank: a whole word before a beginning, a beginning before a part.
pub const RULE_MATCHES: [RuleMatch; 3] = [RuleMatch::Contains, RuleMatch::Prefix, RuleMatch::Exact];
pub const RULE_ACTIONS: [RuleAction; 2] = [RuleAction::Convert, RuleAction::Keep];

/// A rule the store refuses to keep (`InvalidRule`, a `ValueError`): the sentence the rule window shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidRule(pub String);

impl fmt::Display for InvalidRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for InvalidRule {}

/// What a store call can fail with: a refused rule, a file error, or the `ValueError` a legacy file's odd key makes.
#[derive(Debug)]
pub enum LearningError {
    Invalid(InvalidRule),
    Io(io::Error),
    /// A `ValueError` that the Python lets out of `load`: `int()` of a key that `isdigit` calls a number (`²:word`).
    Value(String),
}

impl fmt::Display for LearningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LearningError::Invalid(error) => error.fmt(f),
            LearningError::Io(error) => error.fmt(f),
            LearningError::Value(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for LearningError {}

impl From<InvalidRule> for LearningError {
    fn from(error: InvalidRule) -> Self {
        LearningError::Invalid(error)
    }
}

impl From<io::Error> for LearningError {
    fn from(error: io::Error) -> Self {
        LearningError::Io(error)
    }
}

/// One rule as the rule window and the settings list show it.
///
/// `pattern` is the text as typed in `source_group`'s layout: the same keys typed in the other layout are a different
/// word and need their own rule. `target_group` is the layout a `convert` rule switches to; a `keep` rule names it too,
/// as the layout the word is not taken to.
///
/// This is also the record of the file: the fields in the file's order. A broken rule of the file is no rule:
/// the record is read tolerantly, one rule at a time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnedRule {
    pub pattern: String,
    pub source_group: i64,
    pub target_group: i64,
    pub action: RuleAction,
    #[serde(rename = "match")]
    pub r#match: RuleMatch,
    #[serde(default)]
    pub case_sensitive: bool,
}

/// `(source_group, match, case_sensitive, key)`: two rules with one identity cannot both exist.
pub type RuleIdentity = (i64, RuleMatch, bool, String);

impl LearnedRule {
    /// `LearnedRule(pattern, source, target)`: a whole-word, case-insensitive "convert" rule.
    #[must_use]
    pub fn new(pattern: &str, source_group: i64, target_group: i64) -> LearnedRule {
        LearnedRule {
            pattern: pattern.to_string(),
            source_group,
            target_group,
            action: RuleAction::Convert,
            r#match: RuleMatch::Exact,
            case_sensitive: false,
        }
    }

    #[must_use]
    pub fn key(&self) -> String {
        if self.case_sensitive { self.pattern.clone() } else { casefold(&self.pattern) }
    }

    /// Two rules with one identity cannot both exist: the later replaces the earlier.
    #[must_use]
    pub fn identity(&self) -> RuleIdentity {
        (self.source_group, self.r#match, self.case_sensitive, self.key())
    }

    #[must_use]
    pub fn matches(&self, word: &str) -> bool {
        let text = if self.case_sensitive { word.to_string() } else { casefold(word) };
        let key = self.key();
        match self.r#match {
            RuleMatch::Exact => text == key,
            RuleMatch::Prefix => text.starts_with(&key),
            RuleMatch::Contains => text.contains(&key),
        }
    }

    /// Whether a word that begins with `prefix` can still meet this rule.
    ///
    /// A rule on a part of the word can be met by letters not typed yet, so it answers yes only once the typed letters
    /// already lead into the part.
    #[must_use]
    pub fn may_match_continuation(&self, prefix: &str) -> bool {
        let text = if self.case_sensitive { prefix.to_string() } else { casefold(prefix) };
        let key = self.key();
        match self.r#match {
            RuleMatch::Exact => key.starts_with(&text),
            RuleMatch::Prefix => key.starts_with(&text) || text.starts_with(&key),
            RuleMatch::Contains => {
                text.contains(&key)
                    || text.char_indices().any(|(start, _)| key.starts_with(text.get(start..).unwrap_or_default()))
                    // range(len(text)) starts at every character, and never at the end: no empty suffix.
            }
        }
    }

    /// `(rank of the condition, length of the pattern, is a "keep" rule)`: the greater decides.
    #[must_use]
    pub fn specificity(&self) -> (usize, usize, bool) {
        let rank = RULE_MATCHES.iter().position(|item| *item == self.r#match).expect("a known condition");
        (rank, self.pattern.chars().count(), self.action == RuleAction::Keep)
    }
}

/// Raise `InvalidRule` for a rule that cannot work as intended.
pub fn validate_rule(rule: &LearnedRule) -> Result<(), InvalidRule> {
    let refuse = |text: &str| Err(InvalidRule(text.to_string()));
    if rule.pattern.is_empty() || rule.pattern != strip(&rule.pattern) {
        return refuse("Сочетание букв не может быть пустым или начинаться и кончаться пробелом");
    }
    if rule.pattern.chars().any(|character| isspace(&character.to_string())) {
        return refuse("Сочетание букв набирается одним словом, без пробелов");
    }
    if !rule.pattern.chars().any(ks_text::ucd::isalpha) {
        return refuse("В сочетании нужна хотя бы одна буква");
    }
    if rule.pattern.chars().count() > MAX_WORD_STROKES {
        return refuse("Сочетание длиннее самого длинного слова, которое отслеживает KeySwitch");
    }
    if rule.source_group == rule.target_group || rule.source_group.min(rule.target_group) < 0 {
        return refuse("Правило должно связывать две разные раскладки");
    }
    // The action and the condition are enums: "Неизвестное условие или действие правила" cannot happen.
    Ok(())
}

/// `rules` of a learning file: a list of rules since schema 3, a table of counters before it.
#[derive(Deserialize)]
#[serde(untagged)]
enum RulesField {
    List(Vec<Tolerant<ObjectOf<LearnedRule>>>),
    Table(IndexMap<String, Tolerant<ObjectOf<LegacyCounter>>>),
    Other(IgnoredAny),
}

/// A counter of a legacy file: a word counted towards a rule, and the layout it would have gone to.
#[derive(Deserialize)]
struct LegacyCounter {
    target_group: i64,
    #[serde(default)]
    confirmations: i64,
}

/// `rejections` of a legacy file: the layouts a word was forbidden to go to.
#[derive(Deserialize)]
#[serde(untagged)]
enum RejectionsField {
    Table(IndexMap<String, Tolerant<Vec<Tolerant<i64>>>>),
    Other(IgnoredAny),
}

/// A learning file as `load` looks at it: every part may be anything else in a file edited by hand, and is then no part.
#[derive(Deserialize)]
pub struct LearningFile {
    rules: Option<RulesField>,
    rejections: Option<RejectionsField>,
}

impl LearningFile {
    fn is_legacy(&self) -> bool {
        matches!(self.rules, Some(RulesField::Table(_))) || matches!(self.rejections, Some(RejectionsField::Table(_)))
    }
}

/// The file as it is written: its schema, then the rules in their order.
#[derive(Serialize)]
struct SavedRules<'a> {
    schema_version: i64,
    rules: &'a [LearnedRule],
}

/// `(group, word)` of a legacy key `"<digits>:<word>"`.
fn legacy_identity(key: &str) -> Result<Option<(i64, String)>, LearningError> {
    let Some((group, word)) = key.split_once(':') else { return Ok(None) };
    if !isdigit(group) {
        return Ok(None);
    }
    // isdigit() is true for `²` and its kind, and int() of them raises ValueError, which nothing in the Python catches.
    match py_int(group) {
        Some(number) => Ok(i64::try_from(number).ok().map(|number| (number, word.to_string()))),
        None => Err(LearningError::Value(format!("invalid literal for int() with base 10: {group:?}"))),
    }
}

/// Rules from a learning file of schema 2 and older.
///
/// Such a file kept a counter per word and a list of forbidden directions. A word whose counter had reached the
/// threshold acted as a rule and stays one, as a whole-word "convert" rule; a forbidden direction becomes a whole-word
/// "keep" rule. A counter still short of the threshold never acted and is not carried over: the old versions wrote one
/// on every manual conversion, without asking.
pub fn migrate_legacy(payload: &LearningFile, confirmations_required: i64) -> Result<Vec<LearnedRule>, LearningError> {
    let mut rules: Vec<LearnedRule> = Vec::new();
    if let Some(RulesField::Table(stored)) = &payload.rules {
        for (key, value) in stored {
            let Some(identity) = legacy_identity(key)? else { continue };
            let Some(ObjectOf(counter)) = value.as_read() else { continue };
            if counter.confirmations < confirmations_required.max(1) {
                continue;
            }
            rules.push(LearnedRule::new(&identity.1, identity.0, counter.target_group));
        }
    }
    if let Some(RejectionsField::Table(rejections)) = &payload.rejections {
        for (key, value) in rejections {
            let Some(identity) = legacy_identity(key)? else { continue };
            let Some(targets) = value.as_read() else { continue };
            for target in targets.iter().filter_map(Tolerant::as_read) {
                let mut rule = LearnedRule::new(&identity.1, identity.0, *target);
                rule.action = RuleAction::Keep;
                rules.push(rule);
            }
        }
    }
    // dict keyed by identity: the first place of an identity stays, the last "keep" (or first rule) is its value.
    let mut valid: Vec<(RuleIdentity, LearnedRule)> = Vec::new();
    for rule in rules {
        if validate_rule(&rule).is_err() {
            continue;
        }
        let identity = rule.identity();
        match valid.iter_mut().find(|(held, _)| *held == identity) {
            // A word both forced and forbidden ended up untouched by the old engine (the forbidden direction removed
            // the rule): the "keep" rule says that.
            Some(slot) => {
                if rule.action == RuleAction::Keep {
                    slot.1 = rule;
                }
            }
            None => valid.push((identity, rule)),
        }
    }
    Ok(valid.into_iter().map(|(_, rule)| rule).collect())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct State {
    rules: Vec<LearnedRule>,
    migrated: usize,
    /// Whether the last save failed: the file holds other rules than these.
    unsaved: bool,
}

/// Persist the user's switching rules in `learning.json`.
///
/// `legacy_confirmations` is the threshold an older learning file was used with; it only decides which of its counters
/// were rules when the file is converted to the current schema.
pub struct LearningStore {
    pub path: PathBuf,
    legacy_confirmations: i64,
    state: Mutex<State>,
    unread: UnreadFile,
}

impl LearningStore {
    /// `LearningStore(path, legacy_confirmations=...)`; the file is read at once, or later when it cannot be read now
    /// (`UnreadFile`).
    pub fn new(path: Option<PathBuf>, legacy_confirmations: Option<i64>) -> Result<LearningStore, LearningError> {
        let store = LearningStore {
            path: path.unwrap_or_else(|| data_dir().join(LEARNING_FILE_NAME)),
            legacy_confirmations: legacy_confirmations.unwrap_or(LEGACY_RULE_CONFIRMATIONS_REQUIRED),
            state: Mutex::new(State { rules: Vec::new(), migrated: 0, unsaved: false }),
            unread: UnreadFile::default(),
        };
        match store.load() {
            Ok(()) | Err(LearningError::Io(_)) => Ok(store),
            Err(error) => Err(error),
        }
    }

    /// How many rules the last load carried over from an older file.
    pub fn migrated(&self) -> usize {
        lock(&self.state).migrated
    }

    /// Where an unreadable learning file was moved, if anywhere.
    pub fn unreadable(&self) -> Option<PathBuf> {
        self.unread.aside()
    }

    pub fn load(&self) -> Result<(), LearningError> {
        self.load_locked(&mut lock(&self.state))
    }

    /// Do what could not be done with the file before: read it, or save the rules in force. An error: not yet.
    pub fn recover(&self) -> io::Result<()> {
        let mut state = lock(&self.state);
        if self.unread.waits() {
            self.load_locked(&mut state).map_err(|error| if let LearningError::Io(error) = error { error } else { io::Error::other(error.to_string()) })
        } else if state.unsaved {
            self.save_locked(&mut state)
        } else {
            Ok(())
        }
    }

    /// The rules for a change, with the file read first if it could not be read before.
    fn state_to_change(&self) -> io::Result<MutexGuard<'_, State>> {
        if self.unread.waits() {
            changeable(self.recover())?;
        }
        Ok(lock(&self.state))
    }

    fn load_locked(&self, state: &mut State) -> Result<(), LearningError> {
        let raw = self.unread.read(&self.path)?;
        state.rules = Vec::new();
        state.unsaved = false;
        let Some(raw) = raw else {
            return Ok(());
        };
        // utf-8-sig: Notepad saves UTF-8 with a byte order mark, which json rejects.
        let payload = decode_text(&raw, true).and_then(|text| loads_lenient::<ObjectOf<LearningFile>>(text.as_bytes()).ok()).map(|file| file.0);
        if let Some(LearningFile { rules: Some(RulesField::List(stored)), .. }) = payload {
            for rule in stored.into_iter().filter_map(Tolerant::into_read) {
                let ObjectOf(rule) = rule;
                if validate_rule(&rule).is_ok() {
                    Self::insert(&mut state.rules, rule);
                }
            }
            return Ok(());
        }
        let Some(payload) = payload.filter(LearningFile::is_legacy) else {
            // The next rule would save over the file: keep the user's rules aside.
            return Ok(self.unread.set_aside(&self.path)?);
        };
        for rule in migrate_legacy(&payload, self.legacy_confirmations)? {
            Self::insert(&mut state.rules, rule);
        }
        state.migrated = state.rules.len();
        let backup = with_name_suffix(&self.path, LEARNING_STORE_BACKUP_SUFFIX);
        let saved: io::Result<()> = (|| {
            if !backup.exists() {
                std::fs::write(&backup, &raw)?;
            }
            self.save_locked(state)
        })();
        // An OSError here ends the load; the rules are kept in memory.
        let _ = saved;
        Ok(())
    }

    /// The rules in force are what is saved, whether or not this one works out: a rule removed while the file could not be
    /// written was back after a restart, and removing it again found nothing to remove and wrote nothing.
    fn save_locked(&self, state: &mut State) -> io::Result<()> {
        state.unsaved = true;
        self.unread.before_save(&self.path)?;
        create_parent(&self.path)?;
        let temporary = with_suffix(&self.path, ".json.tmp");
        let options =
            JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(USER_DATA_JSON_INDENT)), ..JsonOptions::default() };
        let mut text = dumps(&SavedRules { schema_version: LEARNING_STORE_SCHEMA_VERSION, rules: &state.rules }, &options);
        text.push('\n');
        replace_text(&self.path, &temporary, &text)?;
        state.unsaved = false;
        Ok(())
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_locked(&mut *self.state_to_change()?)
    }

    fn insert(rules: &mut Vec<LearnedRule>, rule: LearnedRule) {
        let identity = rule.identity();
        rules.retain(|item| item.identity() != identity);
        rules.push(rule);
    }

    /// Every rule, in the order the settings list shows them.
    pub fn rules(&self) -> Vec<LearnedRule> {
        let mut stored = lock(&self.state).rules.clone();
        // A stable sort on (pattern.casefold(), source_group, match as text, case_sensitive).
        stored.sort_by(|a, b| {
            casefold(&a.pattern)
                .cmp(&casefold(&b.pattern))
                .then(a.source_group.cmp(&b.source_group))
                .then(a.r#match.as_str().cmp(b.r#match.as_str()))
                .then(a.case_sensitive.cmp(&b.case_sensitive))
        });
        stored
    }

    pub fn count(&self) -> usize {
        lock(&self.state).rules.len()
    }

    /// Keep a rule; one with the same pattern and condition is replaced.
    pub fn add_rule(&self, rule: LearnedRule) -> Result<LearnedRule, LearningError> {
        validate_rule(&rule)?;
        let mut state = self.state_to_change()?;
        Self::insert(&mut state.rules, rule.clone());
        self.save_locked(&mut state)?;
        Ok(rule)
    }

    /// Store an edited rule in place of the one the user opened.
    pub fn replace_rule(&self, old: &LearnedRule, new: LearnedRule) -> Result<LearnedRule, LearningError> {
        validate_rule(&new)?;
        let mut state = self.state_to_change()?;
        state.rules.retain(|item| item != old);
        Self::insert(&mut state.rules, new.clone());
        self.save_locked(&mut state)?;
        Ok(new)
    }

    /// Forget one rule; true when it was there.
    pub fn remove_rule(&self, rule: &LearnedRule) -> io::Result<bool> {
        let mut state = self.state_to_change()?;
        let before = state.rules.len();
        state.rules.retain(|item| item != rule);
        let found = state.rules.len() != before;
        // Nothing to remove here says nothing of a file that holds other rules than these.
        if found || state.unsaved {
            self.save_locked(&mut state)?;
        }
        Ok(found)
    }

    pub fn clear(&self) -> io::Result<()> {
        let mut state = self.state_to_change()?;
        state.rules = Vec::new();
        self.save_locked(&mut state)
    }

    /// The rule that decides about `word` typed in `source_group`, if any.
    pub fn r#match(&self, source_group: i64, word: &str) -> Option<LearnedRule> {
        if word.is_empty() {
            return None;
        }
        let fitting: Vec<LearnedRule> = lock(&self.state)
            .rules
            .iter()
            .filter(|rule| rule.source_group == source_group && rule.matches(word))
            .cloned()
            .collect();
        max_by_key_first(fitting, LearnedRule::specificity)
    }

    pub fn forced_target(&self, source_group: i64, word: &str) -> Option<i64> {
        self.r#match(source_group, word).filter(|rule| rule.action == RuleAction::Convert).map(|rule| rule.target_group)
    }

    pub fn keeps(&self, source_group: i64, word: &str) -> bool {
        self.r#match(source_group, word).is_some_and(|rule| rule.action == RuleAction::Keep)
    }

    /// Whether a "keep" rule may still apply once the word started by `prefix` ends.
    pub fn keeps_continuation(&self, source_group: i64, prefix: &str) -> bool {
        lock(&self.state).rules.iter().any(|rule| {
            rule.action == RuleAction::Keep && rule.source_group == source_group && rule.may_match_continuation(prefix)
        })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn errors_say_what_happened() {
        assert_eq!(LearningError::Value("x".to_owned()).to_string(), "x");
        let io_error = LearningError::from(io::Error::other("disk"));
        assert_eq!(io_error.to_string(), "disk");
        assert!(!LearningError::Invalid(InvalidRule("bad".to_owned())).to_string().is_empty());
        assert_eq!(InvalidRule("bad".to_owned()).to_string(), "bad");
    }

    #[test]
    fn a_folder_in_place_of_the_file_is_an_unreadable_file() {
        let folder = directory("folder").join("learning.json");
        std::fs::create_dir_all(&folder).unwrap();
        let store = LearningStore::new(Some(folder.clone()), None).unwrap();
        assert!(store.rules().is_empty() && store.unreadable().is_some_and(|aside| aside.is_dir()));
        store.save().unwrap();
        assert!(folder.is_file());
    }

    #[test]
    fn an_old_file_with_a_broken_list_and_a_backup_already_there() {
        let folder = directory("legacy-broken");
        let file = folder.join("learning.json");
        std::fs::write(&file, r#"{"schema_version": 2, "rules": {"0:слово": {"target_group": 1, "confirmations": 9}, "00:слово": {"target_group": 1, "confirmations": 9}}, "rejections": {"0:другое": 1, "0:третье": [1]}}"#).unwrap();
        let backup = with_name_suffix(&file, LEARNING_STORE_BACKUP_SUFFIX);
        std::fs::write(&backup, "kept").unwrap();
        let store = LearningStore::new(Some(file), None).unwrap();
        assert_eq!(store.rules().len(), 2);
        assert_eq!(std::fs::read_to_string(backup).unwrap(), "kept");
    }

    fn directory(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!("ks-learning-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn rule(pattern: &str, matching: RuleMatch, action: RuleAction) -> LearnedRule {
        LearnedRule { pattern: pattern.into(), source_group: 0, target_group: 1, action, r#match: matching, case_sensitive: false }
    }

    #[test]
    fn the_names_of_the_actions_are_those_of_the_file() {
        assert_eq!((RuleAction::Convert.as_str(), RuleAction::Keep.as_str()), ("convert", "keep"));
    }

    #[test]
    fn conditions() {
        let exact = rule("Abc", RuleMatch::Exact, RuleAction::Convert);
        assert!(exact.matches("ABC") && !exact.matches("abcd"));
        assert!(rule("ab", RuleMatch::Prefix, RuleAction::Keep).matches("abcd"));
        assert!(rule("bc", RuleMatch::Contains, RuleAction::Keep).matches("abcd"));
        let sensitive = LearnedRule { case_sensitive: true, ..exact.clone() };
        assert!(!sensitive.matches("abc") && sensitive.matches("Abc"));
        let part = rule("tion", RuleMatch::Contains, RuleAction::Keep);
        assert!(part.may_match_continuation("xxti") && part.may_match_continuation("xtion") && !part.may_match_continuation("zz"));
        assert!(rule("abc", RuleMatch::Prefix, RuleAction::Keep).may_match_continuation("abcdef"));
        assert!(rule("abc", RuleMatch::Exact, RuleAction::Keep).may_match_continuation("ab"));
        assert!(!rule("abc", RuleMatch::Exact, RuleAction::Keep).may_match_continuation("abd"));
    }

    #[test]
    fn rules_that_cannot_work_are_refused() {
        let ok = rule("abc", RuleMatch::Exact, RuleAction::Convert);
        assert!(validate_rule(&ok).is_ok());
        for pattern in ["", " abc", "a b", "123", &"x".repeat(257)] {
            assert!(validate_rule(&rule(pattern, RuleMatch::Exact, RuleAction::Convert)).is_err(), "{pattern:?}");
        }
        assert!(validate_rule(&LearnedRule { target_group: 0, ..ok.clone() }).is_err());
        assert!(validate_rule(&LearnedRule { source_group: -1, target_group: 2, ..ok }).is_err());
    }

    #[test]
    fn kept_replaced_forgotten_and_the_most_specific_decides() {
        let path = directory("kept").join("learning.json");
        let store = LearningStore::new(Some(path.clone()), None).unwrap();
        store.add_rule(rule("ghbdtn", RuleMatch::Exact, RuleAction::Convert)).unwrap();
        store.add_rule(rule("ghb", RuleMatch::Prefix, RuleAction::Keep)).unwrap();
        store.add_rule(rule("hb", RuleMatch::Contains, RuleAction::Keep)).unwrap();
        assert_eq!(store.count(), 3);
        assert_eq!(store.r#match(0, "GHBDTN").unwrap().pattern, "ghbdtn");
        assert_eq!(store.forced_target(0, "ghbdtn"), Some(1));
        assert!(store.keeps(0, "ghbxyz") && !store.keeps(1, "ghbxyz"));
        assert!(store.keeps_continuation(0, "gh"));
        assert!(store.r#match(0, "").is_none());
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        assert!(text.starts_with("{\n  \"schema_version\": 3,\n  \"rules\": [\n    {\n      \"pattern\": \"ghbdtn\","));
        let again = LearningStore::new(Some(path), None).unwrap();
        assert_eq!(again.rules(), store.rules());
        assert_eq!(again.rules()[0].pattern, "ghb");
        assert!(again.remove_rule(&rule("hb", RuleMatch::Contains, RuleAction::Keep)).unwrap());
        assert!(!again.remove_rule(&rule("hb", RuleMatch::Contains, RuleAction::Keep)).unwrap());
        again.clear().unwrap();
        assert_eq!(again.count(), 0);
    }

    #[test]
    fn a_foreign_file_is_kept_aside_and_a_bom_is_read() {
        let dir = directory("foreign");
        let path = dir.join("learning.json");
        std::fs::write(&path, "[1, 2]").unwrap();
        let store = LearningStore::new(Some(path.clone()), None).unwrap();
        assert_eq!(store.count(), 0);
        assert!(store.unreadable().is_some() && !path.exists());
        let mut with_bom = b"\xEF\xBB\xBF".to_vec();
        with_bom.extend_from_slice(br#"{"schema_version": 3, "rules": [{"pattern": "abc", "source_group": 0, "target_group": 1, "action": "keep", "match": "prefix"}, {"pattern": "bad pattern"}, 5]}"#);
        std::fs::write(&path, with_bom).unwrap();
        let store = LearningStore::new(Some(path), None).unwrap();
        assert_eq!(store.rules(), vec![rule("abc", RuleMatch::Prefix, RuleAction::Keep)]);
    }

    #[test]
    fn an_old_file_becomes_rules_and_is_kept_aside() {
        let dir = directory("legacy");
        let path = dir.join("learning.json");
        let old = r#"{"schema_version":2,"rules":{"0:ghbdtn":{"target_group":1,"confirmations":3},"0:cold":{"target_group":1,"confirmations":1},"bad":{},"1:ПРИВЕТ":{"target_group":0}},"rejections":{"0:ghbdtn":[1],"1:xx":[0,"z"]}}"#;
        std::fs::write(&path, old).unwrap();
        let store = LearningStore::new(Some(path.clone()), None).unwrap();
        // ghbdtn is forced and forbidden: the "keep" rule stands, in the place of the first.
        assert_eq!(store.migrated(), 2);
        let rules = store.rules();
        assert_eq!(rules.iter().map(|r| (r.pattern.as_str(), r.action)).collect::<Vec<_>>(), [("ghbdtn", RuleAction::Keep), ("xx", RuleAction::Keep)]);
        assert_eq!(std::fs::read_to_string(dir.join("learning.json.v2-backup")).unwrap(), old);
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"schema_version\": 3"));
    }

    #[test]
    fn a_hand_edited_rule_is_read_as_far_as_it_can_be() {
        let dir = directory("tolerant");
        let path = dir.join("learning.json");
        // A list in place of a record is no rule, however its values line up; a key written twice keeps its last value,
        // as a dict does; a broken rule goes and the rest stay; a rule that cannot work is dropped.
        std::fs::write(&path, r#"{"schema_version": 3, "rules": [
            ["list", 0, 1, "keep", "prefix"],
            {"pattern": "first", "pattern": "word", "source_group": 0, "target_group": 1, "action": "keep", "match": "prefix"},
            {"pattern": "float", "source_group": 0.0, "target_group": 1, "action": "keep", "match": "prefix"},
            {"pattern": "flag", "source_group": true, "target_group": 1, "action": "keep", "match": "prefix"},
            {"pattern": "other", "source_group": 0, "target_group": 1, "action": "drop", "match": "prefix"},
            {"pattern": "with space", "source_group": 0, "target_group": 1, "action": "keep", "match": "prefix"},
            {"pattern": "same", "source_group": 0, "target_group": 0, "action": "keep", "match": "prefix"}
        ]}"#).unwrap();
        let store = LearningStore::new(Some(path), None).unwrap();
        assert_eq!(store.rules(), vec![rule("word", RuleMatch::Prefix, RuleAction::Keep)]);
    }

    #[test]
    fn what_is_neither_a_list_nor_a_table_of_rules_is_set_aside() {
        for text in ["{}", r#"{"rules": 5}"#, r#"{"rules": null}"#, r#"{"rejections": []}"#, "7", r#"[["word"]]"#] {
            let path = directory("neither").join("learning.json");
            std::fs::write(&path, text).unwrap();
            let store = LearningStore::new(Some(path.clone()), None).unwrap();
            assert_eq!((store.count(), store.unreadable().is_some(), path.exists()), (0, true, false), "{text}");
        }
    }

    #[test]
    fn a_table_of_rejections_alone_makes_an_old_file() {
        let path = directory("rejections").join("learning.json");
        std::fs::write(&path, r#"{"rejections": {"0:слово": [1, 1.0, true, "x"]}, "rules": null}"#).unwrap();
        let store = LearningStore::new(Some(path), None).unwrap();
        assert_eq!(store.migrated(), 1);
        assert_eq!(store.rules()[0].action, RuleAction::Keep);
    }

    #[test]
    fn the_rules_are_written_key_by_key_as_they_were() {
        let path = directory("bytes").join("learning.json");
        let store = LearningStore::new(Some(path.clone()), None).unwrap();
        store.add_rule(LearnedRule { case_sensitive: true, ..rule("Слово", RuleMatch::Contains, RuleAction::Keep) }).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n"),
            "{\n  \"schema_version\": 3,\n  \"rules\": [\n    {\n      \"pattern\": \"Слово\",\n      \"source_group\": 0,\n      \"target_group\": 1,\n      \"action\": \"keep\",\n      \"match\": \"contains\",\n      \"case_sensitive\": true\n    }\n  ]\n}\n"
        );
    }

    #[test]
    fn a_legacy_key_that_isdigit_but_is_no_int_stops_the_load() {
        let dir = directory("superscript");
        let path = dir.join("learning.json");
        std::fs::write(&path, r#"{"rules": {"²:word": {"target_group": 1, "confirmations": 5}}}"#).unwrap();
        assert!(matches!(LearningStore::new(Some(path), None), Err(LearningError::Value(_))));
    }
}
