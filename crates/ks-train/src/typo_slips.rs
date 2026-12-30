//! Which of the forms the counted lists hold are slips of another word.
//!
//! A list of everything subtitles or forums write holds their slips too: `сегдня` and `вобще` stand there beside `сегодня`
//! and `вообще`, and a word a list holds is left as typed. Half of the real slips with a letter left out were left for that
//! reason alone. A slip is told from a word by how often it is written beside its likeliest word one slip away: a few times
//! in a thousand of the word meant at most, in every collection of texts alike, and with a capital no more often. A word of
//! its own is written as often as it is needed, somewhere at least. A form a dictionary knows is a word whatever its counts.
use ks_cast::To as _;
use ks_context::constants::TYPO_RUSSIAN_LOCALE;
use ks_context::typo_correction::{Edit, Operation, TypoPolicy, edits, keyboard_neighbours, locale_keys, plain_spelling};
use std::collections::{HashMap, HashSet};

/// How many times a slip may be written for each time its word is, by kind. The misspellings people do not see are the most
/// frequent of all: one letter of two alike and a soft or hard sign left out (`програма`, `можеш`). Another letter left out
/// comes next, then two swapped, then a letter typed in excess or for the one beside it. Above these shares stood words of
/// their own on the development texts: `срочка`, `заява`, `темка`, `закодить`.
const ALIKE_OR_SIGN_SHARE: f64 = 1e-2;
const LETTER_LEFT_OUT_SHARE: f64 = 2e-3;
const LETTERS_SWAPPED_SHARE: f64 = 1e-3;
const OTHER_LETTER_SHARE: f64 = 3e-4;
/// Letters no one hears: `ь` and `ъ`.
const SIGNS: [char; 2] = ['ь', 'ъ'];
/// How many times the share of capitals of its word a slip may have: in careless texts more words begin with a capital,
/// and a name is written with one almost always (`айти`, `мотря`).
const CAPITALS_RATIO: f64 = 5.0;
/// Two words typed together are no slip of one of them (`вконце` is not `конце` with a letter in excess): the two apart, with
/// the space left out as a letter is, must be this many times less likely than the slip.
const TOGETHER_RATIO: f64 = 10.0;
/// The words of a form apart were counted in one of the parts the forms were counted in, of this many.
const PARTS_COUNTED: f64 = 3.0;
/// Standard deviations a small count may stand above the one expected.
const SPREAD_DEVIATIONS: f64 = 2.0;

/// How many documents write a form in small letters, and how many with a capital inside a sentence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Documents {
    pub(crate) small: i64,
    pub(crate) capital: i64,
}

impl Documents {
    pub(crate) fn all(self) -> i64 {
        self.small + self.capital
    }
}

/// The likeliest word one slip away from a form, by the documents that write it, and the likeliest slip.
struct Neighbour {
    word: String,
    slip: Edit,
    documents: Documents,
}

/// What the forms of Russian are judged by.
pub(crate) struct Usage<'a> {
    dictionary: &'a HashSet<String>,
    /// By the plain spelling, `е` for `ё`: the counts of both spellings together.
    documents: HashMap<String, Documents>,
    /// Smaller collections, each of another kind of text: the same shares hold there, or the form is a word of that kind of text.
    collections: Vec<HashMap<String, i64>>,
    /// Documents that write apart the two words a form is made of (`PARTS_COUNTED`).
    together: &'a HashMap<String, i64>,
    near: HashMap<char, String>,
    letters: String,
    policy: TypoPolicy,
}

fn by_plain_spelling<'a, V: Copy + Default + 'a>(forms: impl Iterator<Item = (&'a String, V)>, add: impl Fn(V, V) -> V) -> HashMap<String, V> {
    let mut together = HashMap::new();
    for (form, value) in forms {
        let entry: &mut V = together.entry(plain_spelling(form)).or_default();
        *entry = add(*entry, value);
    }
    together
}

/// Whether a count is no more than chance makes of the one expected.
fn no_more_than(count: i64, expected: f64) -> bool {
    count.to::<f64>() <= 1.0 + expected + SPREAD_DEVIATIONS * expected.sqrt()
}

/// How often the slip may be written for its word.
fn share(word: &str, slip: &Edit) -> f64 {
    match slip.operation {
        Operation::Insertion => {
            let letters: Vec<char> = word.chars().collect();
            let place = slip.position;
            let alike = letters.get(place + 1) == letters.get(place) || (place > 0 && letters.get(place - 1) == letters.get(place));
            if alike || letters.get(place).is_some_and(|letter| SIGNS.contains(letter)) { ALIKE_OR_SIGN_SHARE } else { LETTER_LEFT_OUT_SHARE }
        }
        Operation::Transposition => LETTERS_SWAPPED_SHARE,
        Operation::Deletion | Operation::Substitution => OTHER_LETTER_SHARE,
    }
}

impl<'a> Usage<'a> {
    pub(crate) fn new(
        dictionary: &'a HashSet<String>, documents: &HashMap<String, Documents>, collections: &[&HashMap<String, i64>], together: &'a HashMap<String, i64>,
    ) -> Result<Usage<'a>, String> {
        let letters = crate::typo_frequency::alphabet(TYPO_RUSSIAN_LOCALE).chars().filter(|letter| *letter != 'ё').collect();
        let near = keyboard_neighbours(locale_keys(TYPO_RUSSIAN_LOCALE).unwrap_or_default()).map_err(|error| error.message)?;
        let documents = by_plain_spelling(documents.iter().map(|(form, documents)| (form, *documents)), |one, other| Documents { small: one.small + other.small, capital: one.capital + other.capital });
        let collections = collections.iter().map(|counts| by_plain_spelling(counts.iter().map(|(form, count)| (form, *count)), |one, other| one + other)).collect();
        Ok(Usage { dictionary, documents, collections, together, near, letters, policy: TypoPolicy::default() })
    }

    /// The channel's probability of one slip.
    fn chance(&self, slip: &Edit) -> f64 {
        self.policy.log_probabilities.iter().find(|entry| entry.0 == slip.operation).map_or(0.0, |entry| entry.1.exp())
    }

    fn neighbour(&self, plain: &str) -> Option<Neighbour> {
        let mut found: HashMap<String, (f64, Edit)> = HashMap::new();
        for slip in edits(plain, &self.letters, &self.near) {
            let word = slip.apply(plain);
            let documents = self.documents.get(&word).map_or(0, |documents| documents.small);
            if documents > 0 && word != plain {
                let entry = found.entry(word).or_insert((0.0, slip));
                entry.0 += self.chance(&slip) * documents.to::<f64>();
                if self.chance(&slip) > self.chance(&entry.1) {
                    entry.1 = slip;
                }
            }
        }
        let (word, (_, slip)) = found.into_iter().max_by(|one, other| one.1.0.total_cmp(&other.1.0).then_with(|| other.0.cmp(&one.0)))?;
        let documents = self.documents[&word];
        Some(Neighbour { word, slip, documents })
    }

    /// Whether a form is a slip of the likeliest word one slip away.
    pub(crate) fn is_slip(&self, form: &str) -> bool {
        let plain = plain_spelling(form);
        if self.dictionary.contains(form) || self.dictionary.contains(&plain) {
            return false;
        }
        let Some(Neighbour { word, slip, documents }) = self.neighbour(&plain) else {
            return false;
        };
        let written = self.documents.get(&plain).copied().unwrap_or_default();
        let share = share(&word, &slip);
        let of_the_word = documents.small.to::<f64>();
        // One document more than was met: a form none writes says nothing beside a word few write.
        let seldom = (written.all() + 1).to::<f64>() <= share * of_the_word;
        let capitals = documents.capital.to::<f64>() / documents.all().to::<f64>();
        let no_name = no_more_than(written.capital, CAPITALS_RATIO * capitals * written.all().to::<f64>());
        let everywhere = self.collections.iter().all(|counts| {
            let count = |form: &str| counts.get(form).copied().unwrap_or(0);
            no_more_than(count(&plain), share * count(&word).to::<f64>())
        });
        let space = Edit { operation: Operation::Insertion, position: 0, letter: None };
        let apart = self.together.get(form).copied().unwrap_or(0).to::<f64>() * PARTS_COUNTED * self.chance(&space);
        seldom && no_name && everywhere && apart * TOGETHER_RATIO < of_the_word * self.chance(&slip)
    }
}

/// The forms `choose` takes, in their order. They are many and each has hundreds of slips to look up, so they are shared out among
/// threads.
pub(crate) fn chosen<'b>(forms: &[&'b String], choose: impl Fn(&str) -> bool + Sync) -> Vec<&'b String> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let choose = &choose;
    std::thread::scope(|scope| {
        let parts: Vec<_> = forms.chunks(forms.len().div_ceil(threads).max(1)).map(|part| scope.spawn(move || part.iter().copied().filter(|form| choose(form)).collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|part| part.join().expect("a form is chosen without a panic")).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(rows: &[(&str, i64)]) -> HashMap<String, i64> {
        rows.iter().map(|(form, count)| ((*form).to_owned(), *count)).collect()
    }

    fn documents(rows: &[(&str, i64, i64)]) -> HashMap<String, Documents> {
        rows.iter().map(|(form, small, capital)| ((*form).to_owned(), Documents { small: *small, capital: *capital })).collect()
    }

    #[test]
    fn a_form_is_a_slip_only_where_every_collection_writes_it_as_seldom_as_one() {
        let dictionary: HashSet<String> = ["копцу", "зелёный"].map(str::to_owned).into();
        let web = documents(&[
            ("сегодня", 500_000, 9000), ("сегдня", 30, 1), ("сёгдня", 1, 0),
            ("программа", 90_000, 900), ("програма", 600, 3), ("прграмма", 600, 0), ("можешь", 60_000, 10), ("можеш", 500, 0),
            ("концу", 80_000, 40), ("зеленые", 9000, 3),
            ("просто", 400_000, 300), ("прсото", 20, 0), ("порсто", 500, 0),
            ("тема", 90_000, 100), ("темка", 700, 4), ("лругой", 9, 0), ("другой", 300_000, 80),
            ("найти", 600_000, 4600), ("айти", 310, 100),
            ("закодить", 1, 0), ("заводить", 9_000, 5),
            ("конце", 200_000, 100), ("вконце", 50, 1),
            ("редкое", 50, 0),
        ]);
        let (subtitles, forum) = (counts(&[("сегодня", 130_000), ("сегдня", 9), ("заводить", 2000), ("закодить", 1)]), counts(&[("заводить", 300), ("закодить", 58), ("сегодня", 2900), ("сегдня", 1)]));
        let together = counts(&[("вконце", 50_000)]);
        let usage = Usage::new(&dictionary, &web, &[&subtitles, &forum], &together).expect("the keys of the layout");
        for (form, slip) in [
            // Thirty documents beside half a million, both spellings of the letter counted.
            ("сегдня", true),
            // A dictionary knows it, in one spelling or the other, whatever stands beside it.
            ("копцу", false),
            ("зеленый", false),
            // One of two letters alike and a sign are left out more often than other letters.
            ("програма", true),
            ("можеш", true),
            ("прграмма", false),
            // Two letters swapped, as seldom as that is met and more often.
            ("прсото", true),
            ("порсто", false),
            // A letter for the one beside it, and one too many: the second is written too often.
            ("лругой", true),
            ("темка", false),
            // With a capital far more often than its word: a name.
            ("айти", false),
            // Seldom enough on the web, but forums write it as a word.
            ("закодить", false),
            // Two words with the space left out are no slip of the second.
            ("вконце", false),
            // Nothing writes it, and the word beside it is too rare to say why; or no word is near it.
            ("редкок", false),
            ("щъыьэ", false),
        ] {
            assert_eq!(usage.is_slip(form), slip, "{form}");
        }
        let forms = ["сегдня".to_owned(), "копцу".to_owned(), "вконце".to_owned(), "прсото".to_owned()];
        assert_eq!(chosen(&forms.iter().collect::<Vec<_>>(), |form| usage.is_slip(form)), ["сегдня", "прсото"]);
        assert!(chosen(&[], |_| true).is_empty());
    }
}
