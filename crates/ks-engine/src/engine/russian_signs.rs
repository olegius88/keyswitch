//! The signs after an English word typed in the Russian layout, in a line of Russian text.
//!
//! The word goes into the English layout, and a sign right after it used to go with it: `запись в ьз4?` became
//! `запись в mp4&`, `пшерги.` became `github/`. The person writes Russian and presses the key of the sign they see on the
//! Russian layout: in the collected logs every `&` and `^` made so was erased and typed again by hand, and in 19 thousand
//! messages of a chat about programming an English word of a Russian sentence is followed by `?` 181 times, by `:` 67 times
//! and by `;` 5 times, and never by `&`, `^` or `$`.
//!
//! So in such a line `?`, `:` and `;` stay as typed. A full stop stays one when a space or Enter follows: until then its key
//! may be the slash of a path (`ыкс.ьфшт` is `src/main`), so the slash is shown first and typed again as the full stop.
//! The early switch leaves the person in the English layout before the sign, and there the same keys type `&`, `^`, `$` and
//! `/`: those are typed again as well. The comma is left to the rule it had: typed with Shift, it is nearly always the
//! question mark of the English layout.

use super::logging::technical_event;
use super::*;
use crate::constants::{CODE_SIGNS, CODE_SIGNS_AFTER_A_NAME, DOLLAR_KEYS, PATH_SIGNS, RUSSIAN_FULL_STOP, RUSSIAN_SIGNS_KEPT, RUSSIAN_SIGNS_MIN_WORD_CHARACTERS};

/// Whether a token that stands after an English one is a comma, full stops or a number with them, by the keys of the English layout: `docker ,`
/// and `node 24,` come out `б` and `24б` where the Russian one is on. In 400 000 messages of developers the signs stand so 6 600 times, and
/// no `б`, `ю`, `24б` or `5ю5` does.
fn stops_after_a_name(meant: &str) -> bool {
    meant.contains([',', '.']) && meant.chars().all(|character| character.is_ascii_digit() || matches!(character, ',' | '.'))
}

/// The signs after a converted word as the Russian layout types them.
pub(super) struct SignsAgain {
    /// The correction of the word as it stands with those signs.
    pub whole: PlanRef,
    /// The keys on screen from the first sign of the English layout on: what is typed again.
    pub keys: Strokes,
}

/// The key as it types in `group`, whatever layout it was pressed in.
pub(super) fn literal(stroke: &Stroke, group: i64) -> Stroke {
    let group = group.to::<i32>();
    key_of(KeyEvent { group, character: stroke.character_for(group).to_owned(), ..(**stroke).clone() })
}

/// A key that types a sign in both layouts.
pub(super) fn sign_in_both(stroke: &Stroke, groups: [i64; 2]) -> bool {
    groups.iter().all(|group| stroke.character_for(group.to::<i32>()).chars().next().is_some_and(|only| !only.is_alphanumeric() && !only.is_whitespace()))
}

/// What a key typed and what it types in the layout `group`.
pub(super) fn typed_and_read(stroke: &Stroke, group: i64) -> (&str, &str) {
    (&stroke.character, stroke.character_for(group.to::<i32>()))
}

fn russian_letter(character: char) -> bool {
    matches!(character, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё')
}

/// Whether the last line of `before` is one of Russian text, or has no letters.
fn russian_or_empty_line(before: &str) -> bool {
    let line = before.rsplit(['\n', '\r']).next().unwrap_or_default();
    line.chars().any(russian_letter) || !any_alpha(line)
}

impl EngineCore {
    /// Whether `plan` types an English word typed in the Russian layout in a line of Russian text, or in one with no
    /// letters before it: the context its last word was decided in says so. The words converted together with it stand in
    /// that context as they were typed, in Cyrillic, and are no Russian text.
    fn english_word_in_russian_line(&self, plan: &CorrectionPlan) -> bool {
        let word = plan.replacement.rsplit(' ').next().unwrap_or_default();
        if self.layout_name(plan.source_group) != "ru"
            || self.layout_name(plan.target_group) != "us"
            || pystr::len(word) < RUSSIAN_SIGNS_MIN_WORD_CHARACTERS
            || !any_alpha(word)
        {
            return false;
        }
        let before = self.context_result.as_ref().and_then(|result| result.field.as_ref()).map_or("", |field| field.before.as_str());
        let along = plan.original.strip_suffix(plan.original.rsplit(' ').next().unwrap_or_default()).unwrap_or_default();
        russian_or_empty_line(before.strip_suffix(along).unwrap_or(before))
    }

    /// Whether `event` ends the word whose first letters put it into the English layout, as a sign of the Russian one: `^` and `$` end no
    /// word by themselves, and `Java:` stood as `Java^` until the space after it, where `Java?` was put right at its sign.
    pub(super) fn russian_sign_ends(&self, event: &KeyEvent) -> bool {
        let Some(russian) = self.early_switch_origin.filter(|origin| self.layout_name(*origin) == "ru") else { return false };
        let word = text_for_group(&self.strokes, self.source_group);
        RUSSIAN_SIGNS_KEPT.contains(&event.character_for(russian.to::<i32>()))
            && pystr::isalpha(&word)
            && russian_or_empty_line(&self.context_policy.stream.before_word(&word))
    }

    /// `plan`, the conversion of a word, with the sign that ended the word: the sign goes with the word
    /// (`replay_sign_with_word`), unless it is one of the Russian layout in a line of Russian text, or the quote that closes a
    /// quotation of several words (`"работа CSS"`).
    pub(super) fn with_closing_sign(&self, plan: &PlanRef, opened: &[Stroke]) -> PlanRef {
        if plan.boundary.as_ref().is_some_and(|boundary| boundary.character == "\"") && self.quotation_open_before(&format!("{}\"", plan.original)) {
            return plan.clone();
        }
        let replayed = Self::replay_sign_with_word(plan, opened);
        if !replayed.sign_replayed || !self.english_word_in_russian_line(plan) {
            return replayed;
        }
        let kept = plan.boundary.as_ref().is_some_and(|boundary| RUSSIAN_SIGNS_KEPT.contains(&boundary.character.as_str()));
        if kept { plan } else { &replayed }.replaced_with(|plan| plan.russian_signs = true)
    }

    /// The signs after the word of `previous`, then `after`, as the Russian layout types them; None when they stand so, or
    /// when a key among them is no sign of both layouts. `ended`: a space or Enter closes them, and a slash among them is a
    /// full stop, unless the word is an address or a path, which may end with a slash of its own. `quoted`: a quotation is open on
    /// the line, and an at sign among them closes it, and the full stops before it end what is quoted.
    pub(super) fn signs_again(previous: &PlanRef, after: &[Stroke], ended: bool, quoted: bool) -> Option<SignsAgain> {
        if !previous.russian_signs {
            return None;
        }
        let (russian, english) = (previous.source_group, previous.target_group);
        let word = previous.strokes.iter().rposition(|stroke| !sign_in_both(stroke, [russian, english])).map_or(0, |last| last + 1);
        let replayed = previous.strokes.len() - word;
        let closing = previous.boundary.iter().filter(|boundary| !boundary.deferred);
        let signs: Strokes =
            previous.strokes[word..].iter().map(|sign| literal(sign, english)).chain(previous.trailing.iter().chain(closing).chain(after).cloned()).collect();
        let text = text_for_group(&previous.strokes[..word], english);
        let path = text.contains(PATH_SIGNS);
        // A quotation just opened has nothing in it yet (`app="@+id"`).
        let quoted = quoted && !text.ends_with('"');
        let closing_quote = |sign: &Stroke| quoted && sign.character_for(russian.to::<i32>()) == "\"";
        let ended = ended || signs.iter().any(closing_quote);
        // `count($` begins a variable: no text opens a bracket with the semicolon of that key.
        let variable = |index: usize| signs[index].character == "$" && index.checked_sub(1).is_some_and(|before| signs[before].character == "(");
        let wrong = |(index, sign): (usize, &Stroke)| {
            let meant = sign.character_for(russian.to::<i32>());
            sign.character != meant && !variable(index) && (RUSSIAN_SIGNS_KEPT.contains(&meant) || (ended && !path && meant == RUSSIAN_FULL_STOP) || closing_quote(sign))
        };
        let first = signs.iter().enumerate().position(wrong)?;
        let last = signs.len() - 1;
        let usable = signs.iter().enumerate().all(|(index, sign)| {
            let space = index == last && sign.character == " ";
            space || (sign_in_both(sign, [russian, english]) && (index < first || wrong((index, sign)) || sign.character == sign.character_for(russian.to::<i32>())))
        });
        if !usable {
            return None;
        }
        let mut closed: Strokes = signs.iter().enumerate().map(|(index, sign)| if wrong((index, sign)) { literal(sign, russian) } else { sign.clone() }).collect();
        let whole = previous.replaced_with(|plan| {
            let cut = |text: &str| text.chars().take(pystr::len(text) - replayed).collect::<String>();
            plan.original = cut(&plan.original);
            plan.replacement = cut(&plan.replacement);
            plan.strokes.truncate(word);
            plan.replaced.truncate(plan.replaced.len().saturating_sub(replayed));
            plan.sign_replayed = false;
            plan.boundary = closed.pop();
            plan.trailing = closed;
        });
        Some(SignsAgain { whole, keys: signs[first..].to_vec() })
    }

    /// The plan that types the signs after the last corrected word again, the word itself left where it stands.
    fn signs_plan(&self, after: &[Stroke], ended: bool) -> Option<PlanRef> {
        let previous = self.last_correction.as_ref().filter(|_| !self.signs_typed_anew())?;
        let SignsAgain { whole, mut keys } = Self::signs_again(previous, after, ended, self.quotation_open())?;
        let (russian, english) = (previous.source_group, previous.target_group);
        let space = keys.pop_if(|key| key.character == " ");
        technical_event!(
            self.shared, "russian_signs_scheduled", "signs": keys.len(), "ended": ended, "application": previous.application,
        );
        let (typed, meant) = (text_for_group(&keys, english), text_for_group(&keys, russian));
        Some(Arc::new(CorrectionPlan {
            mode: "sign",
            context_field: self.context_field_id(),
            signs_of: Some(whole),
            ..CorrectionPlan::new(keys, space, english, english, typed, meant, previous.confidence, &previous.application)
        }))
    }

    /// Whether no correction waits for its keys but that of the signs: one more key of them makes it anew.
    fn signs_may_wait(&self) -> bool {
        self.strokes.is_empty() && self.pending.as_ref().is_none_or(|pending| pending.signs_of.is_some())
    }

    /// A sign or a space typed after a word converted in a line of Russian text (`event`, the last of the keys typed since);
    /// true when it was taken here.
    pub(super) fn russian_sign_follows(&mut self, event: &Stroke) -> bool {
        let ended = event.character == " ";
        // A space after letters typed since the sign ends their word, not the sign: taken for the sign's, it stood right
        // after it in the plan, and the keys were typed again in another order (`црфе.ч о` became `what. xj`).
        if ended
            && self.strokes.is_empty()
            && let Some(pending) = self.pending.as_ref().filter(|pending| pending.russian_signs && pending.sign_replayed)
            && let Some(again) = Self::signs_again(pending, std::slice::from_ref(event), ended, self.quotation_open())
        {
            // The word's own correction still waits for the sign's key to come up: it types the full stop at once.
            self.pending = Some(again.whole);
            self.sign_key_taken(event);
            return true;
        }
        let Some(plan) = self.typed_after_correction.as_ref().filter(|_| self.signs_may_wait()).and_then(|after| self.signs_plan(after, ended)) else {
            return false;
        };
        self.pending = Some(plan);
        self.sign_key_taken(event);
        true
    }

    /// The plan made at `event` waits for its key to come up, and the key is no symbol in front of the next word.
    fn sign_key_taken(&mut self, event: &KeyEvent) {
        self.learning_prompt_after = None;
        self.pending_trigger_keycode = i64::from(event.keycode);
        self.symbol_strokes = Vec::new();
        self.last_committed_stale = true;
    }

    /// Enter or Tab (`event`) after the keys `after`, typed since the last correction: the full stop the word ended with is
    /// typed before the action goes on.
    pub(super) fn russian_signs_at_action(&mut self, event: &KeyEvent, after: Option<&Strokes>) {
        if !self.flag("enabled", true) || !self.boundary_enabled(event) {
            return;
        }
        let waiting = self.pending.as_ref().and_then(|pending| Self::signs_again(pending, &[], true, self.quotation_open()));
        if let Some(again) = waiting {
            self.pending = Some(again.whole);
        } else if let Some(plan) = after.filter(|_| self.signs_may_wait()).and_then(|after| self.signs_plan(after, true)) {
            self.pending = Some(plan);
        }
    }

    /// The word of `strokes`, put into the English layout while it was typed (the early switch, a pause), ended at
    /// `boundary` after the signs `trailing`: the sign after it was pressed for the Russian layout as well.
    pub(super) fn russian_signs_after_switch(&mut self, strokes: &[Stroke], trailing: &[Stroke], boundary: &Stroke) {
        let Some(previous) = self.last_correction.clone().filter(|previous| previous.automatic && strokes.starts_with(&previous.strokes)) else {
            return;
        };
        if !self.english_word_in_russian_line(&previous) {
            return;
        }
        // The early switch became a correction of the whole word just now (`finish_early_switch`); a word converted at a
        // pause was corrected without the keys typed since.
        let rest = &strokes[previous.strokes.len()..];
        let ended = previous.replaced_with(|plan| {
            plan.strokes.extend(rest.iter().cloned());
            // The keys an undo types back, where the correction typed others (a case fix, a typo correction).
            for other in [&mut plan.replaced, &mut plan.replaced_strokes] {
                if !other.is_empty() {
                    other.extend(rest.iter().cloned());
                }
            }
            plan.original.push_str(&text_for_group(rest, plan.source_group));
            plan.replacement.push_str(&text_for_group(rest, plan.target_group));
            plan.trailing = trailing.to_vec();
            plan.boundary = Some(boundary.clone());
            plan.russian_signs = true;
        });
        self.last_correction = Some(ended);
        self.typed_after_correction = Some(Vec::new());
        // The signs that end a quotation begun with `@` go with the whole of it (`kept_signs_at_end`).
        let word = strokes.iter().rposition(|stroke| pystr::isalnum(&stroke.character)).map_or(0, |last| last + 1);
        let signs: Strokes = strokes[word..].iter().chain(trailing).chain(Some(boundary).filter(|boundary| !boundary.deferred)).cloned().collect();
        if self.closes_a_mention(&signs) {
            return;
        }
        if let Some(plan) = self.signs_plan(&[], boundary.deferred || boundary.character == " ") {
            self.pending = Some(plan);
            self.sign_key_taken(boundary);
        }
    }

    /// An arrow, a comparison or brackets typed with the Russian layout on by the keys of the English one (`-Ю` for `->`, `ХЪ` for `{}`),
    /// a token by itself (`typed`), or the number of an argument with the sign before it (`before`): `;1` for `$1`. In messages with Russian
    /// letters a dollar stands so 215 times and a semicolon 8. It is typed again as meant, and the layout stays with the Russian words around it.
    pub(super) fn code_sign(&mut self, before: &[Stroke], typed: &[Stroke], boundary: &Stroke, application: &str) {
        let source = self.source_group;
        let ends = self.pending.is_none() && (boundary.character == " " || boundary.deferred) && !self.signs_typed_anew();
        let Some(&target) = self.other_groups(source).first().filter(|_| ends && self.layout_name(source) == "ru") else { return };
        let number = typed.iter().all(|stroke| stroke.character.chars().all(|character| character.is_ascii_digit()));
        let keys: Strokes = before.iter().filter(|_| number).chain(typed).cloned().collect();
        let (shown, meant) = (text_for_group(&keys, source), text_for_group(&keys, target));
        let argument = number && matches!(before, [sign] if DOLLAR_KEYS.contains(&typed_and_read(sign, target)));
        let after_a_name = || self.stands_after_a_name(&format!("{shown}{}", if boundary.deferred { "" } else { boundary.character.as_str() }));
        if !(argument || CODE_SIGNS.contains(&meant.as_str()) || (CODE_SIGNS_AFTER_A_NAME.contains(&meant.as_str()) || stops_after_a_name(&meant)) && after_a_name()) || !self.rejected_targets(source, &shown).is_empty() {
            return;
        }
        technical_event!(self.shared, "code_sign_scheduled", "characters": keys.len(), "application": application);
        self.context_waiting = None;
        self.pending = Some(Arc::new(CorrectionPlan {
            automatic: true,
            mode: "sign",
            context_field: self.context_field_id(),
            ..CorrectionPlan::new(keys, (!boundary.deferred).then(|| boundary.clone()), source, source, shown, meant, UNSCORED_CORRECTION_CONFIDENCE, application)
        }));
        self.sign_key_taken(boundary);
    }

    /// Whether the line ends in `text` after an English word: numbers and signs may stand between (`docker 5. 5ю5`, `node - 10б`).
    fn stands_after_a_name(&self, text: &str) -> bool {
        let line = self.line_typed();
        let name = line.strip_suffix(text).and_then(|before| before.split_whitespace().rev().find(|token| token.chars().any(char::is_alphabetic)));
        name.is_some_and(|name| name.chars().all(|letter| letter.is_ascii() || !letter.is_alphabetic()))
    }

    /// A number after an English word whose stops came by their key of the English layout (`docker 5ю5`), left at a pause: whoever goes on
    /// with the mouse ends it with no key.
    pub(super) fn number_at_a_pause(&self, typed: &[Stroke], application: &str) -> Option<CorrectionPlan> {
        let source = self.source_group;
        let &target = self.other_groups(source).first().filter(|_| self.layout_name(source) == "ru")?;
        let (shown, meant) = (text_for_group(typed, source), text_for_group(typed, target));
        let whole = stops_after_a_name(&meant) && meant.starts_with(|first: char| first.is_ascii_digit()) && meant.ends_with(|last: char| last.is_ascii_digit());
        (whole && self.stands_after_a_name(&shown) && self.rejected_targets(source, &shown).is_empty()).then(|| CorrectionPlan {
            automatic: true,
            mode: "sign",
            context_field: self.context_field_id(),
            ..CorrectionPlan::new(typed.to_vec(), None, source, source, shown, meant, UNSCORED_CORRECTION_CONFIDENCE, application)
        })
    }

    /// The signs were typed again: the last correction is that of the word with them, and Pause and undo take back the
    /// word and leave the signs.
    pub(super) fn signs_typed_again(&mut self, whole: &PlanRef, text_known: bool) {
        self.remember_correction(whole);
        self.last_committed = Some(Self::taken_back(whole));
        self.last_committed_stale = !text_known;
        self.shared.update(Update {
            current_group: Some(if whole.layout_returns { whole.source_group } else { whole.target_group }),
            last_action: Some(format!("{} → {}", whole.original, whole.replacement)),
            last_error: Some(String::new()),
            ..Update::default()
        });
    }
}
