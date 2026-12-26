//! The text expander: abbreviations the user defines, each expanding into a text of one or more lines, with the date, the
//! time and the content of the clipboard put in where the text says so.
//!
//! The engine keeps what was typed since the last space (`EngineCore::snippet_keys`) and asks [`SnippetStore::find`] at a
//! space, a sign, Enter or Tab whether it ends with an abbreviation; [`render_snippet`] gives the text that takes its place.

use crate::config::UnreadFile;
use crate::constants::{
    SNIPPET_CLIPBOARD_NAMES, SNIPPET_DATETIME_FORMAT, SNIPPET_DATETIME_NAMES, SNIPPET_DATE_FIELDS, SNIPPET_DATE_FORMAT,
    SNIPPET_DATE_NAMES, SNIPPET_MAX_CHARACTERS, SNIPPET_NAME_MAX_CHARACTERS, SNIPPET_NAME_MIN_CHARACTERS, SNIPPET_OPENING_SIGNS, SNIPPET_SHORT_YEAR_MODULUS, SNIPPET_TIME_FORMAT, SNIPPET_TIME_NAMES,
    SNIPPET_TRIGGER_MAX_CHARACTERS, SNIPPETS_FILE_NAME, SNIPPETS_STORE_SCHEMA_VERSION, SNIPPETS_WRITE_SUFFIX,
    USER_DATA_JSON_INDENT,
};
use crate::history::data_dir;
use crate::logsetup::{LocalTime, warning};
use crate::pycompat::{create_parent, decode_text, replace_text, with_name_suffix};
use ks_cast::To as _;
use ks_text::json::{ObjectOf, Tolerant, dumps, loads_lenient};
use ks_text::pystr::casefold;
use ks_text::{Indent, JsonOptions};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

const LOGGER_NAME: &str = "keyswitch.snippets";

fn default_true() -> bool {
    true
}

/// One abbreviation: `trigger` typed and followed by a space, a sign, Enter or Tab becomes the text of `replacement`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub trigger: String,
    pub replacement: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Snippet {
    #[must_use]
    pub fn new(trigger: &str, replacement: &str) -> Snippet {
        Snippet { trigger: trigger.to_owned(), replacement: replacement.to_owned(), enabled: true }
    }
}

/// Why an abbreviation or its text cannot be kept: the message says it to the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidSnippet(pub String);

impl fmt::Display for InvalidSnippet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for InvalidSnippet {}

/// Why the list of abbreviations was not changed.
#[derive(Debug)]
pub enum SnippetError {
    Invalid(InvalidSnippet),
    /// Another abbreviation of the list is written so: saving would overwrite it (`SnippetStore::save`).
    Taken(String),
    /// No abbreviation of the list is written so (`SnippetStore::rename`): it was removed meanwhile.
    Missing(String),
    Io(io::Error),
}

impl fmt::Display for SnippetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SnippetError::Invalid(error) => error.fmt(formatter),
            SnippetError::Taken(trigger) => write!(formatter, "Сокращение «{trigger}» уже есть в списке: чтобы изменить его, откройте его, а новое назовите иначе"),
            SnippetError::Missing(trigger) => write!(formatter, "Сокращения «{trigger}» больше нет в списке"),
            SnippetError::Io(error) => write!(formatter, "Файл сокращений не записан: {error}"),
        }
    }
}

impl std::error::Error for SnippetError {}

impl From<InvalidSnippet> for SnippetError {
    fn from(error: InvalidSnippet) -> Self {
        SnippetError::Invalid(error)
    }
}

impl From<io::Error> for SnippetError {
    fn from(error: io::Error) -> Self {
        SnippetError::Io(error)
    }
}

/// CRLF and CR line endings as LF.
#[must_use]
pub fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// `text` without the control characters an expansion never types: a line break is kept, everything else of the kind
/// (a tab, a Backspace, an escape) is dropped. Typed as a key, a tab moves to the next field and a Backspace erases; even
/// pasted, such characters are commands of a terminal.
#[must_use]
pub fn without_controls(text: &str) -> String {
    normalize_newlines(text).chars().filter(|character| *character == '\n' || !character.is_control()).collect()
}

/// The abbreviation and its text as they are kept, or why they cannot be.
///
/// The abbreviation is one run of characters without spaces and control characters, up to
/// `SNIPPET_TRIGGER_MAX_CHARACTERS`. The text is not empty, its line endings are LF and it is no longer than
/// `SNIPPET_MAX_CHARACTERS`.
pub fn validate_snippet(trigger: &str, replacement: &str) -> Result<(String, String), InvalidSnippet> {
    let trigger = trigger.trim();
    if trigger.is_empty() {
        return Err(InvalidSnippet("Укажите сокращение".to_owned()));
    }
    if trigger.chars().any(|character| character.is_whitespace() || character.is_control()) {
        return Err(InvalidSnippet("В сокращении не может быть пробелов и переносов строк".to_owned()));
    }
    if trigger.chars().count() > SNIPPET_TRIGGER_MAX_CHARACTERS {
        return Err(InvalidSnippet(format!("Сокращение длиннее {SNIPPET_TRIGGER_MAX_CHARACTERS} символов")));
    }
    let replacement = normalize_newlines(replacement);
    if replacement.is_empty() {
        return Err(InvalidSnippet("Укажите текст подстановки".to_owned()));
    }
    if replacement.chars().count() > SNIPPET_MAX_CHARACTERS {
        return Err(InvalidSnippet(format!("Текст подстановки длиннее {SNIPPET_MAX_CHARACTERS} символов")));
    }
    Ok((trigger.to_owned(), replacement))
}

/// A part of a moment that `{date:…}` can write (`SNIPPET_DATE_FIELDS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatePart {
    Year,
    /// The year modulo `SNIPPET_SHORT_YEAR_MODULUS`.
    ShortYear,
    Month,
    Day,
    Hour,
    Minute,
    Second,
}

impl DatePart {
    fn of(self, now: &LocalTime) -> i32 {
        match self {
            DatePart::Year => now.year,
            DatePart::ShortYear => now.year.rem_euclid(SNIPPET_SHORT_YEAR_MODULUS),
            DatePart::Month => now.month.to(),
            DatePart::Day => now.day.to(),
            DatePart::Hour => now.hour.to(),
            DatePart::Minute => now.minute.to(),
            DatePart::Second => now.second.to(),
        }
    }
}

/// `pattern` with each of the letters of `SNIPPET_DATE_FIELDS` replaced by that part of `now`; anything else stays.
fn format_date_pattern(pattern: &str, now: &LocalTime) -> String {
    let mut output = String::with_capacity(pattern.len());
    let mut rest = pattern;
    'characters: while let Some(character) = rest.chars().next() {
        for (letters, part, digits) in SNIPPET_DATE_FIELDS {
            if let Some(after) = rest.strip_prefix(letters) {
                let value = part.of(now);
                output.push_str(&format!("{value:0digits$}"));
                rest = after;
                continue 'characters;
            }
        }
        output.push(character);
        rest = rest.get(character.len_utf8()..).unwrap_or_default();
    }
    output
}

#[derive(PartialEq, Eq)]
enum Placeholder<'a> {
    Date(Option<&'a str>),
    Time,
    DateTime,
    Clipboard,
}

fn parse_placeholder(inner: &str) -> Option<Placeholder<'_>> {
    let (raw_name, argument) = match inner.split_once(':') {
        Some((name, argument)) => (name.trim(), Some(argument)),
        None => (inner.trim(), None),
    };
    let name = casefold(raw_name);
    let named = |names: [&str; 2]| names.contains(&name.as_str());
    if named(SNIPPET_DATE_NAMES) {
        return Some(Placeholder::Date(argument));
    }
    if argument.is_some() {
        return None;
    }
    if named(SNIPPET_TIME_NAMES) {
        Some(Placeholder::Time)
    } else if named(SNIPPET_DATETIME_NAMES) {
        Some(Placeholder::DateTime)
    } else if named(SNIPPET_CLIPBOARD_NAMES) {
        Some(Placeholder::Clipboard)
    } else {
        None
    }
}

/// Whether `template` puts in the content of the clipboard (`{clipboard}` or `{буфер}`, not escaped).
#[must_use]
pub fn uses_clipboard(template: &str) -> bool {
    let mut rest = template;
    while let Some((_, after)) = rest.split_once('{') {
        if let Some(escaped) = after.strip_prefix('{') {
            rest = escaped;
            continue;
        }
        let Some((inner, tail)) = after.split_once('}') else {
            return false;
        };
        if parse_placeholder(inner) == Some(Placeholder::Clipboard) {
            return true;
        }
        rest = tail;
    }
    false
}

/// The text `template` expands into at `now`, with `clipboard` for `{clipboard}`.
///
/// `{date}`, `{time}` and `{datetime}` are written as `SNIPPET_DATE_FORMAT`, `SNIPPET_TIME_FORMAT` and
/// `SNIPPET_DATETIME_FORMAT`; `{date:FORMAT}` replaces the letters of `SNIPPET_DATE_FIELDS` in FORMAT. Each placeholder
/// has a Russian name too (`{дата}`, `{время}`, `{датавремя}`, `{буфер}`). `{{` and `}}` are the braces themselves, and a
/// placeholder of no known name stays as written. The content of the clipboard is taken as text and is never read for
/// placeholders. Control characters other than the line break are dropped (`without_controls`).
#[must_use]
pub fn render_snippet(template: &str, now: &LocalTime, clipboard: Option<&str>) -> String {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(character) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("{{") {
            output.push('{');
            rest = after;
        } else if let Some(after) = rest.strip_prefix("}}") {
            output.push('}');
            rest = after;
        } else if let Some((inner, tail)) = rest.strip_prefix('{').and_then(|after| after.split_once('}')) {
            match parse_placeholder(inner) {
                Some(Placeholder::Date(pattern)) => output.push_str(&format_date_pattern(pattern.unwrap_or(SNIPPET_DATE_FORMAT), now)),
                Some(Placeholder::Time) => output.push_str(&format_date_pattern(SNIPPET_TIME_FORMAT, now)),
                Some(Placeholder::DateTime) => output.push_str(&format_date_pattern(SNIPPET_DATETIME_FORMAT, now)),
                Some(Placeholder::Clipboard) => output.push_str(clipboard.unwrap_or_default()),
                None => {
                    output.push('{');
                    output.push_str(inner);
                    output.push('}');
                }
            }
            rest = tail;
        } else {
            output.push(character);
            rest = rest.get(character.len_utf8()..).unwrap_or_default();
        }
    }
    without_controls(&output)
}

/// An abbreviation found at the end of what was typed since the last space (`SnippetStore::find`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerMatch {
    pub snippet: Snippet,
    /// Which of the readings given ends with it.
    pub reading: usize,
    /// Its length in characters: the last keys typed that it takes.
    pub length: usize,
    /// It starts with a letter or a digit, and nothing but opening brackets and quotes was typed before it since the last
    /// space: whether a word ends right before them is for the field, or what the engine knows of the place, to say.
    pub needs_start: bool,
}

/// The beginning of an abbreviation at the end of what was typed since the last space (`SnippetStore::suggest`), the
/// whole of it included: its text is shown at the caret, and Tab puts it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerStart {
    pub snippet: Snippet,
    /// Which of the readings given ends with it.
    pub reading: usize,
    /// How many of its characters were typed: the last keys typed that it takes.
    pub typed: usize,
    /// As `TriggerMatch::needs_start`.
    pub needs_start: bool,
}

impl TriggerStart {
    /// The abbreviation as found if it were typed whole now: what Tab replaces.
    #[must_use]
    pub fn as_match(&self) -> TriggerMatch {
        TriggerMatch { snippet: self.snippet.clone(), reading: self.reading, length: self.typed, needs_start: self.needs_start }
    }
}

/// The names an abbreviation of `text` may have: its first letters and digits in small letters, from
/// `SNIPPET_NAME_MIN_CHARACTERS` of them to `SNIPPET_NAME_MAX_CHARACTERS`, the shortest first (`пожалуйста` gives `по`,
/// `пож`, `пожа`, `пожал`). A text with fewer letters and digits than that has none.
#[must_use]
pub fn proposed_triggers(text: &str) -> Vec<String> {
    let letters: Vec<char> = text.chars().filter(|character| character.is_alphanumeric()).flat_map(char::to_lowercase).take(SNIPPET_NAME_MAX_CHARACTERS).collect();
    (SNIPPET_NAME_MIN_CHARACTERS..=letters.len()).map(|length| letters.iter().take(length).collect()).collect()
}

/// The name an abbreviation of the selected text gets of `names` (`proposed_triggers`): the shortest that no abbreviation
/// has (`taken`) and that is no word of a dictionary (`known`), as a word typed would otherwise be replaced; failing
/// that, the shortest no abbreviation has; failing that, the longest with the first digit from 2 that makes it free
/// (`пожал2`). None only when every one of those is taken, or there are no names.
#[must_use]
pub fn chosen_trigger(names: &[String], taken: impl Fn(&str) -> bool, known: impl Fn(&str) -> bool) -> Option<String> {
    let free = || names.iter().filter(|name| !taken(name));
    free()
        .find(|name| !known(name))
        .or_else(|| free().next())
        .cloned()
        .or_else(|| names.last().and_then(|longest| ('2'..='9').map(|digit| format!("{longest}{digit}")).find(|name| !taken(name))))
}

/// The selected text as an abbreviation keeps it: the line breaks at its two ends dropped (a selection of whole lines
/// takes the last one's end), the rest as selected.
#[must_use]
pub fn selected_snippet_text(text: &str) -> String {
    normalize_newlines(text).trim_matches('\n').to_owned()
}

/// Where `before`, the characters that stand before an abbreviation that starts with a letter or a digit, leave it: at
/// the start of a word (`Some(true)`: a space before it, opening brackets and quotes after the space aside), or joined
/// to the word before by a letter, a digit or another sign (`Some(false)`: `paddr`, `ip_addr`, `my-addr`). `None` when
/// they are opening signs only, or none: what stands before them is for whoever knows the place to say.
#[must_use]
pub fn starts_a_word(before: impl DoubleEndedIterator<Item = char>) -> Option<bool> {
    before.rev().find(|character| !SNIPPET_OPENING_SIGNS.contains(character)).map(char::is_whitespace)
}

/// Whether `trigger`, ending reading `reading` after the characters `before`, is an abbreviation there: `None` if it is
/// not, and if it is, whether what stands before those characters is still to be known (`TriggerMatch::needs_start`).
///
/// One that starts with a letter or a digit is found only as the window shows it, the first reading: in another layout
/// its keys type a word of that layout (`yt` is «не»). It also starts a word (`starts_a_word`). One that starts with
/// another sign (`;sig`, `->`) is found in each reading, after anything: its keys type no word.
fn placed(trigger: &[char], reading: usize, before: &[char]) -> Option<bool> {
    if !trigger.first().is_some_and(|first| first.is_alphanumeric()) {
        return Some(false);
    }
    if reading > 0 {
        return None;
    }
    match starts_a_word(before.iter().copied()) {
        Some(start) => start.then_some(false),
        None => Some(true),
    }
}

/// Called after the list of abbreviations has changed, with the store.
pub type SnippetObserver = Arc<dyn Fn(&SnippetStore) + Send + Sync>;

/// The file as it is written.
#[derive(Serialize)]
struct SavedSnippets<'a> {
    schema_version: i64,
    snippets: &'a [Snippet],
}

/// The file as it is read: a broken entry is one entry lost, not the file.
#[derive(Deserialize)]
struct SnippetFile {
    schema_version: Option<i64>,
    #[serde(default)]
    snippets: Vec<Tolerant<ObjectOf<Snippet>>>,
}

/// The abbreviations of the user, kept in `snippets.json` (`SNIPPETS_FILE_NAME` in `data_dir()`).
///
/// The engine asks it at every space or sign: whether there is any abbreviation at all is an atomic flag, read without the
/// lock.
pub struct SnippetStore {
    pub path: PathBuf,
    persist: bool,
    snippets: Mutex<Vec<Snippet>>,
    any_enabled: AtomicBool,
    observers: Mutex<Vec<SnippetObserver>>,
    unread: UnreadFile,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn any_enabled(snippets: &[Snippet]) -> bool {
    snippets.iter().any(|snippet| snippet.enabled)
}

impl SnippetStore {
    /// Where the program keeps the abbreviations of the user.
    #[must_use]
    pub fn default_path() -> PathBuf {
        data_dir().join(SNIPPETS_FILE_NAME)
    }

    /// The abbreviations kept at `path`. A file that cannot be understood is moved aside (`UnreadFile`) and the list
    /// starts empty; one with entries that cannot be used is moved aside too, and the entries that can are written back. A
    /// file another program holds is read later (`recover`).
    #[must_use]
    pub fn open(path: PathBuf) -> SnippetStore {
        let store = SnippetStore { path, persist: true, ..SnippetStore::in_memory() };
        // A file that cannot be read now is read again before the first change.
        let _ = store.load(&mut lock(&store.snippets));
        store
    }

    /// Read the file if it could not be read before, and tell of the list as of a change. An error: not yet.
    pub fn recover(&self) -> io::Result<()> {
        {
            let mut items = lock(&self.snippets);
            if !self.unread.waits() {
                return Ok(());
            }
            self.load(&mut items)?;
        }
        self.notify();
        Ok(())
    }

    fn load(&self, items: &mut Vec<Snippet>) -> io::Result<()> {
        let (loaded, rewrite) = load_snippets(&self.path, &self.unread)?;
        self.any_enabled.store(any_enabled(&loaded), Ordering::Relaxed);
        *items = loaded;
        if rewrite {
            // The file is aside whole; a list not written back now is written with the next change.
            let _ = self.write(items).inspect_err(|error| warning(LOGGER_NAME, &format!("{}: {error}", self.path.display())));
        }
        Ok(())
    }

    /// An empty list kept in memory only: the engine's until the program gives it the user's.
    #[must_use]
    pub fn in_memory() -> SnippetStore {
        SnippetStore {
            path: PathBuf::new(),
            persist: false,
            snippets: Mutex::new(Vec::new()),
            any_enabled: AtomicBool::new(false),
            observers: Mutex::new(Vec::new()),
            unread: UnreadFile::default(),
        }
    }

    #[must_use]
    pub fn list(&self) -> Vec<Snippet> {
        lock(&self.snippets).clone()
    }

    #[must_use]
    pub fn count(&self) -> usize {
        lock(&self.snippets).len()
    }

    /// Whether any abbreviation is on: without one the engine watches nothing.
    #[must_use]
    pub fn active(&self) -> bool {
        self.any_enabled.load(Ordering::Relaxed)
    }

    /// The longest abbreviation that one of `readings` ends with, the earlier reading first between two of a length.
    ///
    /// Each reading is the text typed since the last space as one layout gives it: the characters on screen, then each
    /// layout's own. An abbreviation is found as it is written, the case included. One that starts with a letter or a digit
    /// is found only on screen and at the start of a word, so `addr` is no abbreviation at the end of `paddr` or `ip_addr`,
    /// and `yt` none in «не» typed in the Russian layout; one that starts with another sign (`;sig`, `->`) is found in
    /// each reading after anything (`placed`).
    #[must_use]
    pub fn find(&self, readings: &[Vec<char>]) -> Option<TriggerMatch> {
        if !self.active() {
            return None;
        }
        let snippets = lock(&self.snippets);
        let mut best: Option<TriggerMatch> = None;
        for (index, reading) in readings.iter().enumerate() {
            for snippet in snippets.iter().filter(|snippet| snippet.enabled) {
                let trigger: Vec<char> = snippet.trigger.chars().collect();
                let length = trigger.len();
                if !reading.ends_with(&trigger) || best.as_ref().is_some_and(|found| found.length >= length) {
                    continue;
                }
                let before = reading.get(..reading.len() - length).unwrap_or_default();
                if let Some(needs_start) = placed(&trigger, index, before) {
                    best = Some(TriggerMatch { snippet: snippet.clone(), reading: index, length, needs_start });
                }
            }
        }
        best
    }

    /// Whether one of `readings`, each ending with the sign just typed, ends with the beginning of an abbreviation or with a
    /// whole one: `т.` begins `т.е.`, so the full stop typed after `т` is a part of it and expands nothing yet, and `->`
    /// is all of `->`, which its own `>` does not end. The beginning stands where the whole would be found (`placed`), so
    /// the full stop of `ст.` is no part of `т.е.`.
    #[must_use]
    pub fn continues(&self, readings: &[Vec<char>]) -> bool {
        if !self.active() {
            return false;
        }
        let snippets = lock(&self.snippets);
        let triggers: Vec<Vec<char>> = snippets.iter().filter(|snippet| snippet.enabled).map(|snippet| snippet.trigger.chars().collect()).collect();
        readings.iter().enumerate().any(|(index, reading)| {
            triggers.iter().any(|trigger| {
                (1..=trigger.len().min(reading.len())).any(|length| {
                    let place = reading.len() - length;
                    reading.get(place..) == trigger.get(..length) && placed(trigger, index, reading.get(..place).unwrap_or_default()).is_some()
                })
            })
        })
    }

    /// Whether more keys may still make the abbreviation `found`, which one of `readings` ends with, part of a longer one:
    /// a reading ends with at least as much of another abbreviation's beginning, where that one would be found. `;s`
    /// typed waits for `;sig`, and `т.` for `т.е.`; `->` does not wait for `>>`, which would start on its last key.
    #[must_use]
    pub fn extends(&self, readings: &[Vec<char>], found: &TriggerMatch) -> bool {
        let snippets = lock(&self.snippets);
        snippets.iter().filter(|snippet| snippet.enabled).any(|snippet| {
            let trigger: Vec<char> = snippet.trigger.chars().collect();
            readings.iter().enumerate().any(|(index, reading)| {
                (found.length..trigger.len().min(reading.len() + 1)).any(|length| {
                    let place = reading.len() - length;
                    reading.get(place..) == trigger.get(..length) && placed(&trigger, index, reading.get(..place).unwrap_or_default()).is_some()
                })
            })
        })
    }

    /// The abbreviation whose beginning, at least `minimum` characters of it, one of `readings` ends with, where it would
    /// be found typed whole (`placed`): the one with the most of it typed, then the shortest, then the earlier reading and
    /// the earlier in the list.
    #[must_use]
    pub fn suggest(&self, readings: &[Vec<char>], minimum: usize) -> Option<TriggerStart> {
        if !self.active() {
            return None;
        }
        let snippets = lock(&self.snippets);
        let mut best: Option<(TriggerStart, usize)> = None;
        for (index, reading) in readings.iter().enumerate() {
            for snippet in snippets.iter().filter(|snippet| snippet.enabled) {
                let trigger: Vec<char> = snippet.trigger.chars().collect();
                let found = (minimum.max(1)..=trigger.len().min(reading.len())).rev().find_map(|typed| {
                    let place = reading.len() - typed;
                    (reading.get(place..) == trigger.get(..typed))
                        .then(|| placed(&trigger, index, reading.get(..place).unwrap_or_default()))
                        .flatten()
                        .map(|needs_start| TriggerStart { snippet: snippet.clone(), reading: index, typed, needs_start })
                });
                let better = |candidate: &TriggerStart| {
                    best.as_ref().is_none_or(|(kept, length)| candidate.typed > kept.typed || (candidate.typed == kept.typed && trigger.len() < *length))
                };
                if let Some(candidate) = found.filter(better) {
                    best = Some((candidate, trigger.len()));
                }
            }
        }
        best.map(|(found, _)| found)
    }

    /// Whether an abbreviation of the list is written so.
    #[must_use]
    pub fn has(&self, trigger: &str) -> bool {
        lock(&self.snippets).iter().any(|snippet| snippet.trigger == trigger)
    }

    /// Give the abbreviation `previous` the name `trigger`, its text and its state kept (`save`).
    pub fn rename(&self, previous: &str, trigger: &str) -> Result<Snippet, SnippetError> {
        self.recover()?;
        let replacement = lock(&self.snippets).iter().find(|snippet| snippet.trigger == previous).map(|snippet| snippet.replacement.clone());
        let Some(replacement) = replacement else {
            return Err(SnippetError::Missing(previous.to_owned()));
        };
        self.save(Some(previous), trigger, &replacement)
    }

    /// Keep `trigger` with `replacement`: a new abbreviation, or the one edited, whose old abbreviation was `previous`.
    ///
    /// An edited abbreviation keeps its place in the list and whether it is on, and one renamed leaves no copy under its
    /// old name. Another abbreviation already written the same way is never overwritten: that is refused
    /// (`SnippetError::Taken`). The list changes only when the file is written.
    pub fn save(&self, previous: Option<&str>, trigger: &str, replacement: &str) -> Result<Snippet, SnippetError> {
        let (trigger, replacement) = validate_snippet(trigger, replacement)?;
        self.recover()?;
        let mut items = lock(&self.snippets);
        let mut updated = items.clone();
        let edited = previous.map(str::trim).and_then(|previous| updated.iter().position(|item| item.trigger == previous));
        if updated.iter().enumerate().any(|(place, item)| item.trigger == trigger && Some(place) != edited) {
            return Err(SnippetError::Taken(trigger));
        }
        let enabled = edited.and_then(|place| updated.get(place)).is_none_or(|item| item.enabled);
        let snippet = Snippet { trigger, replacement, enabled };
        match edited.and_then(|place| updated.get_mut(place)) {
            Some(slot) => slot.clone_from(&snippet),
            None => updated.push(snippet.clone()),
        }
        self.write(&updated)?;
        self.any_enabled.store(any_enabled(&updated), Ordering::Relaxed);
        *items = updated;
        drop(items);
        self.notify();
        Ok(snippet)
    }

    /// Remove the abbreviation `trigger`; whether there was one.
    pub fn remove(&self, trigger: &str) -> Result<bool, SnippetError> {
        self.recover()?;
        let mut items = lock(&self.snippets);
        let mut updated = items.clone();
        updated.retain(|item| item.trigger != trigger.trim());
        if updated.len() == items.len() {
            return Ok(false);
        }
        self.write(&updated)?;
        self.any_enabled.store(any_enabled(&updated), Ordering::Relaxed);
        *items = updated;
        drop(items);
        self.notify();
        Ok(true)
    }

    /// Remove every abbreviation.
    pub fn clear(&self) -> Result<(), SnippetError> {
        self.recover()?;
        let mut items = lock(&self.snippets);
        if items.is_empty() {
            return Ok(());
        }
        self.write(&[])?;
        self.any_enabled.store(false, Ordering::Relaxed);
        items.clear();
        drop(items);
        self.notify();
        Ok(())
    }

    pub fn subscribe(&self, observer: SnippetObserver) {
        lock(&self.observers).push(observer);
    }

    /// The file written whole under `SNIPPETS_WRITE_SUFFIX` and put in place of the old one.
    fn write(&self, snippets: &[Snippet]) -> io::Result<()> {
        if !self.persist {
            return Ok(());
        }
        self.unread.before_save(&self.path)?;
        create_parent(&self.path)?;
        let options = JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(USER_DATA_JSON_INDENT)), ..JsonOptions::default() };
        let encoded = format!("{}\n", dumps(&SavedSnippets { schema_version: SNIPPETS_STORE_SCHEMA_VERSION, snippets }, &options));
        let staged = with_name_suffix(&self.path, SNIPPETS_WRITE_SUFFIX);
        replace_text(&self.path, &staged, &encoded).inspect_err(|_| drop(std::fs::remove_file(&staged)))
    }

    fn notify(&self) {
        let observers = lock(&self.observers).clone();
        for observer in observers {
            observer(self);
        }
    }
}

/// The abbreviations of the file at `path`, and whether the file has to be written again: it was moved aside because some
/// of its entries could not be used, and the others are to be kept.
fn load_snippets(path: &Path, unread: &UnreadFile) -> io::Result<(Vec<Snippet>, bool)> {
    let Some(raw) = unread.read(path)? else {
        return Ok((Vec::new(), false));
    };
    let parsed = decode_text(&raw, true)
        .and_then(|text| loads_lenient::<ObjectOf<SnippetFile>>(text.as_bytes()).ok())
        .map(|file| file.0)
        .filter(|file| file.schema_version == Some(SNIPPETS_STORE_SCHEMA_VERSION));
    let Some(parsed) = parsed else {
        unread.set_aside(path)?;
        return Ok((Vec::new(), false));
    };
    let total = parsed.snippets.len();
    let mut kept: Vec<Snippet> = Vec::new();
    for ObjectOf(item) in parsed.snippets.into_iter().filter_map(Tolerant::into_read) {
        if let Ok((trigger, replacement)) = validate_snippet(&item.trigger, &item.replacement)
            && !kept.iter().any(|existing| existing.trigger == trigger)
        {
            kept.push(Snippet { trigger, replacement, enabled: item.enabled });
        }
    }
    if kept.len() == total {
        return Ok((kept, false));
    }
    warning(LOGGER_NAME, &format!("{}: {} of {total} entries cannot be used", path.display(), total - kept.len()));
    // The entries that can be used are in force even while the file cannot be moved.
    let moved = unread.set_aside(path).is_ok();
    Ok((kept, moved))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn sample_time() -> LocalTime {
        LocalTime { year: 2026, month: 4, day: 7, hour: 9, minute: 5, second: 3, millisecond: 0 }
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ks-snippets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(SNIPPETS_FILE_NAME)
    }

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    #[test]
    fn an_abbreviation_and_its_text_are_checked_before_they_are_kept() {
        assert!(validate_snippet("   ", "text").is_err());
        assert!(validate_snippet("two words", "text").is_err());
        assert!(validate_snippet("tab\there", "text").is_err());
        assert!(validate_snippet(&"a".repeat(SNIPPET_TRIGGER_MAX_CHARACTERS + 1), "text").is_err());
        assert!(validate_snippet(&"a".repeat(SNIPPET_TRIGGER_MAX_CHARACTERS), "text").is_ok());
        assert!(validate_snippet(";ok", "").is_err());
        assert!(validate_snippet(";ok", &"x".repeat(SNIPPET_MAX_CHARACTERS + 1)).is_err());
        let (trigger, replacement) = validate_snippet(" ;sig ", "line1\r\nline2\rline3").unwrap();
        assert_eq!(trigger, ";sig");
        assert_eq!(replacement, "line1\nline2\nline3");

        let invalid = InvalidSnippet("bad".to_owned());
        assert_eq!(invalid.to_string(), "bad");
        assert_eq!(SnippetError::from(invalid).to_string(), "bad");
        let io_err = SnippetError::from(io::Error::other("disk"));
        assert_eq!(io_err.to_string(), "Файл сокращений не записан: disk");
        assert_eq!(Snippet::new(";a", "b"), Snippet { trigger: ";a".to_owned(), replacement: "b".to_owned(), enabled: true });
    }

    #[test]
    fn a_template_puts_in_dates_the_clipboard_and_braces() {
        let now = sample_time();
        assert_eq!(render_snippet("{date}", &now, None), "07.04.2026");
        assert_eq!(render_snippet("{дата}", &now, None), "07.04.2026");
        assert_eq!(render_snippet("{date:YYYY-MM-DD HH:mm:ss / YY}", &now, None), "2026-04-07 09:05:03 / 26");
        assert_eq!(render_snippet("{DATE:D.M.Y}", &now, None), "D.M.Y");
        assert_eq!(render_snippet("{time} / {время}", &now, None), "09:05 / 09:05");
        assert_eq!(render_snippet("{datetime} / {датавремя}", &now, None), "07.04.2026 09:05 / 07.04.2026 09:05");
        assert_eq!(render_snippet("Hi,\n{clipboard}\n-- {дата}", &now, Some("line1\r\nline2")), "Hi,\nline1\nline2\n-- 07.04.2026");
        assert_eq!(render_snippet("[{буфер}]", &now, None), "[]");
        assert_eq!(render_snippet("{clipboard}", &now, Some("{date}")), "{date}");
        assert_eq!(
            render_snippet("{{date}} }} {unknown} {time:bad} {datetime:bad} {clipboard:bad} {unclosed", &now, None),
            "{date} } {unknown} {time:bad} {datetime:bad} {clipboard:bad} {unclosed"
        );
        // Control characters go, the line break stays.
        assert_eq!(render_snippet("a\tb{clipboard}", &now, Some("c\u{8}d\u{1b}[0m\r\ne")), "abcd[0m\ne");
        assert_eq!(without_controls("x\u{7f}\u{9f}y\r\n"), "xy\n");
        assert!(uses_clipboard("prefix {clipboard} suffix"));
        assert!(uses_clipboard("prefix {БУФЕР}"));
        assert!(!uses_clipboard("escaped {{clipboard}} and {date}"));
        assert!(!uses_clipboard("unclosed {clipboard"));
        // A year before the common era still has two digits.
        let early = LocalTime { year: -1, ..sample_time() };
        assert_eq!(render_snippet("{date:YY}", &early, None), "99");
    }

    #[test]
    fn an_abbreviation_is_found_at_the_end_of_a_reading_as_written() {
        let store = SnippetStore::in_memory();
        assert!(store.find(&[chars("addr")]).is_none());
        store.save(None, "addr", "Москва").unwrap();
        store.save(None, ";sig", "Подпись").unwrap();
        store.save(None, "sig", "Короткая").unwrap();
        store.save(None, "т.е", "то есть").unwrap();
        store.save(None, "т.е.", "то есть,").unwrap();
        assert!(store.active());
        let found = store.find(&[chars("addr")]).unwrap();
        assert_eq!((found.snippet.trigger.as_str(), found.length, found.reading, found.needs_start), ("addr", 4, 0, true));
        // Case counts: ADDR is no abbreviation.
        assert!(store.find(&[chars("ADDR")]).is_none());
        // A letter, a digit or a sign before an abbreviation of letters makes it part of a word; an opening bracket or
        // quote where a word begins does not.
        for joined in ["paddr", "1addr", "ip_addr", "my-addr", "x.addr", "a@addr", "a/addr", "a\\addr", "a:addr", "x(addr", "don'addr"] {
            assert!(store.find(&[chars(joined)]).is_none(), "{joined}");
        }
        for opened in ["(addr", "(\"addr", "«addr", "[addr", "{addr", "„addr", "“addr", "‘addr", "'addr"] {
            assert!(store.find(&[chars(opened)]).unwrap().needs_start, "{opened}");
        }
        assert!(!store.find(&[chars("x (addr")]).unwrap().needs_start);
        assert_eq!(starts_a_word("".chars()), None);
        assert_eq!(starts_a_word("x («".chars()), Some(true));
        assert_eq!(starts_a_word("don'".chars()), Some(false));
        // Only as the window shows it: its keys in another layout type another word.
        assert!(store.find(&[chars("фввк"), chars("addr")]).is_none());
        // An abbreviation that starts with a sign is found after anything, the longest first.
        let signed = store.find(&[chars("hello;sig")]).unwrap();
        assert_eq!((signed.snippet.trigger.as_str(), signed.needs_start), (";sig", false));
        // The reading that ends with it: the second here (`;sig` typed in the Russian layout reads `жышп` on screen).
        let other = store.find(&[chars("жышп"), chars(";sig")]).unwrap();
        assert_eq!((other.reading, other.length), (1, 4));
        assert!(store.continues(&[chars("т.")]));
        assert!(store.continues(&[chars("x т.е.")]));
        assert!(store.continues(&[chars("(т.")]));
        // Where the whole would not be found: inside a word, or in another layout.
        assert!(!store.continues(&[chars("ст.")]));
        assert!(!store.continues(&[chars("n/"), chars("т.")]));
        assert!(!store.continues(&[chars("т.е..")]));
        assert!(!store.continues(&[chars("addr,"), chars("фввкб")]));
        assert!(store.continues(&[chars("фввкб"), chars("w;")]));
        assert!(!SnippetStore::in_memory().continues(&[chars(";")]));
    }

    #[test]
    fn an_abbreviation_waits_while_more_keys_may_make_a_longer_one() {
        let store = SnippetStore::in_memory();
        store.save(None, ";s", "short").unwrap();
        store.save(None, ";sig", "Подпись").unwrap();
        store.save(None, "->", "→").unwrap();
        store.save(None, ">>", "»").unwrap();
        store.save(None, "addr", "Москва").unwrap();
        store.save(None, "addrx", "Москва, улица").unwrap();
        let short = store.find(&[chars(";s")]).unwrap();
        assert!(store.extends(&[chars(";s")], &short));
        let whole = store.find(&[chars(";sig")]).unwrap();
        assert!(!store.extends(&[chars(";sig")], &whole));
        // `>>` would start on the last key of `->`, not take it: `->` does not wait for it.
        let arrow = store.find(&[chars("->")]).unwrap();
        assert!(!store.extends(&[chars("->")], &arrow));
        // A longer one is waited for only where it would be found: not inside a word, not in another layout.
        let addr = store.find(&[chars("addr")]).unwrap();
        assert!(store.extends(&[chars("addr")], &addr));
        assert!(!store.extends(&[chars("фввк"), chars("addr")], &TriggerMatch { reading: 1, ..addr.clone() }));
        let off = SnippetStore::in_memory();
        off.save(None, "addr", "Москва").unwrap();
        assert!(!off.extends(&[chars("addr")], &addr));
    }

    #[test]
    fn the_beginning_of_an_abbreviation_is_suggested_where_it_would_be_found() {
        let store = SnippetStore::in_memory();
        assert!(store.suggest(&[chars(";s")], 2).is_none());
        store.save(None, ";sig", "Подпись").unwrap();
        store.save(None, ";sx", "Другое").unwrap();
        store.save(None, "addr", "Москва").unwrap();
        store.save(None, "adds", "Ещё").unwrap();
        // The most typed, then the shortest: `;s` begins both, and `;sx` is the shorter.
        let both = store.suggest(&[chars(";s")], 2).unwrap();
        assert_eq!((both.snippet.trigger.as_str(), both.typed, both.reading, both.needs_start), (";sx", 2, 0, false));
        let sig = store.suggest(&[chars("x;si")], 2).unwrap();
        assert_eq!((sig.snippet.trigger.as_str(), sig.typed), (";sig", 3));
        // Fewer characters than the minimum suggest nothing.
        assert!(store.suggest(&[chars(";")], 2).is_none());
        assert_eq!(store.suggest(&[chars(";")], 0).unwrap().typed, 1);
        // The whole abbreviation typed is suggested too.
        assert_eq!(store.suggest(&[chars(";sig")], 2).unwrap().typed, 4);
        // Letters: at the start of a word, as the window shows them; a tie in length goes to the first in the list.
        let letters = store.suggest(&[chars("ad")], 2).unwrap();
        assert_eq!((letters.snippet.trigger.as_str(), letters.needs_start), ("addr", true));
        assert!(!store.suggest(&[chars("x ad")], 2).unwrap().needs_start);
        assert!(store.suggest(&[chars("pad")], 2).is_none());
        assert!(store.suggest(&[chars("фв"), chars("ad")], 2).is_none());
        assert_eq!(store.suggest(&[chars("жы"), chars(";s")], 2).unwrap().reading, 1);
        let start = store.suggest(&[chars("add")], 2).unwrap();
        assert_eq!(start.as_match(), TriggerMatch { snippet: start.snippet.clone(), reading: 0, length: 3, needs_start: true });
        // The one with more of it typed wins, whichever comes first in the list.
        for order in [["-x", "+-x"], ["+-x", "-x"]] {
            let signs = SnippetStore::in_memory();
            for trigger in order {
                signs.save(None, trigger, "t").unwrap();
            }
            assert_eq!(signs.suggest(&[chars("+-")], 1).unwrap().snippet.trigger, "+-x");
        }
    }

    #[test]
    fn a_selected_text_is_named_by_its_first_letters_and_renamed() {
        assert_eq!(proposed_triggers("Пожалуйста, подождите"), ["по", "пож", "пожа", "пожал"]);
        assert_eq!(proposed_triggers("С уважением"), ["су", "сув", "сува", "суваж"]);
        assert_eq!(proposed_triggers("OK!"), ["ok"]);
        assert!(proposed_triggers("→ 1").is_empty());
        assert_eq!(selected_snippet_text("\r\nline one\r\nline two\n\n"), "line one\nline two");
        let store = SnippetStore::in_memory();
        store.save(None, "по", "пожалуйста").unwrap();
        assert!(store.has("по") && !store.has("пож"));
        let renamed = store.rename("по", "пож").unwrap();
        assert_eq!((renamed.trigger.as_str(), renamed.replacement.as_str()), ("пож", "пожалуйста"));
        assert_eq!(store.list().len(), 1);
        let missing = store.rename("по", "п").unwrap_err();
        assert_eq!(missing.to_string(), "Сокращения «по» больше нет в списке");
        // The name: the shortest that is free and no word, else the shortest free, else the longest with a digit.
        let names = proposed_triggers("Пожалуйста, подождите");
        let words = ["по", "пожал"];
        assert_eq!(chosen_trigger(&names, |name| name == "пож", |name| words.contains(&name)).as_deref(), Some("пожа"));
        assert_eq!(chosen_trigger(&names, |name| name == "пож" || name == "пожа", |name| words.contains(&name)).as_deref(), Some("по"));
        assert_eq!(chosen_trigger(&names, |name| names.iter().any(|taken| taken == name) || name == "пожал2", |_| false).as_deref(), Some("пожал3"));
        assert_eq!(chosen_trigger(&names, |_| true, |_| false), None);
        assert_eq!(chosen_trigger(&[], |_| false, |_| false), None);
    }

    #[test]
    fn an_edited_abbreviation_replaces_the_old_one_and_keeps_its_state() {
        let store = SnippetStore::in_memory();
        store.save(None, "one", "1").unwrap();
        store.save(None, "two", "2").unwrap();
        store.save(None, "three", "3").unwrap();
        // Renamed: no copy under the old name, the place kept.
        store.save(Some("two"), "deux", "2!").unwrap();
        let triggers: Vec<String> = store.list().into_iter().map(|snippet| snippet.trigger).collect();
        assert_eq!(triggers, ["one", "deux", "three"]);
        // Renamed onto another one, or a new one under a name on the list: refused, nothing changes.
        let taken = store.save(Some("deux"), "three", "3!").unwrap_err();
        assert_eq!(taken.to_string(), "Сокращение «three» уже есть в списке: чтобы изменить его, откройте его, а новое назовите иначе");
        assert!(matches!(store.save(None, " three ", "3!"), Err(SnippetError::Taken(_))));
        assert_eq!(store.list(), [Snippet::new("one", "1"), Snippet::new("deux", "2!"), Snippet::new("three", "3")]);
        // An edit of one no longer there adds it.
        store.save(Some("gone"), "four", "4").unwrap();
        assert_eq!(store.count(), 4);
        // Edited under its own name, the text changes.
        store.save(Some("four"), "four", "4!").unwrap();
        assert_eq!(store.list()[3].replacement, "4!");
        assert!(store.save(None, "", "x").is_err());
        assert!(!store.remove("missing").unwrap());
        assert!(store.remove("four").unwrap());
        store.clear().unwrap();
        store.clear().unwrap();
        assert!(!store.active());
    }

    #[test]
    fn the_file_is_kept_whole_and_a_broken_one_is_moved_aside() {
        let path = temp_path("persist");
        let store = SnippetStore::open(path.clone());
        let notifications = Arc::new(AtomicUsize::new(0));
        let counter = notifications.clone();
        store.subscribe(Arc::new(move |changed: &SnippetStore| {
            counter.fetch_add(changed.count(), Ordering::SeqCst);
        }));
        store.save(None, ";sig", "С уважением,\nИван").unwrap();
        store.save(None, ";SIG", "С уважением,\nКоманда").unwrap();
        assert_eq!(store.count(), 2);
        // Told twice, each time with the list as it stands: one abbreviation, then two.
        assert_eq!(notifications.load(Ordering::SeqCst), 1 + 2);
        assert!(!with_name_suffix(&path, SNIPPETS_WRITE_SUFFIX).exists());
        let reloaded = SnippetStore::open(path.clone());
        assert_eq!(reloaded.list(), store.list());

        // A disabled one is kept off, and nothing is found while every one is off.
        std::fs::write(&path, r#"{"schema_version":1,"snippets":[{"trigger":";off","replacement":"x","enabled":false}]}"#).unwrap();
        let off = SnippetStore::open(path.clone());
        assert!(!off.active());
        assert!(off.find(&[chars(";off")]).is_none());
        // Edited, it stays off.
        off.save(Some(";off"), ";off", "y").unwrap();
        assert!(!off.list()[0].enabled);

        // Entries that cannot be used: the file goes aside, the good ones are written back.
        std::fs::write(
            &path,
            r#"{"schema_version":1,"snippets":[{"trigger":";ok","replacement":"yes"},{"trigger":";ok","replacement":"dup"},{"trigger":"bad space","replacement":"no"},5]}"#,
        )
        .unwrap();
        let filtered = SnippetStore::open(path.clone());
        assert_eq!(filtered.list(), [Snippet::new(";ok", "yes")]);
        assert_eq!(SnippetStore::open(path.clone()).list(), [Snippet::new(";ok", "yes")]);
        let aside = |dir: &Path| std::fs::read_dir(dir).unwrap().filter(|entry| entry.as_ref().unwrap().file_name().to_string_lossy().contains(".unreadable-")).count();
        let dir = path.parent().unwrap().to_owned();
        assert_eq!(aside(&dir), 1);

        // Not JSON, not UTF-8, another schema: moved aside, the list empty.
        for broken in [&b"not json"[..], &[0xff, 0xfe], br#"{"schema_version":2,"snippets":[]}"#, br#"{"snippets":[]}"#] {
            std::fs::write(&path, broken).unwrap();
            assert_eq!(SnippetStore::open(path.clone()).count(), 0);
            assert!(!path.exists());
        }

        // A file where its folder should be: nothing written, the list unchanged, the error told.
        let blocker = temp_path("blocker");
        std::fs::write(&blocker, "").unwrap();
        let unwritable = SnippetStore::open(blocker.join(SNIPPETS_FILE_NAME));
        assert_eq!(unwritable.count(), 0);
        assert!(matches!(unwritable.save(None, "a", "b"), Err(SnippetError::Io(_))));
        assert_eq!(unwritable.count(), 0);
        let _ = std::fs::remove_dir_all(blocker.parent().unwrap());

        // A folder put where the file is after it was read: the written copy cannot take its place, so it goes, and
        // neither the list nor the folder changes.
        let taken = temp_path("taken");
        let store = SnippetStore::open(taken.clone());
        store.save(None, "a", "b").unwrap();
        std::fs::remove_file(&taken).unwrap();
        std::fs::create_dir_all(taken.join("inside")).unwrap();
        assert!(matches!(store.save(None, "c", "d"), Err(SnippetError::Io(_))));
        assert!(matches!(store.remove("a"), Err(SnippetError::Io(_))));
        assert!(matches!(store.clear(), Err(SnippetError::Io(_))));
        assert_eq!(store.list(), [Snippet::new("a", "b")]);
        assert!(!with_name_suffix(&taken, SNIPPETS_WRITE_SUFFIX).exists());
        let _ = std::fs::remove_dir_all(taken.parent().unwrap());
        let _ = std::fs::remove_dir_all(dir);
        assert!(SnippetStore::default_path().ends_with(SNIPPETS_FILE_NAME));
    }
}
