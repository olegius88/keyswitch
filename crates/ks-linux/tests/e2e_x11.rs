//! The real thing on X11: a GTK entry, keys through XTEST, RECORD into the engine, the correction through XTEST back.
//! Runs under `packaging/e2e.sh`, with `KS_E2E` set in a private X server; otherwise it says so and passes.
#![expect(clippy::disallowed_types, clippy::disallowed_macros, clippy::disallowed_methods, reason = "temporary: these tests still build and read their JSON as untyped trees; step 7 of the strict-json plan types them and removes this")]

use ks_cast::To as _;
mod support;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gtk::prelude::*;
use ks_backend::InputBackend;
use ks_config::config::SettingsStore;
use ks_config::constants::{DETECTION_CONVERT_LAST_KEY, DETECTION_ENGLISH_KEY, DETECTION_RUSSIAN_KEY, ENABLED, GENERAL_HINTS, GENERAL_SNIPPETS, GENERAL_SNIPPETS_GHOST, GENERAL_SNIPPETS_INSTANT};
use ks_config::history::HistoryStore;
use ks_config::learning::LearningStore;
use ks_config::snippets::SnippetStore;
use ks_engine::rule_editor::{RuleDraft, build_rule, draft_from_prompt};
use ks_engine::{KeySwitchEngine, LearningPrompt};
use ks_linux::desktop_backend::DesktopBackend;
use ks_linux::gtk_app::prompt_anchor;
use ks_linux::gtk_hint::{HintCalls, HintClicked, HintDriver, HintScreen};
use ks_linux::gtk_model::prompt_position;
use ks_linux::gtk_prompt::{LearningPromptWindow, PromptAnchor, PromptCallbacks, RuleCallbacks, RuleEditorWindow};
use ks_linux::linux_app::{engine_builder, new_backend};
use ks_linux::pointer_x11::X11Pointer;
use ks_ui::pointer_aside::PointerDesktop as _;
use ks_ui::hints::{Click, EngineInput, HINT_UNDO_REMEMBERED_LABEL, Hints, Moment, REMEMBERED_HINT_ID, RUNNING_PLATFORM, subscribe};
use serde_json::json;
use support::{Case, IDLE_PAUSE, POLL, SETTLE, CONTEXT_RESOLUTION, Typer, entry_window, pump, pump_until, start_window_manager, WINDOW_MANAGER, STARTUP, judge, GRACE, INTER_CASE, PAUSE_KEYSYM, RETURN_KEYSYM, ESCAPE_KEYSYM, BACKSPACE_KEYSYM, LEARNING_CONFIRMATION, MENU_LAYOUT, EARLY_SETUP, SLOW_CHARACTER, SHIFT_L_KEYSYM, SHIFT_R_KEYSYM, CONTROL_R_KEYSYM, TAB_KEYSYM, dbus_call};

const CASES: [Case; 16] = [
    Case("EN pause correction", 0, "ghbdtn", "привет", 1, IDLE_PAUSE),
    Case("RU keys to English", 1, "hello ", "hello ", 0, SETTLE),
    Case("punctuation key is a Russian letter", 0, ",fpf ", "база ", 1, SETTLE),
    Case("return to EN before punctuation test", 1, "hello ", "hello ", 0, SETTLE),
    Case("ambiguous punctuation keeps its glyph after idle", 0, "ghbdtn,", "привет,", 1, IDLE_PAUSE),
    Case("manual layout switch protects next word", 0, "ghbdtn ", "ghbdtn ", 0, SETTLE),
    Case("manual protection is consumed once", 0, "ghbdtn ", "привет ", 1, SETTLE),
    // A lone two-letter word has no observable intent: it waits for its neighbour, and the two are decided together.
    Case("short Russian word switches to English with its neighbour", 1, "if hello ", "if hello ", 0, CONTEXT_RESOLUTION),
    Case("manual Russian selection protects short word", 1, "if ", "ша ", 1, SETTLE),
    Case("short-word protection is consumed once", 1, "if hello ", "if hello ", 0, CONTEXT_RESOLUTION),
    Case("context resolves a short word with the next word", 0, "e 'njuj ", "у этого ", 1, CONTEXT_RESOLUTION),
    Case("return to EN before internal punctuation", 1, "hello ", "hello ", 0, SETTLE),
    Case("learned boundaries keep the internal comma key", 0, "ghj,ktvf ", "проблема ", 1, SETTLE),
    Case("return to EN before isolated punctuation", 1, "hello ", "hello ", 0, SETTLE),
    Case("isolated dot stays literal after idle", 0, ".", ".", 0, IDLE_PAUSE),
    // The English layout was on for that word alone: at the space the Russian one is on again.
    Case("the Russian layout after an English word", 1, "gjcnfdm docker ", "поставь docker ", 1, SETTLE),
];
const EXPECTED_HISTORY: [(&str, &str); 14] = [
    ("ghbdtn", "привет"),
    ("руддщ", "hello"),
    (",fpf", "база"),
    ("руддщ", "hello"),
    ("ghbdtn", "привет"),
    ("ghbdtn", "привет"),
    ("ша руддщ", "if hello"),
    ("ша руддщ", "if hello"),
    // A lone letter typed in one burst with its neighbour waits for it, and the history holds the joint phrase.
    ("e 'njuj", "у этого"),
    ("руддщ", "hello"),
    ("ghj,ktvf", "проблема"),
    ("руддщ", "hello"),
    ("вщслук", "docker"),
    ("hello", "руддщ"),
];

const OFFER_POSITION: i32 = 100;
/// Between the two taps of a double tap, as a person makes one.
const DOUBLE_TAP_GAP: u64 = 150;
/// The longest a hint takes to appear after a correction: the typing settles for a second, then the next timer tick.
const HINT_APPEARS: u64 = 3000;
/// How long a window manager takes to focus a window.
const FOCUS_ARRIVES: u64 = 3000;
const HINT_WINDOW_TITLE: &str = ks_linux::gtk_model::HINT_WINDOW_TITLE;
/// A key no test types, and a letter no key of `us,ru` has.
const SCROLL_LOCK_KEYSYM: u32 = 0xff14;
const SSHARP_KEYSYM: u32 = 0xdf;
/// The private screen, and how far from its place a window manager may leave a window it has moved.
const SCREEN_WIDTH: i32 = 1280;
const SCREEN_HEIGHT: i32 = 800;
const PLACE_TOLERANCE: i32 = 3;
/// The caret-hint's button that says it was understood.
const HINT_OK: &str = ks_ui::hints::HINT_OK_LABEL;

enum Posted {
    Prompt(Option<LearningPrompt>),
    Rule(LearningPrompt),
}

/// What this program puts on the clipboard before the abbreviations that paste.
const COPIED: &str = "из буфера";

/// The text on the clipboard, as another program reads it: the main loop runs until the answer comes.
fn clipboard_text(clipboard: &gtk::gdk::Clipboard) -> Result<String, String> {
    let read: Rc<RefCell<Option<Result<String, String>>>> = Rc::default();
    let slot = read.clone();
    clipboard.read_text_async(None::<&gtk::gio::Cancellable>, move |result| {
        *slot.borrow_mut() = Some(result.map(|text| text.map_or_default(String::from)).map_err(|error| error.to_string()));
    });
    pump_until(GRACE, || read.borrow().is_some());
    read.take().unwrap_or_else(|| Err("the clipboard did not answer".to_owned()))
}

fn history_of(history: &HistoryStore) -> Vec<(String, String)> {
    history.read(None).into_iter().map(|item| (item.original, item.replacement)).collect()
}

fn run() -> Result<(), String> {
    gtk::init().map_err(|error| error.to_string())?;
    let folder = std::env::temp_dir().join(format!("keyswitch-e2e-x11-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let result = scenario(&folder);
    let _ = std::fs::remove_dir_all(&folder);
    result
}

fn scenario(folder: &std::path::Path) -> Result<(), String> {
    let settings = Arc::new(SettingsStore::new(Some(folder.join("config.json"))));
    let set = |name: &str, value: serde_json::Value| settings.set(name, value, false).map_err(|error| format!("{error:?}"));
    set("general.keep_history", json!(true))?;
    // The burst-typed cases have no gaps between keys; prefix switching has its own slowly typed case at the end.
    set("detection.early_switch", json!(false))?;
    set("diagnostics.technical_logging", json!(true))?;
    let history = Arc::new(HistoryStore::new(Some(folder.join("history.jsonl")), 200));
    let learning = Arc::new(LearningStore::new(Some(folder.join("learning.json")), None).map_err(|error| format!("{error:?}"))?);
    let backend = new_backend();
    let group_backend = backend.clone();
    let group = move || group_backend.current_group().unwrap_or(-1);
    let snippets = Arc::new(SnippetStore::in_memory());
    let engine: Arc<KeySwitchEngine> = Arc::new(engine_builder(settings.clone(), history.clone(), backend.clone(), backend.process_for_window(), learning.clone(), snippets.clone())().map_err(|error| error.to_string())?);
    let modes: Arc<Mutex<Vec<String>>> = Arc::default();
    {
        let modes = modes.clone();
        engine.subscribe_corrections(Arc::new(move |plan: &ks_engine::CorrectionPlan| modes.lock().expect("the modes").push(plan.mode.to_string())));
    }
    let typer = Typer::new()?;
    let application = gtk::Application::builder().application_id("io.github.olegius88.KeySwitchSourceE2E").build();
    application.register(None::<&gtk::gio::Cancellable>).map_err(|error| error.to_string())?;
    let (window, entry) = entry_window("KeySwitch E2E");

    let posted: Arc<Mutex<VecDeque<Posted>>> = Arc::default();
    {
        let posted = posted.clone();
        engine.subscribe_learning_prompts(Arc::new(move |prompt: Option<&LearningPrompt>| posted.lock().expect("the queue").push_back(Posted::Prompt(prompt.cloned()))));
    }
    {
        let posted = posted.clone();
        engine.subscribe_rule_requests(Arc::new(move |prompt: &LearningPrompt| posted.lock().expect("the queue").push_back(Posted::Rule(prompt.clone()))));
    }
    let prompt_window = {
        let (confirm, dismiss) = (engine.clone(), engine.clone());
        let (position, restore) = (backend.clone(), backend.clone());
        LearningPromptWindow::new(
            &application,
            PromptCallbacks {
                confirm: Box::new(move |prompt| confirm.confirm_learning_prompt(Some(prompt))),
                dismiss: Box::new(move |prompt| dismiss.dismiss_learning_prompt(Some(prompt))),
                position: Box::new(move |window, x, y| position.position_window(window, x, y)),
                restore: Box::new(move |window| restore.restore_window(window)),
            },
        )
    };
    let rule_windows: Rc<RefCell<Vec<RuleEditorWindow>>> = Rc::default();
    let offer_window: Rc<Cell<Option<i64>>> = Rc::default();
    let drain = {
        let (posted, engine, backend, application, rule_windows, offer_window) = (posted.clone(), engine.clone(), backend.clone(), application.clone(), rule_windows.clone(), offer_window.clone());
        let prompt_window = &prompt_window;
        move || {
            loop {
                let Some(item) = posted.lock().expect("the queue").pop_front() else { break };
                match item {
                    Posted::Prompt(None) => prompt_window.hide_prompt(),
                    Posted::Prompt(Some(prompt)) => {
                        // As the application does: the offer remembers the window the user typed in.
                        let window = backend.focused_window().map(|focus| focus.window);
                        prompt_window.show_prompt(prompt, Some(PromptAnchor { x: OFFER_POSITION, y: OFFER_POSITION, window }));
                    }
                    Posted::Rule(prompt) => {
                        let (accepting, focusing, restoring) = (engine.clone(), engine.clone(), backend.clone());
                        let window = offer_window.get();
                        let editor = RuleEditorWindow::new(
                            &application,
                            draft_from_prompt(&prompt),
                            RuleCallbacks {
                                accept: Box::new(move |draft: &RuleDraft| {
                                    let built = build_rule(draft).map_err(|error| error.to_string());
                                    match built.and_then(|rule| accepting.add_learning_rule(rule, None, &draft.application).map_err(|error| error.to_string())) {
                                        Ok(_) => String::new(),
                                        Err(error) => error,
                                    }
                                }),
                                closed: Box::new(move || {
                                    restoring.restore_window(window);
                                }),
                                focused: Box::new(move |opened| focusing.set_rule_editor_open(opened)),
                            },
                        );
                        editor.present();
                        rule_windows.borrow_mut().push(editor);
                    }
                }
            }
        }
    };
    // What the engine posts for the hints, handed to the driver that is on trial.
    let hint_inputs: Arc<Mutex<VecDeque<EngineInput<PromptAnchor>>>> = Arc::default();
    let driver: Rc<RefCell<Option<Rc<HintDriver>>>> = Rc::default();
    let settle = |milliseconds: u64| {
        let deadline = Instant::now() + std::time::Duration::from_millis(milliseconds);
        while Instant::now() < deadline {
            pump(10);
            drain();
            drain_hints(&hint_inputs, &driver);
        }
    };

    engine.start().map_err(|error| format!("{error:?}"))?;
    let original_group = group();
    settle(STARTUP);
    let prepare = |selected: i32, keys: &str| -> Result<(), String> {
        backend.switch_group(selected).map_err(|error| format!("{error:?}"))?;
        entry.grab_focus();
        typer.clear_field()?;
        typer.type_keys(keys)
    };
    let outcome = (|| -> Result<(), String> {
        for case in &CASES {
            prepare(case.1, case.2)?;
            let judged = judge(&entry, &group, case, GRACE);
            println!("  engine={:?}", engine.snapshot().last_action);
            judged?;
            settle(INTER_CASE);
        }
        // A double press: the first converts the word, the second offers a rule.
        prepare(0, "hello")?;
        typer.tap_keysym(PAUSE_KEYSYM)?;
        typer.tap_keysym(PAUSE_KEYSYM)?;
        settle(SETTLE);
        if entry.text() != "руддщ" || group() != 1 || engine.learning_prompt().is_none() || !prompt_window.is_visible() {
            return Err(format!("learning prompt: text={:?} group={} visible={}", entry.text().as_str(), group(), prompt_window.is_visible()));
        }
        offer_window.set(prompt_window.anchor_window());
        typer.tap_keysym(RETURN_KEYSYM)?;
        settle(LEARNING_CONFIRMATION);
        // Enter on the offer opened the rule window, filled in; nothing is stored before OK.
        {
            let windows = rule_windows.borrow();
            if windows.len() != 1 || windows[0].current_draft().pattern != "hello" || engine.learning().count() != 0 || engine.learning_prompt().is_some() {
                return Err(format!("rule window: windows={} rules={:?}", windows.len(), engine.learning().rules()));
            }
        }
        typer.tap_keysym(RETURN_KEYSYM)?;
        settle(LEARNING_CONFIRMATION);
        if engine.learning_prompt().is_some() || engine.learning().forced_target(0, "hello") != Some(1) || prompt_window.is_visible() {
            return Err("the rule was not stored by OK".to_owned());
        }
        prepare(0, "hello ")?;
        settle(SETTLE);
        if entry.text() != "hello " || group() != 0 {
            return Err(format!("manual override of a learned rule: text={:?} group={}", entry.text().as_str(), group()));
        }
        entry.grab_focus();
        typer.clear_field()?;
        typer.type_keys("hello ")?;
        settle(SETTLE);
        if entry.text() != "руддщ " || group() != 1 {
            return Err(format!("learned rule: text={:?} group={}", entry.text().as_str(), group()));
        }
        let actual = history_of(&history);
        let wanted: Vec<(String, String)> = EXPECTED_HISTORY.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect();
        if actual != wanted {
            return Err(format!("history: {actual:?}"));
        }
        if !engine.select_alternate_group() {
            return Err(format!("menu layout: {:?}", engine.snapshot().last_error));
        }
        settle(MENU_LAYOUT);
        if group() != 0 || engine.snapshot().current_group != 0 {
            return Err(format!("menu layout: backend={} engine={}", group(), engine.snapshot().current_group));
        }
        println!("MENU_LAYOUT_SELECTION_E2E_OK");
        settle(INTER_CASE);
        set("detection.context_policy", json!("assist"))?;
        set("detection.early_switch", json!(true))?;
        // The menu selection protects exactly one word; spend it on a word that stays English anyway, then type slowly.
        prepare(0, "hello ")?;
        settle(EARLY_SETUP);
        modes.lock().expect("the modes").clear();
        for character in "ghbd".chars() {
            typer.type_keys(&character.to_string())?;
            settle(SLOW_CHARACTER);
        }
        settle(SETTLE);
        if entry.text() != "hello прив" || group() != 1 {
            return Err(format!("prefix assist: text={:?} modes={:?}", entry.text().as_str(), modes.lock().expect("the modes")));
        }
        println!("PREFIX_ASSIST_MID_WORD_E2E_OK");
        for character in "tn ".chars() {
            typer.type_keys(&character.to_string())?;
            settle(SLOW_CHARACTER);
        }
        settle(SETTLE);
        let entries = history_of(&history);
        let last = entries.last().cloned();
        println!("early_switch text={:?} group={} modes={:?} last={last:?}", entry.text().as_str(), group(), modes.lock().expect("the modes"));
        if entry.text() != "hello привет " || group() != 1 || !modes.lock().expect("the modes").iter().any(|mode| mode == "early") || last != Some(("ghbdtn".to_owned(), "привет".to_owned())) || entries.len() != EXPECTED_HISTORY.len() + 1 {
            return Err("early switch".to_owned());
        }
        println!("EARLY_SWITCH_E2E_OK");
        // Shift is held to the end of a word in capitals: its first letters are put right under it, and the rest of them go on in capitals.
        typer.hold_keysym(SHIFT_L_KEYSYM, true)?;
        for character in "sele".chars() {
            typer.type_keys(&character.to_string())?;
            settle(SLOW_CHARACTER);
        }
        settle(SETTLE);
        let held = entry.text();
        typer.type_keys("ct")?;
        typer.hold_keysym(SHIFT_L_KEYSYM, false)?;
        typer.type_keys(" ")?;
        settle(SETTLE);
        if (held.as_str(), entry.text().as_str()) != ("hello привет SELE", "hello привет SELECT ") {
            return Err(format!("a word in capitals under its Shift: {held:?} then {:?}", entry.text().as_str()));
        }
        println!("CAPITALS_UNDER_SHIFT_E2E_OK");
        // The layout switch key: a lone Left Shift switches the layout and keeps the next word as typed; Right Shift,
        // Shift held over a letter and the setting turned off switch nothing.
        set("detection.early_switch", json!(false))?;
        set("detection.layout_switch_key", json!("Shift_L"))?;
        prepare(1, "")?;
        settle(INTER_CASE);
        typer.tap_keysym(SHIFT_L_KEYSYM)?;
        settle(MENU_LAYOUT);
        if group() != 0 || engine.snapshot().current_group != 0 {
            return Err(format!("layout key: backend={} engine={}", group(), engine.snapshot().current_group));
        }
        typer.type_keys("ghbdtn ")?;
        settle(SETTLE);
        typer.tap_keysym(SHIFT_R_KEYSYM)?;
        typer.hold_keysym(SHIFT_L_KEYSYM, true)?;
        typer.type_keys("a")?;
        typer.hold_keysym(SHIFT_L_KEYSYM, false)?;
        set("detection.layout_switch_key", json!(""))?;
        typer.tap_keysym(SHIFT_L_KEYSYM)?;
        settle(SETTLE);
        if entry.text() != "ghbdtn A" || group() != 0 {
            return Err(format!("layout key: text={:?} group={}", entry.text().as_str(), group()));
        }
        println!("LAYOUT_KEY_TAP_E2E_OK");
        // The conversion key: a lone Right Ctrl converts the word just typed, as Pause does, and a second tap right after
        // offers a rule for it; Right Ctrl held over another key converts nothing. The word is not `hello`, which a rule of
        // the phase above converts by itself.
        let convert_key = |key: &str| settings.write(DETECTION_CONVERT_LAST_KEY, key.to_owned(), false).map_err(|error| format!("{error:?}"));
        convert_key("Control_R")?;
        prepare(0, "world")?;
        typer.tap_keysym(CONTROL_R_KEYSYM)?;
        settle(SETTLE);
        if (entry.text().as_str(), group()) != ("цщкдв", 1) {
            return Err(format!("conversion key: text={:?} group={}", entry.text().as_str(), group()));
        }
        prepare(0, "world")?;
        typer.tap_keysym(CONTROL_R_KEYSYM)?;
        settle(DOUBLE_TAP_GAP);
        typer.tap_keysym(CONTROL_R_KEYSYM)?;
        settle(SETTLE);
        if (entry.text().as_str(), group()) != ("цщкдв", 1) || engine.learning_prompt().is_none() {
            return Err(format!("conversion key twice: text={:?} group={} offered={}", entry.text().as_str(), group(), engine.learning_prompt().is_some()));
        }
        typer.tap_keysym(ESCAPE_KEYSYM)?;
        settle(LEARNING_CONFIRMATION);
        typer.hold_keysym(CONTROL_R_KEYSYM, true)?;
        typer.type_keys("c")?;
        typer.hold_keysym(CONTROL_R_KEYSYM, false)?;
        settle(SETTLE);
        if (entry.text().as_str(), group()) != ("цщкдв", 1) || engine.learning_prompt().is_some() {
            return Err(format!("conversion key with a letter: text={:?} group={} offered={}", entry.text().as_str(), group(), engine.learning_prompt().is_some()));
        }
        convert_key("")?;
        println!("CONVERT_KEY_TAP_E2E_OK");
        // The English and Russian keys: a lone tap turns its own layout on, a second tap keeps it, and the word typed
        // after a tap stays as typed, as after a layout picked by hand.
        let language_keys = |english: &str, russian: &str| -> Result<(), String> {
            settings.write(DETECTION_ENGLISH_KEY, english.to_owned(), false).map_err(|error| format!("{error:?}"))?;
            settings.write(DETECTION_RUSSIAN_KEY, russian.to_owned(), false).map_err(|error| format!("{error:?}"))
        };
        language_keys("Shift_L", "Control_R")?;
        prepare(0, "")?;
        settle(INTER_CASE);
        for (key, wanted) in [(CONTROL_R_KEYSYM, 1), (CONTROL_R_KEYSYM, 1), (SHIFT_L_KEYSYM, 0), (SHIFT_L_KEYSYM, 0)] {
            typer.tap_keysym(key)?;
            settle(MENU_LAYOUT);
            if group() != wanted || engine.snapshot().current_group != i64::from(wanted) {
                return Err(format!("language key: backend={} engine={} wanted {wanted}", group(), engine.snapshot().current_group));
            }
        }
        typer.type_keys("ghbdtn ")?;
        settle(SETTLE);
        if (entry.text().as_str(), group()) != ("ghbdtn ", 0) {
            return Err(format!("language key, the word after: text={:?} group={}", entry.text().as_str(), group()));
        }
        language_keys("", "")?;
        println!("LANGUAGE_KEYS_E2E_OK");
        // The Shift keys of a new installation: either Shift switches the layout, two quick taps convert the word as Pause
        // does (the layout ends where Pause leaves it), both Shifts together pause the automatic switching and resume it.
        set("detection.layout_switch_key", json!("Shift"))?;
        set("detection.double_tap_converts", json!(true))?;
        set("detection.both_shifts_toggle", json!(true))?;
        prepare(0, "")?;
        settle(INTER_CASE);
        typer.tap_keysym(SHIFT_R_KEYSYM)?;
        settle(SETTLE);
        if group() != 1 {
            return Err(format!("either Shift: group={}", group()));
        }
        prepare(0, "ghbdtn")?;
        settle(INTER_CASE);
        typer.tap_keysym(SHIFT_L_KEYSYM)?;
        settle(DOUBLE_TAP_GAP);
        typer.tap_keysym(SHIFT_L_KEYSYM)?;
        settle(SETTLE);
        if (entry.text().as_str(), group()) != ("привет", 1) {
            return Err(format!("double Shift: text={:?} group={}", entry.text().as_str(), group()));
        }
        let both = |enabled: bool| -> Result<(), String> {
            typer.hold_keysym(SHIFT_L_KEYSYM, true)?;
            typer.hold_keysym(SHIFT_R_KEYSYM, true)?;
            typer.hold_keysym(SHIFT_R_KEYSYM, false)?;
            typer.hold_keysym(SHIFT_L_KEYSYM, false)?;
            settle(SETTLE);
            if settings.read(ENABLED) == Some(enabled) { Ok(()) } else { Err(format!("both Shifts: enabled={:?}, wanted {enabled}", settings.read(ENABLED))) }
        };
        both(false)?;
        both(true)?;
        // A system that switches the layout on both Shifts itself (XKB `grp:shifts_toggle`) keeps that chord: the layout
        // switches, the automatic switching stays on, and the settings window would say why.
        let options = |option: &str| -> Result<(), String> {
            let status = std::process::Command::new("setxkbmap").args(["-layout", "us,ru", "-option", "", "-option", option]).status().map_err(|error| error.to_string())?;
            settle(SETTLE);
            if status.success() { Ok(()) } else { Err(format!("setxkbmap {option}: {status}")) }
        };
        options("grp:shifts_toggle")?;
        if !backend.system_takes_both_shifts() || ks_linux::system_keys::both_shifts_taken() != Some("переключают раскладку") {
            return Err("the option of the system was not read".to_owned());
        }
        prepare(0, "")?;
        settle(INTER_CASE);
        both(true)?;
        let switched = group();
        options("")?;
        if switched != 1 || backend.system_takes_both_shifts() {
            return Err(format!("both Shifts of the system: group={switched}"));
        }
        set("detection.double_tap_converts", json!(false))?;
        set("detection.both_shifts_toggle", json!(false))?;
        println!("SHIFT_KEYS_E2E_OK");
        if !typer.moved_key_is_read(SCROLL_LOCK_KEYSYM, SSHARP_KEYSYM)? {
            return Err("a key given another symbol is read as before it".to_owned());
        }
        println!("KEYMAP_CHANGE_E2E_OK");
        let names = dbus_call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus.ListNames", &[])?;
        if names.contains("org.freedesktop.portal.Desktop") || names.contains("org.freedesktop.portal.Documents") {
            return Err("GUI tests unexpectedly activated a desktop or document portal".to_owned());
        }
        println!("NO_DOCUMENT_PORTAL_E2E_OK");
        // The text expander: a line typed in its layouts, the clipboard's text and lines pasted, and the clipboard, which this
        // program holds with its own text meanwhile, holding that text again after each paste.
        settings.write(GENERAL_SNIPPETS, true, false).map_err(|error| format!("{error:?}"))?;
        // The fields are this program's own: abbreviations go into them as into the test field of the settings window.
        engine.set_test_field_focused(true);
        for (trigger, text) in [(";sig", "Привет, мир"), (";clip", "<{clipboard}>"), (";addr", "Строка 1\nСтрока 2")] {
            snippets.save(None, trigger, text).map_err(|error| error.to_string())?;
        }
        let clipboard = gtk::gdk::Display::default().ok_or("no display")?.clipboard();
        clipboard.set_text(COPIED);
        // The clipboard comes back half a second after the paste, and every question the program asks of this one about
        // its clipboard waits for this main loop: the text on screen comes first, the clipboard a moment later.
        let copied_kept = |what: &str| -> Result<(), String> {
            let deadline = Instant::now() + std::time::Duration::from_millis(GRACE);
            loop {
                let text = clipboard_text(&clipboard)?;
                if text == COPIED {
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    return Err(format!("{what}: the clipboard holds {text:?}"));
                }
                settle(POLL);
            }
        };
        prepare(0, ";sig ")?;
        settle(SETTLE);
        if (entry.text().as_str(), group()) != ("Привет, мир ", 0) {
            return Err(format!("typed abbreviation: text={:?} group={} {:?}", entry.text().as_str(), group(), engine.snapshot().last_error));
        }
        prepare(0, ";clip ")?;
        settle(SETTLE);
        if entry.text() != format!("<{COPIED}> ") {
            return Err(format!("{{clipboard}}: text={:?} {:?}", entry.text().as_str(), engine.snapshot().last_error));
        }
        copied_kept("{clipboard}")?;
        // The next key goes down before the space comes up: it stands after the text, and the text is the abbreviation's own.
        prepare(0, ";clip")?;
        settle(SETTLE);
        typer.roll(' ', 'z')?;
        settle(SETTLE);
        if entry.text() != format!("<{COPIED}> z") {
            return Err(format!("a key typed over the end of {{clipboard}}: text={:?} {:?}", entry.text().as_str(), engine.snapshot().last_error));
        }
        copied_kept("a key typed over the end of {clipboard}")?;
        // Lines in a field of several lines, typed in either layout: Ctrl+V goes in the layout the window has.
        let view = gtk::TextView::new();
        window.set_child(Some(&view));
        view.grab_focus();
        settle(INTER_CASE);
        for selected in [0, 1] {
            backend.switch_group(selected).map_err(|error| format!("{error:?}"))?;
            view.buffer().set_text("");
            typer.type_keys(";addr ")?;
            settle(SETTLE);
            let buffer = view.buffer();
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            if (text.as_str(), group()) != ("Строка 1\nСтрока 2 ", selected) {
                return Err(format!("lines in group {selected}: text={:?} group={} {:?}", text.as_str(), group(), engine.snapshot().last_error));
            }
            copied_kept("lines")?;
        }
        window.set_child(Some(&entry));
        entry.grab_focus();
        settle(INTER_CASE);
        // The text shown at the caret goes in for a Tab the window never gets, in either layout: the server's grab of Tab
        // follows the text, and RECORD still tells of the key.
        settings.write(GENERAL_SNIPPETS_GHOST, true, false).map_err(|error| format!("{error:?}"))?;
        for selected in [0, 1] {
            prepare(selected, ";si")?;
            settle(SETTLE);
            // A Tab the window got would move its focus on.
            let focus = entry.has_focus();
            typer.tap_keysym(TAB_KEYSYM)?;
            settle(SETTLE);
            if (entry.text().as_str(), entry.has_focus()) != ("Привет, мир", focus) {
                return Err(format!("Tab in group {selected}: text={:?} focus={} {:?}", entry.text().as_str(), entry.has_focus(), engine.snapshot().last_error));
            }
        }
        settings.write(GENERAL_SNIPPETS_GHOST, false, false).map_err(|error| format!("{error:?}"))?;
        // An abbreviation goes in at its last key, with nothing after it.
        settings.write(GENERAL_SNIPPETS_INSTANT, true, false).map_err(|error| format!("{error:?}"))?;
        prepare(0, ";sig")?;
        settle(SETTLE);
        if entry.text() != "Привет, мир" {
            return Err(format!("at its last key: text={:?} {:?}", entry.text().as_str(), engine.snapshot().last_error));
        }
        settings.write(GENERAL_SNIPPETS_INSTANT, false, false).map_err(|error| format!("{error:?}"))?;
        engine.set_test_field_focused(false);
        settings.write(GENERAL_SNIPPETS, false, false).map_err(|error| format!("{error:?}"))?;
        println!("TEXT_EXPANDER_E2E_OK");
        // A hint over the field the user types in, with no window manager and then with one: a real correction brings it,
        // and the keys, the Enter and the layout go on as if it were not there.
        set("detection.layout_switch_key", json!(""))?;
        hint_inputs.lock().expect("the queue").clear();
        let desktop = DesktopBackend {
            input: backend.clone(),
            process_for_window: backend.process_for_window(),
            position_window: {
                let placer = backend.clone();
                Arc::new(move |_, window, x, y| placer.position_window(window, x, y))
            },
            wayland: false,
            watch_keys: Arc::new(|_| {}),
        };
        let wants_anchor = Arc::new(AtomicBool::new(true));
        let inputs = hint_inputs.clone();
        subscribe(&engine.shared, wants_anchor, Arc::new(move || prompt_anchor(&desktop)), Arc::new(move |input| inputs.lock().expect("the queue").push_back(input)));
        let activated: Rc<Cell<u32>> = Rc::default();
        entry.connect_activate({
            let activated = activated.clone();
            move |_| activated.set(activated.get() + 1)
        });
        let stand = HintStand { folder, settings: &settings, application: &application, engine: &engine, backend: &backend, typer: &typer, entry: &entry, group: &group, activated: &activated };
        hint_over_the_field(&stand, "alone", &driver, &settle)?;
        println!("HINT_KEEPS_THE_KEYBOARD_E2E_OK");
        remembered_word_at_the_caret(&stand, &driver, &settle)?;
        println!("REMEMBERED_WORD_E2E_OK");
        pointer_moved_in_a_word(&stand, &settle)?;
        println!("POINTER_MOVED_IN_A_WORD_E2E_OK");
        let mut manager = start_window_manager(&typer)?;
        let under_manager = window_manager_cases(&stand, &window, &driver, &settle);
        let _ = manager.kill();
        let _ = manager.wait();
        under_manager?;
        Ok(())
    })();
    if original_group >= 0 {
        let _ = backend.switch_group(original_group);
    }
    engine.stop();
    prompt_window.destroy();
    window.destroy();
    outcome
}

fn drain_hints(inputs: &Mutex<VecDeque<EngineInput<PromptAnchor>>>, driver: &RefCell<Option<Rc<HintDriver>>>) {
    loop {
        let Some(input) = inputs.lock().expect("the queue").pop_front() else { break };
        if let Some(driver) = driver.borrow().as_ref() {
            driver.input(input);
        }
    }
}

/// What the hints are tried on.
struct HintStand<'a> {
    folder: &'a std::path::Path,
    settings: &'a Arc<SettingsStore>,
    application: &'a gtk::Application,
    engine: &'a Arc<KeySwitchEngine>,
    backend: &'a Arc<ks_linux::x11_backend::X11Backend>,
    typer: &'a Typer,
    entry: &'a gtk::Entry,
    group: &'a dyn Fn() -> i32,
    activated: &'a Rc<Cell<u32>>,
}

/// The card of the hint on the screen, as a toplevel window of this process.
fn hint_card() -> Option<gtk::Window> {
    gtk::Window::list_toplevels().into_iter().filter_map(|top| top.downcast::<gtk::Window>().ok()).find(|top| top.is_visible() && top.title().is_some_and(|title| title == HINT_WINDOW_TITLE))
}

/// The X11 id of a window of this process.
fn x11_id(window: &gtk::Window) -> Option<u32> {
    window.surface().and_then(|surface| surface.downcast::<gdk_x11::X11Surface>().ok()).and_then(|surface| u32::try_from(surface.xid()).ok())
}

/// A button of a window, by its label.
fn button_with_label(widget: &gtk::Widget, wanted: &str) -> Option<gtk::Button> {
    let mut child = widget.first_child();
    while let Some(next) = child {
        if let Some(button) = next.downcast_ref::<gtk::Button>().filter(|button| button.label().is_some_and(|label| label == wanted)) {
            return Some(button.clone());
        }
        if let Some(found) = button_with_label(&next, wanted) {
            return Some(found);
        }
        child = next.next_sibling();
    }
    None
}

/// The middle of a window's button on the screen.
fn button_centre(window: &gtk::Window, button: &gtk::Button, typer: &Typer) -> Result<(i32, i32), String> {
    let origin = typer.window_origin(x11_id(window).ok_or("the card has no X11 window")?)?;
    let inside = button.compute_point(window, &gtk::graphene::Point::new(button.width().to::<f32>() / 2.0, button.height().to::<f32>() / 2.0)).ok_or("the button is not in the card")?;
    Ok((origin.0 + inside.x().to::<i32>(), origin.1 + inside.y().to::<i32>()))
}

/// A correction brings a hint over the field. The hint keeps nothing of the keyboard: the keys go into the field and switch
/// the layout, Enter is the field's and is not taken for an answer to it, Esc leaves it on the screen, and a click on it gives
/// the keyboard back at once.
fn hint_over_the_field(stand: &HintStand<'_>, name: &str, driver_slot: &RefCell<Option<Rc<HintDriver>>>, settle: &dyn Fn(u64)) -> Result<(), String> {
    let origin = Instant::now();
    // The hints of a version that has run before: no news and no first start to wait behind.
    let data = stand.folder.join(format!("hints-{name}"));
    std::fs::create_dir_all(&data).map_err(|error| error.to_string())?;
    std::fs::write(data.join("hints.json"), format!(r#"{{"last_run_version": "{}"}}"#, ks_config::logsetup::VERSION)).map_err(|error| error.to_string())?;
    let hints = Hints::start(stand.settings.clone(), &data, RUNNING_PLATFORM, &Moment::now(origin, 0));
    let clicks: Rc<RefCell<Vec<(String, Click)>>> = Rc::default();
    let recorder = clicks.clone();
    let clicked: HintClicked = Rc::new(move |id: &str, click| recorder.borrow_mut().push((id.to_owned(), click)));
    let (placer, restorer) = (stand.backend.clone(), stand.backend.clone());
    let restored: Rc<Cell<u32>> = Rc::default();
    let counted = restored.clone();
    let calls = HintCalls {
        position: Box::new(move |_, window, x, y| placer.position_window(window, x, y)),
        restore: Box::new(move |window| {
            counted.set(counted.get() + 1);
            restorer.restore_window(window)
        }),
        clicked,
        open_page: Box::new(|_| {}),
        hide_card: Box::new(|_| {}),
    };
    let driver = HintDriver::new(hints, origin, HintScreen::new(stand.application, calls));
    driver.engine_built(stand.engine.shared.clone());
    *driver_slot.borrow_mut() = Some(driver.clone());
    let outcome = (|| -> Result<(), String> {
        let focused = stand.typer.input_focus()?;
        // An empty field and a word no rule of the phases above converts (not `hello`): a word a rule or the model would
        // convert is kept by the layout chosen by hand, and that brings the hint saying why (`kept_by_choice`) before this one.
        stand.typer.clear_field()?;
        settle(SETTLE);
        // A layout chosen by hand protects the next word: that word stays as typed, and only the one after it is corrected.
        stand.backend.switch_group(0).map_err(|error| format!("{error:?}"))?;
        stand.typer.type_keys("table ")?;
        settle(SETTLE);
        stand.typer.clear_field()?;
        stand.typer.type_keys("ghbdtn ")?;
        settle(SETTLE);
        if stand.entry.text() != "привет " || (stand.group)() != 1 {
            return Err(format!("{name}: the correction that brings the hint: text={:?} group={}", stand.entry.text().as_str(), (stand.group)()));
        }
        let deadline = Instant::now() + std::time::Duration::from_millis(HINT_APPEARS);
        while driver.card_id().is_none() && Instant::now() < deadline {
            settle(20);
        }
        if driver.card_id() != Some("first_correction_undo") {
            return Err(format!("{name}: no hint appeared: {:?}", driver.card_id()));
        }
        settle(INTER_CASE);
        let card = hint_card().ok_or_else(|| format!("{name}: no card on the screen"))?;
        // Above the place the correction was made at, inside the screen.
        let pointer = stand.backend.input_anchor().ok_or("no pointer")?;
        let placed = stand.typer.window_origin(x11_id(&card).ok_or("the card has no X11 window")?)?;
        let expected = prompt_position((pointer.x, pointer.y), (card.width(), card.height()), Some((0, 0, SCREEN_WIDTH, SCREEN_HEIGHT)));
        if (placed.0 - expected.0).abs() > PLACE_TOLERANCE || (placed.1 - expected.1).abs() > PLACE_TOLERANCE {
            return Err(format!("{name}: the card is at {placed:?}, expected {expected:?}, pointer {:?}", (pointer.x, pointer.y)));
        }
        // Not taken and handed back: the card never had the keyboard at all.
        if stand.typer.input_focus()? != focused || card.is_active() || restored.get() != 0 {
            return Err(format!("{name}: the card took the keyboard: {:#x}, card active {}, given back {} times", stand.typer.input_focus()?, card.is_active(), restored.get()));
        }
        // Keys typed while it is up: the text, the correction and the layout are those of a field with no hint over it.
        stand.typer.type_keys("hello ")?;
        settle(SETTLE);
        if stand.entry.text() != "привет hello " || (stand.group)() != 0 {
            return Err(format!("{name}: typing under the hint: text={:?} group={}", stand.entry.text().as_str(), (stand.group)()));
        }
        let before = stand.activated.get();
        stand.typer.tap_keysym(RETURN_KEYSYM)?;
        settle(INTER_CASE);
        if stand.activated.get() != before + 1 || stand.engine.shared.prompt_key_deadline() != 0.0 {
            return Err(format!("{name}: Enter did not reach the field: {} activations, deadline {}", stand.activated.get() - before, stand.engine.shared.prompt_key_deadline()));
        }
        stand.typer.tap_keysym(ESCAPE_KEYSYM)?;
        settle(INTER_CASE);
        if hint_card().is_none() || driver.card_id().is_none() || stand.typer.input_focus()? != focused {
            return Err(format!("{name}: Esc took the hint down or moved the keyboard"));
        }
        // A real click on «Понятно»: reported, and the keyboard is where it was for the next word.
        let button = button_with_label(card.upcast_ref(), HINT_OK).ok_or("the card has no button to dismiss it")?;
        let (x, y) = button_centre(&card, &button, stand.typer)?;
        stand.typer.click_at(x, y)?;
        if !pump_until(FOCUS_ARRIVES, || !clicks.borrow().is_empty()) {
            return Err(format!("{name}: the click on the button was not heard"));
        }
        if clicks.borrow()[0] != ("first_correction_undo".to_owned(), Click::Ok) {
            return Err(format!("{name}: the click reported {:?}", clicks.borrow()));
        }
        // A window manager gives the card the keyboard on a click; it is asked back at once.
        let given_back = restored.get();
        driver.clicked("first_correction_undo", Click::Ok);
        settle(INTER_CASE);
        if hint_card().is_some() || driver.card_id().is_some() {
            return Err(format!("{name}: the hint stayed after it was dismissed"));
        }
        if !pump_until(FOCUS_ARRIVES, || stand.typer.input_focus().is_ok_and(|window| window == focused)) {
            return Err(format!("{name}: the keyboard did not come back after the click: {:#x}", stand.typer.input_focus()?));
        }
        if name != "alone" && given_back == 0 {
            return Err(format!("{name}: the window manager gave the clicked card the keyboard and it was not asked back"));
        }
        stand.typer.type_keys("ghbdtn ")?;
        settle(SETTLE);
        if stand.entry.text() != "привет hello привет " || (stand.group)() != 1 {
            return Err(format!("{name}: typing after the hint: text={:?} group={}", stand.entry.text().as_str(), (stand.group)()));
        }
        Ok(())
    })();
    driver.close();
    *driver_slot.borrow_mut() = None;
    outcome
}

/// The mouse pointer moved off the line (`pointer_x11`) in the middle of a word: it is seen where it stands and in the window
/// typed in, it goes where it is sent, and the word typed on is corrected as if nothing had moved.
fn pointer_moved_in_a_word(stand: &HintStand<'_>, settle: &dyn Fn(u64)) -> Result<(), String> {
    let desktop = X11Pointer::open(stand.backend.process_for_window()).ok_or("no answers about the pointer")?;
    stand.typer.clear_field()?;
    stand.backend.switch_group(0).map_err(|error| format!("{error:?}"))?;
    // The layout chosen by hand protects the next word, and the one after it is corrected.
    stand.typer.type_keys("table ")?;
    settle(SETTLE);
    stand.typer.clear_field()?;
    stand.typer.type_keys("ghb")?;
    let window = desktop.window().ok_or("no window with the keyboard")?;
    let place = (window.left + 1.0, window.top + 2.0);
    desktop.move_pointer(place.0, place.1);
    stand.typer.type_keys("dtn ")?;
    settle(SETTLE);
    let at = stand.backend.input_anchor().map(|anchor| (f64::from(anchor.x), f64::from(anchor.y)));
    if at != Some(place) || stand.entry.text() != "привет " || (stand.group)() != 1 {
        return Err(format!("the pointer moved to {place:?} is at {at:?}: text={:?} group={}", stand.entry.text().as_str(), (stand.group)()));
    }
    // GTK hides the pointer over its field while the user types: a pointer that shows is told where it stands.
    if let Some(pointer) = desktop.pointer()
        && ((pointer.x, pointer.y) != place || !pointer.shape.moved(pointer.x, pointer.y).meets(&window))
    {
        return Err(format!("the pointer at {place:?} is told as {pointer:?}"));
    }
    if let Some(line) = desktop.line()
        && !(line.caret.top >= window.top && line.caret.bottom <= window.bottom && line.room.meets(&window))
    {
        return Err(format!("the line {line:?} is not in the window {window:?}"));
    }
    Ok(())
}

/// A word KeySwitch converted by itself, erased with Backspace and typed again as first typed: the word stays, a rule keeps it
/// from then on, a notice at the caret says so, and a real click on its «Отменить» takes the rule back.
fn remembered_word_at_the_caret(stand: &HintStand<'_>, driver_slot: &RefCell<Option<Rc<HintDriver>>>, settle: &dyn Fn(u64)) -> Result<(), String> {
    let origin = Instant::now();
    let data = stand.folder.join("hints-remembered");
    std::fs::create_dir_all(&data).map_err(|error| error.to_string())?;
    std::fs::write(data.join("hints.json"), format!(r#"{{"last_run_version": "{}"}}"#, ks_config::logsetup::VERSION)).map_err(|error| error.to_string())?;
    // The hints off: the notice reports what was done, and shows all the same, with no hint of the correction before it.
    stand.settings.write(GENERAL_HINTS, false, false).map_err(|error| format!("{error:?}"))?;
    let hints = Hints::start(stand.settings.clone(), &data, RUNNING_PLATFORM, &Moment::now(origin, 0));
    let clicks: Rc<RefCell<Vec<(String, Click)>>> = Rc::default();
    let recorder = clicks.clone();
    let clicked: HintClicked = Rc::new(move |id: &str, click| recorder.borrow_mut().push((id.to_owned(), click)));
    let (placer, restorer) = (stand.backend.clone(), stand.backend.clone());
    let calls = HintCalls {
        position: Box::new(move |_, window, x, y| placer.position_window(window, x, y)),
        restore: Box::new(move |window| restorer.restore_window(window)),
        clicked,
        open_page: Box::new(|_| {}),
        hide_card: Box::new(|_| {}),
    };
    let driver = HintDriver::new(hints, origin, HintScreen::new(stand.application, calls));
    driver.engine_built(stand.engine.shared.clone());
    *driver_slot.borrow_mut() = Some(driver.clone());
    let outcome = (|| -> Result<(), String> {
        stand.typer.clear_field()?;
        settle(SETTLE);
        // The Russian layout picked by hand protects the next word: that word is spent, and the one after it is converted.
        stand.backend.switch_group(1).map_err(|error| format!("{error:?}"))?;
        stand.typer.type_keys("ntcn ")?;
        settle(SETTLE);
        stand.typer.clear_field()?;
        stand.typer.type_keys("hello ")?;
        settle(SETTLE);
        if stand.entry.text() != "hello " || (stand.group)() != 0 {
            return Err(format!("the word converted by itself: text={:?} group={}", stand.entry.text().as_str(), (stand.group)()));
        }
        // Read, erased, and typed again in the Russian layout, picked by hand.
        for _ in "hello ".chars() {
            stand.typer.tap_keysym(BACKSPACE_KEYSYM)?;
        }
        settle(INTER_CASE);
        stand.backend.switch_group(1).map_err(|error| format!("{error:?}"))?;
        stand.typer.type_keys("hello ")?;
        settle(SETTLE);
        if stand.entry.text() != "руддщ " || !stand.engine.learning().keeps(1, "руддщ") {
            return Err(format!("the word typed again: text={:?} rules={:?}", stand.entry.text().as_str(), stand.engine.learning().rules()));
        }
        let deadline = Instant::now() + std::time::Duration::from_millis(HINT_APPEARS);
        while driver.card_id().is_none() && Instant::now() < deadline {
            settle(20);
        }
        if driver.card_id() != Some(REMEMBERED_HINT_ID) {
            return Err(format!("no notice of the remembered word: {:?}", driver.card_id()));
        }
        settle(INTER_CASE);
        let card = hint_card().ok_or("no card of the notice on the screen")?;
        let button = button_with_label(card.upcast_ref(), HINT_UNDO_REMEMBERED_LABEL).ok_or("the notice has no button to take the rule back")?;
        let (x, y) = button_centre(&card, &button, stand.typer)?;
        stand.typer.click_at(x, y)?;
        if !pump_until(FOCUS_ARRIVES, || !clicks.borrow().is_empty()) {
            return Err("the click on «Отменить» was not heard".to_owned());
        }
        if clicks.borrow()[0] != (REMEMBERED_HINT_ID.to_owned(), Click::Never) {
            return Err(format!("the click reported {:?}", clicks.borrow()));
        }
        driver.clicked(REMEMBERED_HINT_ID, Click::Never);
        settle(INTER_CASE);
        if hint_card().is_some() || stand.engine.learning().keeps(1, "руддщ") {
            return Err(format!("«Отменить» left the card or the rule: {:?}", stand.engine.learning().rules()));
        }
        // The rule taken back, the word is converted again.
        stand.entry.grab_focus();
        stand.typer.clear_field()?;
        stand.backend.switch_group(1).map_err(|error| format!("{error:?}"))?;
        stand.typer.type_keys("ntcn ")?;
        settle(SETTLE);
        stand.typer.type_keys("hello ")?;
        settle(SETTLE);
        if stand.entry.text() != "тест hello " {
            return Err(format!("after «Отменить»: text={:?}", stand.entry.text().as_str()));
        }
        Ok(())
    })();
    driver.close();
    *driver_slot.borrow_mut() = None;
    stand.settings.write(GENERAL_HINTS, true, false).map_err(|error| format!("{error:?}"))?;
    outcome
}

/// What the method rests on, under a real window manager. A plain window shown the same way takes the keyboard, so that
/// the card's not taking it says something; then the whole of it again, with the field's window focused by the manager.
fn window_manager_cases(stand: &HintStand<'_>, field: &gtk::Window, driver: &RefCell<Option<Rc<HintDriver>>>, settle: &dyn Fn(u64)) -> Result<(), String> {
    field.present();
    stand.entry.grab_focus();
    let field_id = x11_id(field).ok_or("the field's window has no X11 id")?;
    if !pump_until(FOCUS_ARRIVES, || field.is_active()) {
        return Err(format!("the window manager did not focus the field's window: {:#x}", stand.typer.input_focus()?));
    }
    let plain = gtk::Window::builder().title("A plain window").default_width(100).default_height(100).build();
    plain.set_visible(true);
    let taken = pump_until(FOCUS_ARRIVES, || plain.is_active());
    plain.destroy();
    if !taken {
        return Err(format!("{WINDOW_MANAGER} did not focus a new plain window, so it proves nothing about the card"));
    }
    field.present();
    stand.entry.grab_focus();
    if !pump_until(FOCUS_ARRIVES, || field.is_active()) {
        return Err(format!("the field's window did not get the keyboard back: {field_id:#x}"));
    }
    println!("WINDOW_MANAGER_FOCUSES_A_PLAIN_WINDOW_E2E_OK");
    pump(INTER_CASE);
    hint_over_the_field(stand, "under-window-manager", driver, settle)?;
    println!("HINT_KEEPS_THE_KEYBOARD_UNDER_A_WINDOW_MANAGER_E2E_OK");
    Ok(())
}

fn main() {
    if std::env::var_os("KS_E2E").is_none() {
        println!("KS_E2E is not set: no private X server to drive, skipped");
        return;
    }
    match run() {
        Ok(()) => println!("E2E_OK"),
        Err(error) => {
            println!("E2E_FAILED: {error}");
            std::process::exit(1);
        }
    }
}
