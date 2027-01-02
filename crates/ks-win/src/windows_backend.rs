//! Windows keyboard backend built around a small, testable native API.
//!
//! A private `_name` of the Python is `name` here, and methods live on the shared `Inner` that the hook thread also
//! holds. `switch_group_inner` and `inject_correction_inner` keep their underscore, because `switch_group` and `inject_correction`
//! exist beside them.
//!
//! Two threads run this code, and the Python's interpreter lock is gone, so each field says how it is shared:
//!
//! * The hook thread runs `handle_native` for every key of the system, and every key waits for its answer. It takes only
//!   small mutexes that are held for field copies, reads atomics, and makes short calls that read system state. It
//!   never sends input: `SendInput` makes the system call the hook, which would then wait for itself.
//! * The engine's worker types corrections. It holds `inject_lock` across `SendInput` and across its waits for a layout,
//!   and the hook never takes that lock. `hold` is taken by both, and never across `SendInput` or a wait.
//!
//! Whatever types keys holds `inject_lock`: a correction, a withheld Enter, the held keys typed again. A second thread
//! types too, the job the hook starts to give the keyboard back (`run_release_job`), and the lock keeps the keys of the
//! two together and in order; the engine begins its holds under it as well, so that the job never ends a hold the
//! engine has just begun. `stop` types without it, as it always did: it runs on the window's thread, which must not
//! stand still for as long as a worker holds the lock, through its waits for a layout and for a window to come to the
//! front. So do the mask key (`send_mask`) and the copy keys of a selection hotkey (`copied_selection`), which are no
//! part of any text.
//!
//! A panic cannot unwind into the system's call of the hook, so `call_listener` stops one there and lets the key pass.
//! Nothing on that path indexes or unwraps all the same: what the Python's callback would have raised lets the key pass.

use ks_cast::To as _;
use std::cell::Cell;
use std::collections::{BTreeSet, VecDeque};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use ks_backend::constants::{
    ALT_MASK, CONTROL_MASK, LAYOUT_GROUP_COUNT, LOCK_MASK, PASTE_CHORDS, POINTER_EVENT_GROUP, SHIFT_MASK, SUPER_MASK,
    UNICODE_PACKET_KEY_NAME,
};
use ks_backend::selected_text::{SOURCE_CLIPBOARD, SOURCE_UIA};
use ks_backend::{
    BackendError, BackendProbe, FocusInfo, HookGap, InputBackend, InputDelay, InputDelayReport, Injection, KeyDisposition,
    KeyEvent, KeyFilter, KeyListener, RefusalReason, ReportedSelection, ScreenAnchor, SelectedText, SelectionError, SelectionRefused,
    TextExpansion,
};
use ks_config::config::SettingsStore;
use ks_config::constants::{APPLICATIONS_REMOTE_KEY_INTERVAL_MS, DEFAULT_REMOTE_KEY_INTERVAL_MS};
use ks_config::selection_commands::caret_steps;
use ks_text::pystr;
use ks_text::russian_text::{SECONDS, quantity};

use crate::constants::{
    CHORDS_OF_WINDOWS_WITH_ALT, HOTKEYS_OF_ONE_KEY,
    ALT_KEYS, CF_UNICODETEXT, KEYBOARD_RUSSIAN, KEYBOARD_US, NO_ENGLISH_LAYOUT, NO_RUSSIAN_LAYOUT, SCAN_CODE_F, VK_F, CHROMIUM_WINDOW_CLASS, CLIPBOARD_SNAPSHOT_MAX_BYTES, CONSOLE_WINDOW_CLASSES, CONTROL_KEYS, DWORD_MASK,
    ENGINE_HOLD_MAX_MS, HELD_KEY_RETRY_POLL_SECONDS, HELD_KEY_RETRY_SECONDS, HOOK_SILENCE_MS, KEY_IN_FLIGHT_POLL_SECONDS, KEY_IN_FLIGHT_WAIT_SECONDS,
    KEPT_ENTER_CHORD_KEYS, KEYBOARD_LISTENER_START_TIMEOUT_SECONDS, KEYBOARD_LISTENER_STOP_TIMEOUT_SECONDS, LANG_ENGLISH, LANG_RUSSIAN,
    LAYOUT_SWITCH_FAST_POLL_SECONDS, LAYOUT_SWITCH_FAST_POLL_WINDOW_SECONDS, LAYOUT_SWITCH_POLL_SECONDS, LAYOUT_SWITCH_WINDOW_FALLBACK_SECONDS, LOWORD_MASK, MILLISECONDS_PER_SECOND, MINTTY_SYNC_CLASS_PREFIX, MINTTY_TABS_CLASS_PREFIX, MINTTY_WINDOW_CLASS, MODIFIER_KEYS, MODIFIER_RECHECK_GAP_MS, PUTTY_WINDOW_CLASSES, REMOTE_INPUT_APPLICATIONS,
    REMOTE_KEY_INTERVAL_MAX_MS, LINE_BREAK_MAX_BYTES, SCI_GETCHARAT, SCI_GETCODEPAGE, SCI_GETLENGTH, SCI_GETREADONLY, SCI_GETSELECTIONEMPTY, SCI_GETSELECTIONEND,
    SCI_GETSELECTIONS, SCI_GETSELECTIONSTART, SCI_SETSELECTION, SCINTILLA_SELECTION_MAX_BYTES, SCINTILLA_WINDOW_CLASS, SOURCE_SCINTILLA, TRANSLATIONS_KEPT_MAX,
    KEYPAD_SLASH_KEY_NAME, KEYS_TYPED_BY_VIRTUAL_KEY, PRIMARY_LANGID_MASK, SCAN_CODE_LEFT_SHIFT, SCAN_CODE_RIGHT_SHIFT, SELECTION_ACCESSIBILITY_POLL_SECONDS, SELECTION_ACCESSIBILITY_WAIT_SECONDS, SELECTION_CLIPBOARD_POLL_SECONDS, SELECTION_CLIPBOARD_TIMEOUT_SECONDS,
    SELECTION_COMMAND_MAX_CHARACTERS, SELECTION_PASTE_CONFIRM_SECONDS, SHELL_TRAY_WINDOW_CLASSES, SHIFT_KEYS, SLOW_FIELD_POLL_SECONDS,
    SHORTCUT_KEY_UP_POLL_SECONDS, SHORTCUT_KEY_UP_WAIT_SECONDS, SLOW_FIELD_MAX_TEXT_UNITS, SLOW_FIELD_WAIT_PER_KEY_SECONDS, SLOW_FIELD_WAIT_SECONDS, SLOW_INPUT_FIELD_CLASSES, SUPER_KEYS,
    TEXT_EXPANSION_PASTE_SETTLE_SECONDS, TEXT_EXPANSION_REMOTE_MAX_KEYS,
    UNOWNED_HOLD_MAX_MS, UNSEEN_INPUT_MIN_TIMES, VK_0, VK_9, VK_A, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F24,
    VK_CANCEL, VK_HOME, VK_INSERT, VK_LAST, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_MENU_MASK, VK_NEXT, VK_OEM_1,
    VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS,
    VK_PACKET, VK_PAUSE, VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP, VK_V, VK_Z, WINDOWS_LAYOUT_SETTLE_SECONDS, WINDOWS_LAYOUT_SWITCH_TIMEOUT_SECONDS, WINDOWS_TYPED_EVENT_SETTLE_SECONDS,
    WINDOWS_TYPED_SETTLE_MAX_SECONDS, VK_KEY_SCAN_SHIFT, VK_KEY_SCAN_UNSHIFTED,
    WITHHELD_ACTION_MAX_MS, WORK_WINDOW_RETURN_TIMEOUT_SECONDS,
};
use crate::log;
use ks_ui::pointer_aside::{KeyWatcher, watched};
use ks_ui::trouble::Trouble;

const LOGGER: &str = "keyswitch.windows_backend";

/// The Python's `WindowsBackendError` and `WindowsLayoutSwitchUnconfirmed` are the two variants of `BackendError`.
pub type WindowsBackendError = BackendError;

fn failed(message: impl Into<String>) -> WindowsBackendError {
    BackendError::Failed(message.into())
}

fn refused(reason: RefusalReason) -> SelectionError {
    SelectionRefused::new(reason).into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeKeyEvent {
    pub pressed: bool,
    pub virtual_key: u32,
    pub scan_code: u32,
    pub extended: bool,
    pub injected: bool,
    pub timestamp: i64,
    pub replayed: bool,
    /// Injected by another program; `injected` means `KeySwitch`'s own keys only.
    pub foreign: bool,
    /// A turn of the mouse wheel the mouse hook saw, no key.
    pub wheel: bool,
}

impl NativeKeyEvent {
    #[must_use]
    pub const fn new(pressed: bool, virtual_key: u32, scan_code: u32, extended: bool, injected: bool, timestamp: i64) -> Self {
        NativeKeyEvent { pressed, virtual_key, scan_code, extended, injected, timestamp, replayed: false, foreign: false, wheel: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeInput {
    pub pressed: bool,
    pub virtual_key: u32,
    pub scan_code: u32,
    pub extended: bool,
    pub synthetic: bool,
    pub replayed: bool,
    /// `scan_code` is a Unicode character (`KEYEVENTF_UNICODE`), not a key position.
    pub unicode: bool,
    /// A replay of a key another program injected.
    pub foreign: bool,
    /// The key is named by `virtual_key`, and `scan_code` only goes along with it (`KEYS_TYPED_BY_VIRTUAL_KEY`).
    pub by_virtual_key: bool,
}

impl NativeInput {
    #[must_use]
    pub const fn new(pressed: bool) -> Self {
        NativeInput {
            pressed,
            virtual_key: 0,
            scan_code: 0,
            extended: false,
            synthetic: true,
            replayed: false,
            unicode: false,
            foreign: false,
            by_virtual_key: false,
        }
    }

    #[must_use]
    pub const fn key(pressed: bool, virtual_key: u32) -> Self {
        NativeInput { virtual_key, ..NativeInput::new(pressed) }
    }

    #[must_use]
    pub const fn extended_key(pressed: bool, virtual_key: u32) -> Self {
        NativeInput { virtual_key, extended: true, ..NativeInput::new(pressed) }
    }

    #[must_use]
    pub const fn scan(pressed: bool, scan_code: u32) -> Self {
        NativeInput { scan_code, ..NativeInput::new(pressed) }
    }
}

/// Answers on the hook's thread whether the window must not get the key.
/// What a key pressed while the settings window waits for a hotkey says (`WindowsBackend::pick_hotkey`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickedHotkey {
    /// The hotkey pressed, as the settings write it.
    Keys(String),
    /// A key that types, edits or moves the caret: alone, or with Shift, it is no hotkey.
    NeedsModifier,
    /// Escape.
    Cancelled,
    /// A chord of Windows itself, which goes on to it: the user turns to another window. As a hotkey it would do both things.
    LeftToWindows,
}

pub type HotkeyPicker = Arc<dyn Fn(PickedHotkey) + Send + Sync>;

/// What a key pressed with the modifiers of `state` says to a window that waits for a hotkey.
#[must_use]
pub fn picked_hotkey(virtual_key: u32, state: u32) -> PickedHotkey {
    let modifiers = [("Ctrl", CONTROL_MASK), ("Alt", ALT_MASK), ("Shift", SHIFT_MASK), ("Super", SUPER_MASK)];
    let held: Vec<&str> = modifiers.into_iter().filter(|(_, mask)| state & mask != 0).map(|(name, _)| name).collect();
    if held.is_empty() && virtual_key == VK_ESCAPE {
        return PickedHotkey::Cancelled;
    }
    let of_windows = |keys: &[u32], modifier| keys.contains(&virtual_key) && state & (CONTROL_MASK | ALT_MASK | SUPER_MASK) == modifier;
    if of_windows(&CHORDS_OF_WINDOWS_WITH_ALT, ALT_MASK) || of_windows(&[VK_ESCAPE], CONTROL_MASK) {
        return PickedHotkey::LeftToWindows;
    }
    let of_one_key = (VK_F1..=VK_F24).contains(&virtual_key) || HOTKEYS_OF_ONE_KEY.contains(&virtual_key);
    if !of_one_key && state & (CONTROL_MASK | ALT_MASK | SUPER_MASK) == 0 {
        return PickedHotkey::NeedsModifier;
    }
    let key = key_name(virtual_key);
    let key = if key.len() == 1 { key.to_ascii_uppercase() } else { key };
    PickedHotkey::Keys(held.into_iter().map(str::to_owned).chain([key]).collect::<Vec<String>>().join("+"))
}

pub type HookListener = Arc<dyn Fn(NativeKeyEvent) -> bool + Send + Sync>;
/// Called on the hook's thread once the hooks are in place.
pub type HookReady = Box<dyn FnOnce() + Send>;

pub trait WindowsAPI: Send + Sync {
    fn loaded_layouts(&self) -> Result<Vec<i64>, WindowsBackendError>;
    fn foreground_layout(&self) -> i64;
    /// `foreground_layout`, `window` being the window in front `foreground_window` has just named: the hook asks for that
    /// window once a key and uses it for the layout too.
    fn foreground_layout_of(&self, window: i64) -> i64 {
        let _ = window;
        self.foreground_layout()
    }
    /// The layout of `window`, in front or not: the one of the thread its keys go to.
    fn window_layout(&self, window: i64) -> i64;
    /// Ask for `layout` where Windows asks for its own: the control with the focus, or the window in front without one;
    /// whether the request was posted.
    fn request_layout(&self, layout: i64) -> bool;
    /// Ask `window`, the window in front when `request_layout` asked its focused control, for `layout` too: only while it
    /// is still in front and its focused control is another window of its thread. Whether the request was posted.
    fn request_window_layout(&self, layout: i64, window: i64) -> bool;
    fn translate_key(&self, virtual_key: u32, scan_code: u32, state: u32, layout: i64) -> String;
    /// `VkKeyScanExW` and `MapVirtualKeyExW`: the key of `layout` that types `character`, as its virtual key, its scan code
    /// and the shift state of `VkKeyScanExW`'s high byte; None where the layout has no such key or the key no scan code.
    fn key_for_character(&self, character: char, layout: i64) -> Option<(u32, u32, u32)>;
    /// `SendInput`: how many events it took. Never called on the hook's thread.
    fn send_inputs(&self, inputs: &[NativeInput]) -> Result<usize, WindowsBackendError>;
    fn active_application(&self) -> String;
    fn foreground_window(&self) -> i64;
    fn focused_control(&self) -> i64;
    fn window_process_id(&self, window: i64) -> i64;
    /// Whether `window` is of a program with more rights than this one: Windows shows its keys to no hook of this program.
    fn window_elevated(&self, window: i64) -> bool;
    fn current_process_id(&self) -> i64;
    fn input_anchor(&self) -> Option<ScreenAnchor>;
    fn activate_window(&self, window: i64) -> bool;
    fn keep_window_inactive(&self, window: i64) -> bool;
    fn caps_lock_enabled(&self) -> bool;
    /// `GetAsyncKeyState`: whether the key is down on the keyboard right now.
    fn key_down(&self, virtual_key: u32) -> bool;
    /// `GetAsyncKeyState`: whether the system has Ctrl, Alt or Win down right now, whatever the hook has seen.
    fn shortcut_key_down(&self) -> bool;
    /// `GetTickCount`: milliseconds since boot, the clock of a hook's key time.
    fn tick_count(&self) -> i64;
    /// `GetLastInputInfo`: the time of the newest key or pointer event of the session, on the clock of `tick_count`.
    fn last_input_time(&self) -> Result<i64, WindowsBackendError>;
    /// The times of the recent key and pointer events the hooks got, newest last, and of the hooks' start.
    fn hook_input_times(&self) -> Vec<i64>;
    /// Runs the hooks on this thread until `stop_keyboard_hook`.
    fn run_keyboard_hook(&self, listener: HookListener, ready: HookReady) -> Result<(), WindowsBackendError>;
    fn stop_keyboard_hook(&self);
    /// The clipboard calls, where this Windows has them (Python: `isinstance(api, WindowsSelectionAPI)`).
    fn selection_api(&self) -> Option<&dyn WindowsSelectionAPI>;
}

fn named_key(virtual_key: u32) -> Option<&'static str> {
    Some(match virtual_key {
        VK_BACK => "BackSpace",
        VK_TAB => "Tab",
        VK_RETURN => "Return",
        VK_SHIFT => "Shift_L",
        VK_CONTROL => "Control_L",
        VK_MENU => "Alt_L",
        VK_PAUSE => "Pause",
        VK_CANCEL => "Break",
        VK_SCROLL => "Scroll_Lock",
        VK_CAPITAL => "Caps_Lock",
        VK_ESCAPE => "Escape",
        VK_SPACE => "space",
        VK_PRIOR => "Page_Up",
        VK_NEXT => "Page_Down",
        VK_END => "End",
        VK_HOME => "Home",
        VK_LEFT => "Left",
        VK_UP => "Up",
        VK_RIGHT => "Right",
        VK_DOWN => "Down",
        VK_INSERT => "Insert",
        VK_DELETE => "Delete",
        VK_LWIN => "Super_L",
        VK_RWIN => "Super_R",
        VK_LSHIFT => "Shift_L",
        VK_RSHIFT => "Shift_R",
        VK_LCONTROL => "Control_L",
        VK_RCONTROL => "Control_R",
        VK_LMENU => "Alt_L",
        VK_RMENU => "Alt_R",
        VK_OEM_1 => "semicolon",
        VK_OEM_PLUS => "equal",
        VK_OEM_COMMA => "comma",
        VK_OEM_MINUS => "minus",
        VK_OEM_PERIOD => "period",
        VK_OEM_2 => "slash",
        VK_OEM_3 => "grave",
        VK_OEM_4 => "bracketleft",
        VK_OEM_5 => "backslash",
        VK_OEM_6 => "bracketright",
        VK_OEM_7 => "apostrophe",
        VK_PACKET => UNICODE_PACKET_KEY_NAME,
        _ => return None,
    })
}

/// The clipboard as a selection hotkey found it: each format and its bytes, in the order they were offered.
///
/// `complete` is false when something on it cannot be kept as bytes and put back (a metafile, a private handle, a format
/// that would not render) or it holds more than the hotkeys keep: such a clipboard is not borrowed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardContents {
    pub formats: Vec<(u32, Vec<u8>)>,
    pub complete: bool,
}

/// One copy on the clipboard: the number every change of the clipboard raises, and the window that made the copy, 0 for
/// none.
///
/// It is read while the clipboard is open, when nobody can change it. One copy raises the number several times: 5 in
/// Notepad, 7 in Edge and 18 in `WordPad`, over 0.4 to 1.6 ms (a probe on Windows 10, 26.12.2026), so a number read in the
/// middle of a copy is of no copy at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipboardVersion {
    pub sequence: i64,
    pub owner: i64,
}

impl ClipboardVersion {
    /// Whether `now` is the same copy still. A program that makes its formats only when they are asked for raises the
    /// number with each of them, and stays the owner.
    pub(crate) fn still(self, now: ClipboardVersion) -> bool {
        self.sequence == now.sequence || (self.owner != 0 && self.owner == now.owner)
    }
}

/// What came of a write to a clipboard that was not busy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardWrite {
    /// Everything is on it, under this version.
    Written(ClipboardVersion),
    /// It holds another copy than the one to be replaced, which was left alone, or has already been replaced in turn.
    Changed,
}

/// What the selection hotkeys need of Windows besides typing: the window class and the clipboard.
///
/// Each clipboard call opens the clipboard once and closes it again; None says another program has it open, and the backend
/// asks again until its deadline.
pub trait WindowsSelectionAPI {
    fn window_class(&self, window: i64) -> String;
    /// Whether the thread of `window` shows a text caret: `GetGUIThreadInfo`'s hwndCaret, with a rcCaret that is not empty.
    fn text_caret(&self, window: i64) -> bool;
    /// The version of the clipboard at this moment, opened or not: in the middle of a copy it is of no copy (`ClipboardVersion`).
    fn clipboard_version(&self) -> ClipboardVersion;
    fn read_clipboard(&self, limit_bytes: usize) -> Option<(ClipboardContents, ClipboardVersion)>;
    fn clipboard_text(&self, limit_characters: usize) -> Option<(String, ClipboardVersion)>;
    /// Put `contents` on the clipboard in place of `over`, and only of that: the user may have copied something since it was
    /// read, and between two tries. An error says that not all of it went there; `before` is put back then, as far as it
    /// goes.
    fn write_clipboard(
        &self, contents: &ClipboardContents, over: ClipboardVersion, before: Option<&ClipboardContents>,
    ) -> Result<Option<ClipboardWrite>, WindowsBackendError>;
    /// The text and the selection of the field `window` (`WM_GETTEXT`, `EM_GETSEL`), None when it has not answered each
    /// within `FIELD_TEXT_TIMEOUT_MS`.
    fn field_text(&self, window: i64) -> Option<FieldText>;
    /// The length of the text of the field `window` in UTF-16 units, or more (`WM_GETTEXTLENGTH`), None when it has not
    /// answered within `FIELD_TEXT_TIMEOUT_MS`.
    fn field_text_length(&self, window: i64) -> Option<usize>;
    /// Whether the field `window` took `message` within `FIELD_MESSAGE_TIMEOUT_MS`.
    fn send_field_message(&self, window: i64, message: &FieldMessage) -> bool;
    /// What the field `window` answers to `message`, one that takes two numbers and gives a number, None when it has not
    /// answered within `FIELD_TEXT_TIMEOUT_MS`.
    fn field_number(&self, window: i64, message: u32, first: usize, second: usize) -> Option<usize>;
    /// `bytes` in the code page `code_page` as text; 0 is the ANSI code page of the system. Empty when there is no such
    /// code page.
    fn text_of_bytes(&self, bytes: &[u8], code_page: u32) -> String;
}

/// What an edit field holds (`WindowsSelectionAPI::field_text`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldText {
    /// As `WM_GETTEXT` gives it: a line break may be CR-LF.
    pub text: String,
    /// The start and the end of the selection, the same where there is none, in the field's positions: UTF-16 units, a
    /// line break one.
    pub selection: (usize, usize),
}

/// A selection or text put into a field by a message of its own rather than by keys (`WindowsBackend::replace_in_slow_field`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldMessage {
    /// `EM_SETSEL`: the text between these positions selected.
    Select(usize, usize),
    /// `EM_REPLACESEL`: this text in place of the selection, which can be undone.
    Replace(String),
}

/// The text of a field before `position` (`FieldText::selection`), None past its end or inside a character. Notepad of
/// Windows 11 gives its line breaks as CR-LF and counts each as one position (a virtual machine, 04.12.2026).
fn text_before_position(text: &str, position: usize) -> Option<&str> {
    let mut counted = 0;
    let mut after_return = false;
    for (index, character) in text.char_indices() {
        // The LF of a CR-LF is no position of its own.
        if !(after_return && character == '\n') {
            if counted == position {
                return text.get(..index);
            }
            counted += character.len_utf16();
        }
        after_return = character == '\r';
    }
    (counted == position).then_some(text)
}

/// Where the caret of `field` stands when nothing is selected and the text before it ends with `shown`.
fn caret_after(field: &FieldText, shown: &str) -> Option<usize> {
    let (start, end) = field.selection;
    (start == end).then_some(end).filter(|&caret| text_before_position(&field.text, caret).is_some_and(|before| before.ends_with(shown)))
}

/// How many bytes at the end of `bytes` are a line break.
fn line_break_at_end(bytes: &[u8]) -> usize {
    if bytes.ends_with(b"\r\n") { LINE_BREAK_MAX_BYTES } else { usize::from(bytes.ends_with(b"\n") || bytes.ends_with(b"\r")) }
}

/// The bytes `positions` of the Scintilla editor `field`, None when it does not answer. One comes as a signed character,
/// its sign in the bits above it.
fn scintilla_bytes(api: &dyn WindowsSelectionAPI, field: i64, positions: Range<usize>) -> Option<Vec<u8>> {
    positions.map(|position| api.field_number(field, SCI_GETCHARAT, position, 0).map(ks_cast::To::low::<u8>)).collect()
}

/// Leaves the line break at the end of the selection of the Scintilla editor `field` out of it, None when it does not
/// answer. A line selected as a whole, by a click beside its number or three on it, has its line break selected too: typed
/// over, it would be gone, and the line below would go on in this one.
fn leave_line_break_out(api: &dyn WindowsSelectionAPI, field: i64) -> Option<()> {
    let start = api.field_number(field, SCI_GETSELECTIONSTART, 0, 0)?;
    let end = api.field_number(field, SCI_GETSELECTIONEND, 0, 0)?;
    let line_break = line_break_at_end(&scintilla_bytes(api, field, start.max(end.saturating_sub(LINE_BREAK_MAX_BYTES))..end)?);
    if line_break != 0 {
        api.field_number(field, SCI_SETSELECTION, end - line_break, start)?;
    }
    Some(())
}

/// UI Automation as the selection hotkeys ask it (`windows_context::WindowsFieldReader`).
pub trait SelectionReader: Send {
    /// The selected text and whether it covers the field, None where UI Automation cannot say, or why the selection is not
    /// one to type over.
    fn read_selection(&self, window: i64) -> Result<Option<ReportedSelection>, SelectionError>;
    /// Whether the focused element of `window` is an edit field, which may still have no text pattern.
    fn focused_editable(&self, window: i64) -> Result<bool, SelectionError>;
}

pub type SelectionReaderFactory = Box<dyn Fn() -> Result<Box<dyn SelectionReader>, WindowsBackendError> + Send + Sync>;
/// Runs a short job off the hook's thread.
pub type JobStarter = Box<dyn Fn(Box<dyn FnOnce() + Send>) -> Result<(), WindowsBackendError> + Send + Sync>;

/// UI Automation, built on the engine worker that asks it (COM objects belong to their thread).
#[cfg(windows)]
#[cfg_attr(coverage_nightly, coverage(off))] // Only the native reader, checked on Windows by the live test.
fn uia_selection_reader() -> Result<Box<dyn SelectionReader>, WindowsBackendError> {
    match crate::windows_context::WindowsFieldReader::new() {
        Ok(reader) => Ok(Box::new(reader)),
        Err(failure) => Err(failed(failure.failure_name)),
    }
}

#[cfg(not(windows))]
fn uia_selection_reader() -> Result<Box<dyn SelectionReader>, WindowsBackendError> {
    Err(failed("UI Automation есть только в Windows"))
}

/// The clocks of the module: `time.monotonic`, `time.perf_counter` and `time.sleep`.
pub trait Clock: Send + Sync {
    fn monotonic(&self) -> f64;
    fn perf_counter(&self) -> f64;
    fn sleep(&self, seconds: f64);
}

pub struct SystemClock {
    started: Instant,
}

impl SystemClock {
    #[must_use]
    pub fn new() -> Self {
        SystemClock { started: Instant::now() }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn monotonic(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn perf_counter(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn sleep(&self, seconds: f64) {
        thread::sleep(Duration::from_secs_f64(seconds));
    }
}

#[must_use]
pub fn primary_language(layout: i64) -> i64 {
    (layout & LOWORD_MASK) & PRIMARY_LANGID_MASK
}

/// The English and the Russian layout of `layouts`, `group_of` telling them by what their keys type: the first one of the
/// language itself, and without one the keyboard as it stands under another language. Someone with the one language
/// «Русский» and its two keyboards has both layouts, and the program did not start.
pub fn select_layout_pair(layouts: &[i64], group_of: impl Fn(i64) -> i32) -> Result<(i64, i64), WindowsBackendError> {
    let first_of = |group: i32, language: i64| {
        let typing: Vec<i64> = layouts.iter().copied().filter(|&layout| group_of(layout) == group).collect();
        typing.iter().copied().find(|&layout| primary_language(layout) == language).or_else(|| typing.first().copied())
    };
    let english = first_of(0, LANG_ENGLISH).ok_or_else(|| failed(NO_ENGLISH_LAYOUT))?;
    let russian = first_of(1, LANG_RUSSIAN).ok_or_else(|| failed(NO_RUSSIAN_LAYOUT))?;
    Ok((english, russian))
}

/// Told what keeps the words typed now from being corrected each time that changes, on the hook's thread or the engine's.
pub type TroubleWatcher = Arc<dyn Fn(Option<Trouble>) + Send + Sync>;

pub fn key_name(virtual_key: u32) -> String {
    if let Some(name) = named_key(virtual_key) {
        return name.to_owned();
    }
    if (VK_0..=VK_9).contains(&virtual_key) || (VK_A..=VK_Z).contains(&virtual_key) {
        // The digits and capital letters of ASCII: the casefold of each is its lower case.
        return char::from_u32(virtual_key).map_or_else(String::new, |key| key.to_ascii_lowercase().to_string());
    }
    if (VK_F1..=VK_F24).contains(&virtual_key) {
        return format!("F{}", virtual_key - VK_F1 + 1);
    }
    format!("VK_{virtual_key:02X}")
}

/// Whether the keyboard has a key of this name: `name` is casefolded, as a hotkey of the settings holds it
/// (`Hotkey::problem`).
#[must_use]
pub fn key_name_exists(name: &str) -> bool {
    (0..=VK_LAST).any(|virtual_key| pystr::casefold(&key_name(virtual_key)) == name)
}

/// Whether `application`, the process name of a window as `active_application` gives it, is a client that sends the keys
/// typed into it on to another computer (`REMOTE_INPUT_APPLICATIONS`): its casefolded name contains one of the list, as
/// the name of a program the user excluded is matched.
#[must_use]
pub fn remote_input_application(application: &str) -> bool {
    let name = pystr::casefold(application);
    REMOTE_INPUT_APPLICATIONS.iter().any(|client| name.contains(client))
}

/// Whether a window of class `class` is a terminal with a window of its own that pastes with Shift+Insert
/// (`PUTTY_WINDOW_CLASSES`, `MINTTY_WINDOW_CLASS`).
#[must_use]
pub fn shift_insert_terminal(class: &str) -> bool {
    PUTTY_WINDOW_CLASSES.contains(&class)
        || class == MINTTY_WINDOW_CLASS
        || [MINTTY_SYNC_CLASS_PREFIX, MINTTY_TABS_CLASS_PREFIX].iter().any(|prefix| class.starts_with(prefix))
}

/// The events that type `character` as itself (`KEYEVENTF_UNICODE`), KeySwitch's own; None unless it is one UTF-16 unit,
/// which one event carries.
fn character_inputs(character: &str) -> Option<Vec<NativeInput>> {
    let mut units = character.encode_utf16();
    let (Some(unit), None) = (units.next(), units.next()) else {
        return None;
    };
    Some([true, false].map(|pressed| NativeInput { scan_code: u32::from(unit), unicode: true, ..NativeInput::new(pressed) }).to_vec())
}

/// The events that type `text` as its characters (`KEYEVENTF_UNICODE`), a key a character: both halves of a surrogate
/// pair go together.
fn unicode_inputs(text: &str) -> Vec<Vec<NativeInput>> {
    text.chars()
        .map(|character| {
            let mut buffer = [0; 2];
            character
                .encode_utf16(&mut buffer)
                .iter()
                .flat_map(|&unit| [true, false].map(|pressed| NativeInput { scan_code: u32::from(unit), unicode: true, ..NativeInput::new(pressed) }))
                .collect()
        })
        .collect()
}

/// `text` as `CF_UNICODETEXT` holds it: UTF-16 with a terminating zero.
fn unicode_text_bytes(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
    for unit in text.encode_utf16().chain([0]) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

const CLIPBOARD_CHANGED_MESSAGE: &str = "Другая программа успела поменять содержимое буфера обмена, поэтому текст не вставлен";

/// The text of an abbreviation not put in, and why: nothing on screen has changed.
fn not_expanded(message: impl Into<String>) -> WindowsBackendError {
    BackendError::Refused(message.into())
}

/// The clipboard borrowed for the text of an abbreviation: what it held, to be given back, and its version once the text
/// was on it. `pasted` says Ctrl+V went out, after which the window is given the time to read it.
struct BorrowedClipboard<'a> {
    clipboard: &'a dyn WindowsSelectionAPI,
    saved: ClipboardContents,
    version: ClipboardVersion,
    pasted: bool,
}

/// A thread the system refused.
fn spawn_failed(error: std::io::Error) -> WindowsBackendError {
    failed(error.to_string())
}

/// A key time after another on the 32-bit tick clock, which wraps after 49.7 days.
fn later(time: i64, than: i64) -> bool {
    let distance = (time - than) & DWORD_MASK;
    0 < distance && distance <= DWORD_MASK >> 1
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn valid_group(group: i32) -> bool {
    (0..LAYOUT_GROUP_COUNT).contains(&group)
}

/// A value the engine's thread sets now and then and the hook's thread copies at each key. The mutex is held only for
/// the copy of the handle; what the old value owned is released after it, so the hook never waits for that.
struct Slot<T>(Mutex<Option<T>>);

impl<T: Clone> Slot<T> {
    const fn new() -> Self {
        Slot(Mutex::new(None))
    }

    fn get(&self) -> Option<T> {
        lock(&self.0).clone()
    }

    fn set(&self, value: Option<T>) {
        let previous = std::mem::replace(&mut *lock(&self.0), value);
        drop(previous);
    }
}

/// A set of keys. Few are ever down together, so a short list is enough and, once it has grown, allocates no more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct KeySet(Vec<u32>);

impl KeySet {
    fn contains(&self, key: u32) -> bool {
        self.0.contains(&key)
    }

    fn insert(&mut self, key: u32) {
        if !self.contains(key) {
            self.0.push(key);
        }
    }

    fn remove(&mut self, key: u32) -> bool {
        match self.0.iter().position(|&item| item == key) {
            Some(index) => {
                self.0.swap_remove(index);
                true
            }
            None => false,
        }
    }

    fn clear(&mut self) {
        self.0.clear();
    }

    fn intersects(&self, keys: &[u32]) -> bool {
        self.0.iter().any(|key| keys.contains(key))
    }
}

/// What only the hook's thread touches. The mutex exists because `handle_native` takes `&self`; nothing else ever holds
/// it, and it is never held across the filter, the listener or another lock's owner.
/// The characters of a key in a layout, by virtual key, scan code, modifiers and layout (`Inner::translated`).
type Translations = std::collections::HashMap<(u32, u32, u32, i64), String>;

#[derive(Default)]
struct HookState {
    pressed: KeySet,
    /// The keys of `pressed` by scan code, as a stroke names its key (`KeyEvent::keycode`): `keys_down_among`.
    pressed_scan_codes: KeySet,
    /// Keys a correction let go for the window while the user still held them (`lift_keys_down_among`), by scan code,
    /// until the user's own key-up or key-down of each comes. That key-up is the user's all the same: taken for one of a
    /// key never seen going down, it went past the engine, which counted the key down until its stale timer forgot it,
    /// three seconds on, and a correction or a withheld Enter waited for it meanwhile.
    lifted_scan_codes: KeySet,
    consumed_keys: KeySet,
    /// Key time and window in front at the last key typed on this keyboard.
    last_typed: (i64, i64),
}

/// While a correction is being injected the user's own keys are kept back here and typed again afterwards, so they can
/// neither land between the backspaces and the replacement nor be lost. Both threads take this mutex; it is held for
/// field copies and for the short calls of `hold_input` that read the focus, never across `SendInput` or a wait.
#[derive(Default)]
struct HoldState {
    holding: bool,
    /// When this hold began, on the clock of `tick_count` (`Inner::abandoned`).
    holding_since: i64,
    held: VecDeque<NativeKeyEvent>,
    /// The keys whose key-down this hold has kept back and whose key-up it has not: while one is typed again it is out
    /// of `held` and not yet in the hook's books of keys down.
    held_down: KeySet,
    hold_pointer_epoch: u64,
    hold_window: i64,
    deferred_action: Option<NativeKeyEvent>,
    /// The modifiers held as `deferred_action` was pressed (`KeyEvent::state`): it is delivered with them.
    action_state: u32,
    /// When `deferred_action` was withheld, on the clock of `tick_count`.
    deferred_at: i64,
    action_prior_keys: KeySet,
    /// `deferred_action` was itself a key kept back and typed again, and the user has let go of it since: its key-up is
    /// still to be typed, and a press of the same key now is another one of the user's.
    action_key_is_up: bool,
    /// When the engine began this hold for a correction it has not let go of since, on the clock of `tick_count`; None
    /// for a hold the hook began (`Inner::engine_holds`).
    engine_hold_at: Option<i64>,
}

impl HoldState {
    /// Keeps a key of the user's back, to be typed again in its turn.
    fn keep(&mut self, event: NativeKeyEvent) {
        if event.pressed {
            self.held_down.insert(event.virtual_key);
        } else {
            self.held_down.remove(event.virtual_key);
        }
        self.held.push_back(event);
    }

    /// The hold is over: keys go to the window as they come.
    fn let_go(&mut self) {
        self.holding = false;
        self.held_down.clear();
        self.engine_hold_at = None;
    }
}

thread_local! {
    /// How many of the keys in flight (`Inner::keys_in_flight`) this thread is answering itself: more than none on the
    /// hook's thread, in the middle of an answer. That thread must never wait, least of all for the key it is answering,
    /// and `hold_input` looks here to know it.
    static ANSWERING: Cell<usize> = const { Cell::new(0) };
}

/// A key or a pointer press of the user's that the hook is answering: from before the hook looks at `holding` until the
/// engine's queue has it. `hold_input` waits for these (see there).
struct KeyInFlight<'a>(&'a AtomicUsize);

impl<'a> KeyInFlight<'a> {
    fn raise(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::AcqRel);
        ANSWERING.set(ANSWERING.get() + 1);
        KeyInFlight(count)
    }
}

impl Drop for KeyInFlight<'_> {
    fn drop(&mut self) {
        ANSWERING.set(ANSWERING.get() - 1);
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The job that gives the keyboard back (`Inner::run_release_job`), from the moment it is asked for. Dropped, it says
/// that no such job is under way any more: when it has done its work, when it could not be started, and when it failed
/// half-way. Left set by a job that failed, `release_job` kept every later job from starting, and the next Enter the
/// engine did not answer held the keyboard until the program was started again.
struct ReleaseJob(Arc<Inner>);

impl ReleaseJob {
    fn run(self) {
        self.0.run_release_job();
    }
}

impl Drop for ReleaseJob {
    fn drop(&mut self) {
        self.0.release_job.store(false, Ordering::Release);
    }
}

/// An input time the hooks have not got yet, the input times seen since it with no hook event between, and the last one
/// reported as passed them (`take_unseen_input`). Only the engine's thread asks.
#[derive(Default)]
struct UnseenState {
    unseen_input: Option<i64>,
    unseen_times: BTreeSet<i64>,
    unseen_reported: Option<i64>,
}

struct HookThread {
    id: ThreadId,
    /// Disconnects when the thread ends: `thread.join(timeout=...)`, which std's handle does not offer.
    finished: mpsc::Receiver<()>,
}

/// What the backend needs apart from the API; tests replace these.
pub struct BackendParts {
    pub clock: Arc<dyn Clock>,
    pub start_job: JobStarter,
    pub selection_reader_factory: SelectionReaderFactory,
    pub listener_start_timeout_seconds: f64,
}

impl Default for BackendParts {
    fn default() -> Self {
        BackendParts {
            clock: Arc::new(SystemClock::new()),
            start_job: Box::new(|job| {
                thread::Builder::new().spawn(job).map(drop).map_err(|error| failed(error.to_string()))
            }),
            selection_reader_factory: Box::new(uia_selection_reader),
            listener_start_timeout_seconds: KEYBOARD_LISTENER_START_TIMEOUT_SECONDS,
        }
    }
}

struct Inner {
    api: Arc<dyn WindowsAPI>,
    clock: Arc<dyn Clock>,
    /// Asked before the hook starts, so the hook's thread only ever reads the value.
    layouts: OnceLock<(i64, i64)>,
    listener: Slot<KeyListener>,
    key_filter: Slot<KeyFilter>,
    /// Told of every key before the engine (`WindowsBackend::watch_keys`).
    key_watcher: Slot<KeyWatcher>,
    /// The settings window waits for a hotkey: the next keys are its (`give_to_picker`).
    hotkey_picker: Slot<HotkeyPicker>,
    /// Told of `trouble` (`WindowsBackend::watch_trouble`).
    trouble_watcher: Slot<TroubleWatcher>,
    /// What keeps the words typed now from being corrected, as last told. The hook's thread and the engine's set it.
    trouble: Mutex<Option<Trouble>>,
    /// Atomic: the window in front `note_front` looked at last. The engine's thread only.
    front_window: AtomicI64,
    thread: Mutex<Option<HookThread>>,
    /// Atomic: set on the hook's thread, read on any.
    running: AtomicBool,
    start_error: Mutex<Option<WindowsBackendError>>,
    listener_start_timeout_seconds: f64,
    hook: Mutex<HookState>,
    /// Atomic: the hook's thread toggles it and the engine's thread reads it while it types.
    caps_lock: AtomicBool,
    /// Runs a short job off the hook's thread (`mask_menu)`: `SendInput` there would wait for the hook it is in.
    start_job: JobStarter,
    /// Atomic: the hook's thread counts pointer presses, the engine's thread compares the count.
    pointer_epoch: AtomicU64,
    /// The moment by which the window is taken to have read the keys this program typed last (`send_exact`), as the bits
    /// of a monotonic time: a layout is asked of the window only after it (`switch_group_inner`).
    typed_until: AtomicU64,
    hold: Mutex<HoldState>,
    /// Atomic: how many keys of the user's the hook is answering right now (`KeyInFlight`). The hook's thread counts, the
    /// engine's thread waits for none as it begins a hold.
    keys_in_flight: AtomicUsize,
    /// Atomic: the job that gives the keyboard back is asked for and has not ended (`start_release_job`). The hook's
    /// thread sets it, the end of the job clears it (`ReleaseJob`).
    release_job: AtomicBool,
    /// Held across `SendInput` and layout waits by whichever thread types, the engine's or that job's, and by the engine
    /// as it begins a hold. The hook's thread never takes it.
    inject_lock: Mutex<()>,
    input_delay: InputDelay,
    unseen: Mutex<UnseenState>,
    /// What `translate_key` answered for a key, modifiers and layout: the same arguments give the same characters (the
    /// translation keeps the keyboard state as it is), and every key the hook answers is translated twice. The hook's
    /// thread only.
    translations: Mutex<Translations>,
    /// UI Automation for the selection hotkeys, made on first use by the factory (`read_selection`). Engine's thread only.
    selection_reader: Mutex<Option<Box<dyn SelectionReader>>>,
    selection_reader_factory: SelectionReaderFactory,
    /// Atomic: the last window in front the user worked in (`note_work_window`), 0 before one. The hook's thread notes it
    /// at a pointer press, the engine's thread as it follows the focus, and the engine's thread reads it.
    work_window: AtomicI64,
    /// Atomic: the next layout switch was chosen in the tray menu (`aim_next_switch_at_work_window`). The window's thread
    /// sets it, the engine's thread takes it.
    menu_switch: AtomicBool,
    /// The settings the typing reads (`typing_pace`), set once the program has them (`WindowsBackend::use_settings`).
    settings: Slot<Arc<SettingsStore>>,
    /// Atomic: the last correction was typed key by key (`typing_pace`). The engine's thread sets it and reads it back.
    typed_key_by_key: AtomicBool,
}

/// Observe global Win32 keyboard events and inject physical corrections.
pub struct WindowsBackend {
    inner: Arc<Inner>,
}

impl WindowsBackend {
    /// The backend over `api`, or over the real Windows for None.
    pub fn new(api: Option<Arc<dyn WindowsAPI>>) -> Result<Self, WindowsBackendError> {
        match api {
            Some(api) => Ok(Self::with_api(api)),
            None => Self::native_api().map(Self::with_api),
        }
    }

    #[cfg(windows)]
    #[cfg_attr(windows, expect(clippy::unnecessary_wraps, reason = "other systems answer with the error"))]
    fn native_api() -> Result<Arc<dyn WindowsAPI>, WindowsBackendError> {
        Ok(Arc::new(crate::windows_native::NativeWindowsAPI::new()))
    }

    #[cfg(not(windows))]
    fn native_api() -> Result<Arc<dyn WindowsAPI>, WindowsBackendError> {
        Err(failed("Win32 backend доступен только в Windows"))
    }

    pub fn with_api(api: Arc<dyn WindowsAPI>) -> Self {
        Self::with_parts(api, BackendParts::default())
    }

    pub fn with_parts(api: Arc<dyn WindowsAPI>, parts: BackendParts) -> Self {
        WindowsBackend {
            inner: Arc::new(Inner {
                api,
                clock: parts.clock,
                layouts: OnceLock::new(),
                listener: Slot::new(),
                key_filter: Slot::new(),
                key_watcher: Slot::new(),
                hotkey_picker: Slot::new(),
                trouble_watcher: Slot::new(),
                trouble: Mutex::new(None),
                front_window: AtomicI64::new(0),
                thread: Mutex::new(None),
                running: AtomicBool::new(false),
                start_error: Mutex::new(None),
                listener_start_timeout_seconds: parts.listener_start_timeout_seconds,
                hook: Mutex::new(HookState::default()),
                caps_lock: AtomicBool::new(false),
                start_job: parts.start_job,
                pointer_epoch: AtomicU64::new(0),
                typed_until: AtomicU64::new(0f64.to_bits()),
                hold: Mutex::new(HoldState::default()),
                keys_in_flight: AtomicUsize::new(0),
                release_job: AtomicBool::new(false),
                inject_lock: Mutex::new(()),
                input_delay: InputDelay::new(),
                unseen: Mutex::new(UnseenState::default()),
                selection_reader: Mutex::new(None),
                selection_reader_factory: parts.selection_reader_factory,
                translations: Mutex::new(Translations::new()),
                work_window: AtomicI64::new(0),
                menu_switch: AtomicBool::new(false),
                settings: Slot::new(),
                typed_key_by_key: AtomicBool::new(false),
            }),
        }
    }

    /// The keys pressed from now on are told to `picker` as hotkeys and go to nobody else, until one is a hotkey or Escape, or
    /// None is given here.
    pub fn pick_hotkey(&self, picker: Option<HotkeyPicker>) {
        self.inner.hotkey_picker.set(picker);
    }

    /// Tells `watcher` what keeps the words typed now from being corrected, each time that changes.
    pub fn watch_trouble(&self, watcher: TroubleWatcher) {
        self.inner.trouble_watcher.set(Some(watcher));
    }

    /// Tells `watcher` of every key the engine is told of, from the next start on. It is called on the hook's thread.
    pub fn watch_keys(&self, watcher: KeyWatcher) {
        self.inner.key_watcher.set(Some(watcher));
    }

    /// The settings the backend reads as it types (`applications.remote_key_interval_ms`); until they are given, it types
    /// as their defaults say.
    pub fn use_settings(&self, settings: Arc<SettingsStore>) {
        self.inner.settings.set(Some(settings));
    }

    #[must_use]
    pub fn running(&self) -> bool {
        self.inner.running.load(Ordering::Acquire)
    }

    pub fn layouts(&self) -> Result<(i64, i64), WindowsBackendError> {
        self.inner.layouts()
    }

    /// The hook's answer for one key: whether the window must not get it.
    #[must_use]
    pub fn handle_native(&self, native: NativeKeyEvent) -> bool {
        self.inner.handle_native(native)
    }

    /// The modifiers and Caps Lock as the hook's thread keeps them.
    #[must_use]
    pub fn normalized_state(&self) -> u32 {
        self.inner.normalized_state()
    }

    /// `_listener` set without the hook, for what drives `handle_native` itself.
    pub fn set_listener(&self, listener: Option<KeyListener>) {
        self.inner.listener.set(listener);
    }

    /// The next `switch_group` is the tray menu's (true), or no longer is (false: the engine did not take it).
    ///
    /// Windows keeps a layout per thread, and the menu has taken the front from the window the user types in: KeySwitch's
    /// own window is there, or the shell's taskbar. That switch goes to the window the user worked in last, which comes
    /// back to the front for it (`return_to_work_window`). A switch for a key the user pressed stays where the keys go.
    pub fn aim_next_switch_at_work_window(&self, aimed: bool) {
        self.inner.menu_switch.store(aimed, Ordering::Release);
    }
}

impl InputBackend for WindowsBackend {
    fn start(&self, listener: KeyListener) -> Result<(), BackendError> {
        self.inner.start(listener)
    }

    /// Decide, inside the hook, which keys must not reach the window.
    fn set_key_filter(&self, predicate: Option<KeyFilter>) {
        self.inner.key_filter.set(predicate);
    }

    fn hold_input(&self) {
        self.inner.hold_input();
    }

    fn release_input(&self) -> Result<i32, BackendError> {
        self.inner.release_input()
    }

    fn complete_action(&self, deliver: bool) -> Result<i32, BackendError> {
        self.inner.complete_action(deliver)
    }

    fn stop(&self) {
        self.inner.stop();
    }

    fn close(&self) {
        self.inner.close();
    }

    fn current_group(&self) -> Result<i32, BackendError> {
        self.inner.current_group()
    }

    fn switch_group(&self, group: i32) -> Result<(), BackendError> {
        self.inner.switch_group(group)
    }

    fn active_application(&self) -> String {
        self.inner.api.active_application()
    }

    fn types_again(&self, stroke: &KeyEvent) -> bool {
        stroke.keycode != 0
    }

    fn letter_key(&self, group: i32, letter: char) -> Option<KeyEvent> {
        self.inner.letter_key(group, letter)
    }

    /// Ctrl and Shift (`KEPT_ENTER_CHORD_KEYS`): `complete_action` types the ones let go of since around the Enter.
    fn kept_enter_modifiers(&self) -> u32 {
        KEPT_ENTER_CHORD_KEYS.iter().fold(0, |modifiers, (modifier, _, _)| modifiers | modifier)
    }

    /// Ctrl+V, Ctrl+Shift+V and Shift+Insert (`PASTE_CHORDS`): the hook keeps them back as it keeps Ctrl+Enter, and
    /// `complete_action` types them with the modifiers they were pressed with.
    fn kept_paste_chords(&self) -> &'static [(u32, &'static str)] {
        &PASTE_CHORDS
    }

    /// The hook answers before Windows turns the lock over, and a key it keeps back turns nothing over.
    fn keeps_caps_lock(&self) -> bool {
        true
    }

    fn focused_window(&self) -> Option<FocusInfo> {
        self.inner.focused_window()
    }

    fn key_window(&self) -> Option<i64> {
        Some(self.inner.api.foreground_window())
    }

    fn probe(&self) -> BackendProbe {
        self.inner.probe()
    }

    fn inject_correction(&self, injection: Injection<'_>) -> Result<i32, BackendError> {
        self.inner.inject_correction(&injection)
    }

    fn typed_key_by_key(&self) -> bool {
        self.inner.typed_key_by_key.load(Ordering::Relaxed)
    }

    fn take_unseen_input(&self) -> Result<Option<i64>, BackendError> {
        self.inner.take_unseen_input()
    }

    fn take_input_delay(&self) -> Option<InputDelayReport> {
        Some(self.inner.input_delay.take())
    }

    fn take_hook_gap(&self) -> Option<HookGap> {
        self.inner.input_delay.take_gap()
    }

    fn supports_selection(&self) -> bool {
        true
    }

    fn read_selection(&self, application: &str, window: i64) -> Result<SelectedText, SelectionError> {
        self.inner.read_selection(application, window)
    }

    fn read_reported_selection(&self, _application: &str, window: i64) -> Result<ReportedSelection, SelectionError> {
        self.inner.reported_selection(window)
    }

    fn replace_selection(
        &self,
        selected: &SelectedText,
        replacement: &str,
        final_group: Option<i32>,
    ) -> Result<bool, SelectionError> {
        self.inner.replace_selection(selected, replacement, final_group)
    }

    fn input_anchor(&self) -> Option<ScreenAnchor> {
        self.inner.api.input_anchor()
    }

    fn restore_window(&self, window: Option<i64>) -> bool {
        window.is_some_and(|window| self.inner.api.activate_window(window))
    }

    fn keep_window_inactive(&self, window: i64) -> bool {
        self.inner.api.keep_window_inactive(window)
    }

    fn allows_pressed_letters_during_early_switch(&self) -> bool {
        self.inner.typing_pace().is_none()
    }

    fn read_clipboard_text(&self, limit: usize) -> Result<String, BackendError> {
        self.inner.clipboard_text_for_expansion(limit)
    }

    fn inject_text_expansion(&self, expansion: TextExpansion<'_>) -> Result<i32, BackendError> {
        self.inner.inject_text_expansion(&expansion)
    }
}

impl Inner {
    fn layouts(&self) -> Result<(i64, i64), WindowsBackendError> {
        if let Some(layouts) = self.layouts.get() {
            return Ok(*layouts);
        }
        let layouts = select_layout_pair(&self.api.loaded_layouts()?, |layout| self.group_of_keys(layout))?;
        Ok(*self.layouts.get_or_init(|| layouts))
    }

    fn probe(&self) -> BackendProbe {
        let answer = (|| -> Result<BackendProbe, WindowsBackendError> {
            let (english, russian) = self.layouts()?;
            let group = self.group_for_layout(self.api.foreground_layout())?;
            Ok(BackendProbe {
                available: true,
                session_type: "windows".to_owned(),
                display: "Win32 desktop".to_owned(),
                record_version: "WH_KEYBOARD_LL".to_owned(),
                xtest_version: "SendInput".to_owned(),
                xkb_version: format!("HKL {}{}", layout_names(&[english, russian]), self.other_layouts(&[english, russian])),
                current_group: group,
                error: String::new(),
            })
        })();
        answer.unwrap_or_else(|error| BackendProbe {
            available: false,
            session_type: "windows".to_owned(),
            display: "Win32 desktop".to_owned(),
            record_version: "—".to_owned(),
            xtest_version: "—".to_owned(),
            xkb_version: format!("—{}", self.other_layouts(&[])),
            current_group: -1,
            error: error.to_string(),
        })
    }

    fn start(self: &Arc<Self>, listener: KeyListener) -> Result<(), WindowsBackendError> {
        if self.running.load(Ordering::Acquire) {
            return Ok(());
        }
        self.layouts()?;
        self.listener.set(Some(watched(listener, self.key_watcher.get())));
        self.caps_lock.store(self.api.caps_lock_enabled(), Ordering::Relaxed);
        *lock(&self.start_error) = None;
        let (ready_sender, ready) = mpsc::channel::<()>();
        let (finished_sender, finished) = mpsc::channel::<()>();
        let inner = Arc::clone(self);
        let handle = thread::Builder::new()
            .name("keyswitch-win32-hook".to_owned())
            .spawn(move || {
                // Dropped as the thread ends, whatever ended it.
                let _finished = finished_sender;
                inner.hook_loop(ready_sender);
            })
            .map_err(spawn_failed)?;
        *lock(&self.thread) = Some(HookThread { id: handle.thread().id(), finished });
        // Not joined: as a daemon thread of the Python, it ends with the process.
        drop(handle);
        let timeout = self.listener_start_timeout_seconds;
        if ready.recv_timeout(Duration::from_secs_f64(timeout)).is_err() {
            self.stop();
            return Err(failed(format!("Win32 hook не подтвердил запуск за {}", quantity(timeout, SECONDS))));
        }
        if let Some(error) = self.startup_error() {
            *lock(&self.thread) = None;
            return Err(failed(error.to_string()));
        }
        Ok(())
    }

    /// Read the error set by the hook thread after its ready signal.
    fn startup_error(&self) -> Option<WindowsBackendError> {
        lock(&self.start_error).clone()
    }

    fn hook_loop(self: &Arc<Self>, ready: mpsc::Sender<()>) {
        let handling = Arc::clone(self);
        let listener: HookListener = Arc::new(move |native| handling.handle_native(native));
        let marking = Arc::clone(self);
        let signal = ready.clone();
        let mark_ready: HookReady = Box::new(move || {
            marking.mark_ready();
            let _ = signal.send(());
        });
        let outcome = self.api.run_keyboard_hook(listener, mark_ready);
        // Before `start` is told of a failure: it may be asked again at once, and the mark of that start is not this thread's to clear.
        self.running.store(false, Ordering::Release);
        if let Err(error) = outcome {
            *lock(&self.start_error) = Some(error);
            let _ = ready.send(());
        }
    }

    fn mark_ready(&self) {
        self.running.store(true, Ordering::Release);
    }

    fn stop(&self) {
        self.key_filter.set(None);
        // The Python's stop raises here and leaves the hook in place; the trait's stop has no error to give. Without
        // `inject_lock`: see the top of the file.
        if let Err(error) = self.complete_action_inner(false) {
            log::error(LOGGER, &error.to_string());
            return;
        }
        let hook_thread = lock(&self.thread).take();
        let Some(hook_thread) = hook_thread else {
            return;
        };
        self.api.stop_keyboard_hook();
        if hook_thread.id != thread::current().id() {
            // Disconnected or timed out: either way the wait is over, and the thread is left to end alone.
            let _ = hook_thread.finished.recv_timeout(Duration::from_secs_f64(KEYBOARD_LISTENER_STOP_TIMEOUT_SECONDS));
        }
        self.running.store(false, Ordering::Release);
    }

    fn close(&self) {
        self.stop();
        self.listener.set(None);
    }

    /// The layout group the engine and the keys are told of: the one of the window in front, or, while the shell's
    /// taskbar or the flyout of its hidden icons is there, the one of the window the user worked in last. A click on the
    /// tray icon brings the taskbar to the front, and where each window keeps its own layout, the taskbar's is not the
    /// one the user types with: the tray menu would offer the switch the user's window does not need. KeySwitch's own
    /// windows need no such care: the engine leaves their layout out by itself, except in its test field, which is typed
    /// in with its own.
    fn current_group(&self) -> Result<i32, WindowsBackendError> {
        let work_window = self.work_window.load(Ordering::Acquire);
        if work_window != 0 && self.is_shell_tray_window(self.api.foreground_window()) {
            return self.group_for_layout(self.api.window_layout(work_window));
        }
        self.group_for_layout(self.api.foreground_layout())
    }

    /// `current_group` for the hook, `foreground` being the window in front it has just asked for.
    fn group_in_front(&self, foreground: i64) -> Result<i32, WindowsBackendError> {
        let work_window = self.work_window.load(Ordering::Acquire);
        if work_window != 0 && self.is_shell_tray_window(foreground) {
            return self.group_for_layout(self.api.window_layout(work_window));
        }
        self.group_for_layout(self.api.foreground_layout_of(foreground))
    }

    /// `translate_key`, answered from what it answered before for the same arguments.
    fn translated(&self, virtual_key: u32, scan_code: u32, state: u32, layout: i64) -> String {
        let mut translations = lock(&self.translations);
        if let Some(characters) = translations.get(&(virtual_key, scan_code, state, layout)) {
            return characters.clone();
        }
        let characters = self.api.translate_key(virtual_key, scan_code, state, layout);
        if translations.len() >= TRANSLATIONS_KEPT_MAX {
            translations.clear();
        }
        translations.insert((virtual_key, scan_code, state, layout), characters.clone());
        characters
    }

    fn switch_group(&self, group: i32) -> Result<(), WindowsBackendError> {
        let from_menu = self.menu_switch.swap(false, Ordering::AcqRel);
        self.layouts()?;
        if !valid_group(group) {
            return Err(failed(format!("Неизвестная группа раскладки {group}")));
        }
        let _inject_inner = lock(&self.inject_lock);
        if from_menu {
            self.return_to_work_window();
        }
        self.switch_group_inner(group).map(drop)
    }

    /// Whether `window` is the shell's taskbar or the flyout of its hidden icons, which a click on the tray icon brings to
    /// the front.
    fn is_shell_tray_window(&self, window: i64) -> bool {
        self.api.selection_api().is_some_and(|api| SHELL_TRAY_WINDOW_CLASSES.contains(&api.window_class(window).as_str()))
    }

    /// Whether the user works in `window`: a window of another program than this one, and not the shell's tray.
    fn is_work_window(&self, window: i64) -> bool {
        let process_id = self.api.window_process_id(window);
        process_id != 0 && process_id != self.api.current_process_id() && !self.is_shell_tray_window(window)
    }

    fn note_work_window(&self, window: i64) {
        if self.is_work_window(window) {
            self.work_window.store(window, Ordering::Release);
        }
    }

    /// A layout chosen in the tray menu is the layout of the window the user worked in last: when the window in front is
    /// KeySwitch's own or the shell's, that window comes back to the front, and the switch waits until it is there with
    /// its keyboard focus, so that the layout switched is the one the user goes on typing with. Without such a window,
    /// or when it does not come back in time, the switch goes to the window in front, as any switch does.
    fn return_to_work_window(&self) {
        if self.is_work_window(self.api.foreground_window()) {
            return;
        }
        let window = self.work_window.load(Ordering::Acquire);
        if window == 0 || !self.api.activate_window(window) {
            return;
        }
        let deadline = self.clock.monotonic() + WORK_WINDOW_RETURN_TIMEOUT_SECONDS;
        while (self.api.foreground_window() != window || self.api.focused_control() == 0) && self.clock.monotonic() < deadline {
            self.clock.sleep(LAYOUT_SWITCH_POLL_SECONDS);
        }
    }

    fn group_for_layout(&self, layout: i64) -> Result<i32, WindowsBackendError> {
        let (english, russian) = self.layouts()?;
        if layout == english {
            return Ok(0);
        }
        if layout == russian {
            return Ok(1);
        }
        Ok(self.group_of_keys(layout))
    }

    /// The group of a layout by what its keys type, -1 for one of neither language. The language Windows keeps a layout
    /// under says it only where the keys do not: a word typed on the keyboard «США» of the language «Русский» was read as
    /// one typed in Russian, `ghtrhfcyst` on the screen and `прекрасные` in the log, and left as it was (Windows 11 26100,
    /// 30.12.2026). Under a language of its own a layout is one of the two only when it is that very keyboard.
    fn group_of_keys(&self, layout: i64) -> i32 {
        let language = primary_language(layout);
        if language == LANG_ENGLISH || language == LANG_RUSSIAN {
            return match self.translated(VK_F, SCAN_CODE_F, 0, layout).as_str() {
                "f" => 0,
                "а" => 1,
                _ => i32::from(language == LANG_RUSSIAN),
            };
        }
        match (layout >> 16) & LOWORD_MASK {
            KEYBOARD_US => 0,
            KEYBOARD_RUSSIAN => 1,
            _ => -1,
        }
    }

    /// The layouts of Windows besides `pair`, for the report: which there are says why words typed in one of them stay.
    fn other_layouts(&self, pair: &[i64]) -> String {
        let loaded = self.api.loaded_layouts().unwrap_or_default();
        let others: Vec<i64> = loaded.into_iter().filter(|layout| !pair.contains(layout)).collect();
        if others.is_empty() { String::new() } else { format!("; ещё в Windows: {}", layout_names(&others)) }
    }

    /// What a letter typed on the keyboard says of the words typed now: whether they can be corrected, or what keeps them
    /// from it. A shortcut types nothing, and text another program types as characters (`VK_PACKET`) is no typing. The layout
    /// comes first: it stands in the way of the keys of other programs too, once the user has them taken for typing.
    fn note_letter(&self, event: &KeyEvent, virtual_key: u32) {
        if !event.pressed || !(VK_A..=VK_Z).contains(&virtual_key) || event.state & (CONTROL_MASK | ALT_MASK | SUPER_MASK) != 0 {
            return;
        }
        self.tell_trouble(if event.group < 0 {
            Some(Trouble::OtherLayout)
        } else if event.foreign {
            Some(Trouble::TypedByProgram)
        } else {
            None
        });
    }

    /// The window in front as the engine's thread finds it: one of a program run as administrator, whose keys never come
    /// to the hook, is told of as it comes to the front.
    fn note_front(&self, window: i64) {
        if self.front_window.swap(window, Ordering::Relaxed) != window && self.is_work_window(window) && self.api.window_elevated(window) {
            self.tell_trouble(Some(Trouble::WindowOfAdministrator(self.api.active_application())));
        }
    }

    fn tell_trouble(&self, trouble: Option<Trouble>) {
        {
            let mut told = lock(&self.trouble);
            if *told == trouble {
                return;
            }
            told.clone_from(&trouble);
        }
        if let Some(watcher) = self.trouble_watcher.get() {
            watcher(trouble);
        }
    }

    fn focused_window(&self) -> Option<FocusInfo> {
        let window = self.api.foreground_window();
        if window == 0 {
            return None;
        }
        // The engine asks at each key and at each wake of its loop: the window the tray menu switches is followed here.
        self.note_work_window(window);
        self.note_front(window);
        let process_id = self.api.window_process_id(window);
        let own = process_id != 0 && process_id == self.api.current_process_id();
        let control = self.api.focused_control();
        Some(FocusInfo { window: if control != 0 { control } else { window }, own, isolated_layout: own })
    }

    /// The place typed keys go to: the focused control, or the window in front when it names none.
    fn input_place(&self) -> i64 {
        let control = self.api.focused_control();
        if control != 0 { control } else { self.api.foreground_window() }
    }

    /// Whether a pointer press or a change of focus came since the hold began. Called with the fields of the hold copied
    /// out of its mutex.
    fn input_place_changed(&self, hold_pointer_epoch: u64, hold_window: i64) -> bool {
        self.pointer_epoch.load(Ordering::Acquire) != hold_pointer_epoch || self.input_place() != hold_window
    }

    fn holding_place(&self) -> Option<(u64, i64)> {
        let hold = lock(&self.hold);
        hold.holding.then_some((hold.hold_pointer_epoch, hold.hold_window))
    }

    /// Whether the keys held for a correction were pressed for another place than the one in front now.
    fn typing_place_left(&self) -> bool {
        self.holding_place().is_some_and(|(hold_pointer_epoch, hold_window)| self.input_place_changed(hold_pointer_epoch, hold_window))
    }

    /// Ask the filter about a press, and hide the matching release.
    ///
    /// A window that saw no key-down must not receive the key-up either, so the release of a swallowed key is swallowed
    /// with it. KeySwitch's own keys never come here (`answer_native` passes them first).
    fn consumes(&self, event: &KeyEvent) -> KeyDisposition {
        {
            let mut hook = lock(&self.hook);
            if !event.pressed {
                return if hook.consumed_keys.remove(event.keycode) { KeyDisposition::Consume } else { KeyDisposition::Pass };
            }
            if hook.consumed_keys.contains(event.keycode) {
                return KeyDisposition::Consume;
            }
        }
        let Some(predicate) = self.key_filter.get() else {
            return KeyDisposition::Pass;
        };
        let decision = predicate(event);
        if decision != KeyDisposition::Pass {
            lock(&self.hook).consumed_keys.insert(event.keycode);
        }
        decision
    }

    /// Press the mask key (`VK_MENU_MASK`) while Alt or Win is held under a hotkey key the window does not get.
    ///
    /// Seeing Alt go down and up with no key between, a window opens its menu bar on the release (Win opens the Start
    /// menu): after Alt+Pause, Notepad of Windows 11 took the result of the selection hotkey into its menu and left the
    /// text as it was; with a window whose menu has access keys, the characters typed would have chosen menu items. The
    /// key goes off the hook's thread, before the release.
    fn mask_menu(&self) {
        let mask = [NativeInput::key(true, VK_MENU_MASK), NativeInput::key(false, VK_MENU_MASK)];
        let api = Arc::clone(&self.api);
        let started = (self.start_job)(Box::new(move || send_mask(api.as_ref(), &mask)));
        if let Err(error) = started {
            log::info_with_error(LOGGER, "Клавиша-маска для Alt не отправлена", &error);
        }
    }

    /// Keep the user's keys back until the next correction has landed.
    ///
    /// A key the hook is answering at this moment has passed its look at `holding` and is not in the engine's queue yet:
    /// it goes on to the window, and the engine, which takes the queue next, would not count it among the characters to
    /// delete. With one thread typing and another beginning holds, 290 keys of 20 000 holds came so; the correction then
    /// leaves the word's first letter and deletes that key's character instead. So the hold begins and then waits for
    /// the keys in flight to land, `KEY_IN_FLIGHT_WAIT_SECONDS` at most.
    ///
    /// The hold begins under `inject_lock`. The job that gives the keyboard back types the held keys under that lock and
    /// ends the hold (`run_release_job`). Begun while it typed, the engine's hold was ended under the engine: the keys
    /// the job typed after the engine had counted were not counted, and the correction deleted other characters, with
    /// no hold at all. Now the engine waits for the job to finish, and a job that comes later finds the hold marked as
    /// the engine's (`engine_hold_at`) and leaves the held keys to it.
    ///
    /// All of that is for the engine's thread. The hook begins its own holds with `hold_input_in`; called from inside
    /// the hook's answer all the same, this takes no lock a typing thread may hold and waits for nothing.
    fn hold_input(&self) {
        if ANSWERING.get() != 0 {
            self.hold_input_in(&mut lock(&self.hold));
            return;
        }
        {
            let _inject_inner = lock(&self.inject_lock);
            let mut hold = lock(&self.hold);
            self.hold_input_in(&mut hold);
            hold.engine_hold_at = Some(self.api.tick_count());
        }
        if self.key_in_flight() {
            let deadline = self.clock.monotonic() + KEY_IN_FLIGHT_WAIT_SECONDS;
            while self.key_in_flight() && self.clock.monotonic() < deadline {
                self.clock.sleep(KEY_IN_FLIGHT_POLL_SECONDS);
            }
        }
    }

    /// Whether the hook is answering a key of the user's.
    fn key_in_flight(&self) -> bool {
        self.keys_in_flight.load(Ordering::Acquire) != 0
    }

    /// Reads the focus under the mutex, as the Python does, so that the place and `holding` change together. Both calls
    /// read state of the system and return: they neither wait on another thread nor reach the hook.
    fn hold_input_in(&self, hold: &mut HoldState) {
        if !hold.holding {
            hold.hold_window = self.input_place();
            hold.hold_pointer_epoch = self.pointer_epoch.load(Ordering::Acquire);
            hold.holding_since = self.api.tick_count();
        }
        hold.holding = true;
    }

    /// Replay held events before allowing fresh physical input through.
    ///
    /// Replays have their own native marker: they reach the engine but must never enter this buffer again. Never hold the
    /// mutex across `SendInput`, which calls the hook synchronously on another thread.
    fn release_input(&self) -> Result<i32, WindowsBackendError> {
        let _inject_inner = lock(&self.inject_lock);
        // The engine lets go of its hold, also where the keys stay behind a withheld Enter: from here on they are no
        // longer the engine's to type (`engine_holds`).
        lock(&self.hold).engine_hold_at = None;
        self.release_input_inner()
    }

    /// `release_input` for a caller that holds `inject_lock`.
    fn release_input_inner(&self) -> Result<i32, WindowsBackendError> {
        if lock(&self.hold).deferred_action.is_some() {
            return Ok(0);
        }
        let mut count = 0;
        let mut give_up_at = None;
        // The keys this call has typed down again and not up.
        let mut down = KeySet::default();
        // Asked at the first key typed again: most calls find nothing held.
        let mut pace: Option<Option<f64>> = None;
        let outcome = loop {
            let item = {
                let mut guard = lock(&self.hold);
                let hold = &mut *guard;
                if hold.deferred_action.is_some() {
                    // A replayed second Enter starts the next transaction. Let its preceding key-ups reach the worker,
                    // retaining all following text until that action is completed.
                    let index = hold
                        .held
                        .iter()
                        .position(|item| !item.pressed && hold.action_prior_keys.contains(item.virtual_key));
                    match index.and_then(|index| hold.held.remove(index)) {
                        Some(item) => item,
                        None => break Ok(count),
                    }
                } else if let Some(item) = hold.held.pop_front() {
                    item
                } else {
                    hold.let_go();
                    break Ok(count);
                }
            };
            let packet = item.virtual_key == VK_PACKET;
            let sent = self.send_exact(&[NativeInput {
                pressed: item.pressed,
                virtual_key: if packet { 0 } else { item.virtual_key },
                scan_code: item.scan_code,
                extended: item.extended,
                synthetic: false,
                replayed: true,
                unicode: packet,
                foreign: item.foreign,
                // A held Pause typed again by its scan code was a Num Lock: the second press of a double Pause that fell
                // into the first conversion switched Num Lock and offered no rule.
                by_virtual_key: KEYS_TYPED_BY_VIRTUAL_KEY.contains(&item.virtual_key),
            }]);
            let Err(error) = sent else {
                count += 1;
                // The next refusal is a new one, with its own time: counted from the first refusal of the whole call,
                // a second one later in a long queue was given up at once.
                give_up_at = None;
                if item.pressed {
                    down.insert(item.virtual_key);
                } else {
                    down.remove(item.virtual_key);
                }
                // Into a window that sends the keys on to another computer the held keys follow the correction as its
                // own keys went, one after a pause; the user's keys pressed meanwhile join the queue behind them.
                if let Some(pause) = *pace.get_or_insert_with(|| self.typing_pace()) {
                    self.clock.sleep(pause);
                }
                continue;
            };
            // One key to a call: a call that failed typed nothing, so the key is still the next one to type and trying
            // again cannot type it twice. It is offered again for `HELD_KEY_RETRY_SECONDS`, the hold going on meanwhile.
            lock(&self.hold).held.push_front(item);
            let now = self.clock.monotonic();
            if now >= *give_up_at.get_or_insert(now + HELD_KEY_RETRY_SECONDS) {
                break Err(error);
            }
            self.clock.sleep(HELD_KEY_RETRY_POLL_SECONDS);
        };
        if outcome.is_err() {
            // What is down for the system: the keys typed down again above, and the keys down by the hook's books, read
            // before `hold` is taken so that the two mutexes are never held together.
            let books = lock(&self.hook).pressed.clone();
            for key in books.0 {
                down.insert(key);
            }
        }
        let mut hold = lock(&self.hold);
        if hold.deferred_action.is_some() {
            // The keys wait behind the withheld Enter, as they did.
            return outcome;
        }
        // An OS injection failure must never leave the keyboard captured.
        hold.let_go();
        if outcome.is_ok() {
            return outcome;
        }
        // Nor may the keys it did not take stay in the queue to be typed at the end of the next correction, minutes
        // later and in whatever window that is: what the system would not take now is given up, and the journal says so.
        // All but the key-ups of keys that are down for the system. A key-up types nothing, and without it the key
        // stays down: Ctrl+V held during a correction, Ctrl's key-down typed again and the rest refused, left Ctrl down
        // for every window, the next letters were shortcuts, and no correction was typed (`shortcut_modifier_down`)
        // until the user pressed Ctrl again. These key-ups stay at the head of the queue, and the next key of the
        // user's has them typed before it goes on (`answer_native`).
        let held = hold.held.len();
        hold.held.retain(|item| !item.pressed && down.contains(item.virtual_key));
        let owed = hold.held.len();
        drop(hold);
        log::error(
            LOGGER,
            &format!("SendInput не принял удержанные клавиши; не набрано заново событий: {}, отпусканий осталось набрать: {owed}", held - owed),
        );
        outcome
    }

    /// Deliver a withheld Enter/Tab once, before releasing subsequent input.
    fn complete_action(&self, deliver: bool) -> Result<i32, WindowsBackendError> {
        let _inject_inner = lock(&self.inject_lock);
        self.complete_action_inner(deliver)
    }

    /// `complete_action` for a caller that holds `inject_lock`.
    fn complete_action_inner(&self, deliver: bool) -> Result<i32, WindowsBackendError> {
        let (action, state, hold_pointer_epoch, hold_window) = {
            let hold = lock(&self.hold);
            (hold.deferred_action, hold.action_state, hold.hold_pointer_epoch, hold.hold_window)
        };
        let Some(action) = action else {
            return Ok(0);
        };
        let mut sent = 0;
        let delivered = if !deliver {
            Ok(())
        } else if self.input_place_changed(hold_pointer_epoch, hold_window) {
            Err(failed("Enter/Tab не передан: место ввода изменилось"))
        } else {
            let inputs = self.action_inputs(action, state);
            sent = inputs.len();
            self.send_exact(&inputs)
        };
        {
            let mut hold = lock(&self.hold);
            hold.deferred_action = None;
            hold.action_prior_keys.clear();
        }
        // In the Python this runs in a `finally`: its failure takes the place of the one above.
        self.release_input_inner()?;
        delivered?;
        Ok(sent.to::<i32>())
    }

    /// The keys that deliver a withheld Enter or Tab as it was pressed. A modifier it was pressed with
    /// (`KEPT_ENTER_CHORD_KEYS`) that is up for the system by now goes down before it and up after it: the engine corrects
    /// the word only once every key has come up, Ctrl too, and without it Ctrl+Enter reached the window as Enter, which
    /// breaks the line where Ctrl+Enter sends it. One still down by the hook's books is down for the window already: typed
    /// again, its key-up would let it go under the user's finger.
    fn action_inputs(&self, action: NativeKeyEvent, state: u32) -> Vec<NativeInput> {
        let up: Vec<u32> = {
            let hook = lock(&self.hook);
            KEPT_ENTER_CHORD_KEYS
                .iter()
                .filter(|(modifier, _, keys)| state & modifier != 0 && !hook.pressed.intersects(keys))
                .map(|(_, key, _)| *key)
                .collect()
        };
        let action = [true, false].map(|pressed| NativeInput {
            virtual_key: action.virtual_key,
            scan_code: action.scan_code,
            extended: action.extended,
            ..NativeInput::new(pressed)
        });
        up.iter().map(|key| NativeInput::key(true, *key)).chain(action).chain(up.iter().rev().map(|key| NativeInput::key(false, *key))).collect()
    }

    /// Whether an Enter or Tab has been withheld for longer than the engine ever takes over one (`WITHHELD_ACTION_MAX_MS`).
    fn withheld_too_long(&self, hold: &HoldState) -> bool {
        hold.deferred_action.is_some() && (self.api.tick_count() - hold.deferred_at) & DWORD_MASK >= WITHHELD_ACTION_MAX_MS
    }

    /// Whether the engine began this hold for a correction it is still making: `hold_input` marks the hold, the engine's
    /// `release_input` and the end of the hold unmark it, and a mark older than `ENGINE_HOLD_MAX_MS` is one a failed
    /// engine left behind.
    fn engine_holds(&self, hold: &HoldState) -> bool {
        hold.engine_hold_at.is_some_and(|at| (self.api.tick_count() - at) & DWORD_MASK < ENGINE_HOLD_MAX_MS)
    }

    /// Whether nobody is left to end this hold: no Enter or Tab is withheld (`complete_action` ends that hold, or
    /// `withheld_too_long` does), no engine is typing a correction under it (`engine_holds`), and it has lasted longer
    /// than a hold with a job on its way does (`UNOWNED_HOLD_MAX_MS`). Two ways lead here. The job failed in the middle
    /// of a hold the hook had begun for it, or of a stale Enter's. Or an engine failed between `hold_input` and
    /// `release_input`, also after the job had given a stale Enter up and left the held keys to that engine. Nothing
    /// asked for the job in either state, and every key was kept until the program was started again.
    fn abandoned(&self, hold: &HoldState) -> bool {
        hold.holding
            && hold.deferred_action.is_none()
            && (self.api.tick_count() - hold.holding_since) & DWORD_MASK >= UNOWNED_HOLD_MAX_MS
            && !self.engine_holds(hold)
    }

    /// Start the job that gives the keyboard back (`run_release_job`); whether it was started. The hook's thread starts
    /// it and goes on: `SendInput` there would wait for the hook it is in.
    fn start_release_job(self: &Arc<Self>) -> bool {
        // One job at a time: it may wait for `inject_lock`, and every key pressed meanwhile would start another.
        if self.release_job.swap(true, Ordering::AcqRel) {
            return false;
        }
        let job = ReleaseJob(Arc::clone(self));
        let started = (self.start_job)(Box::new(move || job.run()));
        if let Err(error) = &started {
            // The next key of the user's asks again.
            log::info_with_error(LOGGER, "Удержанные клавиши не отпущены", error);
        }
        started.is_ok()
    }

    /// Give the keyboard back where nobody else will: give up an Enter or Tab withheld for too long, and type again, in
    /// order, the keys held behind it, behind key-ups the system did not take earlier (`release_input_inner`), or in a
    /// hold nobody is left to end (`abandoned`).
    ///
    /// Only `complete_action` ends the hold a withheld key begins, and the engine calls it only for a key it has taken
    /// as an action. With a hotkey set to Tab alone the hook kept Tab back and the engine took it for the hotkey: every
    /// key pressed after it stayed held, in every window, until the program was started again. Nothing may hold the
    /// keyboard for ever, whatever the engine does. The key itself is not delivered: the engine has not said that the
    /// correction before it is done, which is the condition of every delivery, and an Enter that sends a message seconds
    /// after it was pressed cannot be taken back, while one that did not go is pressed again.
    fn run_release_job(&self) {
        // An injection in progress ends first: the held keys must not land among its keys. The engine may also have
        // answered meanwhile.
        let _inject_inner = lock(&self.inject_lock);
        let (stale, engine_holds) = {
            let mut hold = lock(&self.hold);
            let stale = self.withheld_too_long(&hold);
            if stale {
                hold.deferred_action = None;
                hold.action_prior_keys.clear();
            }
            (stale, self.engine_holds(&hold))
        };
        if stale {
            let waited = quantity(WITHHELD_ACTION_MAX_MS.to::<f64>() / MILLISECONDS_PER_SECOND, SECONDS);
            log::error(LOGGER, &format!("Enter/Tab не дождался движка за {waited}: не передан"));
        }
        if engine_holds {
            // The engine has begun a correction since the job was asked for: it has counted the keys in its queue and
            // types the held ones itself as it lets go. Typed here, they landed after its count, and the hold it types
            // under was over.
            return;
        }
        if let Err(error) = self.release_input_inner() {
            log::error(LOGGER, &error.to_string());
        }
    }

    /// How long ago input the hooks never got was made, once that is certain; None otherwise.
    ///
    /// A program in front that reads the keyboard as raw input and has a keyboard hook of its own keeps every keyboard hook
    /// of the system silent, its own too, while `GetLastInputInfo` moves on with each key (Windows 10 19045 and 11 26200; raw
    /// input alone silences nothing): `KeySwitch` sees none of what is typed there. An input time no hook got is certain to
    /// have passed them once they got a later event, since they get events in order, or once `HOOK_SILENCE_MS` went by
    /// without one, and it counts only when `GetLastInputInfo` moved on `UNSEEN_INPUT_MIN_TIMES` times meanwhile: a lone input
    /// the hooks did not get between keys they got is no program keeping keys away.
    fn take_unseen_input(&self) -> Result<Option<i64>, WindowsBackendError> {
        let seen = self.api.hook_input_times();
        let last = self.api.last_input_time()?;
        let newest = seen.last().copied();
        let mut unseen = lock(&self.unseen);
        if let Some(waiting) = unseen.unseen_input
            && !seen.contains(&waiting)
        {
            if !seen.contains(&last) && newest.is_none_or(|newest| later(last, newest)) {
                unseen.unseen_times.insert(last);
            }
            let waited = (self.api.tick_count() - waiting) & DWORD_MASK;
            if newest.is_some_and(|newest| later(newest, waiting)) || waited >= HOOK_SILENCE_MS {
                unseen.unseen_input = None;
                if unseen.unseen_times.len() < UNSEEN_INPUT_MIN_TIMES {
                    return Ok(None);
                }
                unseen.unseen_reported = Some(waiting);
                return Ok(Some(waited));
            }
            return Ok(None);
        }
        let reported = unseen.unseen_reported;
        let missed = newest.is_some_and(|newest| {
            !seen.contains(&last) && later(last, newest) && reported.is_none_or(|reported| later(last, reported))
        });
        unseen.unseen_input = missed.then_some(last);
        unseen.unseen_times = BTreeSet::from([last]);
        Ok(None)
    }

    fn handle_native(self: &Arc<Self>, native: NativeKeyEvent) -> bool {
        if native.virtual_key == 0 || native.injected || native.replayed {
            return self.answer_native(native);
        }
        // A typed key: how long after its key time the hook ran, and how long the answer took. A key another program
        // injected (TeamViewer types what it receives on the computer it controls) was pressed at no time the hook can
        // know: only its answer is timed.
        let started = self.clock.perf_counter();
        let late = (self.api.tick_count() - native.timestamp) & DWORD_MASK;
        if !native.foreign && late <= DWORD_MASK >> 1 {
            // Noted before the key goes on: the engine must not act on the word as this key reaches it.
            self.input_delay.note_wait(late);
        }
        let answer = self.answer_native(native);
        let callback = (((self.clock.perf_counter() - started) * MILLISECONDS_PER_SECOND).round_ties_even()).to::<i64>();
        if native.foreign {
            self.input_delay.record_foreign(callback);
        } else if late <= DWORD_MASK >> 1 {
            // A key time ahead of the clock (a program stamping its own keys) says nothing.
            self.input_delay.record(late, callback);
        }
        answer
    }

    fn answer_native(self: &Arc<Self>, native: NativeKeyEvent) -> bool {
        // Whatever the user did counts as in flight until this answer is over (`hold_input`): a key until the engine's
        // queue has it or `held` does, a pointer press from before it moves `pointer_epoch`.
        let _in_flight = (!native.injected && !native.replayed).then(|| KeyInFlight::raise(&self.keys_in_flight));
        if native.wheel {
            // The view moves, not the caret, and no correction waits on it (pointer_epoch).
            if let Some(listener) = self.listener.get() {
                listener(KeyEvent::wheel(native.timestamp));
            }
            return false;
        }
        if native.virtual_key == 0 {
            self.pointer_epoch.fetch_add(1, Ordering::AcqRel);
            // A press on the tray icon reaches the hook while the window the user worked in is still in front.
            self.note_work_window(self.api.foreground_window());
            if let Some(listener) = self.listener.get() {
                listener(KeyEvent {
                    pressed: true,
                    key_name: "Pointer".to_owned(),
                    characters: vec![String::new(), String::new()],
                    group: POINTER_EVENT_GROUP,
                    timestamp: native.timestamp,
                    ..KeyEvent::default()
                });
            }
            return false;
        }
        if native.injected {
            // KeySwitch's own keys: the engine takes none of them (`enqueue`) and the filter passes them all (`consumes`),
            // while the window they are typed into gets each only once this hook has answered. The whole way below asked
            // the window, its layout and two translations of each for nothing, so the hook only keeps the books of the
            // keys down, as a correction's own Shift goes down and up in them; the mask key (`mask_menu`) and a character
            // typed as such hold no key down. Measured with a watching hook behind this one, an event of KeySwitch's own
            // reaches the next hook 0.50 ms after it is sent on a Windows 10 laptop (0.54 ms the whole way) and 2.7 ms in
            // a Windows 11 virtual machine (2.9 ms): most of that is Windows handing the event from process to process.
            if native.virtual_key != VK_MENU_MASK && native.virtual_key != VK_PACKET {
                self.track_key_state(native);
            }
            return false;
        }
        // A key-up of a key never seen going down (`orphan_release` below), not another program's, goes on to the window
        // and not to the engine: it is no key the user typed. Windows sends one of the left Ctrl (scan code 0x21D) to a
        // window as it takes the English layout; a probe hook on Windows 10 saw one each time a window took the English
        // layout (12 of 12) and none when it took the Russian one (0 of 12). The engine took it for a Ctrl typed: between
        // two taps of the layout switch key, the first of which switched from Russian, it ended the double tap, and the
        // second tap switched the layout back; in the queue when a double tap's conversion began, after the switch back
        // to English the double tap makes, it gave the conversion up as a modifier typed after the word.
        let mut unseen_release = false;
        if !native.replayed {
            let (consumed_scan_code, down) = {
                let hook = lock(&self.hook);
                (
                    hook.consumed_keys.contains(native.scan_code),
                    hook.pressed.contains(native.virtual_key) || hook.lifted_scan_codes.contains(native.scan_code),
                )
            };
            let mut hold = lock(&self.hold);
            // Key-ups the system did not take wait at the head of `held` with no hold on (`release_input_inner`), and
            // this key is the first sign that the user is back. Behind a modifier's key-up it is kept: passed on, it
            // reached the window under a Ctrl that is down for the system alone. Behind a letter's key-up nothing is
            // kept, the letter being down changes no other key: kept all the same, every key typed while the system
            // went on refusing waited a quarter of a second for the job and was then given up, one after another.
            let owed = !hold.holding && !hold.held.is_empty();
            let behind = owed && hold.held.iter().any(|item| MODIFIER_KEYS.contains(&item.virtual_key));
            if behind {
                self.hold_input_in(&mut hold);
            }
            if owed || self.withheld_too_long(&hold) || self.abandoned(&hold) {
                // The job takes this mutex, and a job starter may run it at once, on this thread. This key is typed again
                // with the others if the job has not let the hold go by the lines below, and goes on as it is if it has.
                drop(hold);
                let started = self.start_release_job();
                hold = lock(&self.hold);
                if behind && !started && hold.engine_hold_at.is_none() {
                    // No job ends the hold begun above. The key goes on as it would have, and the next one asks again;
                    // unless the engine has begun a correction under this hold meanwhile, which then ends it.
                    hold.let_go();
                }
            }
            // An Enter typed during a correction is typed again after it, its key-down and its key-up in two calls. Pressed
            // once more between the two, the key was taken for the first Enter held down and was lost.
            let another_press = hold.action_key_is_up && hold.deferred_action.is_some_and(|action| action.scan_code == native.scan_code);
            let prior_release = !native.pressed && hold.action_prior_keys.contains(native.virtual_key) && !another_press;
            let action_key = hold.deferred_action.is_some() && consumed_scan_code && !another_press;
            // A key-up of a key never seen going down is no keystroke of the user's to keep back. Windows sends one of Ctrl
            // to the window whose layout a correction has just switched: kept back, it reached that window only after the
            // correction's keys, and a remote session (TeamViewer) then took the correction's capitals for Ctrl+Shift
            // shortcuts on the other computer, while the layout switched by hand, with nothing held, never did that.
            // A key whose key-down this hold has kept back was seen going down, also in the moment its key-down is out
            // of `held`, on its way through `SendInput`, and not in the hook's books yet: let through then, the key-up
            // reached the window before the key-down, and a Ctrl pressed during a correction stayed down for good.
            let orphan_release = !native.pressed && !down && !hold.held_down.contains(native.virtual_key);
            if hold.holding && !prior_release && !action_key && !orphan_release {
                hold.keep(native);
                return true;
            }
            unseen_release = orphan_release && !native.foreign;
        }
        // The window in front, asked once for this key: the check of the modifiers, the layout and the window the key goes
        // to all take it from here, where each of them asked again.
        let foreground = self.api.foreground_window();
        let held_before = lock(&self.hook).pressed.contains(native.virtual_key);
        if native.virtual_key != VK_PACKET {
            // A packet is a character, not a key: nothing is held down by it.
            if !native.replayed && !native.foreign {
                self.recheck_modifiers(native, foreground);
            }
            self.track_key_state(native);
        }
        let state = self.normalized_state();
        if let Some(kept) = self.give_to_picker(native, state, held_before) {
            return kept;
        }
        // The layouts are known before the hook starts. Were they not, the Python's callback would raise, and the key
        // would pass; so it does here.
        let Ok((english, russian)) = self.layouts() else {
            return false;
        };
        let characters = vec![
            self.translated(native.virtual_key, native.scan_code, state, english),
            self.translated(native.virtual_key, native.scan_code, state, russian),
        ];
        // The layouts were read just above and stay: an unknown layout is the group of none.
        let group = self.group_in_front(foreground).unwrap_or(-1);
        let character = usize::try_from(group).ok().and_then(|index| characters.get(index)).cloned().unwrap_or_default();
        let mut event = KeyEvent {
            pressed: native.pressed,
            keycode: native.scan_code,
            key_name: key_name(native.virtual_key),
            character,
            characters,
            group,
            state,
            timestamp: native.timestamp,
            // KeySwitch's own keys were answered above: none reaches the engine.
            synthetic: false,
            deferred: false,
            kept: false,
            foreign: native.foreign,
            // The window this key is on its way to: the system has not queued it for a window yet. The window, not
            // the focused control: a key typed behind a Tab is seen here before the program has taken the Tab, and goes
            // to the next field. A key kept back comes here again when it is typed again, with the window of that
            // moment.
            window: foreground,
        };
        self.note_letter(&event, native.virtual_key);
        let repeated_answer = event.pressed && lock(&self.hook).consumed_keys.contains(event.keycode);
        let caps_lock = native.virtual_key == VK_CAPITAL;
        // Caps Lock held down after Shift+Caps Lock, Shift let go of first: the window has the key, and has its repeats and
        // its key-up too. Kept back from here on, as a press of Caps Lock alone is, it would stay down for Windows. The system
        // is asked as well: a UAC prompt or the lock screen takes the key-up of a key held when it appears (`recheck_modifiers`).
        let window_has_it = caps_lock && native.pressed && held_before && !repeated_answer && self.api.key_down(VK_CAPITAL);
        let consumed = if window_has_it { KeyDisposition::Pass } else { self.consumes(&event) };
        if caps_lock && consumed != KeyDisposition::Pass {
            // Kept from Windows, the press turns nothing over, where `track_key_state` has counted it as turned.
            self.caps_lock.store(self.api.caps_lock_enabled(), Ordering::Relaxed);
            event.kept = event.pressed;
        }
        if consumed != KeyDisposition::Pass && event.pressed && self.alt_or_super_down() {
            self.mask_menu();
        }
        if consumed == KeyDisposition::Defer {
            let prior_keys = lock(&self.hook).pressed.clone();
            // One step, where the Python has three: an engine's release_input cannot run between the hold and the action.
            let mut hold = lock(&self.hold);
            self.hold_input_in(&mut hold);
            hold.deferred_action = Some(native);
            hold.action_key_is_up = native.replayed && !hold.held_down.contains(native.virtual_key);
            hold.action_state = event.state;
            hold.deferred_at = self.api.tick_count();
            hold.action_prior_keys = prior_keys;
            drop(hold);
            event.deferred = true;
        }
        if !repeated_answer && !unseen_release && let Some(listener) = self.listener.get() {
            listener(event);
        }
        consumed != KeyDisposition::Pass
    }

    /// A key while the settings window waits for a hotkey, None while it does not. A modifier goes on to the window; every other
    /// key is kept from it, down and up. The engine is told of none: it would run the hotkey that is being changed, and take a
    /// modifier alone, the key with it never seen, for the key that switches the layout. `held_before`: the key was down already.
    fn give_to_picker(&self, native: NativeKeyEvent, state: u32, held_before: bool) -> Option<bool> {
        let picker = self.hotkey_picker.get()?;
        if MODIFIER_KEYS.contains(&native.virtual_key) {
            return Some(false);
        }
        if !native.pressed {
            return Some(lock(&self.hook).consumed_keys.remove(native.scan_code));
        }
        // A key held down comes again and again. The Enter that pressed the button is still down, too: the window has it, and gets its
        // key-up.
        if held_before {
            return Some(true);
        }
        let picked = picked_hotkey(native.virtual_key, state);
        if picked != PickedHotkey::NeedsModifier {
            self.hotkey_picker.set(None);
        }
        let kept = picked != PickedHotkey::LeftToWindows;
        if kept {
            lock(&self.hook).consumed_keys.insert(native.scan_code);
            if self.alt_or_super_down() {
                self.mask_menu();
            }
        }
        picker(picked);
        Some(kept)
    }

    fn alt_or_super_down(&self) -> bool {
        let hook = lock(&self.hook);
        hook.pressed.intersects(&ALT_KEYS) || hook.pressed.intersects(&SUPER_KEYS)
    }

    /// Whether a key that turns typed keys into shortcuts is down by the hook's books. Shift is none: a correction types
    /// its capitals with the Shift the user holds (`held_shift`).
    fn shortcut_modifier_down(&self) -> bool {
        self.alt_or_super_down() || lock(&self.hook).pressed.intersects(&CONTROL_KEYS)
    }

    /// Whether Ctrl, Alt and Win are up for the window as well as by the hook's books, a key-up on its way waited for.
    ///
    /// The engine hears of a key-up from inside the hook's answer, and the window gets it only after that answer and those
    /// of the other programs' hooks. The undo typed meanwhile overtook it: a window that wrote down its messages got the
    /// first Backspace, then the key-up of Ctrl, and Notepad deleted a whole word for that Backspace, so that the others
    /// took the word before the correction (`он Привет. ` undone to `ПРивет. `). On a Windows 10 laptop 3 undos of 178 came
    /// out so, and 7 of 8 with another program's hook that answers in 3 ms (23.12.2026).
    fn shortcut_keys_are_up(&self) -> bool {
        if self.shortcut_modifier_down() {
            return false;
        }
        let deadline = self.clock.monotonic() + SHORTCUT_KEY_UP_WAIT_SECONDS;
        while self.api.shortcut_key_down() {
            if self.clock.monotonic() >= deadline {
                return false;
            }
            self.clock.sleep(SHORTCUT_KEY_UP_POLL_SECONDS);
        }
        true
    }

    /// Forget a modifier whose release went where the hook does not reach.
    ///
    /// A UAC prompt, the Ctrl+Alt+Del screen or an elevated window takes the key-up of a modifier held when it appeared,
    /// and the hook never sees it: every later letter would carry Ctrl and pass for a shortcut until that key was pressed
    /// again. So when a key comes after a pause or in another window, each modifier still in the books is asked of the
    /// keyboard. Only then: the key being answered is not in the keyboard state yet, and asking at every key would race
    /// the user's own chord.
    fn recheck_modifiers(&self, native: NativeKeyEvent, window: i64) {
        let mut hook = lock(&self.hook);
        let (previous_time, previous_window) = hook.last_typed;
        hook.last_typed = (native.timestamp, window);
        let is_held = |key: u32| key != native.virtual_key && hook.pressed.contains(key);
        if !MODIFIER_KEYS.into_iter().any(is_held)
            || (window == previous_window && (native.timestamp - previous_time) & DWORD_MASK < MODIFIER_RECHECK_GAP_MS)
        {
            return;
        }
        let mut released = String::new();
        // MODIFIER_KEYS is in ascending order: the Python sorts the keys it names.
        for key in MODIFIER_KEYS {
            if key != native.virtual_key && hook.pressed.contains(key) && !self.api.key_down(key) {
                hook.pressed.remove(key);
                if !released.is_empty() {
                    released.push_str(", ");
                }
                released.push_str(&key_name(key));
            }
        }
        drop(hook);
        if !released.is_empty() {
            log::info(LOGGER, &format!("Отпускание модификаторов не дошло до перехватчика, они забыты: {released}"));
        }
    }

    fn track_key_state(&self, native: NativeKeyEvent) {
        let mut hook = lock(&self.hook);
        if !native.injected {
            hook.lifted_scan_codes.remove(native.scan_code);
        }
        // Windows tells Caps Lock as it was before this key, and the press of Caps Lock turns it over. Asked at every key
        // and not counted by its presses: one the hook does not see, on the lock screen, in the window of a program run as
        // administrator, or kept by a hook behind this one, left the letters read in the wrong case until the next start
        // (Windows 10, a probe of 22.12.2026: the hook's thread is told right whether the hook saw the press or not, and
        // for a key sent in one batch with Caps Lock too).
        let turned = native.pressed && native.virtual_key == VK_CAPITAL && !hook.pressed.contains(native.virtual_key);
        self.caps_lock.store(self.api.caps_lock_enabled() != turned, Ordering::Relaxed);
        if native.pressed {
            hook.pressed.insert(native.virtual_key);
            hook.pressed_scan_codes.insert(native.scan_code);
            return;
        }
        hook.pressed.remove(native.virtual_key);
        hook.pressed_scan_codes.remove(native.scan_code);
        drop(hook);
        let mut hold = lock(&self.hold);
        if hold.action_prior_keys.contains(native.virtual_key)
            && hold.held.iter().any(|item| item.pressed && item.virtual_key == native.virtual_key)
        {
            // An auto-repeat after Enter belongs to the held next input. Its key-up also has to follow that replay.
            hold.keep(NativeKeyEvent { replayed: false, ..native });
        } else if hold.action_prior_keys.contains(native.virtual_key)
            && MODIFIER_KEYS.contains(&native.virtual_key)
            && hold.held.iter().any(|item| item.pressed)
        {
            // The keys kept back since the Enter were typed under this modifier, and its key-up has just gone to the
            // window: typed again without it, the capital of the line after Shift+Enter came out small. It goes down
            // again in front of them and up after them.
            hold.held.push_front(NativeKeyEvent { pressed: true, replayed: false, ..native });
            hold.keep(NativeKeyEvent { replayed: false, ..native });
        }
        hold.action_prior_keys.remove(native.virtual_key);
    }

    fn normalized_state(&self) -> u32 {
        let mut state = if self.caps_lock.load(Ordering::Relaxed) { LOCK_MASK } else { 0 };
        let hook = lock(&self.hook);
        if hook.pressed.intersects(&SHIFT_KEYS) {
            state |= SHIFT_MASK;
        }
        if hook.pressed.intersects(&CONTROL_KEYS) {
            state |= CONTROL_MASK;
        }
        if hook.pressed.intersects(&ALT_KEYS) {
            state |= ALT_MASK;
        }
        if hook.pressed.intersects(&SUPER_KEYS) {
            state |= SUPER_MASK;
        }
        state
    }

    /// Replace the word and return how many held keys were typed again.
    ///
    /// `late` are keys the user typed after the word but before this call: their characters already follow the word on
    /// screen, so they are deleted with it and typed again after the replacement, in the new layout. Keys arriving during
    /// the injection are held by the hook (see `hold_input`) and typed again last. The last `kept_tail` strokes are a word
    /// that stays as it was: they, the boundary and the late keys are typed in the source layout, and the layout stays
    /// there.
    fn inject_correction(&self, injection: &Injection<'_>) -> Result<i32, WindowsBackendError> {
        let result = self.inject_correction_inner(injection);
        // In the Python this runs in a `finally`: its failure takes the place of the outcome above.
        self.release_input()?;
        result
    }

    fn inject_correction_inner(&self, injection: &Injection<'_>) -> Result<i32, WindowsBackendError> {
        let Injection { strokes, target_group, boundary, source_group, late, trailing, kept_tail, erased, .. } = *injection;
        self.layouts()?;
        if !valid_group(target_group) {
            return Err(failed(format!("Неизвестная группа раскладки {target_group}")));
        }
        let literal: Vec<&KeyEvent> = trailing.iter().chain(boundary).collect();
        let rendered_source_group =
            source_group.unwrap_or_else(|| strokes.first().map_or(target_group, |stroke| stroke.group));
        if !valid_group(rendered_source_group) {
            return Err(failed(format!("Неизвестная исходная группа раскладки {rendered_source_group}")));
        }
        if kept_tail != 0 && (kept_tail >= strokes.len() || source_group.is_none()) {
            return Err(failed("Некорректная граница сохраняемого слова; замена отменена"));
        }
        // A key that came with no scan code (another program typed it by its virtual key alone, and
        // `detection.injected_input` took it for typing) cannot be typed again: the Backspaces would delete it and
        // nothing would take its place. The engine asks before it plans (`types_again`) and leaves such a word as typed;
        // this is the same answer for a key it could not ask about, one typed after the word.
        if strokes.iter().chain(late).chain(literal.iter().copied()).any(|stroke| stroke.keycode == 0) {
            return Err(failed("У клавиши нет скан-кода, набрать её заново нельзя; текст не изменён"));
        }
        let final_group = if kept_tail != 0 { rendered_source_group } else { target_group };
        let delete_count = erased.unwrap_or(strokes.len()) + literal.len() + late.len();
        // A key typed again whose key-up the window has not had goes up first, with the Backspaces. A window built on Qt
        // (Telegram) takes a key-down of a key it holds down for an auto-repeat and types the character it recorded at the
        // first press, not the one of the layout now: the last letter of a word switched early, pressed before the key of
        // the switch came up and still down as the correction typed it again, stayed in the old layout, and `rybuf` came
        // out as `книгf` (`QWindowsKeyMapper`, `KeyRecorder`). Its own key-down and key-up typed again let the key go for
        // the system all the same; this key-up only comes before them.
        let lifted = self.lift_keys_down_among(strokes.iter().chain(late).chain(literal.iter().copied()));
        let delete_inputs: Vec<Vec<NativeInput>> = lifted
            .0
            .into_iter()
            .map(|scan_code| vec![NativeInput::scan(false, scan_code)])
            .chain((0..delete_count).map(|_| vec![NativeInput::key(true, VK_BACK), NativeInput::key(false, VK_BACK)]))
            .collect();
        let (converted, kept) = strokes.split_at(strokes.len() - kept_tail);
        let replay_inputs = self.strokes_inputs(converted.iter(), true, Some(target_group));
        let kept_inputs = self.strokes_inputs(kept.iter(), true, Some(final_group));
        // Typed again as the user's own input: the engine must see these keys as the start of the next word, not as its
        // own injection.
        let late_inputs = self.strokes_inputs(late.iter(), false, Some(final_group));
        let literal_group = literal.first().map_or(rendered_source_group, |stroke| stroke.group);
        if !valid_group(literal_group) || literal.iter().any(|stroke| stroke.group != literal_group) {
            return Err(failed("Некорректная раскладка пунктуации; замена отменена"));
        }
        let mut late_deleted = false;
        let mut late_typed = false;
        let mut failure: Option<WindowsBackendError> = None;
        // Into a window that sends the keys on to another computer, one key to a call (`typing_pace`).
        let pace = self.typing_pace();
        self.typed_key_by_key.store(pace.is_some(), Ordering::Relaxed);
        let held_count = {
            let _inject_inner = lock(&self.inject_lock);
            let typed = (|| -> Result<(), WindowsBackendError> {
                // Under Ctrl the Backspaces delete whole words and the letters are shortcuts ("Any keys that are already
                // pressed when the function is called might interfere with the events that this function generates",
                // SendInput, Microsoft Learn). The engine waits for every key to come up, but by its own books: a
                // modifier whose key-down the hook has passed on and the engine has not taken yet is down all the same.
                if !self.shortcut_keys_are_up() {
                    return Err(failed("Нажат Ctrl, Alt или Win; текст не изменён"));
                }
                // The layout is switched first so that the deletion and the replacement travel in one SendInput call:
                // Windows keeps the events of a single call together ("These events are not interspersed with other
                // keyboard or mouse input events", SendInput, Microsoft Learn), while between separate calls the hold
                // keeps only the user's keys back, not a click. A window that sends the keys on to another computer gets
                // them one key to a call all the same (`type_keys`), each call looking for such a click first.
                // Another window may have come to the front since the keys were held (an Enter kept back holds them for
                // as long as its key is down): its layout is not this correction's to switch. Looked at only after the
                // switch, the text was left alone and the layout of that window was changed all the same.
                if self.typing_place_left() {
                    return Err(failed("Место ввода изменилось до замены; текст не изменён"));
                }
                let switched = self.switch_group_inner(target_group)?;
                // The switch waits for the window to answer, and the place may change meanwhile.
                if self.typing_place_left() {
                    return Err(failed("Место ввода изменилось до замены; текст не изменён"));
                }
                if switched {
                    // The keys of the new layout wait for the window's text service (WINDOWS_LAYOUT_SETTLE_SECONDS), and the
                    // Backspaces wait with them, to go in the same call. Sent before the pause, they left the letters a call
                    // of their own 50 ms later, and Notepad of Windows 11 lost such letters: `нежный.` corrected at its
                    // boundary came out right in 17 of 40 tries and as nothing or a few of its letters in the others, and
                    // right in 40 of 40 in this order (a virtual machine, 28.11.2026). The user's keys are held meanwhile
                    // (hold_input); a click is not, so the place is looked at again before anything is typed.
                    self.clock.sleep(WINDOWS_LAYOUT_SETTLE_SECONDS);
                    if self.typing_place_left() {
                        return Err(failed("Место ввода изменилось до замены; текст не изменён"));
                    }
                }
                // The signs after the word keep their characters. Where the window has the pair's own layout for the target
                // and it types each of them on some key, they go by those keys with the rest, and the layout stays: `2ю`
                // typed for `2.` needs no switch at all, the full stop being a key of the Russian layout too. Typed in
                // their own layout and the layout taken back after them, Notepad of Windows 11 read some of them only
                // after the request back and typed them in the editor's layout: `версии 1ю5ю3` came out as `версии 1.5ю3`
                // and `пункт 2ю` stayed, in 4 of 20 tries (a virtual machine, 28.11.2026).
                let literal_keys = if kept_tail == 0 { self.literal_keys(&literal, target_group)? } else { None };
                let preserve_boundary_layout = kept_tail == 0 && literal_keys.is_none();
                let boundary_inputs = match &literal_keys {
                    Some(keys) => self.strokes_inputs(keys.iter(), true, None),
                    None => self.strokes_inputs(literal.iter().copied(), true, None),
                };
                // Where the field handles keys late, the one key whose character depends on Shift goes as that character
                // (`one_as_character`). Signs typed in their own layout, after a switch of their own, stay keys.
                let mut typed = [replay_inputs.clone(), kept_inputs.clone(), boundary_inputs];
                if self.slow_input_field() {
                    let boundary_keys = literal_keys.as_deref().unwrap_or_default();
                    self.one_as_character([(converted, Some(target_group)), (kept, Some(final_group)), (boundary_keys, None)], &mut typed);
                }
                let [replay_inputs, kept_inputs, boundary_inputs] = typed;
                // Where the signs are typed in their own layout, a plan that converts no key has no keys of the new layout
                // for the Backspaces to go with: they wait for the signs and go in their call. Sent before the switch,
                // they left the signs a call of their own, and Notepad of Windows 11 lost the first of them or all:
                // `пункт 2ю` came out as `пункт .` or `пункт ` (a virtual machine, 28.11.2026).
                let deletion_waits = replay_inputs.is_empty() && preserve_boundary_layout;
                let mut batch = delete_inputs.clone();
                if !deletion_waits {
                    batch.extend_from_slice(&replay_inputs);
                    if !preserve_boundary_layout && kept_tail == 0 {
                        batch.extend_from_slice(&boundary_inputs);
                    }
                    self.type_keys(&batch, pace)?;
                    late_deleted = true;
                    batch.clear();
                }
                if kept_tail != 0 {
                    // The kept word is typed in its own layout, and the text goes on there.
                    self.switch_group_inner(final_group)?;
                    self.clock.sleep(WINDOWS_LAYOUT_SETTLE_SECONDS);
                    let mut batch = kept_inputs.clone();
                    batch.extend_from_slice(&boundary_inputs);
                    self.type_keys(&batch, pace)?;
                } else if preserve_boundary_layout {
                    self.switch_group_inner(literal_group)?;
                    self.clock.sleep(WINDOWS_LAYOUT_SETTLE_SECONDS);
                    if deletion_waits && self.typing_place_left() {
                        // Nothing is typed: the layout is asked back for the text to go on in, unless another window is in
                        // front now, whose layout is not this correction's to change. Asked and not waited for: the focus
                        // a click moves may leave while the answer is awaited, and the wait would read the layout of
                        // another window with the keyboard held.
                        if self.holding_place().is_some_and(|(_, hold_window)| self.input_place() == hold_window) {
                            self.api.request_layout(self.layout_of_group(target_group)?);
                        }
                        return Err(failed("Место ввода изменилось до замены; текст не изменён"));
                    }
                    batch.extend_from_slice(&boundary_inputs);
                    self.type_keys(&batch, pace)?;
                    late_deleted = true;
                    self.switch_group_inner(target_group)?;
                    // The keys typed after the word and the user's keys held meanwhile are keys of the layout taken back:
                    // they wait for the window's text service as the letters of a new layout do.
                    self.clock.sleep(WINDOWS_LAYOUT_SETTLE_SECONDS);
                }
                // A partial send is not an all-or-nothing failure; retrying this whole batch could duplicate an already
                // delivered prefix.
                late_typed = true;
                self.type_keys(&late_inputs, pace)
            })();
            if let Err(error) = typed {
                failure = Some(error);
            }
            let restore: &[Vec<NativeInput>] = if late_deleted && !late_typed { &late_inputs } else { &[] };
            match self.type_keys(restore, pace).and_then(|()| self.release_input_inner()) {
                Ok(count) => count,
                Err(error) => {
                    // The primary failure explains more than a failed restore.
                    failure.get_or_insert(error);
                    0
                }
            }
        };
        match failure {
            Some(error) => Err(error),
            None => Ok(held_count),
        }
    }

    /// The clipboard's text for `{clipboard}` (`InputBackend::read_clipboard_text`), asked until another program lets it go
    /// or `SELECTION_CLIPBOARD_TIMEOUT_SECONDS` pass. `clipboard_text` reads UTF-16 units, two to a character at most: one
    /// more than that says the text is longer than `limit`, and a text read whole is never one cut short.
    fn clipboard_text_for_expansion(&self, limit: usize) -> Result<String, WindowsBackendError> {
        let Some(clipboard) = self.api.selection_api() else {
            return Err(not_expanded("Буфер обмена здесь не читается"));
        };
        let units = limit * 2;
        let deadline = self.clock.monotonic() + SELECTION_CLIPBOARD_TIMEOUT_SECONDS;
        let Some((text, _)) = self.clipboard_call(|| Ok(clipboard.clipboard_text(units + 1)), deadline)? else {
            return Err(not_expanded("Буфер обмена занят другой программой"));
        };
        if text.encode_utf16().count() > units || pystr::len(&text) > limit {
            return Err(not_expanded(format!("В буфере обмена больше {limit} символов")));
        }
        Ok(text)
    }

    /// Put the text of an abbreviation in place of its keys (`InputBackend::inject_text_expansion`); how many keys held
    /// meanwhile were typed again.
    ///
    /// A line the window's layout has every character of goes as those characters (`KEYEVENTF_UNICODE`), as a selection
    /// hotkey's result does. Lines, the clipboard's text and a character no key of the layout types are pasted with
    /// Ctrl+V, and the clipboard is given back what it held: typed, a line feed is an Enter, which sends a message or a
    /// form. A console and a window that sends the keys on to another computer get typed characters only: Ctrl+V is no
    /// paste in every terminal, a line typed there runs as a command, and the other computer pastes its own clipboard. A
    /// text of several lines is refused there. A terminal with a window of its own (PuTTY, mintty: `shift_insert_terminal`)
    /// gets no lines either, and is pasted into with Shift+Insert, its paste: Ctrl+V goes to the program in it as a key.
    ///
    /// The Backspaces, the text, the boundary and the keys typed after it go in one `SendInput` call, which Windows keeps
    /// together: nothing is left between the abbreviation erased and the keys after it typed again. Only a window that
    /// sends the keys on gets them one to a call (`type_keys`), and a click or another place in front stops them there.
    /// A field that handles keys late (`SLOW_INPUT_FIELD_CLASSES`) gets no key at all: its own messages replace the
    /// abbreviation (`replace_in_slow_field`).
    fn inject_text_expansion(&self, expansion: &TextExpansion<'_>) -> Result<i32, WindowsBackendError> {
        let mut borrowed = None;
        let result = self.inject_text_expansion_inner(expansion, &mut borrowed);
        // In a `finally`, as for a correction: its failure takes the place of the outcome above.
        let released = self.release_input();
        if let Some(borrowed) = borrowed {
            self.give_back_clipboard(borrowed);
        }
        released?;
        result
    }

    fn inject_text_expansion_inner<'a>(
        &'a self,
        expansion: &TextExpansion<'_>,
        borrowed: &mut Option<BorrowedClipboard<'a>>,
    ) -> Result<i32, WindowsBackendError> {
        let TextExpansion { erase, typed, text, boundary, late, paste } = *expansion;
        let clipboard = self.api.selection_api();
        if let Some(field_api) = clipboard.filter(|field_api| SLOW_INPUT_FIELD_CLASSES.contains(&field_api.window_class(self.input_place()).as_str())) {
            return self.replace_in_slow_field(field_api, typed, text, boundary.into_iter().chain(late));
        }
        // A key that came with no scan code cannot be typed again (`inject_correction_inner`).
        if boundary.into_iter().chain(late).any(|stroke| stroke.keycode == 0) {
            return Err(not_expanded("У клавиши нет скан-кода, набрать её заново нельзя"));
        }
        let class = clipboard.map_or_else(String::new, |clipboard| clipboard.window_class(self.api.foreground_window()));
        let console = CONSOLE_WINDOW_CLASSES.contains(&class.as_str());
        // A terminal with a window of its own pastes with Shift+Insert: Ctrl+V goes to the program in it as a key.
        let terminal = shift_insert_terminal(&class);
        let remote = remote_input_application(&self.api.active_application());
        let lines = text.contains('\n');
        if lines && (console || terminal) {
            return Err(not_expanded("В окне терминала текст из нескольких строк не вставляется: строки выполнились бы как команды"));
        }
        if lines && remote {
            return Err(not_expanded("В окне удалённого управления текст из нескольких строк не вставляется"));
        }
        let layout = self.api.foreground_layout();
        let pasted = !console
            && !remote
            && (lines || paste || text.chars().any(|character| self.api.key_for_character(character, layout).is_none()));
        let pace = if pasted { None } else { self.typing_pace() };
        let erased = erase + usize::from(boundary.is_some()) + late.len();
        let mut keys: Vec<Vec<NativeInput>> = (0..erased).map(|_| vec![NativeInput::key(true, VK_BACK), NativeInput::key(false, VK_BACK)]).collect();
        if pasted {
            let Some(clipboard) = clipboard else {
                return Err(not_expanded("Буфер обмена недоступен"));
            };
            // Put on the clipboard before anything is erased: a clipboard another program holds leaves the text as typed.
            let deadline = self.clock.monotonic() + SELECTION_CLIPBOARD_TIMEOUT_SECONDS;
            let Some((saved, before)) = self.clipboard_call(|| Ok(clipboard.read_clipboard(CLIPBOARD_SNAPSHOT_MAX_BYTES)), deadline)? else {
                return Err(not_expanded("Буфер обмена занят другой программой"));
            };
            if !saved.complete {
                return Err(not_expanded("Буфер обмена не вернуть таким, как он есть, поэтому текст не вставлен"));
            }
            let ours = ClipboardContents { formats: vec![(CF_UNICODETEXT, unicode_text_bytes(&text.replace('\n', "\r\n")))], complete: true };
            let Some(ClipboardWrite::Written(version)) = self.clipboard_call(
                || clipboard.write_clipboard(&ours, before, Some(&saved)), deadline,
            )? else {
                return Err(not_expanded("Буфер обмена занят другой программой"));
            };
            *borrowed = Some(BorrowedClipboard { clipboard, saved, version, pasted: false });
            // A Shift the user still holds (the boundary was `!`) is let go around the shortcut: Ctrl+Shift+V is another
            // command in many programs.
            let held = self.held_shift();
            let mut shortcut = Vec::with_capacity(6);
            shortcut.extend(held.map(|scan_code| NativeInput::scan(false, scan_code)));
            shortcut.extend(if terminal {
                // Insert is an extended key: without the flag it is the keypad's 0.
                [
                    NativeInput::key(true, VK_SHIFT),
                    NativeInput::extended_key(true, VK_INSERT),
                    NativeInput::extended_key(false, VK_INSERT),
                    NativeInput::key(false, VK_SHIFT),
                ]
            } else {
                [NativeInput::key(true, VK_CONTROL), NativeInput::key(true, VK_V), NativeInput::key(false, VK_V), NativeInput::key(false, VK_CONTROL)]
            });
            shortcut.extend(held.map(|scan_code| NativeInput::scan(true, scan_code)));
            keys.push(shortcut);
        } else {
            keys.extend(unicode_inputs(text));
        }
        keys.extend(self.strokes_inputs(boundary.into_iter(), true, None));
        keys.extend(self.strokes_inputs(late.iter(), false, None));
        if pace.is_some() && keys.len() > TEXT_EXPANSION_REMOTE_MAX_KEYS {
            return Err(not_expanded("Текст сокращения слишком длинный для окна удалённого управления"));
        }
        self.typed_key_by_key.store(pace.is_some(), Ordering::Relaxed);
        let _inject_inner = lock(&self.inject_lock);
        // As for a correction: under Ctrl the Backspaces delete whole words, and the keys belong to the place they were
        // typed in.
        if !self.shortcut_keys_are_up() {
            return Err(not_expanded("Нажат Ctrl, Alt или Win"));
        }
        if self.typing_place_left() {
            return Err(not_expanded("Место ввода изменилось до вставки"));
        }
        if let Some(borrowed) = borrowed.as_mut() {
            // Copied by another program since: Ctrl+V would put that in.
            if borrowed.clipboard.clipboard_version().sequence != borrowed.version.sequence {
                return Err(not_expanded(CLIPBOARD_CHANGED_MESSAGE));
            }
            borrowed.pasted = true;
        }
        self.type_keys(&keys, pace)?;
        self.release_input_inner()
    }

    /// The text of an abbreviation put into a field that handles keys late (`SLOW_INPUT_FIELD_CLASSES`) by the field's
    /// own messages, with no key sent and the clipboard left alone. Notepad of Windows 11 with its spell check on, right
    /// after the user's typing, handles the keys sent to it late, reads Ctrl and a character's text when it does, and
    /// loses some: the Backspaces and Ctrl+V in one call came out as `xx v ` in 5 of 5 tries, the text typed as
    /// characters as its last one repeated (`ррррррррррр`), Ctrl+V in a call of its own 250 ms after the Backspaces came
    /// out wrong in 2 of 15, a space typed as a key after the text was lost in 4 of 18, and once every Backspace of an
    /// abbreviation was lost (a virtual machine, 04.12.2026).
    ///
    /// The field is read (`WM_GETTEXT`, `EM_GETSEL`) until the abbreviation and the keys typed after it, `keys_after`,
    /// stand right before the caret with nothing selected: it may not have handled the user's last keys yet. Then they
    /// are selected (`EM_SETSEL`) and replaced by the text and the characters of `keys_after` in one message
    /// (`EM_REPLACESEL`). Each step answered in the same virtual machine, sent from another process, the text of two lines
    /// with its line break whether it went as CR-LF, LF or CR. A field that does not show them in time, or a key after
    /// the abbreviation that types no character, leaves the abbreviation as typed. So does, at once and with no reading, a
    /// document longer than `SLOW_FIELD_MAX_TEXT_UNITS` or a field that does not say how long its text is.
    fn replace_in_slow_field<'a>(
        &self,
        field_api: &dyn WindowsSelectionAPI,
        typed: &str,
        text: &str,
        keys_after: impl Iterator<Item = &'a KeyEvent>,
    ) -> Result<i32, WindowsBackendError> {
        let Some(typed_after) = keys_after
            .map(|stroke| Some(stroke.character_for(stroke.group)).filter(|character| !character.is_empty()))
            .collect::<Option<String>>()
        else {
            return Err(not_expanded("Поле берёт клавиши с опозданием, а у клавиши после сокращения нет символа"));
        };
        let shown = format!("{typed}{typed_after}");
        let count = shown.encode_utf16().count();
        let field = self.input_place();
        // Asked once, before anything is waited for: a document too long to read is refused at once.
        match field_api.field_text_length(field) {
            None => return Err(not_expanded("Поле не ответило, сколько в нём текста")),
            Some(length) if length > SLOW_FIELD_MAX_TEXT_UNITS => {
                return Err(not_expanded(format!("В документе больше {SLOW_FIELD_MAX_TEXT_UNITS} знаков: здесь сокращение не раскрывается")));
            }
            Some(_) => {}
        }
        self.typed_key_by_key.store(false, Ordering::Relaxed);
        let _inject_inner = lock(&self.inject_lock);
        let deadline = self.clock.monotonic() + SLOW_FIELD_WAIT_SECONDS + count.to::<f64>() * SLOW_FIELD_WAIT_PER_KEY_SECONDS;
        let caret = loop {
            if self.typing_place_left() {
                return Err(not_expanded("Место ввода изменилось до вставки"));
            }
            if let Some(caret) = field_api.field_text(field).and_then(|shows| caret_after(&shows, &shown)) {
                break caret;
            }
            if self.clock.monotonic() >= deadline {
                return Err(not_expanded("Поле не показало сокращение перед курсором"));
            }
            self.clock.sleep(SLOW_FIELD_POLL_SECONDS);
        };
        // A field that answers late may still select them: the abbreviation is no longer sure to stand as typed.
        if !field_api.send_field_message(field, &FieldMessage::Select(caret.saturating_sub(count), caret)) {
            return Err(failed("Поле не выделило сокращение"));
        }
        if !field_api.send_field_message(field, &FieldMessage::Replace(format!("{}{typed_after}", text.replace('\n', "\r\n")))) {
            return Err(failed("Поле не приняло текст сокращения"));
        }
        self.release_input_inner()
    }

    /// Give the clipboard back what it held before the text of an abbreviation, once the window had the time to paste it,
    /// and only while it still holds that text: anything copied meanwhile is the user's. The text was put in all the same,
    /// so a clipboard that could not be given back is no failure of it: the log says so.
    fn give_back_clipboard(&self, borrowed: BorrowedClipboard<'_>) {
        if borrowed.pasted {
            self.clock.sleep(TEXT_EXPANSION_PASTE_SETTLE_SECONDS);
        }
        match self.put_back_clipboard(borrowed.clipboard, &borrowed.saved, borrowed.version) {
            Ok(true) => {}
            Ok(false) => log::error(LOGGER, "Буфер обмена не удалось вернуть: в нём остался текст сокращения"),
            Err(error) => log::error(LOGGER, &error.to_string()),
        }
    }

    /// `literal` as keys of `group`'s layout that type the same characters, or None where they must be typed in their own
    /// layout. A key whose character `group`'s layout gives it already stays as it is (a digit, the space); another one is
    /// looked for in that layout (`key_in_layout`). Only while the window has the pair's own layout for `group`: a variant
    /// of the same language (another English layout, the Russian typewriter one) takes `group` as well
    /// (`group_for_layout`), and its keys are not the pair's.
    fn literal_keys(&self, literal: &[&KeyEvent], group: i32) -> Result<Option<Vec<KeyEvent>>, WindowsBackendError> {
        let layout = self.layout_of_group(group)?;
        let mut keys = Vec::with_capacity(literal.len());
        for &stroke in literal {
            if stroke.character_for(group) == stroke.character {
                keys.push(stroke.clone());
                continue;
            }
            if self.api.foreground_layout() != layout {
                return Ok(None);
            }
            let Some(key) = self.key_in_layout(stroke, group, layout) else {
                return Ok(None);
            };
            keys.push(key);
        }
        Ok(Some(keys))
    }

    /// A press of the key of `layout` (`group`'s) that types the character of `stroke`, or None. The layout names the key
    /// (`key_for_character`); it is taken only when nothing or Shift alone selects it, Ctrl and Alt making a shortcut of
    /// it, and when `layout`, asked with that Shift and the Caps Lock of now, types that very character with it: a dead
    /// key, which types nothing at once, and a key Caps Lock moves to another character are refused so.
    fn key_in_layout(&self, stroke: &KeyEvent, group: i32, layout: i64) -> Option<KeyEvent> {
        let mut characters = stroke.character.chars();
        let (Some(character), None) = (characters.next(), characters.next()) else {
            return None;
        };
        let lock = if self.caps_lock.load(Ordering::Relaxed) { LOCK_MASK } else { 0 };
        let (_, scan_code, state) = self.typing_key(character, layout, lock)?;
        Some(KeyEvent {
            keycode: scan_code,
            key_name: String::new(),
            characters: vec![stroke.character.clone(); LAYOUT_GROUP_COUNT.to::<usize>()],
            group,
            state,
            ..stroke.clone()
        })
    }

    /// The key of `layout` that types `character` alone or with Shift alone while Caps Lock is as `lock` says: its virtual
    /// key, its scan code and the state it is typed in (`key_in_layout`).
    fn typing_key(&self, character: char, layout: i64, lock: u32) -> Option<(u32, u32, u32)> {
        let (virtual_key, scan_code, shift_state) = self.api.key_for_character(character, layout)?;
        let shift = match shift_state {
            VK_KEY_SCAN_UNSHIFTED => 0,
            VK_KEY_SCAN_SHIFT => SHIFT_MASK,
            _ => return None,
        };
        let state = shift | lock;
        (self.translated(virtual_key, scan_code, state, layout) == character.to_string()).then_some((virtual_key, scan_code, state))
    }

    /// The key of the pair's layout for `group` that types `letter`, as the hook would tell of its press
    /// (`InputBackend::letter_key`). A window whose layout is of the group already keeps it through a correction, and that
    /// may be another one of the language (`group_for_layout`): the key has to type the letter there too. `ё` of the
    /// Russian typewriter layout is on another key.
    fn letter_key(&self, group: i32, letter: char) -> Option<KeyEvent> {
        let (english, russian) = self.layouts().ok()?;
        let (virtual_key, scan_code, state) = self.typing_key(letter, self.layout_of_group(group).ok()?, 0)?;
        let typed = |layout: i64| self.translated(virtual_key, scan_code, state, layout);
        let (front, character) = (self.api.foreground_layout(), letter.to_string());
        if self.group_for_layout(front).is_ok_and(|shown| shown == group) && typed(front) != character {
            return None;
        }
        Some(KeyEvent {
            pressed: true,
            keycode: scan_code,
            key_name: key_name(virtual_key),
            character,
            characters: vec![typed(english), typed(russian)],
            group,
            state,
            ..KeyEvent::default()
        })
    }

    /// The keys of `strokes`, each the events of one stroke (`stroke_inputs`).
    fn strokes_inputs<'a>(
        &self,
        strokes: impl Iterator<Item = &'a KeyEvent>,
        synthetic: bool,
        group: Option<i32>,
    ) -> Vec<Vec<NativeInput>> {
        let held = self.held_shift();
        strokes.map(|stroke| self.stroke_inputs(stroke, synthetic, group, held)).collect()
    }

    /// The pause after each key typed now, in seconds, or None to type in one burst. The window in front sends the keys
    /// typed into it on to another computer (`REMOTE_INPUT_APPLICATIONS`) and `applications.remote_key_interval_ms` is not
    /// 0: typed in one call, a correction reached a Linux desktop controlled through TeamViewer with letters lost and a later
    /// one repeated. A value of the setting past its range is taken as its nearest end, one that is no number as the default.
    fn typing_pace(&self) -> Option<f64> {
        let interval_ms = self
            .settings
            .get()
            .and_then(|settings| settings.read(APPLICATIONS_REMOTE_KEY_INTERVAL_MS))
            .unwrap_or(DEFAULT_REMOTE_KEY_INTERVAL_MS)
            .clamp(0, REMOTE_KEY_INTERVAL_MAX_MS);
        if interval_ms == 0 || !remote_input_application(&self.api.active_application()) {
            return None;
        }
        Some(interval_ms.to::<f64>() / MILLISECONDS_PER_SECOND)
    }

    /// Types `keys`, each the events of one key: all in one `SendInput` call, or with `pace` one key to a call and that pause
    /// after each. Between two calls the hook keeps the user's keys back (`hold_input`), which a click is not: a press of
    /// the pointer or another place in front since the hold began stops the typing before the next key, which would land
    /// where the click put the caret.
    fn type_keys(&self, keys: &[Vec<NativeInput>], pace: Option<f64>) -> Result<(), WindowsBackendError> {
        let Some(pause) = pace else {
            return self.send_exact(&keys.concat());
        };
        // The result is selected back with Shift in a call of its own and the arrows after it (`replace_selection`): stopped
        // among them, the other computer was left with Shift down, and the user's next arrow or click selected.
        // The books of the hook hold a Shift of KeySwitch's own as well: whose it is, is asked before it goes down.
        let user_holds_shift = self.held_shift().is_some();
        let mut shift_down = false;
        for key in keys {
            let typed = if self.typing_place_left() {
                Err(failed("Место ввода изменилось во время замены; набрана только её часть"))
            } else {
                self.send_exact(key)
            };
            if typed.is_err() && shift_down && !user_holds_shift {
                self.api.send_inputs(&[NativeInput::key(false, VK_SHIFT)])?;
            }
            typed?;
            // Every key goes down and up in one call, but for that Shift.
            if let [shift] = key.as_slice() {
                shift_down = shift.pressed;
            }
            self.clock.sleep(pause);
        }
        Ok(())
    }

    /// The keys of `strokes` down by the hook's books, each once, by scan code: keys whose key-down went to the window and
    /// whose key-up has not, held back meanwhile or still under the user's finger. Each is marked as let go by KeySwitch
    /// (`lifted_scan_codes`): the correction is about to send its key-up.
    fn lift_keys_down_among<'a>(&self, strokes: impl Iterator<Item = &'a KeyEvent>) -> KeySet {
        let mut hook = lock(&self.hook);
        let mut down = KeySet::default();
        for stroke in strokes {
            if hook.pressed_scan_codes.contains(stroke.keycode) {
                down.insert(stroke.keycode);
                hook.lifted_scan_codes.insert(stroke.keycode);
            }
        }
        down
    }

    /// The Shift the user holds now by the hook's books, as the scan code of its key. The key-up of a Shift let go while a
    /// correction is typed is held back with the other keys, so the books still show it down until it is typed again.
    fn held_shift(&self) -> Option<u32> {
        let hook = lock(&self.hook);
        if hook.pressed.contains(VK_RSHIFT) {
            Some(SCAN_CODE_RIGHT_SHIFT)
        } else if hook.pressed.contains(VK_LSHIFT) || hook.pressed.contains(VK_SHIFT) {
            Some(SCAN_CODE_LEFT_SHIFT)
        } else {
            None
        }
    }

    /// Whether `stroke` types its character in `rendered_group` with Shift down: as it was typed, a letter turned the other
    /// way where Caps Lock is not as it was then.
    fn shifted_for(&self, stroke: &KeyEvent, rendered_group: i32) -> bool {
        let mut shifted = stroke.shift();
        if pystr::isalpha(stroke.character_for(rendered_group)) {
            shifted ^= stroke.caps_lock() != self.caps_lock.load(Ordering::Relaxed);
        }
        shifted
    }

    /// The place of typing is a field whose text service handles the keys sent to it late (`SLOW_INPUT_FIELD_CLASSES`).
    fn slow_input_field(&self) -> bool {
        self.api
            .selection_api()
            .is_some_and(|clipboard| SLOW_INPUT_FIELD_CLASSES.contains(&clipboard.window_class(self.input_place()).as_str()))
    }

    /// In a field that handles keys late (`slow_input_field`), one key of a correction whose character depends on Shift is
    /// typed as that character (`KEYEVENTF_UNICODE`) in its place among the keys, `typed` holding the keys of `parts` in
    /// their order (each a part's strokes and the group they are typed in, None for each stroke's own). Notepad of
    /// Windows 11 with its spell check on, right after the user's typing, handles such a burst tens of milliseconds late,
    /// and reads Shift and a character's text when it does: `rfr,` came out as `как.` in 10 of 10 tries, KeySwitch's
    /// Shift up again by then, and a Shift held 60 ms turned the letters before it into capitals (`КАК,`). One character
    /// among keys came out right every time (`как,`, `Фыва`); two in one burst came out both as the second (`ЖыЖв` for
    /// `ФыЖв`), the `привет llllo` of 0.76.0 (a virtual machine, 29.11.2026). So only one, and a sign before a letter: a
    /// wrong sign is another character, a capital typed small is the word still. A key the user typed again stays a key,
    /// which the engine reads as typing.
    fn one_as_character(&self, parts: [(&[KeyEvent], Option<i32>); 3], typed: &mut [Vec<Vec<NativeInput>>; 3]) {
        let held = self.held_shift();
        let mut chosen: Option<(usize, usize, Vec<NativeInput>, bool)> = None;
        for (part, (strokes, group)) in parts.into_iter().enumerate() {
            for (index, stroke) in strokes.iter().enumerate() {
                let rendered_group = group.unwrap_or(stroke.group);
                if held.is_none() && !self.shifted_for(stroke, rendered_group) {
                    continue;
                }
                let character = stroke.character_for(rendered_group);
                let Some(inputs) = character_inputs(character) else {
                    continue;
                };
                let sign = !pystr::isalpha(character);
                match chosen {
                    Some((_, _, _, true)) => {}
                    Some(_) if !sign => {}
                    _ => chosen = Some((part, index, inputs, sign)),
                }
            }
        }
        if let Some((part, index, inputs, _)) = chosen {
            typed[part][index] = inputs;
        }
    }

    /// The keys of one stroke. A capital typed while the user still holds Shift takes that Shift; a Shift of KeySwitch's own
    /// pressed and let go around it reached the window as extra Shift presses and let the held one go for it, and through a
    /// remote session (TeamViewer) the editor on the other computer opened its command palette in the middle of the word.
    /// A small letter typed under the held Shift has that very key let go for it and pressed again after it.
    fn stroke_inputs(&self, stroke: &KeyEvent, synthetic: bool, group: Option<i32>, held: Option<u32>) -> Vec<NativeInput> {
        let marks = |input: NativeInput| NativeInput { synthetic, replayed: !synthetic, ..input };
        let mut result = Vec::with_capacity(4);
        let shifted = self.shifted_for(stroke, group.unwrap_or(stroke.group));
        // Around the key: the Shift pressed before it, and its state after it.
        let around = match (shifted, held) {
            (true, None) => Some((true, SCAN_CODE_LEFT_SHIFT)),
            (false, Some(scan_code)) => Some((false, scan_code)),
            _ => None,
        };
        if let Some((pressed, scan_code)) = around {
            result.push(marks(NativeInput::scan(pressed, scan_code)));
        }
        // The slash of the numeric keypad is typed again as that key: by the scan code alone it is the main slash key,
        // which types a full stop in the Russian layout, while the engine knows this key for a slash in both layouts.
        // Sent with the extended flag, the code arrives as the keypad's key (probe of `KEYS_TYPED_BY_VIRTUAL_KEY`).
        let extended = stroke.key_name == KEYPAD_SLASH_KEY_NAME;
        result.push(marks(NativeInput { extended, ..NativeInput::scan(true, stroke.keycode) }));
        result.push(marks(NativeInput { extended, ..NativeInput::scan(false, stroke.keycode) }));
        if let Some((pressed, scan_code)) = around {
            result.push(marks(NativeInput::scan(!pressed, scan_code)));
        }
        result
    }

    fn send_exact(&self, inputs: &[NativeInput]) -> Result<(), WindowsBackendError> {
        if inputs.is_empty() {
            return Ok(());
        }
        let sent = self.api.send_inputs(inputs)?;
        if sent != inputs.len() {
            return Err(failed(format!(
                "SendInput отправил {sent} из {} событий; результат текста неизвестен; возможно, целевое приложение запущено с правами администратора",
                inputs.len()
            )));
        }
        // The window has these keys in its queue now, not in its text yet (`typed_until`). Keys sent one batch after
        // another are read one after another: the allowance of each begins where the one before ends.
        let now = self.clock.monotonic();
        let pending = f64::from_bits(self.typed_until.load(Ordering::Relaxed)).max(now);
        let allowance = inputs.len().to::<f64>() * WINDOWS_TYPED_EVENT_SETTLE_SECONDS;
        self.typed_until.store((pending + allowance).min(now + WINDOWS_TYPED_SETTLE_MAX_SECONDS).to_bits(), Ordering::Relaxed);
        Ok(())
    }

    /// The selected text: through UI Automation where the field offers it, by the messages of Scintilla in its editor
    /// (`scintilla_selection`), through the clipboard where neither tells.
    ///
    /// A console keeps out of both: typing there goes to the command line rather than over the selection.
    fn read_selection(&self, _application: &str, window: i64) -> Result<SelectedText, SelectionError> {
        let foreground = self.api.foreground_window();
        let clipboard = self.api.selection_api();
        if let Some(clipboard) = clipboard
            && CONSOLE_WINDOW_CLASSES.contains(&clipboard.window_class(foreground).as_str())
        {
            return Err(refused(RefusalReason::Terminal));
        }
        let field = if window != 0 { window } else { foreground };
        let clipboard = {
            let mut slot = lock(&self.selection_reader);
            let reader = self.uia_reader(&mut slot);
            if let Some(reported) = Self::uia_selection(reader, field)? {
                return Ok(reported.selected);
            }
            let Some(clipboard) = clipboard else {
                return Err(refused(RefusalReason::Unsupported));
            };
            if let Some(reported) = self.scintilla_selection(clipboard)? {
                return Ok(reported.selected);
            }
            // Copying a selection that is not in a field would type the result into whatever has the keys: a web page
            // takes letters for its own shortcuts. A text caret, or an edit field UI Automation names, says it is a field.
            let mut field_found = clipboard.text_caret(foreground) || Self::uia_editable(reader, field);
            if !field_found && clipboard.window_class(foreground) == CHROMIUM_WINDOW_CLASS {
                let deadline = self.clock.monotonic() + SELECTION_ACCESSIBILITY_WAIT_SECONDS;
                while !field_found && self.clock.monotonic() < deadline {
                    self.clock.sleep(SELECTION_ACCESSIBILITY_POLL_SECONDS);
                    if let Some(reported) = Self::uia_selection(reader, field)? {
                        return Ok(reported.selected);
                    }
                    field_found = Self::uia_editable(reader, field);
                }
            }
            if !field_found {
                return Err(refused(RefusalReason::NoCaret));
            }
            clipboard
        };
        self.copied_selection(clipboard, foreground)
    }

    /// The selected text as UI Automation or the editor of Scintilla itself (`scintilla_selection`) reports it, and nothing
    /// more (`InputBackend::read_reported_selection`): no copy, and no wait for a Chromium window to build its accessibility
    /// tree. A console keeps out, as it does of `read_selection`; a field neither of them reads is `Unsupported`.
    fn reported_selection(&self, window: i64) -> Result<ReportedSelection, SelectionError> {
        let foreground = self.api.foreground_window();
        let api = self.api.selection_api();
        if api.is_some_and(|api| CONSOLE_WINDOW_CLASSES.contains(&api.window_class(foreground).as_str())) {
            return Err(refused(RefusalReason::Terminal));
        }
        let field = if window != 0 { window } else { foreground };
        let by_uia = {
            let mut slot = lock(&self.selection_reader);
            Self::uia_selection(self.uia_reader(&mut slot), field)?
        };
        let reported = match (by_uia, api) {
            (None, Some(api)) => self.scintilla_selection(api)?,
            (by_uia, _) => by_uia,
        };
        reported.ok_or_else(|| refused(RefusalReason::Unsupported))
    }

    /// The text selected in the Scintilla editor that has the keys, by its own messages (`SCINTILLA_WINDOW_CLASS`), None
    /// where another field has them or the editor does not answer.
    ///
    /// UI Automation knows nothing of its text, so Pause with a word selected in Notepad++ switched the layout and left the
    /// word as it was. A copy tells no more: with nothing selected Notepad++ copies the line of the caret, and a press meant
    /// to switch the layout was refused for a selection of several lines. The text is asked byte by byte, for the messages
    /// that give more of it at once want an address in the editor's own process; the engine holds the user's keys meanwhile.
    /// The line break at its end is no part of the text: `replace_selection` leaves it where it is (`leave_line_break_out`).
    fn scintilla_selection(&self, api: &dyn WindowsSelectionAPI) -> Result<Option<ReportedSelection>, SelectionRefused> {
        let field = self.input_place();
        if api.window_class(field) != SCINTILLA_WINDOW_CLASS {
            return Ok(None);
        }
        let ask = |message| api.field_number(field, message, 0, 0);
        let (Some(empty), Some(ranges), Some(read_only), Some(start), Some(end), Some(length), Some(code_page)) = (
            ask(SCI_GETSELECTIONEMPTY), ask(SCI_GETSELECTIONS), ask(SCI_GETREADONLY), ask(SCI_GETSELECTIONSTART), ask(SCI_GETSELECTIONEND),
            ask(SCI_GETLENGTH), ask(SCI_GETCODEPAGE),
        ) else {
            return Ok(None);
        };
        if empty != 0 {
            return Err(SelectionRefused::new(RefusalReason::NoSelection));
        }
        if ranges > 1 {
            return Err(SelectionRefused::new(RefusalReason::MultipleSelection));
        }
        if read_only != 0 {
            return Err(SelectionRefused::new(RefusalReason::ReadOnly));
        }
        let read = start..end.min(start.saturating_add(SCINTILLA_SELECTION_MAX_BYTES));
        Ok(scintilla_bytes(api, field, read).map(|mut bytes| {
            bytes.truncate(bytes.len() - line_break_at_end(&bytes));
            ReportedSelection {
                selected: SelectedText { text: api.text_of_bytes(&bytes, code_page.low::<u32>()), source: SOURCE_SCINTILLA.to_owned() },
                whole_field: start == 0 && end == length,
            }
        }))
    }

    fn uia_reader<'a>(&self, slot: &'a mut Option<Box<dyn SelectionReader>>) -> Option<&'a dyn SelectionReader> {
        if slot.is_none() {
            if let Ok(reader) = (self.selection_reader_factory)() { *slot = Some(reader) } else {
                // Without UI Automation (a refused COM call) the clipboard is the way left.
                log::info(LOGGER, "UI Automation недоступна для чтения выделения, выделение копируется");
                return None;
            }
        }
        slot.as_deref()
    }

    fn uia_selection(reader: Option<&dyn SelectionReader>, window: i64) -> Result<Option<ReportedSelection>, SelectionRefused> {
        let Some(reader) = reader else {
            return Ok(None);
        };
        match reader.read_selection(window) {
            Ok(selected) => Ok(selected),
            Err(SelectionError::Refused(refusal)) => Err(refusal),
            // A provider that fails tells no more than one that is missing.
            Err(SelectionError::Failed(_)) => Ok(None),
        }
    }

    fn uia_editable(reader: Option<&dyn SelectionReader>, window: i64) -> bool {
        reader.is_some_and(|reader| reader.focused_editable(window).unwrap_or(false))
    }

    /// Ask the clipboard until it answers or `deadline` passes: another program may hold it open for a moment.
    fn clipboard_call<T>(
        &self,
        mut call: impl FnMut() -> Result<Option<T>, WindowsBackendError>,
        deadline: f64,
    ) -> Result<Option<T>, WindowsBackendError> {
        loop {
            let answer = call()?;
            if answer.is_some() || self.clock.monotonic() >= deadline {
                return Ok(answer);
            }
            self.clock.sleep(SELECTION_CLIPBOARD_POLL_SECONDS);
        }
    }

    /// Give the clipboard back in place of `over`: asks until `write_clipboard` answers or a fresh deadline passes; whether it
    /// did. What the user copied meanwhile stays, and there is nothing to give back then.
    fn put_back_clipboard(
        &self,
        clipboard: &dyn WindowsSelectionAPI,
        saved: &ClipboardContents,
        over: ClipboardVersion,
    ) -> Result<bool, WindowsBackendError> {
        let deadline = self.clock.monotonic() + SELECTION_CLIPBOARD_TIMEOUT_SECONDS;
        let answer = self.clipboard_call(|| clipboard.write_clipboard(saved, over, None), deadline)?;
        Ok(answer.is_some())
    }

    /// The clipboard as it is, for a hotkey to put back: refused when it is busy or cannot be kept.
    fn borrow_clipboard(
        &self,
        clipboard: &dyn WindowsSelectionAPI,
        deadline: f64,
    ) -> Result<(ClipboardContents, ClipboardVersion), SelectionError> {
        let saved = self.clipboard_call(|| Ok(clipboard.read_clipboard(CLIPBOARD_SNAPSHOT_MAX_BYTES)), deadline)?;
        let Some((saved, version)) = saved else {
            return Err(refused(RefusalReason::ClipboardBusy));
        };
        if !saved.complete {
            return Err(refused(RefusalReason::ClipboardUnrestorable));
        }
        Ok((saved, version))
    }

    /// Copy the selection with Ctrl+Insert and give the clipboard back what it held.
    ///
    /// Ctrl+Insert is the copy of Windows besides Ctrl+C ("Ctrl+C (or Ctrl+Insert): Copy the selected item", Keyboard
    /// shortcuts in Windows, Microsoft Support), and unlike Ctrl+C it is no interrupt: in a terminal program the console
    /// classes do not catch (mintty, `PuTTY`, a remote session) Ctrl+C with nothing selected stops the running program. The
    /// user's clipboard is kept before the copy, and the copy is waited for by the clipboard's sequence number: no change
    /// in time means nothing was selected (or the program does not copy with Ctrl+Insert), and the clipboard is then
    /// untouched. A clipboard that cannot be put back as it was is not borrowed at all. One that could not be put back
    /// after the copy is an error the status line reports, since the user's data is no longer on it.
    ///
    /// Another program may copy something at that very moment. What it put there is no selection, and the user's data to
    /// stay: only a copy of the window's own program is taken and put away. The program is that of the window or of the
    /// control with the keys, which differ in an application of the Microsoft Store; a program that names no window as the
    /// owner, and one that shows another computer, whose copies come by a helper of their own, are taken at their word.
    fn copied_selection(&self, clipboard: &dyn WindowsSelectionAPI, foreground: i64) -> Result<SelectedText, SelectionError> {
        let deadline = self.clock.monotonic() + SELECTION_CLIPBOARD_TIMEOUT_SECONDS;
        let programs = [foreground, self.input_place()].map(|window| self.api.window_process_id(window));
        let any_program = remote_input_application(&self.api.active_application());
        let (saved, read) = self.borrow_clipboard(clipboard, deadline)?;
        // The reading itself may have made the copy's formats, and closing the clipboard others of them: the number to wait
        // from is the one after both.
        let before = clipboard.clipboard_version();
        if !read.still(before) {
            return Err(refused(RefusalReason::ClipboardBusy));
        }
        // Insert is an extended key: without the flag it is the keypad's 0, which types a digit under Num Lock.
        self.send_exact(&[
            NativeInput::key(true, VK_CONTROL),
            NativeInput::extended_key(true, VK_INSERT),
            NativeInput::extended_key(false, VK_INSERT),
            NativeInput::key(false, VK_CONTROL),
        ])?;
        while clipboard.clipboard_version().sequence == before.sequence {
            if self.clock.monotonic() >= deadline {
                return Err(refused(RefusalReason::NoSelection));
            }
            self.clock.sleep(SELECTION_CLIPBOARD_POLL_SECONDS);
        }
        // Read once the copy is whole: the program holds the clipboard until then. A clipboard that stays busy is given back
        // as it is found then.
        let copied = self.clipboard_call(|| Ok(clipboard.clipboard_text(SELECTION_COMMAND_MAX_CHARACTERS + 1)), deadline)?;
        let version = copied.as_ref().map_or_else(|| clipboard.clipboard_version(), |(_, version)| *version);
        if version.owner != 0 && !any_program && !programs.contains(&self.api.window_process_id(version.owner)) {
            return Err(refused(RefusalReason::ClipboardBusy));
        }
        if !self.put_back_clipboard(clipboard, &saved, version)? {
            return Err(failed("Буфер обмена не удалось вернуть: в нём осталось скопированное выделение").into());
        }
        let Some((text, _)) = copied else {
            return Err(refused(RefusalReason::ClipboardBusy));
        };
        Ok(SelectedText { text, source: SOURCE_CLIPBOARD.to_owned() })
    }

    /// Type `replacement` over the selection as Unicode characters, then select it again where that is exact.
    ///
    /// Characters typed with `KEYEVENTF_UNICODE` need no layout, so every character the selection may hold is typed as it
    /// is; the layout moves to `final_group` afterwards. Shift+Left selects the result back, so that another press of a
    /// selection hotkey acts on it. A field that loses characters typed in a row (`SLOW_INPUT_FIELD_CLASSES`) gets the result
    /// pasted instead, where UI Automation can show it selected (`pasted_selection`).
    fn replace_selection(
        &self,
        selected: &SelectedText,
        replacement: &str,
        final_group: Option<i32>,
    ) -> Result<bool, SelectionError> {
        let clipboard = self.api.selection_api();
        let field = self.input_place();
        let mut typed = unicode_inputs(replacement);
        let steps = caret_steps(replacement);
        let mut reselect = Vec::new();
        if let Some(steps) = steps {
            reselect.push(vec![NativeInput::key(true, VK_SHIFT)]);
            for _ in 0..steps {
                reselect.push(vec![NativeInput::extended_key(true, VK_LEFT), NativeInput::extended_key(false, VK_LEFT)]);
            }
            reselect.push(vec![NativeInput::key(false, VK_SHIFT)]);
        }
        let _inject_inner = lock(&self.inject_lock);
        if let Some((hold_pointer_epoch, hold_window)) = self.holding_place()
            && self.input_place_changed(hold_pointer_epoch, hold_window)
        {
            return Err(refused(RefusalReason::FocusChanged));
        }
        if clipboard.is_some_and(|api| selected.source == SOURCE_SCINTILLA && leave_line_break_out(api, field).is_none()) {
            return Err(refused(RefusalReason::NotSettable));
        }
        let pasted_into = clipboard.filter(|clipboard| {
            steps.is_some()
                && selected.source == SOURCE_UIA
                && SLOW_INPUT_FIELD_CLASSES.contains(&clipboard.window_class(field).as_str())
        });
        let reselected = if let Some(clipboard) = pasted_into {
            self.pasted_selection(clipboard, field, replacement, &reselect.concat())?
        } else {
            // One SendInput call keeps the events together: the user's keys cannot land among them. A window that sends
            // the keys on to another computer gets one key to a call, as a correction does (`type_keys`).
            typed.extend(reselect);
            self.type_keys(&typed, self.typing_pace())?;
            steps.is_some()
        };
        if let Some(final_group) = final_group {
            self.switch_group_inner(final_group)?;
        }
        Ok(reselected)
    }

    /// Paste `replacement` with Ctrl+V and select it back, then give the clipboard back what it held.
    ///
    /// The field takes the text when it handles Ctrl+V, at a moment nobody announces: the user's clipboard comes back once
    /// UI Automation shows the result selected, or after `SELECTION_PASTE_CONFIRM_SECONDS`, and only while it still holds the
    /// replacement (anything copied meanwhile is the user's). The replacement and the restored data are both kept out of
    /// the clipboard history (`write_clipboard`). A clipboard that cannot be put back as it was is not borrowed at all, and
    /// one that could not be put back is an error the status line reports. Says whether the result was seen selected.
    fn pasted_selection(
        &self,
        clipboard: &dyn WindowsSelectionAPI,
        field: i64,
        replacement: &str,
        reselect: &[NativeInput],
    ) -> Result<bool, SelectionError> {
        let deadline = self.clock.monotonic() + SELECTION_CLIPBOARD_TIMEOUT_SECONDS;
        let (saved, before) = self.borrow_clipboard(clipboard, deadline)?;
        let ours = ClipboardContents { formats: vec![(CF_UNICODETEXT, unicode_text_bytes(replacement))], complete: true };
        let Some(ClipboardWrite::Written(version)) = self.clipboard_call(
            || clipboard.write_clipboard(&ours, before, Some(&saved)), deadline,
        )? else {
            return Err(refused(RefusalReason::ClipboardBusy));
        };
        let shown = (|| -> Result<bool, WindowsBackendError> {
            let mut batch = vec![
                NativeInput::key(true, VK_CONTROL),
                NativeInput::key(true, VK_V),
                NativeInput::key(false, VK_V),
                NativeInput::key(false, VK_CONTROL),
            ];
            batch.extend_from_slice(reselect);
            // Copied by another program since: Ctrl+V would put that in place of the selection.
            if clipboard.clipboard_version().sequence != version.sequence {
                return Err(failed(CLIPBOARD_CHANGED_MESSAGE));
            }
            self.send_exact(&batch)?;
            let mut slot = lock(&self.selection_reader);
            let reader = self.uia_reader(&mut slot);
            let confirm = self.clock.monotonic() + SELECTION_PASTE_CONFIRM_SECONDS;
            let mut shown = false;
            while !shown && self.clock.monotonic() < confirm {
                self.clock.sleep(SELECTION_CLIPBOARD_POLL_SECONDS);
                let result = Self::uia_selection(reader, field).unwrap_or(None);
                shown = result.is_some_and(|result| result.selected.text == replacement);
            }
            Ok(shown)
        })();
        // In the Python this runs in a `finally`: a failure here takes the place of one above.
        let restored = self.put_back_clipboard(clipboard, &saved, version)?;
        let shown = shown?;
        if !restored {
            return Err(failed("Буфер обмена не удалось вернуть: в нём остался вставленный текст").into());
        }
        Ok(shown)
    }

    /// The pair's own layout for `group`.
    fn layout_of_group(&self, group: i32) -> Result<i64, WindowsBackendError> {
        let (english, russian) = self.layouts()?;
        match group {
            0 => Ok(english),
            1 => Ok(russian),
            _ => Err(failed("tuple index out of range")),
        }
    }

    /// Switch the window's layout to `group` and wait for it to say so; whether the layout changed.
    fn switch_group_inner(&self, group: i32) -> Result<bool, WindowsBackendError> {
        let layout = self.layout_of_group(group)?;
        if self.group_for_layout(self.api.foreground_layout())? == group {
            return Ok(false);
        }
        // Keys this program has just typed are read by the window after a request posted now: the layout would change
        // under them. A third Pause pressed right after a conversion switched the layout 12 ms after the word was typed
        // again, and `ghbdtn` came out as `ghивет` (Windows 10, a candidate of 0.72.0, 12.11.2026).
        let typed_until = f64::from_bits(self.typed_until.load(Ordering::Relaxed));
        if typed_until > 0.0 {
            let unread = typed_until - self.clock.monotonic();
            if unread > 0.0 {
                self.clock.sleep(unread);
            }
        }
        let window = self.api.foreground_window();
        if !self.api.request_layout(layout) {
            return Err(failed("Окно отклонило запрос смены раскладки"));
        }
        let asked = self.clock.monotonic();
        let deadline = asked + WINDOWS_LAYOUT_SWITCH_TIMEOUT_SECONDS;
        let mut window_asked = false;
        loop {
            let now = self.clock.monotonic();
            if now >= deadline {
                break;
            }
            if self.group_for_layout(self.api.foreground_layout())? == group {
                return Ok(true);
            }
            // A control that drops the request leaves it to its window, which may take it.
            if !window_asked && now - asked >= LAYOUT_SWITCH_WINDOW_FALLBACK_SECONDS {
                window_asked = true;
                if self.api.request_window_layout(layout, window) {
                    log::info(LOGGER, &format!("Поле не взяло смену раскладки, она запрошена у окна {}", self.api.active_application()));
                }
            }
            let fast = now - asked < LAYOUT_SWITCH_FAST_POLL_WINDOW_SECONDS;
            self.clock.sleep(if fast { LAYOUT_SWITCH_FAST_POLL_SECONDS } else { LAYOUT_SWITCH_POLL_SECONDS });
        }
        Err(BackendError::LayoutSwitchUnconfirmed { message: unconfirmed_message(&self.api.active_application()), group })
    }
}

/// Layouts as Windows numbers them.
fn layout_names(layouts: &[i64]) -> String {
    layouts.iter().map(|layout| format!("{:08X}", layout & DWORD_MASK)).collect::<Vec<_>>().join(",")
}

/// The error of a layout the window in front did not take, naming its program: the status line shows it, and a user's
/// picture of it says where to look.
fn unconfirmed_message(application: &str) -> String {
    if application.is_empty() {
        "Приложение не подтвердило смену раскладки".to_owned()
    } else {
        format!("Приложение {application} не подтвердило смену раскладки")
    }
}

fn send_mask(api: &dyn WindowsAPI, mask: &[NativeInput]) {
    if let Err(error) = api.send_inputs(mask) {
        // The menu may open on the release; nothing else depends on the mask.
        log::info_with_error(LOGGER, "Клавиша-маска для Alt не отправлена", &error);
    }
}

#[cfg(test)]
#[path = "windows_backend_tests.rs"]
mod tests;
