//! The first word typed after the caret was moved with the keyboard in a field that cannot be read. A word of up to five
//! letters is not decided alone, for what stands around it is not known; it waits for the word after it, which shows the
//! layout the person is typing in, and goes with that word when the model converts the pair: End after a fix earlier in
//! the line, then `b ghjdthm`, is `и проверь`. With no word after it, beside a word that stays, or after another caret move
//! it stays as typed, unless no text writes its keys (`gj` is `по`). A longer word is decided by itself.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_LAYOUT_BACK, DETECTION_CONTEXT_POLICY, DETECTION_CONTEXT_READ_FIELD, DETECTION_HOLD_AFTER_CARET_MOVE, DIAGNOSTICS_TECHNICAL_LOGGING};
use ks_replay::harness::{Bundle, KEYS, PAUSE_KEYCODE, Session};

const RUSSIAN: i32 = 1;

/// One step of a scene.
enum Step {
    /// The keys that type this text in the US layout, pressed in whatever layout is on.
    Keys(&'static str),
    /// Arrow keys to the left, then End: the caret is back at the end of the line, where the engine cannot see it.
    LeftThenEnd,
    /// No key for this many seconds.
    Idle(f64),
    /// Enter, held back until the word before it is decided and then delivered: the field is empty after it.
    Enter,
    /// The layout picked by hand.
    Pick(i32),
    /// One key that moves the caret, by its name; the field's caret is put back at the end of the line.
    Tap(&'static str),
    /// One key that moves the caret with Shift held (selection).
    ShiftTap(&'static str),
    /// A mouse click (leaving the caret at the end of the line).
    Click,
    /// The conversion hotkey.
    Pause,
    /// Another window comes to the front, its field empty.
    Window,
}
use Step::{Click, Enter, Idle, Keys, LeftThenEnd, Pause, Pick, ShiftTap, Tap, Window};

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

fn play(session: &mut Session, steps: &[Step]) {
    for step in steps {
        match step {
            Keys(text) => {
                for character in text.chars() {
                    press(session, character);
                    session.idle(if character == ' ' { 0.3 } else { 0.1 });
                }
            }
            LeftThenEnd => {
                session.tap_named("Left");
                session.tap_named("Left");
                session.tap_named("End");
                // The replay's field moves its caret for Left only.
                session.backend.set_caret(session.backend.text().len());
                session.idle(0.2);
            }
            Idle(seconds) => session.idle(*seconds),
            Enter => {
                let group = session.backend.group();
                let enter = KeyEvent { pressed: true, deferred: true, key_name: "Return".to_owned(), characters: vec![String::new(), String::new()], group, ..KeyEvent::default() };
                session.backend.watch_enter(enter.clone());
                session.handle(enter.clone());
                session.idle(0.2);
                session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
                session.backend.stop_watching_enter();
                session.idle(0.2);
            }
            Pick(group) => session.select_layout(*group),
            Tap(name) => {
                session.tap_named(name);
                session.backend.set_caret(session.backend.text().len());
                session.idle(0.2);
            }
            ShiftTap(name) => {
                let group = session.backend.group();
                session.tap(KeyEvent {
                    pressed: true,
                    key_name: (*name).to_owned(),
                    characters: vec![String::new(), String::new()],
                    group,
                    state: SHIFT_MASK,
                    ..KeyEvent::default()
                });
                session.idle(0.2);
            }
            Click => {
                session.tap_named("Pointer");
                session.idle(0.2);
            }
            Window => {
                session.backend.focus(2, "another remote desktop");
                session.backend.set_text(Vec::new());
                session.backend.set_caret(0);
                session.idle(1.0);
            }
            Pause => {
                let group = session.backend.group();
                session.tap(KeyEvent { pressed: true, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), characters: vec![String::new(), String::new()], group, ..KeyEvent::default() });
            }
        }
    }
    session.idle(3.0);
}

/// A session where the English layout the program turned on for a word stays on after it, as it does after a word such as `visual` and
/// with the setting that gives the Russian one back turned off.
fn left_on(bundle: &mut Bundle, application: &str, group: i32) -> Session {
    let session = bundle.session(application, group, Vec::new());
    session.core.settings.write(DETECTION_LAYOUT_BACK, false, false).expect("in memory");
    session
}

/// What stands in a field the engine cannot read after the steps, begun empty in the Russian layout.
fn shown_in(bundle: &mut Bundle, prepare: impl Fn(&mut Session), steps: &[Step]) -> String {
    let mut session = left_on(bundle, "remote desktop", RUSSIAN);
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
    prepare(&mut session);
    play(&mut session, steps);
    let shown = session.backend.text().iter().collect();
    bundle.give_back(session);
    shown
}

fn shown(bundle: &mut Bundle, steps: &[Step]) -> String {
    shown_in(bundle, |_| {}, steps)
}

/// `мы взяли redis `, the term typed in the Russian layout and converted, which leaves the English layout on; then the
/// caret moved back into the line and to its end again.
const TERM_THEN_CARET: [Step; 2] = [Keys("vs dpzkb redis "), LeftThenEnd];

fn after_the_caret_move(bundle: &mut Bundle, steps: Vec<Step>) -> String {
    let all: Vec<Step> = TERM_THEN_CARET.into_iter().chain(steps).collect();
    shown(bundle, &all)
}

#[test]
fn the_first_word_after_a_caret_move_goes_with_the_converted_word_after_it() {
    let mut bundle = Bundle::load(None);
    // The term itself, to see what the scenes begin with.
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis ")]), "мы взяли redis ");
    for (typed, ends) in [
        // A Russian word of one letter, the word after it converted while it was typed or at its space.
        ("b ghjdthm ", "и проверь "),
        ("d ghjtrnt ", "в проекте "),
        ("z gjnjv ", "я потом "),
        // A short word after it, which only the pair shows to be Russian.
        ("d vs ", "в мы "),
        ("b c ybv ", "и с ним "),
        ("z yt pyf. ", "я не знаю "),
        // A longer first word.
        ("gjnjv ghjdthm ", "потом проверь "),
        // A sign split off the end of the word after it.
        ("b ghjdthm/ ", "и проверь. "),
        // A sign at the end of the first word that the Russian layout types on the same key.
        ("nfr/ ghbdtn ", "так. привет "),
    ] {
        assert_eq!(after_the_caret_move(&mut bundle, vec![Keys(typed)]), format!("мы взяли redis {ends}"), "{typed}");
    }
    // A stop for thought after the letter, and one in the middle of the word after it.
    assert_eq!(after_the_caret_move(&mut bundle, vec![Keys("b "), Idle(6.0), Keys("ghjdthm ")]), "мы взяли redis и проверь ");
    assert_eq!(after_the_caret_move(&mut bundle, vec![Keys("b ghj"), Idle(1.5), Keys("dthm ")]), "мы взяли redis и проверь ");
    // The Russian layout picked by hand for the word after it: the letter was typed before the person noticed.
    assert_eq!(after_the_caret_move(&mut bundle, vec![Keys("b "), Pick(RUSSIAN), Keys("ghjdthm ")]), "мы взяли redis и проверь ");
    bundle.clean();
}

#[test]
fn what_is_typed_right_after_a_caret_move_stays_as_typed() {
    let mut bundle = Bundle::load(None);
    for (typed, ends) in [
        // English after the term, a letter among it.
        ("option b is ", "option b is "),
        ("the next one ", "the next one "),
        // A term typed right before Russian words typed in the English layout: only they convert.
        ("nginx ghjdthm ", "nginx проверь "),
        // The letter before a word that stays: nothing shows it was meant Russian.
        ("b nginx ghjdthm ", "b nginx проверь "),
        // A dash is no word of either layout.
        ("- ghjdthm ", "- проверь "),
        // English that ends its sentence before Russian words typed in the English layout.
        ("ok. ghbdtn ", "ok. привет "),
        // A token that does not wait, as things stand: one whose sign the boundary model splits off as typed. It stays, and the word
        // after it converts alone.
        ("gjrf? vbh ", "gjrf? мир "),
    ] {
        assert_eq!(after_the_caret_move(&mut bundle, vec![Keys(typed)]), format!("мы взяли redis {ends}"), "{typed}");
    }
    // A word that ends with the key of `ё` is one, and converts with the next.
    assert_eq!(after_the_caret_move(&mut bundle, vec![Keys("dc` ghbdtn ")]), "мы взяли redis всё привет ");
    // No word after it: no pause decides the letter.
    assert_eq!(after_the_caret_move(&mut bundle, vec![Keys("b "), Idle(8.0)]), "мы взяли redis b ");
    // The caret moved once more: the word after it is the first after a move itself.
    assert_eq!(after_the_caret_move(&mut bundle, vec![Keys("b "), LeftThenEnd, Keys("gjckt ")]), "мы взяли redis b gjckt ");
    // Enter ends the letter's line: the word of the next line is decided on its own.
    assert_eq!(after_the_caret_move(&mut bundle, vec![Keys("b"), Enter, Keys("ghjdthm ")]), "проверь ");
    // Russian typed right after the move, in the layout picked for it.
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb "), LeftThenEnd, Keys("b gjnjv ")]), "мы взяли и потом ");
    bundle.clean();
}

/// Keys no text writes that are a common Russian word were meant as that word wherever the caret stands, and need no next word to show it:
/// `go` stays as typed and says nothing, and `gj` before it, typed into a field just emptied with Ctrl+A and Delete, stayed with it. Keys
/// some text writes (`b`, `dj`, `yt`, `pf`) and capitals still stay beside a word that stays.
#[test]
fn keys_no_text_writes_convert_after_a_caret_move_before_a_word_that_stays() {
    let mut bundle = Bundle::load(None);
    for (typed, ends) in [
        ("gj go ", "по go "),
        ("rfr go ", "как go "),
        ("ghj docker ", "про docker "),
        ("gjrf nginx ", "пока nginx "),
        ("b go ", "b go "),
        ("dj go ", "dj go "),
        ("yt go ", "yt go "),
        ("pf go ", "pf go "),
        ("GJ go ", "GJ go "),
    ] {
        assert_eq!(after_the_caret_move(&mut bundle, vec![Keys(typed)]), format!("мы взяли redis {ends}"), "{typed}");
    }
    // The words after the pair go on as they would.
    assert_eq!(after_the_caret_move(&mut bundle, vec![Keys("gj go ghjdthm ")]), "мы взяли redis по go проверь ");
    bundle.clean();
}

/// A caret moved in one window says nothing of the field of the next: the first word typed there is decided as it is with
/// no such move before. Carried over, the move held a word of up to five letters, and a search box gets no other word.
#[test]
fn a_caret_moved_in_one_window_holds_no_word_of_the_next() {
    let mut bundle = Bundle::load(None);
    let mut held = Vec::new();
    for word in ["drive ", "file ", "open ", "news ", "chat ", "skype "] {
        let plain = shown(&mut bundle, &[Keys("vs "), Window, Keys(word)]);
        for (name, moved) in [("Left and End", LeftThenEnd), ("Escape", Tap("Escape")), ("Down", Tap("Down"))] {
            let after = shown(&mut bundle, &[Keys("vs "), moved, Window, Keys(word)]);
            println!("{word:?} after {name}: {after:?}, with no key before: {plain:?}");
            if after != plain {
                held.push(format!("{word:?} after {name}: {after:?}, not {plain:?}"));
            }
        }
    }
    bundle.clean();
    assert!(held.is_empty(), "{}", held.join("\n"));
}

/// What the rule was before the word came to wait, and still is: every key that moves the caret holds the word after
/// it, the setting turns the rule off, a field that can be read needs no rule, and the hotkey converts the held word.
/// The recorded traces of the previous engine checked these; they stopped at the wait the word now starts.
#[test]
fn every_caret_key_holds_the_word_after_it_and_the_rule_has_its_ways_out() {
    let mut bundle = Bundle::load(None);
    for key in ["Left", "Up", "Down", "Home", "End", "Page_Up", "Page_Down"] {
        // `пока` typed in the English layout with no word after it: it is left alone.
        // (`Right` at the end of `мы взяли redis ` has no characters left after the caret; checked below.)
        assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap(key), Keys("gjrf ")]), "мы взяли redis gjrf ", "{key}");
    }
    // Only the first word after the move is held: the second is decided as any word, and takes the first along.
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Up"), Keys("gjrf vbh ")]), "мы взяли redis пока мир ");
    // The hotkey converts the held word by hand.
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Left"), Keys("gjrf "), Pause]), "мы взяли redis пока ");
    // The rule turned off: the word is decided at its space, as at the start of a field.
    let off = |session: &mut Session| session.core.settings.write(DETECTION_HOLD_AFTER_CARET_MOVE, false, false).expect("in memory");
    assert_eq!(shown_in(&mut bundle, off, &[Keys("vs dpzkb redis "), Tap("Left"), Keys("gjrf ")]), "мы взяли redis пока ");
    // A field that can be read answers what stands before the caret: the word is decided at its space.
    let readable = |session: &mut Session| session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    assert_eq!(shown_in(&mut bundle, readable, &[Keys("vs dpzkb redis "), Tap("End"), Keys("gjrf ")]), "мы взяли redis пока ");
    // Reading is on and there is no reader to ask: the rule holds the word.
    let no_reader = |session: &mut Session| {
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
        session.core.context_policy.reader = None;
    };
    assert_eq!(shown_in(&mut bundle, no_reader, &[Keys("vs dpzkb redis "), Tap("End"), Keys("gjrf ")]), "мы взяли redis gjrf ");
    // In a chat program a quotation mark before the word may open a mention: such a word does not wait.
    let mut session = left_on(&mut bundle, "telegram-desktop", RUSSIAN);
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
    play(&mut session, &[Keys("vs dpzkb "), Tap("End"), Keys("@gjrf ")]);
    assert!(session.core.context_waiting.is_none());
    assert_eq!(session.backend.text().iter().collect::<String>(), "мы взяли \"пока ");
    bundle.give_back(session);
    bundle.clean();
}

/// A word of six letters or more shows its layout by itself: it is decided as any other, while it is typed or at its
/// space. It waited for its next word as a short one does, and stayed as typed when none came. A word of five letters
/// still waits, and so does the end of a word typed after the caret was put back into it.
#[test]
fn a_long_word_after_a_caret_move_is_decided_by_itself() {
    let mut bundle = Bundle::load(None);
    for key in ["Left", "Up", "Home", "End", "Page_Down"] {
        assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap(key), Keys("ghbdtn ")]), "мы взяли redis привет ", "{key}");
    }
    for (typed, ends) in [("gfhfkktkmyj ", "параллельно "), ("nginx ", "nginx "), ("compose ", "compose "), ("ckjdj ", "ckjdj ")] {
        assert_eq!(after_the_caret_move(&mut bundle, vec![Keys(typed)]), format!("мы взяли redis {ends}"), "{typed}");
    }
    // Russian ends of words typed in the Russian layout: `егут` read alone was taken for `tuen`.
    for (keys, typed) in [("tuen ", "егут "), ("byens ", "инуты "), ("bdftncz ", "ивается ")] {
        assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb "), LeftThenEnd, Keys(keys)]), format!("мы взяли {typed}"), "{keys}");
    }
    bundle.clean();
}

/// A word that waits for its next word stops waiting when the caret moves, a key erases or its time runs out, and the word
/// typed after that goes without it.
#[test]
fn a_caret_move_an_erasure_and_time_end_a_wait() {
    let mut bundle = Bundle::load(None);
    for (name, ends) in [("caret", Tap("Left")), ("erasure", Tap("BackSpace"))] {
        let mut session = left_on(&mut bundle, "remote desktop", 0);
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
        // A letter after an English word may be the Russian `и`: only the word after it can tell, so it waits.
        for character in "nginx b ".chars() {
            press(&mut session, character);
        }
        assert!(session.core.context_waiting.is_some(), "{name}: the word waits");
        play(&mut session, &[ends]);
        assert!(session.core.context_waiting.is_none(), "{name}: the wait is over");
        bundle.give_back(session);
    }
    // In time the letter is waited for, the word after it takes it along; two minutes later it goes alone.
    let english = |session: &mut Session| session.backend.set_group(0);
    assert_eq!(shown_in(&mut bundle, english, &[Keys("nginx b "), Idle(10.0), Keys("ghjdthm ")]), "nginx и проверь ");
    assert_eq!(shown_in(&mut bundle, english, &[Keys("nginx b "), Idle(120.0), Keys("ghjdthm ")]), "nginx b проверь ");
    bundle.clean();
}

#[test]
fn the_wait_after_a_caret_move_is_the_context_models_to_settle() {
    let mut bundle = Bundle::load(None);
    // With the context model only watching, no word waits for its neighbour: the letter stays, the word after it converts.
    let watching = |session: &mut Session| session.core.settings.write(DETECTION_CONTEXT_POLICY, "shadow".to_owned(), false).expect("in memory");
    let all: Vec<Step> = TERM_THEN_CARET.into_iter().chain([Keys("b ghjdthm ")]).collect();
    assert_eq!(shown_in(&mut bundle, watching, &all), "мы взяли redis b проверь ");
    // The log says why the letter waits.
    let logging = |session: &mut Session| session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    assert_eq!(shown_in(&mut bundle, logging, &all), "мы взяли redis и проверь ");
    bundle.clean();
}

/// Pressing `Right` until no tracked characters remain after the caret lets the next word convert in an unreadable
/// field, once a space separates it from the text before the caret (either already at the end before the move or typed
/// after returning to the end). Stopping short of the end, going past it, attaching directly to a word without a space,
/// erasing the trailing space, selecting with `Shift+Right`, or jumping with `Up` still holds the next word.
#[test]
fn moving_right_to_the_end_lets_the_next_word_convert() {
    let mut bundle = Bundle::load(None);
    // Left N times then Right N times returns to the trailing space at the end: the next word converts, and an early
    // switch runs on it.
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Left"), Tap("Left"), Tap("Right"), Tap("Right"), Keys("gjrf ")]),
        "мы взяли redis пока ",
    );
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Left"), Tap("Right"), Keys("ghbd")]), "мы взяли redis прив");
    // Right past the counted end may go into text nobody counted (a shell takes its suggestion so): the next word is
    // held, as after any move, until a space typed there opens a fresh one.
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Right"), Keys("gjrf ")]), "мы взяли redis gjrf ");
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Left"), Tap("Left"), Tap("Right"), Tap("Right"), Tap("Right"), Keys("gjrf ")]),
        "мы взяли redis gjrf ",
    );
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Right"), Keys(" gjrf ")]), "мы взяли redis  пока ");
    // Held Enter converts the single word typed after returning to the end.
    let mut session = left_on(&mut bundle, "remote desktop", RUSSIAN);
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
    play(&mut session, &[Keys("vs dpzkb redis "), Tap("Left"), Tap("Right"), Keys("gjrf")]);
    let enter = KeyEvent {
        pressed: true,
        deferred: true,
        key_name: "Return".to_owned(),
        characters: vec![String::new(), String::new()],
        group: session.backend.group(),
        ..KeyEvent::default()
    };
    session.backend.watch_enter(enter.clone());
    session.handle(enter.clone());
    session.idle(0.2);
    session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
    assert_eq!(session.backend.stop_watching_enter().as_deref(), Some("мы взяли redis пока"));
    bundle.give_back(session);

    // Stopping short of the end (1 character still left after the caret) keeps the word held.
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Left"), Tap("Left"), Tap("Right"), Keys("gjrf ")]),
        "мы взяли redis gjrf ",
    );
    // Without a trailing space, returning to the end and typing a space first converts the next word; typing straight
    // onto the previous word holds it.
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis"), Tap("Left"), Keys("x"), Tap("BackSpace"), Tap("Right"), Tap("Right"), Keys(" gjrf ")]),
        "мы взяли redis пока ",
    );
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis"), Tap("Left"), Tap("Right"), Keys("gjrf ")]),
        "мы взяли redisgjrf ",
    );
    // BackSpace at the end drops knowledge of the trailing space until a new space is typed.
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("BackSpace"), Tap("Right"), Keys("gjrf ")]),
        "мы взяли redisgjrf ",
    );
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("BackSpace"), Tap("Right"), Keys(" gjrf ")]),
        "мы взяли redis пока ",
    );
    // Delete erasing the trailing space drops `end_is_space`; Delete erasing an earlier char keeps it.
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Left"), Tap("Delete"), Tap("Right"), Keys("gjrf ")]),
        "мы взяли redis gjrf ",
    );
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Left"), Tap("Delete"), Tap("Right"), Keys(" gjrf ")]),
        "мы взяли redis  пока ",
    );
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Left"), Tap("Left"), Tap("Delete"), Tap("Right"), Keys("gjrf ")]),
        "мы взяли redis пока ",
    );
    // Shift+Right (selection) and an untracked jump (`Up`) forget the right-hand count, holding the word after `Right`.
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), ShiftTap("Right"), Keys("gjrf ")]), "мы взяли redis gjrf ");
    assert_eq!(
        shown(&mut bundle, &[Keys("vs dpzkb redis "), Tap("Up"), Tap("Left"), Tap("Delete"), Tap("Right"), Keys("gjrf ")]),
        "мы взяли redis gjrf ",
    );
    // After a click, Right alone holds a word typed with no space, while a space at the end opens a fresh word.
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), Click, Tap("Right"), Keys("gjrf ")]), "мы взяли redis gjrf ");
    assert_eq!(shown(&mut bundle, &[Keys("vs dpzkb redis "), Click, Tap("Right"), Keys(" gjrf ")]), "мы взяли redis  пока ");
    bundle.clean();
}

/// A second space after the word that waits stands between the word and the caret. Its correction erases the word and
/// one space: made at Enter, it erased the second space and the last letter of the word and left the first one,
/// `мы взяли redis gпока `. The word stays as typed, as it does beside a next word after that space. Four letters: a word
/// of six is decided by itself (`CARET_MOVED_WORD_LETTERS`).
#[test]
fn a_second_space_after_the_waiting_word_keeps_the_word_whole() {
    let mut bundle = Bundle::load(None);
    for spaces in [" ", "  ", "   "] {
        let mut session = left_on(&mut bundle, "remote desktop", RUSSIAN);
        session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
        play(&mut session, &TERM_THEN_CARET);
        for character in format!("gjrf{spaces}").chars() {
            press(&mut session, character);
            session.idle(0.1);
        }
        assert!(session.core.context_waiting.is_some(), "{spaces:?}: the word waits");
        let enter = KeyEvent {
            pressed: true,
            deferred: true,
            key_name: "Return".to_owned(),
            characters: vec![String::new(), String::new()],
            group: session.backend.group(),
            ..KeyEvent::default()
        };
        session.backend.watch_enter(enter.clone());
        session.handle(enter.clone());
        session.idle(0.2);
        session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
        let word = if spaces.len() == 1 { "пока" } else { "gjrf" };
        assert_eq!(session.backend.stop_watching_enter(), Some(format!("мы взяли redis {word}{spaces}")), "{spaces:?}");
        bundle.give_back(session);
    }
    bundle.clean();
}
