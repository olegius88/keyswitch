//! `ё` put in a word that is written with it alone (`detection.restore_yo`): off by default, on the terms of a typo
//! correction, and taken back as one.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::{DETECTION_CORRECT_TYPOS, DETECTION_LEARNING, DETECTION_RESTORE_YO, DIAGNOSTICS_TECHNICAL_LOGGING, EXCLUSIONS_WORDS};
use ks_config::learning::{LearnedRule, RuleAction};
use ks_config::logsetup::file_handler;
use ks_engine::constants::{TYPO_PLAN_MODE, YO_PLAN_MODE};
use ks_engine::engine::CorrectionPlan;
use ks_replay::harness::{Bundle, KEYS, PAUSE_KEYCODE, Session};

const ENGLISH: i32 = 0;
const RUSSIAN: i32 = 1;

/// An empty field in the layout `group`, with the setting on.
fn field(bundle: &mut Bundle, group: i32) -> Session {
    let session = bundle.session("app", group, Vec::new());
    session.core.settings.write(DETECTION_RESTORE_YO, true, false).expect("in memory");
    session
}

/// The keys that type `text` in the layout `group`, pressed in whatever layout is on, and a moment to read what they gave.
fn type_keys(session: &mut Session, text: &str, group: i32) {
    let place = |group: i32| usize::try_from(group).expect("a layout of the two");
    for character in text.chars() {
        let key = KEYS.iter().find(|key| key.characters[place(group)] == character).expect("a key of the layout");
        let (on, characters) = (session.backend.group(), key.strings());
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: key.characters[0].to_string(),
            character: characters[place(on)].clone(),
            characters,
            group: on,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        });
    }
    session.idle(1.0);
}

fn shown(session: &Session) -> String {
    session.backend.text().iter().collect()
}

/// The modes of the corrections made.
fn modes(session: &Session) -> Vec<&'static str> {
    session.core.executed.iter().flatten().map(|plan| plan.mode).collect()
}

#[test]
fn a_word_written_with_yo_alone_gets_it_in_whatever_layout_it_is_typed() {
    let mut bundle = Bundle::load(None);
    for (group, typed, text, made) in [
        (RUSSIAN, "еще ", "ещё ", vec![YO_PLAN_MODE]),
        (RUSSIAN, "(еще) трехколесный, ", "(ещё) трёхколёсный, ", vec![YO_PLAN_MODE; 2]),
        (ENGLISH, "tot ", "ещё ", vec![YO_PLAN_MODE]),
        (ENGLISH, "jy tot nen ", "он ещё тут ", vec!["boundary", YO_PLAN_MODE]),
        // The early switch turns its first letters into Russian ones while it is typed.
        (ENGLISH, "cfvjktn ", "самолёт ", vec!["early", YO_PLAN_MODE]),
        // Two spellings; `ё` typed already; capitals; two parts; a word of the other language.
        (RUSSIAN, "все чем берет ещё ЕЩЕ еще-то ", "все чем берет ещё ЕЩЕ еще-то ", Vec::new()),
        (ENGLISH, "hello ", "hello ", Vec::new()),
        // A capital opens a word at the start of a message or a sentence, and in the middle of one it opens a name.
        (RUSSIAN, "Еще Еще. Еще ", "Ещё Еще. Ещё ", vec![YO_PLAN_MODE; 2]),
        (ENGLISH, "Tot ", "Ещё ", vec![YO_PLAN_MODE]),
    ] {
        // Whether slips are corrected has no say in it.
        for typos in [false, true] {
            let mut session = field(&mut bundle, group);
            session.core.settings.write(DETECTION_CORRECT_TYPOS, typos, false).expect("in memory");
            type_keys(&mut session, typed, group);
            assert_eq!((shown(&session).as_str(), modes(&session)), (text, made.clone()), "{typed:?}, typos {typos}");
            bundle.give_back(session);
        }
    }
    // The layout the person has just chosen keeps every word typed in it, and a word gets its `ё` there too.
    let mut session = field(&mut bundle, ENGLISH);
    type_keys(&mut session, "hello ", ENGLISH);
    session.select_layout(RUSSIAN);
    type_keys(&mut session, "еще ", RUSSIAN);
    assert_eq!(shown(&session), "hello ещё ");
    bundle.give_back(session);
    bundle.clean();
}

/// Off by default, and then the list of the words is not even read. One that cannot be read costs no word its layout.
#[test]
fn the_list_is_read_only_where_the_setting_is_on() {
    let mut bundle = Bundle::load(None);
    for (on, told) in [(false, ""), (true, "Список слов с ё не прочитан: ")] {
        let mut session = bundle.session("app", ENGLISH, Vec::new());
        session.core.resource_dir = std::env::temp_dir().join("ks-replay-no-list-of-words-with-yo");
        if on {
            session.core.settings.write(DETECTION_RESTORE_YO, true, false).expect("in memory");
        }
        type_keys(&mut session, "tot ", ENGLISH);
        type_keys(&mut session, "еще ", RUSSIAN);
        assert_eq!(shown(&session), "еще еще ");
        let error = session.core.shared.snapshot().last_error;
        assert!(error.starts_with(told) && error.is_empty() == told.is_empty(), "{error}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// Enter, kept back while its word is settled, submits the word with its `ё`.
#[test]
fn enter_waits_for_the_yo_as_the_space_does() {
    let mut bundle = Bundle::load(None);
    for (group, typed) in [(RUSSIAN, "он еще"), (ENGLISH, "jy tot")] {
        let mut session = field(&mut bundle, group);
        type_keys(&mut session, typed, group);
        let enter = KeyEvent { pressed: true, deferred: true, key_name: "Return".to_owned(), characters: vec![String::new(); 2], group: session.backend.group(), ..KeyEvent::default() };
        session.backend.watch_enter(enter.clone());
        session.handle(enter.clone());
        session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
        session.idle(1.0);
        assert_eq!(session.backend.stop_watching_enter().as_deref(), Some("он ещё"), "{typed}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// The undo hotkey, Pause right after the word or past the spaces after it, and Backspace into it: the word is as typed
/// again, and the person's own from then on.
#[test]
fn a_word_whose_yo_is_taken_back_stays_as_typed() {
    type TakeBack = fn(&mut Session, &str);
    let undo: TakeBack = |session, _| {
        session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
        session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
        session.idle(1.0);
    };
    let ways: [(&str, &str, TakeBack, &str); 4] = [
        ("еще", "ещё", undo, " "),
        ("самолет", "самолёт", |session, _| session.tap_named("Pause"), " "),
        (
            "живет",
            "живёт",
            |session, _| {
                type_keys(session, " ", RUSSIAN);
                session.tap_named("Pause");
            },
            "  ",
        ),
        (
            "ребенок",
            "ребёнок",
            |session, word| {
                for _ in 0..=word.chars().count() {
                    session.tap_named("BackSpace");
                }
                type_keys(session, &format!("{word} "), RUSSIAN);
            },
            " ",
        ),
    ];
    let mut bundle = Bundle::load(None);
    for (word, dotted, take_back, spaces) in ways {
        let mut session = field(&mut bundle, RUSSIAN);
        type_keys(&mut session, &format!("он {word} "), RUSSIAN);
        assert_eq!(shown(&session), format!("он {dotted} "));
        take_back(&mut session, word);
        assert_eq!(shown(&session), format!("он {word}{spaces}"));
        assert!(session.core.personal.contains(word), "{word}");
        type_keys(&mut session, &format!("{word} "), RUSSIAN);
        assert_eq!(shown(&session), format!("он {word}{spaces}{word} "));
        bundle.give_back(session);
    }
    // One converted as well goes back to the layout it was typed in.
    let mut session = field(&mut bundle, ENGLISH);
    type_keys(&mut session, "tot ", ENGLISH);
    assert_eq!(shown(&session), "ещё ");
    undo(&mut session, "");
    assert_eq!((shown(&session).as_str(), session.backend.group()), ("tot ", ENGLISH));
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn the_words_of_the_person_stay_as_typed() {
    let mut bundle = Bundle::load(None);
    let mut session = field(&mut bundle, RUSSIAN);
    session.core.personal.add("еще");
    session.core.learning.add_rule(LearnedRule { action: RuleAction::Keep, ..LearnedRule::new("самолет", 1, 0) }).expect("a rule");
    session.core.settings.write(EXCLUSIONS_WORDS, vec!["Живет".to_owned()], false).expect("in memory");
    type_keys(&mut session, "еще самолет живет ребенок ", RUSSIAN);
    assert_eq!(shown(&session), "еще самолет живет ребёнок ");
    // The rules act only while the setting for them is on.
    session.core.settings.write(DETECTION_LEARNING, false, false).expect("in memory");
    type_keys(&mut session, "самолет ", RUSSIAN);
    assert_eq!(shown(&session), "еще самолет живет ребёнок самолёт ");
    bundle.give_back(session);
    bundle.clean();
}

/// The slip and the `ё` go in one correction, that of a typo, and one undo takes back both.
#[test]
fn a_word_with_its_slip_undone_gets_its_yo_too() {
    let mut bundle = Bundle::load(None);
    for (group, typed, yo, text) in [
        (RUSSIAN, "он сеьрезно ", false, "он серьезно "),
        (RUSSIAN, "он сеьрезно ", true, "он серьёзно "),
        (ENGLISH, "jy ctmhtpyj ", true, "он серьёзно "),
    ] {
        let mut session = field(&mut bundle, group);
        session.core.settings.write(DETECTION_RESTORE_YO, yo, false).expect("in memory");
        session.core.settings.write(DETECTION_CORRECT_TYPOS, true, false).expect("in memory");
        type_keys(&mut session, typed, group);
        assert_eq!((shown(&session).as_str(), modes(&session).last()), (text, Some(&TYPO_PLAN_MODE)), "{typed}");
        session.tap_named("Pause");
        assert_eq!(shown(&session), "он сеьрезно ", "{typed}");
        bundle.give_back(session);
    }
    bundle.clean();
}

/// The key of `ё` is the one the person pressed for it in this session, or else the one the backend names. A word with a key
/// that no correction can type stays as typed, and nothing is tried: a correction given up forgets the words before it.
#[test]
fn the_key_of_yo_is_the_persons_or_the_one_the_backend_names() {
    let other_key = |characters: [&str; 2]| KeyEvent { pressed: true, keycode: 94, key_name: "less".to_owned(), character: characters[1].to_owned(), characters: characters.map(str::to_owned).to_vec(), group: RUSSIAN, ..KeyEvent::default() };
    let own = KEYS.iter().find(|key| key.characters[1] == 'ё').expect("the key of the layout").keycode;
    let mut bundle = Bundle::load(None);
    for (pressed, untyped, text, keycode) in [
        (None, None, "ещё ", Some(own)),
        (Some(["<", "ё"]), None, "ё ещё ", Some(94)),
        // A layout without the letter; a key another program pressed, which has no code to type it by again, of the `ё` and
        // of another letter of the word; a key that types nothing in the other layout.
        (None, Some('ё'), "еще ", None),
        (Some(["<", "ё"]), Some('ё'), "ё еще ", None),
        (None, Some('щ'), "еще ", None),
        (Some(["", "ё"]), None, "ё еще ", None),
    ] {
        let mut session = field(&mut bundle, RUSSIAN);
        if let Some(characters) = pressed {
            session.tap(other_key(characters));
            type_keys(&mut session, " ", RUSSIAN);
        }
        session.backend.set_untyped_letter(untyped);
        type_keys(&mut session, "еще ", RUSSIAN);
        let made = session.core.last_correction.as_ref().map(|plan| plan.strokes[2].keycode);
        assert_eq!((shown(&session).as_str(), made), (text, keycode), "{pressed:?} {untyped:?}");
        assert!(session.core.context_policy.stream.text.ends_with(if made.is_some() { "ещё " } else { "еще " }), "{pressed:?} {untyped:?}");
        bundle.give_back(session);
    }
    // A capital has a key of its own, whatever the small letter has.
    let mut session = field(&mut bundle, RUSSIAN);
    session.backend.set_untyped_letter(Some('ё'));
    type_keys(&mut session, "Елка ", RUSSIAN);
    assert_eq!(shown(&session), "Ёлка ");
    bundle.give_back(session);
    bundle.clean();
}

/// A third layout has no language model, and no word of it is judged.
#[test]
fn a_word_of_a_third_layout_is_not_judged() {
    let mut bundle = Bundle::load(None);
    let mut session = field(&mut bundle, RUSSIAN);
    let plan = CorrectionPlan::new(Vec::new(), None, 1, 2, String::new(), String::new(), 1.0, "app");
    assert!(session.core.spelling_plan(&Arc::new(plan)).expect("no failure").is_none());
    bundle.give_back(session);
    bundle.clean();
}

/// What the technical log is told of `ё` itself is numbers and a reason, never the word.
#[test]
fn the_log_is_told_of_yo_in_numbers() {
    let path = std::env::temp_dir().join(format!("ks-restore-yo-{}.log", std::process::id()));
    let mut bundle = Bundle::load(Some(&path));
    let mut session = field(&mut bundle, ENGLISH);
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    type_keys(&mut session, "tot ", ENGLISH);
    session.backend.set_untyped_letter(Some('ё'));
    type_keys(&mut session, "самолет ", RUSSIAN);
    session.core.resource_dir = path.with_extension("nowhere");
    type_keys(&mut session, "живет ", RUSSIAN);
    assert_eq!(shown(&session), "ещё самолет живет ");
    bundle.give_back(session);
    bundle.clean();
    // The lines are written by a thread of their own, which a busy machine runs later than the scene ends.
    file_handler().expect("the log is on").flush();
    let log = std::fs::read_to_string(&path).expect("the log");
    let told: Vec<&str> = log.lines().filter(|line| line.contains("\"yo_correction_")).map(|line| line.split_once("TECHNICAL ").expect("an event").1).collect();
    assert_eq!(told, [
        r#"{"event":"yo_correction_planned","letters":3,"schema":1,"source_group":0,"target_group":1}"#,
        r#"{"event":"yo_correction_declined","letters":7,"reason":"no_key","schema":1,"source_group":1,"target_group":1}"#,
        r#"{"error":"FileNotFoundError","event":"yo_correction_declined","reason":"no_list","schema":1}"#,
    ]);
    let _ = std::fs::remove_file(&path);
}
