//! The head of a word of two or three letters that both languages write (cycle v116 on), typed with the Russian layout on: `МЫ` for `VS`,
//! `учу` for `exe`, `мгу` for `vue`. The head of the keys of a Latin name (`latin_keys`) leaves these out: it is asked where texts write the
//! Latin word ten times as often as Russian text the keys. As that head it speaks last, where nothing before it converted the token, and
//! only converts.
//!
//! The counts of news and prose say little of such a word in a message about code: there `vue` stands 438 times and `мгу` never, `exe` 319
//! times and `учу` 42, `ps` 118 and `зы` 10, while `vs` stands 628 times and `мы` 1 928. What tells them apart is the word itself with what
//! stands around it, and this head reads them so.
use super::latin_keys::{around, edges, latin_keys_question};
use super::{Checked, ContextEvidence, FeatureError, Pairs, TermTables, cyrillic_letter, flag, head_pairs, lean_evidence, magnitude, short_case, short_counts};
use super::lone_keys::{ends_a_word, stems_before};
use crate::constants::{FEW_KEYS_FEATURE_PREFIX, FEW_KEYS_LETTERS, FEW_KEYS_MAX_COMMONER, FEW_KEYS_MIN_LATIN, UPPER_MAGNITUDE_MAX};
use crate::context_model::TERM_EDGE_SIGNS;
use ks_text::pystr;

/// Whether a token typed with the Russian layout on (`group` 1) is two or three letters in either layout, a Latin
/// word texts write at least `FEW_KEYS_MIN_LATIN` times, and outside the class of the head of the keys of a Latin name. A Russian word
/// written more than `FEW_KEYS_MAX_COMMONER` times as often (`вы` and `ds`, `да` and `lf`) is not asked about, nor is a token right after a
/// letter or a closing bracket, which goes on with what stood there. The first word of a field is asked about beside the next one alone
/// (`after`): at its own space the heads that know such words say whether it waits.
pub fn few_keys_question(original: &str, alternative: &str, group: i64, [before, after]: [&str; 2], tables: &TermTables) -> Checked<bool> {
    let typed = pystr::strip_chars(original, TERM_EDGE_SIGNS);
    let core = edges(alternative).1;
    if group != 1
        || !FEW_KEYS_LETTERS.contains(&typed.chars().count())
        || core.chars().count() != typed.chars().count()
        || !typed.chars().all(cyrillic_letter)
        || !core.chars().all(|character| character.is_ascii_alphabetic())
        || before.trim().is_empty() && after.trim().is_empty()
        || before.ends_with(|character: char| character.is_alphanumeric() || matches!(character, ')' | ']' | '}'))
    {
        return Ok(false);
    }
    let (russian, latin) = short_counts(typed, core, tables)?;
    Ok(latin >= FEW_KEYS_MIN_LATIN && russian <= latin * FEW_KEYS_MAX_COMMONER && !latin_keys_question(original, alternative, group, before, tables))
}

/// By how many orders texts spell the Latin reading of a token in capitals oftener than the Russian one, technical text and the web apart: `VS`
/// 3 141 and 61 times, `МЫ` 9 and 116; `ФС` 269 and 177, `AC` 39 and 106.
fn spelled_in_capitals(typed: &str, folded: &str, capitals: bool, tables: &TermTables) -> Checked<String> {
    if !capitals {
        return Ok("spelled:small".to_owned());
    }
    let table = tables.capitals().map_err(|_| FeatureError("invalid capitals frequency table"))?;
    let (russian, latin) = (typed.to_uppercase(), folded.to_uppercase());
    let over = |count: &dyn Fn(&str) -> u64| magnitude(count(&latin), UPPER_MAGNITUDE_MAX) - magnitude(count(&russian), UPPER_MAGNITUDE_MAX);
    Ok(format!("spelled:{}:{}", over(&|word| table.technical(word)), over(&|word| table.web(word))))
}

/// Whether the word beside the token is a Russian one of two letters or more in capitals too (`НО МЫ ПРАВДА`): then the token's own say nothing
/// of a Latin name.
fn among_capitals(before: &str, after: &str) -> bool {
    let beside = [pystr::split(before).last().copied(), pystr::split(after).first().copied()];
    beside.into_iter().flatten().map(|word| pystr::strip_chars(word, TERM_EDGE_SIGNS)).any(|word| word.chars().count() > 1 && word.chars().all(cyrillic_letter) && pystr::isupper(word))
}

/// All the head reads: the word itself, its case and the signs around it; how often texts write either reading and by how many orders the
/// one is commoner, in capitals too (`spelled_in_capitals`), and whether the words beside it are in capitals (`among_capitals`); whether it ends a word torn by a space (`ends_a_word`); what stands around the
/// token (`around`); and how far what was answered before leans to the Latin reading (`lean`). Each fact is read alone, beside each other
/// and beside the lean; the words around by themselves and beside the word, and what the text is about (`stems_before`) by itself.
pub(super) fn few_keys_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let typed = pystr::casefold(pystr::strip_chars(&item.original, TERM_EDGE_SIGNS));
    let (opening, core, closing) = edges(&item.alternative);
    let folded = pystr::casefold(core);
    let (russian, latin) = short_counts(&typed, core, tables)?;
    let order = |value: u64| magnitude(value, UPPER_MAGNITUDE_MAX);
    let mut facts = vec![
        format!("name:{folded}"),
        format!("case:{}", short_case(core)),
        format!("signs:{opening}:{closing}"),
        format!("russian:{}", order(russian)),
        format!("latin:{}", order(latin)),
        format!("over:{}", order(latin) - order(russian)),
        spelled_in_capitals(&typed, &folded, pystr::isupper(core), tables)?,
        format!("loud:{}", flag(among_capitals(&item.field.before, &item.field.after))),
        format!("ends:{}", flag(ends_a_word(&item.field.before, &typed, tables))),
    ];
    around(item, [&typed, &folded], tables, &mut facts)?;
    let word = pystr::casefold(pystr::strip_chars(pystr::split(&item.field.before).last().copied().unwrap_or_default(), TERM_EDGE_SIGNS));
    let next = pystr::casefold(super::first_word(&item.field.after));
    let mut names = vec!["bias".to_owned(), format!("word:{word}"), format!("next:{next}"), format!("name:{folded}:word:{word}"), format!("name:{folded}:next:{next}")];
    names.extend(stems_before(&item.field.before).iter().map(|stem| format!("stem:{stem}")));
    for (place, fact) in facts.iter().enumerate() {
        names.extend(facts.iter().skip(place + 1).map(|other| format!("{fact}:{other}")));
    }
    let mut pairs = lean_evidence(FEW_KEYS_FEATURE_PREFIX, "", lean, &facts.iter().collect::<Vec<_>>())?;
    names.extend(facts);
    pairs.extend(head_pairs(FEW_KEYS_FEATURE_PREFIX, &names, ""));
    Ok(pairs)
}
