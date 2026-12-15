//! The panel icon and its menu on a real session bus: it registers, answers, and a click reaches the application. Runs
//! under `dbus-run-session`, with `KS_E2E` set; otherwise it says so and passes.
#![expect(clippy::disallowed_macros, clippy::disallowed_methods, reason = "temporary: these tests still build and read their JSON as untyped trees; step 7 of the strict-json plan types them and removes this")]

mod support;

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use ks_linux::tray::{ITEM_INTERFACE, MENU_INTERFACE, MENU_PATH, MENU_SETTINGS, MENU_SWITCH_LAYOUT, OBJECT_PATH, StatusNotifierItem, TrayAction};
use support::{Watcher, dbus_call};

const REGISTRATION_WAIT: Duration = Duration::from_secs(10);
const EVENT_WAIT: Duration = Duration::from_secs(5);

/// Waits until `watcher` lists the icon of `destination`; the object path it registered.
fn registered(watcher: &Watcher, destination: &str) -> Option<String> {
    let deadline = Instant::now() + REGISTRATION_WAIT;
    while watcher.service(destination).is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    watcher.service(destination)
}

fn run() -> Result<(), String> {
    // On a private bus no panel runs yet: the program started with the session before it, as at a login.
    let panel_before = dbus_call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus.NameHasOwner", &["org.kde.StatusNotifierWatcher"])?.contains("true");
    let (sender, receiver) = channel();
    let sender = std::sync::Mutex::new(sender);
    let item = StatusNotifierItem::new(Arc::new(move |action| { let _ = sender.lock().expect("the channel").send(action); }), Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources").as_path())?;
    if !panel_before && item.waiting().is_none() {
        return Err("the icon registered with no panel to take it".to_owned());
    }
    item.set_layout(1);
    let destination = format!("io.github.olegius88.KeySwitch.StatusNotifierItem.p{}", std::process::id());
    let mut watcher = Watcher::new()?;
    if registered(&watcher, &destination).as_deref() != Some(OBJECT_PATH) {
        return Err(format!("the icon did not register with the panel started after it: {:?}", watcher.service(&destination)));
    }
    if !panel_before {
        // The panel starts again: the icon registers with it again.
        drop(watcher);
        watcher = Watcher::new()?;
        if registered(&watcher, &destination).as_deref() != Some(OBJECT_PATH) {
            return Err(format!("the icon did not register with the panel started again: {:?}", watcher.service(&destination)));
        }
    }
    let properties = "org.freedesktop.DBus.Properties.Get";
    let item_is_menu = dbus_call(&destination, OBJECT_PATH, properties, &[ITEM_INTERFACE, "ItemIsMenu"])?;
    let menu_path = dbus_call(&destination, OBJECT_PATH, properties, &[ITEM_INTERFACE, "Menu"])?;
    let version = dbus_call(&destination, MENU_PATH, properties, &[MENU_INTERFACE, "Version"])?;
    let layout = dbus_call(&destination, MENU_PATH, &format!("{MENU_INTERFACE}.GetLayout"), &["0", "1", "[]"])?;
    let event = format!("{MENU_INTERFACE}.Event");
    for id in [MENU_SETTINGS, MENU_SWITCH_LAYOUT] {
        dbus_call(&destination, MENU_PATH, &event, &[&id.to_string(), "clicked", "<''>", "0"])?;
    }
    // Everything else a tray host may ask: the answers are only looked at where a wrong one would show.
    let all = "org.freedesktop.DBus.Properties.GetAll";
    let properties_of_item = dbus_call(&destination, OBJECT_PATH, all, &[ITEM_INTERFACE])?;
    let properties_of_menu = dbus_call(&destination, MENU_PATH, all, &[MENU_INTERFACE])?;
    for method in ["Activate", "SecondaryActivate", "ContextMenu"] {
        dbus_call(&destination, OBJECT_PATH, &format!("{ITEM_INTERFACE}.{method}"), &["1", "2"])?;
    }
    dbus_call(&destination, OBJECT_PATH, &format!("{ITEM_INTERFACE}.Scroll"), &["1", "vertical"])?;
    let menu = |method: &str| format!("{MENU_INTERFACE}.{method}");
    dbus_call(&destination, MENU_PATH, &menu("GetGroupProperties"), &["[]", "[]"])?;
    dbus_call(&destination, MENU_PATH, &menu("GetGroupProperties"), &["[0, 1, 999]", "['label']"])?;
    dbus_call(&destination, MENU_PATH, &menu("GetProperty"), &["1", "label"])?;
    dbus_call(&destination, MENU_PATH, &menu("GetProperty"), &["0", "visible"])?;
    let refused = [
        dbus_call(&destination, MENU_PATH, &menu("GetProperty"), &["999", "label"]).is_err(),
        dbus_call(&destination, MENU_PATH, &menu("GetProperty"), &["1", "nothing"]).is_err(),
        dbus_call(&destination, MENU_PATH, &menu("GetLayout"), &["999", "1", "[]"]).is_err(),
    ];
    dbus_call(&destination, MENU_PATH, &menu("GetLayout"), &["1", "0", "['label']"])?;
    dbus_call(&destination, MENU_PATH, &menu("GetLayout"), &["0", "0", "['label']"])?;
    dbus_call(&destination, MENU_PATH, &menu("AboutToShow"), &["0"])?;
    dbus_call(&destination, MENU_PATH, &menu("AboutToShowGroup"), &["[0, 1, 999]"])?;
    dbus_call(&destination, MENU_PATH, &menu("EventGroup"), &["[(0, 'hovered', <''>, 0), (999, 'clicked', <''>, 0)]"])?;
    for id in 0..30 {
        let _ = dbus_call(&destination, MENU_PATH, &event, &[&id.to_string(), "clicked", "<''>", "0"]);
    }
    for name in ["type", "label", "icon-name", "toggle-type", "children-display", "toggle-state", "enabled", "visible"] {
        let _ = dbus_call(&destination, MENU_PATH, &menu("GetProperty"), &["0", name]);
    }
    dbus_call(&destination, MENU_PATH, &event, &["0", "clicked", "<''>", "0"])?;
    dbus_call(&destination, MENU_PATH, &event, &["999", "clicked", "<''>", "0"])?;
    dbus_call(&destination, MENU_PATH, &event, &["1", "hovered", "<''>", "0"])?;
    item.set_layout(0);
    item.set_layout(0);
    item.set_layout(-1);
    item.set_enabled(false);
    item.set_enabled(false);
    item.set_enabled(true);
    for style in ["letters", "letters", "flag", "nonsense"] {
        item.set_indicator_style(&serde_json::json!(style));
    }
    item.set_indicator_style(&serde_json::json!(5));
    // A style that changes the icon of a known layout, and nothing else.
    item.set_layout(0);
    for style in ["flags", "letters"] {
        item.set_indicator_style(&serde_json::json!(style));
    }
    for enabled in [false, false, true] {
        item.set_sound_enabled(enabled);
        item.set_notifications_enabled(enabled);
    }
    std::thread::sleep(Duration::from_millis(100));
    let mut actions = Vec::new();
    while actions.len() < 12 {
        match receiver.recv_timeout(Duration::from_millis(200).min(EVENT_WAIT)) {
            Ok(action) => actions.push(action),
            Err(_) => break,
        }
    }
    let checks = [
        ("ItemIsMenu", item_is_menu.contains("true")),
        ("Menu object path", menu_path.contains(MENU_PATH)),
        ("DBusMenu version", version.contains("uint32 3")),
        ("settings menu item", layout.contains("Настройки KeySwitch")),
        ("alternate layout menu item", layout.contains("Переключить на английский (EN)")),
        ("autoswitch menu item", layout.contains("Автопереключение")),
        ("quit menu item", layout.contains("Выход")),
        ("clicked event", actions.contains(&TrayAction::ShowSettings)),
        ("layout clicked event", actions.contains(&TrayAction::SwitchLayout)),
        ("item properties", properties_of_item.contains("KeySwitch") && properties_of_item.contains("ApplicationStatus")),
        ("menu properties", properties_of_menu.contains("normal")),
        ("what the menu does not have", refused.iter().all(|refused| *refused)),
    ];
    let bus = zbus::blocking::Connection::session().map_err(|error| error.to_string())?;
    let proxy = zbus::blocking::fdo::DBusProxy::new(&bus).map_err(|error| error.to_string())?;
    let close_and_check = |item: &StatusNotifierItem| -> Result<(), String> {
        let owner = proxy.get_name_owner(destination.as_str().try_into().expect("valid item name")).map_err(|error| error.to_string())?;
        item.close();
        let deadline = Instant::now() + EVENT_WAIT;
        while proxy.name_has_owner(owner.as_ref().into()).map_err(|error| error.to_string())? {
            if Instant::now() >= deadline {
                return Err("closed icon still owns its bus connection".to_owned());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    };
    close_and_check(&item)?;
    for _ in 0..5 {
        let next = StatusNotifierItem::new(Arc::new(|_| {}), Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources").as_path())?;
        if registered(&watcher, &destination).as_deref() != Some(OBJECT_PATH) {
            return Err("icon did not return after hiding".to_owned());
        }
        close_and_check(&next)?;
    }
    // A closed icon is not put back on a panel that starts again.
    let reopened = if panel_before {
        true
    } else {
        drop(watcher);
        let again = Watcher::new()?;
        std::thread::sleep(Duration::from_millis(500));
        again.service(&destination).is_none()
    };
    let checks = [checks.as_slice(), &[("a closed icon stays off a panel started again", reopened)]].concat();
    let failed: Vec<&str> = checks.iter().filter(|(_, passed)| !passed).map(|(name, _)| *name).collect();
    if failed.is_empty() { Ok(()) } else { Err(format!("failed tray checks: {}", failed.join(", "))) }
}

fn main() {
    if std::env::var_os("KS_E2E").is_none() {
        println!("KS_E2E is not set: no private session bus, skipped");
        return;
    }
    match run() {
        Ok(()) => println!("TRAY_MENU_E2E_OK"),
        Err(error) => {
            println!("TRAY_MENU_E2E_FAILED: {error}");
            std::process::exit(1);
        }
    }
}
