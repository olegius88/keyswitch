//! The head of names and units joined to a number by a hyphen (`С-300`, `ТГК-11`, `47-й`, `utf-8`) and of words with a slash
//! between them (`км/ч`, `и/или`), typed in Russian letters: meant as typed, or Latin ones typed in the Russian layout.
//!
//! Until cycle v104 no head answered them. The letters-and-digits heads take no token with a sign inside, the joined-token
//! head only words, and the frozen model, which read the letters alone, turned 18 of them in 16 000 Russian sentences of
//! news, web and encyclopedia text into Latin keys (`систем С-300, а` became `систем C-300? а`, `47-й` `47-q`, `км/ч` `rv|x`).
use super::{
    AfterOrigin, Checked, ContextEvidence, FeatureError, Pairs, TermTables, band, bit_length, count, cyrillic_letter, dominant, first_word, flag, head_pairs, last, latin_words_before, lean_evidence, measures, punctuation_boundary, ratio_of,
    script,
};
use crate::constants::{
    ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS, ALNUM_PATTERN_DIGIT, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS, SERIAL_FEATURE_PREFIX, SERIAL_HEAD_MAX_CHARACTERS, SERIAL_RUN_LENGTH_MAX, SERIAL_SHAPE_MAX_RUNS,
};
use crate::context_model::{ALNUM_SERIAL_CYRILLIC, ALNUM_SERIAL_LATIN, TERM_EDGE_SIGNS, bucket_of};
use ks_cast::To as _;
use ks_text::{pystr, ucd};

/// The slash of the Russian layout, and the sign its key types in the English one: `км/ч` is `rv|x`, and the path `a/b` typed
/// in the Russian layout is `ф.и`, no token of this class.
const RUSSIAN_SLASH: char = '/';
const LATIN_SLASH: char = '|';
const HYPHEN: char = '-';

fn joint(c: char) -> bool {
    matches!(c, HYPHEN | RUSSIAN_SLASH | LATIN_SLASH)
}

/// Letters of one script and ASCII digits in two parts or more, joined by single hyphens or slashes: a number among them, or
/// a slash between them. `С-300`, `Ту-22М3`, `47-й`, `км/ч`, `utf-8`; neither `кое-что` nor `2020-2021`.
#[must_use]
pub fn serial_token(token: &str) -> bool {
    let (latin, russian) = (token.contains(|c: char| c.is_ascii_alphabetic()), token.contains(cyrillic_letter));
    let (slash, other_slash) = if latin { (LATIN_SLASH, RUSSIAN_SLASH) } else { (RUSSIAN_SLASH, LATIN_SLASH) };
    latin != russian
        && count(token) <= SERIAL_HEAD_MAX_CHARACTERS
        && !token.contains(other_slash)
        && (token.contains(slash) || (token.contains(HYPHEN) && token.contains(|c: char| c.is_ascii_digit())))
        && token.split(joint).all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || cyrillic_letter(c)))
}

/// A token as its table counts it: casefolded, every number in it one `ALNUM_PATTERN_DIGIT` (`Ту-22М3` is `ту-#м#`).
#[must_use]
pub fn serial_pattern(token: &str) -> String {
    let mut pattern = String::with_capacity(token.len());
    for c in pystr::casefold(token).chars() {
        if !c.is_ascii_digit() {
            pattern.push(c);
        } else if !pattern.ends_with(ALNUM_PATTERN_DIGIT) {
            pattern.push(ALNUM_PATTERN_DIGIT);
        }
    }
    pattern
}

/// The token typed and its Latin reading without the signs that reading opens or ends with, where the rest is still such a
/// token: `сщмшв-19ю` is `covid-19` and a full stop, `ЭСЩМШВ-19Э` the same name in quotation marks. A token Russian text writes
/// (`counted`) is read whole: the last letter of `20-ю` and `5-летнюю` is no full stop.
fn readings<'a>(original: &'a str, alternative: &'a str, counted: &dyn Fn(&str) -> bool) -> (&'a str, &'a str) {
    let named = |c: char| c.is_ascii_alphanumeric();
    let (before, after) = (alternative.chars().take_while(|&c| !named(c)).count(), alternative.chars().rev().take_while(|&c| !named(c)).count());
    let end = count(alternative).saturating_sub(after);
    if before + after == 0 || before >= end || count(original) != count(alternative) || counted(original) {
        return (original, alternative);
    }
    let within = |text: &'a str| pystr::slice(text, Some(before.to::<i64>()), Some(end.to::<i64>()));
    if serial_token(within(original)) { (within(original), within(alternative)) } else { (original, alternative) }
}

/// A token of the class (`serial_token`) typed in Russian letters after text that is Russian or none. After English text the
/// frozen model decides, as it does for a token typed in Latin letters.
#[must_use]
pub fn serial_question(original: &str, before: &str) -> bool {
    !original.is_ascii() && serial_token(original) && dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) != "en"
}

/// The runs of letters (`L`) and digits (`D`) of a token with their lengths and the signs between them: `С-300` is `L1-D3`.
fn shape_of(token: &str) -> String {
    let mut runs: Vec<(char, usize)> = Vec::new();
    for c in token.chars() {
        let kind = if c.is_ascii_digit() { 'D' } else if joint(c) { c } else { 'L' };
        match runs.last_mut() {
            Some(run) if run.0 == kind => run.1 += 1,
            _ => runs.push((kind, 1)),
        }
    }
    if runs.len() > SERIAL_SHAPE_MAX_RUNS {
        return "many".to_owned();
    }
    let written = |(kind, size): &(char, usize)| if joint(*kind) { kind.to_string() } else { format!("{kind}{}", size.min(&SERIAL_RUN_LENGTH_MAX)) };
    runs.iter().map(written).collect()
}

/// The longest run of letters of a token typed in Russian letters, the first of equals, and what its keys type in the English
/// layout: `чм` and `xv` of `чм-2022`.
fn longest_letters(written: &str, read: &str) -> (String, String) {
    let (mut best, mut run) = ((String::new(), String::new()), (String::new(), String::new()));
    for (typed, key) in written.chars().zip(read.chars()) {
        if cyrillic_letter(typed) {
            run.0.push(typed);
            run.1.push(key);
            if count(&run.0) > count(&best.0) {
                best.clone_from(&run);
            }
        } else {
            run = (String::new(), String::new());
        }
    }
    best
}

/// The evidence of the class, all the head reads beside the frozen model's verdict: how often Russian text writes the token
/// with any number, and any text its Latin reading (`serial_pattern`), each as a bucket and by how many binary orders one
/// outnumbers the other; the same with this number, for a pattern both alphabets write (`F-16` and `А-50` are names,
/// `А-16` and `F-50` hardly); by how much the letters read better in one layout, the measure left for a name no text writes
/// (`AIM-120C`, `ВДП-5`); the same order for the longest run of its letters in prose and terms, and in capitals; whether the
/// Latin reading holds a sign where Russian has a letter (`47-х` is `47-[`), which no Latin name does; the shape, the case,
/// the text before and how many words of Latin letters it holds, the boundary, the script of the next word, and whether
/// either reading stands earlier in the text; whether a sign was set aside before or after the Latin reading; and how far the
/// rest of the model leans to the Latin reading (`lean`).
pub(super) fn serial_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let tokens = tables.alnum().map_err(|_| FeatureError("invalid term frequency table"))?;
    let capitals = tables.capitals().map_err(|_| FeatureError("invalid capitals frequency table"))?;
    let (original, alternative) = readings(&item.original, &item.alternative, &|token| tokens.alphabet(ALNUM_SERIAL_CYRILLIC).count(&serial_pattern(token)) > 0);
    let edges = format!("edges:{}:{}", flag(!item.original.starts_with(original)), flag(!item.original.ends_with(original)));
    let (written, read) = (pystr::casefold(original), pystr::casefold(alternative));
    let (russian, latin) = (tokens.alphabet(ALNUM_SERIAL_CYRILLIC).count(&serial_pattern(original)), tokens.alphabet(ALNUM_SERIAL_LATIN).count(&serial_pattern(alternative)));
    let (letters, keys) = longest_letters(&written, &read);
    let prose = (
        tables.term("russian").count(&letters).max(tables.term("cyrillic").count(&letters)),
        tables.term("english").count(&keys).max(tables.term("latin").count(&keys)),
    );
    let spelled = |reading: &str| {
        let name = pystr::upper(reading);
        capitals.web(&name).max(capitals.technical(&name))
    };
    let exact = (tokens.alphabet(ALNUM_SERIAL_CYRILLIC).count(&written), tokens.alphabet(ALNUM_SERIAL_LATIN).count(&read));
    let numbered = format!("exact:{}:{}:{}", flag(exact.0 > 0), flag(exact.1 > 0), ratio_of(exact.0, exact.1));
    let whole = format!("whole:{}", ratio_of(russian, latin));
    let seen = format!("seen:{}:{}", flag(russian > 0), flag(latin > 0));
    // One letter says nothing by its count: English text writes `x` alone a hundred times as often as Russian text `ч`.
    let one_letter = count(&letters) <= 1;
    let ratio = if one_letter { "ratio:letter".to_owned() } else { format!("ratio:{}", ratio_of(prose.0, prose.1)) };
    let capital = format!("capitals:{}", ratio_of(spelled(&letters), spelled(&keys)));
    let sign = format!("sign:{}", flag(alternative.chars().any(|c| !(c.is_ascii_alphanumeric() || joint(c)))));
    let shape = format!("shape:{}", shape_of(original));
    let typed: Vec<char> = original.chars().filter(|&c| cyrillic_letter(c)).collect();
    let case = if typed.iter().all(|&c| ucd::isupper(c)) { "case:upper" } else if typed.iter().any(|&c| ucd::isupper(c)) { "case:mixed" } else { "case:lower" }.to_owned();
    let before = format!("before:{}", pystr::split(&item.field.before).last().map_or("start", |word| script(&pystr::casefold(word))));
    let boundary = punctuation_boundary(item);
    let origin = if item.after_origin == AfterOrigin::None { "none" } else { "next" };
    let after = format!("after:{origin}:{}", script(&pystr::casefold(first_word(&item.field.after))));
    let earlier: Vec<String> = pystr::split(last(&item.field.before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS)).into_iter().map(|word| pystr::casefold(pystr::strip_chars(word, TERM_EDGE_SIGNS))).collect();
    let delta = format!("delta:{}", band(item.score_delta, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS));
    let among = format!("among:{}", latin_words_before(&item.field.before));
    let echo = format!("echo:{}:{}", flag(earlier.contains(&read)), flag(earlier.contains(&written)));

    let leaning = lean_evidence(SERIAL_FEATURE_PREFIX, "", lean, &[&whole, &seen, &ratio, &capital, &numbered, &case])?;
    let mut names = vec!["bias".to_owned(), format!("counted:{}:{}", bucket_of(russian), bucket_of(latin)), format!("{seen}:{ratio}:{shape}"), format!("{capital}:{case}")];
    for (head, others) in [(&whole, vec![&ratio, &shape, &case, &sign, &after, &numbered, &among, &delta, &edges]), (&seen, vec![&ratio, &shape, &case, &sign, &echo, &numbered, &among, &delta, &edges]), (&ratio, vec![&shape, &case, &after]), (&shape, vec![&case, &sign, &after])] {
        names.extend(others.into_iter().map(|name| format!("{head}:{name}")));
    }
    names.extend([whole, seen, numbered, ratio, capital, sign, shape, case, before, boundary, after, echo, among, delta, edges]);
    let mut pairs = head_pairs(SERIAL_FEATURE_PREFIX, &names, "");
    let orders = |counts: (u64, u64)| bit_length(counts.0) - bit_length(counts.1);
    pairs.extend(measures(SERIAL_FEATURE_PREFIX, "", &[("whole", orders((russian, latin))), ("exact", orders(exact)), ("letters", if one_letter { 0 } else { orders(prose) })], item.score_delta)?);
    pairs.extend(leaning);
    Ok(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_of_the_class_joins_a_number_by_a_hyphen_or_words_by_a_slash() {
        for token in ["С-300", "Ту-22М3", "47-й", "ЧМ-2022", "км/ч", "руб/м2", "и/или", "utf-8", "i7-9700", "a|b", "музей-2-й"] {
            assert!(serial_token(token), "{token}");
        }
        for token in ["кое-что", "2020-2021", "С300", "С--300", "-300", "С-", "a/b", "км|ч", "utf-ю8", "С-300,", "", "сверхдлинное-название-2022"] {
            assert!(!serial_token(token), "{token}");
        }
    }

    #[test]
    fn the_sign_after_a_latin_name_is_set_aside_and_the_last_letter_of_a_russian_one_is_not() {
        let nowhere = |_: &str| false;
        assert_eq!(readings("сщмшв-19ю", "covid-19.", &nowhere), ("сщмшв-19", "covid-19"));
        assert_eq!(readings("ЭСЩМШВ-19Эб", "\"COVID-19\",", &nowhere), ("СЩМШВ-19", "COVID-19"));
        // A part alone is left of `20-ю`, and Russian text writes `5-летнюю`.
        assert_eq!(readings("20-ю", "20-.", &nowhere), ("20-ю", "20-."));
        assert_eq!(readings("5-летнюю", "5-ktny..", &|token| token.ends_with("летнюю")), ("5-летнюю", "5-ktny.."));
        assert_eq!(readings("С-300", "C-300", &nowhere), ("С-300", "C-300"));
        // Nothing named is left, or the readings are not of one length.
        assert_eq!(readings("ю-ю", ".-.", &nowhere), ("ю-ю", ".-."));
        assert_eq!(readings("э-5", "'-55", &nowhere), ("э-5", "'-55"));
        let asked = [("С-300", "систем "), ("С-300", ""), ("сщмшв-19ю", "болел "), ("С-300", "the systems "), ("C-300", "систем "), ("кое-что", "")];
        assert_eq!(asked.map(|(token, before)| serial_question(token, before)), [true, true, true, false, false, false]);
    }

    #[test]
    fn a_number_is_one_digit_of_the_pattern_and_the_shape_keeps_its_length() {
        assert_eq!((serial_pattern("Ту-22М3"), serial_pattern("47-й"), serial_pattern("км/ч")), ("ту-#м#".to_owned(), "#-й".to_owned(), "км/ч".to_owned()));
        assert_eq!((shape_of("С-300"), shape_of("км/ч"), shape_of("музеев-2024")), ("L1-D3".to_owned(), "L2/L1".to_owned(), "L4-D4".to_owned()));
        assert_eq!(shape_of("а-1-б-2"), "many");
        assert_eq!(longest_letters("чм-2022", "xv-2022"), ("чм".to_owned(), "xv".to_owned()));
        assert_eq!(longest_letters("а-бв-где", "f-,d-ult"), ("где".to_owned(), "ult".to_owned()));
    }
}
