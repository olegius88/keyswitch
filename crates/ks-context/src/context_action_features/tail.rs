//! The head of words asked with the signs typed after them (cycle v105 on): `idf` with `/` after it, typed for `шва.`; `B`
//! with `".` after it, typed as meant in `не ниже "B".` (`tail_question`). Its evidence is added to the shared features.
//!
//! The engine asks a word with the signs after it (`ContextEvidence::literal_tail`) at a pause, at a space and at a sign. The
//! shared features read those signs as typed, and the corpus framed a word typed in the other layout with the sign its text
//! has: `шва.` as `idf` and `.`, never as `idf` and `/`, the keys a user who forgot the layout presses. What tells the two
//! apart is what the keys type in the other layout. A sign whose key types a letter there (`.` is `ю`, `"` is `Э`) was typed
//! in the layout meant: in the other one the word would go on with that letter. A sign whose key types a sign there (`/` is
//! `.`, `@` is `"`) reads as the end of a sentence or a quote in that layout, and as a path or an address in this one.
//! In the Russian layout the keys of the US layout's `,` `.` `;` `'` type letters (`б` `ю` `ж` `э`): `Ugh,` typed there is
//! `Гпрб`, asked as `Гпр` with `б` after it, and so is the end of a Russian word typed as meant (`кра` with `ю`).
use super::{ContextEvidence, Pairs, before_tail, dominant, flag, head_pairs, short_case};
use crate::constants::{TAIL_FEATURE_PREFIX, TAIL_HEAD_LETTERS_CAP, TAIL_HEAD_READ_SIGNS, TAIL_KEYS_RU, TAIL_KEYS_US};
use ks_text::{pystr, ucd};

/// What the key of `sign` types in the other layout, `sign` typed in the layout of `group` (0 the US one, 1 the Russian one);
/// None for a character no key of the two layouts types.
pub(super) fn other_key(sign: char, group: i64) -> Option<char> {
    let (from, to) = match group {
        0 => (TAIL_KEYS_US, TAIL_KEYS_RU),
        1 => (TAIL_KEYS_RU, TAIL_KEYS_US),
        _ => return None,
    };
    from.chars().position(|key| key == sign).and_then(|place| to.chars().nth(place))
}

/// Whether a character after a word is one of its signs: a sign typed on a key of the two layouts, or a letter of this layout
/// whose key types a sign in the other one. The engine asks `Гпр` with `б` after it, typed for `Ugh,` (`б` is `,` in the US
/// layout), and `кра` with `ю` after it, the end of `краю`.
fn tail_sign(character: char, group: i64) -> bool {
    other_key(character, group).is_some_and(|other| {
        if ucd::isalpha(character) {
            !ucd::isalpha(other) && !ucd::isdigit(other)
        } else {
            !ucd::isdigit(character)
        }
    })
}

/// Whether a word of letters is asked with signs after it that the other layout reads otherwise: each a sign (`tail_sign`),
/// one of them typing something else in the other layout. `!` and `(` type the same in both and tell nothing.
#[must_use]
pub fn tail_question(original: &str, literal_tail: &str, source_group: i64) -> bool {
    !literal_tail.is_empty()
        && pystr::isalpha(original)
        && literal_tail.chars().all(|character| tail_sign(character, source_group))
        && literal_tail.chars().any(|character| other_key(character, source_group) != Some(character))
}

/// The end of a word typed in its own layout in letters whose keys type signs in the other layout (`ю` of `краю`, typed
/// `rhf.` in the US layout): the engine asks the word without them, with them after it, as the word and the sign of another
/// word typed in the wrong layout (`Гпр` and `б` of `Ugh,`). None where no such letter ends the word or every letter is one.
#[must_use]
pub fn sign_key_ending(word: &str, group: i64) -> Option<(String, String)> {
    let letters: Vec<char> = word.chars().collect();
    let kept = letters.iter().rposition(|character| !(ucd::isalpha(*character) && tail_sign(*character, group)))? + 1;
    (kept < letters.len()).then(|| (letters[..kept].iter().collect(), letters[kept..].iter().collect()))
}

/// Whether the key typed right after a word types a letter in the other layout: `"` after `B` is `Э` there, `.` is `ю`, and in
/// that layout the word goes on (`B".` is `иЭю`). A user who forgot the layout ends a Russian word with the keys of Russian
/// signs, and those type signs in the US layout (`/`, `?`, `@`), never letters.
#[must_use]
pub fn word_goes_on(literal_tail: &str, source_group: i64) -> bool {
    literal_tail.chars().next().and_then(|sign| other_key(sign, source_group)).is_some_and(ucd::isalpha)
}

/// The head's evidence: what the keys of the signs type in the other layout (letters, signs or both, with the layout the word
/// was typed in), the first signs as typed and as read there, the script of the text before, whether the lexicons know the
/// word and its reading, its number of letters, its case and the boundary asked at; the kind and the first sign read with the
/// rest.
pub(super) fn tail_evidence(item: &ContextEvidence) -> Pairs {
    let group = item.source_group;
    let read: Vec<(char, char)> = item.literal_tail.chars().map(|sign| (sign, other_key(sign, group).unwrap_or(sign))).collect();
    let letters = read.iter().filter(|pair| ucd::isalpha(pair.1)).count();
    let kind = if letters == 0 {
        "signs"
    } else if letters == read.len() {
        "letters"
    } else {
        "mixed"
    };
    let typed = if item.literal_tail.chars().any(ucd::isalpha) { "letters" } else { "signs" };
    let kind = format!("kind:{typed}>{kind}:{group}");
    let shown: Vec<String> = read.iter().take(TAIL_HEAD_READ_SIGNS).map(|(typed, other)| format!("{typed}{other}")).collect();
    let first = format!("first:{}", shown.first().map_or("", String::as_str));
    let signs = format!("signs:{}", shown.join(" "));
    let rest = [
        format!("before:{}", dominant(&before_tail(item))),
        format!("known:{}{}", flag(item.source_known), flag(item.target_known)),
        format!("letters:{}", pystr::len(&item.original).min(TAIL_HEAD_LETTERS_CAP)),
        format!("case:{}", short_case(&item.original)),
        format!("trigger:{}", item.trigger),
    ];
    let mut names = vec!["bias".to_owned(), kind.clone(), first.clone(), signs];
    names.extend(rest.iter().map(|name| format!("{kind}:{name}")));
    names.extend(rest.iter().take(2).map(|name| format!("{first}:{name}")));
    names.extend(rest);
    head_pairs(TAIL_FEATURE_PREFIX, &names, "")
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn the_two_rows_hold_a_key_each_in_the_same_order() {
        assert_eq!(TAIL_KEYS_US.chars().count(), TAIL_KEYS_RU.chars().count());
        for (typed, read) in [('/', '.'), ('?', ','), ('@', '"'), ('.', 'ю'), ('"', 'Э'), ('!', '!'), ('|', '/'), ('#', '№')] {
            assert_eq!(other_key(typed, 0), Some(read), "{typed}");
            assert_eq!(other_key(read, 1), Some(typed), "{read}");
        }
        assert_eq!(other_key('€', 0), None);
        assert_eq!(other_key('.', 2), None);
    }

    #[test]
    fn the_class_is_a_word_of_letters_with_signs_the_other_layout_reads_otherwise() {
        for (original, tail, group) in [("idf", "/", 0), ("Vbch", "@/", 0), ("B", "\".", 0), ("Br", ".", 0), ("шва", ".", 1), ("цреф", ",", 1), ("Гпр", "б", 1), ("АИШ", "ю", 1), ("кра", "ю", 1), ("цщкд", "Э.", 1)] {
            assert!(tail_question(original, tail, group), "{original}{tail}");
        }
        // No tail, a sign both layouts type alike, a space, a digit in the word, a sign of no key, no layout, a letter of
        // another script, a letter whose key types a letter in the other layout, a digit.
        for (original, tail, group) in [("idf", "", 0), ("idf", "!", 0), ("idf", "/ ", 0), ("x64", "/", 0), ("idf", "€", 0), ("idf", "/", 2), ("idf", "ю", 0), ("Гпр", "а", 1), ("idf", "1", 0)] {
            assert!(!tail_question(original, tail, group), "{original}{tail:?}");
        }
    }

    #[test]
    fn a_word_ends_in_letters_whose_keys_type_signs_in_the_other_layout() {
        let ending = |word: &str, group: i64| sign_key_ending(word, group).map(|(stem, end)| format!("{stem}+{end}"));
        assert_eq!(ending("краю", 1).as_deref(), Some("кра+ю"));
        assert_eq!(ending("хлеб", 1).as_deref(), Some("хле+б"));
        assert_eq!(ending("ПРОЭЖ", 1).as_deref(), Some("ПРО+ЭЖ"));
        for (word, group) in [("дом", 1), ("бю", 1), ("", 1), ("rhf.", 0), ("idf", 0)] {
            assert_eq!(ending(word, group), None, "{word}");
        }
    }

    #[test]
    fn a_word_goes_on_in_the_other_layout_where_the_key_after_it_types_a_letter_there() {
        for (tail, group) in [("\".", 0), (".", 0), (",", 0), (";", 0), ("'", 0), ("[", 0), ("`", 0)] {
            assert!(word_goes_on(tail, group), "{tail}");
        }
        // The keys of Russian signs typed in the US layout, signs both layouts type alike, nothing, a space, no layout; and
        // no sign of the Russian layout types a letter in the US one.
        for (tail, group) in [("/", 0), ("?", 0), ("@", 0), ("$", 0), ("^", 0), ("!", 0), ("", 0), (" .", 0), (".", 1), (",", 1), ("/", 1), ("?", 1), ("\"", 1), (".", 2)] {
            assert!(!word_goes_on(tail, group), "{tail}");
        }
    }
}
