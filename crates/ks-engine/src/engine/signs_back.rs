//! A correction of signs alone, taken back by Pause or by the undo hotkey, and left alone once the person typed the sign again.
//!
//! Pause and undo know the last corrected word and take it back with the signs after it. Where no word was in reach (`log()? ` that became
//! `log(), `, `ХЪ ` that became `{} `) they did nothing, and a sign erased and typed again was corrected once more.

use super::logging::technical_event;
use super::{CorrectionPlan, EngineCore, PlanRef, Stroke, Strokes, Update, key_of, pystr};
use crate::constants::{KEPT_SIGNS_PLAN_MODE, SIGNS_BACK_PLAN_MODE, UNDO_AVAILABLE_WINDOW_SECONDS, UNSCORED_CORRECTION_CONFIDENCE};
use ks_cast::To as _;
use std::sync::Arc;

/// The last correction that changed signs.
#[derive(Clone, Debug)]
pub(crate) struct SignsShown {
    plan: PlanRef,
    /// The line before those signs.
    before: String,
    at: f64,
    /// It changed nothing else, and nothing was typed since: Pause and undo take the signs back.
    last: bool,
}

/// Signs the person took back, or erased the correction of: typed again at the same place they stay as typed.
#[derive(Clone, Debug)]
pub(crate) struct SignsDeclined {
    before: String,
    signs: String,
}

impl SignsDeclined {
    /// `text`: the signs, which the word after them may follow (`? н` that became `, н`).
    fn new(before: String, text: &str) -> SignsDeclined {
        SignsDeclined { before, signs: text.split(' ').next().unwrap_or_default().to_owned() }
    }
}

impl EngineCore {
    /// `plan` has just been typed: note it where it changed signs, alone or before its word (`? пштч` that became `, nginx`). Signs alone
    /// are the last thing changed until something (`late`) is typed after them.
    pub(super) fn note_signs_shown(&mut self, plan: &PlanRef, late: &[Stroke]) {
        self.signs_left_behind();
        let opens = |text: &str| text.chars().next().filter(|first| !first.is_alphanumeric());
        let alone = matches!(plan.mode, KEPT_SIGNS_PLAN_MODE | "sign") && plan.original != plan.replacement;
        let before_a_word = opens(&plan.original).zip(opens(&plan.replacement)).is_some_and(|(typed, shown)| typed != shown);
        if plan.automatic && (alone || before_a_word) {
            let last = alone && late.is_empty() && self.strokes.is_empty();
            let shown = self.line_before(plan).map(|before| SignsShown { plan: plan.clone(), before, at: self.monotonic(), last });
            self.signs_shown = shown;
        }
    }

    /// The line before what `plan` typed.
    fn line_before(&self, plan: &PlanRef) -> Option<String> {
        let end: String = plan.replacement.chars().chain(plan.trailing.iter().chain(&plan.boundary).flat_map(|key| key.character.chars())).collect();
        self.line_typed().strip_suffix(&end).map(str::to_owned)
    }

    /// Something is typed after the signs: Pause and undo reach them no longer.
    pub(super) fn signs_left_behind(&mut self) {
        if let Some(shown) = self.signs_shown.as_mut() {
            shown.last = false;
        }
    }

    /// Pause right after the signs alone were changed gives them back; false where the last correction was of a word, or of the signs of
    /// one that goes back with them (`CorrectionPlan::signs_of`).
    pub(super) fn signs_alone_back(&mut self, trigger_keycode: i64) -> bool {
        self.take_signs_back(trigger_keycode, |shown| shown.plan.signs_of.is_none())
    }

    /// The same for the undo hotkey where it finds no word to take back, for as long as it reaches any correction.
    pub(super) fn undo_signs(&mut self, trigger_keycode: i64) -> bool {
        let now = self.monotonic();
        self.take_signs_back(trigger_keycode, |shown| now - shown.at <= UNDO_AVAILABLE_WINDOW_SECONDS)
    }

    fn take_signs_back(&mut self, trigger_keycode: i64, reached: impl Fn(&SignsShown) -> bool) -> bool {
        let Some(shown) = self.signs_shown.clone().filter(|shown| shown.last && reached(shown)) else { return false };
        technical_event!(self.shared, "signs_taken_back", "mode": shown.plan.mode, "characters": pystr::len(&shown.plan.original), "application": shown.plan.application);
        let plan = self.signs_back(&shown.plan);
        self.queue_undo(plan, trigger_keycode);
        true
    }

    /// The plan that types the signs of `shown` as they were typed. The layout that is on stays: a sign goes by the key it has there, and
    /// one that layout has no key for (`&`) by the key it was typed by, with the layout given back after it.
    fn signs_back(&self, shown: &PlanRef) -> PlanRef {
        let on = self.shared.current_group();
        let typed: &Strokes = if shown.replaced_strokes.is_empty() { &shown.strokes } else { &shown.replaced_strokes };
        let key = |(stroke, character): (&Stroke, char)| {
            let stands = stroke.character_for(on.to::<i32>()).chars().eq(std::iter::once(character));
            if stands { Some(stroke.clone()) } else { self.backend.letter_key(on.to::<i32>(), character).map(key_of) }
        };
        let here: Option<Strokes> = typed.iter().zip(shown.original.chars()).map(key).collect();
        // Such a sign takes the other layout, which goes back with the space after it: a key of the plan or its boundary.
        let other = here.is_none();
        let kept_tail = usize::from(other && typed.last().is_some_and(|key| key.character == " "));
        let layout_returns = other && shown.boundary.is_some();
        let (strokes, target) = here.map_or_else(|| (typed.clone(), shown.source_group), |keys| (keys, on));
        Arc::new(CorrectionPlan {
            automatic: false,
            mode: SIGNS_BACK_PLAN_MODE,
            trailing: shown.trailing.clone(),
            replaced_strokes: shown.strokes.clone(),
            layout_returns,
            kept_tail,
            ..CorrectionPlan::new(strokes, shown.boundary.clone(), on, target, shown.replacement.clone(), shown.original.clone(), UNSCORED_CORRECTION_CONFIDENCE, &shown.application)
        })
    }

    /// The signs are typed back: they are what the person meant, whatever word comes after them.
    pub(super) fn signs_typed_back(&mut self, plan: &PlanRef) {
        self.pending_boundary_sign = None;
        self.typed_after_correction = None;
        self.signs_shown = None;
        self.signs_declined = self.line_before(plan).map(|before| SignsDeclined::new(before, &plan.replacement));
        self.shared.update(Update {
            current_group: Some(plan.source_group),
            last_action: Some(format!("{} → {}", plan.original.trim_end(), plan.replacement.trim_end())),
            last_error: Some(String::new()),
            ..Update::default()
        });
    }

    /// Backspace after a correction of signs: typed at that place once more, they are erased by it, and the person means them otherwise.
    pub(super) fn signs_erased(&mut self) {
        if let Some(shown) = self.signs_shown.take() {
            self.signs_declined = Some(SignsDeclined::new(shown.before, &shown.plan.original));
        }
    }

    /// Whether the line ends in signs the person took back or erased, typed again at the same place: they stay.
    pub(super) fn signs_typed_anew(&self) -> bool {
        self.signs_declined.as_ref().is_some_and(|declined| self.line_typed().trim_end_matches(' ').strip_prefix(declined.before.as_str()) == Some(declined.signs.as_str()))
    }
}
