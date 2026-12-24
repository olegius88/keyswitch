//! What a package carries in the place of the files a loader would read, check and lay out: the tables that loader makes of
//! them, mapped (`ks_stored`). `ks_context::packaged` writes them all.

use crate::load_error::LoadError;
use ks_stored::{Reader, Stored, Writer};
use ks_text::{json, JsonOptions};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io;
use std::path::Path;

/// The mapped table a package carries in the place of `path`; None in a tree, which has none beside its files. A table that
/// is there and does not open is an error with its name, never a reason to look for the file it was made of.
pub fn packaged<T: Stored>(path: &Path) -> Result<Option<T>, LoadError> {
    let table = ks_stored::beside(path);
    match ks_stored::open(&table) {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(LoadError::os(&error, &table)),
    }
}

/// Writes the table a package carries in the place of the file `name` of `folder`, and holds what the program will read of
/// it to the value it was made of, number for number.
pub fn write_table<T: Stored>(folder: &Path, name: &str, value: &T) -> Result<(), LoadError> {
    let path = folder.join(name);
    let (table, bytes) = (ks_stored::beside(&path), ks_stored::file_of(value));
    std::fs::write(&table, &bytes).map_err(|error| LoadError::os(&error, &table))?;
    let read: Option<T> = packaged(&path)?;
    if read.is_none_or(|read| ks_stored::file_of(&read) != bytes) {
        return Err(LoadError::value(format!("{} does not read as it was written", table.display())));
    }
    Ok(())
}

/// The small fields of an artifact - its version, its thresholds, its options - kept in its table as the JSON they are: a
/// loader checks them alike wherever they come from.
pub struct AsJson<T>(pub T);

impl<T: Serialize + DeserializeOwned> Stored for AsJson<T> {
    fn store(&self, out: &mut Writer) {
        json::dumps(&self.0, &JsonOptions::default()).store(out);
    }
    fn read(from: &mut Reader) -> Option<Self> {
        json::loads(String::read(from)?).ok().map(AsJson)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// A value that reads as another one than was written.
    struct Fickle(u8);

    impl Stored for Fickle {
        fn store(&self, out: &mut Writer) {
            self.0.store(out);
        }
        fn read(from: &mut Reader) -> Option<Self> {
            u8::read(from).map(|number| Fickle(number + 1))
        }
    }

    #[test]
    fn a_table_is_written_only_where_it_reads_as_it_was() {
        let folder = std::env::temp_dir().join(format!("ks-lang-packaged-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("fields.json");
        assert!(packaged::<AsJson<Vec<f64>>>(&path).unwrap().is_none());
        write_table(&folder, "fields.json", &AsJson(vec![0.1, 1e-9, -2.0])).unwrap();
        assert_eq!(packaged::<AsJson<Vec<f64>>>(&path).unwrap().unwrap().0, [0.1, 1e-9, -2.0]);
        assert!(packaged::<AsJson<String>>(&path).err().unwrap().message.contains("fields.kst"));
        // A whole table that names a kind of gram table there is none of.
        std::fs::write(ks_stored::beside(&path), ks_stored::file_of(&9_u8)).unwrap();
        assert!(packaged::<crate::packed_grams::GramTable>(&path).unwrap_err().message.contains("fields.kst"));
        assert!(write_table(&folder, "fickle", &Fickle(1)).unwrap_err().message.contains("does not read as it was written"));
        assert!(write_table(&folder.join("nowhere"), "fields.json", &1_u8).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
