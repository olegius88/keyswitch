//! The feel head: its class (a word of the message-start head's class that no lexicon and no identifier index knows in
//! either reading, scored by the orthotactic model) and the evidence it reads there: how much better a key the other
//! reading fits its language than the reading as typed fits its own, and the typed reading's own fit.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::{FEEL_FEATURE_PREFIX, START_FEATURE_PREFIX};
use ks_context::context_action_features::{extract_action_features, feel_question};
use ks_context::context_model::{ContextEvidence, TermTables};
use ks_context::context_policy::one_edit_from_identifier;
use ks_lang::identifier_lexicon::IdentifierLexicon;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn tables() -> TermTables {
    TermTables::load(&PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))).expect("the shipped tables")
}

/// `uegieg` typed alone in the English layout, both readings unknown, with the orthotactic means given.
fn evidence(original: &str, alternative: &str, before: &str, means: (Option<f64>, Option<f64>)) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, i64::from(!original.is_ascii()), field);
    " ".clone_into(&mut item.boundary_text);
    "space".clone_into(&mut item.trigger);
    item.ortho_score = Some(-3.0);
    item.ortho_threshold = Some(13.3);
    (item.ortho_typed_mean, item.ortho_other_mean) = means;
    item
}

/// The head's features of a question, without their prefix.
fn head(item: &ContextEvidence, tables: &TermTables) -> BTreeSet<String> {
    let features = extract_action_features(item, tables).expect("features");
    features.keys().filter_map(|name| name.strip_prefix(FEEL_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_an_unknown_word_alone_with_both_readings_scored() {
    let tables = tables();
    let means = (Some(-8.2), Some(-4.1));
    let member = evidence("uegieg", "гупшуп", "", means);
    assert_eq!(feel_question(&member, &tables), Some((-8.2, -4.1)));
    // Text before it, or a letter after it: not the first word of a message.
    assert_eq!(feel_question(&evidence("uegieg", "гупшуп", "привет ", means), &tables), None);
    let mut after = evidence("uegieg", "гупшуп", "", means);
    "потом".clone_into(&mut after.field.after);
    assert_eq!(feel_question(&after.finished(), &tables), None);
    // Three letters, or signs in the other reading: the start head's class does not hold them.
    assert_eq!(feel_question(&evidence("ufc", "гас", "", means), &tables), None);
    assert_eq!(feel_question(&evidence("[kt,", "хлеб", "", means), &tables), None);
    // A reading a lexicon or the identifier index knows.
    for known in 0..5 {
        let mut item = evidence("uegieg", "гупшуп", "", means);
        match known {
            0 => item.source_known = true,
            1 => item.target_known = true,
            2 => item.source_identifier = true,
            3 => item.target_identifier = true,
            _ => item.source_near_identifier = true,
        }
        assert_eq!(feel_question(&item, &tables), None, "{known}");
    }
    // A reading the shipped term frequency tables know stays with the frozen model (e.g. `uefi` or `активити`).
    assert_eq!(feel_question(&evidence("гуаш", "uefi", "", means), &tables), None);
    assert_eq!(feel_question(&evidence("uefi", "гуаш", "", means), &tables), None);
    assert_eq!(feel_question(&evidence("frnbdbnb", "активити", "", means), &tables), None);
    assert_eq!(feel_question(&evidence("активити", "frnbdbnb", "", means), &tables), None);
    // No orthotactic model, or a token it does not score.
    assert_eq!(feel_question(&evidence("uegieg", "гупшуп", "", (None, None)), &tables), None);
    assert_eq!(feel_question(&evidence("uegieg", "гупшуп", "", (Some(-8.2), None)), &tables), None);
}

#[test]
fn the_head_reads_a_decisive_gap_a_key_with_the_typed_fit_by_direction() {
    let tables = tables();
    // The other reading fits its language 4.1 better a key: the band of 3 to 4.5; the typed one -8.2, the band of -10 to -8.
    let features = head(&evidence("uegieg", "гупшуп", "", (Some(-8.2), Some(-4.1))), &tables);
    assert_eq!(features, BTreeSet::from(["gap:2:direction:0".to_owned(), "gap:2:typed:-5:direction:0".to_owned()]));
    // Typed as meant in the Russian layout: the gap goes the other way, and the direction is the other one.
    let features = head(&evidence("гупшуп", "uegieg", "", (Some(-4.1), Some(-8.2))), &tables);
    assert_eq!(features, BTreeSet::from(["gap:-3:direction:1".to_owned(), "gap:-3:typed:-3:direction:1".to_owned()]));
    // The bands stop at their bounds either way.
    let features = head(&evidence("uegieg", "гупшуп", "", (Some(-40.0), Some(-1.0))), &tables);
    assert!(features.contains("gap:4:typed:-6:direction:0"), "{features:?}");
    let features = head(&evidence("uegieg", "гупшуп", "", (Some(-1.0), Some(-40.0))), &tables);
    assert!(features.contains("gap:-4:typed:-1:direction:0"), "{features:?}");
    // Readings that fit their languages about as well, either way of the line: nothing for the head, the frozen model's.
    for (typed, other) in [(-5.0, -4.0), (-4.0, -5.0), (-6.0, -4.6)] {
        assert!(head(&evidence("frupz", "акгзя", "", (Some(typed), Some(other))), &tables).is_empty(), "{typed} {other}");
    }
    // Outside the class the head reads nothing, and the start head still answers the word.
    let mut known = evidence("uegieg", "гупшуп", "", (Some(-8.2), Some(-4.1)));
    known.target_known = true;
    assert!(head(&known, &tables).is_empty());
    let features = extract_action_features(&known, &tables).expect("features");
    assert!(features.keys().any(|name| name.starts_with(START_FEATURE_PREFIX)));
}

#[test]
fn a_command_mistyped_by_one_edit_is_near_an_identifier() {
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/identifiers.json"));
    let lexicon = IdentifierLexicon::load(&path).expect("the shipped identifier index");
    // `gitkeys` with a letter more, a letter less, a letter replaced and two letters swapped, in any case.
    for typo in ["gitkeyys", "gitkys", "gitkeus", "gitkyes", "GitKeyys"] {
        assert!(one_edit_from_identifier(typo, &lexicon), "{typo}");
    }
    // The identifier itself, a word too short to tell, Cyrillic letters, signs, and a word far from every identifier.
    for other in ["gitkeys", "gitk", "гиткейс", "git-keys", "qqqqqqqzx"] {
        assert!(!one_edit_from_identifier(other, &lexicon), "{other}");
    }
}
