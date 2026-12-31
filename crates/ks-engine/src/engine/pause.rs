//! The user stopped typing: a word waiting for its neighbour decides, and a word left open is judged.

use super::decide::WordOptions;
use super::logging::{technical_event, WordEvaluation};
use super::{Stroke, EngineCore, EngineResult, CONTEXT_PHRASE_PLAN_MODE, CONTEXT_WAIT_SETTLE_MIN_SECONDS, PAUSE_WORD_START_MAX_LETTERS, STALE_PRESS_SECONDS, KeyEvent, ms, sorted_keycodes, text_for_group, Strokes, InsertionPoint, pystr, PlanRef, DetectionDecision, Arc, KeptWord, Update, WaitingContextWord};
use ks_cast::To as _;
use ks_context::context_policy::DecideOptions as PolicyOptions;
use ks_lang::constants::{SYNTHETIC_FREQUENCY_DIVISOR, SYNTHETIC_FREQUENCY_FLOOR};
use ks_lang::intent_model::CorrectionTrigger;

fn characters_of(parts: &[&[Stroke]]) -> String {
    parts.iter().flat_map(|part| part.iter()).map(|stroke| stroke.character.as_str()).collect()
}

impl EngineCore {
    // The user stopped typing: a wait with no next word coming has to decide.
    //
    // A waiting word is a word whose direction the model wanted the next word to
    // settle. When the next word arrives, `resolve_context_wait` decides the pair.
    // When it does not, the wait used to lapse in silence and the word stood as
    // typed - which is a refusal the user never asked for, and it is how `ша ` came
    // to stay itself where the curated table names `if`. The pause is the moment
    // that possibility ends, so the word is decided once more with the pause
    // trigger, where a curated exception applies and the model still decides
    // everything else.
    //
    // A conversion decided here is made here, as a pause correction is. It used to
    // be left pending until the next key came up, and by then that key was in the
    // field after the word: the correction typed it again in the other layout, so
    // `tot ` + pause + `вход` gave `еще dход`. A key still down at the pause puts
    // the decision off to a later timer, as it puts off a pause correction. Being a
    // correction at a pause, it is made only while KeySwitch is on and corrects at
    // a pause; otherwise the word waits on for its neighbour.
    fn settle_context_wait_after_pause(&mut self, now: f64) -> EngineResult<()> {
        let (Some(waiting), Some(last)) = (self.context_waiting.as_ref(), self.last_word_input_at) else {
            return Ok(());
        };
        let settle_after = if self.pause_delay() > CONTEXT_WAIT_SETTLE_MIN_SECONDS { self.pause_delay() } else { CONTEXT_WAIT_SETTLE_MIN_SECONDS };
        if self.pending.is_some()
            || !self.strokes.is_empty()
            || now < last + settle_after
            || self.last_committed_stale
            || waiting.asked_at_pause
            || waiting.window != self.focus_or_zero()
            || !self.context_assists()
            || !self.flag("enabled", true)
            || !self.flag("detection.correct_on_pause", true)
        {
            return Ok(());
        }
        self.prune_stale_presses(now, STALE_PRESS_SECONDS, None);
        let waiting = self.context_waiting.clone().expect("checked above");
        if !self.pressed.is_empty() || !self.modifier_keycodes.is_empty() {
            if self.wait_deferral_logged != waiting.diagnostic_id {
                self.wait_deferral_logged = waiting.diagnostic_id;
                let reason = if self.modifier_keycodes.is_empty() { "keys_pressed" } else { "modifiers_pressed" };
                self.log_context_wait("context_wait_deferred", Some(&waiting), reason, &[]);
            }
            return Ok(());
        }
        if waiting.unread == Some(0) {
            return Ok(());
        }
        if !waiting.settles_on_pause && waiting.unread.is_none() {
            self.hold_context_wait_past_pause("suggestion_not_settled");
            return Ok(());
        }
        let application = self.backend.active_application();
        if waiting.plan.application != application || self.application_excluded(&application) {
            self.log_context_wait("context_wait_cancelled", Some(&waiting), "preconditions_changed", &[]);
            self.context_waiting = None;
            return Ok(());
        }
        if let Some(pauses) = waiting.unread {
            return self.settle_unread_after_pause(now, waiting, pauses);
        }
        // A word converted at its space has nothing left to convert when no next word comes, as at Enter
        // (`settle_context_wait_at_action`): `gj ` became `по `, and a second later `по ` was erased and typed again.
        if waiting.converted {
            self.log_context_wait("context_wait_cancelled", Some(&waiting), "already_converted", &[]);
            self.context_waiting = None;
            return Ok(());
        }
        if !self.waiting_word_at_caret(&waiting) {
            self.log_context_wait("context_wait_cancelled", Some(&waiting), "observed_suffix_changed", &[]);
            self.context_waiting = None;
            return Ok(());
        }
        let mode = self.text_setting("detection.context_policy", "assist");
        let result = self.context_policy.decide(&waiting.decision, &waiting.plan.replacement, waiting.plan.target_group, &self.detector, "pause", &mode, &PolicyOptions {
            field_override: Some(waiting.field.clone()),
            ..PolicyOptions::default()
        })?;
        if !result.decision.should_convert {
            self.hold_context_wait_past_pause("pause_kept_the_word");
            return Ok(());
        }
        self.context_waiting = None;
        let pending_sign = self.pending_boundary_sign.take();
        self.log_context_wait("context_wait_settled", Some(&waiting), "pause", &[]);
        self.learning_prompt_after = None;
        let confidence = result.decision.confidence;
        let plan = waiting.plan.replaced_with(|plan| plan.confidence = confidence);
        let plan = self.attach_boundary_sign(pending_sign.as_ref(), &plan);
        self.execute_correction(plan, None);
        Ok(())
    }

    /// Whether the text observed still ends with the waiting word as typed and its space, so that its correction, which
    /// erases the word and the space, erases them and nothing else.
    ///
    /// A key that starts no word does not end the wait: a second space stood between the word and the caret, and the
    /// correction made at a pause or at Enter erased that space and left the first letter of the word: `that`, End,
    /// `gjrf`, two spaces and Enter gave `that gпока `. The next word was already asked only after this check
    /// (`resolve_context_wait`). A word converted at its space is asked at neither.
    fn waiting_word_at_caret(&self, waiting: &WaitingContextWord) -> bool {
        let boundary = waiting.plan.boundary.as_ref().map_or("", |boundary| boundary.character.as_str());
        self.context_policy.stream.text.ends_with(&format!("{}{boundary}", waiting.plan.original))
    }

    /// A pause that did not convert a waiting word leaves it waiting for its next word, asked no more at later pauses.
    ///
    /// The pause is the word's last chance when no next word comes, not the end of the wait: a thought between two
    /// words is a pause too. Ended there, a word the model wanted its neighbour to settle stood as typed when the
    /// neighbour came, and the neighbour was never asked about it: `compose`, `b`, a second and a half, `runbook`
    /// (the laptop, 15.11.2026, `и` meant), and `redis b nats` gave `и` typed without the stop and `b` with it. The
    /// wait still ends as before on the next word, another window, a caret move, Backspace, a changed field or its
    /// deadline.
    fn hold_context_wait_past_pause(&mut self, reason: &str) {
        self.context_waiting.as_mut().expect("a pause holds only a word that waits").asked_at_pause = true;
        self.log_context_wait("context_wait_held", self.context_waiting.as_ref(), reason, &[]);
    }

    /// Enter or Tab arrived while a word waits for its next word: no next word is coming.
    ///
    /// The word is asked once more with the action's trigger, the question it would have been asked had the action
    /// followed it without the space, and a conversion is made before the action goes through (`maybe_execute_pending`).
    /// The action used to end the wait in silence: `jr`, a space and Enter sent `jr` alone in Telegram where `ок` was
    /// meant, while `jr` and Enter at once was asked at Enter (the laptop, 02.11.2026). A suggestion is asked again too:
    /// a pause brings no new context, but the end of the message is the action's own question. A word already
    /// converted at its boundary has nothing left to convert.
    pub fn settle_context_wait_at_action(&mut self, event: &KeyEvent) -> EngineResult<()> {
        let Some(waiting) = self.context_waiting.clone() else {
            return Ok(());
        };
        if waiting.converted
            || self.pending.is_some()
            || self.last_committed_stale
            || waiting.window != self.focus_or_zero()
            || !self.context_assists()
            || !self.flag("enabled", true)
            || !self.boundary_enabled(event)
        {
            return Ok(());
        }
        let application = self.backend.active_application();
        if waiting.plan.application != application || self.application_excluded(&application) {
            return Ok(());
        }
        let trigger = Self::trigger_for_boundary(event);
        if waiting.unread.is_some() {
            return self.settle_unread_at_action(&waiting, trigger);
        }
        if !self.waiting_word_at_caret(&waiting) {
            self.log_context_wait("context_wait_cancelled", Some(&waiting), "observed_suffix_changed", &[]);
            self.context_waiting = None;
            return Ok(());
        }
        let mode = self.text_setting("detection.context_policy", "assist");
        let result = self.context_policy.decide(&waiting.decision, &waiting.plan.replacement, waiting.plan.target_group, &self.detector, trigger.as_str(), &mode, &PolicyOptions {
            field_override: Some(waiting.field.clone()),
            ..PolicyOptions::default()
        })?;
        self.context_waiting = None;
        if !result.decision.should_convert {
            self.log_context_wait("context_wait_cancelled", Some(&waiting), "action_kept_the_word", &[]);
            return Ok(());
        }
        self.log_context_wait("context_wait_settled", Some(&waiting), trigger.as_str(), &[]);
        self.learning_prompt_after = None;
        let pending_sign = self.pending_boundary_sign.take();
        let confidence = result.decision.confidence;
        let plan = waiting.plan.replaced_with(|plan| plan.confidence = confidence);
        self.pending = Some(self.attach_boundary_sign(pending_sign.as_ref(), &plan));
        Ok(())
    }

    pub fn maybe_correct_after_pause(&mut self, now: Option<f64>) -> EngineResult<()> {
        let at = now.unwrap_or_else(|| self.monotonic());
        self.settle_context_wait_after_pause(at)?;
        if !self.pause_correction_pending {
            return Ok(());
        }
        // A word of a third layout has no language model to judge it, at a pause as at a boundary.
        if !self.flag("detection.correct_on_pause", true) || !self.flag("enabled", true) || !self.in_models(self.source_group) {
            self.reset_pause_correction();
            return Ok(());
        }
        let Some(last_input) = self.last_word_input_at else {
            self.reset_pause_correction();
            return Ok(());
        };
        let current_time = now.unwrap_or_else(|| self.monotonic());
        let idle_ms = ms(current_time - last_input);
        // The deadline as a caller computes it: `now - last < delay` reads 0.6999999999999993 for 0.7 s after 10.0 s.
        if current_time < last_input + self.pause_delay() {
            return Ok(());
        }
        self.prune_stale_presses(current_time, STALE_PRESS_SECONDS, None);
        let deferral = if !self.pressed.is_empty() {
            Some("keys_pressed")
        } else if !self.modifier_keycodes.is_empty() {
            Some("modifiers_pressed")
        } else if self.pending.is_some() || self.correction_waiting().is_some() {
            // The one that waits for its field goes first, with the letters after its word (`unread_keys`): judged at the pause as one
            // word, they took its place, and the word before them stayed.
            Some("correction_pending")
        } else {
            None
        };
        if let Some(deferral) = deferral {
            if !self.pause_deferral_logged {
                self.pause_deferral_logged = true;
                technical_event!(
                    self.shared, "pause_correction_deferred",
                    "reason": deferral,
                    "idle_ms": idle_ms,
                    "pressed_keycodes": sorted_keycodes(&self.pressed),
                    "modifier_keycodes": sorted_keycodes(&self.modifier_keycodes),
                );
            }
            return Ok(());
        }

        self.pause_correction_pending = false;
        if self.strokes.is_empty() {
            return Ok(());
        }
        let typed = self.strokes.clone();
        let source_group = self.source_group;
        let mut head = self.literal_head(&typed, source_group);
        let (mut strokes, mut trailing, mut segmentation_certain, _abstained) = self.completed_word(&typed[head..], source_group);
        let application = self.backend.active_application();
        if self.insertion_holds(&text_for_group(&typed, source_group), &self.typed_ahead(&typed), &application) {
            // Typed into a word, every key is part of it: `,` between `те` and `е`
            // is the `б` of `тебе`, not punctuation in front of a word.
            head = 0;
            strokes.clone_from(&typed);
            trailing = Vec::new();
            segmentation_certain = true;
        }
        if !trailing.is_empty() && self.pause_trailing_continues_target(&strokes, &trailing, source_group) {
            // A pause mid-word right after a layout-letter key (`gtht[` = `перех…`) must not strand that key as
            // literal punctuation (`пере[`) when the whole reading continues more frequent words in the target layout.
            strokes.append(&mut trailing);
        }
        if head == 0
            && !self.insertion.as_ref().is_some_and(InsertionPoint::inside_word)
            && self.letter_and_sign(&mut strokes, &mut trailing, source_group, &application, CorrectionTrigger::Pause, "")?
        {
            segmentation_certain = true;
        }
        let mut signs: Strokes = Vec::new();
        if trailing.is_empty() && segmentation_certain && !self.insertion.as_ref().is_some_and(InsertionPoint::inside_word) {
            // Letters at the end that are signs in the other layout are split off and replayed, as at a
            // boundary (commit_word): `What.` typed in the Russian layout and left without a space was
            // judged whole, with its period, and the shape check refused the conversion.
            let count = self.replayed_signs(&strokes, source_group);
            if count != 0 {
                signs = strokes.split_off(strokes.len() - count);
            }
        }
        let manual_layout_selected = self.word_protected(source_group);
        let mut original = text_for_group(&strokes, source_group);
        let mut literal_head = text_for_group(&typed[..head], source_group);
        let mut alternatives = self.alternatives_of(&strokes, source_group);
        let mut excluded = self.application_excluded(&application);
        if manual_layout_selected {
            let protection = self.protection_details();
            self.log_word_evaluation(WordEvaluation {
                trigger: "pause",
                original: &original,
                alternatives: &alternatives,
                application: &application,
                enabled: true,
                trigger_enabled: true,
                manual_layout_protected: true,
                application_excluded: excluded,
                decision: None,
                caret_unknown: false,
                protection: Some(protection),
                source_group: Some(source_group),
                early_switch_origin: self.early_switch_origin,
                idle_ms: Some(idle_ms),
                context: None,
                literal_head: &literal_head,
            })?;
            return Ok(());
        }
        if excluded {
            self.log_word_evaluation(WordEvaluation {
                trigger: "pause",
                original: &original,
                alternatives: &alternatives,
                application: &application,
                enabled: true,
                trigger_enabled: true,
                manual_layout_protected: false,
                application_excluded: true,
                decision: None,
                caret_unknown: false,
                protection: None,
                source_group: Some(source_group),
                early_switch_origin: self.early_switch_origin,
                idle_ms: Some(idle_ms),
                context: None,
                literal_head: &literal_head,
            })?;
            return Ok(());
        }
        if !segmentation_certain {
            return Ok(());
        }
        if self.retyping_erased_word(&typed) {
            // The word the engine converted here was erased, and these letters begin it again as first typed.
            technical_event!(self.shared, "pause_correction_skipped", "reason": "retyping_erased_word", "idle_ms": idle_ms, "word_characters": pystr::len(&original));
            return Ok(());
        }
        let inside_word = self.insertion.as_ref().is_some_and(InsertionPoint::inside_word);
        let target = alternatives.first().map_or(source_group, |entry| entry.0);
        let alternative = alternatives.iter().find(|entry| entry.0 == target).map_or("", |entry| entry.1.as_str()).to_owned();
        if self.late_stroke_dirty_from.is_none() && trailing.is_empty() && head == 0 && !inside_word && self.word_begun(&original, source_group, &alternative, target, &application)? {
            // A pause in the middle of a word is a pause to think: the word is decided at its boundary.
            technical_event!(self.shared, "pause_correction_skipped", "reason": "word_begun", "idle_ms": idle_ms, "word_characters": pystr::len(&original));
            return Ok(());
        }
        let inside = if !trailing.is_empty() || head != 0 || !signs.is_empty() {
            None
        } else {
            self.decide_inside_word(&strokes, source_group, &alternatives, &application, CorrectionTrigger::Pause, None)?
        };
        let mut decision = if let Some(inside) = inside.clone() { inside } else {
            let closing: Strokes = trailing.iter().chain(signs.iter()).cloned().collect();
            let following = alternatives.iter().map(|(group, _)| (*group, text_for_group(&closing, *group))).collect();
            self.decide_word(&original, &alternatives, source_group, &application, CorrectionTrigger::Pause, WordOptions {
                literal_tail: characters_of(&[&trailing, &signs]),
                following: Some(following),
                ..WordOptions::default()
            })?
        };
        let stem = strokes.clone();
        let stem_signs = signs.clone();
        if !signs.is_empty() && !decision.should_convert {
            // As at a boundary (commit_word): the tail is split off only for a word the model converts without it.
            strokes.append(&mut signs);
            original = text_for_group(&strokes, source_group);
            alternatives = alternatives.iter().map(|(group, _)| (*group, text_for_group(&strokes, *group))).collect();
            let following = alternatives.iter().map(|(group, _)| (*group, text_for_group(&trailing, *group))).collect();
            decision = self.decide_word(&original, &alternatives, source_group, &application, CorrectionTrigger::Pause, WordOptions {
                literal_tail: characters_of(&[&trailing]),
                following: Some(following),
                ..WordOptions::default()
            })?;
        }
        if inside.is_none() && head == 0 && !decision.should_convert && let Some(origin) = self.early_switch_origin {
            if trailing.is_empty() {
                if self.joined_head(&stem, source_group) > 0 {
                    // As at a boundary (commit_word): settle a hyphenated early switch before deciding its joined part,
                    // so a false early switch reverts whole while a valid English head still splits cleanly.
                    decision = self.settle_early_switch(decision, &stem, [source_group, origin], &application, CorrectionTrigger::Pause, None, false)?;
                }
            } else {
                decision = self.settle_early_switch_with_trailing(
                    decision, &mut strokes, &mut trailing, &mut original, &mut alternatives, source_group, origin, &application,
                    CorrectionTrigger::Pause, None,
                )?;
            }
        }
        if inside.is_none() && head == 0 && trailing.is_empty() {
            decision = self.settle_part_after(decision, &strokes, source_group, &application, CorrectionTrigger::Pause, None)?;
            let targets: Vec<i64> = alternatives.iter().map(|entry| entry.0).collect();
            if let Some((split, part)) =
                self.decide_joined_part(&stem, &stem_signs, source_group, &targets, &application, CorrectionTrigger::Pause, None, &decision)?
            {
                // As at a boundary (commit_word): the token converts after its hyphen.
                head = split;
                decision = part;
                strokes = stem[head..].to_vec();
                signs = stem_signs;
                original = text_for_group(&strokes, source_group);
                alternatives = alternatives.iter().map(|(group, _)| (*group, text_for_group(&strokes, *group))).collect();
                literal_head = text_for_group(&typed[..head], source_group);
            }
        }
        excluded = self.application_excluded(&application);
        self.log_word_evaluation(WordEvaluation {
            trigger: "pause",
            original: &original,
            alternatives: &alternatives,
            application: &application,
            enabled: true,
            trigger_enabled: true,
            manual_layout_protected: false,
            application_excluded: false,
            decision: Some(&decision),
            caret_unknown: false,
            protection: None,
            source_group: Some(source_group),
            early_switch_origin: self.early_switch_origin,
            idle_ms: Some(idle_ms),
            context: None,
            literal_head: &literal_head,
        })?;
        // The early switch converted this word while it was typed, and a word before it waits for it: as at a space
        // (commit_word), the switched word is that word's neighbour converted from its layout, and the pair converts
        // together. The early switch once never ran while a word waited, and the word itself converted here with the
        // waiting one; with the switch let run, `d ghjtr` and a stop for thought left `d проек` where `в проек` was meant.
        // Signs are split only off a word that converts without them or off the last part of a joined token.
        let switched_pair = match self.early_switch_origin {
            Some(origin)
                if origin != source_group
                    && !decision.should_convert
                    && inside.is_none()
                    && head == 0
                    && trailing.is_empty()
                    && self.late_stroke_dirty_from.is_none() =>
            {
                let neighbour = DetectionDecision {
                    should_convert: true,
                    source_group: origin,
                    target_group: source_group,
                    replacement: original.clone(),
                    ..decision.clone()
                };
                let waiting = self.context_waiting.clone();
                if waiting.is_none() {
                    None
                } else {
                    let Some((found, _)) = self.resolve_context_wait(waiting.as_ref(), &strokes, None, &neighbour, &application, &alternatives, true)? else {
                        // The pair stays as it is; the word that waits is asked again at the space.
                        return Ok(());
                    };
                    Some(found)
                }
            }
            _ => None,
        };
        if !decision.should_convert && switched_pair.is_none() {
            if let Some(plan) = self.number_at_a_pause(&typed, &application) {
                // The number ends here: keys typed on begin a token of their own.
                (self.strokes, self.symbol_strokes, self.insertion, self.source_group) = (Vec::new(), Vec::new(), None, -1);
                self.last_committed_stale = true;
                self.reset_pause_correction();
                self.execute_correction(Arc::new(plan), None);
                return Ok(());
            }
            if let Some(dirty) = self.late_stroke_dirty_from.take() {
                let plan = self.dirty_late_stroke_plan(
                    typed, None, source_group, self.late_stroke_origin(), dirty, "late_stroke", &application,
                );
                self.execute_correction(plan, None);
                return Ok(());
            }
            if !self.mention_head(&application).is_empty() {
                technical_event!(
                    self.shared, "mention_head_kept", "reason": "word_kept", "shown": false,
                    "application": application, "application_excluded": excluded,
                );
            }
            return Ok(());
        }

        self.early_switch_origin = None;
        self.early_switch_at = None;
        // A word converted at a pause is the neighbour a waiting word was waiting
        // for, exactly as at a space: `tot`, then `ghbdtn` and a pause before the
        // space converted `привет` alone, switched the layout, and the space in the
        // other layout ended the wait with `tot` left standing.
        let waiting = self.context_waiting.take();
        let provisional = self.provisional.take();
        let pending_sign = self.pending_boundary_sign.take();
        let mut kept = std::mem::take(&mut self.kept);
        let waiting = self.settle_unread(waiting, &mut kept, &text_for_group(&typed, source_group))?;
        let mut joint: Option<(PlanRef, DetectionDecision)> = None;
        if let (Some(found), Some(waited)) = (switched_pair, waiting.as_ref()) {
            let taken = self.take_along(&kept, &found, pystr::len(&waited.plan.original), &application, true)?;
            // The converted word before the one that waited goes back with the two of them, as at a space (`commit_word`).
            let taken = self.revert_with_next_word(provisional.as_ref(), &taken, &[])?.unwrap_or(taken);
            joint = Some((taken, decision.clone()));
        } else if !trailing.is_empty() || head != 0 || !signs.is_empty() {
            self.log_context_wait(
                "context_wait_cancelled", waiting.as_ref(), if !trailing.is_empty() || !signs.is_empty() { "literal_tail" } else { "literal_head" }, &[],
            );
            if head == 0 {
                // As at a space (commit_word): a word with a sign split off its end takes the words
                // before it along, a waiting one among them (`tot ghbdtn,`), and the sign stays as
                // typed after them. `lbre. rjire/` at the end of a message was left `lbre. кошку.`, and
                // with the sign alone split off, `я cgtie ljvjq/` was left `я cgtie домой.` (Tatoeba
                // development sentences typed as the sealed protocol types them, 23.10.2026).
                if let Some(waited) = waiting.as_ref().filter(|_| !trailing.is_empty() || !signs.is_empty()) {
                    kept.push(Arc::new(KeptWord::of_waiting(waited)));
                }
                // As at a space, a word converted without the sign split off its end is the word gone the other way, and
                // the sign goes back with the pair (`мы сщвуб`, `vs code,`).
                if trailing.is_empty() {
                    let next = self.plan_from_decision(&strokes, None, &application, &decision, "pause");
                    joint = self.revert_with_next_word(provisional.as_ref(), &next, &signs)?.map(|plan| (plan, decision.clone()));
                }
                if joint.is_none() {
                    let base = self.plan_from_decision(&strokes, None, &application, &decision, "pause");
                    let base = base.replaced_with(|plan| plan.trailing.clone_from(&trailing));
                    let base = self.with_signs(&base, &signs);
                    let taken = self.take_along(&kept, &base, pystr::len(&original), &application, false)?;
                    if taken.mode == CONTEXT_PHRASE_PLAN_MODE {
                        joint = Some((taken, decision.clone()));
                    }
                }
            }
        } else {
            joint = self.resolve_context_wait(waiting.as_ref(), &strokes, None, &decision, &application, &alternatives, false)?;
            if let (Some(found), Some(waited)) = (joint.clone(), waiting.as_ref()) {
                let taken = self.take_along(&kept, &found.0, pystr::len(&waited.plan.original), &application, false)?;
                let taken = self.revert_with_next_word(provisional.as_ref(), &taken, &[])?.unwrap_or(taken);
                joint = Some((taken, found.1));
            }
            if joint.is_none() {
                let next = self.plan_from_decision(&strokes, None, &application, &decision, "pause");
                joint = self.revert_with_next_word(provisional.as_ref(), &next, &[])?.map(|plan| (plan, decision.clone()));
            }
            if joint.is_none() {
                let base = self.plan_from_decision(&strokes, None, &application, &decision, "pause");
                let taken = self.take_along(&kept, &base, pystr::len(&original), &application, false)?;
                if taken.mode == CONTEXT_PHRASE_PLAN_MODE {
                    joint = Some((taken, decision.clone()));
                }
            }
        }
        let plan = if let Some((plan, _)) = joint { plan } else {
            // As at a boundary (`commit_word`): with a part of the token left before the word, the sign is not next to it.
            let mention = if head == 0 { self.mention_head(&application) } else { Vec::new() };
            let base = self.plan_from_decision(&strokes, None, &application, &decision, "pause");
            let base = base.replaced_with(|plan| {
                plan.trailing.clone_from(&trailing);
                // A sign left after the word at a pause is a key with a letter on it: never the quote that opened it.
                plan.head.clone_from(&mention);
            });
            let mut plan = self.with_signs(&base, &signs);
            if inside.is_none()
                && head == 0
                && signs.is_empty()
                && mention.is_empty()
                && !self.is_ortho_inline_term(decision.source_group)
            {
                // Asked again if the next word goes back the other way (provisional_after_pause, word_of_the_pause_ends).
                let field = self.context_result.as_ref().and_then(|result| result.field.clone());
                let revisit = self.last_baseline.clone().map(|baseline| Arc::new((baseline, field)));
                plan = plan.replaced_with(|plan| plan.revisit = revisit);
            }
            plan
        };
        let plan = self.attach_boundary_sign(pending_sign.as_ref(), &plan);
        self.strokes = Vec::new();
        // The signs before the word went with it, as at a boundary (`commit_word`): kept, they stood right before the next
        // sign, and Pause after `"привет"` took the two quotes for two signs side by side.
        self.symbol_strokes = Vec::new();
        self.insertion = None;
        self.source_group = -1;
        self.early_switch_undone = false;
        self.early_switch_length = 0;
        self.early_switch_returned = false;
        self.late_stroke_dirty_from = None;
        self.reset_pause_correction();
        self.shared.update(Update { current_word: Some(String::new()), ..Update::default() });
        self.execute_correction(plan, None);
        Ok(())
    }

    /// Whether a layout-letter tail split off by `completed_word` at a pause continues a real word in the target
    /// layout (`gtht[` = `перех…`) when the stem is unknown as typed and is not itself a standalone base-lexicon
    /// word more frequent than the continuation (`dct,` = `все,`, `ghbdtn,` = `привет,`).
    fn pause_trailing_continues_target(&self, strokes: &[Stroke], trailing: &[Stroke], source_group: i64) -> bool {
        if strokes.len() < PAUSE_WORD_START_MAX_LETTERS {
            return false;
        }
        let source_stem = text_for_group(strokes, source_group);
        if self.model(source_group).score(&source_stem).known {
            return false;
        }
        let target = self.other_groups(source_group)[0];
        let Some(index) = self.prefix_indexes.get(target.to::<usize>()) else {
            return false;
        };
        let whole: Strokes = strokes.iter().chain(trailing.iter()).cloned().collect();
        let target_stem = text_for_group(strokes, target);
        let whole_target = pystr::casefold(&text_for_group(&whole, target));
        let continued = index.completions(&whole_target);
        if continued.completions == 0 {
            return false;
        }
        let target_lexicon = &*self.model(target).frequencies;
        let synthetic = target_lexicon.max_value().unwrap_or(0).div_euclid(SYNTHETIC_FREQUENCY_DIVISOR).max(SYNTHETIC_FREQUENCY_FLOOR);
        let stem_frequency = self.model(target).score(&target_stem).frequency;
        let real_stem_frequency = if stem_frequency == synthetic { 0 } else { stem_frequency };
        continued.maximum_frequency > real_stem_frequency
    }

    /// Forget presses whose release was never delivered (focus changes).
    pub fn prune_stale_presses(&mut self, now: f64, older_than: f64, keep: Option<u32>) {
        let mut stale: Vec<u32> = self
            .pressed_since
            .iter()
            .filter(|(keycode, since)| now - since > older_than && Some(*keycode) != keep)
            .map(|(keycode, _)| *keycode)
            .collect();
        if stale.is_empty() {
            return;
        }
        for keycode in &stale {
            self.pressed_since.retain(|entry| entry.0 != *keycode);
            self.pressed.remove(keycode);
            self.modifier_keycodes.remove(keycode);
        }
        stale.sort_unstable();
        technical_event!(self.shared, "stale_presses_pruned", "keycodes": stale);
    }
}
