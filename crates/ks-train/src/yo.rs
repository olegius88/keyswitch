//! The Russian words written with `ё` alone (`resources/yo-ru_RU.txt`, read by `ks_lang::yo`): the forms the dictionary of
//! `eyo-kernel` calls safe, where the frequency list of `OpenSubtitles` 2018 finds no other word in their spelling with `е`.
use crate::typo_frequency::{self, SOURCES, alphabet, digest, pinned_text, read_counts};
use ks_context::constants::TYPO_RUSSIAN_LOCALE;
use ks_text::{Indent, JsonOptions};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: i64 = 1;
const TOOL: &str = "crates/ks-train/src/yo.rs";
const LIST: &str = "resources/yo-ru_RU.txt";
const RECEIPT: &str = "resources/yo-ru_RU.receipt.json";
const REPOSITORY: &str = "https://github.com/e2yo/eyo-kernel";
const COMMIT: &str = "95577dfb33127956d1f5bd70d898e2af0df8cd97";
const PATH_IN_REPOSITORY: &str = "dictionary/safe.txt";
const SHA256: &str = "11fc6d9c3cc6d0fff6a21cd642fa6aecbf3f9eb784f84ccd78141f32e51e0693";
const LICENSE: &str = "MIT, packaging/third-party-licenses/eyo-kernel.txt";
const ATTRIBUTION: &str = "Denis Seleznev, eyo-kernel";
/// The least share of the spelling with `ё` in what the subtitles count of a form, in hundredths. They write a word that has
/// `ё` with it two times out of five; a form they hardly ever write so is mostly another word (`тесла`, `дем`, `прем`, `тек`).
const MIN_PERCENT: i64 = 8;
/// Forms the dictionary leaves out for a twin nobody means: `полет` is a form of `полоть`, `объем` one of `объесть`.
const ADDED: [&str; 9] = ["боёв", "живёте", "козёл", "объём", "подъём", "полёт", "твёрдо", "тёмным", "чёрным"];
/// Forms the dictionary calls safe, though what they are without `ё` is a form of its own.
const TWO_SPELLINGS: [&str; 38] = [
    // The future of `сознать`, `сознаться`, `стаять`, `обернуть`, `повернуть`, `перечеркнуть`, `переплести` and `припечь`.
    "сознаём", "сознаёт", "сознаёте", "сознаёшься", "сознаётся", "сознаётесь", "стаёт", "обёрнут", "повёрнут", "перечёркнут", "переплёту", "припёку",
    // `черчу`; the past of `добреть` and `седеть`; `истекший`, the last; `совершен` of `совершенный`.
    "чёрчу", "добрёл", "сёдел", "истёкший", "совершён",
    // The comparatives `родней` and `западней`, and the plurals `лыжней`, `пятерней`, `размазней`, `резней` and `культей`.
    "роднёй", "западнёй", "лыжнёй", "пятернёй", "размазнёй", "резнёй", "культёй",
    // After `в` and `о`: `в шмотье`, `в порожнем`.
    "дурьё", "шмотьё", "вороньём", "порожнём",
    // `помета` and `Белла`; the short `мед` of medicine, `жен` of `женский` and `сем` of `семестр`.
    "помёт", "помёта", "помёте", "бёлле", "мёд", "мёда", "мёде", "мёдом", "жён", "сём",
];

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Receipt {
    schema_version: i64,
    tool: String,
    parameters: Parameters,
    /// The dictionary, and the list of the subtitles.
    words: Source,
    counts: Source,
    selection: Selection,
    file: File,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Parameters {
    min_percent: i64,
    added: Vec<String>,
    two_spellings: Vec<String>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Source {
    repository: String,
    commit: String,
    path: String,
    sha256: String,
    license: String,
    attribution: String,
}

/// How many forms the dictionary lists in lower case, and how many are in the file.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Selection {
    listed: usize,
    forms: usize,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct File {
    path: String,
    bytes: usize,
    sha256: String,
}

/// The forms the dictionary lists in lower case. A line is a word or `stem(ending|ending|)`, and `#` opens a remark. A form
/// with a capital is a name's, and one after `_` is no word where a sentence begins.
fn listed(text: &str) -> Vec<String> {
    let mut forms = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        let (stem, endings) = line.split_once('(').unwrap_or((line, ""));
        forms.extend(endings.trim_end_matches(')').split('|').map(|ending| format!("{stem}{ending}")));
    }
    forms.retain(|form| form.contains('ё') && form.chars().all(|letter| matches!(letter, 'а'..='я' | 'ё')));
    forms
}

/// The forms of the file by their spelling with `е`, which is their order there.
fn chosen(listed: &[String], counts: &HashMap<String, i64>) -> BTreeMap<String, String> {
    let plain = |form: &str| form.replace('ё', "е");
    let count = |form: &str| counts.get(form).copied().unwrap_or(0);
    let agreed = |form: &&str| {
        let dotted = count(form);
        dotted > 0 && dotted * 100 >= (dotted + count(&plain(form))) * MIN_PERCENT
    };
    let forms = listed.iter().map(String::as_str).filter(agreed).chain(ADDED).filter(|form| !TWO_SPELLINGS.contains(form));
    forms.map(|form| (plain(form), form.to_owned())).collect()
}

pub struct Paths {
    /// The dictionary, and the list of the subtitles.
    pub words: PathBuf,
    pub counts: PathBuf,
    /// What each must be, in that order.
    pub pins: [String; 2],
}

impl Paths {
    /// Where the sources lie in a private folder of the working tree.
    #[must_use]
    pub fn in_private(private: &Path) -> Paths {
        Paths {
            words: private.join("yo/eyo-kernel/safe.txt"),
            counts: private.join(SOURCES[0].default),
            pins: [SHA256.to_owned(), SOURCES[0].sha256.to_owned()],
        }
    }
}

/// The command: write the file and its receipt, or with `verify` check the ones of the tree against the sources.
pub fn command(root: &Path, paths: &Paths, verify: bool) -> Result<bool, String> {
    let read = |path: &Path, pin: &str| String::from_utf8(pinned_text(path, pin)?).map_err(|error| error.to_string());
    let listed = listed(&read(&paths.words, &paths.pins[0])?);
    let (counts, _) = read_counts(&read(&paths.counts, &paths.pins[1])?, alphabet(TYPO_RUSSIAN_LOCALE));
    let forms = chosen(&listed, &counts);
    let list: String = forms.values().map(|form| format!("{form}\n")).collect();
    let texts = |forms: &[&str]| forms.iter().map(|form| (*form).to_owned()).collect();
    let receipt = Receipt {
        schema_version: SCHEMA_VERSION,
        tool: TOOL.to_owned(),
        parameters: Parameters { min_percent: MIN_PERCENT, added: texts(&ADDED), two_spellings: texts(&TWO_SPELLINGS) },
        words: Source {
            repository: REPOSITORY.to_owned(),
            commit: COMMIT.to_owned(),
            path: PATH_IN_REPOSITORY.to_owned(),
            sha256: paths.pins[0].clone(),
            license: LICENSE.to_owned(),
            attribution: ATTRIBUTION.to_owned(),
        },
        counts: Source {
            repository: typo_frequency::REPOSITORY.to_owned(),
            commit: typo_frequency::COMMIT.to_owned(),
            path: SOURCES[0].path_in_repository.to_owned(),
            sha256: paths.pins[1].clone(),
            license: typo_frequency::LICENSE.to_owned(),
            attribution: typo_frequency::ATTRIBUTION.to_owned(),
        },
        selection: Selection { listed: listed.len(), forms: forms.len() },
        file: File { path: LIST.to_owned(), bytes: list.len(), sha256: digest(list.as_bytes()) },
    };
    let readable = JsonOptions { ensure_ascii: false, indent: Some(Indent::Spaces(2)), ..JsonOptions::default() };
    let files = [(LIST, list), (RECEIPT, ks_text::json::dumps(&receipt, &readable) + "\n")];
    if verify {
        let same = |name: &str, text: &str| std::fs::read(root.join(name)).is_ok_and(|bytes| bytes == text.as_bytes());
        let differ: Vec<&str> = files.iter().filter(|(name, text)| !same(name, text)).map(|(name, _)| *name).collect();
        println!("{}", if differ.is_empty() { "verified".to_owned() } else { format!("differs: {}", differ.join(", ")) });
        return Ok(differ.is_empty());
    }
    for (name, text) in &files {
        std::fs::write(root.join(name), text).map_err(|error| format!("{name}: {error}"))?;
    }
    println!("{} forms of {}", forms.len(), listed.len());
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: &str = "Алён(а|у)\n_киёв# город\nещё\nсамолёт(|а|ы) # remark\nтесл(а|ы)\nтёсл(а|ы)\nсознаётся\nредчёт\nдалеко\n\nвсё-таки\n";
    const COUNTS: &str = "еще 60\nещё 40\nсамолет 92\nсамолёт 8\nсамолета 93\nсамолёта 7\nсамолёты 1\nтесла 990\nтёсла 10\nсознаётся 50\nредчет 3\nword 5\n";

    /// A tree with a `resources` folder, and the sources beside it.
    fn small(name: &str, words: &str, counts: &str) -> (PathBuf, Paths) {
        let root = std::env::temp_dir().join(format!("ks-train-yo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("resources")).unwrap();
        let source = |file: &str, text: &str| {
            std::fs::write(root.join(file), text).unwrap();
            (root.join(file), digest(text.as_bytes()))
        };
        let ((words, first), (counts, second)) = (source("safe.txt", words), source("ru_full.txt", counts));
        (root, Paths { words, counts, pins: [first, second] })
    }

    #[test]
    fn a_form_is_a_word_or_a_stem_with_its_endings_in_lower_case() {
        assert_eq!(listed(WORDS), ["ещё", "самолёт", "самолёта", "самолёты", "тёсла", "тёслы", "сознаётся", "редчёт"]);
    }

    #[test]
    fn the_list_holds_the_forms_the_subtitles_agree_on() {
        let (root, paths) = small("command", WORDS, COUNTS);
        assert!(command(&root, &paths, false).unwrap());
        // `самолёта` and `тёсла` are written so too seldom, `редчёт` never, and `сознаётся` has another spelling.
        let list = std::fs::read_to_string(root.join(LIST)).unwrap();
        assert_eq!(list, "боёв\nещё\nживёте\nкозёл\nобъём\nподъём\nполёт\nсамолёт\nсамолёты\nтвёрдо\nтёмным\nчёрным\n");
        assert_eq!(ks_lang::yo::YoTable::load(&root.join("resources")).unwrap().dotted("Самолет").as_deref(), Some("Самолёт"));
        let receipt: Receipt = ks_text::json::loads(std::fs::read(root.join(RECEIPT)).unwrap()).unwrap();
        assert_eq!((&receipt.selection, receipt.file.bytes, &receipt.file.sha256), (&Selection { listed: 8, forms: 12 }, list.len(), &digest(list.as_bytes())));
        assert_eq!([&receipt.words.sha256, &receipt.counts.sha256], [&paths.pins[0], &paths.pins[1]]);
        // The same sources verify it; a file that is another or is not there does not.
        assert!(command(&root, &paths, true).unwrap());
        for name in [LIST, RECEIPT] {
            let bytes = std::fs::read(root.join(name)).unwrap();
            std::fs::write(root.join(name), b"other").unwrap();
            assert!(!command(&root, &paths, true).unwrap(), "{name}");
            std::fs::remove_file(root.join(name)).unwrap();
            assert!(!command(&root, &paths, true).unwrap(), "{name}");
            std::fs::write(root.join(name), bytes).unwrap();
        }
        // Sources that are not the pinned ones, or no text, and a tree with no place for the list.
        let wrong = Paths { pins: [paths.pins[1].clone(), paths.pins[0].clone()], words: paths.words.clone(), counts: paths.counts.clone() };
        assert!(command(&root, &wrong, true).unwrap_err().contains("differs from the pinned"));
        std::fs::write(&paths.words, b"\xd0").unwrap();
        let broken = Paths { pins: [digest(b"\xd0"), paths.pins[1].clone()], words: paths.words.clone(), counts: paths.counts.clone() };
        assert!(command(&root, &broken, false).unwrap_err().contains("utf-8"));
        std::fs::write(&paths.words, WORDS).unwrap();
        assert!(command(&root.join("nowhere"), &paths, false).unwrap_err().contains(LIST));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The sources are not in the repository: what can be checked without them is that the list is the one of its receipt.
    #[test]
    fn the_list_of_the_repository_is_the_one_its_receipt_names() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let list = std::fs::read_to_string(root.join(LIST)).unwrap();
        let receipt: Receipt = ks_text::json::loads(std::fs::read(root.join(RECEIPT)).unwrap()).unwrap();
        assert_eq!((receipt.file.bytes, receipt.file.sha256), (list.len(), digest(list.as_bytes())));
        assert_eq!(receipt.selection.forms, list.lines().count());
        let paths = Paths::in_private(Path::new(".t"));
        assert_eq!([receipt.words.sha256, receipt.counts.sha256], paths.pins);
        assert_eq!((paths.words, paths.counts), (PathBuf::from(".t/yo/eyo-kernel/safe.txt"), Path::new(".t").join(SOURCES[0].default)));
        // Words of one spelling are in it, and those of two are not, whatever each source says of them.
        let table = ks_lang::yo::YoTable::load(&root.join("resources")).unwrap();
        for form in ADDED.into_iter().chain(["ещё", "её", "пришёл", "самолёт", "посёлка", "учёт", "объёма", "трёхколёсный"]) {
            assert_eq!(table.dotted(&form.replace('ё', "е")).as_deref(), Some(form));
        }
        for form in TWO_SPELLINGS.into_iter().chain(["всё", "чём", "нём", "узнаёт", "берёт", "нёбо", "бельё", "жильё", "счёту", "крёстный", "тёсла", "тёк", "тёмно"]) {
            assert_eq!(table.dotted(&form.replace('ё', "е")), None, "{form}");
        }
    }
}
