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
use super::{AfterOrigin, Checked, ContextEvidence, Pairs, TermTables, band, count, dominant, first_word, flag, head_pairs, last, latin_words_before, lean_evidence, magnitude, measures, punctuation_boundary, script, short_case};
use super::tail::other_key;
use crate::constants::{ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS, KEYS_FEATURE_PREFIX, KEYS_MIN_LETTERS, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS, SIGN_KEY_FEATURE_PREFIX, SIGN_KEY_LETTERS_CAP, SIGN_KEY_MIN_RUSSIAN_COUNT, UPPER_MAGNITUDE_MAX};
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
    if count(original) < 2 || !original.is_ascii() || !pystr::isalpha(alternative) {
        return false;
    }
    let read = pystr::casefold(alternative);
    dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) == "ru" && tables.term("russian").count(&read).max(tables.term("cyrillic").count(&read)) >= SIGN_KEY_MIN_RUSSIAN_COUNT
}

/// The keys of a Russian word (`russian_keys`) of `KEYS_MIN_LETTERS` letters or more, all Latin letters, not all capitals, that
/// neither English prose nor Russian technical text writes: `gtc` for `пес`. Two letters are as often a name no text writes,
/// typed as meant: a head asked about them converted five of the regression set (cycle v108).
pub fn keys_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> bool {
    let typed = pystr::casefold(original);
    count(original) >= KEYS_MIN_LETTERS && pystr::isalpha(original) && !pystr::isupper(original) && russian_keys(original, alternative, before, tables) && tables.term("english").count(&typed) == 0 && tables.term("latin").count(&typed) == 0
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
    evidence(SIGN_KEY_FEATURE_PREFIX, item, tables, lean, &[place, sign])
}

/// The keys head's evidence (`keys_question`): what the sign-key head reads but the signs.
pub(super) fn keys_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    evidence(KEYS_FEATURE_PREFIX, item, tables, lean, &[])
}

fn evidence(prefix: &str, item: &ContextEvidence, tables: &TermTables, lean: Option<f64>, shape: &[String]) -> Checked<Pairs> {
    let (written, read) = (pystr::casefold(&item.original), pystr::casefold(&item.alternative));
    let order = |table: &str| magnitude(tables.term(table).count(&read), UPPER_MAGNITUDE_MAX);
    let (prose, technical) = (order("russian"), order("cyrillic"));
    let known = format!("known:{}{}", flag(item.source_known), flag(item.target_known));
    let typo = format!("typo:{}{}", flag(item.source_typo), flag(item.target_typo));
    let letters = format!("letters:{}", count(&read).min(SIGN_KEY_LETTERS_CAP));
    let case = format!("case:{}", short_case(&item.original));
    let previous = neighbour(&item.field.before);
    let boundary = punctuation_boundary(item);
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
    for (head, others) in [(&known, vec![&typo, &letters, &case, &previous, &boundary, &after, &among, &echo, &delta]), (&letters, vec![&case, &previous, &boundary, &delta]), (&case, vec![&previous, &boundary])] {
        names.extend(others.into_iter().map(|name| format!("{head}:{name}")));
    }
    for piece in shape {
        names.extend([&known, &letters, &case].map(|name| format!("{piece}:{name}")));
    }
    names.extend(shape.iter().cloned());
    names.extend([known, typo, letters, case, previous, boundary, after, among, echo, delta]);
    let mut pairs = head_pairs(prefix, &names, "");
    pairs.extend(measures(prefix, "", &[("prose", prose.max(technical))], item.score_delta)?);
    pairs.extend(leaning);
    Ok(pairs)
}
