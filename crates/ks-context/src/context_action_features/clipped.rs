//! The head of tokens of two or three Russian letters that are no common word, after Russian text (cycle v104 on): a clipped
//! word, a unit or a name typed as meant (`купил 5 шт`, `пгт`, `утв.`, `приехал в Уфе`), or a Latin word typed in the Russian
//! layout all the same (`в зк` for `pr`). It answers the class alone and reads how far the rest of the model leans.
//!
//! The rest of the model knows such a token by its letters and by how often technical text writes it. The term head takes a
//! token that no such text writes for the Latin word of its keys, and general text writes `пд`, `свт` and `йен` all the same:
//! of the sentences of news, web and encyclopedia text with a token of the class whose keys are a word of technical text, one
//! in ten came out with `in` for `шт`, `gun` for `пгт` or `end` for `утв` (0.82.1).
use super::{
    AfterOrigin, Checked, ContextEvidence, FeatureError, Pairs, TermTables, all_cyrillic, band, clamp_int, count, cyrillic_letter, dominant, first_word, flag, has_alpha, head_pairs, last, latin_words_before, lean_evidence, magnitude, measures,
    punctuation_boundary, script,
};
use crate::constants::{
    ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS, CLIPPED_FEATURE_PREFIX, CLIPPED_MAX_PROSE, CLIPPED_MIN_NAMED, CLIPPED_MIN_WRITTEN, CLIPPED_ORDINARY_MAX, CLIPPED_ORDINARY_WIDTH, CLIPPED_RUSSIAN_PER_LATIN, NUMERAL_WORDS, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS, SHORT_HEAD_LETTERS, UPPER_COARSE_BANDS, UPPER_COARSE_WIDTH, UPPER_MAGNITUDE_MAX,
};
use crate::context_model::{SHORT_AFTER_CYRILLIC, SHORT_LATIN_FOLLOWS, SHORT_SMALL, SHORT_TITLE, TERM_EDGE_SIGNS};
use crate::flat_table::CountTables;
use ks_text::pystr;

const RUSSIAN_VOWELS: &str = "аеёиоуыэюя";
const LATIN_VOWELS: &str = "aeiouy";

/// A feature for every step from the least up to `value` (`capitals::steps`).
fn steps(name: &str, least: i64, value: i64) -> impl Iterator<Item = String> {
    (least..=value).map(move |step| format!("{name}:from:{step}"))
}

/// The table of short tokens.
pub(super) fn short(tables: &TermTables) -> Checked<&CountTables> {
    tables.short().map_err(|_| FeatureError("invalid term frequency table"))
}

/// How often general Russian text writes a word of small letters so, and with a capital at its start.
fn spellings(word: &str, tables: &TermTables) -> Checked<(u64, u64)> {
    let short = short(tables)?;
    Ok((short.alphabet(SHORT_SMALL).count(word), short.alphabet(SHORT_TITLE).count(word)))
}

fn title_case(text: &str) -> bool {
    pystr::isupper(pystr::slice(text, None, Some(1)))
}

/// A token of `SHORT_HEAD_LETTERS` Russian letters, not all capitals, whose keys are Latin letters and which Russian prose uses
/// less than `CLIPPED_MAX_PROSE` times: a word more common is the frozen model's, which made no mistake in any (`уже`, `вот`).
/// General text spells it so at least `CLIPPED_MIN_WRITTEN` times, or it is a name of small letters text writes with a capital at
/// least `CLIPPED_MIN_NAMED` times (`уфе`): what it never does is a Latin word typed in the Russian layout, which the frozen
/// model knows (`зва` for `pdf`), an abbreviation text writes in capitals alone among them (`дшв` for `lid`, `гш` for `ui`).
pub fn clipped_shape(original: &str, alternative: &str, tables: &TermTables) -> Checked<bool> {
    if !SHORT_HEAD_LETTERS.contains(&count(original)) || !all_cyrillic(original) || pystr::isupper(original) || !alternative.is_ascii() || !pystr::isalpha(alternative) {
        return Ok(false);
    }
    let word = pystr::casefold(original);
    let (small, title) = spellings(&word, tables)?;
    let written = if title_case(original) { small + title >= CLIPPED_MIN_WRITTEN } else { small >= CLIPPED_MIN_WRITTEN || title >= CLIPPED_MIN_NAMED };
    Ok(written && tables.term("russian").count(&word) < CLIPPED_MAX_PROSE)
}

/// Whether the text before a token on its line is Russian: more Cyrillic letters than Latin ones, and at least
/// `CLIPPED_RUSSIAN_PER_LATIN` words of them for each word of Latin letters. An English phrase that goes on in the Russian
/// layout is none, nor is a Russian line above: the token opens a sentence of its own there, English typed in the Russian
/// layout as often as not (`Фе` for `At`), which the rest of the model converts and the head took back (cycle v110).
fn russian_text(before: &str) -> bool {
    let tail = last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS);
    let tail = tail.rsplit('\n').next().unwrap_or(tail);
    let words = |of: fn(char) -> bool| pystr::split(tail).into_iter().filter(|word| word.chars().any(of)).count();
    dominant(&pystr::casefold(tail)) == "ru" && words(cyrillic_letter) >= CLIPPED_RUSSIAN_PER_LATIN * words(|c| c.is_ascii_alphabetic())
}

/// A token of the shape (`clipped_shape`) after Russian text on its line.
pub fn clipped_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> Checked<bool> {
    Ok(clipped_shape(original, alternative, tables)? && russian_text(before))
}

/// The last word of the text before a token, as written and without the signs at its ends.
fn word_before(before: &str) -> (&str, &str) {
    let word = pystr::split(before).last().copied().unwrap_or_default();
    (word, pystr::strip_chars(word, TERM_EDGE_SIGNS))
}

/// What stands right before a token: a number, in digits or in words (`NUMERAL_WORDS`), a Russian word with a capital at its
/// start, which may be a name with the token (`Фэн Шуй`), any other word of either script, and a sign after one.
fn neighbour(before: &str) -> String {
    let (word, bare) = word_before(before);
    let kind = if (word.chars().any(|c| c.is_ascii_digit()) && !has_alpha(word)) || NUMERAL_WORDS.contains(&pystr::casefold(bare).as_str()) {
        "number"
    } else if all_cyrillic(bare) && title_case(bare) {
        "name"
    } else {
        script(&pystr::casefold(word))
    };
    let sign = word.chars().last().filter(|c| !c.is_alphanumeric()).map_or_else(String::new, String::from);
    format!("previous:{kind}:{sign}")
}

/// What a Russian word right before a token tells by itself: how often Russian text writes it (`ordinary`), which a piece of a
/// name or of a word hardly is (`Чжэ Ин`), and whether a Latin word comes after it far more or far less often than after any
/// other (`follows`, `SHORT_LATIN_FOLLOWS`: `запусти сс` and `пять шт`), by steps and in one band; None for no Russian word, and
/// for one the table does not name. The first band is read with how much oftener the Latin word is written (`orders`) and with
/// the token's case, and each with what stands around (`around`).
fn before_evidence(before: &str, tables: &TermTables, orders: &[&String], around: &[&String], previous: &String) -> Checked<Vec<String>> {
    let word = Some(word_before(before).1).filter(|bare| all_cyrillic(bare)).map(pystr::casefold);
    let ordinary = word.as_ref().map(|word| magnitude(tables.term("russian").count(word).max(tables.term("cyrillic").count(word)), CLIPPED_ORDINARY_MAX));
    let follows = match &word {
        Some(word) => Some(magnitude(short(tables)?.alphabet(SHORT_LATIN_FOLLOWS).count(word), UPPER_MAGNITUDE_MAX)).filter(|share| *share > 0),
        None => None,
    };
    let band = |name: &str, value: Option<i64>| format!("{name}:{}", value.map_or_else(|| "none".to_owned(), |value| value.to_string()));
    let wide = band("ordinary", ordinary.map(|value| value.div_euclid(CLIPPED_ORDINARY_WIDTH)));
    let share = band("follows", follows);
    let mut names: Vec<String> = steps("ordinary", 1, ordinary.unwrap_or(0)).chain(steps("follows", 1, follows.unwrap_or(0))).collect();
    names.extend(orders.iter().chain(around).copied().chain([previous]).map(|other| format!("{wide}:{other}")));
    names.extend(around.iter().map(|other| format!("{share}:{other}")));
    names.extend([wide, share]);
    Ok(names)
}

/// All the head reads: how often general Russian text, Russian technical text and Russian prose write the token, the first in
/// small letters and with a capital at the start apart, and how often technical and English text write the word of its keys,
/// by steps of an order of magnitude, and by how many orders one outnumbers the other, spelled as the token is (`typed`) and in
/// any spelling (`ratio`): text writes `ЗК`, the keys of `pr`, 119 times and `зк` 5; whether the lexicons and the index of identifiers know each reading; the letters, the case and
/// whether each reading has a vowel, without which a token is an abbreviation; what stands right before it (`5 шт`,
/// `в Уфе`) and what the word there tells by itself (`before_evidence`), the boundary after it (`утв.`) and the script of the next word; how many words of Latin letters stand before it,
/// and whether either reading does already; by how much the letters read better in one layout; and how far the rest of the
/// model leans to the other reading (`lean`), which alone knows the words around.
pub(super) fn clipped_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let short = short(tables)?;
    let (written, read) = (pystr::casefold(&item.original), pystr::casefold(&item.alternative));
    let order = |value: u64| magnitude(value, UPPER_MAGNITUDE_MAX);
    let general = order(short.alphabet("cyrillic").count(&written));
    let ((in_small, in_title), title) = (spellings(&written, tables)?, title_case(&item.original));
    let (small, capital, spelled) = (order(in_small), order(in_title), order(if title { in_small + in_title } else { in_small }));
    let (technical, prose) = (order(tables.term("cyrillic").count(&written)), order(tables.term("russian").count(&written)));
    let latin = order(tables.term("latin").count(&read).max(short.alphabet(SHORT_AFTER_CYRILLIC).count(&read)));
    let english = order(tables.term("english").count(&read));
    let (typed, ratio, caseless) = (latin - spelled, latin - general, english.max(latin) - technical.max(prose));
    let coarse = |name: &str, value: i64| format!("{name}:{}", clamp_int(value.div_euclid(UPPER_COARSE_WIDTH), UPPER_COARSE_BANDS));
    let (wide_typed, wide_ratio, wide_caseless) = (coarse("typed", typed), coarse("ratio", ratio), coarse("caseless", caseless));
    let seen = format!("seen:{}:{}:{}", flag(latin > 0), flag(english > 0), flag(spelled > 0));
    let known = format!("known:{}:{}:{}", flag(item.target_known), flag(item.source_known), flag(item.target_identifier));
    let letters = format!("letters:{}", count(&written));
    let case = format!("case:{}", if title { "title" } else { "small" });
    let vowels = format!("vowels:{}:{}", flag(read.chars().any(|c| LATIN_VOWELS.contains(c))), flag(written.chars().any(|c| RUSSIAN_VOWELS.contains(c))));
    let previous = neighbour(&item.field.before);
    let boundary = punctuation_boundary(item);
    let origin = if item.after_origin == AfterOrigin::None { "none" } else { item.after_origin.as_str() };
    let after = format!("after:{origin}:{}", script(&pystr::casefold(first_word(&item.field.after))));
    let among = format!("among:{}", latin_words_before(&item.field.before));
    let earlier: Vec<String> = pystr::split(last(&item.field.before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS)).into_iter().map(|word| pystr::casefold(pystr::strip_chars(word, TERM_EDGE_SIGNS))).collect();
    let echo = format!("echo:{}:{}", flag(earlier.contains(&read)), flag(earlier.contains(&written)));
    let delta = format!("delta:{}", band(item.score_delta, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS));

    let leaning = lean_evidence(CLIPPED_FEATURE_PREFIX, "", lean, &[&wide_typed, &wide_ratio, &wide_caseless, &seen, &known, &after, &among, &case, &previous])?;
    let mut names = before_evidence(&item.field.before, tables, &[&wide_typed, &wide_ratio, &wide_caseless, &case], &[&after, &known], &previous)?;
    names.push("bias".to_owned());
    for (name, value) in [("general:cyrillic", general), ("small:cyrillic", small), ("title:cyrillic", capital), ("technical:cyrillic", technical), ("prose:cyrillic", prose), ("technical:latin", latin), ("prose:latin", english)] {
        names.extend(steps(name, 1, value));
    }
    for (name, value) in [("typed", typed), ("ratio", ratio), ("caseless", caseless)] {
        names.extend(steps(name, 1 - UPPER_MAGNITUDE_MAX, value));
    }
    for (head, others) in [
        (&wide_typed, vec![&wide_ratio, &wide_caseless, &known, &letters, &case, &vowels, &previous, &boundary, &after, &among, &delta]),
        (&wide_ratio, vec![&wide_caseless, &known, &letters, &case, &vowels, &previous, &boundary, &after, &among, &delta]),
        (&wide_caseless, vec![&known, &letters, &case, &previous, &after, &among]),
        (&seen, vec![&known, &case, &vowels, &delta, &among, &after]),
        (&case, vec![&previous, &boundary, &known, &among, &vowels]),
        (&previous, vec![&boundary, &among]),
    ] {
        names.extend(others.into_iter().map(|name| format!("{head}:{name}")));
    }
    names.extend([wide_typed, wide_ratio, wide_caseless, seen, known, letters, case, vowels, previous, boundary, after, among, echo, delta]);
    let mut pairs = head_pairs(CLIPPED_FEATURE_PREFIX, &names, "");
    pairs.extend(measures(CLIPPED_FEATURE_PREFIX, "", &[("typed", typed), ("general", ratio), ("caseless", caseless)], item.score_delta)?);
    pairs.extend(leaning);
    Ok(pairs)
}
