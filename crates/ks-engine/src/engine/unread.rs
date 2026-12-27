//! A word whose field, read at its space, showed another text (`field_changed`): it stays as typed, for nothing is erased
//! that is not seen, and is asked its own question again by a later read that shows it.
//!
//! The refusal used to be the last word about it. A read is wrong for a moment: UI Automation gives the text around an
//! editor's chat box, and at the next word the box itself. `d`, the first word typed there, stayed where `в` was meant,
//! though the model, asked, converts it. The word waits for a right read in the slot a word waiting for its neighbour
//! has (`WaitingContextWord::unread`): at a pause, at Enter or Tab, and beside the next word.

use super::logging::technical_event;
use super::{pystr, Arc, EngineCore, EngineResult, KeptWord, PlanRef, Stroke, WaitingContextWord};
use crate::constants::UNREAD_WORD_PAUSES;
use ks_backend::FieldContext;
use ks_backend::constants::OBSERVED_FIELD_SOURCE;
use ks_cast::To as _;
use ks_context::context_policy::{ends_with_typed, DecideOptions as PolicyOptions};
use ks_context::input_context::CONTEXT_TTL;
use ks_context::{ContextAction, ContextResult};
use ks_lang::intent_model::CorrectionTrigger;
use ks_lang::short_words::ISOLATED_SHORT_WORD_REASON;

/// The reason a decision is refused with when the field read shows another text than the one typed.
const FIELD_CHANGED: &str = "field_changed";

impl EngineCore {
    /// Whether the last word asked was refused because its field showed another text.
    pub(super) fn field_contradicted(&self) -> bool {
        self.context_result.as_ref().is_some_and(|result| result.fallback_reason == FIELD_CHANGED)
    }

    /// Let a word refused at its space for its field wait for a read that shows it.
    pub(super) fn wait_for_right_read(&mut self, plan: &PlanRef, boundary: &Stroke) {
        // Before another boundary the word is no word of its own, and the sign may be its letter.
        if !self.field_contradicted() || boundary.character != " " || Self::reads_alike(plan) || !self.context_assists() {
            return;
        }
        let refused = self.context_result.clone().expect("a word refused for its field has a result");
        self.context_wait_sequence += 1;
        self.context_waiting = Some(WaitingContextWord {
            plan: plan.clone(),
            decision: refused.decision.clone(),
            // What was typed before the word, not what the wrong read showed.
            field: self.context_policy.stream.snapshot(&plan.original),
            window: self.focus_or_zero(),
            deadline: self.monotonic() + CONTEXT_TTL,
            diagnostic_id: self.context_wait_sequence,
            settles_on_pause: false,
            baseline: self.last_baseline.clone(),
            converted: false,
            asked_at_pause: false,
            after_caret_move: false,
            unread: Some(UNREAD_WORD_PAUSES),
        });
        // The pauses that read the field again are counted from the word's space (`start_context_wait`).
        self.last_word_input_at = Some(self.monotonic());
        self.log_context_wait("context_wait_started", self.context_waiting.as_ref(), "field_not_read", &[]);
    }

    /// A pause after a word no read has shown yet: the field is read again, at `UNREAD_WORD_PAUSES` pauses at most, and
    /// the word is asked as at its space once the read shows it.
    pub(super) fn settle_unread_after_pause(&mut self, now: f64, waiting: WaitingContextWord, pauses: usize) -> EngineResult<()> {
        let Some(result) = self.ask_with_right_read(&waiting, CorrectionTrigger::Space)? else {
            self.log_context_wait("context_wait_held", Some(&waiting), "field_not_read", &[]);
            // The next read is a whole pause away, and the next word may still come with a right one.
            self.last_word_input_at = Some(now);
            self.context_waiting = Some(WaitingContextWord { unread: Some(pauses - 1), ..waiting });
            return Ok(());
        };
        if !result.decision.should_convert {
            let mut kept = std::mem::take(&mut self.kept);
            self.context_waiting = self.read_at_last(waiting, &result, &mut kept);
            self.kept = kept;
            return Ok(());
        }
        self.context_waiting = None;
        self.log_context_wait("context_wait_settled", Some(&waiting), "field_read", &[]);
        self.learning_prompt_after = None;
        let plan = self.plan_after_right_read(&waiting, &result);
        if let Some(boundary) = plan.boundary.as_ref().filter(|_| result.decision.reason == ISOLATED_SHORT_WORD_REASON || self.opening_conversion(None, &plan.original)) {
            // As at its space (commit_word): a short word that opens the message may yet go back with the next one, and
            // holds the early switch of that word back (`vs` and `code`).
            self.last_baseline.clone_from(&waiting.baseline);
            self.start_context_wait(&plan, &result.decision, boundary, &[], 0, true);
        }
        self.execute_correction(plan, None);
        Ok(())
    }

    /// Enter or Tab after a word no read has shown yet: the field is read before the action goes through, and the
    /// correction is made ahead of it (`maybe_execute_pending`).
    pub(super) fn settle_unread_at_action(&mut self, waiting: &WaitingContextWord, trigger: CorrectionTrigger) -> EngineResult<()> {
        self.context_waiting = None;
        let Some(result) = self.ask_with_right_read(waiting, trigger)?.filter(|result| result.decision.should_convert) else {
            self.log_context_wait("context_wait_cancelled", Some(waiting), "action_kept_the_word", &[]);
            return Ok(());
        };
        self.log_context_wait("context_wait_settled", Some(waiting), trigger.as_str(), &[]);
        self.learning_prompt_after = None;
        self.pending = Some(self.plan_after_right_read(waiting, &result));
        Ok(())
    }

    /// A word no read had shown, before the next word `typed` (its boundary included). The read made for that word shows
    /// both, and the word is asked what it would have been asked at its space. When the model converts it or is not sure,
    /// it waits for this very neighbour, with the field it stands in, as `start_context_wait` lets a word wait; when it
    /// stays, it is a kept word.
    ///
    /// A click between the two words leaves the word where it was: the read of the next word finds it right before that
    /// word, or it is let go. Nothing but the field tells then, for a click forgets the text observed, and what stands
    /// before the next word is taken from the field.
    pub(super) fn settle_unread(
        &mut self, waiting: Option<WaitingContextWord>, kept: &mut Vec<Arc<KeptWord>>, typed: &str,
    ) -> EngineResult<Option<WaitingContextWord>> {
        let Some(waited) = waiting.as_ref().filter(|waiting| waiting.unread.is_some()).cloned() else {
            return Ok(waiting);
        };
        let word = format!("{}{}", waited.plan.original, Self::boundary_of(&waited));
        let observed = self.context_policy.stream.text.ends_with(&format!("{word}{typed}"));
        let Some(field) = self.field_of_unread(&waited, &word, observed) else {
            self.log_context_wait("context_wait_cancelled", Some(&waited), "field_not_read", &[]);
            if observed {
                kept.push(Arc::new(KeptWord::of_waiting(&waited)));
            }
            return Ok(None);
        };
        if !observed {
            self.context_policy.stream.precede(&format!("{}{word}", field.before));
        }
        let baseline = waited.baseline.as_ref().expect("a word refused for its field has a baseline");
        let result = self.context_policy.decide(baseline, &waited.plan.replacement, waited.plan.target_group, &self.detector, "space", "assist", &PolicyOptions {
            field_override: Some(field),
            boundary_text: Self::boundary_of(&waited),
            ..PolicyOptions::default()
        })?;
        Ok(self.read_at_last(waited, &result, kept))
    }

    /// The field `word` (its space included) stands in, by the read made for the next word: the text before it. None
    /// where that read does not show the word right before the next one. A field that cannot be read at all leaves the
    /// text observed, as it does for a word at its space.
    fn field_of_unread(&self, waited: &WaitingContextWord, word: &str, observed: bool) -> Option<FieldContext> {
        let read = self.context_result.as_ref().filter(|_| !self.field_contradicted())?.field.as_ref()?;
        if read.source == OBSERVED_FIELD_SOURCE {
            return observed.then(|| waited.field.clone());
        }
        if !ends_with_typed(&read.before, word) {
            return None;
        }
        let before = pystr::slice(&read.before, None, Some(-pystr::len(word).to::<i64>()));
        // After a click the word is known by its place alone: a whole token right before the next one.
        (observed || before.chars().next_back().is_none_or(char::is_whitespace))
            .then(|| FieldContext { before: before.to_owned(), after: String::new(), ..read.clone() })
    }

    /// The word's own question, with the field read again; None while no read shows the word at the caret. A field that
    /// cannot be read now says nothing of where the word stands: the keys alone were known at its space too.
    fn ask_with_right_read(&mut self, waiting: &WaitingContextWord, trigger: CorrectionTrigger) -> EngineResult<Option<Arc<ContextResult>>> {
        let baseline = waiting.baseline.as_ref().expect("a word refused for its field has a baseline");
        let result = self.context_policy.decide(baseline, &waiting.plan.replacement, waiting.plan.target_group, &self.detector, trigger.as_str(), "assist", &PolicyOptions {
            read_field: true,
            boundary_text: Self::boundary_of(waiting),
            ..PolicyOptions::default()
        })?;
        let shown = result.prediction.is_some() && result.field.as_ref().is_some_and(|field| field.source != OBSERVED_FIELD_SOURCE);
        self.context_result = Some(Arc::new(result));
        Ok(self.context_result.clone().filter(|_| shown))
    }

    /// The correction of a word converted after a right read: checked against that field before it erases anything, and
    /// taken back with the next word as a word converted at its space is (`revert_with_next_word`).
    fn plan_after_right_read(&mut self, waiting: &WaitingContextWord, result: &ContextResult) -> PlanRef {
        let revisit = waiting.baseline.clone().filter(|_| !self.is_ortho_inline_term(waiting.plan.source_group));
        let plan = waiting.plan.replaced_with(|plan| {
            // The plan it waited with is the one Pause would convert it by.
            plan.automatic = true;
            plan.confidence = result.decision.confidence;
            plan.context_field = self.context_field_id();
            plan.revisit = revisit.map(|baseline| Arc::new((baseline, result.field.clone())));
        });
        self.fix_converted_capitals(&plan)
    }

    /// What a word is once a right read let it be asked: one that waits for its neighbour, or a kept word.
    fn read_at_last(&self, waited: WaitingContextWord, result: &ContextResult, kept: &mut Vec<Arc<KeptWord>>) -> Option<WaitingContextWord> {
        let prediction = result.prediction.as_ref().expect("a word asked with a right read has the model's answer");
        technical_event!(
            self.shared, "unread_word_asked", "wait_id": waited.diagnostic_id, "action": prediction.action.as_str(),
            "converts": result.decision.should_convert,
        );
        let read = WaitingContextWord {
            decision: result.decision.clone(),
            field: result.field.clone().expect("a right read has a field"),
            settles_on_pause: prediction.action == ContextAction::Wait,
            unread: None,
            ..waited
        };
        if result.decision.should_convert || matches!(prediction.action, ContextAction::Wait | ContextAction::Suggest) {
            return Some(read);
        }
        kept.push(Arc::new(KeptWord { baseline: read.baseline.clone(), ..KeptWord::of_waiting(&read) }));
        None
    }

    fn boundary_of(waiting: &WaitingContextWord) -> &str {
        waiting.plan.boundary.as_ref().map_or("", |boundary| boundary.character.as_str())
    }
}
