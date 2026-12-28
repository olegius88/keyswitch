//! The Russian layout given back after an English word in a Russian line. The program puts `docker` of `поставь docker на сервер` right by
//! turning the English layout on; left on, it showed the next word as `yf` until its own first letters told. Four words of five after
//! such a word are Russian.
use std::sync::Arc;

use ks_config::constants::DETECTION_LAYOUT_BACK;
use ks_lang::hyphen_parts::Part;

use super::logging::technical_event;
use super::russian_signs::literal;
use super::*;
use crate::constants::{BOUNDARY_PLAN_MODE, HEAD_LAYOUT_NAMES, KEPT_SIGNS_PLAN_MODE, OTHER_WORDS_TO_A_RUSSIAN_ONE, PATH_SIGNS, RUSSIAN_FULL_STOP, RUSSIAN_LAYOUT_GROUP, UNSCORED_CORRECTION_CONFIDENCE};

/// The last key of a plan's word, no longer of the word.
fn last_key_off(plan: &mut CorrectionPlan) -> Option<Stroke> {
    plan.replaced.pop();
    plan.original.pop();
    plan.replacement.pop();
    plan.strokes.pop()
}

/// The sign a correction typed again with its word, as one that stands after the word.
fn sign_after_word(plan: &mut CorrectionPlan) {
    if std::mem::take(&mut plan.sign_replayed) {
        let sign = last_key_off(plan);
        plan.trailing.extend(sign);
    }
}

impl EngineCore {
    /// Backspace took the text after a corrected word away: the word is gone on with, or erased and typed again, in its own layout, which
    /// comes back with it.
    pub(super) fn word_layout_again(&mut self) {
        let Some(word) = self.corrected_word.as_mut().filter(|word| word.layout_given_back) else { return };
        word.layout_given_back = false;
        let group = word.target_group;
        if self.shared.current_group() == group {
            // The person has put it on already, and it is theirs.
            return;
        }
        match self.backend.switch_group(group.to::<i32>()) {
            Ok(()) => {
                self.note_engine_switch(group);
                self.left_by_program = Some(self.focus_or_zero());
            }
            Err(error) => self.note_unconfirmed_switch(&error),
        }
    }

    /// Whether `before` ends in Russian words: one of those after its last Latin word is in the lexicon, and the line is no English sentence
    /// with a word or two left in Russian letters (`I always catch сщдвы in the winter`, `He left his КМ in the woods`).
    fn russian_words_end(&self, before: &str) -> bool {
        let words = || before.split(|sign: char| !sign.is_alphabetic()).filter(|word| !word.is_empty());
        let latin = |word: &&str| word.chars().any(|letter| letter.is_ascii_alphabetic());
        let known = |word: &&str| !latin(word) && self.known_reading(RUSSIAN_LAYOUT_GROUP, word);
        let russian = words().filter(known).count();
        words().rev().take_while(|word| !latin(word)).any(|word| known(&word)) && OTHER_WORDS_TO_A_RUSSIAN_ONE * russian > words().count() - russian
    }

    /// The last correction, a word with nothing after it but its signs and the space just typed: all of them its `trailing`.
    fn corrected_just_before(&self) -> Option<PlanRef> {
        let last = self.last_correction.as_ref().filter(|last| last.automatic && last.source_group != last.target_group)?;
        let after = self.typed_after_correction.as_deref()?;
        match (&last.boundary, after) {
            // The space ended the word itself.
            (Some(_), []) => Some(last.clone()),
            // It stands after the sign that did, or after a word put right before its end.
            (Some(sign), [_]) => Some(last.replaced_with(|last| last.trailing.push(sign.clone()))),
            (None, [_]) => Some(last.replaced_with(sign_after_word)),
            _ => None,
        }
    }

    /// At a space, with every plan of the token before it made: the layout goes back to the Russian one where the program put that token
    /// into the English one, or left that layout on for its signs, and the word before it is Russian. The space is typed again in it, and
    /// the signs before the space with it where they do not stand as meant yet; keys typed meanwhile follow.
    pub(super) fn give_layout_back(&mut self, space: &Stroke, application: &str) {
        let on = self.flag(DETECTION_LAYOUT_BACK.path(), false) && self.flag("enabled", true) && self.boundary_enabled(space);
        if !on || space.character != " " || space.deferred || self.caret_unknown() || self.application_excluded(application) {
            return;
        }
        if self.context_waiting.is_some() || self.provisional.as_ref().is_some_and(|word| word.doubted) {
            return;
        }
        // The line as it stands once the correction that waits is typed: of two words that go into English together the second stands after
        // an English one.
        let line = self.line_typed();
        let corrected = self.pending.as_ref().and_then(|plan| Some(format!("{}{} ", line.strip_suffix(&format!("{} ", plan.original))?, plan.replacement)));
        let line = corrected.unwrap_or(line);
        let Some((before, token)) = line.strip_suffix(' ').and_then(|line| line.rsplit_once(char::is_whitespace)) else { return };
        if !self.russian_words_end(before) {
            return;
        }
        let is_english = |group: i64| self.layout_name(group) == HEAD_LAYOUT_NAMES[1];
        if let Some(plan) = self.pending.clone().filter(|plan| plan.source_group != plan.target_group) {
            let ended = plan.mode == BOUNDARY_PLAN_MODE && is_english(plan.target_group) && plan.kept_tail == 0;
            if ended && !self.listed(&plan.replacement, Part::EnglishNext) {
                self.pending = Some(plan.replaced_with(|plan| {
                    plan.layout_returns = true;
                    // The sign typed again with the word stands as it was typed: the layout is that of the words around it. But a full stop
                    // after an address is as likely the slash it ends with, and goes with it.
                    let slash = plan.strokes.last().is_some_and(|sign| sign.character == RUSSIAN_FULL_STOP) && plan.replacement.contains(PATH_SIGNS);
                    if !slash {
                        sign_after_word(plan);
                    }
                }));
                self.pending_boundary_sign = None;
            }
            return;
        }
        let english = i64::from(space.group);
        // Where the word itself waits to be typed again, a slip in it put right, the layout stays for this once.
        let signs_alone = |plan: &PlanRef| matches!(plan.mode, KEPT_SIGNS_PLAN_MODE | "sign");
        let left = self.other_groups(english).first().copied().filter(|_| self.program_left_english(english));
        let Some(russian) = left.filter(|_| self.pending.as_ref().is_none_or(signs_alone)) else { return };
        if !token.chars().any(|letter| letter.is_ascii_alphabetic()) || token.chars().any(|letter| letter.is_alphabetic() && !letter.is_ascii()) || self.listed(token, Part::EnglishNext) {
            return;
        }
        let back = |comma| self.layout_back_plan(space, application, [english, russian], comma);
        let Some(plan) = back(None) else { return };
        let comma = self.pending_boundary_sign.as_ref().filter(|sign| matches!(sign.kind, BoundarySignKind::Comma) && sign.space.is_some());
        let with_comma = comma.and_then(|comma| back(Some(comma.sign.clone())));
        let signs = plan.strokes.len() - 1;
        self.pending = Some(plan.replaced_with(|plan| plan.with_comma = with_comma));
        // A comma after the word (`docker? `) stands as typed until the next word says it is one: the same key ends a question.
        self.learning_prompt_after = None;
        self.pending_trigger_keycode = i64::from(space.keycode);
        if let Some(word) = self.provisional.as_mut() {
            // The next word comes typed right with nobody's hand on the layout: it says of this one what a word converted here did.
            word.plan = word.plan.replaced_with(|plan| plan.layout_returns = true);
        }
        technical_event!(self.shared, "layout_given_back", "signs": signs);
    }

    /// The plan that types the space again in the Russian layout (`[english, russian]`: the one that is on, and that one), and the signs
    /// before it with it where they do not stand as meant; `comma`: the last of them is a comma that shows as `?`.
    fn layout_back_plan(&self, space: &Stroke, application: &str, [english, russian]: [i64; 2], comma: Option<Stroke>) -> Option<PlanRef> {
        // The signs that do not stand as they are meant, and what they are meant as.
        let (mut signs, mut meant, mut corrected) = (Vec::new(), String::new(), self.corrected_just_before());
        if let Some(plan) = self.pending.as_ref() {
            let typed = if plan.replaced_strokes.is_empty() { &plan.strokes } else { &plan.replaced_strokes };
            let same = plan.original.chars().zip(plan.replacement.chars()).take_while(|(shown, meant)| shown == meant).count();
            signs.extend(typed[same..].iter().cloned());
            meant.extend(plan.replacement.chars().skip(same));
            corrected = plan.signs_of.clone().or(corrected);
        }
        if let Some(comma) = comma {
            signs.pop();
            meant.pop();
            meant.push_str(comma.character_for(russian.to::<i32>()));
            signs.push(comma);
        }
        let key = |(stroke, character): (&Stroke, char)| {
            let stands = stroke.character_for(russian.to::<i32>()).chars().eq(std::iter::once(character));
            if stands { Some(stroke.clone()) } else { self.backend.letter_key(russian.to::<i32>(), character).map(key_of) }
        };
        let replaced: Strokes = signs.iter().chain(std::iter::once(space)).cloned().collect();
        let meant = format!("{meant} ");
        let keys = replaced.iter().zip(meant.chars()).map(key).collect::<Option<Strokes>>().filter(|_| !meant.chars().any(char::is_alphanumeric))?;
        let shown = text_for_group(&replaced, english);
        // What Pause and undo find once this is typed: the word with the signs after it as they stand then.
        let corrected = corrected.map(|corrected| {
            corrected.replaced_with(|whole| {
                whole.layout_returns = true;
                // The first of the signs may be the last keys of the word itself (`hello_world.`).
                for _ in whole.trailing.len()..signs.len() {
                    last_key_off(whole);
                }
                whole.trailing.truncate(whole.trailing.len().saturating_sub(signs.len()));
                // A sign before them that stands as meant already: undo types it by the key the Russian layout has for it.
                for sign in &mut whole.trailing {
                    let stands = sign.character.chars().next().and_then(|character| key((sign, character)));
                    *sign = stands.map_or_else(|| sign.clone(), |stands| literal(&stands, russian));
                }
                whole.trailing.extend(keys[..signs.len()].iter().map(|sign| literal(sign, russian)));
                whole.boundary = Some(literal(space, russian));
            })
        });
        Some(Arc::new(CorrectionPlan {
            mode: KEPT_SIGNS_PLAN_MODE,
            context_field: self.context_field_id(),
            replaced_strokes: replaced,
            signs_of: corrected,
            ..CorrectionPlan::new(keys, None, english, russian, shown, meant, UNSCORED_CORRECTION_CONFIDENCE, application)
        }))
    }

    /// The layout given back by `plan` as it is about to be typed, with the next word begun already (its key was down before the space came
    /// up): a small letter or a number says that the sign after the word before is a comma, which goes with the space.
    pub(super) fn comma_of_a_word_begun(&mut self, plan: PlanRef) -> PlanRef {
        let begun = text_for_group(&self.strokes, plan.target_group);
        match plan.with_comma.clone().filter(|_| begun.starts_with(|first: char| first.is_lowercase() || first.is_ascii_digit())) {
            Some(with_comma) => {
                self.pending_boundary_sign = None;
                with_comma
            }
            None => plan,
        }
    }
}
