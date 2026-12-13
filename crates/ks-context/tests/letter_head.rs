//! The single-letter head (`letter|`): question boundary across version/numeric tokens and compact, role-free,
//! per-letter-unbiased evidence factored by `(after_origin, case, trusted_ru, clause_cyr)`.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::LETTER_FEATURE_PREFIX;
use ks_context::context_action_features::{cyrletter_question, extract_action_features, letter_list, letter_question, version_term_token};
use ks_context::context_model::{AfterOrigin, ContextEvidence, TermTables};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn models() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))
}

fn tables() -> TermTables {
    TermTables::load(&models()).expect("the shipped tables")
}

fn evidence(original: &str, alternative: &str, before: &str, after: &str, origin: AfterOrigin) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    after.clone_into(&mut field.after);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, i64::from(!original.is_ascii()), field);
    " ".clone_into(&mut item.boundary_text);
    "space".clone_into(&mut item.trigger);
    item.after_origin = origin;
    item.target_known = true;
    item
}

fn head(item: &ContextEvidence, tables: &TermTables) -> BTreeSet<String> {
    let features = extract_action_features(item, tables).expect("features");
    features.keys().filter_map(|name| name.strip_prefix(LETTER_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn version_tokens_match_numbers_and_dotted_versions_without_sentence_end() {
    for good in ["4", "5.4", "18.04.2", "3.12-1", "2_0", "2026"] {
        assert!(version_term_token(good), "{good}");
    }
    for bad in ["", "4.", "5.4!", "3?", "2…", "---", "v4", "beta", "1.0a"] {
        assert!(!version_term_token(bad), "{bad}");
    }
}

#[test]
fn letter_question_crosses_same_line_versions_and_stays_disjoint_from_cyrletter() {
    for (orig, alt, before) in [
        ("c", "с", "docker "),
        ("c", "с", "сравни gemini 4 neon "),
        ("c", "с", "сравни glm 5.4 "),
        ("b", "и", "python 3.12 2026 "),
        ("с", "c", "сравни glm 5.4 "),
        ("C", "С", "ffmpeg 2.7 "),
        ("c", "с", "gemini. "),
    ] {
        assert!(letter_question(orig, alt, before), "{orig} after {before:?}");
        assert!(!cyrletter_question(orig, alt, before, "space"), "disjoint on {before:?}");
    }
    for (orig, alt, before) in [
        ("c", "с", ""),
        ("c", "с", "   "),
        ("c", "с", "docker"),
        ("cd", "св", "docker "),
        ("1", "1", "docker "),
        ("[", "х", "docker "),
        ("х", "[", "docker "),
        ("c", "с", "дом "),
        ("c", "с", "дом 5 "),
        ("c", "с", "5.4 "),
        ("c", "с", "docker\n5.4 "),
        ("c", "с", "glm. 5 "),
        ("c", "с", "docker + "),
        ("c", "с", "тестtest "),
    ] {
        assert!(!letter_question(orig, alt, before), "{orig} after {before:?}");
    }
}

#[test]
fn own_boundary_evidence_is_compact_and_unbiased() {
    let tables = tables();
    let mut item = evidence("c", "с", "сравни glm 5.4 ", "", AfterOrigin::None);
    item.literal_tail = ")".to_owned();
    let feats = head(&item, &tables);
    for expected in [
        "bias:o:none:d:0",
        "case:lower:o:none:d:0",
        "trusted_ru:1:o:none:d:0",
        "clause_cyr:1:o:none:d:0",
        "span_before:cyrillic:o:none:d:0",
        "after_ver:1:o:none:d:0",
        "en_word:0:o:none:d:0",
        "punct_tail:1:o:none:d:0",
        "case:lower:after_ver:1:o:none:d:0",
        "trusted_ru:1:trig:space:o:none:d:0",
    ] {
        assert!(feats.contains(expected), "missing {expected}");
    }
    assert!(!feats.iter().any(|name| name.contains("prev_dom:") || name.contains("role:") || name.contains("source:char:") || name.contains(":letter:")));

    // Uppercase non-trusted letter after comma and English article `a`, plus Cyrillic direction `1`.
    let upper = head(&evidence("X", "Ч", "foo, ", "", AfterOrigin::None), &tables);
    assert!(upper.contains("case:upper:trusted_ru:0:o:none:d:0"));
    assert!(upper.contains("comma_before:1:o:none:d:0"));
    let article = head(&evidence("a", "ф", "use ", "", AfterOrigin::None), &tables);
    assert!(article.contains("en_word:1:o:none:d:0"));
    let cyr = head(&evidence("с", "c", "docker ", "", AfterOrigin::None), &tables);
    assert!(cyr.contains("trusted_ru:1:o:none:d:1"));
    assert!(cyr.contains("en_word:0:o:none:d:1"));
    let cyr_nontrust = head(&evidence("ч", "x", "foo=bar ", "", AfterOrigin::None), &tables);
    assert!(cyr_nontrust.contains("trusted_ru:0:o:none:d:1"));
    assert!(cyr_nontrust.contains("code_before:1:o:none:d:1"));
}

#[test]
fn neighbour_evidence_covers_dominance_bands_cases_scripts_and_span_boundaries() {
    let tables = tables();
    // Clause Cyrillic + version + inline digit (`es6`) + hyphenated anchor + ASCII next word.
    let v = head(&evidence("c", "с", "Привет.\nсравни gemini 4 es6 docker-compose ", "glm", AfterOrigin::KeptNextWord), &tables);
    assert!(v.contains("above_cyr:1:o:kept_next_word:d:0"));
    assert!(v.contains("clause_cyr:1:o:kept_next_word:d:0"));
    assert!(v.contains("line_cyr:1:o:kept_next_word:d:0"));
    assert!(v.contains("span_before:cyrillic:o:kept_next_word:d:0"));
    assert!(v.contains("span_ver:1:o:kept_next_word:d:0"));
    assert!(v.contains("span_len:4:o:kept_next_word:d:0"));
    assert!(v.contains("prev_dom:la_lo:o:kept_next_word:d:0"));
    assert!(v.contains("next_dom:la_hi:o:kept_next_word:d:0"));
    assert!(v.contains("after_script:en:o:kept_next_word:d:0"));
    assert!(v.contains("span_max_dom:even:o:kept_next_word:d:0"));

    // All-caps anchor (`API`), single-upper pronoun (`I` -> `mixed`, `prev_en_word:1`), `en_hi` & `both_en_common:1`.
    let en = head(&evidence("b", "и", "I ", "the", AfterOrigin::KeptNextWord), &tables);
    assert!(en.contains("prev_cap:mixed:o:kept_next_word:d:0"));
    assert!(en.contains("prev_en_word:1:o:kept_next_word:d:0"));
    assert!(en.contains("prev_dom:en_hi:o:kept_next_word:d:0"));
    assert!(en.contains("next_dom:en_hi:o:kept_next_word:d:0"));
    assert!(en.contains("both_en_common:1:o:kept_next_word:d:0"));
    assert!(en.contains("span_before:line_start:o:kept_next_word:d:0"));

    let caps = head(&evidence("c", "с", "API ", "SQL", AfterOrigin::KeptNextWord), &tables);
    assert!(caps.contains("prev_cap:upper:o:kept_next_word:d:0"));
    assert!(caps.contains("next_cap:upper:o:kept_next_word:d:0"));
    let camel = head(&evidence("c", "с", "GitHub ", "JavaScript", AfterOrigin::KeptNextWord), &tables);
    assert!(camel.contains("prev_cap:mixed:o:kept_next_word:d:0"));
    assert!(camel.contains("next_cap:mixed:o:kept_next_word:d:0"));

    // Mild English dominance (`en_lo`, e.g. `sonnet` or `flash` - check via `tables`).
    let mild = head(&evidence("c", "с", "Сравни. flash ", "2", AfterOrigin::KeptNextWord), &tables);
    assert!(mild.contains("span_before:cyrillic_end:o:kept_next_word:d:0"));
    assert!(mild.contains("clause_cyr:0:o:kept_next_word:d:0"));
    assert!(mild.contains("line_cyr:1:o:kept_next_word:d:0"));
    assert!(mild.contains("after_script:digits:o:kept_next_word:d:0"));
    assert!(mild.contains("next_dom:non_ascii:o:kept_next_word:d:0"));
    assert!(mild.contains("next_len:0:o:kept_next_word:d:0"));
    assert!(mild.contains("next_cap:non_ascii:o:kept_next_word:d:0"));

    // Explicit `en_lo` (1 <= bit_length(en) - bit_length(la) <= 3).
    let en_lo_token = ["story", "board", "sound", "paper", "music", "light", "quick", "fresh", "sweet", "river", "glass", "green", "smart", "hello"]
        .into_iter()
        .find(|w| {
            let e = tables.term("english").count(w);
            let l = tables.term("latin").count(w);
            let d = i64::from(e.bit_width()) - i64::from(l.bit_width());
            e > 0 && (1..4).contains(&d)
        })
        .expect("an en_lo word in term table");
    let mild_dom = head(&evidence("c", "с", &format!("{en_lo_token} "), "zzzqxv", AfterOrigin::KeptNextWord), &tables);
    assert!(mild_dom.contains("prev_dom:en_lo:o:kept_next_word:d:0"));
    assert!(mild_dom.contains("next_dom:oov:o:kept_next_word:d:0"));

    // `both_oov:1`, `span_before:latin_end`, `span_before:other`, and Cyrillic `PlannedNextConversion`.
    let oov = head(&evidence("c", "с", "foo. zzzqxv1 ", "yyyqxv2", AfterOrigin::KeptNextWord), &tables);
    assert!(oov.contains("span_before:latin_end:o:kept_next_word:d:0"));
    assert!(oov.contains("prev_oov:1:o:kept_next_word:d:0"));
    assert!(oov.contains("next_oov:1:o:kept_next_word:d:0"));
    assert!(oov.contains("both_oov:1:o:kept_next_word:d:0"));
    assert!(oov.contains("prev_digit:1:o:kept_next_word:d:0"));
    assert!(oov.contains("next_digit:1:o:kept_next_word:d:0"));
    assert!(oov.contains("span_max_dom:oov:o:kept_next_word:d:0"));

    let other = head(&evidence("c", "с", "привет — zzzqxv ", "другой", AfterOrigin::PlannedNextConversion), &tables);
    assert!(other.contains("span_before:other:o:planned_next_conversion:d:0"));
    assert!(other.contains("clause_cyr:1:o:planned_next_conversion:d:0"));
    assert!(other.contains("after_script:ru:o:planned_next_conversion:d:0"));
    assert!(other.contains("next_dom:non_ascii:o:planned_next_conversion:d:0"));
    assert!(other.contains("next_len:0:o:planned_next_conversion:d:0"));
    assert!(other.contains("next_cap:non_ascii:o:planned_next_conversion:d:0"));

    // Direct `latin_end` as the last word (`span_len == 0`, `span_max_dom == oov`).
    let dot_end = head(&evidence("c", "с", "gemini. ", "glm", AfterOrigin::KeptNextWord), &tables);
    assert!(dot_end.contains("span_before:latin_end:o:kept_next_word:d:0"));
    assert!(dot_end.contains("span_len:0:o:kept_next_word:d:0"));
    assert!(dot_end.contains("span_max_dom:oov:o:kept_next_word:d:0"));
}

#[test]
fn compact_and_legacy_context_models_dispatch_letter_and_resume_questions() {
    use ks_context::context_model::{BeforeOrigin, ContextAction, ContextModel};
    use ks_context::flat_table::WeightTable;

    assert_eq!(BeforeOrigin::Field.as_str(), "field");
    assert_eq!(BeforeOrigin::PlannedPreviousReading.as_str(), "planned_previous_reading");

    let tables = std::sync::Arc::new(tables());
    let compact = ContextModel::new(
        WeightTable::from_entries(vec![("letter|bias:o:none:d:0", [0.0, 0.0, 8.0, 0.0])]),
        "context-v3-compact",
        0.99,
        tables.clone(),
    );
    assert!(compact.answers_letters && compact.compact_letter_head);
    assert!(compact.asks_letter("c", "с", "сравни glm 5.4 "));
    assert!(!compact.asks_resume("c", "с", "сравни glm 5.4 ", "потом", AfterOrigin::PlannedNextConversion));
    let pred = compact.predict(&evidence("c", "с", "сравни glm 5.4 ", "", AfterOrigin::None));
    assert_eq!(pred.action, ContextAction::Wait);

    let legacy = ContextModel::new(
        WeightTable::from_entries(vec![("letter|bias", [0.0, 0.0, 8.0, 0.0])]),
        "context-v3-legacy",
        0.99,
        tables,
    );
    assert!(legacy.answers_letters && !legacy.compact_letter_head);
    assert!(!legacy.asks_letter("c", "с", "сравни glm 5.4 "));
    assert!(!legacy.asks_letter("1", "1", "docker "));
    assert!(!legacy.asks_letter(";", "ж", "docker "));
    assert!(!legacy.asks_letter("ж", ";", "docker "));
    assert!(!legacy.asks_letter("c", "с", "docker"));
    assert!(!legacy.asks_letter("c", "с", "   "));
    assert!(legacy.asks_letter("c", "с", "docker "));
    assert!(legacy.asks_resume("c", "с", "сравни glm 5.4 ", "потом", AfterOrigin::PlannedNextConversion));
    let pred_legacy = legacy.predict(&evidence("c", "с", "docker ", "", AfterOrigin::None));
    assert_eq!(pred_legacy.action, ContextAction::Wait);
}

#[test]
fn a_list_of_letters_is_told_by_the_word_before() {
    for (word, kind) in [
        ("x,", "list"), ("(a,", "list"), ("x", "letter"), ("x)", "letter"), ("z;", "letter"),
        ("docker", "none"), ("docker,", "none"), ("x.", "none"), ("x?", "none"), ("C#", "none"), ("C++,", "none"), ("я,", "none"), ("5,", "none"), ("", "none"),
    ] {
        assert_eq!(letter_list(word), kind, "{word:?}");
    }
}

/// What stands around the letter besides its neighbours: the sign right after it, the word its key and the sign's are in the
/// other layout, the letter itself after another one. The baseline's verdict is no evidence at the letter's own space.
#[test]
fn the_sign_after_a_letter_and_the_letter_of_a_list_are_evidence() {
    let tables = tables();
    let names = |original: &str, alternative: &str, before: &str, tail: &str, boundary: &str, origin: AfterOrigin| {
        let mut item = evidence(original, alternative, before, if origin == AfterOrigin::None { "" } else { "point" }, origin);
        tail.clone_into(&mut item.literal_tail);
        boundary.clone_into(&mut item.boundary_text);
        item.baseline_convert = true;
        head(&item, &tables)
    };
    let holds = |names: &BTreeSet<String>, start: &str| names.iter().any(|name| name.starts_with(start));
    for origin in [AfterOrigin::None, AfterOrigin::KeptNextWord] {
        // `j,` is `об`, a frequent word; `R[` is `Кх`, none; the key of `?` types a comma.
        let about = names("j", "о", "читал про docker ", ",", " ", origin);
        assert!(holds(&about, "sign_after:,:") && holds(&about, "pair:15:"), "{about:?}");
        assert!(holds(&names("R", "К", "the list ", "[", " ", origin), "pair:0:"));
        let comma = names("b", "и", "читал про docker ", "?", " ", origin);
        assert!(holds(&comma, "sign_after:?:") && holds(&comma, "pair::"), "{comma:?}");
        assert!(holds(&names("y", "н", "точки x, ", "", " ", origin), "sign_after::"));
        assert!(holds(&names("f", "а", "точки x, ", "", " ", origin), "list_letter:list:f:"));
        assert!(holds(&names("а", "f", "точки x, ", "", " ", origin), "list_letter:list:f:"));
        assert!(holds(&names("f", "а", "читал про docker ", "", " ", origin), "list_letter::"));
        // A version between the Latin word and the letter is no list.
        assert!(holds(&names("f", "а", "точки x 5 ", "", " ", origin), "list_before:none:"));
    }
    // At a sign the boundary is the sign.
    assert!(holds(&names("y", "н", "точки x, ", "", ")", AfterOrigin::None), "sign_after:):"));
    assert!(!holds(&names("f", "а", "docker ", "", " ", AfterOrigin::None), "baseline:"));
    assert!(holds(&names("f", "а", "docker ", "", " ", AfterOrigin::KeptNextWord), "baseline:1:"));
}
