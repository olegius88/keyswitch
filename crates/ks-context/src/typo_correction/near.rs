//! The words of a counted list within a few slips of a typed one, found in one walk over the list.
//!
//! The forms lie sorted, so those that begin alike lie together, and the walk goes over their beginnings as over a tree. For
//! every beginning it keeps which beginnings of the typed word answer it with no slip, with one and with two, as the bits of a
//! number (Wu and Manber's search with errors; two neighbouring letters swapped are one slip), so a letter more costs a few
//! operations on whole numbers. Where nothing answers any more, every form that begins so is passed over, whole blocks of them
//! by their first forms.
//!
//! Two slips are looked for only in the forms that open with the letter typed first: whoever makes two in a word seldom makes one
//! of them there, and the walk is several times shorter.
use super::{BitReader, TypoLexicon, TYPO_DELTA_BITS, TYPO_DELTA_ESCAPE, TYPO_HEAD_LEN_BITS, TYPO_HEAD_LEN_ESCAPE};
use crate::constants::{TYPO_BLOCK_FORMS, TYPO_JUDGED_MAX_LETTERS, TYPO_MAX_SLIPS};
use ks_cast::To as _;

/// Which beginnings of the typed word, each by its length as the place of a bit, answer a beginning of a form with this many
/// slips or fewer.
type Answers = [u64; TYPO_MAX_SLIPS + 1];

/// A stored form near the typed word: its place in the list and the codes of its letters.
pub(super) struct Near {
    pub(super) place: usize,
    pub(super) form: Vec<u8>,
}

struct Walk<'a> {
    typed: &'a [u8],
    /// The most slips looked for, and the most in the form the walk is at.
    slips: usize,
    allowed: usize,
    /// For the code of every letter, where it stands in the typed word.
    stands: [u64; 1 << u8::BITS],
    /// `answers[n]` is of the first `n` letters of the form.
    answers: Vec<Answers>,
    form: Vec<u8>,
    /// How many letters begin the form that no beginning of the typed word answers: every form that begins so is too far.
    dead: Option<usize>,
}

impl<'a> Walk<'a> {
    fn new(typed: &'a [u8], slips: usize) -> Self {
        let mut stands = [0; 1 << u8::BITS];
        for (place, &letter) in typed.iter().enumerate() {
            stands[usize::from(letter)] |= 1 << place;
        }
        let mut first = [1; TYPO_MAX_SLIPS + 1];
        for slip in 1..first.len() {
            first[slip] = first[slip - 1] | first[slip - 1] << 1;
        }
        Walk { typed, slips, allowed: slips, stands, answers: vec![first], form: Vec::new(), dead: None }
    }

    /// One letter more of the form.
    fn push(&mut self, letter: u8) {
        let depth = self.form.len();
        if depth == 0 {
            self.allowed = if self.typed.first() == Some(&letter) { self.slips } else { self.slips.min(1) };
        }
        let here = self.answers[depth];
        let typed = self.stands[usize::from(letter)];
        let same = |answers: u64| (answers & typed) << 1;
        let mut next = [same(here[0]); TYPO_MAX_SLIPS + 1];
        for slip in 1..=self.slips {
            // The letter typed as it is, another typed for it, none typed, and one more typed after it.
            next[slip] = same(here[slip]) | here[slip - 1] << 1 | here[slip - 1] | next[slip - 1] << 1 | next[slip - 1];
            if let Some(before) = depth.checked_sub(1) {
                // The two letters typed the other way round.
                next[slip] |= (same(self.answers[before][slip - 1]) & self.stands[usize::from(self.form[before])]) << 1;
            }
        }
        self.form.push(letter);
        self.answers.push(next);
        if next[self.allowed] & ((2 << self.typed.len()) - 1) == 0 {
            self.dead = Some(depth + 1);
        }
    }

    /// Goes back to the first `shared` letters of the form; false where they are too far already.
    fn back_to(&mut self, shared: usize) -> bool {
        if self.dead.is_some_and(|dead| shared >= dead) {
            return false;
        }
        self.dead = None;
        self.form.truncate(shared);
        self.answers.truncate(shared + 1);
        true
    }

    /// Whether the whole typed word answers the whole form.
    fn answered(&self) -> bool {
        self.dead.is_none() && self.answers[self.form.len()][self.allowed] >> self.typed.len() & 1 == 1
    }
}

impl TypoLexicon {
    /// The stored forms within `slips` slips of a typed word, in the order of the list; the word itself is one where it is stored.
    pub(super) fn near(&self, typed: &[u8], slips: usize) -> Vec<Near> {
        let mut found = Vec::new();
        if typed.len() > TYPO_JUDGED_MAX_LETTERS {
            return found;
        }
        let mut walk = Walk::new(typed, slips);
        let mut block = 0;
        let code = self.code_bits.to::<usize>();
        while let Some(&start) = self.blocks.get(block) {
            let mut reader = BitReader::at_byte(&self.forms, start.to::<usize>());
            let base = block * TYPO_BLOCK_FORMS;
            for place in base..(base + TYPO_BLOCK_FORMS).min(self.weights.len) {
                let (shared, mut more) = if place == base {
                    // The first form of a block is stored whole, and begins as the form before it for the most part.
                    let length = reader.read_len(TYPO_HEAD_LEN_BITS, TYPO_HEAD_LEN_ESCAPE);
                    let shared = walk.form.iter().take(length).take_while(|&&letter| reader.next_is(letter, self.code_bits)).count();
                    (shared, length - shared)
                } else {
                    let shared = reader.read_len(TYPO_DELTA_BITS, TYPO_DELTA_ESCAPE);
                    (shared, reader.read_len(TYPO_DELTA_BITS, TYPO_DELTA_ESCAPE))
                };
                if walk.back_to(shared) {
                    while more > 0 && walk.dead.is_none() {
                        walk.push(reader.read(self.code_bits).to::<u8>() + 1);
                        more -= 1;
                    }
                    if walk.answered() {
                        found.push(Near { place, form: walk.form.clone() });
                    }
                }
                reader.skip(more * code);
            }
            block = walk.dead.map_or(block + 1, |_| self.past(block + 1, &walk.form));
        }
        found
    }

    /// The first block from `from` on that may hold a form beginning otherwise than with `start`: the last one whose first form
    /// begins with it, for the forms after that one may not, or `from` itself.
    fn past(&self, from: usize, start: &[u8]) -> usize {
        let begins = |block: usize| self.blocks.get(block).is_some_and(|&at| self.head_begins(at.to::<usize>(), start));
        let mut reach = 1;
        while begins(from + reach) {
            reach *= 2;
        }
        // `from + reach` begins otherwise, and `from + reach / 2` alike, or it is `from`.
        let (mut low, mut high) = (from + reach / 2, from + reach);
        while high - low > 1 {
            let middle = usize::midpoint(low, high);
            if begins(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    }

    fn head_begins(&self, at: usize, start: &[u8]) -> bool {
        let mut reader = BitReader::at_byte(&self.forms, at);
        reader.read_len(TYPO_HEAD_LEN_BITS, TYPO_HEAD_LEN_ESCAPE) >= start.len() && start.iter().all(|&letter| reader.next_is(letter, self.code_bits))
    }
}

impl BitReader<'_> {
    /// Whether the next letter is this one, which is read then and left where it is another.
    fn next_is(&mut self, letter: u8, code_bits: u32) -> bool {
        let from = self.bit_pos;
        let same = self.read(code_bits).to::<u8>() + 1 == letter;
        if !same {
            self.bit_pos = from;
        }
        same
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::super::tests::list_of;
    use super::*;

    /// How many slips lie between two words, two neighbouring letters swapped counted as one.
    fn slips_between(one: &[u8], other: &[u8]) -> usize {
        let mut table = vec![vec![0; other.len() + 1]; one.len() + 1];
        for i in 0..=one.len() {
            for j in 0..=other.len() {
                table[i][j] = if i == 0 || j == 0 {
                    i + j
                } else {
                    let straight = table[i - 1][j - 1] + usize::from(one[i - 1] != other[j - 1]);
                    let least = straight.min(table[i - 1][j] + 1).min(table[i][j - 1] + 1);
                    let swapped = i > 1 && j > 1 && one[i - 1] == other[j - 2] && one[i - 2] == other[j - 1];
                    if swapped { least.min(table[i - 2][j - 2] + 1) } else { least }
                };
            }
        }
        table[one.len()][other.len()]
    }

    /// Every word of up to `most` letters out of the first `letters` of the alphabet.
    fn words(letters: u8, most: usize) -> Vec<Vec<u8>> {
        let mut all: Vec<Vec<u8>> = vec![Vec::new()];
        let mut from = 0;
        for _ in 0..most {
            let to = all.len();
            for word in from..to {
                all.extend((1..=letters).map(|letter| [all[word].as_slice(), &[letter]].concat()).collect::<Vec<_>>());
            }
            from = to;
        }
        all.remove(0);
        all
    }

    /// The walk finds what trying every word of the list finds, whichever blocks it passes over.
    #[test]
    fn the_walk_finds_every_word_within_the_slips_and_no_other() {
        let stored = words(3, 5);
        let list = list_of(&stored.iter().map(|word| (word.iter().map(|&letter| char::from_u32(u32::from('а') + u32::from(letter) - 1).expect("a letter")).collect::<String>(), 9)).collect::<Vec<_>>());
        let mut sorted = stored;
        sorted.sort();
        for (index, typed) in words(4, 5).iter().enumerate().filter(|(index, typed)| index % 7 == 0 || typed.len() < 3) {
            for slips in 0..=TYPO_MAX_SLIPS {
                let found: Vec<(usize, Vec<u8>)> = list.near(typed, slips).into_iter().map(|near| (near.place, near.form)).collect();
                let allowed = |word: &[u8]| if word[0] == typed[0] { slips } else { slips.min(1) };
                let wanted: Vec<(usize, Vec<u8>)> = sorted.iter().cloned().enumerate().filter(|(_, word)| slips_between(typed, word) <= allowed(word)).collect();
                assert_eq!(found, wanted, "{index} {typed:?} {slips}");
            }
        }
    }

    #[test]
    fn a_word_longer_than_any_judged_has_none_near_it() {
        let list = list_of(&[("слово".to_owned(), 9)]);
        assert!(list.near(&[1; TYPO_JUDGED_MAX_LETTERS + 1], 2).is_empty());
        assert_eq!(list.near(&[1; TYPO_JUDGED_MAX_LETTERS], 2).len(), 0);
    }
}
