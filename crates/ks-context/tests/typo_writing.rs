//! The written list confirms the subtitle list's choice: a word written text counts often enough, chosen as clearly there.

use ks_context::context_model::TermTables;
use ks_context::typo_correction::{
    Edit, Operation, Reason, TypoChoice, TypoCorrector, TypoJudgement, TypoPolicy, WrittenCandidate, confirm_in_writing, in_own_vocabulary, written_evidence,
    written_section,
};
use std::path::PathBuf;

fn resources() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"))
}

fn slip(operation: Operation) -> Edit {
    Edit { operation, position: 0, letter: None }
}

fn rival(word: &str, count: u64, operation: Operation) -> WrittenCandidate {
    WrittenCandidate { word: word.to_owned(), count, edits: vec![slip(operation)] }
}

/// A judgement of the subtitle list that chose `word`.
fn chose(word: &str) -> TypoJudgement {
    TypoJudgement {
        reason: Reason::Corrected,
        choice: Some(TypoChoice { word: word.to_owned(), edit: slip(Operation::Substitution), weight: 80, candidates: 2, margin: 2.0 }),
        candidates: 2,
        written: None,
    }
}

#[test]
fn each_language_has_its_section_of_the_written_list() {
    assert_eq!(written_section("ru_RU"), Some("russian"));
    assert_eq!(written_section("en_US"), Some("english"));
    assert_eq!(written_section("de_DE"), None);
}

#[test]
fn written_text_confirms_a_choice_only_when_it_counts_it_and_prefers_it_clearly() {
    let policy = TypoPolicy::default();
    // A judgement that corrects nothing is not asked about.
    let left = TypoJudgement { reason: Reason::Ambiguous, choice: None, candidates: 3, written: None };
    assert_eq!(confirm_in_writing(&policy, left.clone(), &[]), left);
    // Not counted at all, or too seldom: no word of written text.
    let none = confirm_in_writing(&policy, chose("слово"), &[rival("слава", 1000, Operation::Substitution)]);
    assert_eq!(none.reason, Reason::Unwritten);
    assert_eq!(none.written.map(|written| written.count), Some(0));
    let rare = confirm_in_writing(&policy, chose("Слово"), &[rival("слово", policy.written_min_count - 1, Operation::Substitution)]);
    assert_eq!(rare.reason, Reason::Unwritten, "the choice is compared as written, in lowercase");
    // Another word one slip away that written text counts far more often: the lists disagree.
    let contested = confirm_in_writing(&policy, chose("слово"), &[rival("слово", 100, Operation::Substitution), rival("слава", 1000, Operation::Substitution)]);
    assert_eq!(contested.reason, Reason::Contested);
    assert!(contested.written.is_some_and(|written| written.margin < 0.0));
    // Preferred, but not clearly: a near tie.
    let near = confirm_in_writing(&policy, chose("слово"), &[rival("слово", 200, Operation::Substitution), rival("слава", 100, Operation::Substitution)]);
    assert_eq!(near.reason, Reason::Contested);
    // Clearly, or alone.
    let clear = confirm_in_writing(&policy, chose("слово"), &[rival("слово", 1000, Operation::Substitution), rival("слава", 10, Operation::Substitution)]);
    assert_eq!(clear.reason, Reason::Corrected);
    let alone = written_evidence(&policy, "слово", &[rival("слово", 50, Operation::Deletion)]);
    assert!(alone.margin.is_infinite() && alone.margin > 0.0 && alone.count == 50);
}

#[test]
fn the_written_list_is_asked_about_every_word_one_slip_away_and_its_spelling_with_yo_is_the_same_word() {
    let corrector = TypoCorrector::packaged(&resources(), &["ru_RU"]).expect("the packaged list");
    let counted = |form: &str| match form {
        "еще" => 7,
        "ещё" => 2,
        _ => 0,
    };
    let rivals = corrector.written_candidates("ещ", "ru_RU", &counted);
    let found: Vec<(&str, u64, usize)> = rivals.iter().map(|rival| (rival.word.as_str(), rival.count, rival.edits.len())).collect();
    assert_eq!(found, [("еще", 9, 1)], "one word of both counts, one letter left out; a form written text does not count is no rival");
}

/// The letter left out may be put back as `е` and as `ё`. Counted apart, the two spellings of the right word stood against
/// each other, and no word whose `е` was left out was corrected.
#[test]
fn a_word_whose_ye_was_left_out_is_corrected() {
    let root = resources();
    let corrector = TypoCorrector::packaged(&root, &["en_US", "ru_RU"]).expect("the packaged lists");
    let terms = TermTables::load(&root.join("models")).expect("the term tables");
    let written = |form: &str| terms.term("russian").count(form);
    for (typed, meant) in [
        // Written text counts the word as `первым` alone, and asked about `пёрвым` answers with the same count.
        ("првым", "первым"),
        // The subtitles count both spellings, neither clear of the other.
        ("дойдт", "дойдет"),
        ("пойдт", "пойдет"),
    ] {
        let judged = corrector.judge(typed, "ru_RU", &[], false, &|_| false, &|_| false, &written);
        assert_eq!((judged.reason, judged.choice.map(|choice| choice.word)), (Reason::Corrected, Some(meant.to_owned())), "{typed}");
    }
    let both = corrector.candidates("пойдт", "ru_RU");
    let of = |spelling: &str| both.iter().find(|candidate| candidate.word == spelling);
    let word = of("пойдет").expect("the word");
    let apart = ["пойдет", "пойдёт"].map(|spelling| corrector.lexicon("ru_RU").expect("the list").weight(spelling));
    assert!(apart.iter().all(|weight| weight.is_some_and(|weight| weight < word.weight)), "the counts of both spellings together: {apart:?}, {}", word.weight);
    assert!(of("пойдёт").is_none());
    assert_eq!(word.edits.len(), 1);
}

#[test]
fn a_word_is_judged_by_the_subtitle_list_and_then_by_written_text() {
    let root = resources();
    let corrector = TypoCorrector::packaged(&root, &["en_US", "ru_RU"]).expect("the packaged lists");
    let terms = TermTables::load(&root.join("models")).expect("the term tables");
    let written = |form: &str| terms.term("russian").count(form);
    let known = |_: &str| false;
    let judge = |word: &str| corrector.judge(word, "ru_RU", &[], false, &known, &known, &written);
    assert_eq!(judge("мржно").reason, Reason::Corrected);
    assert_eq!(judge("формар").reason, Reason::Unwritten, "`форман` is a name films say");
    assert_eq!(judge("сьрока").reason, Reason::Contested, "written text says `строка`, films `сорока`");
    assert_eq!(judge("можно").reason, Reason::Occurs, "a word the subtitle list holds is left before written text is asked");
    assert_eq!(corrector.judge_counted("формар", "ru_RU", &[], false, &known, &known).reason, Reason::Corrected);
}

/// A word misspelt by ear is no slip of the fingers. The word meant is not the one a slip away, and stands against it.
#[test]
fn a_word_misspelt_by_ear_is_not_corrected_to_the_word_a_slip_away() {
    let root = resources();
    let corrector = TypoCorrector::packaged(&root, &["en_US", "ru_RU"]).expect("the packaged lists");
    let terms = TermTables::load(&root.join("models")).expect("the term tables");
    let written = |form: &str| terms.term("russian").count(form);
    // `пробовали` and `опираться`; the slips would be `продавали` and `опереться`.
    for typed in ["пробавали", "операться"] {
        let judged = corrector.judge(typed, "ru_RU", &[], false, &|_| false, &|_| false, &written);
        assert_eq!(judged.reason, Reason::Contested, "{typed}");
    }
    let rivals = corrector.written_candidates("выглядет", "ru_RU", &written);
    let meant = "выглядит";
    let misspelt = rivals.iter().find(|rival| rival.word == meant).expect("the word meant");
    assert_eq!(misspelt.edits, [Edit { operation: Operation::Substitution, position: 6, letter: Some('и') }]);
    // English has no such letters here.
    let corrector = TypoCorrector::packaged(&root, &["en_US"]).expect("the packaged list");
    let meant = "definitely";
    assert!(corrector.written_candidates("definately", "en_US", &|form| u64::from(form == meant)).is_empty());
}

/// The words the language model names itself are of its vocabulary, though they carry the count of the words added to it.
#[test]
fn the_commonest_words_are_of_the_vocabulary_and_the_words_added_to_it_are_not() {
    let resources = ks_lang::Resources::new(resources());
    let model = resources.engine_language_model("ru_RU").expect("the model");
    let own = |form: &str| in_own_vocabulary(&model.frequencies, "ru_RU", form);
    assert!(own("нужно") && own("очень") && own("который") && own("самолёт"));
    assert!(model.frequencies.contains("сегдня") && !own("сегдня"), "the supplement holds the slip");
    assert!(!own("щщщщ"));
}
