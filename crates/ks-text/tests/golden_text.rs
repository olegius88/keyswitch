//! Parity of `ks-text` with `CPython` 3.14, against golden files dumped from the interpreter.
//!
//! The files live in `$KS_GOLDEN_DIR/text` (default: the `golden` folder of the private work tree); a test
//! skips with a message when its file is absent. Floats are compared by their bits (a NaN only has to be a NaN).

use ks_cast::To as _;
use flate2::read::GzDecoder;
use ks_text::json::{Kept, dumps, loads};
use ks_text::{layouts, normalize, pyjson, pynum, pystr, russian_text, ucd};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;

fn golden(name: &str) -> Option<PathBuf> {
    let root = std::env::var("KS_GOLDEN_DIR")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../.t/golden").to_string());
    let path = PathBuf::from(root).join("text").join(name);
    if path.exists() {
        Some(path)
    } else {
        eprintln!("SKIPPED: golden file {} is absent", path.display());
        None
    }
}

fn lines<T: DeserializeOwned>(name: &str) -> Option<impl Iterator<Item = T>> {
    let path = golden(name)?;
    let reader = BufReader::new(GzDecoder::new(std::fs::File::open(path).expect("open")));
    Some(reader.lines().map(|l| loads(l.expect("line")).expect("json line")))
}

fn float(hex: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(hex, 16).expect("hex bits"))
}

fn same_float(got: f64, want: f64) -> bool {
    if want.is_nan() { got.is_nan() } else { got.to_bits() == want.to_bits() }
}

fn text(cps: &[u32]) -> String {
    cps.iter().map(|&cp| char::from_u32(cp).expect("scalar")).collect()
}

#[derive(Default)]
struct Failures {
    count: usize,
    total: usize,
    shown: Vec<String>,
}

impl Failures {
    fn check<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, input: &str, got: T, want: T) {
        self.total += 1;
        if got != want {
            self.count += 1;
            if self.shown.len() < 25 {
                self.shown.push(format!("{what}({input:?}): got {got:?}, want {want:?}"));
            }
        }
    }
    fn finish(self, name: &str) {
        eprintln!("{name}: {} checks, {} failures", self.total, self.count);
        assert!(self.count == 0, "{} failures of {}:\n{}", self.count, self.total, self.shown.join("\n"));
    }
}

#[test]
fn predicates_for_every_code_point() {
    let Some(path) = golden("props.bin.gz") else { return };
    let mut data = Vec::new();
    GzDecoder::new(std::fs::File::open(path).unwrap()).read_to_end(&mut data).unwrap();
    assert_eq!(data.len(), 0x0011_0000 * 4, "all 1 114 112 code points");
    let mut failures = Failures::default();
    for cp in 0..0x0011_0000_u32 {
        let v = u32::from_le_bytes(data[cp.to::<usize>() * 4..cp.to::<usize>() * 4 + 4].try_into().unwrap());
        let got: [bool; 16] = [
            ucd::isalpha_cp(cp), ucd::isalnum_cp(cp), ucd::isdecimal_cp(cp), ucd::isdigit_cp(cp), ucd::isnumeric_cp(cp),
            ucd::isspace_cp(cp), ucd::isupper_cp(cp), ucd::islower_cp(cp), ucd::istitle_cp(cp), ucd::isprintable_cp(cp),
            ucd::re_w_cp(cp), ucd::re_d_cp(cp), ucd::re_s_cp(cp), ucd::re_letter_cp(cp), ucd::is_cased_cp(cp),
            ucd::is_case_ignorable_cp(cp),
        ];
        for (bit, &g) in got.iter().enumerate() {
            failures.check(&format!("pred{bit}"), &format!("U+{cp:04X}"), g, v >> bit & 1 == 1);
        }
        if let Some(c) = char::from_u32(cp) {
            let want = if v >> 20 & 1 == 1 { Some(v >> 16 & 0xF) } else { None };
            failures.check("decimal_value", &format!("U+{cp:04X}"), ucd::decimal_value(c), want);
            // The `char` entry points agree with the raw ones.
            failures.check("isalpha(char)", &format!("U+{cp:04X}"), ucd::isalpha(c), v & 1 == 1);
        }
    }
    failures.finish("predicates");
}

#[test]
fn case_mapping_for_every_code_point() {
    let Some(rows) = lines::<(u32, Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>)>("case.jsonl.gz") else { return };
    let mut table = std::collections::HashMap::new();
    for (cp, lower, upper, casefold, title) in rows {
        table.insert(cp, [text(&lower), text(&upper), text(&casefold), text(&title)]);
    }
    let mut failures = Failures::default();
    for cp in 0..0x0011_0000_u32 {
        let Some(c) = char::from_u32(cp) else { continue };
        let s = c.to_string();
        let want = table.get(&cp).cloned().unwrap_or_else(|| [s.clone(), s.clone(), s.clone(), s.clone()]);
        let input = format!("U+{cp:04X}");
        failures.check("lower", &input, pystr::lower(&s), want[0].clone());
        failures.check("upper", &input, pystr::upper(&s), want[1].clone());
        failures.check("casefold", &input, pystr::casefold(&s), want[2].clone());
        failures.check("title", &input, pystr::title(&s), want[3].clone());
        failures.check("capitalize", &input, pystr::capitalize(&s), want[3].clone());
    }
    failures.finish("case mapping");
}

#[test]
fn normalisation_for_every_code_point() {
    let Some(rows) = lines::<(u32, Vec<u32>, Vec<u32>, u8)>("norm.jsonl.gz") else { return };
    let mut table = std::collections::HashMap::new();
    for (cp, nfc_cps, nfd_cps, ccc) in rows {
        table.insert(cp, (text(&nfc_cps), text(&nfd_cps), ccc));
    }
    let mut failures = Failures::default();
    for cp in 0..0x0011_0000_u32 {
        let Some(c) = char::from_u32(cp) else { continue };
        let s = c.to_string();
        let want = table.get(&cp).cloned().unwrap_or_else(|| (s.clone(), s.clone(), 0));
        let input = format!("U+{cp:04X}");
        failures.check("nfc", &input, normalize::nfc(&s), want.0.clone());
        failures.check("nfd", &input, normalize::nfd(&s), want.1.clone());
        failures.check("ccc", &input, normalize::combining_class(c), want.2);
    }
    failures.finish("normalisation");
}

#[derive(Deserialize)]
struct StringRow {
    s: String,
    o: StringOutputs,
}

#[derive(Deserialize)]
struct StringOutputs {
    lower: String,
    upper: String,
    casefold: String,
    capitalize: String,
    title: String,
    swapcase: String,
    strip: String,
    lstrip: String,
    rstrip: String,
    split: Vec<String>,
    splitlines: Vec<String>,
    splitlines_keep: Vec<String>,
    is: Vec<bool>,
    nfc: String,
    nfd: String,
    len: u64,
    strip_chars: Option<(String, String, String, String)>,
    split_max: Option<(i64, Vec<String>)>,
    split_sep: Option<(String, i64, Vec<String>, Vec<String>)>,
    slice: Option<Vec<(Option<i64>, Option<i64>, String)>>,
    slice_step: Option<Vec<(Option<i64>, Option<i64>, i64, String)>>,
    char_at: Option<Vec<(i64, Option<String>)>>,
    find: Option<(String, Option<i64>, Option<i64>, i64, i64, i64)>,
    pad: Option<(u64, String, String, String, String, String)>,
}

fn strs(items: &[String]) -> Vec<&str> {
    items.iter().map(String::as_str).collect()
}

#[test]
fn string_operations_over_the_sample() {
    let Some(rows) = lines::<StringRow>("strings.jsonl.gz") else { return };
    let mut failures = Failures::default();
    let mut strings = 0usize;
    for row in rows {
        strings += 1;
        let s = row.s.as_str();
        let o = &row.o;
        failures.check("lower", s, pystr::lower(s), o.lower.clone());
        failures.check("upper", s, pystr::upper(s), o.upper.clone());
        failures.check("casefold", s, pystr::casefold(s), o.casefold.clone());
        failures.check("capitalize", s, pystr::capitalize(s), o.capitalize.clone());
        failures.check("title", s, pystr::title(s), o.title.clone());
        failures.check("swapcase", s, pystr::swapcase(s), o.swapcase.clone());
        failures.check("strip", s, pystr::strip(s).to_string(), o.strip.clone());
        failures.check("lstrip", s, pystr::lstrip(s).to_string(), o.lstrip.clone());
        failures.check("rstrip", s, pystr::rstrip(s).to_string(), o.rstrip.clone());
        failures.check("split", s, pystr::split(s), strs(&o.split));
        failures.check("splitlines", s, pystr::splitlines(s, false), strs(&o.splitlines));
        failures.check("splitlines_keep", s, pystr::splitlines(s, true), strs(&o.splitlines_keep));
        let got = vec![
            pystr::isalpha(s), pystr::isalnum(s), pystr::isdecimal(s), pystr::isdigit(s), pystr::isnumeric(s),
            pystr::isspace(s), pystr::isupper(s), pystr::islower(s), pystr::istitle(s), pystr::isprintable(s),
            pystr::isascii(s),
        ];
        failures.check("is*", s, got, o.is.clone());
        failures.check("nfc", s, normalize::nfc(s), o.nfc.clone());
        failures.check("nfd", s, normalize::nfd(s), o.nfd.clone());
        failures.check("len", s, pystr::len(s).to::<u64>(), o.len);
        let Some((cs, stripped, lstripped, rstripped)) = o.strip_chars.as_ref() else {
            continue;
        };
        failures.check("strip_chars", s, pystr::strip_chars(s, cs), stripped.as_str());
        failures.check("lstrip_chars", s, pystr::lstrip_chars(s, cs), lstripped.as_str());
        failures.check("rstrip_chars", s, pystr::rstrip_chars(s, cs), rstripped.as_str());
        let (mx, ref sm) = *o.split_max.as_ref().unwrap();
        failures.check("split_max", s, pystr::split_max(s, mx), strs(sm));
        let (ref sep, mx, ref split_out, ref rsplit_out) = *o.split_sep.as_ref().unwrap();
        failures.check("split_sep", s, pystr::split_sep(s, sep, mx).unwrap(), strs(split_out));
        failures.check("rsplit_sep", s, pystr::rsplit_sep(s, sep, mx).unwrap(), strs(rsplit_out));
        for (a, b, want) in o.slice.as_ref().unwrap() {
            failures.check("slice", s, pystr::slice(s, *a, *b).to_string(), want.clone());
        }
        for (a, b, step, want) in o.slice_step.as_ref().unwrap() {
            failures.check("slice_step", s, pystr::slice_step(s, *a, *b, *step).unwrap(), want.clone());
        }
        for (idx, want) in o.char_at.as_ref().unwrap() {
            let want = want.as_deref().map(|x| x.chars().next().unwrap());
            failures.check("char_at", s, pystr::char_at(s, *idx), want);
        }
        let (sub, a, b, found, rfound, counted) = o.find.as_ref().unwrap();
        failures.check("find", s, pystr::find(s, sub, *a, *b), *found);
        failures.check("rfind", s, pystr::rfind(s, sub, *a, *b), *rfound);
        failures.check("count", s, pystr::count(s, sub, *a, *b).to::<i64>(), *counted);
        let (width, fill_str, ljust_want, rjust_want, center_want, zfill_want) = o.pad.as_ref().unwrap();
        let (w, fill) = (width.to::<usize>(), fill_str.chars().next().unwrap());
        failures.check("ljust", s, pystr::ljust(s, w, fill), ljust_want.clone());
        failures.check("rjust", s, pystr::rjust(s, w, fill), rjust_want.clone());
        failures.check("center", s, pystr::center(s, w, fill), center_want.clone());
        failures.check("zfill", s, pystr::zfill(s, w), zfill_want.clone());
    }
    assert!(strings >= 200_000, "only {strings} strings in the sample");
    failures.finish("string operations");
}

fn bitvec(items: &[String]) -> Vec<f64> {
    items.iter().map(|x| float(x)).collect()
}

fn result_float(r: &str) -> Option<f64> {
    match r {
        "err" => None,
        h => Some(float(h)),
    }
}

fn same_opt(got: Option<f64>, want: Option<f64>) -> bool {
    match (got, want) {
        (Some(g), Some(w)) => same_float(g, w),
        (None, None) => true,
        _ => false,
    }
}

#[derive(Deserialize)]
#[serde(tag = "k")]
enum NumberRow {
    #[serde(rename = "round")]
    Round { x: String, r: String, f: Option<String> },
    #[serde(rename = "roundn")]
    RoundN { x: String, n: i64, r: String },
    #[serde(rename = "repr")]
    Repr { x: String, r: String },
    #[serde(rename = "float")]
    Float { s: String, r: Option<String> },
    #[serde(rename = "int")]
    Int { s: String, r: Option<String> },
    #[serde(rename = "fsum")]
    Fsum { xs: Vec<String>, r: String },
    #[serde(rename = "fmean")]
    Fmean { xs: Vec<String>, r: String },
    #[serde(rename = "pstdev")]
    Pstdev { xs: Vec<String>, r: String },
    #[serde(rename = "log")]
    Log { x: String, r: String },
    #[serde(rename = "log2")]
    Log2 { x: String, r: String },
    #[serde(rename = "exp")]
    Exp { x: String, r: String },
    #[serde(rename = "sqrt")]
    Sqrt { x: String, r: String },
    #[serde(rename = "logb")]
    LogB { x: String, b: String, r: String },
}

impl NumberRow {
    fn kind_name(&self) -> &'static str {
        match self {
            Self::Round { .. } => "round",
            Self::RoundN { .. } => "roundn",
            Self::Repr { .. } => "repr",
            Self::Float { .. } => "float",
            Self::Int { .. } => "int",
            Self::Fsum { .. } => "fsum",
            Self::Fmean { .. } => "fmean",
            Self::Pstdev { .. } => "pstdev",
            Self::Log { .. } => "log",
            Self::Log2 { .. } => "log2",
            Self::Exp { .. } => "exp",
            Self::Sqrt { .. } => "sqrt",
            Self::LogB { .. } => "logb",
        }
    }
}

#[test]
fn numbers() {
    let Some(rows) = lines::<NumberRow>("numbers.jsonl.gz") else { return };
    let mut failures = Failures::default();
    let mut seen = std::collections::BTreeMap::<&'static str, usize>::new();
    for row in rows {
        let k = row.kind_name();
        *seen.entry(k).or_default() += 1;
        match row {
            NumberRow::Round { x, r, f } => {
                let x = float(&x);
                let input = format!("{x:e}");
                match r.as_str() {
                    "err" => failures.check("round_to_int", &input, pynum::py_round_to_int(x), None),
                    r => {
                        let want = float(f.as_deref().unwrap());
                        failures.check("py_round", &input, same_float(pynum::py_round(x), want), true);
                        match r.parse::<i128>() {
                            Ok(v) if v.unsigned_abs() < 170_000_000_000_000_000_000_000_000_000_000_000_000 => {
                                failures.check("round_to_int", &input, pynum::py_round_to_int(x), Some(v));
                            }
                            _ => {}
                        }
                    }
                }
            }
            NumberRow::RoundN { x, n, r } => {
                let x = float(&x);
                let got = pynum::py_round_ndigits(x, n);
                let want = result_float(&r);
                failures.check("round_ndigits", &format!("{x:e},{n}"), same_opt(got, want), true);
            }
            NumberRow::Repr { x, r } => {
                let x = float(&x);
                failures.check("repr", &format!("{:016x}", x.to_bits()), pynum::float_repr(x), r);
            }
            NumberRow::Float { s, r } => {
                let want = r.as_deref().map(float);
                failures.check("py_float", &s, same_opt(pynum::py_float(&s), want), true);
            }
            NumberRow::Int { s, r } => {
                let want = match r.as_deref() {
                    None | Some("big") => None,
                    Some(v) => Some(v.parse::<i128>().unwrap()),
                };
                failures.check("py_int", &s, pynum::py_int(&s), want);
            }
            NumberRow::Fsum { xs, r } => {
                let xs = bitvec(&xs);
                let want = result_float(&r);
                let got = pynum::fsum(&xs).ok();
                failures.check("fsum", &format!("{} values", xs.len()), same_opt(got, want), true);
            }
            NumberRow::Fmean { xs, r } => {
                let xs = bitvec(&xs);
                let want = result_float(&r);
                failures.check("fmean", &format!("{} values", xs.len()), same_opt(pynum::fmean(&xs), want), true);
            }
            NumberRow::Pstdev { xs, r } => {
                let xs = bitvec(&xs);
                let want = result_float(&r);
                failures.check("pstdev", &format!("{:?}", &xs[..xs.len().min(4)]), same_opt(pynum::pstdev(&xs), want), true);
            }
            NumberRow::Log { x, r } => {
                let x = float(&x);
                failures.check("log", &format!("{x:e}"), same_opt(pynum::log(x), result_float(&r)), true);
            }
            NumberRow::Log2 { x, r } => {
                let x = float(&x);
                failures.check("log2", &format!("{x:e}"), same_opt(pynum::log2(x), result_float(&r)), true);
            }
            NumberRow::Exp { x, r } => {
                let x = float(&x);
                failures.check("exp", &format!("{x:e}"), same_opt(pynum::exp(x), result_float(&r)), true);
            }
            NumberRow::Sqrt { x, r } => {
                let x = float(&x);
                failures.check("sqrt", &format!("{x:e}"), same_opt(pynum::sqrt(x), result_float(&r)), true);
            }
            NumberRow::LogB { x, b, r } => {
                let (x, b) = (float(&x), float(&b));
                failures.check("log_base", &format!("{x:e},{b:e}"), same_opt(pynum::log_base(x, b), result_float(&r)), true);
            }
        }
    }
    eprintln!("numbers by kind: {seen:?}");
    failures.finish("numbers");
}

#[derive(Deserialize)]
#[serde(untagged)]
enum JsonIndent {
    Spaces(u64),
    Text(String),
}

#[derive(Deserialize)]
struct JsonCaseOptions(bool, Option<JsonIndent>, Option<(String, String)>, bool);

#[derive(Deserialize)]
struct JsonRow {
    v: String,
    c: Vec<(JsonCaseOptions, String)>,
}

#[test]
fn json_dumps_byte_for_byte() {
    let Some(rows) = lines::<JsonRow>("json.jsonl.gz") else { return };
    let mut failures = Failures::default();
    for row in rows {
        let value: Kept = loads(&row.v).unwrap();
        for (o, want) in row.c {
            let indent = match o.1 {
                None => None,
                Some(JsonIndent::Spaces(n)) => Some(pyjson::Indent::Spaces(n.to::<usize>())),
                Some(JsonIndent::Text(s)) => Some(pyjson::Indent::Text(s)),
            };
            let options = pyjson::JsonOptions { ensure_ascii: o.0, indent, separators: o.2, sort_keys: o.3 };
            failures.check("json_dumps", &format!("{} {options:?}", row.v), dumps(&value, &options), want);
        }
    }
    failures.finish("json_dumps");
}

#[derive(Deserialize)]
#[serde(tag = "k")]
enum MiscRow {
    #[serde(rename = "maps")]
    Maps { us_to_ru: Vec<(String, String)>, ru_to_us: Vec<(String, String)> },
    #[serde(rename = "tr")]
    Translate { s: String, us_ru: String, ru_us: String },
    #[serde(rename = "q")]
    Quantity { v: String, f: String, r: Option<String> },
    #[serde(rename = "n")]
    Number { v: String, r: String },
}

#[test]
fn layouts_and_russian_text() {
    let Some(rows) = lines::<MiscRow>("misc.jsonl.gz") else { return };
    let mut failures = Failures::default();
    let pair = layouts::LayoutPair::default();
    let pairs = |items: &[(String, String)]| -> Vec<(char, char)> {
        items.iter().map(|(a, b)| (a.chars().next().unwrap(), b.chars().next().unwrap())).collect()
    };
    for row in rows {
        match row {
            MiscRow::Maps { us_to_ru, ru_to_us } => {
                failures.check("us_to_ru", "", pair.us_to_ru(), pairs(&us_to_ru));
                failures.check("ru_to_us", "", pair.ru_to_us(), pairs(&ru_to_us));
            }
            MiscRow::Translate { s, us_ru, ru_us } => {
                failures.check("translate us->ru", &s, pair.translate(&s, "us", "ru").unwrap(), us_ru);
                failures.check("translate ru->us", &s, pair.translate(&s, "ru", "us").unwrap(), ru_us);
            }
            MiscRow::Quantity { v, f, r } => {
                let v = float(&v);
                let forms = match f.as_str() {
                    "SECONDS" => russian_text::SECONDS,
                    "HOURS" => russian_text::HOURS,
                    "CHARACTERS" => russian_text::CHARACTERS,
                    _ => russian_text::LETTERS,
                };
                failures.check("quantity", &format!("{v:e}"), Some(russian_text::quantity(v, forms)), r);
            }
            MiscRow::Number { v, r } => {
                let v = float(&v);
                failures.check("russian_number", &format!("{v:e}"), russian_text::russian_number(v), r);
            }
        }
    }
    failures.finish("layouts and russian_text");
}
