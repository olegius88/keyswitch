//! The head of a token of letters and digits typed in the layout of the other language (cycle v114 on): `А5` for `F5`, `м2` for `v2`,
//! `2В` for `2D`, and `60cv` for `60см` after an English word. As the head of the keys of a Latin name (`latin_keys`) it speaks last.
//! It is asked whatever the rest answers, and since cycle v120 it refuses too (`ContextModel::answered`).
//!
//! Such a token has heads of its own already (`alnum_evidence`, `numbered_evidence`), fitted beside the shared weights, which know
//! words by their letters: of the Latin ones in the messages of developers one in seven stayed as typed, most of them at p 0.8 to
//! 0.98. What tells `F5` from `А5` is in the counts, the word before and the letter itself, and this head reads them alone.
use super::latin_keys::{around, stopped};
use super::lone_keys::stems_before;
use super::{Checked, ContextEvidence, Pairs, TermTables, TokenCounts, cyrillic_letter, count, first_word, flag, general_token, head_pairs, last, lean_evidence, letters_and_digits, letters_and_digits_names, measures, ratio_of, without_trailing_sign, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS};
use super::FeatureError;
use crate::constants::{ALNUM_HEAD_MAX_CHARACTERS, ALNUM_PATTERN_DIGIT, DIGIT_KEYS_FEATURE_PREFIX, DIGIT_KEYS_NAMED_LETTERS};
use crate::context_model::TERM_EDGE_SIGNS;
use ks_text::{pystr, ucd};

/// The two readings of a token, the Russian one first, whichever layout it was typed in, without a sign the Latin one ends in.
fn readings<'a>(original: &'a str, alternative: &'a str, group: i64) -> (&'a str, &'a str) {
    let (russian, latin) = if group == 1 { (original, alternative) } else { (alternative, original) };
    without_trailing_sign(russian, latin)
}

/// Whether a token typed after others (`before`) is letters and digits in both readings, Cyrillic letters in the one and Latin in the
/// other, of at most `ALNUM_HEAD_MAX_CHARACTERS`: a longer one is a word with a number, which the rest of the model reads by its
/// letters. One typed with the English layout on is of the class in a line with Russian letters before it: the layout stays English
/// after an English word there, and `60см` comes out `60cv`. The first token of a field has heads of its own, and what follows a comma
/// or a full stop without a space is the rest of a number (`3,3в`).
pub fn digit_keys_question(original: &str, alternative: &str, group: i64, before: &str) -> bool {
    let (russian, latin) = readings(original, alternative, group);
    (0..=1).contains(&group)
        && !before.trim().is_empty()
        && !before.ends_with([',', '.'])
        && count(russian) <= ALNUM_HEAD_MAX_CHARACTERS
        && !russian.is_ascii()
        && letters_and_digits(russian)
        && latin.is_ascii()
        && letters_and_digits(latin)
        && (group == 1 || before.rsplit('\n').next().unwrap_or_default().chars().any(cyrillic_letter))
}

/// The letters of a token: themselves where they are few (`f`, `см`), or how many, and whether they stand before the number, after
/// it or on both sides.
fn letters_of(token: &str) -> String {
    let letters: String = token.chars().filter(|&character| ucd::isalpha(character)).collect();
    let digit = |character: char| character.is_ascii_digit();
    let place = match (token.starts_with(digit), token.ends_with(digit)) {
        (false, true) => "lead",
        (true, false) => "trail",
        _ => "both",
    };
    if count(&letters) <= DIGIT_KEYS_NAMED_LETTERS { format!("letters:{place}:{letters}") } else { format!("letters:{place}:{}", count(&letters)) }
}

/// The number of a token by size, as names and units have it: the function keys end at twelve, months at twelve, days at thirty-one;
/// `many` where there is more than one.
fn number_of(token: &str) -> &'static str {
    let numbers: Vec<&str> = token.split(|character: char| !character.is_ascii_digit()).filter(|part| !part.is_empty()).collect();
    match numbers.as_slice() {
        [number] => match number.parse::<u64>().unwrap_or(u64::MAX) {
            0 => "0",
            1 => "1",
            2 => "2",
            3 => "3",
            4..=9 => "4-9",
            10..=12 => "10-12",
            13..=31 => "13-31",
            32..=99 => "32-99",
            100..=999 => "100-999",
            _ => "more",
        },
        _ => "many",
    }
}

/// Whether the text before holds a token of the same letters with another number (`A1` before `A2`), read in either layout: the Latin
/// letters first.
fn family(before: &str, russian: &str, latin: &str) -> String {
    let of = |token: &str| -> String {
        let mut shape = String::new();
        for character in token.chars() {
            let sign = if character.is_ascii_digit() { ALNUM_PATTERN_DIGIT } else { character };
            if !(sign == ALNUM_PATTERN_DIGIT && shape.ends_with(ALNUM_PATTERN_DIGIT)) {
                shape.push(sign);
            }
        }
        shape
    };
    let words: Vec<String> = pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))
        .split(|character: char| !(ucd::isalpha(character) || character.is_ascii_digit()))
        .filter(|word| word.contains(|character: char| character.is_ascii_digit()))
        .map(&of)
        .collect();
    let held = |token: &str| flag(words.contains(&of(token)));
    format!("family:{}:{}", held(latin), held(russian))
}

/// All the head reads, each piece under the token's kind and whether typing stopped or the token ended: what the older heads of such tokens
/// read of either reading (`letters_and_digits_names`), its letters, their case and its number, whether a token of its family stands before, what
/// stands around it, the words themselves among it, and how far what was answered before leans to the other reading (`lean`). The two
/// layouts have weights of their own, and so have tokens of one letter and of more.
pub(super) fn digit_keys_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let typed_russian = item.source_group == 1;
    // The older heads read a token typed in the Russian layout: the other way round the readings change places.
    let read = if typed_russian { item.clone() } else { ContextEvidence { original: item.alternative.clone(), alternative: item.original.clone(), ..item.clone() } };
    let (russian, latin) = readings(&item.original, &item.alternative, item.source_group);
    let (written, folded) = (pystr::casefold(russian), pystr::casefold(latin));
    let several = folded.chars().filter(char::is_ascii_alphabetic).count() > 1;
    let kind = match (typed_russian, several) {
        (true, false) => "one",
        (true, true) => "more",
        (false, false) => "back",
        (false, true) => "back-more",
    };
    let suffix = format!(":{kind}:{}", if stopped(item) { "stop" } else { "end" });
    // `М4` is a road and `м4` the keys of `v4`: names of roads, rooms and phones are written with a capital, versions and units without.
    let capital = russian.chars().any(ucd::isupper);
    let mut facts = vec![letters_of(&folded), format!("number:{}", number_of(&folded)), family(&item.field.before, &written, &folded), format!("capital:{}", flag(capital))];
    around(item, [&pystr::casefold(&item.original), &pystr::casefold(&item.alternative)], tables, &mut facts)?;
    let mut names = letters_and_digits_names(&read, tables, several)?;
    // The words around by themselves and beside the letters (`функция f1`, `нажать F5`), and what the text is about.
    let word = pystr::casefold(pystr::strip_chars(pystr::split(&item.field.before).last().copied().unwrap_or_default(), TERM_EDGE_SIGNS));
    let next = pystr::casefold(first_word(&item.field.after));
    names.extend([format!("word:{word}"), format!("next:{next}"), format!("{}:word:{word}", facts[0]), format!("{}:next:{next}", facts[0])]);
    names.extend(stems_before(&item.field.before).iter().flat_map(|stem| [format!("stem:{stem}"), format!("{}:stem:{stem}", facts[0])]));
    for (place, fact) in facts.iter().enumerate() {
        names.extend(facts.iter().skip(place + 1).map(|other| format!("{fact}:{other}")));
    }
    // How much oftener texts write one reading than the other: the token itself, its pattern, and all that is known of either.
    let tokens = tables.alnum().map_err(|_| FeatureError("invalid term frequency table"))?;
    let counts = TokenCounts::of(&read.original, latin, tokens, several);
    let order = |(russian, latin): (u64, u64)| ratio_of(russian, latin);
    let whole = (counts.whole.0 + counts.whole_there.0, counts.whole.1 + counts.whole_there.1);
    let pattern = (counts.pattern.0 + counts.pattern_there.0, counts.pattern.1 + counts.pattern_there.1);
    let steps = [("whole", order(whole)), ("pattern", order(pattern)), ("sides", order(counts.sides()))];
    let bands: Vec<String> = steps.iter().map(|(name, value)| format!("over:{name}:{value}")).collect();
    for band in &bands {
        names.extend(facts.iter().map(|fact| format!("{band}:{fact}")));
    }
    names.push(format!("general:{}", flag(general_token(russian) != written)));
    names.extend(bands.iter().cloned());
    let beside: Vec<&String> = facts.iter().chain(&bands).collect();
    let mut pairs = lean_evidence(DIGIT_KEYS_FEATURE_PREFIX, &suffix, lean, &beside)?;
    names.extend(facts);
    pairs.extend(head_pairs(DIGIT_KEYS_FEATURE_PREFIX, &names, &suffix));
    pairs.extend(measures(DIGIT_KEYS_FEATURE_PREFIX, &suffix, &steps, item.score_delta)?);
    Ok(pairs)
}
