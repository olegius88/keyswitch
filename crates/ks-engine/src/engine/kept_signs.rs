//! The signs typed in the English layout the program left on.
//!
//! An English word of a Russian line is put into the English layout, and the layout stays there until a Russian word is known.
//! Whoever relies on the program goes on pressing the keys of the Russian signs: the comma, Shift+/, types `?`, and `PHP, но`
//! came out `PHP? но`. Of 2 400 messages with words of both scripts typed so, 404 were wrong by such a comma alone.
//!
//! Whoever forgot to switch believes the layout English, and means the `?`. What comes next tells the two apart: Enter sends a
//! question, and a layout picked by hand before the next word is that of a person who knows it. In 282 thousand messages a word
//! goes on after a comma 18 times as often as after a question mark where it is Russian, 59 times where it is English, and a
//! message ends with the question mark 62 times as often. So the sign goes with the next word: with the switch of a Russian one,
//! as soon as that is known, and at the end of one that stays English, where nobody but the program chose the layout.

use super::logging::technical_event;
use super::russian_signs::{literal, sign_in_both, typed_and_read};
use super::*;
use crate::constants::{ELLIPSIS_LENGTH, KEPT_SIGNS_AT_A_SPACE, KEPT_SIGNS_IN_ANY_LINE, KEPT_SIGNS_PLAN_MODE, OPENING_SIGNS, QUOTED_PHRASE_MAX_CHARACTERS, RUSSIAN_FULL_STOP, RUSSIAN_SIGNS_MIN_WORD_CHARACTERS, SIGNS_BEFORE_A_NAME};

impl EngineCore {
    /// Whether `group` is the English layout, put on in the window in front by the engine after a Russian one, and nobody has
    /// chosen a layout there since.
    pub(super) fn program_left_english(&self, group: i64) -> bool {
        self.left_by_program == Some(self.focus_or_zero()) && self.layout_name(group) == "us"
    }

    /// The line being typed, as the keys tell it.
    pub(super) fn line_typed(&self) -> String {
        self.context_policy.stream.text.rsplit(['\n', '\r']).next().unwrap_or_default().to_owned()
    }

    /// Whether a quotation is open on that line before what it ends with, just typed.
    pub(super) fn quotation_open_before(&self, typed: &str) -> bool {
        self.line_typed().strip_suffix(typed).is_some_and(|before| open_quote(before, ""))
    }

    /// Whether a quotation is open at the end of that line.
    pub(super) fn quotation_open(&self) -> bool {
        open_quote(&self.line_typed(), "")
    }

    /// Whether that line holds Russian letters.
    fn russian_line(&self) -> bool {
        self.line_typed().chars().any(|character| matches!(character, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'))
    }

    /// Whether no word of that line is one of English prose.
    fn line_of_names(&self) -> bool {
        self.of_names(&self.line_typed())
    }

    /// Whether no word of `line` is one of English prose: each is written in technical texts as often or more, or in neither.
    pub(super) fn of_names(&self, line: &str) -> bool {
        let prose = |tables: &TermTables, word: &str| {
            let word = pystr::casefold(word.trim_matches(|sign: char| !sign.is_alphanumeric()));
            tables.term("english").count(&word) > tables.term("latin").count(&word)
        };
        self.term_frequency().is_ok_and(|tables| !line.split_whitespace().any(|word| prose(&tables, word)))
    }

    /// Whether a remembered comma still stands right before what was typed since: in the same program, soon enough, and with its space.
    /// Another window forgets it with the rest of the text.
    fn comma_stands(&self, pending: &PendingBoundarySign, application: &str) -> bool {
        matches!(pending.kind, BoundarySignKind::Comma)
            && pending.space.is_some()
            && self.context_assists()
            && self.monotonic() <= pending.deadline
            && pending.application == application
    }

    /// The comma and its space before a word the early switch puts into the Russian layout, which go with it.
    pub(super) fn comma_before(&self, original: &str, replacement: &str, source_group: i64, application: &str) -> Strokes {
        let Some(pending) = self.pending_boundary_sign.as_ref().filter(|pending| self.comma_stands(pending, application)) else {
            return Vec::new();
        };
        let keys: Strokes = std::iter::once(&pending.sign).chain(&pending.space).cloned().collect();
        let stands = Self::boundary_sign_matches(pending.kind, replacement)
            && self.context_policy.stream.text.ends_with(&format!("{}{original}", text_for_group(&keys, source_group)));
        if stands { keys } else { Vec::new() }
    }

    /// The comma remembered before a token that ends at `boundary` as it was typed (`typed`), where the program left the English
    /// layout on: `nodemon? forever` is `nodemon, forever`. No plan while a word waits for this one, or where something else is
    /// planned; and a dash or a smile after the sign is no word that goes on after a comma (`Installed? - Fixed`, `why? :)`).
    pub(super) fn comma_before_kept(&mut self, pending: Option<&PendingBoundarySign>, typed: &[Stroke], boundary: &Stroke, application: &str) {
        if let Some(pending) = pending.filter(|pending| pending.returned && i64::from(boundary.group) == pending.target_group && self.pending.is_none()) {
            if let Some(plan) = self.comma_goes_on(pending, typed, pending.target_group, Some(boundary).filter(|boundary| !boundary.deferred)) {
                self.pending = Some(plan);
                self.learning_prompt_after = None;
                self.pending_trigger_keycode = i64::from(boundary.keycode);
            }
            return;
        }
        let Some(pending) = pending.filter(|pending| self.comma_stands(pending, application) && self.program_left_english(pending.source_group)) else {
            return;
        };
        let word = typed.iter().any(|stroke| stroke.character.chars().any(char::is_alphanumeric));
        // No line tells by its first words whether it will be a Russian one, but a list of names opens one: in 370 thousand messages with
        // words of both scripts a comma stands so before any Russian letter 242 times, before a small letter (`react, vue и`), a capital
        // (`Redis, Kafka и`) and a number alike, and a question mark never. In English prose it may be either (`how are you? i am fine`).
        let goes_on = self.line_of_names();
        if !word || self.pending.is_some() || self.context_waiting.is_some() || !(goes_on || self.russian_line()) {
            return;
        }
        let keys: Strokes = std::iter::once(&pending.sign).chain(&pending.space).chain(typed).cloned().collect();
        let shown = text_for_group(&keys, pending.source_group);
        // The signs after the token go with it, as they would alone (`kept_signs_at_end`).
        let ends = boundary.character == " " || boundary.deferred;
        let run = if ends { self.run_on_screen(boundary, [pending.source_group, pending.target_group]) } else { Vec::new() };
        let (token, after, target) = (text_for_group(typed, pending.source_group), run.len(), pending.target_group);
        let word = token.strip_suffix(&text_for_group(&run, pending.source_group)).unwrap_or(&token);
        let line = self.line_typed();
        let ended = Ended { token: word, opened: open_quote(line.strip_suffix(shown.get(pending.sign.character.len()..).unwrap_or_default()).unwrap_or(&line), word), action: boundary.deferred };
        let place = |index: usize| index == 0 || (index >= keys.len() - after && ended.wrong(&keys[keys.len() - after..], index + after - keys.len(), target));
        let meant: String = keys.iter().enumerate().map(|(index, stroke)| if place(index) { literal(stroke, target).character.clone() } else { stroke.character_for(pending.source_group.to::<i32>()).to_owned() }).collect();
        self.plan_kept_signs(keys, shown, meant, pending.source_group, boundary, application);
    }

    /// A letter or a digit (`key`) of the word after a comma that stands as `?`, in the Russian layout given back: a small letter or a number
    /// goes on with the sentence, and `docker? п` is `docker, п` at once, not when that word ends; so does a word that has become English,
    /// `HTML? CS`. In 32 thousand messages with Russian text a comma stands so after an English word before a small Russian letter 2 979 times
    /// and a question mark 27, before an English capital 307 and 10; before a Russian capital 24 and 116, and at the end of the text 10 and 807.
    pub(super) fn comma_before_a_word_begun(&mut self, key: &Stroke) {
        let Some(pending) = self.pending_boundary_sign.clone().filter(|_| self.pending.is_none()) else { return };
        if let Some(plan) = self.comma_goes_on(&pending, &self.strokes, i64::from(key.group), None) {
            // The comma is let go as this is typed (`is_of_the_comma`).
            self.pending = Some(plan);
            self.learning_prompt_after = None;
            self.pending_trigger_keycode = i64::from(key.keycode);
        }
    }

    /// The plan that puts the comma remembered as `pending` before the word `typed` in the layout `on`, with the key that ended it (`closing`).
    fn comma_goes_on(&self, pending: &PendingBoundarySign, typed: &[Stroke], on: i64, closing: Option<&Stroke>) -> Option<PlanRef> {
        let application = self.backend.active_application();
        let word = text_for_group(typed, on);
        let goes_on = if on == pending.target_group { word.starts_with(|first: char| first.is_lowercase() || first.is_ascii_digit()) } else { self.program_left_english(on) };
        let line = self.line_typed();
        let key_here = |character: char| self.backend.letter_key(on.to::<i32>(), character).map(key_of);
        // The comma, and what opens a quotation or a bracket between it and the word.
        let keys_between = |before: &str| {
            let ended = before.trim_end_matches(OPENING_SIGNS);
            let opened = before.strip_prefix(ended).filter(|_| ended.ends_with(&format!("{} ", pending.sign.character)));
            opened.and_then(|opened| std::iter::once(',').chain(opened.chars()).map(key_here).collect::<Option<Strokes>>())
        };
        let before = line.strip_suffix(&format!("{word}{}", closing.map_or("", |key| key.character.as_str())));
        let mut between = before.filter(|_| pending.returned && goes_on && self.comma_stands(pending, &application)).and_then(keys_between)?;
        let comma = between.remove(0);
        let after: Strokes = pending.space.iter().map(|space| literal(space, on)).chain(between).chain(typed.iter().cloned()).collect();
        // The word before the comma, with it: what undo finds past the word begun.
        let is_it = |sign: &Stroke| sign.keycode == pending.sign.keycode || sign.character == pending.sign.character;
        let whole = self.last_correction.as_ref().filter(|last| last.boundary.is_some() && last.trailing.last().is_some_and(is_it));
        let whole = whole.map(|last| {
            last.replaced_with(|last| {
                last.trailing.pop();
                last.trailing.push(literal(&pending.sign, pending.target_group));
            })
        });
        let with = |sign: &Stroke| -> Strokes { std::iter::once(sign).chain(&after).cloned().collect() };
        let text = text_for_group(&after, on);
        technical_event!(self.shared, "comma_goes_on", "ended": closing.is_some(), "application": application);
        Some(Arc::new(CorrectionPlan {
            automatic: true,
            mode: KEPT_SIGNS_PLAN_MODE,
            context_field: self.context_field_id(),
            replaced_strokes: with(&pending.sign),
            signs_of: whole.filter(|_| closing.is_none()),
            ..CorrectionPlan::new(with(&comma), closing.cloned(), on, on, format!("{}{text}", pending.sign.character), format!(",{text}"), UNSCORED_CORRECTION_CONFIDENCE, &application)
        }))
    }

    /// The comma remembered as `pending` goes in with the word after it that ends here and becomes English (`HTML? Qt ` typed `HTML? Йе `):
    /// the plan of the word, with both. So it does with the signs after a word that has become English (`HTML? CSS/ ` typed `HTML? СЫЫ. `).
    /// What Pause and undo take back is the word.
    pub(super) fn comma_with_the_word(&mut self, pending: Option<&PendingBoundarySign>, boundary: &Stroke, application: &str) {
        let Some(pending) = pending.filter(|pending| pending.returned && self.comma_stands(pending, application)) else { return };
        let english = pending.source_group;
        let of_signs = self.pending.clone().filter(|plan| plan.source_group == english && plan.target_group == english);
        if let Some((plan, whole)) = of_signs.and_then(|plan| plan.signs_of.clone().map(|whole| (plan, whole))) {
            let word = std::iter::once(&pending.sign).chain(&pending.space).chain(&whole.strokes).map(|key| literal(key, english));
            let keys: Strokes = word.chain(plan.strokes.iter().cloned()).collect();
            let (shown, meant) = (format!("{} {}{}", pending.sign.character, whole.replacement, plan.original), format!(", {}{}", whole.replacement, plan.replacement));
            self.pending = None;
            self.plan_kept_signs(keys, shown, meant, english, boundary, application);
            self.pending = Some(self.pending.take().map_or(plan, |both| both.replaced_with(|both| both.signs_of = Some(whole))));
            return;
        }
        let Some(word) = self.pending.clone().filter(|plan| (plan.source_group, plan.target_group) == (pending.target_group, english)) else { return };
        let end: String = word.trailing.iter().chain(word.boundary.iter().filter(|boundary| !boundary.deferred)).map(|key| key.character.as_str()).collect();
        let stands = self.line_typed().ends_with(&format!("{} {}{end}", pending.sign.character, word.original));
        let comma = self.backend.letter_key(word.target_group.to::<i32>(), ',').map(key_of).filter(|_| stands);
        let (Some(comma), Some(space)) = (comma, pending.space.as_ref()) else { return };
        let with = |sign: &Stroke| -> Strokes { [sign, space].into_iter().chain(&word.strokes).cloned().collect() };
        self.pending = Some(word.replaced_with(|plan| {
            plan.replaced_strokes = with(&pending.sign);
            plan.strokes = with(&comma);
            plan.original = format!("{} {}", pending.sign.character, word.original);
            plan.replacement = format!(", {}", word.replacement);
            plan.signs_of = Some(word.clone());
        }));
    }

    /// Whether `plan` puts in the comma that is remembered (`comma_goes_on`).
    pub(super) fn is_of_the_comma(&self, plan: &PlanRef) -> bool {
        let sign = self.pending_boundary_sign.as_ref().map(|pending| &pending.sign);
        plan.mode == KEPT_SIGNS_PLAN_MODE && sign.zip(plan.replaced_strokes.first()).is_some_and(|(sign, first)| Arc::ptr_eq(sign, first))
    }

    /// Whether the comma that waits for the next word goes on waiting past `sign`, which opens a quotation or a bracket before it.
    pub(super) fn comma_waits_past(&self, sign: &Stroke) -> bool {
        self.pending_boundary_sign.as_ref().is_some_and(|pending| pending.returned) && sign.character.starts_with(OPENING_SIGNS)
    }

    /// The run of signs before the key that ends it, each as it stands on the screen, in either layout: one that closed a quotation
    /// stayed as typed when its word went into the English layout, the next typed `/` for the full stop. Nothing where the screen
    /// shows something else.
    fn run_on_screen(&self, closing: &Stroke, groups: [i64; 2]) -> Strokes {
        let line = self.line_typed();
        let end = if closing.deferred { "" } else { closing.character.as_str() };
        let shown: Vec<char> = line.strip_suffix(end).unwrap_or_default().chars().rev().take(self.sign_run.len()).collect();
        let standing = |(sign, character): (&Stroke, &char)| groups.iter().map(|&group| literal(sign, group)).find(|sign| sign.character.chars().eq(std::iter::once(*character)));
        let run: Option<Strokes> = self.sign_run.iter().zip(shown.iter().rev()).map(standing).collect();
        run.filter(|run| run.len() == self.sign_run.len()).unwrap_or_default()
    }

    /// The plan that types the signs among `keys` again as `meant`, the words in it left as they stand (`shown`). The layout stays, and
    /// every sign goes by the key that types it there: the comma of the English layout is a key of its own. A correction types
    /// the keys of one layout alone.
    fn plan_kept_signs(&mut self, keys: Strokes, shown: String, meant: String, group: i64, boundary: &Stroke, application: &str) {
        let closing = (!boundary.deferred).then(|| boundary.clone());
        let end = closing.as_ref().map_or("", |boundary| boundary.character.as_str());
        if !self.context_policy.stream.text.ends_with(&format!("{shown}{end}")) {
            return;
        }
        let key = |(stroke, character): (&Stroke, char)| {
            let stands = stroke.character_for(group.to::<i32>()).chars().eq(std::iter::once(character));
            if stands { Some(stroke.clone()) } else { self.backend.letter_key(group.to::<i32>(), character).map(key_of) }
        };
        let Some(typed_again) = keys.iter().zip(meant.chars()).map(key).collect::<Option<Strokes>>() else { return };
        technical_event!(self.shared, "kept_signs_scheduled", "characters": pystr::len(&shown), "application": application);
        self.pending = Some(Arc::new(CorrectionPlan {
            automatic: true,
            mode: KEPT_SIGNS_PLAN_MODE,
            context_field: self.context_field_id(),
            replaced_strokes: keys,
            ..CorrectionPlan::new(typed_again, closing, group, group, shown, meant, UNSCORED_CORRECTION_CONFIDENCE, application)
        }));
        self.learning_prompt_after = None;
        self.pending_trigger_keycode = i64::from(boundary.keycode);
    }

    /// The signs that end `strokes`, a Russian word begun in the English layout (`origin`) whose early switch left before them: their keys type
    /// letters since (`rfr,` came out as `какб`). Where no text writes the word with those letters and the word before them is one, they are
    /// typed again as the signs they were pressed for; any other word ends with the letter it shows. The key of the full stop types `ю`, with
    /// which too many forms end that no lexicon holds (`канифолью`): it is a sign in an ellipsis alone.
    pub(super) fn signs_of_the_layout_left(&mut self, strokes: &[Stroke], origin: i64, boundary: &Stroke, application: &str) -> EngineResult<()> {
        let group = self.source_group;
        let letters = strokes.iter().rposition(|stroke| pystr::isalpha(stroke.character_for(origin.to::<i32>()))).map_or(0, |last| last + 1);
        let (word, whole) = (text_for_group(&strokes[..letters], group), text_for_group(strokes, group));
        if self.pending.is_some() || self.layout_name(origin) != "us" || letters < RUSSIAN_SIGNS_MIN_WORD_CHARACTERS || letters == strokes.len() || !pystr::isalpha(&whole) {
            return Ok(());
        }
        let signs = text_for_group(&strokes[letters..], origin);
        let ellipsis = signs.len() >= ELLIPSIS_LENGTH && signs.chars().all(|sign| sign == '.');
        if (ellipsis || signs.chars().all(|sign| matches!(sign, ',' | ';' | ':'))) && self.word_of_its_language(group, &word)? && !self.written_as_typed(group, &whole)? {
            self.plan_kept_signs(strokes.to_vec(), whole, word + &signs, group, boundary, application);
        }
        Ok(())
    }

    /// A version after an English word, typed with the full stops of the Russian layout where the program left the English one on:
    /// `Qt 5/8` is `Qt 5.8`. In 370 thousand messages the number after an English word holds a full stop 535 times and a slash 8 times, so in a
    /// line with no Russian letter yet too: `python 3/12` opens one.
    pub(super) fn version_with_stops(&mut self, typed: &[Stroke], boundary: &Stroke, application: &str) {
        let group = i64::from(boundary.group);
        let Some(&target) = self.other_groups(group).first().filter(|_| self.pending.is_none() && self.program_left_english(group)) else { return };
        let shown = text_for_group(typed, group);
        let stops = text_for_group(typed, target);
        let number = stops.trim_end_matches(RUSSIAN_FULL_STOP);
        let numbers = number.contains(RUSSIAN_FULL_STOP) && number.split(RUSSIAN_FULL_STOP).all(|part| !part.is_empty() && part.chars().all(|character| character.is_ascii_digit()));
        let line = self.line_typed();
        let closing = if boundary.deferred { "" } else { boundary.character.as_str() };
        let after_name = line.strip_suffix(&format!(" {shown}{closing}")).is_some_and(|before| before.ends_with(|character: char| character.is_ascii_alphabetic()));
        if numbers && after_name {
            self.sign_run = Vec::new();
            self.context_waiting = None;
            self.plan_kept_signs(typed.to_vec(), shown, stops, group, boundary, application);
        }
    }

    /// The sign typed in the Russian layout right before a word that is English (`SIGNS_BEFORE_A_NAME`), which goes with it.
    pub(super) fn sign_before_name(&self, source_group: i64, target_group: i64) -> Strokes {
        let sign = |stroke: &Stroke| i64::from(stroke.group) == source_group && SIGNS_BEFORE_A_NAME.contains(&typed_and_read(stroke, target_group));
        match self.signs_before_word() {
            [stroke] if sign(stroke) => vec![stroke.clone()],
            // `$(npm` and `$(this)`: the bracket is the same key in either layout.
            [stroke, bracket] if sign(stroke) && typed_and_read(bracket, target_group) == ("(", "(") => vec![stroke.clone(), bracket.clone()],
            _ => Vec::new(),
        }
    }

    /// The slash before a word that ends with one, both typed as the full stop of the Russian layout: `.мфк.` is `/var/`. Whoever pressed
    /// the key of the English slash after the word pressed it before the word too. `opened` are the signs before the first letter.
    pub(super) fn slash_before(plan: &PlanRef, opened: &[Stroke]) -> Option<Stroke> {
        let [sign] = opened else { return None };
        let slash = |stroke: &Stroke| stroke.character_for(plan.source_group.to::<i32>()) == RUSSIAN_FULL_STOP && stroke.character_for(plan.target_group.to::<i32>()) == "/";
        let closed = plan.sign_replayed && plan.strokes.last().is_some_and(slash);
        (closed && slash(sign)).then(|| sign.clone())
    }

    /// The slash that opens a path, typed as the full stop of the Russian layout before the switch: `.var/log` is `/var/log`, whose other
    /// slash came by the same key. `opened` are the signs before the first letter.
    pub(super) fn path_opened(&mut self, opened: &[Stroke], typed: &[Stroke], boundary: &Stroke, application: &str) {
        let group = i64::from(typed.last().map_or(-1, |stroke| stroke.group));
        let [sign] = opened else { return };
        let (rest, slash) = (text_for_group(typed, group), sign.character_for(group.to::<i32>()));
        if self.pending.is_some() || self.context_waiting.is_some() || !self.program_left_english(group) || sign.character != RUSSIAN_FULL_STOP || slash != "/" || !rest.trim_end_matches('/').contains('/') {
            return;
        }
        let keys: Strokes = std::iter::once(sign).chain(typed).cloned().collect();
        let (shown, meant) = (format!("{RUSSIAN_FULL_STOP}{rest}"), format!("{slash}{rest}"));
        self.plan_kept_signs(keys, shown, meant, group, boundary, application);
    }

    /// Follows the run of signs a token ends with (`sign_run`).
    pub(super) fn note_sign_run(&mut self, event: &Stroke) {
        if event.character == " " {
            return;
        }
        if !sign_in_both(event, [0, 1]) || pystr::isspace(&self.character_before_key) {
            self.sign_run = Vec::new();
        }
        if sign_in_both(event, [0, 1]) {
            self.sign_run.push(event.clone());
        }
    }

    /// A space, or an Enter kept back, after the signs of a token typed while the English layout was the program's: those of them
    /// the Russian layout means otherwise are typed again (`KEPT_SIGNS_AT_A_SPACE`), and the slash as the full stop, unless the
    /// token is a path, with a slash in it: after a name with `_`, `:` or `@` a full stop stands 300 times as often. The comma waits
    /// for the next word.
    ///
    /// A word or a phrase between two `@` is a quotation whose quotes came out by their key of the English layout, the first of them where
    /// an early switch took it for a mention (`"docker"`, `"Power Style"` in Telegram): both are typed again, with what stands between them.
    /// One with a quote in it (`@"text"`) is code.
    pub(super) fn kept_signs_at_end(&mut self, event: &Stroke, application: &str) {
        if !(event.character == " " || event.deferred) || !self.flag("enabled", true) || !self.boundary_enabled(event) || self.signs_typed_anew() {
            return;
        }
        let group = i64::from(event.group);
        let target = self.other_groups(group).first().copied().filter(|_| self.program_left_english(group));
        let run = target.map_or_else(Vec::new, |target| self.run_on_screen(event, [group, target]));
        self.sign_run = Vec::new();
        let Some(target) = target.filter(|_| !run.is_empty() && self.pending.is_none()) else { return };
        let shown: String = run.iter().map(|sign| sign.character.as_str()).collect();
        let line = self.line_typed();
        let before = line.trim_end_matches(' ').strip_suffix(shown.as_str()).unwrap_or_default();
        let token = before.rsplit(char::is_whitespace).next().unwrap_or_default();
        let quote = |sign: &Stroke| sign.character == "@" && literal(sign, target).character == "\"";
        let quotation = quotation_as_a_mention(before);
        let quoted = if run.iter().any(quote) { quotation.strip_prefix('@') } else { None };
        let token = if quoted.is_some() { quotation } else { token };
        let ended = Ended { token, opened: quoted.is_some() || open_quote(before.strip_suffix(token).unwrap_or_default(), token), action: event.deferred };
        // Whoever forgot to switch before an English line means the signs of its layout, and no line tells that by its first words. Of
        // these four none ends a word there: in 280 thousand messages a word before any Russian letter ends with a colon 1 366 times as
        // often as with `^`, with a semicolon 68 times as often as with `$`, with a quote 41 times as often as with `@`, and with a question
        // mark 18 times in 370 thousand and never with `&` (`how are you? I am fine` came out as `how are you& I am fine`).
        let russian = self.russian_line();
        let wrong = |index: usize| ended.wrong(&run, index, target) && (russian || KEPT_SIGNS_IN_ANY_LINE.contains(&run[index].character_for(target.to::<i32>())));
        let Some(first) = (0..run.len()).find(|&index| wrong(index)) else { return };
        self.context_waiting = None;
        let word: Option<Strokes> = quoted.and_then(|_| token.chars().map(|character| self.backend.letter_key(group.to::<i32>(), character).map(key_of)).collect());
        let first = if word.is_some() { 0 } else { first };
        let keys = run[first..].to_vec();
        let shown: String = keys.iter().map(|sign| sign.character.as_str()).collect();
        let meant: String = keys.iter().enumerate().map(|(index, stroke)| if wrong(first + index) { literal(stroke, target).character.clone() } else { stroke.character.clone() }).collect();
        if let (Some(keys_before), Some(word)) = (word, quoted) {
            self.plan_kept_signs([keys_before, keys].concat(), format!("{token}{shown}"), format!("\"{word}{meant}"), group, event, application);
        } else {
            self.plan_kept_signs(keys, shown, meant, group, event, application);
        }
    }

    /// Whether `after`, the keys typed since the last correction, close a quotation whose first quote came out as `@`.
    pub(super) fn closes_a_mention(&self, after: &[Stroke]) -> bool {
        let quote = |sign: &Stroke| sign.character == "@" && self.other_groups(i64::from(sign.group)).first().is_some_and(|&target| sign.character_for(target.to::<i32>()) == "\"");
        let signs: String = after.iter().map(|sign| sign.character.as_str()).collect();
        after.iter().any(quote) && self.line_typed().strip_suffix(signs.as_str()).is_some_and(|before| quotation_as_a_mention(before).starts_with('@'))
    }

    /// The comma typed again as `?` with the word a sign ended (`replay_sign_with_word`): it is remembered as one typed after the
    /// word is.
    pub(super) fn remember_replayed_comma(&mut self, application: &str) {
        let replayed = self.pending.as_ref().filter(|plan| plan.sign_replayed && plan.automatic);
        let sign = replayed.and_then(|plan| Some((literal(plan.strokes.last()?, plan.target_group), [plan.target_group, plan.source_group])));
        let comma = |sign: &Stroke, typed_in: i64| (sign.character.as_str(), sign.character_for(typed_in.to::<i32>())) == ("?", ",");
        if let Some((sign, groups)) = sign.filter(|(sign, groups)| comma(sign, groups[1])) {
            self.remember_sign(BoundarySignKind::Comma, sign, None, groups, application);
        }
    }

    /// The comma after a bracket or a quote that closes a token (`foo(),`) or after a space, typed where the program left the English layout on.
    pub(super) fn remember_comma_after_sign(&mut self, event: &Stroke, application: &str) {
        let group = i64::from(event.group);
        let Some(&target) = self.other_groups(group).first().filter(|_| self.program_left_english(group)) else { return };
        if event.character == "?" && event.character_for(target.to::<i32>()) == "," {
            self.remember_sign(BoundarySignKind::Comma, event.clone(), None, [group, target], application);
        }
    }
}

/// The last word of `before`, or the words from the `@` that begins one of them on, where all of them are typed in the English layout and no
/// quote stands among them: a sign pressed right against the last one by the key of that `@` closes a quotation.
fn quotation_as_a_mention(before: &str) -> &str {
    let begins = |at: usize| before.get(..at).is_some_and(|text| text.is_empty() || text.ends_with(char::is_whitespace));
    let phrase = before.rfind('@').filter(|at| begins(*at)).and_then(|at| before.get(at..));
    let english = |text: &str| text.chars().all(|character| character.is_ascii_graphic() || character == ' ') && !text.contains('"') && pystr::len(text) <= QUOTED_PHRASE_MAX_CHARACTERS;
    phrase.filter(|text| english(text)).unwrap_or_else(|| before.rsplit(char::is_whitespace).next().unwrap_or_default())
}

/// Whether a quotation is open where a token begins: an odd number of `"` before it, or one at its start.
fn open_quote(before: &str, token: &str) -> bool {
    (before.matches('"').count() + token.matches('"').count()) % 2 == 1
}

/// Whether a token is the start of an address (`https:`) or a host with its port (`localhost:8080`): the slash after it is one.
fn begins_an_address(token: &str) -> bool {
    token.rsplit_once(':').is_some_and(|(_, port)| port.chars().all(|character| character.is_ascii_digit()))
}

/// Whether a token is two names with a slash between them (`async/await`, `gnu/linux`), and no path or site. At the end of a message a full
/// stop follows such a pair 440 times in the messages of developers counted, and a slash of its own 15; before a small letter, where a
/// folder is named, it is the other way about.
fn two_names(token: &str) -> bool {
    token.split_once('/').is_some_and(|(one, other)| [one, other].iter().all(|name| name.starts_with(char::is_alphanumeric) && !name.contains(['/', '.', ':'])))
}

/// A token of the English layout and what ended it.
struct Ended<'a> {
    /// The token without the signs after it; empty where they stand alone.
    token: &'a str,
    /// A quotation is open before the signs.
    opened: bool,
    /// Enter or Tab came after them, not a space.
    action: bool,
}

impl Ended<'_> {
    /// Whether the sign at a place of the run `signs` is one the Russian layout (`target`) means otherwise: a question mark, a colon or a
    /// semicolon after a word, the quote that closes a quotation, a full stop after anything but a path or an address (`C:/`, `https://`,
    /// `localhost:8080/`; `two_names` at the end of the message are none), three full stops in a row, a question mark alone at the end of the message, and a colon or a semicolon that
    /// begins a smile, the colon by itself too. A dollar after a number is a
    /// price, and a per cent sign is one. The comma is one of these signs in the Russian layout of macOS, on the key of `^`; elsewhere it
    /// comes as a question mark, which only the word after it tells from one.
    fn wrong(&self, signs: &[Stroke], place: usize, target: i64) -> bool {
        let sign = &signs[place];
        let meant = sign.character_for(target.to::<i32>());
        if meant == sign.character {
            return false;
        }
        let characters = self.token.chars().filter(char::is_ascii_alphanumeric).count();
        // A smile (`:)`, `;-)`) or a colon by itself.
        let face = self.token.is_empty() && place == 0 && signs[1..].iter().all(|sign| matches!(sign.character.as_str(), "-" | "(" | ")"));
        let after_number = place == 0 && characters > 0 && self.token.chars().filter(char::is_ascii_alphanumeric).all(|character| character.is_ascii_digit());
        match meant {
            RUSSIAN_FULL_STOP => {
                let stop = |sign: &&Stroke| sign.character_for(target.to::<i32>()) == RUSSIAN_FULL_STOP;
                let in_a_row = signs[place..].iter().take_while(stop).count() + signs[..place].iter().rev().take_while(stop).count();
                !begins_an_address(self.token) && (in_a_row >= ELLIPSIS_LENGTH || (in_a_row == 1 && characters > 0 && (!self.token.contains('/') || (self.action && two_names(self.token)))))
            }
            "\"" => self.opened,
            ":" if face => true,
            ";" if face => signs.len() > 1,
            ";" => characters >= RUSSIAN_SIGNS_MIN_WORD_CHARACTERS && !after_number,
            "," => characters > 0 && sign.character != "?",
            ":" if after_number && sign.character == "%" => false,
            "?" if self.token.is_empty() => self.action && signs.len() == 1,
            meant => characters >= RUSSIAN_SIGNS_MIN_WORD_CHARACTERS && KEPT_SIGNS_AT_A_SPACE.contains(&meant),
        }
    }
}
