//! The head that takes a conversion back (cycle v121 on). The rest of the model converts now and then a word typed as meant that no table
//! holds, or with a slip in it, and surely: `РВК` became `HDR`, `НГЧ-3` `YUX-3`, `Шу` at the start of a line `Ie`, `чеез` `xttp`. It learned
//! such keys as words typed in the other layout, and nothing after it could object. So it goes with the Russian layout on: of words typed right with
//! the English one it spoils one in fifteen of those, and a head asked about both took back `ты`, typed there far oftener. This head is asked about the words the rest converts alone, reads what
//! speaks for either reading, and leaves the word as typed where it does not confirm the conversion.
use super::latin_keys::around;
use super::{Checked, ContextEvidence, FeatureError, Pairs, TermTables, bucket_of, flag, head_pairs, joined_question, lean_evidence, letters_and_digits, magnitude, measures, nearest_count, short_case, short_counts};
use crate::constants::{SHORT_HEAD_LETTERS, SHORT_HEAD_MAX_LATIN_BUCKET, SIGN_KEY_LETTERS_CAP, TAKE_BACK_FEATURE_PREFIX, SLIP_BACK_COMMONEST, SLIP_BACK_FEATURE_PREFIX, SLIP_BACK_RAREST, TAKE_BACK_MIN_LETTERS, TAKE_BACK_NEAR_ORDERS, TAKE_BACK_WORD_VALUE, UPPER_MAGNITUDE_MAX};
use crate::context_model::{ContextAction, SHORT_AFTER_CYRILLIC, TERM_EDGE_SIGNS};
use ks_cast::To as _;
use ks_text::{pystr, ucd};
use std::collections::BTreeSet;

/// Whether a token the rest of the model converts is one the head is asked about: one typed with the Russian layout on, of two letters or more or of one and a number, no two words asked about
/// together (`и и`), no letters typed inside a word that stood there and no letters and digits alone (`ц4и` for `w4b`), whose head learned both
/// readings of them. Nor is it asked where a conversion only gives a word back as it was typed (`ContextEvidence::returns`): `Ibn`, which an early
/// switch had made `Шит`, is no Russian word meant so. And a conversion that was made is not asked about again beside the next word (`ContextEvidence::revisit`):
/// that is for the rest of the model, as it was before the head. Asked then, it took back what it had let pass: `NBC` before `не` became `ТИС`.
///
/// Of what is typed with the English layout on it is asked about capitals alone, a name or an abbreviation inside Russian text (`ITG`, `F-19`): the rest of the model reads them as Russian words, surely, and the small ones are Russian far oftener.
/// One capital letter alone it is asked about after a word of a Russian sentence (`в здании Конкорса B`), typed just now: after a click or another window
/// (`ContextEvidence::placed`) the layout may be the one left there, and `F` is `А`, which opens the next sentence. Typed with the Russian layout on it is a variable
/// far oftener than an initial (`прошло N` came out `прошло Т`), and not asked about.
///
/// A quotation settles its first word itself (`opens_a_quotation`), and the head is not asked.
#[must_use]
pub fn take_back_question(item: &ContextEvidence) -> bool {
    let letters = item.original.chars().filter(|&character| ucd::isalpha(character)).count();
    // One letter with a number is a name as well (`Щ-213`, `F-19`).
    let name = letters >= TAKE_BACK_MIN_LETTERS || letters == 1 && item.original.contains(ucd::isdigit);
    let one_capital = letters == 1 && !item.placed && pystr::isupper(&item.original) && inside_a_russian_sentence(&item.field.before);
    let of_the_layout = match item.source_group {
        1 => name,
        0 => pystr::isupper(&item.original) && (name || one_capital),
        _ => false,
    };
    of_the_layout && !opens_a_quotation(item) && !item.inside && !item.returns && !item.revisit && !item.original.contains(char::is_whitespace) && !letters_and_digits(pystr::strip_chars(&item.original, TERM_EDGE_SIGNS))
}

/// Whether the first letter of a token is the quote that opens a quotation, typed in the other layout: a quote closes it and none opened it (`команды Эд"` is `команды "l"`,
/// where `"Эд"` is a name).
fn opens_a_quotation(item: &ContextEvidence) -> bool {
    let closed = [&item.original, &item.literal_tail, &item.boundary_text].iter().any(|text| text.contains('"'));
    closed && item.alternative.starts_with('"') && !item.original.starts_with('"') && !item.field.before.ends_with('"')
}

/// Whether the last word before a token is a number, in digits or Roman (`XI-XII `).
fn after_a_number(before: &str) -> bool {
    pystr::split(before).last().is_some_and(|word| word.chars().all(|character| character.is_ascii_digit() || "IVXLCDM-,.".contains(character)))
}

/// Whether the text before a token is a Russian sentence going on: a small Russian letter or a comma, and a space.
fn inside_a_russian_sentence(before: &str) -> bool {
    before.ends_with(char::is_whitespace) && before.trim_end().ends_with(|character: char| character == ',' || character.is_lowercase() && !character.is_ascii())
}

/// Whether an answer of the rest of the model turns a token into the other layout, so that the head is asked (`take_back_question`): a conversion, and a
/// suggestion that comes to one, of a token typed with the English layout on, which the next Russian word settles for the Russian reading, and of one the
/// detector converts (`ContextEvidence::baseline_convert`), which makes a conversion of it (`дудук` came out `leler` of a suggestion at 0.987).
#[must_use]
pub fn turns(answer: ContextAction, item: &ContextEvidence) -> bool {
    answer == ContextAction::Convert || answer == ContextAction::Suggest && (item.source_group == 0 || item.baseline_convert)
}

/// Whether a token is one the head that knows slips is asked about (cycle v126 on), where the answer of all the rest turns it into the other layout: one typed
/// with the Russian layout on, among those the head that takes conversions back is asked about, that lies near a Russian word (`ContextEvidence::slip_weight`).
#[must_use]
pub fn slip_back_question(item: &ContextEvidence) -> bool {
    item.slip_weight.is_some() && take_back_question(item)
}

/// How much oftener a token is written as a slip of a Russian word than its other reading as a word, in steps of the natural logarithm from 1, far
/// rarer, up. `ыто` is `это` or `что` and no text writes `snj`; of `ещз` texts write `top` hundreds of times as often.
fn slip_over(item: &ContextEvidence, tables: &TermTables) -> i64 {
    // No Latin word ends with the sign on the key of `ё`.
    let read = if item.literal_tail.starts_with('ё') { String::new() } else { pystr::casefold(&item.alternative) };
    let latin = tables.term("english").count(&read).max(tables.term("latin").count(&read));
    let over = item.slip_weight.unwrap_or(f64::NEG_INFINITY) - (latin + 1).to::<f64>().ln();
    over.floor().clamp(SLIP_BACK_RAREST, SLIP_BACK_COMMONEST).to::<i64>() - SLIP_BACK_RAREST.to::<i64>() + 1
}

/// Whether a head of the rest of the model has learned both readings of a token, so that its conversion stands whatever this head answers, which learned such
/// tokens among all others and took them for slips: words joined by hyphens (`joined_question`: `пше-ВО` for `git-DJ`), and a short word both languages write,
/// a token of `SHORT_HEAD_LETTERS` letters, not all capitals, that Russian prose holds while English prose or Russian technical text use its other reading above
/// bucket `SHORT_HEAD_MAX_LATIN_BUCKET` (`ин` for `by`, `сс` for `cc`; `Шу` and `ещ` no Russian prose holds). After a number, a Roman one too, it is no such word but
/// a Russian unit or `вв.`, which came out `dd.`. Of a token in capitals the upper-case head has learned them where texts write the other reading in capitals and never
/// the token as typed (`upper_question`): `DEV` for `ВУМ`, `JPY` for `ОЗН`.
pub fn learned_both_ways(item: &ContextEvidence, tables: &TermTables) -> Checked<bool> {
    let held = SHORT_HEAD_LETTERS.contains(&pystr::len(&item.original)) && !after_a_number(&item.field.before) && tables.term("russian").count(&pystr::casefold(&item.original)) > 0;
    if pystr::isupper(&item.original) {
        let table = tables.capitals().map_err(|_| FeatureError("invalid capitals frequency table"))?;
        let (typed, read) = without_shared_signs(&item.original, &item.alternative, &ucd::isalpha);
        let [typed, read] = [typed, read].map(|reading| table.web(&reading).max(table.technical(&reading)));
        return Ok(joins_words(item) || typed == 0 && read > 0);
    }
    Ok(joins_words(item) || held && bucket_of(short_counts(&item.original, &item.alternative, tables)?.1) > SHORT_HEAD_MAX_LATIN_BUCKET)
}

/// Whether a token is words joined by hyphens in its other reading too: `git-DJ`, and `my-app.js` with the full stops of a name of a file. A reading with
/// another sign for a letter (`Gmth-"nmty` for `Пьер-Этьен`, `['-n'-n'` for `хэ-тэ-тэ`) joins no words.
fn joins_words(item: &ContextEvidence) -> bool {
    joined_question(&item.original) && item.original.chars().zip(item.alternative.chars()).all(|(typed, read)| !ucd::isalpha(typed) || ucd::isalpha(read) || read == '.')
}

/// The runs of letters of a reading, in small letters: of `ГТД-1250` the one before its number.
fn runs(reading: &str) -> Vec<String> {
    pystr::casefold(reading).split(|character: char| !ucd::isalpha(character)).filter(|run| !run.is_empty()).map(str::to_owned).collect()
}

/// How often prose and technical text write a run of letters, Russian or Latin.
fn written(run: &str, russian: bool, tables: &TermTables) -> Checked<[u64; 2]> {
    let short = tables.short().map_err(|_| FeatureError("invalid term frequency table"))?;
    let (prose, technical, short) = if russian { ("russian", "cyrillic", short.alphabet("cyrillic")) } else { ("english", "latin", short.alphabet(SHORT_AFTER_CYRILLIC)) };
    Ok([tables.term(prose).count(run), tables.term(technical).count(run).max(short.count(run))])
}

/// Both readings of a token without what stands at its ends and is `kept` in neither: `ОТФ.` and `JNA/` are `ОТФ` and `JNA`. A sign that is a letter in the other
/// reading stays: `,HR` typed for `БРК` is no `HR`, which pages write often.
fn without_shared_signs(typed: &str, read: &str, kept: &dyn Fn(char) -> bool) -> (String, String) {
    let pairs: Vec<(char, char)> = typed.chars().zip(read.chars()).collect();
    let aside = |&&(typed, read): &&(char, char)| !kept(typed) && !kept(read);
    let from = pairs.iter().take_while(aside).count();
    let to = pairs.len() - pairs[from..].iter().rev().take_while(aside).count();
    pairs[from..to].iter().copied().unzip()
}

/// The letters of a token and its pairs of them, from its start to its end: Russian abbreviations are made of the
/// first letters of words (`ГРЧС`, `ЕГРН`), and Latin ones typed with the Russian layout on of others (`КЕЫЗ` for `RTSP`, `ЬЫЫЙД` for `MSSQL`),
/// though no table holds either.
fn spelling(typed: &str) -> Vec<String> {
    let letters: Vec<char> = std::iter::once('^').chain(typed.chars()).chain(['$']).collect();
    let single: BTreeSet<char> = typed.chars().collect();
    let pairs: BTreeSet<String> = letters.windows(2).map(|pair| pair.iter().collect()).collect();
    single.into_iter().map(String::from).chain(pairs).map(|part| format!("spelling:{part}")).collect()
}

/// Capital letters inside a token: none right after a small one; a run of them at its end, as Russian abbreviations have (`КазГМУ`, `УрФО`); or
/// any others, as names of code do and hardly a Russian word (`intlTelInput`, `ЗюЫ` for `P.S`).
fn capitals_inside(typed: &str) -> &'static str {
    let letters: Vec<char> = typed.chars().filter(|&character| ucd::isalpha(character)).collect();
    let inside = letters.windows(2).filter(|pair| pair[0].is_lowercase() && pair[1].is_uppercase()).count();
    let run = letters.iter().rev().take_while(|letter| letter.is_uppercase()).count();
    match inside {
        0 => "none",
        1 if run >= TAKE_BACK_MIN_LETTERS => "end",
        _ => "inside",
    }
}

/// All the head reads, for words in capitals apart from the rest, abbreviations as they are and no slips of common words: how often prose and technical text write the keys as typed, by the run of letters written
/// most, and the other reading, by the one written least; by how many orders the one is commoner; how common a word one letter
/// away from either is (`чеез` is `через` with a slip); the same of a token in capitals as texts
/// spell it so; the case, the letters and the digits of the token, the capitals inside it (`capitals_inside`), and whether a letter of it is a sign in the other reading; its letters and pairs of them (`spelling`); what stands
/// around it (`around`), whether it opens the field and what ended it; the word itself in its case (`СМУ` is a firm, `сму` no word); and how far the rest of the model leans to the other
/// reading (`lean`). Each fact is read alone, beside each other and beside the lean.
pub(super) fn take_back_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    evidence_of(TAKE_BACK_FEATURE_PREFIX, item, tables, lean, None)
}

/// What the head that knows slips reads: the same, and beside each fact of it how much oftener the token is a slip of a Russian word than the other reading
/// a word (`slip_over`).
pub(super) fn slip_back_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    evidence_of(SLIP_BACK_FEATURE_PREFIX, item, tables, lean, Some(slip_over(item, tables)))
}

fn evidence_of(prefix: &str, item: &ContextEvidence, tables: &TermTables, lean: Option<f64>, slip: Option<i64>) -> Checked<Pairs> {
    let (typed, read) = (pystr::strip_chars(&item.original, TERM_EDGE_SIGNS), pystr::strip_chars(&item.alternative, TERM_EDGE_SIGNS));
    let order = |value: u64| magnitude(value, UPPER_MAGNITUDE_MAX);
    let counted = |reading: &str, russian: bool, best: bool| -> Checked<[i64; 2]> {
        let mut orders: Option<[i64; 2]> = None;
        for run in runs(reading) {
            let now = written(&run, russian, tables)?.map(order);
            orders = Some(orders.map_or(now, |kept| std::array::from_fn(|place| if best { kept[place].max(now[place]) } else { kept[place].min(now[place]) })));
        }
        Ok(orders.unwrap_or_default())
    };
    let russian = item.source_group == 1;
    let own = counted(typed, russian, true)?;
    let other = counted(read, !russian, false)?;
    let over = other[0].max(other[1]) - own[0].max(own[1]);
    let capitals = pystr::isupper(typed);
    let table = tables.capitals().map_err(|_| FeatureError("invalid capitals frequency table"))?;
    let whole = without_shared_signs(&item.original, &item.alternative, &|character| ucd::isalpha(character) || ucd::isdigit(character));
    let letters_alone = without_shared_signs(&item.original, &item.alternative, &ucd::isalpha);
    // How many pages of a large collection hold either reading as it is spelled, whole or without its number: `ПВ` 1100 and `GD` 450. Words in small letters
    // it does not count, nor is the letter before a number (`F-19`) looked up alone.
    let documents = [(&whole.0, &letters_alone.0), (&whole.1, &letters_alone.1)].map(|(whole, letters)| {
        order(if pystr::len(letters) >= TAKE_BACK_MIN_LETTERS { table.documents(whole).max(table.documents(letters)) } else { table.documents(whole) })
    });
    let spelled = if capitals {
        let (typed, read) = (pystr::upper(&letters_alone.0), pystr::upper(&letters_alone.1));
        [(table.web(&typed), table.web(&read)), (table.technical(&typed), table.technical(&read))].map(|(typed, read)| (order(typed), order(read)))
    } else {
        [(0, 0); 2]
    };
    let languages = if russian { ["russian", "english"] } else { ["english", "russian"] };
    let near = |reading: &str, language: &str| order(nearest_count(reading, language, tables)).div_euclid(TAKE_BACK_NEAR_ORDERS);
    let signs = item.original.chars().zip(item.alternative.chars()).filter(|&(typed, read)| ucd::isalpha(typed) != ucd::isalpha(read)).count();
    let letters = item.original.chars().filter(|&character| ucd::isalpha(character)).count();
    let mut facts = vec![
        format!("typed:{}:{}", own[0].div_euclid(2), own[1].div_euclid(2)),
        format!("read:{}:{}", other[0].div_euclid(2), other[1].div_euclid(2)),
        format!("over:{over}"),
        format!("near:{}:{}", near(typed, languages[0]), near(read, languages[1])),
        format!("case:{}:{}", short_case(typed), flag(typed.chars().any(ucd::isdigit))),
        format!("capitals:{}", capitals_inside(typed)),
        format!("letters:{}", letters.min(SIGN_KEY_LETTERS_CAP)),
        format!("signs:{}", signs.min(2)),
        format!("documents:{}", documents[0] - documents[1]),
        if capitals { format!("spelled:{}:{}", spelled[0].1 - spelled[0].0, spelled[1].1 - spelled[1].0) } else { "spelled:small".to_owned() },
        format!("ended:{}:{}", item.trigger, flag(item.revisit)),
        format!("opens:{}", flag(item.field.before.trim().is_empty())),
    ];
    facts.extend(slip.map(|slip| format!("slip:{slip}")));
    let case = short_case(typed);
    let (typed, read) = (pystr::casefold(typed), pystr::casefold(read));
    let follows = around(item, [&typed, &read], tables, &mut facts)?;
    let suffix = if !russian { ":latin" } else if capitals { ":capitals" } else { ":small" };
    let steps = [
        ("own prose", own[0]), ("own technical", own[1]), ("other prose", other[0]), ("other technical", other[1]), ("follows", follows),
        ("own web capitals", spelled[0].0), ("other web capitals", spelled[0].1), ("own technical capitals", spelled[1].0), ("other technical capitals", spelled[1].1),
        ("own documents", documents[0]), ("other documents", documents[1]),
    ];
    let mut names = vec!["bias".to_owned()];
    names.extend(spelling(&typed));
    for (name, value) in steps.into_iter().chain(slip.map(|slip| ("slip", slip))) {
        names.extend((1..=value).map(|step| format!("{name}:from:{step}")));
    }
    for (place, fact) in facts.iter().enumerate() {
        names.extend(facts.iter().skip(place + 1).map(|beside| format!("{fact}:{beside}")));
    }
    let mut pairs = lean_evidence(prefix, suffix, lean, &facts.iter().collect::<Vec<_>>())?;
    names.extend(facts);
    pairs.extend(head_pairs(prefix, &names, suffix));
    pairs.push((format!("{prefix}word:{typed}:{case}{suffix}"), TAKE_BACK_WORD_VALUE));
    let measured: Vec<(&str, i64)> = steps.into_iter().filter(|step| step.0 != "follows").chain([("over", over)]).chain(slip.map(|slip| ("slip", slip))).collect();
    pairs.extend(measures(prefix, suffix, &measured, item.score_delta)?);
    Ok(pairs)
}
