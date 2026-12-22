//! The second look at a word that opens with a capital letter or has a sign of a sentence at its end (cycle v106 on): `Куй`
//! and `BLT` typed as meant, `АИШю` for `FBI.`, `bdf/` for `ива.` (`second_question`).
//!
//! Such words are half names and abbreviations, which no lexicon or table of counts holds, and their signs are letters in the
//! other layout. The rest of the model leaned to the right answer in most of them and stopped short of the threshold, or
//! turned a rare name into a word no text writes. The head reads what the rest of the model read once more, under names of its
//! own, and how far the rest leans beside coarse facts of the word. Its evidence is added to the rest's: it moves a word over
//! the threshold or back. Elsewhere it is not asked. Added to every word, the same evidence turned two hundred words of a
//! person's typing that were right: typos and scraps of words in small letters, which no prose holds.
use super::{Checked, ContextEvidence, FeatureArena, Pairs, TermTables, band, flag, own_bucket, reachable_direction, script, words_of};
use crate::constants::{CODE_BRACKETS, NO_SCRIPT, SECOND_FEATURE_PREFIX, SECOND_LEAN_BANDS, SECOND_LEAN_UNIT, SECOND_LEAN_WIDE_BANDS, SECOND_LEAN_WIDE_BAND_WIDTH, SECOND_LETTERS_CAP, SECOND_MIN_LETTERS, SECOND_ORTHO_BANDS, SECOND_RUN_CAP, SECOND_SENTENCE_SIGNS};
use crate::context_model::AfterOrigin;
use ks_cast::To as _;
use ks_text::{pystr, ucd};

fn sentence_sign(character: Option<char>) -> bool {
    character.is_some_and(|character| SECOND_SENTENCE_SIGNS.contains(character))
}

/// Whether a word opens the field and the word after it is one the engine converted: the question is asked again beside it, with
/// the other reading of that word after it (`engine.take_along`, `resolve_context_wait`). With words before it the rest of the
/// model has read more than that one neighbour, and the second look took short names of the trade back inside a Russian sentence.
/// A word of two letters there is more often a clipped one than one of a sentence (`оф`, `гл`).
/// One in capitals is told by how often each reading is spelled so, as in a sentence (`written_in_a_sentence`): `RNHE` before
/// `говорит` is `КТРУ`, which the second look left.
fn opens_before_converted(original: &str, before: &str, after: &str, origin: AfterOrigin) -> bool {
    matches!(origin, AfterOrigin::PlannedNextConversion | AfterOrigin::Field) && letters_of(original) > SECOND_MIN_LETTERS && !pystr::isupper(original) && words_of(before).is_empty() && !words_of(after).is_empty()
}

/// Whether a word reads as one of a sentence: with a capital letter first, or with a sign of a sentence at the end of one of
/// its readings or typed right after it. What a word in capitals means is told by how often each reading is spelled so, which
/// the heads of such words read: it is one only where it opens the field with a sign after it (`ШВ.` for `ID.`) or was typed in
/// Russian letters after an English word (`a МЗТ` for `a VPN`); one in Latin letters after a Russian word is as often meant
/// (`открыл PR`). Nor is a word with one capital after a small letter one: the second look took `GhBdtn`, typed with Shift
/// caught inside the word, for a name (`YouTube`) and kept it. A word that ends in two capitals or more after a small letter
/// is: no Shift is caught so, and the rest of the model turned such abbreviations typed right into letters no text holds
/// (`УрФО`, `КазССР`, `ОмГМУ`). One whose first letter alone is small may be typed with Caps Lock on (`пРИВЕТ`), and is none.
fn written_in_a_sentence(original: &str, alternative: &str, before: &str, literal_tail: &str) -> bool {
    let letters = |text: &str| text.chars().filter(|&character| ucd::isalpha(character)).collect::<Vec<char>>();
    let capital = |text: &str| letters(text).first().is_some_and(|first| first.is_uppercase());
    let signed = [original.chars().last(), alternative.chars().last(), literal_tail.chars().next()].into_iter().any(sentence_sign);
    let in_capitals = pystr::isupper(original) && letters_of(original) >= SECOND_MIN_LETTERS;
    let written = letters(original);
    let capital_inside = written.windows(2).any(|pair| pair[0].is_lowercase() && pair[1].is_uppercase());
    let ends_in_capitals = written.iter().skip(1).any(|letter| letter.is_lowercase()) && written.iter().rev().take(SECOND_MIN_LETTERS).all(|letter| letter.is_uppercase());
    let before = words_of(before);
    let after_english = script_of(original) == "ru" && before.last().is_some_and(|word| script_of(word) == "en");
    let written_small = (capital(original) || capital(alternative) || signed) && !capital_inside;
    ends_in_capitals || (written_small && (!in_capitals || after_english || (before.is_empty() && !literal_tail.is_empty())))
}

fn letters_of(text: &str) -> usize {
    text.chars().filter(|&character| ucd::isalpha(character)).count()
}

/// The script of a word as written, its capitals too: `script` reads small letters alone.
fn script_of(word: &str) -> &'static str {
    script(&pystr::casefold(word))
}

/// Whether a word is one the head looks at: two letters or more in one of its readings, and either a word of a sentence
/// (`written_in_a_sentence`) or the first word of a field whose next one is converted (`opens_before_converted`). A converted
/// word asked again (`engine.revert_with_next_word`) is one only as a word of a sentence: in small letters it is as a rule a
/// term inside a Russian sentence, and the second look took a hundred of those back that the rest of the model had right.
///
/// A token in the brackets of code is none (`in_code_brackets`), nor is a word said twice (`said_twice`). A word with a
/// digit is none: the heads of letters and digits answer it, and the second look took `LL` of `97LL` back. Nor is a word with
/// `@`, the quotation mark of the other layout, which the prose it is fitted on has no mail address for: `info@` is one.
#[must_use]
pub fn second_question(original: &str, alternative: &str, before: &str, literal_tail: &str, after: &str, after_origin: AfterOrigin, revisit: bool) -> bool {
    !original.chars().any(|character| ucd::isdigit(character) || character == '@')
        && !in_code_brackets(original)
        && !said_twice(original)
        && letters_of(original).max(letters_of(alternative)) >= SECOND_MIN_LETTERS
        && ((!revisit && opens_before_converted(original, before, after, after_origin)) || written_in_a_sentence(original, alternative, before, literal_tail))
}

/// Whether a token stands in the brackets of code, a tag or a placeholder: `<b>`, `{x}`. Its Russian reading has a capital
/// letter at either end (`БиЮ`), which no word has, and the second look took it for a name.
#[must_use]
pub fn in_code_brackets(token: &str) -> bool {
    CODE_BRACKETS.iter().any(|&(opens, closes)| token.strip_prefix(opens).and_then(|rest| rest.strip_suffix(closes)).is_some_and(|inside| !inside.is_empty()))
}

/// Whether a token is one word twice, joined by a hyphen: `Re-re`, the keys of `Ку-ку`, `Ner-ner`, those of `Тук-тук`. No
/// lexicon and no count holds such a token, and the second look took it for a rare name.
fn said_twice(token: &str) -> bool {
    pystr::casefold(token).split_once('-').is_some_and(|(first, second)| !first.is_empty() && first == second)
}

/// How many of the last words before a word are in a script, `SECOND_RUN_CAP` at most.
fn run_of(words: &[&str], wanted: impl Fn(&str) -> bool) -> usize {
    words.iter().rev().take(SECOND_RUN_CAP).take_while(|word| wanted(script_of(word))).count()
}

/// Where a word of the class has its capitals: none, all of it, the first letter, the first two (`ПРивет`, Shift held a letter
/// too long) or more than two before small ones (`АИШю`, the keys of `FBI.`).
fn capitals_of(text: &str) -> &'static str {
    let capitals: Vec<bool> = text.chars().filter(|&character| ucd::isalpha(character)).map(char::is_uppercase).collect();
    match capitals.iter().filter(|&&capital| capital).count() {
        0 => "none",
        count if count == capitals.len() && count > 1 => "all",
        1 => "first",
        2 => "two",
        _ => "inside",
    }
}

/// The coarse facts of the word, each with its name: the run of words before it in the script of the typed reading and in
/// another, which readings the lexicons know, where its capitals are, its number of letters, by how much its letters read better in one
/// layout, how often each reading occurs, what its signs are, the boundary, the word after it and whether the engine asks
/// again.
fn facts(item: &ContextEvidence, direction: &str, tables: &TermTables) -> Vec<String> {
    let typed = if direction == "0" { "en" } else { "ru" };
    let before = words_of(&item.field.before);
    let letters = item.original.chars().filter(|&character| ucd::isalpha(character)).count();
    let other = item.alternative.chars().filter(|&character| ucd::isalpha(character)).count();
    let ortho = item.ortho_typed_mean.zip(item.ortho_other_mean).map_or_else(|| "na".to_owned(), |(typed, other)| band(typed - other, 1.0, SECOND_ORTHO_BANDS).to_string());
    let (own, opposite) = if direction == "0" { ("english", "russian") } else { ("russian", "english") };
    let sign = match other.cmp(&letters) {
        _ if !item.literal_tail.is_empty() => "after",
        std::cmp::Ordering::Less => "typed",
        std::cmp::Ordering::Equal => "none",
        std::cmp::Ordering::Greater => "read",
    };
    vec![
        format!("run:{}:{}", run_of(&before, |script| script == typed), run_of(&before, |script| script != typed && script != NO_SCRIPT)),
        format!("known:{}{}", flag(item.source_known), flag(item.target_known)),
        format!("capitals:{}", capitals_of(&item.original)),
        format!("letters:{}", letters.min(SECOND_LETTERS_CAP)),
        format!("ortho:{ortho}"),
        format!("count:{}:{}", own_bucket(item, &item.original, own, tables), own_bucket(item, &item.alternative, opposite, tables)),
        format!("sign:{sign}"),
        format!("trigger:{}", item.trigger),
        format!("next:{}:{}", item.after_origin.as_str(), words_of(&item.field.after).first().map_or("none", |word| script_of(word))),
        format!("again:{}", flag(item.revisit)),
    ]
}

/// The head's evidence, `features` those of the rest of the model and `lean` how far it leans to the other reading: every
/// one of the features under the head's prefix; the lean, in bands and as a measure; each fact, beside the lean in wider
/// bands and beside each other fact; and four sets of facts together, the last of which tells the first word of a field with
/// nothing after it, whose two readings are both words: it waits for the next word (`Ешь`, the keys of `Tim`).
pub(super) fn second_evidence(item: &ContextEvidence, features: &FeatureArena, tables: &TermTables, lean: f64) -> Checked<Pairs> {
    let direction = reachable_direction(item)?;
    let facts = facts(item, direction, tables);
    let wide = band(lean, SECOND_LEAN_WIDE_BAND_WIDTH, SECOND_LEAN_WIDE_BANDS);
    let mut names = vec!["bias".to_owned(), format!("lean:{}", band(lean, 1.0, SECOND_LEAN_BANDS))];
    for (index, fact) in facts.iter().enumerate() {
        names.push(fact.clone());
        names.push(format!("{fact}:lean:{wide}"));
        names.extend(facts.iter().skip(index + 1).map(|other| format!("{fact}:{other}")));
    }
    let together = |places: &[usize]| places.iter().map(|&place| facts[place].as_str()).collect::<Vec<_>>().join(":");
    names.extend([together(&[0, 1, 2, 3]), together(&[0, 5, 4]), together(&[1, 4, 2, 6]), together(&[0, 1, 6, 7, 8])]);
    let mut pairs: Pairs = names.iter().map(|name| (format!("{SECOND_FEATURE_PREFIX}~{name}:direction:{direction}"), 1.0)).collect();
    let bound = SECOND_LEAN_BANDS.to::<f64>();
    pairs.push((format!("{SECOND_FEATURE_PREFIX}~measure:lean:direction:{direction}"), lean.clamp(-bound, bound) / SECOND_LEAN_UNIT));
    pairs.extend(features.iter().map(|(name, value)| (format!("{SECOND_FEATURE_PREFIX}{name}"), value)));
    Ok(pairs)
}
