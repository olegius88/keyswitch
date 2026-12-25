//! The head of the keys of a Latin name typed with the Russian layout on (cycle v113 on): `гзч` for `upx`, `ГИб` for `UB,`,
//! `хеуые` for `[test` (`latin_keys_question`). It speaks last, where nothing before it converted the token or where a rule would
//! refuse the reading (`reads_as_a_word`), and only converts: any other answer of its leaves what was answered.
//!
//! Of the Latin words the messages of developers were left with in Russian letters, two in five were ones the model leaned to at p
//! 0.5 to 0.99 or was sure of and a rule refused. What the keys are is mostly in the counts: no Russian text writes them and no
//! Russian word begins with them, while texts write the Latin word. A Russian word cut short, mistyped or ended by the key of a
//! sign of the other layout (`теб`, `ещеб` for `еще,`) has no count either, but Russian words begin with it, stand one letter
//! away, or are what is left of it without the sign. A name spelt in Russian letters (`митап`) has none of these; its Latin
//! reading is a word no text writes, and it is not asked about.
use super::clipped::short;
use super::{AfterOrigin, Checked, ContextEvidence, Pairs, TermTables, any_in, band, count, cyrillic_letter, first_word, flag, head_pairs, last, latin_words_before, lean_evidence, letters_and_digits, magnitude, measures, punctuation_boundary, russian_ending_bucket, script, short_case, ENGLISH_LETTERS, RUSSIAN_LETTERS};
use crate::constants::{ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS, LATIN_KEYS_FEATURE_PREFIX, LATIN_KEYS_CUT_AT_A_STOP, LATIN_KEYS_CUT_PER_MILLE, LATIN_KEYS_FEW_LETTERS, LATIN_KEYS_MIN_COMMONER, LATIN_KEYS_ORDERS, LATIN_KEYS_ORTHO_BANDS, LATIN_KEYS_OVER_ORDERS, LATIN_KEYS_SIGNED_MAX_RUSSIAN, LATIN_KEYS_TAILS_IN_TEN, LATIN_KEYS_WORDS_A_SLIP, OWN_CLASS_DELTA_BANDS, OWN_CLASS_DELTA_BAND_WIDTH, SIGN_KEY_LETTERS_CAP, UPPER_MAGNITUDE_MAX, VARIABLE_CODE_CONTEXT_CHARACTERS, VARIABLE_CODE_SIGNS};
use crate::context_model::{SHORT_AFTER_CYRILLIC, SHORT_LATIN_FOLLOWS, TERM_EDGE_SIGNS};
use crate::context_policy::reads_as_a_word;
use crate::typo_correction::{edits, keyboard_neighbours, Operation, TypoPolicy};
use ks_cast::To as _;
use ks_lang::intent_model::CorrectionTrigger;
use ks_text::layouts::{RU_KEYS, US_KEYS};
use ks_text::pystr;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The reading of a token between the signs at its ends, and those signs.
pub(super) fn edges(reading: &str) -> (&str, &str, &str) {
    let core = reading.trim_matches(|character: char| !character.is_ascii_alphanumeric());
    let opens = reading.len() - reading.trim_start_matches(|character: char| !character.is_ascii_alphanumeric()).len();
    (reading.get(..opens).unwrap_or_default(), core, reading.get(opens + core.len()..).unwrap_or_default())
}

/// How often Russian prose or technical text, whichever counts it more, writes a word.
fn russian_count(word: &str, tables: &TermTables) -> u64 {
    tables.term("russian").count(word).max(tables.term("cyrillic").count(word))
}

/// Whether Russian text writes the letters of a token as a word. A token whose reading is no word, and one of few letters, may be
/// written now and then (`гиб` 14 times, `чб` 20; `зн`, the keys of `py`, 10, and `сы`, those of `cs`, 5): fewer than
/// `LATIN_KEYS_SIGNED_MAX_RUSSIAN` times, it is left to the head, which reads the count.
fn russian_writes(original: &str, alternative: &str, tables: &TermTables) -> bool {
    let word = pystr::casefold(pystr::strip_chars(original, TERM_EDGE_SIGNS));
    let a_word = count(&word) > LATIN_KEYS_FEW_LETTERS && reads_as_a_word(original, alternative);
    russian_count(&word, tables) >= if a_word { 1 } else { LATIN_KEYS_SIGNED_MAX_RUSSIAN }
}

/// How often Russian text writes a word, one of two or three letters in web and news text too, where most of those that are no
/// common word stand (`кз` 68 times, and in neither other table).
fn typed_count(word: &str, tables: &TermTables) -> Checked<u64> {
    Ok(russian_count(word, tables).max(short(tables)?.alphabet("cyrillic").count(word)))
}

/// Whether some text writes the Latin word of a token's keys, and more than `LATIN_KEYS_MIN_COMMONER` times as often as Russian
/// text writes the token.
fn latin_is_commoner(original: &str, core: &str, tables: &TermTables) -> Checked<bool> {
    let (technical, prose) = written(core, tables)?;
    Ok(technical.max(prose) > LATIN_KEYS_MIN_COMMONER * typed_count(&pystr::casefold(pystr::strip_chars(original, TERM_EDGE_SIGNS)), tables)?)
}

/// How much Russian or English text (of the term table) a usual slip of the keyboard turns into a token: the counts
/// of the words a missed letter away, one letter of a neighbouring key, one extra beside its like or its neighbour, or two
/// swapped, each weighed as the typo correction weighs that slip (`TypoPolicy`). How common the commonest word one letter away is,
/// whatever the letter (`nearest_count`), says nothing of two letters: one of `йк` is a letter from `ок` and `как`, whose keys lie
/// far from its own, as one of `го` is from `его`.
fn slipped(word: &str, russian: bool, tables: &TermTables) -> u64 {
    static NEIGHBOURS: LazyLock<[HashMap<char, String>; 2]> = LazyLock::new(|| [US_KEYS, RU_KEYS].map(|keys| keyboard_neighbours(keys).unwrap_or_default()));
    let (language, letters, neighbours) = if russian { ("russian", RUSSIAN_LETTERS, &NEIGHBOURS[1]) } else { ("english", ENGLISH_LETTERS, &NEIGHBOURS[0]) };
    let (words, policy) = (tables.term(language), TypoPolicy::default());
    let weight = |operation: Operation| policy.log_probabilities.iter().find(|entry| entry.0 == operation).map_or(0.0, |entry| entry.1.exp());
    let mass: f64 = edits(word, letters, neighbours).iter().map(|edit| words.count(&edit.apply(word)).to::<f64>() * weight(edit.operation)).sum();
    mass.to::<u64>()
}

/// Whether a token typed after others (`before`) with the Russian layout on (`group` 1) may be the keys of a Latin name: Russian
/// letters and no Latin one, an ASCII reading with a Latin letter in it, two keys or more that type another character in the
/// other layout, no word Russian text writes (`russian_writes`), and a Latin one texts write far more often
/// (`latin_is_commoner`), or code.
///
/// The first word of a field has heads of its own, which were taught where it waits for the next one: this head, put after them,
/// made `AS` of a lone `ФЫ` and `IV` of `ШМ` at once, and of 181 words it restored in the messages of developers 8 stood first.
///
/// One such key is a letter alone (`ч`, `(ф`), as often the start of a word or a letter meant (`т.е.`) as a name: asked about it
/// too, the head turned 35 `т.е.` of the messages of developers. Letters and digits alone (`м2` for `v2`) have heads of their
/// own: read here by the counts those heads read, not one more of them came back, and the words came back less. A word no text
/// writes in either layout is as often a name spelt in Russian letters, a slip or a scrap as a Latin name nobody counted: in the
/// messages the head restored 155 of the words texts write and turned none, and of these it restored 21 and made `ETAB` of `УЕФИ`.
///
/// The other way round the head is asked about a Russian word nobody writes (`slipped_russian`).
pub fn latin_keys_question(original: &str, alternative: &str, group: i64, before: &str, tables: &TermTables) -> bool {
    let core = edges(alternative).1;
    if original.contains(char::is_whitespace) {
        // Two words asked about as one (`и и`, put right together) are no word of either layout.
        return false;
    }
    if group == 0 {
        return slipped_russian(original, alternative, before, tables);
    }
    group == 1
        && !before.trim().is_empty()
        && original.chars().any(cyrillic_letter)
        && !original.chars().any(|character| character.is_ascii_alphabetic())
        && alternative.is_ascii()
        && core.chars().any(|character| character.is_ascii_alphabetic())
        && original.chars().zip(alternative.chars()).filter(|(typed, read)| typed != read).count() > 1
        && !letters_and_digits(core)
        && !russian_writes(original, alternative, tables)
        && (!pystr::isalpha(core) || latin_is_commoner(original, core, tables) == Ok(true))
}

/// Whether a token typed with the English layout on (`group` 0) in a line with Russian letters before it may be the keys of a Russian
/// word no text writes: `xthgp`, the keys of `черпз`, a slip of `через`. The program left the layout there with the Latin word it
/// converted before, and whoever writes Russian types on: of the Russian words with a slip right after a Latin one in the
/// messages of developers one in six stayed in Latin letters. Neither reading is written by any text, and the Russian one is
/// letters alone.
fn slipped_russian(original: &str, alternative: &str, before: &str, tables: &TermTables) -> bool {
    let line = before.rsplit('\n').next().unwrap_or_default();
    count(alternative) >= LATIN_KEYS_FEW_LETTERS
        && alternative.chars().all(cyrillic_letter)
        && line.chars().any(cyrillic_letter)
        && latin_count(&pystr::casefold(original), tables) == Ok(0)
        && typed_count(&pystr::casefold(alternative), tables) == Ok(0)
}

/// Whether typing stopped at the token, which may go on, and nothing ended it yet.
pub(super) fn stopped(item: &ContextEvidence) -> bool {
    item.trigger == CorrectionTrigger::Pause.as_str()
}

/// What a token of the class is but for letters and digits: one Latin letter (`x,`, `C#`), a word of a few letters (`UB,`) or of
/// more, or letters with signs or digits between them (`argv[0]`). What tells a name from a slip differs between them, and each
/// has weights of its own.
fn kind(core: &str) -> &'static str {
    if count(core) == 1 {
        "one"
    } else if !pystr::isalpha(core) {
        "code"
    } else if count(core) <= LATIN_KEYS_FEW_LETTERS {
        "few"
    } else {
        "word"
    }
}

/// How often a text writes the letters of a Latin word, whichever writes them more.
fn latin_count(word: &str, tables: &TermTables) -> Checked<u64> {
    Ok(tables.term("latin").count(word).max(tables.term("english").count(word)).max(short(tables)?.alphabet(SHORT_AFTER_CYRILLIC).count(word)))
}

/// How often texts write the rarest of the words a reading holds: Russian technical text, whichever of its two tables counts it
/// more, and English prose.
fn written(core: &str, tables: &TermTables) -> Checked<(u64, u64)> {
    let short = short(tables)?.alphabet(SHORT_AFTER_CYRILLIC);
    let folded = pystr::casefold(core);
    let words = || folded.split(|character: char| !character.is_ascii_alphanumeric()).filter(|word| word.chars().any(|character| character.is_ascii_alphabetic()));
    let technical = words().map(|word| tables.term("latin").count(word).max(short.count(word))).min().unwrap_or(0);
    Ok((technical, words().map(|word| tables.term("english").count(word)).min().unwrap_or(0)))
}

/// The word right before a token without the signs around it, and what it is: a number, a word of either script or nothing, with
/// the sign after it.
pub(super) fn previous(before: &str) -> (String, String) {
    let word = pystr::split(before).last().copied().unwrap_or_default();
    let bare = pystr::casefold(pystr::strip_chars(word, TERM_EDGE_SIGNS));
    let kind = if !bare.is_empty() && bare.chars().all(|character| character.is_ascii_digit()) { "number" } else { script(&bare) };
    let sign = word.chars().last().filter(|character| !character.is_alphanumeric()).map_or_else(String::new, String::from);
    let named = format!("previous:{kind}:{sign}");
    (bare, named)
}

/// How often a Latin word follows the word right before a token, by orders of magnitude (`SHORT_LATIN_FOLLOWS`).
fn follows(word: &str, tables: &TermTables) -> Checked<i64> {
    Ok(magnitude(short(tables)?.alphabet(SHORT_LATIN_FOLLOWS).count(word), UPPER_MAGNITUDE_MAX))
}

/// A band of orders of magnitude, zero apart.
fn wide(name: &str, value: i64) -> String {
    format!("{name}:{}", (value + LATIN_KEYS_ORDERS - 1).div_euclid(LATIN_KEYS_ORDERS))
}

/// All the head reads, each piece under the token's kind (`kind`) and whether typing stopped or the token ended: how often texts
/// write the Latin word; how often Russian text writes the keys as typed, the letters among them that are no sign of the Latin
/// reading (`еще` of `ещеб`), words that begin with them and words a slip turns into them (`slipped`), by orders of magnitude; by
/// how many the Latin word is commoner than all that Russian text has to say for the keys (`over`); how many Russian words end so;
/// the signs at either end of the Latin reading, its case and its letters, a letter alone by itself; which readings the lexicons
/// know and which are one typo from a word they know; the word before, and how often a Latin word follows it; how many Latin words
/// stand before, signs of code among them and whether either reading does already; the word after and what ended the token; by how
/// much its letters read better in one layout; and how far what was answered before leans to the Latin reading (`lean`). Each fact
/// is read alone, beside each other and beside the lean.
pub(super) fn latin_keys_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    if item.source_group == 0 {
        return slipped_russian_evidence(item, tables, lean);
    }
    let (opening, core, closing) = edges(&item.alternative);
    let typed = pystr::casefold(pystr::strip_chars(&item.original, TERM_EDGE_SIGNS));
    let order = |value: u64| magnitude(value, UPPER_MAGNITUDE_MAX);
    let (technical, prose) = written(core, tables)?;
    let own = typed_count(&typed, tables)?;
    // The keys type one letter each in either layout, so the letters of the Latin reading stand where its signs leave them.
    let letters: String = item.original.chars().skip(count(opening)).take(count(core)).collect();
    let stem = if opening.is_empty() && closing.is_empty() { 0 } else { order(typed_count(&pystr::casefold(&letters), tables)?) };
    let (begins, slips) = (tables.term("russian").prefix_count_sum(&typed), slipped(&typed, true, tables));
    let cut = begins * LATIN_KEYS_CUT_PER_MILLE * if stopped(item) { LATIN_KEYS_CUT_AT_A_STOP } else { 1 } / 1000;
    let russian = own + slips / LATIN_KEYS_WORDS_A_SLIP + cut + tables.russian_endings().count(&typed) * LATIN_KEYS_TAILS_IN_TEN / 10;
    let over = order(technical.max(prose)) - order(russian);
    let (technical, prose, own, slips, begins) = (order(technical), order(prose), order(own), order(slips), order(begins));
    let sign = |signs: &str| signs.chars().next().map_or_else(|| "none".to_owned(), String::from);
    let folded = pystr::casefold(core);
    let mut facts = vec![
        format!("{}:{}", wide("technical", technical), wide("prose", prose)),
        format!("{}:{}", wide("stem", stem), wide("typed", own)),
        wide("begins", begins),
        wide("slips", slips),
        format!("over:{}", over.div_euclid(LATIN_KEYS_OVER_ORDERS)),
        format!("ends:{}", russian_ending_bucket(&item.original, tables)),
        format!("opens:{}", sign(opening)),
        format!("closes:{}", sign(closing)),
        format!("case:{}", short_case(core)),
        if count(core) == 1 { format!("letter:{folded}") } else { format!("letters:{}", count(core).min(SIGN_KEY_LETTERS_CAP)) },
    ];
    let follows = around(item, [&typed, &folded], tables, &mut facts)?;
    let steps = [("technical", technical), ("prose", prose), ("typed", own), ("stem", stem), ("begins", begins), ("slips", slips), ("follows", follows), ("over", over)];
    told(item, kind(core), lean, facts, &steps)
}

/// What the head reads of a Russian word nobody writes, typed with the English layout on (`slipped_russian`), under a kind of its own:
/// how much Russian text a slip turns into it and how much English, by orders of magnitude, and by how many the first is more;
/// words that begin with either reading; how many Russian words end so; its letters and case; and what stands around it.
fn slipped_russian_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let (typed, meant) = (pystr::casefold(&item.original), pystr::casefold(&item.alternative));
    let order = |value: u64| magnitude(value, UPPER_MAGNITUDE_MAX);
    let (slips, own) = (order(slipped(&meant, true, tables)), order(slipped(&typed, false, tables)));
    let (begins, starts) = (order(tables.term("russian").prefix_count_sum(&meant)), order(tables.term("latin").prefix_count_sum(&typed).max(tables.term("english").prefix_count_sum(&typed))));
    let over = slips - own;
    let mut facts = vec![
        format!("{}:{}", wide("slips", slips), wide("own", own)),
        format!("{}:{}", wide("begins", begins), wide("starts", starts)),
        format!("over:{}", over.div_euclid(LATIN_KEYS_OVER_ORDERS)),
        format!("ends:{}", russian_ending_bucket(&item.alternative, tables)),
        format!("case:{}", short_case(&item.alternative)),
        format!("letters:{}", count(&item.alternative).min(SIGN_KEY_LETTERS_CAP)),
    ];
    let follows = around(item, [&typed, &meant], tables, &mut facts)?;
    told(item, "back", lean, facts, &[("slips", slips), ("own", own), ("begins", begins), ("starts", starts), ("follows", follows), ("over", over)])
}

/// What stands around a token of the class, after the facts of the token itself (`readings`: as typed and as meant); how often a
/// Latin word follows the word before it.
pub(super) fn around(item: &ContextEvidence, readings: [&str; 2], tables: &TermTables, facts: &mut Vec<String>) -> Checked<i64> {
    let tail = last(&item.field.before, VARIABLE_CODE_CONTEXT_CHARACTERS);
    let (word, previous) = previous(&item.field.before);
    let follows = follows(&word, tables)?;
    let earlier: Vec<String> = pystr::split(last(&item.field.before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS)).into_iter().map(|word| pystr::casefold(pystr::strip_chars(word, TERM_EDGE_SIGNS))).collect();
    let [typed, meant] = readings.map(|reading| flag(earlier.iter().any(|word| word == reading)));
    let origin = if item.after_origin == AfterOrigin::None { "none" } else { item.after_origin.as_str() };
    let ortho = item.ortho_typed_mean.zip(item.ortho_other_mean).map_or_else(|| "na".to_owned(), |(typed, other)| band(typed - other, 1.0, LATIN_KEYS_ORTHO_BANDS).to_string());
    facts.extend([
        format!("known:{}{}:typo:{}{}", flag(item.source_known), flag(item.target_known), flag(item.source_typo), flag(item.target_typo)),
        previous,
        wide("follows", follows),
        format!("among:{}:code:{}", latin_words_before(&item.field.before), flag(any_in(VARIABLE_CODE_SIGNS, tail))),
        format!("echo:{meant}:{typed}"),
        format!("after:{origin}:{}", script(&pystr::casefold(first_word(&item.field.after)))),
        punctuation_boundary(item),
        format!("ortho:{ortho}"),
        format!("delta:{}", band(item.score_delta, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS)),
    ]);
    Ok(follows)
}

/// The facts of a token of a kind as the head's features: each alone, beside each other and beside the lean, and the orders of the
/// counts by steps and as measures.
fn told(item: &ContextEvidence, kind: &str, lean: Option<f64>, facts: Vec<String>, steps: &[(&str, i64)]) -> Checked<Pairs> {
    // A stop stands inside a word as often as after it, and a word cut short is what most tokens of the class are there; at a space
    // it takes a slip. The two have weights of their own.
    let suffix = format!(":{kind}:{}", if stopped(item) { "stop" } else { "end" });
    let mut names = vec!["bias".to_owned()];
    for (name, value) in steps {
        names.extend((1..=*value).map(|step| format!("{name}:from:{step}")));
    }
    for (place, fact) in facts.iter().enumerate() {
        names.extend(facts.iter().skip(place + 1).map(|other| format!("{fact}:{other}")));
    }
    let mut pairs = lean_evidence(LATIN_KEYS_FEATURE_PREFIX, &suffix, lean, &facts.iter().collect::<Vec<_>>())?;
    names.extend(facts);
    pairs.extend(head_pairs(LATIN_KEYS_FEATURE_PREFIX, &names, &suffix));
    let measured: Vec<(&str, i64)> = steps.iter().copied().filter(|step| step.0 != "follows").collect();
    pairs.extend(measures(LATIN_KEYS_FEATURE_PREFIX, &suffix, &measured, item.score_delta)?);
    Ok(pairs)
}
