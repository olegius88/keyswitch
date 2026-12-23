//! What the technical log may not hold, though it is on: the letters typed in a program the user excluded, those of a
//! password typed after the word for it or where the field asks for one, and the digits of a number.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::{Arc, Mutex, PoisonError};

use ks_backend::constants::SHIFT_MASK;
use ks_backend::{FieldContext, FieldReader, FieldRole, KeyEvent};
use ks_config::constants::{DETECTION_CONTEXT_READ_FIELD, DIAGNOSTICS_TECHNICAL_LOGGING};
use ks_replay::harness::{Backend, Bundle, CaretReader, KEYS, Session};
use ks_text::layouts::LayoutPair;

/// The technical log is one for the whole process: a scene has it to itself.
static LOG: Mutex<()> = Mutex::new(());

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
    let _alone = LOG.lock().unwrap_or_else(PoisonError::into_inner);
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

/// A terminal at its prompt: of the letters typed there it shows nothing, or a star for each.
struct Prompt {
    asks: &'static str,
    stars: bool,
    window: Arc<Backend>,
    /// The letters the window held as the prompt came.
    typed_from: usize,
}

impl FieldReader for Prompt {
    fn read(&self, application: &str, _window: i64) -> Option<FieldContext> {
        let mut field = FieldContext::new(application, "1");
        self.asks.clone_into(&mut field.before);
        if self.stars {
            field.before.extend(std::iter::repeat_n('*', self.window.text().len().saturating_sub(self.typed_from)));
        }
        "uia".clone_into(&mut field.source);
        field.role = FieldRole::Text;
        Some(field)
    }

    fn status(&self) -> String {
        "available".to_owned()
    }
}

fn prompt(session: &mut Session, asks: &'static str, stars: bool) {
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.select_layout(0);
    session.pointer();
    let window = session.backend.clone();
    let typed_from = window.text().len();
    session.core.context_policy.reader = Some(Arc::new(Prompt { asks, stars, window, typed_from }));
}

/// The field shows `text` and every letter typed after it.
fn open_field(session: &mut Session, text: &str) {
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).expect("in memory");
    session.select_layout(0);
    session.pointer();
    session.backend.set_text(text.chars().collect());
    session.backend.set_caret(text.chars().count());
    session.core.context_policy.reader = Some(Arc::new(CaretReader { backend: session.backend.clone() }));
}

fn enter(session: &mut Session) {
    let group = session.backend.group();
    let enter = KeyEvent { pressed: true, deferred: true, key_name: "Return".to_owned(), characters: vec![String::new(), String::new()], group, ..KeyEvent::default() };
    session.backend.watch_enter(enter.clone());
    session.handle(enter.clone());
    session.handle(KeyEvent { pressed: false, deferred: false, ..enter });
    session.idle(1.0);
}

/// Where the log's texts hold `typed`, in either layout, or its first letters from the second on: the event and the piece.
fn pieces_of(log: &str, typed: &str) -> Vec<String> {
    let layouts = LayoutPair::default();
    let readings = [typed.to_owned(), layouts.translate(typed, "us", "ru").expect("the two layouts")];
    let pieces: Vec<String> = readings
        .iter()
        .flat_map(|reading| (2..=reading.chars().count()).map(|length| reading.chars().take(length).collect()))
        .collect();
    let mut found = Vec::new();
    for line in log.lines() {
        let event = line.split_once("\"event\":\"").and_then(|(_, rest)| rest.split('"').next()).unwrap_or_default();
        // The texts of a record: what stands between its quotes.
        for word in line.split('"').skip(1).step_by(2).flat_map(str::split_whitespace) {
            if pieces.iter().any(|piece| piece == word) {
                found.push(format!("{event}: {word}"));
            }
        }
    }
    found.dedup();
    found
}

/// A terminal shows nothing of a password typed at its prompt, so its field is no password field to the reader. The log held
/// the letters: all of them in the records of the word, the first ones in that of the early switch.
#[test]
fn the_log_holds_no_password_typed_where_the_field_asks_for_one() {
    let prompts = [
        ("Password: ", false),
        ("Password: ", true),
        ("root@192.0.2.1's password: ", false),
        ("Last login: today\r\n[sudo] password for user: ", false),
        ("[sudo] пароль для user: ", false),
        ("Enter passphrase for key '/home/user/.ssh/id': ", false),
    ];
    let log = log_of("prompts", |session| {
        for (asks, stars) in prompts {
            prompt(session, asks, stars);
            type_keys(session, "hunterkey");
            enter(session);
            // Letters and digits: no early switch is asked about a name like this.
            prompt(session, asks, stars);
            type_keys(session, "k7v2x9");
            enter(session);
            // Let go by a click, typed in the layout its user chose.
            prompt(session, asks, stars);
            session.select_layout(1);
            type_keys(session, "wormhole");
            session.pointer();
            // One that begins with a sign, after a word the field was asked about.
            prompt(session, "user@host:~$ ", false);
            type_keys(session, "ghbdtn ");
            prompt(session, asks, stars);
            session.select_layout(1);
            session.select_layout(0);
            type_keys(session, "@wormhole");
            session.pointer();
        }
        // A field that shows what is typed asks for a password too.
        open_field(session, "Почта и пароль от неё: ");
        type_keys(session, "sunflower ");
        prompt(session, "user@host:~$ ", false);
        type_keys(session, "ghbdtn ");
    });
    let held: Vec<String> = ["hunterkey", "k7v2x9", "wormhole", "@wormhole", "sunflower"].iter().flat_map(|typed| pieces_of(&log, typed)).collect();
    assert_eq!(held, Vec::<String>::new());
    assert!(!pieces_of(&log, TYPED).is_empty(), "a word typed at another prompt is told as ever:\n{log}");
}

/// A number may be a card, its code, a telephone or a password, and its digits say nothing of the layout.
#[test]
fn the_log_holds_no_digits_of_a_number() {
    let numbers = ["4111111111111111", "4111", "1111", "12/29", "737", "2486013"];
    let log = log_of("numbers", |session| {
        for shown in [true, false] {
            if shown {
                open_field(session, "");
            } else {
                prompt(session, "Enter the code: ", false);
            }
            for number in numbers {
                type_keys(session, number);
                type_keys(session, " ");
            }
            type_keys(session, "s23 ");
        }
    });
    let held: Vec<String> = numbers.iter().flat_map(|number| pieces_of(&log, number)).collect();
    assert_eq!(held, Vec::<String>::new());
    for told in ["0000000000000000", "00/00", "000"] {
        assert!(log.contains(&format!("\"{told}\"")), "{told}: how long a number is stays:\n{log}");
    }
    assert!(log.contains("\"s23\""), "a name with a digit or two is told as ever:\n{log}");
}

/// A password manager and a remote control type with keys of their own, and the log names the first of them. The names of
/// the signs and of the keypad's digits are longer than a character, and each told the first character of a password.
#[test]
fn the_log_holds_no_character_typed_by_another_program() {
    let log = log_of("another-program", |session| {
        for (name, typed) in [("VK_61", "1"), ("semicolon", ";"), ("x", "x"), ("Up", "")] {
            let characters = vec![typed.to_owned(); 2];
            session.tap(KeyEvent { pressed: true, foreign: true, key_name: name.to_owned(), character: typed.to_owned(), characters, ..KeyEvent::default() });
            // The user's own key: the next one of the other program is told of again.
            type_keys(session, " ");
        }
    });
    let named: Vec<&str> = telling(&log, &["foreign_input_observed"])
        .into_iter()
        .filter_map(|line| line.split_once("\"key_name\":\"").and_then(|(_, rest)| rest.split('"').next()))
        .collect();
    assert_eq!(named, ["character", "character", "character", "Up"], "a key that types nothing is named as ever:\n{log}");
}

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
