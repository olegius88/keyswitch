//! The one rule of Russian slips, for words of every length.
//!
//! A form nobody counts is a word not met yet or a slip of the word meant. How likely the slip is a noisy channel says: how often
//! the word is written, times how often a hand makes that very slip, as web pages show it (of those that write a common word, how
//! many write it with a letter left out, with two swapped, with the key beside). How likely a new word is its length says: the more
//! letters, the fewer words happen to lie so near another one. A form with another last letter than the word is more often another
//! form of it, unless no Russian word ends so (`SLIP_NO_ENDING`), and one with another first letter another word. The weights were fitted on changes in texts typed right, read one by
//! one (`SLIP_FLOOR`), and the slip is undone when it outweighs the new word, and its word all the others as near together.
//!
//! The list of words is made by the same rule (`ks-train typo-frequency`): told how many pages write a form, it keeps for a word
//! what they write too often for a slip, and far oftener than the slip itself is expected (`Likeliest::expected`).
use super::{Edit, OPERATIONS, Operation, TypoLexicon, keyboard_neighbours, plain_letter};
use crate::constants::{
    SLIP_ALIKE_LOG_PROBABILITY, SLIP_BESIDE_LOG_PROBABILITY, SLIP_DOUBLE_LEFT_OUT_LOG_PROBABILITY, SLIP_EXCESS_BESIDE_LOG_PROBABILITY, SLIP_EXCESS_DOUBLE_LOG_PROBABILITY,
    SLIP_EXCESS_LOG_PROBABILITY, SLIP_FIRST_LETTER_COST, SLIP_LAST_LETTER_COST, SLIP_LEFT_OUT_LOG_PROBABILITY, SLIP_LETTER_WEIGHT, SLIP_NO_ENDING, SLIP_OTHER_LOG_PROBABILITY, SLIP_SECOND_GAIN,
    SLIP_SIGN_LEFT_OUT_LOG_PROBABILITY, SLIP_SWAPPED_LOG_PROBABILITY, SLIP_TWO_MIN_LETTERS, TYPO_ALIKE_LETTERS, TYPO_COUNT_LOG_SCALE, TYPO_MAX_SLIPS, TYPO_SIGNS,
};
use ks_cast::To as _;
use ks_text::layouts::RU_KEYS;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The keys beside each key of the Russian layout.
static BESIDE: LazyLock<HashMap<char, String>> = LazyLock::new(|| keyboard_neighbours(RU_KEYS).unwrap_or_default());

/// The word a form is likeliest a slip of.
#[derive(Clone, Debug, PartialEq)]
pub struct Likeliest {
    pub word: String,
    /// Its stored weight.
    pub weight: i64,
    /// The slips that made the form of it, in the order of their places in the form.
    pub slips: Vec<Edit>,
    /// By how much the slip outweighs a new word: what it must be for the word to be put right is `SLIP_FLOOR`.
    pub score: f64,
    /// The natural logarithm of how many pages are expected to write the word with this very slip.
    pub expected: f64,
    /// The natural logarithm of how many times likelier the word is than all the others near the form together, infinite when
    /// there are none.
    pub margin: f64,
    /// The form is the word with a letter more before it or after it: it may be one of the word beside, whose space was typed too soon
    /// or too late (`TypoCorrector::judge_shifted_space`).
    pub beside: bool,
    /// The key of that letter lies beside the one pressed next to it, so the finger brushed it far likelier.
    pub brushed: bool,
    /// How many words lie near the form.
    pub candidates: usize,
}

impl Likeliest {
    /// Whether a letter more before the word or after it is as often one of the word beside: nothing is undone in this word alone then.
    #[must_use]
    pub fn of_the_next_word(&self) -> bool {
        self.beside && !self.brushed
    }
}

/// The slips between a typed form and a word, and the logarithm of the chance that a hand makes them.
struct Way {
    slips: Vec<Edit>,
    chance: f64,
}

struct Ways<'a> {
    typed: &'a [char],
    meant: &'a [char],
}

fn beside(one: char, other: char) -> bool {
    BESIDE.get(&one).is_some_and(|near| near.contains(other))
}

fn alike(one: char, other: char) -> bool {
    TYPO_ALIKE_LETTERS.iter().any(|&pair| pair == (one, other) || pair == (other, one))
}

/// The letter in excess before the word or after it, if one of the slips is such and no other letter twice, and the letter next to it
/// (`Likeliest::beside`).
fn of_the_word_beside(typed: &[char], slips: &[Edit]) -> Option<(char, char)> {
    let ends = [typed.get(..2), typed.len().checked_sub(2).and_then(|place| typed.get(place..))];
    let places = [0, typed.len().saturating_sub(1)];
    let in_excess = |place: usize| slips.iter().any(|slip| slip.operation == Operation::Deletion && slip.position == place);
    places.into_iter().zip(ends).filter(|&(place, _)| in_excess(place)).find_map(|(_, end)| end.map(|end| (end[0], end[1])).filter(|(one, other)| one != other))
}

impl Ways<'_> {
    /// The likeliest way by `left` slips or fewer from place `at` of the typed form and place `of` of the word on.
    ///
    /// Letters that agree are never better taken for a slip, so the first slip is where the two first differ.
    fn way(&self, at: usize, of: usize, left: usize) -> Option<Way> {
        let same = self.typed[at..].iter().zip(&self.meant[of..]).take_while(|(typed, meant)| typed == meant).count();
        let (at, of) = (at + same, of + same);
        if at == self.typed.len() && of == self.meant.len() {
            return Some(Way { slips: Vec::new(), chance: 0.0 });
        }
        let left = left.checked_sub(1)?;
        let ways = OPERATIONS.into_iter().filter_map(|operation| {
            let (slip, chance) = self.slip(operation, at, of)?;
            let (typed, meant) = operation.letters();
            let mut rest = self.way(at + typed, of + meant, left)?;
            rest.chance += chance + if rest.slips.is_empty() { 0.0 } else { SLIP_SECOND_GAIN };
            rest.slips.insert(0, slip);
            Some(rest)
        });
        ways.max_by(|one, other| one.chance.total_cmp(&other.chance))
    }

    /// One slip of a kind where the two differ, if it can be one, and the logarithm of its chance.
    fn slip(&self, operation: Operation, at: usize, of: usize) -> Option<(Edit, f64)> {
        let (typed, meant) = (self.typed.get(at).copied(), self.meant.get(of).copied());
        let around = |letters: &[char], place: usize| [place.checked_sub(1), Some(place + 1)].map(|near| near.and_then(|near| letters.get(near).copied()));
        let (letter, chance) = match operation {
            Operation::Transposition => {
                let swapped = typed == self.meant.get(of + 1).copied() && meant == self.typed.get(at + 1).copied();
                (None, swapped.then_some(SLIP_SWAPPED_LOG_PROBABILITY)?)
            }
            Operation::Insertion => {
                let meant = meant?;
                let doubled = around(self.meant, of).contains(&Some(meant));
                let left_out = if TYPO_SIGNS.contains(&meant) { SLIP_SIGN_LEFT_OUT_LOG_PROBABILITY } else { SLIP_LEFT_OUT_LOG_PROBABILITY };
                (Some(meant), if doubled { SLIP_DOUBLE_LEFT_OUT_LOG_PROBABILITY } else { left_out })
            }
            Operation::Deletion => {
                let typed = typed?;
                let near = around(self.typed, at);
                let brushed = near.iter().flatten().any(|&key| beside(key, typed));
                let in_excess = if brushed { SLIP_EXCESS_BESIDE_LOG_PROBABILITY } else { SLIP_EXCESS_LOG_PROBABILITY };
                (None, if near.contains(&Some(typed)) { SLIP_EXCESS_DOUBLE_LOG_PROBABILITY } else { in_excess })
            }
            Operation::Substitution => {
                let (typed, meant) = (typed?, meant?);
                let by_hand = if beside(typed, meant) { SLIP_BESIDE_LOG_PROBABILITY } else { SLIP_OTHER_LOG_PROBABILITY };
                (Some(meant), if alike(typed, meant) { SLIP_ALIKE_LOG_PROBABILITY } else { by_hand })
            }
        };
        Some((Edit { operation, position: at, letter }, chance))
    }
}

impl TypoLexicon {
    /// The stored word a form in plain spelling (`е` for `ё`) is likeliest a slip of, whatever the chance; None where no word
    /// lies within the slips looked for, or the form has a letter of no Russian word.
    #[must_use]
    pub fn likeliest(&self, plain: &str) -> Option<Likeliest> {
        let typed: Vec<char> = plain.chars().collect();
        let slips = if typed.len() < SLIP_TWO_MIN_LETTERS { 1 } else { TYPO_MAX_SLIPS };
        let letters: Vec<char> = self.alphabet.chars().collect();
        let mut found: Vec<Likeliest> = Vec::new();
        for near in self.near(self.coded(plain)?.as_slice(), slips) {
            let meant: Vec<char> = near.form.iter().map(|&code| plain_letter(letters[usize::from(code) - 1])).collect();
            let Some(way) = (Ways { typed: &typed, meant: &meant }).way(0, 0, slips).filter(|way| !way.slips.is_empty()) else {
                continue;
            };
            let weight = self.weights.get(near.place);
            let score = weight.to::<f64>() / TYPO_COUNT_LOG_SCALE.to::<f64>() + way.chance;
            found.push(Likeliest { word: meant.iter().collect(), weight, slips: way.slips, score, expected: score, margin: f64::INFINITY, beside: false, brushed: false, candidates: 0 });
        }
        let candidates = found.len();
        let best = (0..candidates).max_by(|&one, &other| found[one].score.total_cmp(&found[other].score))?;
        let mut likeliest = found.swap_remove(best);
        let others: f64 = found.iter().map(|other| (other.score - likeliest.score).exp()).sum();
        let ends = |word: &str| (word.chars().next(), word.trim_end_matches(TYPO_SIGNS).chars().next_back());
        let ((first, last), (first_meant, last_meant)) = (ends(plain), ends(&likeliest.word));
        let another_form = last != last_meant && last.is_some_and(|last| !SLIP_NO_ENDING.contains(&last));
        let costs = [(first != first_meant, SLIP_FIRST_LETTER_COST), (another_form, SLIP_LAST_LETTER_COST)];
        likeliest.score += SLIP_LETTER_WEIGHT * typed.len().to::<f64>() - costs.iter().filter(|(differs, _)| *differs).map(|(_, cost)| cost).sum::<f64>();
        let next = of_the_word_beside(&typed, &likeliest.slips);
        Some(Likeliest { margin: -others.ln(), beside: next.is_some(), brushed: next.is_some_and(|(one, other)| beside(one, other)), candidates, ..likeliest })
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::super::tests::list_of;
    use super::*;

    /// A list whose words weigh as those `count` pages write.
    fn list(words: &[(&str, f64)]) -> TypoLexicon {
        list_of(&words.iter().map(|&(word, count)| (word.to_owned(), (count.ln() * TYPO_COUNT_LOG_SCALE.to::<f64>()).round().to::<u8>())).collect::<Vec<_>>())
    }

    fn chars(word: &str) -> Vec<char> {
        word.chars().collect()
    }

    /// The slips between a typed form and a word, each by its kind, place and letter, and the logarithm of their chance.
    fn way(typed: &str, meant: &str, left: usize) -> Option<(Vec<(Operation, usize, Option<char>)>, f64)> {
        let (typed, meant) = (chars(typed), chars(meant));
        let way = Ways { typed: &typed, meant: &meant }.way(0, 0, left)?;
        Some((way.slips.iter().map(|slip| (slip.operation, slip.position, slip.letter)).collect(), way.chance))
    }

    #[test]
    fn every_kind_of_slip_has_its_chance() {
        use Operation::{Deletion, Insertion, Substitution, Transposition};
        for (typed, meant, slip, chance) in [
            ("рабтоа", "работа", (Transposition, 3, None), SLIP_SWAPPED_LOG_PROBABILITY),
            ("рабта", "работа", (Insertion, 3, Some('о')), SLIP_LEFT_OUT_LOG_PROBABILITY),
            ("програма", "программа", (Insertion, 7, Some('м')), SLIP_DOUBLE_LEFT_OUT_LOG_PROBABILITY),
            ("толко", "только", (Insertion, 3, Some('ь')), SLIP_SIGN_LEFT_OUT_LOG_PROBABILITY),
            // The key of `ц` lies far from that of `о`, the key of `л` beside it, and `а` sounds like `о`.
            ("дорцга", "дорога", (Substitution, 3, Some('о')), SLIP_OTHER_LOG_PROBABILITY),
            ("дорлга", "дорога", (Substitution, 3, Some('о')), SLIP_BESIDE_LOG_PROBABILITY),
            ("дарога", "дорога", (Substitution, 1, Some('о')), SLIP_ALIKE_LOG_PROBABILITY),
            ("мирный", "мирныи", (Substitution, 5, Some('и')), SLIP_ALIKE_LOG_PROBABILITY),
            ("доррога", "дорога", (Deletion, 3, None), SLIP_EXCESS_DOUBLE_LOG_PROBABILITY),
            ("дорогша", "дорога", (Deletion, 5, None), SLIP_EXCESS_BESIDE_LOG_PROBABILITY),
            ("дорогая", "дорога", (Deletion, 6, None), SLIP_EXCESS_LOG_PROBABILITY),
            ("ддорога", "дорога", (Deletion, 1, None), SLIP_EXCESS_DOUBLE_LOG_PROBABILITY),
        ] {
            assert_eq!(way(typed, meant, 1), Some((vec![slip], chance)), "{typed} {meant}");
        }
        assert_eq!(way("дорога", "дорога", 0), Some((Vec::new(), 0.0)));
        assert_eq!(way("дорга", "дорога", 0), None);
        assert_eq!(way("дорго", "дорога", 1), None, "two letters differ");
        assert_eq!(way("до", "дорога", 2), None);
    }

    #[test]
    fn a_second_slip_is_likelier_than_the_first() {
        let (slips, chance) = way("рабтаа", "работа", 2).expect("two slips");
        assert_eq!(slips.len(), 2);
        assert!((chance - (SLIP_LEFT_OUT_LOG_PROBABILITY + SLIP_EXCESS_DOUBLE_LOG_PROBABILITY + SLIP_SECOND_GAIN)).abs() < 1e-9, "{chance}");
        // Of several ways the likeliest: a sign left out and a letter alike, not two letters typed for others.
        assert_eq!(way("болшы", "больше", 2).expect("two slips").0, [(Operation::Insertion, 3, Some('ь')), (Operation::Substitution, 4, Some('е'))]);
    }

    #[test]
    fn the_likeliest_word_weighs_its_pages_and_its_slip_and_the_form_its_letters_and_ends() {
        let list = list(&[("дорога", 90_000.0), ("дорого", 300.0), ("ворога", 200.0), ("работа", 100_000.0)]);
        let found = list.likeliest("дорга").expect("a word");
        assert_eq!((found.word.as_str(), found.slips.as_slice(), found.candidates), ("дорога", [Edit { operation: Operation::Insertion, position: 3, letter: Some('о') }].as_slice(), 1));
        assert_eq!(found.weight, list.weight("дорога").expect("stored"));
        let score = found.weight.to::<f64>() / TYPO_COUNT_LOG_SCALE.to::<f64>() + SLIP_LEFT_OUT_LOG_PROBABILITY + 5.0 * SLIP_LETTER_WEIGHT;
        assert!((found.score - score).abs() < 1e-9, "{} {score}", found.score);
        assert!((found.expected - (score - 5.0 * SLIP_LETTER_WEIGHT)).abs() < 1e-9, "the pages of the word by the chance of the slip: {}", found.expected);
        assert!(found.margin.is_infinite() && found.margin > 0.0, "no other word lies near");
        // The last letter differs, and `дорого` stands beside.
        let last = list.likeliest("дорогп").expect("a word");
        assert_eq!((last.word.as_str(), last.candidates), ("дорога", 2));
        let oftener = (list.weight("дорога").expect("stored") - list.weight("дорого").expect("stored")).to::<f64>() / TYPO_COUNT_LOG_SCALE.to::<f64>();
        assert!((last.margin - (oftener + SLIP_BESIDE_LOG_PROBABILITY - SLIP_OTHER_LOG_PROBABILITY)).abs() < 1e-9, "{}", last.margin);
        let score = last.weight.to::<f64>() / TYPO_COUNT_LOG_SCALE.to::<f64>() + SLIP_BESIDE_LOG_PROBABILITY + 6.0 * SLIP_LETTER_WEIGHT - SLIP_LAST_LETTER_COST;
        assert!((last.score - score).abs() < 1e-9, "{} {score}", last.score);
        // No word ends with `ц`, so what does is no other form of the word.
        let no_form = list.likeliest("дорогц").expect("a word");
        let score = no_form.weight.to::<f64>() / TYPO_COUNT_LOG_SCALE.to::<f64>() + SLIP_OTHER_LOG_PROBABILITY + 6.0 * SLIP_LETTER_WEIGHT;
        assert!((no_form.score - score).abs() < 1e-9, "{} {score}", no_form.score);
        // A letter before the word or after it may be one of the word beside, but not the same letter twice, and the finger may have brushed it.
        for (typed, beside, brushed) in [
            ("дорогат", true, false), ("идорога", true, false), ("дорогаа", false, false), ("ддорога", false, false), ("дорогша", false, false), ("дорогав", true, true), ("лдорога", true, true),
        ] {
            let found = list.likeliest(typed).expect("a word");
            assert_eq!((found.beside, found.brushed), (beside, brushed), "{typed}");
        }
        assert_eq!(of_the_word_beside(&['и'], &[Edit { operation: Operation::Deletion, position: 0, letter: None }]), None);
        // `ь` left out at the end leaves the last letter one hears.
        let sign = list_of(&[("тетрадь".to_owned(), 80)]).likeliest("тетрад").expect("a word");
        assert!((sign.score - (10.0 + SLIP_SIGN_LEFT_OUT_LOG_PROBABILITY + 6.0 * SLIP_LETTER_WEIGHT)).abs() < 1e-9, "{}", sign.score);
        // The first letter differs.
        let first = list.likeliest("орога").expect("a word");
        let score = first.weight.to::<f64>() / TYPO_COUNT_LOG_SCALE.to::<f64>() + SLIP_LEFT_OUT_LOG_PROBABILITY + 5.0 * SLIP_LETTER_WEIGHT - SLIP_FIRST_LETTER_COST;
        assert!((first.score - score).abs() < 1e-9, "{} {score}", first.score);
        // Two slips are looked for in a word of some length alone; a word that is stored is no slip of itself.
        assert!(list.likeliest("даргоа").is_some());
        assert_eq!(list.likeliest("драга"), None);
        assert_eq!(list.likeliest("работа"), None);
        assert_eq!(list.likeliest("слон"), None);
        assert_eq!(list.likeliest("work"), None);
        assert_eq!(list.likeliest(""), None);
    }
}
