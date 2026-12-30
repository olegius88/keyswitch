//! The head of a word that is a whole message, or stands before its first sign (cycle v123 on): `ну` typed `ye`, `Эй!` typed `"q!`, `OK` typed `ЩЛ`.
//!
//! The corpus labels the first word of a field a suggestion where both of its readings may be meant, for the next word tells them apart. At Enter there is
//! no next word, and at a sign the sentence is over: the word was sent in the other layout. Of the lines of one word in film subtitles, typed in the
//! English layout, 2.9 in a hundred Russian ones stayed as typed, of those of two letters 12. Which reading was meant is told by how often either is said
//! alone (`ALONE_CYRILLIC`, `ALONE_LATIN`): `Ну?` and `Мы?` are lines of their own, `Ye` and `Vs` are not. This head reads that, after all the rest of
//! the model, and answers for it.
use super::{Checked, ContextEvidence, FeatureError, Pairs, TermTables, clamp_int, flag, head_pairs, lean_evidence, magnitude, measures, short_case};
use crate::constants::{UPPER_MAGNITUDE_MAX, WHOLE_FEATURE_PREFIX, WHOLE_MOST_LETTERS, WHOLE_ORDERS_BOUND, WHOLE_SIGNS, WHOLE_TRIGGERS, WHOLE_WEIGHING_FACTS};
use crate::terminals::terminal_application;
use crate::context_model::{ALONE_CYRILLIC, ALONE_LATIN, TERM_EDGE_SIGNS};
use ks_cast::To as _;
use ks_text::{pystr, ucd};

/// Whether a token is a whole message of one short word or the word before its first sign: nothing stands in the field before or after it, Enter or a sign of
/// a sentence (`WHOLE_SIGNS`) ended it, it opens with a key that types a letter in either layout (`_x` and `$x` are code), and it is `WHOLE_MOST_LETTERS` letters at most in the reading
/// that has more of them. Letters typed inside a word that stood there are none, nor is a word asked about again beside the next one, nor one typed in a
/// terminal: a word alone there is a command (`jq`, `fd`), which nobody says, and the rest of the model answers it. So it does where no text holds either
/// reading (`пшер` for the beginning of `github`): the head has nothing to read there, and the letters say more.
pub fn whole_question(item: &ContextEvidence, tables: &TermTables) -> Checked<bool> {
    Ok(!item.inside
        && !item.revisit
        && !terminal_application(&item.field.application)
        && whole_token(&item.original, &item.alternative, [&item.field.before, &item.field.after], &item.trigger, [&item.literal_tail, &item.boundary_text])
        && lettered(item).0.into_iter().map(|reading| said(reading, tables)).collect::<Checked<Vec<_>>>()?.concat().iter().any(|&count| count > 0))
}

/// What `whole_question` asks of the token itself, as a recorded question holds it.
#[must_use]
pub fn whole_token(original: &str, alternative: &str, [before, after]: [&str; 2], trigger: &str, signs: [&str; 2]) -> bool {
    let letters = |text: &str| text.chars().filter(|&character| ucd::isalpha(character)).count();
    let ends = first_sign(signs).is_none_or(|sign| WHOLE_SIGNS.contains(sign));
    WHOLE_TRIGGERS.contains(&trigger)
        && ends
        && before.trim().is_empty()
        && after.trim().is_empty()
        && !original.contains(char::is_whitespace)
        && !original.contains(ucd::isdigit)
        && [original, alternative].iter().any(|reading| reading.starts_with(ucd::isalpha))
        && (1..=WHOLE_MOST_LETTERS).contains(&letters(original).max(letters(alternative)))
}

/// The first of the signs typed after a token: those kept with it and the one that ended it.
fn first_sign(signs: [&str; 2]) -> Option<char> {
    signs.into_iter().flat_map(str::chars).find(|character| !character.is_whitespace())
}

/// The keys of a token that type a letter in either layout, in both readings, and what was typed after them: `"q` and `эй`, `z` and `я` with `///`.
fn lettered<'a>(item: &'a ContextEvidence) -> ([&'a str; 2], &'a str) {
    let either: Vec<bool> = item.original.chars().zip(item.alternative.chars()).map(|(typed, read)| ucd::isalpha(typed) || ucd::isalpha(read)).collect();
    let first = either.iter().position(|&letter| letter).unwrap_or(0);
    let last = either.iter().rposition(|&letter| letter).map_or(0, |place| place + 1);
    let part = |text: &'a str| pystr::slice(text, Some(first.to::<i64>()), Some(last.to::<i64>()));
    ([part(&item.original), part(&item.alternative)], pystr::slice(&item.original, Some(last.to::<i64>()), None))
}

/// How often a reading is said alone and how often prose or technical text writes it, without the signs after it. One that opens with a sign (`"q` for `эй`,
/// `[p` for `хз`) is no word, and no text writes it.
fn said(reading: &str, tables: &TermTables) -> Checked<[u64; 2]> {
    let word = pystr::casefold(reading.trim_end_matches(|character| TERM_EDGE_SIGNS.contains(character)));
    let alone = tables.short().map_err(|_| FeatureError("invalid term frequency table"))?;
    let count = |alphabet: &str| tables.term(alphabet).count(&word);
    Ok([
        alone.alphabet(ALONE_CYRILLIC).count(&word) + alone.alphabet(ALONE_LATIN).count(&word),
        count("russian").max(count("cyrillic")).max(count("english")).max(count("latin")),
    ])
}

/// Whether some text holds the reading typed. The head keeps no other: what nobody says or writes (`шьщ` for `imo`) is no word somebody meant,
/// and where the rest of the model converts it, that stands.
pub fn typed_reading_is_held(item: &ContextEvidence, tables: &TermTables) -> Checked<bool> {
    Ok(said(lettered(item).0[0], tables)?.iter().any(|&count| count > 0))
}

/// All the head reads: by how many orders of two the other reading is said alone oftener than the one typed (`over`), and each by itself; the same of how
/// often texts write them (`written`); the layout it was typed in; its letters, its case and how many keys of either reading are signs (`"q` for `эй`,
/// `ok.` for `щлю`); whether a lexicon knows each; what ended it and the sign typed after it; and how far the rest of the model leans to the other
/// reading (`lean`). Each fact is read alone, beside the first four, which weigh the two readings, beside the layout and beside the lean: read beside
/// every other one, the head knew its words by heart after one epoch, and `Ye!` for `Ну!` stayed in doubt.
pub(super) fn whole_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let ([typed, read], tail) = lettered(item);
    let ([typed_alone, typed_written], [read_alone, read_written]) = (said(typed, tables)?, said(read, tables)?);
    let order = |count: u64| magnitude(count, UPPER_MAGNITUDE_MAX);
    let [over, written] = [(typed_alone, read_alone), (typed_written, read_written)].map(|(typed, read)| clamp_int(order(read) - order(typed), WHOLE_ORDERS_BOUND));
    let signs = |text: &str| text.chars().filter(|&character| !ucd::isalpha(character)).count();
    let sign = first_sign([tail, &item.literal_tail]).or_else(|| first_sign([&item.boundary_text, ""]));
    let facts = [
        format!("over:{over}"),
        format!("written:{written}"),
        format!("alone:{}:{}", order(typed_alone).div_euclid(2), order(read_alone).div_euclid(2)),
        format!("texts:{}:{}", order(typed_written).div_euclid(2), order(read_written).div_euclid(2)),
        format!("layout:{}", item.source_group),
        format!("letters:{}", pystr::len(typed)),
        format!("case:{}", short_case(if ucd::isalpha(typed.chars().next().unwrap_or_default()) { typed } else { read })),
        format!("signs:{}:{}", signs(typed), signs(read)),
        format!("known:{}:{}", flag(item.source_known), flag(item.target_known)),
        format!("ended:{}:{}", item.trigger, sign.map_or_else(|| "none".to_owned(), String::from)),
    ];
    let mut names = vec!["bias".to_owned()];
    for (place, fact) in facts.iter().enumerate().take(WHOLE_WEIGHING_FACTS) {
        names.extend(facts.iter().skip(place + 1).map(|other| format!("{fact}:{other}")));
    }
    let mut pairs = lean_evidence(WHOLE_FEATURE_PREFIX, "", lean, &facts.iter().collect::<Vec<_>>())?;
    names.extend(facts);
    pairs.extend(head_pairs(WHOLE_FEATURE_PREFIX, &names, ""));
    pairs.extend(measures(WHOLE_FEATURE_PREFIX, "", &[("over", over), ("written", written)], item.score_delta)?);
    Ok(pairs)
}
