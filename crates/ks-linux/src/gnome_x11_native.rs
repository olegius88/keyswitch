//! GNOME Shell on X11 keeps the layout group itself, as Cinnamon does: a group another client locks is put back at once
//! (GNOME Shell 46 on Xorg). The X11 backend asks KeySwitch's own extension of the Shell for the layout instead, the one the
//! package installs for Wayland (`ActivateLayout`), and turns the extension on when the Shell has it off.

use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use ks_config::logsetup;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;

use crate::constants::{
    DESKTOP_ATTACH_EAGER_ATTEMPTS, DESKTOP_ATTACH_EAGER_RETRY_MS, DESKTOP_ATTACH_PATIENT_RETRY_MS, GNOME_ENGINE_SETTLE_MS, GNOME_SHELL_ACTIVATE_LAYOUT,
    GNOME_SHELL_CALL_TIMEOUT_MS, GNOME_SHELL_ENABLE_EXTENSION, GNOME_SHELL_GET_STATE, GNOME_SHELL_OBJECT_PATH,
};
use crate::wayland_desktop::{GNOME_DBUS_INTERFACE, GNOME_DBUS_NAME, GNOME_DBUS_PATH, GNOME_EXTENSION_UUID, GNOME_EXTENSIONS_INTERFACE, parse_gnome_state};
use crate::x11_backend::{DesktopLayouts, X11Backend, attach_when_answering, gnome_source_for_group, is_gnome_shell_desktop};

const LOGGER: &str = "keyswitch.gnome_x11";

/// The layouts of a running GNOME Shell, through KeySwitch's extension, over the session bus `answers` opened.
#[derive(Default)]
pub struct GnomeLayouts {
    connection: Mutex<Option<Connection>>,
}

impl GnomeLayouts {
    /// The session bus as opened by `answers`: a switch, made while the keyboards are held, opens none (opening the bus has no
    /// time limit).
    fn connection(&self) -> Option<Connection> {
        self.connection.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// How many input sources the Shell has, by the extension's state; None when the extension does not answer.
    fn sources(connection: &Connection) -> Option<usize> {
        let reply = connection.call_method(Some(GNOME_DBUS_NAME), GNOME_DBUS_PATH, Some(GNOME_DBUS_INTERFACE), GNOME_SHELL_GET_STATE, &()).ok()?;
        let raw: String = reply.body().deserialize().ok()?;
        Some(parse_gnome_state(&raw).ok()?.layouts.len())
    }

    /// Asks the Shell to turn the extension on: the package installs it, the Shell has it off. A Shell that has not loaded its
    /// extensions yet says no; the next attempt asks again.
    fn enable_extension(connection: &Connection) {
        let _ = connection.call_method(Some(GNOME_DBUS_NAME), GNOME_SHELL_OBJECT_PATH, Some(GNOME_EXTENSIONS_INTERFACE), GNOME_SHELL_ENABLE_EXTENSION, &(GNOME_EXTENSION_UUID,));
    }
}

impl DesktopLayouts for GnomeLayouts {
    fn answers(&self, may_enable: bool) -> bool {
        let mut connection = self.connection.lock().unwrap_or_else(PoisonError::into_inner);
        if connection.is_none() {
            *connection = Builder::session().and_then(|builder| builder.method_timeout(Duration::from_millis(GNOME_SHELL_CALL_TIMEOUT_MS)).build()).ok();
        }
        let Some(connection) = connection.as_ref() else { return false };
        if Self::sources(connection).is_some() {
            return true;
        }
        if may_enable {
            Self::enable_extension(connection);
        }
        Self::sources(connection).is_some()
    }

    fn activate(&self, group: u8) -> bool {
        let Some(connection) = self.connection() else {
            return false;
        };
        let Some(index) = Self::sources(&connection).and_then(|count| gnome_source_for_group(count, group)) else {
            return false;
        };
        connection
            .call_method(Some(GNOME_DBUS_NAME), GNOME_DBUS_PATH, Some(GNOME_DBUS_INTERFACE), GNOME_SHELL_ACTIVATE_LAYOUT, &(index,))
            .ok()
            .and_then(|reply| reply.body().deserialize::<bool>().ok())
            .unwrap_or(false)
    }

    fn engine_settle(&self) -> Duration {
        Duration::from_millis(GNOME_ENGINE_SETTLE_MS)
    }
}

/// In a GNOME Shell session on X11, the backend switches the layout through the Shell once the extension answers
/// (`attach_when_answering`, on a thread of its own). A session named GNOME without it (Budgie, which names itself
/// `Budgie:GNOME`; GNOME 44 and older, which does not load the extension) keeps XKB, and its corrections are not held for the
/// Shell's sake.
pub fn attach(backend: &Arc<X11Backend>) {
    if !std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| is_gnome_shell_desktop(&desktop)) {
        return;
    }
    let backend = Arc::downgrade(backend);
    let asked = thread::Builder::new().name("keyswitch-gnome-layouts".to_owned()).spawn(move || {
        let eager_gap = Duration::from_millis(DESKTOP_ATTACH_EAGER_RETRY_MS);
        let patient_gap = Duration::from_millis(DESKTOP_ATTACH_PATIENT_RETRY_MS);
        attach_when_answering(&backend, Arc::new(GnomeLayouts::default()), DESKTOP_ATTACH_EAGER_ATTEMPTS, eager_gap, patient_gap);
    });
    if let Err(error) = asked {
        logsetup::warning(LOGGER, &format!("Не удалось спросить GNOME Shell о раскладках: {error}"));
    }
}
