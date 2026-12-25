//! The Russian words written with `ё` alone (`detection.restore_yo`): `еще` is `ещё`, `самолет` is `самолёт`.
//!
//! The list (`ks-train yo`) holds each form with its `ё`, one to a line, in the order of their spelling with `е`. A word
//! with two spellings is not in it: whether `все` is `всё`, or `белье` is `бельё`, only the sentence says.

use crate::load_error::{read_limited, LoadError};
use crate::packaged::packaged;
use crate::tables::WordTable;
use ks_stored::stored;
use ks_text::pystr;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

pub const RESOURCE_FILE: &str = "yo-ru_RU.txt";
const MAX_BYTES: usize = 1024 * 1024;
/// The places of the `ё` of a form are the bits of one number.
const MAX_LETTERS: usize = 32;

/// The forms by their spelling with `е`, each with the places of its `ё`: the first letter is the lowest bit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YoTable {
    places: WordTable,
}

stored!(struct YoTable { places });

/// What a read of the list gave, by the `resources` folder it was asked of.
type Read = BTreeMap<PathBuf, Result<Arc<YoTable>, LoadError>>;

impl YoTable {
    /// `load`, asked once per process: every engine over one folder takes the same table, or the same error.
    pub fn shared(resource_dir: &Path) -> Result<Arc<YoTable>, LoadError> {
        static SHARED: Mutex<Read> = Mutex::new(BTreeMap::new());
        let mut read = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        read.entry(resource_dir.to_path_buf()).or_insert_with(|| Self::load(resource_dir).map(Arc::new)).clone()
    }

    /// The list of a `resources` folder: the table a package carries in its place, or the file of a tree. One that is not
    /// there or holds what no such list does is an error.
    pub fn load(resource_dir: &Path) -> Result<YoTable, LoadError> {
        let path = resource_dir.join(RESOURCE_FILE);
        if let Some(table) = packaged(&path)? {
            return Ok(table);
        }
        let raw = read_limited(&path, MAX_BYTES)?;
        if raw.len() > MAX_BYTES {
            return Err(LoadError::value("the list of words with ё is too large"));
        }
        let text = String::from_utf8(raw).map_err(|error| LoadError { name: "UnicodeDecodeError", message: error.to_string() })?;
        let mut forms: Vec<(String, i64)> = Vec::new();
        for form in text.lines() {
            let plain = form.replace('ё', "е");
            let letters = form.chars().all(|letter| matches!(letter, 'а'..='я' | 'ё')) && form.chars().count() <= MAX_LETTERS;
            if !letters || plain == form || forms.last().is_some_and(|(before, _)| *before >= plain) {
                return Err(LoadError::value(format!("invalid list of words with ё: {form}")));
            }
            forms.push((plain, form.chars().enumerate().filter(|(_, letter)| *letter == 'ё').map(|(place, _)| 1 << place).sum()));
        }
        if forms.is_empty() {
            return Err(LoadError::value("the list of words with ё is empty"));
        }
        Ok(YoTable { places: WordTable::from_pairs(forms) })
    }

    /// `word`, in lower case or with its first letter alone a capital, with its `ё`. None for a word the list does not
    /// hold, as it holds none with a `ё` typed already or with a sign inside, and for one in capitals.
    #[must_use]
    pub fn dotted(&self, word: &str) -> Option<String> {
        let plain = pystr::lower(word);
        if !word.chars().skip(1).eq(plain.chars().skip(1)) {
            return None;
        }
        let places = self.places.get(&plain)?;
        let put = |(place, letter): (usize, char)| match letter {
            _ if (places >> place) & 1 == 0 => letter,
            'Е' => 'Ё',
            _ => 'ё',
        };
        Some(word.chars().enumerate().map(put).collect())
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::packaged::write_table;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("ks-lang-yo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn of(folder: &Path, list: &[u8]) -> Result<YoTable, LoadError> {
        std::fs::write(folder.join(RESOURCE_FILE), list).unwrap();
        YoTable::load(folder)
    }

    #[test]
    fn a_word_gets_its_yo_in_lower_case_and_after_a_capital() {
        let folder = folder("dotted");
        let table = of(&folder, "ёлка\nещё\nтрёхколёсный\n".as_bytes()).unwrap();
        for (word, dotted) in [("еще", "ещё"), ("Еще", "Ещё"), ("елка", "ёлка"), ("Елка", "Ёлка"), ("трехколесный", "трёхколёсный"), ("Трехколесный", "Трёхколёсный")] {
            assert_eq!(table.dotted(word).as_deref(), Some(dotted), "{word}");
        }
        // Dotted already, whole or in part; in capitals or with one inside; with a sign inside; no word of the list.
        for word in ["ещё", "трёхколесный", "ЕЩЕ", "еЩе", "ЕЩе", "еще-то", "еще ", "все", "tot", ""] {
            assert_eq!(table.dotted(word), None, "{word:?}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_list_that_is_no_such_list_is_refused() {
        let folder = folder("refused");
        // The longest form there is room for, and one letter more.
        let long = |letters: usize| format!("{}ё\n", "а".repeat(letters - 1));
        assert_eq!(of(&folder, long(MAX_LETTERS).as_bytes()).unwrap().dotted(&format!("{}е", "а".repeat(MAX_LETTERS - 1))), Some(long(MAX_LETTERS).trim_end().to_owned()));
        // Without a ё, out of order, twice, not in lower case, of other letters, of two words, empty lines and an empty file.
        for list in ["еще\n", "ещё\nёлка\n", "ещё\nещё\n", "Ещё\n", "yё\n", "ещё раз\n", "ещё\n\n", "", &long(MAX_LETTERS + 1)] {
            assert_eq!(of(&folder, list.as_bytes()).unwrap_err().name, "ValueError", "{list:?}");
        }
        assert_eq!(of(&folder, b"\xd0").unwrap_err().name, "UnicodeDecodeError");
        assert!(of(&folder, &vec![b'\n'; MAX_BYTES + 1]).unwrap_err().message.contains("too large"));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(YoTable::load(&folder).unwrap_err().name, "FileNotFoundError");
    }

    #[test]
    fn a_package_carries_the_table_and_a_folder_is_asked_once() {
        let folder = folder("shared");
        let table = of(&folder, "ещё\n".as_bytes()).unwrap();
        write_table(&folder, RESOURCE_FILE, &table).unwrap();
        std::fs::remove_file(folder.join(RESOURCE_FILE)).unwrap();
        assert_eq!(YoTable::load(&folder).unwrap(), table);
        let shared = YoTable::shared(&folder).unwrap();
        std::fs::write(folder.join("yo-ru_RU.kst"), b"KSTABLE1 and no table").unwrap();
        assert!(YoTable::load(&folder).unwrap_err().message.contains("yo-ru_RU.kst"));
        assert!(Arc::ptr_eq(&shared, &YoTable::shared(&folder).unwrap()));
        // An error is as final: the file put there later is not read.
        let later = folder.join("later");
        assert!(YoTable::shared(&later).is_err());
        std::fs::create_dir_all(&later).unwrap();
        of(&later, "ещё\n".as_bytes()).unwrap();
        assert!(YoTable::shared(&later).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
