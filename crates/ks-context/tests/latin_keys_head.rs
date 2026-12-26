//! The head of the keys of a Latin name typed with the Russian layout on (cycle v113): `гзч` for `upx`, `ГИб` for `UB,`, `хеуые`
//! for `[test`, which the rest of the model left, only suggested or was sure of where a rule refused the reading; and of a Russian
//! word with a slip in it left in Latin letters (`xthgp` for `черпз`). Its class, what it reads, that it speaks last and only converts, that the rule yields to its conversion alone, and that a model without its
//! weights answers as before.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::LATIN_KEYS_FEATURE_PREFIX;
use ks_context::context_action_features::{latin_keys_question, reads_typos};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::context_policy::{ContextPolicy, DecideOptions, reads_as_a_word};
use ks_context::flat_table::WeightTable;
use ks_lang::Resources;
use ks_lang::detector::DetectionDecision;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

fn resources() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"))
}

fn tables() -> Arc<TermTables> {
    Arc::new(TermTables::load(&resources().join("models")).expect("the shipped tables"))
}

const RUSSIAN: &str = "я думаю, что это ";

fn field(before: &str) -> FieldContext {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    field
}

/// A question about keys typed in the Russian layout after `before`, asked at a space.
fn asked(original: &str, alternative: &str, before: &str) -> ContextEvidence {
    let mut item = ContextEvidence::new(original, alternative, 1, field(before));
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item
}

/// A model whose rest answers every question by `rest`, with the letters of the tokens asked about known, and with the weights
/// given.
fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let mut weights = vec![("bias", rest)];
    for letters in ["source:char:1:2:гз", "target:char:1:2:up", "source:char:1:2:ги", "target:char:1:2:ub", "source:char:1:2:чб", "target:char:1:2:^x", "source:char:1:2:^ф", "target:char:1:2:^a"] {
        weights.push((letters, [0.0; 4]));
    }
    weights.extend(heads.iter().copied());
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-latin-keys", 0.99, tables.clone())
}

const LEAVE: [f64; 4] = [3.0, 0.0, 0.0, 0.0];
const CONVERT: [f64; 4] = [0.0, 9.0, 0.0, 0.0];
const KEEP: [f64; 4] = [9.0, 0.0, 0.0, 0.0];
const TURNS: [(&str, [f64; 4]); 3] = [("latinkeys|bias:few:end", CONVERT), ("latinkeys|bias:one:end", CONVERT), ("latinkeys|bias:code:end", CONVERT)];
const KEEPS: [(&str, [f64; 4]); 3] = [("latinkeys|bias:few:end", KEEP), ("latinkeys|bias:one:end", KEEP), ("latinkeys|bias:code:end", KEEP)];

/// The features of the head of a question the rest of a model leaves, without its prefix.
fn head(item: &ContextEvidence, tables: &Arc<TermTables>) -> BTreeSet<String> {
    let features = model(tables, LEAVE, &[]).last_features_fitted_onto(item, LATIN_KEYS_FEATURE_PREFIX).expect("features").expect("a question of the head");
    assert!(features.keys().all(|name| name.starts_with(LATIN_KEYS_FEATURE_PREFIX)), "{features:?}");
    features.keys().filter_map(|name| name.strip_prefix(LATIN_KEYS_FEATURE_PREFIX)).map(str::to_owned).collect()
}

#[test]
fn the_class_is_russian_letters_no_text_writes_whose_keys_type_latin_ones() {
    let tables = tables();
    for (original, alternative) in [
        ("гзч", "upx"), ("ГИб", "UB,"), ("чб", "x,"), ("хеуые", "[test"), ("С№", "C#"), ("фкпмх0ъ", "argv[0]"), ("теб", "nt,"), ("ещеб", "tot,"),
    ] {
        assert!(latin_keys_question(original, alternative, 1, RUSSIAN, &tables), "{original}");
        assert!(reads_typos(original, alternative, 1, RUSSIAN, "", &tables), "{original}");
        // The first word of a field is not of the class: it has heads of its own.
        assert!(!latin_keys_question(original, alternative, 1, "", &tables) && !latin_keys_question(original, alternative, 1, " \n", &tables), "{original}");
    }
    // A Russian word, also where its other reading is one or ends in a sign; an abbreviation written more often than the Latin one
    // of its keys, or not ten times as seldom; a name spelt in Russian letters, which no text writes in either layout; a letter alone, a sign typed alike
    // beside it or not; letters and digits alone, or with a sign at an end; keys of the English layout; both scripts in one
    // token; no Latin letter in the reading.
    for (original, alternative, group) in [
        ("привет", "ghbdtn", 1), ("учу", "exe", 1), ("об", "j,", 1), ("мб", "v,", 1), ("КП", "RG", 1), ("КПИ", "RGB", 1), ("митап", "vbnfg", 1), ("чатгптб", "xfnugn,", 1), ("с", "c", 1), ("ч", "x", 1), ("(ф", "(a", 1), ("С++", "C++", 1), ("ц4и", "w4b", 1), ("шзм6б", "ipv6,", 1), ("(ФЙ9", "(AQ9", 1), ("ghbdtn", "привет", 0), ("фa", "aa", 1), ("бю", ",.", 1), ("12", "12", 1),
    ] {
        assert!(!latin_keys_question(original, alternative, group, RUSSIAN, &tables), "{original}");
    }
}

#[test]
fn a_word_of_few_letters_is_asked_about_though_some_text_writes_its_keys() {
    let tables = tables();
    // `зн`, the keys of `py`, stand ten times in Russian text and `py` five hundred in technical: two or three letters stand there
    // now and then whatever they are. Of four, written once, they are a word.
    for (original, alternative) in [("йк", "qr"), ("зн", "py"), ("сы", "cs"), ("фы", "as"), ("псс", "gcc")] {
        assert!(latin_keys_question(original, alternative, 1, RUSSIAN, &tables), "{original}");
    }
    assert!(!latin_keys_question("вы", "ds", 1, RUSSIAN, &tables) && !latin_keys_question("тест", "ntcn", 1, RUSSIAN, &tables));
    // Two words at once are none.
    assert!(!latin_keys_question("и и", "b b", 1, RUSSIAN, &tables));
    // Nor is a word typed in a third layout.
    assert!(!latin_keys_question("гзч", "upx", 2, RUSSIAN, &tables));
    // No Russian text has anything to say for `йк`: no word, no beginning and no slip of one, though `ок` is one letter from it. `го`
    // is what is left of many a word, and a slip of `го`-something else.
    let from = |keys: &BTreeSet<String>, name: &str| keys.iter().filter(|key| key.starts_with(&format!("{name}:from:"))).count();
    let (name, scrap) = (head(&asked("йк", "qr", RUSSIAN), &tables), head(&asked("зде", "plt", RUSSIAN), &tables));
    assert_eq!((from(&name, "slips"), from(&name, "begins"), from(&name, "typed")), (0, 0, 0), "{name:?}");
    assert!(from(&scrap, "begins") > 8 && from(&name, "over") > from(&scrap, "over"), "{name:?} {scrap:?}");
    // At a stop the word may be cut short: the same facts weigh there apart.
    let mut stopped = asked("йк", "qr", RUSSIAN);
    "pause".clone_into(&mut stopped.trigger);
    let stopped = head(&stopped, &tables);
    assert!(stopped.contains("bias:few:stop") && !stopped.iter().any(|key| key.ends_with(":end")));
    // `ждут` is a letter from `дут`, and one word in fifty has a slip at most: `len` is commoner by far. A word that goes on with the
    // letters says little for them at a space and much at a stop.
    let mut begun = asked("вещ", "dto", RUSSIAN);
    let at_a_space = from(&head(&begun, &tables), "over");
    "pause".clone_into(&mut begun.trigger);
    let (known, at_a_stop) = (from(&head(&asked("дут", "len", RUSSIAN), &tables), "over"), from(&head(&begun, &tables), "over"));
    assert!(known > 3 && at_a_space > at_a_stop, "{known} {at_a_space} {at_a_stop}");
}

#[test]
fn a_russian_word_with_a_slip_left_in_latin_letters_is_of_the_class_too() {
    let tables = tables();
    // `через` with two letters swapped, typed on where the program left the English layout; a word nobody writes at all.
    for (original, alternative) in [("xthtp", "череp"), ("ghbdtn", "привет"), ("the", "еру"), ("docker", "вщслук")] {
        assert!(!latin_keys_question(original, alternative, 0, "открой Chrome ", &tables), "{original}");
    }
    for (original, alternative) in [("xthgp", "черпз"), ("dctuulf", "всеггда"), ("n;t", "тже"), ("rfdfhlsi", "кавардыш")] {
        assert!(latin_keys_question(original, alternative, 0, "открой Chrome ", &tables), "{original}");
        // Nothing Russian in the line, or nothing at all: no reason to read it so.
        assert!(["", "open Chrome ", "открой\nChrome "].iter().all(|before| !latin_keys_question(original, alternative, 0, before, &tables)), "{original}");
    }
    let mut item = ContextEvidence::new("xthgp", "черпз", 0, field("открой Chrome "));
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    let keys = head(&item, &tables);
    for told in ["bias:back:end", "case:lower:back:end", "letters:5:back:end", "previous:en::back:end", "among:1:code:0:back:end"] {
        assert!(keys.contains(told), "{told}: {keys:?}");
    }
    let from = |name: &str| keys.iter().filter(|key| key.starts_with(&format!("{name}:from:"))).count();
    assert!(from("slips") > 8 && from("own") == 0 && from("over") == from("slips"), "{keys:?}");
    let turns = [("latinkeys|bias:back:end", CONVERT)];
    let said = model(&tables, LEAVE, &turns).predict(&item);
    assert_eq!((said.action, said.latin_name), (ContextAction::Convert, true));
}

#[test]
fn a_reading_with_a_sign_where_no_word_has_one_is_no_word() {
    assert!(reads_as_a_word("гзч", "upx") && reads_as_a_word("ювшые", ".dist") && reads_as_a_word("вщтэе", "don't") && reads_as_a_word("ыевЖЖыцфз", "std::swap"));
    // A word in brackets, and one that opens with a bracket alone, as half the Russian words on `х` do, or closes with another.
    assert!(reads_as_a_word("хсщвуъ", "[code]") && reads_as_a_word("ХзкщоусеЪ", "{project}") && reads_as_a_word("хсщвуъб", "[code],"));
    assert!(!reads_as_a_word("хеуые", "[test") && !reads_as_a_word("хорошо", "[jhjij") && !reads_as_a_word("хгзЪ", "[up}"));
    assert!(!reads_as_a_word("ГИб", "UB,") && !reads_as_a_word("учеб", "ext,"));
    // A token typed with a digit or a sign in it is judged by no such rule.
    assert!(reads_as_a_word("фкпмх0ъ", "argv[0]"));
}

#[test]
fn the_head_reads_the_counts_of_both_readings_and_what_stands_around() {
    let tables = tables();
    let keys = head(&asked("ГИб", "UB,", RUSSIAN), &tables);
    for told in ["bias:few:end", "opens:none:few:end", "closes:,:few:end", "case:upper:few:end", "letters:2:few:end", "previous:ru::few:end", "among:0:code:0:few:end", "echo:0:0:few:end", "after:none:none:few:end", "boundary:space::few:end"] {
        assert!(keys.contains(told), "{told}: {keys:?}");
    }
    assert!(keys.iter().any(|name| name.starts_with("lean:")) && keys.contains("measure:lean:few:end"), "{keys:?}");
    // `еще` is what is left of `ещеб` without the key of the comma; no word begins with `ещеб`, and many with `теб`.
    let from = |keys: &BTreeSet<String>, name: &str| keys.iter().filter(|key| key.starts_with(&format!("{name}:from:"))).count();
    let (cut, signed) = (head(&asked("теб", "nt,", RUSSIAN), &tables), head(&asked("ещеб", "tot,", RUSSIAN), &tables));
    assert!(from(&cut, "begins") > 8 && from(&signed, "begins") == 0, "{cut:?} {signed:?}");
    assert!(from(&signed, "stem") > 8 && from(&cut, "stem") > 0, "{cut:?} {signed:?}");
    // One letter with a sign is read by itself, and letters with signs between them by the rarest word among them.
    let letter = head(&asked("чб", "x,", "значение "), &tables);
    assert!(letter.contains("letter:x:one:end") && letter.contains("closes:,:one:end"), "{letter:?}");
    let code = head(&asked("фкпмх0ъ", "argv[0]", "в "), &tables);
    assert!(code.contains("bias:code:end") && code.contains("closes:]:code:end"), "{code:?}");
    // A word opened by a sign, and no word before it but signs.
    let opened = head(&asked("хеуые", "[test", "( "), &tables);
    assert!(["opens:[:word:end", "closes:none:word:end", "previous:none:(:word:end"].iter().all(|told| opened.contains(*told)), "{opened:?}");
    // What stands earlier in the text, a number before the token, and a next word it is asked again beside.
    let mut again = asked("гзч", "upx", "через upx = 5 ");
    "и".clone_into(&mut again.field.after);
    again.after_origin = AfterOrigin::KeptNextWord;
    let again = head(&again, &tables);
    assert!(["echo:1:0:few:end", "previous:number::few:end", "among:1:code:1:few:end", "after:kept_next_word:ru:few:end"].iter().all(|told| again.contains(*told)), "{again:?}");
    // By how much a key of the token is likelier in one layout, where the orthotactic model says so.
    let mut judged = asked("чб", "x,", "в ");
    (judged.ortho_typed_mean, judged.ortho_other_mean) = (Some(-4.5), Some(-2.0));
    let judged = head(&judged, &tables);
    assert!(judged.contains("ortho:-3:one:end") && letter.contains("ortho:na:one:end"), "{judged:?}");
}

#[test]
fn the_head_speaks_last_and_only_converts() {
    let tables = tables();
    // The answer, and whether it is the head's.
    let answer = |item: &ContextEvidence, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        let said = model(&tables, rest, heads).predict(item);
        (said.action, said.latin_name)
    };
    let (name, signed) = (asked("гзч", "upx", RUSSIAN), asked("ГИб", "UB,", RUSSIAN));
    let (own, rests, kept) = ((ContextAction::Convert, true), (ContextAction::Convert, false), (ContextAction::Keep, false));
    assert_eq!((answer(&name, LEAVE, &TURNS), answer(&name, LEAVE, &KEEPS), answer(&name, LEAVE, &[])), (own, kept, kept));
    // What the rest converts is not put to the head, but for a reading a rule would refuse: unconfirmed, it is the rest's still.
    assert_eq!((answer(&name, CONVERT, &TURNS), answer(&signed, CONVERT, &KEEPS)), (rests, rests));
    assert_eq!((answer(&signed, CONVERT, &TURNS), answer(&signed, CONVERT, &[])), (own, rests));
    // Nor is the first word of a field, or one letters are typed into.
    assert_eq!(answer(&asked("гзч", "upx", ""), LEAVE, &TURNS), kept);
    let within = ContextEvidence { inside: true, ..name.clone() };
    assert_eq!((answer(&within, LEAVE, &TURNS), model(&tables, LEAVE, &[]).last_lean_fitted_onto(&within, LATIN_KEYS_FEATURE_PREFIX).expect("no question")), (kept, None));
    // Nor is a word of the dictionary, though the head learns on it; one of few letters is.
    let (word, short) = (ContextEvidence { source_known: true, ..asked("иудею", "belt.", RUSSIAN) }, ContextEvidence { source_known: true, ..name.clone() });
    assert_eq!((answer(&word, LEAVE, &TURNS), answer(&short, LEAVE, &TURNS)), (answer(&word, LEAVE, &[]), own));
    assert!(!answer(&word, LEAVE, &TURNS).1);
    assert!(model(&tables, LEAVE, &[]).last_lean_fitted_onto(&word, LATIN_KEYS_FEATURE_PREFIX).expect("a question").is_some());
    // The head is fitted onto the questions it is asked: how far the rest leans in them.
    let lean = |item: &ContextEvidence, rest: [f64; 4]| model(&tables, rest, &[]).last_lean_fitted_onto(item, LATIN_KEYS_FEATURE_PREFIX).expect("a lean");
    assert!(lean(&name, LEAVE).is_some_and(|lean| (lean + 3.0).abs() < 1e-9) && lean(&signed, CONVERT).is_some_and(|lean| lean > 8.0));
    assert_eq!((lean(&name, CONVERT), lean(&asked("привет", "ghbdtn", RUSSIAN), LEAVE)), (None, None));
    // A fit of the other heads reads such a question as they do, and this head reads none of what the rest converts.
    let onto = model(&tables, LEAVE, &[]);
    assert!(onto.features_fitted_onto(&name).expect("features").keys().all(|feature| !feature.starts_with(LATIN_KEYS_FEATURE_PREFIX)));
    assert_eq!(model(&tables, CONVERT, &[]).last_features_fitted_onto(&name, LATIN_KEYS_FEATURE_PREFIX), Ok(None));
}

#[test]
fn the_rule_on_a_reading_that_is_no_word_yields_to_the_head_alone() {
    let (resources, tables) = (Resources::new(resources()), tables());
    let detector = resources.language_detector(&["en_US", "ru_RU"]).expect("the detector");
    let mut policy = ContextPolicy::new(&resources, None, None, None);
    // What the policy makes of keys typed in the Russian layout with a model of the weights given.
    let mut decided = |original: &str, reading: &str, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]| {
        policy.model = Some(model(&tables, rest, heads));
        let score = detector.model_for(1).expect("the second model").score(original);
        let baseline = DetectionDecision::new(false, original, reading, 1, 0, 0.9, "test", score.clone(), score);
        let options = DecideOptions { field_override: Some(field("пусть есть ")), boundary_text: " ", ..DecideOptions::default() };
        let result = policy.decide(&baseline, reading, 0, &detector, "space", "assist", &options).expect("a decision");
        (result.decision.should_convert, result.fallback_reason)
    };
    assert_eq!(decided("ГИб", "UB,", CONVERT, &[]), (false, "replacement_not_a_word".to_owned()));
    for (keys, reading) in [("ГИб", "UB,"), ("чб", "x,"), ("гзч", "upx")] {
        assert_eq!(decided(keys, reading, LEAVE, &TURNS), (true, String::new()), "{keys}");
        assert!(!decided(keys, reading, LEAVE, &KEEPS).0, "{keys}");
    }
    assert_eq!(decided("ГИб", "UB,", CONVERT, &TURNS), (true, String::new()));
    assert!(!decided("ГИб", "UB,", CONVERT, &KEEPS).0);
    // A letter alone or with digits is not of its class, and the rule on it stands.
    assert!(!decided("ч", "x", CONVERT, &TURNS).0 && !decided("ф81", "a81", CONVERT, &TURNS).0);
}
