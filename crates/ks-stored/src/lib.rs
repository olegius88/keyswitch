//! Tables as files mapped into memory.
//!
//! A loader reads a model or a word list of the repository, checks it and lays it out in flat arrays (`ks_lang::tables`,
//! `ks_lang::packed_grams`, `ks_context::flat_table`). That took the program two seconds of the processor at every start,
//! and the arrays then lay in its own memory. A package carries the arrays themselves instead: `file_of` writes a value as
//! it lies in memory, field after field, and `open` maps the file and hands the same value back, its arrays read in place.
//! Nothing is parsed and nothing large is copied; pages nobody asks about stay on the disk.
//!
//! The files are made by `ks-pack` while a package is built (`ks_context::packaged`), from the files of the repository, which
//! stay as they are. The program takes a mapped table where one stands beside the place of the file it was made of, and
//! reads that file otherwise: so the tree, the trainer and the tests go on reading the repository.

#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

use ks_cast::To as _;
use std::borrow::Cow;
use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// An array of a table: its own, as a loader built it, or a part of a mapped file.
pub type Slab<T> = Cow<'static, [T]>;

/// The extension of a mapped table: it stands beside the place of the file it was made of, under the same name.
const EXTENSION: &str = "kst";
/// The kind of the file and the number of its layout: raised whenever what `Stored` writes of any table changes, so that a
/// program never reads a layout it does not know. An update broken off half way leaves the old program beside new tables.
const MAGIC: [u8; 8] = *b"KSTABLE1";
/// The magic and the sum of the contents.
const HEADER_BYTES: usize = MAGIC.len() + size_of::<u64>();
/// Every array starts on a multiple of this from the start of the file, which is mapped at the start of a page: no number
/// asks for more.
const ALIGNMENT: usize = 16;
/// How much of a file is read at a time for its sum; a multiple of the eight bytes the sum takes at once.
const CHUNK_BYTES: usize = 64 * 1024;

// The numbers lie in the file as the program uses them. Every system KeySwitch is built for keeps the low byte first.
const _: () = assert!(cfg!(target_endian = "little"));

/// The hash of the contents: every eight bytes change it whole, so a changed, a missing or a moved piece shows. It guards
/// against a spoilt file, not against a forger, so it is one multiplication for eight bytes and not a digest.
struct Sum(u64);

impl Sum {
    const FACTOR: u64 = 0x517C_C1B7_2722_0A95;

    /// Of no bytes yet. Not zero, which zeros at the beginning would leave as it is.
    const NONE: Sum = Sum(Self::FACTOR);

    fn add(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(*word)).wrapping_mul(Self::FACTOR);
        }
        for &byte in rest {
            self.0 = (self.0.rotate_left(5) ^ u64::from(byte)).wrapping_mul(Self::FACTOR);
        }
    }
}

/// The bytes of a file as it is written.
pub struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    /// Zeros up to the place an array may start at, the same in every file made of the same value.
    fn align(&mut self) {
        self.bytes.resize(self.bytes.len().next_multiple_of(ALIGNMENT), 0);
    }
}

/// A mapped file as it is read.
pub struct Reader {
    bytes: &'static [u8],
    at: usize,
}

impl Reader {
    fn take(&mut self, count: usize) -> Option<&'static [u8]> {
        let end = self.at.checked_add(count)?;
        let found = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(found)
    }
}

/// A value written as it lies in memory and read back the same.
pub trait Stored: Sized {
    fn store(&self, out: &mut Writer);
    /// None where the file ends early or holds what no such value is.
    fn read(from: &mut Reader) -> Option<Self>;
}

/// A number whose arrays are read in place: every bit pattern of its size is one of its values.
pub trait Number: Stored + Copy + sealed::Plain {}

mod sealed {
    pub trait Plain: 'static {}
}

macro_rules! numbers {
    ($($number:ty),*) => { $(
        impl sealed::Plain for $number {}
        impl Number for $number {}
        impl Stored for $number {
            fn store(&self, out: &mut Writer) {
                out.bytes.extend_from_slice(&self.to_le_bytes());
            }
            fn read(from: &mut Reader) -> Option<Self> {
                from.take(size_of::<$number>())?.try_into().ok().map(<$number>::from_le_bytes)
            }
        }
    )* };
}

numbers!(u8, i8, u16, i16, u32, i32, u64, i64, u128, f64);

/// The bytes of an array of a mapped file as the numbers they are; None where they do not lie as numbers do.
#[expect(unsafe_code, reason = "the array is read in place, which is what the file is mapped for")]
fn in_place<T: Number>(bytes: &'static [u8]) -> Option<&'static [T]> {
    // SAFETY: `Number` is sealed over the integers and `f64`, of which every bit pattern is a value.
    let (_, numbers, _) = unsafe { bytes.align_to::<T>() };
    (size_of_val(numbers) == bytes.len()).then_some(numbers)
}

impl<T: Number> Stored for Slab<T> {
    fn store(&self, out: &mut Writer) {
        self.len().store(out);
        out.align();
        for number in &**self {
            number.store(out);
        }
    }
    fn read(from: &mut Reader) -> Option<Self> {
        let count = usize::read(from)?;
        from.at = from.at.next_multiple_of(ALIGNMENT);
        let bytes = from.take(count.checked_mul(size_of::<T>())?)?;
        in_place(bytes).map(Cow::Borrowed)
    }
}

impl Stored for usize {
    fn store(&self, out: &mut Writer) {
        self.to::<u64>().store(out);
    }
    fn read(from: &mut Reader) -> Option<Self> {
        usize::try_from(u64::read(from)?).ok()
    }
}

impl Stored for bool {
    fn store(&self, out: &mut Writer) {
        u8::from(*self).store(out);
    }
    fn read(from: &mut Reader) -> Option<Self> {
        Some(u8::read(from)? != 0)
    }
}

impl Stored for char {
    fn store(&self, out: &mut Writer) {
        u32::from(*self).store(out);
    }
    fn read(from: &mut Reader) -> Option<Self> {
        char::from_u32(u32::read(from)?)
    }
}

/// A short list, copied: an alphabet, the few values of a table that do not fit its array.
impl<T: Stored> Stored for Vec<T> {
    fn store(&self, out: &mut Writer) {
        self.len().store(out);
        for item in self {
            item.store(out);
        }
    }
    fn read(from: &mut Reader) -> Option<Self> {
        let count = usize::read(from)?;
        (0..count).map(|_| T::read(from)).collect()
    }
}

impl Stored for String {
    fn store(&self, out: &mut Writer) {
        self.len().store(out);
        out.bytes.extend_from_slice(self.as_bytes());
    }
    fn read(from: &mut Reader) -> Option<Self> {
        let count = usize::read(from)?;
        String::from_utf8(from.take(count)?.to_vec()).ok()
    }
}

impl<T: Stored, const N: usize> Stored for [T; N] {
    fn store(&self, out: &mut Writer) {
        for item in self {
            item.store(out);
        }
    }
    fn read(from: &mut Reader) -> Option<Self> {
        (0..N).map(|_| T::read(from)).collect::<Option<Vec<T>>>()?.try_into().ok()
    }
}

impl<A: Stored, B: Stored> Stored for (A, B) {
    fn store(&self, out: &mut Writer) {
        self.0.store(out);
        self.1.store(out);
    }
    fn read(from: &mut Reader) -> Option<Self> {
        Some((A::read(from)?, B::read(from)?))
    }
}

impl<T: Stored> Stored for Option<T> {
    fn store(&self, out: &mut Writer) {
        self.is_some().store(out);
        if let Some(value) = self {
            value.store(out);
        }
    }
    fn read(from: &mut Reader) -> Option<Self> {
        if bool::read(from)? { T::read(from).map(Some) } else { Some(None) }
    }
}

impl<T: Stored> Stored for Box<T> {
    fn store(&self, out: &mut Writer) {
        (**self).store(out);
    }
    fn read(from: &mut Reader) -> Option<Self> {
        T::read(from).map(Box::new)
    }
}

impl<T: Stored> Stored for Arc<T> {
    fn store(&self, out: &mut Writer) {
        (**self).store(out);
    }
    fn read(from: &mut Reader) -> Option<Self> {
        T::read(from).map(Arc::new)
    }
}

/// `Stored` of a type by its parts: a structure by its fields, in the order given here, an enumeration by a number of
/// each variant and the fields of it. A field missing from the list does not compile; one that is not kept is named after a
/// semicolon, with what it is when the value is read.
#[macro_export]
macro_rules! stored {
    (struct $name:ident { $($field:ident),* $(,)? $(; $($left:ident = $value:expr),*)? }) => {
        impl $crate::Stored for $name {
            fn store(&self, out: &mut $crate::Writer) {
                let $name { $($field,)* .. } = self;
                $( $crate::Stored::store($field, out); )*
            }
            fn read(from: &mut $crate::Reader) -> Option<Self> {
                $( let $field = $crate::Stored::read(from)?; )*
                Some($name { $($field,)* $($($left: $value,)*)? })
            }
        }
    };
    (enum $name:ident { $($number:literal => $variant:ident $(($($item:ident),*))? $({ $($field:ident),* })?),* $(,)? }) => {
        impl $crate::Stored for $name {
            fn store(&self, out: &mut $crate::Writer) {
                match self {
                    $( $name::$variant $(($($item),*))? $({ $($field),* })? => {
                        $crate::Stored::store(&$number, out);
                        $( $( $crate::Stored::store($item, out); )* )?
                        $( $( $crate::Stored::store($field, out); )* )?
                    } )*
                }
            }
            fn read(from: &mut $crate::Reader) -> Option<Self> {
                match <u8 as $crate::Stored>::read(from)? {
                    $( $number => {
                        $( $( let $item = $crate::Stored::read(from)?; )* )?
                        $( $( let $field = $crate::Stored::read(from)?; )* )?
                        Some($name::$variant $(($($item),*))? $({ $($field),* })?)
                    } )*
                    _ => None,
                }
            }
        }
    };
}

/// Where the mapped table of a file stands: beside it, under its name.
#[must_use]
pub fn beside(path: &Path) -> PathBuf {
    path.with_extension(EXTENSION)
}

/// The whole file a value is packaged as.
pub fn file_of(value: &impl Stored) -> Vec<u8> {
    let mut out = Writer { bytes: vec![0; HEADER_BYTES] };
    value.store(&mut out);
    let mut sum = Sum::NONE;
    sum.add(&out.bytes[HEADER_BYTES..]);
    out.bytes[..HEADER_BYTES].copy_from_slice(&[MAGIC, sum.0.to_le_bytes()].concat());
    out.bytes
}

/// The value a file was made of, its arrays read in place for as long as the program runs.
///
/// The file is read through once for its sum, which also brings it into the memory of the system in one go: the words
/// typed first do not wait for the disk page by page.
pub fn open<T: Stored>(path: &Path) -> io::Result<T> {
    let refused = |why: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {why}", path.display()));
    let mut file = File::open(path)?;
    let mut header = [0; HEADER_BYTES];
    file.read_exact(&mut header).map_err(|_| refused("the table is cut short"))?;
    let (magic, sum) = header.split_at(MAGIC.len());
    if magic != MAGIC {
        return Err(refused("not a table of this version of KeySwitch"));
    }
    let mut found = Sum::NONE;
    let mut chunk = Vec::with_capacity(CHUNK_BYTES);
    loop {
        chunk.clear();
        if file.by_ref().take(CHUNK_BYTES.to::<u64>()).read_to_end(&mut chunk)? == 0 {
            break;
        }
        found.add(&chunk);
    }
    if found.0.to_le_bytes() != sum {
        return Err(refused("the table is damaged or cut short"));
    }
    let mut from = Reader { bytes: mapped(&file)?, at: HEADER_BYTES };
    T::read(&mut from).filter(|_| from.at == from.bytes.len()).ok_or_else(|| refused("the table does not hold what its name says"))
}

/// The file in memory until the program ends: a table lives as long as the engine does, and the engine as long as the
/// program.
#[expect(unsafe_code, reason = "a file is mapped only so")]
fn mapped(file: &File) -> io::Result<&'static [u8]> {
    // SAFETY: nobody changes the bytes of the file while it is mapped. It belongs to the installed program, and what puts a
    // new one there leaves the mapped one as it was: dpkg and the update of the macOS bundle rename the new file into its
    // place, the Windows installer ends the program before it touches its files, and Windows refuses to cut a mapped file or
    // to copy another over it. One that is deleted stays mapped.
    let map = unsafe { memmap2::Mmap::map(file) }?;
    Ok(Box::leak(Box::new(map)))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Sample {
        small: Slab<u8>,
        wide: Slab<u64>,
        exact: Slab<f64>,
        whole: Slab<u128>,
        name: String,
        letters: Vec<char>,
        pairs: Vec<(u32, i64)>,
        table: Box<[u16; 3]>,
        kind: Arc<Kind>,
        none: Option<i32>,
        some: Option<(i8, bool)>,
        count: usize,
        place: Option<PathBuf>,
    }
    stored!(struct Sample { small, wide, exact, whole, name, letters, pairs, table, kind, none, some, count; place = None });

    #[derive(Debug, PartialEq)]
    enum Kind {
        Empty,
        Numbers(Slab<i16>, u8),
        Named { bits: u8, data: Slab<i32> },
    }
    stored!(enum Kind { 0u8 => Empty, 1u8 => Numbers(data, bits), 2u8 => Named { bits, data } });

    fn sample(kind: Kind) -> Sample {
        Sample {
            small: vec![1, 2, 3].into(),
            wide: vec![u64::MAX, 7].into(),
            exact: vec![-0.0, 0.1, f64::MIN_POSITIVE].into(),
            whole: vec![u128::MAX - 1].into(),
            name: "имя".to_owned(),
            letters: vec!['a', 'ё', '\u{1F600}'],
            pairs: vec![(3, -9), (4, i64::MIN)],
            table: Box::new([5, 6, 7]),
            kind: Arc::new(kind),
            none: None,
            some: Some((-1, true)),
            count: 70_000,
            place: None,
        }
    }

    /// What opens of these bytes as a file, which is gone afterwards where the system deletes a mapped one.
    fn opened<T: Stored>(name: &str, bytes: &[u8]) -> io::Result<T> {
        let path = std::env::temp_dir().join(format!("ks-stored-{name}-{}.kst", std::process::id()));
        std::fs::write(&path, bytes).expect("a file");
        let found = open(&path);
        let _ = std::fs::remove_file(&path);
        found
    }

    #[test]
    fn a_value_comes_back_as_it_was_and_its_arrays_are_read_in_place() {
        for (name, kind) in [("empty", Kind::Empty), ("numbers", Kind::Numbers(vec![-5, 5].into(), 9)), ("named", Kind::Named { bits: 3, data: vec![1 << 20].into() })] {
            let value = sample(kind);
            let read: Sample = opened(name, &file_of(&value)).expect("the table");
            assert_eq!(read, value);
            assert_eq!(read.exact[0].to_bits(), (-0.0_f64).to_bits());
            assert!(matches!((&read.small, &read.wide, &read.whole), (Cow::Borrowed(_), Cow::Borrowed(_), Cow::Borrowed(_))));
            // The same value makes the same file, whether its arrays are its own or lie in a file.
            assert_eq!(file_of(&read), file_of(&value));
        }
        assert_eq!(beside(Path::new("models/ortho_v1.json")), Path::new("models/ortho_v1.kst"));
    }

    #[test]
    fn a_file_that_is_no_whole_table_of_this_program_is_refused_by_name() {
        let good = file_of(&sample(Kind::Empty));
        let refusal = |name: &str, bytes: &[u8]| {
            let error = opened::<Sample>(name, bytes).expect_err("no table").to_string();
            assert!(error.contains(&format!("ks-stored-{name}")), "{error}");
            error
        };
        assert!(refusal("header", &good[..HEADER_BYTES - 1]).contains("cut short"));
        assert!(refusal("cut", &good[..good.len() - 1]).contains("damaged or cut short"));
        let changed = |at: usize| {
            let mut bytes = good.clone();
            bytes[at] ^= 1;
            bytes
        };
        assert!(refusal("magic", &changed(0)).contains("not a table"));
        assert!(refusal("layout", &changed(MAGIC.len() - 1)).contains("not a table"));
        assert!(refusal("sum", &changed(HEADER_BYTES - 1)).contains("damaged"));
        assert!(refusal("body", &changed(good.len() - 3)).contains("damaged"));
        // Whole, and of another value: too little in it, too much, and what no value of the type is.
        assert!(refusal("short", &file_of(&1_u8)).contains("does not hold"));
        assert!(refusal("long", &file_of(&(sample(Kind::Empty), 1_u8))).contains("does not hold"));
        assert!(opened::<Kind>("variant", &file_of(&3_u8)).is_err());
        assert!(opened::<char>("letter", &file_of(&0xD800_u32)).is_err());
        assert!(opened::<Slab<u64>>("count", &file_of(&u64::MAX)).is_err());
        assert_eq!(open::<Sample>(Path::new("/nonexistent/x.kst")).expect_err("no file").kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_table_longer_than_one_read_is_summed_whole() {
        let value: Slab<u32> = (0..100_000).collect();
        let mut bytes = file_of(&value);
        assert_eq!(opened::<Slab<u32>>("long-table", &bytes).expect("the table"), value);
        let last = bytes.len() - 1;
        bytes[last] ^= 0x80;
        assert!(opened::<Slab<u32>>("long-spoilt", &bytes).is_err());
    }
}
