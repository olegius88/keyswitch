//! The parts of a word joined by a hyphen, decided while the word is typed.
//!
//! `qr-реализации` typed in the Russian layout stayed `йк-реализации` until the space after it: the hyphen joined the parts into
//! one token, and a token was decided at its end. Whoever sees wrong letters stops to erase them and never comes to that space.
//! So each part is a word of its own as soon as its letters tell enough:
//!
//! - the part before the hyphen is asked about at the hyphen, and an English one is put right there;
//! - that part tells the layout after the hyphen: a Russian word follows `html` and a hyphen, an English one `wi`
//!   (`ks_lang::hyphen_parts`), and the two are as common in open messages of developers;
//! - the part after the hyphen is asked about from its first letters, as a word is, where the model is sure of the part before.
//!
//! Where the model is not sure of the part before the hyphen, the token is decided at its end, as it was.

use super::logging::technical_event;
use super::*;
use crate::constants::{ARROW_POINT, ENDED_NAME_MIN_LETTERS, HEAD_KEPT_ACTION, HEAD_LAYOUT_NAMES, KEPT_SIGNS_PLAN_MODE, LISTED_PART_REASON, PART_HYPHENS, UNLISTED_PART_MIN_LETTERS};
use ks_lang::detector::DetectionDecision;
use ks_lang::hyphen_parts::{HyphenParts, Part};
use ks_lang::intent_model::CorrectionTrigger;

impl EngineCore {
    /// Whether `strokes` are letters alone, in the layout they were typed in and as read in `target`.
    fn letters_in_both(strokes: &[Stroke], target: i64) -> bool {
        strokes.iter().all(|stroke| pystr::isalpha(&stroke.character) || Self::is_layout_letter(stroke))
            && pystr::isalpha(&text_for_group(strokes, target))
    }

    /// Whether a part of the word in progress may be decided before the word ends: what an early switch asks for, and the contextual
    /// model beside it.
    fn parts_decided_early(&self) -> bool {
        self.flag("enabled", true)
            && self.flag("detection.early_switch", true)
            && self.flag("detection.correct_on_punctuation", true)
            && self.flag("detection.context_aware", true)
            && self.context_assists()
            && self.context_policy.model.is_some()
            && !self.word_protected(self.source_group)
            && !self.caret_unknown()
            && !self.insertion.as_ref().is_some_and(InsertionPoint::inside_word)
            && !self.application_excluded(&self.backend.active_application())
    }

    /// The hyphen `joiner` typed after the part in progress: an English part typed in the Russian layout ends at it. True when the
    /// word went on without it: the part was ended, and the next letter begins the part after.
    pub(super) fn part_ends_at(&mut self, joiner: &Stroke) -> EngineResult<bool> {
        if !PART_HYPHENS.contains(&joiner.character.as_str()) {
            return Ok(false);
        }
        self.head_kept = None;
        let source = self.source_group;
        let Some(&other) = self.other_groups(source).first() else { return Ok(false) };
        if !Self::letters_in_both(&self.strokes, other) || !self.parts_decided_early() {
            return Ok(false);
        }
        let switched = self.early_switch_origin.is_some_and(|origin| origin == other);
        let names = [self.layout_name(if switched { other } else { source }), self.layout_name(if switched { source } else { other })];
        let head = self.strokes.clone();
        let english = text_for_group(&head, if switched { source } else { other });
        // After two English parts a third is one nearly always (`webpack-dev-server`), and after a name the list does not hold as
        // often as not: there the layout stays the English one, and the letters after the hyphen tell.
        let english_follows = self.listed(&english, Part::EnglishFollows) || !self.listed(&english, Part::EnglishBefore) || Self::follows_english_part(&self.context_policy.stream.before_word(&text_for_group(&head, source)));
        if switched {
            // Its first letters put the part into the English layout while it was typed; a Russian one goes on as it is.
            if names != HEAD_LAYOUT_NAMES {
                return Ok(false);
            }
            self.part_listed = self.listed(&english, Part::EnglishBefore);
            if !english_follows {
                return self.end_part(joiner, source, other);
            }
            if self.part_listed || !self.part_goes_back(&head, joiner, source, other)? {
                self.head_kept = head.first().cloned();
            }
            return Ok(false);
        }
        let text = text_for_group(&head, source);
        if self.part_kept_by_user(&head, source) {
            return Ok(false);
        }
        self.part_listed = names == HEAD_LAYOUT_NAMES && self.listed(&english, Part::EnglishBefore);
        // A word that waits for this one is asked with the whole of it.
        if self.context_waiting.is_none() && self.program_left_english(source) && self.listed(&text, Part::EnglishBefore) {
            // Typed in the English layout the program left on after the word before (`Qt Creator-е`): nobody chose it for this one.
            self.part_listed = true;
            if self.listed(&text, Part::EnglishFollows) {
                self.head_kept = head.first().cloned();
                return Ok(false);
            }
            return self.end_part(joiner, source, other);
        }
        let (action, converts) = if self.part_listed {
            ("", true)
        } else if head.len() < JOINED_PART_MIN_LETTERS || self.joined_head_guarded(&if names == HEAD_LAYOUT_NAMES { pystr::casefold(&text) } else { text }, source) {
            return Ok(false);
        } else {
            self.ask_head(&head, joiner, source, other)?
        };
        // Of two letters the list does not hold too little is known at the hyphen (`ин-т`, `аи-бот`): the end of the token decides them.
        if converts && !self.part_listed && names == HEAD_LAYOUT_NAMES && head.len() < UNLISTED_PART_MIN_LETTERS {
            return Ok(false);
        }
        if converts && names == HEAD_LAYOUT_NAMES {
            if english_follows {
                self.switch_at_joiner(joiner, source, other);
                return Ok(true);
            }
            return self.end_part(joiner, other, source);
        }
        if action == HEAD_KEPT_ACTION || names == HEAD_LAYOUT_NAMES {
            self.head_kept = head.first().cloned();
        }
        Ok(false)
    }

    /// Whether the part its first letters put into the English layout (`source`) goes back to the Russian one (`origin`) at the hyphen,
    /// asked as a word is at its end: then the token goes on whole, and its end decides it.
    fn part_goes_back(&mut self, head: &[Stroke], joiner: &Stroke, source: i64, origin: i64) -> EngineResult<bool> {
        let application = self.backend.active_application();
        let answers = (self.context_result.clone(), self.last_baseline.clone(), self.paused_conversion.clone());
        let shown = self.decide_word(&text_for_group(head, source), &vec![(origin, text_for_group(head, origin))], source, &application, CorrectionTrigger::Punctuation, WordOptions {
            boundary_text: joiner.character.clone(),
            following: Some(vec![(origin, joiner.character_for(origin.to::<i32>()).to_owned())]),
            ..WordOptions::default()
        })?;
        let settled = self.settle_early_switch(shown, head, [source, origin], &application, CorrectionTrigger::Punctuation, Some(joiner), true)?;
        (self.context_result, self.last_baseline, self.paused_conversion) = answers;
        Ok(settled.should_convert)
    }

    /// What the model says of the part before a hyphen, as a word that ends there: its action, and whether the part converts.
    fn ask_head(&mut self, head: &[Stroke], joiner: &Stroke, source: i64, target: i64) -> EngineResult<(&'static str, bool)> {
        let application = self.backend.active_application();
        let (result, baseline) = (self.context_result.clone(), self.last_baseline.clone());
        let decision = self.decide_word(&text_for_group(head, source), &vec![(target, text_for_group(head, target))], source, &application, CorrectionTrigger::Punctuation, WordOptions {
            boundary_text: joiner.character.clone(),
            following: Some(vec![(target, joiner.character_for(target.to::<i32>()).to_owned())]),
            ..WordOptions::default()
        })?;
        let action = self.context_result.as_ref().and_then(|asked| asked.prediction.as_ref()).map_or("", |prediction| prediction.action.as_str());
        (self.context_result, self.last_baseline) = (result, baseline);
        technical_event!(self.shared, "head_asked_at_hyphen", "head_characters": head.len(), "source_group": source, "action": action, "converted": decision.should_convert);
        Ok((action, decision.should_convert))
    }

    /// Whether the user keeps the part typed in `group` as it is: a rule of theirs or an excluded word.
    fn part_kept_by_user(&self, strokes: &[Stroke], group: i64) -> bool {
        let typed = text_for_group(strokes, group);
        self.flag("detection.learning", true) && self.learning.keeps(group, &typed) || self.excluded_words().contains(&LanguageDetector::token_key(&typed))
    }

    /// Whether the list of parts tells `known` of `part`. Without the list nothing is known: the model alone answers.
    pub(super) fn listed(&self, part: &str, known: Part) -> bool {
        HyphenParts::shared(&self.resource_dir).is_ok_and(|parts| parts.tells(part, known))
    }

    /// Whether an early switch planned for `plan` needs no answer of the prefix model for the letters typed since: it covers the part
    /// before a hyphen, or the point of an arrow.
    pub(super) fn asked_already(plan: &CorrectionPlan) -> bool {
        plan.replacement.starts_with(ARROW_POINT) || plan.strokes.iter().any(|stroke| Self::joins_parts(stroke))
    }

    /// `decided`, the answer for a word at its end, with what the list knows of it: the part before a hyphen that is being ended is an
    /// English one (`end_part` is for those the list names alone), and a part after an English one and a hyphen is of the language the
    /// list names it in.
    fn settle_listed_part(&self, decided: DetectionDecision, strokes: &[Stroke], source: i64, other: i64) -> DetectionDecision {
        let (typed, read) = (text_for_group(strokes, source), text_for_group(strokes, other));
        let english = self.layout_name(source) == HEAD_LAYOUT_NAMES[1];
        // The part before the hyphen was settled there (`ru-` of `ru-RU`): the end of the token asks about the part after it alone.
        let head_settled = || english && self.part_listed && self.head_was_kept(strokes);
        let [stays, goes] = if self.part_ending {
            [english, !english]
        } else if head_settled() {
            [true, false]
        } else if !self.context_assists() || !Self::follows_english_part(&self.context_policy.stream.before_word(&typed)) {
            [false; 2]
        } else if english {
            [self.listed(&typed, Part::EnglishAfter) || typed == ARROW_POINT, self.listed(&read, Part::RussianAfter)]
        } else {
            [self.listed(&typed, Part::RussianAfter), self.listed(&read, Part::EnglishAfter) || read == ARROW_POINT]
        };
        if !(stays || goes) || decided.should_convert == goes {
            return decided;
        }
        DetectionDecision { should_convert: goes, target_group: if goes { other } else { source }, replacement: if goes { read } else { typed }, confidence: UNSCORED_CORRECTION_CONFIDENCE, reason: LISTED_PART_REASON.to_owned(), ..decided }
    }

    /// `decided` with what is known of a part of a joined word at its end: what the list says (`settle_listed_part`), or the answer
    /// for the part together with the one ended before it.
    pub(super) fn settle_part_after(
        &mut self, decided: DetectionDecision, strokes: &[Stroke], source: i64, application: &str, trigger: CorrectionTrigger, boundary: Option<&Stroke>,
    ) -> EngineResult<DetectionDecision> {
        let other = self.other_groups(source).first().copied().unwrap_or(source);
        // The answer has read the field by now: one that holds a password makes the program an excluded one.
        if self.application_excluded(application) || self.part_kept_by_user(strokes, source) {
            return Ok(decided);
        }
        let decided = self.settle_listed_part(decided, strokes, source, other);
        if self.part_ending || decided.should_convert || self.ended_part.is_empty() {
            return Ok(decided);
        }
        self.ask_with_part_before(decided, strokes, [source, other], application, trigger, boundary)
    }

    /// A part typed in the Russian layout after one ended at a hyphen that is no Russian word and none of the list, and an English word
    /// by its keys (one in capitals is no Russian word by its letters alone: `ВО` is `DJ`): the model is asked about the two as one
    /// token, as it was before parts were ended (`кувшы-цы` is `redis-ws`), and the part goes where the token does.
    fn ask_with_part_before(
        &mut self, decided: DetectionDecision, strokes: &[Stroke], [source, other]: [i64; 2], application: &str, trigger: CorrectionTrigger, boundary: Option<&Stroke>,
    ) -> EngineResult<DetectionDecision> {
        let (typed, shown) = (text_for_group(strokes, source), text_for_group(&self.ended_part, other));
        let field = self.context_result.as_ref().and_then(|asked| asked.field.clone());
        if self.layout_name(source) != HEAD_LAYOUT_NAMES[0]
            || !Self::letters_in_both(strokes, other)
            || !self.context_policy.stream.before_word(&typed).ends_with(&shown)
            || self.listed(&typed, Part::RussianAfter)
            || !(strokes.len() >= JOINED_PART_MIN_LETTERS && pystr::isupper(&typed)) && self.word_of_its_language(source, &typed)?
            || !self.word_of_its_language(other, &text_for_group(strokes, other))?
        {
            return Ok(decided);
        }
        let token: Strokes = self.ended_part.iter().chain(strokes).cloned().collect();
        let answers = (self.context_result.clone(), self.last_baseline.clone());
        let before = field.as_ref().map(|field| field_with(field, field.before.strip_suffix(&shown).unwrap_or_default().to_owned(), String::new()));
        let options = WordOptions { boundary_text: boundary.map_or_else(String::new, |boundary| boundary.character.clone()), field_override: before, ..WordOptions::default() };
        let whole = self.decide_word(&text_for_group(&token, source), &vec![(other, text_for_group(&token, other))], source, application, trigger, options)?;
        (self.context_result, self.last_baseline) = answers;
        technical_event!(self.shared, "part_asked_with_the_one_before", "characters": token.len(), "converted": whole.should_convert);
        if !whole.should_convert {
            return Ok(decided);
        }
        Ok(DetectionDecision { should_convert: true, target_group: other, replacement: text_for_group(strokes, other), confidence: whole.confidence, reason: whole.reason, ..decided })
    }

    /// Whether a word typed after `before` is the part after an English one and a hyphen.
    fn follows_english_part(before: &str) -> bool {
        let part = before.strip_suffix(|last: char| PART_HYPHENS.iter().any(|hyphen| hyphen.starts_with(last)));
        part.and_then(|part| part.chars().next_back()).is_some_and(|last| last.is_ascii_alphabetic())
    }

    /// The Russian part after the last hyphen of a token typed in the English layout, where the list names it (`callback-jd` is
    /// `callback-ов`): where it begins, and the decision to convert it.
    ///
    /// A single letter (`xl-s`) is taken so only where the program put the part before it into the English layout: whoever chose that
    /// layout types a letter of it.
    pub(super) fn listed_part_after(&self, strokes: &[Stroke], source: i64) -> Option<(usize, DetectionDecision)> {
        let &russian = self.other_groups(source).first().filter(|_| self.layout_name(source) == HEAD_LAYOUT_NAMES[1] && self.context_assists())?;
        let split = strokes.iter().rposition(|stroke| PART_HYPHENS.contains(&stroke.character.as_str()))? + 1;
        let (typed, read) = (text_for_group(&strokes[split..], source), text_for_group(&strokes[split..], russian));
        if self.part_kept_by_user(&strokes[split..], source) {
            return None;
        }
        let start = strokes[..split - 1].iter().rposition(|stroke| Self::joins_parts(stroke)).map_or(0, |place| place + 1);
        // Two letters after a name the list does not hold are enough where the name's own letters put it into the English layout and
        // the model kept it there at the hyphen (`foo-jv`), and one after such a name of some length (`topic-b`). Where the program
        // left that layout on after the word before, the keys may be a Russian word's (`bp-pf` is `из-за`), and only a part the list
        // holds tells.
        let (switched, left) = (self.early_switch_origin.is_some(), self.program_left_english(source));
        let (head, letters) = (&strokes[start..split - 1], strokes.len() - split >= JOINED_PART_MIN_LETTERS);
        let english = if self.listed(&text_for_group(head, source), Part::EnglishBefore) {
            letters || switched || left
        } else {
            switched && self.head_was_kept(strokes) && (letters || head.len() >= ENDED_NAME_MIN_LETTERS)
        };
        if !english || !self.listed(&read, Part::RussianAfter) {
            return None;
        }
        let (typed_score, read_score) = (self.model(source).score(&typed), self.model(russian).score(&read));
        Some((split, DetectionDecision::new(true, &typed, &read, source, russian, UNSCORED_CORRECTION_CONFIDENCE, LISTED_PART_REASON, typed_score, read_score)))
    }

    /// The part before `joiner` and the hyphen go into the English layout, and the word goes on in it: an early switch made at the
    /// hyphen, where the model was sure of the part as a whole (`фзе-` is `apt-`).
    fn switch_at_joiner(&mut self, joiner: &Stroke, russian: i64, english: i64) {
        self.strokes.push(joiner.clone());
        self.mark_word_activity();
        let application = self.backend.active_application();
        let strokes = self.strokes.clone();
        let (original, replacement) = (text_for_group(&strokes, russian), text_for_group(&strokes, english));
        self.pending = Some(Arc::new(CorrectionPlan {
            mode: EARLY_PLAN_MODE,
            head: self.mention_head(&application),
            context_field: self.context_field_id(),
            ..CorrectionPlan::new(strokes, None, russian, english, original, replacement, EARLY_SWITCH_CONFIDENCE, &application)
        }));
        self.learning_prompt_after = None;
        self.pending_trigger_keycode = i64::from(joiner.keycode);
        self.head_kept = self.strokes.first().cloned();
        self.part_listed = true;
    }

    /// Ends the part before `joiner`, an English one the list names, as a word is ended, and leaves the Russian layout on for the part
    /// after it.
    fn end_part(&mut self, joiner: &Stroke, english: i64, russian: i64) -> EngineResult<bool> {
        self.part_ending = true;
        let shown_in = self.source_group;
        let part = self.strokes.clone();
        let ended = self.commit_word(joiner);
        self.part_ending = false;
        ended?;
        self.ended_part = part.iter().chain(std::iter::once(joiner)).cloned().collect();
        // The part after the hyphen is no next word of the parts and words before it: nothing of them goes along with it or back.
        self.log_context_wait("context_wait_cancelled", self.context_waiting.clone().as_ref(), "joined_part", &[]);
        (self.context_waiting, self.provisional, self.paused_conversion) = (None, None, None);
        self.kept.clear();
        let application = self.backend.active_application();
        if let Some(plan) = self.pending.clone() {
            self.pending = Some(plan.replaced_with(|plan| plan.layout_returns = true));
        } else if shown_in == english && !self.application_excluded(&application) {
            // The part is in the English layout already: the hyphen typed again in the Russian one puts that layout on, and
            // letters typed meanwhile are typed after it.
            let (shown, text) = (text_for_group(&part, english), joiner.character.clone());
            let quote = self.backend.letter_key(english.to::<i32>(), '"').filter(|_| self.line_typed().ends_with(&format!("@{shown}{text}")));
            let plan = if let Some(quote) = quote {
                // Its first letters took the quote before it along as `@`, where the application reads one as a mention: no name of Telegram
                // holds a hyphen, and the Russian layout the part was begun in has no `@`.
                let keys = std::iter::once(key_of(quote)).chain(part).collect();
                let mut plan = CorrectionPlan::new(keys, Some(joiner.clone()), russian, english, format!("@{shown}"), format!("\"{shown}"), UNSCORED_CORRECTION_CONFIDENCE, &application);
                plan.layout_returns = true;
                plan
            } else {
                CorrectionPlan::new(vec![joiner.clone()], None, english, russian, text.clone(), text, UNSCORED_CORRECTION_CONFIDENCE, &application)
            };
            self.pending = Some(Arc::new(CorrectionPlan { mode: KEPT_SIGNS_PLAN_MODE, context_field: self.context_field_id(), ..plan }));
            self.learning_prompt_after = None;
            self.pending_trigger_keycode = i64::from(joiner.keycode);
            // The undo of the part finds the text after it in the Russian layout (`undo_across_words`).
            self.last_correction = self.last_correction.take().map(|last| last.replaced_with(|last| last.layout_returns = true));
        }
        technical_event!(self.shared, "part_ended_at_hyphen", "corrected": self.pending.as_ref().is_some_and(|plan| plan.layout_returns));
        Ok(true)
    }

    /// Whether the part `strokes` begin with was settled at the hyphen after it and stays in the word (`head_kept`).
    fn head_was_kept(&self, strokes: &[Stroke]) -> bool {
        matches!((&self.head_kept, strokes.first()), (Some(kept), Some(first)) if Arc::ptr_eq(kept, first))
    }

    /// Where the part after the last hyphen of the word in progress begins, when its first letters are asked about as a word's are:
    /// after a part typed in the English layout that the model kept as typed (`part_ends_at`), and after any typed in the Russian
    /// one. 0 for any other word, and once a sign is typed in the part.
    fn part_in_progress(&self) -> usize {
        if !self.head_was_kept(&self.strokes) || self.early_switch_returned || self.context_waiting.is_some() || self.pending.is_some() {
            return 0;
        }
        let start = self.strokes.iter().rposition(|stroke| PART_HYPHENS.contains(&stroke.character.as_str())).map_or(0, |place| place + 1);
        if self.strokes[start..].iter().all(|stroke| pystr::isalpha(&stroke.character)) { start } else { 0 }
    }

    /// The point of an arrow after an English part and a hyphen (`this->`), typed in the Russian layout left on for a part that is none.
    /// A capital `Ю` begins no part after an English one.
    fn point_of_arrow(&mut self) -> bool {
        let [point] = self.strokes.as_slice() else { return false };
        let source = self.source_group;
        let Some(&other) = self.other_groups(source).first().filter(|_| self.pending.is_none() && self.layout_name(source) == HEAD_LAYOUT_NAMES[0]) else { return false };
        let read = text_for_group(std::slice::from_ref(point), other);
        if read != ARROW_POINT || !self.parts_decided_early() || !Self::follows_english_part(&self.context_policy.stream.before_word(&point.character)) {
            return false;
        }
        let application = self.backend.active_application();
        self.pending_trigger_keycode = i64::from(point.keycode);
        let strokes = self.strokes.clone();
        self.pending = Some(Arc::new(CorrectionPlan {
            mode: EARLY_PLAN_MODE,
            ..CorrectionPlan::new(strokes, None, source, other, point.character.clone(), read, EARLY_SWITCH_CONFIDENCE, &application)
        }));
        true
    }

    /// The arrow put right by its point (`point_of_arrow`) ends at `boundary` with nothing after it: it is no word to be asked about.
    pub(super) fn arrow_ends(&mut self, boundary: &Stroke) -> bool {
        if self.early_switch_origin.is_none() || self.pending.is_some() || text_for_group(&self.strokes, self.source_group) != ARROW_POINT {
            return false;
        }
        let application = self.backend.active_application();
        let point = std::mem::take(&mut self.strokes);
        self.finish_early_switch(point, Some(boundary.clone()), &application, self.source_group, Vec::new());
        self.clear_word(None, "arrow");
        true
    }

    /// Whether the letters typed in the English layout after a part the person typed there too begin a part the list holds as a Russian
    /// one after an English one, and none of an English one: that layout is the person's choice, and the prefix model reads few
    /// such names (`webpack-dev-server`).
    fn begins_russian_part(&self, strokes: &[Stroke]) -> bool {
        let russian = self.other_groups(self.source_group).first().copied().unwrap_or(self.source_group);
        let (typed, read) = (text_for_group(strokes, self.source_group), text_for_group(strokes, russian));
        HyphenParts::shared(&self.resource_dir).is_ok_and(|parts| parts.begins(&read) && !parts.begins(&typed))
    }

    /// `plan`, the early switch of the part after a hyphen, with the part before it: an English name typed in the Russian layout
    /// (`тп-куз` is `ng-rep`), whose first part alone told the model too little. A Russian word before an English one stays
    /// (`веб-API`, `не-null`).
    fn with_part_before(&self, plan: &PlanRef, whole: &[Stroke], start: usize) -> Option<PlanRef> {
        if self.early_switch_origin.is_some() {
            return None;
        }
        let head = &whole[..start - 1];
        let (typed, read) = (text_for_group(head, plan.source_group), text_for_group(head, plan.target_group));
        let russian_word = self.model(plan.source_group).score(&typed).known && !self.model(plan.target_group).score(&read).known;
        if self.layout_name(plan.source_group) != HEAD_LAYOUT_NAMES[0] || russian_word {
            return None;
        }
        Some(plan.replaced_with(|plan| {
            plan.strokes = whole.to_vec();
            plan.original = text_for_group(whole, plan.source_group);
            plan.replacement = text_for_group(whole, plan.target_group);
        }))
    }

    /// Switch the layout as soon as the typed prefix proves it wrong: the prefix of the word, or of the part of it after a hyphen.
    pub fn maybe_early_switch(&mut self) -> EngineResult<()> {
        if self.point_of_arrow() {
            return Ok(());
        }
        let start = self.part_in_progress();
        if start == 0 {
            return self.early_switch_of_prefix();
        }
        let whole = self.strokes.clone();
        let chosen = self.early_switch_origin.is_none() && !self.program_left_english(self.source_group);
        if chosen && self.layout_name(self.source_group) == HEAD_LAYOUT_NAMES[1] && !self.begins_russian_part(&whole[start..]) {
            return Ok(());
        }
        self.strokes.drain(..start);
        // A part its early switch put into the English layout is settled; the part after it is asked about as one typed there, and the
        // signs before the word go with its first part (`"Когда-addr`).
        let (switched, signs) = ((self.early_switch_origin.take(), self.early_switch_length), std::mem::take(&mut self.symbol_strokes));
        let asked = self.early_switch_of_prefix();
        ((self.early_switch_origin, self.early_switch_length), self.symbol_strokes) = (switched, signs);
        let planned = self.pending.clone();
        if let Some(both) = planned.as_ref().and_then(|plan| self.with_part_before(plan, &whole, start)) {
            self.pending = Some(both);
            self.strokes = whole;
        } else if planned.is_none() {
            self.strokes = whole;
        } else {
            // The part is a word of its own from here on; the one before the hyphen stays as it was typed, and the signs before the token
            // stand before that one. Taken for the part's where its switch gave way to an Enter, the quote before `"Когда-addr` had the
            // hyphen erased in its place and `@` typed there.
            self.parted_sign = self.symbol_strokes.first().cloned();
            let application = self.backend.active_application();
            let begun_in = self.early_switch_origin;
            self.finish_early_switch(whole[..start - 1].to_vec(), Some(whole[start - 1].clone()), &application, self.source_group, Vec::new());
            if begun_in.is_some() {
                // The part goes back to the layout the person types in: that is no correction of its own, and the undo takes back the
                // part before the hyphen.
                self.early_switch_origin = begun_in;
                self.last_correction = self.last_correction.take().map(|last| last.replaced_with(|last| last.layout_returns = true));
            }
            (self.provisional, self.paused_conversion, self.head_kept) = (None, None, None);
            self.kept.clear();
            technical_event!(self.shared, "part_switched_early", "head_characters": start, "part_characters": self.strokes.len());
        }
        asked
    }
}
