//! The term lists the program loads, read as evidence for the prefix model (schema four): the identifier lexicon, the
//! protected tokens and the two columns of the term table, with the counts the table has.
//!
//! A list holds tokens typed as meant; a token whose keys read as a word of the other layout is that word typed in the
//! wrong layout as often as a term (`ghbdtn`, `tcnm` in the Latin column), and a list that kept it would teach the model to
//! keep the commonest layout mistakes. Such tokens are left out, the same way where the model is trained and where it runs.
use crate::constants::PREFIX_TERM_MIN_CHARACTERS;
use crate::context_model::TermTables;
use ks_lang::packaged::packaged;
use ks_lang::tables::CompactWords;
use ks_lang::LoadError;
use ks_stored::{stored, Slab};
use ks_text::layouts::LayoutPair;
use ks_text::pystr;
use std::collections::BTreeMap;
use std::path::Path;

/// The name the lists have in the `models` folder of a package: they are made of several files and stand in the place of
/// none.
pub const PREFIX_TERMS_FILE: &str = "prefix-terms";

/// What the lists say of a term.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TermEvidence {
    /// The count of the term table; none in a list without counts.
    pub count: u64,
    /// In the identifier lexicon: names of commands and packages, without counts.
    pub identifier: bool,
    /// A protected token.
    pub protected: bool,
}

impl TermEvidence {
    fn merge(&mut self, other: TermEvidence) {
        self.count = self.count.max(other.count);
        self.identifier |= other.identifier;
        self.protected |= other.protected;
    }
}

/// What the lists say of a reading of the keys: of the term it is, and of the longer terms it begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TermMatch {
    pub exact: Option<TermEvidence>,
    /// Over every longer term the reading begins: the largest count, and which lists hold one.
    pub begins: Option<TermEvidence>,
}

/// The bits of `TermList::evidence` below the count: in the identifier lexicon, a protected token.
const IDENTIFIER_BIT: u64 = 1;
const PROTECTED_BIT: u64 = 2;
const FLAG_BITS: u32 = 2;

/// Texts, sorted, each once, and what the lists say of each as one number (`evidence_number`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct TermList {
    texts: CompactWords,
    evidence: Slab<u64>,
}

stored!(struct TermList { texts, evidence });

fn evidence_number(evidence: TermEvidence) -> u64 {
    (evidence.count << FLAG_BITS) | (u64::from(evidence.identifier) * IDENTIFIER_BIT) | (u64::from(evidence.protected) * PROTECTED_BIT)
}

impl TermList {
    fn of(sorted: &BTreeMap<String, TermEvidence>) -> TermList {
        TermList { texts: CompactWords::from_sorted(sorted.keys().map(String::as_str)), evidence: sorted.values().map(|&evidence| evidence_number(evidence)).collect() }
    }

    fn at(&self, index: usize) -> TermEvidence {
        let number = self.evidence[index];
        TermEvidence { count: number >> FLAG_BITS, identifier: number & IDENTIFIER_BIT != 0, protected: number & PROTECTED_BIT != 0 }
    }

    fn get(&self, text: &str) -> Option<TermEvidence> {
        self.texts.find(text).map(|index| self.at(index))
    }
}

/// The terms of each script, sorted, each once, with prefix summaries for 2- and 3-character prefixes so incremental
/// keystroke lookups do not scan thousands of terms.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrefixTerms {
    latin: TermList,
    cyrillic: TermList,
    latin_begins_short: TermList,
    cyrillic_begins_short: TermList,
}

stored!(struct PrefixTerms { latin, cyrillic, latin_begins_short, cyrillic_begins_short });

fn short_begins_index(terms: &BTreeMap<String, TermEvidence>) -> BTreeMap<String, TermEvidence> {
    let mut index: BTreeMap<String, TermEvidence> = BTreeMap::new();
    for (term, evidence) in terms {
        let mut chars = term.char_indices();
        let _ = chars.next();
        let _ = chars.next();
        if let Some((end2, _)) = chars.next() {
            let prefix2 = term.get(..end2).expect("char boundary from char_indices");
            index.entry(prefix2.to_owned()).or_default().merge(*evidence);
            if let Some((end3, _)) = chars.next() {
                let prefix3 = term.get(..end3).expect("char boundary from char_indices");
                index.entry(prefix3.to_owned()).or_default().merge(*evidence);
            }
        }
    }
    index
}

fn from_sorted(latin: &BTreeMap<String, TermEvidence>, cyrillic: &BTreeMap<String, TermEvidence>) -> PrefixTerms {
    PrefixTerms {
        latin: TermList::of(latin),
        cyrillic: TermList::of(cyrillic),
        latin_begins_short: TermList::of(&short_begins_index(latin)),
        cyrillic_begins_short: TermList::of(&short_begins_index(cyrillic)),
    }
}

fn sorted(entries: Vec<(String, TermEvidence)>) -> BTreeMap<String, TermEvidence> {
    let mut merged: BTreeMap<String, TermEvidence> = BTreeMap::new();
    for (term, evidence) in entries {
        merged.entry(term).or_default().merge(evidence);
    }
    merged
}

impl PrefixTerms {
    /// The lists a package carries in `models_dir`; None in a tree. They are those of the packaged dictionaries and tables,
    /// so only an engine that holds these may take them (`LanguageModel::is_packaged`).
    pub fn packaged(models_dir: &Path) -> Result<Option<PrefixTerms>, LoadError> {
        packaged(&models_dir.join(PREFIX_TERMS_FILE))
    }

    /// The lists, case-folded, without the tokens whose keys read as a word of the other layout's lexicon
    /// (`known_word(reading, group)`). The recent names stay out (`RECENT_TERMS_FILE`).
    pub fn build<'a>(
        identifiers: impl Iterator<Item = &'a str>, protected: impl Iterator<Item = &'a str>, tables: &TermTables, known_word: impl Fn(&str, i64) -> bool,
    ) -> PrefixTerms {
        let pair = LayoutPair::default();
        let read_as = |term: &str, from: &str, to: &str| pair.translate(term, from, to).unwrap_or_default();
        let mut latin_terms: Vec<(String, TermEvidence)> = Vec::new();
        latin_terms.extend(identifiers.map(|term| (pystr::casefold(term), TermEvidence { identifier: true, ..TermEvidence::default() })));
        latin_terms.extend(protected.map(|term| (pystr::casefold(term), TermEvidence { protected: true, ..TermEvidence::default() })));
        latin_terms.retain(|(term, _)| !known_word(&read_as(term, "us", "ru"), 1));
        tables.term("latin").for_each(|term, count| {
            let folded = pystr::casefold(term);
            if !tables.recent().contains(term) && !known_word(&read_as(&folded, "us", "ru"), 1) {
                latin_terms.push((folded, TermEvidence { count, ..TermEvidence::default() }));
            }
        });
        let mut cyrillic_terms: Vec<(String, TermEvidence)> = Vec::new();
        tables.term("cyrillic").for_each(|term, count| {
            let folded = pystr::casefold(term);
            if !known_word(&read_as(&folded, "ru", "us"), 0) {
                cyrillic_terms.push((folded, TermEvidence { count, ..TermEvidence::default() }));
            }
        });
        from_sorted(&sorted(latin_terms), &sorted(cyrillic_terms))
    }

    /// The lists without these tokens, given case-folded: what a model reads of a token no list holds.
    #[must_use]
    pub fn without(&self, tokens: &std::collections::BTreeSet<String>) -> PrefixTerms {
        let kept = |terms: &TermList| terms.texts.iter().enumerate().filter(|(_, term)| !tokens.contains(term)).map(|(index, term)| (term, terms.at(index))).collect();
        from_sorted(&kept(&self.latin), &kept(&self.cyrillic))
    }

    /// How many terms each script holds.
    #[must_use]
    pub fn len(&self) -> [usize; 2] {
        [self.latin.texts.len(), self.cyrillic.texts.len()]
    }

    /// What the lists of a reading's script say of it, from `PREFIX_TERM_MIN_CHARACTERS` letters: shorter readings begin
    /// too many terms to say anything.
    #[must_use]
    pub fn lookup(&self, reading: &str, group: i64) -> TermMatch {
        self.lookup_min(reading, group, PREFIX_TERM_MIN_CHARACTERS)
    }

    /// Like [`Self::lookup`], starting at `minimum_characters` letters (schema five checks 2-letter terms such as `js`, `py`, `go`).
    #[must_use]
    pub fn lookup_min(&self, reading: &str, group: i64, minimum_characters: usize) -> TermMatch {
        let key = pystr::casefold(reading);
        let key_chars = key.chars().count();
        if key_chars < minimum_characters {
            return TermMatch::default();
        }
        let (terms, short_begins) = if group == 1 {
            (&self.cyrillic, &self.cyrillic_begins_short)
        } else {
            (&self.latin, &self.latin_begins_short)
        };
        if key_chars == 2 || key_chars == 3 {
            return TermMatch { exact: terms.get(&key), begins: short_begins.get(&key) };
        }
        // Of the terms that begin with the key, sorted, the one that is the key itself comes first.
        let (start, stop, is_term) = terms.texts.prefix_range_and_exact(&key);
        let mut found = TermMatch { exact: is_term.then(|| terms.at(start)), begins: None };
        for index in start + usize::from(is_term)..stop {
            found.begins.get_or_insert_with(TermEvidence::default).merge(terms.at(index));
        }
        found
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn evidence_of_several_lists_is_merged() {
        let mut evidence = TermEvidence { count: 3, identifier: false, protected: true };
        evidence.merge(TermEvidence { count: 2, identifier: true, protected: false });
        assert_eq!(evidence, TermEvidence { count: 3, identifier: true, protected: true });
        let merged = sorted(vec![("b".to_owned(), TermEvidence::default()), ("a".to_owned(), evidence), ("b".to_owned(), TermEvidence { count: 1, ..TermEvidence::default() })]);
        assert_eq!(merged.iter().map(|(term, item)| (term.as_str(), item.count)).collect::<Vec<_>>(), [("a", 3), ("b", 1)]);
    }
}
