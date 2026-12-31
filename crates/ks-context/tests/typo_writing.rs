//! How a word is judged. Of an English one the subtitle list chooses the word meant and the written list confirms the choice: a
//! word written text counts often enough, chosen as clearly there. A Russian one is judged by one rule, whatever its length.

use ks_context::context_model::TermTables;
use ks_context::typo_correction::{
    Edit, Operation, Reason, TypoChoice, TypoCorrector, TypoJudgement, TypoPolicy, WrittenCandidate, confirm_in_writing, in_own_vocabulary, written_evidence,
    written_section,
};
use std::path::PathBuf;
use std::sync::LazyLock;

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
        choice: Some(TypoChoice { word: word.to_owned(), slips: vec![slip(Operation::Substitution)], weight: 80, candidates: 2, margin: 2.0 }),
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
fn the_written_list_is_asked_about_every_word_one_slip_away() {
    let corrector = TypoCorrector::packaged(&resources(), &["en_US"]).expect("the packaged list");
    let rivals = corrector.written_candidates("scrpt", "en_US", &|form| if ["script"].contains(&form) { 9 } else { 0 });
    let found: Vec<(&str, u64, usize)> = rivals.iter().map(|rival| (rival.word.as_str(), rival.count, rival.edits.len())).collect();
    assert_eq!(found, [("script", 9, 1)], "a form written text does not count is no rival");
}

#[test]
fn an_english_word_is_judged_by_the_subtitle_list_and_then_by_written_text() {
    let root = resources();
    let corrector = TypoCorrector::packaged(&root, &["en_US", "ru_RU"]).expect("the packaged lists");
    let terms = TermTables::load(&root.join("models")).expect("the term tables");
    let written = |form: &str| terms.term("english").count(form);
    let known = |_: &str| false;
    let judge = |word: &str| corrector.judge(word, "en_US", &[], true, &known, &known, &written);
    let weather = judge("Weathr");
    assert_eq!((weather.reason, weather.choice.map(|choice| choice.word)), (Reason::Corrected, Some("Weather".to_owned())));
    assert_eq!(judge("gordn").reason, Reason::Unwritten, "`gordon` is a name films say");
    assert_eq!(judge("cirus").reason, Reason::Contested, "films say `circus`, written text `virus` nearly as often");
    assert_eq!(judge("weather").reason, Reason::Occurs, "a word the subtitle list holds is left before written text is asked");
    assert_eq!(judge("wthr").reason, Reason::Shape, "a short English word is not judged");
    assert_eq!(corrector.judge_counted("gordn", "en_US", &[], false, &known, &known).reason, Reason::Corrected);
}

/// What is made of a Russian word that nothing else knows, and the word that would stand there. Of the words of the language model's own
/// vocabulary, four are given.
fn russian(word: &str, capital_allowed: bool) -> (Reason, Option<String>) {
    static CORRECTOR: LazyLock<TypoCorrector> = LazyLock::new(|| TypoCorrector::packaged(&resources(), &["en_US", "ru_RU"]).expect("the packaged lists"));
    static TERMS: LazyLock<TermTables> = LazyLock::new(|| TermTables::load(&resources().join("models")).expect("the term tables"));
    let own = |text: &str| ["не", "что", "ты", "сы"].contains(&text);
    let judged = CORRECTOR.judge(word, "ru_RU", &[], capital_allowed, &own, &|_| false, &|form| TERMS.term("russian").count(form));
    (judged.reason, judged.choice.map(|choice| choice.word))
}

#[test]
fn a_slip_in_a_russian_word_of_any_length_is_undone() {
    for (typed, meant) in [
        // Two, three and four letters.
        ("ен", "не"), ("тчо", "что"), ("чтр", "что"), ("бдет", "будет"), ("мжет", "может"), ("тлько", "только"),
        // A letter left out, one of two alike and a sign among them; `е` can be put back as `ё` too.
        ("дойдт", "дойдет"), ("сегдня", "сегодня"), ("комисия", "комиссия"), ("можеш", "можешь"),
        // Two letters swapped, the key beside, a letter in excess, wherever its key lies.
        ("рабоатет", "работает"), ("перевощками", "перевозками"), ("настроййки", "настройки"), ("докукмент", "документ"),
        // Letters written for one another by ear.
        ("пробавали", "пробовали"), ("операться", "опираться"), ("ненавидить", "ненавидеть"),
        // Two slips in one word.
        ("програмиорвание", "программирование"), ("орфаграфичекие", "орфографические"),
    ] {
        assert_eq!(russian(typed, false), (Reason::Corrected, Some(meant.to_owned())), "{typed}");
    }
}

#[test]
fn a_russian_word_is_left_where_a_slip_does_not_outweigh_a_new_word_or_the_other_words_near() {
    for (typed, reason) in [
        // Words, and those people write so on purpose.
        ("можно", Reason::Occurs), ("чот", Reason::Occurs), ("закодить", Reason::Occurs), ("кабмина", Reason::Occurs), ("вконце", Reason::Occurs),
        // A letter alone, another alphabet, a capital inside.
        ("я", Reason::Shape), ("work", Reason::Shape), ("прИвет", Reason::Shape),
        // Nothing near; a word near, but too seldom written for a form so short; and two words as likely.
        ("ъыщъыщ", Reason::NoCandidate), ("клюр", Reason::Rare), ("школп", Reason::Ambiguous),
        // Two letters are a word that texts write, or two swapped of one they write too seldom, or of none.
        ("мы", Reason::Shape), ("ыс", Reason::Shape), ("ъщ", Reason::Shape),
    ] {
        assert_eq!(russian(typed, true).0, reason, "{typed}");
    }
}

#[test]
fn the_corrected_word_keeps_its_capital_and_the_letters_typed_as_meant() {
    assert_eq!(russian("Првиет", true), (Reason::Corrected, Some("Привет".to_owned())));
    assert_eq!(russian("Првиет", false), (Reason::Capital, None), "a capital in the middle of a sentence is a name's");
    // `ё` stays where it was typed, though the list spells the word with `е`.
    assert_eq!(russian("зелёнвй", false), (Reason::Corrected, Some("зелёный".to_owned())));
}

#[test]
fn a_word_read_in_the_other_layout_or_known_from_elsewhere_is_left() {
    let corrector = TypoCorrector::packaged(&resources(), &["en_US", "ru_RU"]).expect("the packaged lists");
    let judge = |reading: &str, known_word: bool, known_reading: bool| {
        corrector.judge("првиет", "ru_RU", &[("en_US", reading)], false, &|_| known_word, &|_| known_reading, &|_| 0).reason
    };
    assert_eq!(judge("ghdbtn", false, false), Reason::Corrected);
    assert_eq!(judge("weather", false, false), Reason::OtherReading);
    assert_eq!(judge("ghdbtn", true, false), Reason::Known);
    assert_eq!(judge("ghdbtn", false, true), Reason::Known);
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
