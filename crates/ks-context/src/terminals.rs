//! Which programs are terminals, by the name the system gives the program in front: the class of a window on X11 and Wayland, the name of a process on
//! Windows, `localizedName` with the name of the bundle on a Mac. A line typed there with its Enter runs as a command, and Ctrl+V pastes nothing in most.
use crate::constants::{TERMINAL_APPLICATION_NAMES, TERMINAL_APPLICATION_PARTS};
use ks_text::pystr;

/// Whether the program called `application` is a terminal: by a part of `TERMINAL_APPLICATION_PARTS` inside its name, or by a name of
/// `TERMINAL_APPLICATION_NAMES` as the whole of it or of its first word, in any case.
#[must_use]
pub fn terminal_application(application: &str) -> bool {
    let name = pystr::casefold(application);
    let first = name.split(' ').next().unwrap_or_default();
    TERMINAL_APPLICATION_NAMES.contains(&first.strip_suffix(".exe").unwrap_or(first)) || TERMINAL_APPLICATION_PARTS.iter().any(|part| name.contains(part))
}
