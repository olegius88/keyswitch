//! A typo correction the person erases, the undo of a correction found wrong a few words later, and a correction made only
//! where one word was plainly meant.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;

use ks_backend::backend::InputBackend;
use ks_backend::{BackendError, BackendProbe, FocusInfo, Injection, KeyEvent, KeyFilter, KeyListener};
use ks_backend::constants::SHIFT_MASK;
use ks_engine::engine::{CorrectionPlan, Update};
use ks_replay::harness::{Bundle, KEYS, PAUSE_KEYCODE, Session};

/// A press of the key of `character`, in the layout that types it.
fn press(session: &mut Session, character: char) {
    let Some((key, group)) = KEYS.iter().find_map(|key| Some((key, key.characters.iter().position(|typed| *typed == character)?))) else {
        panic!("no key types {character:?}");
    };
    if usize::try_from(session.backend.group()).ok() != Some(group) && character != ' ' {
        session.select_layout(i32::try_from(group).expect("two layouts"));
    }
    session.tap(KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: character.to_string(),
        character: character.to_string(),
        characters: key.strings(),
        group: session.backend.group(),
        state: if key.shift { SHIFT_MASK } else { 0 },
        ..KeyEvent::default()
    });
}

/// A press of the key that types `character` in the layout the window is in.
fn press_as_laid_out(session: &mut Session, character: char) {
    let group = session.backend.group();
    let key = KEYS.iter().find(|key| usize::try_from(group).ok().and_then(|place| key.characters.get(place)) == Some(&character)).expect("a key of the layout");
    session.tap(KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: character.to_string(),
        character: character.to_string(),
        characters: key.strings(),
        group,
        state: if key.shift { SHIFT_MASK } else { 0 },
        ..KeyEvent::default()
    });
}

fn type_text(session: &mut Session, text: &str) {
    for character in text.chars() {
        press(session, character);
    }
}

fn erase(session: &mut Session, characters: usize) {
    for _ in 0..characters {
        session.tap_named("BackSpace");
    }
}

fn shown(session: &Session) -> String {
    session.backend.text().iter().collect()
}

/// A window whose backend erases as many characters as it types.
struct SameLength(Arc<dyn InputBackend>);

impl InputBackend for SameLength {
    fn start(&self, listener: KeyListener) -> Result<(), BackendError> { self.0.start(listener) }
    fn set_key_filter(&self, filter: Option<KeyFilter>) { self.0.set_key_filter(filter); }
    fn hold_input(&self) { self.0.hold_input(); }
    fn release_input(&self) -> Result<i32, BackendError> { self.0.release_input() }
    fn complete_action(&self, deliver: bool) -> Result<i32, BackendError> { self.0.complete_action(deliver) }
    fn stop(&self) { self.0.stop(); }
    fn close(&self) { self.0.close(); }
    fn current_group(&self) -> Result<i32, BackendError> { self.0.current_group() }
    fn switch_group(&self, group: i32) -> Result<(), BackendError> { self.0.switch_group(group) }
    fn active_application(&self) -> String { self.0.active_application() }
    fn focused_window(&self) -> Option<FocusInfo> { self.0.focused_window() }
    fn probe(&self) -> BackendProbe { self.0.probe() }
    fn inject_correction(&self, injection: Injection<'_>) -> Result<i32, BackendError> { self.0.inject_correction(injection) }
    fn erases_any_length(&self) -> bool { false }
}

/// The undo hotkey, pressed and let go.
fn undo(session: &mut Session) {
    session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
}

/// A field in the Russian layout where typos are corrected, and a word typed first whose keys a correction may need.
fn russian(bundle: &mut Bundle) -> Session {
    let mut session = bundle.session("app", 1, Vec::new());
    session.core.settings.set("detection.correct_typos", true.into(), false).expect("in memory");
    session.core.settings.set("diagnostics.technical_logging", true.into(), false).expect("in memory");
    type_text(&mut session, "он ");
    session.idle(1.0);
    session
}

/// `мржно` is `можно` with one slip, and the correction is made. Then the person erases it, as the person who meant the
/// word as typed does: a correction made again on the same keys would undo their work each time, and only the undo
/// hotkey got them out. The word typed again at the place is left, and is theirs: typed later, it is left too.
#[test]
fn a_typo_correction_erased_with_backspace_is_not_made_again_on_the_word_typed_there() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мржно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он можно ", "the slip is corrected");
    erase(&mut session, "можно ".chars().count());
    type_text(&mut session, "мржно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он мржно ", "the word typed again where the correction was erased stays as typed");
    assert!(session.core.personal.contains("мржно"), "and it is the person's own word now");
    type_text(&mut session, "мржно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он мржно мржно ", "a word of the person's own is not corrected later either");
    bundle.give_back(session);

    // Erased through what was typed after it, the correction is erased all the same (another slip: `мржно` is the
    // person's own word now).
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мтжно и ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он можно и ");
    erase(&mut session, "можно и ".chars().count());
    type_text(&mut session, "мтжно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он мтжно ", "erased through the word after it");
    bundle.give_back(session);
    bundle.clean();
}

/// The person saw their own slip and pressed Backspace at once, as the correction of that slip came: those Backspaces were
/// meant for the text as typed, sooner than anyone reads the corrected word. Reaching that word they leave it to be
/// corrected as any word. A correction read and then erased is the person's, as above.
#[test]
fn backspaces_begun_before_the_correction_could_be_read_leave_the_word_to_be_corrected() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мржно ");
    assert_eq!(shown(&session), "он можно ", "the slip is corrected at the space");
    erase(&mut session, "можно ".chars().count());
    type_text(&mut session, "мржно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он можно ", "erased before the correction could be read, the word is corrected again");
    assert!(!session.core.personal.contains("мржно"), "and is no word of the person's own");
    erase(&mut session, "можно ".chars().count());
    type_text(&mut session, "мржно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он мржно ", "erased once read, the correction is not made again");
    bundle.give_back(session);
    bundle.clean();
}

/// The person erased only the last letter of the corrected word and typed another one: the letter the correction changed
/// earlier in the word stayed, and correcting the word again changed it back with no one seeing why. A word the person is
/// editing after its typo correction is theirs to finish; the next word is corrected as any other.
#[test]
fn a_word_edited_after_its_typo_correction_is_the_persons_to_finish() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мржно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он можно ");
    erase(&mut session, 2);
    type_text(&mut session, "г ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он можнг ", "the edit stands as the person typed it");
    assert!(!session.core.personal.contains("можнг"), "an edit is no word of the person's own");
    type_text(&mut session, "мржно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он можнг можно ", "the next word is corrected again");
    bundle.give_back(session);

    // A click before the word is typed again: the place is no longer known to be the one erased.
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мржно ");
    session.idle(1.0);
    erase(&mut session, 2);
    session.pointer();
    type_text(&mut session, " мржно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он можн можно ", "after a click the word is judged as any word");
    bundle.give_back(session);
    bundle.clean();
}

/// `школп` is a letter from `школе` and from more forms of the word, one as likely as the other, and `клюр` lies near `ключ`,
/// which is written too seldom for a slip in it to outweigh a new word of four letters: neither is corrected.
#[test]
fn a_typo_is_corrected_only_where_one_word_was_plainly_meant() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    type_text(&mut session, "школп клюр ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он школп клюр ", "a tie of words, and a word hardly near");
    type_text(&mut session, "мржно ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он школп клюр можно ");
    bundle.give_back(session);
    bundle.clean();
}

/// Two slips in one word are undone together, each letter by its own key: one left out is put in, two swapped change places, and the
/// letters typed right stay as they were pressed. The undo hotkey puts the word back whole.
#[test]
fn two_slips_in_one_word_are_undone_and_taken_back_together() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    type_text(&mut session, "программист. ");
    session.idle(1.0);
    type_text(&mut session, "Програмиорвание ");
    session.idle(0.2);
    assert_eq!(shown(&session), "он программист. Программирование ");
    undo(&mut session);
    assert_eq!(shown(&session), "он программист. Програмиорвание ");
    assert!(session.core.personal.contains("програмиорвание"));
    type_text(&mut session, "и програмиорвание ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он программист. Програмиорвание и програмиорвание ", "taken back once, it is theirs");
    bundle.give_back(session);
    bundle.clean();
}

/// Where the backend erases as many characters as it types, a word is put right only into one of its own length.
#[test]
fn a_backend_of_one_length_is_offered_words_of_that_length_alone() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    session.core.backend = Arc::new(SameLength(session.core.backend.clone()));
    type_text(&mut session, "тлько рабоатет ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он тлько работает ");
    // A correction of another length is refused as it is carried out as well, and the text stays.
    let keys = |text: &str| text.chars().map(|letter| Arc::new(session.backend.letter_key(1, letter).expect("a key of the layout"))).collect::<Vec<_>>();
    let longer = CorrectionPlan { mode: "typo", replaced_strokes: keys("дорга"), ..CorrectionPlan::new(keys("дорога"), None, 1, 1, "дорга".to_owned(), "дорога".to_owned(), 1.0, "app") };
    assert!(!session.core.execute_correction(Arc::new(longer), None));
    assert_eq!(shown(&session), "он тлько работает ");
    assert!(session.core.shared.snapshot().last_error.contains("другое число символов"));
    bundle.give_back(session);
    bundle.clean();
}

/// A word the rule is not sure about is the person's own once it was left as typed twice, words of three and four letters too, and an
/// English word is corrected only on request.
#[test]
fn a_word_left_twice_is_their_own_and_english_ones_are_corrected_on_request() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    for times in 1..=2 {
        type_text(&mut session, "клюр он ");
        session.idle(1.0);
        assert_eq!(session.core.personal.contains("клюр"), times == 2, "{times}");
    }
    bundle.give_back(session);
    for (on, typed) in [(false, "the keybaord "), (true, "the keyboard ")] {
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.set("detection.correct_typos", true.into(), false).expect("in memory");
        session.core.settings.set("detection.correct_typos_english", on.into(), false).expect("in memory");
        type_text(&mut session, "the keybaord ");
        session.idle(1.0);
        assert_eq!(shown(&session), typed);
        // Films say `hallelujah`, and no written text counted does: a slip in it stays either way.
        type_text(&mut session, "halleljuah ");
        session.idle(1.0);
        assert_eq!(shown(&session), format!("{typed}halleljuah "));
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A wrong typo correction is seen once the next words are typed: the undo hotkey takes it back across them, types the
/// words after it again as they stood, and the word in progress goes on. The word put back is the person's own.
#[test]
fn the_undo_hotkey_takes_a_typo_correction_back_across_the_words_typed_after_it() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мржно и та");
    session.idle(0.2);
    assert_eq!(shown(&session), "он можно и та");
    undo(&mut session);
    assert_eq!(shown(&session), "он мржно и та", "the word as typed, the text after it as it stood");
    assert_eq!(session.backend.group(), 1, "the layout as it was");
    assert!(session.core.personal.contains("мржно"));
    type_text(&mut session, "к ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он мржно и так ", "the word in progress goes on");
    bundle.give_back(session);
    bundle.clean();
}

/// The same for a word converted to the other layout: the undo puts its keys back in the layout they were typed in, and
/// the text typed after the conversion, in the new layout, stays in it, as does the keyboard.
#[test]
fn the_undo_hotkey_takes_a_layout_correction_back_across_the_words_typed_after_it() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("app", 0, Vec::new());
    type_text(&mut session, "ghbdtn ");
    session.idle(1.0);
    assert_eq!(shown(&session), "привет ");
    assert_eq!(session.backend.group(), 1);
    type_text(&mut session, "как дела");
    press_as_laid_out(&mut session, '.');
    press_as_laid_out(&mut session, ' ');
    session.idle(0.2);
    undo(&mut session);
    assert_eq!(shown(&session), "ghbdtn как дела. ", "the word as typed, the words after it as they stood");
    assert_eq!(session.backend.group(), 1, "the layout the words after it were typed in");
    bundle.give_back(session);
    bundle.clean();
}

/// What the undo hotkey does not reach across: text the engine did not see typed key by key, keys an editor may turn into
/// something else, more keys than it types again, a key of another layout, and a correction too long ago. It then does
/// what it did: nothing, and the text stays.
#[test]
fn the_undo_hotkey_reaches_across_only_text_it_knows_key_by_key() {
    type Step = fn(&mut Session);
    let steps: [(&str, Step); 12] = [
        ("Backspace", |session| {
            type_text(session, "ии");
            session.tap_named("BackSpace");
        }),
        ("a bracket", |session| {
            type_text(session, "и ");
            press_as_laid_out(session, '(');
            type_text(session, "та");
        }),
        ("two spaces", |session| {
            press_as_laid_out(session, ' ');
            type_text(session, "и");
        }),
        ("two signs", |session| {
            press_as_laid_out(session, '.');
            press_as_laid_out(session, '.');
        }),
        ("too many keys", |session| type_text(session, "и так и так и так и так и так")),
        ("an arrow key", |session| {
            type_text(session, "и");
            session.tap_named("Left");
        }),
        ("another layout", |session| type_text(session, "ok")),
        ("too long ago", |session| {
            type_text(session, "и");
            session.idle(11.0);
        }),
        ("a function key", |session| {
            type_text(session, "и");
            session.tap_named("F5");
        }),
        // The editor changed the text by itself: the field read shows it.
        ("text the editor added", |session| {
            type_text(session, "и");
            session.backend.insert_at_caret("!");
        }),
        ("a command for the selection", |session| {
            type_text(session, "и");
            session.tap(KeyEvent { pressed: true, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), state: SHIFT_MASK, group: 1, ..KeyEvent::default() });
        }),
        ("the rule window", |session| {
            type_text(session, "и");
            session.core.shared.set_rule_editor_open(true);
            type_text(session, "да");
            session.core.shared.set_rule_editor_open(false);
        }),
    ];
    let mut bundle = Bundle::load(None);
    for (name, step) in steps {
        let mut session = russian(&mut bundle);
        type_text(&mut session, "мржно ");
        session.idle(0.2);
        step(&mut session);
        let before = shown(&session);
        undo(&mut session);
        assert_eq!(shown(&session), before, "after {name} the undo leaves the text");
        bundle.give_back(session);
    }
    // Spaces alone after the correction are reached as before (`undo_past_spaces`).
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мржно ");
    session.idle(0.2);
    press_as_laid_out(&mut session, ' ');
    undo(&mut session);
    assert_eq!(shown(&session), "он мржно  ", "the spaces after the correction");
    bundle.give_back(session);
    // Within the bounds the same text is reached: a sign, a space and the word after it, typed nine seconds on.
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мтжно");
    press_as_laid_out(&mut session, ',');
    type_text(&mut session, " и");
    session.idle(9.0);
    assert_eq!(shown(&session), "он можно, и");
    undo(&mut session);
    assert_eq!(shown(&session), "он мтжно, и", "a sign, a space and a word after the correction");
    bundle.give_back(session);
    // A correction the person made with Pause is theirs: the undo hotkey does not reach it across later words.
    let mut session = bundle.session("app", 0, Vec::new());
    type_text(&mut session, "ghbdtn");
    session.tap_named("Pause");
    session.idle(1.0);
    type_text(&mut session, " ok");
    let before = shown(&session);
    undo(&mut session);
    assert_eq!(shown(&session), before, "a conversion by hand");
    bundle.give_back(session);
    bundle.clean();
}

/// Shift held one letter too long (`HEllo`) is fixed at the word's boundary; the undo hotkey takes the fix back across
/// the word typed after it, as it takes back any other automatic correction.
#[test]
fn the_undo_hotkey_takes_a_case_fix_back_across_the_word_typed_after_it() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("app", 0, Vec::new());
    type_text(&mut session, "HEllo ");
    session.idle(1.0);
    assert_eq!(shown(&session), "Hello ");
    type_text(&mut session, "wor");
    undo(&mut session);
    assert_eq!(shown(&session), "HEllo wor");
    bundle.give_back(session);
    bundle.clean();
}

/// Each thing that keeps the undo hotkey from reaching the correction across the text after it, one at a time.
#[test]
fn what_keeps_the_undo_from_reaching_across_words_one_at_a_time() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мржно и");
    session.idle(0.2);
    let core = &mut session.core;
    assert!(core.undo_across_words().is_some(), "within every bound");
    let correction = core.last_correction.clone().expect("the typo correction");
    let typed = core.typed_after_correction.clone();
    let when = core.last_correction_time;
    let changed = |change: &dyn Fn(&mut CorrectionPlan)| {
        let mut plan = (*correction).clone();
        change(&mut plan);
        Some(Arc::new(plan))
    };
    core.last_correction = None;
    assert!(core.undo_across_words().is_none(), "no correction");
    core.last_correction = changed(&|plan| plan.boundary = None);
    assert!(core.undo_across_words().is_none(), "a correction that ended no word");
    core.last_correction = changed(&|plan| plan.automatic = false);
    assert!(core.undo_across_words().is_none(), "a correction made by hand");
    core.last_correction = Some(correction.clone());
    core.typed_after_correction = None;
    assert!(core.undo_across_words().is_none(), "text not known key by key");
    core.typed_after_correction = Some(Vec::new());
    assert!(core.undo_across_words().is_none(), "nothing typed after it: the undo past spaces or the plain undo");
    core.typed_after_correction.clone_from(&typed);
    core.pending = Some(correction.clone());
    assert!(core.undo_across_words().is_none(), "a plan waiting for its keys");
    core.pending = None;
    core.last_correction_time = when - 11.0;
    assert!(core.undo_across_words().is_none(), "too long ago");
    core.last_correction_time = when;
    core.update(Update { current_group: Some(0), ..Update::default() });
    assert!(core.undo_across_words().is_none(), "another layout on");
    core.update(Update { current_group: Some(1), ..Update::default() });
    let word = std::mem::take(&mut core.strokes);
    core.strokes = correction.strokes.clone();
    assert!(core.undo_across_words().is_none(), "a word in progress that is not what was typed last");
    core.strokes = word;
    assert!(core.undo_across_words().is_some(), "every bound again");
    bundle.give_back(session);
    bundle.clean();
}

/// Pause past the spaces after a typo correction puts the word back as the undo hotkey does there; converting the
/// corrected word to the other layout made it letters of no language.
#[test]
fn pause_past_the_spaces_after_a_typo_correction_puts_the_word_back() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    type_text(&mut session, "мржно ");
    session.idle(0.2);
    press_as_laid_out(&mut session, ' ');
    session.tap_named("Pause");
    session.idle(1.0);
    assert_eq!(shown(&session), "он мржно  ");
    assert!(session.core.personal.contains("мржно"));
    bundle.give_back(session);
    bundle.clean();
}

/// Type physical US-layout keys in whatever layout is currently active in the backend,
/// so an early switch mid-word keeps typing subsequent keys in the new layout just like a real keyboard.
fn type_us_keys(session: &mut Session, english_keys: &str) {
    for english in english_keys.chars() {
        let key = KEYS.iter().find(|key| key.characters[0] == english).expect("a key of the US layout");
        let group = session.backend.group();
        let strings = key.strings();
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: english.to_string(),
            character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
            characters: strings,
            group,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        });
    }
}

/// Cross-layout punctuation between an English word and converted Russian text:
/// `?` (`Shift+/` in US -> `,` in RU) converts only before a lowercase Russian word,
/// and `/` (`/` in US -> `.` in RU) converts only before an uppercase Russian word.
#[test]
fn cross_layout_punctuation_after_english_word_converts_with_following_russian_word() {
    let mut bundle = Bundle::load(None);
    for early in [true, false] {
        // `docker? ghbdtn ` -> `docker, привет `
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
        type_us_keys(&mut session, "docker? ghbdtn ");
        session.idle(1.0);
        assert_eq!(shown(&session), "docker, привет ", "early={early}: ? + lowercase RU");
        // Undo / Pause right after reverts to `docker? ghbdtn `.
        undo(&mut session);
        assert_eq!(shown(&session), "docker? ghbdtn ", "early={early}: undo restores ? ghbdtn ");
        bundle.give_back(session);

        // `docker/ Ghbdtn ` -> `docker. Привет `
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
        type_us_keys(&mut session, "docker/ Ghbdtn ");
        session.idle(1.0);
        assert_eq!(shown(&session), "docker. Привет ", "early={early}: / + uppercase RU");
        bundle.give_back(session);

        // `docker? tot gjnjv ` -> `docker, еще потом ` (waiting word before converted Russian word)
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
        type_us_keys(&mut session, "docker? tot gjnjv ");
        session.idle(1.0);
        assert_eq!(shown(&session), "docker, еще потом ", "early={early}: ? kept across waiting word");
        bundle.give_back(session);

        // Guards that MUST stay untouched:
        // 1. Uppercase after `?` stays a question (`docker? Ghbdtn ` -> `docker? Привет `).
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
        type_us_keys(&mut session, "docker? Ghbdtn ");
        session.idle(1.0);
        assert_eq!(shown(&session), "docker? Привет ", "early={early}: ? + uppercase stays question");
        bundle.give_back(session);

        // 2. Lowercase after `/` stays a path (`src/ ghbdtn ` -> `src/ привет `).
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
        type_us_keys(&mut session, "src/ ghbdtn ");
        session.idle(1.0);
        assert_eq!(shown(&session), "src/ привет ", "early={early}: / + lowercase stays path");
        bundle.give_back(session);

        // 3. URL or multi-segment path stays untouched (`https://site.com/ Ghbdtn `, `a/b/ Ghbdtn `).
        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
        type_us_keys(&mut session, "https://site.com/ Ghbdtn ");
        session.idle(1.0);
        assert_eq!(shown(&session), "https://site.com/ Привет ", "early={early}: URL slash untouched");
        bundle.give_back(session);

        let mut session = bundle.session("app", 0, Vec::new());
        session.core.settings.set("detection.early_switch", early.into(), false).expect("in memory");
        type_us_keys(&mut session, "src/main/ Ghbdtn ");
        session.idle(1.0);
        assert_eq!(shown(&session), "src/main/ Привет ", "early={early}: multi-segment path untouched");
        bundle.give_back(session);
    }

    // Manual switch to EN to type `docker? `, then forgetting to switch back (`ghbdtn `): still fixes `?` -> `,`.
    let mut session = bundle.session("app", 1, Vec::new());
    type_text(&mut session, "поставил ");
    session.select_layout(0);
    type_us_keys(&mut session, "docker? ghbdtn ");
    session.idle(1.0);
    assert_eq!(shown(&session), "поставил docker, привет ", "manual EN switch before docker? ghbdtn ");
    bundle.give_back(session);

    // Manual switch to RU after an intentional question (`docker? ` + switch to RU + `да `): stays `?`.
    let mut session = bundle.session("app", 0, Vec::new());
    type_us_keys(&mut session, "docker? ");
    session.select_layout(1);
    type_text(&mut session, "да ");
    session.idle(1.0);
    assert_eq!(shown(&session), "docker? да ", "manual RU switch keeps real question mark");
    bundle.give_back(session);

    // An unconverted wrong-layout token (`ghbdtn?`, kept by an exclusion) is not an English word:
    // its `?` must stay untouched even when the next word converts.
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.write(ks_config::constants::DETECTION_EARLY_SWITCH, false, false).expect("in memory");
    session.core.settings.write(ks_config::constants::EXCLUSIONS_WORDS, vec!["ghbdtn".to_owned()], false).expect("in memory");
    type_us_keys(&mut session, "ghbdtn? ytpyfrjvsq ");
    session.idle(1.0);
    assert_eq!(shown(&session), "ghbdtn? незнакомый ", "unconverted wrong-layout token keeps its ?");
    bundle.give_back(session);
    bundle.clean();
}

/// Short Russian transpositions (`ен` -> `не`, `тчо` -> `что`, `елси` -> `если`, `блыо` -> `было`, `андо` -> `надо`),
/// strict 4-letter missing-letter typos (`бдут` -> `будут`, `тгда` -> `тогда`), and shifted-space typos
/// (`ест ьвремя` -> `есть время`, `естьв ремя` -> `есть время`).
#[test]
fn short_russian_typos_and_shifted_spaces_are_corrected_and_reversible() {
    let mut bundle = Bundle::load(None);
    let mut session = russian(&mut bundle);
    // Teach the keys of the letters left out (`у`, `о`).
    type_text(&mut session, "утро ");
    session.idle(1.0);

    for (typed, expected) in [
        ("ен ", "не "),
        ("тчо ", "что "),
        ("елси ", "если "),
        ("меян ", "меня "),
        ("блыо ", "было "),
        ("веьс ", "весь "),
        ("рза ", "раз "),
        ("нме ", "мне "),
        ("иил ", "или "),
        ("бдет ", "будет "),
        ("мжет ", "может "),
    ] {
        let before = shown(&session);
        type_text(&mut session, typed);
        session.idle(1.0);
        assert_eq!(shown(&session), format!("{before}{expected}"), "short typo {typed:?}");
    }

    // Preserved short words, a name and mid-sentence capitals stay untouched.
    for kept in ["чот ", "ил ", "ан ", "вто ", "ярд ", "особ ", "окда ", "андо ", "Меян "] {
        let before = shown(&session);
        type_text(&mut session, kept);
        session.idle(1.0);
        assert_eq!(shown(&session), format!("{before}{kept}"), "preserved short word {kept:?}");
    }
    bundle.give_back(session);

    // Shifted space right (`ест ьвремя` -> `есть время`), capitalized (`Ест ьвремя` -> `Есть время`),
    // single-letter prefix (`н езнаю` -> `не знаю`), and shifted space left (`естьв ремя` -> `есть время`).
    for (typed, expected) in [
        ("ест ьвремя ", "есть время "),
        ("Ест ьвремя ", "Есть время "),
        ("не твремени ", "нет времени "),
        ("естьв ремя ", "есть время "),
        ("надоп отом ", "надо потом "),
        ("привет Алексей ", "привет Алексей "),
    ] {
        let mut session = russian(&mut bundle);
        type_text(&mut session, typed);
        session.idle(1.0);
        assert_eq!(shown(&session), format!("он {expected}"), "shifted space {typed:?}");
        bundle.give_back(session);
    }

    // Undo after shifted-space correction puts the original pair back and remembers it in personal words.
    let mut session = russian(&mut bundle);
    type_text(&mut session, "ест ьвремя ");
    session.idle(0.2);
    assert_eq!(shown(&session), "он есть время ");
    undo(&mut session);
    assert_eq!(shown(&session), "он ест ьвремя ", "undo restores shifted space");
    assert!(session.core.personal.contains("ест ьвремя"));
    type_text(&mut session, "ест ьвремя ");
    session.idle(1.0);
    assert_eq!(shown(&session), "он ест ьвремя ест ьвремя ", "undone pair is not corrected again");
    bundle.give_back(session);

    // Undo after `ен` -> `не` restores `ен` and remembers it in personal words.
    let mut session = russian(&mut bundle);
    type_text(&mut session, "ен ");
    session.idle(0.2);
    assert_eq!(shown(&session), "он не ");
    undo(&mut session);
    assert_eq!(shown(&session), "он ен ");
    assert!(session.core.personal.contains("ен"));
    bundle.give_back(session);
    bundle.clean();
}

/// Every guard of cross-layout boundary signs, short Russian typo exclusion checks, and shifted-space planning, one at a time.
#[test]
fn boundary_sign_short_typo_and_shifted_space_guards_one_at_a_time() {
    let mut bundle = Bundle::load(None);
    let make_stroke = |ch: &str, alt: &str, group: i32, deferred: bool| {
        Arc::new(KeyEvent {
            pressed: true,
            keycode: 1,
            key_name: ch.to_owned(),
            character: ch.to_owned(),
            characters: vec![ch.to_owned(), alt.to_owned()],
            group,
            deferred,
            ..KeyEvent::default()
        })
    };

    // 1. `docker/ VFibyf ` converts `/` -> `.` alongside a double-capital case fix (`plan.replaced` non-empty) with technical logging on.
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.set("diagnostics.technical_logging", true.into(), false).expect("in memory");
    type_us_keys(&mut session, "docker/ VFibyf ");
    session.idle(1.0);
    assert_eq!(shown(&session), "docker. Машина ");
    undo(&mut session);
    assert_eq!(shown(&session), "docker/ VFibyf ");
    bundle.give_back(session);

    // 2. `input.rs` pending_boundary_sign space-tracking failure branches: non-space, second space, wrong group, expired deadline, focus change.
    let mut session = bundle.session("app", 0, Vec::new());
    type_us_keys(&mut session, "docker?!");
    assert!(session.core.pending_boundary_sign.is_none(), "non-space clears pending sign");
    type_us_keys(&mut session, " docker?  ");
    assert!(session.core.pending_boundary_sign.is_none(), "second space clears pending sign");
    type_us_keys(&mut session, "docker?");
    assert!(session.core.pending_boundary_sign.is_some());
    session.select_layout(1);
    press_as_laid_out(&mut session, ' ');
    assert!(session.core.pending_boundary_sign.is_none(), "group change clears pending sign");
    session.select_layout(0);
    type_us_keys(&mut session, "docker?");
    assert!(session.core.pending_boundary_sign.is_some());
    session.idle(60.0);
    type_us_keys(&mut session, " ");
    assert!(session.core.pending_boundary_sign.is_none(), "expired deadline clears pending sign");
    type_us_keys(&mut session, "docker?");
    if let Some(pending) = session.core.pending_boundary_sign.as_mut() {
        pending.window += 1;
    }
    type_us_keys(&mut session, " ");
    assert!(session.core.pending_boundary_sign.is_none(), "window mismatch clears pending sign");
    bundle.give_back(session);

    // 3. `record_boundary_sign` and `attach_boundary_sign` guards one at a time.
    let mut session = bundle.session("app", 0, Vec::new());
    let core = &mut session.core;
    let d_stroke = make_stroke("d", "в", 0, false);
    let q_stroke = make_stroke("?", ",", 0, false);
    let q_deferred = make_stroke("?", ",", 0, true);
    let slash = make_stroke("/", ".", 0, false);
    let slash_same = make_stroke("/", "/", 0, false);
    let space = make_stroke(" ", " ", 0, false);
    let digit = make_stroke("1", "1", 0, false);
    let hyphen = make_stroke("-", "-", 0, false);
    let underscore = make_stroke("_", "_", 0, false);

    // context_assists false & deferred boundary.
    core.settings.set("detection.context_policy", "shadow".into(), false).expect("in memory");
    core.record_boundary_sign(&[d_stroke.clone()], &q_stroke, 0, "app");
    assert!(core.pending_boundary_sign.is_none());
    core.settings.set("detection.context_policy", "assist".into(), false).expect("in memory");
    core.record_boundary_sign(&[d_stroke.clone()], &q_deferred, 0, "app");
    assert!(core.pending_boundary_sign.is_none());
    // Non-alpha / slash / non-comma-`?` in stem for `?`; non-alpha / hyphen+digit / underscore / non-dot-slash for `/`.
    let q_same = make_stroke("?", "?", 0, false);
    core.record_boundary_sign(&[d_stroke.clone()], &q_same, 0, "app");
    assert!(core.pending_boundary_sign.is_none());
    core.record_boundary_sign(&[digit.clone()], &q_stroke, 0, "app");
    assert!(core.pending_boundary_sign.is_none());
    core.record_boundary_sign(&[d_stroke.clone(), slash.clone()], &q_stroke, 0, "app");
    assert!(core.pending_boundary_sign.is_none());
    core.record_boundary_sign(&[d_stroke.clone(), slash_same], &space, 0, "app");
    assert!(core.pending_boundary_sign.is_none());
    core.record_boundary_sign(&[digit.clone(), slash.clone()], &space, 0, "app");
    assert!(core.pending_boundary_sign.is_none());
    core.record_boundary_sign(&[d_stroke.clone(), underscore, slash.clone()], &space, 0, "app");
    assert!(core.pending_boundary_sign.is_none());
    core.record_boundary_sign(&[d_stroke.clone(), hyphen, digit.clone(), slash.clone()], &space, 0, "app");
    assert!(core.pending_boundary_sign.is_some());
    let valid_sign = core.pending_boundary_sign.take().expect("sign recorded");
    // Single-model engine -> no other_groups.
    let saved_models = core.models.split_off(1);
    core.record_boundary_sign(&[d_stroke.clone()], &q_stroke, 0, "app");
    assert!(core.pending_boundary_sign.is_none());
    core.models.extend(saved_models);

    // `attach_boundary_sign` guards one at a time.
    let mut base_plan = CorrectionPlan::new(
        vec![d_stroke.clone()],
        Some(space.clone()),
        0,
        1,
        "ghbdtn".to_owned(),
        "Привет".to_owned(),
        0.99,
        "app",
    );
    base_plan.automatic = true;
    let base_ref = Arc::new(base_plan);
    core.context_policy.stream.text = "/ ghbdtn ".to_owned();
    let attached = core.attach_boundary_sign(Some(&valid_sign), &base_ref);
    assert!(!Arc::ptr_eq(&attached, &base_ref), "valid sign attaches");

    let mut no_space = valid_sign.clone();
    no_space.space = None;
    assert!(Arc::ptr_eq(&core.attach_boundary_sign(Some(&no_space), &base_ref), &base_ref));
    core.settings.set("detection.context_policy", "shadow".into(), false).expect("in memory");
    assert!(Arc::ptr_eq(&core.attach_boundary_sign(Some(&valid_sign), &base_ref), &base_ref));
    core.settings.set("detection.context_policy", "assist".into(), false).expect("in memory");
    let mutators: [fn(&mut CorrectionPlan); 8] = [
        |p| p.automatic = false,
        |p| p.mode = "typo",
        |p| p.head.push(Arc::new(KeyEvent::default())),
        |p| p.picked_tail = 1,
        |p| p.source_group = 1,
        |p| p.target_group = 0,
        |p| p.application = "other".to_owned(),
        |p| p.replacement.clear(),
    ];
    for mutate in mutators {
        let modified = base_ref.replaced_with(mutate);
        assert!(Arc::ptr_eq(&core.attach_boundary_sign(Some(&valid_sign), &modified), &modified));
    }
    let mut expired = valid_sign.clone();
    expired.deadline = core.monotonic() - 1.0;
    assert!(Arc::ptr_eq(&core.attach_boundary_sign(Some(&expired), &base_ref), &base_ref));
    let mut wrong_win = valid_sign.clone();
    wrong_win.window += 1;
    assert!(Arc::ptr_eq(&core.attach_boundary_sign(Some(&wrong_win), &base_ref), &base_ref));
    core.context_policy.stream.text = "unrelated".to_owned();
    assert!(Arc::ptr_eq(&core.attach_boundary_sign(Some(&valid_sign), &base_ref), &base_ref));

    // Also cover `effective_early_min_length` with `prefix_model = None`.
    let saved_prefix = core.prefix_model.take();
    core.strokes = vec![d_stroke.clone(), d_stroke.clone()];
    core.source_group = 0;
    core.maybe_early_switch().expect("ok");
    core.prefix_model = saved_prefix;
    core.strokes.clear();
    bundle.give_back(session);

    // 3b. Pending boundary sign across a word in the other layout (drops sign: `sign.source_group != source_group`)
    // and without a recorded space (`sign.space.is_none()`), plus shadow prefix decision logging with `baseline.should_switch == true`.
    let mut session = bundle.session("app", 0, Vec::new());
    session.core.settings.write(ks_config::constants::DETECTION_CONTEXT_POLICY, "shadow".to_owned(), false).expect("in memory");
    session.core.settings.write(ks_config::constants::DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    session.core.settings.write(ks_config::constants::DETECTION_EARLY_SWITCH_MIN_LENGTH, 4_i64, false).expect("in memory");
    type_us_keys(&mut session, "word ghbd ");
    session.core.settings.write(ks_config::constants::DETECTION_EARLY_SWITCH_MIN_LENGTH, 2_i64, false).expect("in memory");
    session.core.settings.write(ks_config::constants::DETECTION_CONTEXT_POLICY, "assist".to_owned(), false).expect("in memory");
    session.core.settings.write(ks_config::constants::DIAGNOSTICS_TECHNICAL_LOGGING, false, false).expect("in memory");
    session.select_layout(0);
    type_us_keys(&mut session, "docker? ");
    assert!(session.core.pending_boundary_sign.is_some());
    session.select_layout(1);
    type_text(&mut session, "он ");
    assert!(session.core.pending_boundary_sign.is_none(), "different-layout kept word drops pending sign");
    session.select_layout(0);
    type_us_keys(&mut session, "docker?a ");
    assert!(session.core.pending_boundary_sign.is_none(), "pending sign without space drops");
    bundle.give_back(session);

    // 4. Short Russian typo `other_reading_known` branches (English, Latin>=50, identifier, protected token, excluded word) and `shifted_space_plan` guards.
    let mut session = russian(&mut bundle);
    session.core.settings.write(ks_config::constants::EXCLUSIONS_WORDS, vec!["ен".to_owned(), "nxj".to_owned()], false).expect("in memory");
    // `ен` is excluded; `тчо` has reading `nxj` which is excluded.
    for kept in ["ен ", "тчо "] {
        let before = shown(&session);
        type_text(&mut session, kept);
        session.idle(1.0);
        assert_eq!(shown(&session), format!("{before}{kept}"), "short typo guard {kept:?}");
    }
    // Add a protected token matching a 2-letter reading (`ty` for `ен`), and directly exercise identifier (`acpi` -> `фсзш`) and English (`in` -> `шт`) in `typo_plan`.
    let saved_protected = session.core.detector.protected_tokens.clone();
    session.core.detector.protected_tokens = Arc::new(ks_lang::detector::ProtectedTokens::from_text("ty\n"));
    session.core.settings.write(ks_config::constants::EXCLUSIONS_WORDS, Vec::new(), false).expect("in memory");
    let before = shown(&session);
    type_text(&mut session, "ен ");
    session.idle(1.0);
    assert_eq!(shown(&session), format!("{before}ен "), "protected other reading blocks short typo");
    session.core.detector.protected_tokens = saved_protected;

    // `shifted_space_plan` guards one at a time.
    let core = &mut session.core;
    let ru_keys = |text: &str| -> Vec<Arc<KeyEvent>> {
        text.chars()
            .map(|ch| {
                let key = KEYS.iter().find(|k| k.characters[1] == ch).expect("ru key");
                let strings = key.strings();
                Arc::new(KeyEvent {
                    pressed: true,
                    keycode: key.keycode,
                    key_name: key.characters[0].to_string(),
                    character: strings[1].clone(),
                    characters: strings,
                    group: 1,
                    ..KeyEvent::default()
                })
            })
            .collect()
    };
    let sp_ru = make_stroke(" ", " ", 1, false);
    for ru_word in ["ыв", "фсзш", "шт", "ещ"] {
        let keys = ru_keys(ru_word);
        let plan = Arc::new(CorrectionPlan::new(keys.clone(), Some(sp_ru.clone()), 1, 1, ru_word.to_owned(), ru_word.to_owned(), 0.0, "app"));
        assert!(core.typo_plan(&plan, &keys).expect("ok").is_none(), "other_reading_known blocks {ru_word}");
    }
    let sp_def = make_stroke(" ", " ", 1, true);
    let comma_ru = make_stroke(",", ",", 1, false);
    let first_strokes = ru_keys("ест");
    let second_strokes = ru_keys("ьвремя");
    let valid_kept = Arc::new(ks_engine::engine::KeptWord {
        plan: Arc::new(CorrectionPlan::new(
            first_strokes.clone(),
            Some(sp_ru.clone()),
            1,
            0,
            "ест".to_owned(),
            "tcn".to_owned(),
            0.0,
            "app",
        )),
        baseline: None,
        field: None,
        window: core.focus_or_zero(),
        deadline: core.monotonic() + 60.0,
        segmentation_open: false,
        after_caret_move: false,
    });
    core.context_policy.stream.text = "ест ьвремя ".to_owned();
    assert!(core.shifted_space_plan(&[valid_kept.clone()], &second_strokes, &sp_ru, 1, "app").expect("ok").is_some());
    // Non-Russian locale.
    assert!(core.shifted_space_plan(&[valid_kept.clone()], &second_strokes, &sp_ru, 0, "app").expect("ok").is_none());
    // `typo_erased` active.
    core.typo_erased = Some("ест".to_owned());
    assert!(core.shifted_space_plan(&[valid_kept.clone()], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());
    core.typo_erased = None;
    // Non-space and deferred previous boundaries.
    for bad_boundary in [comma_ru, sp_def] {
        let mut kw = (*valid_kept).clone();
        kw.plan = kw.plan.replaced_with(|p| p.boundary = Some(bad_boundary.clone()));
        assert!(core.shifted_space_plan(&[Arc::new(kw)], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());
    }
    // Previous plan trailing / source_group / application / window / deadline / mixed stroke group.
    let mut kw_trail = (*valid_kept).clone();
    kw_trail.plan = kw_trail.plan.replaced_with(|p| p.trailing = vec![make_stroke(".", ".", 1, false)]);
    assert!(core.shifted_space_plan(&[Arc::new(kw_trail)], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());
    let mut kw_grp = (*valid_kept).clone();
    kw_grp.plan = kw_grp.plan.replaced_with(|p| p.source_group = 0);
    assert!(core.shifted_space_plan(&[Arc::new(kw_grp)], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());
    let mut kw_app = (*valid_kept).clone();
    kw_app.plan = kw_app.plan.replaced_with(|p| p.application = "other".to_owned());
    assert!(core.shifted_space_plan(&[Arc::new(kw_app)], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());
    let mut kw_win = (*valid_kept).clone();
    kw_win.window += 1;
    assert!(core.shifted_space_plan(&[Arc::new(kw_win)], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());
    let mut kw_exp = (*valid_kept).clone();
    kw_exp.deadline = core.monotonic() - 1.0;
    assert!(core.shifted_space_plan(&[Arc::new(kw_exp)], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());
    let mut mixed_second = second_strokes.clone();
    mixed_second[0] = make_stroke("ь", "m", 0, false);
    assert!(core.shifted_space_plan(&[valid_kept.clone()], &mixed_second, &sp_ru, 1, "app").expect("ok").is_none());
    // Learned keep rules for first and second word + `learning` disabled.
    use ks_config::learning::{LearnedRule, RuleAction};
    core.learning.add_rule(LearnedRule { action: RuleAction::Keep, ..LearnedRule::new("ест", 1, 0) }).expect("rule");
    assert!(core.shifted_space_plan(&[valid_kept.clone()], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());
    core.learning.clear().expect("clear");
    core.learning.add_rule(LearnedRule { action: RuleAction::Keep, ..LearnedRule::new("ьвремя", 1, 0) }).expect("rule");
    assert!(core.shifted_space_plan(&[valid_kept.clone()], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());
    core.settings.set("detection.learning", false.into(), false).expect("in memory");
    assert!(core.shifted_space_plan(&[valid_kept.clone()], &second_strokes, &sp_ru, 1, "app").expect("ok").is_some());
    core.settings.set("detection.learning", true.into(), false).expect("in memory");
    core.learning.clear().expect("clear");
    // Other-group known reading (`ешьу` -> `time` in en_US typo lexicon) and `ё` normalisation in `in_russian_lexicon` (`ещ ёвремя` -> `ещё время`).
    let yo_first = ru_keys("ещ");
    let yo_second = ru_keys("ёвремя");
    let kw_yo = Arc::new(ks_engine::engine::KeptWord {
        plan: Arc::new(CorrectionPlan::new(yo_first, Some(sp_ru.clone()), 1, 0, "ещ".to_owned(), "to".to_owned(), 0.0, "app")),
        ..(*valid_kept).clone()
    });
    core.context_policy.stream.text = "ещ ёвремя ".to_owned();
    assert!(core.shifted_space_plan(&[kw_yo], &yo_second, &sp_ru, 1, "app").expect("ok").is_some());
    let time_keys = ru_keys("ешьу");
    let kw_time = Arc::new(ks_engine::engine::KeptWord {
        plan: Arc::new(CorrectionPlan::new(time_keys, Some(sp_ru.clone()), 1, 0, "ешьу".to_owned(), "time".to_owned(), 0.0, "app")),
        ..(*valid_kept).clone()
    });
    core.context_policy.stream.text = "ешьу ьвремя ".to_owned();
    assert!(core.shifted_space_plan(&[kw_time], &second_strokes, &sp_ru, 1, "app").expect("ok").is_none());

    bundle.give_back(session);
    bundle.clean();
}

/// A capital in the middle of a sentence is a name, and what was typed before it is forgotten at a click and after a long
/// pause: the field read for the word says then where its sentence began. A town was taken for a misspelt word (`Тосно`
/// became `Точно`).
#[test]
fn a_name_in_the_middle_of_a_sentence_stays_after_a_click_and_a_pause() {
    let mut bundle = Bundle::load(None);
    let nothing: fn(&mut Session) = |_| {};
    let click: fn(&mut Session) = |session| session.tap_named("Pointer");
    let pause: fn(&mut Session) = |session| session.idle(60.0);
    let line: fn(&mut Session) = |session| {
        session.backend.insert_at_caret("\n");
        session.tap_named("Pointer");
    };
    for (before, meanwhile, typed, expected) in [
        ("сейчас в городе ", nothing, "Тосно ", "он сейчас в городе Тосно "),
        ("сейчас в городе ", click, "Тосно ", "он сейчас в городе Тосно "),
        ("сейчас в городе ", pause, "Тосно ", "он сейчас в городе Тосно "),
        // A slip at the start of a sentence and of a line is corrected as before.
        ("уже дома. ", nothing, "Мржно ", "он уже дома. Можно "),
        ("уже дома. ", click, "Мржно ", "он уже дома. Можно "),
        ("уже дома", line, "Мржно ", "он уже дома\nМожно "),
    ] {
        let mut session = russian(&mut bundle);
        for character in before.chars() {
            press_as_laid_out(&mut session, character);
        }
        session.idle(1.0);
        meanwhile(&mut session);
        session.idle(0.5);
        type_text(&mut session, typed);
        session.idle(1.0);
        assert_eq!(shown(&session), expected);
        bundle.give_back(session);
    }
    bundle.clean();
}

/// Right words the lists of written text never saw: the forms of the Hunspell dictionary are in the table of known words
/// (`ks-train typo-frequency`). «Посечены» became «помечены».
#[test]
fn a_right_word_no_list_counts_stays_as_typed() {
    let mut bundle = Bundle::load(None);
    for (typed, expected) in [
        ("деревья посечены осколками ", "он деревья посечены осколками "),
        ("корпус посечен осколками ", "он корпус посечен осколками "),
        // The slip next to it is corrected as before.
        ("деревья помечкны краской ", "он деревья помечены краской "),
    ] {
        let mut session = russian(&mut bundle);
        type_text(&mut session, typed);
        session.idle(1.0);
        assert_eq!(shown(&session), expected);
        bundle.give_back(session);
    }
    bundle.clean();
}

/// A letter left out is put back: `е`, which may be put back as `ё` too and so stood against itself; and a letter of a word
/// whose slip the subtitles and forums hold beside it, so often is it made.
#[test]
fn a_letter_left_out_is_put_back() {
    let mut bundle = Bundle::load(None);
    for (typed, expected) in [
        ("дйствительно устал ", "он действительно устал "),
        ("скоро дойдт ", "он скоро дойдет "),
        ("сегдня занят ", "он сегодня занят "),
        ("вобще не знает ", "он вообще не знает "),
        ("читал програму ", "он читал программу "),
        // Words the language model names itself, the commonest of all.
        ("очнь устал ", "он очень устал "),
        ("ему нужо спать ", "он ему нужно спать "),
    ] {
        let mut session = russian(&mut bundle);
        type_text(&mut session, typed);
        session.idle(1.0);
        assert_eq!(shown(&session), expected);
        bundle.give_back(session);
    }
    bundle.clean();
}

/// What stands beside a frequent word and is no slip of it: a rare form, a name, a word of its own the lists hardly count,
/// and two words typed together, of which a correction would lose the first.
#[test]
fn a_word_of_its_own_beside_a_frequent_one_stays_as_typed() {
    let mut bundle = Bundle::load(None);
    for typed in ["решение кабмина ", "вошёл в состав причта ", "читал новую темку ", "был вконце очереди ", "ввиде исключения "] {
        let mut session = russian(&mut bundle);
        type_text(&mut session, typed);
        session.idle(1.0);
        assert_eq!(shown(&session), format!("он {typed}"));
        bundle.give_back(session);
    }
    bundle.clean();
}

/// The letter left out may be one no one has pressed since the program started: its key is the one the keyboard has for it.
#[test]
fn a_letter_left_out_that_was_not_pressed_yet_is_put_back_too() {
    let mut bundle = Bundle::load(None);
    let mut session = bundle.session("app", 1, Vec::new());
    session.core.settings.set("detection.correct_typos", true.into(), false).expect("in memory");
    type_text(&mut session, "првым ");
    session.idle(1.0);
    assert_eq!(shown(&session), "первым ");
    bundle.give_back(session);
    // A keyboard with no key for it leaves the word as typed.
    let mut session = bundle.session("app", 1, Vec::new());
    session.core.settings.set("detection.correct_typos", true.into(), false).expect("in memory");
    session.backend.set_untyped_letter(Some('е'));
    type_text(&mut session, "првым ");
    session.idle(1.0);
    assert_eq!(shown(&session), "првым ");
    bundle.give_back(session);
    bundle.clean();
}
