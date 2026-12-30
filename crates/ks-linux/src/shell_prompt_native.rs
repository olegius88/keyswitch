//! The password prompts GNOME Shell and Cinnamon draw themselves, in an X11 session: the X server brings the keys typed there
//! as any others and names the window behind the prompt, or none, as the one they go to. GNOME Shell tells of such a field
//! through `KeySwitch`'s extension, Cinnamon through a script it runs; the keys typed there are not the engine's.

use std::sync::{Arc, Weak};
use std::thread;
use std::time::Duration;

use ks_config::logsetup;
use zbus::MatchRule;
use zbus::blocking::connection::Builder;
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;

use crate::constants::{
    CINNAMON_BUS_NAME, CINNAMON_DBUS_CALL_TIMEOUT_MS, CINNAMON_INTERFACE, CINNAMON_OBJECT_PATH, DESKTOP_ATTACH_EAGER_ATTEMPTS,
    DESKTOP_ATTACH_EAGER_RETRY_MS, GNOME_SHELL_GET_STATE,
};
use crate::wayland_desktop::{
    CINNAMON_PROMPT_INTERFACE, GNOME_DBUS_INTERFACE, GNOME_DBUS_NAME, GNOME_DBUS_PATH, build_cinnamon_prompt_script, cinnamon_prompt_path,
    cinnamon_watcher_error, gnome_hides_text,
};
use crate::x11_backend::{X11Backend, is_cinnamon_desktop, is_gnome_shell_desktop};

const LOGGER: &str = "keyswitch.shell_prompt";
const OWNER_SIGNAL: &str = "NameOwnerChanged";
const GNOME_STATE_SIGNAL: &str = "StateChanged";
const CINNAMON_PROMPT_SIGNAL: &str = "HiddenChanged";
const CINNAMON_IS_HIDDEN: &str = "IsHidden";
const CINNAMON_EVAL: &str = "Eval";

/// Tells the backend when the keyboard goes into such a field and out of it, on a thread of its own.
pub fn attach(backend: &Arc<X11Backend>) {
    let Ok(desktop) = std::env::var("XDG_CURRENT_DESKTOP") else { return };
    let cinnamon = is_cinnamon_desktop(&desktop);
    if !cinnamon && !is_gnome_shell_desktop(&desktop) {
        return;
    }
    let backend = Arc::downgrade(backend);
    let watched = thread::Builder::new().name("keyswitch-shell-prompt".to_owned()).spawn(move || {
        let outcome = watch(&backend, cinnamon);
        if let Some(backend) = backend.upgrade() {
            // Nobody will say that the field is gone.
            backend.field_hidden(false);
        }
        if let Err(error) = outcome {
            logsetup::warning(LOGGER, &format!("О запросах пароля рабочего стола не узнать: {error}"));
        }
    });
    if let Err(error) = watched {
        logsetup::warning(LOGGER, &format!("О запросах пароля рабочего стола не узнать: {error}"));
    }
}

fn watch(backend: &Weak<X11Backend>, cinnamon: bool) -> zbus::Result<()> {
    // The calls go over a connection of their own: the script in Cinnamon lives as long as the one that asked for it.
    let calls = Builder::session()?.method_timeout(Duration::from_millis(CINNAMON_DBUS_CALL_TIMEOUT_MS)).build()?;
    let signals = Connection::session()?;
    let bus = DBusProxy::new(&signals)?;
    let messages = MessageIterator::from(&signals);
    let shell = if cinnamon { CINNAMON_BUS_NAME } else { GNOME_DBUS_NAME };
    for signal in [if cinnamon { CINNAMON_PROMPT_SIGNAL } else { GNOME_STATE_SIGNAL }, OWNER_SIGNAL] {
        bus.add_match_rule(MatchRule::builder().msg_type(Type::Signal).member(signal)?.build())?;
    }
    let owner = calls.unique_name().map_or_default(ToString::to_string);
    let ask = || if cinnamon { ask_cinnamon(backend, &calls, &owner) } else { ask_gnome(&calls) };
    let tell = |hidden: bool| backend.upgrade().map(|backend| backend.field_hidden(hidden));
    if tell(ask()).is_none() {
        return Ok(());
    }
    for message in messages {
        let message = message?;
        let header = message.header();
        let signal = header.member().map_or("", |member| member.as_str());
        let path = header.path().map_or("", |path| path.as_str());
        let hidden = if signal == OWNER_SIGNAL
            && let Ok((name, _, owner)) = message.body().deserialize::<(String, String, String)>()
            && name == shell
        {
            // On X11 the shell may start anew under the program, and the script went with the one before.
            !owner.is_empty() && ask()
        } else if signal == CINNAMON_PROMPT_SIGNAL && path == cinnamon_prompt_path(&owner) {
            message.body().deserialize::<bool>()?
        } else if signal == GNOME_STATE_SIGNAL && path == GNOME_DBUS_PATH {
            gnome_hides_text(&message.body().deserialize::<String>()?)
        } else {
            continue;
        };
        if tell(hidden).is_none() {
            return Ok(());
        }
    }
    Ok(())
}

/// Has Cinnamon run the script and answers what it says now. A Cinnamon that is still starting is asked again.
fn ask_cinnamon(backend: &Weak<X11Backend>, calls: &Connection, owner: &str) -> bool {
    let script = build_cinnamon_prompt_script(owner);
    let says = || {
        calls
            .call_method(Some(CINNAMON_BUS_NAME), cinnamon_prompt_path(owner), Some(CINNAMON_PROMPT_INTERFACE), CINNAMON_IS_HIDDEN, &())
            .and_then(|reply| reply.body().deserialize::<bool>())
            .ok()
    };
    for _ in 0..DESKTOP_ATTACH_EAGER_ATTEMPTS {
        // A script whose answer came too late runs all the same.
        if let Some(hidden) = says() {
            return hidden;
        }
        let answer = calls
            .call_method(Some(CINNAMON_BUS_NAME), CINNAMON_OBJECT_PATH, Some(CINNAMON_INTERFACE), CINNAMON_EVAL, &(script.as_str(),))
            .and_then(|reply| reply.body().deserialize::<(bool, String)>());
        if let Ok((success, result)) = answer {
            let error = cinnamon_watcher_error(success, &result);
            if !error.is_empty() {
                logsetup::warning(LOGGER, &error);
                return false;
            }
            return says().unwrap_or(false);
        }
        if backend.strong_count() == 0 {
            return false;
        }
        thread::sleep(Duration::from_millis(DESKTOP_ATTACH_EAGER_RETRY_MS));
    }
    logsetup::warning(LOGGER, "Cinnamon не ответил: о его запросах пароля KeySwitch не узнает");
    false
}

/// What the extension says now; false while it is not there: it tells its state by itself once it is on.
fn ask_gnome(calls: &Connection) -> bool {
    calls
        .call_method(Some(GNOME_DBUS_NAME), GNOME_DBUS_PATH, Some(GNOME_DBUS_INTERFACE), GNOME_SHELL_GET_STATE, &())
        .and_then(|reply| reply.body().deserialize::<String>())
        .is_ok_and(|raw| gnome_hides_text(&raw))
}
