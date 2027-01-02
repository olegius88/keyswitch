//! The common-reading head: its class (the rest of the short-token head's shape), where a token stands on its line, and
//! the evidence it reads there: the counts of the short-token table's two sections and how Russian the word before reads.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::{COMMON_FEATURE_PREFIX, SHORT_FEATURE_PREFIX};
use ks_context::context_action_features::{LinePlace, common_question, common_shape, dotted_name_known, english_goes_on, name_known_alone, russian_far_commoner, extract_action_features, latin_name_keys, line_place, short_question};
use ks_context::context_model::{AfterOrigin, BeforeOrigin, ContextEvidence, TermTables, SHORT_ALPHABETS, SHORT_FREQUENCY_FILE};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn models() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))
}

fn tables() -> TermTables {
    TermTables::load(&models()).expect("the shipped tables")
}

fn evidence(original: &str, alternative: &str, before: &str) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, i64::from(!original.is_ascii()), field);
    " ".clone_into(&mut item.boundary_text);
    "space".clone_into(&mut item.trigger);
    item.target_known = true;
    item
}

/// The head's features of a question, without their prefix.
fn head(item: &ContextEvidence, tables: &TermTables) -> BTreeSet<String> {
    let features = extract_action_features(item, tables).expect("features");
    features.keys().filter_map(|name| name.strip_prefix(COMMON_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_table_counts_what_follows_a_cyrillic_word() {
    assert_eq!(SHORT_ALPHABETS, ["after_cyrillic", "alone_cyrillic", "alone_latin", "cyrillic", "latin_follows", "small_cyrillic", "title_cyrillic"]);
    let tables = tables();
    let short = tables.short().expect("the short-token table");
    let after = short.alphabet("after_cyrillic");
    // `ру` follows a Russian word far more often than `he` does; `if` far more often than `ша`.
    assert!(after.count("ру") > 16 * after.count("he"));
    assert!(after.count("if") > 1000 * after.count("ша").max(1));
    assert_eq!(after.count("длинное"), 0);
    // The short-token head's own counts are where they were.
    assert_eq!(short.alphabet("cyrillic").count("ру"), 2842);
}

#[test]
fn the_class_is_the_rest_of_the_short_token_shape() {
    let tables = tables();
    // Both readings common, a letter before it: after a Russian word, after Latin text, first on a line.
    for (original, before) in [("ру", "сайт майл "), ("ща", "у нас "), ("ру", "and then "), ("Ру", "Вот что он написал.\n")] {
        assert_eq!(common_question(original, before, "space", &tables), Ok(true), "{original} after {before:?}");
        assert_eq!(common_shape(original, before, "space", &tables), Ok(true), "{original} after {before:?}");
    }
    // Of the shape, but the Latin reading follows a Russian word as often or more often: the frozen model's.
    for (original, before) in [("ин", "and then "), ("сс", "запусти ")] {
        assert_eq!(common_shape(original, before, "space", &tables), Ok(true), "{original}");
        assert_eq!(common_question(original, before, "space", &tables), Ok(false), "{original}");
    }
    // Nothing before it; capitals; a Latin token; a Latin reading that is no word (`ё`); too long or too short; Russian text
    // that hardly uses it (`гы`); a Latin reading too rare (the short-token head's `кз`); a term (`сш`).
    for (original, before) in [("ру", ""), ("ру", "  "), ("РУ", "сайт "), ("he", "сайт "), ("ёж", "сайт "), ("руку", "сайт "), ("р", "сайт "), ("гы", "он такой "), ("кз", "говорит он "), ("сш", "запусти ")] {
        assert_eq!(common_question(original, before, "space", &tables), Ok(false), "{original} after {before:?}");
    }
    // At a sign as at a space; at a pause or Enter the frozen model decides.
    assert_eq!(common_question("ру", "сайт майл ", "punctuation", &tables), Ok(true));
    for trigger in ["pause", "enter", "tab"] {
        assert_eq!(common_question("ру", "сайт майл ", trigger, &tables), Ok(false), "{trigger}");
    }
    // The two classes do not meet.
    assert_eq!(short_question("кз", "говорит он ", &tables), Ok(true));
    assert_eq!(short_question("ру", "сайт майл ", &tables), Ok(false));
    // A token Russian text writes a few times whose Latin reading no text counts is the short-token head's (`ккм` 48,
    // `rrv` none); one both readings count alike (`ге` 26, `ut` 12) or that Russian text never writes (`сщ`) is not.
    for original in ["ккм", "двп", "цпу"] {
        assert_eq!(short_question(original, "купили новую ", &tables), Ok(true), "{original}");
    }
    for original in ["ге", "сщ"] {
        assert_eq!(short_question(original, "купили новую ", &tables), Ok(false), "{original}");
    }
    // A table that does not load is no answer.
    let folder = std::env::temp_dir().join(format!("ks-common-head-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::copy(models().join("context-term-frequency.json"), folder.join("context-term-frequency.json")).expect("the term table");
    let without = TermTables::load(&folder).expect("the term table loads");
    assert!(common_question("ру", "сайт майл ", "space", &without).is_err());
    std::fs::write(folder.join(SHORT_FREQUENCY_FILE), "{\"cyrillic\": {\"ру\": 2842}}").expect("a table of one section");
    let one_section = TermTables::load(&folder).expect("the term table loads");
    assert!(common_question("ру", "сайт майл ", "space", &one_section).is_err());
    assert!(extract_action_features(&evidence("ру", "he", "сайт майл "), &one_section).is_err());
    std::fs::remove_dir_all(&folder).expect("cleaned");
}

#[test]
fn a_token_stands_somewhere_on_its_line() {
    assert_eq!(line_place("сайт майл "), (LinePlace::Cyrillic, "майл"));
    assert_eq!(line_place("купил 5 "), (LinePlace::Cyrillic, "купил"));
    assert_eq!(line_place("Сегодня тепло.\nand then "), (LinePlace::Latin, "then"));
    assert_eq!(line_place("Сегодня тепло.\n"), (LinePlace::Line, ""));
    assert_eq!(line_place("Сегодня тепло.\n12 "), (LinePlace::Line, ""));
    assert_eq!(line_place("testтест "), (LinePlace::Mixed, "testтест"));
    let names: Vec<&str> = [LinePlace::Line, LinePlace::Cyrillic, LinePlace::Latin, LinePlace::Mixed].iter().map(|place| place.as_str()).collect();
    assert_eq!(names, ["line", "cyrillic", "latin", "mixed"]);
}

#[test]
fn the_head_reads_where_the_token_stands_and_what_follows_a_russian_word() {
    let tables = tables();
    // After a Russian word: `ру` follows one 276 times and `he` 15 (binary orders 9 and 4), `майл` reads Russian (33 times
    // in Russian prose, its keys never in English: order 6).
    let russian = head(&evidence("ру", "he", "сайт майл "), &tables);
    for name in ["place:cyrillic", "follows:5:place:cyrillic", "follows:cyrillic:9:place:cyrillic", "follows:latin:4:place:cyrillic", "previous:6:place:cyrillic", "follows:ru:previous:ru:place:cyrillic", "ratio:-4:place:cyrillic", "known:1:identifier:0:place:cyrillic", "boundary:space:place:cyrillic", "after:none:none:place:cyrillic", "letters:2:place:cyrillic"] {
        assert!(russian.contains(name), "{name}: {russian:?}");
    }
    assert!(!russian.contains("bias"), "no weight is shared by every place: {russian:?}");
    // After English text: the word before reads English.
    let english = head(&evidence("ру", "he", "and then "), &tables);
    assert!(english.contains("previous:-8:place:latin"), "{english:?}");
    assert!(english.contains("follows:ru:previous:en:place:latin"), "{english:?}");
    // After the keys of an English word typed in the Russian layout (`шы`, `is`).
    let keys = head(&evidence("ру", "he", "Вот.\nшы "), &tables);
    assert!(keys.iter().any(|name| name.starts_with("previous:-") && name.ends_with(":place:cyrillic")), "{keys:?}");
    // First on a line under a Russian line, and after a word of both scripts: no word before to read.
    let opening = head(&evidence("Ру", "He", "Вот что он написал.\n"), &tables);
    assert!(opening.contains("previous:na:place:line") && opening.contains("follows:ru:previous:na:place:line"), "{opening:?}");
    let mixed = head(&evidence("ру", "he", "testтест "), &tables);
    assert!(mixed.contains("previous:na:place:mixed"), "{mixed:?}");
    // At a sign, not at a pause, and asked again with the next word planned for conversion: in which script the next word
    // came tells `Ща попробую` from `Of course`.
    let mut paused = evidence("ру", "he", "сайт майл ");
    "punctuation".clone_into(&mut paused.trigger);
    assert!(head(&paused, &tables).contains("boundary:end:place:cyrillic"));
    "pause".clone_into(&mut paused.trigger);
    assert!(head(&paused, &tables).is_empty());
    let mut planned = evidence("ру", "he", "сайт майл ");
    planned.after_origin = AfterOrigin::PlannedNextConversion;
    "is".clone_into(&mut planned.field.after);
    let latin = head(&planned, &tables);
    assert!(latin.contains("follows:ru:previous:ru:after:planned_next_conversion:en:place:cyrillic"), "{latin:?}");
    "попробую".clone_into(&mut planned.field.after);
    let russian = head(&planned, &tables);
    assert!(russian.contains("follows:ru:previous:ru:after:planned_next_conversion:ru:place:cyrillic"), "{russian:?}");
}

#[test]
fn the_head_leaves_alone_what_it_does_not_answer() {
    let tables = tables();
    // A word the lexicon knows, the short-token head's class, a question about a hypothesis, and one beside a kept word.
    let mut known = evidence("ру", "he", "сайт майл ");
    known.source_known = true;
    assert!(head(&known, &tables).is_empty());
    let short = evidence("кз", "rp", "говорит он ");
    assert!(head(&short, &tables).is_empty());
    assert!(extract_action_features(&short, &tables).expect("features").keys().any(|name| name.starts_with(SHORT_FEATURE_PREFIX)));
    let mut hypothesis = evidence("ру", "he", "tot ");
    hypothesis.before_origin = BeforeOrigin::PlannedPreviousReading;
    assert!(head(&hypothesis, &tables).is_empty());
    let mut kept = evidence("ру", "he", "сайт майл ");
    "работает".clone_into(&mut kept.field.after);
    kept.after_origin = AfterOrigin::KeptNextWord;
    assert!(head(&kept, &tables).is_empty());
    assert!(head(&evidence("ру", "he", ""), &tables).is_empty());
}

/// What tells an English sentence from a name in a Russian phrase right after a word converted into Russian.
#[test]
fn a_word_of_english_prose_goes_on_with_an_english_sentence_and_a_name_does_not() {
    let tables = tables();
    for (before, next) in [("", "who"), ("", "at Ibiza"), ("in what judgment ", "shall"), ("", "\"somewhere,"), ("Don't be a ", "isn't")] {
        assert!(english_goes_on(before, next, &tables), "{next} after {before:?}");
    }
    for (before, next) in [("", "wifi"), ("", "Code"), ("", "Windows"), ("", "keystoreabc"), ("", ""), ("смотри ", "man"), ("включи ", "who")] {
        assert!(!english_goes_on(before, next, &tables), "{next} after {before:?}");
    }
}

/// Keys no text writes are the common Russian word they make wherever they stand, and so are three letters and more somebody writes now and then,
/// where the word is so much the commoner; two such letters are it after Russian text alone.
#[test]
fn keys_nobody_writes_are_the_russian_word_they_make() {
    let tables = tables();
    for (typed, read, before) in [("gj", "по", ""), ("gj", "по", "open "), ("Gj", "По", ""), ("yt", "не", "смотри, "), ("bp", "из", "образ "), ("rfr", "как", ""), ("rfr", "как", "open ")] {
        assert!(russian_far_commoner(typed, read, before, &tables), "{typed} after {before:?}");
    }
    for (typed, read, before) in [("yt", "не", ""), ("yt", "не", "open "), ("vs", "мы", "смотри, "), ("dj", "во", "смотри, "), ("pf", "за", ""), ("ctr", "сек", "смотри, ")] {
        assert!(!russian_far_commoner(typed, read, before, &tables), "{typed} after {before:?}");
    }
}

/// What stays converted out of the Russian layout at a doubt: letters with a digit and a short word whose keys no Russian text
/// writes and whose Latin reading technical or English text does.
#[test]
fn the_keys_of_a_short_latin_name_are_no_russian_word() {
    let tables = tables();
    for (typed, read) in [("м4", "v4"), ("з67", "p67"), ("ьк", "mr"), ("ьв", "md")] {
        assert_eq!(latin_name_keys(typed, read, &tables), Ok(true), "{typed}");
    }
    // Digits and signs alone; a letter alone; a word Russian text writes; a reading no text writes; one with a sign in it.
    for (typed, read) in [("4ю5", "4.5"), ("т", "n"), ("ге", "ut"), ("ексепшен", "trctgity"), ("гупшуп", "uegieg"), ("эе", "'t")] {
        assert_eq!(latin_name_keys(typed, read, &tables), Ok(false), "{typed}");
    }
}

/// A name of the table whose letters no Russian text writes is that name; a shorter one, one Russian text writes, one of letters and signs and one
/// no table holds are not known by that alone.
#[test]
fn a_name_whose_letters_no_russian_text_writes_is_known_alone() {
    let tables = tables();
    for (typed, read) in [("зтзь", "pnpm"), ("Йцшл", "Qwik")] {
        assert!(name_known_alone(typed, read, &tables), "{typed}");
    }
    for (typed, read) in [("йгд", "qul"), ("зтзь2", "pnpm2"), ("хуже", "[e;t"), ("седзед", "ctlptl"), ("луны", "keys")] {
        assert!(!name_known_alone(typed, read, &tables), "{typed}");
    }
}

#[test]
fn a_name_with_a_full_stop_and_a_common_kind_is_known_by_its_parts() {
    let tables = tables();
    for (typed, read) in [("мгуюоы", "vue.js"), ("тщвуюоы", "node.js"), ("ьфшдюкг", "mail.ru"), ("ащкьыюзн", "forms.py"), ("пщщпдуюля", "google.kz"), ("ШтвучюЬВ", "Index.MD")] {
        assert!(dotted_name_known(typed, read, &tables), "{typed}");
    }
    // A sign, no full stop, a name of one letter or one nobody knows, a kind of one letter or a rare one, a word of Russian texts.
    for (typed, read) in [("мгуюоы2", "vue.js2"), ("зтзь", "pnpm"), ("мюоы", "v.js"), ("йгдйюоы", "qulq.js"), ("вщслукюа", "docker.f"), ("суюсь", "ce.cm"), ("шлюзы", "ik.ps")] {
        assert!(!dotted_name_known(typed, read, &tables), "{typed}");
    }
}
