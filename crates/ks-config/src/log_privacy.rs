//! Words that look like a password never reach the technical log as typed.
//!
//! The technical log holds every word typed, and it is what goes with a report (`LogCourier` delivers it to a chat). A
//! word typed right after «пароль» or «password» (in either layout) and every long token that mixes letters and digits
//! go into it as stars, as many as the word has characters, in every text a record carries: the word evaluated, its
//! readings and replacements, and the words around it. The passwords that reached the log before the rule were such
//! tokens or the words after such a marker.
#![expect(clippy::disallowed_types, clippy::disallowed_methods, reason = "words that look like passwords are starred in every text of every record, whatever the record")]
#![cfg_attr(test, expect(clippy::disallowed_macros, reason = "the tests build the records the engine logs"))]

use crate::constants::{
    LOG_SECRET_MARKERS, LOG_SECRET_MIN_CHARACTERS, LOG_SECRET_REMEMBERED_WORDS, LOG_STRUCTURE_KEYS,
    LOG_STRUCTURE_KEY_SUFFIXES, LOG_WORD_EVALUATION_EVENT, LOG_WORD_KEYS,
};
use ks_text::layouts::LayoutPair;
use ks_text::pystr::{casefold, strip_chars};
use ks_text::ucd::{isalpha, isdigit, re_s};
use serde_json::{Map, Value};
use std::collections::{HashSet, VecDeque};
use std::sync::OnceLock;

/// Signs around a word that are no part of it (`пароль:`, `"секрет"`).
const EDGE_SIGNS: &str = ".,!?:;\"'()[]{}<>«»";
pub const MASK: char = '*';

/// The runs of characters that are not whitespace (`re.finditer(r"\S+", text)`): the byte range of each.
fn tokens(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start: Option<usize> = None;
    for (index, c) in text.char_indices() {
        if re_s(c) {
            if let Some(begin) = start.take() {
                found.push((begin, index));
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(begin) = start {
        found.push((begin, text.len()));
    }
    found
}

fn core(token: &str) -> String {
    casefold(strip_chars(token, EDGE_SIGNS))
}

fn compute_markers() -> HashSet<String> {
    let pair = LayoutPair::default();
    let words: Vec<String> = LOG_SECRET_MARKERS.iter().map(|word| casefold(word)).collect();
    let mut all: Vec<String> = words.clone();
    // The marker typed in the other layout is the same word on the same keys (`gfhjkm` is `пароль`).
    for word in &words {
        all.push(pair.translate(word, "ru", "us").expect("us/ru is supported"));
    }
    for word in &words {
        all.push(pair.translate(word, "us", "ru").expect("us/ru is supported"));
    }
    all.iter().map(|word| core(word)).collect()
}

/// `MARKERS`: the words after which the next word is a password, in both layouts.
pub fn markers() -> &'static HashSet<String> {
    static MARKERS: OnceLock<HashSet<String>> = OnceLock::new();
    MARKERS.get_or_init(compute_markers)
}

/// A token of `LOG_SECRET_MIN_CHARACTERS` characters or more, edge signs aside, with letters and digits in it: a password
/// or a key looks like it (`parol123`).
pub fn secret_token(token: &str) -> bool {
    let core = strip_chars(token, EDGE_SIGNS);
    core.chars().count() >= LOG_SECRET_MIN_CHARACTERS && core.chars().any(isalpha) && core.chars().any(isdigit)
}

fn signs_alone(word: &str) -> bool {
    !word.chars().any(|c| isalpha(c) || isdigit(c))
}

/// `text` with each secret word as stars: a long token of letters and digits, the word right after a password marker,
/// and each word of `secrets` (casefolded, edge signs aside).
#[must_use]
pub fn masked_text<S: ::std::hash::BuildHasher>(text: &str, secrets: &HashSet<String, S>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut after_marker = false;
    for (start, end) in tokens(text) {
        let token = text.get(start..end).unwrap_or_default();
        let word = core(token);
        let hidden = after_marker || secret_token(token) || secrets.contains(&word);
        out.push_str(text.get(last..start).unwrap_or_default());
        if hidden {
            out.extend(std::iter::repeat_n(MASK, token.chars().count()));
        } else {
            out.push_str(token);
        }
        last = end;
        // A dash between them (`пароль - секрет`) is not the password: the word after it is.
        after_marker = markers().contains(&word) || after_marker && signs_alone(&word);
    }
    out.push_str(text.get(last..).unwrap_or_default());
    out
}

fn structure(key: &str) -> bool {
    LOG_STRUCTURE_KEYS.contains(&key) || LOG_STRUCTURE_KEY_SUFFIXES.iter().any(|suffix| key.ends_with(suffix))
}

fn masked(value: &Value, secrets: &HashSet<String>) -> Value {
    match value {
        Value::String(text) => Value::String(masked_text(text, secrets)),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), if structure(key) { item.clone() } else { masked(item, secrets) }))
                .collect::<Map<String, Value>>(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(|item| masked(item, secrets)).collect()),
        other @ (Value::Null | Value::Bool(_) | Value::Number(_)) => other.clone(),
    }
}

/// The words of the texts under a record's word keys (`LOG_WORD_KEYS`), at any depth.
fn words(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                if LOG_WORD_KEYS.contains(&key.as_str()) {
                    texts(item, out);
                } else if !structure(key) {
                    words(item, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| words(item, out)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

fn texts(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.extend(tokens(text).into_iter().map(|(start, end)| core(text.get(start..end).unwrap_or_default()))),
        Value::Object(map) => map.values().for_each(|item| texts(item, out)),
        Value::Array(items) => items.iter().for_each(|item| texts(item, out)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// Masks the secret words of each technical record (`masked_text`), and remembers the last words typed right after a
/// password marker: a later record names such a word again without the marker (a correction, an edit).
#[derive(Default)]
pub struct LogRedactor {
    secrets: VecDeque<String>,
    /// The last word evaluated was a marker. The records of the word being typed after it (the early switch, its correction)
    /// come before its own evaluation and say nothing of the words around it: the first letters of a password went into the
    /// log with them.
    after_marker: bool,
}

impl LogRedactor {
    #[must_use]
    pub fn new() -> LogRedactor {
        LogRedactor::default()
    }

    pub fn record(&mut self, payload: &Map<String, Value>) -> Map<String, Value> {
        let before = payload.get("context").and_then(Value::as_object).and_then(|context| context.get("words"));
        let previous: Vec<String> = match before.and_then(Value::as_object) {
            Some(map) => map
                .values()
                .filter_map(Value::as_str)
                .filter_map(|text| ks_text::pystr::split(text).iter().rev().map(|word| core(word)).find(|word| !signs_alone(word)))
                .collect(),
            None => Vec::new(),
        };
        if self.after_marker || previous.iter().any(|word| markers().contains(word)) {
            let mut found = Vec::new();
            words(&Value::Object(payload.clone()), &mut found);
            for word in found {
                if !word.is_empty() && !markers().contains(&word) {
                    // deque(maxlen=...): the oldest word goes out when a new one comes in.
                    self.secrets.push_back(word);
                    if self.secrets.len() > LOG_SECRET_REMEMBERED_WORDS {
                        self.secrets.pop_front();
                    }
                }
            }
        }
        if payload.get("event").and_then(Value::as_str) == Some(LOG_WORD_EVALUATION_EVENT)
            && let Some(word) = payload.get("original").and_then(Value::as_str).map(core).filter(|word| !signs_alone(word))
        {
            self.after_marker = markers().contains(&word);
        }
        let secrets: HashSet<String> = self.secrets.iter().cloned().collect();
        masked(&Value::Object(payload.clone()), &secrets).as_object().cloned().unwrap_or_default()
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_is_no_text_holds_no_word() {
        let mut out = Vec::new();
        texts(&json!([1, null, true, {"a": "слово"}]), &mut out);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn long_mixed_tokens_are_secrets() {
        let none = HashSet::new();
        assert_eq!(masked_text("ключ parol123x тут", &none), "ключ ********* тут");
        assert_eq!(masked_text("abc12", &none), "abc12");
        assert_eq!(masked_text("(parol123)", &none), "**********");
    }

    #[test]
    fn the_word_after_a_marker_in_either_layout() {
        let none = HashSet::new();
        assert_eq!(masked_text("мой пароль: секрет тут", &none), "мой пароль: ****** тут");
        assert_eq!(masked_text("gfhjkm  qwerty", &none), "gfhjkm  ******");
        assert_eq!(masked_text("Password hunter2", &none), "Password *******");
        assert_eq!(masked_text("Password", &none), "Password");
    }

    fn object(value: &Value) -> Map<String, Value> {
        value.as_object().expect("an object").clone()
    }

    #[test]
    fn secrets_are_masked_at_any_depth() {
        assert!(secret_token("parol123"));
        assert!(!secret_token("12345678901"));
        assert!(!secret_token("onlyletters"));
        let none = HashSet::new();
        assert_eq!(masked_text("ok ", &none), "ok ");
        assert_eq!(masked_text("ok", &none), "ok");
        let mut redactor = LogRedactor::new();
        let masked = redactor.record(&object(&json!({"list": ["parol123", 7, null, true], "number": 5})));
        assert_eq!(masked.get("number"), Some(&json!(5)));
        assert_ne!(masked.get("list"), Some(&json!(["parol123", 7, null, true])));
        assert_eq!(masked.get("list").and_then(|list| list.get(1)), Some(&json!(7)));
    }

    #[test]
    fn the_words_after_a_password_marker_are_remembered_and_the_oldest_forgotten() {
        let mut redactor = LogRedactor::new();
        let after_marker = |redactor: &mut LogRedactor, word: &str| {
            let _ = redactor.record(&object(&json!({"context": {"words": {"before": "пароль"}}, "nested": [{"original": word}]})));
        };
        after_marker(&mut redactor, "");
        after_marker(&mut redactor, "!!!");
        after_marker(&mut redactor, "пароль");
        for number in 0..=LOG_SECRET_REMEMBERED_WORDS {
            after_marker(&mut redactor, &format!("word{number}x"));
        }
        let last = format!("word{LOG_SECRET_REMEMBERED_WORDS}x");
        let again = redactor.record(&object(&json!({"text": last})));
        assert_ne!(again.get("text"), Some(&json!(last)));
        let first = redactor.record(&object(&json!({"text": "word0x"})));
        assert_eq!(first.get("text"), Some(&json!("word0x")));
    }

    /// The records of a word being typed come before its own evaluation and hold no words around it: the letters the early
    /// switch saw, the correction it made.
    #[test]
    fn the_letters_of_a_password_being_typed_are_masked_after_the_marker_was_evaluated() {
        let mut redactor = LogRedactor::new();
        let evaluated = |redactor: &mut LogRedactor, word: &str| redactor.record(&object(&json!({"event": "word_evaluation", "original": word})));
        let typed = |redactor: &mut LogRedactor| redactor.record(&object(&json!({"event": "early_switch_evaluation", "original": "ыгта", "replacement": "sunf"})));
        assert_eq!(typed(&mut redactor)["original"], "ыгта");
        assert_eq!(evaluated(&mut redactor, "gfhjkm:")["original"], "gfhjkm:");
        // A dash is no word: the password is still to come.
        let _ = evaluated(&mut redactor, "-");
        let out = typed(&mut redactor);
        assert_eq!((out["original"].as_str(), out["replacement"].as_str()), (Some("****"), Some("****")));
        assert_eq!(evaluated(&mut redactor, "ыгтадщцук")["original"], "*********");
        // The word after the password is one like any other.
        assert_eq!(evaluated(&mut redactor, "дальше")["original"], "дальше");
    }

    #[test]
    fn a_dash_between_the_marker_and_the_password_does_not_open_it() {
        assert_eq!(masked_text("пароль - секрет тут", &HashSet::new()), "пароль * ****** тут");
        let mut redactor = LogRedactor::new();
        let out = redactor.record(&object(&json!({"context": {"words": {"0": "мой пароль -", "1": "--"}}, "original": "секрет"})));
        assert_eq!(out["original"], "******");
    }

    #[test]
    fn later_records_remember_the_word() {
        let mut redactor = LogRedactor::new();
        let first = json!({"event": "word", "context": {"words": {"a": "мой пароль"}}, "original": "секрет", "version": "пароль"});
        let out = redactor.record(first.as_object().unwrap());
        assert_eq!(out["original"], "******");
        assert_eq!(out["event"], "word");
        assert_eq!(out["version"], "пароль");
        let second = json!({"event": "word", "original": "секрет", "other": "тут секрет"});
        let out = redactor.record(second.as_object().unwrap());
        assert_eq!(out["original"], "******");
        assert_eq!(out["other"], "тут ******");
    }
}
