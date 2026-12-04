//! X11, XKB and `XRecord` protocol numbers, keysyms and the timing of the backend.

pub const X11_WHEEL_BUTTONS: [u8; 4] = [4, 5, 6, 7];
pub const X11_KEY_PRESS: u8 = 2;
pub const X11_BUTTON_PRESS: u8 = 4;
pub const X11_KEY_RELEASE: u8 = 3;
pub const XRECORD_FROM_SERVER: u8 = 0;
pub const XRECORD_START_OF_DATA: u8 = 4;
pub const XRECORD_ALL_CLIENTS: u32 = 3;
pub const XKB_USE_CORE_KBD: u16 = 0x0100;
pub const MAX_XKB_GROUPS: usize = 4;
pub const XRECORD_EVENT_SIZE_BYTES: usize = 32;
pub const XRECORD_EVENT_TYPE_MASK: u8 = 0x7F;
pub const XKB_GROUP_STATE_SHIFT: u32 = 13;
pub const XKB_GROUP_STATE_MASK: u16 = 0x3;
pub const MAX_TRACKED_FOCUS_WINDOWS: usize = 256;
pub const MAX_WINDOW_ANCESTOR_DEPTH: usize = 16;
pub const BACKSPACE_KEYSYM: u32 = 0xFF08;
pub const SHIFT_L_KEYSYM: u32 = 0xFFE1;
pub const LEFT_KEYSYM: u32 = 0xFF51;
/// Ctrl+V, which pastes the text of an abbreviation (`X11Backend::inject_text_expansion`).
pub const CONTROL_L_KEYSYM: u32 = 0xFFE3;
pub const V_KEYSYM: u32 = 0x0076;
pub const X11_MIN_KEYCODE: u8 = 8;
pub const X11_MAX_KEYCODE: u8 = 255;

pub const KEYBOARD_LISTENER_START_TIMEOUT_SECONDS: f64 = 5.0;
pub const KEYBOARD_LISTENER_STOP_TIMEOUT_SECONDS: f64 = 2.0;
/// An X11 injection batch waits at least this long, plus `INJECTION_SECONDS_PER_EVENT` per event, for the keys to come back.
pub const MIN_INJECTION_DEADLINE_SECONDS: f64 = 1.0;
pub const INJECTION_SECONDS_PER_EVENT: f64 = 0.02;
/// A group asked of the desktop is waited for this long before XKB is locked directly.
pub const DESKTOP_GROUP_WAIT_MS: u64 = 300;
pub const DESKTOP_GROUP_POLL_MS: u64 = 5;
/// Keys sent less than this long before a group is asked of the desktop are given the rest of it first: Cinnamon
/// switches the IBus engine with the layout, and keys still on their way were lost or came out in the next layout (no loss
/// from 150 ms on in 25 switches on Linux Mint 22.3, losses below 100 ms).
pub const DESKTOP_SWITCH_SETTLE_MS: u64 = 250;

/// The X11 clipboard (`x11_clipboard`): how long the program that holds it may take to answer everything it is asked at
/// once, its text for `{clipboard}` or all it holds before the text of an abbreviation takes its place. One that has not
/// answered by then leaves the abbreviation as typed.
pub const CLIPBOARD_ANSWER_TIMEOUT_SECONDS: f64 = 1.0;
/// Why an expansion on X11 erased nothing: the user pressed a key or a mouse button after the keys it knows
/// (`X11Backend::typed_after`), and that key is in the window already.
pub const X11_KEYS_TYPED_MEANWHILE: &str = "Пока готовилась подстановка, нажаты новые клавиши";
/// How long the text of an abbreviation stays on the clipboard after its Ctrl+V before the user's clipboard comes back.
/// Nothing says when the window has read it all, and one that asks after the clipboard came back pastes the user's own
/// text. Espanso waits 300 ms by default (`restore_clipboard_delay`, espanso.org/docs/configuration/options); half a
/// second leaves room for a busy window, as on Windows.
pub const TEXT_EXPANSION_PASTE_SETTLE_SECONDS: f64 = 0.5;
/// Keys typed after the abbreviation go after its text, so they wait for the window to ask for it, and this long after:
/// the window inserts the text once it has the answer, and a key that came before would stand before the text.
pub const TEXT_EXPANSION_LATE_KEYS_DELAY_SECONDS: f64 = 0.05;
pub const BYTES_PER_MEBIBYTE: usize = 1024 * 1024;
/// The most the clipboard may hold, all its targets together, to be put aside before the text of an abbreviation and
/// given back after it: what is larger, or comes in parts (`INCR`), leaves the abbreviation as typed.
pub const CLIPBOARD_SNAPSHOT_MAX_BYTES: usize = 64 * BYTES_PER_MEBIBYTE;
/// The most targets a clipboard is read with.
pub const CLIPBOARD_MAX_TARGETS: usize = 1024;
pub const UTF8_MAX_BYTES_PER_CHARACTER: usize = 4;
/// `GetProperty` counts what it reads in 32-bit units; an atom or a time in a property is one such unit (format 32).
pub const PROPERTY_UNIT_BYTES: usize = 4;
pub const PROPERTY_FORMAT_WORDS: u8 = 32;
pub const PROPERTY_FORMAT_BYTES: u8 = 8;
/// The bytes of a `ChangeProperty` request before its data.
pub const CHANGE_PROPERTY_HEADER_BYTES: usize = 24;
/// The server counts time in milliseconds of 32 bits, which wrap around: a time is before another when it is less than
/// half of the range behind it.
pub const SERVER_TIME_HALF_RANGE: u32 = 1 << 31;
/// The atoms of the clipboard (ICCCM, section 2): the selection, the properties of this program's window that the owner
/// writes the data in and that tell the server's time, the targets of the text, and the targets that are no data of the
/// clipboard but ask about it or do something (`MULTIPLE`, `DELETE`, a clipboard manager's `SAVE_TARGETS`).
pub const CLIPBOARD_SELECTION: &str = "CLIPBOARD";
pub const CLIPBOARD_DATA_PROPERTY: &str = "KEYSWITCH_CLIPBOARD";
pub const CLIPBOARD_TIME_PROPERTY: &str = "KEYSWITCH_CLIPBOARD_TIME";
pub const TARGETS_TARGET: &str = "TARGETS";
pub const TIMESTAMP_TARGET: &str = "TIMESTAMP";
pub const INCR_TYPE: &str = "INCR";
pub const ATOM_TYPE: &str = "ATOM";
pub const INTEGER_TYPE: &str = "INTEGER";
pub const UTF8_STRING_TARGET: &str = "UTF8_STRING";
pub const TEXT_TARGET: &str = "TEXT";
pub const UTF8_MIME_TARGET: &str = "text/plain;charset=utf-8";
/// ISO Latin-1 text.
pub const STRING_TARGET: &str = "STRING";
pub const CLIPBOARD_SERVICE_TARGETS: [&str; 7] =
    ["TARGETS", "TIMESTAMP", "MULTIPLE", "SAVE_TARGETS", "DELETE", "INSERT_SELECTION", "INSERT_PROPERTY"];
pub const CLIPBOARD_THREAD_NAME: &str = "keyswitch-clipboard";
/// Terminals, by the class of their window (`WM_CLASS`) casefolded: Ctrl+V pastes nothing there, and a line typed with
/// its Enter runs as a command. A name is found inside the class (`xterm` in `uxterm`, `wezterm` in
/// `org.wezfurlong.wezterm`); the names in `TERMINAL_APPLICATION_NAMES` are too short for that and are taken whole.
pub const TERMINAL_APPLICATION_PARTS: [&str; 21] = [
    "gnome-terminal", "konsole", "xterm", "kitty", "alacritty", "tilix", "terminator", "xfce4-terminal", "mate-terminal",
    "lxterminal", "qterminal", "wezterm", "rxvt", "terminology", "ptyxis", "kgx", "org.gnome.console", "ghostty", "tabby",
    "dev.warp", "deepin-terminal",
];
pub const TERMINAL_APPLICATION_NAMES: [&str; 5] = ["st", "st-256color", "foot", "footclient", "warp"];

/// Cinnamon keeps the layout group itself and switches it through its own service.
pub const CINNAMON_DESKTOP_NAMES: [&str; 2] = ["X-Cinnamon", "Cinnamon"];
pub const CINNAMON_BUS_NAME: &str = "org.Cinnamon";
pub const CINNAMON_OBJECT_PATH: &str = "/org/Cinnamon";
pub const CINNAMON_INTERFACE: &str = "org.Cinnamon";
pub const CINNAMON_GET_INPUT_SOURCES: &str = "GetInputSources";
pub const CINNAMON_ACTIVATE_INPUT_SOURCE: &str = "ActivateInputSourceIndex";
/// The kind of a Cinnamon input source that is an XKB layout, and how many of them one keymap holds (`keyboardManager.js`
/// leaves one of the four XKB groups free).
pub const CINNAMON_XKB_SOURCE: &str = "xkb";
pub const CINNAMON_LAYOUTS_PER_KEYMAP: usize = 3;
pub const CINNAMON_DBUS_CALL_TIMEOUT_MS: u64 = 1000;

pub const ATSPI_MAX_TRAVERSED_CHILDREN: usize = 64;
pub const ATSPI_MAX_VISITED_NODES: usize = 128;
pub const FIELD_AFTER_CARET_MAX_CHARACTERS: i64 = 128;
pub const ATSPI_CALL_TIMEOUT_MS: u64 = 50;
pub const ATSPI_FIELD_READ_DEADLINE_SECONDS: f64 = 0.15;
/// What GTK4 shows for each character of a hidden entry exposed as ordinary text.
pub const PASSWORD_MASKS: [char; 3] = ['•', '●', '*'];

/// `AtspiStateType` and `AtspiRole` numbers (Atspi 2.0 typelib).
pub const ATSPI_STATE_EDITABLE: u32 = 7;
pub const ATSPI_STATE_FOCUSED: u32 = 12;
pub const ATSPI_ROLE_PASSWORD_TEXT: u32 = 40;


pub const APP_ID: &str = "io.github.olegius88.KeySwitch";
pub const APP_NAME: &str = "KeySwitch";
pub const BACKEND_LABEL: &str = "X11 RECORD + XTEST";

/// Where the XKB options of the desktop are read (`system_keys_native`): the root window property of the X server, at most
/// this many 32-bit words of it (the five names of the rules, well under a kilobyte), and GNOME's settings.
pub const XKB_RULES_NAMES_ATOM: &[u8] = b"_XKB_RULES_NAMES";
pub const XKB_RULES_NAMES_MAX_WORDS: u32 = 1024;
pub const GNOME_INPUT_SOURCES_SCHEMA: &str = "org.gnome.desktop.input-sources";
pub const GNOME_XKB_OPTIONS_KEY: &str = "xkb-options";

/// Blocks of the C heap from this size up are mapped on their own and handed back to the system when freed. glibc
/// starts with this threshold and raises it to the size of each larger block freed (`man 3 mallopt`), so the tables a
/// start reads and drops pushed later model tables into the heap, where they stayed as holes; set once, the threshold
/// no longer moves.
pub const HEAP_MMAP_THRESHOLD_BYTES: i32 = 128 * 1024;

/// How GTK is told not to open OpenGL with the display (https://docs.gtk.org/gtk4/running.html): `GDK_DISABLE=gl` from
/// GTK 4.16 on, `GDK_DEBUG=gl-disable` before it. Left alone when the user set either variable, or chose a renderer
/// other than cairo (the only one that draws without OpenGL) in `GSK_RENDERER`.
pub const GTK_GL_SWITCH_MINOR_VERSION: u32 = 16;
pub const GTK_GL_OFF: (&str, &str) = ("GDK_DISABLE", "gl");
pub const GTK_GL_OFF_BEFORE_SWITCH: (&str, &str) = ("GDK_DEBUG", "gl-disable");
pub const GTK_RENDERER_VARIABLE: &str = "GSK_RENDERER";
pub const GTK_RENDERER_WITHOUT_GL: &str = "cairo";

/// The correction sound (`sound`). What the settings window adds when a chosen file did not play: the formats the players
/// and libcanberra read best (libcanberra reads WAV and Ogg Vorbis alone).
pub const SOUND_FILE_FORMATS: &str = "Надёжнее всего файлы WAV и OGG.";
/// How often the sound thread looks whether a player has finished, and whether a new sound or the end has come.
pub const SOUND_POLL_MS: u64 = 20;
/// How long closing the program waits for the sound thread to stop what plays. It notices within `SOUND_POLL_MS`; a thread
/// held inside libcanberra (its PulseAudio driver waits for the sound server) is left behind, and the program ends without it.
pub const SOUND_CLOSE_WAIT_SECONDS: f64 = 0.5;
/// The event of the user's sound theme played when no file is set (the freedesktop.org sound naming specification).
pub const SOUND_THEME_EVENT: &str = "bell";
/// Files of the common sound themes, tried when the theme's event does not play.
pub const SYSTEM_SOUND_FILES: [&str; 4] = [
    "/usr/share/sounds/freedesktop/stereo/bell.oga",
    "/usr/share/sounds/freedesktop/stereo/message.oga",
    "/usr/share/sounds/ocean/stereo/bell.oga",
    "/usr/share/sounds/oxygen/stereo/Oxygen-Sys-App-Message.ogg",
];
/// The players of a sound file, in the order they are tried: PipeWire's and PulseAudio's read the file with libsndfile
/// and fail on one it cannot read. ALSA's `aplay` plays a file it does not recognise as raw noise and still ends well
/// even when told the file is a WAV (`-t wav`), so it plays the program's own chime alone.
pub const SOUND_FILE_PLAYERS: [&str; 2] = ["pw-play", "paplay"];
pub const CHIME_PLAYER: &str = "aplay";
pub const CHIME_PLAYER_ARGUMENTS: [&str; 3] = ["-q", "-t", "wav"];
/// The extensions the file chooser offers first: what libsndfile and libcanberra read.
pub const SOUND_FILE_SUFFIXES: [&str; 6] = ["wav", "ogg", "oga", "flac", "opus", "mp3"];
/// The program's own chime, written once into its data folder: a short soft tone with a quick rise and a linear fall.
pub const CHIME_FILE_NAME: &str = "correction-chime.wav";
pub const CHIME_SAMPLE_RATE_HZ: u32 = 22_050;
pub const CHIME_DURATION_MS: u32 = 55;
pub const CHIME_ATTACK_MS: u32 = 4;
pub const CHIME_PITCH_HZ: f64 = 880.0;
pub const CHIME_AMPLITUDE: f64 = 12_000.0;
pub const MILLISECONDS_PER_SECOND: u32 = 1000;
/// A canonical PCM WAV file: the RIFF header with its `fmt ` chunk is this long, of which the size field counts all but
/// the first eight bytes; the `fmt ` chunk's body; the PCM format tag; one channel of 16-bit samples.
pub const WAV_HEADER_BYTES: u32 = 44;
pub const WAV_RIFF_PREAMBLE_BYTES: u32 = 8;
pub const WAV_FMT_CHUNK_BYTES: u32 = 16;
pub const WAV_FORMAT_PCM: u16 = 1;
pub const WAV_CHANNELS: u16 = 1;
pub const WAV_BITS_PER_SAMPLE: u16 = 16;
/// The one count of bits in a byte of this crate: for the samples of the chime, and for the key bitmaps of evdev
/// (`wayland_native`).
pub const BITS_PER_BYTE: usize = 8;
/// libcanberra, opened when the first sound needs it: its library, the id of every sound the program plays through it
/// (to ask whether it still plays and to stop it), and the properties of a sound (`canberra.h`).
pub const CANBERRA_LIBRARY: &str = "libcanberra.so.0";
pub const CANBERRA_SOUND_ID: u32 = 1;
pub const CANBERRA_APPLICATION_ID: &std::ffi::CStr = c"application.id";
pub const CANBERRA_APPLICATION_NAME: &std::ffi::CStr = c"application.name";
pub const CANBERRA_EVENT_ID: &std::ffi::CStr = c"event.id";
pub const CANBERRA_MEDIA_FILENAME: &std::ffi::CStr = c"media.filename";
pub const CANBERRA_MEDIA_ROLE: &std::ffi::CStr = c"media.role";
pub const CANBERRA_EVENT_ROLE: &std::ffi::CStr = c"event";
pub const CANBERRA_THEME_NAME: &std::ffi::CStr = c"canberra.xdg-theme.name";
