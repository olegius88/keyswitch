//! Artifacts scored on a corpus's calibration and development frames, as the trainer does (`compare_context_candidates`):
//! the measurement of a candidate against the installed pair before its sealed test is read, with every frame a model
//! converts against its label spelled back (`false_frames`) and every frame it decides otherwise than the first model
//! (`changed_frames`), so that a class of false conversions and every regression show on data a fit may read. The test
//! split is never read.
use crate::corpus::{CALIBRATION, DEVELOPMENT};
use crate::fit::{Columns, FeatureSet, FitInputs, Frame, Stages, build_features_of_splits, frame_question};
use crate::ACTIONS;
use ks_context::constants::{ABBREVIATION_FEATURE_PREFIX, CLIPPED_FEATURE_PREFIX, DIGIT_KEYS_FEATURE_PREFIX, KEYS_FEATURE_PREFIX, LATIN_KEYS_FEATURE_PREFIX, FEW_KEYS_FEATURE_PREFIX, LONE_KEYS_FEATURE_PREFIX, SIGN_KEY_FEATURE_PREFIX, SIGN_TAIL_FEATURE_PREFIX, REPLY_FEATURE_PREFIX, TAIL_FEATURE_PREFIX, SECOND_FEATURE_PREFIX, LATIN_ABBREVIATION_FEATURE_PREFIX, LETTER_FEATURE_PREFIX, ALONE_FEATURE_PREFIX, START_FEATURE_PREFIX, CAPITALS_FEATURE_PREFIX, KEPT_FEATURE_PREFIX, UNKNOWN_FEATURE_PREFIX, JOINED_FEATURE_PREFIX, FIRST_FEATURE_PREFIX, TERM_FEATURE_PREFIX, BRIEF_FEATURE_PREFIX, UPPER_FEATURE_PREFIX, UPPER_RUSSIAN_FEATURE_PREFIX, COMMON_FEATURE_PREFIX, FEEL_FEATURE_PREFIX};
use ks_context::context_action_features::FeatureMap;
use ks_context::context_model::{ACTIONS as ACTION_NAMES, ContextAction, ContextEvidence, ContextModel, softmax};
use serde_json::{Map, Value, json};
use ks_text::pystr;
use std::collections::{BTreeMap, HashMap};

/// The classes a frame is counted in, by the first head whose prefix its features hold: a token in capitals is counted
/// with the upper-case heads whatever other head answers it too.
const HEAD_CLASSES: [(&str, &str); 27] = [
    ("upper", UPPER_FEATURE_PREFIX),
    ("upperru", UPPER_RUSSIAN_FEATURE_PREFIX),
    ("clipped", CLIPPED_FEATURE_PREFIX),
    ("signtail", SIGN_TAIL_FEATURE_PREFIX),
    ("latinkeys", LATIN_KEYS_FEATURE_PREFIX),
    ("digitkeys", DIGIT_KEYS_FEATURE_PREFIX),
    ("lonekeys", LONE_KEYS_FEATURE_PREFIX),
    ("fewkeys", FEW_KEYS_FEATURE_PREFIX),
    ("signkey", SIGN_KEY_FEATURE_PREFIX),
    ("keys", KEYS_FEATURE_PREFIX),
    ("reply", REPLY_FEATURE_PREFIX),
    ("tail", TAIL_FEATURE_PREFIX),
    ("common", COMMON_FEATURE_PREFIX),
    ("feel", FEEL_FEATURE_PREFIX),
    ("abbreviation", ABBREVIATION_FEATURE_PREFIX), ("latin_abbreviation", LATIN_ABBREVIATION_FEATURE_PREFIX), ("letter", LETTER_FEATURE_PREFIX), ("alone", ALONE_FEATURE_PREFIX),
    ("start", START_FEATURE_PREFIX), ("capitals", CAPITALS_FEATURE_PREFIX), ("kept", KEPT_FEATURE_PREFIX), ("unknown", UNKNOWN_FEATURE_PREFIX), ("joined", JOINED_FEATURE_PREFIX),
    ("first", FIRST_FEATURE_PREFIX), ("term", TERM_FEATURE_PREFIX), ("brief", BRIEF_FEATURE_PREFIX), ("second", SECOND_FEATURE_PREFIX),
];
/// The classes whose heads answer together with the rest of the model (`ContextModel::answered`): the head of clipped words
/// only takes a conversion of the rest back, the reply head and the heads of the keys of words only convert, and where a model
/// has no such head the rest answers alone. A frame of theirs holds the head's evidence alone, which a model without the head
/// reads as nothing: scored on it, the 8 076 calibration frames of 42 334 that a head of rare words tried in cycle v108 asked
/// counted as left as typed for the installed pair, whose rest converted them.
const SHARED_ANSWER_CLASSES: [&str; 9] = ["clipped", "signtail", "latinkeys", "digitkeys", "lonekeys", "fewkeys", "signkey", "keys", "reply"];
const BASE_CLASS: &str = "base";
const ALL_FRAMES: &str = "all";
const CONVERT: usize = 1;
/// The text around a falsely converted frame that its listing keeps: the end of the text before it and the start of the
/// text after it.
const FALSE_FRAME_BEFORE_CHARACTERS: i64 = 60;
const FALSE_FRAME_AFTER_CHARACTERS: i64 = 30;

/// A frame as its listing spells it back.
#[derive(Clone)]
struct FrameText {
    original: String,
    alternative: String,
    before: String,
    after: String,
    trigger: String,
    origin: &'static str,
}

/// The frames of each profile and split as the build hands them on, in the order their features are scored, and their texts.
#[derive(Default)]
struct FrameTexts {
    texts: HashMap<(String, String), Vec<FrameText>>,
    frames: HashMap<(String, String), Vec<Frame>>,
}

impl Stages for FrameTexts {
    fn frames(&mut self, name: &str, frames: &[Frame]) {
        let Some((profile, split)) = name.strip_prefix("entries-").and_then(|rest| rest.rsplit_once('-')) else { return };
        self.frames.insert((profile.to_owned(), split.to_owned()), frames.to_vec());
        let texts = frames
            .iter()
            .map(|frame| match frame {
                Frame::Row(row) => FrameText {
                    original: row.original.clone(),
                    alternative: crate::physical::translated(&row.original, row.group).unwrap_or_default(),
                    before: row.field.before.clone(),
                    after: row.field.after.clone(),
                    trigger: row.trigger.to_owned(),
                    origin: row.after_origin.as_str(),
                },
                Frame::Span(span) => FrameText {
                    original: span.evidence.original.clone(),
                    alternative: span.evidence.alternative.clone(),
                    before: span.evidence.field.before.clone(),
                    after: span.evidence.field.after.clone(),
                    trigger: span.evidence.trigger.clone(),
                    origin: span.evidence.after_origin.as_str(),
                },
            })
            .collect();
        self.texts.insert((profile.to_owned(), split.to_owned()), texts);
    }
}

/// `head_class`: the head whose question a frame asks, by the prefixes of its feature names.
fn head_class(features: &FeatureMap) -> &'static str {
    for (name, prefix) in HEAD_CLASSES {
        if features.keys().any(|feature| feature.starts_with(prefix)) {
            return name;
        }
    }
    BASE_CLASS
}

/// What the runtime converts on these features: convert selected, at the serving threshold, after the support check; and
/// the probability of the conversion.
fn converts(model: &ContextModel, features: &FeatureMap) -> (bool, f64) {
    let mut scores = [0.0_f64; ACTIONS];
    for (name, value) in features {
        if let Some(weights) = model.weights.get(name) {
            for (index, weight) in weights.iter().enumerate() {
                scores[index] += weight * value;
            }
        }
    }
    let probabilities = softmax(&scores);
    let mut selected = 0;
    for index in 1..ACTIONS {
        if probabilities[index] > probabilities[selected] {
            selected = index;
        }
    }
    if selected < 2 && !model.supports_features(features) {
        return (false, probabilities[CONVERT]);
    }
    (selected == CONVERT && probabilities[CONVERT] >= model.conversion_threshold, probabilities[CONVERT])
}

#[derive(Default, Clone, Copy)]
struct Tally {
    rows: i64,
    convert_rows: i64,
    right: i64,
    wrong: i64,
}

fn tally_value(table: &BTreeMap<String, Tally>) -> Value {
    let mut report = Map::new();
    for (name, counts) in table {
        report.insert(name.clone(), json!({"rows": counts.rows, "convert_rows": counts.convert_rows, "right": counts.right, "false": counts.wrong, "net": counts.right - counts.wrong}));
    }
    Value::Object(report)
}

/// A frame spelled back, with its class, its label and the probability of the conversion.
#[derive(serde::Serialize)]
struct FalseFrame {
    class: &'static str,
    label: &'static str,
    original: String,
    alternative: String,
    before: String,
    after: String,
    trigger: String,
    after_origin: &'static str,
    p: f64,
}

impl FalseFrame {
    fn new(text: &FrameText, class: &'static str, label: u8, probability: f64) -> Self {
        Self {
            class,
            label: ACTION_NAMES[usize::from(label)].as_str(),
            original: text.original.clone(),
            alternative: text.alternative.clone(),
            before: pystr::slice(&text.before, Some(-FALSE_FRAME_BEFORE_CHARACTERS), None).to_owned(),
            after: pystr::slice(&text.after, None, Some(FALSE_FRAME_AFTER_CHARACTERS)).to_owned(),
            trigger: text.trigger.clone(),
            after_origin: text.origin,
            p: probability,
        }
    }
}

/// A frame a model decides otherwise than the first model: which way (`gained_right`, `lost_false`…) and the first
/// model's probability of the conversion.
#[derive(serde::Serialize)]
struct ChangedFrame {
    #[serde(flatten)]
    frame: FalseFrame,
    kind: String,
    p_first: f64,
}

/// What a model answers to the frame of `features`: a conversion or none, and its probability. A question whose head answers together with
/// the rest of the model (`SHARED_ANSWER_CLASSES`) is asked of it as the engine asks it (`question`).
fn answer(model: &ContextModel, features: &FeatureMap, question: Option<&ContextEvidence>) -> (bool, f64) {
    match question {
        Some(item) => {
            let answer = model.predict(item);
            (answer.action == ContextAction::Convert, answer.probabilities[CONVERT])
        }
        None => converts(model, features),
    }
}

/// What a model nets on the frames of a split as the program answers them: the conversions that were meant, less those that were not. The
/// fit chooses its threshold by the head of a frame alone, where the engine answers with the rest of the model too.
pub fn answered_net(model: &ContextModel, part: &Columns, names: &[String], ask: &dyn Fn(usize) -> ContextEvidence) -> i64 {
    part.feature_rows(names)
        .enumerate()
        .map(|(index, (features, label, _))| {
            let question = SHARED_ANSWER_CLASSES.contains(&head_class(&features)).then(|| ask(index));
            match (answer(model, &features, question.as_ref()).0, usize::from(label) == CONVERT) {
                (true, true) => 1,
                (true, false) => -1,
                (false, _) => 0,
            }
        })
        .sum()
}

fn score_split(models: &[(String, ContextModel)], part: &Columns, names: &[String], texts: &[FrameText], ask: &dyn Fn(usize) -> ContextEvidence) -> Value {
    let rows: Vec<(FeatureMap, u8)> = part.feature_rows(names).map(|(features, label, _)| (features, label)).collect();
    let classes: Vec<&'static str> = rows.iter().map(|(features, _)| head_class(features)).collect();
    let questions: Vec<Option<ContextEvidence>> = classes.iter().enumerate().map(|(index, class)| SHARED_ANSWER_CLASSES.contains(class).then(|| ask(index))).collect();
    let decisions: Vec<Vec<(bool, f64)>> =
        models.iter().map(|(_, model)| rows.iter().zip(&questions).map(|((features, _), question)| answer(model, features, question.as_ref())).collect()).collect();
    let mut report = Map::new();
    for (position, (name, model)) in models.iter().enumerate() {
        let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
        let mut differences: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
        let mut falsely: Vec<FalseFrame> = Vec::new();
        let mut changed: Vec<ChangedFrame> = Vec::new();
        for (index, (_, label)) in rows.iter().enumerate() {
            let (conversion, probability) = decisions[position][index];
            let possible = usize::from(*label) == CONVERT;
            if conversion && !possible {
                falsely.push(FalseFrame::new(&texts[index], classes[index], *label, probability));
            }
            for key in [ALL_FRAMES, classes[index]] {
                let counts = tallies.entry(key.to_owned()).or_default();
                counts.rows += 1;
                counts.convert_rows += i64::from(possible);
                counts.right += i64::from(conversion && possible);
                counts.wrong += i64::from(conversion && !possible);
                if position > 0 && decisions[0][index].0 != conversion {
                    let kind = format!("{}{}", if conversion { "gained" } else { "lost" }, if possible { "_right" } else { "_false" });
                    if key == ALL_FRAMES {
                        changed.push(ChangedFrame { frame: FalseFrame::new(&texts[index], classes[index], *label, probability), kind: kind.clone(), p_first: decisions[0][index].1 });
                    }
                    *differences.entry(key.to_owned()).or_default().entry(kind).or_insert(0) += 1;
                }
            }
        }
        report.insert(name.clone(), json!({"model_version": model.version, "threshold": model.conversion_threshold, "by_class": tally_value(&tallies), "differences": differences, "examples": [], "false_frames": falsely, "changed_frames": changed}));
    }
    Value::Object(report)
}

/// `compare`: the corpus loaded as the trainer does, its frames built once and every artifact scored on them.
pub fn compare(inputs: &FitInputs, artifacts: &[(String, std::path::PathBuf)], jobs: usize) -> Result<Value, String> {
    let models_dir = inputs.tools.resources.resource_dir().join("models");
    let mut models = Vec::new();
    for (name, path) in artifacts {
        models.push((name.clone(), ContextModel::load_artifact(path, &models_dir).map_err(|error| format!("{}: {}", path.display(), error.name))?));
    }
    let mut texts = FrameTexts::default();
    let features: FeatureSet = build_features_of_splits(inputs, jobs, &mut texts, &[CALIBRATION, DEVELOPMENT])?;
    let mut report = Map::new();
    for split in [CALIBRATION, DEVELOPMENT] {
        let mut by_profile = Map::new();
        for profile in &inputs.profiles {
            // The build hands on the frames of every profile and split it scores, one for each row of its features.
            let key = (profile.clone(), split.to_owned());
            let built = &texts.frames[&key];
            let ask = |index: usize| frame_question(inputs, profile, split, &built[index]).into_owned();
            by_profile.insert(profile.clone(), score_split(&models, features.part_of(profile, split), features.feature_names(), &texts.texts[&key], &ask));
        }
        report.insert(split.to_owned(), Value::Object(by_profile));
    }
    Ok(Value::Object(report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ks_backend::{FieldContext, FieldRole};
    use ks_context::context_model::TermTables;
    use ks_context::flat_table::WeightTable;
    use std::sync::Arc;

    /// `im.` for `шью` after Russian text, a question of the head of the keys of signs.
    fn signed() -> ContextEvidence {
        let mut field = FieldContext::new("firefox", "1");
        "я думаю, что это ".clone_into(&mut field.before);
        field.role = FieldRole::Text;
        let mut item = ContextEvidence::new("im.", "шью", 0, field);
        "space".clone_into(&mut item.trigger);
        " ".clone_into(&mut item.boundary_text);
        item
    }

    #[test]
    fn a_question_whose_head_answers_with_the_rest_is_scored_as_the_engine_answers_it() {
        let tables = Arc::new(TermTables::load(&std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/models"))).expect("the shipped tables"));
        let model = |name: &str, rest: [f64; 4], head: Option<[f64; 4]>| {
            // The letters of `im.` and `шью` known, which the rest's answer is supported by, and a head of v104, after which the
            // heads of the own classes answer.
            let mut weights = vec![("bias", rest), ("source:char:0:2:im", [0.0; 4]), ("target:char:0:2:шь", [0.0; 4]), ("serial|bias", [1.0, 0.0, 0.0, 0.0])];
            weights.extend(head.map(|weights| ("signkey|bias", weights)));
            (name.to_owned(), ContextModel::new(WeightTable::from_entries(weights), "context-v3-compare", 0.99, tables.clone()))
        };
        let (leave, convert) = ([9.0, 0.0, 0.0, 0.0], [0.0, 9.0, 0.0, 0.0]);
        // The frame holds the head's evidence alone, as it is read where the model the heads were fitted onto leaves the keys.
        let item = signed();
        let features = model("base", leave, None).1.features_fitted_onto(&item).expect("the features");
        assert!(features.keys().all(|name| name.starts_with(SIGN_KEY_FEATURE_PREFIX)), "{features:?}");
        let names: Vec<String> = features.keys().cloned().collect();
        let count = u32::try_from(names.len()).expect("a count");
        let part = Columns { ids: (0..count).collect(), values: features.values().copied().collect(), counts: vec![count], labels: vec![1], importance: vec![1.0], weights: vec![1.0] };
        // A model without the head and one whose head does not convert answer as their rest does, which converts; one whose
        // rest leaves the keys answers as its head does.
        let models = [model("none", convert, None), model("keeps", convert, Some(leave)), model("left", leave, Some(leave)), model("converts", leave, Some(convert))];
        let report = score_split(&models, &part, &names, &[text_of(&item)], &|_| item.clone());
        let right: Vec<i64> = models.iter().map(|(name, _)| report[name]["by_class"]["signkey"]["right"].as_i64().expect("a count")).collect();
        assert_eq!(right, [1, 1, 0, 1]);
        // So is what a pair nets, a conversion that was not meant taken off.
        let nets = |part: &Columns| models.iter().map(|(_, model)| answered_net(model, part, &names, &|_| item.clone())).collect::<Vec<_>>();
        assert_eq!(nets(&part), [1, 1, 0, 1]);
        assert_eq!(nets(&Columns { labels: vec![0], ..part }), [-1, -1, 0, -1]);
        // A frame of no such class is scored on its features.
        let plain = Columns { ids: vec![0, 1, 2], values: vec![1.0; 3], counts: vec![3], labels: vec![1], importance: vec![1.0], weights: vec![1.0] };
        let names = ["bias", "source:char:0:2:im", "target:char:0:2:шь"].map(str::to_owned);
        let report = score_split(&models, &plain, &names, &[text_of(&item)], &|_| panic!("a frame of no such class is not asked"));
        let right: Vec<i64> = models.iter().map(|(name, _)| report[name]["by_class"]["base"]["right"].as_i64().expect("a count")).collect();
        assert_eq!(right, [1, 1, 0, 0]);
    }

    /// The text of a frame of `item`, as a listing spells it back.
    fn text_of(item: &ContextEvidence) -> FrameText {
        FrameText { original: item.original.clone(), alternative: item.alternative.clone(), before: String::new(), after: String::new(), trigger: item.trigger.clone(), origin: "field" }
    }
}
