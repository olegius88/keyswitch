//! Which of the forms the counted lists hold are slips of another word.
//!
//! A list of everything subtitles or forums write holds their slips too: `сегдня` and `вобще` stand there beside `сегодня`
//! and `вообще`, and a word a list holds is left as typed. A slip is told from a word by the rule the program puts words right
//! by (`ks_context::typo_correction`), told besides how often the form itself is written: a form is a slip when the rule would
//! put it right all the same, or when no more texts write it than the slip alone explains. A form a dictionary knows is a word
//! whatever its counts.
use ks_cast::To as _;
use ks_context::constants::{
    SLIP_DOUBLE_LEFT_OUT_LOG_PROBABILITY, SLIP_FLOOR, SLIP_LEFT_OUT_LOG_PROBABILITY, SLIP_LETTER_WEIGHT, SLIP_MIN_LETTERS, SLIP_RATIO, SLIP_SIGN_LEFT_OUT_LOG_PROBABILITY, TYPO_SIGNS,
};
use ks_context::typo_correction::{Edit, Likeliest, Operation, TypoLexicon, plain_spelling};
use std::collections::{HashMap, HashSet};

/// The words are weighed as if each collection had as many of them as the pages: 1.57 thousand million counts of pages, 151.5 million
/// words of subtitles, 34.5 million of the forum.
const SUBTITLE_PAGES: f64 = 10.0;
const FORUM_PAGES: f64 = 44.0;
/// How many texts that write a form in small letters one that writes it with a capital stands for: slips have them seldom, and
/// names almost always.
const CAPITAL_TEXTS: f64 = 3.0;
/// The fewest texts that make a word of a form no dictionary holds, one that others may be slips of.
const WORD_MIN_TEXTS: f64 = 10.0;
/// The fewest pages of a word a slip may be undone into, whatever its length.
const MEANT_MIN_PAGES: f64 = 100.0;
/// How many times as many texts as are expected to hold a slip (`Likeliest::expected`) may write a form that is one: the commonest
/// words are misspelt often. Forms of four letters lie nearer one another, so of them a letter left out alone is told so and with
/// fewer texts, and shorter ones are written as abbreviations and in the talk of chats: of them the rule alone is asked.
const EXPECTED_TEXTS: f64 = 3.0;
const EXPECTED_TEXTS_OF_SHORT: f64 = 1.5;
const EXPECTED_SHORT_LETTERS: usize = 4;

/// The numbers a word is told from a slip by, for the receipt.
#[derive(serde::Serialize)]
pub(crate) struct Numbers {
    subtitle_pages: f64,
    forum_pages: f64,
    capital_texts: f64,
    word_min_texts: f64,
    meant_min_pages: f64,
    expected_texts: f64,
    expected_texts_of_short: f64,
    floor: f64,
    ratio: f64,
}

pub(crate) const SLIPS_TOLD_BY: Numbers = Numbers {
    subtitle_pages: SUBTITLE_PAGES,
    forum_pages: FORUM_PAGES,
    capital_texts: CAPITAL_TEXTS,
    word_min_texts: WORD_MIN_TEXTS,
    meant_min_pages: MEANT_MIN_PAGES,
    expected_texts: EXPECTED_TEXTS,
    expected_texts_of_short: EXPECTED_TEXTS_OF_SHORT,
    floor: SLIP_FLOOR,
    ratio: SLIP_RATIO,
};

/// How often a form is written: by how many pages in small letters, the subtitles and the forum weighed as pages, and in how many
/// texts at all, met there once or a hundred times.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Written {
    pub(crate) pages: f64,
    pub(crate) texts: f64,
}

impl Written {
    /// The logarithm a word weighs by.
    pub(crate) fn weight(self) -> f64 {
        self.pages.ln()
    }

    /// Whether a slip in a word so often written could outweigh a new word, or keep another slip from it. The likeliest slip is a
    /// letter left out, which makes a form a letter shorter than the word.
    fn may_be_meant(self, word: &str) -> bool {
        let letters: Vec<char> = word.chars().collect();
        let likeliest = if letters.windows(2).any(|pair| pair[0] == pair[1]) {
            SLIP_DOUBLE_LEFT_OUT_LOG_PROBABILITY
        } else if letters.iter().any(|letter| TYPO_SIGNS.contains(letter)) {
            SLIP_SIGN_LEFT_OUT_LOG_PROBABILITY
        } else {
            SLIP_LEFT_OUT_LOG_PROBABILITY
        };
        let shorter = letters.len().to::<f64>() - 1.0;
        self.pages >= MEANT_MIN_PAGES && self.weight() + likeliest + SLIP_LETTER_WEIGHT * shorter >= SLIP_FLOOR - SLIP_RATIO.ln()
    }
}

/// How often every form is written in its plain spelling, `е` for `ё`: `pages` gives the documents that write it in small letters
/// and those that write it with a capital, `subtitles` and `forum` how often it stands there.
pub(crate) fn written(pages: &HashMap<String, [i64; 2]>, subtitles: &HashMap<String, i64>, forum: &HashMap<String, i64>) -> HashMap<String, Written> {
    let mut together: HashMap<String, Written> = HashMap::new();
    let mut add = |form: &str, pages: f64, texts: f64| {
        let entry = together.entry(plain_spelling(form)).or_default();
        entry.pages += pages;
        entry.texts += texts;
    };
    for (form, [small, capital]) in pages {
        add(form, small.to::<f64>(), small.to::<f64>() + CAPITAL_TEXTS * capital.to::<f64>());
    }
    for (counts, weight) in [(subtitles, SUBTITLE_PAGES), (forum, FORUM_PAGES)] {
        for (form, count) in counts {
            add(form, weight * count.to::<f64>(), count.to::<f64>());
        }
    }
    together
}

/// Whether a form is a slip of the word found near it, told in how many texts it stands: the slip must outweigh a new word as many
/// times more, or be one slip in a word so common that hardly more texts write it than are expected to. The word with a letter of the
/// one beside it (`надоп отом`) is one as well.
fn is_slip(form: &str, found: &Likeliest, texts: f64) -> bool {
    let written = (texts + 1.0).ln();
    let times = match (form.chars().count(), found.slips.as_slice()) {
        (EXPECTED_SHORT_LETTERS, [Edit { operation: Operation::Insertion, .. }]) => EXPECTED_TEXTS_OF_SHORT,
        (length, [_]) if length > EXPECTED_SHORT_LETTERS => EXPECTED_TEXTS,
        _ => 0.0,
    };
    let expected = found.score >= SLIP_FLOOR && written <= found.expected + times.ln();
    (found.score - written >= SLIP_FLOOR || expected) && (found.beside || found.margin >= SLIP_RATIO.ln())
}

/// Every form that something holds, told a word or a slip, each in its plain spelling.
pub(crate) struct Told {
    /// The words a slip may be undone into, with the logarithm each weighs by.
    pub(crate) meant: Vec<(String, f64)>,
    /// The forms the rule would put right though they are words, or written too often for slips.
    pub(crate) kept: Vec<String>,
    /// The forms no dictionary knows that are slips.
    pub(crate) slips: HashSet<String>,
}

/// Tells the words from the slips. `list` makes a list of the program out of words and their weights.
///
/// A form is taken for a slip of a word some dictionary knows, never of one that is a word only for being written often: the forms of
/// such a word are in no dictionary either, and lie near it.
pub(crate) fn told(dictionary: &HashSet<String>, written: &HashMap<String, Written>, list: impl Fn(&[(String, f64)]) -> Result<TypoLexicon, String>) -> Result<Told, String> {
    let of = |form: &str| written.get(form).copied().unwrap_or_default();
    let meant = |forms: &mut dyn Iterator<Item = &String>| -> Vec<(String, f64)> {
        let mut words: Vec<(String, f64)> = forms.filter(|form| of(form).may_be_meant(form)).map(|form| (form.clone(), of(form).weight())).collect();
        words.sort_by(|one, other| one.0.cmp(&other.0));
        words
    };
    let words = list(&meant(&mut dictionary.iter()))?;
    let judged = |form: &&String| form.chars().count() >= SLIP_MIN_LETTERS;
    let mut others: Vec<&String> = written.keys().filter(judged).filter(|form| !dictionary.contains(*form)).collect();
    others.sort();
    let slips: HashSet<String> = chosen(&others, |form| words.likeliest(form).is_some_and(|found| is_slip(form, &found, of(form).texts))).into_iter().cloned().collect();
    others.retain(|form| !slips.contains(*form));
    let meant = meant(&mut dictionary.iter().chain(others.iter().copied().filter(|form| of(form).texts >= WORD_MIN_TEXTS)));
    let list = list(&meant)?;
    let mut words: Vec<&String> = dictionary.iter().filter(judged).chain(others).collect();
    words.sort();
    let kept = chosen(&words, |form| list.weight(form).is_none() && list.likeliest(form).is_some_and(|found| !found.of_the_next_word() && is_slip(form, &found, 0.0)));
    Ok(Told { kept: kept.into_iter().cloned().collect(), meant, slips })
}

/// The forms `choose` takes, in their order. They are many and each has the words near it to look for, so they are shared out among
/// threads, a few at a time.
pub(crate) fn chosen<'b>(forms: &[&'b String], choose: impl Fn(&str) -> bool + Sync) -> Vec<&'b String> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let parts: Vec<&[&'b String]> = forms.chunks(1 << 10).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let part = || {
        let number = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        parts.get(number).map(|part| (number, part.iter().copied().filter(|form| choose(form)).collect::<Vec<_>>()))
    };
    let mut taken: Vec<(usize, Vec<&'b String>)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(|| std::iter::from_fn(part).collect::<Vec<_>>())).collect();
        threads.into_iter().flat_map(|thread| thread.join().expect("a form is chosen without a panic")).collect()
    });
    taken.sort_by_key(|(number, _)| *number);
    taken.into_iter().flat_map(|(_, part)| part).collect()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::typo_frequency::list_of;

    fn counts(rows: &[(&str, i64)]) -> HashMap<String, i64> {
        rows.iter().map(|(form, count)| ((*form).to_owned(), *count)).collect()
    }

    #[test]
    fn a_form_is_weighed_by_its_pages_and_told_by_the_texts_that_write_it() {
        let pages: HashMap<String, [i64; 2]> = [("зеленый", [90, 2]), ("зелёный", [10, 0])].map(|(form, counts)| (form.to_owned(), counts)).into();
        let written = written(&pages, &counts(&[("зелёный", 3), ("сеттер", 1)]), &counts(&[("сеттер", 5)]));
        assert_eq!(written["зеленый"], Written { pages: 130.0, texts: 109.0 }, "both spellings, and a capital for three texts");
        assert_eq!(written["сеттер"], Written { pages: 230.0, texts: 6.0 });
    }

    #[test]
    fn a_word_is_stored_where_a_slip_in_it_could_outweigh_a_new_word() {
        let may = |word: &str, pages: f64| Written { pages, texts: pages }.may_be_meant(word);
        assert!(may("дорога", 9000.0) && !may("дорога", 400.0));
        // The longer the word, and where a letter of it no one hears may be left out, the fewer pages it takes, down to a hundred.
        assert!(may("переработка", 200.0) && !may("переработка", 50.0));
        assert!(may("группа", 400.0) && may("больше", 400.0));
    }

    #[test]
    fn slips_are_told_from_words_by_how_seldom_they_are_written_beside_them() {
        let dictionary: HashSet<String> = ["сегодня", "концу", "копцу", "можешь", "просто", "тема", "город", "времени", "на"].map(str::to_owned).into();
        let pages: HashMap<String, [i64; 2]> = [
            ("сегодня", [500_000, 9000]), ("сегдня", [30, 1]),
            // A dictionary knows it, whatever stands beside it.
            ("концу", [80_000, 40]), ("копцу", [3, 0]),
            // Written too often for a slip, and a form of a word no slip comes near.
            ("можешь", [60_000, 10]), ("можеш", [900, 0]), ("тема", [90_000, 100]), ("темка", [700, 4]),
            ("просто", [400_000, 300]), ("прсото", [20, 0]),
            // With a capital far more often than a slip has one: a name.
            ("город", [900_000, 300]), ("ород", [40, 90_000]),
            // A word no dictionary knows, and a form of it.
            ("докер", [500_000, 10]), ("докеры", [2, 0]), ("докр", [2, 0]),
            // Words with a letter of the next one, seldom and often.
            ("временир", [3, 0]), ("времени", [900_000, 0]), ("темап", [900, 0]),
            // Of two letters any form may be written.
            ("на", [900_000, 0]), ("нк", [900, 0]),
        ].map(|(form, counts)| (form.to_owned(), counts)).into();
        let told = told(&dictionary, &written(&pages, &counts(&[]), &counts(&[])), list_of).expect("told");
        let mut slips: Vec<&str> = told.slips.iter().map(String::as_str).collect();
        slips.sort_unstable();
        assert_eq!(slips, ["временир", "прсото", "сегдня"]);
        assert_eq!(told.kept, ["докр", "копцу", "можеш", "ород"], "the words the rule would put right, told nothing of them");
        let meant: Vec<&str> = told.meant.iter().map(|(word, _)| word.as_str()).collect();
        assert_eq!(meant, ["времени", "город", "докер", "концу", "можешь", "на", "просто", "сегодня", "тема"]);
    }

    #[test]
    fn a_common_word_is_misspelt_in_many_texts() {
        let dictionary: HashSet<String> = ["книга", "школа", "рука", "врач"].map(str::to_owned).into();
        // Of 900,000 pages 17 are expected to swap two letters, 74 to leave one out.
        let pages = [("книга", 900_000), ("книаг", 40), ("книа", 150), ("школа", 900_000), ("шкоал", 60), ("шкоа", 100), ("рука", 900_000), ("рка", 60), ("врач", 900_000), ("рвач", 20)];
        let pages: HashMap<String, [i64; 2]> = pages.map(|(form, small)| (form.to_owned(), [small, 0])).into();
        let told = told(&dictionary, &written(&pages, &counts(&[]), &counts(&[])), list_of).expect("told");
        let mut slips: Vec<&str> = told.slips.iter().map(String::as_str).collect();
        slips.sort_unstable();
        assert_eq!(slips, ["книаг", "шкоа"], "up to three times as many as expected, one and a half for a letter left out in four, and by the rule alone for the rest");
    }

    #[test]
    fn the_forms_chosen_keep_their_order() {
        let forms: Vec<String> = (0..5000).map(|number| number.to_string()).collect();
        let even = |form: &str| form.parse::<usize>().is_ok_and(|number| number % 2 == 0);
        assert_eq!(chosen(&forms.iter().collect::<Vec<_>>(), even), forms.iter().step_by(2).collect::<Vec<_>>());
        assert!(chosen(&[], |_| true).is_empty());
    }
}
