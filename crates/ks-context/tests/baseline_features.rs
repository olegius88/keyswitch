//! The frozen baseline model of the sealed tests answers as the trainer that fitted it wrote its features.
use ks_cast::To as _;
use ks_backend::{FieldContext, FieldRole};
use ks_context::context_action_features::extract_baseline_features;
use ks_context::context_model::{ContextEvidence, ContextModel};
use ks_text::json::loads;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct BaselineInput(String, String, i64, String, String, String, String, bool, bool, bool, f64, String);

#[derive(Deserialize)]
struct BaselineCase {
    case: BaselineInput,
    features: Vec<(String, String)>,
    action: String,
    supported: bool,
    probabilities: Vec<String>,
}

fn role(name: &str) -> FieldRole {
    match name {
        "text" => FieldRole::Text,
        "code" => FieldRole::Code,
        "search" => FieldRole::Search,
        "terminal" => FieldRole::Terminal,
        _ => FieldRole::Unknown,
    }
}

fn float_of_hex(text: &str) -> f64 {
    let (sign, text) = text.strip_prefix('-').map_or((1.0, text), |rest| (-1.0, rest));
    let body = text.strip_prefix("0x").expect("a hex float");
    let (mantissa, exponent) = body.split_once('p').expect("a hex float");
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = u64::from_str_radix(&format!("{whole}{fraction}"), 16).expect("hex digits");
    let exponent: i32 = exponent.parse::<i32>().expect("an exponent") - 4 * fraction.len().to::<i32>();
    sign * digits.to::<f64>() * 2_f64.powi(exponent)
}

#[test]
fn features_and_predictions_match_the_python_ones() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let golden: Vec<BaselineCase> = loads(include_str!("data/baseline-features.json")).expect("the golden file");
    let model = ContextModel::load_artifact(&root.join("model/context_v3/baseline-context-v1.json"), &root.join("resources/models")).expect("the baseline model");
    for case in &golden {
        let input = &case.case;
        let mut field = FieldContext::new(&input.11, "f");
        field.before.clone_from(&input.3);
        field.after.clone_from(&input.4);
        field.role = role(&input.5);
        let mut item = ContextEvidence::new(&input.0, &input.1, input.2, field);
        item.trigger.clone_from(&input.6);
        item.baseline_convert = input.7;
        item.source_known = input.8;
        item.target_known = input.9;
        item.score_delta = input.10;
        let item = item.finished();
        let features = extract_baseline_features(&item);
        let wanted: Vec<&str> = case.features.iter().map(|(name, _)| name.as_str()).collect();
        let extra: Vec<&String> = features.keys().filter(|name| !wanted.contains(&name.as_str())).collect();
        let missing: Vec<&&str> = wanted.iter().filter(|name| !features.contains_key(**name)).collect();
        assert!(extra.is_empty() && missing.is_empty(), "{}: extra {extra:?}, missing {missing:?}", input.0);
        for ((name, value), (expected_name, expected_hex)) in features.iter().zip(&case.features) {
            assert_eq!(name.as_str(), expected_name.as_str(), "the order of the features of {}", input.0);
            assert_eq!(value.to_bits(), float_of_hex(expected_hex).to_bits(), "{name} of {}", input.0);
        }
        let prediction = model.predict(&item);
        assert_eq!(prediction.action.as_str(), case.action.as_str(), "{}", input.0);
        assert_eq!(prediction.supported, case.supported, "{}", input.0);
        for (value, wanted) in prediction.probabilities.iter().zip(&case.probabilities) {
            assert_eq!(value.to_bits(), float_of_hex(wanted).to_bits(), "{}", input.0);
        }
    }
}
