//! A word whose field, read at its space, held another text: it stays as typed, for nothing is erased that is not seen,
//! and is asked again once a read shows it: at a pause, at Enter, and beside the next word. An empty chat box of an
//! editor was read as the conversation above it, and the first word typed into it, `d` for `в`, stayed for good.
//!
//! And a lone letter that opens a message, converted by the rule of the message's start, stays converted before an
//! English word: `в claude`, `и opus`.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use ks_backend::constants::SHIFT_MASK;
use ks_backend::{FieldContext, FieldReader, KeyEvent};
use ks_config::constants::{DETECTION_CONTEXT_POLICY, DETECTION_CONTEXT_READ_FIELD, DIAGNOSTICS_TECHNICAL_LOGGING};
use ks_config::logsetup::file_handler;
use ks_replay::harness::{Bundle, CaretReader, KEYS, Session};

/// What the reader of a scene gives.
#[derive(Clone, Copy)]
enum Read {
    /// The field itself.
    Right = 0,
    /// The text around the field, under another field's name.
    Elsewhere = 1,
    /// Nothing: a field that cannot be read.
    Nothing = 2,
    /// The field itself, now a password field.
    Password = 3,
    /// The field itself, its caret given four characters before where it stands.
    CaretShort = 4,
}

struct MisreadField {
    inner: CaretReader,
    gives: Arc<AtomicU8>,
}

impl FieldReader for MisreadField {
    fn read(&self, application: &str, window: i64) -> Option<FieldContext> {
        let mut field = self.inner.read(application, window)?;
        let gives = self.gives.load(Ordering::Relaxed);
        if gives == Elsewhere as u8 {
            "2".clone_into(&mut field.field_id);
            "Проверь список и напиши, что осталось сделать. ".clone_into(&mut field.before);
            "\nОтвет модели появится здесь.".clone_into(&mut field.after);
        }
        if gives == CaretShort as u8 {
            let late = field.before.split_off(field.before.len().saturating_sub(4));
            field.after.insert_str(0, &late);
        }
        field.sensitive = gives == Password as u8;
        (gives != Nothing as u8).then_some(field)
    }

    fn status(&self) -> String {
        self.inner.status()
    }
}

/// One step of a scene.
enum Step {
    /// The keys that type this text in the US layout, pressed in whatever layout is on.
    Keys(&'static str),
    /// No key for this many seconds, the timers of the engine run once after them.
    Idle(f64),
    /// What the reader gives from now on.
    Gives(Read),
    /// A mouse click that leaves the caret at the end of the line.
    Click,
    /// Text of the window's own, put at the end of the line, and the caret after it.
    Appears(&'static str),
    /// Enter, held back until the word before it is decided and then delivered: the field is empty after it.
    Enter,
    /// A key by its name.
    Tap(&'static str),
}
use Read::{CaretShort, Elsewhere, Nothing, Password, Right};
use Step::{Appears, Click, Enter, Gives, Idle, Keys, Tap};

fn press(session: &mut Session, english: char) {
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

fn play(session: &mut Session, gives: &AtomicU8, steps: &[Step]) {
    for step in steps {
        match step {
            Keys(text) => {
                for character in text.chars() {
                    press(session, character);
                    session.idle(if character == ' ' { 0.3 } else { 0.1 });
                }
            }
            Idle(seconds) => session.idle(*seconds),
            Gives(read) => gives.store(*read as u8, Ordering::Relaxed),
            Click => {
                session.tap_named("Pointer");
                session.idle(0.2);
            }
            Appears(text) => {
                for character in text.chars() {
                    session.backend.type_key(&KeyEvent { pressed: true, character: character.to_string(), characters: vec![character.to_string(); 2], ..KeyEvent::default() });
                }
            }
            Enter => {
                let group = session.backend.group();
                let enter = KeyEvent { pressed: true, deferred: true, key_name: "Return".to_owned(), characters: vec![String::new(), String::new()], group, ..KeyEvent::default() };
                session.backend.watch_enter(enter.clone());
                session.handle(enter.clone());
                session.idle(0.2);
                session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
                session.idle(0.2);
            }
            Tap(name) => session.tap_named(name),
        }
    }
}

/// What stands in the field after the steps, begun empty in the US layout, with this context policy and this log.
fn shown_with(bundle: &mut Bundle, policy: &str, log: bool, steps: &[Step]) -> String {
    let mut session = bundle.session("Code", 0, Vec::new());
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.core.settings.write(DETECTION_CONTEXT_POLICY, policy.to_owned(), false).expect("in memory");
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, log, false).expect("in memory");
    let gives = Arc::new(AtomicU8::new(Right as u8));
    let inner = CaretReader { backend: session.backend.clone() };
    session.core.context_policy.reader = Some(Arc::new(MisreadField { inner, gives: gives.clone() }));
    play(&mut session, &gives, steps);
    let shown = session.backend.stop_watching_enter().unwrap_or_else(|| session.backend.text().iter().collect());
    bundle.give_back(session);
    shown
}

fn shown(bundle: &mut Bundle, steps: &[Step]) -> String {
    shown_with(bundle, "assist", false, steps)
}

/// Each scene's steps and the text they leave.
fn assert_scenes(scenes: Vec<(Vec<Step>, &str)>) {
    let mut bundle = Bundle::load(None);
    let wrong: Vec<String> = scenes
        .into_iter()
        .enumerate()
        .filter_map(|(number, (steps, meant))| {
            let shown = shown(&mut bundle, &steps);
            (shown != meant).then(|| format!("scene {number}: {shown:?}, not {meant:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_lone_letter_that_opens_a_message_stays_converted_before_an_english_word() {
    assert_scenes(vec![
        (vec![Keys("d ")], "в "),
        (vec![Keys("d claude ")], "в claude "),
        (vec![Keys("b claude ")], "и claude "),
        (vec![Keys("z claude ")], "я claude "),
        (vec![Keys("d claude code d dnjhjv ghjabkt tcnm xfn ")], "в claude code в втором профиле есть чат "),
        (vec![Keys("d ghjabkt ")], "в профиле "),
        // A longer word that opens the message is the model's, and goes back with the next one.
        (vec![Keys("vs code ")], "vs code "),
    ]);
}

#[test]
fn a_word_whose_field_was_read_wrong_is_asked_once_a_read_shows_it() {
    assert_scenes(vec![
        // At a pause.
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Idle(2.0)], "в "),
        (vec![Gives(Elsewhere), Keys("VFibyf "), Gives(Right), Idle(2.0)], "Машина "),
        // A word the model would have wait for its neighbour is decided by the same pause.
        (vec![Gives(Elsewhere), Keys("jr "), Gives(Right), Idle(2.0), Idle(0.1)], "ок "),
        // Before the next word, kept or converted.
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Keys("claude ")], "в claude "),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Keys("ghjabkt ")], "в профиле "),
        (vec![Gives(Elsewhere), Keys("tot "), Gives(Right), Keys("ghbdtn ")], "еще привет "),
        (vec![Gives(Elsewhere), Keys("ghbdtn "), Gives(Right), Keys("claude ")], "привет claude "),
        // Before a next word converted at a pause, its space not yet typed, and one switched early, at its space.
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Keys("ktc"), Idle(2.0)], "в лес"),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Keys("ghjabkt"), Idle(2.0), Keys(" ")], "в профиле "),
        // Before a word that Enter ends, and at Enter itself.
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Keys("claude"), Enter], "в claude"),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Keys("ghjabkt"), Enter], "в профиле"),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Enter], "в "),
        (vec![Gives(Elsewhere), Keys("jr "), Gives(Right), Enter], "ок "),
        // The field is read wrong at two pauses more.
        (vec![Gives(Elsewhere), Keys("d "), Idle(2.0), Idle(2.0), Gives(Right), Idle(2.0)], "в "),
        // After the pauses are spent the next word still comes with a right read.
        (vec![Gives(Elsewhere), Keys("d "), Idle(2.0), Idle(2.0), Idle(2.0), Idle(2.0), Gives(Right), Idle(2.0)], "d "),
        (vec![Gives(Elsewhere), Keys("d "), Idle(2.0), Idle(2.0), Idle(2.0), Gives(Right), Keys("claude ")], "в claude "),
    ]);
}

#[test]
fn a_lone_letter_read_late_is_decided_as_at_its_space() {
    let mut bundle = Bundle::load(None);
    // Some the model converts, some the rule of the message's start: each is the Russian word of its key, and stays so before
    // an English word.
    for (keys, letter) in [("d ", "в "), ("c ", "с "), ("r ", "к "), ("e ", "у "), ("j ", "о "), ("f ", "а "), ("z ", "я "), ("b ", "и ")] {
        assert_eq!(shown(&mut bundle, &[Keys(keys), Idle(2.0)]), letter, "read at its space");
        assert_eq!(shown(&mut bundle, &[Gives(Elsewhere), Keys(keys), Gives(Right), Idle(2.0)]), letter, "read at a pause");
    }
}

#[test]
fn a_word_read_late_stays_where_a_right_read_at_its_space_leaves_it() {
    assert_scenes(vec![
        (vec![Gives(Elsewhere), Keys("hello "), Gives(Right), Idle(2.0)], "hello "),
        (vec![Gives(Elsewhere), Keys("hello "), Gives(Right), Enter], "hello "),
        (vec![Gives(Elsewhere), Keys("hello "), Gives(Right), Keys("claude ")], "hello claude "),
        (vec![Gives(Elsewhere), Keys("hello "), Gives(Right), Keys("ghbdtn ")], "hello привет "),
        (vec![Gives(Elsewhere), Keys("vs "), Gives(Right), Keys("code ")], "vs code "),
        // Converted at the pause, and back with the next word.
        (vec![Gives(Elsewhere), Keys("vs "), Gives(Right), Idle(2.0), Keys("code ")], "vs code "),
        // No layout types these keys otherwise, and before a comma the word is no word of its own.
        (vec![Gives(Elsewhere), Keys("2 "), Gives(Right), Idle(2.0), Keys("claude ")], "2 claude "),
        (vec![Gives(Elsewhere), Keys("d, "), Gives(Right), Idle(2.0)], "d, "),
        // The letter erased, or its space.
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Tap("BackSpace"), Tap("BackSpace"), Keys("claude ")], "claude "),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Right), Tap("BackSpace"), Idle(2.0)], "d"),
    ]);
}

#[test]
fn nothing_is_corrected_while_no_read_shows_the_word() {
    assert_scenes(vec![
        (vec![Gives(Elsewhere), Keys("d "), Idle(2.0)], "d "),
        (vec![Gives(Elsewhere), Keys("d "), Enter], "d "),
        (vec![Gives(Elsewhere), Keys("d claude ")], "d claude "),
        // A field that is a password field now, and one that cannot be read: the word is not seen.
        (vec![Gives(Elsewhere), Keys("d "), Gives(Password), Idle(2.0)], "d "),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Password), Enter], "d "),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Nothing), Idle(2.0)], "d "),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Nothing), Enter], "d "),
        // Before the next word the keys are known to follow the word, as they are in a field that is never read.
        (vec![Gives(Nothing), Keys("d claude ")], "в claude "),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Nothing), Keys("claude ")], "в claude "),
        (vec![Gives(Elsewhere), Keys("d "), Gives(Nothing), Keys("ghjabkt ")], "в профиле "),
    ]);
}

#[test]
fn a_click_between_the_words_leaves_the_word_to_the_read_of_the_next_one() {
    assert_scenes(vec![
        (vec![Gives(Elsewhere), Keys("d "), Click, Gives(Right), Keys("claude code ")], "в claude code "),
        (vec![Gives(Elsewhere), Keys("d "), Click, Gives(Right), Keys("ghjabkt ")], "в профиле "),
        (vec![Gives(Elsewhere), Keys("d "), Click, Gives(Right), Keys("ktc"), Idle(2.0)], "в лес"),
        // Text stands between the two, or before the letter: another word, and the one typed is not looked for further.
        (vec![Gives(Elsewhere), Keys("d "), Click, Appears("code "), Gives(Right), Keys("ghjabkt ")], "d code профиле "),
        (vec![Gives(Elsewhere), Keys("d "), Click, Appears("cod "), Gives(Right), Keys("ghjabkt ")], "d cod профиле "),
        // The place is known from the field alone.
        (vec![Gives(Elsewhere), Keys("d "), Click, Gives(Nothing), Keys("ghjabkt ")], "d профиле "),
        (vec![Gives(Elsewhere), Keys("d "), Click, Keys("claude ")], "d claude "),
    ]);
}

#[test]
fn an_unread_word_waits_only_where_the_model_decides() {
    let mut bundle = Bundle::load(None);
    let steps = || [Gives(Elsewhere), Keys("d "), Gives(Right), Keys("claude "), Idle(2.0)];
    assert_eq!(shown_with(&mut bundle, "assist", true, &steps()), "в claude ");
    assert_eq!(shown_with(&mut bundle, "shadow", true, &steps()), "d claude ");
    assert_eq!(shown_with(&mut bundle, "off", true, &steps()), "в claude ");
}

#[test]
fn the_log_says_what_the_field_showed_and_that_the_word_waits() {
    let path = std::env::temp_dir().join(format!("ks-unread-words-{}.log", std::process::id()));
    // The lines are written by a thread of their own, which a busy machine runs later than the scene ends.
    let written = || {
        file_handler().expect("the log is on").flush();
        std::fs::read_to_string(&path).expect("the log")
    };
    let mut bundle = Bundle::load(Some(&path));
    let application = "org.unread.Notes";
    let mut typed = |gives: Read, steps: &[Step]| {
        let mut session = bundle.session(application, 0, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        let now_gives = Arc::new(AtomicU8::new(gives as u8));
        let inner = CaretReader { backend: session.backend.clone() };
        session.core.context_policy.reader = Some(Arc::new(MisreadField { inner, gives: now_gives.clone() }));
        play(&mut session, &now_gives, steps);
        bundle.give_back(session);
        // The tests of this file beside this one write to the same log, about another application.
        written().lines().filter(|line| line.contains("field_contradiction") && line.contains(application)).map(|line| line.split_once("TECHNICAL ").expect("an event").1.to_owned()).collect::<Vec<_>>()
    };
    let told = typed(Elsewhere, &[Keys("ghbdtn ")]);
    assert_eq!(told, [
        r#"{"after_characters":29,"application":"org.unread.Notes","before_characters":47,"event":"field_contradiction","field_after":"\nОтвет модели по","field_before":"что осталось сделать. ","schema":1,"trigger":"space","typed":"ghbdtn","typed_characters":6,"typed_end_from_caret":null}"#
    ]);
    // The word stands in the field, and the caret is given three letters short of its end: further off than a caret late
    // by a key or two.
    let told = typed(CaretShort, &[Keys("ghbdtn ")]);
    assert_eq!(told[1..], [
        r#"{"after_characters":4,"application":"org.unread.Notes","before_characters":3,"event":"field_contradiction","field_after":"dtn ","field_before":"ghb","schema":1,"trigger":"space","typed":"ghbdtn","typed_characters":6,"typed_end_from_caret":3}"#
    ]);
    let lines = written();
    assert!(lines.lines().filter(|line| line.contains("context_wait_started") && line.contains("field_not_read")).count() >= 2, "{lines}");
    let _ = std::fs::remove_file(&path);
}

/// Such a word was converted by the engine, whenever its field was read: it stands in the history and is counted.
#[test]
fn a_word_corrected_after_a_late_read_is_a_correction_of_the_engine() {
    let mut bundle = Bundle::load(None);
    for (when, ends) in [("at a pause", vec![Idle(2.0)]), ("at Enter", vec![Enter]), ("before the next word", vec![Keys("claude ")])] {
        let mut session = bundle.session("Code", 0, Vec::new());
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        let gives = Arc::new(AtomicU8::new(Right as u8));
        let inner = CaretReader { backend: session.backend.clone() };
        session.core.context_policy.reader = Some(Arc::new(MisreadField { inner, gives: gives.clone() }));
        session.core.executed = Some(Vec::new());
        play(&mut session, &gives, &[Gives(Elsewhere), Keys("ghbdtn "), Gives(Right)]);
        play(&mut session, &gives, &ends);
        let done = session.core.executed.take().expect("asked for");
        assert!(matches!(done.as_slice(), [plan] if plan.automatic), "{when}: {:?}", done.iter().map(|plan| (&plan.original, plan.automatic)).collect::<Vec<_>>());
        assert_eq!(session.core.shared.correction_count(), 1, "{when}");
        bundle.give_back(session);
    }
}

/// The sign after the next word and a version after it are put right by rules of their own, and the word that waits for a right read is not
/// forgotten for them.
#[test]
fn a_sign_after_the_next_word_leaves_the_unread_one_waiting() {
    assert_scenes(vec![
        (vec![Keys("ghbdtn "), Gives(Elsewhere), Keys("d "), Gives(Right), Keys("claude^ "), Idle(2.0)], "привет в claude: "),
        (vec![Keys("ghbdtn "), Gives(Elsewhere), Keys("d "), Gives(Nothing), Keys("claude^ "), Gives(Right), Idle(2.0)], "привет в claude: "),
        (vec![Keys("ghbdtn docker "), Gives(Elsewhere), Keys("5/8 "), Gives(Right), Keys("nen "), Idle(2.0)], "привет docker 5.8 тут "),
    ]);
}
