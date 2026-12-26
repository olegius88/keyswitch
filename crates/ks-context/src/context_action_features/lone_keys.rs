//! The head of a letter alone typed with the Russian layout on where a Latin one is meant (cycle v115 on): `Т камней` for `N камней`,
//! `\т` for `\n`; and the other way round after an English word, where the layout stays English (`require(), т. к.` came
//! out `n. к.`). As the head of the keys of a Latin name (`latin_keys`) it speaks last, where nothing before it converted the token, and
//! only converts.
//!
//! No Russian word is such a letter, but abbreviations are (`т. е.`, `г. Москва`), units after a number (`5 м`) and particles cut to
//! a letter (`если б`). In Russian messages of developers a Latin letter stands alone eight times as often as such a Russian one. The
//! older head of a variable (`variable_question`), fitted beside the shared weights, left two of five as typed, at p 0.9 and above.
use super::latin_keys::{edges, previous};
use super::{AfterOrigin, Checked, ContextEvidence, Pairs, TermTables, any_in, cyrillic_letter, first_word, flag, head_pairs, last, latin_words_before, lean_evidence, magnitude, punctuation_boundary, script, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS};
use super::clipped::short;
use crate::constants::{CAPITALS_THAT_LOOK_LATIN, LETTERS_THAT_BEGIN_NO_WORD, LONE_KEYS_CODE_SIGNS, LONE_KEYS_FEATURE_PREFIX, LONE_KEYS_STEM_CHARACTERS, LONE_KEYS_WORDS_BEFORE, UPPER_MAGNITUDE_MAX, VARIABLE_CODE_CONTEXT_CHARACTERS, VARIABLE_CODE_SIGNS};
use crate::context_model::{SHORT_LATIN_FOLLOWS, TERM_EDGE_SIGNS};
use ks_text::pystr;
use std::collections::BTreeSet;

/// Whether a Cyrillic letter is a Russian word (`в`, `и`).
fn a_word(letter: &str) -> bool {
    ks_lang::short_words::TRUSTED_SINGLE_LETTER_WORDS.contains(&pystr::casefold(letter).as_str())
}

/// Whether a token typed after others (`before`) is one letter and signs, a Cyrillic letter in one layout and a Latin one in the other.
/// One right after a letter goes on with a word that stood there (`создаш` and a `ь` typed later) and is not of the class, nor is one right
/// after a closing bracket, a letter no word begins with (`LETTERS_THAT_BEGIN_NO_WORD`) or a capital that looks like another Latin letter
/// (`CAPITALS_THAT_LOOK_LATIN`).
/// With the Russian layout on (`group` 1), a letter that is a Russian word is asked about with a sign of code beside it alone (`\в`). With the English one on, the token is of the class in a line with Russian letters before it: the layout stays English after an
/// English word there, and `require(), т. к.` comes out `require(), n. r.`. The key of a Russian word is not asked about where a Latin
/// letter stands alone before it, as a variable does (`объект B b;`): the older heads know such lists.
#[must_use]
pub fn lone_keys_question(original: &str, alternative: &str, group: i64, before: &str) -> bool {
    let (russian, latin) = if group == 1 { (original, alternative) } else { (alternative, original) };
    let (opening, core, closing) = edges(latin);
    let letters: String = russian.chars().filter(|&character| cyrillic_letter(character)).collect();
    (0..=1).contains(&group)
        && !before.trim().is_empty()
        && !before.ends_with(|character: char| character.is_alphanumeric() || matches!(character, ')' | ']' | '}'))
        && latin.is_ascii()
        && core.len() == 1
        && core.chars().all(|character| character.is_ascii_alphabetic())
        && letters.chars().count() == 1
        && !any_in(LETTERS_THAT_BEGIN_NO_WORD, &pystr::casefold(&letters))
        && !any_in(CAPITALS_THAT_LOOK_LATIN, &letters)
        && !russian.chars().any(|character| character.is_ascii_alphanumeric())
        && if group == 1 {
            !a_word(&letters) || any_in(LONE_KEYS_CODE_SIGNS, opening) || any_in(LONE_KEYS_CODE_SIGNS, closing)
        } else {
            before.rsplit('\n').next().unwrap_or_default().chars().any(cyrillic_letter) && !(a_word(&letters) && letters_alone_before(before).0)
        }
}

/// Which letters stand alone in the text before: Latin ones, and Cyrillic ones that are no words.
fn letters_alone_before(before: &str) -> (bool, bool) {
    let (mut latin, mut russian) = (false, false);
    for word in pystr::split(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS)) {
        let bare = pystr::strip_chars(word, TERM_EDGE_SIGNS);
        if bare.chars().count() == 1 {
            latin |= bare.chars().all(|character| character.is_ascii_alphabetic());
            russian |= bare.chars().all(cyrillic_letter) && !a_word(bare);
        }
    }
    (latin, russian)
}

/// Whether a token goes on with the piece of a word before it: the two together are a word Russian text writes, and the piece alone none (`клави`
/// and `ш`, `ва` and `ш`).
pub(super) fn ends_a_word(before: &str, typed: &str, tables: &TermTables) -> bool {
    let piece = pystr::casefold(pystr::split(before).last().copied().unwrap_or_default());
    let russian = tables.term("russian");
    !piece.is_empty() && piece.chars().all(cyrillic_letter) && russian.count(&piece) == 0 && russian.count(&format!("{piece}{typed}")) > 0
}

/// The words before by their first letters (`LONE_KEYS_STEM_CHARACTERS`), each once; shorter words say nothing of what the text is about.
pub(super) fn stems_before(before: &str) -> BTreeSet<String> {
    let words = pystr::split(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS));
    let bare = words.into_iter().rev().take(LONE_KEYS_WORDS_BEFORE).map(|word| pystr::casefold(pystr::strip_chars(word, TERM_EDGE_SIGNS)));
    bare.filter(|word| word.chars().count() >= LONE_KEYS_STEM_CHARACTERS).map(|word| word.chars().take(LONE_KEYS_STEM_CHARACTERS).collect()).collect()
}

/// All the head reads, each piece under the layout the token was typed in: the letter, its case and the signs around it; the word before,
/// its script and the sign after it, and how often a Latin word follows it; Latin words, signs of code and letters alone in the text
/// before; the word after and what ended the token; and how far what was answered before leans to the Latin reading (`lean`); and whether
/// it ends a word torn by a space (`ends_a_word`). Each fact is read alone, beside each other and beside the lean; the words around by
/// themselves and beside the letter (`и т д`), and what the text is about (`stems_before`) by itself.
pub(super) fn lone_keys_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let typed_russian = item.source_group == 1;
    let (opening, core, closing) = edges(if typed_russian { &item.alternative } else { &item.original });
    let suffix = if typed_russian { ":one" } else { ":back" };
    let (word, before) = previous(&item.field.before);
    let (latin, russian) = letters_alone_before(&item.field.before);
    let tail = last(&item.field.before, VARIABLE_CODE_CONTEXT_CHARACTERS);
    let next = pystr::casefold(first_word(&item.field.after));
    let origin = if item.after_origin == AfterOrigin::None { "none" } else { item.after_origin.as_str() };
    let facts = vec![
        format!("letter:{}", pystr::casefold(core)),
        format!("case:{}", flag(pystr::isupper(core))),
        format!("signs:{opening}:{closing}"),
        before,
        format!("follows:{}", magnitude(short(tables)?.alphabet(SHORT_LATIN_FOLLOWS).count(&word), UPPER_MAGNITUDE_MAX)),
        format!("among:{}:code:{}", latin_words_before(&item.field.before), flag(any_in(VARIABLE_CODE_SIGNS, tail))),
        format!("alone:{}:{}", flag(latin), flag(russian)),
        format!("after:{origin}:{}", script(&next)),
        punctuation_boundary(item),
        format!("ends:{}", flag(typed_russian && ends_a_word(&item.field.before, &pystr::casefold(&item.original), tables))),
    ];
    let letter = pystr::casefold(core);
    let mut names = vec!["bias".to_owned(), format!("word:{word}"), format!("next:{next}"), format!("letter:{letter}:word:{word}"), format!("letter:{letter}:next:{next}")];
    names.extend(stems_before(&item.field.before).iter().map(|stem| format!("stem:{stem}")));
    for (place, fact) in facts.iter().enumerate() {
        names.extend(facts.iter().skip(place + 1).map(|other| format!("{fact}:{other}")));
    }
    let mut pairs = lean_evidence(LONE_KEYS_FEATURE_PREFIX, suffix, lean, &facts.iter().collect::<Vec<_>>())?;
    names.extend(facts);
    pairs.extend(head_pairs(LONE_KEYS_FEATURE_PREFIX, &names, suffix));
    Ok(pairs)
}
