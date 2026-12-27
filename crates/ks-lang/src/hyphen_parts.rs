//! The parts of words joined by a hyphen, as Russian texts hold them: `wi` of `Wi-Fi`, `php` of `php-код`, `ов` of `callback-ов`.
//!
//! The keys of a part tell its language nearly always: of 6 864 English parts that stand before a hyphen in open messages of
//! developers the keys of 147 are a Russian part too, most of them a letter or two long. The list (`ks-train hyphen-parts`) holds
//! the parts told so, in lower case, one to a line, in order, each with the sum of what is known of it (`Part`). It holds, too, the English
//! words of Russian texts that another English one often follows after a space: `visual` of `Visual Studio`.

use crate::load_error::{read_limited, LoadError};
use crate::packaged::packaged;
use crate::tables::WordTable;
use ks_stored::stored;
use ks_text::pystr;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

pub const RESOURCE_FILE: &str = "hyphen-parts.txt";
const MAX_BYTES: usize = 4 * 1024 * 1024;

/// What the list says of a part, each a bit of its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// An English part before a hyphen, whose keys in the Russian layout are no Russian part that stands there.
    EnglishBefore,
    /// An English part before a hyphen that an English one follows more often than a Russian one.
    EnglishFollows,
    /// An English part after an English one, whose keys are no Russian part that stands there.
    EnglishAfter,
    /// A Russian part after an English one, whose keys are no English part that stands there.
    RussianAfter,
    /// An English word after a Russian one that an English one follows after a space so often that the layout is better left on.
    EnglishNext,
}

impl Part {
    /// The bit of the part's number that says so.
    #[must_use]
    pub const fn bit(self) -> i64 {
        match self {
            Part::EnglishBefore => 1,
            Part::EnglishFollows => 2,
            Part::EnglishAfter => 4,
            Part::RussianAfter => 8,
            Part::EnglishNext => 16,
        }
    }
}

const ALL_BITS: i64 = 31;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HyphenParts {
    parts: WordTable,
}

stored!(struct HyphenParts { parts });

/// What a read of the list gave, by the `resources` folder it was asked of.
type Read = BTreeMap<PathBuf, Result<Arc<HyphenParts>, LoadError>>;

impl HyphenParts {
    /// `load`, asked once per process: every engine over one folder takes the same list, or the same error.
    pub fn shared(resource_dir: &Path) -> Result<Arc<HyphenParts>, LoadError> {
        static SHARED: Mutex<Read> = Mutex::new(BTreeMap::new());
        let mut read = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        read.entry(resource_dir.to_path_buf()).or_insert_with(|| Self::load(resource_dir).map(Arc::new)).clone()
    }

    /// The list of a `resources` folder: the table a package carries in its place, or the file of a tree. One that is not
    /// there or holds what no such list does is an error.
    pub fn load(resource_dir: &Path) -> Result<HyphenParts, LoadError> {
        let path = resource_dir.join(RESOURCE_FILE);
        if let Some(table) = packaged(&path)? {
            return Ok(table);
        }
        let raw = read_limited(&path, MAX_BYTES)?;
        if raw.len() > MAX_BYTES {
            return Err(LoadError::value("the list of parts of joined words is too large"));
        }
        let text = String::from_utf8(raw).map_err(|error| LoadError { name: "UnicodeDecodeError", message: error.to_string() })?;
        let mut parts: Vec<(String, i64)> = Vec::new();
        for line in text.lines() {
            let read = line.split_once(' ').and_then(|(part, known)| Some((part, known.parse::<i64>().ok()?)));
            let Some((part, known)) = read.filter(|(part, known)| {
                let letters = part.chars().all(|letter| letter.is_ascii_lowercase()) || part.chars().all(|letter| matches!(letter, 'а'..='я' | 'ё'));
                letters && !part.is_empty() && (1..=ALL_BITS).contains(known) && parts.last().is_none_or(|(before, _)| before.as_str() < *part)
            }) else {
                return Err(LoadError::value(format!("invalid list of parts of joined words: {line}")));
            };
            parts.push((part.to_owned(), known));
        }
        if parts.is_empty() {
            return Err(LoadError::value("the list of parts of joined words is empty"));
        }
        Ok(HyphenParts { parts: WordTable::from_pairs(parts) })
    }

    /// Whether a part of the list begins with these letters, in whatever case they are typed.
    #[must_use]
    pub fn begins(&self, letters: &str) -> bool {
        self.parts.has_prefix(&pystr::casefold(letters))
    }

    /// Whether `known` is told of `part`, in whatever case it is typed.
    #[must_use]
    pub fn tells(&self, part: &str, known: Part) -> bool {
        self.parts.get(&pystr::casefold(part)).is_some_and(|bits| bits & known.bit() != 0)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::packaged::write_table;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ks-lang-hyphen-parts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn of(folder: &Path, list: &[u8]) -> Result<HyphenParts, LoadError> {
        std::fs::write(folder.join(RESOURCE_FILE), list).unwrap();
        HyphenParts::load(folder)
    }

    #[test]
    fn a_part_is_told_by_its_bits_in_whatever_case() {
        let folder = folder("bits");
        let parts = of(&folder, "fi 4\nphp 1\nvisual 16\nwi 3\nов 8\n".as_bytes()).unwrap();
        let told: [(&str, &[Part]); 8] = [
            ("php", &[Part::EnglishBefore]),
            ("PHP", &[Part::EnglishBefore]),
            ("Wi", &[Part::EnglishBefore, Part::EnglishFollows]),
            ("fi", &[Part::EnglishAfter]),
            ("ОВ", &[Part::RussianAfter]),
            ("Visual", &[Part::EnglishNext]),
            ("ph", &[]),
            ("", &[]),
        ];
        for (part, known) in told {
            for bit in [Part::EnglishBefore, Part::EnglishFollows, Part::EnglishAfter, Part::RussianAfter, Part::EnglishNext] {
                assert_eq!(parts.tells(part, bit), known.contains(&bit), "{part} {bit:?}");
            }
        }
        assert!(parts.begins("Ph") && parts.begins("о") && !parts.begins("hp") && !parts.begins("овен"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_list_that_is_none_is_an_error() {
        let folder = folder("errors");
        assert!(HyphenParts::load(&folder).is_err());
        let wrong = ["", "php\n", "php one\n", "php 0\n", "php 32\n", " 1\n", "PHP 1\n", "phпр 1\n", "wi 1\nphp 1\n", "php 1\nphp 1\n"];
        for list in wrong {
            assert!(of(&folder, list.as_bytes()).is_err(), "{list:?}");
        }
        assert_eq!(of(&folder, &[0xff, b'\n']).unwrap_err().name, "UnicodeDecodeError");
        assert!(of(&folder, &vec![b'a'; MAX_BYTES + 1]).unwrap_err().message.contains("too large"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_package_carries_the_table_in_place_of_the_list() {
        let folder = folder("packaged");
        let parts = of(&folder, b"php 1\n").unwrap();
        write_table(&folder, RESOURCE_FILE, &parts).unwrap();
        std::fs::remove_file(folder.join(RESOURCE_FILE)).unwrap();
        assert_eq!(HyphenParts::load(&folder).unwrap(), parts);
        let shared = HyphenParts::shared(&folder).unwrap();
        assert!(Arc::ptr_eq(&shared, &HyphenParts::shared(&folder).unwrap()));
        std::fs::write(folder.join("hyphen-parts.kst"), b"KSTABLE1 and no table").unwrap();
        assert!(HyphenParts::load(&folder).unwrap_err().message.contains("hyphen-parts.kst"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
