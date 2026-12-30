//! The early switch, the typo correction and the bookkeeping of a finished correction.

use super::logging::technical_event;
use super::*;
use crate::constants::{RUSSIAN_LAYOUT_GROUP, YO_PLAN_MODE};
use ks_backend::constants::{FIELD_CONTEXT_MAX_CHARACTERS, OBSERVED_FIELD_SOURCE};
use ks_config::constants::DETECTION_RESTORE_YO;
use ks_context::context_model::{ContextAction, ContextPrediction};
use ks_context::context_policy::{caret_lag, typed_short_of};
use ks_context::packaged::PACKAGED_LOCALES;
use ks_context::prefix_model::{PrefixInput, PrefixSide};
use ks_context::prefix_schema::PrefixReaders;
use ks_context::prefix_terms::PrefixTerms;
use ks_context::constants::{PREFIX_PAIR_CHARACTERS, TYPO_RUSSIAN_LOCALE, TYPO_SHORT_OTHER_LATIN_MIN_COUNT};
use ks_context::typo_correction::{corrected_keys, known_elsewhere, written_section, Reason, ShiftDirection};
use ks_lang::constants::{SYNTHETIC_FREQUENCY_DIVISOR, SYNTHETIC_FREQUENCY_FLOOR};
use ks_lang::early_switch::{early_switch_decision, EarlySwitchDecision, EarlySwitchPolicy, PrefixEvidence, PrefixScorer};
use ks_lang::yo::YoTable;
use serde_json::json;

/// `type(error).__name__` of an operating system error.
#[expect(clippy::wildcard_enum_match_arm, reason = "std::io::ErrorKind is non-exhaustive: a new kind has to land somewhere")]
pub(crate) fn os_error_name(error: &std::io::Error) -> &'static str {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied => "PermissionError",
        std::io::ErrorKind::NotFound => "FileNotFoundError",
        std::io::ErrorKind::AlreadyExists => "FileExistsError",
        std::io::ErrorKind::IsADirectory => "IsADirectoryError",
        _ => "OSError",
    }
}

/// What a decision of the prefix model gives as its reason.
fn prefix_reason(action: ContextAction) -> String {
    format!("префиксная модель: {}", action.as_str())
}

/// Whether the first keys of a word read as letters, after a sign that leads them at most (`.net`, `[code]`). A double quote is left to
/// the end of the word, which closes it (`"code"`).
fn letters_after_a_sign(read: &str) -> bool {
    pystr::isalpha(read.strip_prefix(|character: char| character.is_ascii_punctuation() && character != '"').unwrap_or(read))
}

/// Whether a word typed after what stands in `field` begins there: a space or a sign is before it, or nothing in a field that was
/// read. Nothing in the keys the engine saw (another window, a click) may be the word it goes on with: `шь`, which begins no word,
/// ends `пишешь` typed in two goes.
fn word_begins_after(field: &FieldContext) -> bool {
    field.before.chars().next_back().map_or(field.source != OBSERVED_FIELD_SOURCE, |last| !last.is_alphanumeric())
}

impl EngineCore {
    fn early_switch_policy(&self) -> EarlySwitchPolicy {
        let minimum = self.bounded_setting(
            "detection.early_switch_min_length", DEFAULT_EARLY_SWITCH_MIN_LENGTH,
            EARLY_SWITCH_MIN_LENGTH_SETTING_MIN, EARLY_SWITCH_MIN_LENGTH_SETTING_MAX,
        ).to::<i64>();
        EarlySwitchPolicy { minimum_length: minimum.to::<usize>(), ..EarlySwitchPolicy::default() }
    }

    fn effective_early_min_length(&self, policy: &EarlySwitchPolicy) -> usize {
        let floor = if self.flag("detection.context_aware", true)
            && matches!(self.text_setting("detection.context_policy", "assist").as_str(), "assist")
            && let Some(model) = self.prefix_model.as_ref()
        {
            model.minimum_characters()
        } else {
            EARLY_SWITCH_FALLBACK_MIN_LENGTH
        };
        policy.minimum_length.max(floor)
    }

    /// Switch the layout as soon as the typed prefix (`strokes`) proves it wrong.
    pub(super) fn early_switch_of_prefix(&mut self) -> EngineResult<()> {
        if self.boundary_model.is_some()
            && let Some(last) = self.strokes.last()
            && !pystr::isalpha(&last.character)
            && Self::is_layout_letter(last)
        {
            // A sign key that ends the prefix may still be punctuation; the boundary model
            // decides it once the word ends. A sign key with a letter after it is a letter of
            // the other layout (`lj,f` is `доба`), and the prefix model is trained on such
            // prefixes. Any such key used to block the early switch for the whole word: a
            // third of the long Russian words typed in the English layout in field logs
            // carry б, ю, ж, х, э or ъ and could only convert at their boundary.
            return Ok(());
        }
        if !self.flag("detection.early_switch", true) || !self.flag("enabled", true) || self.caret_unknown() {
            return Ok(());
        }
        // A switch planned now would take the place of a correction that waits for its field: one of these very letters, or that of
        // the word before them, which is typed over it with these letters after it and leaves the layout they are meant in.
        if self.early_switch_returned || self.pending.is_some() || self.field_wait.is_some() {
            return Ok(());
        }
        let returning_to = self.early_switch_origin;
        if returning_to.is_some() && self.strokes.len() <= self.early_switch_length {
            return Ok(());
        }
        let policy = self.early_switch_policy();
        let effective_min = self.effective_early_min_length(&policy);
        if self.strokes.len() < effective_min {
            return Ok(());
        }
        let source_group = self.source_group;
        if !self.in_models(source_group) || self.word_protected(source_group) {
            return Ok(());
        }
        let strokes = self.strokes.clone();
        let original = text_for_group(&strokes, source_group);
        if self.prefix_model.as_ref().and_then(|model| model.pair_converts(&original, source_group)) == Some(false) {
            // Two keys that begin no word of the other layout: nothing else is read about them, the field least of all.
            return Ok(());
        }
        let alternatives = self.alternatives_of(&strokes, source_group);
        let baseline_policy = EarlySwitchPolicy { minimum_length: policy.minimum_length.max(EARLY_SWITCH_FALLBACK_MIN_LENGTH), ..policy };
        let mut decision = {
            let indexes: Vec<(i64, &PrefixIndex)> = self.prefix_indexes.iter().enumerate().map(|(group, index)| (group.to::<i64>(), &**index)).collect();
            let scorers: Vec<(i64, &dyn PrefixScorer)> =
                self.models.iter().enumerate().map(|(group, model)| -> (i64, &dyn PrefixScorer) { (group.to::<i64>(), &**model) }).collect();
            let texts: Vec<(i64, &str)> = alternatives.iter().map(|(group, text)| (*group, text.as_str())).collect();
            early_switch_decision(&indexes, &scorers, &original, &texts, source_group, &baseline_policy)
        };
        let returning = returning_to.is_some();
        if returning && decision.target_evidence.is_none() {
            return Ok(());
        }
        let application = self.backend.active_application();
        let mut excluded = self.application_excluded(&application);
        let mut field: Option<FieldContext> = None;
        let mut confidence = EARLY_SWITCH_CONFIDENCE;
        let mut protection = self.early_prefix_protection(&original, source_group, decision.target_group);
        if !excluded && protection.is_empty() {
            let (found, refused) = self.early_prefix_field(&original, &application);
            self.shared.log_field(&found.before);
            protection = if refused.is_empty() && strokes.len() == PREFIX_PAIR_CHARACTERS && !word_begins_after(&found) { "word_start_unknown" } else { refused };
            field = Some(found);
            excluded = self.application_excluded(&application);
        }
        if !protection.is_empty() {
            decision.should_switch = false;
            protection.clone_into(&mut decision.reason);
        } else if !excluded {
            (decision, confidence) = self.decide_prefix(decision, field.as_ref())?;
        }
        if strokes.len() == effective_min || decision.should_switch {
            self.log_early_switch(&decision, &policy, &application, excluded);
        }
        if !decision.should_switch || excluded {
            return Ok(());
        }
        let mut head = self.mention_head(&application);
        if head.is_empty() {
            head = self.comma_before(&original, &decision.replacement, source_group, &application);
        }
        if head.is_empty() {
            head = self.sign_before_name(source_group, decision.target_group);
        }
        let plan = CorrectionPlan {
            automatic: true,
            mode: "early",
            context_field: field.as_ref().filter(|field| field.source != OBSERVED_FIELD_SOURCE).map_or_else(String::new, |field| field.field_id.clone()),
            head,
            ..CorrectionPlan::new(strokes.clone(), None, source_group, decision.target_group, original, decision.replacement.clone(), confidence, &application)
        };
        // The last letter's key is physically still down: a synthetic press of a
        // held key is ignored by the X server and the retyped letter would be
        // lost. Like boundary corrections, execute on that key's release and
        // absorb letters pressed before it (rollover typing).
        self.pending = Some(Arc::new(plan));
        self.learning_prompt_after = None;
        let trigger = strokes.last().map_or(-1, |stroke| i64::from(stroke.keycode));
        self.pending_trigger_keycode = trigger;
        technical_event!(self.shared, "early_switch_scheduled", "trigger_keycode": trigger, "prefix_length": strokes.len());
        Ok(())
    }

    pub fn early_prefix_protection(&mut self, original: &str, source: i64, _target: i64) -> &'static str {
        let key = LanguageDetector::token_key(original);
        if self.words_setting("exclusions.words").iter().any(|word| LanguageDetector::token_key(word).starts_with(&key)) {
            return "excluded_word_prefix";
        }
        if self.flag("detection.learning", true) && self.learning.keeps_continuation(source, original) {
            return "learned_keep_rule";
        }
        if self.retyping_erased_word(&self.strokes) {
            return "retyping_erased_word";
        }
        // Capitals look like an abbreviation, which code and Russian text have alike. Those that begin no Russian word or abbreviation are
        // the keys of an English one (`ЗРЗ` is `PHP`).
        let named = || source == RUSSIAN_LAYOUT_GROUP && self.prefix_model.as_ref().is_some_and(|model| model.start_prediction(original, source).is_some());
        if self.flag("detection.protect_code", true) && self.detector.is_protected_token(original) && !named() {
            return "protected_token";
        }
        // A word converted at its space that waits for the next one to decide it again (`vs` as `мы` before `code`) goes
        // back with that word at its space: switched while it is typed, the next word would leave it converted. A word the
        // model left waiting holds no switch back, and neither does one no read has shown yet.
        if self.context_waiting.as_ref().is_some_and(|waiting| waiting.converted && waiting.unread.is_none()) {
            return "context_word_waiting";
        }
        if pystr::len(original) == PREFIX_PAIR_CHARACTERS && self.converted_word_before(source) {
            return "converted_word_before";
        }
        let ahead = self.typed_ahead(&self.strokes);
        if self.insertion_holds(original, &ahead, &self.backend.active_application()) {
            // Letters typed into another word are not the start of one.
            return "inside_word";
        }
        ""
    }

    /// Whether the word before was just converted into the layout `source`. It goes back with the next one, if that is converted from
    /// that layout at its own end (`revert_with_next_word`): the keys that answer by themselves leave the question to that end, and to
    /// the letters after them as before.
    fn converted_word_before(&self, source: i64) -> bool {
        self.provisional.as_ref().is_some_and(|word| word.plan.target_group == source && word.plan.revisit.is_some())
    }

    pub fn early_prefix_field(&mut self, original: &str, application: &str) -> (FieldContext, &'static str) {
        let mut field = self.context_policy.stream.snapshot(original);
        if !self.flag("detection.context_aware", true) {
            field = FieldContext::new(application, self.focus_or_zero().to_string());
        }
        // The field read at an earlier letter of this word stands for this letter too, whether that read found the word
        // there or showed only an input buffer, where the keys the engine saw stood instead: a read is a dozen calls into
        // the program that owns the field, half the reads were these, and the text around a word does not change while it
        // is typed. A word begun anew has another first key, and its field is read again.
        let kept = match (&self.early_field, self.strokes.first()) {
            (Some(kept), Some(start)) if Arc::ptr_eq(&kept.first, start) => kept.at(pystr::len(original)),
            _ => None,
        };
        if self.flag("detection.context_read_field", false)
            && let Some(kept) = kept
        {
            return (kept, "");
        }
        if self.flag("detection.context_read_field", false)
            && let Some(reader) = self.context_policy.reader.clone()
            && let Some(snapshot) = reader.read(application, self.focus_or_zero())
        {
            let snapshot = snapshot.bounded();
            if snapshot.sensitive {
                self.shared.set_sensitive_context_window(self.shared.focus_window());
                self.context_policy.stream.clear();
                self.contexts.clear();
                self.shared.update(Update {
                    current_word: Some(String::new()),
                    last_action: Some("Защищённое поле: обработка отключена".to_owned()),
                    ..Update::default()
                });
                return (snapshot, "sensitive_field");
            }
            let around = Self::typed_in_field(&snapshot, original, &self.typed_ahead(&self.strokes));
            if around.is_none() && snapshot.input_buffer_only(original) && !snapshot.selection && snapshot.application == application {
                // Not the text the prefix went into (FieldContext.input_buffer_only): the observed keys stand, and for
                // the rest of this word too. An editor that shows a reader only its input buffer (VS Code without its
                // screen reader mode, a browser field read before it caught up) shows nothing more at the next letter.
                self.early_field = self.strokes.first().map(|first| EarlyField {
                    first: first.clone(),
                    field: field.clone(),
                    letters: pystr::len(original),
                    full: false,
                });
                return (field, "");
            }
            let changed = snapshot.selection || snapshot.field_id.is_empty() || snapshot.application != application;
            match around {
                Some((before, after)) if !changed => {
                    field = field_with(&snapshot, before, after);
                    let full = pystr::len(&snapshot.before) >= FIELD_CONTEXT_MAX_CHARACTERS;
                    self.early_field = self.strokes.first().map(|first| EarlyField { first: first.clone(), field: field.clone(), letters: pystr::len(original), full });
                }
                _ => return (snapshot, "context_field_changed"),
            }
        }
        (field, "")
    }

    /// The text before and after a word being typed, from a field read as its last key goes down.
    ///
    /// The field may not show that key yet: a browser or an Electron editor reports its text a
    /// moment after the key, and the early switch was refused at the fourth letter as a changed
    /// field in 175 of 210 words in Firefox, 174 of 416 in the Claude app and 532 of 2 275 in VS
    /// Code (Windows logs, 05.09-08.10.2026). Up to `FIELD_PENDING_MAX_CHARACTERS` of the last letters
    /// may be missing, the caret right after the rest. Text typed ahead may follow the word, and
    /// the caret may be seen short of it (`caret_lag`). None for any other text.
    #[must_use]
    pub fn typed_in_field(field: &FieldContext, typed: &str, ahead: &str) -> Option<(String, String)> {
        let boundaries: Vec<usize> = ahead.char_indices().map(|(index, _)| index).chain(std::iter::once(ahead.len())).collect();
        for &end in boundaries.iter().rev() {
            let shown = format!("{typed}{}", ahead.get(..end).unwrap_or_default());
            if let Some(lag) = caret_lag(&field.before, &field.after, &shown, true) {
                let head = format!("{}{}", field.before, pystr::slice(&field.after, None, Some(lag.to::<i64>())));
                if head.ends_with(&shown) {
                    return Some((head.get(..head.len() - shown.len()).unwrap_or_default().to_owned(), pystr::slice(&field.after, Some(lag.to::<i64>()), None).to_owned()));
                }
            }
        }
        typed_short_of(&field.before, &field.after, typed)
            .map(|short| (pystr::slice(&field.before, None, Some(-pystr::len(&short).to::<i64>())).to_owned(), field.after.clone()))
    }

    /// The prefix model, where what its schema reads is there: one that reads the keys with the orthotactic models, or the term
    /// lists, answers only beside them.
    fn usable_prefix_model(&self) -> Option<&VersionedPrefixModel> {
        let model = self.prefix_model.as_deref()?;
        prefix_model_usable(model, self.context_policy.ortho.is_some(), model.needs_terms() && self.prefix_terms().is_some()).then_some(model)
    }

    /// What the prefix model says of the first letters of a word, as typed (`original`) and in the other layout; None where it is not
    /// asked. `groups` are the two layouts, and `evidence` what their lexicons say of the letters, where that is known. `starts`: the
    /// keys may answer by themselves where the word is known to begin with them (`start_prediction`), before the fitted rows are read.
    pub(super) fn predict_prefix(
        &self, original: &str, replacement: &str, groups: [i64; 2], evidence: [Option<PrefixEvidence>; 2], field: Option<&FieldContext>, starts: bool,
    ) -> EngineResult<Option<ContextPrediction>> {
        let upper_after_first = |text: &str| text.chars().skip(1).any(ks_text::ucd::isupper);
        let (Some(model), Some(field)) = (self.usable_prefix_model(), field) else {
            return Ok(None);
        };
        let two_layouts = (groups == [0, 1] || groups == [1, 0]) && self.in_models(0) && self.in_models(1) && self.prefix_indexes.len() > 1;
        if !two_layouts {
            return Ok(None);
        }
        if starts
            && letters_after_a_sign(replacement)
            && word_begins_after(field)
            && let Some(answer) = model.start_prediction(original, groups[0])
        {
            return Ok(Some(answer));
        }
        let fitted = (model.minimum_characters()..=PREFIX_MAX_CHARACTERS).contains(&pystr::len(original)) && pystr::isalpha(replacement) && !upper_after_first(original) && !upper_after_first(replacement);
        if !fitted {
            return Ok(None);
        }
        let terms = if model.needs_terms() { self.prefix_terms() } else { None };
        let sides = [
            PrefixSide { index: &self.prefix_indexes[0], model: &self.models[0] },
            PrefixSide { index: &self.prefix_indexes[1], model: &self.models[1] },
        ];
        let item = PrefixInput { original: original.to_owned(), alternative: replacement.to_owned(), source_group: groups[0], field: field.clone() };
        let readers = PrefixReaders { ortho: self.context_policy.ortho.as_deref(), terms: terms.as_deref(), typed_terms: None };
        Ok(Some(model.predict_with_evidence(&item, [&sides[0], &sides[1]], readers, evidence)?))
    }

    /// The prefix model's verdict on the first letters of a word, at the threshold it was calibrated with for their length.
    /// A return to the layout an early switch left is asked the same question at the same threshold: the 0.90 a return
    /// once had of its own was no threshold the model was sealed with.
    pub fn decide_prefix(&self, baseline: EarlySwitchDecision, field: Option<&FieldContext>) -> EngineResult<(EarlySwitchDecision, f64)> {
        let mode = self.text_setting("detection.context_policy", "assist");
        if !self.flag("detection.context_aware", true) || (mode != "assist" && mode != "shadow") {
            return Ok((baseline, EARLY_SWITCH_CONFIDENCE));
        }
        let length = pystr::len(&baseline.original);
        let groups = [baseline.source_group, baseline.target_group];
        let asked = self.predict_prefix(&baseline.original, &baseline.replacement, groups, [baseline.source_evidence, baseline.target_evidence], field, !self.converted_word_before(baseline.source_group))?;
        let (Some(prediction), Some(field), Some(model)) = (asked, field, self.usable_prefix_model()) else {
            let reason = if self.usable_prefix_model().is_none() { "prefix_model_unavailable" } else { "prefix_input_unsupported" };
            let result = if mode == "assist" { EarlySwitchDecision { should_switch: false, reason: reason.to_owned(), ..baseline } } else { baseline };
            return Ok((result, EARLY_SWITCH_CONFIDENCE));
        };
        let action = prediction.action.as_str();
        let convert = prediction.action == ContextAction::Convert;
        let score = prediction.probability;
        technical_event!(
            self.shared, "prefix_decision", "action": action, "score": logged(score), "threshold": logged(model.threshold_for_length(baseline.source_group, length)),
            "model_version": prediction.model_version, "mode": mode, "baseline_convert": baseline.should_switch,
            "policy_applied": mode == "assist", "decision_source": if mode == "assist" { "prefix_model" } else { "prefix_index" },
            "final_action": if mode == "assist" { action } else if baseline.should_switch { "convert" } else { "wait" },
            "prefix_length": length, "source_group": baseline.source_group,
            "context_source": field.source, "before_characters": pystr::len(&field.before), "after_characters": pystr::len(&field.after),
            "field_role": field.role.as_str(),
        );
        if mode == "shadow" {
            return Ok((baseline, EARLY_SWITCH_CONFIDENCE));
        }
        let reason = prefix_reason(prediction.action);
        Ok((EarlySwitchDecision { should_switch: convert, reason, ..baseline }, score))
    }

    /// The term lists a prefix model of schema four reads: the identifier lexicon, the protected tokens and the term table,
    /// without the tokens whose keys read as a word of the other layout's lexicon; none without the lexicon or the table.
    pub fn prefix_terms(&self) -> Option<Arc<PrefixTerms>> {
        self.prefix_terms
            .get_or_init(|| {
                let models = (self.models.first()?, self.models.get(1)?);
                // A package holds the lists ready, made with its own dictionaries (`ks_context::packaged`).
                if [models.0, models.1].iter().zip(PACKAGED_LOCALES).all(|(model, locale)| model.is_packaged() && model.locale == locale)
                    && let Some(lists) = PrefixTerms::packaged(&self.resource_dir.join("models")).ok()?
                {
                    return Some(Arc::new(lists));
                }
                let tables = self.term_frequency().ok()?;
                let identifiers = self.context_policy.shared_identifiers()?;
                let known = |word: &str, group: i64| if group == 1 { models.1.frequencies.contains(word) } else { models.0.frequencies.contains(word) };
                Some(Arc::new(PrefixTerms::build(identifiers.identifiers.iter(), self.detector.protected_tokens.iter(), tables.term("latin"), tables.term("cyrillic"), known)))
            })
            .clone()
    }

    /// Extend a scheduled early switch with letters typed before release.
    pub fn refresh_early_plan(&mut self, plan: &PlanRef) -> EngineResult<Option<PlanRef>> {
        let strokes = self.strokes.clone();
        let prefix = plan.strokes.len();
        if strokes.len() < prefix || strokes[..prefix] != plan.strokes[..] || self.source_group != plan.source_group {
            return Ok(None);
        }
        let original = text_for_group(&strokes, plan.source_group);
        let replacement = text_for_group(&strokes, plan.target_group);
        let effective_min = self.effective_early_min_length(&self.early_switch_policy());
        if plan.mode == "early"
            && (!self.flag("detection.early_switch", true)
                || strokes.len() < effective_min && !Self::asked_already(plan)
                || !Self::asked_already(plan) && !self.early_prefix_protection(&original, plan.source_group, plan.target_group).is_empty()
                || !(letters_after_a_sign(&replacement) || Self::asked_already(plan)))
        {
            return Ok(None);
        }
        let mut confidence = plan.confidence;
        if plan.mode == "early" && !Self::asked_already(plan) {
            let (field, protection) = self.early_prefix_field(&original, &plan.application);
            if !protection.is_empty() {
                return Ok(None);
            }
            let scheduled = EarlySwitchDecision {
                should_switch: true,
                source_group: plan.source_group,
                target_group: plan.target_group,
                original: original.clone(),
                replacement: replacement.clone(),
                reason: "scheduled_prefix".to_owned(),
                source_evidence: None,
                target_evidence: None,
            };
            // Keys that begin a word of the other layout begin one still with more behind them, unless the model, which reads more from
            // there on, keeps the word: in doubt it is the start that answered.
            let start = self.prefix_model.as_ref().is_some_and(|model| model.start_prediction(&plan.original, plan.source_group).is_some());
            let (decision, decided) = self.decide_prefix(scheduled, Some(&field))?;
            let start_stands = start && decision.reason != prefix_reason(ContextAction::Keep);
            if !(decision.should_switch || start_stands) {
                return Ok(None);
            }
            if decision.should_switch {
                confidence = decided;
            }
        }
        Ok(Some(plan.replaced_with(|refreshed| {
            refreshed.strokes = strokes;
            refreshed.original = original;
            refreshed.replacement = replacement;
            refreshed.confidence = confidence;
        })))
    }

    pub fn log_early_switch(&self, decision: &EarlySwitchDecision, policy: &EarlySwitchPolicy, application: &str, excluded: bool) {
        if !self.shared.technical_logging() {
            return;
        }
        let mut payload = decision.as_dict();
        if excluded {
            payload["replacement"] = json!("<redacted>");
        }
        technical_event!(
            self.shared, "early_switch_evaluation",
            "original": if excluded { "<redacted>" } else { decision.original.as_str() },
            "prefix_length": pystr::len(&decision.original),
            "application": application,
            "application_excluded": excluded,
            "policy": policy.as_dict(),
            "decision": payload,
        );
    }

    pub fn late_stroke_after_early_switch(&self, event: &KeyEvent) -> bool {
        let group = i64::from(event.group);
        let origin = self.late_stroke_origin();
        self.early_switch_at.is_some_and(|switched_at| {
            Some(group) == origin && group != self.source_group && self.monotonic() - switched_at <= LATE_STROKE_GRACE_SECONDS
        })
    }

    /// The layout a late stroke of the current word comes in: the one its early switch left, or after a mid-word return
    /// the one the return left (`early_return_left`).
    pub(crate) fn late_stroke_origin(&self) -> Option<i64> {
        self.early_switch_origin.or(self.early_return_left.filter(|_| self.early_switch_returned))
    }

    /// Schedule the mixed prefix for replacement after all keys are up.
    pub fn convert_late_stroke(&mut self, event: &Stroke) -> Stroke {
        let target_group = self.source_group;
        let delay_ms = self.early_switch_at.map(|switched_at| ms(self.monotonic() - switched_at));
        let converted = key_of(KeyEvent {
            character: event.character_for(target_group.to::<i32>()).to_owned(),
            group: target_group.to::<i32>(),
            ..(**event).clone()
        });
        let dirty_index = self.strokes.len();
        self.late_stroke_dirty_from = Some(self.late_stroke_dirty_from.map_or(dirty_index, |from| from.min(dirty_index)));
        let mut strokes = self.strokes.clone();
        strokes.push(converted.clone());
        let original = format!("{}{}", text_for_group(&self.strokes, target_group), event.character);
        let replacement = text_for_group(&strokes, target_group);
        self.pending = Some(Arc::new(CorrectionPlan {
            mode: "late_stroke",
            ..CorrectionPlan::new(strokes, None, target_group, target_group, original, replacement, EARLY_SWITCH_CONFIDENCE, &self.backend.active_application())
        }));
        self.pending_trigger_keycode = i64::from(event.keycode);
        self.learning_prompt_after = None;
        technical_event!(
            self.shared, "late_stroke_scheduled",
            "source_group": event.group, "target_group": target_group, "delay_ms": delay_ms,
        );
        converted
    }

    /// Rewrites `strokes` into `source_group` when late strokes after an early switch are still shown in `origin` on
    /// screen starting at `dirty_from` (after BackSpace, a Pause, or a boundary whose `commit_word` kept the word).
    pub(crate) fn dirty_late_stroke_plan(
        &self, strokes: Strokes, boundary: Option<Stroke>, source_group: i64, origin: Option<i64>, dirty_from: usize, mode: &'static str, application: &str,
    ) -> PlanRef {
        let split = dirty_from.min(strokes.len());
        let shown_origin = origin.unwrap_or(source_group);
        let mut original = text_for_group(&strokes[..split], source_group);
        original.push_str(&text_for_group(&strokes[split..], shown_origin));
        let replacement = text_for_group(&strokes, source_group);
        Arc::new(CorrectionPlan {
            automatic: true,
            mode,
            ..CorrectionPlan::new(strokes, boundary, source_group, source_group, original, replacement, self.early_switch_confidence, application)
        })
    }

    /// Remember that the engine itself just switched the layout.
    pub fn note_engine_switch(&mut self, group: i64) {
        self.engine_switch_at = Some(self.monotonic());
        self.engine_switch_group = Some(group);
        // The layout the engine chose supersedes the user's earlier manual
        // pick; otherwise that pick would revive when the engine returned to
        // its group minutes later.
        self.manual_layout_group = None;
        self.left_by_program = None;
    }

    /// A layout asked for and not confirmed in time is still the engine's when it arrives.
    ///
    /// The request stays posted. VS Code confirmed one a second after it was asked for, the
    /// correction had been given up by then, and the layout that came was booked as the
    /// user's own pick: it protected the next word from correction.
    pub fn note_unconfirmed_switch(&mut self, error: &ks_backend::BackendError) {
        if let ks_backend::BackendError::LayoutSwitchUnconfirmed { group, .. } = error {
            self.note_engine_switch(i64::from(*group));
        }
    }

    /// The current word must be neither corrected nor switched early.
    pub fn word_protected(&self, source_group: i64) -> bool {
        self.early_switch_undone || (self.flag("detection.respect_manual_layout", true) && self.manual_layout_group == Some(source_group))
    }

    pub fn protection_details(&self) -> Value {
        json!({
            "reason": if self.early_switch_undone { "early_switch_undone" } else { "manual_layout" },
            "group": self.manual_layout_group,
            "source": self.manual_layout_source,
            "observed_ms_ago": self.manual_layout_observed_at.map(|observed_at| ms(self.monotonic() - observed_at)),
        })
    }

    /// Record the completed word of an early switch as one correction.
    ///
    /// `strokes` and `trailing` are the committed word exactly as `commit_word`
    /// recorded it: Pause, undo and Backspace delete `strokes + trailing + boundary`,
    /// so a literal comma left out here leaves one letter of the word on screen.
    pub fn finish_early_switch(&mut self, strokes: Strokes, boundary: Option<Stroke>, application: &str, final_group: i64, trailing: Strokes) {
        let origin = self.early_switch_origin.take();
        let switched_at = self.early_switch_at.take();
        let Some(origin) = origin else {
            return;
        };
        let original = text_for_group(&strokes, origin);
        let replacement = text_for_group(&strokes, final_group);
        // The comma that went with the word goes back with it.
        let mut keys = std::mem::take(&mut self.comma_taken);
        keys.extend(strokes.iter().cloned());
        let closing: String = trailing.iter().chain(boundary.iter().filter(|boundary| !boundary.deferred)).map(|stroke| stroke.character.as_str()).collect();
        if !self.context_policy.stream.text.ends_with(&format!("{}{closing}", text_for_group(&keys, final_group))) {
            keys.clone_from(&strokes);
        }
        let (whole_original, whole_replacement) = (text_for_group(&keys, origin), text_for_group(&keys, final_group));
        let plan = CorrectionPlan {
            mode: "early",
            trailing: trailing.clone(),
            ..CorrectionPlan::new(keys.clone(), boundary.clone(), origin, final_group, whole_original.clone(), whole_replacement.clone(), self.early_switch_confidence, application)
        };
        let plan = Arc::new(plan);
        self.remember_correction(&plan);
        // The person saw the word change when the layout switched under it, not at its boundary.
        let shown_at = switched_at.unwrap_or(self.last_correction_time);
        self.corrected_word = self.corrected_word.take().map(|word| CorrectedWord { shown_at, ..word });
        self.last_committed = Some(Arc::new(CorrectionPlan {
            automatic: false,
            trailing,
            ..CorrectionPlan::new(keys, boundary, final_group, origin, whole_replacement, whole_original, self.early_switch_confidence, application)
        }));
        self.last_committed_stale = false;
        let excluded = self.application_excluded(application);
        technical_event!(
            self.shared, "early_switch_completed",
            "original": if excluded { "<redacted>" } else { original.as_str() },
            "replacement": if excluded { "<redacted>" } else { replacement.as_str() },
            "source_group": origin,
            "target_group": final_group,
            "application": application,
            "application_excluded": excluded,
            "word_length": strokes.len(),
        );
        self.shared.update(Update {
            correction_count: Some(self.shared.correction_count() + 1),
            last_action: Some(format!("{original} → {replacement}")),
            ..Update::default()
        });
        self.record_history(&original, &replacement, application, EARLY_SWITCH_CONFIDENCE);
        for callback in self.shared.correction_callbacks() {
            callback(&plan);
        }
    }

    /// Store a correction the screen already shows; a failed write stops nothing.
    ///
    /// The text was replaced before this runs, so a full or locked disk is reported
    /// and the bookkeeping after it (undo, callbacks, the learning prompt) goes on.
    pub fn record_history(&self, original: &str, replacement: &str, application: &str, confidence: f64) {
        if !self.flag("general.keep_history", true) {
            return;
        }
        if let Err(error) = self.history.append(&ks_config::history::HistoryEntry::create(original, replacement, application, confidence)) {
            technical_event!(self.shared, "history_write_failed", "error": os_error_name(&error));
            self.shared.update(Update { last_error: Some(format!("История не записана: {error}")), ..Update::default() });
        }
    }

    // -- Typo correction (typo_correction.py): one slip in a finished word, undone in the word's own injection --
    /// The corrector while `detection.correct_typos` is on; its lists load once per process, on first use.
    pub fn typo_corrector(&mut self) -> EngineResult<Option<Arc<TypoCorrector>>> {
        if !self.flag("detection.correct_typos", true) {
            return Ok(None);
        }
        if self.typo.is_none() {
            let locales: Vec<&str> = self.models.iter().map(|model| model.locale.as_str()).collect();
            self.typo = Some(TypoCorrector::shared(&self.resource_dir, &locales)?);
        }
        Ok(self.typo.clone())
    }

    /// The word of `base`, kept as typed or converted, spelt as the settings ask: its slip undone (`typo_plan`), and `ё`
    /// put in the word as it then stands (`yo_plan`). None when it is right as it is.
    pub fn spelling_plan(&mut self, base: &PlanRef) -> EngineResult<Option<PlanRef>> {
        let corrected = self.typo_plan(base, &base.strokes)?;
        let dotted = self.yo_plan(corrected.as_ref().unwrap_or(base));
        Ok(dotted.or(corrected))
    }

    /// The word is the user's own (`personal_words`), or a rule of theirs keeps it as it is.
    pub(super) fn kept_as_written(&self, group: i64, word: &str) -> bool {
        self.personal.contains(word) || (self.flag("detection.learning", true) && self.learning.keeps(group, word))
    }

    /// The words the user excluded, as `LanguageDetector::token_key` names them.
    pub(super) fn excluded_words(&self) -> HashSet<String> {
        self.words_setting("exclusions.words").iter().map(|item| LanguageDetector::token_key(item)).collect()
    }

    /// Whether the word of `base` stands at the start of a message or of a sentence, where a capital opens any word; one in
    /// the middle of a sentence is a name's. The observed text says where a sentence begins; with the context off nothing
    /// does.
    fn opens_sentence(&self, base: &PlanRef) -> bool {
        let observed = self.flag("detection.context_aware", true) && self.text_setting("detection.context_policy", "assist") != "off";
        let mut before_word = self.context_policy.stream.before_word(&base.original);
        if before_word.is_empty()
            && let Some(result) = self.context_result.as_ref().filter(|result| result.decision.original == base.original)
            && let Some(field) = &result.field
        {
            // Nothing is remembered after a click, in another window and after a long pause: the line the field shows
            // before the word says then whether a sentence goes on.
            field.before.rsplit(['\n', '\r']).next().unwrap_or_default().clone_into(&mut before_word);
        }
        let before = pystr::rstrip(&before_word);
        observed && (before.is_empty() || before.chars().next_back().is_some_and(|last| SENTENCE_END_SIGNS.contains(last)))
    }

    /// `base` with the slip in its word undone, or None.
    ///
    /// `base` is the word's final plan: kept as typed (both layouts the same) or converted, and the reading of `keys`,
    /// the keys typed, in its target layout is the word judged. The plan keeps the layouts of `base`, so a word typed
    /// in the wrong layout and misspelt (`yhjvfkmyj`) is `нормально` after one injection, not two. A capital opens
    /// the word only at the start of a message or a sentence: one in the middle of a sentence is a name. A word whose
    /// correction the user took back (`schedule_undo`) is left as typed from then on.
    pub fn typo_plan(&mut self, base: &PlanRef, keys: &[Stroke]) -> EngineResult<Option<PlanRef>> {
        let corrector = self.typo_corrector()?;
        let group = base.target_group;
        let Some(corrector) = corrector else {
            return Ok(None);
        };
        // A third layout has no language model, so no word of it can be judged.
        if !self.in_models(group) {
            return Ok(None);
        }
        if self.model(group).locale == TYPO_ENGLISH_LOCALE && !self.flag("detection.correct_typos_english", false) {
            // English slips are corrected only on request (constants.typo.TYPO_ENGLISH_LOCALE).
            return Ok(None);
        }
        let word = text_for_group(keys, group);
        self.personal_pending = String::new();
        if self.typo_erased.is_some() {
            // The user erased into the typo correction made here and types the word themselves: correcting it again
            // put the same wrong word back each time (`мржно`), or changed a letter the user had not touched (`можнг`).
            technical_event!(
                self.shared, "typo_correction_declined", "reason": "erased_correction", "letters": pystr::len(&word),
                "source_group": base.source_group, "target_group": group,
            );
            return Ok(None);
        }
        if self.kept_as_written(group, &word) {
            return Ok(None);
        }
        let readings: Vec<(String, String)> = self
            .other_groups(group)
            .into_iter()
            .map(|other| (self.model(other).locale.clone(), text_for_group(keys, other)))
            .collect();
        let reading_refs: Vec<(&str, &str)> = readings.iter().map(|(locale, text)| (locale.as_str(), text.as_str())).collect();
        let excluded = self.excluded_words();
        let lexicons: Vec<&ks_lang::WordTable> = self.models.iter().map(|model| &*model.frequencies).collect();
        let terms = self.term_frequency()?;
        let identifiers = self.context_policy.shared_identifiers();
        let protected = self.detector.protected_tokens.clone();
        let capital_allowed = self.opens_sentence(base);
        let locale = self.model(group).locale.clone();
        let section = written_section(&locale);
        let written = |form: &str| section.map_or(0, |section| terms.term(section).count(form));
        let mut judgement = corrector.judge(
            &word, &locale, &reading_refs, capital_allowed,
            &|text| known_elsewhere(text, &lexicons, &terms, identifiers, &protected, &|lower| excluded.contains(lower)),
            &written,
        );
        if judgement.reason == Reason::Shape && locale == TYPO_RUSSIAN_LOCALE {
            let russian_lexicon = &*self.model(group).frequencies;
            let synthetic = russian_lexicon
                .max_value()
                .unwrap_or(0)
                .div_euclid(SYNTHETIC_FREQUENCY_DIVISOR)
                .max(SYNTHETIC_FREQUENCY_FLOOR);
            let in_base_russian = |form: &str| {
                let plain: String = form.chars().map(|c| if c == 'ё' { 'е' } else { c }).collect();
                let spellings = [LanguageModel::normalize(form), LanguageModel::normalize(&plain)];
                spellings.iter().any(|spelling| russian_lexicon.get(spelling).is_some_and(|freq| freq != synthetic))
            };
            let known_short_core = |text: &str| {
                let lower = pystr::casefold(text);
                in_base_russian(text) || excluded.contains(&lower)
            };
            let other_reading_known = |reading: &str| {
                let lower = pystr::casefold(reading);
                terms.term("english").count(&lower) > 0
                    || terms.term("latin").count(&lower) >= TYPO_SHORT_OTHER_LATIN_MIN_COUNT
                    || identifiers.is_some_and(|lexicon| lexicon.contains(reading))
                    || protected.contains(&lower)
                    || excluded.contains(&lower)
            };
            if let Some(short) = corrector.judge_short_russian(
                &word, &locale, &reading_refs, capital_allowed,
                &known_short_core,
                &in_base_russian,
                &other_reading_known,
                &written,
            ) {
                judgement = short;
            }
        }
        drop(lexicons);
        let reason_name = judgement.reason.as_str();
        if matches!(reason_name, "no_candidate" | "rare" | "ambiguous" | "unwritten" | "contested" | "corrected") {
            // No list knows the word: left as typed, it counts towards the user's own (personal_word_settled).
            self.personal_pending.clone_from(&word);
        }
        let Some(choice) = judgement.choice.as_ref() else {
            return Ok(None);
        };
        let mut reason = reason_name;
        let typed: Vec<KeyEvent> = keys.iter().map(|key| (**key).clone()).collect();
        let mut strokes = if reason == "corrected" { corrected_keys(&typed, group.to::<i32>(), choice, &self.typo_keys) } else { None };
        if reason == "corrected" && strokes.is_none() {
            reason = "no_key";
        } else if strokes.as_ref().is_some_and(|strokes| strokes.len() != keys.len()) && !self.backend.erases_any_length() {
            // This backend erases as many characters as it types: a letter left out or typed in excess stays.
            strokes = None;
            reason = "backend_erases_typed_length";
        }
        // Lengths, the slip and orders of magnitude only: the words are the user's text.
        let letters = pystr::len(&word);
        let operation = choice.edit.operation.as_str();
        let count_order = judgement.count_order();
        // The written list's count as an order of magnitude and its margin: numbers, never the words.
        let written_order = judgement.written.map(|written| if written.count == 0 { -1 } else { written.count.to::<f64>().log10().floor().to::<i64>() });
        let written_margin = judgement.written.and_then(|written| written.margin.is_finite().then(|| logged(written.margin)).flatten());
        let Some(strokes) = strokes else {
            technical_event!(
                self.shared, "typo_correction_declined", "reason": reason, "letters": letters, "operation": operation,
                "candidates": judgement.candidates, "count_order": count_order, "written_order": written_order, "written_margin": written_margin,
                "source_group": base.source_group, "target_group": group,
            );
            return Ok(None);
        };
        self.personal_pending = String::new();
        technical_event!(
            self.shared, "typo_correction_planned", "position": choice.edit.position,
            "margin": if choice.margin.is_finite() { logged(choice.margin) } else { None },
            "letters": letters, "operation": operation, "candidates": judgement.candidates, "count_order": count_order,
            "written_order": written_order, "written_margin": written_margin,
            "source_group": base.source_group, "target_group": group,
        );
        let converted = base.source_group != group;
        let margin = choice.margin;
        let replacement = choice.word.clone();
        let keys = keys.to_vec();
        Ok(Some(base.replaced_with(|plan| {
            plan.strokes = strokes.into_iter().map(Arc::new).collect();
            plan.replaced_strokes = keys;
            plan.replacement = replacement;
            plan.mode = "typo";
            plan.revisit = None;
            plan.automatic = true;
            if !converted {
                plan.confidence = 1.0 / (1.0 + (-margin).exp());
            }
        })))
    }

    /// `base` with `ё` in its word, where the word is written with `ё` alone (`еще` is `ещё`), or None.
    ///
    /// `base` is the word's final plan, a typo correction among them: the word judged is the one it leaves on screen. The
    /// word is left on the terms of a typo correction: one the user erased the correction of or took back, one of their own
    /// or excluded, and one with a capital in the middle of a sentence. The plan of a typo stays one of a typo. The list of
    /// such words is read once per process, for the first word judged; where it cannot be read, every word stays as typed.
    fn yo_plan(&mut self, base: &PlanRef) -> Option<PlanRef> {
        let group = base.target_group;
        if !self.flag(DETECTION_RESTORE_YO.path(), false)
            || !self.in_models(group)
            || self.model(group).locale != TYPO_RUSSIAN_LOCALE
            || self.typo_erased.is_some()
        {
            return None;
        }
        let word = text_for_group(&base.strokes, group);
        let dotted = match YoTable::shared(&self.resource_dir) {
            Ok(table) => table.dotted(&word)?,
            Err(error) => {
                technical_event!(self.shared, "yo_correction_declined", "reason": "no_list", "error": error.name);
                self.shared.update(Update { last_error: Some(format!("Список слов с ё не прочитан: {error}")), ..Update::default() });
                return None;
            }
        };
        if self.kept_as_written(group, &word)
            || self.excluded_words().contains(&pystr::casefold(&word))
            || (word.starts_with(char::is_uppercase) && !self.opens_sentence(base))
        {
            return None;
        }
        let letters = pystr::len(&word);
        let typed_group = base.strokes[0].group;
        let keys = base.strokes.iter().zip(dotted.chars().zip(word.chars())).map(|(stroke, (letter, typed))| {
            if letter == typed { Some(stroke.clone()) } else { self.letter_key(group.to::<i32>(), letter, typed_group).map(key_of) }
        });
        // The word is typed again whole. With a key that cannot be, the correction would be given up as it is made, and
        // the text observed before the word forgotten with it (`execute_correction`).
        let keys = keys.collect::<Option<Strokes>>().filter(|keys| keys.iter().all(|key| Self::safe_text_stroke(key) && self.backend.types_again(key)));
        let Some(strokes) = keys else {
            technical_event!(
                self.shared, "yo_correction_declined", "reason": "no_key", "letters": letters, "source_group": base.source_group, "target_group": group,
            );
            return None;
        };
        self.personal_pending = String::new();
        technical_event!(self.shared, "yo_correction_planned", "letters": letters, "source_group": base.source_group, "target_group": group);
        Some(base.replaced_with(|plan| {
            let typed = std::mem::replace(&mut plan.strokes, strokes);
            plan.replacement = dotted;
            plan.revisit = None;
            if !plan.respells() {
                plan.replaced_strokes = typed;
                plan.mode = YO_PLAN_MODE;
                if base.source_group == group {
                    plan.confidence = UNSCORED_CORRECTION_CONFIDENCE;
                }
            }
        }))
    }

    /// The key that types `letter` in `group`, as if typed in `typed_group` like its word's keys: the last one pressed for
    /// it, or the one the backend names when none was in this session, which is kept with those from then on.
    fn letter_key(&mut self, group: i32, letter: char, typed_group: i32) -> Option<KeyEvent> {
        if self.typo_keys.key(group, letter, typed_group).is_none() {
            self.typo_keys.observe(&self.backend.letter_key(group, letter)?);
        }
        self.typo_keys.key(group, letter, typed_group)
    }

    /// Undo a space typed one letter too early (`ест ьвремя` -> `есть время`) or too late (`естьв ремя` -> `есть время`).
    ///
    /// Reuses the exact physical keystrokes of both words and the space between them, preserving total length and key state.
    pub fn shifted_space_plan(
        &mut self, kept: &[Arc<KeptWord>], keys: &[Stroke], boundary: &Stroke, source_group: i64, application: &str,
    ) -> EngineResult<Option<PlanRef>> {
        let Some(previous) = kept.last() else {
            return Ok(None);
        };
        let Some(corrector) = self.typo_corrector()? else {
            return Ok(None);
        };
        if self.model(source_group).locale != TYPO_RUSSIAN_LOCALE || self.typo_erased.is_some() {
            return Ok(None);
        }
        let Some(prev_space) = previous.plan.boundary.as_ref().filter(|space| space.character == " " && !space.deferred) else {
            return Ok(None);
        };
        if !previous.plan.trailing.is_empty()
            || previous.plan.source_group != source_group
            || previous.plan.application != application
            || previous.window != self.focus_or_zero()
            || self.monotonic() > previous.deadline
            || previous.plan.strokes.iter().chain(keys).any(|stroke| i64::from(stroke.group) != source_group)
        {
            return Ok(None);
        }
        let first = &previous.plan.original;
        let second = text_for_group(keys, source_group);
        let original = format!("{first} {second}");
        let closing = (!boundary.deferred).then(|| boundary.clone());
        let suffix = closing.as_ref().map_or("", |stroke| stroke.character.as_str());
        if !self.context_policy.stream.text.ends_with(&format!("{original}{suffix}"))
            || self.personal.contains(&original)
            || (self.flag("detection.learning", true) && (self.learning.keeps(source_group, first) || self.learning.keeps(source_group, &second)))
        {
            return Ok(None);
        }
        let excluded = self.excluded_words();
        let lexicons: Vec<&ks_lang::WordTable> = self.models.iter().map(|model| &*model.frequencies).collect();
        let terms = self.term_frequency()?;
        let identifiers = self.context_policy.shared_identifiers();
        let protected = self.detector.protected_tokens.clone();
        let other_groups = self.other_groups(source_group);
        let word_known = |text: &str, strokes: &[Stroke]| {
            known_elsewhere(text, &lexicons, &terms, identifiers, &protected, &|lower| excluded.contains(lower))
                || other_groups.iter().any(|&other| {
                    let reading = text_for_group(strokes, other);
                    corrector.lexicon(&self.model(other).locale).is_some_and(|lex| lex.occurs(&pystr::casefold(&reading)))
                        || known_elsewhere(&reading, &lexicons, &terms, identifiers, &protected, &|lower| excluded.contains(lower))
                })
        };
        let first_known = word_known(first, &previous.plan.strokes);
        let second_known = word_known(&second, keys);
        let russian_lexicon = &*self.model(source_group).frequencies;
        let in_russian_lexicon = |form: &str| {
            let plain: String = form.chars().map(|c| if c == 'ё' { 'е' } else { c }).collect();
            russian_lexicon.contains(form) || russian_lexicon.contains(&plain)
        };
        let section = written_section(TYPO_RUSSIAN_LOCALE);
        let choice = corrector.judge_shifted_space(
            first, &second, TYPO_RUSSIAN_LOCALE, first_known, second_known, &in_russian_lexicon,
            &|form| section.map_or(0, |section| terms.term(section).count(form)),
        );
        drop(lexicons);
        let Some(choice) = choice else {
            return Ok(None);
        };
        let prev_strokes = &previous.plan.strokes;
        let mut replaced_strokes = Vec::with_capacity(prev_strokes.len() + 1 + keys.len());
        replaced_strokes.extend(prev_strokes.iter().cloned());
        replaced_strokes.push(prev_space.clone());
        replaced_strokes.extend(keys.iter().cloned());
        let mut new_strokes = Vec::with_capacity(replaced_strokes.len());
        match choice.direction {
            ShiftDirection::Right => {
                new_strokes.extend(prev_strokes.iter().cloned());
                new_strokes.push(keys[0].clone());
                new_strokes.push(prev_space.clone());
                new_strokes.extend(keys[1..].iter().cloned());
            }
            ShiftDirection::Left => {
                let split = prev_strokes.len() - 1;
                new_strokes.extend(prev_strokes[..split].iter().cloned());
                new_strokes.push(prev_space.clone());
                new_strokes.push(prev_strokes[split].clone());
                new_strokes.extend(keys.iter().cloned());
            }
        }
        let replacement = format!("{} {}", choice.first, choice.second);
        self.personal_pending = String::new();
        technical_event!(
            self.shared, "typo_correction_planned",
            "operation": choice.direction.as_str(),
            "letters": pystr::len(&original),
            "source_group": source_group,
            "target_group": source_group,
        );
        Ok(Some(Arc::new(CorrectionPlan {
            mode: TYPO_PLAN_MODE,
            context_field: self.context_field_id(),
            replaced_strokes,
            ..CorrectionPlan::new(new_strokes, closing, source_group, source_group, original, replacement, UNSCORED_CORRECTION_CONFIDENCE, application)
        })))
    }

    /// A word was committed where the user erased into a typo correction (`typo_erased`): the place is theirs no more, and
    /// the word is their own from now on if it is the word as they typed it before the correction, read in any layout (a
    /// word converted and misspelt, `yhjvfkmyj`, may be typed again in either). Wherever the commit goes, it comes here.
    pub fn settle_erased_typo(&mut self, keys: &[Stroke]) {
        let Some(typed) = self.typo_erased.take() else {
            return;
        };
        let wanted = pystr::casefold(&typed);
        if (0..self.models.len()).any(|group| pystr::casefold(&text_for_group(keys, group.to::<i64>())) == wanted) {
            self.personal.add(&typed);
            technical_event!(self.shared, "personal_word_added", "reason": "typed_again_after_erasing", "letters": pystr::len(&typed));
        }
    }

    /// The word judged at its boundary (`typo_plan`) was left as typed, or the user went back to it.
    ///
    /// Typing on into the next word, or Enter or Tab delivered after it, leaves it; Backspace into it, Pause, undo, a
    /// click or the caret moved away go back to it, or may.
    pub fn personal_word_settled(&mut self, kept: bool) {
        let word = std::mem::take(&mut self.personal_pending);
        if !word.is_empty() && kept && self.personal.keep(&word) {
            technical_event!(self.shared, "personal_word_added", "reason": "left_as_typed", "letters": pystr::len(&word));
        }
    }

    /// Whether the last correction is a typo correction, or `ё` put in a word, that undo can still take back
    /// (`schedule_undo`).
    pub fn typo_correction_reversible(&self) -> bool {
        let (Some(previous), Some(committed)) = (&self.last_correction, &self.last_committed) else {
            return false;
        };
        previous.respells()
            && self.strokes.is_empty()
            && self.symbol_strokes.is_empty()
            && !self.last_committed_stale
            && committed.strokes == previous.strokes
            && committed.trailing == previous.trailing
            && committed.boundary == previous.boundary
            && self.monotonic() - self.last_correction_time <= UNDO_AVAILABLE_WINDOW_SECONDS
    }
}

/// Whether a prefix model answers with what the engine has: a schema that reads the orthotactic models or the term lists
/// answers only beside them.
fn prefix_model_usable(model: &VersionedPrefixModel, ortho: bool, terms: bool) -> bool {
    (!model.needs_ortho() || ortho) && (!model.needs_terms() || terms)
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn a_failure_of_the_system_keeps_its_python_name() {
        for (kind, name) in [
            (ErrorKind::PermissionDenied, "PermissionError"),
            (ErrorKind::NotFound, "FileNotFoundError"),
            (ErrorKind::AlreadyExists, "FileExistsError"),
            (ErrorKind::IsADirectory, "IsADirectoryError"),
            (ErrorKind::TimedOut, "OSError"),
        ] {
            assert_eq!(os_error_name(&Error::from(kind)), name);
        }
    }

    #[test]
    fn a_kept_field_is_the_one_a_read_at_more_letters_would_give() {
        let mut field = FieldContext::new("app", "1");
        field.before = "abcdef".to_owned();
        let kept = |full| EarlyField { first: Arc::new(KeyEvent::default()), field: field.clone(), letters: 4, full };
        // Text before the word that filled what a read keeps loses a character at its start for every letter typed since.
        assert_eq!(kept(true).at(6).map(|field| field.before).as_deref(), Some("cdef"));
        assert_eq!(kept(true).at(4).map(|field| field.before).as_deref(), Some("abcdef"));
        // Shorter text stays whole.
        assert_eq!(kept(false).at(6).map(|field| field.before).as_deref(), Some("abcdef"));
        // A word shorter than at the read would show text that was not kept: it is read again.
        assert!(kept(true).at(3).is_none());
    }

    /// A model of a schema whose only weight is the bias.
    fn model(feature_version: i64) -> VersionedPrefixModel {
        let weights = ks_context::flat_table::WeightTable::from_entries(vec![("bias", [0.0, 1.0, 0.0, 0.0])]);
        let model = ks_context::prefix_model::PrefixModel { weights, version: format!("prefix-v{feature_version}-000000000000"), conversion_threshold: 0.99 };
        VersionedPrefixModel { model, feature_version, thresholds: None, lexicon: None, minimum_characters: None, length_thresholds: None }
    }

    #[test]
    fn a_prefix_model_answers_only_beside_what_its_schema_reads() {
        assert!(prefix_model_usable(&model(2), false, false));
        assert!(!prefix_model_usable(&model(3), false, true) && prefix_model_usable(&model(3), true, false));
        assert!(!prefix_model_usable(&model(4), true, false) && !prefix_model_usable(&model(4), false, true) && prefix_model_usable(&model(4), true, true));
        assert!(!prefix_model_usable(&model(5), true, false) && !prefix_model_usable(&model(5), false, true) && prefix_model_usable(&model(5), true, true));
    }
}
