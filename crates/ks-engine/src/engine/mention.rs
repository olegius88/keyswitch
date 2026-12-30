//! A quote typed where the application reads `@` as the start of a mention.

use super::*;
use crate::constants::PART_HYPHENS;
use ks_config::app_quirks::mention_head;

impl EngineCore {
    // The same key pressed against the end of the word closes a quotation.
    //
    // `"john"` is a quoted name, not a mention: a quote typed with no space
    // after the word can only be the closing one, and then the quote in front
    // of it was the opening one. The word is still judged on its own, so the
    // name inside the quotation is corrected while both quotes stay.
    #[must_use]
    pub fn quotation_closed(head: &KeyEvent, trailing: &[Stroke], boundary: Option<&Stroke>) -> bool {
        trailing.iter().chain(boundary).any(|stroke| stroke.keycode == head.keycode)
    }

    /// The pending symbol in front of the current word that may be a mention.
    ///
    /// The symbol stays out of the analysed word on purpose: the models read
    /// `ощрт` and `john`, not `"ощрт` and `@john`, and with the quote attached
    /// they fall below their own threshold. The word alone decides, and this
    /// head is then replaced together with it (`execute_correction`).
    ///
    /// No name of Telegram holds a hyphen: the quote before `PHP-код` is one, at the hyphen already.
    pub fn mention_head(&self, application: &str) -> Strokes {
        let signs = self.signs_before_word();
        if signs.len() != 1 || self.strokes.is_empty() || self.part_ending || self.strokes.iter().any(|stroke| PART_HYPHENS.contains(&stroke.character.as_str())) {
            return Vec::new();
        }
        let stroke = &signs[0];
        if self.mention_convention(stroke, application) { vec![stroke.clone()] } else { Vec::new() }
    }

    /// The signs typed right before the word in progress: none for the part of a token that is a word of its own (`parted_sign`).
    pub(super) fn signs_before_word(&self) -> &[Stroke] {
        let parted = self.symbol_strokes.first().zip(self.parted_sign.as_ref()).is_some_and(|(sign, parted)| Arc::ptr_eq(sign, parted));
        if parted { &[] } else { &self.symbol_strokes }
    }

    /// Whether this application reads the symbol on this key as the start of a mention.
    fn mention_convention(&self, stroke: &Stroke, application: &str) -> bool {
        let source_group = i64::from(stroke.group);
        let target = self.other_groups(source_group).first().copied();
        let Some(target) = target.filter(|_| self.in_models(source_group)) else {
            return false;
        };
        let key = std::slice::from_ref(stroke);
        let typed = text_for_group(key, source_group);
        let meant = text_for_group(key, target);
        mention_head(application, &typed, &meant, &|path| self.flag(path, true)).is_some()
    }

    /// Write a lone quote as ``@`` at once where the application reads it as a mention.
    ///
    /// Telegram opens its member list only after a real ``@``, and that list is
    /// how a mention is made: in the collected logs every ``@`` in the chat was
    /// followed by the arrow keys, Enter or a click, never by letters. Waiting
    /// for a word that never comes left the quote a quote. So the ``@`` appears
    /// on the key's release, in place, without changing the layout: a message
    /// continued in Russian after the list stays Russian. It stays only while
    /// nothing is typed after it; the next printable key writes the quote back
    /// (`after_mention_head`) and the word that follows decides, as before,
    /// whether the pair was ``@name`` or a quotation. A quote typed after a
    /// caret move or after the layout was chosen by hand is left alone, and so
    /// is one typed among written text (`mention_place`).
    pub fn show_mention_head(&mut self, stroke: &Stroke) {
        let application = self.backend.active_application();
        if !self.flag("enabled", true)
            || self.application_excluded(&application)
            || self.caret_unknown()
            || self.word_protected(i64::from(stroke.group))
            || !self.mention_convention(stroke, &application)
            // A quote typed right against text closes a quotation: `привет,"`.
            // Only one at the start of the text or after a space, Enter or Tab
            // can open a mention.
            || (!self.character_before_key.is_empty() && !pystr::isspace(&self.character_before_key))
        {
            return;
        }
        let (place, begins) = self.mention_place(stroke, &application);
        technical_event!(self.shared, "mention_head_place", "place": place, "shown": begins, "application": application);
        if !begins {
            return;
        }
        let group = i64::from(stroke.group);
        let target = self.other_groups(group)[0];
        let shown = key_of(KeyEvent {
            group: target.to::<i32>(),
            character: stroke.character_for(target.to::<i32>()).to_owned(),
            ..(**stroke).clone()
        });
        // Nothing is retyped in another layout: the "@" goes out as a literal of
        // the layout it belongs to, and the backends restore the current one after it.
        self.pending = Some(Arc::new(CorrectionPlan {
            mode: "mention_shown",
            trailing: vec![shown.clone()],
            ..CorrectionPlan::new(
                Vec::new(), None, group, group, stroke.character.clone(), shown.character.clone(), UNSCORED_CORRECTION_CONFIDENCE, &application,
            )
        }));
        self.learning_prompt_after = None;
        self.pending_trigger_keycode = i64::from(stroke.keycode);
    }

    /// Whether a mention may begin where the quote is typed, and what says so (the log's `place`).
    ///
    /// After a caret move, a click, an erasure or a paste the keys say nothing of what stands before the caret, and the
    /// quote was taken for one at the start of the text: every quote put around written text came out as `@`, to be
    /// taken back with Pause one by one (Telegram logs, October and November 2026). A field that can be read tells:
    /// - any character right before the caret but a space or a line break means the quote closes a quotation
    ///   (`привет"`, `текст"` after a paste) or follows a bracket (`("`); when the key before the quote typed a space,
    ///   the keys say that already, and a field that does not show the space yet is not asked;
    /// - anything glued after the caret but a sign that ends a phrase (`MENTION_FOLLOWERS`) is the written text the
    ///   quote opens: `"привет мир`, `"(текст)`, `"«цитата»`;
    /// - with nothing glued on either side - the start of the line, after a space, between two spaces, before a
    ///   comma - a mention may begin, as before.
    ///
    /// The quote typed again where Backspace has just erased the `@` it showed is that place judged a moment ago: the
    /// list of people is opened again so, and a field still showing the `@` must not say otherwise. A field that cannot
    /// be read after a caret move leaves the quote alone, as `caret_unknown` does where no field is read at all; after a
    /// click, an erasure or Enter the keys say, as before.
    fn mention_place(&self, stroke: &Stroke, application: &str) -> (&'static str, bool) {
        if self.key_after_erased_mention {
            return ("mention_erased", true);
        }
        let Some((before, after)) = self.field_around_quote(stroke, application) else {
            return if self.caret_moved { ("caret_moved_unread", false) } else { ("keys", true) };
        };
        if self.character_before_key.is_empty() && before.chars().last().is_some_and(|character| !character.is_whitespace()) {
            ("text_before_caret", false)
        } else if after.chars().next().is_some_and(|character| !character.is_whitespace() && !MENTION_FOLLOWERS.contains(character)) {
            ("text_after_caret", false)
        } else {
            ("field", true)
        }
    }

    /// The text before and after the quote, as the field shows it; None where it cannot be read.
    fn field_around_quote(&self, stroke: &Stroke, application: &str) -> Option<(String, String)> {
        let reader = self.context_policy.reader.as_ref().filter(|_| self.flag("detection.context_read_field", false))?;
        let snapshot = reader.read(application, self.focus_or_zero())?;
        if snapshot.sensitive || snapshot.selection || snapshot.application != application {
            return None;
        }
        // The field is read as the key goes down, and the quote may not stand in it yet: then the caret is where it
        // goes. The keys typed after it may stand after it already, as after a word's first letter (`read_insertion`).
        let around = Self::typed_in_field(&snapshot, &stroke.character, &self.typed_ahead(std::slice::from_ref(stroke)));
        Some(around.unwrap_or((snapshot.before, snapshot.after)))
    }

    /// A key typed after the quote: the member list was not what came next.
    pub fn after_mention_head(&mut self, event: &Stroke, boundary: Option<&Stroke>) {
        if self.pending.as_ref().is_some_and(|pending| pending.mode == "mention_shown") {
            // Typed before the quote key came up: nothing was rewritten yet.
            self.log_pending_dropped("typing_continued");
            self.pending = None;
            return;
        }
        let Some(head) = self.mention_shown.clone() else {
            return;
        };
        if event.group != head.group {
            // The user switched the layout after the "@" and typed on: a name
            // in the other layout after a real "@" is exactly a mention.
            self.mention_shown = None;
            return;
        }
        self.hide_mention_head(&head, boundary, i64::from(event.keycode));
    }

    /// Whether the quote shown as `@` waits to be written back with the sign or the space typed after it: one more of
    /// them stands after that one, and goes with the same correction.
    pub fn sign_follows_quote(&self, event: &KeyEvent) -> bool {
        self.pending.as_ref().is_some_and(|pending| pending.mode == "mention_hidden" && pending.boundary.is_some()) && Self::safe_text_stroke(event)
    }

    /// The quote shown as `@`, and the correction that waits to write it back with the space or the signs typed after it.
    #[must_use]
    pub fn quote_waits(&self) -> Option<(Stroke, PlanRef)> {
        let waits = self.pending.as_ref().filter(|pending| pending.mode == "mention_hidden" && pending.boundary.is_some())?;
        Some((self.mention_shown.clone()?, waits.clone()))
    }

    /// Backspace took the last of what stands after the quote (`quote_waits`): the rest is written back with it, or the
    /// `@` is the last character again. The write-back dropped, the next letter began one that forgot what was left, and
    /// it erased as many characters too few.
    pub fn erase_after_quote(&mut self, shown: Stroke, waits: &PlanRef, trigger_keycode: i64) {
        let mut left = waits.trailing.clone();
        if let Some(last) = left.pop() {
            self.symbol_strokes.pop();
            self.pending = Some(waits.replaced_with(|plan| {
                plan.trailing = left;
                plan.boundary = Some(last);
            }));
            self.pending_trigger_keycode = trigger_keycode;
        } else {
            self.symbol_strokes = vec![shown];
        }
    }

    pub fn hide_mention_head(&mut self, head: &Stroke, boundary: Option<&Stroke>, trigger_keycode: i64) {
        if boundary.is_none() && self.pending.as_ref().is_some_and(|pending| pending.mode == "mention_hidden") {
            // Already waiting for the first letter to come up; it takes the
            // letters typed meanwhile along (maybe_execute_pending).
            return;
        }
        self.log_pending_dropped("mention_head_written_back");
        let strokes = self.strokes.clone();
        let application = self.backend.active_application();
        self.pending = Some(self.mention_write_back(head, &strokes, &[], boundary.cloned(), &application));
        self.learning_prompt_after = None;
        self.pending_trigger_keycode = trigger_keycode;
    }

    /// A paste the hook kept back while the `@` shown for a quote stood at the caret (`Shared::consumes_key`): what is
    /// pasted decides, as the word typed after the quote does.
    ///
    /// A name of Telegram (letters `a-z`, digits and underscores) pasted after the `@` is a mention, and the `@` stays.
    /// Anything else - a title, a phrase, Russian words, text with spaces, a clipboard that cannot be read or holds more
    /// than a name can - was pasted after a quote: the quote is written back before the window gets the paste. Pasted at
    /// once, `"` and Ctrl+V gave `@` and the title from the clipboard, and the quote had to be put back by hand before the
    /// paste.
    ///
    /// The paste goes on once every key is up, after the quote (`maybe_execute_pending`); with a modifier held on past
    /// the wait it goes on with the `@`, as it went before (`expire_deferred_action`).
    pub fn paste_after_mention(&mut self, event: &Stroke) {
        self.deferred_action = Some(event.clone());
        self.action_deadline = self.monotonic() + ACTION_TIMEOUT_SECONDS;
        self.late_letters_typed = 0;
        technical_event!(self.shared, "action_deferred", "key_name": event.key_name);
        // A space or a sign typed between them says it was a quote, and its key may not be up yet: the quote waits to be
        // written back with it.
        let written_back = self.quote_waits().is_some();
        let Some(head) = self.mention_shown.take() else {
            // The `@` went between the hook's answer and this key: the paste is one as any other.
            self.action_goes_on("no_mention");
            self.snippet_reset(false);
            self.clear_word(None, "modifier_shortcut");
            return;
        };
        let pasted = self.backend.read_clipboard_text(MENTION_PASTE_READ_MAX_CHARACTERS).ok();
        // A letter typed between the quote and the paste says as much as one typed after them: it was a quote. Written
        // back without the letter, the letter came back behind the pasted text, as the start of the word typed next.
        let typed = self.strokes.clone();
        let name = !written_back && typed.is_empty() && pasted.as_deref().is_some_and(Self::telegram_name);
        // The quote typed after the pasted text closes it, where the field cannot tell (`show_mention_head`).
        self.paste_tail = pasted.and_then(|text| text.chars().last()).map(String::from);
        technical_event!(self.shared, "mention_head_left", "reason": "paste", "quote_back": !name);
        if !name && !written_back {
            let application = self.backend.active_application();
            self.pending = Some(self.mention_write_back(&head, &typed, &[], None, &application));
            self.learning_prompt_after = None;
        }
    }

    /// Whether `text` is a username of Telegram: `a-z`, `0-9` and underscores, case aside
    /// (<https://telegram.org/faq>, «What can I use as my username?»).
    fn telegram_name(text: &str) -> bool {
        !text.is_empty() && text.chars().all(|character| character.is_ascii_alphanumeric() || character == '_')
    }

    /// The hook and the backend are told whether the `@` shown for a quote stands at the caret: a paste is kept back for
    /// `paste_after_mention` only while it does.
    pub fn sync_paste_kept(&mut self) {
        let shown = self.mention_shown.is_some();
        if shown != self.paste_kept {
            self.paste_kept = shown;
            self.shared.set_paste_kept(shown);
            self.backend.want_paste(shown);
        }
    }

    /// The plan that turns the shown `@` back into the quote, keeping what follows it.
    pub fn mention_write_back(&self, head: &Stroke, strokes: &[Stroke], trailing: &[Stroke], boundary: Option<Stroke>, application: &str) -> PlanRef {
        let head_group = i64::from(head.group);
        let shown_group = self.other_groups(head_group)[0];
        let head_key = std::slice::from_ref(head);
        let mut keys = vec![head.clone()];
        keys.extend(strokes.iter().cloned());
        let original = format!("{}{}", text_for_group(head_key, shown_group), text_for_group(strokes, head_group));
        let replacement = text_for_group(&keys, head_group);
        Arc::new(CorrectionPlan {
            mode: "mention_hidden",
            trailing: trailing.to_vec(),
            ..CorrectionPlan::new(keys, boundary, shown_group, head_group, original, replacement, UNSCORED_CORRECTION_CONFIDENCE, application)
        })
    }
}
