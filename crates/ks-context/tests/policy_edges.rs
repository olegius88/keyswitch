//! The context policy asked what only unusual callers ask: another layout, no words, a model that is not there.

use std::path::PathBuf;
use std::sync::Arc;

use ks_backend::{FieldContext, FieldReader, FieldRole, KeyEvent};
use ks_context::context_model::{ContextAction, ContextModel, ContextPrediction};
use ks_context::context_policy::{ContextPolicy, DecideOptions, EvidenceOptions, NAME_KNOWN_ALONE_REASON, RUSSIAN_SLANG_REASON, SharedTables, evidence_for_decision, slip_weight};
use ks_context::flat_table::WeightTable;
use ks_context::input_context::InputContext;
use ks_lang::Resources;
use ks_lang::detector::{DetectionDecision, LanguageDetector, LanguageScorer, ProtectedTokens};

fn resources() -> Arc<Resources> {
    Resources::new(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources")))
}

struct Shows(FieldContext);

impl FieldReader for Shows {
    fn read(&self, _application: &str, _window: i64) -> Option<FieldContext> {
        Some(self.0.clone())
    }

    fn status(&self) -> String {
        "available".to_owned()
    }
}

fn field(before: &str) -> FieldContext {
    let mut field = FieldContext::new("firefox", "1");
    before.clone_into(&mut field.before);
    field.role = FieldRole::Text;
    field
}

fn baseline(detector: &LanguageDetector, should_convert: bool, original: &str, replacement: &str, source_group: i64) -> DetectionDecision {
    let score = detector.model_for(0).expect("the first model").score(original);
    DetectionDecision::new(should_convert, original, replacement, source_group, 1 - source_group, 0.9, "test", score.clone(), score)
}

#[test]
fn a_layout_with_no_orthotactic_side_is_read_by_no_orthotactic_model() {
    let resources = resources();
    let en = resources.engine_language_model("en_US").expect("en");
    let models: Vec<(i64, Arc<dyn LanguageScorer>)> = vec![(0, en.clone()), (1, resources.engine_language_model("ru_RU").expect("ru")), (2, en)];
    let detector = LanguageDetector::new(models, None, Arc::new(ProtectedTokens::default())).expect("three models");
    let policy = ContextPolicy::new(&resources, None, None, None);
    let ortho = policy.ortho.clone();
    assert!(ortho.is_some());
    let third = baseline(&detector, false, "ghbdtn", "привет", 2);
    // Without an orthotactic model at hand, and with one, a third layout has no reading of its keys.
    let shown = field("x ");
    let plain = evidence_for_decision(&third, "привет", 0, &detector, &shown, "space", &EvidenceOptions::default(), &SharedTables::default()).expect("evidence");
    assert!(plain.ortho_score.is_none());
    let read = evidence_for_decision(&third, "привет", 0, &detector, &shown, "space", &EvidenceOptions { ortho: ortho.as_deref(), ..EvidenceOptions::default() }, &SharedTables::default()).expect("evidence");
    assert!(read.ortho_score.is_none());
    assert!(policy.orthotactic(&third, "привет", 0, &shown, Some(&detector)).is_none());
    // Asked with no detector, for a word of the layouts it knows, and for a shape it does not score.
    let first = baseline(&detector, false, "ghbdtn", "привет", 0);
    let mut unknown = first.clone();
    unknown.source_score.known = false;
    let _ = policy.orthotactic(&unknown, "привет", 1, &shown, None);
    let mut shapeless = (*ortho.expect("the model")).clone();
    shapeless.unscored_shapes = vec!["lower".to_owned(), "initial".to_owned(), "inner".to_owned(), "upper".to_owned()];
    let mut other = ContextPolicy::new(&resources, None, None, None);
    other.ortho = Some(Arc::new(shapeless));
    assert!(other.orthotactic(&unknown, "привет", 1, &shown, Some(&detector)).is_none());
}

#[test]
fn a_policy_with_a_model_and_no_orthotactic_file_still_starts() {
    let resources = resources();
    let policy = ContextPolicy::with_ortho(&resources, None, (None, "unavailable".to_owned()), None);
    assert!(policy.model.is_some() && policy.ortho.is_none());
}

/// A folder with no models in it, as a program finds when nothing is installed: it starts with neither model and says why.
#[test]
fn a_policy_in_a_folder_with_no_models_starts_with_none() {
    let resources = Resources::new(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/no-such-folder")));
    let policy = ContextPolicy::new(&resources, None, None, None);
    assert!(policy.model.is_none() && policy.ortho.is_none());
    assert!(policy.ortho_status.starts_with("unavailable: "), "{}", policy.ortho_status);
    assert!(!policy.status.is_empty());
}

#[test]
fn a_word_of_no_letters_is_not_looked_for_in_the_field() {
    let resources = resources();
    let detector = resources.language_detector(&["en_US", "ru_RU"]).expect("the detector");
    let reader: Arc<dyn FieldReader> = Arc::new(Shows(field("текст ")));
    let mut policy = ContextPolicy::new(&resources, Some(reader), None, None);
    "firefox".clone_into(&mut policy.stream.application);
    let nothing = baseline(&detector, false, "", "", 0);
    let options = DecideOptions { read_field: true, ..DecideOptions::default() };
    assert!(policy.decide(&nothing, "", 1, &detector, "space", "assist", &options).is_ok());
    let stream = InputContext::new();
    assert_eq!(stream.before_word(""), "");
}

#[test]
fn a_short_word_rule_is_kept_by_a_model_of_another_generation() {
    let resources = resources();
    let detector = resources.language_detector(&["en_US", "ru_RU"]).expect("the detector");
    let mut policy = ContextPolicy::new(&resources, None, None, None);
    policy.model.as_mut().expect("the model").feature_version = 2;
    let mut rule = baseline(&detector, true, "z", "я", 0);
    rule.reason = ks_lang::short_words::SHORT_WORD_REASONS[0].to_owned();
    let options = DecideOptions { field_override: Some(field("начало ")), ..DecideOptions::default() };
    assert!(policy.decide(&rule, "я", 1, &detector, "space", "assist", &options).is_ok());
}

/// The head that takes a conversion back was taught whether either reading is one letter from a word, and the policy tells it: `дудук` is one from a word, and so
/// is `leler`. Told of neither, it let the conversion stand, for the flags were looked up for the heads of the keys of words alone (0.97.0).
#[test]
fn the_head_that_takes_a_conversion_back_is_told_of_words_one_letter_away() {
    let resources = resources();
    let detector = resources.language_detector(&["en_US", "ru_RU"]).expect("the detector");
    let mut policy = ContextPolicy::new(&resources, None, None, None);
    let tables = policy.model.as_ref().expect("the model").tables.clone();
    let weights = [
        ("bias", [0.0, 30.0, 0.0, 0.0]), ("source:char:1:2:ду", [0.0; 4]), ("target:char:1:2:le", [0.0; 4]),
        ("takeback|bias:small", [0.0, 9.0, 0.0, 0.0]), ("takeback|known:00:typo:11:small", [30.0, 0.0, 0.0, 0.0]),
    ];
    policy.model = Some(ContextModel::new(WeightTable::from_entries(weights.to_vec()), "context-v3-told", 0.99, tables));
    let options = || DecideOptions { field_override: Some(field("это ")), boundary_text: " ", ..DecideOptions::default() };
    let said = policy.decide(&baseline(&detector, true, "дудук", "leler", 1), "leler", 0, &detector, "space", "assist", &options()).expect("an answer");
    let prediction = said.prediction.expect("the model's");
    assert!(!said.decision.should_convert && prediction.taken_back && prediction.action == ContextAction::Suggest, "{prediction:?}");
    let far = policy.decide(&baseline(&detector, true, "дудпрк", "leghr", 1), "leghr", 0, &detector, "space", "assist", &options()).expect("an answer");
    assert!(far.decision.should_convert, "{:?}", far.prediction);
}

/// A Russian abbreviation that Russian technical text uses, and whose Latin keys no text does, stays however sure the model is of the
/// other layout.
#[test]
fn a_russian_abbreviation_whose_keys_no_text_uses_stays_against_the_model() {
    let resources = resources();
    let detector = resources.language_detector(&["en_US", "ru_RU"]).expect("the detector");
    let mut policy = ContextPolicy::new(&resources, None, None, None);
    let tables = policy.model.as_ref().expect("the model").tables.clone();
    let weights = [("bias", [0.0, 30.0, 0.0, 0.0]), ("source:char:1:2:вп", [0.0; 4]), ("target:char:1:2:dg", [0.0; 4])];
    policy.model = Some(ContextModel::new(WeightTable::from_entries(weights.to_vec()), "context-v3-converts", 0.99, tables));
    let options = DecideOptions { field_override: Some(field("включи ")), boundary_text: " ", ..DecideOptions::default() };
    let mut word = baseline(&detector, false, "впн", "dgy", 1);
    word.source_score.known = false;
    let said = policy.decide(&word, "dgy", 0, &detector, "space", "assist", &options).expect("an answer");
    let prediction = said.prediction.expect("the model's");
    assert_eq!((prediction.action, said.decision.should_convert, said.decision.reason.as_str()), (ContextAction::Convert, false, RUSSIAN_SLANG_REASON), "{prediction:?}");
}

/// An Enter the hook keeps back has not reached the window: shown to the stream, it leaves the text before the word it ends,
/// and the same Enter let through ends that text. The engine shows the stream no kept Enter, so only a caller of its own does.
#[test]
fn a_kept_enter_leaves_the_text_and_one_let_through_ends_it() {
    let mut stream = InputContext::new();
    for character in "привет мир".chars() {
        stream.observe(&KeyEvent { pressed: true, key_name: character.to_string(), character: character.to_string(), ..KeyEvent::default() });
    }
    let enter = KeyEvent { pressed: true, deferred: true, key_name: "Return".to_owned(), ..KeyEvent::default() };
    stream.observe(&enter);
    assert_eq!(stream.before_word("мир"), "привет ");
    stream.observe(&KeyEvent { deferred: false, ..enter });
    assert_eq!(stream.before_word("мир"), "");
}

/// The evidence says of a word typed with the Russian layout on how often it is written as a slip of a Russian one: `вдеь` is `ведь`, `этп`
/// `эти` or `это`, `ысё`, asked about without its last letter, which is a sign on the other layout, `всё`; and `ещз`, which is `top` too,
/// is `ещё` far more rarely than `ещн`. A word of its own, the keys of a Russian word typed with the English layout on, and a letter alone, which the
/// head that takes conversions back is not asked about, have no such weight, and without the lists nothing has.
#[test]
fn how_likely_a_word_is_a_slip_is_told_of_what_the_russian_layout_typed() {
    let resources = resources();
    let models: Vec<(i64, Arc<dyn LanguageScorer>)> = vec![(0, resources.engine_language_model("en_US").expect("en")), (1, resources.engine_language_model("ru_RU").expect("ru"))];
    let detector = LanguageDetector::new(models, None, Arc::new(ProtectedTokens::default())).expect("two models");
    let lists = SharedTables::of(&resources);
    let weight = |original: &str, alternative: &str, group: i64, literal_tail: &str, tables: &SharedTables| {
        let typed = baseline(&detector, false, original, alternative, group);
        let options = EvidenceOptions { literal_tail, ..EvidenceOptions::default() };
        evidence_for_decision(&typed, alternative, 1 - group, &detector, &field("если "), "space", &options, tables).expect("evidence").slip_weight
    };
    for (russian, latin, tail) in [("ыто", "snj", ""), ("вдеь", "dltm", ""), ("еесли", "ttckb", ""), ("этп", "'ng", ""), ("ыс", "sc", "ё"), ("ыто", "snj", ", ")] {
        assert!(weight(russian, latin, 1, tail, &lists).is_some_and(|weight| weight > 1.0), "{russian}{tail}");
        assert_eq!(weight(russian, latin, 1, tail, &SharedTables::default()), None, "{russian}{tail}");
        assert_eq!(weight(latin, russian, 0, tail, &lists), None, "{latin}{tail}");
    }
    assert!(weight("ещн", "toy", 1, "", &lists) > weight("ещз", "top", 1, "", &lists).map(|weight| weight + 2.0));
    for (russian, latin) in [("вот", "djn"), ("я", "z")] {
        assert_eq!(weight(russian, latin, 1, "", &lists), None, "{russian}");
    }
    // The lists are of Russian words: asked about a layout of another language, they say nothing.
    let slips = lists.slips.as_ref().expect("the lists of slips");
    let [english, russian] = ["en_US", "ru_RU"].map(|locale| resources.engine_language_model(locale).expect("a model"));
    assert!(slip_weight("ыто", &russian, slips).is_some() && slip_weight("ыто", &english, slips).is_none());
}

/// A suggestion of the model is enough for a name the table knows whose letters nobody writes, unless a dictionary holds them (`фифи`), they are a
/// Russian word with a slip (`учше`) or a head of the model doubts; at a keep the name stays as typed.
#[test]
fn a_suggested_name_nobody_writes_in_russian_letters_converts() {
    let resources = resources();
    let detector = resources.language_detector(&["en_US", "ru_RU"]).expect("the detector");
    let mut policy = ContextPolicy::new(&resources, None, None, None);
    for (action, doubted, typed, read, confirmed) in [
        (ContextAction::Suggest, false, "зтзь", "pnpm", true),
        (ContextAction::Suggest, true, "зтзь", "pnpm", false),
        (ContextAction::Keep, false, "зтзь", "pnpm", false),
        (ContextAction::Suggest, false, "фифи", "abab", false),
        (ContextAction::Suggest, false, "учше", "exit", false),
        (ContextAction::Suggest, false, "седзед", "ctlptl", false),
    ] {
        policy.model.as_mut().expect("the model").answer = Some(Arc::new(move |_| ContextPrediction {
            action,
            probability: 0.9,
            probabilities: [0.1, 0.9, 0.0, 0.0],
            model_version: "test".to_owned(),
            supported: true,
            doubted,
            latin_name: false,
            taken_back: false,
        }));
        let options = DecideOptions { field_override: Some(field("обнови ")), boundary_text: " ", ..DecideOptions::default() };
        let said = policy.decide(&baseline(&detector, false, typed, read, 1), read, 0, &detector, "space", "assist", &options).expect("an answer");
        assert_eq!(said.decision.reason == NAME_KNOWN_ALONE_REASON, confirmed, "{typed} {action:?}: {}", said.decision.reason);
        assert_eq!(said.decision.should_convert && said.decision.replacement == read, confirmed, "{typed} {action:?}");
    }
}
