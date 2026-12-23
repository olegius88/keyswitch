//! Words that look like a password never reach the technical log as typed, nor do the digits of a number.
//!
//! The technical log holds every word typed, and it is what goes with a report (`LogCourier` delivers it to a chat). A
//! word typed right after «пароль» or «password» (in either layout) or where the field asks for a password (`Password: `
//! in a terminal, which shows nothing of what is typed there) and every long token that mixes letters and digits go into
//! it as stars, as many as the word has characters, in every text a record carries: the word evaluated, its readings and
//! replacements, and the words around it. The passwords that reached the log before the rule were such tokens or the
//! words after such a marker. A number may be a card, its code, a telephone or a password of digits, and which digits it
//! has says nothing of the layout: each goes into the log as a zero.
#![expect(clippy::disallowed_types, clippy::disallowed_methods, reason = "words that look like passwords are starred in every text of every record, whatever the record")]
#![cfg_attr(test, expect(clippy::disallowed_macros, reason = "the tests build the records the engine logs"))]

use crate::constants::{
    LOG_EARLY_SWITCH_EVENT, LOG_HIDDEN_DIGITS, LOG_PROMPT_END, LOG_PROMPT_STARS, LOG_SECRET_MARKERS, LOG_SECRET_MIN_CHARACTERS,
    LOG_SECRET_REMEMBERED_WORDS, LOG_STRUCTURE_KEYS, LOG_STRUCTURE_KEY_SUFFIXES, LOG_WORD_DISCARDED_EVENT, LOG_WORD_EVALUATION_EVENT,
    LOG_WORD_KEYS,
};
use ks_text::layouts::LayoutPair;
use ks_text::pystr::{casefold, splitlines, strip_chars};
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

/// `token` with zeros for its digits, unless it is a word with fewer than `LOG_HIDDEN_DIGITS` of them: those are the
/// name's own (`s23`, `mp3`).
fn zeroed(token: &str) -> String {
    let digits = token.chars().filter(|&c| isdigit(c)).count();
    let hidden = digits >= LOG_HIDDEN_DIGITS || !token.chars().any(isalpha);
    token.chars().map(|c| if hidden && isdigit(c) { '0' } else { c }).collect()
}

/// Whether `before`, the text of a field up to the word typed into it, asks for a password: its last line has a marker in
/// it and ends with a colon (`[sudo] password for user: `), the stars shown for the letters typed so far aside.
fn password_prompt(before: &str) -> bool {
    let asks = before.trim_end_matches(|c: char| re_s(c) || LOG_PROMPT_STARS.contains(&c));
    let line = splitlines(asks, false).pop().unwrap_or_default();
    asks.ends_with(LOG_PROMPT_END) && tokens(line).into_iter().any(|(start, end)| markers().contains(&core(line.get(start..end).unwrap_or_default())))
}

/// `text` with each secret word as stars (a long token of letters and digits, the word right after a password marker, and
/// each word of `secrets`, casefolded, edge signs aside) and the digits of its numbers as zeros (`zeroed`).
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
            out.push_str(&zeroed(token));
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
    /// Whether the field asks for a password where the word stands (`field`); None from the word's first letter
    /// (`word_begins`) until the engine has asked the field about it.
    prompt: Option<bool>,
}

impl LogRedactor {
    #[must_use]
    pub fn new() -> LogRedactor {
        LogRedactor::default()
    }

    pub fn word_begins(&mut self) {
        self.prompt = None;
    }

    /// The text before the word being typed, as the engine read it from the field or saw it typed: every record until the
    /// next word begins is of a password where it asks for one (`password_prompt`). A field read again after the word may
    /// no longer show the prompt.
    pub fn field(&mut self, before: &str) {
        self.prompt = Some(self.prompt == Some(true) || password_prompt(before));
    }

    pub fn record(&mut self, payload: &Map<String, Value>) -> Map<String, Value> {
        let event = payload.get("event").and_then(Value::as_str).unwrap_or_default();
        let before = payload.get("context").and_then(Value::as_object).and_then(|context| context.get("words"));
        let previous: Vec<String> = match before.and_then(Value::as_object) {
            Some(map) => map
                .values()
                .filter_map(Value::as_str)
                .filter_map(|text| ks_text::pystr::split(text).iter().rev().map(|word| core(word)).find(|word| !signs_alone(word)))
                .collect(),
            None => Vec::new(),
        };
        let password = self.after_marker || self.prompt == Some(true) || previous.iter().any(|word| markers().contains(word));
        // The letters of a word the field was not asked about may be those of a password: a word typed in a layout chosen by
        // hand and let go by a click, the first letters of a word that is no early switch's to change. One letter tells nothing.
        let unasked = self.prompt.is_none() && matches!(event, LOG_EARLY_SWITCH_EVENT | LOG_WORD_DISCARDED_EVENT);
        let mut found = Vec::new();
        if password || unasked {
            words(&Value::Object(payload.clone()), &mut found);
            found.retain(|word| !word.is_empty() && !markers().contains(word));
        }
        let mut secrets: HashSet<String> = found.iter().filter(|word| password || word.chars().count() > 1).cloned().collect();
        if password {
            for word in found {
                // deque(maxlen=...): the oldest word goes out when a new one comes in.
                self.secrets.push_back(word);
                if self.secrets.len() > LOG_SECRET_REMEMBERED_WORDS {
                    self.secrets.pop_front();
                }
            }
        }
        secrets.extend(self.secrets.iter().cloned());
        if event == LOG_WORD_EVALUATION_EVENT
            && let Some(word) = payload.get("original").and_then(Value::as_str).map(core).filter(|word| !signs_alone(word))
        {
            self.after_marker = markers().contains(&word);
        }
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
    fn the_digits_of_a_number_are_zeros() {
        for (typed, told) in [
            ("4111111111111111", "0000000000000000"),
            ("4111 1111 12/29 7", "0000 0000 00/00 0"),
            ("+7 (912) 345-67-89", "+0 (000) 000-00-00"),
            ("№25, 3.14", "№00, 0.00"),
            // Beside letters a digit or two are the name's, more of them a number's: a date typed in the other layout.
            ("s23 mp3 a1b2 172см rx580 12ю05", "s23 mp3 a1b2 000см rx000 00ю00"),
            ("слово, word!", "слово, word!"),
        ] {
            assert_eq!(masked_text(typed, &HashSet::new()), told);
        }
        let mut redactor = LogRedactor::new();
        let out = redactor.record(&object(&json!({"event": "word_evaluation", "original": "2486013", "keyswitch_version": "0.86.1", "score": 4111})));
        assert_eq!((&out["original"], &out["keyswitch_version"], &out["score"]), (&json!("0000000"), &json!("0.86.1"), &json!(4111)));
        // Nor is what the program says a number typed: the code of a system's error, the value of a setting.
        let told = object(&json!({"event": "action_failed", "error": "SendInput: WinError 1400", "value": "level 5"}));
        assert_eq!(redactor.record(&told), told);
    }

    #[test]
    fn a_line_that_ends_with_a_colon_and_names_a_password_asks_for_one() {
        for (before, asks) in [
            ("Password: ", true),
            ("Password: ***", true),
            ("Пароль: ••• ", true),
            ("Last login: today\r\n[sudo] password for user: ", true),
            ("[sudo] пароль для user:", true),
            ("Enter passphrase for key '/home/user/.ssh/id': ", true),
            ("Password:\r\n", true),
            ("", false),
            ("***", false),
            ("user: ", false),
            ("Password for user", false),
            ("My password.\nThe list: ", false),
            ("Пароль\rСписок: ", false),
        ] {
            assert_eq!(password_prompt(before), asks, "{before:?}");
        }
    }

    /// The word `original` of `event` as the log tells it.
    fn told(redactor: &mut LogRedactor, event: &str, original: &str) -> String {
        let out = redactor.record(&object(&json!({"event": event, "original": original, "decision": {"replacement": original}})));
        assert_eq!(out["original"], out["decision"]["replacement"], "{event}");
        out["original"].as_str().expect("a word").to_owned()
    }

    #[test]
    fn a_word_typed_where_the_field_asks_for_a_password_is_masked() {
        let mut redactor = LogRedactor::new();
        redactor.field("Password: ");
        assert_eq!(told(&mut redactor, "early_switch_evaluation", "hun"), "***");
        // Read again as the terminal has gone on, the field no longer shows the prompt.
        redactor.field("Password: \r\nWelcome");
        let contradiction = redactor.record(&object(&json!({"event": "field_contradiction", "typed": "hunterkey", "field_before": "Password: hunterkey"})));
        assert_eq!((&contradiction["typed"], &contradiction["field_before"]), (&json!("*********"), &json!("Password: *********")));
        assert_eq!(told(&mut redactor, "word_evaluation", "hunterkey"), "*********");
        assert_eq!(told(&mut redactor, "word_discarded", "hunterkeys"), "**********", "told in a pause, typed on and let go");
        // The next word is one like any other, and the password stays one wherever it is told of again.
        redactor.word_begins();
        redactor.field("user@host:~$ ");
        assert_eq!(told(&mut redactor, "early_switch_evaluation", "ghb"), "ghb");
        assert_eq!(told(&mut redactor, "word_evaluation", "ghbdtn"), "ghbdtn");
        assert_eq!(told(&mut redactor, "correction_applied", "Hunterkey"), "*********");
    }

    #[test]
    fn the_letters_of_a_word_the_field_was_not_asked_about_are_masked_until_it_is_finished() {
        let mut redactor = LogRedactor::new();
        for event in ["early_switch_evaluation", "word_discarded"] {
            assert_eq!(told(&mut redactor, event, "wormhole"), "********", "{event}");
            assert_eq!(told(&mut redactor, event, "w"), "w", "{event}: a single letter tells nothing");
        }
        // Such a word is no password by that: it is not remembered.
        assert_eq!(told(&mut redactor, "word_evaluation", "wormhole"), "wormhole");
        redactor.field("");
        assert_eq!(told(&mut redactor, "word_discarded", "wormhole"), "wormhole");
        redactor.word_begins();
        assert_eq!(told(&mut redactor, "word_discarded", "wormhole"), "********", "the field was asked about the word before it");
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
        // The field, asked before the letters are told of, shows no prompt.
        let typed = |redactor: &mut LogRedactor| {
            redactor.field("");
            redactor.record(&object(&json!({"event": "early_switch_evaluation", "original": "ыгта", "replacement": "sunf"})))
        };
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
