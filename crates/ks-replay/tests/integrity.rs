//! The text stays the user's. A person types sentences in two languages on a model of a desktop that behaves as the real
//! ones do: every key goes to the window as it is pressed, the engine learns of it through a queue and may be several keys
//! behind, a correction is typed over what the window already shows, keys pressed while it is typed are kept back and
//! typed after it, an Enter waits for its correction. The window remembers which key typed each character, so every
//! correction is checked as it lands: it may erase only the keys it types again, in the same order. What else must hold:
//! nothing is typed into a password field, nothing stays held once the person stops, and the engine ends up knowing the
//! layout the keyboard is in.
//!
//! The hook of the model answers a key as the Windows one does (`ks-win`, `answer_native` and `release_input`): what it
//! keeps back while a correction is typed or an Enter waits, which key-ups pass at once, and where a second Enter among
//! the keys typed again stops them. With `holds` off it is the hook of X11, which only watches: every key has reached the
//! window by the time the engine hears of it, but for an Enter the engine has asked for (`want_enter`). That one takes the
//! keyboards with it: the window and the engine hear of no key behind it, a release neither, until it is answered.
#![cfg(any(not(debug_assertions), coverage))]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ks_backend::constants::{ALT_MASK, CONTROL_MASK, PASTE_CHORDS, SHIFT_MASK};
use ks_backend::selected_text::{RefusalReason, ReportedSelection, SelectedText, SelectionError, SelectionRefused};
use ks_backend::TextExpansion;
use ks_config::constants::DETECTION_LAYOUT_BACK;
use ks_config::logsetup::{LocalTime, set_local_clock};
use ks_config::selection_commands::{PendingSelection, SelectionCommand};
use ks_config::snippets::{SnippetStore, render_snippet};
use ks_context::constants::TYPO_MAX_SLIPS;
use ks_backend::{BackendError, BackendProbe, FieldContext, FieldReader, FieldRole, FocusInfo, Injection, InputBackend, KeyDisposition, KeyEvent, KeyFilter, KeyListener};
use ks_engine::engine::{CorrectionPlan, EngineCore, QueueItem, Strokes};
use ks_replay::harness::{Bundle, FakeClock, KEYS, PAUSE_KEYCODE};

/// An Enter or Tab kept back is answered well within this once every key is up.
const SLOW_ANSWER_SECONDS: f64 = 1.0;
const F5_KEYCODE: u32 = 171;
const SHIFT_RIGHT_KEYCODE: u32 = 151;
const CONTROL_RIGHT_KEYCODE: u32 = 138;
const SHIFT_KEYCODE: u32 = 150;
const CONTROL_KEYCODE: u32 = 137;
const ALT_KEYCODE: u32 = 164;
const BACKSPACE_KEYCODE: u32 = 122;
const RETURN_KEYCODE: u32 = 136;
const TAB_KEYCODE: u32 = 123;
const ESCAPE_KEYCODE: u32 = 109;
const LEFT_KEYCODE: u32 = 113;
const RIGHT_KEYCODE: u32 = 114;
const HOME_KEYCODE: u32 = 110;
const END_KEYCODE: u32 = 115;
const DELETE_KEYCODE: u32 = 119;
const MILLISECONDS_PER_SECOND: f64 = 1000.0;
/// How long the person stays away at the end of a walk: longer than every timer of the engine.
const SETTLE_SECONDS: f64 = 8.0;
const TIMER_STEP_SECONDS: f64 = 0.05;
const JOURNAL_LINES: usize = 60;

/// How many slips lie between `rows` cells of the window and `columns` keys typed over them, `same` telling which key is the person's
/// own: a key left out, one too many, another one, two that changed places.
fn slips_between(rows: usize, columns: usize, same: impl Fn(usize, usize) -> bool) -> usize {
    let mut table = vec![vec![0; columns + 1]; rows + 1];
    for row in 0..=rows {
        for column in 0..=columns {
            table[row][column] = if row == 0 || column == 0 {
                row + column
            } else {
                let straight = table[row - 1][column - 1] + usize::from(!same(row - 1, column - 1));
                let least = straight.min(table[row - 1][column] + 1).min(table[row][column - 1] + 1);
                let swapped = row > 1 && column > 1 && same(row - 1, column - 2) && same(row - 2, column - 1);
                if swapped { least.min(table[row - 2][column - 2] + 1) } else { least }
            };
        }
    }
    table[rows][columns]
}

/// A small generator with a fixed start: the walk must be the same on every machine.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(limit).expect("small")).expect("small")
    }

    fn of<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    fn one_in(&mut self, odds: usize) -> bool {
        self.below(odds) == 0
    }

    /// Seconds from `least` to `most`, in steps of a millisecond.
    fn seconds(&mut self, least: f64, most: f64) -> f64 {
        let steps = ((most - least) * MILLISECONDS_PER_SECOND).round().max(1.0);
        let step = f64::from(u32::try_from(self.next() % 1_000_000).expect("small"));
        least + (step % steps) / MILLISECONDS_PER_SECOND
    }
}

/// The key that typed a character: its place on the keyboard and whether Shift was down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Origin {
    keycode: u32,
    shift: bool,
}

#[derive(Clone, Copy, Debug)]
struct Cell {
    character: char,
    /// None for text the person did not type key by key: it was pasted.
    origin: Option<Origin>,
}

/// A key as the keyboard sends it, before any layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Raw {
    pressed: bool,
    keycode: u32,
    /// The name of a key that types no text; empty for a text key.
    name: &'static str,
}

/// What a text key types in each layout, by its place and Shift.
fn characters_of(keycode: u32, shift: bool) -> Option<[char; 2]> {
    KEYS.iter().find(|key| key.keycode == keycode && key.shift == shift).map(|key| key.characters)
}

/// The key that types `character` in `layout`.
fn key_for(character: char, layout: usize) -> Option<Origin> {
    KEYS.iter().find(|key| key.characters[layout] == character).map(|key| Origin { keycode: key.keycode, shift: key.shift })
}

/// Everything the person does, in order.
#[derive(Clone, Copy, Debug)]
enum Act {
    Key(Raw),
    /// The person stops for so long.
    Wait(f64),
    /// A click in the field: the caret goes to the end or somewhere into the text.
    Click,
    /// The person switches the layout with the system's own keys.
    Layout,
    /// Another window comes to the front, with an empty field.
    Window,
    /// Another window with a password field.
    Password,
    /// Control+V: the window takes this text in at the caret.
    Paste(&'static str),
    /// From now on the reader shows the field this many characters behind the keys.
    Lag(usize),
    /// The next correction fails as it does when the window goes away under it: nothing is typed.
    Fail,
    /// Another program comes to the front with an empty field.
    Program(&'static str),
    /// Another program types this text (remote control, a macro).
    Foreign(&'static str),
}

struct DeskState {
    cells: Vec<Cell>,
    caret: usize,
    /// The window of a wide walk (`Walk::wide`): it selects text, and takes Shift+Enter for a new line.
    wide: bool,
    /// Where the selection was begun; the caret is its other end.
    anchor: Option<usize>,
    /// The engine asked the X11 hook to keep the next Tab, the next paste, or the next Enter, from the window.
    tab_wanted: bool,
    paste_wanted: bool,
    enter_wanted: bool,
    /// The server gives the X11 hook no keyboard: every Enter is the window's at once.
    enter_refused: bool,
    /// Whether the next Enter was asked for as the engine first read the field.
    enter_wanted_at_read: Option<bool>,
    /// Shift, Ctrl and Alt as they were when the key now kept back was pressed.
    deferred_with: (bool, bool, bool),
    /// The hook keeps KeySwitch's own hotkeys from the window, as the one of macOS does.
    swallows: bool,
    /// The field tells what is selected in it, and keeps the text put in place of a selection selected.
    reports_selection: bool,
    reselects: bool,
    /// The texts of the abbreviations, those with a date or the clipboard in them by their ends.
    texts: Vec<String>,
    expansions: usize,
    selections: usize,
    /// The correction just typed went into an excluded program: whose it was is known once the engine is back.
    typed_in_excluded: bool,
    /// What the engine last read from the clipboard.
    clip_read: &'static str,
    /// The field in front hides what is typed into it: a password field.
    masked: bool,
    group: i32,
    window: i64,
    /// Whether the hook names the window a key is on its way to (`KeyEvent::window`).
    names_window: bool,
    /// The window in front before this one, and how many of the next presses the hook still takes for keys of it: a
    /// hook may learn of the window in front on another way than of the keys, a moment late.
    window_before: i64,
    presses_behind: usize,
    /// The hook can keep keys from the window (Windows, macOS, Wayland); false is X11, which only watches.
    holds: bool,
    /// The person's next keys may reach the window while a correction is made ready, ahead of its first Backspace.
    overtaken: bool,
    /// A correction may be typed while letters are held.
    rolls: bool,
    /// The keys pressed so far that edit, and how many they were as the correction under way began (`X11Backend`, `hold`).
    edits: usize,
    edits_at_hold: usize,
    /// The desktop keeps the layout: switched for a correction that such a key came ahead of, it stays so until the release.
    keeps_layout: bool,
    /// The layout as the hold under way began, and what had been typed for the person by then (`typed_for_person`).
    before_hold: Option<(i32, usize)>,
    holding: bool,
    held: VecDeque<Raw>,
    deferred: Option<Raw>,
    /// The keys that went down past the hook and have not come up.
    down: BTreeSet<u32>,
    /// The keys the hook kept from the window: their releases are kept too.
    consumed: BTreeSet<u32>,
    /// The keys that were down when an Enter was kept back: their releases belong before it.
    action_prior: BTreeSet<u32>,
    shift: bool,
    control: bool,
    alt: bool,
    /// What the person does next. A correction takes the next keys from here: they are pressed while it is typed.
    acts: VecDeque<Act>,
    dice: Dice,
    clipboard: &'static str,
    /// The engine reads the field, so it knows a password field for one.
    read: bool,
    typos: bool,
    reader_lag: usize,
    /// The field gives no answer at all, as UI Automation does at times.
    reader_silent: bool,
    /// The field still shows this text, which an Enter has taken away already (a message sent from a page).
    reader_shows: Option<&'static str>,
    failing: bool,
    /// The letters a correction types again do not reach the hook while it is typed: the engine hears of them when
    /// `return_lost` says so, as an event tap that reports them late does, or never.
    late_lost: bool,
    lost_late: Vec<KeyEvent>,
    /// Keys the person presses or lets go of while a correction is typed, before its letters have come back.
    during_correction: Vec<Raw>,
    /// Keys the person lets go of once the hook has let the keyboard go after a correction, before the engine is done
    /// with it: they pass the hook at once.
    after_correction: Vec<Raw>,
    /// The person clicks while a correction is typed: the keyboard hook does not keep a click back.
    click_during_correction: bool,
    /// Asking for the program in front stops whoever asks, as an error nobody foresaw does.
    panicking: bool,
    /// The same in the middle of a correction: the hook holds the keys by then.
    panicking_correction: bool,
    /// The hook cannot pass a kept Enter on or let it go: the call fails, the keys kept back are still typed again.
    failing_actions: bool,
    /// The text of the field each time an Enter reached the window.
    submitted: Vec<String>,
    listener: Option<KeyListener>,
    filter: Option<KeyFilter>,
    clock: FakeClock,
    violations: Vec<String>,
    journal: VecDeque<String>,
    /// The journal keeps every key and is not cut: one walk looked at closely.
    verbose: bool,
    injections: usize,
    typo_corrections: usize,
    /// Undos that typed the text after their word again (`undo_across_words`).
    undone_across: usize,
    deferred_actions: usize,
    dropped_actions: usize,
    held_keys: usize,
    replayed_keys: usize,
    rushed_keys: usize,
    /// The program in front.
    application: &'static str,
    /// A key the hook reports in a way no correction can type again.
    untypable: Option<u32>,
    /// The window takes a correction key by key, with a pause after each, as one of remote control does.
    paced: bool,
    /// When the Enter or Tab now kept back was kept back.
    deferred_at: f64,
    /// When the person last let a key go (`complete_action` counts the wait for an answer from then).
    released_at: f64,
}

impl DeskState {
    fn note(&mut self, line: String) {
        if self.journal.len() == JOURNAL_LINES && !self.verbose {
            self.journal.pop_front();
        }
        self.journal.push_back(line);
    }

    fn shown(&self) -> String {
        let mut text: String = self.cells[..self.caret].iter().map(|cell| cell.character).collect();
        text.push('|');
        text.extend(self.cells[self.caret..].iter().map(|cell| cell.character));
        text
    }

    fn violation(&mut self, text: String) {
        let line = format!("VIOLATION: {text}");
        self.note(line);
        self.violations.push(text);
    }

    fn stamp(&self) -> i64 {
        let milliseconds = (self.clock.now() * MILLISECONDS_PER_SECOND).round();
        format!("{milliseconds:.0}").parse().expect("a whole number of milliseconds")
    }

    /// The window the hook names for a key: the one in front, or the one before it while the hook is behind.
    fn window_of_key(&mut self, pressed: bool) -> i64 {
        if !self.names_window {
            return 0;
        }
        if pressed && self.presses_behind != 0 {
            self.presses_behind -= 1;
            return self.window_before;
        }
        self.window
    }

    /// Where the selection begins and ends; None with nothing selected.
    fn selection(&self) -> Option<(usize, usize)> {
        self.anchor.filter(|anchor| *anchor != self.caret).map(|anchor| (anchor.min(self.caret), anchor.max(self.caret)))
    }

    /// What is typed or pasted goes in place of the selection.
    fn take_selection_out(&mut self) -> bool {
        let selected = self.selection();
        self.anchor = None;
        if let Some((start, end)) = selected {
            self.cells.drain(start..end);
            self.caret = start;
        }
        selected.is_some()
    }

    fn excluded(&self) -> bool {
        self.application == EXCLUDED_PROGRAM
    }

    fn another_field(&mut self, masked: bool) {
        self.anchor = None;
        self.window_before = self.window;
        self.window += 1;
        self.cells.clear();
        self.caret = 0;
        self.masked = masked;
    }

    /// The event the hook makes of a key, in the layout of this moment, and the character the window gets from it.
    fn event(&self, raw: Raw) -> (KeyEvent, Option<char>) {
        let group = self.group;
        let state = (if self.shift { SHIFT_MASK } else { 0 }) | (if self.control { CONTROL_MASK } else { 0 }) | (if self.alt { ALT_MASK } else { 0 });
        let blank = || vec![String::new(), String::new()];
        let named = |name: &str, character: &str| KeyEvent {
            pressed: raw.pressed,
            keycode: raw.keycode,
            key_name: name.to_owned(),
            character: character.to_owned(),
            characters: blank(),
            group,
            state,
            timestamp: self.stamp(),
            ..KeyEvent::default()
        };
        if !raw.name.is_empty() {
            return (named(raw.name, ""), None);
        }
        let Some(characters) = characters_of(raw.keycode, self.shift) else {
            return (named("VoidSymbol", ""), None);
        };
        if self.control || self.alt {
            // A chord types nothing, and is named by the key's Latin letter in either layout.
            let name = characters[0].to_lowercase().to_string();
            return (named(&name, &name), None);
        }
        let typed = characters[usize::try_from(group).expect("one of two layouts")];
        let event = KeyEvent { characters: characters.iter().map(char::to_string).collect(), ..named(&typed.to_string(), &typed.to_string()) };
        (event, Some(typed))
    }

    /// The window takes a key in.
    fn type_into(&mut self, raw: Raw, typed: Option<char>) {
        if !raw.pressed {
            return;
        }
        if self.wide && ["Left", "Right", "Home", "End"].contains(&raw.name) {
            let selected = self.selection();
            if self.shift {
                self.anchor.get_or_insert(self.caret);
            } else {
                self.anchor = None;
                if let Some((start, end)) = selected.filter(|_| ["Left", "Right"].contains(&raw.name)) {
                    self.caret = if raw.name == "Left" { start } else { end };
                    return;
                }
            }
        }
        if self.wide && raw.name.is_empty() && self.control && !self.alt && characters_of(raw.keycode, false).is_some_and(|characters| characters[0] == 'a') {
            self.anchor = Some(0);
            self.caret = self.cells.len();
            return;
        }
        if self.wide && raw.name == "Return" && self.shift {
            self.take_selection_out();
            self.cells.insert(self.caret, Cell { character: '\n', origin: None });
            self.caret += 1;
            let line = format!("the window takes Shift+Enter: «{}»", self.shown());
            self.note(line);
            return;
        }
        if ["BackSpace", "Delete"].contains(&raw.name) && self.take_selection_out() {
            return;
        }
        if typed.is_some() || (raw.name.is_empty() && self.control) {
            if typed.is_some() || characters_of(raw.keycode, false).is_some_and(|characters| characters[0] == 'v') {
                self.take_selection_out();
            }
        }
        match raw.name {
            "Return" => {
                self.anchor = None;
                let line = format!("the window takes Enter with «{}»", self.shown());
                self.note(line);
                self.submitted.push(self.cells.iter().map(|cell| cell.character).collect());
                self.cells.clear();
                self.caret = 0;
            }
            "Tab" => {
                let line = format!("the window takes Tab with «{}»: the next field", self.shown());
                self.note(line);
                self.another_field(false);
            }
            "BackSpace" => {
                if self.caret != 0 {
                    self.caret -= 1;
                    self.cells.remove(self.caret);
                }
            }
            "Delete" => {
                if self.caret < self.cells.len() {
                    self.cells.remove(self.caret);
                }
            }
            "Left" => self.caret = self.caret.saturating_sub(1),
            "Right" => self.caret = (self.caret + 1).min(self.cells.len()),
            "Home" => self.caret = 0,
            "End" => self.caret = self.cells.len(),
            "" if self.control && !self.alt && characters_of(raw.keycode, false).is_some_and(|characters| characters[0] == 'v') => {
                let pasted: Vec<Cell> = self.clipboard.chars().map(|character| Cell { character, origin: None }).collect();
                let caret = self.caret;
                self.caret += pasted.len();
                self.cells.splice(caret..caret, pasted);
                let line = format!("pasted, the window shows «{}»", self.shown());
                self.note(line);
            }
            _ => {
                if let Some(character) = typed {
                    let origin = Some(Origin { keycode: raw.keycode, shift: self.shift });
                    self.cells.insert(self.caret, Cell { character, origin });
                    self.caret += 1;
                }
            }
        }
    }

    fn track_modifiers(&mut self, raw: Raw) {
        match raw.name {
            "Shift_L" | "Shift_R" => self.shift = self.down.contains(&SHIFT_KEYCODE) || self.down.contains(&SHIFT_RIGHT_KEYCODE),
            "Control_L" | "Control_R" => self.control = self.down.contains(&CONTROL_KEYCODE) || self.down.contains(&CONTROL_RIGHT_KEYCODE),
            "Alt_L" => self.alt = raw.pressed,
            _ => {}
        }
    }

    /// The keyboard hook, as the Windows one answers a key: a key of the person's, or one held back before and typed
    /// again now.
    fn hook(&mut self, raw: Raw, replayed: bool) {
        if !self.holds && self.holding && !replayed {
            // X11: the keyboards wait with the Enter, and everything they send with them.
            self.held.push_back(raw);
            self.held_keys += 1;
            return;
        }
        if self.holds && !replayed {
            let prior_release = !raw.pressed && self.action_prior.contains(&raw.keycode);
            let action_key = self.deferred.is_some() && self.consumed.contains(&raw.keycode);
            // A key-up of a key never seen going down is no keystroke to keep back.
            let orphan_release = !raw.pressed && !self.down.contains(&raw.keycode) && !self.held.iter().any(|item| item.pressed && item.keycode == raw.keycode);
            if self.holding && !prior_release && !action_key && !orphan_release {
                self.held.push_back(raw);
                self.held_keys += 1;
                if self.verbose {
                    self.note(format!("  kept back: {} {}", if raw.pressed { "down" } else { "up" }, raw.keycode));
                }
                return;
            }
        }
        if raw.pressed {
            self.down.insert(raw.keycode);
            self.edits += usize::from(!raw.name.contains('_') && raw.keycode != PAUSE_KEYCODE);
        } else {
            self.down.remove(&raw.keycode);
            self.action_prior.remove(&raw.keycode);
            if !replayed {
                self.released_at = self.clock.now();
            }
        }
        let (mut event, typed) = self.event(raw);
        event.window = self.window_of_key(raw.pressed);
        // A repeat of a key the hook has kept from the window is the hook's alone to answer: the real ones do not tell
        // the engine of it (`repeated_answer` in the Windows, macOS and Wayland backends).
        let repeated_answer = self.holds && self.filter.is_some() && raw.pressed && self.consumed.contains(&raw.keycode);
        let disposition = match (&self.filter, self.holds) {
            (Some(_), true) if !raw.pressed => {
                if self.consumed.remove(&raw.keycode) { KeyDisposition::Consume } else { KeyDisposition::Pass }
            }
            (Some(_), true) if self.consumed.contains(&raw.keycode) => KeyDisposition::Consume,
            (Some(filter), true) => {
                let decision = filter(&event);
                if decision != KeyDisposition::Pass {
                    self.consumed.insert(raw.keycode);
                }
                decision
            }
            _ => KeyDisposition::Pass,
        };
        // X11: the grab takes a Tab for the text shown at the caret, and a paste while the `@` of a quote stands there.
        let disposition = if self.wide && !self.holds && raw.pressed && self.deferred.is_none() {
            let paste = PASTE_CHORDS.iter().any(|(modifiers, name)| *modifiers == event.state && *name == event.key_name);
            if (self.tab_wanted && raw.name == "Tab" && event.state == 0) || (self.paste_wanted && paste) { KeyDisposition::Defer } else { disposition }
        } else {
            disposition
        };
        // And an Enter while there is something to correct before it, with every keyboard: alone or with Shift and Ctrl, asked for
        // anew each time. One pressed while a correction is typed, or behind another Enter, waits for its own answer as well.
        let enter = !self.holds && raw.pressed && raw.name == RETURN_DOWN.name && !self.alt && self.deferred.is_none() && (self.enter_wanted || (replayed && !self.enter_refused));
        let disposition = if enter { KeyDisposition::Defer } else { disposition };
        self.enter_wanted &= !enter;
        self.deferred_with = if disposition == KeyDisposition::Defer { (self.shift, self.control, self.alt) } else { self.deferred_with };
        self.track_modifiers(raw);
        match disposition {
            KeyDisposition::Pass => self.type_into(raw, typed),
            KeyDisposition::Consume => {}
            KeyDisposition::Defer => {
                self.holding = self.holds || enter;
                self.deferred = Some(raw);
                self.action_prior = self.down.clone();
                self.deferred_actions += 1;
                self.deferred_at = self.clock.now();
                event.deferred = true;
                let line = format!("the hook keeps {} back for its correction, the window shows «{}»", raw.name, self.shown());
                self.note(line);
            }
        }
        if self.verbose {
            let line = format!(
                "  key {} {:?} {:?} layout {} {disposition:?}{}; the window shows «{}»",
                if raw.pressed { "down" } else { "up" },
                event.key_name,
                event.character,
                event.group,
                if replayed { " (typed again)" } else { "" },
                self.shown()
            );
            self.note(line);
        }
        if let Some(listener) = self.listener.clone().filter(|_| !repeated_answer) {
            listener(event);
        }
    }

    /// The keys kept back are typed again, in order. One of them may be the next Enter, kept back in its turn: then only
    /// the releases of the keys that were down before it follow, and the rest waits for that Enter.
    fn release_held(&mut self) -> i32 {
        if self.deferred.is_some() {
            return 0;
        }
        let mut count = 0;
        loop {
            let item = if self.deferred.is_some() && !self.holds {
                // X11: everything behind an Enter waits with it.
                break;
            } else if self.deferred.is_some() {
                let Some(index) = self.held.iter().position(|item| !item.pressed && self.action_prior.contains(&item.keycode)) else {
                    break;
                };
                self.held.remove(index).expect("found above")
            } else if let Some(item) = self.held.pop_front() {
                item
            } else {
                break;
            };
            self.replayed_keys += 1;
            self.hook(item, true);
            count += 1;
        }
        if self.deferred.is_none() {
            self.holding = false;
        }
        count
    }

    /// The person's next key reaches the window ahead of the correction being made ready, with the keys let go before it and
    /// the modifiers pressed: nothing keeps them back on X11. One key: it takes a few milliseconds.
    fn overtake(&mut self) {
        if !self.overtaken || !self.dice.one_in(4) {
            return;
        }
        let edits = self.edits;
        while self.edits == edits {
            let Some(Act::Key(raw)) = self.acts.front().copied() else {
                return;
            };
            self.acts.pop_front();
            self.rushed_keys += 1;
            self.hook(raw, false);
        }
    }

    /// The corrections, abbreviations and selections typed so far.
    fn typed_for_person(&self) -> usize {
        self.injections + self.expansions + self.selections
    }

    /// What the backend of X11 answers to a correction that a key came past: nothing is typed.
    fn came_past(&mut self) -> Result<(), BackendError> {
        self.overtake();
        if !self.overtaken || self.edits == self.edits_at_hold {
            return Ok(());
        }
        self.note("a key reached the window ahead of the correction, which types nothing".to_owned());
        Err(BackendError::Overtaken("a key came first".to_owned()))
    }

    /// The person goes on typing while a correction is typed: the next keys of the walk are pressed now, and the hook
    /// keeps them back. X11 holds the keyboards themselves meanwhile.
    fn rush(&mut self) {
        if !self.dice.one_in(3) {
            return;
        }
        self.holding = true;
        for _ in 0..1 + self.dice.below(5) {
            let Some(Act::Key(raw)) = self.acts.front().copied() else {
                return;
            };
            self.acts.pop_front();
            self.rushed_keys += 1;
            self.hook(raw, false);
        }
    }
}

/// The desktop: the window in front with its text field, the layout, and the hook between the keyboard and both.
struct Desk {
    state: Mutex<DeskState>,
}

impl Desk {
    fn new(mode: Walk, group: i32, acts: Vec<Act>, seed: u64, clock: &FakeClock, verbose: bool) -> Arc<Desk> {
        Arc::new(Desk {
            state: Mutex::new(DeskState {
                cells: Vec::new(),
                caret: 0,
                wide: mode.wide,
                overtaken: mode.overtaken,
                rolls: mode.rolls,
                edits: 0,
                edits_at_hold: 0,
                // The seeds are odd.
                keeps_layout: mode.overtaken && seed % 4 == 1,
                before_hold: None,
                anchor: None,
                tab_wanted: false,
                paste_wanted: false,
                enter_wanted: false,
                enter_refused: false,
                enter_wanted_at_read: None,
                deferred_with: (false, false, false),
                swallows: false,
                reports_selection: false,
                reselects: false,
                texts: Vec::new(),
                expansions: 0,
                selections: 0,
                typed_in_excluded: false,
                clip_read: "",
                masked: false,
                group,
                window: 1,
                names_window: !mode.unnamed,
                window_before: 1,
                presses_behind: 0,
                holds: mode.holds,
                holding: false,
                held: VecDeque::new(),
                deferred: None,
                down: BTreeSet::new(),
                consumed: BTreeSet::new(),
                action_prior: BTreeSet::new(),
                shift: false,
                control: false,
                alt: false,
                acts: acts.into(),
                dice: Dice(seed),
                clipboard: "",
                read: mode.reads_field,
                typos: mode.typos,
                reader_lag: 0,
                reader_silent: false,
                reader_shows: None,
                failing: false,
                late_lost: false,
                lost_late: Vec::new(),
                during_correction: Vec::new(),
                after_correction: Vec::new(),
                click_during_correction: false,
                panicking: false,
                panicking_correction: false,
                failing_actions: false,
                submitted: Vec::new(),
                listener: None,
                filter: None,
                clock: clock.clone(),
                violations: Vec::new(),
                journal: VecDeque::new(),
                verbose,
                injections: 0,
                typo_corrections: 0,
                undone_across: 0,
                deferred_actions: 0,
                dropped_actions: 0,
                held_keys: 0,
                replayed_keys: 0,
                rushed_keys: 0,
                application: "editor",
                untypable: None,
                paced: false,
                deferred_at: 0.0,
                released_at: 0.0,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, DeskState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn key(&self, raw: Raw) {
        self.lock().hook(raw, false);
    }

    /// The letters `late_lost` kept from the hook reach it now.
    fn return_lost(&self) {
        let (listener, events) = {
            let mut state = self.lock();
            (state.listener.clone().expect("started"), std::mem::take(&mut state.lost_late))
        };
        for event in events {
            listener(event);
        }
    }
}

fn origin_of(stroke: &KeyEvent) -> Origin {
    Origin { keycode: stroke.keycode, shift: stroke.shift() }
}

/// Whether `character` is a sign that the person's key `own` types in one of the layouts: the comma of the Russian layout after an
/// English word (`PHP? но` is `PHP, но`) comes by the key of the English comma, and is the person's all the same.
fn meant_by_key(own: Origin, character: &str) -> bool {
    let sign = !character.chars().any(char::is_alphanumeric);
    sign && characters_of(own.keycode, own.shift).is_some_and(|typed| typed.iter().any(|typed| character.chars().eq([*typed])))
}

impl InputBackend for Desk {
    fn start(&self, listener: KeyListener) -> Result<(), BackendError> {
        self.lock().listener = Some(listener);
        Ok(())
    }

    fn set_key_filter(&self, predicate: Option<KeyFilter>) {
        self.lock().filter = predicate;
    }

    fn filters_keys(&self) -> bool {
        self.lock().holds
    }

    fn hold_input(&self) {
        let mut state = self.lock();
        if state.holds {
            state.holding = true;
        }
        state.edits_at_hold = state.edits;
        let now = (state.group, state.typed_for_person());
        state.before_hold.get_or_insert(now);
        state.overtake();
    }

    fn release_input(&self) -> Result<i32, BackendError> {
        let mut state = self.lock();
        if let Some((layout, typed)) = state.before_hold.take()
            && typed == state.typed_for_person()
        {
            state.group = layout;
        }
        let count = state.release_held();
        for raw in std::mem::take(&mut state.after_correction) {
            state.hook(raw, false);
        }
        Ok(count)
    }

    fn complete_action(&self, deliver: bool) -> Result<i32, BackendError> {
        let mut state = self.lock();
        let Some(action) = state.deferred.take() else {
            return Ok(0);
        };
        state.action_prior.clear();
        // The hook holds every key behind an Enter kept back. The engine answers it once the keys are up and its
        // correction is made or given up, and a correction waits for its field for a fraction of a second at most. The wait
        // is counted from the last key the person let go: counted from the Enter, the time Shift was held after Shift+Enter,
        // keys typed on behind a Tab a watching hook does not keep, or an Enter held down through a pause were taken for an
        // Enter left unanswered (walks 100220 and 102351 of the holding hook, 101809, 102355 and 102475 of the wide ones).
        let waited = state.clock.now() - state.deferred_at.max(state.released_at);
        if waited >= SLOW_ANSWER_SECONDS && state.down.is_empty() {
            let text = format!("{} waited {waited:.2} s for its answer with every key up", action.name);
            state.violation(text);
        }
        if deliver {
            let now = (state.shift, state.control, state.alt);
            if state.wide {
                (state.shift, state.control, state.alt) = state.deferred_with;
            }
            state.type_into(action, None);
            (state.shift, state.control, state.alt) = now;
        } else {
            state.dropped_actions += 1;
            let line = format!("{} is NOT passed on, the window shows «{}»", action.name, state.shown());
            state.note(line);
        }
        state.release_held();
        if state.failing_actions {
            return Err(BackendError::Failed("the window did not take the key".to_owned()));
        }
        Ok(if deliver { 2 } else { 0 })
    }

    fn stop(&self) {}

    fn close(&self) {}

    fn current_group(&self) -> Result<i32, BackendError> {
        Ok(self.lock().group)
    }

    fn switch_group(&self, group: i32) -> Result<(), BackendError> {
        let mut state = self.lock();
        state.group = group;
        let line = format!("the engine switches the layout to {group}");
        state.note(line);
        Ok(())
    }

    fn active_application(&self) -> String {
        let state = self.lock();
        assert!(!state.panicking, "the backend failed in a way nobody foresaw");
        state.application.to_owned()
    }

    fn want_tab(&self, wanted: bool) {
        self.lock().tab_wanted = wanted;
    }

    fn want_paste(&self, wanted: bool) {
        self.lock().paste_wanted = wanted;
    }

    fn want_enter(&self, wanted: bool) {
        let mut state = self.lock();
        state.enter_wanted = wanted && !state.enter_refused;
    }

    fn swallows_hotkeys(&self) -> bool {
        self.lock().swallows
    }

    fn kept_enter_modifiers(&self) -> u32 {
        let state = self.lock();
        if state.wide && state.holds { CONTROL_MASK | SHIFT_MASK } else { 0 }
    }

    fn kept_paste_chords(&self) -> &'static [(u32, &'static str)] {
        if self.lock().wide { &PASTE_CHORDS } else { &[] }
    }

    fn read_clipboard_text(&self, limit: usize) -> Result<String, BackendError> {
        let mut state = self.lock();
        state.clip_read = state.clipboard;
        if state.clipboard.chars().count() > limit { Err(BackendError::Refused("too long".to_owned())) } else { Ok(state.clipboard.to_owned()) }
    }

    fn supports_selection(&self) -> bool {
        self.lock().wide
    }

    fn read_selection(&self, _application: &str, _window: i64) -> Result<SelectedText, SelectionError> {
        let state = self.lock();
        if state.masked {
            return Err(SelectionRefused::new(RefusalReason::SensitiveField).into());
        }
        let Some((start, end)) = state.selection() else {
            return Err(SelectionRefused::new(RefusalReason::NoSelection).into());
        };
        Ok(SelectedText { text: state.cells[start..end].iter().map(|cell| cell.character).collect(), source: "desk".to_owned() })
    }

    fn read_reported_selection(&self, application: &str, window: i64) -> Result<ReportedSelection, SelectionError> {
        if !self.lock().reports_selection {
            return Err(SelectionRefused::new(RefusalReason::Unsupported).into());
        }
        self.read_selection(application, window).map(|selected| ReportedSelection { selected, whole_field: false })
    }

    fn replace_selection(&self, selected: &SelectedText, replacement: &str, final_group: Option<i32>) -> Result<bool, SelectionError> {
        let mut state = self.lock();
        let shown = state.selection().map(|(start, end)| state.cells[start..end].iter().map(|cell| cell.character).collect::<String>());
        if shown.as_deref() != Some(selected.text.as_str()) {
            let text = format!("a selection command types over «{shown:?}» what it read as «{}»", selected.text);
            state.violation(text);
        }
        if (state.masked && state.read) || state.excluded() {
            let text = format!("a selection command types «{replacement}» into a protected field");
            state.violation(text);
        }
        state.take_selection_out();
        let start = state.caret;
        state.cells.splice(start..start, replacement.chars().map(|character| Cell { character, origin: None }));
        state.caret = start + replacement.chars().count();
        if let Some(group) = final_group {
            state.group = group;
        }
        state.selections += 1;
        let line = format!("the selection becomes «{replacement}», the window shows «{}»", state.shown());
        state.note(line);
        state.rush();
        let reselects = state.reselects;
        if reselects {
            state.anchor = Some(start);
        }
        Ok(reselects)
    }

    fn inject_text_expansion(&self, expansion: TextExpansion<'_>) -> Result<i32, BackendError> {
        let mut state = self.lock();
        let TextExpansion { erase, typed, text, boundary, late, .. } = expansion;
        if state.failing {
            state.failing = false;
            state.note("an abbreviation fails: the window does not take it".to_owned());
            state.release_held();
            return Err(BackendError::Refused("the window is gone".to_owned()));
        }
        state.came_past()?;
        let count = erase + usize::from(boundary.is_some()) + late.len();
        let expected: String = typed.chars().chain(boundary.iter().chain(&late.iter().collect::<Vec<_>>()).flat_map(|key| key.character.chars())).collect();
        if (state.masked && state.read) || state.excluded() {
            let line = format!("an abbreviation types «{text}» into a protected field");
            state.violation(line);
        }
        if state.selection().is_some() {
            let line = format!("an abbreviation types «{text}» over a selection: «{}»", state.shown());
            state.violation(line);
        }
        if count > state.caret {
            let line = format!("an abbreviation erases {count} characters where the window has «{}»", state.shown());
            state.violation(line);
            state.release_held();
            return Err(BackendError::Failed("more than the field holds".to_owned()));
        }
        let start = state.caret - count;
        let erased: Vec<Cell> = state.cells[start..state.caret].to_vec();
        let erased_text: String = erased.iter().map(|cell| cell.character).collect();
        if erased_text != expected || erased.iter().any(|cell| cell.origin.is_none()) {
            let line = format!("an abbreviation erases «{erased_text}» for «{expected}»; the window had «{}»", state.shown());
            state.violation(line);
        }
        let pasted = state.clip_read;
        if !state.texts.iter().any(|known| text.ends_with(known.as_str())) && !pasted.is_empty() && !text.ends_with(pasted) {
            let line = format!("an abbreviation types «{text}», the text of none");
            state.violation(line);
        }
        let group = state.group;
        let mut cells: Vec<Cell> = text.chars().map(|character| Cell { character, origin: None }).collect();
        cells.extend(boundary.iter().flat_map(|key| key.character.chars().map(|character| Cell { character, origin: Some(origin_of(key)) })));
        cells.extend(late.iter().flat_map(|key| key.character_for(group).chars().map(|character| Cell { character, origin: Some(origin_of(key)) }).collect::<Vec<_>>()));
        let (caret, added) = (state.caret, cells.len());
        state.cells.splice(start..caret, cells);
        state.caret = start + added;
        state.expansions += 1;
        let seconds = state.dice.seconds(0.01, 0.12);
        state.clock.advance(seconds);
        let line = format!("an abbreviation erases «{erased_text}» and types «{text}», {} late; the window shows «{}»", late.len(), state.shown());
        state.note(line);
        let before = state.dice.one_in(2);
        if before {
            state.rush();
        }
        let mut returning: Vec<KeyEvent> = Vec::new();
        for stroke in late {
            let character = stroke.character_for(group).to_owned();
            let window = state.window_of_key(true);
            let pressed = KeyEvent { pressed: true, key_name: character.clone(), character, group, timestamp: state.stamp(), window, ..stroke.clone() };
            returning.extend([pressed.clone(), KeyEvent { pressed: false, ..pressed }]);
        }
        if let Some(listener) = state.listener.clone() {
            for event in returning {
                listener(event);
            }
        }
        if !before {
            state.rush();
        }
        Ok(state.release_held())
    }

    fn allows_pressed_letters_during_early_switch(&self) -> bool {
        self.lock().rolls
    }

    fn types_again(&self, stroke: &KeyEvent) -> bool {
        self.lock().untypable != Some(stroke.keycode)
    }

    fn typed_key_by_key(&self) -> bool {
        self.lock().paced
    }

    /// As every system answers: without it no sign after an English word is typed as meant (`kept_signs.rs` of the engine),
    /// and the walks met no such correction.
    fn letter_key(&self, group: i32, letter: char) -> Option<KeyEvent> {
        let layout = usize::try_from(group).ok()?;
        let key = KEYS.iter().find(|key| key.characters.get(layout) == Some(&letter))?;
        Some(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: key.characters[0].to_string(),
            character: letter.to_string(),
            characters: key.strings(),
            group,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        })
    }

    fn focused_window(&self) -> Option<FocusInfo> {
        Some(FocusInfo { window: self.lock().window, own: false, isolated_layout: false })
    }

    fn probe(&self) -> BackendProbe {
        BackendProbe { available: true, session_type: "x11".to_owned(), current_group: self.lock().group, ..BackendProbe::default() }
    }

    fn inject_correction(&self, injection: Injection<'_>) -> Result<i32, BackendError> {
        let mut state = self.lock();
        let Injection { strokes, target_group, boundary, source_group, late, trailing, kept_tail, erased, .. } = injection;
        assert!(!state.panicking_correction, "the backend failed in the middle of a correction");
        if state.failing {
            state.failing = false;
            state.note("a correction fails: the window does not take it".to_owned());
            state.rush();
            state.release_held();
            return Err(BackendError::Failed("the window is gone".to_owned()));
        }
        if state.keeps_layout {
            state.group = target_group;
        }
        state.came_past()?;
        let final_group = if kept_tail == 0 { target_group } else { source_group.unwrap_or_else(|| strokes[0].group) };
        let converted = strokes.len() - kept_tail;
        // What is typed, in the order it is typed: the characters and the key.
        let mut typed: Vec<(String, Origin)> = Vec::new();
        for (index, stroke) in strokes.iter().enumerate() {
            let group = if index < converted { target_group } else { final_group };
            typed.push((stroke.character_for(group).to_owned(), origin_of(stroke)));
        }
        for stroke in trailing.iter().chain(boundary) {
            typed.push((stroke.character.clone(), origin_of(stroke)));
        }
        for stroke in late {
            typed.push((stroke.character_for(final_group).to_owned(), origin_of(stroke)));
        }
        let word = erased.unwrap_or(strokes.len());
        let count = word + trailing.len() + usize::from(boundary.is_some()) + late.len();
        let typed_text: String = typed.iter().map(|(character, _)| character.as_str()).collect();
        state.typed_in_excluded = state.excluded();
        if state.masked && state.read && !state.excluded() {
            let text = format!("a correction types «{typed_text}» into a password field");
            state.violation(text);
        }
        if state.selection().is_some() {
            let text = format!("a correction types «{typed_text}» over a selection: «{}»", state.shown());
            state.violation(text);
        }
        if count > state.caret {
            let text = format!("a correction erases {count} characters and types «{typed_text}» where the window has «{}»", state.shown());
            state.violation(text);
            state.release_held();
            return Err(BackendError::Failed("the correction erases more than the field holds".to_owned()));
        }
        let start = state.caret - count;
        let erased_cells: Vec<Cell> = state.cells[start..state.caret].to_vec();
        let erased_text: String = erased_cells.iter().map(|cell| cell.character).collect();
        // What follows the word is typed again key for key. So is the word, unless a typo was corrected in it: then it
        // is the person's own word, but for a slip or two undone in it.
        let own = |cell: &Cell, (character, origin): &(String, Origin)| cell.origin.is_some_and(|own| own == *origin || meant_by_key(own, character));
        let (tail, retyped_tail) = (&erased_cells[word..], typed.get(strokes.len()..).unwrap_or_default());
        let tail_kept = tail.len() == retyped_tail.len() && tail.iter().zip(retyped_tail).all(|(cell, key)| own(cell, key));
        let own_word = erased_cells.iter().take(word).all(|cell| cell.origin.is_some());
        let capitals = typed.len() > 1 && erased_cells.iter().take(2).all(|cell| cell.origin.is_some_and(|own| own.shift)) && typed[0].1.shift && !typed[1].1.shift;
        let same = |cell: usize, key: usize| {
            own(&erased_cells[cell], &typed[key]) || (capitals && cell == 1 && key == 1 && erased_cells[1].origin.is_some_and(|own| own.keycode == typed[1].1.keycode))
        };
        let changed = slips_between(word, strokes.len(), same);
        let allowed = if state.typos { TYPO_MAX_SLIPS } else { 0 };
        if !tail_kept || !own_word || changed > allowed {
            let text = format!("a correction erases «{erased_text}» and types «{typed_text}»: other keys than the person pressed; the window had «{}»", state.shown());
            state.violation(text);
        }
        if changed != 0 {
            state.typo_corrections += 1;
        }
        if matches!(injection.mode, "undo") && kept_tail != 0 {
            state.undone_across += 1;
        }
        // A sign typed by another key than the person's stays the person's by the key they pressed: an undo types that one again.
        let pressed = |place: usize, key: &(String, Origin)| erased_cells.get(place).filter(|cell| erased.is_none() && own(cell, key)).and_then(|cell| cell.origin).unwrap_or(key.1);
        let cells: Vec<Cell> = typed.iter().enumerate().flat_map(|(place, key)| key.0.chars().map(move |character| Cell { character, origin: Some(pressed(place, key)) })).collect();
        let caret = state.caret;
        let added = cells.len();
        state.cells.splice(start..caret, cells);
        state.caret = start + added;
        state.group = final_group;
        state.injections += 1;
        let seconds = state.dice.seconds(0.01, 0.12);
        state.clock.advance(seconds);
        let line = format!("a correction erases «{erased_text}» and types «{typed_text}», layout {final_group}, {} late; the window shows «{}»", late.len(), state.shown());
        state.note(line);
        // What the person does while the correction is typed reaches the hook before the letters typed again or after
        // them: an Enter kept back may be let go at either moment, and that key-up is reported at once. Every other
        // correction takes the keys first; no dice is thrown for it, so a walk meets the keys it met before this was
        // told apart (two walks of the dice thrown here, 346 and 411, are in the notes of 13.11.2026: an Enter that
        // waited a second, and a letter typed before another window came to the front taken for the first of a word
        // there).
        for raw in std::mem::take(&mut state.during_correction) {
            state.hook(raw, false);
        }
        if std::mem::take(&mut state.click_during_correction) {
            let click = KeyEvent { pressed: true, key_name: "Pointer".to_owned(), characters: vec![String::new(), String::new()], group: state.group, timestamp: state.stamp(), ..KeyEvent::default() };
            if let Some(listener) = state.listener.clone() {
                listener(click);
            }
        }
        let before = state.dice.one_in(2);
        if before {
            state.rush();
        }
        // The late keys come back through the hook as keys of the person's, and so the engine hears of them again.
        let mut returning: Vec<KeyEvent> = Vec::new();
        for stroke in late {
            let character = stroke.character_for(final_group).to_owned();
            let window = state.window_of_key(true);
            let pressed = KeyEvent { pressed: true, key_name: character.clone(), character, group: final_group, timestamp: state.stamp(), window, ..stroke.clone() };
            returning.extend([pressed.clone(), KeyEvent { pressed: false, ..pressed }]);
        }
        if state.late_lost {
            state.lost_late.extend(returning);
        } else if let Some(listener) = state.listener.clone() {
            for event in returning {
                listener(event);
            }
        }
        if !before {
            state.rush();
        }
        Ok(state.release_held())
    }
}

/// The field as an accessibility reader shows it: sometimes a few characters behind the keys.
struct DeskReader {
    desk: Arc<Desk>,
}

impl FieldReader for DeskReader {
    fn read(&self, application: &str, _window: i64) -> Option<FieldContext> {
        let mut state = self.desk.lock();
        let wanted = state.enter_wanted;
        state.enter_wanted_at_read.get_or_insert(wanted);
        if state.reader_silent {
            return None;
        }
        let mut field = FieldContext::new(application, state.window.to_string());
        "uia".clone_into(&mut field.source);
        if state.masked {
            field.role = FieldRole::Password;
            field.sensitive = true;
            return Some(field);
        }
        if let Some(shown) = state.reader_shows {
            shown.clone_into(&mut field.before);
            field.role = FieldRole::Text;
            return Some(field);
        }
        let seen = state.caret.saturating_sub(state.reader_lag);
        field.before = state.cells[..seen].iter().map(|cell| cell.character).collect();
        if state.reader_lag == 0 {
            field.after = state.cells[state.caret..].iter().map(|cell| cell.character).collect();
        }
        field.role = FieldRole::Text;
        Some(field)
    }

    fn status(&self) -> String {
        "available".to_owned()
    }
}

const RUSSIAN: &[&str] = &[
    "привет", "мир", "как", "дела", "что", "это", "не", "на", "я", "в", "и", "с", "по", "да", "нет", "все", "уже", "там", "тут", "так", "вот", "мне", "тебе", "надо", "можно",
    "сегодня", "завтра", "вчера", "хорошо", "плохо", "спасибо", "пожалуйста", "работа", "проект", "задача", "ошибка", "сервер", "файл", "папка", "текст", "слово", "клавиша",
    "раскладка", "программа", "человек", "время", "день", "ночь", "утро", "вечер", "если", "когда", "потом", "сейчас", "очень", "быстро", "медленно", "сделать", "посмотреть",
    "написать", "проверить", "исправить", "запустить", "обновить", "удалить", "добавить", "найти", "хочу", "буду", "был", "была", "они", "она", "он", "мы", "вы", "ты", "кто",
    "где", "зачем", "почему", "ещё", "или", "но", "а", "же", "бы", "ли", "под", "над", "без", "для", "про", "после", "перед", "через", "между", "объект", "съезд", "жизнь",
    "хлеб", "южный", "эхо", "щётка", "ёлка", "подъезд", "бюджет", "жюри", "экзамен", "хэш", "ёж",
];

const ENGLISH: &[&str] = &[
    "hello", "world", "the", "and", "is", "it", "to", "of", "in", "a", "i", "ok", "yes", "no", "not", "for", "with", "this", "that", "from", "have", "what", "when", "where",
    "today", "work", "project", "task", "error", "server", "file", "folder", "text", "word", "key", "layout", "program", "time", "day", "night", "fast", "slow", "make", "check",
    "write", "run", "update", "delete", "add", "find", "git", "commit", "push", "pull", "merge", "branch", "docker", "npm", "node", "rust", "cargo", "python", "linux", "windows",
    "api", "url", "json", "http", "sql", "css", "html", "bug", "fix", "test", "build", "deploy", "release", "code", "review", "issue", "token", "user", "login", "admin", "config",
    "queue", "cache", "index", "query", "table", "value", "string", "number", "array", "object", "class", "function", "return", "import", "export", "async", "await", "x", "y", "z",
];

/// What stands between two words, as the person means it in each language.
const JOINTS: &[&str] = &[" ", " ", " ", " ", " ", " ", " ", " ", ", ", ". ", "? ", "! ", ": ", "; ", " - ", "-", ".", ",", "/", " (", ") ", "\" ", " \"", "'", "_"];

const PASTED: &[&str] = &["https://example.org/a?b=1", "готовый текст", "word", " ", "2026-11-11", "две строки"];

const NAVIGATION: &[(u32, &str)] = &[(HOME_KEYCODE, "Home"), (END_KEYCODE, "End"), (RIGHT_KEYCODE, "Right"), (DELETE_KEYCODE, "Delete"), (ESCAPE_KEYCODE, "Escape")];

struct Typist {
    acts: Vec<Act>,
    /// The key that is still down and comes up after the next press (rollover typing).
    lingering: Option<Raw>,
    shift: bool,
    /// `Walk::gapless`.
    gapless: bool,
}

impl Typist {
    fn press(&mut self, dice: &mut Dice, keycode: u32, name: &'static str) {
        let down = Raw { pressed: true, keycode, name };
        let up = Raw { pressed: false, ..down };
        if self.lingering.is_some_and(|lingering| lingering.keycode == keycode) {
            // The same key again: it comes up first.
            self.settle();
        }
        self.acts.push(Act::Key(down));
        if let Some(lingering) = self.lingering.take() {
            self.acts.push(Act::Key(lingering));
        }
        if name.is_empty() && dice.one_in(40) {
            // The key stays down long enough to repeat.
            for _ in 0..1 + dice.below(4) {
                self.acts.push(Act::Key(down));
            }
        }
        if name.is_empty() && dice.one_in(if self.gapless { 1 } else { 4 }) {
            self.lingering = Some(up);
        } else {
            self.acts.push(Act::Key(up));
        }
    }

    fn settle(&mut self) {
        if let Some(lingering) = self.lingering.take() {
            self.acts.push(Act::Key(lingering));
        }
    }

    fn set_shift(&mut self, wanted: bool) {
        if self.shift != wanted {
            self.settle();
            self.acts.push(Act::Key(Raw { pressed: wanted, keycode: SHIFT_KEYCODE, name: "Shift_L" }));
            self.shift = wanted;
        }
    }

    /// The keys of `text` as someone who means `layout` presses them, whatever layout is on.
    fn text(&mut self, dice: &mut Dice, text: &str, layout: usize) {
        for character in text.chars() {
            let Some(origin) = key_for(character, layout).or_else(|| key_for(character, 1 - layout)) else {
                continue;
            };
            self.set_shift(origin.shift);
            self.press(dice, origin.keycode, "");
        }
        self.set_shift(false);
    }

    /// A key pressed and let go alone.
    fn tap(&mut self, keycode: u32, name: &'static str) {
        self.settle();
        for pressed in [true, false] {
            self.acts.push(Act::Key(Raw { pressed, keycode, name }));
        }
    }

    /// A key pressed under a modifier.
    fn with(&mut self, modifier: u32, modifier_name: &'static str, keycode: u32, name: &'static str) {
        self.settle();
        for (pressed, keycode, name) in [(true, modifier, modifier_name), (true, keycode, name), (false, keycode, name), (false, modifier, modifier_name)] {
            self.acts.push(Act::Key(Raw { pressed, keycode, name }));
        }
    }

    fn named(&mut self, dice: &mut Dice, keycode: u32, name: &'static str) {
        if !self.gapless {
            self.settle();
        }
        self.press(dice, keycode, name);
    }

    /// Control+Alt and a letter: the undo hotkey.
    fn chord(&mut self, dice: &mut Dice, letter: char) {
        self.settle();
        let origin = key_for(letter, 0).expect("a Latin letter");
        self.acts.push(Act::Key(Raw { pressed: true, keycode: CONTROL_KEYCODE, name: "Control_L" }));
        self.acts.push(Act::Key(Raw { pressed: true, keycode: ALT_KEYCODE, name: "Alt_L" }));
        self.press(dice, origin.keycode, "");
        self.settle();
        self.acts.push(Act::Key(Raw { pressed: false, keycode: ALT_KEYCODE, name: "Alt_L" }));
        self.acts.push(Act::Key(Raw { pressed: false, keycode: CONTROL_KEYCODE, name: "Control_L" }));
    }
}

fn capitalised(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// One walk of the person: sentences in two languages with what people do between the words.
fn script(dice: &mut Dice, gapless: bool) -> Vec<Act> {
    let mut typist = Typist { acts: Vec::new(), lingering: None, shift: false, gapless };
    let mut language = dice.below(2);
    for _ in 0..3 + dice.below(4) {
        let words = 1 + dice.below(7);
        for position in 0..words {
            if dice.one_in(4) {
                language = 1 - language;
            }
            let word = *dice.of(if language == 1 { RUSSIAN } else { ENGLISH });
            let word = match dice.below(30) {
                0 => word.to_uppercase(),
                1..=3 => capitalised(word),
                _ if position == 0 && dice.one_in(2) => capitalised(word),
                _ => word.to_owned(),
            };
            typist.text(dice, &word, language);
            match dice.below(60) {
                0..=3 => typist.acts.push(Act::Wait(dice.seconds(0.2, 3.0))),
                4..=6 => typist.named(dice, PAUSE_KEYCODE, "Pause"),
                7..=8 => {
                    typist.named(dice, PAUSE_KEYCODE, "Pause");
                    typist.named(dice, PAUSE_KEYCODE, "Pause");
                }
                9 => typist.chord(dice, 'z'),
                10..=12 => {
                    for _ in 0..1 + dice.below(4) {
                        typist.named(dice, BACKSPACE_KEYCODE, "BackSpace");
                    }
                }
                13 => typist.acts.push(Act::Click),
                14 => typist.acts.push(Act::Layout),
                15 => {
                    for _ in 0..1 + dice.below(3) {
                        typist.named(dice, LEFT_KEYCODE, "Left");
                    }
                }
                16..=17 => {
                    let (keycode, name) = *dice.of(NAVIGATION);
                    typist.named(dice, keycode, name);
                }
                18 => {
                    typist.settle();
                    typist.acts.push(Act::Paste(dice.of(PASTED)));
                }
                19 => typist.acts.push(Act::Lag(dice.below(4))),
                20 => typist.acts.push(Act::Fail),
                21..=22 => {
                    // The undo hotkey once the next word is begun: a correction seen wrong a word later.
                    let joint = *dice.of(JOINTS);
                    typist.text(dice, joint, language);
                    let next = *dice.of(if language == 1 { RUSSIAN } else { ENGLISH });
                    let begun: String = next.chars().take(1 + dice.below(3)).collect();
                    typist.text(dice, &begun, language);
                    typist.chord(dice, 'z');
                }
                _ => {}
            }
            if position + 1 < words {
                let joint = *dice.of(JOINTS);
                typist.text(dice, joint, language);
            }
        }
        match dice.below(16) {
            0..=6 => typist.named(dice, RETURN_KEYCODE, "Return"),
            7..=8 => {
                typist.text(dice, ". ", language);
                typist.named(dice, RETURN_KEYCODE, "Return");
            }
            9 => typist.named(dice, TAB_KEYCODE, "Tab"),
            10 => {
                typist.settle();
                typist.acts.push(Act::Window);
            }
            11 => {
                typist.settle();
                typist.acts.push(Act::Password);
            }
            _ => typist.text(dice, ". ", language),
        }
        if dice.one_in(3) {
            typist.acts.push(Act::Wait(dice.seconds(0.5, 6.0)));
        }
    }
    typist.settle();
    typist.acts
}

fn drain(core: &mut EngineCore) {
    loop {
        while core.shared.qsize() != 0 {
            core.turn(0.0);
        }
        // The queue is empty: this turn is the timers'.
        core.turn(0.0);
        // What a timer's correction let go of is in the queue now (an Enter pressed while the correction was typed), and
        // the live loop takes it at once: left for the next call, it waited for as long as the person then paused.
        if core.shared.qsize() == 0 {
            break;
        }
    }
}

fn idle(core: &mut EngineCore, clock: &FakeClock, seconds: f64) {
    let mut left = seconds;
    while left > 0.0 {
        clock.advance(TIMER_STEP_SECONDS.min(left));
        left -= TIMER_STEP_SECONDS;
        drain(core);
    }
}

/// The person stops typing for `seconds`, or until they type again: a key pressed while a correction of that pause is
/// typed (`rush`) ends the pause. Waited out to its end, the pause stood between that key going down and its coming up,
/// and an Enter pressed so was held for seconds: the engine answers an Enter when the keys are up, and the walk took the
/// time it was held for the time it waited (walk 346 of the dice thrown in `inject_correction`, 13.11.2026).
fn pause(core: &mut EngineCore, clock: &FakeClock, desk: &Desk, seconds: f64) {
    let rushed = desk.lock().rushed_keys;
    let mut left = seconds;
    while left > 0.0 && desk.lock().rushed_keys == rushed {
        clock.advance(TIMER_STEP_SECONDS.min(left));
        left -= TIMER_STEP_SECONDS;
        drain(core);
    }
}

/// What one walk found: what broke, and how much of the engine it exercised.
#[derive(Default)]
struct Outcome {
    violations: Vec<String>,
    injections: usize,
    typo_corrections: usize,
    undone_across: usize,
    deferred: usize,
    dropped: usize,
    rushed: usize,
    /// Abbreviations replaced, and selections converted.
    expansions: usize,
    selections: usize,
    /// The lines the window took with Enter, and what it shows at the end.
    text: String,
}

#[derive(Clone, Copy)]
struct Walk {
    holds: bool,
    reads_field: bool,
    typos: bool,
    /// The engine may be behind even when the person clicks, changes the window or the layout.
    stalls: bool,
    /// The hook names no window for a key, as every hook did before 13.11.2026.
    unnamed: bool,
    /// Abbreviations, keys tapped alone, Enter with modifiers, selections, other programs' input, Telegram.
    wide: bool,
    /// Keys may reach the window between the engine's look at the keys typed and its correction.
    overtaken: bool,
    /// A correction may be typed while letters are held (`allows_pressed_letters_during_early_switch`), as on Windows.
    rolls: bool,
    /// Every letter comes up after the next key went down, an Enter and a Backspace among those keys.
    gapless: bool,
}

/// A watching hook, and a person who mostly lets a key go before the next.
const PLAIN: Walk = Walk { holds: false, reads_field: false, typos: false, stalls: false, unnamed: false, wide: false, overtaken: false, rolls: false, gapless: false };

fn walk(bundle: &mut Bundle, seed: u64, mode: Walk, verbose: bool) -> Outcome {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ seed.wrapping_mul(0xd6e8_feb8_6659_fd93));
    let clock = FakeClock::new();
    let acts = if mode.wide { wide_script(&mut dice, mode.gapless) } else { script(&mut dice, mode.gapless) };
    let group = i32::try_from(dice.below(2)).expect("small");
    let desk = Desk::new(mode, group, acts, dice.next() | 1, &clock, verbose);
    let mut core = engine_over(bundle, &desk, mode, &clock);
    let mut executed = 0;
    loop {
        let Some(act) = desk.lock().acts.pop_front() else {
            break;
        };
        if !matches!(act, Act::Key(_)) && !mode.stalls {
            // What takes a person a moment finds the engine caught up.
            drain(&mut core);
        }
        match act {
            Act::Key(raw) => {
                clock.advance(dice.seconds(0.02, 0.22));
                desk.key(raw);
            }
            Act::Wait(seconds) => {
                drain(&mut core);
                pause(&mut core, &clock, &desk, seconds);
            }
            Act::Click => {
                let mut state = desk.lock();
                state.caret = if dice.one_in(2) { dice.below(state.cells.len() + 1) } else { state.cells.len() };
                state.anchor = None;
                let (group, stamp) = (state.group, state.stamp());
                let line = format!("a click, the window shows «{}»", state.shown());
                state.note(line);
                let listener = state.listener.clone().expect("started");
                drop(state);
                listener(KeyEvent { pressed: true, key_name: "Pointer".to_owned(), characters: vec![String::new(), String::new()], group, timestamp: stamp, ..KeyEvent::default() });
            }
            Act::Layout => {
                let mut state = desk.lock();
                state.group = 1 - state.group;
                let line = format!("the person switches the layout to {}", state.group);
                state.note(line);
            }
            Act::Window | Act::Password => {
                let mut state = desk.lock();
                let masked = matches!(act, Act::Password);
                state.another_field(masked);
                if mode.stalls {
                    state.presses_behind = dice.below(3);
                }
                state.note(if masked { "another window, a password field".to_owned() } else { "another window".to_owned() });
            }
            Act::Paste(text) => {
                desk.lock().clipboard = text;
                let letter = key_for('v', 0).expect("a Latin letter").keycode;
                for raw in [
                    Raw { pressed: true, keycode: CONTROL_KEYCODE, name: "Control_L" },
                    Raw { pressed: true, keycode: letter, name: "" },
                    Raw { pressed: false, keycode: letter, name: "" },
                    Raw { pressed: false, keycode: CONTROL_KEYCODE, name: "Control_L" },
                ] {
                    clock.advance(dice.seconds(0.02, 0.1));
                    desk.key(raw);
                }
            }
            Act::Program(name) => {
                let mut state = desk.lock();
                state.another_field(false);
                state.application = name;
                if mode.stalls {
                    state.presses_behind = dice.below(3);
                }
                state.note(format!("another program: {name}"));
            }
            Act::Foreign(text) => {
                let mut state = desk.lock();
                if !state.holding {
                    state.take_selection_out();
                    let (group, stamp, window) = (state.group, state.stamp(), if state.names_window { state.window } else { 0 });
                    // Characters sent as they are (remote control, an input method), or keys pressed by a macro.
                    let packets = dice.one_in(2);
                    let mut events = Vec::new();
                    for wanted in text.chars() {
                        let Some(origin) = key_for(wanted, 0).or_else(|| key_for(wanted, 1)) else { continue };
                        let characters = characters_of(origin.keycode, origin.shift).expect("a key");
                        let character = if packets { wanted } else { characters[usize::try_from(group).expect("a layout")] };
                        let caret = state.caret;
                        state.cells.insert(caret, Cell { character, origin: (!packets).then_some(origin) });
                        state.caret += 1;
                        events.push(if packets {
                            KeyEvent { pressed: true, keycode: 231, key_name: "Packet".to_owned(), group, timestamp: stamp, window, foreign: true, ..KeyEvent::default() }
                        } else {
                            KeyEvent { pressed: true, keycode: origin.keycode, key_name: character.to_string(), character: character.to_string(), characters: characters.iter().map(char::to_string).collect(), group, timestamp: stamp, window, foreign: true, state: if origin.shift { SHIFT_MASK } else { 0 }, ..KeyEvent::default() }
                        });
                    }
                    let line = format!("another program types ({}), the window shows «{}»", if packets { "characters" } else { "keys" }, state.shown());
                    state.note(line);
                    let listener = state.listener.clone().expect("started");
                    drop(state);
                    for press in events {
                        listener(press.clone());
                        listener(KeyEvent { pressed: false, ..press });
                    }
                }
            }
            Act::Lag(behind) => desk.lock().reader_lag = behind,
            Act::Fail => desk.lock().failing = true,
        }
        // The engine's worker: most of the time it keeps up, sometimes it is a key or several behind.
        match dice.below(20) {
            0..=13 => drain(&mut core),
            14..=17 => {
                core.turn(0.0);
            }
            _ => {}
        }
        let plans = core.executed.as_ref().map_or(&[][..], Vec::as_slice);
        let mut state = desk.lock();
        for plan in &plans[executed..] {
            let line = format!("    the plan was {} ({}): «{}» to «{}»", plan.mode, if plan.automatic { "the engine's own" } else { "asked for" }, plan.original, plan.replacement);
            state.note(line);
            if state.typed_in_excluded && plan.automatic {
                state.violation(format!("the engine's own correction ({}) in an excluded program", plan.mode));
            }
        }
        state.typed_in_excluded = false;
        executed = plans.len();
        if let Some(text) = unknown_text(&core, &state) {
            state.violation(text);
        }
        if !state.violations.is_empty() {
            let found = std::mem::take(&mut state.violations);
            let journal: Vec<String> = state.journal.iter().cloned().collect();
            drop(state);
            return finish(bundle, core, &desk, vec![format!("{}\n    {}", found[0], journal.join("\n    "))]);
        }
    }
    drain(&mut core);
    idle(&mut core, &clock, SETTLE_SECONDS);
    let mut found = Vec::new();
    {
        let state = desk.lock();
        let journal: Vec<String> = state.journal.iter().cloned().collect();
        if let Some(text) = state.violations.first() {
            found.push(format!("{text}\n    {}", journal.join("\n    ")));
        }
        if state.holding || !state.held.is_empty() || state.deferred.is_some() {
            found.push(format!(
                "the keyboard stays held after the person stopped: holding {}, {} keys kept back, an action waiting: {}\n    {}",
                state.holding,
                state.held.len(),
                state.deferred.is_some(),
                journal.join("\n    ")
            ));
        }
        if state.held_keys != state.replayed_keys {
            found.push(format!("keys were kept back and not all typed again: {} and {}\n    {}", state.held_keys, state.replayed_keys, journal.join("\n    ")));
        }
        if core.shared.current_group() != i64::from(state.group) {
            found.push(format!("the engine ends up with another layout than the keyboard: {} and {}\n    {}", core.shared.current_group(), state.group, journal.join("\n    ")));
        }
        if verbose {
            println!("{}", journal.join("\n"));
        }
    }
    finish(bundle, core, &desk, found)
}

/// What the engine takes for the text before the caret and the window does not show, when nothing is on its way.
fn unknown_text(core: &EngineCore, state: &DeskState) -> Option<String> {
    if core.shared.qsize() != 0 || core.pending.is_some() || core.field_wait.is_some() || core.deferred_action.is_some() || core.shared.waits_behind()
        || state.holding || core.shared.focus_window() != Some(state.window) || (state.masked && !state.read) || core.untracked_token {
        return None;
    }
    let before: Vec<char> = state.cells[..state.caret].iter().map(|cell| cell.character).collect();
    // Key by key: what the window shows is one of the two characters of the key the engine holds there.
    let stands = |keys: &[&Arc<KeyEvent>]| {
        before.len() >= keys.len()
            && before[before.len() - keys.len()..].iter().zip(keys).all(|(shown, key)| key.character.chars().eq([*shown]) || key.characters.iter().any(|character| character.chars().eq([*shown])))
    };
    let text = |keys: &[&Arc<KeyEvent>]| keys.iter().map(|key| key.character.as_str()).collect::<String>();
    if !core.strokes.is_empty() {
        let keys: Vec<_> = core.strokes.iter().collect();
        return (!stands(&keys)).then(|| format!("the engine takes «{}» for the word before the caret, the window shows «{}»", text(&keys), state.shown()));
    }
    if !core.last_committed_stale && core.symbol_strokes.is_empty()
        && let Some(last) = &core.last_committed
        && last.replaced.is_empty()
    {
        let keys: Vec<_> = last.head.iter().chain(&last.strokes).chain(&last.trailing).chain(last.boundary.iter().filter(|boundary| !boundary.deferred)).collect();
        return (!stands(&keys)).then(|| format!("the engine takes «{}» for the last word before the caret, the window shows «{}»", text(&keys), state.shown()));
    }
    None
}

/// A program of the default exclusions.
const EXCLUDED_PROGRAM: &str = "KeePassXC";
const PROGRAMS: &[&str] = &["editor", "Telegram Desktop", "Telegram Desktop", EXCLUDED_PROGRAM];
const ABBREVIATIONS: &[(&str, &str)] = &[
    (";sig", "С уважением,\nИван"), ("btw", "by the way"), ("addr", "Long Street 5"), ("т.е.", "то есть"), ("->", "→"), ("спс", "спасибо большое"), ("ps1", "PowerShell"), (";now", "{date}"), (";clip", "{clipboard}"), ("ок", "хорошо, договорились"),
];

/// The moment of every walk: the date an abbreviation writes is the same on any day the walks are run.
fn the_day() -> LocalTime {
    LocalTime { year: 2026, month: 12, day: 2, hour: 14, minute: 35, second: 9, millisecond: 0 }
}

/// The settings of a wide walk, drawn for it.
fn widen(core: &mut EngineCore, desk: &Arc<Desk>) {
    let mut dice = Dice(desk.lock().dice.0 ^ 0x9e37_79b9);
    let store = Arc::new(SnippetStore::in_memory());
    if !dice.one_in(4) {
        for (trigger, text) in ABBREVIATIONS {
            store.save(None, trigger, text).expect("a valid abbreviation");
            if !text.contains('{') {
                desk.lock().texts.push((*text).to_owned());
            }
        }
    }
    set_local_clock(the_day);
    desk.lock().texts.push(render_snippet("{date}", &the_day(), None));
    core.shared.set_snippets_active(store.active());
    core.snippets = store;
    let settings = core.settings.clone();
    let set = |path: &str, value: serde_json::Value| settings.set(path, value, false).expect("in memory");
    set("general.snippets_instant", dice.one_in(2).into());
    set("general.snippets_ghost", dice.one_in(2).into());
    let keys = ["Shift_L", "Shift_R", "Control_L", "Control_R"];
    for path in ["detection.layout_switch_key", "detection.convert_last_key", "detection.english_key", "detection.russian_key"] {
        set(path, "".into());
    }
    match dice.below(5) {
        0 => set("detection.layout_switch_key", (*dice.of(&["Shift_L", "Shift_R", "Control_L", "Control_R", "Shift"])).into()),
        1 => set("detection.convert_last_key", (*dice.of(&keys)).into()),
        2 => {
            set("detection.english_key", "Control_L".into());
            set("detection.russian_key", "Control_R".into());
        }
        3 => {
            set("detection.layout_switch_key", "Control_L".into());
            set("detection.convert_last_key", "Shift_R".into());
        }
        _ => {}
    }
    set("detection.double_tap_converts", dice.one_in(2).into());
    set("detection.both_shifts_toggle", dice.one_in(3).into());
    for path in ["detection.correct_on_enter", "detection.correct_on_tab", "detection.correct_on_pause", "detection.early_switch", "detection.correct_on_punctuation", "detection.respect_manual_layout", "detection.hold_after_caret_move"] {
        set(path, (!dice.one_in(7)).into());
    }
    set("detection.injected_input", dice.one_in(6).into());
}

/// A walk with what `script` leaves out.
fn wide_script(dice: &mut Dice, gapless: bool) -> Vec<Act> {
    let mut typist = Typist { acts: Vec::new(), lingering: None, shift: false, gapless };
    let mut language = dice.below(2);
    if dice.one_in(2) {
        typist.acts.push(Act::Program("Telegram Desktop"));
    }
    for _ in 0..4 + dice.below(5) {
        let words = 1 + dice.below(5);
        for position in 0..words {
            if dice.one_in(4) {
                language = 1 - language;
            }
            if dice.one_in(9) {
                typist.text(dice, "\"", 1);
                if dice.one_in(3) {
                    typist.settle();
                    typist.acts.push(Act::Paste(dice.of(PASTED)));
                }
            }
            if dice.one_in(6) {
                // Any key of the keyboard, also a sign no word has.
                for _ in 0..1 + dice.below(2) {
                    let key = &KEYS[dice.below(KEYS.len())];
                    let any = key.characters[language].to_string();
                    typist.text(dice, &any, language);
                }
            }
            if dice.one_in(5) {
                let (trigger, _) = *dice.of(ABBREVIATIONS);
                let begun: String = trigger.chars().take(if dice.one_in(3) { 1 + dice.below(trigger.chars().count()) } else { 99 }).collect();
                let layout = if dice.one_in(3) { language } else { usize::from(trigger.chars().any(|character| ('а'..='я').contains(&character))) };
                typist.text(dice, &begun, layout);
                if dice.one_in(3) {
                    typist.named(dice, TAB_KEYCODE, "Tab");
                }
            } else {
                let word = *dice.of(if language == 1 { RUSSIAN } else { ENGLISH });
                let word = if position == 0 && dice.one_in(3) { capitalised(word) } else { word.to_owned() };
                typist.text(dice, &word, language);
            }
            match dice.below(44) {
                0..=2 => typist.acts.push(Act::Wait(dice.seconds(0.2, 3.0))),
                3..=5 => typist.named(dice, PAUSE_KEYCODE, "Pause"),
                6 => typist.chord(dice, 'z'),
                7..=8 => {
                    for _ in 0..1 + dice.below(4) {
                        typist.named(dice, BACKSPACE_KEYCODE, "BackSpace");
                    }
                }
                9 => typist.acts.push(Act::Click),
                10 => typist.acts.push(Act::Layout),
                11..=16 => {
                    let (keycode, name) = *dice.of(&[(SHIFT_KEYCODE, "Shift_L"), (SHIFT_RIGHT_KEYCODE, "Shift_R"), (CONTROL_KEYCODE, "Control_L"), (CONTROL_RIGHT_KEYCODE, "Control_R")]);
                    for _ in 0..1 + dice.below(2) {
                        typist.tap(keycode, name);
                    }
                }
                17 => {
                    typist.settle();
                    for (pressed, keycode, name) in [(true, SHIFT_KEYCODE, "Shift_L"), (true, SHIFT_RIGHT_KEYCODE, "Shift_R"), (false, SHIFT_KEYCODE, "Shift_L"), (false, SHIFT_RIGHT_KEYCODE, "Shift_R")] {
                        typist.acts.push(Act::Key(Raw { pressed, keycode, name }));
                    }
                }
                18..=23 => {
                    // A selection, and what is done with it.
                    if dice.one_in(3) {
                        typist.with(CONTROL_KEYCODE, "Control_L", key_for('a', 0).expect("a key").keycode, "");
                    } else {
                        typist.set_shift(true);
                        for _ in 0..1 + dice.below(5) {
                            let (keycode, name) = if dice.one_in(6) { (HOME_KEYCODE, "Home") } else { (LEFT_KEYCODE, "Left") };
                            typist.named(dice, keycode, name);
                        }
                        typist.set_shift(false);
                    }
                    match dice.below(6) {
                        0..=1 => typist.named(dice, PAUSE_KEYCODE, "Pause"),
                        2 => typist.with(SHIFT_KEYCODE, "Shift_L", PAUSE_KEYCODE, "Pause"),
                        3 => typist.with(ALT_KEYCODE, "Alt_L", PAUSE_KEYCODE, "Pause"),
                        4 => typist.named(dice, BACKSPACE_KEYCODE, "BackSpace"),
                        _ => {}
                    }
                }
                24..=25 => typist.with(SHIFT_KEYCODE, "Shift_L", RETURN_KEYCODE, "Return"),
                26..=27 => typist.with(CONTROL_KEYCODE, "Control_L", RETURN_KEYCODE, "Return"),
                28..=29 => {
                    typist.settle();
                    typist.acts.push(Act::Foreign(dice.of(&["remote", "привет ", "x"])));
                }
                30 => typist.chord(dice, 'p'),
                31 => {
                    typist.settle();
                    typist.acts.push(Act::Paste(dice.of(PASTED)));
                }
                32 => typist.acts.push(Act::Lag(dice.below(4))),
                33 => typist.acts.push(Act::Fail),
                34 => typist.named(dice, TAB_KEYCODE, "Tab"),
                35 => {
                    typist.settle();
                    typist.acts.push(Act::Program(dice.of(PROGRAMS)));
                }
                36 => typist.named(dice, LEFT_KEYCODE, "Left"),
                _ => {}
            }
            if position + 1 < words {
                let joint = *dice.of(JOINTS);
                typist.text(dice, joint, language);
            }
        }
        match dice.below(12) {
            0..=4 => typist.named(dice, RETURN_KEYCODE, "Return"),
            5 => typist.named(dice, TAB_KEYCODE, "Tab"),
            6 => {
                typist.settle();
                typist.acts.push(Act::Password);
            }
            7 => {
                typist.settle();
                typist.acts.push(Act::Program(dice.of(PROGRAMS)));
            }
            _ => typist.text(dice, ". ", language),
        }
        if dice.one_in(3) {
            typist.acts.push(Act::Wait(dice.seconds(0.5, 6.0)));
        }
    }
    typist.settle();
    typist.acts
}

/// The engine over a desk, with the settings the program ships with but those the walk names.
fn engine_over(bundle: &mut Bundle, desk: &Arc<Desk>, mode: Walk, clock: &FakeClock) -> EngineCore {
    if mode.wide {
        let mut state = desk.lock();
        let mut dice = Dice(state.dice.0 ^ 0x5bd1_e995);
        state.swallows = state.holds && dice.one_in(3);
        state.reports_selection = dice.one_in(2);
        state.reselects = dice.one_in(2);
    }
    let reader: Option<Arc<dyn FieldReader>> = mode.reads_field.then(|| -> Arc<dyn FieldReader> { Arc::new(DeskReader { desk: desk.clone() }) });
    let mut core = bundle.core_over(desk.clone(), reader, clock, mode.typos);
    core.settings.set("detection.context_read_field", mode.reads_field.into(), false).expect("in memory");
    if mode.wide {
        widen(&mut core, desk);
    }
    core.apply_commands();
    desk.start(core.shared.key_listener()).expect("the model starts");
    desk.set_key_filter(Some(core.shared.key_filter()));
    core
}

fn finish(bundle: &mut Bundle, core: EngineCore, desk: &Desk, violations: Vec<String>) -> Outcome {
    let stores = core.settings.path.parent().expect("a folder").to_path_buf();
    bundle.take_back(core);
    // The settings, rules and words this walk stored are not the next walk's.
    for entry in std::fs::read_dir(stores).into_iter().flatten().flatten() {
        if entry.path().is_file() && !entry.path().to_string_lossy().contains(".log") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let state = desk.lock();
    Outcome {
        violations,
        injections: state.injections,
        typo_corrections: state.typo_corrections,
        undone_across: state.undone_across,
        deferred: state.deferred_actions,
        dropped: state.dropped_actions,
        rushed: state.rushed_keys,
        expansions: state.expansions,
        selections: state.selections,
        text: format!("{:?} {}", state.submitted, state.shown()),
    }
}

const WALKS: u64 = 600;

/// The seeds of a run: 1 to `WALKS`, or what `KS_INTEGRITY_SEEDS=<first>:<count>` names, for a longer search by hand.
fn seeds() -> (u64, u64) {
    std::env::var("KS_INTEGRITY_SEEDS").map_or((1, WALKS), |asked| {
        let (first, count) = asked.split_once(':').expect("<first seed>:<count>");
        (first.parse().expect("a seed"), count.parse().expect("a count"))
    })
}

fn walks(mode: Walk, name: &str) {
    let (first, count) = seeds();
    let mut bundle = Bundle::load(None);
    let mut failures: BTreeMap<String, (u64, String, usize)> = BTreeMap::new();
    let mut total = Outcome::default();
    let mut dropped_at: Vec<u64> = Vec::new();
    for seed in first..first + count {
        let outcome = walk(&mut bundle, seed, mode, false);
        total.injections += outcome.injections;
        total.typo_corrections += outcome.typo_corrections;
        total.undone_across += outcome.undone_across;
        total.deferred += outcome.deferred;
        total.dropped += outcome.dropped;
        total.rushed += outcome.rushed;
        total.expansions += outcome.expansions;
        total.selections += outcome.selections;
        if outcome.dropped != 0 && dropped_at.len() < 12 {
            dropped_at.push(seed);
        }
        for violation in outcome.violations {
            // One line per kind of failure: the first words of it, without the text it happened in.
            let kind: String = violation.split(['«', ':']).next().unwrap_or_default().trim().to_owned();
            let entry = failures.entry(kind).or_insert((seed, violation, 0));
            entry.2 += 1;
        }
    }
    bundle.clean();
    println!(
        "{name}: {count} walks, {} corrections ({} of typos, {} undos across later words), {} Enters and Tabs kept back ({} not passed on), {} keys pressed while a correction was typed",
        total.injections, total.typo_corrections, total.undone_across, total.deferred, total.dropped, total.rushed
    );
    println!("{name}: the first walks with an Enter or Tab not passed on: {dropped_at:?}; {} abbreviations, {} selections", total.expansions, total.selections);
    for (kind, (seed, example, count)) in &failures {
        println!("{name}: {count} walks: {kind}\n  first at seed {seed}:\n    {example}");
    }
    assert!(failures.is_empty(), "{name}: {} kinds of failure", failures.len());
    // A walk that corrects nothing checks nothing.
    assert!(total.injections > usize::try_from(count).expect("small"), "{name}: only {} corrections", total.injections);
}

/// `KS_INTEGRITY_WALK=<mode letters>:<seed>` walks one seed with every key in the journal and prints it; the letters are
/// h (the hook keeps keys back), f (the field is read), t (typo corrections), s (the engine may stall anywhere), u (the
/// hook names no window for a key), w (`Walk::wide`), o (`Walk::overtaken`), r (`Walk::rolls`), g (`Walk::gapless`).
/// With `KS_INTEGRITY_LOG=<file>` the engine's technical log goes to that file.
#[test]
fn one_walk_looked_at_closely() {
    let Some(asked) = std::env::var_os("KS_INTEGRITY_WALK") else {
        return;
    };
    let asked = asked.to_string_lossy().into_owned();
    let (letters, seed) = asked.split_once(':').expect("<mode letters>:<seed>");
    let mode = Walk { holds: letters.contains('h'), reads_field: letters.contains('f'), typos: letters.contains('t'), stalls: letters.contains('s'), unnamed: letters.contains('u'), wide: letters.contains('w'), overtaken: letters.contains('o'), rolls: letters.contains('r'), gapless: letters.contains('g') };
    let log = std::env::var_os("KS_INTEGRITY_LOG").map(std::path::PathBuf::from);
    let mut bundle = Bundle::load(log.as_deref());
    let outcome = walk(&mut bundle, seed.parse().expect("a seed"), mode, true);
    bundle.clean();
    for violation in &outcome.violations {
        println!("{violation}");
    }
    println!("{} corrections, {} violations", outcome.injections, outcome.violations.len());
}

/// A hook that names the window of each key changes nothing while the engine has taken every key by the time another
/// window comes to the front: the same walks end in the same text after the same corrections. A key taken for a key of
/// another window by mistake would leave its word as typed, and no walk calls a word left as typed a failure.
#[test]
fn naming_the_window_of_a_key_changes_nothing_while_the_engine_keeps_up() {
    let mut bundle = Bundle::load(None);
    let named = Walk { holds: true, reads_field: true, typos: true, ..PLAIN };
    for seed in 1..=NAMED_WALKS {
        let with = walk(&mut bundle, seed, named, false);
        let without = walk(&mut bundle, seed, Walk { unnamed: true, ..named }, false);
        assert_eq!((&with.text, with.injections, with.deferred, with.dropped), (&without.text, without.injections, without.deferred, without.dropped), "walk {seed}");
        assert!(with.violations.is_empty() && without.violations.is_empty(), "walk {seed}");
    }
    bundle.clean();
}

const NAMED_WALKS: u64 = 80;

#[test]
fn the_text_stays_the_users_where_the_hook_only_watches() {
    walks(PLAIN, "watching hook");
}

#[test]
fn the_text_stays_the_users_where_the_hook_only_watches_and_the_field_is_read() {
    walks(Walk { reads_field: true, typos: true, ..PLAIN }, "watching hook, field read, typos");
}

#[test]
fn the_text_stays_the_users_where_the_hook_keeps_keys_back() {
    walks(Walk { holds: true, ..PLAIN }, "holding hook");
}

#[test]
fn the_text_stays_the_users_where_the_hook_keeps_keys_back_and_the_field_is_read() {
    walks(Walk { holds: true, reads_field: true, typos: true, ..PLAIN }, "holding hook, field read, typos");
}

#[test]
fn wide_holding_hook() {
    walks(Walk { holds: true, wide: true, ..PLAIN }, "wide, holding hook");
}

#[test]
fn wide_holding_hook_field_read() {
    walks(Walk { holds: true, reads_field: true, typos: true, wide: true, ..PLAIN }, "wide, holding hook, field read, typos");
}

/// Windows types a correction while the letters of the next word are held.
#[test]
fn wide_holding_hook_over_held_letters() {
    walks(Walk { holds: true, wide: true, rolls: true, ..PLAIN }, "wide, holding hook, over held letters");
}

#[test]
fn the_text_stays_the_users_where_a_correction_is_typed_over_held_letters_and_the_field_is_read() {
    walks(Walk { holds: true, reads_field: true, typos: true, stalls: true, rolls: true, ..PLAIN }, "over held letters, field read, typos, a stalling engine");
}

#[test]
fn wide_watching_hook() {
    walks(Walk { wide: true, ..PLAIN }, "wide, watching hook");
}

#[test]
fn wide_watching_hook_field_read() {
    walks(Walk { reads_field: true, typos: true, wide: true, ..PLAIN }, "wide, watching hook, field read, typos");
}

/// The words of a quick typist overlap, and so does the Enter behind the last of them: on X11 it went on ahead of the words read after the
/// first correction, and the corrections of those came behind it, into the next line (a review, 31.12.2026).
#[test]
fn the_text_stays_the_users_where_every_key_overlaps_the_next() {
    for (mode, name) in [
        (PLAIN, "no gap, watching hook"),
        (Walk { reads_field: true, typos: true, ..PLAIN }, "no gap, watching hook, field read, typos"),
        (Walk { holds: true, reads_field: true, ..PLAIN }, "no gap, holding hook, field read"),
        (Walk { holds: true, reads_field: true, typos: true, rolls: true, ..PLAIN }, "no gap, over held letters, field read, typos"),
    ] {
        walks(Walk { gapless: true, ..mode }, name);
    }
}

#[test]
fn wide_every_key_overlaps_the_next() {
    for (mode, name) in [
        (Walk { reads_field: true, ..PLAIN }, "wide, no gap, watching hook, field read"),
        (Walk { holds: true, stalls: true, ..PLAIN }, "wide, no gap, holding hook, a stalling engine"),
        (Walk { holds: true, reads_field: true, rolls: true, ..PLAIN }, "wide, no gap, over held letters, field read"),
    ] {
        walks(Walk { wide: true, gapless: true, ..mode }, name);
    }
}

/// Nothing keeps a key back on X11, and one pressed in the milliseconds between the engine's look at the keys typed and the
/// first Backspace stood after the word unknown to the correction, which erased it for a letter of the word: `hellсловов`
/// for `hello слово`.
#[test]
fn the_text_stays_the_users_where_keys_come_ahead_of_a_correction() {
    walks(Walk { overtaken: true, ..PLAIN }, "keys ahead of a correction");
}

#[test]
fn wide_keys_ahead_of_a_correction_field_read() {
    walks(Walk { reads_field: true, typos: true, wide: true, overtaken: true, ..PLAIN }, "wide, keys ahead of a correction, field read, typos");
}

#[test]
fn wide_stalling() {
    walks(Walk { holds: true, reads_field: true, typos: true, stalls: true, wide: true, ..PLAIN }, "wide, holding hook, field read, a stalling engine");
}

#[test]
fn the_text_stays_the_users_when_the_engine_stalls() {
    walks(Walk { holds: true, reads_field: true, stalls: true, ..PLAIN }, "holding hook, field read, a stalling engine");
}

/// One desk and its engine for a scene typed by hand: every key finds the engine caught up, unless the scene says otherwise.
struct Scene {
    desk: Arc<Desk>,
    core: EngineCore,
    clock: FakeClock,
}

impl Scene {
    fn new(bundle: &mut Bundle, holds: bool, reads_field: bool) -> Scene {
        let clock = FakeClock::new();
        let mode = Walk { holds, reads_field, ..PLAIN };
        let desk = Desk::new(mode, 0, Vec::new(), 1, &clock, true);
        let core = engine_over(bundle, &desk, mode, &clock);
        Scene { desk, core, clock }
    }

    fn raw(&mut self, raw: Raw) {
        self.clock.advance(0.06);
        self.desk.key(raw);
        drain(&mut self.core);
    }

    fn tap(&mut self, keycode: u32, name: &'static str) {
        self.raw(Raw { pressed: true, keycode, name });
        self.raw(Raw { pressed: false, keycode, name });
    }

    /// The keys of `text` as someone who means `layout` presses them.
    fn text(&mut self, text: &str, layout: usize) {
        for character in text.chars() {
            let origin = key_for(character, layout).expect("a key of the keyboard");
            if origin.shift {
                self.raw(Raw { pressed: true, keycode: SHIFT_KEYCODE, name: "Shift_L" });
            }
            self.tap(origin.keycode, "");
            if origin.shift {
                self.raw(Raw { pressed: false, keycode: SHIFT_KEYCODE, name: "Shift_L" });
            }
        }
    }

    fn idle(&mut self, seconds: f64) {
        idle(&mut self.core, &self.clock, seconds);
    }

    /// A click at the end of the text.
    fn click(&mut self) {
        let (group, stamp, listener) = {
            let state = self.desk.lock();
            (state.group, state.stamp(), state.listener.clone().expect("started"))
        };
        self.clock.advance(0.06);
        listener(KeyEvent { pressed: true, key_name: "Pointer".to_owned(), characters: vec![String::new(), String::new()], group, timestamp: stamp, ..KeyEvent::default() });
        drain(&mut self.core);
    }

    fn shown(&self) -> String {
        self.desk.lock().shown()
    }

    /// Another window comes to the front by itself, with `text` in its field: no click and no key tells the engine.
    fn another_window(&mut self, text: &str) {
        let mut state = self.desk.lock();
        state.another_field(false);
        state.cells = text.chars().map(|character| Cell { character, origin: None }).collect();
        state.caret = state.cells.len();
    }

    /// The keys of `text` as someone who means `layout` presses them, while the engine takes none of them.
    fn behind(&mut self, text: &str, layout: usize) {
        for character in text.chars() {
            let keycode = key_for(character, layout).expect("a key of the keyboard").keycode;
            for pressed in [true, false] {
                self.clock.advance(0.03);
                self.desk.key(Raw { pressed, keycode, name: "" });
            }
        }
    }

    /// A key that went to a window which came to the front and went away again (a pop-up): the hook names that window,
    /// the field in front has nothing of the key, and the engine has not taken it yet.
    fn key_of_a_window_gone(&mut self, keycode: u32, name: &str, character: &str) {
        let (group, stamp, listener) = {
            let state = self.desk.lock();
            (state.group, state.stamp(), state.listener.clone().expect("started"))
        };
        self.clock.advance(0.06);
        for pressed in [true, false] {
            listener(KeyEvent {
                pressed,
                keycode,
                key_name: name.to_owned(),
                character: character.to_owned(),
                characters: vec![character.to_owned(), character.to_owned()],
                group,
                timestamp: stamp,
                window: WINDOW_GONE,
                ..KeyEvent::default()
            });
        }
    }

    /// Nothing went wrong on the way, and the keyboard is the person's again.
    fn ends_clean(self, bundle: &mut Bundle) {
        bundle.take_back(self.core);
        let state = self.desk.lock();
        let journal: Vec<String> = state.journal.iter().cloned().collect();
        assert!(state.violations.is_empty(), "{:?}\n{}", state.violations, journal.join("\n"));
        assert!(!state.holding && state.held.is_empty() && state.deferred.is_none(), "the keyboard stays held\n{}", journal.join("\n"));
    }
}

const RETURN_DOWN: Raw = Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" };

/// The Enter after the last word of a message was in the window of X11 before the engine heard of it: `jr` was sent for `ок`,
/// and `php/` for `php.`. The engine asks for that Enter while there is something to correct, and answers it as soon as it
/// comes: its key and those still down come up for the engine only after the answer.
#[test]
fn an_enter_after_a_word_waits_for_its_correction_where_the_hook_only_watches() {
    let mut bundle = Bundle::load(None);
    for (words, sent, uncorrected) in [
        (&[("ок", 1)][..], "ок", "jr"),
        (&[("я люблю ", 1), ("php", 0), (".", 1)], "я люблю php.", "я люблю php/"),
    ] {
        // As it was, and as it is where the server gives no keyboard.
        for (refused, submitted) in [(true, uncorrected), (false, sent)] {
            let mut scene = Scene::new(&mut bundle, false, false);
            scene.desk.lock().enter_refused = refused;
            for (text, layout) in words {
                scene.text(text, *layout);
            }
            scene.raw(RETURN_DOWN);
            assert_eq!(scene.desk.lock().submitted, [submitted], "with the key still down");
            scene.raw(RETURN_UP);
            // The next line is the engine's as any other.
            scene.text("да", 1);
            scene.idle(2.0);
            assert_eq!(scene.shown(), "да|");
            scene.ends_clean(&mut bundle);
        }
    }
    // Typed faster than the engine takes the keys: the last letter still down as Enter goes down, a letter of the next line
    // down before Enter comes up.
    let [r, l, f] = [('к', 1), ('д', 1), ('а', 1)].map(|(letter, layout)| key_for(letter, layout).expect("a key").keycode);
    let mut scene = Scene::new(&mut bundle, false, false);
    scene.text("о", 1);
    for (pressed, keycode, name) in [(true, r, ""), (true, RETURN_KEYCODE, "Return"), (false, r, ""), (true, l, ""), (false, RETURN_KEYCODE, "Return"), (false, l, ""), (true, f, ""), (false, f, "")] {
        scene.clock.advance(0.03);
        scene.desk.key(Raw { pressed, keycode, name });
        if name.is_empty() && pressed && keycode == r {
            drain(&mut scene.core);
        }
    }
    drain(&mut scene.core);
    scene.idle(2.0);
    assert_eq!(scene.desk.lock().submitted, ["ок"]);
    assert_eq!(scene.shown(), "да|");
    scene.ends_clean(&mut bundle);
    // With Shift, which breaks a line in many programs, the word is corrected as well, while Shift is still down.
    let mut scene = Scene::new(&mut bundle, false, false);
    scene.text("ок", 1);
    scene.raw(Raw { pressed: true, keycode: SHIFT_KEYCODE, name: "Shift_L" });
    scene.raw(RETURN_DOWN);
    assert_eq!(scene.desk.lock().submitted, ["ок"]);
    scene.raw(RETURN_UP);
    scene.raw(Raw { pressed: false, keycode: SHIFT_KEYCODE, name: "Shift_L" });
    scene.ends_clean(&mut bundle);
    // A field that shows its text a moment late: the Enter waits for it with the correction, and for no key. It is asked for
    // before the field is read, which may take longer than two letters and an Enter.
    let mut scene = Scene::new(&mut bundle, false, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("так ", 1);
    scene.raw(RETURN_DOWN);
    assert!(scene.core.field_wait.is_some() && scene.desk.lock().submitted.is_empty());
    scene.desk.lock().reader_lag = 0;
    scene.idle(0.5);
    assert_eq!(scene.desk.lock().submitted, ["так "]);
    assert_eq!(scene.desk.lock().enter_wanted_at_read, Some(true));
    scene.raw(RETURN_UP);
    scene.ends_clean(&mut bundle);
}

/// The Enter is asked for only while something may be corrected before it: one in a list, in a game or on an empty line is
/// the window's at once, and repeats as it is held.
#[test]
fn an_enter_with_nothing_to_correct_before_it_is_not_asked_for() {
    let mut bundle = Bundle::load(None);
    let mut scene = Scene::new(&mut bundle, false, false);
    let wanted = |scene: &Scene| scene.desk.lock().enter_wanted;
    scene.tap(LEFT_KEYCODE, "Left");
    assert!(!wanted(&scene));
    scene.text("привет", 1);
    assert!(wanted(&scene), "a word");
    scene.text(" ", 1);
    assert!(!wanted(&scene), "its space has decided it");
    scene.text("php", 0);
    scene.text(" ", 0);
    scene.text(")", 0);
    assert!(wanted(&scene), "a sign");
    scene.raw(RETURN_DOWN);
    assert!(!wanted(&scene), "the line is over");
    scene.raw(RETURN_UP);
    scene.text("да", 1);
    scene.click();
    assert!(!wanted(&scene), "the caret is somewhere else");
    // Another action waits for its keys: a Tab that takes the text of an abbreviation, or a selection to convert.
    scene.text("да", 1);
    assert!(wanted(&scene));
    scene.core.deferred_action = Some(Arc::new(KeyEvent { key_name: "Tab".to_owned(), ..KeyEvent::default() }));
    scene.core.sync_enter_kept();
    assert!(!wanted(&scene));
    scene.core.deferred_action = None;
    scene.core.sync_enter_kept();
    assert!(wanted(&scene));
    scene.core.selection_pending = Some(PendingSelection { command: SelectionCommand::Layout, deadline: f64::MAX, or_switch: None, reported: false });
    scene.core.sync_enter_kept();
    assert!(!wanted(&scene));
    scene.core.selection_pending = None;
    // What the user has turned off, or a program they left out.
    scene.core.settings.set("detection.correct_on_enter", false.into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.text("д", 1);
    assert!(!wanted(&scene));
    scene.core.settings.set("detection.correct_on_enter", true.into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.text("а", 1);
    assert!(wanted(&scene));
    scene.desk.lock().application = EXCLUDED_PROGRAM;
    scene.text("да", 1);
    assert!(!wanted(&scene));
    scene.desk.lock().application = "editor";
    scene.text("да", 1);
    assert!(wanted(&scene));
    scene.core.shared.set_rule_editor_open(true);
    scene.idle(0.1);
    assert!(!wanted(&scene), "the rule window has the keyboard");
    scene.ends_clean(&mut bundle);
}

/// Where X11 gives no keyboard, the Enter that answers the rule prompt is in the window all the same, and the word before it
/// is over. `Djn`, Pause twice, Enter and a word of six letters: Pause converted nine keys on a line of six.
#[test]
fn an_enter_the_watching_hook_could_not_keep_ends_the_word_under_the_prompt() {
    let mut bundle = Bundle::load(None);
    // A backend says so only if it cannot keep a key back: the model editor of the replays is not asked to, and an Enter
    // asked of it changes nothing.
    let editor = ks_replay::harness::Backend::new("editor", 0, Vec::new());
    editor.want_enter(true);
    assert!(editor.filters_keys());
    let mut scene = Scene::new(&mut bundle, false, false);
    scene.desk.lock().enter_refused = true;
    scene.text("Вот", 1);
    scene.tap(PAUSE_KEYCODE, "Pause");
    assert_eq!(scene.shown(), "Вот|");
    scene.tap(PAUSE_KEYCODE, "Pause");
    assert!(scene.core.shared.learning_prompt().is_some(), "the second press offers a rule");
    scene.tap(RETURN_KEYCODE, "Return");
    assert!(scene.core.shared.learning_prompt().is_none(), "Enter answers the prompt");
    scene.text("строка", 1);
    assert_eq!(scene.shown(), "строка|");
    scene.tap(PAUSE_KEYCODE, "Pause");
    assert_eq!(scene.shown(), "cnhjrf|");
    scene.ends_clean(&mut bundle);
    // Kept back, it answers the prompt and goes no further, as on every other system: the word goes on. So it is once the
    // word is over, with nothing to correct.
    let mut scene = Scene::new(&mut bundle, false, false);
    scene.text("Вот", 1);
    scene.tap(PAUSE_KEYCODE, "Pause");
    scene.tap(PAUSE_KEYCODE, "Pause");
    scene.tap(RETURN_KEYCODE, "Return");
    assert!(scene.core.shared.learning_prompt().is_none(), "Enter answers the prompt");
    assert_eq!(scene.shown(), "Вот|");
    scene.text(" ", 1);
    scene.tap(PAUSE_KEYCODE, "Pause");
    scene.tap(PAUSE_KEYCODE, "Pause");
    assert!(scene.core.shared.learning_prompt().is_some());
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.shown(), "Вот |");
    scene.ends_clean(&mut bundle);
    // Escape closes the prompt and types nothing: the word goes on.
    let mut scene = Scene::new(&mut bundle, false, false);
    scene.text("Вот", 1);
    scene.tap(PAUSE_KEYCODE, "Pause");
    scene.tap(PAUSE_KEYCODE, "Pause");
    assert!(scene.core.shared.learning_prompt().is_some());
    scene.tap(ESCAPE_KEYCODE, "Escape");
    assert!(scene.core.shared.learning_prompt().is_none());
    assert_eq!(scene.shown(), "Вот|");
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// A correction that waits for a field read late takes the letters typed on with it, and gives way to any other key: a
/// bracket before the next word stands in the window where the correction counts none.
#[test]
fn a_correction_that_waits_for_its_field_gives_way_to_other_keys() {
    let mut bundle = Bundle::load(None);
    // The letters of the next word alone: the correction is made, and they are typed again after it.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("перед ", 1);
    assert_eq!(scene.shown(), "gthtl |", "the field is behind: the correction waits");
    scene.text("о", 1);
    scene.desk.lock().reader_lag = 1;
    scene.idle(0.2);
    assert_eq!(scene.shown(), "перед о|");
    scene.ends_clean(&mut bundle);
    // A bracket and a letter go with it too.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("перед ", 1);
    scene.text("(о", 1);
    scene.desk.lock().reader_lag = 1;
    scene.idle(1.0);
    assert_eq!(scene.shown(), "перед (о|");
    scene.ends_clean(&mut bundle);
    // A Backspace: the same.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("перед ", 1);
    scene.tap(BACKSPACE_KEYCODE, "BackSpace");
    scene.desk.lock().reader_lag = 0;
    scene.idle(1.0);
    assert_eq!(scene.shown(), "gthtl|");
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// The keys of `text` pressed so that each comes up only after the next went down, with Shift held over neighbours that need it: a letter
/// by the key of its script, a sign and a space by that of `layout`. The last key stays down where `held` says so.
fn typed_without_a_gap(scene: &mut Scene, text: &str, layout: usize, held: bool) {
    let mut down: Option<Raw> = None;
    let mut shift = false;
    for character in text.chars() {
        let script = if character.is_ascii_alphabetic() { 0 } else if character.is_alphabetic() { 1 } else { layout };
        let origin = key_for(character, script).expect("a key of the keyboard");
        if let Some(same) = down.take_if(|raw| raw.keycode == origin.keycode) {
            scene.raw(Raw { pressed: false, ..same });
        }
        if shift != origin.shift {
            shift = origin.shift;
            scene.raw(Raw { pressed: shift, keycode: SHIFT_KEYCODE, name: "Shift_L" });
        }
        let raw = Raw { pressed: true, keycode: origin.keycode, name: "" };
        scene.raw(raw);
        if let Some(before) = down.replace(raw) {
            scene.raw(Raw { pressed: false, ..before });
        }
    }
    if shift {
        scene.raw(Raw { pressed: false, keycode: SHIFT_KEYCODE, name: "Shift_L" });
    }
    if let Some(last) = down.filter(|_| !held) {
        scene.raw(Raw { pressed: false, ..last });
    }
    scene.idle(0.3);
}

/// Typed without a gap between the keys, or with one Shift over both brackets, the words come out as typed slowly: what is typed while a
/// correction waits goes with it (`unread_keys` of the engine). Every such text used to keep a word in the wrong letters.
#[test]
fn what_is_typed_while_a_correction_waits_goes_with_it() {
    let mut bundle = Bundle::load(None);
    for (holds, reads_field) in [(true, true), (true, false), (false, true), (false, false)] {
        for (layout, text) in [
            (1, "метод map() и всё "),
            (1, "вот console(), и вот "),
            (1, "это console(); и вот "),
            (1, "стоит nginx2): и вот "),
            (1, "из файла _config (если он есть) "),
            (1, "это ajax. И здесь всё "),
            (1, "всё это работает в nginx и на сервере "),
            (0, "это не то "),
            (0, "запущен на сервере "),
        ] {
            let mut scene = Scene::new(&mut bundle, holds, reads_field);
            scene.desk.lock().group = i32::try_from(layout).expect("a layout");
            typed_without_a_gap(&mut scene, text, 1, false);
            assert_eq!(scene.shown(), format!("{text}|"), "holds {holds}, the field read {reads_field}");
            scene.ends_clean(&mut bundle);
        }
    }
    bundle.clean();
}

/// A word its first letters switched is asked about at its space as any other, whatever of the next word the field shows by then: the
/// keys pressed while the switch was typed reach the window all at once after it, and `rot h` was read as another text than the `rot`
/// typed. The word was never asked about then, and the switch of a Russian word with a slip stayed.
#[test]
fn a_word_switched_early_is_asked_about_with_the_next_word_begun_behind_it() {
    let mut bundle = Bundle::load(None);
    for holds in [true, false] {
        for begun in ["", "h", "hf", "hfp"] {
            let mut scene = Scene::new(&mut bundle, holds, true);
            scene.desk.lock().group = 1;
            scene.text("rot", 0);
            assert_eq!(scene.shown(), "rot|", "switched by its first letters");
            scene.behind(&format!(" {begun}"), 0);
            assert_eq!(scene.shown(), format!("rot {begun}|"), "the engine has taken none of them");
            drain(&mut scene.core);
            scene.text(&format!("{} ", "hfp".strip_prefix(begun).expect("its first letters")), 0);
            assert_eq!(scene.shown(), "кще раз |", "holds {holds}, {begun:?} behind the space");
            scene.ends_clean(&mut bundle);
        }
    }
    bundle.clean();
}

/// The Enter of a message whose words were typed without a gap between the keys comes before the correction of its first word was made. It
/// waits for that correction with the words after it, and is read after them. Read at once, every word dropped the correction of the one
/// before it, and the message went out with the last word alone put right.
#[test]
fn an_enter_behind_quick_words_waits_for_the_correction_before_them() {
    let mut bundle = Bundle::load(None);
    // The field is read, shows an input buffer alone, or is not read at all.
    for (holds, reads_field, buffer) in [(true, true, false), (true, true, true), (true, false, false), (false, true, false), (false, false, false)] {
        for (group, layout, text) in [
            (0, 1, "где он её взял"),
            (0, 1, "как дела"),
            (0, 1, "я уже тут"),
            (1, 0, "we have to go"),
            // The words after the first one are of the layout that was on, and have a correction of their own behind the first.
            (0, 1, "привет docker"),
            (0, 1, "как docker дела"),
        ] {
            let mut scene = Scene::new(&mut bundle, holds, reads_field);
            scene.desk.lock().group = group;
            scene.desk.lock().reader_shows = buffer.then_some("");
            typed_without_a_gap(&mut scene, text, layout, true);
            scene.raw(RETURN_DOWN);
            let last = text.chars().last().expect("a letter");
            let last = key_for(last, layout).or_else(|| key_for(last, 1 - layout)).expect("a key of the keyboard").keycode;
            scene.raw(Raw { pressed: false, keycode: last, name: "" });
            scene.raw(RETURN_UP);
            scene.idle(1.0);
            assert_eq!(scene.desk.lock().submitted, [text], "holds {holds}, the field read {reads_field}, a buffer {buffer}");
            assert_eq!(scene.desk.lock().dropped_actions, 0);
            // The line after it is the engine's as it is the window's.
            let next = if layout == 1 { "где он" } else { "we have" };
            scene.text(next, layout);
            assert_eq!(scene.shown(), format!("{next}|"), "after «{text}», holds {holds}, the field read {reads_field}, a buffer {buffer}");
            scene.ends_clean(&mut bundle);
        }
    }
    bundle.clean();
}

/// Where a correction may be typed while letters are held (Windows), a finished word is put right as soon as the key after it is up: whoever
/// types without a gap sees it at once, and a message of any length goes out right.
#[test]
fn a_finished_word_is_corrected_under_held_letters() {
    let mut bundle = Bundle::load(None);
    let [space, letter] = [' ', 'о'].map(|character| key_for(character, 1).expect("a key of the keyboard").keycode);
    for reads_field in [true, false] {
        let mut scene = Scene::new(&mut bundle, true, reads_field);
        scene.desk.lock().rolls = true;
        scene.text("где", 1);
        scene.raw(Raw { pressed: true, keycode: space, name: "" });
        scene.raw(Raw { pressed: true, keycode: letter, name: "" });
        assert_eq!(scene.shown(), "ult j|", "the space is down");
        scene.raw(Raw { pressed: false, keycode: space, name: "" });
        assert_eq!(scene.shown(), "где о|");
        scene.raw(Raw { pressed: false, keycode: letter, name: "" });
        scene.ends_clean(&mut bundle);
        let mut scene = Scene::new(&mut bundle, true, reads_field);
        scene.desk.lock().rolls = true;
        let text = "где он её взял и куда потом положил всё это";
        typed_without_a_gap(&mut scene, text, 1, true);
        scene.raw(RETURN_DOWN);
        scene.raw(Raw { pressed: false, keycode: letter, name: "" });
        scene.raw(RETURN_UP);
        scene.idle(1.0);
        assert_eq!(scene.desk.lock().submitted, [text], "the field read {reads_field}");
        scene.ends_clean(&mut bundle);
        // The field is behind: the correction waits for it, and is made with the letters held then.
        let mut scene = Scene::new(&mut bundle, true, true);
        scene.desk.lock().rolls = true;
        scene.desk.lock().reader_lag = 2;
        scene.text("где ", 1);
        assert_eq!(scene.shown(), "ult |");
        scene.raw(Raw { pressed: true, keycode: letter, name: "" });
        scene.desk.lock().reader_lag = 0;
        scene.idle(0.1);
        assert_eq!(scene.shown(), "где о|");
        scene.raw(Raw { pressed: false, keycode: letter, name: "" });
        scene.ends_clean(&mut bundle);
    }
    bundle.clean();
}

/// A correction that fails may have typed half of its word: the Enter kept back for it goes no further, put behind the letters after that word
/// as well. Sent, the message went out as the failure left it.
#[test]
fn an_enter_behind_a_failed_correction_goes_no_further() {
    let mut bundle = Bundle::load(None);
    let last = key_for('а', 1).expect("a key of the keyboard").keycode;
    for (holds, rolls) in [(true, false), (true, true), (false, false)] {
        let mut scene = Scene::new(&mut bundle, holds, true);
        typed_without_a_gap(&mut scene, "как дела", 1, true);
        scene.desk.lock().failing = true;
        scene.raw(RETURN_DOWN);
        scene.desk.lock().rolls = rolls;
        scene.raw(Raw { pressed: false, keycode: last, name: "" });
        scene.raw(RETURN_UP);
        scene.idle(3.0);
        let state = scene.desk.lock();
        assert!(state.submitted.is_empty(), "holds {holds}, rolls {rolls}: {:?}", state.submitted);
        assert_eq!(state.dropped_actions, 1, "holds {holds}, rolls {rolls}");
        drop(state);
        bundle.take_back(scene.core);
    }
    bundle.clean();
}

/// An Enter waits for its field once: for the field to show the word, and what is left of that time for the correction to find it so.
/// Each had a wait of its own, and in a field that stays a letter behind the Enter was kept twice as long as the setting allows.
#[test]
fn an_enter_waits_for_its_field_once() {
    let mut bundle = Bundle::load(None);
    for (catch_up, seconds) in [("300", 0.3), ("1000", 1.0)] {
        for lag in [1, 2, 9] {
            let mut scene = Scene::new(&mut bundle, true, true);
            scene.core.settings.set("detection.field_catch_up", catch_up.into(), false).expect("in memory");
            scene.core.apply_commands();
            scene.desk.lock().reader_lag = lag;
            scene.text("привет", 1);
            scene.tap(RETURN_KEYCODE, "Return");
            scene.idle(seconds + 0.1);
            // Of a field that shows nothing of the word nothing is known, and the word is decided by its letters.
            let sent = if lag < 6 { "ghbdtn" } else { "привет" };
            assert_eq!(scene.desk.lock().submitted, [sent], "a field {lag} behind, {catch_up} ms");
            scene.ends_clean(&mut bundle);
        }
    }
    bundle.clean();
}

/// The field read for the word before an Enter says nothing of the next word, where another window ended the wait for it.
#[test]
fn a_field_read_for_an_enter_is_for_its_word_alone() {
    let mut bundle = Bundle::load(None);
    for shown in ["", "сообщение"] {
        let mut scene = Scene::new(&mut bundle, true, true);
        scene.desk.lock().group = 1;
        scene.desk.lock().reader_shows = Some(shown);
        scene.text("the", 0);
        scene.raw(RETURN_DOWN);
        assert!(scene.core.action_field_until.is_some(), "the Enter waits for the field");
        scene.another_window("");
        scene.idle(0.05);
        scene.raw(RETURN_UP);
        scene.desk.lock().reader_shows = None;
        scene.idle(1.0);
        scene.desk.lock().group = 1;
        scene.text("the ", 0);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "the |", "the field showed «{shown}»");
        bundle.take_back(scene.core);
    }
    bundle.clean();
}

/// The same where the correction is given up after the Enter came: the window does not take it, or its field never shows the word. The
/// words after it are read then, and the Enter after them.
#[test]
fn an_enter_behind_quick_words_goes_on_when_the_correction_does_not() {
    let mut bundle = Bundle::load(None);
    let last = key_for('а', 1).expect("a key of the keyboard").keycode;
    for lag in [0, 40] {
        let mut scene = Scene::new(&mut bundle, true, true);
        scene.core.settings.set("diagnostics.technical_logging", true.into(), false).expect("in memory");
        scene.core.apply_commands();
        typed_without_a_gap(&mut scene, "как дела", 1, true);
        scene.desk.lock().reader_lag = lag;
        scene.raw(RETURN_DOWN);
        scene.desk.lock().reader_shows = (lag == 0).then_some("совсем другой текст");
        scene.raw(Raw { pressed: false, keycode: last, name: "" });
        scene.raw(RETURN_UP);
        scene.idle(1.5);
        assert_eq!(scene.desk.lock().submitted, ["rfr ltkf"], "the field is behind by {lag}");
        assert_eq!(scene.desk.lock().dropped_actions, 0);
        scene.ends_clean(&mut bundle);
    }
    // The correction finds its field behind only once every key is up: the Enter waits on with it.
    let letter = key_for('о', 1).expect("a key of the keyboard").keycode;
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.text("где", 1);
    typed_without_a_gap(&mut scene, " о", 1, true);
    scene.desk.lock().reader_lag = 3;
    scene.raw(RETURN_DOWN);
    scene.raw(Raw { pressed: false, keycode: letter, name: "" });
    scene.raw(RETURN_UP);
    assert!(scene.core.field_wait.is_some() && scene.desk.lock().submitted.is_empty());
    scene.desk.lock().reader_lag = 0;
    scene.idle(0.1);
    assert_eq!(scene.desk.lock().submitted, ["где о"]);
    scene.ends_clean(&mut bundle);
    // A bracket stands between the word and the letter typed after it: the correction that waited for the field is given up, and the
    // Enter with what is typed goes on.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("где ", 1);
    assert!(scene.core.field_wait.is_some());
    scene.core.symbol_strokes = vec![Arc::new(scene.desk.lock().event(Raw { pressed: true, keycode: letter, name: "" }).0)];
    scene.core.presses_handled += 1;
    scene.desk.key(Raw { pressed: true, keycode: letter, name: "" });
    scene.desk.key(Raw { pressed: false, keycode: letter, name: "" });
    scene.desk.key(RETURN_DOWN);
    scene.desk.key(RETURN_UP);
    drain(&mut scene.core);
    scene.idle(1.0);
    assert_eq!(scene.desk.lock().submitted.len(), 1);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// A short word and Enter typed before the field shows any of it: the word is asked about once the field does, and the Enter follows. A
/// field that never shows it is waited for once.
#[test]
fn an_enter_waits_for_the_field_to_show_its_word() {
    let mut bundle = Bundle::load(None);
    for (text, sent) in [("Ты", None), ("Да", Some("ок")), ("не", Some("привет"))] {
        let mut scene = Scene::new(&mut bundle, true, true);
        if let Some(sent) = sent {
            // A message before it, which the field still shows when the word begins.
            scene.desk.lock().group = 1;
            scene.text(sent, 1);
            scene.tap(RETURN_KEYCODE, "Return");
            assert_eq!(scene.desk.lock().submitted, [sent]);
            scene.core.settings.set("detection.respect_manual_layout", false.into(), false).expect("in memory");
            scene.core.apply_commands();
            scene.desk.lock().group = 0;
        }
        let messages = scene.desk.lock().submitted.len();
        scene.desk.lock().reader_shows = Some(sent.unwrap_or_default());
        scene.text(text, 1);
        scene.tap(RETURN_KEYCODE, "Return");
        assert_eq!(scene.desk.lock().submitted.len(), messages, "{text}: the Enter waits for the field");
        // A key-up meanwhile sends nothing ahead.
        scene.raw(Raw { pressed: false, keycode: CONTROL_KEYCODE, name: "Control_L" });
        assert_eq!(scene.desk.lock().submitted.len(), messages, "{text}: the Enter waits for the field");
        scene.desk.lock().reader_shows = None;
        scene.idle(0.1);
        assert_eq!(scene.desk.lock().submitted.last().map(String::as_str), Some(text));
        scene.ends_clean(&mut bundle);
    }
    // An input buffer that never shows the word: the Enter goes on with what the keys tell, late the first time alone.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_shows = Some("");
    for (messages, waits) in [(1, true), (2, false)] {
        scene.text("так", 1);
        scene.tap(RETURN_KEYCODE, "Return");
        assert_eq!(scene.core.action_field_until.is_some(), waits, "message {messages}");
        scene.idle(0.5);
        assert_eq!(scene.desk.lock().submitted.len(), messages);
        assert_eq!(scene.desk.lock().submitted.last().map(String::as_str), Some("так"));
        scene.desk.lock().group = 0;
        scene.core.settings.set("detection.respect_manual_layout", false.into(), false).expect("in memory");
        scene.core.apply_commands();
    }
    // It shows one again: the field is waited for as before.
    scene.desk.lock().reader_shows = None;
    scene.text("так", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert!(scene.core.late_field.is_none());
    scene.ends_clean(&mut bundle);
    // A word its own layout knows and the other does not is not waited for.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().group = 1;
    scene.desk.lock().reader_shows = Some("");
    scene.text("привет", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.desk.lock().submitted, ["привет"]);
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// Where the field is not asked, or has nothing to say of the word, an Enter does not wait for it.
#[test]
fn an_enter_does_not_wait_for_a_field_that_says_nothing_of_the_word() {
    struct Told(FieldContext);
    impl FieldReader for Told {
        fn read(&self, _application: &str, _window: i64) -> Option<FieldContext> {
            Some(self.0.clone())
        }

        fn status(&self) -> String {
            "available".to_owned()
        }
    }
    let mut bundle = Bundle::load(None);
    for (setting, value) in [
        ("detection.context_aware", false.into()),
        ("detection.context_policy", "off".into()),
        ("detection.context_read_field", false.into()),
        ("detection.field_catch_up", "off".into()),
    ] {
        let mut scene = Scene::new(&mut bundle, true, true);
        scene.core.settings.set(setting, value, false).expect("in memory");
        scene.core.apply_commands();
        scene.desk.lock().reader_shows = Some("");
        scene.text("так", 1);
        scene.tap(RETURN_KEYCODE, "Return");
        assert_eq!(scene.desk.lock().submitted.len(), 1, "{setting}");
        scene.ends_clean(&mut bundle);
    }
    // The field stops answering while the Enter waits.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_shows = Some("");
    scene.text("так", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert!(scene.desk.lock().submitted.is_empty());
    assert!(scene.core.loop_timeout() < TIMER_STEP_SECONDS, "the field is asked again soon");
    scene.desk.lock().reader_silent = true;
    scene.idle(0.05);
    assert_eq!(scene.desk.lock().submitted.len(), 1);
    scene.ends_clean(&mut bundle);
    // A field that hides its text, one with a selection (an address bar that completes what is typed), and one whose text goes on after
    // the caret, though it ends before it as the message sent last did.
    let field = FieldContext { source: "uia".to_owned(), ..FieldContext::new("editor", "1".to_owned()) };
    for (told, waits) in [
        (FieldContext { sensitive: true, ..field.clone() }, false),
        (FieldContext { selection: true, ..field.clone() }, false),
        (FieldContext { before: "привет".to_owned(), after: " и дальше".to_owned(), ..field }, true),
    ] {
        let mut scene = Scene::new(&mut bundle, true, true);
        scene.desk.lock().group = 1;
        scene.text("привет", 1);
        scene.tap(RETURN_KEYCODE, "Return");
        scene.desk.lock().group = 0;
        scene.core.settings.set("detection.respect_manual_layout", false.into(), false).expect("in memory");
        scene.core.apply_commands();
        let told_reader: Arc<dyn FieldReader> = Arc::new(Told(told.clone()));
        if waits {
            scene.core.context_policy.reader = Some(told_reader.clone());
        }
        scene.text("так", 1);
        scene.core.context_policy.reader = Some(told_reader);
        scene.tap(RETURN_KEYCODE, "Return");
        assert_eq!(scene.desk.lock().submitted.len(), if waits { 1 } else { 2 }, "{told:?}");
        scene.idle(1.0);
        assert_eq!(scene.desk.lock().submitted.len(), 2);
        scene.ends_clean(&mut bundle);
    }
    bundle.clean();
}

/// A key pressed while the switch of a word is typed, with a letter of that word typed again after it: the word before, which waited for
/// this one, goes with it all the same.
#[test]
fn a_key_pressed_during_a_switch_leaves_the_word_before_it_waiting() {
    let mut bundle = Bundle::load(None);
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().group = 1;
    scene.text("at ", 0);
    scene.text("lea", 0);
    let [s, t, space] = ['s', 't', ' '].map(|character| key_for(character, 0).expect("a key of the keyboard").keycode);
    // `t` goes down as the key the switch was planned at comes up, and the space while the switch is typed.
    scene.raw(Raw { pressed: true, keycode: s, name: "" });
    scene.desk.key(Raw { pressed: false, keycode: s, name: "" });
    scene.desk.key(Raw { pressed: true, keycode: t, name: "" });
    scene.desk.lock().during_correction.extend([Raw { pressed: false, keycode: t, name: "" }, Raw { pressed: true, keycode: space, name: "" }]);
    drain(&mut scene.core);
    scene.raw(Raw { pressed: false, keycode: space, name: "" });
    scene.text("i can", 0);
    scene.idle(1.0);
    assert_eq!(scene.shown(), "at least i can|");
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// A correction that waits for its field keeps its place: the letters after its word plan no switch of their own, nor does a pause take
/// them for one word, and what follows two words that go together goes along in the layout of the second.
#[test]
fn a_correction_that_waits_is_not_given_up_for_the_words_after_it() {
    let mut bundle = Bundle::load(None);
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("операция ", 1);
    assert!(scene.core.field_wait.is_some());
    scene.text("дли", 1);
    assert!(scene.core.pending.is_none());
    scene.desk.lock().reader_lag = 0;
    scene.idle(0.2);
    assert_eq!(scene.shown(), "операция дли|");
    scene.ends_clean(&mut bundle);
    // The person switches the layout meanwhile: what is typed in the new one is no part of what waits.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("где (", 1);
    assert!(scene.core.field_wait.is_some() && scene.core.unread_from.is_some());
    scene.desk.lock().group = 1;
    scene.text("он", 1);
    scene.desk.lock().reader_lag = 0;
    scene.idle(1.0);
    assert_eq!(scene.shown(), "ult (он|");
    scene.ends_clean(&mut bundle);
    // The keys are not all up until long after the pause a word is judged at.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("том ", 1);
    typed_without_a_gap(&mut scene, "был тяжело болен", 1, true);
    scene.idle(1.0);
    scene.desk.lock().reader_lag = 0;
    scene.raw(Raw { pressed: false, keycode: key_for('н', 1).expect("a key of the keyboard").keycode, name: "" });
    scene.idle(0.3);
    assert_eq!(scene.shown(), "том был тяжело болен|");
    scene.ends_clean(&mut bundle);
    // The second of two words that go together was switched while it was typed.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().group = 1;
    scene.text("he want", 0);
    assert_eq!(scene.shown(), "ру want|");
    typed_without_a_gap(&mut scene, "ed to be ", 0, false);
    assert_eq!(scene.shown(), "he wanted to be |");
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// The sign after a word, a letter and a space typed in one go: the space ends the letter's word and not the sign, and the text is that of
/// a person who types slowly. Taken for the sign's, the space was typed again right after it: `what. xj`.
#[test]
fn a_letter_between_a_sign_and_a_space_keeps_its_place() {
    let mut bundle = Bundle::load(None);
    for (holds, reads_field) in [(true, true), (true, false), (false, true), (false, false)] {
        let shown = [true, false].map(|slowly| {
            let mut scene = Scene::new(&mut bundle, holds, reads_field);
            scene.core.settings.set("detection.early_switch", false.into(), false).expect("in memory");
            scene.desk.lock().group = 1;
            if slowly {
                for (text, layout) in [("what", 0), (".ч о ", 1)] {
                    scene.text(text, layout);
                }
                scene.idle(0.3);
            } else {
                typed_without_a_gap(&mut scene, "what.ч о ", 1, false);
            }
            let shown = scene.shown();
            scene.ends_clean(&mut bundle);
            shown
        });
        assert_eq!(shown[0], shown[1], "holds {holds}, the field read {reads_field}");
    }
    bundle.clean();
}

/// Into a window that takes a correction key by key no more keys go with it: the next word drops the correction, as it did everywhere.
#[test]
fn a_window_of_remote_control_is_given_no_more_keys() {
    let mut bundle = Bundle::load(None);
    for (paced, expected) in [(false, "это не то |"), (true, "'nj yt то |")] {
        let mut scene = Scene::new(&mut bundle, true, true);
        scene.desk.lock().paced = paced;
        typed_without_a_gap(&mut scene, "это не то ", 1, false);
        assert_eq!(scene.shown(), expected, "paced {paced}");
        scene.ends_clean(&mut bundle);
    }
    bundle.clean();
}

/// Another key than one of text comes while the keys are held, or too many keys: what was not read yet is read then, in order, and nothing
/// is typed over it.
#[test]
fn what_was_not_read_is_read_before_another_key() {
    let mut bundle = Bundle::load(None);
    for (holds, reads_field) in [(true, true), (false, true), (false, false)] {
        // The last key stays down, so the correction of the first word waits: Backspace, an arrow, a click, Enter, Pause.
        for (keycode, name) in [(BACKSPACE_KEYCODE, "BackSpace"), (LEFT_KEYCODE, "Left"), (RETURN_KEYCODE, "Return"), (PAUSE_KEYCODE, "Pause"), (0, "click")] {
            let mut scene = Scene::new(&mut bundle, holds, reads_field);
            typed_without_a_gap(&mut scene, "это не то м", 1, true);
            if keycode == 0 { scene.click(); } else { scene.tap(keycode, name); }
            let last = key_for('м', 1).expect("a key").keycode;
            scene.raw(Raw { pressed: false, keycode: last, name: "" });
            scene.idle(2.0);
            scene.text("да ", 1);
            scene.idle(1.0);
            scene.ends_clean(&mut bundle);
        }
        // More keys than go with a correction, a key held all along.
        let mut scene = Scene::new(&mut bundle, holds, reads_field);
        typed_without_a_gap(&mut scene, "запущен на сервере, а потом ещё раз и ещё один раз для всех м", 1, true);
        let last = key_for('м', 1).expect("a key").keycode;
        scene.raw(Raw { pressed: false, keycode: last, name: "" });
        scene.idle(2.0);
        scene.ends_clean(&mut bundle);
    }
    bundle.clean();
}

/// An Enter waits with its correction for a field that shows its text a moment late, and follows the correction.
#[test]
fn an_enter_waits_for_the_field_with_its_correction() {
    let mut bundle = Bundle::load(None);
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 1;
    scene.text("так", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.shown(), "nfr|", "the field is behind: the correction and its Enter wait");
    assert!(scene.desk.lock().deferred.is_some());
    // A key-up the hook lets through meanwhile (Windows sends one of Ctrl to a window whose layout it switches) is no
    // reason to send the Enter ahead of its correction.
    scene.raw(Raw { pressed: false, keycode: CONTROL_KEYCODE, name: "Control_L" });
    assert!(scene.desk.lock().deferred.is_some());
    scene.desk.lock().reader_lag = 0;
    scene.idle(0.1);
    assert_eq!(scene.desk.lock().submitted, ["так"]);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    // A field that never shows the word: nothing is typed over it, and the Enter goes on with the text as it stands.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 1;
    scene.text("так", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert!(scene.desk.lock().submitted.is_empty(), "the Enter waits for as long as the field may still show the word");
    scene.idle(3.0);
    assert_eq!(scene.desk.lock().injections, 0);
    assert_eq!(scene.desk.lock().submitted, ["nfr"]);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    // A field that gives no answer as the Enter comes up: the same, at once.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.text("так", 1);
    scene.raw(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    scene.desk.lock().reader_silent = true;
    scene.raw(Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" });
    assert_eq!(scene.desk.lock().injections, 0);
    assert_eq!(scene.desk.lock().submitted, ["nfr"]);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    // A word with a key that types two characters at once, which no key types again: the same.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.core.settings.set("enabled", false.into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.text("так", 1);
    scene.tap(END_KEYCODE, "End");
    scene.core.settings.set("enabled", true.into(), false).expect("in memory");
    scene.core.apply_commands();
    let keycode = key_for('н', 1).expect("a key of the keyboard").keycode;
    let key = scene.desk.lock().event(Raw { pressed: true, keycode, name: "" }).0;
    let odd: Strokes = vec![Arc::new(KeyEvent { characters: vec!["ab".to_owned(), "ab".to_owned()], ..key })];
    scene.core.pending = Some(Arc::new(CorrectionPlan { mode: "before_action", ..CorrectionPlan::new(odd, None, 0, 1, "nfr".to_owned(), "так".to_owned(), 0.9, "editor") }));
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.desk.lock().injections, 0);
    assert_eq!(scene.desk.lock().submitted, ["nfr"]);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// A switch planned on the first letters of a word is looked at again before the Enter that ends the word, as it is
/// before any other key comes up: made as planned, it deleted the last letters and typed the first ones over them.
#[test]
fn an_enter_does_not_bring_a_switch_planned_on_the_first_letters_alone() {
    let mut bundle = Bundle::load(None);
    let mut scene = Scene::new(&mut bundle, true, false);
    // The word stands in the window, and the engine has finished with it.
    scene.core.settings.set("enabled", false.into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.text("привет", 1);
    scene.tap(END_KEYCODE, "End");
    scene.core.settings.set("enabled", true.into(), false).expect("in memory");
    // The journal says why the plan was given up.
    scene.core.settings.set("diagnostics.technical_logging", true.into(), false).expect("in memory");
    scene.core.apply_commands();
    assert_eq!(scene.shown(), "ghbdtn|");
    let first: Strokes = "прив"
        .chars()
        .map(|character| {
            let keycode = key_for(character, 1).expect("a key of the keyboard").keycode;
            Arc::new(scene.desk.lock().event(Raw { pressed: true, keycode, name: "" }).0)
        })
        .collect();
    scene.core.pending = Some(Arc::new(CorrectionPlan { mode: "early", ..CorrectionPlan::new(first, None, 0, 1, "ghbd".to_owned(), "прив".to_owned(), 0.9, "editor") }));
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.desk.lock().injections, 0);
    assert_eq!(scene.desk.lock().submitted, ["ghbdtn"]);
    scene.ends_clean(&mut bundle);
    // A plan that still names the letters as they stand is made before the Enter, as any other: here the undo of a
    // switch, with the rest of the token left alone.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.core.settings.set("detection.early_switch", false.into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.text("прив", 1);
    assert_eq!(scene.shown(), "ghbd|");
    scene.core.untracked_token = true;
    let typed = scene.core.strokes.clone();
    scene.core.pending = Some(Arc::new(CorrectionPlan { mode: "early_undo", automatic: false, ..CorrectionPlan::new(typed, None, 0, 1, "ghbd".to_owned(), "прив".to_owned(), 0.9, "editor") }));
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.desk.lock().submitted, ["прив"]);
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// Enter and Tab are kept back only for a correction that may come before them: with nothing typed since the last one
/// they reach the window as they are pressed and repeat while held, and a program the user excluded has them as its own.
#[test]
fn an_enter_with_nothing_before_it_is_the_windows_own() {
    let mut bundle = Bundle::load(None);
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.text("так", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.desk.lock().submitted, ["так"]);
    assert_eq!(scene.desk.lock().deferred_actions, 1, "the Enter after a word waits for its correction");
    // A held Enter: every repeat of it goes to the window as it comes.
    for _ in 0..3 {
        scene.raw(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    }
    assert_eq!(scene.desk.lock().submitted, ["так", "", "", ""]);
    scene.raw(Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" });
    scene.tap(TAB_KEYCODE, "Tab");
    assert_eq!(scene.desk.lock().deferred_actions, 1);
    // A click types nothing: the Enter after it is the window's own too.
    scene.click();
    scene.raw(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    assert_eq!(scene.desk.lock().deferred_actions, 1);
    scene.raw(Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" });
    // The next word has its Enter kept back again, and held, that Enter comes once: after its correction.
    scene.text("да", 1);
    scene.raw(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    scene.raw(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    scene.raw(Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" });
    assert_eq!(scene.desk.lock().deferred_actions, 2);
    assert_eq!(scene.desk.lock().submitted.last().map(String::as_str), Some("да"));
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    // A program in the user's exclusions: nothing of it is kept back, and nothing in it is corrected.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.core.settings.set("exclusions.applications", vec!["Editor"].into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.text("так", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.desk.lock().deferred_actions, 0);
    assert_eq!(scene.desk.lock().submitted, ["nfr"]);
    // Taken off the list, it is a program like any other.
    scene.core.settings.set("exclusions.applications", Vec::<String>::new().into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.text("так", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.desk.lock().deferred_actions, 1);
    assert_eq!(scene.desk.lock().submitted, ["nfr", "так"]);
    scene.ends_clean(&mut bundle);
    // An excluded program that has just come to the front (Alt+Tab to a game), its Tab held down at once: the hook
    // learns of the program from the first key the engine takes there, so it keeps this Tab back, and the engine passes
    // it on as it takes it, not when the key comes up. The second Tab is the program's own.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.core.settings.set("exclusions.applications", vec!["game"].into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.text("так", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.desk.lock().submitted, ["так"]);
    scene.raw(Raw { pressed: true, keycode: ALT_KEYCODE, name: "Alt_L" });
    {
        let mut state = scene.desk.lock();
        state.another_field(false);
        state.application = "game";
    }
    scene.raw(Raw { pressed: false, keycode: ALT_KEYCODE, name: "Alt_L" });
    scene.idle(1.0);
    let field = scene.desk.lock().window;
    scene.raw(Raw { pressed: true, keycode: TAB_KEYCODE, name: "Tab" });
    assert_eq!(scene.desk.lock().deferred_actions, 2, "the hook does not know the program yet");
    assert_ne!(scene.desk.lock().window, field, "the Tab reaches the program while its key is still down");
    scene.idle(2.5);
    scene.raw(Raw { pressed: false, keycode: TAB_KEYCODE, name: "Tab" });
    let field = scene.desk.lock().window;
    scene.raw(Raw { pressed: true, keycode: TAB_KEYCODE, name: "Tab" });
    assert_ne!(scene.desk.lock().window, field);
    scene.raw(Raw { pressed: false, keycode: TAB_KEYCODE, name: "Tab" });
    assert_eq!(scene.desk.lock().deferred_actions, 2);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// An Enter pressed while the correction of an earlier word still waits for its field is answered as soon as that wait
/// ends, whichever way: it is no key typed after the word, and nothing else would answer it before its two seconds ran
/// out, with every key typed meanwhile held behind it.
#[test]
fn an_enter_is_answered_when_the_wait_of_an_earlier_word_ends() {
    let mut bundle = Bundle::load(None);
    // The field catches up: the word is corrected, and the Enter follows.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("так ", 1);
    assert_eq!(scene.shown(), "nfr |", "the field is behind: the correction of the word waits");
    assert!(scene.core.field_wait.is_some());
    scene.tap(RETURN_KEYCODE, "Return");
    scene.desk.lock().reader_lag = 0;
    scene.idle(0.5);
    assert_eq!(scene.desk.lock().submitted, ["так "]);
    scene.ends_clean(&mut bundle);
    // A word typed on: the correction is made with it, and the Enter follows both.
    let mut scene = Scene::new(&mut bundle, true, true);
    scene.desk.lock().reader_lag = 2;
    scene.text("так ", 1);
    assert!(scene.core.field_wait.is_some());
    // Typed without a gap: the engine is behind.
    for (pressed, keycode, name) in [(true, key_for('o', 0), ""), (false, key_for('o', 0), ""), (true, key_for('k', 0), ""), (false, key_for('k', 0), "")] {
        scene.desk.key(Raw { pressed, keycode: keycode.expect("a key of the keyboard").keycode, name });
    }
    scene.desk.key(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    scene.desk.key(Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" });
    scene.desk.lock().reader_lag = 0;
    drain(&mut scene.core);
    scene.idle(0.5);
    assert_eq!(scene.desk.lock().submitted, ["так ok"]);
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// A word, its space and Enter typed faster than the engine takes them: the Enter the hook keeps back is in the engine's
/// queue when the word is about to be corrected. It has not reached the window and the hook holds every key after it, so
/// the word is corrected and the Enter follows. Letters typed between the space and the Enter are typed again after the
/// word and come back to the engine as keys just typed: in front of that Enter, as they stand in the window. They used to
/// come back behind it, so such a correction was given up and the words were sent as typed.
#[test]
fn an_enter_already_in_the_queue_does_not_stop_the_correction_before_it() {
    let mut bundle = Bundle::load(None);
    let space = key_for(' ', 0).expect("the space bar").keycode;
    for behind in [false, true] {
        let mut scene = Scene::new(&mut bundle, true, false);
        scene.text("так", 1);
        scene.raw(Raw { pressed: true, keycode: space, name: "" });
        for raw in [Raw { pressed: false, keycode: space, name: "" }, Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" }, Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" }] {
            scene.clock.advance(0.03);
            scene.desk.key(raw);
            if !behind {
                drain(&mut scene.core);
            }
        }
        drain(&mut scene.core);
        scene.idle(1.0);
        assert_eq!(scene.desk.lock().submitted, ["так "], "the engine a key behind: {behind}");
        assert_eq!(scene.desk.lock().dropped_actions, 0);
        // The line after the Enter is the engine's as it is the window's.
        scene.text("да ", 1);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "да |");
        scene.ends_clean(&mut bundle);
    }
    // Letters between the space and the Enter, all of it in the queue: the word is corrected, the letters are typed again
    // after it in the layout it was corrected to, the Enter follows them, and the next line is corrected as any other.
    let ok = [key_for('o', 0), key_for('k', 0)].map(|key| key.expect("a key of the keyboard").keycode);
    // The Enter is let go before the engine takes any of it, or while the correction is typed: that key-up is reported
    // at once, and queued in front of the Enter that waits behind the letters, it left the Enter pressed for ever in the
    // engine's books (two seconds of a keyboard kept back, and the Enter dropped).
    for let_go_during in [false, true] {
        let mut scene = Scene::new(&mut bundle, true, false);
        scene.text("так", 1);
        scene.raw(Raw { pressed: true, keycode: space, name: "" });
        for raw in after_the_space(space, "привет", 1) {
            scene.clock.advance(0.03);
            scene.desk.key(raw);
        }
        if let_go_during {
            scene.desk.lock().during_correction.push(RETURN_UP);
        } else {
            scene.clock.advance(0.03);
            scene.desk.key(RETURN_UP);
        }
        drain(&mut scene.core);
        scene.idle(1.0);
        assert_eq!(scene.desk.lock().submitted, ["так привет"], "let go while the correction is typed: {let_go_during}");
        assert_eq!(scene.desk.lock().dropped_actions, 0);
        assert_eq!(scene.desk.lock().injections, 1, "one correction: the second word came back in the layout of the first");
        scene.text("да ", 1);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "да |");
        scene.ends_clean(&mut bundle);
    }
    // A word of one letter that waits for the word after it, all of it in the queue: the phrase is corrected before the
    // Enter (the Python engine's `test_contextual_phrase_is_corrected_before_enter_is_delivered`, whose recorded trace
    // gave the first correction up for the Enter in the queue and made one of the phrase at the Enter).
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.text("я", 1);
    scene.raw(Raw { pressed: true, keycode: space, name: "" });
    for raw in after_the_space(space, "сегодня", 1).into_iter().chain([RETURN_UP]) {
        scene.clock.advance(0.03);
        scene.desk.key(raw);
    }
    drain(&mut scene.core);
    scene.idle(1.0);
    assert_eq!(scene.desk.lock().submitted, ["я сегодня"]);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    // The same with a capital among the letters: the correction waits for the Shift pressed for it, and the Enter for both.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.text("так", 1);
    scene.raw(Raw { pressed: true, keycode: space, name: "" });
    for raw in [
        Raw { pressed: false, keycode: space, name: "" },
        Raw { pressed: true, keycode: ok[0], name: "" },
        Raw { pressed: false, keycode: ok[0], name: "" },
        Raw { pressed: true, keycode: SHIFT_KEYCODE, name: "Shift_L" },
        Raw { pressed: true, keycode: ok[1], name: "" },
        Raw { pressed: false, keycode: ok[1], name: "" },
        Raw { pressed: false, keycode: SHIFT_KEYCODE, name: "Shift_L" },
        Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" },
        Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" },
    ] {
        scene.clock.advance(0.03);
        scene.desk.key(raw);
    }
    drain(&mut scene.core);
    scene.idle(1.0);
    assert_eq!(scene.desk.lock().submitted, ["так oK"]);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// The window of a pop-up no scene has in front.
const WINDOW_GONE: i64 = 1_000;

/// A key belongs to the window it was typed into. The engine takes a key some time after the hook saw it, and asked which
/// window is in front only then: a letter typed just before another window came to the front by itself (no click, no
/// key) was the first letter of the word typed there, and the correction of that word erased a character more than the
/// window had of it. The hook names the window of each key now. A key of another window than the one in front is no key
/// of a word here, and what is typed up to the next boundary is left as typed: the hook may have seen the old window a
/// moment too long, and the word followed without that letter would be converted beside it.
#[test]
fn a_key_of_another_window_is_no_key_of_the_word_in_front() {
    let mut bundle = Bundle::load(None);
    let space = key_for(' ', 0).expect("the space bar").keycode;
    for holds in [false, true] {
        // The first letter goes to the old window and the rest to the new one, and the engine takes all of it late.
        let mut scene = Scene::new(&mut bundle, holds, false);
        scene.behind("п", 1);
        scene.another_window("было ");
        scene.behind("ривет ", 1);
        drain(&mut scene.core);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "было hbdtn |", "the hook keeps keys back: {holds}");
        assert_eq!(scene.desk.lock().injections, 0);
        // The word after the boundary is followed again.
        scene.text("привет ", 1);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "было hbdtn привет |");
        scene.ends_clean(&mut bundle);

        // The last letter of a word and its space stay behind in the old window: the first word of the new one is whole.
        let mut scene = Scene::new(&mut bundle, holds, false);
        scene.text("не", 1);
        scene.behind("т ", 1);
        scene.another_window("");
        scene.behind("так ", 1);
        drain(&mut scene.core);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "так |", "the hook keeps keys back: {holds}");
        scene.ends_clean(&mut bundle);

        // The hook is a key behind: the first key typed into the new window is named a key of the old one. The word is
        // left whole (followed from its second letter, `ghbdtn` would be converted beside the `j`), and the next one is
        // corrected.
        let mut scene = Scene::new(&mut bundle, holds, false);
        scene.another_window("");
        scene.desk.lock().presses_behind = 1;
        scene.text("опривет ", 1);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "jghbdtn |", "the hook keeps keys back: {holds}");
        scene.text("привет ", 1);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "jghbdtn привет |");
        scene.ends_clean(&mut bundle);

        // A pop-up takes a Backspace or a space and goes away, with a word standing in the window: the word is no
        // letter shorter and has not ended, whatever the pop-up did with the key.
        for (keycode, name, character) in [(BACKSPACE_KEYCODE, "BackSpace", ""), (space, " ", " ")] {
            let mut scene = Scene::new(&mut bundle, holds, false);
            scene.text("так", 1);
            scene.key_of_a_window_gone(keycode, name, character);
            drain(&mut scene.core);
            scene.idle(1.0);
            scene.text(" ", 1);
            scene.idle(1.0);
            assert_eq!(scene.shown(), "nfr |", "{name}, the hook keeps keys back: {holds}");
            assert_eq!(scene.desk.lock().injections, 0);
            scene.ends_clean(&mut bundle);
        }

        // A letter of a pop-up waits in the queue behind the space of a word, pressed and let go: it does not stand
        // after that word, and the word is not typed again with it.
        let mut scene = Scene::new(&mut bundle, holds, false);
        scene.text("так", 1);
        scene.behind(" ", 1);
        scene.key_of_a_window_gone(key_for('о', 1).expect("a key of the keyboard").keycode, "j", "j");
        drain(&mut scene.core);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "nfr |", "the hook keeps keys back: {holds}");
        assert_eq!(scene.desk.lock().injections, 0);
        scene.ends_clean(&mut bundle);
    }
}

/// A lone letter that opens a message is corrected at its space, and waits for the word after it all the same: a space
/// typed after that word before the engine takes the first one stands in the window, and unlike a letter it is not typed
/// again, so the correction of the letter is given up. The letter is then decided with the word after it, at that word's
/// space: `z ctujlyz ` typed faster than the engine takes the keys is `я сегодня `.
#[test]
fn a_lone_letter_left_as_typed_is_corrected_with_the_word_after_it() {
    let mut bundle = Bundle::load(None);
    let space = key_for(' ', 0).expect("the space bar").keycode;
    for holds in [false, true] {
        let mut scene = Scene::new(&mut bundle, holds, false);
        let mut keys = vec![key_for('я', 1).expect("a key of the keyboard").keycode, space];
        keys.extend("сегодня".chars().map(|character| key_for(character, 1).expect("a key of the keyboard").keycode));
        keys.push(space);
        for keycode in keys {
            for pressed in [true, false] {
                scene.clock.advance(0.03);
                scene.desk.key(Raw { pressed, keycode, name: "" });
            }
        }
        drain(&mut scene.core);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "я сегодня |", "the hook keeps keys back: {holds}");
        scene.ends_clean(&mut bundle);
    }
}

/// A key pressed while a correction is typed is kept back and typed again after it, and let go once the hook has let the
/// keyboard go, before the engine is done with the correction: that key-up went past the hook, and is no text. Taken for
/// a click, it cleared what the engine knew of the text, and the letter pressed then was decided with nothing before it:
/// `геа8` was `utf8` and the `и` after it stayed `b`. A click while a correction is typed clears the text before it, when
/// the engine takes it.
#[test]
fn a_key_let_go_after_its_correction_leaves_the_text_before_the_next_word() {
    let mut bundle = Bundle::load(None);
    let letter = key_for('и', 1).expect("a key of the keyboard").keycode;
    for click in [false, true] {
        let mut scene = Scene::new(&mut bundle, true, false);
        // The English layout stays on after the word, and the letter is decided.
        scene.core.settings.write(DETECTION_LAYOUT_BACK, false, false).expect("in memory");
        scene.text("сервер работает для ", 1);
        scene.idle(1.0);
        scene.text("utf8", 0);
        {
            let mut state = scene.desk.lock();
            state.during_correction.push(Raw { pressed: true, keycode: letter, name: "" });
            state.after_correction.push(Raw { pressed: false, keycode: letter, name: "" });
            state.click_during_correction = click;
        }
        scene.text(" ", 0);
        assert_eq!(scene.shown(), "сервер работает для utf8 b|", "a click: {click}");
        let before = scene.core.context_policy.stream.text.clone();
        if click {
            assert_eq!(before, "b", "a click leaves only what was typed after it");
            scene.ends_clean(&mut bundle);
            continue;
        }
        assert!(before.ends_with("для utf8 b"), "{before:?}");
        scene.text(" socks5 ", 0);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "сервер работает для utf8 и socks5 |");
        scene.ends_clean(&mut bundle);
    }
}

/// The key-up of the space, the keys of a word as someone who means `layout` presses them, and Enter going down: what a
/// person types after the space of a word while the engine is still behind.
fn after_the_space(space: u32, word: &str, layout: usize) -> Vec<Raw> {
    let mut keys = vec![Raw { pressed: false, keycode: space, name: "" }];
    for character in word.chars() {
        let keycode = key_for(character, layout).expect("a key of the keyboard").keycode;
        keys.extend([Raw { pressed: true, keycode, name: "" }, Raw { pressed: false, keycode, name: "" }]);
    }
    keys.push(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    keys
}

const RETURN_UP: Raw = Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" };

/// An Enter that waits behind letters a correction types again is not left waiting when they do not come: the correction
/// failed and typed nothing, or the letters were typed and the hook has not reported them a quarter of a second later.
/// The Enter goes on, and the line after it is the engine's again. Letters that come back after that are of the line the
/// Enter sent: taken for the start of the next line, they made a word of characters that are not there, and the space
/// after them deleted what was.
#[test]
fn an_enter_behind_letters_typed_again_does_not_wait_for_letters_that_do_not_come() {
    let mut bundle = Bundle::load(None);
    let space = key_for(' ', 0).expect("the space bar").keycode;
    for (lost, sent) in [(false, "nfr world"), (true, "так цщкдв")] {
        let mut scene = Scene::new(&mut bundle, true, false);
        scene.text("так", 1);
        scene.raw(Raw { pressed: true, keycode: space, name: "" });
        {
            let mut state = scene.desk.lock();
            state.late_lost = lost;
            state.failing = !lost;
        }
        // The second word is English: typed again after `так` it reads `цщкдв`, which the engine would turn back.
        for raw in after_the_space(space, "world", 0).into_iter().chain([RETURN_UP]) {
            scene.clock.advance(0.03);
            scene.desk.key(raw);
        }
        drain(&mut scene.core);
        // While the Enter waits for the letters the engine wakes often enough to let it go on time.
        assert_eq!(scene.core.loop_timeout() < 0.1, lost, "the letters were lost: {lost}");
        scene.idle(0.5);
        assert_eq!(scene.desk.lock().submitted, [sent], "the letters were lost: {lost}");
        assert_eq!(scene.desk.lock().dropped_actions, 0, "the letters were lost: {lost}");
        if lost {
            // The letters come back now, behind the Enter that went on without them, and a space follows.
            scene.desk.return_lost();
            drain(&mut scene.core);
            scene.tap(space, "");
            scene.idle(1.0);
            assert_eq!(scene.shown(), " |", "nothing of the line before is corrected on this one");
        }
        scene.desk.lock().late_lost = false;
        scene.text("да ", 1);
        scene.idle(1.0);
        assert!(scene.shown().ends_with("да |"), "the letters were lost: {lost}: {}", scene.shown());
        scene.ends_clean(&mut bundle);
    }
    // The hook reports the letters a moment after the correction typed them, as the event tap of macOS does: the Enter
    // has waited for them, the engine takes the word they make, and the Enter follows.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.text("так", 1);
    scene.raw(Raw { pressed: true, keycode: space, name: "" });
    scene.desk.lock().late_lost = true;
    for raw in after_the_space(space, "привет", 1).into_iter().chain([RETURN_UP]) {
        scene.clock.advance(0.03);
        scene.desk.key(raw);
    }
    drain(&mut scene.core);
    assert!(scene.desk.lock().submitted.is_empty(), "the Enter waits for the letters");
    scene.idle(0.1);
    scene.desk.lock().late_lost = false;
    scene.desk.return_lost();
    drain(&mut scene.core);
    scene.idle(1.0);
    assert_eq!(scene.desk.lock().submitted, ["так привет"]);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// A switch planned on the first letters of a word, with the rest of the word and the Enter typed already: the Enter
/// decides the whole word a moment later, so the switch is given up and nothing is typed twice.
#[test]
fn a_switch_on_the_first_letters_is_left_to_the_enter_that_is_already_typed() {
    let mut bundle = Bundle::load(None);
    let mut scene = Scene::new(&mut bundle, true, false);
    let mut keys: Vec<Raw> = Vec::new();
    for character in "привет".chars() {
        let keycode = key_for(character, 1).expect("a key of the keyboard").keycode;
        keys.extend([Raw { pressed: true, keycode, name: "" }, Raw { pressed: false, keycode, name: "" }]);
    }
    keys.extend([Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" }, RETURN_UP]);
    for raw in keys {
        scene.clock.advance(0.03);
        scene.desk.key(raw);
    }
    drain(&mut scene.core);
    scene.idle(1.0);
    assert_eq!(scene.desk.lock().submitted, ["привет"]);
    assert_eq!(scene.desk.lock().injections, 1, "the word is corrected once, at its Enter");
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// The keys that wait behind letters typed again, at the queue itself: the key-up of an Enter that waits there follows
/// its press even when it reached the queue first, and keys that still waited for an earlier correction go on before
/// others take their place.
#[test]
fn keys_parked_behind_letters_keep_their_order() {
    let mut bundle = Bundle::load(None);
    let scene = Scene::new(&mut bundle, true, false);
    let shared = scene.core.shared.clone();
    let key = |pressed: bool, keycode: u32, name: &str| KeyEvent { pressed, keycode, key_name: name.to_owned(), characters: vec![String::new(), String::new()], ..KeyEvent::default() };
    let order = || -> Vec<(bool, String)> {
        shared.take_queued().iter().filter_map(|item| if let QueueItem::Key(key) = item { Some((key.pressed, key.key_name.clone())) } else { None }).collect()
    };
    let parked = |name: &str| vec![QueueItem::Key(Arc::new(KeyEvent { deferred: true, ..key(true, RETURN_KEYCODE, name) }))];
    // The Enter was let go after the queue was taken and before the Enter was parked: its key-up is in the queue.
    shared.enqueue(key(false, 38, "a"));
    shared.enqueue(key(false, RETURN_KEYCODE, "Return"));
    shared.put_behind(1, parked("Return"));
    assert!(shared.waits_behind());
    shared.enqueue(key(true, 38, "a"));
    assert!(!shared.waits_behind());
    assert_eq!(order(), [(false, "a".to_owned()), (true, "a".to_owned()), (true, "Return".to_owned()), (false, "Return".to_owned())]);
    // Two letters awaited and one come: the keys of a second correction are parked, and the first ones go on.
    shared.put_behind(2, parked("Return"));
    shared.enqueue(key(true, 38, "a"));
    shared.put_behind(1, parked("Tab"));
    assert_eq!(order(), [(true, "a".to_owned()), (true, "Return".to_owned())]);
    assert_eq!(shared.release_behind(), Some(1));
    assert_eq!(shared.release_behind(), None);
    assert_eq!(order(), [(true, "Tab".to_owned())]);
    // A correction that failed takes its Enter out from among them, and the rest goes on.
    let up = QueueItem::Key(Arc::new(key(false, 38, "a")));
    shared.put_behind(1, std::iter::once(up).chain(parked("Return")).collect());
    assert_eq!(shared.take_action_behind().map(|action| action.key_name.clone()), Some("Return".to_owned()));
    assert!(shared.take_action_behind().is_none(), "one Enter waits there at most");
    assert_eq!(shared.release_behind(), Some(1));
    assert_eq!(order(), [(false, "a".to_owned())]);
    assert!(shared.take_action_behind().is_none(), "nothing waits");
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// An Enter the hook kept back and passed on is an Enter the window has had: what came before it says nothing of the
/// word typed after it. A key the engine does not follow (F5) used to keep that word as typed.
#[test]
fn an_enter_passed_on_ends_what_was_typed_before_it() {
    let mut bundle = Bundle::load(None);
    for holds in [false, true] {
        let mut scene = Scene::new(&mut bundle, holds, false);
        scene.tap(F5_KEYCODE, "F5");
        scene.tap(RETURN_KEYCODE, "Return");
        scene.text("привет ", 1);
        scene.idle(1.0);
        assert_eq!(scene.shown(), "привет |", "the hook keeps keys back: {holds}");
        scene.ends_clean(&mut bundle);
    }
    bundle.clean();
}

/// A correction refused before anything is typed lets the Enter kept back for it go on: a key-up that reached the queue
/// behind the Enter's own (Windows sends one of Ctrl to a window whose layout it switches), and a key no correction can
/// type again.
#[test]
fn an_enter_goes_on_when_its_correction_is_refused_untyped() {
    let mut bundle = Bundle::load(None);
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.text("так", 1);
    scene.raw(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    scene.clock.advance(0.06);
    scene.desk.key(Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" });
    scene.desk.key(Raw { pressed: false, keycode: CONTROL_KEYCODE, name: "Control_L" });
    drain(&mut scene.core);
    assert_eq!(scene.desk.lock().submitted, ["nfr"]);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    scene.ends_clean(&mut bundle);
    // A key the hook reported without what it takes to type it again: its word stays as typed, at a space and at Enter.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.desk.lock().untypable = Some(key_for('т', 1).expect("a key of the keyboard").keycode);
    scene.text("так ", 1);
    scene.idle(1.0);
    assert_eq!(scene.shown(), "nfr |");
    scene.text("так", 1);
    scene.tap(RETURN_KEYCODE, "Return");
    assert_eq!(scene.desk.lock().injections, 0);
    assert_eq!(scene.desk.lock().submitted, ["nfr nfr"]);
    assert_eq!(scene.desk.lock().dropped_actions, 0);
    assert_eq!(scene.core.shared.snapshot().last_error, "");
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// An engine that fails in the middle of a correction lets go of the keys the hook holds for it: nothing else would, and
/// with every key held the engine hears of none again.
#[test]
fn a_correction_that_fails_midway_does_not_keep_the_keyboard() {
    let mut bundle = Bundle::load(None);
    let mut scene = Scene::new(&mut bundle, true, false);
    // The word is corrected at its space, not while it is typed.
    scene.core.settings.set("detection.early_switch", false.into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.text("привет", 1);
    scene.desk.lock().panicking_correction = true;
    let space = key_for(' ', 0).expect("the space bar").keycode;
    scene.raw(Raw { pressed: true, keycode: space, name: "" });
    scene.desk.key(Raw { pressed: false, keycode: space, name: "" });
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drain(&mut scene.core)));
    assert!(failed.is_err(), "the turn stops in the correction");
    assert!(scene.desk.lock().holding, "the hook holds the keys for the correction");
    scene.desk.lock().panicking_correction = false;
    scene.core.recover_from_error(&ks_engine::engine::EngineError("the backend failed".to_owned()));
    scene.text("мир", 1);
    assert_eq!(scene.shown(), "ghbdtn vbh|");
    scene.ends_clean(&mut bundle);
    bundle.clean();
}

/// An Enter or Tab the hook keeps back is always answered: the keyboard is never left held for it.
#[test]
fn an_enter_nobody_claims_does_not_keep_the_keyboard() {
    let mut bundle = Bundle::load(None);
    // A hotkey of the program's own set to Tab alone: the hook does not keep it back.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.core.settings.set("hotkeys.undo", "Tab".into(), false).expect("in memory");
    scene.core.apply_commands();
    scene.core.shared.refresh_hook_settings();
    scene.tap(TAB_KEYCODE, "Tab");
    assert_eq!(scene.desk.lock().deferred_actions, 0);
    scene.ends_clean(&mut bundle);
    // The rule window took the keyboard between the hook's answer and the engine's turn: the Enter goes on.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.desk.key(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    scene.core.shared.set_rule_editor_open(true);
    drain(&mut scene.core);
    scene.core.shared.set_rule_editor_open(false);
    scene.raw(Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" });
    assert_eq!(scene.desk.lock().submitted, [""]);
    scene.ends_clean(&mut bundle);
    // The same with a hook that fails to pass it on: the failure is the engine's to report, the keys are let go.
    let mut scene = Scene::new(&mut bundle, true, false);
    scene.desk.lock().failing_actions = true;
    scene.desk.key(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
    scene.core.shared.set_rule_editor_open(true);
    drain(&mut scene.core);
    scene.core.shared.set_rule_editor_open(false);
    scene.raw(Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" });
    scene.ends_clean(&mut bundle);
    // The engine fails on the Enter itself, as on an error nobody foresaw: the worker goes on and lets the keys go.
    for failing_actions in [false, true] {
        let mut scene = Scene::new(&mut bundle, true, false);
        scene.desk.lock().panicking = true;
        scene.desk.lock().failing_actions = failing_actions;
        scene.desk.key(Raw { pressed: true, keycode: RETURN_KEYCODE, name: "Return" });
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scene.core.turn(0.0)));
        assert!(failed.is_err(), "the turn stops on the backend's failure");
        scene.desk.lock().panicking = false;
        scene.core.recover_from_error(&ks_engine::engine::EngineError("the backend failed".to_owned()));
        scene.raw(Raw { pressed: false, keycode: RETURN_KEYCODE, name: "Return" });
        scene.ends_clean(&mut bundle);
    }
    bundle.clean();
}

/// The quote before a token of parts stands before its first part: a part converted at an Enter that came over its last letter takes no `@`
/// with it. The quote was taken for the part's own, the hyphen was erased in its place, and `"Когда-addr` went out as `"Когда@addr`.
#[test]
fn a_quote_goes_with_the_part_it_stands_before() {
    let mut bundle = Bundle::load(None);
    for (part, sent) in [("addr", "\"Когда-addr"), ("addr\"", "\"Когда-addr\"")] {
        for overlapping in [true, false] {
            let mut scene = Scene::new(&mut bundle, true, false);
            {
                let mut state = scene.desk.lock();
                state.application = "Telegram Desktop";
                state.group = 1;
            }
            scene.text("\"Когда-", 1);
            let last = part.chars().last().expect("a character");
            if overlapping {
                typed_without_a_gap(&mut scene, part, 1, true);
                scene.raw(RETURN_DOWN);
                scene.raw(Raw { pressed: false, keycode: key_for(last, usize::from(last == '"')).expect("a key of the keyboard").keycode, name: "" });
                scene.raw(RETURN_UP);
            } else {
                for character in part.chars() {
                    scene.text(&character.to_string(), usize::from(!character.is_ascii_alphabetic()));
                }
                scene.tap(RETURN_KEYCODE, "Return");
            }
            scene.idle(1.0);
            assert_eq!(scene.desk.lock().submitted, [sent], "overlapping {overlapping}");
            scene.ends_clean(&mut bundle);
        }
    }
    bundle.clean();
}
