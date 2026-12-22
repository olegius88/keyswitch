//! The text expander through the engine: an abbreviation typed and ended by a space, a sign, Enter or Tab is replaced
//! with its text; what is typed otherwise goes on as it did without abbreviations.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_backend::constants::SHIFT_MASK;
use ks_backend::field_context::{FieldContext, FieldReader};
use ks_config::constants::{DETECTION_CONTEXT_POLICY, DETECTION_CONTEXT_READ_FIELD, DIAGNOSTICS_TECHNICAL_LOGGING, ENABLED, GENERAL_SNIPPETS, GENERAL_SNIPPETS_GHOST, GENERAL_SNIPPETS_INSTANT, HOTKEY_SELECTION_SNIPPET};
use ks_config::logsetup::{LocalTime, set_local_clock};
use ks_config::selection_commands::{PendingSelection, SelectionCommand, command_of_hotkey};
use ks_config::snippets::{Snippet, SnippetStore};
use ks_engine::constants::{SNIPPET_PLAN_MODE, SNIPPET_UNNAMED, TYPO_PLAN_MODE};
use ks_engine::engine::{AddedSnippet, CorrectionPlan, EngineCore, FieldWait, KeySwitchEngine, PlanRef, SnippetGhost, WaitingContextWord};
use ks_engine::engine_loader::{Build, DeferredEngine, Post};
use ks_replay::harness::{Bundle, CaretReader, KEYS, PAUSE_KEYCODE, PhysicalKey, Session, key_for_group};

fn fixed_clock() -> LocalTime {
    LocalTime { year: 2026, month: 12, day: 2, hour: 14, minute: 35, second: 9, millisecond: 0 }
}

/// The key that types `character` in one of the layouts, pressed in the layout the window is in: the window shows that
/// layout's character of the key.
fn key(session: &Session, character: char) -> KeyEvent {
    let key = KEYS.iter().find(|key| key.characters.contains(&character)).unwrap_or_else(|| panic!("no key types {character:?}"));
    press_key(session, key, character)
}

/// `key` pressed in the layout the window is in, named by `character`.
fn press_key(session: &Session, key: &PhysicalKey, character: char) -> KeyEvent {
    let group = session.backend.group();
    let shown = key.characters[usize::try_from(group).expect("a layout")];
    KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: if character == ' ' { "space".to_owned() } else { character.to_string() },
        character: shown.to_string(),
        characters: key.strings(),
        group,
        state: if key.shift { SHIFT_MASK } else { 0 },
        window: 1,
        ..KeyEvent::default()
    }
}

/// Each character pressed by its key in the layout the window is in.
fn strike(session: &mut Session, text: &str) {
    for character in text.chars() {
        let event = key(session, character);
        session.tap(event);
    }
}

/// Each character typed by the key that shows it in the layout the window is in.
fn write(session: &mut Session, text: &str) {
    for character in text.chars() {
        let group = usize::try_from(session.backend.group()).expect("a layout");
        let key = key_for_group(group, character).unwrap_or_else(|| panic!("no key shows {character:?}"));
        let event = press_key(session, key, character);
        session.tap(event);
    }
}

/// Each character typed as it is written: the window goes to the layout that has it first.
fn type_text(session: &mut Session, text: &str) {
    for character in text.chars() {
        let group = KEYS.iter().find_map(|key| key.characters.iter().position(|typed| *typed == character)).expect("a key");
        if character != ' ' && usize::try_from(session.backend.group()).ok() != Some(group) {
            session.select_layout(i32::try_from(group).expect("two layouts"));
        }
        strike(session, &character.to_string());
    }
}

/// Enter as a hook that keeps it back gives it: pressed and let go.
fn enter(session: &mut Session, name: &str) {
    let down = KeyEvent { pressed: true, keycode: 36, key_name: name.to_owned(), character: "\r".to_owned(), characters: vec!["\r".to_owned(), "\r".to_owned()], group: session.backend.group(), deferred: true, window: 1, ..KeyEvent::default() };
    session.backend.watch_enter(down.clone());
    session.handle(down.clone());
    session.handle(KeyEvent { pressed: false, ..down });
}

fn shown(session: &Session) -> String {
    session.backend.text().into_iter().collect()
}

fn status(session: &Session) -> (String, String) {
    let snapshot = session.core.shared.snapshot();
    (snapshot.last_action, snapshot.last_error)
}

fn store(entries: &[(&str, &str)]) -> Arc<SnippetStore> {
    let store = Arc::new(SnippetStore::in_memory());
    for (trigger, text) in entries {
        store.save(None, trigger, text).expect("a valid abbreviation");
    }
    store
}

/// A field of an editor in layout `group`, with these abbreviations.
fn field(bundle: &mut Bundle, snippets: &Arc<SnippetStore>, group: i32) -> Session {
    let mut session = bundle.session("editor", group, Vec::new());
    session.core.snippets = snippets.clone();
    session
}

/// The undo hotkey, pressed and let go.
fn undo(session: &mut Session) {
    session.core.schedule_undo_hotkey(i64::from(PAUSE_KEYCODE));
    session.handle(KeyEvent { pressed: false, keycode: PAUSE_KEYCODE, key_name: "Pause".to_owned(), ..KeyEvent::default() });
    session.idle(1.0);
}

/// The key of `character` pressed and not yet let go: an abbreviation it ends waits for it to come up.
fn press(session: &mut Session, character: char) -> KeyEvent {
    let event = key(session, character);
    session.backend.type_key(&event);
    session.handle(event.clone());
    event
}

/// Whether the abbreviation before the key held down is to be replaced as it comes up.
fn expands(session: &Session) -> bool {
    session.core.pending.as_ref().is_some_and(|plan| plan.mode == SNIPPET_PLAN_MODE)
}

/// The editor's field as a reader of another kind gives it: with text selected, or built from the keys it saw (`source`).
struct OtherReader {
    caret: CaretReader,
    selection: bool,
    source: &'static str,
}

impl FieldReader for OtherReader {
    fn read(&self, application: &str, window: i64) -> Option<FieldContext> {
        self.caret.read(application, window).map(|field| FieldContext { selection: self.selection, source: self.source.to_owned(), ..field })
    }
}

/// The word that waits for the word after it (`jr`, which the next word decides).
fn waiting(core: &mut EngineCore) -> &mut WaitingContextWord {
    core.context_waiting.as_mut().expect("the word waits for the next")
}

/// A plan of nothing, which only takes the place of one the engine would have.
fn no_plan() -> PlanRef {
    Arc::new(CorrectionPlan::new(Vec::new(), None, 0, 1, String::new(), String::new(), 1.0, "editor"))
}

#[test]
fn an_abbreviation_becomes_its_lines_its_date_and_the_clipboard() {
    set_local_clock(fixed_clock);
    let mut bundle = Bundle::load(None);
    let snippets = store(&[(";sig", "С уважением,\nКоманда ({date:YYYY-MM-DD})"), ("!clip", "Буфер: {clipboard} [{time}]"), ("..dt", "{datetime}")]);
    let mut session = field(&mut bundle, &snippets, 0);
    strike(&mut session, ";sig ");
    assert_eq!(shown(&session), "С уважением,\nКоманда (2026-12-02) ");
    assert_eq!(status(&session), ("Сокращение раскрыто".to_owned(), String::new()));
    assert_eq!(session.core.shared.correction_count(), 0, "no correction counted");
    // The clipboard is put in as text, its line ends as LF; a sign that begins an abbreviation is a part of it.
    session.backend.set_clipboard(Some("строка 1\r\nстрока 2\u{1b}"));
    strike(&mut session, "!clip ");
    assert!(shown(&session).ends_with("Буфер: строка 1\nстрока 2 [14:35] "), "{}", shown(&session));
    let kinds: Vec<&str> = session.backend.corrections().iter().map(|correction| correction.kind).collect();
    assert_eq!(kinds, ["snippet", "snippet_paste"], "a text with the clipboard's is pasted, never typed");
    // At an Enter kept back the text goes in first, then the Enter.
    strike(&mut session, "..dt");
    enter(&mut session, "Return");
    let submitted = session.backend.stop_watching_enter().expect("the Enter goes on after the text");
    assert!(submitted.ends_with("02.12.2026 14:35"), "{submitted}");
    bundle.give_back(session);

    // `;sig` typed with the Russian layout on reads `жышп` on screen and is found all the same.
    let mut russian = field(&mut bundle, &snippets, 1);
    strike(&mut russian, ";sig ");
    assert_eq!(shown(&russian), "С уважением,\nКоманда (2026-12-02) ");
    bundle.give_back(russian);
    bundle.clean();
}

#[test]
fn an_abbreviation_is_found_as_written_and_never_inside_a_word() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[("addr", "Москва"), ("->", "→")]);
    let mut session = field(&mut bundle, &snippets, 0);
    strike(&mut session, "ADDR paddr ");
    assert_eq!(shown(&session), "ADDR paddr ", "another case, or letters before it");
    strike(&mut session, "(addr,");
    assert_eq!(shown(&session), "ADDR paddr (Москва,", "a sign before it and the sign that ends it stay");
    strike(&mut session, " x->y ->");
    session.tap(key(&session, ' '));
    assert_eq!(shown(&session), "ADDR paddr (Москва, x->y → ", "signs end it only where it is whole");
    bundle.give_back(session);

    // After a click nothing says what stands before the caret: the field does.
    let mut clicked = field(&mut bundle, &snippets, 0);
    clicked.backend.set_text("ip".chars().collect());
    clicked.backend.set_caret(2);
    clicked.pointer();
    strike(&mut clicked, "addr ");
    assert_eq!(shown(&clicked), "ipaddr ", "letters before it in the field");
    clicked.pointer();
    clicked.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).expect("in memory");
    strike(&mut clicked, "addr ");
    assert_eq!(shown(&clicked), "ipaddr addr ", "a field not read after a click says nothing");
    strike(&mut clicked, "addr ");
    assert_eq!(shown(&clicked), "ipaddr addr Москва ", "after a space typed it is known");
    bundle.give_back(clicked);
    bundle.clean();
}

#[test]
fn an_abbreviation_of_letters_is_no_part_of_a_compound_word() {
    let mut bundle = Bundle::load(None);
    let typed = "ip_addr my-addr x.addr a@addr a/addr a\\addr a:addr ";
    let snippets = store(&[("addr", "Москва")]);
    let mut session = field(&mut bundle, &snippets, 0);
    write(&mut session, typed);
    assert_eq!(shown(&session), typed, "a sign that joins words before it");
    write(&mut session, "(addr [addr \"addr ");
    assert_eq!(shown(&session), format!("{typed}(Москва [Москва \"Москва "), "an opening bracket or quote before it");
    bundle.give_back(session);

    // After a click the field says what stands before it.
    let mut clicked = field(&mut bundle, &snippets, 0);
    clicked.backend.set_text("ip_".chars().collect());
    clicked.backend.set_caret(3);
    clicked.pointer();
    strike(&mut clicked, "addr ");
    assert_eq!(shown(&clicked), "ip_addr ");
    bundle.give_back(clicked);
    bundle.clean();
}

#[test]
fn an_abbreviation_of_letters_is_found_only_as_it_stands_on_screen() {
    let mut bundle = Bundle::load(None);
    // `yt`, `vs` and `np` are the keys of «не», «мы» and «тз»: Russian words, no abbreviations. The text is the one
    // typed without them; what the engine makes of «тз» there is its own decision.
    let mut plain = bundle.session("editor", 1, Vec::new());
    write(&mut plain, "мы не знаем тз ");
    let without = shown(&plain);
    bundle.give_back(plain);
    let latin = store(&[("yt", "YouTube"), ("vs", "versus"), ("np", "no problem")]);
    let mut russian = field(&mut bundle, &latin, 1);
    write(&mut russian, "мы не знаем тз ");
    assert_eq!(shown(&russian), without);
    assert!(without.starts_with("мы не знаем "), "{without}");
    bundle.give_back(russian);
    // `рф` and `мб` are the keys of `ha` and `v,`.
    let cyrillic = store(&[("рф", "Российская Федерация"), ("мб", "может быть")]);
    let mut english = field(&mut bundle, &cyrillic, 0);
    write(&mut english, "ha ha, ok v, ");
    assert_eq!(shown(&english), "ha ha, ok v, ");
    bundle.give_back(english);
    bundle.clean();
}

#[test]
fn signs_of_an_abbreviation_end_words_as_they_did_without_it() {
    let mut bundle = Bundle::load(None);
    let typed = "n/l/ yfghbvth n/t/ ";
    let mut plain = bundle.session("editor", 0, Vec::new());
    plain.select_layout(1);
    strike(&mut plain, typed);
    let without = shown(&plain);
    bundle.give_back(plain);
    let snippets = store(&[("т.е.", "то есть")]);
    let mut session = field(&mut bundle, &snippets, 1);
    strike(&mut session, typed);
    assert_eq!(without, "т.д. например т.е. ");
    assert_eq!(shown(&session), "т.д. например то есть ");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn an_expansion_is_no_correction_to_undo() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[(";sig", "Подпись")]);
    let mut session = field(&mut bundle, &snippets, 0);
    type_text(&mut session, "ghbdtn ");
    session.idle(1.0);
    assert_eq!(shown(&session), "привет ");
    session.select_layout(0);
    strike(&mut session, ";sig ");
    assert_eq!(shown(&session), "привет Подпись ");
    undo(&mut session);
    assert_eq!(shown(&session), "привет Подпись ", "the undo hotkey takes nothing back");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn nothing_is_replaced_where_the_field_or_the_window_says_no() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[("addr", "Москва"), ("!clip", "{clipboard}"), ("!big", &format!("{{clipboard}}{}", "a".repeat(4085)))]);
    let mut session = field(&mut bundle, &snippets, 0);
    // The field shows other text than the keys typed (an editor's own completion).
    strike(&mut session, "addr");
    session.backend.set_text("adds".chars().collect());
    session.tap(key(&session, ' '));
    assert_eq!(shown(&session), "adds ");
    // A password field.
    session.backend.set_sensitive(true);
    strike(&mut session, "addr ");
    assert_eq!(shown(&session), "adds addr ");
    // Another field, clicked into: what stands before the caret is read there.
    session.backend.set_sensitive(false);
    session.pointer();
    // KeySwitch's own window, but for its test field.
    session.backend.set_own(true);
    strike(&mut session, "addr ");
    assert_eq!(shown(&session), "adds addr addr ");
    session.core.shared.set_test_field_focused(true);
    strike(&mut session, "addr ");
    assert_eq!(shown(&session), "adds addr addr Москва ");
    session.core.shared.set_test_field_focused(false);
    session.backend.set_own(false);
    // Turned off, as a whole or for abbreviations.
    for setting in [ENABLED, GENERAL_SNIPPETS] {
        session.core.settings.write(setting, false, false).expect("in memory");
        strike(&mut session, "addr ");
        session.core.settings.write(setting, true, false).expect("in memory");
    }
    assert!(shown(&session).ends_with("Москва addr addr "));
    // A clipboard that cannot be read, or holds too much: the abbreviation stays, and the user is told.
    session.backend.set_clipboard(None);
    strike(&mut session, "!clip ");
    assert!(shown(&session).ends_with("!clip "));
    assert_eq!(status(&session), ("Сокращение не раскрыто".to_owned(), "the clipboard cannot be read".to_owned()));
    session.backend.set_clipboard(Some(&"x".repeat(5000)));
    strike(&mut session, "!clip ");
    assert_eq!(status(&session).1, "the clipboard holds more");
    session.backend.set_clipboard(Some("twelve chars"));
    strike(&mut session, "!big ");
    assert!(shown(&session).ends_with("!big "));
    assert_eq!(status(&session).1, "Текст сокращения длиннее 4096 символов");
    bundle.give_back(session);

    let mut excluded = bundle.session("keepassxc", 0, Vec::new());
    excluded.core.snippets = snippets.clone();
    strike(&mut excluded, "addr ");
    assert_eq!(shown(&excluded), "addr ", "a program the user excluded");
    bundle.give_back(excluded);
    bundle.clean();
}

#[test]
fn keys_typed_before_the_boundary_came_up_follow_the_text_and_a_failure_leaves_it_as_typed() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[("addr", "Москва")]);
    let mut session = field(&mut bundle, &snippets, 0);
    strike(&mut session, "addr");
    let space = key(&session, ' ');
    let next = key(&session, 'x');
    for event in [&space, &next] {
        session.backend.type_key(event);
        session.handle(event.clone());
    }
    for event in [space, next] {
        session.handle(KeyEvent { pressed: false, ..event });
    }
    assert_eq!(shown(&session), "Москва x");
    // The editor refuses (a terminal and a text of several lines), or is gone: nothing changes, and the user is told.
    strike(&mut session, " ");
    session.backend.refuse_expansion(Some("Многострочный текст в терминал не вставляется"));
    strike(&mut session, "addr ");
    assert_eq!(shown(&session), "Москва x addr ");
    assert_eq!(status(&session), ("Сокращение не раскрыто".to_owned(), "Многострочный текст в терминал не вставляется".to_owned()));
    session.backend.refuse_expansion(None);
    session.recovers = true;
    session.backend.set_failing(true);
    strike(&mut session, "addr ");
    assert_eq!(shown(&session), "Москва x addr addr ");
    session.backend.set_failing(false);
    session.pointer();
    // Backspace takes a key back, a shortcut and a move of the caret leave nothing known before it.
    strike(&mut session, "addx");
    session.tap_named("BackSpace");
    strike(&mut session, "r ");
    assert!(shown(&session).ends_with("addr Москва "), "{}", shown(&session));
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn a_word_that_waits_for_the_next_is_decided_before_the_abbreviation() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[(";sig", "Подпись")]);
    let mut session = field(&mut bundle, &snippets, 0);
    strike(&mut session, "jr ;sig ");
    assert_eq!(shown(&session), "ок Подпись ");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn the_store_is_given_to_the_engine_and_the_hook_keeps_enter_back_for_it() {
    let mut bundle = Bundle::load(None);
    let snippets = Arc::new(SnippetStore::in_memory());
    let wired = bundle.session("editor", 0, Vec::new());
    wired.core.settings.set("detection.correct_on_enter", false.into(), false).expect("in memory");
    let learning = wired.core.learning.clone();
    let shared = wired.core.shared.clone();
    let enter = KeyEvent { pressed: true, keycode: 36, key_name: "Return".to_owned(), ..KeyEvent::default() };
    let engine = KeySwitchEngine::of(wired.core).with_snippets(snippets.clone());
    assert_eq!(shared.consumes_key(&enter), ks_backend::KeyDisposition::Pass, "no abbreviation, no correction at Enter");
    snippets.save(None, "addr", "Москва").expect("valid");
    assert_eq!(shared.consumes_key(&enter), ks_backend::KeyDisposition::Defer, "kept back for the abbreviation");
    assert_eq!(engine.snippets.count(), 1);
    let build: Build = Box::new(move || Ok(engine));
    let post: Post = Arc::new(|work| work());
    let deferred = DeferredEngine::with_snippets(build, learning, snippets.clone(), true, post, false);
    assert_eq!(deferred.snippets.count(), 1);
    deferred.stop();
    bundle.clean();
}

#[test]
fn a_key_that_types_no_character_forgets_the_keys_and_only_the_last_ones_are_kept() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[("addr", "Москва"), (";sig", "Подпись")]);
    let mut session = field(&mut bundle, &snippets, 0);
    // A function key may move the caret or change the text: the keys before it are no part of what follows.
    strike(&mut session, "ad");
    session.tap_named("F5");
    strike(&mut session, "dr ");
    assert_eq!(shown(&session), "addr ");
    // One key past the longest abbreviation is kept; an abbreviation of signs needs no start, and a digit before it
    // leaves it whole.
    let digits = "1234567890".repeat(7);
    strike(&mut session, &format!("{digits};sig "));
    assert_eq!(shown(&session), format!("addr {digits}Подпись "));
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn an_abbreviation_is_not_replaced_while_the_engine_waits_for_something_else() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[(";sig", "Подпись")]);
    let mut session = field(&mut bundle, &snippets, 0);
    let states: [(&str, fn(&mut EngineCore)); 5] = [
        ("a correction waits for its key to come up", |core| core.pending = Some(no_plan())),
        ("a correction waits for its field", |core| core.field_wait = Some(FieldWait { plan: no_plan(), learning_prompt: None, deadline: f64::MAX, presses: 0, rolled: 0 })),
        ("a selection command waits for its key", |core| core.selection_pending = Some(PendingSelection { command: SelectionCommand::Layout, deadline: f64::MAX, or_switch: None, reported: false })),
        ("an Enter waits for its correction", |core| {
            core.deferred_action = Some(Arc::new(KeyEvent { pressed: true, keycode: 36, key_name: "Return".to_owned(), deferred: true, window: 1, ..KeyEvent::default() }));
        }),
        ("the @ of a mention is shown", |core| core.mention_shown = Some(Arc::new(KeyEvent::default()))),
    ];
    for (state, enter) in states {
        strike(&mut session, ";sig");
        enter(&mut session.core);
        let space = press(&mut session, ' ');
        assert!(!expands(&session), "{state}");
        session.core.pending = None;
        session.core.field_wait = None;
        session.core.selection_pending = None;
        session.core.deferred_action = None;
        session.core.mention_shown = None;
        session.handle(KeyEvent { pressed: false, ..space });
    }
    assert_eq!(shown(&session), ";sig ".repeat(states.len()));
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn the_field_read_at_the_abbreviation_says_whether_it_is_replaced_and_what_to_check() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[(";sig", "Подпись")]);
    let mut session = field(&mut bundle, &snippets, 0);
    // A password field is asked about as a word begins; one that turns out to be one only where the abbreviation ends
    // is found by the read there.
    strike(&mut session, ";sig");
    session.backend.set_sensitive(true);
    strike(&mut session, " ");
    assert_eq!(shown(&session), ";sig ");
    session.backend.set_sensitive(false);
    session.pointer();
    // Text selected in the field: what is typed replaces it, and the abbreviation is not the text before the caret.
    let backend = session.backend.clone();
    let caret = || CaretReader { backend: backend.clone() };
    session.core.context_policy.reader = Some(Arc::new(OtherReader { caret: caret(), selection: true, source: "uia" }));
    strike(&mut session, ";sig ");
    assert_eq!(shown(&session), ";sig ;sig ");
    // A field built from the keys the reader saw shows nothing to check again before the text goes in.
    session.core.context_policy.reader = Some(Arc::new(OtherReader { caret: caret(), selection: false, source: "observed" }));
    strike(&mut session, ";sig");
    let space = press(&mut session, ' ');
    assert_eq!(session.core.pending.as_ref().map(|plan| plan.context_field.clone()), Some(String::new()));
    session.handle(KeyEvent { pressed: false, ..space });
    assert_eq!(shown(&session), ";sig ;sig Подпись ");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn a_waiting_word_is_decided_with_the_abbreviation_only_where_nothing_came_between_them() {
    // `jq` is `ой`, which waits at its space; `ок` is a reply and is converted there.
    let mut bundle = Bundle::load(None);
    let snippets = store(&[(";sig", "Подпись")]);
    let changes: [(&str, fn(&mut EngineCore)); 10] = [
        ("a key that kept nothing came after the space", |core| core.snippet_start = false),
        ("another space came after it", |core| core.snippet_after = None),
        ("the word was converted at its space", |core| waiting(core).converted = true),
        ("the word began after the caret moved", |core| waiting(core).after_caret_move = true),
        ("no read of the field has shown it", |core| waiting(core).unread = Some(1)),
        ("its time to wait is over", |core| waiting(core).deadline = -1.0),
        ("another window", |core| waiting(core).window += 1),
        ("another program", |core| {
            let word = waiting(core);
            word.plan = Arc::new(CorrectionPlan { application: "other".to_owned(), ..(*word.plan).clone() });
        }),
        ("the word was typed in both layouts", |core| {
            let word = waiting(core);
            word.plan = Arc::new(CorrectionPlan { source_group: 1, ..(*word.plan).clone() });
        }),
        ("the context model only watches", |core| core.settings.write(DETECTION_CONTEXT_POLICY, "shadow".to_owned(), false).expect("in memory")),
    ];
    for (change, make) in changes {
        let mut session = field(&mut bundle, &snippets, 0);
        strike(&mut session, "jq ;sig");
        make(&mut session.core);
        strike(&mut session, " ");
        assert_eq!(shown(&session), "jq Подпись ", "{change}");
        bundle.give_back(session);
    }
    // Decided as at the end of a line, a word may stay as typed: `qr` (`йк`) waits at its space and is left at an Enter.
    let mut session = field(&mut bundle, &snippets, 0);
    strike(&mut session, "qr ");
    assert!(session.core.context_waiting.is_some(), "`qr` waits for the word after it");
    strike(&mut session, ";sig ");
    assert_eq!(shown(&session), "qr Подпись ");
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn a_correction_that_leaves_signs_after_the_word_or_types_other_keys_leaves_nothing_kept() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[("addr", "Москва")]);
    let mut session = field(&mut bundle, &snippets, 0);
    // Converted while it is typed, the word stays its keys, read in the layout it went to.
    strike(&mut session, "hello");
    let word = session.core.snippet_keys.clone();
    let convert = CorrectionPlan { automatic: false, mode: "manual", ..CorrectionPlan::new(word.clone(), None, 0, 1, "hello".to_owned(), "руддщ".to_owned(), 1.0, "editor") };
    assert!(session.core.execute_correction(Arc::new(convert.clone()), None));
    assert_eq!(session.core.snippet_keys.len(), word.len());
    // A typo correction types other keys than those kept.
    let typo = CorrectionPlan { mode: TYPO_PLAN_MODE, replaced_strokes: word.clone(), ..convert.clone() };
    assert!(session.core.execute_correction(Arc::new(typo), None));
    assert!(session.core.snippet_keys.is_empty(), "a typo correction");
    bundle.give_back(session);
    // A word converted at a pause with a sign typed after it (`rfr,`): the sign stays after the word, typed again.
    let mut paused = field(&mut bundle, &snippets, 0);
    strike(&mut paused, "rfr,");
    paused.idle(3.0);
    assert_eq!(shown(&paused), "как,");
    assert_eq!(paused.core.last_correction.as_ref().map(|plan| (plan.trailing.len(), plan.boundary.is_none())), Some((1, true)));
    assert!(paused.core.snippet_keys.is_empty(), "signs after the word");
    bundle.give_back(paused);
    bundle.clean();
}

/// Tab as a hook that keeps it back gives it, with Shift or without: pressed and let go.
fn tab(session: &mut Session, shift: bool) {
    let down = KeyEvent {
        pressed: true, keycode: 23, key_name: "Tab".to_owned(), character: "\t".to_owned(), characters: vec!["\t".to_owned(), "\t".to_owned()],
        group: session.backend.group(), state: if shift { SHIFT_MASK } else { 0 }, deferred: true, window: 1, ..KeyEvent::default()
    };
    session.backend.watch_enter(down.clone());
    session.handle(down.clone());
    session.handle(KeyEvent { pressed: false, ..down });
}

#[test]
fn an_abbreviation_goes_in_at_its_last_key_unless_more_keys_may_make_it_longer() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[(";sig", "Подпись"), ("btw", "by the way"), ("btwx", "между прочим"), ("addr", "Москва"), ("zqx", "Zürich")]);
    let mut session = field(&mut bundle, &snippets, 0);
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    strike(&mut session, ";sig ");
    assert_eq!(shown(&session), "Подпись ", "the setting off: it waits for its boundary");
    session.core.settings.write(GENERAL_SNIPPETS_INSTANT, true, false).expect("in memory");
    strike(&mut session, ";sig");
    assert_eq!(shown(&session), "Подпись Подпись", "on: it goes in at its last key, with nothing after it");
    // A longer abbreviation, or a longer word, may follow: it waits for its boundary, as without the setting.
    strike(&mut session, " btw");
    assert_eq!(shown(&session), "Подпись Подпись btw");
    strike(&mut session, " ");
    assert_eq!(shown(&session), "Подпись Подпись by the way ");
    strike(&mut session, "btwx addr");
    assert_eq!(shown(&session), "Подпись Подпись by the way между прочим addr", "`addr` begins `address`");
    strike(&mut session, ", zqx");
    assert_eq!(shown(&session), "Подпись Подпись by the way между прочим Москва, Zürich");
    // Inside a word it stays what it is.
    strike(&mut session, " azqx");
    assert!(shown(&session).ends_with(" azqx"), "{}", shown(&session));
    bundle.give_back(session);
    bundle.clean();
}

#[test]
fn the_text_of_an_abbreviation_begun_is_shown_at_the_caret_and_tab_puts_it_in() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[("addr", "Москва, {clipboard}"), ("adm", "admin"), ("zz", "zz top"), (";sig", "Подпись")]);
    let mut session = field(&mut bundle, &snippets, 0);
    session.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    let seen: Arc<std::sync::Mutex<Vec<Option<SnippetGhost>>>> = Arc::default();
    let record = seen.clone();
    session.core.shared.subscribe_snippet_ghost(Arc::new(move |ghost| record.lock().expect("not poisoned").push(ghost.cloned())));
    let last = || seen.lock().expect("not poisoned").last().cloned().flatten();
    strike(&mut session, " ad");
    assert!(seen.lock().expect("not poisoned").is_empty(), "the setting off: nothing shown");
    session.core.settings.write(GENERAL_SNIPPETS_GHOST, true, false).expect("in memory");
    session.core.shared.set_snippet_ghost_drawn(false);
    strike(&mut session, " ad");
    assert_eq!(last(), None, "a platform that cannot draw it offers none");
    session.core.shared.set_snippet_ghost_drawn(true);
    strike(&mut session, " a");
    assert_eq!(last(), None, "one letter is too few");
    strike(&mut session, "d");
    // The most typed, then the shortest: `adm` before `addr`.
    assert_eq!(last(), Some(SnippetGhost { trigger: "adm".to_owned(), typed: 2, text: "admin".to_owned() }));
    strike(&mut session, "d");
    assert_eq!(last().map(|ghost| ghost.text), Some("Москва, [буфер обмена]".to_owned()), "the clipboard is named, not read");
    session.backend.set_clipboard(Some("ул. Ленина"));
    tab(&mut session, false);
    assert_eq!(shown(&session), " ad ad Москва, ул. Ленина", "Tab puts the text in and goes no further");
    assert_eq!(session.backend.stop_watching_enter(), None);
    assert_eq!(last(), None);
    // Backspace takes back a letter, and the text is shown again; a caret move hides it.
    strike(&mut session, " zzz");
    assert_eq!(last(), None, "no abbreviation begins `zzz`");
    session.tap_named("BackSpace");
    assert_eq!(last().map(|ghost| ghost.trigger), Some("zz".to_owned()));
    session.tap_named("Left");
    assert_eq!(last(), None);
    // A password field, or letters before it: nothing shown.
    session.backend.set_text(Vec::new());
    session.backend.set_caret(0);
    session.pointer();
    session.backend.set_sensitive(true);
    strike(&mut session, " ad");
    assert_eq!(last(), None);
    session.backend.set_sensitive(false);
    session.pointer();
    strike(&mut session, " pad");
    assert_eq!(last(), None, "inside a word");
    strike(&mut session, " ad");
    assert!(last().is_some(), "shown again");
    // Abbreviations turned off as it is shown, KeySwitch's own window: nothing shown.
    session.core.settings.write(GENERAL_SNIPPETS, false, false).expect("in memory");
    session.tap_named("BackSpace");
    assert_eq!(last(), None);
    session.core.settings.write(GENERAL_SNIPPETS, true, false).expect("in memory");
    session.backend.set_own(true);
    strike(&mut session, " ad");
    assert_eq!(last(), None);
    session.backend.set_own(false);
    // After a click the field says whether a word begins there, read once for the place.
    session.backend.set_text("x ".chars().collect());
    session.backend.set_caret(2);
    session.pointer();
    strike(&mut session, "ad");
    assert_eq!(last().map(|ghost| ghost.typed), Some(2));
    strike(&mut session, "d");
    assert_eq!(last().map(|ghost| ghost.trigger), Some("addr".to_owned()));
    session.backend.set_text("xp".chars().collect());
    session.backend.set_caret(2);
    session.pointer();
    strike(&mut session, "ad");
    assert_eq!(last(), None, "a word goes on there");
    // Read again for another place: after an opening bracket, then where the keys were taken back to.
    session.backend.set_text("x ".chars().collect());
    session.backend.set_caret(2);
    session.pointer();
    strike(&mut session, "(ad");
    assert!(last().is_some());
    for _ in 0..3 {
        session.tap_named("BackSpace");
    }
    strike(&mut session, "ad");
    assert!(last().is_some());
    // An abbreviation that starts with a sign is shown wherever it is typed.
    strike(&mut session, " ;s");
    assert_eq!(last().map(|ghost| ghost.trigger), Some(";sig".to_owned()));
    // Shift+Tab is no Tab that takes it. A Tab the window has goes to another field: each of these in a field of its own.
    strike(&mut session, " zz");
    assert!(last().is_some());
    tab(&mut session, true);
    assert!(session.backend.stop_watching_enter().is_some(), "Shift+Tab goes on");
    assert_eq!(last(), None);
    bundle.give_back(session);
    // A text that cannot go in now leaves the Tab to do what it does.
    let mut refused = field(&mut bundle, &snippets, 0);
    refused.core.settings.write(GENERAL_SNIPPETS_GHOST, true, false).expect("in memory");
    strike(&mut refused, " ad");
    refused.backend.set_text("other".chars().collect());
    refused.backend.set_caret(5);
    tab(&mut refused, false);
    assert!(refused.backend.stop_watching_enter().is_some(), "the field shows other text: Tab goes on");
    bundle.give_back(refused);
    // A text that fails as it goes in drops the Tab, as a correction that failed drops an Enter.
    let mut failing = field(&mut bundle, &snippets, 0);
    failing.core.settings.write(GENERAL_SNIPPETS_GHOST, true, false).expect("in memory");
    failing.core.settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, true, false).expect("in memory");
    strike(&mut failing, " ad");
    failing.recovers = true;
    failing.backend.set_failing(true);
    tab(&mut failing, false);
    assert_eq!(failing.backend.stop_watching_enter(), None, "the Tab is dropped");
    failing.backend.set_failing(false);
    bundle.give_back(failing);
    // With no text shown, Tab goes on as it would.
    let mut plain = field(&mut bundle, &snippets, 0);
    plain.core.settings.write(GENERAL_SNIPPETS_GHOST, true, false).expect("in memory");
    strike(&mut plain, " x");
    tab(&mut plain, false);
    assert!(plain.backend.stop_watching_enter().is_some(), "Tab goes on");
    bundle.give_back(plain);
    bundle.clean();
}

#[test]
fn a_selected_text_becomes_an_abbreviation_named_by_its_first_letters() {
    let mut bundle = Bundle::load(None);
    let snippets = store(&[("пож", "пожар")]);
    let mut session = field(&mut bundle, &snippets, 0);
    let added: Arc<std::sync::Mutex<Vec<AddedSnippet>>> = Arc::default();
    let record = added.clone();
    session.core.shared.subscribe_snippet_added(Arc::new(move |snippet| record.lock().expect("not poisoned").push(snippet.clone())));
    let command = command_of_hotkey(HOTKEY_SELECTION_SNIPPET).expect("a selection hotkey");
    assert_eq!((command, command.as_str()), (SelectionCommand::Snippet, "snippet"));
    session.backend.set_selection(Some("\r\nПожалуйста, подождите\r\nминуту\n"));
    session.core.run_selection_command(command);
    let made = added.lock().expect("not poisoned").pop().expect("added");
    // `по` is a word and `пож` is taken.
    assert_eq!((made.trigger.as_str(), made.text.as_str()), ("пожа", "Пожалуйста, подождите\nминуту"));
    assert_eq!(made.names, ["по", "пож", "пожа", "пожал"]);
    assert_eq!(status(&session), ("Сокращение добавлено".to_owned(), String::new()));
    assert_eq!(shown(&session), "", "nothing typed over the selection");
    let renamed = made.renamed("пожал").expect("free");
    assert!(snippets.has("пожал") && !snippets.has("пожа"));
    assert!(made.renamed("пожал").is_err(), "the old name is gone");
    assert!(renamed.remove().expect("written") && !renamed.remove().expect("written"));
    assert_eq!(format!("{renamed:?}"), "AddedSnippet { trigger: \"пожал\", names: [\"по\", \"пож\", \"пожа\", \"пожал\"], .. }");
    assert_ne!(renamed, made);
    assert_eq!(made, made.clone());
    let elsewhere = AddedSnippet::new(&Snippet::new("пожа", "Пожалуйста, подождите\nминуту"), made.names.clone(), Arc::new(SnippetStore::in_memory()));
    assert_ne!(made, elsewhere, "the same, kept in another list");
    let other_text = AddedSnippet::new(&Snippet::new("пожа", "иначе"), made.names.clone(), snippets.clone());
    let other_names = AddedSnippet::new(&Snippet::new("пожа", "Пожалуйста, подождите\nминуту"), Vec::new(), snippets.clone());
    assert!(made != other_text && made != other_names);
    // Nothing to name it by, nothing selected, a selection of line breaks, a failure: the user is told.
    for (selection, message) in [
        (Some("→ 1"), SNIPPET_UNNAMED),
        (None, "Нет выделенного текста"),
        (Some("\n\n"), "Нет выделенного текста"),
    ] {
        session.backend.set_selection(selection);
        session.core.run_selection_command(command);
        assert_eq!(status(&session).0, message);
    }
    session.backend.set_selection(Some("text"));
    session.backend.set_release_failing(true);
    session.core.run_selection_command(command);
    assert_eq!(status(&session).0, "Выделение не прочитано · сокращение не добавлено");
    session.backend.set_release_failing(false);
    session.core.settings.write(ENABLED, false, false).expect("in memory");
    session.core.run_selection_command(command);
    assert_eq!(status(&session).0, "Выделение не изменено: KeySwitch на паузе");
    assert!(added.lock().expect("not poisoned").is_empty());
    bundle.give_back(session);
    bundle.clean();
}
