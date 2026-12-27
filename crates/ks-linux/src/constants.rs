//! X11, XKB and `XRecord` protocol numbers, keysyms and the timing of the backend.

pub const X11_WHEEL_BUTTONS: [u8; 4] = [4, 5, 6, 7];
pub const X11_KEY_PRESS: u8 = 2;
pub const X11_BUTTON_PRESS: u8 = 4;
pub const X11_KEY_RELEASE: u8 = 3;
pub const XRECORD_FROM_SERVER: u8 = 0;
pub const XRECORD_FROM_CLIENT: u8 = 1;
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
/// Where the terminals of the user are, and how far a program is looked back to the window it was started in.
pub const TERMINALS_FOLDER: &str = "/dev/pts";
pub const MAX_PROCESS_ANCESTOR_DEPTH: usize = 32;
pub const BACKSPACE_KEYSYM: u32 = 0xFF08;
pub const BACKSPACE_KEY_NAME: &str = "BackSpace";
pub const SHIFT_L_KEYSYM: u32 = 0xFFE1;
pub const LEFT_KEYSYM: u32 = 0xFF51;
/// Ctrl+V, which pastes the text of an abbreviation (`X11Backend::inject_text_expansion`).
pub const CONTROL_L_KEYSYM: u32 = 0xFFE3;
pub const V_KEYSYM: u32 = 0x0076;
/// Tab, grabbed while the text of an abbreviation is shown at the caret (`X11Backend::want_tab`).
pub const TAB_KEYSYM: u32 = 0xFF09;
pub const TAB_KEY_NAME: &str = "Tab";
/// The modifiers of a core state (its low byte), and those a grab of Tab leaves to the key: Caps Lock (`LockMask`) and
/// Num Lock (`Mod2Mask`), which change no Tab. A Tab with any other (Shift, Ctrl, Alt) is the window's.
pub const X11_MODIFIER_BITS: u16 = 0xFF;
pub const X11_LOCK_MODIFIER: u16 = 1 << 1;
pub const X11_NUM_LOCK_MODIFIER: u16 = 1 << 4;
/// The core modifiers of Shift and Ctrl (`ShiftMask`, `ControlMask`).
pub const X11_SHIFT_MODIFIER: u16 = 1 << 0;
pub const X11_CONTROL_MODIFIER: u16 = 1 << 2;
pub const SHIFT_R_KEYSYM: u32 = 0xFFE2;
pub const CONTROL_R_KEYSYM: u32 = 0xFFE4;
pub const INSERT_KEYSYM: u32 = 0xFF63;
/// The paste chords (`ks_backend::constants::PASTE_CHORDS`) as the server grabs them while the `@` shown for a quote
/// stands at the caret (`X11Backend::want_paste`): a keysym and the core modifiers held with it.
pub const X11_PASTE_GRABS: [(u32, u16); 3] =
    [(V_KEYSYM, X11_CONTROL_MODIFIER), (V_KEYSYM, X11_CONTROL_MODIFIER | X11_SHIFT_MODIFIER), (INSERT_KEYSYM, X11_SHIFT_MODIFIER)];
/// The modifiers a grabbed paste may be pressed with, each with the keysyms of its keys: one let go of before the paste
/// is typed goes down before it and up after it, with the first of them (`X11Backend::complete_action`).
pub const X11_PASTE_MODIFIER_KEYS: [(u16, [u32; 2]); 2] =
    [(X11_CONTROL_MODIFIER, [CONTROL_L_KEYSYM, CONTROL_R_KEYSYM]), (X11_SHIFT_MODIFIER, [SHIFT_L_KEYSYM, SHIFT_R_KEYSYM])];
pub const X11_MIN_KEYCODE: u8 = 8;
pub const X11_MAX_KEYCODE: u8 = 255;
/// `NoOperation`: the request the backend sends through the RECORD stream as a marker, with a number after its header.
pub const X11_NO_OPERATION_OPCODE: u8 = 127;
pub const X11_REQUEST_HEADER_BYTES: usize = 4;
pub const X11_MARKER_BYTES: usize = 4;
/// A request's length counts units of this many bytes.
pub const X11_REQUEST_UNIT_BYTES: usize = 4;
/// What an XTest device has in its name: "Virtual core XTEST keyboard".
pub const XTEST_DEVICE_NAME_MARK: &str = "XTEST";
/// The XInput version the hold asks for: XI2 grabs a slave keyboard.
pub const XINPUT_MAJOR_VERSION: u16 = 2;
pub const XINPUT_MINOR_VERSION: u16 = 2;
/// `XIAnyModifier`: a passive grab is given up with every modifier it was made with.
pub const XINPUT_ANY_MODIFIER: u32 = 1 << 31;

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
/// After the desktop has switched the group, keys are held back this long: Cinnamon goes on to switch the IBus engine, and
/// keys sent meanwhile were handled wrong although the server already showed the new group. A correction sent after the
/// switch (two BackSpaces and two keys, `INPUT_METHOD_KEY_GAP_MS` apart) came out right in 7 of 15 runs at once, 8 of 15
/// after 50 ms, 20 of 20 after 100, 150 and 200 ms (Linux Mint 22.3); with no gap between the keys, 13, 8 and 10 of 20.
pub const DESKTOP_ENGINE_SETTLE_MS: u64 = 150;
/// With an input method in the session, keys sent at once came out of order or went missing: it takes them after the X
/// server, one at a time. On Linux Mint 22.3 (IBus) a burst like a correction's, 11 erasures and `я ожидал, что` typed
/// again, came through whole in 4 of 30 runs with no gap between the events, 27 with 1 ms, 29 with 2 ms, 30 with 3 and 5 ms.
/// Each key the backend sends waits until this long has passed since the one before.
pub const INPUT_METHOD_KEY_GAP_MS: u64 = 4;
/// The keys typed behind an Enter that was kept back wait this long after it. With an input method the window gets an Enter
/// back from it and the text of a letter from it, one by each way, and a letter sent right behind the Enter could come first:
/// `ок`, Enter and `да` sent `окда` (IBus in a GNOME 46 session on a loaded machine).
pub const INPUT_METHOD_ENTER_SETTLE_MS: u64 = 50;
/// The variables that name the input method of a session: the toolkits' modules by name, and `XMODIFIERS` as `@im=<name>`.
pub const INPUT_METHOD_MODULE_VARIABLES: [&str; 2] = ["GTK_IM_MODULE", "QT_IM_MODULE"];
pub const XMODIFIERS_VARIABLE: &str = "XMODIFIERS";
pub const XMODIFIERS_INPUT_METHOD_PREFIX: &str = "@im=";
/// The input methods that take keys after the server: IBus (measured above) and Fcitx.
pub const PACED_INPUT_METHODS: [&str; 3] = ["ibus", "fcitx", "fcitx5"];
/// The keys taken from the window with the word before them still to be corrected (`X11Backend::want_enter`): Enter and the
/// one of the keypad, with the core modifiers they are taken with. Any other modifier leaves the chord to the window.
pub const RETURN_KEYSYM: u32 = 0xFF0D;
pub const KP_ENTER_KEYSYM: u32 = 0xFF8D;
pub const X11_ENTER_MODIFIERS: [u16; 4] = [0, X11_SHIFT_MODIFIER, X11_CONTROL_MODIFIER, X11_SHIFT_MODIFIER | X11_CONTROL_MODIFIER];
/// The same keys by their names, and the modifiers that make another chord of one: with one of them down it is the window's.
pub const ENTER_KEY_NAMES: [&str; 2] = ["Return", "KP_Enter"];
pub const ENTER_CHORD_BREAKERS: [&str; 7] = ["Alt_L", "Alt_R", "Meta_L", "Meta_R", "Super_L", "Super_R", "ISO_Level3_Shift"];
/// The RECORD stream is waited for this long to bring back a marker, so that the keys the server handled before it have reached
/// the engine: within a few milliseconds on Linux Mint 22.3.
pub const RECORD_MARKER_WAIT_MS: u64 = 250;
/// The physical keyboards held through a correction are let go after this long without a step of it (a key sent, a layout
/// switched): KeySwitch hangs, and the user's keys must not stay held. A correction takes 0.2 to 0.4 s on Linux Mint 22.3.
pub const HOLD_WATCHDOG_IDLE_MS: u64 = 1500;
/// At the end of a correction the held keys are typed again in rounds, the keys that came meanwhile in the next one, at most
/// this many before the keyboards are let go.
pub const HOLD_RELEASE_ROUNDS: usize = 8;
/// A watchdog that finds the correction stalled while it is inside the backend (typing, or waiting for the desktop) looks
/// again this much later.
pub const HOLD_WATCHDOG_RETRY_MS: u64 = 50;
/// A correction inside the backend that takes no step for this long is stuck, and the watchdog lets the keyboards go all the
/// same: the longest step that is not, a layout asked of the desktop, is two calls of up to a second each and 0.3 s of waiting
/// for the server to show the group.
pub const HOLD_WATCHDOG_STUCK_MS: u64 = 4000;
/// After a hold, a key the replay pressed while the user still held it is looked at this often, for this long, to be let go
/// on the XTEST device once the keyboard has it up.
pub const HOLD_SETTLE_POLL_MS: u64 = 50;
pub const HOLD_SETTLE_WATCH_MS: u64 = 5000;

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

/// What the lock screen of a desktop says on the session bus as it comes up and goes (`org.xfce.ScreenSaver`,
/// `org.gnome.ScreenSaver`, `org.kde.screensaver` and the like: the last part of the interface, its case aside).
pub const LOCK_SCREEN_SIGNAL: &str = "ActiveChanged";
pub const LOCK_SCREEN_INTERFACE_SUFFIX: &str = ".screensaver";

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

/// GNOME Shell on X11 keeps the layout group itself too: it is asked of KeySwitch's extension of the Shell, which the Shell's
/// own interface turns on (`org.gnome.Shell.Extensions` at `/org/gnome/Shell` of GNOME Shell 46).
pub const GNOME_SHELL_OBJECT_PATH: &str = "/org/gnome/Shell";
pub const GNOME_SHELL_ENABLE_EXTENSION: &str = "EnableExtension";
pub const GNOME_SHELL_GET_STATE: &str = "GetState";
pub const GNOME_SHELL_ACTIVATE_LAYOUT: &str = "ActivateLayout";
pub const GNOME_SHELL_CALL_TIMEOUT_MS: u64 = 1000;
/// A desktop that keeps the group (Cinnamon, GNOME Shell with KeySwitch's extension) is asked whether it answers this many
/// times, this far apart, each time allowed to turn the extension on: the program may start before the desktop is on the
/// session bus or has loaded its extensions. Then this far apart, without turning anything on: an extension the user turns on
/// later is picked up, one the user turned off is left off.
pub const DESKTOP_ATTACH_EAGER_ATTEMPTS: usize = 30;
pub const DESKTOP_ATTACH_EAGER_RETRY_MS: u64 = 2000;
pub const DESKTOP_ATTACH_PATIENT_RETRY_MS: u64 = 30_000;
/// `DESKTOP_ENGINE_SETTLE_MS` of GNOME Shell 46 on Xorg: two BackSpaces and two keys sent 150 ms after its switch came out
/// right in 30 of 32 runs (the first letter came out in the old layout), 200, 250 and 300 ms after it in 20 of 20.
pub const GNOME_ENGINE_SETTLE_MS: u64 = 300;
/// The Shell builds its keymap of three layouts at most, as Cinnamon does (`MAX_LAYOUTS_PER_GROUP - 1` in
/// `keyboardManager.js` of GNOME Shell 46): the fourth group holds the layout of the interface's language.
pub const GNOME_LAYOUTS_PER_KEYMAP: usize = 3;
/// `XDG_CURRENT_DESKTOP` names GNOME Shell sessions by this name, and GNOME Flashback, which runs without the Shell, by the
/// other.
pub const GNOME_DESKTOP_NAME: &str = "GNOME";
pub const GNOME_FLASHBACK_DESKTOP_NAME: &str = "GNOME-Flashback";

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
/// The one count of bits in a byte of this crate: for the samples of the chime, for the key bitmaps of evdev
/// (`wayland_native`) and for those of the X server (`XQueryKeymap`, a bit a key, in `x11_native`).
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

// ---- the mouse pointer kept off the line typed on (`pointer_x11`)
/// The versions of the extensions it speaks: `GetCursorImage` came with `XFixes` 1, `GetMonitors` with `RandR` 1.5.
pub const XFIXES_VERSION: (u32, u32) = (5, 0);
pub const RANDR_VERSION: (u32, u32) = (1, 5);
/// Where the opacity of a pixel of the pointer's picture is (ARGB), and the least that counts as drawn: the soft shadow under
/// a pointer hides no letter.
pub const POINTER_ALPHA_SHIFT: u32 = 24;
pub const POINTER_DRAWN_ALPHA_MIN: u32 = 0x60;
