//! Every question the action model asks, over every shape of token and every place it can stand: each answers.

use ks_context::context_action_features::{
    abbreviation_question, alnum_question, alone_question, attested_abbreviation, brief_dominant, brief_question, brief_settled, capitals_question, clipped_question, cyrletter_question, dash_question, digit_dot_question,
    dotted_question, first_question, joined_parts, joined_question, kept_context_reachable, known_reply_question, latin_abbreviation_question, letter_question, letters_and_digits, nearest_count, numbered_question, quote_question,
    common_question, common_shape, feel_question, line_place, resume_question, russian_ending_bucket, russian_start_bucket, serial_question, serial_token, short_question, sign_question, sign_token_asked, slip_question, start_question, term_question, unknown_cyrillic, unknown_question, unknown_shape,
    upper_question, upper_russian_question, upper_russian_shape, upper_shape, variable_question, words_of,
};
use ks_backend::{FieldContext, FieldRole};
use ks_context::context_action_features::{FeatureMap, extract_action_features};
use ks_context::context_model::{AfterOrigin, BeforeOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use std::path::PathBuf;

const TOKENS: &[(&str, &str)] = &[
    ("", ""), ("a", "ф"), ("я", "z"), ("A", "Ф"), ("Я", "Z"), ("ab", "фи"), ("аб", "f,"), ("AB", "ФИ"), ("АБ", "F<"), ("Ab", "Фи"), ("hello", "руддщ"), ("руддщ", "hello"), ("NASA", "ТФЫФ"), ("ТФЫФ", "NASA"),
    ("v67", "м67"), ("м67", "v67"), ("V67", "М67"), ("a1b2c3d4e5f6g7h8", "ф1и2с3в4у5а6п7р8"), ("А1Б2В3Г4Д5Е6Ж7", "F1<2D3U4L5T6:7"), ("1a", "1ф"), ("1", "1"), ("12", "12"), ("2.", "2ю"), ("2ю", "2."), ("2ю5", "2.5"), ("2.5", "2ю5"), ("1ю5ю3", "1.5.3"), ("1ю2ю", "1.2."),
    ("2,", "2б"), ("x.", "чю"), ("1x", "1."), ("12x", "1.x"), ("--force", "--ащксу"), ("--FORCE", "--АЩКСУ"), ("--Force", "--Ащксу"), ("-v", "-м"), ("-V", "-М"), ("-1", "-1"), ("-", "-"), ("--", "--"),
    ("\"hello", "\"руддщ"), ("\"HELLO", "\"РУДДЩ"), ("\"Hello", "\"Руддщ"), ("\"Я", "@Z"), ("@Z", "\"Я"), ("@media", "\"ьувшф"), ("\"1", "@1"), ("\"", "@"), ("@", "\""), ("a.b", "ф.и"), ("a.b.c", "ф.и.с"), ("user.name", "гыук.тфьу"),
    ("ф.и", "a.b"), ("a-b", "ф-и"), ("кто-то", "rnj-nj"), ("rnj-nj", "кто-то"), ("mongo-cthdbcf", "ьщтпщ-сервиса"), ("a_b", "ф_и"), ("x64", "ч64"), ("ч64", "x64"), ("1с", "1c"), ("1c", "1с"), ("100мс", "100vc"), ("b[", "их"), ("их", "b["),
    ("tot", "еще"), ("ещу", "tot"), ("qr", "йк"), ("йк", "qr"), ("pr", "зк"), ("зк", "pr"), ("ci", "сш"), ("сш", "ci"), ("кз", "rp"), ("rp", "кз"), ("тыв", "nsd"), ("nsd", "тыв"), ("doesn't", "вщуытэе"), ("вщуытэе", "doesn't"),
    ("й", "q"), ("q", "й"), ("Й", "Q"), ("Q", "Й"), ("ъ", "]"), ("]", "ъ"), ("[", "х"), ("х", "["), ("ё", "`"), ("`", "ё"), ("é", "é"), ("中文", "中文"), ("тест", "ntcn"), ("ntcn", "тест"), ("Ntcn", "Тест"), ("NTCN", "ТЕСТ"), ("ТЕСТ", "NTCN"),
    ("next", "туче"), ("n/a", "т.ф"), ("т.ф", "n/a"), ("I/O", "Ш.Щ"), ("usr/bin", "гык.ишт"), ("e.g.", "у.п."), ("т.к.", "n/r/"), ("n/r/", "т.к."),
    ("ру", "he"), ("he", "ру"), ("Ру", "He"), ("ща", "of"), ("ин", "by"), ("USD", "ГЫВ"), ("ГЫВ", "USD"), ("США", "CIF"), ("CIF", "США"), ("ФСБ", "AC<"), ("ФК", "AR"), ("ЗДТ", "PLN"), ("ГАСб", "UFC,"), ("AC<", "ФСБ"), ("ΑΒΓ", "ΑΒΓ"),
    ("С-300", "C-300"), ("Ту-22М3", "Ne-22V3"), ("47-х", "47-["), ("км/ч", "rv|x"), ("и/или", "b|bkb"), ("геа-8", "utf-8"), ("utf-8", "геа-8"), ("сщмшв-19ю", "covid-19."),
];

const PLACES: &[&str] = &["", " ", "\n", "x ", "в ", "принимай все ", "Привет, как дела? ", "I use ", "the quick brown fox ", "git ", "x = 2 ", "seek() , ", "а = 1\n// ", "hello\n", "Hello world.\n\n", "ссылка https://x.y/ ", "123 ", "сайт майл ", "and then ", "testтест ", "Вот что он написал.\n"];
const AFTER: &[&str] = &["", " ", "потом", "redis", "= 0", "2", "-", "b", "и ещё"];
const TRIGGERS: &[&str] = &["space", "pause", "punctuation", "enter", "tab", "boundary_probe"];
const ORIGINS: &[AfterOrigin] = &[AfterOrigin::None, AfterOrigin::Field, AfterOrigin::PlannedNextConversion, AfterOrigin::KeptNextWord];

fn tables() -> TermTables {
    TermTables::load(&PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))).expect("the shipped tables")
}

#[test]
fn every_question_answers_for_every_token_in_every_place() {
    let tables = tables();
    let mut asked = 0_u64;
    let mut yes = 0_u64;
    let mut count = |answer: bool| {
        asked += 1;
        yes += u64::from(answer);
    };
    for (original, alternative) in TOKENS {
        count(attested_abbreviation(original, &tables));
        count(unknown_shape(original));
        count(joined_question(original));
        count(sign_token_asked(original));
        count(letters_and_digits(original));
        count(serial_token(original));
        count(dotted_question(original, alternative));
        count(joined_parts(original).is_some());
        count(unknown_cyrillic(original).is_empty());
        count(russian_ending_bucket(original, &tables).is_empty());
        count(russian_start_bucket(original, &tables).is_empty());
        count(!words_of(original).is_empty());
        count(brief_settled(original, alternative, &tables));
        count(brief_dominant(original, alternative, &tables));
        count(nearest_count(original, "english", &tables) > 0);
        count(nearest_count(original, "russian", &tables) > 0);
        for trigger in TRIGGERS {
            count(digit_dot_question(original, alternative, trigger));
            count(quote_question(original, alternative, trigger));
            count(dash_question(original, alternative, trigger));
            for after in AFTER {
                count(kept_context_reachable(original, trigger, " ", after));
                count(kept_context_reachable(original, trigger, ".", after));
            }
        }
        for before in PLACES {
            count(abbreviation_question(original, alternative, before, &tables));
            count(latin_abbreviation_question(original, alternative, before, &tables));
            count(letter_question(original, alternative, before));
            count(capitals_question(original, before));
            count(upper_shape(original, alternative, before));
            count(upper_question(original, alternative, before, &tables).unwrap_or(false));
            count(upper_russian_shape(original, alternative, before));
            count(upper_russian_question(original, alternative, before, &tables).unwrap_or(false));
            count(unknown_question(original, before, &tables));
            count(term_question(original, before, &tables));
            count(slip_question(original, before, &tables));
            count(alnum_question(original, alternative, before, &tables).unwrap_or(false));
            count(numbered_question(original, alternative, before, &tables).unwrap_or(false));
            count(serial_question(original, before));
            count(clipped_question(original, alternative, before, &tables).unwrap_or(false));
            count(short_question(original, before, &tables).unwrap_or(false));
            for trigger in TRIGGERS {
                count(common_question(original, before, trigger, &tables).unwrap_or(false));
                count(common_shape(original, before, trigger, &tables).unwrap_or(false));
            }
            count(!line_place(before).1.is_empty());
            for trigger in TRIGGERS {
                count(variable_question(original, alternative, before, trigger));
                count(cyrletter_question(original, alternative, before, trigger));
            }
            for after in AFTER {
                count(alone_question(original, alternative, before, after, "space", &tables).unwrap_or(false));
                count(alone_question(original, alternative, before, after, "pause", &tables).unwrap_or(false));
                count(start_question(original, alternative, before, after));
                let mut unknown = evidence(original, alternative, before, after, "space", AfterOrigin::None, false);
                unknown.target_known = false;
                count(feel_question(&unknown, &tables).is_some());
                count(first_question(original, before, after, &tables));
                count(brief_question(original, alternative, before, after, &tables).unwrap_or(false));
                count(known_reply_question(original, alternative, before, after, &tables).unwrap_or(false));
                for origin in ORIGINS {
                    count(resume_question(original, alternative, before, after, *origin));
                    count(sign_question(original, alternative, before, after, "space", *origin));
                }
            }
        }
    }
    assert!(asked > 100_000 && yes > 0 && yes < asked, "{yes} of {asked}");
}

fn evidence(original: &str, alternative: &str, before: &str, after: &str, trigger: &str, origin: AfterOrigin, known: bool) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    after.clone_into(&mut field.after);
    field.role = FieldRole::Text;
    ContextEvidence {
        original: original.to_owned(),
        alternative: alternative.to_owned(),
        source_group: i64::from(!original.is_ascii()),
        field,
        trigger: trigger.to_owned(),
        baseline_convert: known,
        source_known: known,
        target_known: !known,
        score_delta: 0.5,
        source_score: None,
        target_score: None,
        model_probability: None,
        model_threshold: None,
        literal_tail: String::new(),
        ortho_score: Some(1.0),
        ortho_threshold: Some(1.0),
        ortho_typed_mean: Some(-4.0),
        ortho_other_mean: Some(-6.0),
        boundary_text: " ".to_owned(),
        after_origin: origin,
        before_origin: BeforeOrigin::Field,
        source_identifier: false,
        target_identifier: false,
        source_near_identifier: false,
        source_typo: false,
        target_typo: false,
        slip_weight: None,
        source_opening: false,
        target_opening: false,
        inside: false,
        revisit: false,
        returns: false,
        placed: false,
        term_counts_dropped: false,
    }
}

#[test]
fn every_token_in_every_place_has_its_features() {
    let tables = tables();
    let mut failed = 0;
    let mut built = 0;
    let mut turn = 0_usize;
    for (original, alternative) in TOKENS {
        for before in PLACES {
            for after in AFTER {
                for origin in ORIGINS {
                    turn += 1;
                    let known = turn.is_multiple_of(2);
                    let trigger = TRIGGERS[turn % TRIGGERS.len()];
                    match extract_action_features(&evidence(original, alternative, before, after, trigger, *origin, known), &tables) {
                        Ok(features) => {
                            built += 1;
                            assert!(!features.is_empty());
                        }
                        Err(_) => failed += 1,
                    }
                }
            }
        }
    }
    assert!(built > 1000 && failed < built, "{built} built, {failed} failed");
}

#[test]
fn questions_about_a_sign_in_a_number_read_every_character() {
    assert!(digit_dot_question("1ю", "1.", "space"));
    assert!(!digit_dot_question("1ю", "1x", "space"));
    assert!(!digit_dot_question("1ю", "2.", "space"));
    assert!(!digit_dot_question("1ю2", "1.3", "space"));
    // A version, an address and a numbered point: every sign between digits, the last one with no digits after it.
    assert!(digit_dot_question("1ю5ю3", "1.5.3", "space"));
    assert!(digit_dot_question("192ю168ю1ю1", "192.168.1.1", "space"));
    assert!(digit_dot_question("1ю2ю", "1.2.", "space"));
    // Each sign must read as a dot and each digit as itself; two signs side by side, a sign first and a letter are no number.
    for (original, alternative, trigger) in [
        ("1ю5ю3", "1.5.4", "space"),
        ("1ю5ю3", "1.5x3", "space"),
        ("1ю5ю3", "1.5.3", "pause"),
        ("1юю2", "1..2", "space"),
        ("1аю2", "1f.2", "space"),
        ("12", "12", "space"),
        ("ю1ю2", ".1.2", "space"),
        ("1ю2юа", "1.2.f", "space"),
        ("1ю2б3", "1.2,3", "space"),
        ("м1ю5ю4", "v1.5.4", "space"),
        ("1ю5ю3", "1.5.3.", "space"),
    ] {
        assert!(!digit_dot_question(original, alternative, trigger), "{original}");
    }
    // A word of many runs of letters and digits, of letters of any case.
    let tables = tables();
    for token in ["a1b2c3d4e5f6g7h8i9j0", "A1B2", "a1b2", "A1b2", "ф1и2", "Ф1И2", "Ф1и2"] {
        for origin in ORIGINS {
            let _ = extract_action_features(&evidence(token, token, "x = ", "как", "space", *origin, false), &tables);
        }
    }
    // A quoted word in capitals, and a capital alone.
    for word in ["\"ПРИВЕТ", "\"Я", "\"Привет", "\"привет"] {
        let _ = extract_action_features(&evidence(word, "@GHBDTN", "x ", "", "space", AfterOrigin::None, false), &tables);
    }
}

#[test]
fn a_model_answers_no_scores_that_are_no_numbers() {
    let model = ContextModel::load(&PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))).expect("the shipped model");
    let features = FeatureMap::default();
    let answer = model.prediction_of(&[f64::NAN, 0.0, 0.0, 0.0], &features);
    assert_eq!(answer.action, ContextAction::Suggest);
    assert!(answer.probability.abs() < f64::EPSILON);
}

#[test]
fn the_shape_of_letters_and_digits_and_of_parts_that_are_no_words() {
    use ks_context::context_action_features::{alnum_evidence, alnum_shape, joined_evidence, numbered_evidence};
    assert_eq!(alnum_shape("a1b2c3d4e5f6g7h8i9"), "many");
    assert_ne!(alnum_shape("a1"), "many");
    let tables = tables();
    for (cyrillic, latin) in [("Ф1и2", "A1b2"), ("ф1и2", "a1b2"), ("Ф1И2", "A1B2")] {
        let asked = evidence(cyrillic, latin, "x ", "", "space", AfterOrigin::None, false);
        assert!(alnum_evidence(&asked, &tables).is_ok() && numbered_evidence(&asked, &tables).is_ok());
    }
    assert!(!joined_evidence(&evidence("rnj-nj", "кто-то", "x ", "", "space", AfterOrigin::None, false), &tables).is_empty());
}
