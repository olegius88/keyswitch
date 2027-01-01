//! The heads a model carries beside its word-at-a-boundary weights: their feature prefixes, their curricula, and which
//! frames ask a question of one (`HEAD_PREFIXES`, `OWN_EPOCH_HEADS`, `head_question`).
use crate::captured::{ClippedOptions, SecondOptions, captured_head_curriculum, clipped_curriculum, last_asked, own_class_asked, second_curriculum, whole_curriculum, WholeOptions};
use crate::corpus::CorpusRow;
use crate::curricula::{self, Curriculum};
use crate::physical::reading;
use crate::rows::ActionRow;
use crate::tools::{Options, Tools};
use ks_context::constants::{CAPITALS_FEATURE_PREFIX, SLIP_BACK_FEATURE_PREFIX, CLIPPED_FEATURE_PREFIX, KEYS_FEATURE_PREFIX, DIGIT_KEYS_FEATURE_PREFIX, LATIN_KEYS_FEATURE_PREFIX, FEW_KEYS_FEATURE_PREFIX, LONE_KEYS_FEATURE_PREFIX, TAKE_BACK_FEATURE_PREFIX, WHOLE_FEATURE_PREFIX, SIGN_KEY_FEATURE_PREFIX, SIGN_TAIL_FEATURE_PREFIX, ALONE_FEATURE_PREFIX, START_FEATURE_PREFIX, LETTER_FEATURE_PREFIX, ABBREVIATION_FEATURE_PREFIX, LATIN_ABBREVIATION_FEATURE_PREFIX, UNKNOWN_FEATURE_PREFIX, JOINED_FEATURE_PREFIX, TERM_FEATURE_PREFIX, BRIEF_FEATURE_PREFIX, FIRST_FEATURE_PREFIX, VARIABLE_FEATURE_PREFIX, DOTTED_FEATURE_PREFIX, ALNUM_FEATURE_PREFIX, NUMBERED_FEATURE_PREFIX, SERIAL_FEATURE_PREFIX, HYPOTHESIS_FEATURE_PREFIX, SHORT_FEATURE_PREFIX, SLIP_FEATURE_PREFIX, SIGN_FEATURE_PREFIX, RESUME_FEATURE_PREFIX, CYRLETTER_FEATURE_PREFIX, DASH_FEATURE_PREFIX, DIGIT_DOT_FEATURE_PREFIX, QUOTE_FEATURE_PREFIX, KNOWN_REPLY_FEATURE_PREFIX, REPLY_FEATURE_PREFIX, SECOND_FEATURE_PREFIX, TAIL_FEATURE_PREFIX, KEPT_FEATURE_PREFIX, UPPER_FEATURE_PREFIX, UPPER_RUSSIAN_FEATURE_PREFIX, COMMON_FEATURE_PREFIX, FEEL_FEATURE_PREFIX};
use ks_context::context_action_features as f;
use ks_context::context_model::{AfterOrigin, BeforeOrigin, ContextEvidence};
use ks_text::pystr;
use serde::Deserialize as _;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// The heads a frozen base can carry besides the kept-neighbour question, by the recipe's name.
pub const HEAD_PREFIXES: [(&str, &str); 44] = [
    ("capitals", CAPITALS_FEATURE_PREFIX),
    ("alone", ALONE_FEATURE_PREFIX),
    ("start", START_FEATURE_PREFIX),
    ("letter", LETTER_FEATURE_PREFIX),
    ("abbreviation", ABBREVIATION_FEATURE_PREFIX),
    ("latin_abbreviation", LATIN_ABBREVIATION_FEATURE_PREFIX),
    ("unknown", UNKNOWN_FEATURE_PREFIX),
    ("joined", JOINED_FEATURE_PREFIX),
    ("term", TERM_FEATURE_PREFIX),
    ("brief", BRIEF_FEATURE_PREFIX),
    ("first", FIRST_FEATURE_PREFIX),
    ("variable", VARIABLE_FEATURE_PREFIX),
    ("dotted", DOTTED_FEATURE_PREFIX),
    ("alnum", ALNUM_FEATURE_PREFIX),
    ("numbered", NUMBERED_FEATURE_PREFIX),
    ("serial", SERIAL_FEATURE_PREFIX),
    ("hypothesis", HYPOTHESIS_FEATURE_PREFIX),
    ("short", SHORT_FEATURE_PREFIX),
    ("slip", SLIP_FEATURE_PREFIX),
    ("sign", SIGN_FEATURE_PREFIX),
    ("resume", RESUME_FEATURE_PREFIX),
    ("cyrletter", CYRLETTER_FEATURE_PREFIX),
    ("dash", DASH_FEATURE_PREFIX),
    ("digitdot", DIGIT_DOT_FEATURE_PREFIX),
    ("quote", QUOTE_FEATURE_PREFIX),
    ("knownreply", KNOWN_REPLY_FEATURE_PREFIX),
    ("reply", REPLY_FEATURE_PREFIX),
    ("upper", UPPER_FEATURE_PREFIX),
    ("upperru", UPPER_RUSSIAN_FEATURE_PREFIX),
    ("clipped", CLIPPED_FEATURE_PREFIX),
    ("signkey", SIGN_KEY_FEATURE_PREFIX),
    ("keys", KEYS_FEATURE_PREFIX),
    ("signtail", SIGN_TAIL_FEATURE_PREFIX),
    ("latinkeys", LATIN_KEYS_FEATURE_PREFIX),
    ("digitkeys", DIGIT_KEYS_FEATURE_PREFIX),
    ("lonekeys", LONE_KEYS_FEATURE_PREFIX),
    ("fewkeys", FEW_KEYS_FEATURE_PREFIX),
    ("takeback", TAKE_BACK_FEATURE_PREFIX),
    ("whole", WHOLE_FEATURE_PREFIX),
    ("slipback", SLIP_BACK_FEATURE_PREFIX),
    ("common", COMMON_FEATURE_PREFIX),
    ("feel", FEEL_FEATURE_PREFIX),
    ("tail", TAIL_FEATURE_PREFIX),
    ("second", SECOND_FEATURE_PREFIX),
];

/// The heads whose own frames of DEVELOPMENT choose their epoch, by feature prefix: the name their epoch goes by in the
/// seal and the recipe's key of their curriculum.
pub const OWN_EPOCH_HEADS: [(&str, &str, &str); 38] = [
    (LETTER_FEATURE_PREFIX, "letter", "letter_curriculum"),
    (JOINED_FEATURE_PREFIX, "joined", "joined_token_curriculum"),
    (TERM_FEATURE_PREFIX, "term", "term_curriculum"),
    (BRIEF_FEATURE_PREFIX, "brief", "brief_curriculum"),
    (FIRST_FEATURE_PREFIX, "first", "first_curriculum"),
    (VARIABLE_FEATURE_PREFIX, "variable", "variable_curriculum"),
    (DOTTED_FEATURE_PREFIX, "dotted", "dotted_curriculum"),
    (ALNUM_FEATURE_PREFIX, "alnum", "alnum_curriculum"),
    (NUMBERED_FEATURE_PREFIX, "numbered", "numbered_curriculum"),
    (SERIAL_FEATURE_PREFIX, "serial", "serial_curriculum"),
    (HYPOTHESIS_FEATURE_PREFIX, "hypothesis", "hypothesis_curriculum"),
    (SHORT_FEATURE_PREFIX, "short", "short_curriculum"),
    (SLIP_FEATURE_PREFIX, "slip", "slip_curriculum"),
    (SIGN_FEATURE_PREFIX, "sign", "sign_curriculum"),
    (RESUME_FEATURE_PREFIX, "resume", "resume_curriculum"),
    (CYRLETTER_FEATURE_PREFIX, "cyrletter", "cyrletter_curriculum"),
    (DASH_FEATURE_PREFIX, "dash", "dash_curriculum"),
    (DIGIT_DOT_FEATURE_PREFIX, "digitdot", "digitdot_curriculum"),
    (QUOTE_FEATURE_PREFIX, "quote", "quote_curriculum"),
    (KNOWN_REPLY_FEATURE_PREFIX, "knownreply", "brief_curriculum"),
    (REPLY_FEATURE_PREFIX, "reply", "brief_curriculum"),
    (UPPER_FEATURE_PREFIX, "upper", "upper_curriculum"),
    (UPPER_RUSSIAN_FEATURE_PREFIX, "upperru", "upperru_curriculum"),
    (CLIPPED_FEATURE_PREFIX, "clipped", "clipped_curriculum"),
    (SIGN_KEY_FEATURE_PREFIX, "signkey", "signkey_curriculum"),
    (KEYS_FEATURE_PREFIX, "keys", "keys_curriculum"),
    (SIGN_TAIL_FEATURE_PREFIX, "signtail", "signtail_curriculum"),
    (LATIN_KEYS_FEATURE_PREFIX, "latinkeys", "latinkeys_curriculum"),
    (DIGIT_KEYS_FEATURE_PREFIX, "digitkeys", "digitkeys_curriculum"),
    (LONE_KEYS_FEATURE_PREFIX, "lonekeys", "lonekeys_curriculum"),
    (FEW_KEYS_FEATURE_PREFIX, "fewkeys", "fewkeys_curriculum"),
    (TAKE_BACK_FEATURE_PREFIX, "takeback", "takeback_curriculum"),
    (WHOLE_FEATURE_PREFIX, "whole", "whole_curriculum"),
    (SLIP_BACK_FEATURE_PREFIX, "slipback", "slipback_curriculum"),
    (COMMON_FEATURE_PREFIX, "common", "common_curriculum"),
    (FEEL_FEATURE_PREFIX, "feel", "feel_curriculum"),
    (TAIL_FEATURE_PREFIX, "tail", "tail_curriculum"),
    (SECOND_FEATURE_PREFIX, "second", "second_curriculum"),
];

/// A recipe without a curriculum's options frames nothing.
fn absent() -> Curriculum {
    (Vec::new(), json!({"frames": 0, "scope": "not used"}))
}

/// The frames of the short-message curriculum a reply head is asked: the head of the own class reads the same replies at a
/// space, no frame of a wait, which the corpus labels a lone token of two letters.
fn asked_replies((rows, mut report): Curriculum, asked: impl Fn(&ActionRow) -> Result<bool, f::FeatureError>) -> Curriculum {
    let rows: Vec<ActionRow> = rows.into_iter().filter(|row| asked(row).expect("the packaged capitals table")).collect();
    report["frames"] = json!(rows.len());
    (rows, report)
}

/// The curriculum of a head by its label; the recipe's options are under its key.
pub fn own_curriculum(tools: &Tools, label: &str, split: &str, source_rows: &[CorpusRow], recipe: &Value) -> Result<Curriculum, String> {
    let key = OWN_EPOCH_HEADS.iter().find(|head| head.1 == label).map_or(label, |head| head.2);
    let Some(options) = recipe.get(key) else { return Ok(absent()) };
    let t = &tools.tables;
    match label {
        "letter" => curricula::letter_head_curriculum(tools, split, source_rows, options),
        "joined" => Ok(curricula::joined_token_curriculum(tools, split, source_rows, options)),
        "term" => Ok(curricula::term_curriculum(tools, split, source_rows, options)),
        "brief" => Ok(curricula::brief_curriculum(tools, split, options)),
        "first" => Ok(curricula::first_curriculum(tools, split, options)),
        "variable" => captured_head_curriculum(tools, split, options, &|item| f::variable_question(&item.original, &item.alternative, &item.field.before, &item.trigger), "variable"),
        "dotted" => captured_head_curriculum(tools, split, options, &|item| f::dotted_question(&item.original, &item.alternative), "dotted"),
        "alnum" => captured_head_curriculum(tools, split, options, &|item| f::alnum_question(&item.original, &item.alternative, &item.field.before, t).expect("a question"), "alnum"),
        "numbered" => captured_head_curriculum(tools, split, options, &|item| f::numbered_question(&item.original, &item.alternative, &item.field.before, t).expect("a question"), "numbered"),
        "serial" => captured_head_curriculum(tools, split, options, &|item| f::serial_question(&item.original, &item.field.before), "serial"),
        "hypothesis" => {
            let held = options.held_out();
            captured_head_curriculum(tools, split, options, &|item| f::hypothesis_question(item) && !held.contains(&pystr::casefold(&item.original)) && !held.contains(&pystr::casefold(&item.alternative)), "hypothesis")
        }
        "short" => {
            let held = options.held_out();
            captured_head_curriculum(tools, split, options, &|item| item.before_origin == BeforeOrigin::Field && f::short_question(&item.original, &item.field.before, t).expect("a question") && !held.contains(&pystr::casefold(&item.original)), "short")
        }
        "common" => {
            // The engine's questions about such a token while real messages were typed, among them the English sentences
            // typed in the Russian layout under a Russian line that open with it (`He …`).
            let held = options.held_out();
            captured_head_curriculum(tools, split, options, &|item| item.before_origin == BeforeOrigin::Field && !item.source_known && f::common_question(&item.original, &item.field.before, &item.trigger, t).expect("a question") && !held.contains(&pystr::casefold(&item.original)), "common")
        }
        "slip" => {
            let held = options.held_out();
            captured_head_curriculum(tools, split, options, &|item| item.before_origin == BeforeOrigin::Field && f::slip_question(&item.original, &item.field.before, t) && !held.contains(&pystr::casefold(&item.original)), "slip")
        }
        "sign" => captured_head_curriculum(tools, split, options, &|item| f::sign_question(&item.original, &item.alternative, &item.field.before, &item.field.after, &item.trigger, item.after_origin), "sign"),
        "resume" => captured_head_curriculum(tools, split, options, &|item: &ContextEvidence| f::resume_question(&item.original, &item.alternative, &item.field.before, &item.field.after, item.after_origin), "resume"),
        "cyrletter" => captured_head_curriculum(tools, split, options, &|item| f::cyrletter_question(&item.original, &item.alternative, &item.field.before, &item.trigger), "cyrletter"),
        "dash" => captured_head_curriculum(tools, split, options, &|item| f::dash_question(&item.original, &item.alternative, &item.trigger), "dash"),
        "digitdot" => captured_head_curriculum(tools, split, options, &|item| f::digit_dot_question(&item.original, &item.alternative, &item.trigger), "digitdot"),
        "quote" => captured_head_curriculum(tools, split, options, &|item| f::quote_question(&item.original, &item.alternative, &item.trigger), "quote"),
        "clipped" => {
            // The head answers only where the model it is fitted onto does not leave the token as typed.
            let asked = |item: &ContextEvidence| f::clipped_question(&item.original, &item.alternative, &item.field.before, t).expect("the packaged short-token table");
            clipped_curriculum(tools, split, &ClippedOptions::deserialize(options).map_err(|error| error.to_string())?, &|item| asked(item) && tools.leans(item), "clipped")
        }
        // The head of the keys of signs answers a question of its class that no head before it takes, where the model it is
        // fitted onto does not convert.
        "signkey" => captured_head_curriculum(tools, split, options, &|item| own_class_asked(tools, item, SIGN_KEY_FEATURE_PREFIX), "signkey"),
        "keys" => captured_head_curriculum(tools, split, options, &|item| own_class_asked(tools, item, KEYS_FEATURE_PREFIX), "keys"),
        "signtail" => captured_head_curriculum(tools, split, options, &|item| own_class_asked(tools, item, SIGN_TAIL_FEATURE_PREFIX), "signtail"),
        // The heads of the keys of a Latin name, of letters and digits, of a letter alone and of a short word of both languages speak after all
        // of the model they are fitted onto.
        "latinkeys" => captured_head_curriculum(tools, split, options, &|item| last_asked(tools, item, LATIN_KEYS_FEATURE_PREFIX), "latinkeys"),
        "digitkeys" => captured_head_curriculum(tools, split, options, &|item| last_asked(tools, item, DIGIT_KEYS_FEATURE_PREFIX), "digitkeys"),
        "lonekeys" => captured_head_curriculum(tools, split, options, &|item| last_asked(tools, item, LONE_KEYS_FEATURE_PREFIX), "lonekeys"),
        "fewkeys" => captured_head_curriculum(tools, split, options, &|item| last_asked(tools, item, FEW_KEYS_FEATURE_PREFIX), "fewkeys"),
        // The head that takes a conversion back is asked about those of the model it is fitted onto.
        "takeback" => captured_head_curriculum(tools, split, options, &|item| last_asked(tools, item, TAKE_BACK_FEATURE_PREFIX), "takeback"),
        // So is the head that knows slips, about those left after it.
        "slipback" => captured_head_curriculum(tools, split, options, &|item| last_asked(tools, item, SLIP_BACK_FEATURE_PREFIX), "slipback"),
        "whole" => whole_curriculum(tools, split, &WholeOptions::deserialize(options).map_err(|error| format!("the recipe's whole_curriculum: {error}"))?, &|item| last_asked(tools, item, WHOLE_FEATURE_PREFIX), "whole"),
        "upperru" => {
            let held = options.held_out();
            let free = |text: &str| !held.contains(&pystr::casefold(text));
            let asked = |item: &ContextEvidence| f::upper_russian_question(&item.original, &item.alternative, &item.field.before, t).expect("the packaged capitals table");
            captured_head_curriculum(tools, split, options, &|item| asked(item) && free(&item.original) && free(&item.alternative), "upperru")
        }
        "upper" => {
            // The engine's questions about tokens in capitals while real messages were typed, and the authored frames of
            // the currency codes, which the messages hold too rarely.
            let held = options.held_out();
            let free = |text: &str| !held.contains(&pystr::casefold(text));
            let asked = |item: &ContextEvidence| f::upper_question(&item.original, &item.alternative, &item.field.before, t).expect("the packaged capitals table");
            let captured = captured_head_curriculum(tools, split, options, &|item| asked(item) && free(&item.original) && free(&item.alternative), "upper")?;
            let currencies = options.get("currencies").map(|part| curricula::CurrencyOptions::deserialize(part).expect("the recipe's currencies: contexts_per_code and sample_weight"));
            Ok(curricula::currency_curriculum(tools, split, source_rows, currencies.as_ref(), &held, captured))
        }
        "feel" => curricula::feel_curriculum(tools, split, source_rows, &curricula::FeelOptions::deserialize(options).map_err(|error| format!("the recipe's feel_curriculum: {error}"))?),
        "tail" => Ok(curricula::tail_curriculum(tools, split, source_rows, &curricula::TailOptions::deserialize(options).map_err(|error| format!("the recipe's tail_curriculum: {error}"))?)),
        "second" => second_curriculum(tools, split, &SecondOptions::deserialize(options).map_err(|error| format!("the recipe's second_curriculum: {error}"))?, label),
        "knownreply" => Ok(asked_replies(curricula::brief_curriculum(tools, split, options), |row| f::known_reply_question(&row.original, &reading(&row.original, 0), "", "", t))),
        "reply" => {
            // Its epoch is chosen on the labels it is fitted on; the report gives the frames and those labelled anew.
            let (rows, _) = asked_replies(curricula::brief_curriculum(tools, split, options), |row| f::reply_question(&row.original, &reading(&row.original, 0), "", "", row.trigger, &row.literal_tail, t));
            Ok(curricula::reply_labels(tools, rows))
        }
        _ => Err(format!("no curriculum of a head {label}")),
    }
}

/// `head_question`: whether the features of a frame hold one of these prefixes. `literal_tail` is the signs typed right after
/// the word, which the reply head's question reads.
pub fn head_question(tools: &Tools, original: &str, alternative: &str, before: &str, after: &str, trigger: &str, literal_tail: &str, origin: AfterOrigin, prefixes: &BTreeSet<String>, before_origin: BeforeOrigin) -> bool {
    let has = |prefix: &str| prefixes.contains(prefix);
    let t = &tools.tables;
    if has(HYPOTHESIS_FEATURE_PREFIX) && before_origin == BeforeOrigin::PlannedPreviousReading && origin != AfterOrigin::KeptNextWord {
        return true;
    }
    let letter = has(LETTER_FEATURE_PREFIX) && f::letter_question(original, alternative, before);
    let variable = has(VARIABLE_FEATURE_PREFIX) && f::variable_question(original, alternative, before, trigger);
    let alnum = has(ALNUM_FEATURE_PREFIX) && f::alnum_question(original, alternative, before, t).expect("a question");
    let numbered = has(NUMBERED_FEATURE_PREFIX) && f::numbered_question(original, alternative, before, t).expect("a question");
    let serial = has(SERIAL_FEATURE_PREFIX) && f::serial_question(original, before);
    let cyrletter = has(CYRLETTER_FEATURE_PREFIX) && f::cyrletter_question(original, alternative, before, trigger);
    let digit_dot = has(DIGIT_DOT_FEATURE_PREFIX) && f::digit_dot_question(original, alternative, trigger);
    let upper = has(UPPER_FEATURE_PREFIX) && f::upper_question(original, alternative, before, t).expect("the packaged capitals table");
    let upper_russian = has(UPPER_RUSSIAN_FEATURE_PREFIX) && f::upper_russian_question(original, alternative, before, t).expect("the packaged capitals table");
    let clipped = has(CLIPPED_FEATURE_PREFIX) && f::clipped_question(original, alternative, before, t).expect("the packaged short-token table");
    let keys = (has(SIGN_KEY_FEATURE_PREFIX) && f::sign_key_question(original, alternative, before, t)) || (has(KEYS_FEATURE_PREFIX) && f::keys_question(original, alternative, before, t));
    if origin == AfterOrigin::KeptNextWord {
        let sign = has(SIGN_FEATURE_PREFIX) && f::sign_question(original, alternative, before, after, trigger, origin);
        return has(KEPT_FEATURE_PREFIX) || letter || variable || alnum || numbered || serial || sign || cyrletter || digit_dot || upper || upper_russian || clipped || keys;
    }
    letter
        || (has(CAPITALS_FEATURE_PREFIX) && f::capitals_question(original, before))
        || (has(ABBREVIATION_FEATURE_PREFIX) && f::abbreviation_question(original, alternative, before, t))
        || (has(LATIN_ABBREVIATION_FEATURE_PREFIX) && f::latin_abbreviation_question(original, alternative, before, t))
        || (has(ALONE_FEATURE_PREFIX) && f::alone_question(original, alternative, before, after, trigger, t).expect("the packaged capitals table"))
        || ((has(START_FEATURE_PREFIX) || has(FEEL_FEATURE_PREFIX)) && f::start_question(original, alternative, before, after))
        || (has(UNKNOWN_FEATURE_PREFIX) && f::unknown_question(original, before, t))
        || (has(JOINED_FEATURE_PREFIX) && f::joined_question(original))
        || (has(TERM_FEATURE_PREFIX) && f::term_question(original, before, t))
        || (has(BRIEF_FEATURE_PREFIX) && f::brief_question(original, alternative, before, after, t).expect("the packaged capitals table"))
        || (has(FIRST_FEATURE_PREFIX) && f::first_question(original, before, after, t))
        || variable
        || (has(DOTTED_FEATURE_PREFIX) && f::dotted_question(original, alternative))
        || alnum
        || numbered
        || serial
        || (has(SHORT_FEATURE_PREFIX) && before_origin == BeforeOrigin::Field && f::short_question(original, before, t).expect("a question"))
        || (has(COMMON_FEATURE_PREFIX) && before_origin == BeforeOrigin::Field && f::common_question(original, before, trigger, t).expect("a question"))
        || (has(SLIP_FEATURE_PREFIX) && before_origin == BeforeOrigin::Field && f::slip_question(original, before, t))
        || (has(RESUME_FEATURE_PREFIX) && f::resume_question(original, alternative, before, after, origin))
        || cyrletter
        || (has(DASH_FEATURE_PREFIX) && f::dash_question(original, alternative, trigger))
        || digit_dot
        || (has(QUOTE_FEATURE_PREFIX) && f::quote_question(original, alternative, trigger))
        || (has(KNOWN_REPLY_FEATURE_PREFIX) && f::known_reply_question(original, alternative, before, after, t).expect("the packaged capitals table"))
        || (has(REPLY_FEATURE_PREFIX) && f::reply_question(original, alternative, before, after, trigger, literal_tail, t).expect("the packaged capitals table"))
        || upper
        || upper_russian
        || clipped
        || keys
}
