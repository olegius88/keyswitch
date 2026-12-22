//! The second look at a word that opens with a capital letter or has a sign of a sentence at its end (cycle v106): its class,
//! what it reads, that it moves the answer of the rest of the model either way and only in its class, and that a model fitted
//! before answers as it did.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::SECOND_FEATURE_PREFIX;
use ks_context::context_action_features::{extract_action_features, in_code_brackets, second_question};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

fn tables() -> TermTables {
    TermTables::load(&PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))).expect("the shipped tables")
}

/// A word asked at a pause with nothing typed after it.
fn asked(original: &str, alternative: &str, before: &str) -> ContextEvidence {
    let mut field = FieldContext::new("telegram", "1");
    field.role = FieldRole::Text;
    before.clone_into(&mut field.before);
    let group = i64::from(!original.chars().any(|character| character.is_ascii_alphabetic()));
    let mut item = ContextEvidence::new(original, alternative, group, field);
    "pause".clone_into(&mut item.trigger);
    item
}

/// A model of these weights, with the letters of `Куй` and `Req` known.
fn model(entries: &[(&'static str, [f64; 4])], tables: &Arc<TermTables>) -> ContextModel {
    let letters = [("source:char:1:2:уй", [0.0; 4]), ("target:char:1:2:eq", [0.0; 4])];
    ContextModel::new(WeightTable::from_entries(entries.iter().copied().chain(letters)), "context-v3-second", 0.99, tables.clone())
}

/// The second look's features of a question beside `model`, without their prefix.
fn look(model: &ContextModel, item: &ContextEvidence) -> BTreeSet<String> {
    model.features_fitted_onto(item).expect("features").keys().filter_map(|name| name.strip_prefix(SECOND_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_a_word_with_a_capital_first_or_a_sign_of_a_sentence_at_its_end() {
    for (original, alternative, before, tail) in [
        ("Куй", "Req", "", ""), ("Dj", "Во", "МС для ", ""), ("bdf/", "ива.", "", ""), ("движ", "ldb;", "", "."), ("ефю", "ta.", "", ""), ("X;eney", "Чжутун", "Ue ", ""),
        // A word in capitals opens the field with a sign after it, or stands in Russian letters after an English word.
        ("ШВ", "ID", "", "."), ("ЩЫ", "OS", "vs ", ""), ("МЗТ", "VPN", "Using a ", ""),
        // Two capitals first: Shift held a letter too long.
        ("GHbdtn", "ПРивет", "", ""), ("ПРивет", "GHbdtn", "", "."),
        // An abbreviation that ends in two capitals after a small letter, in either layout.
        ("КазССР", "RfpCCH", "", ""), ("EhAJ", "УрФО", "в ", ""), ("MySQL", "ЬнЫЙД", "", ","),
    ] {
        assert!(second_question(original, alternative, before, tail, "", AfterOrigin::None, false), "{original} {before:?} {tail:?}");
    }
    for (original, alternative, before, tail) in [
        // Small letters and no sign; a hyphen is none of a sentence.
        ("привет", "ghbdtn", "", ""), ("ghbdtn", "привет", "", "-"),
        // One letter in both readings, a digit, and the sign of a mail address.
        ("D", "В", "", ""), ("Ш", "I", "", "."), ("Ф4", "A4", "", "."), ("info@", "штащ\"", "", ""),
        // A word in capitals with nothing typed after it, after a word of its own layout, or in Latin letters after a Russian
        // word.
        ("ШВ", "ID", "", ""), ("UB,", "ГИб", "", ""), ("ШВ", "ID", "мой ", "."), ("PR", "ЗК", "the ", "."), ("PR", "ЗК", "открыл ", "."), ("PC", "ЗС", "это ", ""),
        // One capital after a small letter, in either layout, and a word typed with Caps Lock on.
        ("GhBdtn", "ПрИвет", "", ""), ("ПрИвет", "GhBdtn", "", "."), ("YouTube", "НщгЕгиу", "", ""), ("пРИВЕТ", "gHBDTN", "", ""),
        // A tag and a placeholder of code, and one word said twice with a hyphen.
        ("<b>", "БиЮ", "Москва, ", ""), ("{Name}", "ХТфьуЪ", "", "."), ("Re-re", "Ку-ку", "", ""), ("Nen-nen", "Тут-тут", "", "."),
    ] {
        assert!(!second_question(original, alternative, before, tail, "", AfterOrigin::None, false), "{original} {before:?} {tail:?}");
    }
}

#[test]
fn a_token_stands_in_the_brackets_of_code_between_one_that_opens_and_the_one_that_closes_it() {
    for token in ["<b>", "<br>", "{x}", "{{x}}"] {
        assert!(in_code_brackets(token), "{token}");
    }
    // A bracket at one end, two that are no pair, nothing between them, and round brackets, which prose has.
    for token in ["<b", "b>", "<b}", "<>", "{}", "(b)", "[b]", "b"] {
        assert!(!in_code_brackets(token), "{token}");
    }
    // Two parts that differ, or more of them than two, are a name (`Bu-to`), which the look reads.
    assert!(second_question("Re-rf", "Ку-ка", "", "", "", AfterOrigin::None, false) && second_question("Re-re-re", "Ку-ку-ку", "", "", "", AfterOrigin::None, false));
}

#[test]
fn a_word_in_small_letters_is_of_the_class_only_where_it_opens_the_field_before_its_converted_neighbour() {
    let asked = |before: &str, after: &str, origin: AfterOrigin, revisit: bool| second_question("ьфву", "made", before, "", after, origin, revisit);
    // The first word of a field, beside the next one as it was converted or as it stands.
    assert!(asked("", "in", AfterOrigin::PlannedNextConversion, false) && asked("", "in", AfterOrigin::Field, false));
    // With a word before it, with nothing read after it, or beside a next word typed as meant.
    assert!(!asked("это ", "in", AfterOrigin::PlannedNextConversion, false) && !asked("", "", AfterOrigin::Field, false) && !asked("", "in", AfterOrigin::KeptNextWord, false));
    // Nor a word of two letters, nor a converted one asked again: only as a word of a sentence is that one of the class.
    assert!(!second_question("ja", "оф", "", "", "прил", AfterOrigin::PlannedNextConversion, false) && !asked("", "in", AfterOrigin::Field, true));
    // Nor one in capitals: the rest of the model converts `RNHE` before `говорит`, and the look took it back.
    assert!(!second_question("RNHE", "КТРУ", "", "", "говорит", AfterOrigin::PlannedNextConversion, false));
    assert!(second_question("Умут", "Even", "", "", "Исмаил", AfterOrigin::Field, true) && second_question("Dj", "Во", "МС для ", "", "время", AfterOrigin::PlannedNextConversion, true));
}

#[test]
fn the_look_reads_the_rest_of_the_model_again_its_lean_and_the_facts_of_the_word() {
    let tables = Arc::new(tables());
    let mut item = asked("Рука", "Herf", "Старая пословица: ");
    item.source_known = true;
    let base = model(&[("bias", [0.0, 4.5, 0.0, 0.0])], &tables);
    let read = look(&base, &item);
    for told in [
        "bias", "source:char:1:2:ук", "~bias:direction:1", "~lean:4:direction:1", "~run:2:0:direction:1", "~known:10:direction:1", "~capitals:first:direction:1", "~letters:4:direction:1",
        "~sign:none:direction:1", "~trigger:pause:direction:1", "~next:none:none:direction:1", "~again:0:direction:1", "~known:10:lean:1:direction:1", "~run:2:0:known:10:direction:1",
        "~run:2:0:known:10:capitals:first:letters:4:direction:1", "~run:2:0:known:10:sign:none:trigger:pause:next:none:none:direction:1", "~ortho:na:direction:1",
    ] {
        assert!(read.contains(told), "{told}: {read:?}");
    }
    // Where the capitals of a word are.
    for (word, other, told) in [
        ("привет.", "ghbdtny", "none"), ("Привет", "Ghbdtn", "first"), ("АИШю", "FBI.", "inside"), ("ПРивет", "GHbdtn", "two"),
    ] {
        let read = look(&base, &asked(word, other, ""));
        assert!(read.contains(&format!("~capitals:{told}:direction:1")), "{word} {told}: {read:?}");
    }
    let mut capitals = asked("ШВ", "ID", "");
    ".".clone_into(&mut capitals.literal_tail);
    assert!(look(&base, &capitals).contains("~capitals:all:direction:1"), "{:?}", look(&base, &capitals));
    let features = base.features_fitted_onto(&item).expect("features");
    assert_eq!(features.get("second|~measure:lean:direction:1"), Some(&0.45));
    // Every feature of the rest of the model stands beside its copy, which holds its value.
    let plain = extract_action_features(&item, &tables).expect("features");
    assert!(plain.iter().all(|(name, value)| features.get(name) == Some(value) && features.get(&format!("{SECOND_FEATURE_PREFIX}{name}")) == Some(value)));
    assert_eq!(base.second_lean_fitted_onto(&item).expect("an answer"), Some(4.5));
    // A word the model converts is not looked at again: its frame has no feature of the second look. The model knows the letters
    // of `Куй` and `Req` (`model`), and without them it would only suggest, which is looked at again.
    let sure = model(&[("bias", [0.0, 9.0, 0.0, 0.0])], &tables);
    let known = asked("Куй", "Req", "Старая пословица: ");
    assert_eq!(sure.second_lean_fitted_onto(&known).expect("an answer"), None);
    assert!(look(&sure, &known).is_empty());
    assert_eq!(sure.second_lean_fitted_onto(&item).expect("an answer"), Some(9.0));
    // A sign that is a letter of the other reading, one typed after the word, and one that is a letter of the typed reading.
    let sign = |item: &ContextEvidence, told: &str| assert!(look(&base, item).contains(told), "{told}: {:?}", look(&base, item));
    sign(&asked("bdf/", "ива.", ""), "~sign:none:direction:0");
    sign(&asked("ефю", "ta.", ""), "~sign:typed:direction:1");
    sign(&asked("Pf,eli", "Забудь", ""), "~sign:read:direction:0");
    let mut signed = asked("движ", "ldb;", "");
    ".".clone_into(&mut signed.literal_tail);
    sign(&signed, "~sign:after:direction:1");
    // Letter order read by the orthotactic model, the word after it, and a question asked again; the words before it are
    // Russian, one of them in capitals.
    let mut beside = asked("Dj", "Во", "МС для ");
    (beside.ortho_typed_mean, beside.ortho_other_mean) = (Some(-4.0), Some(-1.5));
    "время".clone_into(&mut beside.field.after);
    beside.after_origin = AfterOrigin::Field;
    beside.revisit = true;
    let read = look(&base, &beside);
    assert!(["~ortho:-3:direction:0", "~next:field:ru:direction:0", "~again:1:direction:0", "~run:0:2:direction:0"].iter().all(|told| read.contains(*told)), "{read:?}");
}

#[test]
fn the_look_moves_an_answer_over_the_threshold_or_back_and_only_in_its_class() {
    let tables = Arc::new(tables());
    let (title, small) = (asked("Куй", "Req", ""), asked("куй", "req", ""));
    let answer = |entries: &[(&'static str, [f64; 4])], item: &ContextEvidence| {
        let answer = model(entries, &tables).predict(item);
        (answer.action, answer.doubted)
    };
    let leaning = ("bias", [0.0, 9.0, 0.0, 0.0]);
    // Without its weights every word is answered as before.
    assert!(!model(&[leaning], &tables).looks_twice);
    assert_eq!(answer(&[leaning], &title), (ContextAction::Convert, false));
    // With them a word of its class that the rest converts is converted still: it is not looked at again. One a step under the
    // threshold goes back or is held for the next word, and one outside the class is answered by the rest.
    let back = ("second|~bias:direction:1", [18.0, 0.0, 0.0, 0.0]);
    assert!(model(&[leaning, back], &tables).looks_twice);
    assert_eq!(answer(&[leaning, back], &title), (ContextAction::Convert, false));
    // One the rest converts with doubt, at p 0.998, is looked at again (cycle v108: `Эша`, `Сунув`).
    let doubted = ("bias", [0.0, 7.5, 0.0, 0.0]);
    assert_eq!(answer(&[doubted], &title), (ContextAction::Convert, false));
    assert_eq!(answer(&[doubted, back], &title), (ContextAction::Keep, false));
    let short = ("bias", [0.0, 2.0, 0.0, 0.0]);
    assert_eq!(answer(&[short, back], &title), (ContextAction::Keep, false));
    assert_eq!(answer(&[short, back], &small), (ContextAction::Suggest, false));
    assert_eq!(answer(&[short, ("second|~bias:direction:1", [0.0, 0.0, 18.0, 0.0])], &title), (ContextAction::Wait, false));
    // Or over it.
    assert_eq!(answer(&[short], &title), (ContextAction::Suggest, false));
    assert_eq!(answer(&[short, ("second|bias", [0.0, 7.0, 0.0, 0.0])], &title), (ContextAction::Convert, false));
    // A suggestion that leans to the keys as typed is settled by no detector; one that leans to the other layout may be.
    assert_eq!(answer(&[short, ("second|bias", [2.5, 0.0, 0.0, 0.0])], &title), (ContextAction::Suggest, true));
    // Nor does letter order alone settle one: the second look has read it.
    let leans = [short, ("second|bias", [1.0, 0.0, 0.0, 0.0])];
    let mut detected = title.clone();
    detected.baseline_convert = true;
    assert_eq!((answer(&leans, &title), answer(&leans, &detected)), ((ContextAction::Suggest, true), (ContextAction::Suggest, false)));
    // Outside the class a keep the model is unsure of is as it was.
    assert_eq!(answer(&[("bias", [0.5, 0.0, -9.0, -9.0]), ("second|bias", [0.0, 9.0, 0.0, 0.0])], &small), (ContextAction::Suggest, false));
}

#[test]
fn a_question_a_head_answers_alone_is_not_looked_at_twice() {
    let tables = Arc::new(tables());
    // `Зк` after a Russian word is a clipped one, which its head answers: it takes the leaning back.
    let item = asked("Зк", "Pr", "открыл ");
    let both = model(&[("bias", [0.0, 9.0, 0.0, 0.0]), ("serial|bias", [1.0, 0.0, 0.0, 0.0]), ("clipped|bias", [9.0, 0.0, 0.0, 0.0]), ("second|bias", [0.0, 30.0, 0.0, 0.0])], &tables);
    assert!(second_question("Зк", "Pr", "открыл ", "", "", AfterOrigin::None, false));
    assert!(both.leaning_fitted_onto(&item).expect("an answer").is_some() && look(&both, &item).is_empty());
    let answer = both.predict(&item);
    assert_ne!(answer.action, ContextAction::Convert, "{answer:?}");
}
