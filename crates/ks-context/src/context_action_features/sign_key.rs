//! The head of the keys of a Russian word typed with the English layout on after Russian text with a sign of the US layout among
//! them whose Russian key is a letter (cycle v108 on): `,b` for `би`, `.y` for `юн`, `im.` for `шью` (`sign_key_question`). It
//! answers its class where the rest of the model does not convert, and only converts: any other answer of its leaves the rest's.
//!
//! The rest of the model reads such keys by their letters, and keys with a sign in them it left or only suggested in the
//! rehearsals of cycle v108, at p 0.2 to 0.98, where the pair they are compared with converted them. What the keys are is in the
//! counts: Russian text writes their Russian reading.
//!
//! Keys that are Latin letters alone and that no text writes have a head of their own of the same kind (`keys_question`, cycle
//! v110 on): `gtc` for `пес`, which the rest of the model reads by its letters too.
//!
//! So do the keys of a Russian word with the key of a Russian sentence sign typed after them in the same layout
//! (`sign_tail_question`, cycle v112 on): `at.` with `/` for `фею.`, `FNA` with `/` for `АТФ.`, `etlen` ended by `?` for `уедут,`
//! opening a field. The rest of the model reads that key as typed, a slash or a question mark, and its corpus framed such a word
//! with the sign its text has: it left these words or only suggested them in the open sets of cycle v112.
use super::{AfterOrigin, Checked, ContextEvidence, Pairs, TermTables, band, count, dominant, first_word, flag, head_pairs, last, latin_words_before, lean_evidence, magnitude, measures, punctuation_boundary, script, short_case};
use super::tail::other_key;
use crate::constants::{ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS, KEYS_FEATURE_PREFIX, KEYS_MIN_LETTERS, NO_SCRIPT, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS, SIGN_KEY_FEATURE_PREFIX, SIGN_KEY_LETTERS_CAP, SIGN_KEY_MIN_RUSSIAN_COUNT, SIGN_TAIL_FEATURE_PREFIX, SIGN_TAIL_KEYS, UPPER_MAGNITUDE_MAX};
use crate::context_model::TERM_EDGE_SIGNS;
use ks_text::pystr;

/// Whether a character is a sign of the US layout whose key types a Russian letter (`,` is `б`, `.` is `ю`, `;` is `ж`).
fn sign_of_a_letter(character: char) -> bool {
    !character.is_ascii_alphabetic() && other_key(character, 0).is_some_and(char::is_alphabetic)
}

/// Whether a token is the keys of a Russian word typed with the English layout on after Russian text, with a sign among them
/// whose key types a Russian letter, the rest Latin letters: of two characters or more, its reading Russian letters alone that
/// Russian prose or technical text writes `SIGN_KEY_MIN_RUSSIAN_COUNT` times or more, and more Russian letters than Latin ones
/// right before it. The reading of such keys is Russian letters, `ё` among them; the tables of Russian text count nothing else.
pub fn sign_key_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> bool {
    original.chars().all(|character| character.is_ascii_alphabetic() || sign_of_a_letter(character)) && original.chars().any(sign_of_a_letter) && russian_keys(original, alternative, before, tables)
}

/// Keys of two characters or more whose reading is Russian letters alone that Russian prose or technical text writes
/// `SIGN_KEY_MIN_RUSSIAN_COUNT` times or more, typed after more Russian letters than Latin ones.
fn russian_keys(original: &str, alternative: &str, before: &str, tables: &TermTables) -> bool {
    if count(original) < 2 || !original.is_ascii() || !pystr::isalpha(alternative) || script_before(before) != "ru" {
        return false;
    }
    let read = pystr::casefold(alternative);
    tables.term("russian").count(&read).max(tables.term("cyrillic").count(&read)) >= SIGN_KEY_MIN_RUSSIAN_COUNT
}

/// The script with more letters in the text right before a token.
fn script_before(before: &str) -> &'static str {
    dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS)))
}

/// The keys typed right after a token as the engine asks it: the signs it asks the token with (its literal tail), or else what
/// ended the token, which is a sign, or nothing here where a space, Enter or a pause did.
#[must_use]
pub fn sign_tail_keys<'a>(literal_tail: &'a str, boundary_text: &'a str) -> &'a str {
    if literal_tail.is_empty() { pystr::strip(boundary_text) } else { literal_tail }
}

/// Whether a token may be the keys of a Russian word typed with the English layout on (`group` 0) with the key of a Russian
/// sentence sign (`SIGN_TAIL_KEYS`) typed right after it in the same layout (`keys_after` is `sign_tail_keys`): `at.` with `/`
/// after it for `фею.`, `FNA` with `/` for `АТФ.`, `fzn` ended by `&` for `аят?`, `etlen` ended by `?` for `уедут,`. The keys are
/// Latin letters, `KEYS_MIN_LETTERS` of them or more, or fewer with a key of a Russian letter among them (`.y` for `юн`), whose
/// reading is letters alone and which neither English prose nor Russian technical text writes (`unwritten`), after Russian text
/// or with none before it: the first word of a field. What they write is left to the rest of the model: `DTO?`, `Next?` and
/// `key?` read `ВЕЩ,`, `Туче,` and `лун,` and are typed as meant. The reading needs no count: Russian text of the tables writes
/// neither `КХЛ` nor `аят`, and a name typed as meant (`Kinnear?`, `AppKit?`) is told by its letters, which the head reads.
pub fn sign_tail_question(original: &str, alternative: &str, group: i64, before: &str, keys_after: &str, tables: &TermTables) -> bool {
    group == 0
        && keys_after.chars().next().is_some_and(|key| SIGN_TAIL_KEYS.contains(key))
        && original.chars().all(|character| character.is_ascii_alphabetic() || sign_of_a_letter(character))
        && original.chars().any(|character| character.is_ascii_alphabetic())
        && (count(original) >= KEYS_MIN_LETTERS || original.chars().any(sign_of_a_letter))
        && pystr::isalpha(alternative)
        && matches!(script_before(before), "ru" | NO_SCRIPT)
        && unwritten(original, tables)
}

/// Whether neither English prose nor Russian technical text writes a token as it was typed.
fn unwritten(original: &str, tables: &TermTables) -> bool {
    let typed = pystr::casefold(original);
    tables.term("english").count(&typed) == 0 && tables.term("latin").count(&typed) == 0
}

/// The keys of a Russian word (`russian_keys`) of `KEYS_MIN_LETTERS` letters or more, all Latin letters, not all capitals, that
/// neither English prose nor Russian technical text writes (`unwritten`): `gtc` for `пес`. Two letters are as often a name no text
/// writes, typed as meant: a head asked about them converted five of the regression set (cycle v108).
pub fn keys_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> bool {
    count(original) >= KEYS_MIN_LETTERS && pystr::isalpha(original) && !pystr::isupper(original) && russian_keys(original, alternative, before, tables) && unwritten(original, tables)
}

/// Where the signs of a token stand: at its start, inside it, at its end, as three flags, and the first of them.
fn signs(original: &str) -> (String, String) {
    let characters: Vec<char> = original.chars().collect();
    let at = |place: usize| characters.get(place).copied().is_some_and(sign_of_a_letter);
    let inside = characters.len() > 2 && characters[1..characters.len() - 1].iter().copied().any(sign_of_a_letter);
    let first = characters.iter().copied().find(|&character| sign_of_a_letter(character)).map_or_else(String::new, String::from);
    (format!("place:{}{}{}", flag(at(0)), flag(inside), flag(at(characters.len() - 1))), format!("sign:{first}"))
}

/// What stands right before a word: a number, a word of either script, or nothing, and the sign after it.
fn neighbour(before: &str) -> String {
    let word = pystr::split(before).last().copied().unwrap_or_default();
    let bare = pystr::strip_chars(word, TERM_EDGE_SIGNS);
    let kind = if !bare.is_empty() && bare.chars().all(|c| c.is_ascii_digit()) { "number" } else { script(&pystr::casefold(bare)) };
    let sign = word.chars().last().filter(|c| !c.is_alphanumeric()).map_or_else(String::new, String::from);
    format!("previous:{kind}:{sign}")
}

/// All the head reads: how often Russian prose and technical text write the Russian reading, by orders of magnitude; whether
/// the lexicons know each reading and whether each is one typo from a word they know; the letters and case of the token; what
/// stands right before it, the boundary after it and the script of the next word; how many words of Latin letters stand before
/// it, and whether either reading does already; by how much the letters read better in one layout; where the signs stand and
/// the first of them, alone and with whether the lexicons know each reading; and how far the rest of the model leans to the
/// other reading (`lean`), which alone knows the words around.
pub(super) fn sign_key_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let (place, sign) = signs(&item.original);
    evidence(SIGN_KEY_FEATURE_PREFIX, item, tables, lean, Some(punctuation_boundary(item)), &[place, sign])
}

/// The keys head's evidence (`keys_question`): what the sign-key head reads but the signs.
pub(super) fn keys_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    evidence(KEYS_FEATURE_PREFIX, item, tables, lean, Some(punctuation_boundary(item)), &[])
}

/// The sign-tail head's evidence (`sign_tail_question`): what the sign-key head reads but the boundary, and the script of the
/// text before (none for the first word of a field). The key typed after the token is not told, nor what ended it: the texts the
/// head is fitted on hold 13 745 Russian words before `/` and 14 names, but 8 099 and 1 662 before `?`, and a head told the key,
/// or whether a pause or a sign ended the token, learned that `/` means a Russian word and turned `AppKit/` and `CCF/` (cycle v112).
pub(super) fn sign_tail_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let (place, sign) = signs(&item.original);
    evidence(SIGN_TAIL_FEATURE_PREFIX, item, tables, lean, None, &[format!("before:{}", script_before(&item.field.before)), place, sign])
}

fn evidence(prefix: &str, item: &ContextEvidence, tables: &TermTables, lean: Option<f64>, boundary: Option<String>, shape: &[String]) -> Checked<Pairs> {
    let (written, read) = (pystr::casefold(&item.original), pystr::casefold(&item.alternative));
    let order = |table: &str| magnitude(tables.term(table).count(&read), UPPER_MAGNITUDE_MAX);
    let (prose, technical) = (order("russian"), order("cyrillic"));
    let known = format!("known:{}{}", flag(item.source_known), flag(item.target_known));
    let typo = format!("typo:{}{}", flag(item.source_typo), flag(item.target_typo));
    let letters = format!("letters:{}", count(&read).min(SIGN_KEY_LETTERS_CAP));
    let case = format!("case:{}", short_case(&item.original));
    let previous = neighbour(&item.field.before);
    let origin = if item.after_origin == AfterOrigin::None { "none" } else { item.after_origin.as_str() };
    let after = format!("after:{origin}:{}", script(&pystr::casefold(first_word(&item.field.after))));
    let among = format!("among:{}", latin_words_before(&item.field.before));
    let earlier: Vec<String> = pystr::split(last(&item.field.before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS)).into_iter().map(|word| pystr::casefold(pystr::strip_chars(word, TERM_EDGE_SIGNS))).collect();
    let echo = format!("echo:{}:{}", flag(earlier.contains(&read)), flag(earlier.contains(&written)));
    let delta = format!("delta:{}", band(item.score_delta, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS));

    let leaning = lean_evidence(prefix, "", lean, &[&known, &letters, &case, &previous])?;
    let mut names = vec!["bias".to_owned()];
    for (name, value) in [("prose", prose), ("technical", technical)] {
        names.extend((1..=value).map(|step| format!("{name}:from:{step}")));
        names.extend((1..=value).map(|step| format!("{known}:{name}:from:{step}")));
    }
    let ended = boundary.as_ref();
    for (head, others) in [
        (&known, vec![Some(&typo), Some(&letters), Some(&case), Some(&previous), ended, Some(&after), Some(&among), Some(&echo), Some(&delta)]),
        (&letters, vec![Some(&case), Some(&previous), ended, Some(&delta)]),
        (&case, vec![Some(&previous), ended]),
    ] {
        names.extend(others.into_iter().flatten().map(|name| format!("{head}:{name}")));
    }
    for piece in shape {
        names.extend([&known, &letters, &case].map(|name| format!("{piece}:{name}")));
    }
    names.extend(shape.iter().cloned());
    names.extend([known, typo, letters, case, previous].into_iter().chain(boundary).chain([after, among, echo, delta]));
    let mut pairs = head_pairs(prefix, &names, "");
    pairs.extend(measures(prefix, "", &[("prose", prose.max(technical))], item.score_delta)?);
    pairs.extend(leaning);
    Ok(pairs)
}
