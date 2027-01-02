//! A word and the words next to it: waiting for the next word, taking the kept words along, going back with it.

use super::logging::technical_event;
use super::*;
use crate::constants::{CAPITALS_STAY_MIN_LETTERS, CONTEXT_PHRASE_PLAN_MODE, CORRECTION_UNDONE_SOURCE, KEPT_WORD_PROSE_MIN_COUNT, LATIN_WORD_STAYS_PROBABILITY, LETTERS_BETWEEN_NAMES, PICKED_LAYOUT_MISSED_MIN_LETTERS, RARE_RUSSIAN_WORD_LEAVES_PROBABILITY, RUSSIAN_LAYOUT_GROUP, RUSSIAN_WORD_LEAVES_PROBABILITY};
use ks_context::context_action_features::{cyrletter_question, english_goes_on, few_keys_question, latin_far_commoner, latin_name_keys, letter_list, russian_far_commoner, second_question, sign_token_asked, term_question, variable_question};
use ks_context::context_model::{AfterOrigin, BeforeOrigin, ContextAction, TermTables};
use ks_context::context_policy::{DecideOptions as PolicyOptions, PolicyError, STRANDED_SHORT_WORD_REASON};
use ks_context::input_context::CONTEXT_TTL;
use ks_lang::intent_model::CorrectionTrigger;
use ks_lang::ortho_model::{shape_of, OrthoEvidence};
use ks_lang::short_words::{is_short_word_override, ISOLATED_SHORT_WORD_REASON};
use serde_json::json;

impl EngineCore {
    /// The model converted a short word that opens the message, with nothing before it.
    pub fn opening_conversion(&self, inside: Option<&DetectionDecision>, original: &str) -> bool {
        let Some(result) = self.context_result.as_ref().filter(|_| inside.is_none()) else {
            return false;
        };
        result.decision_source == "context_model"
            && result.decision.should_convert
            && result.field.as_ref().is_some_and(|field| pystr::strip(&field.before).is_empty())
            && pystr::len(&LanguageModel::normalize(original)) <= TRUSTED_SHORT_WORD_MAX_LENGTH
    }

    /// Let a word at a space wait for its next word; say whether it waits.
    ///
    /// The model asks for it with a ``wait`` verdict, whatever the word's length:
    /// `tot` at the start of a message may be `еще`, and only its neighbour can
    /// tell. A ``suggest`` verdict - the model leans to converting but is not sure
    /// enough - waits too, for the same neighbour: `vs` after a Russian sentence
    /// was left as it was with p=0.984 even when the next word turned out to be
    /// `хотим` typed in the same wrong layout. Such a word is only asked again
    /// with its neighbour, not at a pause. A lone letter converted by the
    /// message-start rule waits as well, whatever the model said: if the user
    /// keeps typing, the immediate correction aborts as unsafe and the next word
    /// has to decide the letter; if it went through, the observed text no longer
    /// matches and the wait cancels itself. A token of signs the other layout
    /// types the same (`-`) has nothing to wait for: it stands among the kept
    /// words instead (`keep_for_next_word`).
    pub fn start_context_wait(
        &mut self, plan: &PlanRef, decision: &DetectionDecision, boundary: &Stroke, trailing: &[Stroke], head: usize, fallback: bool,
    ) -> bool {
        let Some(result) = self.context_result.clone() else {
            return false;
        };
        let (Some(prediction), Some(field)) = (&result.prediction, &result.field) else {
            return false;
        };
        let action = prediction.action.as_str();
        let settles = action == "wait" || fallback;
        if (settles || action == "suggest")
            && boundary.character == " "
            && trailing.is_empty()
            && head == 0
            && !boundary.deferred
            && !Self::reads_alike(plan)
            && self.context_assists()
        {
            self.context_wait_sequence += 1;
            // A word waits as long as the text around it stays context. The wait
            // used to lapse after ten seconds, so `tot`, a thought and then `ghbdtn`
            // twelve seconds later gave `tot привет` (0.31.0 log, 24.09.2026).
            // Anything that makes the pair stale ends the wait sooner: another
            // window, a caret move, Backspace, a changed field.
            self.context_waiting = Some(WaitingContextWord {
                plan: plan.clone(),
                decision: decision.clone(),
                field: field.clone(),
                window: self.focus_or_zero(),
                deadline: self.monotonic() + CONTEXT_TTL,
                diagnostic_id: self.context_wait_sequence,
                settles_on_pause: settles,
                baseline: self.last_baseline.clone(),
                converted: fallback,
                asked_at_pause: false,
                after_caret_move: false,
                unread: None,
            });
            // The pause that settles this wait (settle_context_wait_after_pause) is
            // counted from its boundary. The commit has just cleared the word timer,
            // and nothing else would set it until the next key, so without this the
            // pause never settled anything. The pause correction stays off.
            self.last_word_input_at = Some(self.monotonic());
            self.log_context_wait("context_wait_started", self.context_waiting.as_ref(), if settles { "model_wait" } else { "model_suggest" }, &[]);
            return true;
        }
        false
    }

    /// Let the first word typed after the caret was moved wait for the word after it.
    ///
    /// Where the field cannot be read, that word is not decided alone: what stands around it is not known
    /// (`caret_unknown`). It was dropped for good, and the word after it, converted, left it as typed: End after a fix
    /// earlier in the line, then `b ghjdthm` for `и проверь`, gave `b проверь`. The word after it shows the layout the
    /// person is typing in, so the word waits for it as a word the model wanted a neighbour for does, and is settled
    /// with that word alone (`resolve_context_wait`): no pause settles it, and beside a word that stays it stays too
    /// (`WaitingContextWord::after_caret_move`). The text the engine remembers from before the move is no context of
    /// it: the field it is asked in holds what was typed since.
    pub fn wait_after_caret_move(&mut self, plan: &PlanRef, application: &str, trigger: CorrectionTrigger, boundary: &Stroke) -> EngineResult<()> {
        // A space is never kept back (only Enter and Tab are).
        if boundary.character != " " || Self::reads_alike(plan) || !self.context_assists() {
            return Ok(());
        }
        let alternatives = vec![(plan.target_group, plan.replacement.clone())];
        let decision = self.baseline_decision(&plan.original, &alternatives, plan.source_group, application, trigger, None)?;
        self.context_wait_sequence += 1;
        self.context_waiting = Some(WaitingContextWord {
            plan: plan.clone(),
            decision,
            field: self.context_policy.stream.snapshot(&format!("{}{}", plan.original, boundary.character)),
            window: self.focus_or_zero(),
            deadline: self.monotonic() + CONTEXT_TTL,
            diagnostic_id: self.context_wait_sequence,
            settles_on_pause: false,
            baseline: None,
            converted: false,
            asked_at_pause: false,
            after_caret_move: true,
            unread: None,
        });
        self.last_word_input_at = Some(self.monotonic());
        self.log_context_wait("context_wait_started", self.context_waiting.as_ref(), "caret_moved", &[]);
        Ok(())
    }

    /// Let a word whose correction was not typed in time be settled with the next word, which has just ended.
    ///
    /// A correction waits for every key to come up, and the next word may end before that: two short words typed with the
    /// keys overlapping, or two words in capitals under one Shift. The correction was dropped and the word stayed as typed
    /// for good, and the next one, judged after it, often stayed too: `GHBDTN VBH ` for `ПРИВЕТ МИР `. The word stands as
    /// typed, so it is what a word that waits for its neighbour is (`resolve_context_wait`), only that its own question
    /// has converted it already.
    pub(super) fn wait_as_dropped(&mut self, dropped: &PlanRef) {
        let Some(revisit) = dropped.revisit.as_ref().filter(|_| self.context_waiting.is_none()) else {
            return;
        };
        let (baseline, Some(field)) = (revisit.0.clone(), revisit.1.clone()) else {
            return;
        };
        self.context_wait_sequence += 1;
        self.context_waiting = Some(WaitingContextWord {
            plan: dropped.clone(),
            decision: DetectionDecision {
                should_convert: true,
                target_group: dropped.target_group,
                replacement: dropped.replacement.clone(),
                confidence: dropped.confidence,
                ..baseline.clone()
            },
            field,
            window: self.focus_or_zero(),
            deadline: self.monotonic() + CONTEXT_TTL,
            diagnostic_id: self.context_wait_sequence,
            settles_on_pause: true,
            baseline: Some(baseline),
            converted: false,
            asked_at_pause: false,
            after_caret_move: false,
            unread: None,
        });
        self.log_context_wait("context_wait_started", self.context_waiting.as_ref(), "correction_not_in_time", &[]);
    }

    /// Whether the context model may settle words with their neighbours (`detection.context_policy` is `assist`).
    #[must_use]
    pub fn context_assists(&self) -> bool {
        self.text_setting("detection.context_policy", "assist") == "assist"
    }

    pub fn cancel_context_wait(&mut self, reason: &str) {
        self.log_context_wait("context_wait_cancelled", self.context_waiting.as_ref(), reason, &[]);
        self.context_waiting = None;
        // Whatever ends a wait - another field, a caret move, Backspace, a manual
        // conversion - also ends a converted or kept word's claim on the next word.
        self.provisional = None;
        self.paused_conversion = None;
        self.pending_boundary_sign = None;
        self.kept = Vec::new();
    }

    /// Decide a waiting word together with the next word, at its boundary or at a pause.
    ///
    /// `switched` says the early switch converted the next word while it was typed: its keys
    /// are in two layouts, and `decision` is that conversion, from the waiting word's layout.
    pub fn resolve_context_wait(
        &mut self, waiting: Option<&WaitingContextWord>, strokes: &[Stroke], boundary: Option<&Stroke>, decision: &DetectionDecision,
        application: &str, alternatives: &Alternatives, switched: bool,
    ) -> EngineResult<Option<(PlanRef, DetectionDecision)>> {
        if waiting.is_none() || !self.context_assists() {
            self.log_context_wait("context_wait_cancelled", waiting, "policy_disabled", &[]);
            return Ok(None);
        }
        let waiting = waiting.expect("checked above");
        let previous = waiting.plan.clone();
        let now = self.monotonic();
        let focus = self.focus_or_zero();
        let same_keys = |group: i64, keys: &[Stroke]| keys.iter().all(|stroke| i64::from(stroke.group) == group);
        if now > waiting.deadline
            || waiting.window != focus
            || previous.application != application
            || previous.boundary.is_none()
            || previous.source_group != decision.source_group
            || !same_keys(previous.source_group, &previous.strokes)
            || (!switched && !same_keys(previous.source_group, strokes))
        {
            self.log_context_wait(
                "context_wait_cancelled", Some(waiting), "preconditions_changed",
                &[
                    ("expired", json!(now > waiting.deadline)),
                    ("same_window", json!(waiting.window == focus)),
                    ("same_application", json!(previous.application == application)),
                    ("boundary_available", json!(previous.boundary.is_some())),
                    ("same_layout", json!(previous.source_group == decision.source_group)),
                    ("strokes_same_layout", json!(same_keys(previous.source_group, &previous.strokes) && same_keys(previous.source_group, strokes))),
                ],
            );
            return Ok(None);
        }
        let previous_boundary = previous.boundary.clone().expect("checked above");
        let mut decision = decision.clone();
        if !decision.should_convert {
            // The next word was judged after the waiting word as it was typed, and
            // that word is exactly what is in doubt: `tot d` reads as English only
            // while `tot` is taken for English. The model is asked about the next
            // word once more after the waiting word's other reading, `еще в`; the
            // pair converts only if it then converts the next word and, below, the
            // waiting word with it.
            if let Some(converted) = self.decide_after_waiting_word(waiting, &decision, alternatives, boundary, &previous_boundary.character)? { decision = converted } else {
                self.log_context_wait("context_wait_cancelled", Some(waiting), "next_word_not_converted", &[]);
                return Ok(None);
            }
        }
        let original = format!("{}{}{}", previous.original, previous_boundary.character, decision.original);
        // At a pause the next word has no boundary yet; Enter/Tab has not reached the editor.
        let closing = boundary.filter(|boundary| !boundary.deferred).cloned();
        let suffix = closing.as_ref().map_or("", |closing| closing.character.as_str());
        if !self.context_policy.stream.text.ends_with(&format!("{original}{suffix}")) {
            self.log_context_wait("context_wait_cancelled", Some(waiting), "observed_suffix_changed", &[]);
            return Ok(None);
        }
        let group = decision.target_group;
        let alternative = text_for_group(&previous.strokes, group);
        // A feature-version-3 context model re-decides the waiting word with the
        // converted next word as its language context, exactly as a word after an
        // existing neighbour would be; the installed feature-version-2 model keeps
        // the decision it was certified with.
        let new_features = self.context_policy.model.as_ref().is_some_and(|model| model.feature_version == CONTEXT_ACTION_FEATURE_VERSION.to::<i64>());
        let planned_baseline = if new_features {
            self.planned_baseline(&previous.original, &vec![(group, alternative.clone())], previous.source_group, &decision.replacement, group)?
        } else {
            waiting.decision.clone()
        };
        let result = self.context_policy.decide(&planned_baseline, &alternative, group, &self.detector, "space", "assist", &PolicyOptions {
            after: &decision.replacement,
            field_override: Some(waiting.field.clone()),
            boundary_text: &previous_boundary.character,
            after_origin: Self::neighbour_origin(&previous.original),
            ..PolicyOptions::default()
        })?;
        let letter_kept = result.prediction.as_ref().is_some_and(|prediction| prediction.action == ContextAction::Keep)
            && pystr::split(&waiting.field.before).last().is_some_and(|word| letter_list(word) != "none")
            && self.answers_letter(&previous.original, &vec![(group, alternative.clone())], &waiting.field.before);
        let mut pair_decision = result.decision;
        if !pair_decision.should_convert
            && planned_baseline.should_convert
            && pystr::len(&previous.original) == 1
            && is_short_word_override(&planned_baseline)
            && !letter_kept
        {
            // The lone letter opening a message is the one curated rule the model does not
            // arbitrate (context_policy.decide): every single-letter row of its corpus sits in
            // quarantine, so its planned answer is no opinion either. The rule converted the
            // letter at its space and only its neighbour's layout was still in question; with
            // the neighbour converted the same way, the detector's verdict on the pair stands,
            // as it did under the feature-version-2 model (`z ctujlyz` ends as `я сегодня`).
            // In a list of letters (`letter_list`) the model's `keep` stands: `c` of `a, b, c`
            // before a word typed in the wrong layout is a name.
            pair_decision = planned_baseline;
        }
        // A word of one language in keys no text of the other writes: `чем` before `КВЗ` went with it, `xtv RDP`. So did `еще` before a name that
        // becomes English (`tot web`), for a few texts hold a `tot`: once to fourteen thousand of the Russian word.
        let known = pair_decision.source_score.known && (self.commoner_as_typed(&previous)? || !self.written_anywhere(&alternative));
        if !pair_decision.should_convert || known {
            self.log_context_wait("context_wait_cancelled", Some(waiting), if pair_decision.should_convert { "no_text_writes_it" } else { "lookahead_not_converted" }, &[]);
            return Ok(None);
        }
        technical_event!(
            self.shared, "context_wait_resolved", "wait_id": waiting.diagnostic_id,
            "previous_characters": pystr::len(&previous.original), "next_characters": pystr::len(&decision.original),
        );
        let mut keys = previous.strokes.clone();
        keys.push(previous_boundary.clone());
        keys.extend(strokes.iter().cloned());
        let typed = if switched { text_for_group(&keys, previous.source_group) } else { String::new() };
        let replacement = format!("{alternative}{}{}", previous_boundary.character, decision.replacement);
        let plan = Arc::new(CorrectionPlan {
            mode: CONTEXT_PHRASE_PLAN_MODE,
            context_field: self.context_field_id(),
            typed,
            ..CorrectionPlan::new(keys, closing, previous.source_group, group, original, replacement, pair_decision.confidence, application)
        });
        Ok(Some((plan, decision)))
    }

    /// Whether a text of either language writes a word; so taken to be where the counts cannot be read.
    pub(super) fn written_anywhere(&self, word: &str) -> bool {
        let word = pystr::casefold(word);
        self.term_frequency().map_or(true, |tables| ["russian", "cyrillic", "latin", "english"].iter().any(|text| tables.term(text).count(&word) > 0))
    }

    /// A waiting word whose next word stayed, asked once more with that word after it.
    ///
    /// The pair converts together only when the next word converts too, and a term typed in the
    /// Russian layout amid Russian prose has a next word that is right as typed: `зк` stayed in
    /// `есть новые зк проверь`, `тзь сш` in `сам выполни тзь сш` (field typing, 0.38 and
    /// 0.39). The model is asked about the waiting word with the kept word as its right context,
    /// the `kept_next_word` question it has weights and frames of its own for, and a conversion
    /// it is sure of replaces that word alone: the next word is typed again in its own layout,
    /// and the layout stays there.
    ///
    /// A word its own question converts, asked only now because no read had shown it at its space (`settle_unread`),
    /// would stand converted already, and is asked what such a word is when the next one goes the other way
    /// (`stays_converted`), whatever its length.
    ///
    /// The first word after a caret move (`wait_after_caret_move`) has no question of its own, for what stands before it is not known. It
    /// converts alone only where that says nothing anyway: in keys no text writes that are a common Russian word (`gj` is `по`). It waited
    /// for the next word to show its layout, and `go` shows none: `gj go` typed into a field just emptied with Ctrl+A and Delete stayed.
    pub fn decide_with_kept_neighbour(
        &mut self, waiting: &WaitingContextWord, strokes: &[Stroke], boundary: &Stroke, decision: &DetectionDecision, application: &str,
    ) -> EngineResult<Option<PlanRef>> {
        let previous = waiting.plan.clone();
        let by_its_keys = waiting.after_caret_move && self.is_russian_by_its_keys(&previous, "")?;
        let baseline = match &waiting.baseline {
            Some(baseline) => baseline,
            None if by_its_keys => &waiting.decision,
            None => return Ok(None),
        };
        let Some(previous_boundary) = previous.boundary.clone().filter(|boundary| boundary.character == " ") else {
            return Ok(None);
        };
        let new_features = self.context_policy.model.as_ref().is_some_and(|model| model.feature_version == CONTEXT_ACTION_FEATURE_VERSION.to::<i64>());
        let length = pystr::len(&previous.original);
        // The next word ends at a space, or at Enter or Tab that the backend holds back until the correction is made: the
        // question is the same, and the held key goes on after the correction. Asked at a space alone, a waiting letter
        // stood before a word sent with Enter: `nats b redis` and Enter sent `b` where `и` was meant, as `в` of
        // `docker-compose d pm2`.
        let held_action = boundary.deferred && is_action_boundary_key(&boundary.key_name);
        let converts_alone = waiting.decision.should_convert && !waiting.converted;
        if !new_features
            || !(held_action || (boundary.character == " " && !boundary.deferred))
            || !(by_its_keys || converts_alone || (0 < length && length <= KEPT_CONTEXT_WORD_MAX_CHARACTERS))
            || decision.original.is_empty()
            || decision.original.chars().any(char_isspace)
            || self.monotonic() > waiting.deadline
            || waiting.window != self.focus_or_zero()
            || previous.application != application
            || previous.source_group != decision.source_group
            || previous.strokes.iter().chain(strokes).any(|stroke| i64::from(stroke.group) != previous.source_group)
        {
            return Ok(None);
        }
        let original = format!("{}{}{}", previous.original, previous_boundary.character, decision.original);
        // A held key has not reached the editor: the text ends with the word.
        let closing = if held_action { "" } else { boundary.character.as_str() };
        if !self.context_policy.stream.text.ends_with(&format!("{original}{closing}")) {
            return Ok(None);
        }
        let group = previous.target_group;
        let alternative = text_for_group(&previous.strokes, group);
        let confidence = if by_its_keys {
            Some(waiting.decision.confidence)
        } else if converts_alone {
            self.stays_converted(&previous, baseline, Some(&waiting.field), &decision.original)?.then_some(waiting.decision.confidence)
        } else {
            let result = self.context_policy.decide(baseline, &alternative, group, &self.detector, "space", "assist", &PolicyOptions {
                after: &decision.original,
                field_override: Some(waiting.field.clone()),
                boundary_text: &previous_boundary.character,
                after_origin: AfterOrigin::KeptNextWord,
                ..PolicyOptions::default()
            })?;
            (result.decision.should_convert || self.joins_names(&previous, &waiting.field.before, &decision.original)).then_some(result.decision.confidence)
        };
        let Some(confidence) = confidence else {
            self.log_context_wait("context_wait_cancelled", Some(waiting), "kept_neighbour_declined", &[]);
            return Ok(None);
        };
        technical_event!(
            self.shared, "context_wait_resolved", "wait_id": waiting.diagnostic_id,
            "previous_characters": length, "next_characters": pystr::len(&decision.original),
            "next_word_kept": true,
        );
        Ok(Some(self.word_before_kept(&previous, strokes, boundary, group, &alternative, &decision.original, confidence, application)))
    }

    /// A waiting word whose next word was typed in the layout the user picked for it by hand, the layout the waiting
    /// word was suspected to belong to.
    ///
    /// The picked layout keeps its word as typed, and that word is the very context the waiting word waited for:
    /// `olegius888 ? z ` waits on `z`, the Russian layout is picked, and `ожидал` is typed in it (field typing,
    /// 10.11.2026), where `z ` stayed for good because the wait was dropped with the analysis of the protected word. The
    /// next word stayed as typed, and a waiting word of more than one letter is asked the question of a waiting word
    /// before its kept next word, with weights of its own (`kept_next_word`). Asked as if the program had converted the
    /// next word itself (`resolve_context_wait`), it converted what was typed in full right before the switch: a hash
    /// before `Есть` and `gcc-13.2-1` before `Не поддерживает` (`псс-13ю2-1`) went into Cyrillic. A word of one letter is
    /// the slip a switch by hand follows most often, noticed only once the letter is on screen, and keeps the question of
    /// a converted next word: asked as kept, `z` before `ожидал` stayed. A conversion the model is sure of replaces the
    /// waiting word alone; the picked word is typed again as it was, and the picked layout stays.
    ///
    /// `strokes` are the keys of the whole picked token, a sign after the word included; `word` is the word alone, what the
    /// model is asked with. `analyzable` says the word could be decided at all (the program on, its boundary a trigger,
    /// the caret where the engine saw it): only the layout picked for it held its analysis back.
    pub fn decide_before_picked_word(
        &mut self, waiting: &WaitingContextWord, strokes: &[Stroke], boundary: &Stroke, word: &str, picked: i64, application: &str,
        analyzable: bool,
    ) -> EngineResult<Option<PlanRef>> {
        let previous = waiting.plan.clone();
        let Some(previous_boundary) = previous.boundary.clone().filter(|boundary| boundary.character == " ") else {
            return Ok(None);
        };
        let new_features = self.context_policy.model.as_ref().is_some_and(|model| model.feature_version == CONTEXT_ACTION_FEATURE_VERSION.to::<i64>());
        if !analyzable
            || self.application_excluded(application)
            || !new_features
            || waiting.converted
            || !self.context_assists()
            || previous.target_group != picked
            || boundary.deferred
            || word.is_empty()
            || word.chars().any(char_isspace)
            || self.monotonic() > waiting.deadline
            || waiting.window != self.focus_or_zero()
            || previous.application != application
            || previous.strokes.iter().any(|stroke| i64::from(stroke.group) != previous.source_group)
            || strokes.iter().any(|stroke| i64::from(stroke.group) != picked)
        {
            return Ok(None);
        }
        let following = text_for_group(strokes, picked);
        let original = format!("{}{}{following}", previous.original, previous_boundary.character);
        if !self.context_policy.stream.text.ends_with(&format!("{original}{}", boundary.character)) {
            return Ok(None);
        }
        let group = previous.target_group;
        let alternative = text_for_group(&previous.strokes, group);
        let baseline = self.planned_baseline(&previous.original, &vec![(group, alternative.clone())], previous.source_group, word, group)?;
        // The next word stays as typed, and the model is told so. A lowercase letter alone is asked as before a converted word
        // (`z ожидал`): the letter head has not learned the kept frame of it, while a capital one (`Combo B имел`) it has.
        let lowercase_letter = pystr::len(&previous.original) == 1 && !previous.original.chars().any(char::is_uppercase);
        let after_origin = if lowercase_letter { Self::neighbour_origin(&previous.original) } else { AfterOrigin::KeptNextWord };
        let result = self.context_policy.decide(&baseline, &alternative, group, &self.detector, "space", "assist", &PolicyOptions {
            after: word,
            field_override: Some(waiting.field.clone()),
            boundary_text: &previous_boundary.character,
            after_origin,
            ..PolicyOptions::default()
        })?;
        if !result.decision.should_convert {
            // The caller logs the wait dropped with the analysis of the picked word, as it always did.
            return Ok(None);
        }
        technical_event!(
            self.shared, "context_wait_resolved", "wait_id": waiting.diagnostic_id,
            "previous_characters": pystr::len(&previous.original), "next_characters": pystr::len(word),
            "next_word_picked": true,
        );
        // The picked token's keys are in the target layout already: typed again in it they are what they were, and the
        // layout picked for them stays.
        let mut keys = previous.strokes.clone();
        keys.push(previous_boundary.clone());
        keys.extend(strokes.iter().cloned());
        Ok(Some(Arc::new(CorrectionPlan {
            mode: "context_word",
            context_field: self.context_field_id(),
            picked_tail: strokes.len(),
            ..CorrectionPlan::new(
                keys, Some(boundary.clone()), previous.source_group, group, original,
                format!("{alternative}{}{following}", previous_boundary.character), result.decision.confidence, application,
            )
        })))
    }

    /// Words kept at their spaces before a word typed in the layout the user picked for it by hand, the layout they were
    /// typed out of: they are asked with that word after them, as when the program converts the next word itself
    /// (`take_along`), the next word being in their other language either way. `f` kept after `github ? ` goes with
    /// `ожидал` typed after the Russian layout was picked as it goes with `j;blfk` converted (`а ожидал`). The picked
    /// word stays as typed and the picked layout stays; undo and Pause keep it so (`picked_tail`).
    pub fn take_along_before_picked_word(
        &mut self, kept: &[Arc<KeptWord>], strokes: &[Stroke], boundary: &Stroke, picked: i64, application: &str, analyzable: bool,
    ) -> EngineResult<Option<PlanRef>> {
        let Some(last) = kept.last() else {
            return Ok(None);
        };
        if !analyzable
            || self.application_excluded(application)
            || last.plan.target_group != picked
            || strokes.is_empty()
            || strokes.iter().any(|stroke| i64::from(stroke.group) != picked)
        {
            return Ok(None);
        }
        let typed = text_for_group(strokes, picked);
        let next = Arc::new(CorrectionPlan {
            picked_tail: strokes.len(),
            ..CorrectionPlan::new(strokes.to_vec(), Some(boundary.clone()), last.plan.source_group, picked, typed.clone(), typed.clone(), 0.0, application)
        });
        let plan = self.take_along(kept, &next, pystr::len(&typed), application, true)?;
        Ok((!Arc::ptr_eq(&plan, &next)).then_some(plan))
    }

    /// The correction of a word converted alone before the token after it, which stays as typed.
    ///
    /// A token the other layout types the same (`+`, `=`, `2`) is no text of either language: typed again in the target
    /// layout it is what it was, so the correction covers it as well, and the layout follows the converted word. With
    /// the token kept in its own layout (`kept_tail`), `м + ` became `v + ` and the next letter of the formula came out
    /// Russian again: `v + ы`, and a lone letter there is refused. A word is typed again in its own layout, which stays.
    fn word_before_kept(
        &self, previous: &PlanRef, strokes: &[Stroke], boundary: &Stroke, group: i64, alternative: &str, following: &str, confidence: f64, application: &str,
    ) -> PlanRef {
        let previous_boundary = previous.boundary.clone().expect("a boundary");
        let alike = text_for_group(strokes, group) == following && !any_alpha(following);
        let mut keys = previous.strokes.clone();
        keys.push(previous_boundary.clone());
        keys.extend(strokes.iter().cloned());
        Arc::new(CorrectionPlan {
            mode: "context_word",
            context_field: self.context_field_id(),
            kept_tail: if alike { 0 } else { strokes.len() },
            // Enter or Tab held back is no character of the text: it is neither erased nor typed again, and goes on once
            // the correction is made.
            ..CorrectionPlan::new(
                keys, (!boundary.deferred).then(|| boundary.clone()), previous.source_group, group,
                format!("{}{}{following}", previous.original, previous_boundary.character),
                format!("{alternative}{}{following}", previous_boundary.character),
                confidence, application,
            )
        })
    }

    /// A letter kept at its space, asked once more when a token the other layout types the same follows it.
    ///
    /// `м` after `прохождения ` is kept: a Russian letter there is as likely meant as written (`да я про то ч`), and
    /// the model kept it at p=0.94. A sign after it is evidence the word itself never had: `м + ` is the formula
    /// `v + ` typed in the Russian layout (field typing, 19.10.2026, which he corrected with Pause). The letter
    /// is asked with the sign after it, the question a waiting letter is asked before its kept neighbour
    /// (`decide_with_kept_neighbour`), and only a letter of the class the variable and sign heads answer
    /// (`context_action_features.sign_question)`: a one-letter word of the Russian layout after a Cyrillic word, no
    /// Russian word of one letter, before a token that is no dash alone (a dash tells a minus from the dash of a
    /// sentence only by what follows it). The model decides; a conversion takes the sign along (`word_before_kept`).
    pub fn decide_letter_before_sign(
        &mut self, kept: &[Arc<KeptWord>], strokes: &[Stroke], boundary: &Stroke, decision: &DetectionDecision, application: &str,
    ) -> EngineResult<Option<PlanRef>> {
        let Some(word) = kept.last() else {
            return Ok(None);
        };
        let previous = word.plan.clone();
        let (Some(baseline), Some(field)) = (&word.baseline, &word.field) else {
            return Ok(None);
        };
        let Some(previous_boundary) = previous.boundary.clone().filter(|boundary| boundary.character == " ") else {
            return Ok(None);
        };
        let new_features = self.context_policy.model.as_ref().is_some_and(|model| model.feature_version == CONTEXT_ACTION_FEATURE_VERSION.to::<i64>());
        if !new_features
            || word.segmentation_open
            || boundary.character != " "
            || boundary.deferred
            || decision.original.is_empty()
            || decision.original.chars().any(char_isspace)
            || !sign_token_asked(&decision.original)
            || text_for_group(strokes, previous.target_group) != decision.original
            || !variable_question(&previous.original, &text_for_group(&previous.strokes, previous.target_group), &field.before, "space")
            || self.monotonic() > word.deadline
            || word.window != self.focus_or_zero()
            || previous.application != application
            || previous.source_group != decision.source_group
            || previous.strokes.iter().chain(strokes).any(|stroke| i64::from(stroke.group) != previous.source_group)
            || !self.context_policy.stream.text.ends_with(&format!(
                "{}{}{}{}", previous.original, previous_boundary.character, decision.original, boundary.character
            ))
        {
            return Ok(None);
        }
        let group = previous.target_group;
        let alternative = text_for_group(&previous.strokes, group);
        let result = self.context_policy.decide(baseline, &alternative, group, &self.detector, "space", "assist", &PolicyOptions {
            after: &decision.original,
            field_override: Some(field.clone()),
            boundary_text: &previous_boundary.character,
            after_origin: AfterOrigin::KeptNextWord,
            ..PolicyOptions::default()
        })?;
        technical_event!(
            self.shared, "kept_letter_asked", "previous_characters": pystr::len(&previous.original),
            "next_characters": pystr::len(&decision.original), "converted": result.decision.should_convert,
        );
        if !result.decision.should_convert {
            return Ok(None);
        }
        Ok(Some(self.word_before_kept(&previous, strokes, boundary, group, &alternative, &decision.original, result.decision.confidence, application)))
    }

    /// A word converted at a pause and kept at its space, as the conversion a next word may take back.
    ///
    /// A correction at a pause leaves the word open, so its space commits the converted reading as a
    /// word of its own, which the model keeps; the conversion at a space is asked again when the next
    /// word goes back the other way (`revert_with_next_word`), and this one was not. In the sealed
    /// sequences every word pauses before its space: an English message opening with a token whose
    /// sign is a Russian letter's key was converted there, the next English word typed in the Russian
    /// layout went back, and the first word stayed Cyrillic (test v47). The plan is the pause's, ended
    /// by this space; only the very word converted, with nothing typed onto it, qualifies.
    pub fn provisional_after_pause(
        &self, paused: Option<&ProvisionalWord>, strokes: &[Stroke], source_group: i64, boundary: &Stroke,
    ) -> Option<ProvisionalWord> {
        let paused = paused?;
        if boundary.character != " "
            || boundary.deferred
            || self.monotonic() > paused.deadline
            || paused.window != self.focus_or_zero()
            || source_group != paused.plan.target_group
            || strokes != &paused.plan.strokes[..]
        {
            return None;
        }
        let boundary = boundary.clone();
        Some(ProvisionalWord { plan: paused.plan.replaced_with(|plan| plan.boundary = Some(boundary)), ..paused.clone() })
    }

    /// The space after a word that a pause put right with the signs after it (`Gjerde,`): no word is in progress there, and the next one may take that word back.
    pub(super) fn word_of_the_pause_ends(&mut self, boundary: &Stroke) {
        let Some(paused) = self.paused_conversion.take_if(|paused| !paused.plan.trailing.is_empty()) else { return };
        let source_group = paused.plan.target_group;
        let strokes = paused.plan.strokes.clone();
        self.provisional = self.provisional_after_pause(Some(&paused), &strokes, source_group, boundary);
    }

    /// How a word asked again with its converted neighbour names that right context.
    ///
    /// The model is trained on `planned_next_conversion` frames for the words it defers,
    /// up to `PLANNED_CONTEXT_WORD_MAX_CHARACTERS` letters, and its features refuse a planned
    /// frame of a longer word. A longer word that waited (`руку`, then `they`) or that was
    /// converted and is revisited (`ghbdtn`, then `hello`) is asked with the converted
    /// neighbour as the right context the field will hold, the `field` origin it was
    /// trained on for words of every length; asking the refused frame returned `suggest`,
    /// which cancelled the wait and took the converted word back (02.10.2026).
    fn neighbour_origin(word: &str) -> AfterOrigin {
        let length = pystr::len(word);
        if 0 < length && length <= PLANNED_CONTEXT_WORD_MAX_CHARACTERS { AfterOrigin::PlannedNextConversion } else { AfterOrigin::Field }
    }

    /// The next word's decision after the waiting word's other reading.
    ///
    /// The detector gets that reading as its previous word and the model gets it
    /// in front of the caret, as they would after a word typed in that layout, and
    /// the model is told that the reading is the engine's hypothesis, not text that
    /// was typed (`before_origin)`: read as typed text, a reading of English letters
    /// before a word that is no word of either layout turned it into its Latin
    /// reading, `тыв` after `tot ` into `nsd` (`еще тыв`, field typing). Nothing
    /// is decided here that the model does not decide.
    fn decide_after_waiting_word(
        &self, waiting: &WaitingContextWord, decision: &DetectionDecision, alternatives: &Alternatives, boundary: Option<&Stroke>, boundary_character: &str,
    ) -> EngineResult<Option<DetectionDecision>> {
        let previous = &waiting.plan;
        let group = previous.target_group;
        // A word waiting as it was typed (`2ю` before `неделю`) has its own layout for a target, and the next word no other
        // reading in it: nothing is asked, and each word stays as it was decided. Failing here made the worker forget the
        // next word and report an error.
        let Some(alternative) = alternatives.iter().find(|entry| entry.0 == group).map(|entry| entry.1.clone()) else {
            return Ok(None);
        };
        let reading = text_for_group(&previous.strokes, group);
        let baseline = self.planned_baseline(&decision.original, &vec![(group, alternative.clone())], decision.source_group, &reading, group)?;
        let trigger = boundary.map_or(CorrectionTrigger::Pause, |boundary| Self::trigger_for_boundary(boundary));
        let field = field_with(&waiting.field, format!("{}{reading}{boundary_character}", waiting.field.before), waiting.field.after.clone());
        let result = self.context_policy.decide(&baseline, &alternative, group, &self.detector, trigger.as_str(), "assist", &PolicyOptions {
            field_override: Some(field),
            before_origin: BeforeOrigin::PlannedPreviousReading,
            ..PolicyOptions::default()
        })?;
        // A word of the layout it was typed in, in keys no text of the other writes, was typed as meant: `d` before `WPF` is `в`, and the
        // pair came out `в ЦЗА`. The waiting word is asked about beside it as it stands (`decide_with_kept_neighbour`).
        let known = self.written_anywhere(&decision.original) && !self.written_anywhere(&alternative);
        Ok((result.decision.should_convert && !known).then_some(result.decision))
    }

    /// Ask the model about a converted word again when the next word goes the other way.
    ///
    /// `ns` alone becomes `ты` and the layout follows, so the next word is typed in
    /// Russian. When the engine then converts that word into the language `ns` was
    /// typed in - `vs` and `code` come out as `мы сщву` - the first word is decided
    /// once more with the converted next word after it, exactly as a waiting word
    /// is (`resolve_context_wait`). If the model no longer converts it, one
    /// correction returns both: `vs code`. The engine only asks; the model decides.
    ///
    /// `next` is the correction of what was typed after the word: the next word's own; the one that takes a waiting word
    /// with it (`b Bcvfbk`, `и Исмаил`); or, for a word the early switch took back while it was typed, the text as it
    /// stands, with the keys in `typed`. Between the two may stand signs that read the same in either layout
    /// (`ProvisionalWord.between`): `Rtew - хорошая` goes back to `Кеуц - хорошая`.
    ///
    /// Or the next word was typed right, the layout put back by hand before it (`revert_before_picked_word`): its keys are in
    /// the word's own layout already (`picked_tail`) and stay as typed.
    ///
    /// `signs` are the keys split off the next word's end, which converted without them: `сщвуб` is `code,`. They go
    /// back with the pair, `мы сщвуб` becoming `vs code,`; the model is asked about the word itself, as without them.
    pub fn revert_with_next_word(&mut self, provisional: Option<&ProvisionalWord>, next: &CorrectionPlan, signs: &[Stroke]) -> EngineResult<Option<PlanRef>> {
        // With no context model to ask (a damaged installation) the question has no answer, and none is no reason to take back.
        let Some(provisional) = provisional.filter(|_| self.context_assists() && self.context_policy.model.is_some()) else {
            return Ok(None);
        };
        let applied = provisional.plan.clone();
        let (Some(revisit), Some(applied_boundary)) = (applied.revisit.clone(), applied.boundary.clone()) else {
            return Ok(None);
        };
        // The next word's keys are all in the layout the conversion set, unless an early switch took it back or the user did.
        let switched = !next.typed.is_empty();
        let (converted, picked) = next.strokes.split_at(next.strokes.len() - next.picked_tail);
        let ends_in = if picked.is_empty() { applied.target_group } else { applied.source_group };
        let typed_in = |strokes: &[Stroke], group: i64| strokes.iter().all(|stroke| i64::from(stroke.group) == group);
        if next.source_group != applied.target_group
            || next.target_group != applied.source_group
            || self.monotonic() > provisional.deadline
            || provisional.window != self.focus_or_zero()
            || applied.application != next.application
            || !typed_in(&applied.trailing, applied.source_group)
            || !(switched || (typed_in(converted, applied.target_group) && typed_in(picked, ends_in) && typed_in(signs, ends_in)))
        {
            return Ok(None);
        }
        // The signs after the word stay as typed (`Поукву, ` for `Gjerde, `), and so they do when it goes back: their keys are of its own layout.
        let after: String = applied.trailing.iter().map(|sign| sign.character.as_str()).collect();
        let between = format!("{after}{}{}", applied_boundary.character, text_for_group(&provisional.between, applied.target_group));
        let original = format!("{}{between}{}", applied.replacement, next.original);
        let closing = next.boundary.clone().filter(|boundary| !boundary.deferred);
        let typed_signs = text_for_group(signs, ends_in);
        if !self.context_policy.stream.text.ends_with(&format!("{original}{typed_signs}{}", closing.as_ref().map_or("", |closing| closing.character.as_str()))) {
            return Ok(None);
        }
        let (baseline, field) = &*revisit;
        // The rest of the model was fitted on a next word that converted at its own end, right after the word. Asked beside
        // one an early switch took back, or past signs or a word that waited, it took terms back (`css - это`): there the
        // question is for the second look, which is fitted on it. So is the one beside a word typed right.
        // But where the program gave the layout back (`give_layout_back`), nobody chose the one it is typed in: beside a scrap
        // as short as those the model waits over (`Зимой ноч ь длиннее`) it tells as much as one converted.
        let short = pystr::len(&applied.replacement) <= PLANNED_CONTEXT_WORD_MAX_CHARACTERS;
        let picked_by_hand = next.picked_tail != 0 && !(applied.layout_returns && short);
        let beyond = switched || picked_by_hand || !provisional.between.is_empty() || next.mode == CONTEXT_PHRASE_PLAN_MODE;
        let word = without_its_head(&applied, &baseline.original);
        let stays = if self.torn_by_a_space(&word, &next.replacement) {
            false
        } else if provisional.doubted {
            // The model was never sure of it: it stands where the word, waiting as typed, would convert before this one.
            let after = PolicyOptions { after: &next.replacement, field_override: field.clone(), boundary_text: &applied_boundary.character, after_origin: AfterOrigin::KeptNextWord, ..PolicyOptions::default() };
            self.context_policy.decide(baseline, &word.replacement, word.target_group, &self.detector, "space", "assist", &after)?.decision.should_convert
        } else {
            (beyond && !self.looked_at_again(&word, field.as_ref(), &next.replacement)) || self.stays_converted(&word, baseline, field.as_ref(), &next.replacement)?
        };
        if stays {
            return Ok(None);
        }
        technical_event!(
            self.shared, "converted_word_reverted", "previous_characters": pystr::len(&applied.original),
            "next_characters": pystr::len(&next.original), "switched": switched, "picked": next.picked_tail != 0,
            "between": provisional.between.len(),
        );
        // A conversion that fixed the case of its word typed other keys than the user's (`replaced`): the word goes back as
        // typed, with its two capitals.
        let mut keys = if applied.replaced.is_empty() { applied.strokes.clone() } else { applied.replaced.clone() };
        keys.extend(applied.trailing.iter().cloned());
        keys.push(applied_boundary);
        keys.extend(provisional.between.iter().chain(&next.strokes).cloned());
        // An undo types every key in the layout the conversion set, the signs after the word too.
        let keyed = format!("{}{}", text_for_group(&applied.trailing, applied.target_group), between.strip_prefix(&after).unwrap_or(&between));
        let plan = Arc::new(CorrectionPlan {
            mode: CONTEXT_PHRASE_PLAN_MODE,
            context_field: self.context_field_id(),
            typed: if switched || keyed != between { format!("{}{keyed}{}", applied.replacement, if switched { &next.typed } else { &next.original }) } else { String::new() },
            picked_tail: next.picked_tail,
            ..CorrectionPlan::new(
                keys, closing, applied.target_group, applied.source_group, original, format!("{}{between}{}", applied.original, next.replacement), next.confidence, &applied.application,
            )
        });
        Ok(Some(self.with_signs(&plan, signs)))
    }

    /// A converted word taken back by a next word typed right: the user saw the layout change, put it back by hand and typed
    /// on. That word is not analysed, or is kept, and nothing asked about the one before it: `Умут` the program had turned
    /// into `Even` stayed beside `привет`, where the same word typed in the layout the program set takes it back.
    ///
    /// `picked` is the correction the next word brought already, of words before it that the program had left as typed
    /// (`b Исмаил`, `и Исмаил`); without one the word itself is the neighbour, `signs` being those typed after it.
    pub fn revert_before_picked_word(
        &mut self, provisional: Option<&ProvisionalWord>, picked: Option<&PlanRef>, strokes: &[Stroke], signs: &[Stroke], boundary: &Stroke, application: &str,
    ) -> EngineResult<Option<PlanRef>> {
        if let Some(picked) = picked {
            return self.revert_with_next_word(provisional, picked, &[]);
        }
        let Some(applied) = provisional.map(|provisional| provisional.plan.clone()) else {
            return Ok(None);
        };
        let typed = text_for_group(strokes, applied.source_group);
        if !any_alpha(&typed) {
            // A number or a dash says nothing of the layout: the word after it may (`still_provisional`).
            return Ok(None);
        }
        let next = CorrectionPlan {
            picked_tail: strokes.len(),
            ..CorrectionPlan::new(
                strokes.to_vec(), Some(boundary.clone()), applied.target_group, applied.source_group, typed.clone(), typed, UNSCORED_CORRECTION_CONFIDENCE, application,
            )
        };
        self.revert_with_next_word(provisional, &next, signs)
    }

    /// A converted word the next word may still take back, after a token that says nothing of the layout: one that waits for
    /// the word after it, whose keys go with that word, or signs that read the same in either layout (`plan`, ended by
    /// `boundary`), which stay between the two.
    #[must_use]
    pub fn still_provisional(provisional: Option<ProvisionalWord>, plan: &CorrectionPlan, boundary: &Stroke, waits: bool) -> Option<ProvisionalWord> {
        let mut provisional = provisional?;
        if waits {
            return Some(provisional);
        }
        if !Self::reads_alike(plan) || boundary.character != " " || boundary.deferred {
            return None;
        }
        provisional.between.extend(plan.strokes.iter().cloned());
        provisional.between.push(boundary.clone());
        Some(provisional)
    }

    /// Whether `word`, converted into Latin letters, and `next` are one Russian word with a space typed inside it: `ф` and `айлы` are `файлы`,
    /// which the lexicon knows, and `айлы` alone it does not. `следующие ф айлы` came out `следующие a айлы`.
    fn torn_by_a_space(&self, word: &CorrectionPlan, next: &str) -> bool {
        let russian = word.source_group;
        self.layout_name(russian) == "ru" && pystr::isalpha(&word.original) && !self.known_reading(russian, next) && self.known_reading(russian, &format!("{}{next}", word.original))
    }

    /// Whether the model has a second look at `word`, a converted one, with `next` after it (`second_question`).
    fn looked_at_again(&self, word: &CorrectionPlan, field: Option<&FieldContext>, next: &str) -> bool {
        self.context_policy.model.as_ref().is_some_and(|model| model.looks_twice)
            && second_question(&word.original, &word.replacement, field.map_or("", |field| field.before.as_str()), "", next, Self::neighbour_origin(&word.replacement), true)
    }

    /// Whether `word` converts into a Russian word that Russian texts write often enough to know it.
    fn makes_common_russian(word: &CorrectionPlan, tables: &TermTables) -> bool {
        let read = pystr::casefold(&word.replacement);
        word.target_group == RUSSIAN_LAYOUT_GROUP && (tables.term("russian").count(&read) >= KEPT_WORD_PROSE_MIN_COUNT || tables.term("cyrillic").count(&read) > 0)
    }

    /// Whether `word`, typed in the Russian layout, is a word of Russian prose written so much oftener than its keys that no neighbour turns it
    /// into them.
    fn commoner_as_typed(&self, word: &CorrectionPlan) -> EngineResult<bool> {
        let tables = self.term_frequency()?;
        Ok(word.source_group == RUSSIAN_LAYOUT_GROUP
            && tables.term("russian").count(&pystr::casefold(&word.original)) >= KEPT_WORD_PROSE_MIN_COUNT
            && russian_far_commoner(&word.replacement, &word.original, "", &tables))
    }

    /// Whether `word` is the Russian letter between two names, `before` and `next`, by its key alone: `docker b run` is `docker и run`. In 315
    /// thousand open messages «и» stands between two Latin words 2089 times and `b` twice, «в» 1053 times and `d` twice; of two million English
    /// sentences none has such a letter after a line of names. Before a word of English prose it is a letter (`option b is`). The model, which has no
    /// Russian text before it there, kept half of them.
    fn joins_names(&self, word: &CorrectionPlan, before: &str, next: &str) -> bool {
        let line = before.rsplit('\n').next().unwrap_or_default();
        let name = |word: &str| word.len() > 1 && word.starts_with(|character: char| character.is_ascii_alphabetic());
        LETTERS_BETWEEN_NAMES.contains(&word.original.as_str())
            && line.split_whitespace().last().is_some_and(|last| name(last) && last.ends_with(|character: char| character.is_ascii_alphanumeric()))
            && name(next)
            && self.of_names(line)
            && self.of_names(next)
    }

    /// Whether `word` is the common Russian word its keys make by those keys alone (`russian_far_commoner`), initials aside.
    fn is_russian_by_its_keys(&self, word: &CorrectionPlan, before: &str) -> EngineResult<bool> {
        let tables = self.term_frequency()?;
        Ok(Self::makes_common_russian(word, &tables) && !in_capitals(&word.original) && russian_far_commoner(&word.original, &word.replacement, before, &tables))
    }

    /// Whether the keys of `original` say that the layout picked by hand was not meant for it: a common Russian word that no text writes in
    /// Latin letters (`gjxtve` is `почему`), typed by a person who has picked the layout for another word or has not noticed which one it is. The
    /// keys of a shorter word are a name or a word of chat as often (`yj`, `tot`). What the person has said of the word itself stands: an early switch undone, a correction undone or made with the hotkey.
    pub(super) fn picked_layout_missed(&self, original: &str, alternatives: &Alternatives) -> EngineResult<bool> {
        let said_of_the_word = self.early_switch_undone || self.manual_layout_word || self.manual_layout_source == CORRECTION_UNDONE_SOURCE;
        let tables = self.term_frequency()?;
        Ok(!said_of_the_word
            && original.chars().filter(|character| character.is_alphabetic()).count() >= PICKED_LAYOUT_MISSED_MIN_LETTERS
            && !in_capitals(original)
            && alternatives.first().is_some_and(|(_, reading)| {
                tables.term("russian").count(&pystr::casefold(reading)) >= KEPT_WORD_PROSE_MIN_COUNT && russian_far_commoner(original, reading, "", &tables)
            }))
    }

    /// Whether the conversion `word` makes stands before `next`, a word of the layout `word` was typed in.
    fn stays_converted(&self, word: &CorrectionPlan, baseline: &DetectionDecision, field: Option<&FieldContext>, next: &str) -> EngineResult<bool> {
        let tables = self.term_frequency()?;
        if baseline.reason == ISOLATED_SHORT_WORD_REASON {
            // A lone letter the rule of the message's start converted. The model's verdict on one has no say there
            // (`ContextPolicy::decide`): asked again, it could only take the letter back, and did before every English word
            // (`в claude` became `d claude`). Russian sentences do go on so: of 22 304 in developers' messages 113 open with
            // such a letter before an English word and one with a Latin letter meant as one, and of 111 647 English sentences
            // one does (`e is an irrational number`).
            return Ok(true);
        }
        let before = field.map_or("", |field| field.before.as_str());
        if baseline.reason == STRANDED_SHORT_WORD_REASON || (term_question(&word.original, before, &tables) && !self.looked_at_again(word, field, next)) {
            // A Russian word of one letter the rule set after an English term in a Russian phrase (`sendapi и`), or a
            // term of the term head's class converted into Latin letters (`qemu`, `gpu`): the next word going the
            // other way is what a Russian phrase holds around a term, no sign that the word went back. Asked again,
            // the model took them back (`и botcorp` became `b botcorp`, `в dev` `d dev`, `qemu чтобы` `йуьг чтобы`,
            // `gpu но` `пзг но`, `принимай зк и` with `pr`; field typing, 0.43.0-0.59.0). A word of no such
            // class is still asked about: `кз в` went back to `кз`, and `rp` had been wrong. So is a term the second look
            // reads, which is fitted on such questions: `Умут` is the keys of `Even`, a word as common as a term.
            return Ok(true);
        }
        if few_keys_question(&word.original, &word.replacement, word.source_group, [before, next], &tables).map_err(PolicyError::from)? {
            // A Latin word whose keys are a Russian one too (`exe` is `учу`): the head that knows such words converted it, sure of it by the
            // words before. Asked again it is seldom as sure, and the rest of the model, which knows the Russian word alone, took the Latin one
            // back at the next word: 35 times over 4 000 messages of developers with such a word, and 21 of those were meant.
            return Ok(true);
        }
        let latin = |name: &str| name.chars().any(|letter| letter.is_ascii_alphabetic()) && name.chars().all(|letter| letter.is_ascii() || !letter.is_alphabetic());
        let after_a_name = pystr::split(before).last().is_some_and(|name| latin(name));
        if after_a_name && pystr::len(&word.original) > 1 && word.source_group == RUSSIAN_LAYOUT_GROUP && self.known_reading(word.target_group, &word.replacement) && !self.known_reading(word.source_group, &word.original) {
            // The second English word of a name in a Russian line, typed in the Russian layout that came back after the first
            // (`give_layout_back`): the Russian word after it says nothing against it. `для nginx bot и` came out `nginx ище и`.
            return Ok(true);
        }
        if word.target_group == RUSSIAN_LAYOUT_GROUP && in_capitals(next) {
            // A word converted into Russian before an abbreviation in Latin capitals: a Russian phrase holds such names
            // around its words, and the next word going the other way is no sign that the word went back. Asked again, the
            // model took back the commonest Russian words before one (`не` before `API`, `PR` or a two-letter name at
            // p=0.86-0.96), and the pair came out in the keys of the Latin layout.
            return Ok(true);
        }
        let common = Self::makes_common_russian(word, &tables);
        if self.is_russian_by_its_keys(word, before)? {
            // Keys no text writes were not typed as meant, and the word they make is a common Russian one: `gj` before `go` is `по`. The model
            // knows a pair of letters by what they are alone, and can be as sure of such keys as it has to be to take the word back.
            return Ok(true);
        }
        // The question is how to read the word now that its neighbour went the other
        // way, not what the detector thinks of it alone: it is asked with no baseline
        // conversion, as the model was taught it (train_context_model: short_revisit),
        // and no curated rule answers in the model's place.
        let baseline = DetectionDecision { should_convert: false, reason: REVISIT_REASON.to_owned(), ..baseline.clone() };
        let options = PolicyOptions {
            // The words right after it are one word to the model: beside two of them (`Ibn` before `Abi Kabsha`) it had no answer at all.
            after: pystr::split(next).first().copied().unwrap_or_default(),
            field_override: field.cloned(),
            boundary_text: word.boundary.as_ref().map_or("", |boundary| boundary.character.as_str()),
            after_origin: Self::neighbour_origin(&word.replacement),
            revisit: true,
            ..PolicyOptions::default()
        };
        let again = self.context_policy.decide(&baseline, &word.replacement, word.target_group, &self.detector, "space", "assist", &options)?;
        // The model's answer, whichever way it goes: the take-back alone does not tell a `keep` from an unsure `suggest`
        // or `wait`, nor a word that opened its text from one inside a phrase, which the base model was taught apart.
        technical_event!(
            self.shared, "converted_word_revisited", "action": again.prediction.as_ref().map(|prediction| prediction.action.as_str()),
            "score": again.prediction.as_ref().and_then(|prediction| logged(prediction.probability)),
            "converts": again.decision.should_convert,
            "opened_text": field.is_none_or(|field| pystr::strip(&field.before).is_empty()),
        );
        if again.decision.should_convert {
            return Ok(true);
        }
        if word.target_group == RUSSIAN_LAYOUT_GROUP {
            // A word converted into Russian goes back only where the model is as sure of the typed reading as it was of the
            // Russian one: a Latin name after a Russian word is what a Russian phrase holds. At any doubt, the pair of cycle v111
            // took back 108 of 480 common words between two names (`перенёс backup gj ssh`), at p 0.51 to 0.99 for the Russian
            // reading or up to 0.98 for the keys, and 15 of the 22 words it took back in developers' messages were Russian. Asked so,
            // it takes back 1 of the 480, and 15 more of those messages come out right. The price is a name the model is unsure of:
            // `VS Code` that opens a message still goes back (0.9976), `-m uvicorn` no longer does. Before a word that goes on with an
            // English sentence (`english_goes_on`) the phrase is no Russian one, and any doubt takes the word back: `DJ at Ibiza`,
            // `ye who enter in` and `ER immediately`, typed right, came out of the open sets as `ВО at`, `ну who` and `УК immediately`.
            // But no English sentence begins with keys English prose never writes, initials (`CJ went home`) aside: `pf go` is `за go`, and a
            // name that is an English word as well (`go`, `ok`) took back nearly every short Russian word before it where the program saw no
            // text before the two: 102 of 342 such pairs went out in the keys. English text before them says enough (`open yt and`).
            // A word that Russian texts hardly hold needs no such surety: `Ibn Khaldun`, typed right, came out as `Шит Khaldun` with the model for the keys at 0.988.
            let leaves = if common { RUSSIAN_WORD_LEAVES_PROBABILITY } else { RARE_RUSSIAN_WORD_LEAVES_PROBABILITY };
            let begins = in_capitals(&word.original) || tables.term("english").count(&pystr::casefold(&word.original)) > 0;
            let sentence = english_goes_on(before, next, &tables) && (begins || !pystr::strip(before).is_empty());
            return Ok(!sentence && !again.prediction.is_some_and(|prediction| prediction.probabilities[0] >= leaves));
        }
        // A name or an abbreviation typed in the Russian layout, which the second look reads, goes back only where the model
        // finds its Latin reading the less likely one. It was converted at the threshold once, and a Russian word after a Latin
        // name is what Russian text holds: a doubt leaves it. Asked to be as sure again, the model took back 29 in a hundred of
        // the names converted right in developers' messages (`Vue на`, `JAR с`, `CD привода`); asked so, 4 in a hundred, and
        // every name converted wrongly there. Of a word in small letters a doubt tells more: it is as often no word of either
        // layout, and as typed it is at least what was typed. A word in capitals is such an abbreviation wherever it stands,
        // read by the second look or not: an abbreviation after a Russian word, typed in the Russian layout and converted at
        // p=0.9999, went back as typed when the next `а` was converted, the model still for its Latin reading at 0.989.
        // So is a short name in small letters whose keys are no Russian word (`latin_name_keys`): `mr и`, `v4 и` and `p67 на` went
        // back as `ьк и`, `м4 и` and `з67 на` with the model for the Latin reading at 0.94 to 0.99, while `гупшуп`, `ге` and
        // `ексепшен`, meant as typed, went back at 0.68 to 0.97: no probability tells the two apart, and the word itself does.
        // A Latin word texts write that many times as often as Russian text the keys (`if` and `ша`) was converted by what it is, and a
        // Russian word after it is no reason to doubt: over 3 600 messages of developers such a word went back six times, each wrongly.
        if latin_far_commoner(&word.original, &word.replacement, &tables).map_err(PolicyError::from)? {
            return Ok(true);
        }
        let likelier = again.prediction.is_some_and(|prediction| prediction.probabilities[1] >= LATIN_WORD_STAYS_PROBABILITY);
        Ok(likelier && (in_capitals(&word.original) || self.looked_at_again(word, field, next) || latin_name_keys(&word.original, &word.replacement, &tables).map_err(PolicyError::from)?))
    }

    /// Remember the words left as typed at a space until a later word shows their layout.
    pub fn keep_for_next_word(&mut self, kept: Vec<Arc<KeptWord>>, word: Option<Arc<KeptWord>>, boundary: &Stroke) {
        if boundary.character != " " || boundary.deferred {
            return;
        }
        if let Some(word) = word.as_ref().filter(|word| !any_alpha(&word.plan.original)) {
            // A token of signs alone (`.`, `1.2`, `...`) is never converted on its own, and a
            // converted next word does not make it a word either: `.` before `ghbdtn` is no `ю`.
            // One that reads the same in either layout, alone after a kept word, stands between
            // that word and the next as it is (take_along): `Ytn - ult` kept `Ytn` for good
            // once `-` had cut the words apart, and only `где` converted.
            if Self::reads_alike(&word.plan) && kept.last().is_some_and(|last| !Self::reads_alike(&last.plan)) {
                let mut chain = kept;
                chain.push(word.clone());
                self.kept = chain;
            }
            return;
        }
        let mut chain = kept;
        if let Some(word) = word.filter(|word| word.plan.target_group != word.plan.source_group) {
            chain.push(word);
        }
        let words: Vec<usize> = chain.iter().enumerate().filter(|(_, item)| !Self::reads_alike(&item.plan)).map(|(index, _)| index).collect();
        self.kept = if words.len() > KEPT_WORDS_TAKEN_ALONG { chain.split_off(words[words.len() - KEPT_WORDS_TAKEN_ALONG]) } else { chain };
    }

    fn ortho_score(&self, plan: &CorrectionPlan, before: &str) -> Option<ks_lang::ortho_model::OrthoScore> {
        let ortho = self.context_policy.ortho.as_ref()?;
        let script = if plan.source_group == 0 { "en" } else { "ru" };
        // The model reads keys as the US layout types them, whichever layout typed the token.
        let keys = if script == "en" { plan.original.as_str() } else { plan.replacement.as_str() };
        let shape = shape_of(&plan.original, pystr::strip(before).is_empty());
        let known = |language: &str, word: &str| self.model(i64::from(language != "en")).score(word).known;
        Some(ortho.score(&OrthoEvidence { keys, shape, source_script: script }, Some(&known)))
    }

    /// Whether the orthotactic model reads a token's keys as the language of its other layout.
    ///
    /// The model of the policy's licence (`ContextPolicy`._licensed), asked about the whole token,
    /// signs at its end included: those are the keys of letters (`[` is `х`, `.` is `ю`).
    pub fn keys_of_target_language(&self, plan: &CorrectionPlan, before: &str) -> bool {
        let Some(ortho) = &self.context_policy.ortho else {
            return false;
        };
        let script = if plan.source_group == 0 { "en" } else { "ru" };
        let keys = if script == "en" { plan.original.as_str() } else { plan.replacement.as_str() };
        if pystr::len(keys).to::<i64>() < ortho.minimum_length {
            return false;
        }
        self.ortho_score(plan, before).is_some_and(|score| score.supported && score.total > *ortho.thresholds.get(script))
    }

    /// Whether the line of `before` holds a word written in the letters of a layout: a name between Russian words (`тут docker`) leaves
    /// the line a Russian one.
    fn line_holds_words_of(before: &str, group: i64) -> bool {
        let line = before.rsplit('\n').next().unwrap_or(before);
        line.chars().any(|character| character.is_alphabetic() && character.is_ascii() == (group != RUSSIAN_LAYOUT_GROUP))
    }

    /// Whether the orthotactic model reads a token's keys, signs at its end included, as the language of its other
    /// layout more than as its own (a score above zero; keys_of_target_language asks for the policy's licence). A
    /// token shorter than the licence's minimum is read too, as the model supports it: `T\`` (`Её`) scores +37, the
    /// English `I.`, `A.`, `S.` from -10 to -31.
    pub fn keys_lean_to_target_language(&self, plan: &CorrectionPlan, before: &str) -> bool {
        self.ortho_score(plan, before).is_some_and(|score| score.supported && score.total > 0.0)
    }

    /// Ask the model about the words before a converted word again, nearest first.
    ///
    /// The first words of a line have nothing before them to tell their layout
    /// by: `руку` is a Russian word and `here` an English one, and `dc\`` is `всё` or
    /// `вс` with a backtick. When a word typed in the same layout converts - `ерун` is
    /// `they` - the model is asked about the word before it once more with the
    /// converted word after it, as a waiting word is (resolve_context_wait); while
    /// it converts them, one correction takes the words along: `hey here they`. The
    /// mirror of revert_with_next_word; the engine only asks, the model decides.
    ///
    /// Only the first words of a line are taken along: a word with words before it
    /// on its line was decided with them, and asked again it reads to the model like
    /// a first word. A Russian word typed as intended before a term typed in the other
    /// layout was converted then: `склонируй репо пшерги` would become
    /// `склонируй htgj github`. A short word right after Latin text, which a model with the
    /// resume head answers (`context_action_features.resume_question`), is taken along on its
    /// conversion wherever it stands on its line: a person who forgot to switch back to
    /// Russian after a term resumes Russian text there, and with Hunspell, which knows `f`
    /// and `z` as English words, `seek() , f там` and `TSet - z использовал` kept their
    /// first Russian word while the rest converted (the developer-chat development set,
    /// 29.10.2026). So is a Latin letter whose Cyrillic reading is a Russian word of one
    /// letter after Russian text, which a model with the Cyrillic-letter head answers
    /// (`context_action_features.cyrletter_question)`: `d` stayed in `разрабатывал и d документ`
    /// while `документ` converted (field typing, 30.10.2026). A token whose segmentation the boundary model left open
    /// (`KeptWord.segmentation_open`) was decided neither with the words before it nor at
    /// all, and is taken along wherever it stands on its line, on the model's own
    /// conversion and with the text before it read now: Russian words ending in a letter
    /// the English layout types as a sign stayed in the middle of every sentence
    /// (`в 2 vbkkbjyf[ cdtnjds[` converted only `световых`, though the model, asked,
    /// converts `миллионах` before it at p=1.0). A word the user excluded, or one a rule
    /// of theirs keeps, is never taken along: the model is not asked about it (`decide_word`).
    pub fn take_along(
        &mut self, kept: &[Arc<KeptWord>], plan: &PlanRef, first_characters: usize, application: &str, switched: bool,
    ) -> EngineResult<PlanRef> {
        if !self.context_assists() {
            return Ok(plan.clone());
        }
        let start = plan.clone();
        let mut plan = plan.clone();
        let mut next_replacement = pystr::slice(&plan.replacement, None, Some(first_characters.to::<i64>())).to_owned();
        // Enter/Tab has not reached the editor: it is neither in the text nor replaced. A sign
        // split off the converted word's end stays literal after the whole correction.
        let closing = plan.boundary.clone().filter(|boundary| !boundary.deferred);
        let mut suffix: String = plan.trailing.iter().map(|stroke| stroke.character.as_str()).collect();
        suffix.push_str(closing.as_ref().map_or("", |closing| closing.character.as_str()));
        let ignored: HashSet<String> = self.words_setting("exclusions.words").iter().map(|item| LanguageDetector::token_key(item)).collect();
        let mut settled = plan.clone();
        let mut taken: Vec<Arc<KeptWord>> = Vec::new();
        let mut resumed: Vec<Arc<KeptWord>> = Vec::new();
        for word in kept.iter().rev() {
            let previous = word.plan.clone();
            // A sign that reads the same in either layout (`-` in `Ytn - ult`) is passed as it
            // stands: the word before it is asked with the converted word after the sign, and
            // the sign goes with it only if that word converts.
            let passed = Self::reads_alike(&previous);
            let Some(previous_boundary) = previous.boundary.clone() else {
                break;
            };
            let asked = format!("{}{}{}{suffix}", previous.original, previous_boundary.character, plan.original);
            if plan.source_group != previous.source_group
                || plan.target_group != previous.target_group
                || self.monotonic() > word.deadline
                || word.window != self.focus_or_zero()
                || previous.application != application
                || previous.strokes.iter().any(|stroke| i64::from(stroke.group) != previous.source_group)
                || (!switched && plan.strokes.iter().any(|stroke| i64::from(stroke.group) != previous.source_group))
                || !self.context_policy.stream.text.ends_with(&asked)
                // The user's exclusions and rules stand, as at the word's own space.
                || ignored.contains(&LanguageDetector::token_key(&previous.original))
                || self.rejected_targets(previous.source_group, &previous.original).contains(&previous.target_group)
            {
                break;
            }
            // A token that was not decided has no field of its own: the text before it is read now.
            let field = match &word.field {
                Some(field) => field.clone(),
                None => self.context_policy.stream.snapshot(&asked),
            };
            let known = passed || self.word_of_its_language(previous.target_group, &previous.replacement)?;
            if !passed && self.commoner_as_typed(&previous)? {
                break;
            }
            // Nothing knows the word as it was typed. A layout picked by hand for the next word says nothing against its own.
            let unheard = !passed && start.picked_tail == 0 && !self.written_as_typed(previous.source_group, &previous.original)?;
            let sounds = !known && unheard && self.sounds_like_the_other(&previous);
            if !known && !sounds {
                // Only a word whose other reading is a word, or sounds like one where nothing knows the typed one (`Lfie` is
                // `Дашу`, a name no lexicon holds), is asked: a term typed as intended before
                // a Russian word typed in the English layout (`htop gjrfpsdftn`) is no `рещз`, yet
                // asked with `показывает` after it the model converts it. A token whose segmentation
                // is open is asked as well when the orthotactic model reads its keys as the other
                // layout's language, as it does for words no lexicon holds (`vehpbkrf[` is
                // `мурзилках`) and does not for terms with a sign after them (`docs.`, `UI,`).
                if !(word.segmentation_open && self.keys_of_target_language(&previous, &field.before)) {
                    if word.segmentation_open {
                        technical_event!(
                            self.shared, "kept_word_not_asked", "previous_characters": pystr::len(&previous.original),
                            "reason": "keys_of_typed_language",
                        );
                    }
                    break;
                }
            }
            if !passed {
                let baseline = match &word.baseline {
                    Some(baseline) => baseline.clone(),
                    // The first word after the caret moved was not decided at its space, and the words the engine
                    // remembers from before the move are not its neighbours: the detector reads it beside the converted
                    // word after it, as it reads a word that waited for that word (`resolve_context_wait`).
                    None if word.after_caret_move => self.planned_baseline(
                        &previous.original, &vec![(previous.target_group, previous.replacement.clone())], previous.source_group, &next_replacement,
                        previous.target_group,
                    )?,
                    None => self.baseline_decision(
                        &previous.original, &vec![(previous.target_group, previous.replacement.clone())], previous.source_group, application,
                        CorrectionTrigger::Space, None,
                    )?,
                };
                let origin = Self::neighbour_origin(&previous.replacement);
                let again = self.context_policy.decide(&baseline, &previous.replacement, previous.target_group, &self.detector, "space", "assist", &PolicyOptions {
                    after: &next_replacement,
                    field_override: Some(field.clone()),
                    boundary_text: &previous_boundary.character,
                    after_origin: origin,
                    ..PolicyOptions::default()
                })?;
                let action = again.prediction.as_ref().map(|prediction| prediction.action.as_str());
                // A token whose segmentation is open has no verdict of its own to confirm: the detector,
                // asked now, reads its sign as typed and the letter in the other reading - `it.` is no
                // English word to it, `шею` a Russian one - and its confirmation of a suggestion
                // (ContextPolicy.decide) does not take such a token along. The model's own conversion
                // or a curated short word does.
                // A suggestion of the model is confirmed for such a token by the orthotactic model instead, asked about
                // the whole token: its keys read as the other layout's language (`T\`` is `Её`, `dc.` is `всю`) and
                // not as the typed one's (`it.`, `ok.`). Unconfirmed, `Её платье` and `всю неделю` typed in the English
                // layout kept their first word (the development sentences of the Tatoeba dump, 22.10.2026).
                // So is one for a word nothing knows as typed, beside the converted word after it (`ГТ has` is `UN has`).
                let suggested = (word.segmentation_open || unheard) && action == Some("suggest") && self.keys_lean_to_target_language(&previous, &field.before);
                if !suggested
                    && (!again.decision.should_convert
                        || (word.segmentation_open && !(again.decision_source == "short_word_override" || action == Some("convert"))))
                {
                    break;
                }
                taken.push(word.clone());
                // Between a word of the other language and the converted one stands a word of that language, wherever on the line.
                if unheard && Self::line_holds_words_of(&field.before, previous.target_group) {
                    resumed.push(word.clone());
                }
                if let Some(model) = &self.context_policy.model
                    && action == Some("convert")
                    && ((model.answers_resume && model.asks_resume(&previous.original, &previous.replacement, &field.before, &next_replacement, origin))
                        || (model.answers_letters && model.asks_letter(&previous.original, &previous.replacement, &field.before))
                        || (model.answers_cyrletter && cyrletter_question(&previous.original, &previous.replacement, &field.before, "space")))
                {
                    resumed.push(word.clone());
                }
            }
            let context_field = self.context_field_id();
            plan = plan.replaced_with(|plan| {
                let mut strokes = previous.strokes.clone();
                strokes.push(previous_boundary.clone());
                strokes.append(&mut plan.strokes);
                plan.strokes = strokes;
                plan.boundary = closing.clone();
                plan.original = format!("{}{}{}", previous.original, previous_boundary.character, plan.original);
                plan.replacement = format!("{}{}{}", previous.replacement, previous_boundary.character, plan.replacement);
                plan.automatic = true;
                plan.mode = CONTEXT_PHRASE_PLAN_MODE;
                plan.context_field = context_field;
                plan.typed = if plan.typed.is_empty() { String::new() } else { format!("{}{}{}", previous.original, previous_boundary.character, plan.typed) };
            });
            if !passed {
                settled = plan.clone();
                next_replacement.clone_from(&previous.replacement);
            }
        }
        let Some(farthest) = taken.last() else {
            return Ok(start);
        };
        let plan = settled;
        let before = if let Some(field) = &farthest.field { field.before.clone() } else {
            let cut = pystr::len(&plan.original) + pystr::len(&suffix);
            pystr::slice(&self.context_policy.stream.text, None, Some(-cut.to::<i64>())).to_owned()
        };
        let last_line = pystr::rsplit_sep(&before, "\n", 1).and_then(|parts| parts.last().copied()).unwrap_or(&before);
        if !taken.iter().all(|word| word.segmentation_open || resumed.iter().any(|other| Arc::ptr_eq(other, word))) && any_alpha(last_line) {
            technical_event!(self.shared, "kept_words_left", "words": taken.len(), "reason": "words_before_on_line");
            return Ok(start);
        }
        for word in &taken {
            technical_event!(
                self.shared, "kept_word_converted", "previous_characters": pystr::len(&word.plan.original),
                "boundary_undecided": word.baseline.is_none(),
            );
        }
        Ok(plan)
    }

    /// Remember a layout-dependent punctuation sign right after a kept word (`docker?` or `docker/ `)
    /// so that if the next word converts into the sign's intended layout, the sign converts with it.
    ///
    /// `?` (`Shift+/` in US -> `,` in RU) is a boundary key, so its following space arrives separately
    /// (`input.rs`); `/` (`/` in US -> `.` in RU) is joined into the token until its space commits it.
    /// URLs and multi-segment paths (`https://site.com/`, `a/b/`) are excluded so real paths stay intact.
    pub fn record_boundary_sign(&mut self, strokes: &[Stroke], boundary: &Stroke, source_group: i64, application: &str) {
        if !self.context_assists() || boundary.deferred {
            return;
        }
        let Some(&target_group) = self.other_groups(source_group).first() else {
            return;
        };
        let target = target_group.to::<i32>();
        let (kind, stem_strokes, sign, space) = if boundary.character == "?" && boundary.character_for(target) == "," {
            let text = text_for_group(strokes, source_group);
            // After a number too, where the program put the English layout on (`PHP 8, но`).
            let left = self.program_left_english(source_group);
            let ends_a_token = any_alpha(&text) || (left && text.chars().any(|character| character.is_ascii_digit()));
            if !ends_a_token || (!left && text.contains(['/', '\\', ':'])) {
                return;
            }
            (BoundarySignKind::Comma, strokes, boundary.clone(), None)
        } else if boundary.character == " " && strokes.len() >= 2 {
            let last = strokes.last().expect("at least two strokes");
            if last.character != "/" || last.character_for(target) != "." {
                return;
            }
            let stem = &strokes[..strokes.len() - 1];
            let stem_text = text_for_group(stem, source_group);
            if !any_alpha(&stem_text)
                || !stem.iter().all(|stroke| {
                    pystr::isalpha(&stroke.character)
                        || stroke.character == "-"
                        || stroke.character.chars().all(|c| c.is_ascii_digit())
                })
            {
                return;
            }
            (BoundarySignKind::Period, stem, last.clone(), Some(boundary.clone()))
        } else {
            return;
        };
        let stem_source = text_for_group(stem_strokes, source_group);
        let stem_target = text_for_group(stem_strokes, target_group);
        if !self.known_reading(source_group, &stem_source) && self.known_reading(target_group, &stem_target) {
            return;
        }
        self.remember_sign(kind, sign, space, [source_group, target_group], application);
    }

    pub(super) fn remember_sign(&mut self, kind: BoundarySignKind, sign: Stroke, space: Option<Stroke>, [source_group, target_group]: [i64; 2], application: &str) {
        if self.signs_typed_anew() {
            return;
        }
        self.pending_boundary_sign = Some(PendingBoundarySign {
            kind,
            sign,
            space,
            source_group,
            target_group,
            returned: false,
            window: self.focus_or_zero(),
            deadline: self.monotonic() + CONTEXT_TTL,
            application: application.to_owned(),
        });
    }

    /// Whether `kind` typed in the English layout after an English word matches the case of the converted Russian
    /// word that follows: `?` -> `,` only before a lowercase word (`docker? ghbdtn` -> `docker, привет`, leaving
    /// questions like `docker? Ghbdtn` as `docker? Привет`), and `/` -> `.` only before an uppercase word
    /// (`docker/ Ghbdtn` -> `docker. Привет`, leaving paths like `src/ ghbdtn` as `src/ привет`).
    pub(super) fn boundary_sign_matches(kind: BoundarySignKind, replacement: &str) -> bool {
        let Some(first) = replacement.chars().next() else {
            return false;
        };
        match kind {
            BoundarySignKind::Comma => ks_text::ucd::islower(first),
            BoundarySignKind::Period => ks_text::ucd::isupper(first),
        }
    }

    /// Prepend a remembered cross-layout boundary sign and its space to `plan` when `plan` converts into the sign's
    /// intended layout and the sign's case rule matches the converted word.
    pub fn attach_boundary_sign(&self, pending_sign: Option<&PendingBoundarySign>, plan: &PlanRef) -> PlanRef {
        let Some(pending) = pending_sign else {
            return plan.clone();
        };
        let Some(space) = &pending.space else {
            return plan.clone();
        };
        if !self.context_assists()
            || !plan.automatic
            || plan.respells()
            || !plan.head.is_empty()
            || plan.picked_tail != 0
            || plan.source_group != pending.source_group
            || plan.target_group != pending.target_group
            || self.monotonic() > pending.deadline
            || pending.window != self.focus_or_zero()
            || plan.application != pending.application
            || !Self::boundary_sign_matches(pending.kind, &plan.replacement)
        {
            return plan.clone();
        }
        let closing = plan.boundary.as_ref().filter(|boundary| !boundary.deferred);
        let mut suffix: String = plan.trailing.iter().map(|stroke| stroke.character.as_str()).collect();
        suffix.push_str(closing.map_or("", |boundary| boundary.character.as_str()));
        let prefix_orig = format!("{}{}", pending.sign.character, space.character);
        if !self.context_policy.stream.text.ends_with(&format!("{prefix_orig}{}{suffix}", plan.original)) {
            return plan.clone();
        }
        let prefix_repl = format!("{}{}", pending.sign.character_for(plan.target_group.to::<i32>()), space.character);
        technical_event!(
            self.shared, "boundary_sign_converted",
            "source_group": pending.source_group,
            "target_group": pending.target_group,
            "mode": plan.mode,
        );
        let sign = pending.sign.clone();
        let space = space.clone();
        plan.replaced_with(|plan| {
            let mut strokes = Vec::with_capacity(plan.strokes.len() + 2);
            strokes.push(sign.clone());
            strokes.push(space.clone());
            strokes.append(&mut plan.strokes);
            plan.strokes = strokes;
            if !plan.replaced.is_empty() {
                let mut replaced = Vec::with_capacity(plan.replaced.len() + 2);
                replaced.push(sign);
                replaced.push(space);
                replaced.append(&mut plan.replaced);
                plan.replaced = replaced;
            }
            plan.original = format!("{prefix_orig}{}", plan.original);
            plan.replacement = format!("{prefix_repl}{}", plan.replacement);
            if !plan.typed.is_empty() {
                plan.typed = format!("{prefix_orig}{}", plan.typed);
            }
            plan.revisit = None;
        })
    }

    /// Convert a remembered boundary sign after a word that an early switch already converted mid-word.
    pub fn boundary_sign_after_early(
        &self, pending_sign: Option<&PendingBoundarySign>, strokes: &[Stroke], boundary: &Stroke, original: &str, origin: i64, current_group: i64,
        confidence: f64, application: &str,
    ) -> Option<PlanRef> {
        let closing = (!boundary.deferred).then(|| boundary.clone());
        let base = Arc::new(CorrectionPlan {
            mode: CONTEXT_PHRASE_PLAN_MODE,
            context_field: self.context_field_id(),
            typed: text_for_group(strokes, origin),
            ..CorrectionPlan::new(strokes.to_vec(), closing, origin, current_group, original.to_owned(), original.to_owned(), confidence, application)
        });
        let attached = self.attach_boundary_sign(pending_sign, &base);
        (!Arc::ptr_eq(&attached, &base)).then_some(attached)
    }
}

/// A converted word as the model was asked about it (`asked`): without the sign before it that went into the other layout with it, the
/// `@` of `@login` or the `$` of `$config`. Asked again about the two together, the model knew no such word and took it back.
fn without_its_head(applied: &PlanRef, asked: &str) -> PlanRef {
    let Some(head) = applied.original.strip_suffix(asked).filter(|head| !head.is_empty()) else {
        return applied.clone();
    };
    applied.clone().replaced_with(|plan| {
        plan.replacement = plan.replacement.chars().skip(head.chars().count()).collect();
        asked.clone_into(&mut plan.original);
    })
}

/// Whether a word is written in capitals: `CAPITALS_STAY_MIN_LETTERS` letters or more, every one a capital (`PR`, `ФЗШ`).
fn in_capitals(word: &str) -> bool {
    let letters: Vec<char> = word.chars().filter(|&character| character.is_alphabetic()).collect();
    letters.len() >= CAPITALS_STAY_MIN_LETTERS && letters.iter().all(|letter| letter.is_uppercase())
}
