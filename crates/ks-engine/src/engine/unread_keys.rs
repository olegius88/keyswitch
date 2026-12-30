//! The keys typed after a finished word while its correction still waits: for its own key, Shift or the next letters to come up, or for
//! the field to show the word.
//!
//! A correction takes the letters begun after it along: they are deleted with the word and typed again in the new layout
//! (`collect_late_input`), and come back as keys just typed. The next sign or the end of the next word dropped it instead: `map()`, both
//! brackets under one Shift, stayed `ьфз()`, and whoever types without a gap between the keys lost a correction decided already. Of
//! 2 400 messages with words of both scripts, 143 came out worse with three keys in five overlapping than with none.
//!
//! So such a key, and every key of text after it, is not read yet. It stands behind the letters of `strokes`, from `unread_from` on, and
//! goes with the correction as they do: read after it, in the layout it leaves on, the keys are those of a person who types slowly.
//! Where the correction is given up, or another key than one of text comes first, they are read then, in order.
//!
//! An Enter or Tab the hook keeps back is no such key: nothing stands behind it, and it waits as they do. The message of a quick typist
//! ends before the keys of its words were all up once: read at its Enter, every word dropped the correction of the one before it, and
//! `rfr ltkf dct ` with Enter went out with `rfr ltkf` in it. The correction is made with those keys behind it, and the Enter is read
//! again after the last of them.

use std::sync::Arc;

use super::{is_modifier_key, EngineCore, EngineResult, KeyEvent, PlanRef, QueueItem, Stroke};
use crate::constants::{MENTION_HIDDEN_PLAN_MODE, SNIPPET_PLAN_MODE, UNREAD_KEYS_MAX};

impl EngineCore {
    /// The correction of a finished word that waits.
    pub(super) fn correction_waiting(&self) -> Option<&PlanRef> {
        let plan = self.pending.as_ref().or_else(|| self.field_wait.as_ref().map(|waiting| &waiting.plan))?;
        let finished = plan.word_is_over();
        (plan.automatic && finished && ![SNIPPET_PLAN_MODE, MENTION_HIDDEN_PLAN_MODE].contains(&plan.mode)).then_some(plan)
    }

    /// Whether `event` is a key of text typed on in the same layout, which a correction can take along. A window that takes a
    /// correction key by key, with a pause after each (remote control), is given no more of them.
    fn goes_along(&self, event: &KeyEvent) -> bool {
        // The layout the word ended in: of two words that go together the second may have been switched while it was typed, and what is
        // typed after it comes in the layout of the correction (`ру wanted to`).
        let stands = |plan: &PlanRef| {
            i64::from(event.group) == plan.boundary.as_ref().map_or(plan.source_group, |boundary| i64::from(boundary.group)) && Self::follows_word(plan, event)
        };
        !event.deferred
            && !event.synthetic
            && (event.character == " " || Self::safe_text_stroke(event))
            && self.strokes.len() < UNREAD_KEYS_MAX
            && self.symbol_strokes.is_empty()
            && self.mention_shown.is_none()
            && !self.backend.typed_key_by_key()
            && self.correction_waiting().is_some_and(stands)
    }

    /// Leaves `event` unread, the key that would have dropped the waiting correction; false where none waits that can take it along.
    pub(super) fn left_unread(&mut self, event: &Stroke) -> bool {
        if self.reading_unread || !self.goes_along(event) {
            return false;
        }
        self.unread_from = Some(self.strokes.len());
        self.keep_unread(event);
        true
    }

    /// A key after the first one left unread.
    pub(super) fn keep_unread(&mut self, event: &Stroke) {
        if self.strokes.is_empty() {
            self.source_group = i64::from(event.group);
        }
        self.strokes.push(event.clone());
    }

    /// Before a key that is pressed now: one that is no text, or comes in another layout, finds everything before it read.
    pub(super) fn read_before(&mut self, event: &KeyEvent) -> EngineResult<()> {
        if self.unread_from.is_some() && event.pressed && !is_modifier_key(&event.key_name) && !self.goes_along(event) && !self.waits_for_correction(event) {
            self.read_unread()?;
        }
        Ok(())
    }

    /// Whether `event` is kept back, an Enter or Tab, behind keys typed after a word whose correction is still to come.
    pub(super) fn waits_for_correction(&self, event: &KeyEvent) -> bool {
        event.deferred && !self.strokes.is_empty() && self.correction_waiting().is_some()
    }

    /// Every key is up: the correction the Enter kept back waits for (`action_behind`). It takes the keys typed after its word along, and
    /// the Enter behind them (`collect_late_input`). Where it is given up, they are read as they stand, and the Enter after them.
    pub(super) fn correct_ahead_of_action(&mut self) {
        if let Some(plan) = self.pending.take() {
            self.learning_prompt_after = None;
            self.execute_correction(plan, None);
        }
        if self.field_wait.is_none() {
            self.action_goes_on("read_after_keys");
        }
    }

    /// The Enter kept back behind such keys, taken out to be queued behind them, with its key-up if it is up: the engine takes it anew.
    /// Empty for one that stands behind none.
    pub(super) fn take_action_behind(&mut self) -> Vec<QueueItem> {
        let Some(action) = self.deferred_action.take_if(|_| self.action_behind) else {
            return Vec::new();
        };
        self.action_behind = false;
        self.action_deadline = 0.0;
        self.withheld_in_hand = None;
        let up = !self.pressed.contains(&action.keycode);
        self.key_came_up(action.keycode);
        let released = up.then(|| QueueItem::Key(Arc::new(KeyEvent { pressed: false, deferred: false, ..(*action).clone() })));
        std::iter::once(QueueItem::Key(action)).chain(released).collect()
    }

    /// After a key or a timer: the correction that kept keys unread was given up, and they are read. One they bring is made at once
    /// where its keys are up already.
    pub(super) fn read_left_behind(&mut self) -> EngineResult<()> {
        if self.unread_from.is_none() || self.correction_waiting().is_some() {
            return Ok(());
        }
        let last = self.strokes.last().cloned();
        self.read_unread()?;
        if let Some(last) = last {
            self.maybe_execute_pending(&KeyEvent { pressed: false, ..(*last).clone() })?;
        }
        Ok(())
    }

    /// Reads the keys left unread, in order, as they were typed.
    pub(super) fn read_unread(&mut self) -> EngineResult<()> {
        let Some(from) = self.unread_from.take() else { return Ok(()) };
        let later = self.strokes.split_off(from.min(self.strokes.len()));
        if self.strokes.is_empty() {
            self.source_group = -1;
        }
        // The text before a word is what stood there as it was typed, without the keys that came after it.
        let text: String = later.iter().map(|key| key.character.as_str()).collect();
        let observed = self.context_policy.stream.withdraw(&text);
        let mut before = self.context_policy.stream.text.chars().next_back().map_or_else(String::new, String::from);
        self.reading_unread = true;
        let read = later.iter().enumerate().try_for_each(|(place, key)| {
            if observed {
                self.context_policy.stream.observe(key);
            }
            self.character_before_key = std::mem::replace(&mut before, key.character.clone());
            self.last_key_character.clone_from(&key.character);
            // The first was noted as a key of text before it was left unread.
            if place == 0 { self.word_key(key.clone()) } else { self.text_key(key.clone()) }
        });
        self.reading_unread = false;
        if u32::try_from(self.pending_trigger_keycode).is_ok_and(|keycode| !self.pressed.contains(&keycode)) {
            // The key the correction waits for came up before it was read.
            self.pending_trigger_keycode = -1;
        }
        read
    }
}
