//! The head of tokens in capitals typed in Russian letters after Russian text (cycle v104): its class, what it reads, that it answers alone, how far
//! the rest of the model leans among its evidence, and that a model fitted before it answers as it did.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::{UPPER_FEATURE_PREFIX, UPPER_RUSSIAN_FEATURE_PREFIX};
use ks_context::context_action_features::{extract_action_features, upper_russian_question, upper_russian_shape};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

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
    item
}

/// The head's features of a question, without their prefix.
fn head(item: &ContextEvidence, tables: &TermTables) -> BTreeSet<String> {
    let features = extract_action_features(item, tables).expect("features");
    features.keys().filter_map(|name| name.strip_prefix(UPPER_RUSSIAN_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_shape_is_a_token_in_capitals_after_russian_text_or_none() {
    for (original, alternative, before) in [("ГЫВ", "USD", "курс "), ("ЛЯЕ", "KZT", "в Kotlin и курс валют "), ("ФСБ", "AC<", "из "), ("ФСБ", "AC<", ""), ("ГЫВ", "USD", ""), ("СССР", "CCCH", "12 ")] {
        assert!(upper_russian_shape(original, alternative, before), "{original}");
    }
    // After English text, typed in the English layout, in other letters or too long.
    for (original, alternative, before) in [("ГЫВ", "USD", "the price in "), ("USD", "ГЫВ", "курс "), ("ФСБ", "AC<", "the office of "), ("Гыв", "Usd", "курс "), ("Г", "U", "курс "), ("ЦШТВЩЦЫ", "WINDOWS", "мой "), ("ΑΒΓ", "ΑΒΓ", "мой "), ("Г2", "U2", "мой ")] {
        assert!(!upper_russian_shape(original, alternative, before), "{original}");
    }
    // A number in a name one of whose keys types a sign is set aside; `Г2` has none, and signs around a token quote it.
    for (original, alternative) in [("ТЭ2", "N\"2"), ("ЧМЭ3", "XV\"3"), ("ЭР2", "\"H2"), ("2ТЭ10Л", "2N\"10K"), ("ТЭ2б", "N\"2,")] {
        assert!(upper_russian_shape(original, alternative, "поезд "), "{original}");
    }
    for (original, alternative) in [("ЭЬЗ3Э", "\"MP3\""), ("ЬЗ3Э", "MP3\""), ("БР2Ю", "<H2>"), ("ВЛ80", "DK80"), ("Э2", "\"2")] {
        assert!(!upper_russian_shape(original, alternative, "поезд "), "{original}");
    }
    // The comma after a Latin abbreviation typed in the Russian layout is the small `б` no Russian word ends in so.
    assert!(upper_russian_shape("ГАСб", "UFC,", "бой "));
    assert!(!upper_russian_shape("ГАСу", "UFCe", "бой ") && !upper_russian_shape("Гасб", "Ufc,", "бой "));
}

#[test]
fn the_class_is_a_pair_whose_russian_reading_is_the_commoner_in_capitals() {
    let tables = tables();
    let asked = |original: &str, alternative: &str, before: &str| upper_russian_question(original, alternative, before, &tables).expect("the shipped capitals table");
    for (original, alternative) in [
        // Settled.
        ("США", "CIF"), ("СССР", "CCCH"),
        // Alive: `президент ФК` had become `президент AR`.
        ("ФК", "AR"), ("СФ", "CA"), ("ТП", "NG"),
        // A key of it types a sign, whatever the counts say: no text writes `T"{`.
        ("ЕЭХ", "T\"{"), ("ФСБ", "AC<"),
        // The comma after a Latin reading is set aside.
        ("ФКб", "AR,"),
    ] {
        assert!(asked(original, alternative, "мы обсуждали "), "{original}");
    }
    for (original, alternative) in [
        // The Latin reading the commoner, settled or alive.
        ("ГШ", "UI"), ("КГИ", "RUB"), ("ЗК", "PR"), ("СШ", "CI"), ("ФП", "AG"), ("ГАСб", "UFC,"),
        // Typed in the English layout.
        ("CIF", "США"), ("CCCH", "СССР"), ("AR", "ФК"), ("AC<", "ФСБ"),
        // The Latin one a currency code, however rare.
        ("МТВ", "VND"), ("ЧВК", "XDR"),
        // Counts too near to tell the readings apart.
        ("РР", "HH"), ("ПД", "GL"), ("ФЗ", "AP"),
        // No source spells either.
        ("СГПУ", "CUGE"), ("ДПЕЬ", "LGTM"),
        // A word typed with Caps Lock.
        ("МЫ", "VS"), ("ЕЩЕ", "TOT"),
        ("сша", "cif"),
    ] {
        assert!(!asked(original, alternative, "мы обсуждали "), "{original}");
    }
    // A name with a number whose key types a sign is asked about, and so is `ЭР2`, which text writes; an opening quote before a
    // Latin token text writes often is not (`"MP3`), and one before a rare one is taken for a name (`ЭД4` is `"L4`).
    for (original, alternative, class) in [("ТЭ2", "N\"2", true), ("ЭР2", "\"H2", true), ("ЭД4", "\"L4", true), ("ЭЬЗ3", "\"MP3", false), ("ЭР264", "\"H264", false), ("ЭР264Э", "\"H264\"", false)] {
        assert_eq!(asked(original, alternative, "мы обсуждали "), class, "{original}");
    }
    // `СПб` ends in no comma: Russian text writes the word so, and the head of cycle v104 made `CG,` of it.
    assert!(upper_russian_shape("СПб", "CG,", "приехал в ") && !asked("СПб", "CG,", "приехал в ") && !asked("СПб", "CG,", "") && asked("СПГб", "CGU,", "приехал в "));
    // Where it opens the text as well, and not after English text.
    assert!(asked("ФСБ", "AC<", "") && asked("ФК", "AR", "") && !asked("ФК", "AR", "the price in ") && !asked("РР", "HH", ""));
    // A table that does not load is no answer.
    let folder = std::env::temp_dir().join(format!("ks-upper-russian-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::copy(models().join("context-term-frequency.json"), folder.join("context-term-frequency.json")).expect("the term table");
    let without = TermTables::load(&folder).expect("the term table loads");
    assert!(upper_russian_question("США", "CIF", "курс ", &without).is_err() && upper_russian_question("СПб", "CG,", "в ", &without).is_err());
    assert!(extract_action_features(&evidence("США", "CIF", "курс "), &without).is_err());
    // A token with the key of a sign needs no table to be asked about, and one to be answered.
    assert_eq!(upper_russian_question("ФСБ", "AC<", "", &without), Ok(true));
    assert!(extract_action_features(&evidence("ФСБ", "AC<", ""), &without).is_err());
    // One that may open a quote needs the table of letters and digits.
    assert!(upper_russian_question("ЭР2", "\"H2", "", &without).is_err() && upper_russian_question("ТЭ2", "N\"2", "", &without) == Ok(true));
    std::fs::remove_dir_all(&folder).expect("cleaned");
}

#[test]
fn the_head_reads_how_often_each_reading_is_spelled_in_capitals() {
    let tables = tables();
    // In steps: `CA` stands 140 times in the two sources, `СФ` 258, an order of magnitude apart.
    let pair = head(&evidence("СФ", "CA", "в "), &tables);
    assert!(pair.contains("before:ru") && pair.contains("lexicon:0:before:ru"), "{pair:?}");
    assert!(pair.contains("ratio:from:-1:before:ru") && pair.contains("ratio:from:-15:before:ru"), "{pair:?}");
    assert!(!pair.contains("ratio:from:0:before:ru") && pair.contains("ratio:-1:before:ru"), "{pair:?}");
    assert!(pair.contains("sign:0:before:ru") && pair.contains("tail:0:before:ru") && pair.contains("letters:2:before:ru"), "{pair:?}");
    let union = head(&evidence("СССР", "CCCH", "в "), &tables);
    assert!(union.contains("lexicon:1:before:ru") && union.contains("ratio:-3:before:ru") && !union.contains("ratio:from:-7:before:ru"), "{union:?}");
    // How often prose uses each reading in any case: `ос` 6 526 times in Russian prose, `jc` 11 times in technical text.
    let caseless = head(&evidence("ОС", "JC", "я "), &tables);
    assert!(caseless.contains("prose:cyrillic:from:13:before:ru") && !caseless.contains("prose:cyrillic:from:14:before:ru"), "{caseless:?}");
    assert!(caseless.contains("caseless:from:9:before:ru") && caseless.contains("caseless:3:before:ru"), "{caseless:?}");
    // Whether a reading stands in the text already: `CA` named before is the one meant.
    let named = |before: &str| head(&evidence("СФ", "CA", before), &tables);
    assert!(named("сертификат от CA, и этот ").contains("echo:1:0:before:ru") && named("сам СФ и ").contains("echo:0:1:before:ru"));
    assert!(pair.contains("echo:0:0:before:ru"));
    // The sign set aside after it is told, and it is no letter of the token.
    let before_comma = head(&evidence("ФКб", "AR,", "в "), &tables);
    assert!(before_comma.contains("tail:1:before:ru") && before_comma.contains("letters:2:before:ru"), "{before_comma:?}");
    // A name with a number says what its letters do: no sign was set aside after it, and its key types one.
    let numbered = head(&evidence("ТЭ130", "N\"130", "в "), &tables);
    assert!(numbered.contains("tail:0:before:ru") && numbered.contains("sign:1:before:ru") && numbered.contains("letters:2:before:ru"), "{numbered:?}");
    assert_eq!(numbered, head(&evidence("ТЭ", "N\"", "в "), &tables));
    // Where it opens the text its evidence is apart.
    let opening = head(&evidence("ФСБ", "AC<", ""), &tables);
    assert!(opening.contains("sign:1:before:none"), "{opening:?}");
    // Outside the class the head says nothing.
    assert!(head(&evidence("сф", "ca", "в "), &tables).is_empty() && head(&evidence("СФ", "CA", "the "), &tables).is_empty());
}

#[test]
fn the_head_answers_alone_beside_any_next_word() {
    let tables = tables();
    let mut item = evidence("ФК", "AR", "про ");
    for (after, origin) in [("", AfterOrigin::None), ("курс", AfterOrigin::KeptNextWord)] {
        after.clone_into(&mut item.field.after);
        item.after_origin = origin;
        let features = extract_action_features(&item, &tables).expect("features");
        assert!(features.contains_key(&format!("{UPPER_RUSSIAN_FEATURE_PREFIX}after:{}:before:ru", origin.as_str())), "{features:?}");
        assert!(features.keys().all(|name| name.starts_with(UPPER_RUSSIAN_FEATURE_PREFIX)), "{features:?}");
    }
    // Where it opens the text the upper-case head answers beside the shared features, as before.
    let opening = extract_action_features(&evidence("РР", "HH", ""), &tables).expect("features");
    assert!(opening.keys().any(|name| name.starts_with(UPPER_FEATURE_PREFIX)) && opening.contains_key("bias"));
}

#[test]
fn a_model_fitted_before_answers_the_class_as_it_did_and_todays_by_its_head_alone() {
    let tables = Arc::new(tables());
    // The shared features wait, the head keeps.
    let (shared, kept_shared, upper) = (("bias", [0.0, 0.0, 9.0, 0.0]), ("kept|bias", [0.0, 0.0, 9.0, 0.0]), ("upperru|bias", [4.0, 0.0, 0.0, 0.0]));
    let model = |entries: Vec<(&'static str, [f64; 4])>| ContextModel::new(WeightTable::from_entries(entries), "context-v3-heads", 0.99, tables.clone());
    let before = model(vec![shared, kept_shared]);
    let today = model(vec![shared, kept_shared, upper, ("serial|bias", [4.0, 0.0, 0.0, 0.0])]);
    assert!(!before.own_classes && today.own_classes);
    let mut beside = evidence("ФК", "AR", "президент ");
    "и".clone_into(&mut beside.field.after);
    beside.after_origin = AfterOrigin::KeptNextWord;
    for item in [evidence("ФК", "AR", "президент "), beside, evidence("ФСБ", "AC<", "из "), evidence("С-300", "C-300", "системы ")] {
        assert_eq!(before.predict(&item).action, ContextAction::Wait, "{}", item.original);
        assert_eq!(today.predict(&item).action, ContextAction::Keep, "{}", item.original);
    }
    let name = evidence("С-300", "C-300", "системы ");
    assert!(today.supports_features(&extract_action_features(&name, &tables).expect("features")));
}

#[test]
fn a_head_that_answers_alone_reads_how_far_the_rest_of_the_model_leans() {
    let tables = Arc::new(tables());
    let model = |convert: f64, upper: f64| {
        // The shared features convert or keep, and the heads follow the lean.
        let entries = vec![
            ("bias", [0.0, convert, 0.0, 0.0]),
            ("upperru|seen:1:1:before:ru", [upper, 0.0, 0.0, 0.0]),
            ("upperru|lean:4:before:ru", [0.0, 7.0, 0.0, 0.0]),
            ("upperru|lean:-5:before:ru", [7.0, 0.0, 0.0, 0.0]),
            ("serial|lean:4", [0.0, 7.0, 0.0, 0.0]),
            ("serial|lean:-5", [7.0, 0.0, 0.0, 0.0]),
        ];
        ContextModel::new(WeightTable::from_entries(entries), "context-v3-lean", 0.99, tables.clone())
    };
    for item in [evidence("ФК", "AR", "президент "), evidence("С-300", "C-300", "системы ")] {
        assert_eq!(model(9.0, 0.0).predict(&item).action, ContextAction::Convert, "{}", item.original);
        assert_eq!(model(-40.0, 0.0).predict(&item).action, ContextAction::Keep, "{}", item.original);
    }
    // The lean is that of the other weights alone, not of the head's own.
    let item = evidence("ФК", "AR", "президент ");
    let read = model(9.0, 3.0).features_fitted_onto(&item).expect("features");
    assert_eq!(read.get("upperru|measure:lean:before:ru"), Some(&1.5));
    assert!(read.contains_key("upperru|lean:4:seen:1:1:before:ru"));
    assert!(read.keys().all(|name| name.starts_with(UPPER_RUSSIAN_FEATURE_PREFIX)));
    // Far off it is told as far as OWN_CLASS_LEAN_BOUND, and a question of no such class reads no lean.
    assert_eq!(model(-40.0, 0.0).features_fitted_onto(&item).expect("features").get("upperru|measure:lean:before:ru"), Some(&-2.0));
    let word = evidence("ghbdtn", "привет", "");
    assert_eq!(model(9.0, 0.0).features_fitted_onto(&word), extract_action_features(&word, &tables));
}
