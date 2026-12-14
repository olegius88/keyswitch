//! The head of short replies typed in the English layout whose Russian reading outnumbers their keys by far (cycle v105 on):
//! `jr` for `ок`, `nj` for `то`, `tot` for `еще`, alone in the field (`known_reply_question`). It answers the class alone and
//! reads how far the rest of the model leans.
//!
//! The rest of the model reads a lone token of two letters as the corpus labels it, a wait for the next word: its intent is
//! not observable alone. `jr` ended by a space waited at p 1.00 in 0.82.1, and the engine converted it only after a pause of
//! 1.5 s, when the message was often sent already (with the mouse or Ctrl+Enter), and `tot` sent with Enter stayed Latin. A
//! reply of this class is a Russian word whatever follows it: the counts settle it.
use super::{Checked, ContextEvidence, Pairs, TermTables, ascii_tokens, bit_length, brief_counts, clamp_int, first, flag, head_pairs, lean_evidence, measures, short_case};
use crate::constants::{ACTION_FEATURE_APPLICATION_NAME_CHARACTERS, BRIEF_RATIO_BOUND, REPLY_FEATURE_PREFIX};
use ks_cast::To as _;
use ks_text::pystr;

/// All the head reads: whether a lexicon of the profile knows the token as typed, the boundary that ended it, its case and the
/// application, the first read with each of the others; by how many binary orders the Russian reading's count outnumbers the
/// Latin one's (`BRIEF_RATIO_BOUND` at most), in steps and as a measure; by how much the letters read better in one layout;
/// and how far the rest of the model leans to the other reading (`lean`).
pub(super) fn reply_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let application = pystr::casefold(&item.field.application);
    let application = ascii_tokens(first(&application, ACTION_FEATURE_APPLICATION_NAME_CHARACTERS)).first().copied().unwrap_or("none").to_string();
    let (russian, other) = brief_counts(&item.original, &item.alternative, tables);
    let orders = bit_length(russian.to::<u64>()) - bit_length(other.to::<u64>());
    let ratio = format!("ratio:{}", clamp_int(orders, BRIEF_RATIO_BOUND));
    let known = format!("known:{}", flag(item.source_known));
    let (trigger, case, app) = (format!("trigger:{}", item.trigger), format!("case:{}", short_case(&item.original)), format!("app:{application}"));
    let leaning = lean_evidence(REPLY_FEATURE_PREFIX, "", lean, &[&known, &trigger, &case])?;
    let mut names = vec!["bias".to_owned()];
    names.extend([&trigger, &case, &app, &ratio].map(|name| format!("{known}:{name}")));
    names.push(format!("{ratio}:{trigger}"));
    names.extend([known, trigger, case, app, ratio]);
    let mut pairs = head_pairs(REPLY_FEATURE_PREFIX, &names, "");
    pairs.extend(measures(REPLY_FEATURE_PREFIX, "", &[("ratio", orders)], item.score_delta)?);
    pairs.extend(leaning);
    Ok(pairs)
}
