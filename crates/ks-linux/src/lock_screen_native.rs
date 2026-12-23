//! The lock screen of the desktop in an X11 session. The X server says nothing of it and brings the keys typed there as any
//! others; the desktops (Xfce, MATE, Cinnamon, GNOME, KDE) say `ActiveChanged` on the session bus. A lock screen of its own
//! kind that says nothing there (i3lock, slock) is not known.

use std::sync::{Arc, Weak};
use std::thread;

use ks_config::logsetup;
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::MatchRule;

use crate::constants::{LOCK_SCREEN_INTERFACE_SUFFIX, LOCK_SCREEN_SIGNAL};
use crate::x11_backend::X11Backend;

const LOGGER: &str = "keyswitch.lock_screen";
const OWNER_SIGNAL: &str = "NameOwnerChanged";

/// Tells the backend when the lock screen comes up and when it is gone, on a thread of its own.
pub fn attach(backend: &Arc<X11Backend>) {
    let backend = Arc::downgrade(backend);
    let watched = thread::Builder::new().name("keyswitch-lock-screen".to_owned()).spawn(move || {
        if let Err(error) = watch(&backend) {
            logsetup::warning(LOGGER, &format!("О блокировке экрана не узнать: {error}"));
        }
    });
    if let Err(error) = watched {
        logsetup::warning(LOGGER, &format!("О блокировке экрана не узнать: {error}"));
    }
}

fn watch(backend: &Weak<X11Backend>) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let bus = DBusProxy::new(&connection)?;
    let messages = MessageIterator::from(&connection);
    for signal in [LOCK_SCREEN_SIGNAL, OWNER_SIGNAL] {
        bus.add_match_rule(MatchRule::builder().msg_type(Type::Signal).member(signal)?.build())?;
    }
    // The program whose lock screen is up: gone from the bus with no word, it left no lock screen behind.
    let mut locker = None;
    for message in messages {
        let message = message?;
        let Some(backend) = backend.upgrade() else { return Ok(()) };
        let header = message.header();
        let signal = header.member().map_or("", |member| member.as_str());
        let of_lock_screen = header.interface().is_some_and(|interface| interface.to_ascii_lowercase().ends_with(LOCK_SCREEN_INTERFACE_SUFFIX));
        if signal == LOCK_SCREEN_SIGNAL && of_lock_screen {
            if let Ok(locked) = message.body().deserialize::<bool>() {
                locker = header.sender().filter(|_| locked).map(ToString::to_string);
                backend.screen_locked(locked);
            }
        } else if signal == OWNER_SIGNAL
            && let Ok((name, _, owner)) = message.body().deserialize::<(String, String, String)>()
            && owner.is_empty()
            && locker.as_ref() == Some(&name)
        {
            locker = None;
            backend.screen_locked(false);
        }
    }
    Ok(())
}
