//! The head that takes a conversion back (cycle v121): `НГЧ-3` the rest of the model made `YUX-3` of, `чеез` it made `xttp`. Which words it is
//! asked about, what it reads, and that a word goes back only where it is sure of that.

use ks_backend::{FieldContext, FieldRole};
use ks_context::constants::TAKE_BACK_FEATURE_PREFIX;
use ks_context::context_action_features::{learned_both_ways, take_back_question};
use ks_context::context_model::{AfterOrigin, ContextAction, ContextEvidence, ContextModel, TermTables};
use ks_context::flat_table::WeightTable;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

const CONVERT: [f64; 4] = [0.0, 9.0, 0.0, 0.0];
const KEEP: [f64; 4] = [30.0, 0.0, 0.0, 0.0];
/// Leaning to the word as typed, and no surer of it than two to one.
const DOUBT: [f64; 4] = [0.7, 0.0, -9.0, -9.0];
/// Letters of the tokens asked about, so that the rest of the model is sure of its answer.
const LETTERS: [&str; 24] = [
    "source:char:1:2:рв", "target:char:1:2:hd", "source:char:1:2:нг", "target:char:1:2:yu", "source:char:1:2:мы", "target:char:1:2:vs",
    "source:char:1:2:пв", "target:char:1:2:gd", "source:char:1:2:ук", "target:char:1:2:er", "source:char:1:2:гт", "target:char:1:2:un",
    "source:char:1:2:щ-", "target:char:1:2:o-", "source:char:0:2:hr", "target:char:0:2:рк", "source:char:0:2:in", "target:char:0:2:шт",
    "source:char:1:2:цы", "target:char:1:2:ws", "source:char:1:2:че", "target:char:1:2:xt", "source:char:1:2:ка", "target:char:1:2:rf",
];

fn tables() -> Arc<TermTables> {
    let resources = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources"));
    Arc::new(TermTables::load(&resources.join("models")).expect("the shipped tables"))
}

fn asked(original: &str, alternative: &str, group: i64, before: &str) -> ContextEvidence {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    let mut item = ContextEvidence::new(original, alternative, group, field);
    "space".clone_into(&mut item.trigger);
    " ".clone_into(&mut item.boundary_text);
    item
}

fn model(tables: &Arc<TermTables>, rest: [f64; 4], heads: &[(&'static str, [f64; 4])]) -> ContextModel {
    let weights: Vec<(&str, [f64; 4])> = std::iter::once(("bias", rest)).chain(LETTERS.map(|name| (name, [0.0; 4]))).chain(heads.iter().copied()).collect();
    ContextModel::new(WeightTable::from_entries(weights), "context-v3-take-back", 0.99, tables.clone())
}

#[test]
fn it_is_asked_about_a_word_of_two_letters_or_more() {
    for (original, wanted) in [("РВК", true), ("Шу", true), ("НГЧ-3", true), ("300-кг", true), ("Щ-213", true), ("к", false), ("5к", false), ("и и", false), ("12", false), ("ц4и", false), ("ЕТ25", false)] {
        assert_eq!(take_back_question(&asked(original, "", 1, "")), wanted, "{original}");
    }
    // And no letter alone: `Т` is a variable `N` far oftener than an initial.
    for (original, before) in [("Т", "прошло "), ("С№", "язык "), ("Щ", ""), ("в", "мы ")] {
        assert!(!take_back_question(&asked(original, "", 1, before)), "{before}{original}");
    }
    // Typed with the English layout on it is asked about capitals: a name, one with a number, and one letter alone inside a Russian sentence.
    for (original, before, wanted) in [
        ("ITG", "десятка в ", true), ("F-19", "", true), (",HR", "", true), ("Ibn", "", false), ("B", "в здании Конкорса ", true), ("J,", "работает только ", true),
        ("B", "сначала, ", true), ("D", "", false), ("D", "Точка. ", false), ("D", "в (", false), ("D", "file ", false), ("b", "мы ", false), ("A54", "телефон ", false),
    ] {
        assert_eq!(take_back_question(&asked(original, "", 0, before)), wanted, "{before}{original}");
    }
    assert!(!take_back_question(&asked("ITG", "", 2, "десятка в ")));
    // Nor about one letter where the caret was put before it: a name it is asked about there as well.
    assert_eq!(["B", "ITG"].map(|original| take_back_question(&ContextEvidence { placed: true, ..asked(original, "", 0, "в здании Конкорса ") })), [false, true]);
    // A quote that closes what none opened says that the first letter is one: `"l"` typed for a command, and no name in quotes.
    let quoted = |original: &str, alternative: &str, boundary: &str, before: &str| take_back_question(&ContextEvidence { boundary_text: boundary.to_owned(), ..asked(original, alternative, 1, before) });
    assert_eq!([quoted("Эд", "\"l", "\"", "команды "), quoted("Эд\"", "\"l@", "", "команды ")], [false; 2]);
    assert_eq!([quoted("Эд", "\"l", "\"", "фильм \""), quoted("Эд", "\"l", ",", "это "), quoted("Шу", "Ie", "\"", "это "), quoted("\"Эд", "\"\"l", "\"", "фильм ")], [true; 4]);
    // Nor is a word the program itself had put into the Russian layout, which the conversion gives back as typed.
    assert!(!take_back_question(&ContextEvidence { returns: true, ..asked("Шит", "Ibn", 1, "") }));
    // Nor is a conversion that was made, asked about again beside the next word.
    assert!(!take_back_question(&ContextEvidence { revisit: true, ..asked("ТИС", "NBC", 1, "") }));
    // Letters typed inside a word that stood there say nothing of the word.
    assert!(!take_back_question(&ContextEvidence { inside: true, ..asked("РВК", "HDR", 1, "") }));
}

#[test]
fn a_conversion_of_a_token_whose_own_head_learned_both_readings_stands() {
    let tables = tables();
    let learned = |original: &str, alternative: &str| learned_both_ways(&asked(original, alternative, 1, ""), &tables).expect("whole tables");
    // A short word both languages write, and words joined by a hyphen.
    for (original, alternative) in [("ин", "by"), ("Фе", "At"), ("сс", "cc"), ("пше-ВО", "git-DJ")] {
        assert!(learned(original, alternative), "{original}");
    }
    // The full stops of a name of a file join words as well; another sign for a letter joins none.
    for (original, alternative, wanted) in [("ьн-фззюоы", "my-app.js", true), ("Пьер-Этьен", "Gmth-\"nmty", false), ("хэ-тэ-тэ-п", "['-n'-n'-g", false), ("ЭЛ-ЭЛЬФ", "\"K-\"KMA", false)] {
        assert_eq!(learned(original, alternative), wanted, "{original}");
    }
    // In capitals where texts write the other reading so and never this one.
    for (original, alternative, wanted) in [("ВУМ", "DEV", true), ("ОЗН.", "JPY/", true), ("ПВ", "GD", false), ("УКСС", "ERCC", false), ("НГЧ-3", "YUX-3", false)] {
        assert_eq!(learned_both_ways(&asked(original, alternative, 1, "отдел "), &tables).expect("whole tables"), wanted, "{original}");
    }
    for (before, wanted) in [("С XI-XII ", false), ("в 1941-1945, ", false), ("в наших ", true)] {
        assert_eq!(learned_both_ways(&asked("вв", "dd", 1, before), &tables).expect("whole tables"), wanted, "{before}");
    }
    // In capitals it is an abbreviation, no Russian prose holds `шу`, and one whose Latin reading is rare may be a slip.
    for (original, alternative) in [("СС", "CC"), ("Шу", "Ie"), ("чем", "xtv"), ("НГЧ-3", "YUX-3"), ("чеез", "xttp")] {
        assert!(!learned(original, alternative), "{original}");
    }
    let keep = model(&tables, CONVERT, &[("takeback|bias:small", KEEP)]);
    for (original, alternative, action) in [("Цыб", "Ws,", ContextAction::Suggest), ("мы", "vs", ContextAction::Convert)] {
        assert_eq!(keep.predict(&asked(original, alternative, 1, "")).action, action, "{original}");
    }
}

#[test]
fn a_word_goes_back_only_where_the_head_is_sure() {
    let tables = tables();
    let (abbreviation, name) = (asked("РВК", "HDR", 1, "служит в "), asked("Цыб", "Ws,", 1, ""));
    for (item, bias) in [(&abbreviation, "takeback|bias:capitals"), (&name, "takeback|bias:small")] {
        let action = |heads: &[(&'static str, [f64; 4])]| model(&tables, CONVERT, heads).predict(item).action;
        assert_eq!(action(&[]), ContextAction::Convert, "{bias}");
        // At its own space it waits for the next word; beside that word, or where another key ended it, it stays for good.
        let sure = |item: &ContextEvidence| model(&tables, CONVERT, &[(bias, KEEP)]).predict(item);
        assert!((sure(item).action, sure(item).doubted) == (ContextAction::Suggest, true), "{bias}");
        let field = FieldContext { after: " уже".to_owned(), ..item.field.clone() };
        let beside = ContextEvidence { after_origin: AfterOrigin::Field, field, ..item.clone() };
        let ended = ContextEvidence { trigger: "enter".to_owned(), ..item.clone() };
        assert_eq!([sure(&beside).action, sure(&ended).action], [ContextAction::Keep; 2], "{bias}");
        assert_eq!((action(&[(bias, DOUBT)]), action(&[(bias, CONVERT)])), (ContextAction::Convert, ContextAction::Convert), "{bias}");
        // A word the rest leaves is none of its questions.
        assert_ne!(model(&tables, KEEP, &[(bias, CONVERT)]).predict(item).action, ContextAction::Convert, "{bias}");
        let lean = |rest: [f64; 4]| model(&tables, rest, &[]).last_lean_fitted_onto(item, TAKE_BACK_FEATURE_PREFIX).expect("a lean");
        assert!(lean(CONVERT).is_some_and(|lean| lean > 8.0) && lean(KEEP).is_none(), "{bias}");
    }
    // What the head of short words of both languages converts itself stands: it learned both readings.
    let short = asked("мы", "vs", 1, "открой проект в ");
    let short = |heads: &[(&'static str, [f64; 4])]| model(&tables, [3.0, 0.0, 0.0, 0.0], heads).predict(&short).action;
    assert_eq!(short(&[("fewkeys|bias", CONVERT), ("takeback|bias:small", KEEP)]), ContextAction::Convert);
    // Not so in capitals, which are abbreviations; and typed with the English layout on, a suggestion of the rest is asked about too.
    let capitals = asked("ЦС", "WC", 1, "чемпионка ");
    let converts = [("fewkeys|bias", CONVERT), ("takeback|bias:capitals", KEEP)];
    assert_eq!(model(&tables, [3.0, 0.0, 0.0, 0.0], &converts).predict(&capitals).action, ContextAction::Suggest);
    // Typed with the Russian layout on, a suggestion comes to a conversion where the detector converts the word (`дудук` for `leler`), and the head is asked.
    for (converts, wanted) in [(true, (ContextAction::Suggest, true)), (false, (ContextAction::Suggest, false))] {
        let word = ContextEvidence { baseline_convert: converts, ..asked("чеез", "xttp", 1, "") };
        let said = model(&tables, [0.0, 0.0, 0.0, 9.0], &[("takeback|bias:small", KEEP)]).predict(&word);
        assert_eq!((said.action, said.taken_back), wanted, "{converts}");
    }
    let letter = asked("B", "И", 0, "в здании Конкорса ");
    let suggested = model(&tables, [0.0, 0.0, 0.0, 9.0], &[("takeback|bias:latin", KEEP)]).predict(&letter);
    assert!((suggested.action, suggested.doubted) == (ContextAction::Suggest, true), "{suggested:?}");
}

/// What is read of the capitals inside a word.
fn capitals_of(read: &BTreeSet<String>) -> String {
    let named = read.iter().find(|name| name.starts_with("capitals:") && name.matches(':').count() == 2).expect("read of every word");
    named.split(':').nth(1).expect("a fact").to_owned()
}

#[test]
fn it_reads_the_word_its_letters_and_how_often_texts_write_either_reading() {
    let tables = tables();
    let head = |item: &ContextEvidence| -> BTreeSet<String> {
        let features = model(&tables, CONVERT, &[]).last_features_fitted_onto(item, TAKE_BACK_FEATURE_PREFIX).expect("features").unwrap_or_else(|| panic!("no question of the head: {}", item.original));
        features.keys().map(|name| name.strip_prefix(TAKE_BACK_FEATURE_PREFIX).expect("of the head alone").to_owned()).collect()
    };
    let read = head(&asked("РВК,", "HDR,", 1, "служит в "));
    for name in ["bias", "word:рвк:upper", "spelling:р", "spelling:^р", "spelling:вк", "case:upper:0", "letters:3", "opens:0", "ended:space:0", "signs:0"] {
        assert!(read.contains(&format!("{name}:capitals")), "{name}: {read:?}");
    }
    let number = head(&asked("НГЧ-3", "YUX-3", 1, ""));
    for name in ["case:upper:1", "opens:1", "typed:0:0", "read:0:0"] {
        assert!(number.contains(&format!("{name}:capitals")), "{name}: {number:?}");
    }
    // One letter away from a common word.
    let slip = head(&asked("чеез", "xttp", 1, ""));
    assert!(slip.contains("spelling:ее:small") && slip.contains("spelled:small:small") && slip.contains("word:чеез:lower:small") && slip.contains("near:5:0:small"), "{slip:?}");
    assert!(head(&asked("КазГМУ", "RfpUVE", 1, "")).contains("capitals:end:small"));
    let inside = |typed: &str| capitals_of(&head(&asked(typed, "RfP.S", 1, "")));
    assert_eq!([inside("КаЗюЫ"), inside("Казань"), inside("КаЗ")], ["inside", "none", "inside"].map(str::to_owned));
    // Pages write `ПВ` and `GD` alike, `УКСС` a few of them and `ERCC` none, and `HR` often, which `,HR` is not.
    let order = |item: &ContextEvidence, name: &str, kind: &str| (1..=16).take_while(|step| head(item).contains(&format!("{name} documents:from:{step}:{kind}"))).count();
    let (known, rare) = (asked("ПВ", "GD", 1, "печь "), asked("УКСС.", "ERCC/", 1, "с "));
    assert!(order(&known, "own", "capitals") > 8 && order(&known, "other", "capitals") > 7, "{:?}", head(&known));
    assert!(order(&rare, "own", "capitals") > 2 && order(&rare, "other", "capitals") == 0, "{:?}", head(&rare));
    let (sign, name) = (asked(",HR", "БРК", 0, "завод "), asked("HR", "РК", 0, "отдел "));
    assert!(order(&sign, "own", "latin") == 0 && order(&name, "own", "latin") > 8, "{:?}", head(&sign));
    assert!(head(&sign).contains("signs:1:latin") && head(&name).contains("signs:0:latin"));
    // Of a name with a number the letters are looked up as well, but for one alone.
    assert!(order(&asked("ГТД-9999", "UNL-9999", 1, ""), "own", "capitals") > 3 && order(&asked("Щ-9999", "O-9999", 1, "лодка в "), "own", "capitals") == 0);
    // The comma of the Latin reading is a letter of the Russian one.
    assert!(head(&asked("Цыб", "Ws,", 1, "")).contains("signs:1:small"));
}
