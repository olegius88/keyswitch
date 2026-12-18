//! Platform-neutral facts about key events, and the bounds of what a platform reads from a field.

// Internal modifier bits intentionally match the X11 core masks. Platform backends normalize their
// native state into these values before emitting an event, keeping the engine independent from an
// operating system API.
pub const SHIFT_MASK: u32 = 1 << 0;
pub const LOCK_MASK: u32 = 1 << 1;
pub const CONTROL_MASK: u32 = 1 << 2;
pub const ALT_MASK: u32 = 1 << 3;
pub const SUPER_MASK: u32 = 1 << 6;
/// The modifiers of a chord, Caps Lock aside: a key pressed with any of them held is no plain key.
pub const CHORD_MODIFIERS_MASK: u32 = SHIFT_MASK | CONTROL_MASK | ALT_MASK | SUPER_MASK;
/// The chords that paste the clipboard in a text field on Windows and Linux, as (modifiers, key name casefolded): Ctrl+V,
/// Ctrl+Shift+V and Shift+Insert. A backend that can keep them back names them (`InputBackend::kept_paste_chords`).
pub const PASTE_CHORDS: [(u32, &str); 3] = [(CONTROL_MASK, "v"), (CONTROL_MASK | SHIFT_MASK, "v"), (SHIFT_MASK, "insert")];
/// The keyboard event pair (down, up) `complete_action` sends for one key.
pub const COMPLETED_ACTION_EVENT_COUNT: i32 = 2;
/// Language layout groups the application works with: 0 (EN) and 1 (RU). A third language would need
/// a third physical layout group, which nothing supports yet.
pub const LAYOUT_GROUP_COUNT: i32 = 2;
/// Layout group a synthetic pointer event carries: it belongs to no layout.
pub const POINTER_EVENT_GROUP: i32 = -1;
/// Key name of the event a turned mouse wheel or a touchpad scroll gives (Ctrl+wheel zooms, Shift+wheel scrolls sideways).
/// It is no key and moves no caret: all it does is end a lone press of the layout switch key, so the backends report it
/// and the engine queues it only while that key is set.
pub const WHEEL_KEY_NAME: &str = "Wheel";
/// Key name of the event a pressed mouse button gives: a click may move the caret, and it types nothing.
pub const POINTER_KEY_NAME: &str = "Pointer";
/// Key name of a key event that carries a character instead of a key position (`VK_PACKET` on
/// Windows, sent with `KEYEVENTF_UNICODE` by remote control and on-screen keyboards).
pub const UNICODE_PACKET_KEY_NAME: &str = "Packet";

/// The `FieldContext::source` of a field built from the keys the engine observed, and not read from the application: it
/// shows nothing of the field to check.
pub const OBSERVED_FIELD_SOURCE: &str = "observed";
pub const FIELD_CONTEXT_MAX_CHARACTERS: usize = 512;
pub const FIELD_CONTEXT_APPLICATION_MAX_CHARACTERS: usize = 128;
pub const FIELD_CONTEXT_FIELD_ID_MAX_CHARACTERS: usize = 128;
pub const FIELD_CONTEXT_SOURCE_MAX_CHARACTERS: usize = 32;
pub const FIELD_INPUT_BUFFER_MAX_CHARACTERS: usize = 1;

pub const INPUT_DELAY_LATE_MS: i64 = 100;
pub const INPUT_DELAY_UNSTAMPED_MS: i64 = 60_000;
pub const INPUT_DELAY_SLOW_CALLBACK_MS: i64 = 20;
pub const HOOK_GAP_MS: i64 = 280;
