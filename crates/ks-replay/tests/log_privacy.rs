//! What the technical log may not hold, though it is on: the letters typed in a program the user excluded, and those of a
//! password typed after the word for it.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_config::constants::DIAGNOSTICS_TECHNICAL_LOGGING;
use ks_replay::harness::{Bundle, KEYS, Session};

/// A program of the user's exclusions, and the window it is in.
const EXCLUDED: &str = "KeePassXC";
const EXCLUDED_WINDOW: i64 = 2;
const OTHER_WINDOW: i64 = 3;
/// Letters typed there; a word like any other, which the log's own filter of passwords leaves as it is.
const TYPED: &str = "ghbdtn";
const MEANT: &str = "привет";
/// A key whose letter another layout of the user types as a letter with a mark of its own, so that no correction may hold it.
const MARKED_KEY: &str = "odiaeresis";
const MARKED: [&str; 2] = ["ö", "о\u{308}"];
const MARKED_KEYCODE: u32 = 47;

/// The keys that type `english` in the US layout, as they type in the layout that is on.
fn type_keys(session: &mut Session, english: &str) {
    for character in english.chars() {
        let key = KEYS.iter().find(|key| key.characters[0] == character).expect("a key of the US layout");
        let strings = key.strings();
        let group = session.backend.group();
        session.tap(KeyEvent {
            pressed: true,
            keycode: key.keycode,
            key_name: character.to_string(),
            character: strings[usize::try_from(group).expect("a layout of the two")].clone(),
            characters: strings,
            group,
            state: if key.shift { SHIFT_MASK } else { 0 },
            ..KeyEvent::default()
        });
    }
}

/// The technical log of what `scene` types.
fn log_of(name: &str, scene: impl Fn(&mut Session)) -> String {
    let path = std::env::temp_dir().join(format!("ks-log-privacy-{}-{name}.log", std::process::id()));
    let mut bundle = Bundle::load(Some(&path));
    let mut session = bundle.session("editor", 0, Vec::new());
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    session.core.settings.set("exclusions.applications", serde_json::json!([EXCLUDED]), false).expect("in memory");
    session.core.apply_commands();
    type_keys(&mut session, "ok ");
    scene(&mut session);
    session.idle(1.0);
    bundle.give_back(session);
    bundle.clean();
    ks_config::logsetup::uninstall_handler();
    let log = std::fs::read_to_string(&path).expect("the log is written");
    std::fs::remove_file(&path).expect("the log goes");
    log
}

/// The lines of `log` that hold any of `words`.
fn telling<'a>(log: &'a str, words: &[&str]) -> Vec<&'a str> {
    log.lines().filter(|line| words.iter().any(|word| line.contains(word))).collect()
}

fn marked_key(session: &mut Session) {
    let characters: Vec<String> = MARKED.iter().map(ToString::to_string).collect();
    session.tap(KeyEvent { pressed: true, keycode: MARKED_KEYCODE, key_name: MARKED_KEY.to_owned(), character: characters[0].clone(), characters, ..KeyEvent::default() });
}

/// How the word begun in the excluded program is left.
#[derive(Clone, Copy, Debug)]
enum Left {
    ByAClick,
    ForAnotherWindow,
    /// Another window is in front, and no key was pressed since: the engine's timer finds it.
    ForTheTimerToFind,
}

fn leave(session: &mut Session, how: Left) {
    if !matches!(how, Left::ByAClick) {
        session.backend.focus(OTHER_WINDOW, "editor");
    }
    if !matches!(how, Left::ForTheTimerToFind) {
        session.pointer();
    }
}

/// One test: the technical log is one for the whole process, and each scene reads it whole.
#[test]
fn the_log_holds_nothing_typed_in_an_excluded_program_and_no_password_after_its_name() {
    for how in [Left::ByAClick, Left::ForAnotherWindow, Left::ForTheTimerToFind] {
        let log = log_of(&format!("{how:?}"), |session| {
            session.backend.focus(EXCLUDED_WINDOW, EXCLUDED);
            type_keys(session, TYPED);
            leave(session, how);
        });
        assert!(log.contains("word_discarded"), "{how:?}: the word begun is let go, and the log says so:\n{log}");
        assert_eq!(telling(&log, &[TYPED, MEANT]), Vec::<&str>::new(), "{how:?}: typed in an excluded program");
    }
    // A key no correction may hold is named in the log, but not one typed in an excluded program; one typed in a password
    // field is not written of at all.
    for (name, private, lines) in [("marked", false, 2), ("marked-excluded", true, 2), ("marked-password", true, 0)] {
        let log = log_of(name, |session| {
            match name {
                "marked-excluded" => session.backend.focus(EXCLUDED_WINDOW, EXCLUDED),
                "marked-password" => session.backend.set_sensitive(true),
                _ => {}
            }
            marked_key(session);
            session.tap_named("space");
            type_keys(session, "ok");
            marked_key(session);
        });
        assert_eq!(telling(&log, &["input_not_representable"]).len(), lines, "{name}:\n{log}");
        assert_eq!(telling(&log, &[MARKED_KEY]).is_empty(), private, "{name}:\n{log}");
    }
    // `мой пароль ыгтадщцук` and with a dash: `sunflower` typed in the Russian layout. The early switch sees its first
    // letters before the word is over.
    for (name, typed) in [("password", "vjq gfhjkm "), ("dash", "vjq gfhjkm - ")] {
        let log = log_of(name, |session| {
            type_keys(session, typed);
            session.select_layout(1);
            type_keys(session, "sunflower ");
        });
        assert!(log.contains("early_switch_evaluation") && log.contains("correction_applied"), "{name}: the password was worked on:\n{log}");
        assert_eq!(telling(&log, &["ыгта", "sunf"]), Vec::<&str>::new(), "{name}: a password");
    }
}
