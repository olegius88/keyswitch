//! The parts of words joined by a hyphen (`resources/hyphen-parts.txt`, read by `ks_lang::hyphen_parts`): which English parts stand
//! before a hyphen and after an English part and one, and which Russian parts stand after an English part, in the messages of
//! ru.stackoverflow, their TEST part left out. A part is named where its keys are hardly ever a part of the other language in the
//! same place; the Russian parts before a hyphen are counted in the Leipzig corpora too, where there are more of them. The same messages
//! tell which English words after a Russian one another English one follows after a space.
//!
//! `known` answers by counts alone, as the pairs of the prefix model do (`prefix_pairs`): a part is two or three letters as often as
//! not, and nothing else is to be read in them.
use crate::messages::{LEIPZIG_LICENSE, LETTER_SO_LICENSE, SO_NAMESPACE, list, or_empty, split_of, zstd_lines};
use crate::physical::{hex_digest, reading};
use ks_lang::hyphen_parts::{Part, RESOURCE_FILE};
use ks_text::{Indent, JsonOptions, pystr};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: i64 = 1;
const TOOL: &str = "crates/ks-train/src/hyphen_parts.rs";
const RECEIPT: &str = "resources/hyphen-parts.receipt.json";
pub(crate) const MESSAGES_ORIGIN: &str = "ru.stackoverflow.com via Hugging Face IlyaGusev/ru_stackoverflow@3bfd79e5, the training split of ks-train messages";
const ENGLISH: i64 = 0;
const RUSSIAN: i64 = 1;
/// How many times as often as the part its keys are in the other layout a part has to be met.
const RATIO: u64 = 30;
/// How often a part has to be met by its letters, one or two, three, and more: a short one is easily a slip in another word.
const ENOUGH_BEFORE: [u64; 3] = [30, 5, 3];
const ENOUGH_AFTER: [u64; 3] = [10, 3, 3];
/// How often an English part has to follow another for the two to be told of it.
const ENOUGH_FOLLOWING: u64 = 2;
/// What an English word after a Russian one counts as followed by before it is met: a dozen words, a quarter of them English, as after all such
/// words together. A word met seldom is told only where nearly every one after it is English.
const NEXT_ENGLISH_BEFORE_MET: u64 = 3;
const NEXT_RUSSIAN_BEFORE_MET: u64 = 9;
/// The keys pressed on a wrong screen at the next word where the layout is not the one it needs: some three at an English word after the
/// Russian layout came back, some two at a Russian one after the English layout stayed (3 600 open messages of developers, 0.94.0).
const KEYS_AT_ENGLISH: u64 = 3;
const KEYS_AT_RUSSIAN: u64 = 2;
/// The sentences of the corpora count as a third of a message each: a million of them holds a third of the joined words of as many messages.
const PROSE_SHARE: u64 = 3;
const LONGEST: usize = 32;
/// The Russian letters in a row that make a line one of Russian text.
const RUSSIAN_RUN: usize = 3;
const HYPHENS: [char; 3] = ['-', '‐', '‑'];
/// The signs around a word that are no part of it.
const EDGES: &str = ".,:;!?()\"'«»„“”…[]*_";
const FENCE: &str = "```";
const CODE_INDENTS: [&str; 2] = ["    ", "\t"];

/// How often a part was met beside a Russian part and beside an English one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Beside {
    russian: u64,
    english: u64,
}

impl Beside {
    fn all(self) -> u64 {
        self.russian + self.english
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    before: BTreeMap<String, Beside>,
    after: BTreeMap<String, Beside>,
    /// The Russian parts before a hyphen in the corpora.
    prose: BTreeMap<String, u64>,
    /// The words after an English word that stands after a Russian one with no sign between.
    next: BTreeMap<String, Beside>,
}

/// The language of a part of letters alone, in lower case.
fn language(part: &str) -> Option<i64> {
    if part.is_empty() {
        None
    } else if part.chars().all(|letter| letter.is_ascii_lowercase()) {
        Some(ENGLISH)
    } else if part.chars().all(|letter| matches!(letter, 'а'..='я' | 'ё')) {
        Some(RUSSIAN)
    } else {
        None
    }
}

/// The language of the letters of a word, whatever signs and digits stand among them: none where it has no letters or those of both.
fn written_in(word: &str) -> Option<i64> {
    language(&pystr::lower(&word.chars().filter(|letter| letter.is_alphabetic()).collect::<String>()))
}

/// The two parts of a word of two parts, in lower case, with the language of each.
fn parts(word: &str) -> Option<[(String, i64); 2]> {
    let (before, after) = word.trim_matches(|sign| EDGES.contains(sign)).split_once(HYPHENS)?;
    let [before, after] = [before, after].map(pystr::lower);
    let languages = (language(&before)?, language(&after)?);
    Some([(before, languages.0), (after, languages.1)])
}

/// Whether a line holds Russian text.
fn russian(line: &str) -> bool {
    let mut run = 0;
    line.chars().any(|letter| {
        run = if matches!(letter, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё') { run + 1 } else { 0 };
        run >= RUSSIAN_RUN
    })
}

/// The lines of a text with no code in them: a block of it is indented or fenced, and a piece of it stands between backquotes.
fn prose_lines(text: &str) -> Vec<String> {
    let (mut fenced, mut lines) = (false, Vec::new());
    for line in text.lines() {
        if line.trim_start().starts_with(FENCE) {
            fenced = !fenced;
        } else if !fenced && !CODE_INDENTS.iter().any(|indent| line.starts_with(indent)) {
            lines.push(line.split('`').step_by(2).collect::<Vec<_>>().join(" "));
        }
    }
    lines
}

impl Counts {
    fn add_message(&mut self, text: &str) {
        let beside = |counted: &mut BTreeMap<String, Beside>, part: String, other: i64| {
            let met = counted.entry(part).or_default();
            *(if other == RUSSIAN { &mut met.russian } else { &mut met.english }) += 1;
        };
        for line in prose_lines(text).iter().filter(|line| russian(line)) {
            let words: Vec<&str> = line.split_whitespace().collect();
            for three in words.windows(3) {
                let word = pystr::lower(three[1]);
                if let (Some(RUSSIAN), Some(ENGLISH), Some(after)) = (written_in(three[0]), language(&word), written_in(three[2])) {
                    beside(&mut self.next, word, after);
                }
            }
            for [(before, first), (after, second)] in words.into_iter().filter_map(parts) {
                beside(&mut self.before, before, second);
                beside(&mut self.after, after, first);
            }
        }
    }

    fn add_sentence(&mut self, sentence: &str) {
        for [(before, first), _] in sentence.split_whitespace().filter_map(parts) {
            if first == RUSSIAN {
                *self.prose.entry(before).or_insert(0) += 1;
            }
        }
    }

    /// The parts the list names, each with the sum of what is known of it (`Part`).
    fn known(&self) -> BTreeMap<String, i64> {
        let mut known: BTreeMap<String, i64> = BTreeMap::new();
        let mut tell = |part: &str, what: Part| *known.entry(part.to_owned()).or_insert(0) |= what.bit();
        let enough = |part: &str, least: [u64; 3]| least[part.chars().count().saturating_sub(2).min(2)];
        let short = |part: &str| part.chars().count() <= LONGEST;
        for (part, met) in self.before.iter().filter(|(part, _)| short(part) && language(part) == Some(ENGLISH)) {
            let keys = reading(part, ENGLISH);
            let other = PROSE_SHARE * self.before.get(&keys).map_or(0, |met| met.all()) + self.prose.get(&keys).unwrap_or(&0);
            if met.all() >= enough(part, ENOUGH_BEFORE) && PROSE_SHARE * met.all() >= RATIO * other {
                tell(part, Part::EnglishBefore);
            }
            if met.english >= ENOUGH_FOLLOWING && met.english > met.russian {
                tell(part, Part::EnglishFollows);
            }
        }
        for (part, met) in self.after.iter().filter(|(part, _)| short(part)) {
            let (typed_in, what) = if language(part) == Some(ENGLISH) { (ENGLISH, Part::EnglishAfter) } else { (RUSSIAN, Part::RussianAfter) };
            let other = self.after.get(&reading(part, typed_in)).map_or(0, |met| met.english);
            if met.english >= enough(part, ENOUGH_AFTER) && met.english >= RATIO * other {
                tell(part, what);
            }
        }
        for (word, _) in self.next.iter().filter(|(word, met)| short(word) && KEYS_AT_ENGLISH * (met.english + NEXT_ENGLISH_BEFORE_MET) >= KEYS_AT_RUSSIAN * (met.russian + NEXT_RUSSIAN_BEFORE_MET)) {
            tell(word, Part::EnglishNext);
        }
        known
    }
}

pub struct Paths {
    /// The dump of ru.stackoverflow, and the sentences of the Leipzig corpora.
    pub messages: PathBuf,
    pub prose: Vec<PathBuf>,
}

impl Paths {
    /// Where the sources lie in a private folder of the working tree.
    #[must_use]
    pub fn in_private(private: &Path) -> Paths {
        let corpora = ["rus_news_2023_1M", "rus_newscrawl-public_2018_1M", "rus_wikipedia_2021_1M"];
        Paths {
            messages: private.join("devchat-2026-11-18/dump/ru_stackoverflow.jsonl.zst"),
            prose: corpora.iter().map(|name| private.join(format!("sources-2026-10-23/leipzig/{name}-sentences.txt"))).collect(),
        }
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Receipt {
    schema_version: i64,
    tool: String,
    ratio: u64,
    enough_before: [u64; 3],
    enough_after: [u64; 3],
    enough_following: u64,
    next_english_before_met: u64,
    next_russian_before_met: u64,
    keys_at_english: u64,
    keys_at_russian: u64,
    messages: Source,
    prose: Vec<Source>,
    parts: usize,
    sha256: String,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Source {
    file: String,
    sha256: String,
    origin: String,
    license: String,
}

fn source(path: &Path, origin: &str, license: &str) -> Result<Source, String> {
    let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Ok(Source { file, sha256: crate::corpus::checksum(path)?, origin: origin.to_owned(), license: license.to_owned() })
}

/// The command: write the list and its receipt, or with `verify` check the ones of the tree against the sources.
pub fn command(root: &Path, paths: &Paths, verify: bool) -> Result<bool, String> {
    let mut counts = Counts::default();
    zstd_lines(&paths.messages, |record| {
        let question = record.get("question_id").ok_or("a question")?.as_i64().ok_or("a question id")?;
        if split_of(SO_NAMESPACE, &question.to_string()) == "train" {
            let of_comments = |of| list(of, "comments").iter().map(|comment| or_empty(comment, "text"));
            let answers = list(record, "answers").iter().flat_map(|answer| std::iter::once(or_empty(answer, "text_markdown")).chain(of_comments(answer)));
            for text in [or_empty(record, "title"), or_empty(record, "text_markdown")].into_iter().chain(of_comments(record)).chain(answers) {
                counts.add_message(text);
            }
        }
        Ok(())
    })?;
    for path in &paths.prose {
        let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
        for line in BufReader::new(file).lines() {
            counts.add_sentence(&line.map_err(|error| error.to_string())?);
        }
    }
    let known = counts.known();
    let text: String = known.iter().map(|(part, known)| format!("{part} {known}\n")).collect();
    let receipt = Receipt {
        schema_version: SCHEMA_VERSION,
        tool: TOOL.to_owned(),
        ratio: RATIO,
        enough_before: ENOUGH_BEFORE,
        enough_after: ENOUGH_AFTER,
        enough_following: ENOUGH_FOLLOWING,
        next_english_before_met: NEXT_ENGLISH_BEFORE_MET,
        next_russian_before_met: NEXT_RUSSIAN_BEFORE_MET,
        keys_at_english: KEYS_AT_ENGLISH,
        keys_at_russian: KEYS_AT_RUSSIAN,
        messages: source(&paths.messages, MESSAGES_ORIGIN, LETTER_SO_LICENSE)?,
        prose: paths.prose.iter().map(|path| source(path, "Leipzig Corpora Collection", LEIPZIG_LICENSE)).collect::<Result<_, String>>()?,
        parts: known.len(),
        sha256: hex_digest(&text),
    };
    let readable = JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(2)), ..JsonOptions::default() };
    let files = [(format!("resources/{RESOURCE_FILE}"), text), (RECEIPT.to_owned(), ks_text::json::dumps(&receipt, &readable) + "\n")];
    if verify {
        let differ: Vec<&str> = files.iter().filter(|(name, text)| std::fs::read(root.join(name)).map_or(true, |bytes| bytes != text.as_bytes())).map(|(name, _)| name.as_str()).collect();
        println!("{}", if differ.is_empty() { "verified".to_owned() } else { format!("differs: {}", differ.join(", ")) });
        return Ok(differ.is_empty());
    }
    for (name, text) in &files {
        std::fs::write(root.join(name), text).map_err(|error| format!("{name}: {error}"))?;
    }
    println!("{} parts", known.len());
    Ok(true)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn counted(messages: &[(&str, usize)], sentences: &[(&str, usize)]) -> BTreeMap<String, i64> {
        let mut counts = Counts::default();
        for (text, times) in messages {
            (0..*times).for_each(|_| counts.add_message(text));
        }
        for (text, times) in sentences {
            (0..*times).for_each(|_| counts.add_sentence(text));
        }
        counts.known()
    }

    #[test]
    fn a_part_is_known_where_it_is_met_enough_and_its_keys_are_not() {
        let known = counted(&[("Это html-код и «html-файл», вот", 3), ("нужен wi-fi дома", 31), ("такой callback-ов много", 12)], &[]);
        assert_eq!(known["html"], Part::EnglishBefore.bit());
        assert_eq!(known["wi"], Part::EnglishBefore.bit() | Part::EnglishFollows.bit());
        assert_eq!((known["fi"], known["ов"], known["код"]), (Part::EnglishAfter.bit(), Part::RussianAfter.bit(), Part::RussianAfter.bit()));
        // Two letters met five times tell nothing of themselves, but what follows them is told.
        assert_eq!(counted(&[("нужен wi-fi дома", 5)], &[]), BTreeMap::from([("wi".to_owned(), Part::EnglishFollows.bit())]));
        // The keys of `yt` are the Russian `не`, which stands before a hyphen in messages and in prose.
        assert_eq!(counted(&[("канал yt-код тут", 40), ("это не-код тут", 2)], &[]).get("yt"), None);
        assert_eq!(counted(&[("канал yt-код тут", 40)], &[("не-код", 9)]).get("yt"), None);
        assert!(counted(&[("канал yt-код тут", 40)], &[("не-код", 3), ("yt-код", 9)]).contains_key("yt"));
        // Neither is `f` told from the Russian `а` after an English part, met one time in twenty.
        assert_eq!(counted(&[("это set-а вот", 40), ("это set-f вот", 2)], &[]).get("а"), None);
        let long = "a".repeat(LONGEST + 1);
        assert_eq!(counted(&[(&format!("это {long}-{long} вот"), 40)], &[]), BTreeMap::new());
    }

    #[test]
    fn a_word_is_told_by_what_follows_it_after_a_russian_one() {
        let following = |messages: &[(&str, usize)]| counted(messages, &[]).into_iter().filter(|(_, known)| known & Part::EnglishNext.bit() != 0).map(|(word, _)| word).collect::<Vec<_>>();
        assert_eq!(following(&[("ставлю Visual Studio 2022, потом", 20)]), ["visual"]);
        assert_eq!(following(&[("ставлю git clone", 90), ("через git на сервер", 110)]), ["git"]);
        // Met too seldom, followed by a Russian word more often, after no Russian word, with a sign after it, before a number.
        for (text, times) in [("ставлю visual studio", 2), ("через docker на сервер", 40), ("ставлю git clone и через git пишу код, но git потом", 20), ("visual studio стоит", 40), ("ставлю visual, studio", 40), ("ставлю visual 2022 тут", 40)] {
            assert_eq!(following(&[(text, times)]), Vec::<String>::new(), "{text}");
        }
        let long = "a".repeat(LONGEST + 1);
        assert_eq!(following(&[(&format!("ставлю {long} studio"), 40)]), Vec::<String>::new());
        assert_eq!((written_in("Studio,"), written_in("«вот»"), written_in("2022"), written_in("php-код")), (Some(ENGLISH), Some(RUSSIAN), None, None));
    }

    #[test]
    fn a_word_is_two_parts_of_letters_in_a_line_of_russian_text() {
        assert_eq!(parts("«Html-Код»,"), Some([("html".to_owned(), ENGLISH), ("код".to_owned(), RUSSIAN)]));
        for word in ["html", "-код", "html-", "a-b-c", "x2-код", "htмl-код", "utf-8"] {
            assert_eq!(parts(word), None, "{word}");
        }
        assert!(russian("a код b") && !russian("да no"));
        assert_eq!(prose_lines("один `x-y` два\n    a-b\n\ta-b\n```\nc-d\n```\nтри"), ["один   два", "три"]);
        assert_eq!(counted(&[("front-end only", 9), ("    код wi-fi", 9)], &[]), BTreeMap::new());
    }

    #[test]
    fn the_command_writes_the_list_of_the_training_part_and_checks_it() {
        let folder = std::env::temp_dir().join(format!("ks-train-hyphen-parts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let private = folder.join("private");
        let paths = Paths::in_private(&private);
        for path in std::iter::once(&paths.messages).chain(&paths.prose) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "1\tэто не-код\n").unwrap();
        }
        std::fs::create_dir_all(folder.join("resources")).unwrap();
        // Of every question the same three places are read; those of the other parts are not.
        let question = |part: &str| (1..1000).find(|id: &i64| split_of(SO_NAMESPACE, &id.to_string()) == part).unwrap();
        let record = |id: i64, word: &str| {
            serde_json::json!({"question_id": id, "title": format!("такой {word} тут"), "text_markdown": "", "comments": [{"text": format!("ещё {word} тут")}],
                "answers": [{"text_markdown": format!("вот {word} тут"), "comments": [{"text": "да"}]}]})
        };
        let lines = [record(question("train"), "html-код"), record(question("test"), "java-код"), record(question("dev"), "perl-код")].map(|record| record.to_string()).join("\n");
        std::fs::write(&paths.messages, ruzstd::encoding::compress_to_vec(lines.as_bytes(), ruzstd::encoding::CompressionLevel::Fastest)).unwrap();
        assert!(command(&folder, &paths, false).unwrap() && command(&folder, &paths, true).unwrap());
        assert_eq!(std::fs::read_to_string(folder.join("resources/hyphen-parts.txt")).unwrap(), "html 1\nкод 8\n");
        let parts = ks_lang::hyphen_parts::HyphenParts::load(&folder.join("resources")).unwrap();
        assert!(parts.tells("html", Part::EnglishBefore) && !parts.tells("java", Part::EnglishBefore));
        let receipt: Receipt = ks_text::json::loads(std::fs::read(folder.join(RECEIPT)).unwrap()).unwrap();
        assert_eq!((receipt.parts, receipt.prose.len()), (2, 3));
        std::fs::write(folder.join("resources/hyphen-parts.txt"), "html 1\n").unwrap();
        assert!(!command(&folder, &paths, true).unwrap());
        std::fs::remove_file(&paths.prose[0]).unwrap();
        assert!(command(&folder, &paths, false).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
