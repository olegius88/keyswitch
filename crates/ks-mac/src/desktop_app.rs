//! The program on macOS: `AppKit` owns the main thread, the models load in the background, the menu bar item comes up at once.
#![cfg_attr(target_os = "macos", expect(unsafe_code, reason = "calls into the macOS system libraries"))]
use ks_cast::To as _;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::{Duration, Instant};

use ks_backend::InputBackend;
use ks_config::config::SettingsStore;
use ks_config::constants::{GENERAL_SOUND_FILE, HINTS_SETTING};
use ks_config::history::{HistoryStore, history_limit};
use ks_config::indicator::normalize_indicator_style;
use ks_config::learning::LearningStore;
use ks_config::logsetup;
use ks_config::selection_commands::SELECTION_NOTICE_TITLE;
use ks_engine::constants::MILLISECONDS_PER_SECOND;
use ks_engine::{KeySwitchEngine, Shared};
use ks_engine::context_access::ReaderFactory;
use ks_engine::engine_loader::{Build, DeferredEngine, Post};
use ks_ui::constants::HINT_TICK_INTERVAL_MS;
use ks_ui::hints::{EngineInput, Hints, HintView, Moment, RUNNING_PLATFORM, SettingsPage, subscribe};
use ks_ui::pointer_aside::PointerAside;
use ks_ui::tray_model::{TrayAction, TrayState};
use ks_ui::windows_ui_model::{NoUpdates, ShownStatus, truthy};
use ks_updates::http_curl::CurlOpener;
use ks_updates::{UpdateChecks, UpdateController, UpdateError, UpdateManager, UpdatePhase, UpdateSnapshot};
use objc2::{class, msg_send};
use serde_json::Value;

use crate::constants::{BACKEND_LABEL, INSTANCE_LOCK_FILE, MACOS_PERMISSION_POLL_SECONDS, PANEL_SLOT, UPDATE_WINDOW_QUERY_TIMEOUT_SECONDS};
use crate::hint_panel::HintPanel;
use crate::hint_place::{CaretAnchor, click_of};
use crate::macos_app::{PERMISSION_GRANTED_MESSAGE, PERMISSION_REQUEST_MESSAGE, SECOND_COPY_MESSAGE, VERSION, resource_dir};
use crate::macos_backend::MacBackend;
use crate::macos_context::MacFieldReader;
use crate::macos_native::{NativeAccessibility, run_dialog_on_main, run_on_main, run_on_main_after};
use crate::macos_objc::{Id, notify, play_correction_sound};
use crate::macos_system::MacAutostartManager;
use crate::macos_tray_native::StatusItem;
use crate::macos_update::{self, Bundle, Commands, InstallHost, Installer, SystemCommands, UpdateFiles};
use crate::pointer_mac;
use crate::settings_window;

const LOGGER: &str = "keyswitch.desktop_ui";
const ENGINE_STOP_WAIT_SECONDS: u64 = 5;

pub struct Services {
    pub settings: Arc<SettingsStore>,
    pub history: Arc<HistoryStore>,
    pub learning: Arc<LearningStore>,
    pub engine: Arc<DeferredEngine>,
    pub backend: Arc<dyn InputBackend>,
    pub updates: Arc<dyn UpdateController>,
}

struct App {
    services: Arc<Services>,
    permission: Arc<MacBackend>,
    tray: Option<StatusItem>,
    autostart: MacAutostartManager,
    closing: bool,
    hints: Hints<()>,
    hint_panel: HintPanel,
    hint_clock: Instant,
    /// A tick of the hints is on its way.
    hint_tick_pending: bool,
    /// The automatic update checks, while their setting is on.
    update_checks: Option<UpdateChecks>,
    /// The version the last notice of a found update was about: each version is announced once.
    announced_update: String,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// How the hints see whether the user is typing: the key presses the engine counts, once it is built.
static HINT_ENGINE: OnceLock<Arc<Shared>> = OnceLock::new();

/// Whether the program still waits for the Accessibility permission: the menu and the settings window say so meanwhile.
/// Not a field of `App`, so the settings window can ask while `App` is borrowed.
static AWAITING_PERMISSION: AtomicBool = AtomicBool::new(false);

pub fn awaiting_permission() -> bool {
    AWAITING_PERMISSION.load(Ordering::SeqCst)
}

fn with_app<T>(action: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok().and_then(|mut app| app.as_mut().map(action)))
}

pub fn setting_bool(settings: &SettingsStore, path: &str, default: bool) -> bool {
    settings.get(path).as_ref().map_or(default, truthy)
}

/// What the logger asks of the platform: the local time and the system's name.
pub fn install_platform() {
    unsafe extern "C" {
        fn localtime_r(time: *const i64, result: *mut Tm) -> *mut Tm;
    }
    #[repr(C)]
    #[derive(Default)]
    struct Tm {
        sec: i32,
        min: i32,
        hour: i32,
        mday: i32,
        mon: i32,
        year: i32,
        wday: i32,
        yday: i32,
        isdst: i32,
        gmtoff: i64,
        zone: usize,
    }
    fn local_clock() -> logsetup::LocalTime {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let seconds = now.as_secs().bits::<i64>();
        let mut tm = Tm::default();
        // SAFETY: both pointers are valid for the call.
        unsafe { localtime_r(&raw const seconds, &raw mut tm) };
        logsetup::LocalTime { year: tm.year + 1900, month: (tm.mon + 1).bits::<u32>(), day: tm.mday.bits::<u32>(), hour: tm.hour.bits::<u32>(), minute: tm.min.bits::<u32>(), second: tm.sec.bits::<u32>(), millisecond: now.subsec_millis() }
    }
    logsetup::set_local_clock(local_clock);
    logsetup::set_platform_description("macOS");
}

fn tray_state(app: &App) -> TrayState {
    let services = &app.services;
    let snapshot = services.engine.snapshot();
    TrayState {
        group: snapshot.current_group,
        enabled: snapshot.enabled,
        sound_enabled: setting_bool(&services.settings, "general.sound", false),
        notifications_enabled: setting_bool(&services.settings, "general.notifications", true),
        indicator_style: normalize_indicator_style(&services.settings.get("appearance.indicator_style").unwrap_or_else(|| Value::String("letters".into()))),
        awaiting_permission: awaiting_permission(),
        trouble: None,
    }
}

fn hint_moment(clock: Instant) -> Moment {
    Moment::now(clock, HINT_ENGINE.get().map_or(0, |engine| engine.typed_presses.load(Ordering::Relaxed)))
}

/// Something for the hints, on the main thread, and the next tick if they have asked for one.
fn with_hints(action: impl FnOnce(&mut Hints<()>, &mut HintPanel, &Moment)) {
    with_app(|app| {
        let moment = hint_moment(app.hint_clock);
        action(&mut app.hints, &mut app.hint_panel, &moment);
    });
    arm_hint_tick();
}

/// A tick only while `needs_tick` says so: with nothing waiting and nothing on screen, no timer runs at all.
fn arm_hint_tick() {
    let arm = with_app(|app| {
        let arm = !app.hint_tick_pending && app.hints.needs_tick();
        app.hint_tick_pending |= arm;
        arm
    });
    if arm == Some(true) {
        run_on_main_after(f64::from(HINT_TICK_INTERVAL_MS) / MILLISECONDS_PER_SECOND, Box::new(|| {
            with_app(|app| app.hint_tick_pending = false);
            with_hints(|hints, panel, moment| hints.tick(panel, moment));
        }));
    }
}

/// A button of a hint was pressed: the panel's, or a card's in the settings window.
pub fn hint_clicked(tag: isize) {
    let (slot, click) = click_of(tag);
    let id = if slot == PANEL_SLOT { with_app(|app| app.hint_panel.shown()).flatten() } else { settings_window::hint_card_id(slot) };
    if let Some(id) = id {
        with_hints(|hints, panel, moment| hints.clicked(panel, id, click, moment));
    }
}

/// The caret was found for the hint the panel is about to show.
pub fn place_caret_hint(view: &HintView, anchor: CaretAnchor) {
    with_app(|app| app.hint_panel.place_at_caret(view, anchor));
}

/// The settings window opened: each page may show a card again.
pub fn hints_settings_opened() {
    with_app(|app| app.hints.settings_opened());
}

/// The card for `page`, which the window is showing; it counts as shown.
#[must_use]
pub fn hint_card(page: SettingsPage) -> Option<HintView> {
    with_app(|app| {
        let moment = hint_moment(app.hint_clock);
        app.hints.settings_card(page, &moment)
    })
    .flatten()
}

fn sync_tray() {
    with_app(|app| {
        let state = tray_state(app);
        if let Some(tray) = &app.tray {
            tray.update(state);
        }
    });
}

fn sync_autostart() {
    with_app(|app| {
        let settings = &app.services.settings;
        let requested = setting_bool(settings, "general.autostart", true);
        match app.autostart.set_enabled(requested, setting_bool(settings, "general.start_hidden", true)) {
            Ok(()) => {
                let status = app.autostart.status();
                if requested && status.target_missing {
                    logsetup::warning(LOGGER, &format!("Команда автозагрузки указывает на отсутствующий файл: {}", status.command.unwrap_or_default()));
                    settings_window::alert_later("Автозагрузка указывает на другую папку; переключите её заново.".to_owned());
                }
            }
            Err(error) => {
                logsetup::warning(LOGGER, &format!("Не удалось настроить автозагрузку: {error}"));
                settings_window::alert_later(format!("Автозагрузка: {error}"));
            }
        }
    });
}

/// The menu bar item follows its setting; without it the window is the only way back in.
fn sync_indicator() {
    let shown = with_app(|app| {
        let requested = setting_bool(&app.services.settings, "appearance.show_indicator", true);
        if requested && app.tray.is_none() {
            match StatusItem::start(Arc::new(tray_action), tray_state(app)) {
                Ok(tray) => app.tray = Some(tray),
                Err(error) => logsetup::error(LOGGER, &error),
            }
        } else if !requested
            && let Some(tray) = app.tray.take() {
                tray.close();
                return false;
            }
        true
    });
    if shown == Some(false) {
        settings_window::show(None);
    }
}

fn apply_setting(path: &str, value: &Value) {
    settings_window::apply_setting(path, value);
    match path {
        "*" => {
            with_app(|app| app.services.history.set_limit(history_limit(&app.services.settings.get("history.limit").unwrap_or(Value::Null))));
            sync_autostart();
            sync_indicator();
            sync_update_schedule();
        }
        "updates.check_automatically" => sync_update_schedule(),
        "general.autostart" | "general.start_hidden" => sync_autostart(),
        "appearance.show_indicator" => sync_indicator(),
        "history.limit" => {
            with_app(|app| app.services.history.set_limit(history_limit(value)));
        }
        _ => {}
    }
    with_hints(|hints, panel, moment| hints.settings_changed(panel, moment));
    if path == HINTS_SETTING && !truthy(value) {
        settings_window::remove_hint_cards();
    }
    sync_tray();
}

fn toggle(services: &Services, path: &str, default: bool) {
    let value = !setting_bool(&services.settings, path, default);
    if let Err(error) = services.settings.set(path, Value::Bool(value), true) {
        logsetup::error(LOGGER, &format!("Настройка не сохранена: {error}"));
    }
}

fn tray_action(action: TrayAction) {
    run_on_main(Box::new(move || {
        let Some(services) = with_app(|app| app.services.clone()) else { return };
        match action {
            // `ShowTrouble` is of Windows: the menu of macOS says what the program waits for by itself.
            TrayAction::ShowSettings | TrayAction::ShowTrouble => settings_window::show(None),
            TrayAction::ShowHistory => settings_window::show(Some("history")),
            TrayAction::ShowExclusions => settings_window::show(Some("exclusions")),
            TrayAction::ShowAbout => settings_window::show(Some("about")),
            TrayAction::SwitchLayout => {
                services.engine.select_alternate_group();
            }
            TrayAction::ToggleEngine => toggle(&services, "enabled", true),
            TrayAction::ToggleSound => toggle(&services, "general.sound", false),
            TrayAction::ToggleNotifications => toggle(&services, "general.notifications", true),
            TrayAction::OpenPermissionSettings => {
                let _ = with_app(|app| app.permission.open_permission_settings());
            }
            TrayAction::QuitApplication => quit(),
        }
        sync_tray();
    }));
}

/// `[NSApp stop:]` only takes effect once another event arrives, so a program nobody is clicking would never notice: the
/// process ends here, after a bounded wait for the engine.
pub fn quit() {
    let Some(services) = with_app(|app| {
        app.closing = true;
        app.tray.take().inspect(StatusItem::close);
        app.services.clone()
    }) else {
        std::process::exit(0)
    };
    std::thread::spawn(move || {
        services.engine.stop();
        logsetup::uninstall_handler();
        std::process::exit(0);
    });
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(ENGINE_STOP_WAIT_SECONDS));
        std::process::exit(0);
    });
}

fn attach_engine(services: &Arc<Services>, wants_caret: Arc<AtomicBool>) {
    services.engine.when_built(Box::new(move |engine: &KeySwitchEngine| {
        let _ = HINT_ENGINE.set(engine.shared.clone());
        // No anchor is taken on the engine's thread: the Mac asks the field when the hint is about to show (`HintPanel`).
        subscribe(
            &engine.shared,
            wants_caret,
            Arc::new(|| Some(())),
            Arc::new(|input: EngineInput<()>| {
                run_on_main(Box::new(move || with_hints(|hints, panel, moment| hints.engine_input(panel, input, moment))));
            }),
        );
        // Only a snapshot that changes what the tray and the settings window show, not each key's.
        let shown = ShownStatus::default();
        engine.subscribe(Arc::new(move |snapshot| {
            if shown.changed(snapshot) {
                run_on_main(Box::new(|| {
                    sync_tray();
                    settings_window::refresh_status();
                }));
            }
        }));
        engine.subscribe_corrections(Arc::new(|plan| {
            let title = if plan.case_fix() { "Регистр исправлен" } else { "Раскладка исправлена" };
            let message = format!("{}  →  {}", plan.original, plan.replacement);
            run_on_main(Box::new(move || {
                let Some((notifications, sound, sound_file)) = with_app(|app| {
                    let settings = &app.services.settings;
                    (
                        setting_bool(settings, "general.notifications", true),
                        setting_bool(settings, "general.sound", false),
                        settings.get(GENERAL_SOUND_FILE.path()).and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default(),
                    )
                }) else {
                    return;
                };
                if notifications {
                    // The words go to the notification alone: the ordinary log holds none, and the technical one masks a
                    // password among them.
                    notify(title, &message);
                }
                if sound {
                    // A file that does not play gives the system's sound; the settings window's «Проверить» says why.
                    let _played = play_correction_sound(&sound_file);
                }
            }));
        }));
        engine.subscribe_selection_notices(Arc::new(|message: &str| {
            // It answers a key the user has just pressed, so the setting for the notices of corrections does not silence it.
            let message = message.to_owned();
            run_on_main(Box::new(move || notify(SELECTION_NOTICE_TITLE, &message)));
        }));
        engine.subscribe_learning_prompts(Arc::new(|prompt| {
            let prompt = prompt.cloned();
            run_on_main(Box::new(move || settings_window::learning_prompt(prompt.as_ref())));
        }));
        engine.subscribe_rule_requests(Arc::new(|prompt| {
            let prompt = prompt.clone();
            run_dialog_on_main(Box::new(move || settings_window::rule_editor(Some(&prompt))));
        }));
    }));
}

/// Without the permission the program would look alive and correct nothing, which is the hardest kind of fault to report:
/// it asks, says in the menu bar that it waits, and carries on without a relaunch once the user grants it.
fn ask_for_permission(backend: &MacBackend) {
    logsetup::warning(LOGGER, PERMISSION_REQUEST_MESSAGE);
    println!("{PERMISSION_REQUEST_MESSAGE}");
    let _ = backend.request_permission();
}

/// Asks again once a second on the main queue, which `AppKit`'s run loop serves. As measured on macOS 13, the process
/// keeps its answer of `AXIsProcessTrusted` and asks the system again only after the main run loop has delivered the
/// distributed notification `com.apple.accessibility.api`, which comes when the switch is turned on: asked from a main
/// thread that sleeps instead, the answer stays "no" after the grant until the program is started again.
fn wait_for_permission(no_engine: bool) {
    run_on_main_after(MACOS_PERMISSION_POLL_SECONDS, Box::new(move || match with_app(|app| app.permission.permission_granted()) {
        Some(true) => carry_on(no_engine),
        Some(false) => wait_for_permission(no_engine),
        None => {}
    }));
}

fn carry_on(no_engine: bool) {
    logsetup::info(LOGGER, PERMISSION_GRANTED_MESSAGE);
    println!("{PERMISSION_GRANTED_MESSAGE}");
    AWAITING_PERMISSION.store(false, Ordering::SeqCst);
    let engine = with_app(|app| app.services.engine.clone());
    sync_tray();
    settings_window::refresh_status();
    if let Some(engine) = engine
        && !no_engine
    {
        start_engine(&engine);
    }
}

fn start_engine(engine: &Arc<DeferredEngine>) {
    let _ = engine.start(Arc::new(|error: &str| {
        logsetup::error(LOGGER, error);
        settings_window::alert_later(error.to_owned());
    }));
}

/// The automatic checks follow their setting: one timer while it is on, none while it is off. Each check installs a
/// release by itself when `updates.install_automatically` says so at the time.
fn sync_update_schedule() {
    with_app(|app| {
        app.update_checks = None;
        let (check, install) = (app.services.settings.clone(), app.services.settings.clone());
        app.update_checks = UpdateChecks::installing(
            app.services.updates.clone(),
            move || setting_bool(&check, "updates.check_automatically", true),
            move || setting_bool(&install, "updates.install_automatically", true),
        );
    });
}

/// The Updates page follows the manager; a version found is announced once.
fn apply_update_snapshot(snapshot: &UpdateSnapshot) {
    settings_window::apply_update_snapshot(snapshot);
    let announce = with_app(|app| {
        let found = snapshot.phase == UpdatePhase::Available && app.announced_update != snapshot.available_version;
        if found {
            app.announced_update.clone_from(&snapshot.available_version);
        }
        found && setting_bool(&app.services.settings, "general.notifications", true)
    });
    if announce == Some(true) {
        notify("Доступно обновление KeySwitch", &snapshot.message);
    }
}

/// What an update needs of the running program: its engine stopped before the bundle is swapped and started again when
/// the swap fails, whether the settings window is open, and its end.
struct UpdateHost {
    engine: Arc<DeferredEngine>,
}

impl InstallHost for UpdateHost {
    fn stop_engine(&self) {
        self.engine.stop();
    }

    fn start_engine(&self) {
        let engine = self.engine.clone();
        run_on_main(Box::new(move || start_engine(&engine)));
    }

    fn window_shown(&self) -> bool {
        let (sender, receiver) = mpsc::channel();
        run_on_main(Box::new(move || {
            let _ = sender.send(settings_window::window_shown());
        }));
        receiver.recv_timeout(Duration::from_secs_f64(UPDATE_WINDOW_QUERY_TIMEOUT_SECONDS)).unwrap_or(false)
    }

    fn quit(&self) {
        run_on_main(Box::new(quit));
    }
}

/// The update manager over `curl`, installing with [`Installer`]; without a version it can read, one that finds nothing.
fn update_controller(engine: Arc<DeferredEngine>, commands: Arc<dyn Commands>, files: UpdateFiles, executable: PathBuf, bundle: Result<Bundle, UpdateError>) -> Arc<dyn UpdateController> {
    let process = std::process::id();
    let gate = macos_update::automatic_install_gate(files.clone(), bundle, process);
    let installer = Installer { commands, host: Arc::new(UpdateHost { engine }), files: files.clone(), executable, process, current_version: VERSION.to_owned() };
    match UpdateManager::with_opener(VERSION, files.downloads, Arc::new(CurlOpener)) {
        Ok(manager) => Arc::new(
            manager
                .with_install_request(Arc::new(move |archive: &Path| {
                    installer.install(archive).inspect_err(|error| logsetup::error(LOGGER, &format!("Обновление не установлено: {error}")))
                }))
                .with_automatic_install_gate(gate),
        ),
        Err(error) => {
            logsetup::warning(LOGGER, &format!("Обновления недоступны: {error}"));
            Arc::new(NoUpdates { version: VERSION.to_owned() })
        }
    }
}

/// Two copies would both correct the same word and garble it, so a second one started directly (the system stops only
/// those it starts itself) ends at once. The lock goes away with the process.
fn only_copy() -> Result<Option<std::fs::File>, ()> {
    let directory = ks_config::history::data_dir();
    if std::fs::create_dir_all(&directory).is_err() {
        return Ok(None);
    }
    let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(directory.join(INSTANCE_LOCK_FILE)) else {
        return Ok(None);
    };
    match file.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => Err(()),
        _ => Ok(Some(file)),
    }
}

pub fn run(hidden: bool, no_engine: bool) -> i32 {
    let Ok(_instance_lock) = only_copy() else {
        // The log already has this copy's start line: without this one it would look like a start that did nothing.
        logsetup::info(LOGGER, SECOND_COPY_MESSAGE);
        println!("{SECOND_COPY_MESSAGE}");
        return 0;
    };
    let settings = Arc::new(SettingsStore::new(None));
    logsetup::follow_settings(&settings, None);
    // Before anything writes a user file: a new installation is told apart from an update by those files.
    let hint_clock = Instant::now();
    let hints = Hints::start(settings.clone(), &ks_config::history::data_dir(), RUNNING_PLATFORM, &hint_moment(hint_clock));
    let limit = history_limit(&settings.get("history.limit").unwrap_or(Value::from(ks_config::constants::DEFAULT_HISTORY_LIMIT)));
    let history = Arc::new(HistoryStore::new(None, limit));
    let learning = match LearningStore::new(None, None) {
        Ok(learning) => Arc::new(learning),
        Err(error) => {
            logsetup::error(LOGGER, &format!("Не удалось открыть правила переключения: {error}"));
            return 1;
        }
    };
    let snippets = Arc::new(ks_config::snippets::SnippetStore::open(ks_config::snippets::SnippetStore::default_path()));
    let backend = match MacBackend::new(None) {
        Ok(backend) => Arc::new(backend),
        Err(error) => {
            logsetup::error(LOGGER, &error.to_string());
            return 1;
        }
    };
    // Before the engine starts the backend: a watcher given later would not be told of the keys.
    let pointer = PointerAside::start(settings.clone(), pointer_mac::maker());
    backend.watch_keys(pointer.watcher());
    let granted = backend.permission_granted();
    AWAITING_PERMISSION.store(!granted, Ordering::SeqCst);
    let input: Arc<dyn InputBackend> = backend.clone();
    let resources = ks_lang::Resources::new(resource_dir());
    let build: Build = {
        let (settings, history, learning, snippets, input) = (settings.clone(), history.clone(), learning.clone(), snippets.clone(), input.clone());
        Box::new(move || {
            let factory: ReaderFactory = Arc::new(|| Ok(Box::new(MacFieldReader::new(NativeAccessibility::new()))));
            KeySwitchEngine::new(settings, history, input, Some(learning), BACKEND_LABEL, None, Some(factory), &resources, ks_context::input_context::monotonic_clock())
                .map(|engine| engine.with_snippets(snippets))
        })
    };
    let post: Post = Arc::new(run_on_main);
    let enabled = setting_bool(&settings, "enabled", true);
    let engine = DeferredEngine::with_snippets(build, learning.clone(), snippets.clone(), enabled, post, true);
    snippets.subscribe(Arc::new(|_| run_on_main(Box::new(settings_window::refresh_snippets))));
    // The real path of the program: the bundle an update replaces is the one it runs from.
    let executable = std::env::current_exe().and_then(std::fs::canonicalize).unwrap_or_default();
    let files = UpdateFiles::new(&ks_config::history::data_dir());
    let commands: Arc<dyn Commands> = Arc::new(SystemCommands);
    let bundle = macos_update::running_bundle(&executable);
    // The new copy of an update first says that it runs, which the helper waits for; the cleaning of the start then
    // leaves the update's folders alone while it is under way.
    let started_notice = macos_update::mark_started(&files, VERSION, std::process::id());
    let update_notice = macos_update::startup(&files, bundle.as_ref().ok(), commands.now_seconds());
    let updates = update_controller(engine.clone(), commands, files, executable, bundle);
    let services = Arc::new(Services { settings: settings.clone(), history, learning, engine: engine.clone(), backend: input, updates: updates.clone() });
    // SAFETY: on the main thread, before anything else of AppKit.
    let application: Id = unsafe { msg_send![class!(NSApplication), sharedApplication] };
    let autostart = MacAutostartManager::new(None, None);
    let wants_caret = hints.caret_anchor_wanted();
    APP.with(|slot| {
        *slot.borrow_mut() = Some(App {
            services: services.clone(),
            permission: backend.clone(),
            tray: None,
            autostart,
            closing: false,
            hints,
            hint_panel: HintPanel::new(),
            hint_clock,
            hint_tick_pending: false,
            update_checks: None,
            announced_update: String::new(),
        });
    });
    settings_window::create(services.clone());
    let showing = setting_bool(&settings, "appearance.show_indicator", true);
    if showing {
        sync_indicator();
    }
    sync_autostart();
    let _ = settings.subscribe(Arc::new(|path: &str, value: &Value| {
        let (path, value) = (path.to_owned(), value.clone());
        run_on_main(Box::new(move || apply_setting(&path, &value)));
    }));
    services.history.subscribe(Arc::new(|| run_on_main(Box::new(settings_window::refresh_history))));
    updates.subscribe(Arc::new(|snapshot: &UpdateSnapshot| {
        let snapshot = snapshot.clone();
        run_on_main(Box::new(move || apply_update_snapshot(&snapshot)));
    }));
    sync_update_schedule();
    for (title, message) in [started_notice, update_notice].into_iter().flatten() {
        // The outcome of an update is told whatever the setting of the notices of corrections says: it is news of the
        // program itself, given once.
        logsetup::info(LOGGER, &format!("{title}: {message}"));
        notify(&title, &message);
    }
    services.engine.when_built(Box::new(move |engine: &KeySwitchEngine| pointer.engine_built(engine.shared.clone())));
    attach_engine(&services, wants_caret);
    if !granted {
        ask_for_permission(&backend);
        wait_for_permission(no_engine);
    } else if !no_engine {
        start_engine(&engine);
    }
    // Without the item in the menu bar the window is the only way in, whatever the arguments.
    if !hidden || !showing {
        settings_window::show(None);
    }
    // SAFETY: AppKit's run loop on the main thread; it serves the main dispatch queue the input sources are read on.
    unsafe {
        let _: () = msg_send![application, run];
    }
    0
}

#[expect(dead_code, reason = "the macOS build alone uses it")]
fn unused(_: PathBuf) {}
