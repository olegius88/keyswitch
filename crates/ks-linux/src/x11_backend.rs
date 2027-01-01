//! X11 RECORD/XKB/XTEST backend (the Python's `x11_backend.py`).
//!
//! The Python declares the X libraries with ctypes. Here the protocol is spoken by `x11rb` (see `x11_native`), and this
//! file holds what the backend decides: the threads, the order of the operations, the keys it expects to see again, the
//! characters of a key in each layout group. The server is reached through `X11Api`, so a fake can stand in for it in the
//! tests.
//!
//! Threads: the RECORD thread reads the data connection and calls the listener for every key of the system; the engine's
//! worker injects corrections and holds `inject_lock` across a batch. The expected-key queue has its own small lock, taken
//! by both and never across a call to the server.
//!
//! The hold: the physical keyboards are grabbed for the time of a correction (`XIGrabDevice`, which detaches them from the
//! core keyboard): their keys come to this client, not to the window, and RECORD does not see them. XTest keys still reach
//! the window. Once the correction has landed, the held keys are typed again through XTest and come back through RECORD as
//! the user's own. A watchdog thread lets the keyboards go when the correction stops taking steps; the server lets them go
//! when the program dies. A correction takes tenths of a second where an input method paces its keys or the desktop switches
//! the layout, and a few milliseconds elsewhere; a key that reached the window within them went for a letter of the word.
//!
//! An Enter after a word is kept back in the same way (`want_enter`). While there is something to correct, the server gives
//! Return to this client on each physical keyboard (`XIPassiveGrabDevice`), and a press of it takes the keyboards: a thread
//! that waits for it (`enter_loop`) hands the Enter to the listener as `deferred`, and everything typed behind it waits. The
//! Enter goes to the window as the keyboards are let go (`let_go`), whoever lets them go: the engine that answered it
//! (`complete_action`), the watchdog, the end of the program. Neither RECORD nor the window hears of the keyboard meanwhile,
//! and the window keeps its focus: a core grab of the key (`XGrabKey`) gave GTK and Firefox a loss of focus at each Enter
//! (GNOME 46 on Xorg, 27.12.2026).
//!
//! What the grab cannot keep (a key another program types through XTest, a keyboard another client holds, a server without
//! XInput 2) is looked for right before the first Backspace: input that came since the hold began stops the correction with
//! nothing typed (`BackendError::Overtaken`), and the engine takes it along and asks again under the same hold. The layout may
//! have been switched by then: the end of the hold puts it back where nothing was typed. From that look to the last key of
//! the correction the server takes no request of another program (`XGrabServer`), a key it types included, for a millisecond
//! or a few; not where the correction itself waits for one, an input method or a desktop that keeps the layout.

use ks_cast::To as _;
use std::io;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ks_ui::pointer_aside::{KeyWatcher, watched};
use ks_backend::constants::{CONTROL_MASK, LAYOUT_GROUP_COUNT, LOCK_MASK, PASTE_CHORDS, POINTER_KEY_NAME, SHIFT_MASK};
use ks_backend::selected_text::{RefusalReason, ReportedSelection, SelectedText, SelectionError, SelectionRefused};
use ks_backend::{BackendError, BackendProbe, FocusInfo, InputBackend, Injection, KeyEvent, KeyFilter, KeyListener, ScreenAnchor, TextExpansion};
use ks_config::logsetup;
use ks_config::selection_commands::{KeyChoice, caret_steps, typing_runs};
use ks_engine::engine::{MODIFIER_KEYS, NAVIGATION_KEYS};
use ks_text::pystr;
use ks_text::russian_text::{SECONDS, quantity};

use crate::constants::{
    BACKSPACE_KEY_NAME, BACKSPACE_KEYSYM, CINNAMON_DESKTOP_NAMES, CINNAMON_LAYOUTS_PER_KEYMAP, CINNAMON_XKB_SOURCE,
    CLIPBOARD_ANSWER_TIMEOUT_SECONDS, CONTROL_L_KEYSYM, DESKTOP_ENGINE_SETTLE_MS, DESKTOP_GROUP_POLL_MS, DESKTOP_GROUP_WAIT_MS,
    DESKTOP_SWITCH_SETTLE_MS, ENTER_CHORD_BREAKERS, ENTER_KEY_NAMES, GNOME_DESKTOP_NAME, GNOME_FLASHBACK_DESKTOP_NAME, GNOME_LAYOUTS_PER_KEYMAP, HOLD_RELEASE_ROUNDS,
    HOLD_SETTLE_POLL_MS, HOLD_SETTLE_WATCH_MS, HOLD_WATCHDOG_IDLE_MS, HOLD_WATCHDOG_RETRY_MS, HOLD_WATCHDOG_STUCK_MS,
    INJECTION_SECONDS_PER_EVENT, TAB_KEYSYM, TAB_KEY_NAME, X11_LOCK_MODIFIER, X11_MODIFIER_BITS, X11_NUM_LOCK_MODIFIER,
    X11_ENTER_MODIFIERS, X11_PASTE_GRABS, X11_PASTE_MODIFIER_KEYS, X11_SHIFT_MODIFIER, INPUT_METHOD_ENTER_SETTLE_MS, INPUT_METHOD_KEY_GAP_MS, INPUT_METHOD_LETTER_SETTLE_MS, INPUT_METHOD_MODULE_VARIABLES, KEYBOARD_LISTENER_START_TIMEOUT_SECONDS,
    KEYBOARD_LISTENER_STOP_TIMEOUT_SECONDS, KP_ENTER_KEYSYM, LEFT_KEYSYM, MAX_TRACKED_FOCUS_WINDOWS, MAX_WINDOW_ANCESTOR_DEPTH, MAX_XKB_GROUPS,
    MIN_INJECTION_DEADLINE_SECONDS, PACED_INPUT_METHODS, RECORD_MARKER_WAIT_MS, RETURN_KEYSYM, SHIFT_L_KEYSYM, SHIFT_R_KEYSYM,
    TEXT_EXPANSION_LATE_KEYS_DELAY_SECONDS, TEXT_EXPANSION_PASTE_SETTLE_SECONDS, V_KEYSYM, X11_BUTTON_PRESS,
    X11_KEY_PRESS, X11_KEY_RELEASE, X11_KEYS_TYPED_MEANWHILE, X11_MAX_KEYCODE, X11_MIN_KEYCODE, X11_NO_OPERATION_OPCODE,
    X11_REQUEST_HEADER_BYTES, X11_REQUEST_UNIT_BYTES, X11_WHEEL_BUTTONS, XKB_GROUP_STATE_MASK, XKB_GROUP_STATE_SHIFT,
    XMODIFIERS_INPUT_METHOD_PREFIX, XMODIFIERS_VARIABLE, XRECORD_EVENT_SIZE_BYTES, XRECORD_EVENT_TYPE_MASK, XRECORD_FROM_CLIENT,
    XRECORD_FROM_SERVER, XRECORD_START_OF_DATA,
};
pub use ks_context::terminals::terminal_application;
use crate::keysym_table::keysym_to_utf32;
use crate::x11_clipboard::{SavedClipboard, SelectionConnector, X11Clipboard};

const LOGGER: &str = "keyswitch.x11_backend";

/// `X11Error`: a failure of the backend, with the message the log and the status line show.
pub type X11Error = BackendError;

fn failed(message: impl Into<String>) -> X11Error {
    BackendError::Failed(message.into())
}

/// Nothing was done, on purpose: the screen is as it was, and the message says why.
fn refused(message: impl Into<String>) -> X11Error {
    BackendError::Refused(message.into())
}

/// Nothing was done: input reached the window first. The engine takes it along and asks again.
fn overtaken(message: impl Into<String>) -> X11Error {
    BackendError::Overtaken(message.into())
}

/// The keys around the text of an abbreviation: the Backspaces that erase it with the boundary and the keys after it, and
/// those two typed again after the text.
struct AroundText<'a> {
    erase: Vec<(bool, u8)>,
    boundary: Vec<(bool, u8)>,
    late: Vec<(bool, u8)>,
    /// The keys after the boundary as the user typed them: one may still be down (`Shared::release_lingering`).
    typed: &'a [KeyEvent],
    /// The X server's time of the newest key the expansion knows: the last key typed after the boundary, or the boundary.
    known: Option<u32>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The lock when nobody holds it.
fn try_lock<T>(mutex: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    match mutex.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

/// `XkbStateRec`, the fields the backend reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XkbState {
    /// The effective group.
    pub group: u8,
    /// The effective modifiers, as a core event carries them.
    pub mods: u8,
    pub locked_mods: u8,
}

/// One reply of an enabled RECORD context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordChunk {
    pub category: u8,
    pub client_swapped: bool,
    /// The resource id base of the client whose requests the reply carries.
    pub client: u32,
    pub data: Vec<u8>,
}

/// A key a held keyboard sent (`X11Api::held_keys`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldKey {
    pub pressed: bool,
    pub keycode: u8,
    /// An auto-repeat of a key held down.
    pub repeat: bool,
    /// On the server's clock.
    pub time: u32,
}

/// What the backend asks of an X server: one control connection and one data connection, with the extensions it needs.
/// A call that cannot be made says so in its result and never panics.
pub trait X11Api: Send + Sync {
    fn xkb_version(&self) -> String;
    /// `XRecordQueryVersion`.
    fn record_version(&self) -> Result<(u16, u16), String>;
    /// `XTestQueryExtension`: the version of XTEST.
    fn xtest_version(&self) -> Result<(u8, u16), String>;
    /// `XRecordCreateContext` for the key and button presses of all clients.
    fn record_create_context(&self) -> Result<u32, String>;
    /// `XRecordEnableContext` on the data connection: blocks, handing every reply over, until the context is disabled.
    fn record_enable(&self, context: u32, sink: &mut dyn FnMut(RecordChunk)) -> Result<(), String>;
    fn record_disable(&self, context: u32);
    fn record_free(&self, context: u32);
    /// `XSync` of the control connection.
    fn sync(&self);
    fn flush(&self);
    /// `XkbKeycodeToKeysym`: 0 for `NoSymbol`.
    fn keysym(&self, keycode: u8, group: u8, level: u8) -> u32;
    /// `XkbLookupKeySym` with a core state (modifiers and the group in bits 13-14).
    fn lookup_keysym(&self, keycode: u8, state: u16) -> Option<u32>;
    /// `XKeysymToKeycode`: 0 for none.
    fn keycode_for_keysym(&self, keysym: u32) -> u8;
    /// `XkbGetState` of the core keyboard.
    fn xkb_state(&self) -> Option<XkbState>;
    /// `XkbLockGroup`.
    fn lock_group(&self, group: u8) -> bool;
    /// `XTestFakeKeyEvent` with no delay.
    fn fake_key(&self, pressed: bool, keycode: u8) -> bool;
    /// `XTestGrabControl`.
    fn grab_control(&self, impervious: bool);
    /// `XGrabServer` and `XUngrabServer` on the connection that types, sent at once: in between the server takes no request of
    /// any other connection, one of this program's own included (`ServerGrab`).
    fn grab_server(&self, taken: bool);
    /// `XGetInputFocus`: the window with the focus.
    fn input_focus(&self) -> Option<u32>;
    /// `XQueryPointer` on the root window of the default screen.
    fn pointer(&self) -> Option<(i32, i32)>;
    /// The parent of a window (0 for none).
    fn parent_window(&self, window: u32) -> Option<u32>;
    /// The `_NET_WM_PID` of a window itself; 0 for none or when the atom does not exist.
    fn window_pid(&self, window: u32) -> u32;
    /// `XGetClassHint`: the resource name and class.
    fn class_hint(&self, window: u32) -> Option<(String, String)>;
    fn set_input_focus(&self, window: u32);
    fn move_raise(&self, window: u32, x: i32, y: i32);
    /// `XIGrabDevice` of every physical keyboard (each slave keyboard but an XTest one), on a connection of its own: their keys
    /// come to this client, and XTest keys still reach the focused window. Says how many keyboards it took.
    fn grab_keyboards(&self) -> Result<usize, String>;
    /// The keys the grabbed keyboards sent so far, in order, after a round trip: a key the server took before the call is
    /// among them; those of the keyboards taken with an Enter too (`with_enter`), which are the caller's to read from
    /// `wait_enter` on to the next call of it.
    fn held_keys(&self, with_enter: bool) -> Vec<HeldKey>;
    /// `XIUngrabDevice` of the keyboards taken, those taken with an Enter too (`with_enter`), and a round trip: a key after it
    /// goes to the windows again.
    fn ungrab_keyboards(&self, with_enter: bool);
    /// `XIPassiveGrabDevice` of the keys `keycodes` on every physical keyboard, on a connection of its own, with each of the
    /// core `modifiers` and whatever Caps Lock and Num Lock are: a press of one comes to `wait_enter` and not to the window,
    /// and RECORD does not tell of it. Says how many keyboards it asked.
    fn grab_enter(&self, keycodes: &[u8], modifiers: &[u16]) -> Result<usize, String>;
    /// `XIPassiveUngrabDevice` of those keys: the next press goes to the window again.
    fn ungrab_enter(&self);
    /// Blocks until a key of `grab_enter` is pressed, and takes the physical keyboards for this client with it, as
    /// `grab_keyboards` does: the grab of the key alone ends as the key comes up. None once `end_enter_wait` is called or the
    /// connection is gone.
    fn wait_enter(&self) -> Option<HeldKey>;
    fn end_enter_wait(&self);
    /// `NoOperation` on the control connection with `marker` after its header. The RECORD context reports it back after every
    /// key the server handled before it.
    fn send_marker(&self, marker: u32);
    /// The resource id base of the control connection, by which the RECORD stream names the client of a request.
    fn marker_client(&self) -> u32;
    /// `XQueryKeymap`: the keys the core keyboard has down; None when the server does not answer.
    fn keys_down(&self) -> Option<Vec<u8>>;
    /// The keys the physical keyboards have down (`XQueryDeviceState` of each slave keyboard but an XTest one), grabbed or
    /// not; None when the server does not answer.
    fn physical_keys_down(&self) -> Option<Vec<u8>>;
    /// `XGrabKey` of `keycode` on the root window, with the core `modifiers` and whatever Caps Lock and Num Lock are, on a
    /// connection of its own: a press of it comes to this client and not to the window, and RECORD still tells of it.
    /// False when the server refuses (another client grabs that key).
    fn grab_key(&self, keycode: u8, modifiers: u16) -> bool;
    /// `XUngrabKey` of `keycode` and `XUngrabKeyboard`, and a round trip: the key goes to the window again.
    fn ungrab_key(&self, keycode: u8);
    /// `XUngrabKeyboard` on that connection: the whole keyboard a press of the grabbed key took goes to the window again
    /// at once, not when the key comes up; the keys after it reach the window, and the key's own release does too.
    fn end_key_grab(&self);
}

/// A desktop that keeps the layout group itself: Cinnamon puts back at once any group another client locks, so the program
/// asks it for the group instead (a Linux Mint 22.3 desktop, 09.11.2026).
pub trait DesktopLayouts: Send + Sync {
    /// Asks the desktop for the group; false when it cannot (no such layout, no session bus).
    fn activate(&self, group: u8) -> bool;
    /// Whether the desktop answers, its connection opened now (`activate` opens none: it runs while the keyboards are held);
    /// `may_enable`: it may turn on first what it needs (an extension).
    fn answers(&self, _may_enable: bool) -> bool {
        true
    }
    /// How long keys wait after the server shows the group: the desktop goes on to switch the input method's engine, and keys
    /// sent meanwhile were handled wrong (`DESKTOP_ENGINE_SETTLE_MS`, measured on Cinnamon).
    fn engine_settle(&self) -> Duration {
        Duration::from_millis(DESKTOP_ENGINE_SETTLE_MS)
    }
}

/// Whether the session names an input method that takes keys after the X server (`PACED_INPUT_METHODS`): by a toolkit's
/// module (`GTK_IM_MODULE=ibus`) or by `XMODIFIERS=@im=ibus`. `get` reads a variable of the environment.
#[must_use]
pub fn input_method_takes_keys(get: impl Fn(&str) -> Option<String>) -> bool {
    let paced = |name: &str| PACED_INPUT_METHODS.contains(&name.trim().to_lowercase().as_str());
    let by_module = INPUT_METHOD_MODULE_VARIABLES.iter().filter_map(|variable| get(variable)).any(|module| paced(&module));
    let by_modifiers = get(XMODIFIERS_VARIABLE)
        .and_then(|modifiers| modifiers.split_once(XMODIFIERS_INPUT_METHOD_PREFIX).map(|(_, rest)| paced(rest.split_whitespace().next().unwrap_or_default())))
        .unwrap_or(false);
    by_module || by_modifiers
}

/// Uses `layouts` for the backend once the desktop answers (`DesktopLayouts::answers`), on the calling thread: `eager` attempts
/// that may turn on what the desktop needs, one every `eager_gap`, then one every `patient_gap` that may not (what the user
/// turns on later is picked up, what the user turned off is left off). Ends with the backend.
pub fn attach_when_answering(backend: &Weak<X11Backend>, layouts: Arc<dyn DesktopLayouts>, eager: usize, eager_gap: Duration, patient_gap: Duration) {
    let mut attempt = 0;
    loop {
        let Some(live) = backend.upgrade() else { return };
        let eagerly = attempt < eager;
        if layouts.answers(eagerly) {
            live.use_desktop_layouts(layouts);
            return;
        }
        drop(live);
        thread::sleep(if eagerly { eager_gap } else { patient_gap });
        attempt += 1;
    }
}

/// Whether `XDG_CURRENT_DESKTOP` names Cinnamon, alone or among others (`X-Cinnamon`).
#[must_use]
pub fn is_cinnamon_desktop(current_desktop: &str) -> bool {
    current_desktop.split(':').any(|name| CINNAMON_DESKTOP_NAMES.iter().any(|cinnamon| name.eq_ignore_ascii_case(cinnamon)))
}

/// Whether `XDG_CURRENT_DESKTOP` names a GNOME Shell session (`GNOME`, `ubuntu:GNOME`, `GNOME-Classic:GNOME`); GNOME
/// Flashback runs without the Shell.
#[must_use]
pub fn is_gnome_shell_desktop(current_desktop: &str) -> bool {
    let named = |wanted: &str| current_desktop.split(':').any(|name| name.eq_ignore_ascii_case(wanted));
    named(GNOME_DESKTOP_NAME) && !named(GNOME_FLASHBACK_DESKTOP_NAME)
}

/// The index of the GNOME Shell input source to activate for an XKB group, given how many sources the Shell has. The Shell
/// builds the keymap of its layouts in their order (`GNOME_LAYOUTS_PER_KEYMAP` to a keymap), so the n-th group is the n-th
/// source while they all fit one keymap. A source of an IBus engine takes no group, and the Shell's state does not tell it
/// from a layout: with one among them, the groups after it are asked under the wrong index.
#[must_use]
pub fn gnome_source_for_group(sources: usize, group: u8) -> Option<u32> {
    (sources <= GNOME_LAYOUTS_PER_KEYMAP && usize::from(group) < sources).then_some(u32::from(group))
}

/// The index of the Cinnamon input source to activate for an XKB group, given each source's kind and index in order.
///
/// Cinnamon builds the keymap from its keyboard layouts in their order, three at most to one keymap (`keyboardManager.js`
/// leaves the fourth group for the layout of the interface's language), so the n-th group is its n-th layout. With more
/// layouts than one keymap holds, a group no longer names one layout, and there is no answer.
#[must_use]
pub fn cinnamon_source_for_group(sources: &[(String, i32)], group: u8) -> Option<i32> {
    let layouts: Vec<i32> = sources.iter().filter(|(kind, _)| kind == CINNAMON_XKB_SOURCE).map(|(_, index)| *index).collect();
    if layouts.len() > CINNAMON_LAYOUTS_PER_KEYMAP {
        return None;
    }
    layouts.get(usize::from(group)).copied()
}

/// Opens the X server: the control and data connections.
pub type Connector = Box<dyn Fn() -> Result<Arc<dyn X11Api>, X11Error> + Send + Sync>;
/// `window_process_id` as a reader of accessibility needs it.
pub type ProcessForWindow = Arc<dyn Fn(i64) -> u32 + Send + Sync>;

/// The reader of the selection hotkeys (the Python's `SelectionSource`, built on first use).
pub trait SelectionSource: Send {
    /// The selection as the program reports it, and whether it covers its field: nothing is ever copied.
    fn read_selection(&mut self, application: &str, window: i64) -> Result<ReportedSelection, SelectionError>;
    /// Writes over the selection last read; None when the field cannot take text itself.
    fn write_selection(&mut self, selected: &SelectedText, replacement: &str) -> Result<Option<bool>, SelectionError>;
}
pub type SelectionFactory = Box<dyn Fn(ProcessForWindow) -> Box<dyn SelectionSource> + Send + Sync>;

/// A flag a thread waits for.
#[derive(Default)]
struct Event {
    set: Mutex<bool>,
    changed: Condvar,
}

impl Event {
    fn set(&self) {
        *lock(&self.set) = true;
        self.changed.notify_all();
    }
    fn clear(&self) {
        *lock(&self.set) = false;
    }
    fn is_set(&self) -> bool {
        *lock(&self.set)
    }
    fn wait(&self, timeout: Duration) -> bool {
        let guard = lock(&self.set);
        let (guard, _) = self.changed.wait_timeout_while(guard, timeout, |set| !*set).unwrap_or_else(PoisonError::into_inner);
        *guard
    }
}

struct Expected {
    queue: VecDeque<(bool, u8)>,
    deadline: Instant,
}

/// The physical keyboards held through a correction (see the module's comment).
#[derive(Default)]
struct Hold {
    /// A correction is under way: from `Shared::hold` to `Shared::release_hold`.
    guarded: bool,
    /// The physical keyboards are grabbed.
    grabbed: bool,
    /// Counted up at each grab: the watchdog of an earlier one finds another number and leaves.
    generation: u64,
    /// When the correction last took a step.
    progress: Option<Instant>,
    /// The watchdog let the keyboards go before the correction was done.
    broken: bool,
    /// `user_input` as the hold was last asked for: input counted after it came past the hold.
    baseline: u64,
    /// Keys the replay pressed through XTest and has not let go: the XTEST device has them down.
    xtest_down: Vec<u8>,
    /// Of those, the modifiers a keyboard still had down as it was taken. The user lets go of them within the hold, which has the release
    /// in its place, behind the keys typed under them: they stay down until it is typed.
    held_from_before: Vec<u8>,
    /// Releases typed for keys typed after the word that the core keyboard still had down (`release_lingering`).
    lingering: i32,
    /// The layout as a correction switched it, until that correction changes the text: `end_hold` puts it back.
    layout_before: Option<i32>,
    /// The Enter the keyboards were taken with, until it is answered: the hold goes on for it (`end_hold`).
    enter: Option<KeptEnter>,
    /// The Shift and Ctrl keys it was pressed with, let go of for a correction typed before it (`lift_keys`): they go down
    /// again ahead of it.
    lifted: Vec<u8>,
    /// The keyboards were taken with an Enter and not let go yet: what they send is read by `held_keys` alone, and the
    /// thread that waits for the next Enter reads nothing meanwhile.
    taken_by_enter: bool,
}

impl Hold {
    /// A hold begins, with no keyboard taken yet.
    fn begin(&mut self) {
        self.guarded = true;
        self.grabbed = false;
        self.broken = false;
        self.lingering = 0;
        self.layout_before = None;
        self.held_from_before.clear();
        self.lifted.clear();
        self.progress = Some(Instant::now());
        self.generation += 1;
    }

    /// The hold goes on for the Enter `pressed`, with what came `behind` it. Behind another Enter that still waits for its
    /// answer (one on each of two keyboards) it waits as any key does: false then, and the listener is not told of it yet.
    fn keep(&mut self, press: &KeyEvent, pressed: HeldKey, behind: Vec<HeldKey>) -> bool {
        if let Some(first) = self.enter.as_mut() {
            first.behind.push(pressed);
            first.behind.extend(behind);
            return false;
        }
        self.guarded = true;
        self.progress = Some(Instant::now());
        self.enter = Some(KeptEnter { press: press.clone(), behind });
        true
    }
}

/// An Enter kept back from its window (`Shared::enter_pressed`).
#[derive(Debug)]
struct KeptEnter {
    /// The press as the listener was told of it.
    press: KeyEvent,
    /// What the keyboards had sent behind it already, where it was pressed while a correction was typed.
    behind: Vec<HeldKey>,
}

/// What becomes of the keys the keyboards sent into a hold, as they are let go (`Shared::let_go`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Released {
    /// Every key goes to the window: nobody would answer for an Enter among them.
    All,
    /// An Enter among them is kept back in its turn, with the keys behind it.
    ToTheNextEnter,
}

/// What the watchdog found: the hold ended, or the correction stalled outside the backend (the lock that keeps the others
/// out comes with it), or stuck inside it.
enum Stall<'a> {
    Ended,
    Free(MutexGuard<'a, ()>),
    Stuck,
}

/// The server to itself (`XGrabServer`) from the last look at the keys that came to the last key of a correction. A key
/// another program types through XTest is a request, and one that came between the Backspaces and the letters was erased for
/// a letter of the word or stood in the middle of it; it waits for the end of the correction now. Whatever ends the
/// correction lets the server go, a panic too: the whole desktop waits meanwhile.
struct ServerGrab<'a>(&'a dyn X11Api);

impl Drop for ServerGrab<'_> {
    fn drop(&mut self) {
        self.0.grab_server(false);
    }
}

/// The markers sent through the RECORD stream and the last one it brought back.
#[derive(Default)]
struct Markers {
    sent: u32,
    seen: u32,
    /// `user_input` as that last one came: every key counted by then has reached the listener, and one counted later may
    /// still be on its way.
    input: u64,
}

struct Shared {
    group_count: usize,
    connector: Connector,
    selection_factory: Option<SelectionFactory>,
    api: Mutex<Option<Arc<dyn X11Api>>>,
    /// By the X window id that had the focus: the window the user works in, and whether it is ours.
    focus_windows: Mutex<HashMap<u32, (u32, bool)>>,
    context: Mutex<u32>,
    thread: Mutex<Option<(JoinHandle<()>, Arc<Event>)>>,
    listener: Mutex<Option<KeyListener>>,
    /// Told of every key before the engine (`X11Backend::watch_keys`).
    key_watcher: Mutex<Option<KeyWatcher>>,
    running: AtomicBool,
    capture_ready: Event,
    capture_start_finished: Event,
    expected: Mutex<Expected>,
    inject_lock: Mutex<()>,
    xkb_version: Mutex<String>,
    selection_source: Mutex<Option<Box<dyn SelectionSource>>>,
    desktop: Mutex<Option<Arc<dyn DesktopLayouts>>>,
    /// When the backend last sent a key.
    last_keys: Mutex<Option<Instant>>,
    /// When it last pressed a key that types no letter, a modifier aside (`types_a_letter`).
    last_without_letter: Mutex<Option<Instant>>,
    /// When the user last pressed a key, a modifier aside, or a mouse button, on the X server's clock (`decode_event`): an
    /// expansion checks it against the newest key it knows before it erases anything (`typed_after`).
    last_typed: Mutex<Option<u32>>,
    /// Why the server last gave no keyboard (`hold`).
    grab_refusal: Mutex<String>,
    /// Whether the desktop's lock screen is up (`X11Backend::screen_locked`).
    screen_locked: AtomicBool,
    /// Whether the keyboard is in a field of the desktop's shell that hides its text (`X11Backend::field_hidden`).
    field_hidden: AtomicBool,
    /// Opens a connection for the clipboard (`x11_clipboard`), one for each reading and each paste.
    clipboard: Mutex<Option<SelectionConnector>>,
    /// The least time between two keys the backend sends: none without an input method (`pace_for_input_method`).
    key_gap: Mutex<Duration>,
    hold: Mutex<Hold>,
    hold_changed: Condvar,
    /// How long the hold waits for a step of the correction before the watchdog lets the keyboards go, and how long when the
    /// correction is inside the backend.
    hold_watchdog: Mutex<Duration>,
    hold_watchdog_hard: Mutex<Duration>,
    /// How long after a hold a key the replay left down is looked after (`settle_after`).
    hold_settle_watch: Mutex<Duration>,
    /// Presses the RECORD stream brought that were not the backend's own and can change the text or move the caret
    /// (`edits`), and clicks; not the wheel.
    user_input: AtomicU64,
    markers: Mutex<Markers>,
    marker_seen: Condvar,
    /// Tab is grabbed (`want_tab`): the text of an abbreviation is shown at the caret, and Tab puts it in.
    tab_grabbed: AtomicBool,
    /// A Tab taken from the window waits for the engine's answer (`complete_action`), and its release comes marked
    /// `deferred` too.
    tab_owed: AtomicBool,
    tab_up_owed: AtomicBool,
    /// The paste chords are grabbed (`want_paste`): the `@` shown for a quote stands at the caret.
    paste_grabbed: AtomicBool,
    /// A paste taken from the window waits for the engine's answer (`complete_action`): its keycode and the core
    /// modifiers it was pressed with.
    paste_owed: Mutex<Option<(u8, u16)>>,
    /// The keycode of that paste, whose release comes marked `deferred` too; 0 for none.
    paste_up_owed: AtomicU8,
    /// Enter is grabbed on the keyboards (`want_enter`): there is something to correct before it.
    enter_grabbed: Mutex<bool>,
    /// Set as the thread that waits for a grabbed Enter ends; None until the first Enter is wanted.
    enter_thread: Mutex<Option<Arc<Event>>>,
}

/// Observe all core keyboard events and inject deterministic corrections.
pub struct X11Backend {
    shared: Arc<Shared>,
}

impl X11Backend {
    #[must_use]
    pub fn new(connector: Connector, selection_factory: Option<SelectionFactory>) -> X11Backend {
        X11Backend::with_group_count(LAYOUT_GROUP_COUNT.to::<usize>(), connector, selection_factory)
    }

    #[must_use]
    pub fn with_group_count(group_count: usize, connector: Connector, selection_factory: Option<SelectionFactory>) -> X11Backend {
        X11Backend {
            shared: Arc::new(Shared {
                group_count: group_count.clamp(LAYOUT_GROUP_COUNT.to::<usize>(), MAX_XKB_GROUPS),
                connector,
                selection_factory,
                api: Mutex::new(None),
                focus_windows: Mutex::new(HashMap::new()),
                context: Mutex::new(0),
                thread: Mutex::new(None),
                listener: Mutex::new(None),
                key_watcher: Mutex::new(None),
                running: AtomicBool::new(false),
                capture_ready: Event::default(),
                capture_start_finished: Event::default(),
                expected: Mutex::new(Expected { queue: VecDeque::new(), deadline: Instant::now() }),
                inject_lock: Mutex::new(()),
                xkb_version: Mutex::new("—".to_owned()),
                selection_source: Mutex::new(None),
                desktop: Mutex::new(None),
                last_keys: Mutex::new(None),
                last_without_letter: Mutex::new(None),
                last_typed: Mutex::new(None),
                grab_refusal: Mutex::new(String::new()),
                screen_locked: AtomicBool::new(false),
                field_hidden: AtomicBool::new(false),
                clipboard: Mutex::new(None),
                key_gap: Mutex::new(Duration::ZERO),
                hold: Mutex::new(Hold::default()),
                hold_changed: Condvar::new(),
                hold_watchdog: Mutex::new(Duration::from_millis(HOLD_WATCHDOG_IDLE_MS)),
                hold_watchdog_hard: Mutex::new(Duration::from_millis(HOLD_WATCHDOG_STUCK_MS)),
                hold_settle_watch: Mutex::new(Duration::from_millis(HOLD_SETTLE_WATCH_MS)),
                user_input: AtomicU64::new(0),
                markers: Mutex::new(Markers::default()),
                marker_seen: Condvar::new(),
                tab_grabbed: AtomicBool::new(false),
                tab_owed: AtomicBool::new(false),
                tab_up_owed: AtomicBool::new(false),
                paste_grabbed: AtomicBool::new(false),
                paste_owed: Mutex::new(None),
                paste_up_owed: AtomicU8::new(0),
                enter_grabbed: Mutex::new(false),
                enter_thread: Mutex::new(None),
            }),
        }
    }

    /// Switch the layout through the desktop that keeps it (`DesktopLayouts`).
    pub fn use_desktop_layouts(&self, desktop: Arc<dyn DesktopLayouts>) {
        *lock(&self.shared.desktop) = Some(desktop);
    }

    /// Reach the clipboard through connections of `connector`: for `{clipboard}` and to paste the text of an abbreviation.
    /// Without one the clipboard is not read, and a text that needs a paste is not put in.
    pub fn use_clipboard(&self, connector: SelectionConnector) {
        *lock(&self.shared.clipboard) = Some(connector);
    }

    /// Keys go one at a time, `INPUT_METHOD_KEY_GAP_MS` apart, when the session names an input method that takes them after
    /// the server (`input_method_takes_keys`); `get` reads a variable of the environment.
    pub fn pace_for_input_method(&self, get: impl Fn(&str) -> Option<String>) {
        if input_method_takes_keys(get) {
            *lock(&self.shared.key_gap) = Duration::from_millis(INPUT_METHOD_KEY_GAP_MS);
            logsetup::info(LOGGER, &format!("Метод ввода сеанса принимает клавиши после X-сервера: замены набираются с паузой {INPUT_METHOD_KEY_GAP_MS} мс между клавишами"));
        }
    }

    /// Opens the connections without starting the capture (the Python's `_open`), for a reader of accessibility that only
    /// needs the focused window.
    pub fn open(&self) -> Result<(), X11Error> {
        if self.shared.api().is_some() { Ok(()) } else { self.shared.open().map(|_| ()) }
    }

    #[must_use]
    pub fn running(&self) -> bool {
        self.shared.running.load(Ordering::SeqCst)
    }

    /// The exact client process of a window, for a reader of accessibility.
    #[must_use]
    pub fn window_process_id(&self, window: i64) -> u32 {
        self.shared.window_process_id(window)
    }

    /// Tells `watcher` of every key the engine is told of, from the next start on. It is called on the thread that reads them.
    pub fn watch_keys(&self, watcher: KeyWatcher) {
        *lock(&self.shared.key_watcher) = Some(watcher);
    }

    /// `window_process_id` as a function a reader can keep.
    #[must_use]
    pub fn process_for_window(&self) -> ProcessForWindow {
        let shared = self.shared.clone();
        Arc::new(move |window| shared.window_process_id(window))
    }

    /// Told by the desktop that its lock screen is up or gone (`lock_screen_native`): no key typed there is the engine's, and
    /// no correction is typed.
    pub fn screen_locked(&self, locked: bool) {
        self.shared.screen_locked.store(locked, Ordering::SeqCst);
        if locked {
            // The Enter after the password is the lock screen's.
            self.shared.leave_enter();
        }
    }

    /// Told by the desktop that the keyboard is in a password prompt of its shell or no longer (`shell_prompt_native`): as
    /// with the lock screen.
    pub fn field_hidden(&self, hidden: bool) {
        self.shared.field_hidden.store(hidden, Ordering::SeqCst);
        if hidden {
            self.shared.leave_enter();
        }
    }

    #[must_use]
    pub fn position_window(&self, window: i64, x: i32, y: i32) -> bool {
        match (self.shared.api(), u32::try_from(window)) {
            (Some(api), Ok(window)) if window != 0 => {
                api.move_raise(window, x, y);
                api.flush();
                true
            }
            _ => false,
        }
    }

    /// The characters of a key in each group, for a test of the engine's view of the keyboard.
    pub fn character_for_keycode(&self, keycode: u8, group: usize, state: u16) -> String {
        self.shared.api().map_or_else(String::new, |api| self.shared.character_for_keycode(&*api, keycode, group, state))
    }

    pub fn close_backend(&self) {
        self.shared.close();
    }
}

impl Shared {
    fn api(&self) -> Option<Arc<dyn X11Api>> {
        lock(&self.api).clone()
    }

    fn session_type(default: &str) -> String {
        std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| default.to_owned())
    }

    fn open(&self) -> Result<Arc<dyn X11Api>, X11Error> {
        if Self::session_type("x11").to_lowercase() == "wayland" {
            return Err(failed("Активна Wayland-сессия; backend этой версии работает через X11"));
        }
        let api = (self.connector)()?;
        *lock(&self.xkb_version) = api.xkb_version();
        *lock(&self.api) = Some(api.clone());
        Ok(api)
    }

    fn probe(&self) -> BackendProbe {
        let temporary = self.api().is_none();
        let outcome = (|| -> Result<BackendProbe, X11Error> {
            let api = if temporary { self.open()? } else { self.api().ok_or_else(|| failed("X11 backend не запущен"))? };
            let (major, minor) = api.record_version().map_err(|_| failed("Расширение XRecord недоступно"))?;
            let (xtest_major, xtest_minor) = api.xtest_version().map_err(|_| failed("Расширение XTEST недоступно"))?;
            Ok(BackendProbe {
                available: true,
                session_type: Self::session_type("x11"),
                display: std::env::var("DISPLAY").unwrap_or_default(),
                record_version: format!("{major}.{minor}"),
                xtest_version: format!("{xtest_major}.{xtest_minor}"),
                xkb_version: lock(&self.xkb_version).clone(),
                current_group: self.current_group(),
                error: String::new(),
            })
        })();
        let probe = outcome.unwrap_or_else(|error| BackendProbe {
            available: false,
            session_type: Self::session_type("неизвестно"),
            display: std::env::var("DISPLAY").unwrap_or_default(),
            record_version: "—".to_owned(),
            xtest_version: "—".to_owned(),
            xkb_version: "—".to_owned(),
            current_group: -1,
            error: error.to_string(),
        });
        if temporary {
            self.close();
        }
        probe
    }

    fn start(self: &Arc<Self>, listener: KeyListener) -> Result<(), X11Error> {
        if self.running.load(Ordering::SeqCst) {
            return Ok(());
        }
        *lock(&self.listener) = Some(watched(listener, lock(&self.key_watcher).clone()));
        let api = match self.api() {
            Some(api) => api,
            None => self.open()?,
        };
        if api.record_version().is_err() {
            self.close();
            return Err(failed("XRecord не поддерживается X-сервером"));
        }
        let previous = std::mem::take(&mut *lock(&self.context));
        if previous != 0 {
            api.record_free(previous);
        }
        let context = match api.record_create_context() {
            Ok(context) if context != 0 => context,
            _ => {
                self.close();
                return Err(failed("Не удалось создать контекст XRecord"));
            }
        };
        *lock(&self.context) = context;
        // XRecord uses a separate data connection. Flush the context creation on the control connection before the data
        // connection enables it.
        api.sync();
        self.capture_ready.clear();
        self.capture_start_finished.clear();
        self.running.store(true, Ordering::SeqCst);
        let done = Arc::new(Event::default());
        let worker = {
            let shared = self.clone();
            let api = api.clone();
            let done = done.clone();
            thread::Builder::new().name("keyswitch-xrecord".to_owned()).spawn(move || {
                shared.record_loop(&*api, context);
                done.set();
            })
        };
        *lock(&self.thread) = Some((worker.map_err(|error| self.spawn_failed(&error))?, done));
        if !self.capture_start_finished.wait(Duration::from_secs_f64(KEYBOARD_LISTENER_START_TIMEOUT_SECONDS)) {
            self.close();
            return Err(failed(format!(
                "XRecord не подтвердил запуск за {}",
                quantity(KEYBOARD_LISTENER_START_TIMEOUT_SECONDS, SECONDS)
            )));
        }
        if !self.capture_ready.is_set() {
            self.close();
            return Err(failed("XRecord завершился до подтверждения запуска"));
        }
        Ok(())
    }

    fn record_loop(&self, api: &dyn X11Api, context: u32) {
        let result = api.record_enable(context, &mut |chunk| self.handle_record_data(api, chunk));
        if self.running.load(Ordering::SeqCst) && result.is_err() {
            logsetup::error(LOGGER, "XRecordEnableContext завершился ошибкой");
        }
        self.running.store(false, Ordering::SeqCst);
        self.capture_start_finished.set();
    }

    fn handle_record_data(&self, api: &dyn X11Api, chunk: RecordChunk) {
        if chunk.category == XRECORD_START_OF_DATA {
            self.capture_ready.set();
            self.capture_start_finished.set();
        }
        if chunk.category == XRECORD_FROM_CLIENT && chunk.client == api.marker_client() {
            self.markers_seen(&chunk.data);
            return;
        }
        if chunk.category != XRECORD_FROM_SERVER || chunk.client_swapped || chunk.data.is_empty() {
            return;
        }
        let listener = lock(&self.listener).clone();
        for block in chunk.data.as_chunks::<XRECORD_EVENT_SIZE_BYTES>().0 {
            if let (Some(event), Some(listener)) = (self.decode_event(api, block), listener.as_ref()) {
                listener(event);
            }
        }
    }

    /// A press of a mouse button: it ends the word typed so far.
    fn click(timestamp: i64) -> KeyEvent {
        KeyEvent {
            pressed: true,
            keycode: 0,
            key_name: POINTER_KEY_NAME.to_owned(),
            character: String::new(),
            characters: vec![String::new(), String::new()],
            group: -1,
            state: 0,
            timestamp,
            ..KeyEvent::default()
        }
    }

    /// `_decode_event` of a 32-byte core event: `=BBHIIIIhhhhHBB`.
    fn decode_event(&self, api: &dyn X11Api, payload: &[u8]) -> Option<KeyEvent> {
        let event_type = payload[0] & XRECORD_EVENT_TYPE_MASK;
        let keycode = payload[1];
        let time = u32::from_ne_bytes([payload[4], payload[5], payload[6], payload[7]]);
        let timestamp = i64::from(time);
        let state = u16::from_ne_bytes([payload[28], payload[29]]);
        if event_type == X11_BUTTON_PRESS {
            // For a button event the detail byte is the button. The wheel moves the view, not the caret: it is reported
            // only as a turn, which ends a lone press of the layout switch key (Ctrl+wheel zooms).
            let wheel = X11_WHEEL_BUTTONS.contains(&keycode);
            if !wheel {
                *lock(&self.last_typed) = Some(time);
            }
            return Some(if wheel {
                KeyEvent::wheel(timestamp)
            } else {
                self.user_input.fetch_add(1, Ordering::SeqCst);
                Self::click(timestamp)
            });
        }
        if event_type != X11_KEY_PRESS && event_type != X11_KEY_RELEASE {
            return None;
        }
        // A desktop that switches the layout freezes the keyboard until the input method has its engine (Cinnamon's and GNOME
        // Shell's `holdKeyboard`), and a key that comes meanwhile is recorded as it is queued, with the group of the device that
        // sent it: group 0, in 9 of 9 keys typed right after a switch to the Russian layout on Linux Mint 22.3, though the
        // server showed group 1 already and the window took the key in it. The group of such a session is the server's own,
        // as it is when the key is read here, a few milliseconds after it was recorded. A key typed before a switch and read
        // after it gets the new group: that takes this thread falling behind by the whole switch, which the desktop makes tens
        // of milliseconds after its hotkey (a D-Bus call and a new keymap), where the group of the event was wrong for every
        // key of the first hundred milliseconds after any switch.
        let mut state = state;
        if self.desktop().is_some()
            && let Some(current) = api.xkb_state()
        {
            state = (state & !(XKB_GROUP_STATE_MASK << XKB_GROUP_STATE_SHIFT)) | (u16::from(current.group) << XKB_GROUP_STATE_SHIFT);
        }
        let pressed = event_type == X11_KEY_PRESS;
        let event = self.key_event(api, pressed, keycode, state, time);
        let key_name = event.key_name.as_str();
        let synthetic = self.consume_expected(pressed, keycode);
        // RECORD brings the keys typed into the lock screen and into a password prompt of the desktop's shell too, and the
        // window before it still has the focus: a password was converted as a word of that window, and stood in the history
        // and the log. The engine is told of a click there and
        // nothing of the key; of the modifiers and the releases it hears as before, or a key down as the screen locks would
        // stay down for it.
        if pressed && !synthetic && !MODIFIER_KEYS.contains(&key_name) && self.password_asked().is_some() {
            return Some(Self::click(timestamp));
        }
        // A Tab the grab took never reached the window: no key typed there, and the engine answers for it.
        let deferred = !synthetic
            && if key_name == TAB_KEY_NAME { self.tab_taken(api, pressed, state) } else { self.paste_taken(api, keycode, pressed, state) };
        if pressed && !synthetic && !deferred && !MODIFIER_KEYS.contains(&key_name) {
            *lock(&self.last_typed) = Some(time);
        }
        if pressed && !synthetic && !deferred && Self::edits(&event.character, key_name) {
            self.user_input.fetch_add(1, Ordering::SeqCst);
        }
        // The window that has the keyboard as this key is read. The server gave the key to its window before it told of
        // it here, so the engine takes the key for one of this window, or leaves its word alone when another has come
        // to the front since. Asked for a key the user pressed: a release types nothing, and KeySwitch's own keys are not
        // the engine's to place.
        let window = if pressed && !synthetic { self.window_in_front(api).map_or(0, |focus| focus.window) } else { 0 };
        Some(KeyEvent { synthetic, window, deferred, ..event })
    }

    /// A key as the listener is told of one: what it types in each layout group with the modifiers of the core `state`, and
    /// in the group of it.
    fn key_event(&self, api: &dyn X11Api, pressed: bool, keycode: u8, state: u16, time: u32) -> KeyEvent {
        let group = (state >> XKB_GROUP_STATE_SHIFT) & XKB_GROUP_STATE_MASK;
        let characters: Vec<String> =
            (0..self.group_count).map(|candidate| self.character_for_keycode(api, keycode, candidate, state)).collect();
        let mut character = characters.get(usize::from(group)).cloned().unwrap_or_default();
        let key_name = self.key_name(api, keycode);
        if key_name == "Return" {
            "\n".clone_into(&mut character);
        } else if key_name == "Tab" || key_name == "ISO_Left_Tab" {
            "\t".clone_into(&mut character);
        }
        KeyEvent {
            pressed,
            keycode: u32::from(keycode),
            key_name,
            character,
            characters,
            group: i32::from(group),
            state: u32::from(state),
            timestamp: i64::from(time),
            ..KeyEvent::default()
        }
    }

    /// Whether this Tab is one the grab took from the window (`want_tab`): pressed with no modifier but Caps Lock and Num
    /// Lock while Tab is grabbed, or the release of such a press. The grab of the keyboard its press started ends at
    /// once: the keys typed after it go to the window, not to KeySwitch.
    fn tab_taken(&self, api: &dyn X11Api, pressed: bool, state: u16) -> bool {
        if !pressed {
            return self.tab_up_owed.swap(false, Ordering::SeqCst);
        }
        let modifiers = state & X11_MODIFIER_BITS & !(X11_LOCK_MODIFIER | X11_NUM_LOCK_MODIFIER);
        if modifiers != 0 || !self.tab_grabbed.load(Ordering::SeqCst) {
            return false;
        }
        api.end_key_grab();
        self.tab_owed.store(true, Ordering::SeqCst);
        self.tab_up_owed.store(true, Ordering::SeqCst);
        true
    }

    /// `want_tab`: Tab grabbed while the text of an abbreviation is shown, let go once it is not.
    fn want_tab(&self, wanted: bool) {
        if wanted == self.tab_grabbed.load(Ordering::SeqCst) {
            return;
        }
        let Some(api) = self.api() else { return };
        let keycode = api.keycode_for_keysym(TAB_KEYSYM);
        if wanted {
            // A server that refuses leaves Tab to the window: the text is shown, and a space or a sign still puts it in.
            self.tab_grabbed.store(keycode != 0 && api.grab_key(keycode, 0), Ordering::SeqCst);
        } else {
            api.ungrab_key(keycode);
            self.tab_grabbed.store(false, Ordering::SeqCst);
        }
    }

    /// Whether this key is a paste the grab took from the window (`want_paste`): one of `X11_PASTE_GRABS`, with no other
    /// modifier but Caps Lock and Num Lock, while the pastes are grabbed, or the release of such a press. The grab of the
    /// keyboard its press started ends at once, as a grabbed Tab's does.
    fn paste_taken(&self, api: &dyn X11Api, keycode: u8, pressed: bool, state: u16) -> bool {
        if !pressed {
            return keycode != 0 && self.paste_up_owed.compare_exchange(keycode, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok();
        }
        if !self.paste_grabbed.load(Ordering::SeqCst) {
            return false;
        }
        let modifiers = state & X11_MODIFIER_BITS & !(X11_LOCK_MODIFIER | X11_NUM_LOCK_MODIFIER);
        if !X11_PASTE_GRABS.iter().any(|(keysym, held)| *held == modifiers && api.keycode_for_keysym(*keysym) == keycode) {
            return false;
        }
        api.end_key_grab();
        *lock(&self.paste_owed) = Some((keycode, modifiers));
        self.paste_up_owed.store(keycode, Ordering::SeqCst);
        true
    }

    /// `want_paste`: the paste chords grabbed while the `@` shown for a quote stands at the caret, let go once it does
    /// not. A server that refuses one of them leaves them all to the window, as before: the `@` stays before the text.
    fn want_paste(&self, wanted: bool) {
        if wanted == self.paste_grabbed.load(Ordering::SeqCst) {
            return;
        }
        let Some(api) = self.api() else { return };
        let mut grabs: Vec<(u8, u16)> = X11_PASTE_GRABS.iter().map(|(keysym, held)| (api.keycode_for_keysym(*keysym), *held)).collect();
        // A keyboard without one of the keys has no such paste; a grab of key 0 would be every key.
        grabs.retain(|(keycode, _)| *keycode != 0);
        let grabbed = wanted && grabs.iter().all(|(keycode, held)| api.grab_key(*keycode, *held));
        if !grabbed {
            let mut keycodes: Vec<u8> = grabs.iter().map(|(keycode, _)| *keycode).collect();
            keycodes.dedup();
            for keycode in keycodes {
                api.ungrab_key(keycode);
            }
        }
        self.paste_grabbed.store(grabbed, Ordering::SeqCst);
    }

    /// Where the keys go to a password the X server knows nothing of: the lock screen, a prompt of the desktop's shell.
    fn password_asked(&self) -> Option<&'static str> {
        if self.screen_locked.load(Ordering::SeqCst) {
            return Some("Экран заблокирован");
        }
        self.field_hidden.load(Ordering::SeqCst).then_some("Рабочий стол спрашивает пароль")
    }

    /// `want_enter`: Enter grabbed on the physical keyboards while there is something to correct before it, let go once there
    /// is not. Not while a password is typed elsewhere (`password_asked`), nor once the capture has ended; a server that gives no keyboard leaves the
    /// Enter to the window, as it was.
    fn want_enter(self: &Arc<Self>, wanted: bool) {
        if !wanted || !self.running.load(Ordering::SeqCst) || self.password_asked().is_some() {
            self.leave_enter();
            return;
        }
        let mut grabbed = lock(&self.enter_grabbed);
        let Some(api) = self.api().filter(|_| !*grabbed) else { return };
        // A keyboard without one of the keys has no such Enter; a grab of key 0 would be every key.
        let keycodes: Vec<u8> = [RETURN_KEYSYM, KP_ENTER_KEYSYM].iter().map(|keysym| api.keycode_for_keysym(*keysym)).filter(|keycode| *keycode != 0).collect();
        let taken = api.grab_enter(&keycodes, &X11_ENTER_MODIFIERS).is_ok_and(|keyboards| keyboards != 0);
        // Without the thread that waits for it an Enter taken from the window would be lost.
        *grabbed = taken && self.wait_for_enters(&api).inspect_err(|_| api.ungrab_enter()).is_ok();
    }

    /// The next Enter is the window's.
    fn leave_enter(&self) {
        let mut grabbed = lock(&self.enter_grabbed);
        if std::mem::take(&mut *grabbed)
            && let Some(api) = self.api()
        {
            api.ungrab_enter();
        }
    }

    /// The thread that waits for a grabbed Enter runs from now on, if it does not yet; the caller holds `enter_grabbed`.
    fn wait_for_enters(self: &Arc<Self>, api: &Arc<dyn X11Api>) -> io::Result<()> {
        let mut waiting = lock(&self.enter_thread);
        if waiting.as_ref().is_some_and(|ended| !ended.is_set()) {
            return Ok(());
        }
        let ended = Arc::new(Event::default());
        let (shared, api, done) = (self.clone(), api.clone(), ended.clone());
        thread::Builder::new().name("keyswitch-enter".to_owned()).spawn(move || shared.enter_loop(&*api, &done))?;
        *waiting = Some(ended);
        Ok(())
    }

    /// Hands every Enter the server gives to this client to the listener, one after the other: the keyboards taken with one
    /// are let go before the next is waited for. Ends with the connection, or as it is told (`end_enter_wait`): an Enter
    /// grabbed by then, on another connection opened since too, would have nobody to wait for it.
    fn enter_loop(self: &Arc<Self>, api: &dyn X11Api, ended: &Event) {
        while let Some(press) = api.wait_enter() {
            self.enter_pressed(api, press);
            let hold = lock(&self.hold);
            drop(self.hold_changed.wait_while(hold, |hold| hold.taken_by_enter).unwrap_or_else(PoisonError::into_inner));
        }
        let mut grabbed = lock(&self.enter_grabbed);
        api.ungrab_enter();
        *grabbed = false;
        ended.set();
    }

    /// An Enter was pressed with the word before it still to be decided, and the keyboards were taken with it. The keys typed
    /// before it reach the listener first; the Enter follows them marked `deferred`, and waits with all that is typed behind
    /// it until the engine answers it (`complete_enter`), or the watchdog does. A correction under way goes on under the same
    /// hold.
    fn enter_pressed(self: &Arc<Self>, api: &dyn X11Api, pressed: HeldKey) {
        let press = self.enter_event(api, pressed);
        let kept = {
            // At once: a correction that ends its hold meanwhile either finds the Enter in it and leaves it on (`end_hold`), or
            // finds another hold begun and leaves that alone (`let_go`).
            let mut hold = lock(&self.hold);
            if !hold.guarded || hold.broken {
                hold.begin();
            }
            hold.taken_by_enter = true;
            hold.keep(&press, pressed, Vec::new())
        };
        if !kept {
            return;
        }
        let watched = self.keyboards_taken(api).inspect_err(|error| logsetup::warning(LOGGER, &error.to_string()));
        // An Enter nobody watches over has gone to its window already.
        self.tell_of_enter(api, KeyEvent { deferred: watched.is_ok(), ..press });
    }

    /// An Enter taken from the window, as the listener is to be told of it.
    fn enter_event(&self, api: &dyn X11Api, pressed: HeldKey) -> KeyEvent {
        let window = self.window_in_front(api).map_or(0, |focus| focus.window);
        let state = api.xkb_state().map_or(0, |state| u16::from(state.mods) | u16::from(state.group) << XKB_GROUP_STATE_SHIFT);
        KeyEvent { deferred: true, window, ..self.key_event(api, true, pressed.keycode, state, pressed.time) }
    }

    /// The listener is told of the Enter once every key before it has reached it. The grab was for one Enter: with it left
    /// standing, the repeats of one held on would come here too.
    fn tell_of_enter(&self, api: &dyn X11Api, press: KeyEvent) {
        self.leave_enter();
        self.record_barrier(api);
        self.tell(press);
    }

    /// Where among the keys the keyboards sent an Enter was pressed that may be kept back: with no modifier down but those of
    /// `X11_ENTER_MODIFIERS` and the locks.
    fn enter_among(&self, api: &dyn X11Api, keys: &[HeldKey]) -> Option<usize> {
        let mut down = api.keys_down()?;
        keys.iter().position(|key| {
            let name = self.key_name(api, key.keycode);
            if key.pressed && !key.repeat && ENTER_KEY_NAMES.contains(&name.as_str()) {
                return down.iter().all(|keycode| !ENTER_CHORD_BREAKERS.contains(&self.key_name(api, *keycode).as_str()));
            }
            down.retain(|keycode| *keycode != key.keycode);
            if key.pressed {
                down.push(key.keycode);
            }
            false
        })
    }

    /// The listener is told of a key RECORD does not bring.
    fn tell(&self, event: KeyEvent) {
        let listener = lock(&self.listener).clone();
        if let Some(listener) = listener {
            listener(event);
        }
    }

    /// Before text is typed ahead of a kept Enter: whatever the user still held as it was pressed goes up on the core
    /// keyboard, which gets nothing from the keyboards themselves meanwhile. A key of the word typed again would go nowhere
    /// (`php.` and Enter with the full stop still down), and under the Shift of Shift+Enter the correction came out in
    /// capitals. The release of a key that types is the user's own for the engine: the one the hold has is left out of the
    /// replay. Of Shift and Ctrl the engine is told nothing, as they go down again ahead of the Enter (`type_enter`). A lock
    /// key stays as it is: pressed again, it would turn over.
    fn lift_keys(&self, api: &dyn X11Api) -> Result<(), X11Error> {
        if lock(&self.hold).enter.is_none() {
            return Ok(());
        }
        let chord: Vec<u8> = X11_PASTE_MODIFIER_KEYS.iter().flat_map(|(_, keysyms)| keysyms).map(|keysym| api.keycode_for_keysym(*keysym)).collect();
        let down = Self::core_down(api)?;
        let releases = |keycodes: &dyn Fn(u8) -> bool| down.iter().filter(|keycode| keycodes(**keycode)).map(|keycode| (false, *keycode)).collect::<Vec<_>>();
        let typing = releases(&|keycode| !MODIFIER_KEYS.contains(&self.key_name(api, keycode).as_str()));
        let modifiers = releases(&|keycode| chord.contains(&keycode));
        self.fake(api, &typing)?;
        self.expect(&[&modifiers]);
        if let Err(error) = self.fake(api, &modifiers) {
            self.forget_expected();
            return Err(error);
        }
        let mut hold = lock(&self.hold);
        hold.xtest_down.retain(|keycode| !typing.iter().chain(&modifiers).any(|(_, up)| up == keycode));
        hold.lifted.extend(modifiers.into_iter().map(|(_, keycode)| keycode));
        Ok(())
    }

    /// The kept Enter goes to its window, or is dropped (`deliver`): the modifiers let go of for the correction before it go
    /// down again (`lift_keys`), then the Enter does. Neither is let go of here: the release is the user's own, and either
    /// the hold has it or the key is still held, and an Enter held on repeats as it does without KeySwitch. A window that
    /// came to the front meanwhile gets no Enter pressed for another one.
    fn type_enter(&self, api: &dyn X11Api, enter: &KeptEnter, deliver: bool) -> Result<i32, X11Error> {
        let window = self.window_in_front(api).map_or(0, |focus| focus.window);
        let elsewhere = deliver && enter.press.window != window;
        let mut keys = std::mem::take(&mut lock(&self.hold).lifted);
        if deliver && !elsewhere {
            let keycode = enter.press.keycode.low::<u8>();
            self.make_way(api, keycode, &api.keys_down().unwrap_or_default())?;
            keys.push(keycode);
        } else {
            self.tell(KeyEvent { pressed: false, deferred: false, window: 0, ..enter.press.clone() });
        }
        let events: Vec<(bool, u8)> = keys.iter().map(|keycode| (true, *keycode)).collect();
        {
            let mut hold = lock(&self.hold);
            hold.xtest_down.retain(|keycode| !keys.contains(keycode));
            hold.xtest_down.extend(keys);
        }
        self.expect(&[&events]);
        if let Err(error) = self.fake(api, &events) {
            self.forget_expected();
            return Err(error);
        }
        // The keys behind the Enter are typed by what the server says is down.
        Self::keys_taken(api, &events);
        if !lock(&self.key_gap).is_zero() {
            thread::sleep(Duration::from_millis(INPUT_METHOD_ENTER_SETTLE_MS));
        }
        if elsewhere { Err(failed("Enter не передан: место ввода изменилось")) } else { Ok(events.len().to::<i32>()) }
    }

    /// Waits until the core keyboard has down the keys just pressed through XTest: at once as a rule. A desktop that switches
    /// the layout freezes the keyboard for a moment (GNOME Shell's `holdKeyboard`), and what is typed meanwhile waits in the
    /// server: asked right then, it said that Enter was up, and an Enter held on was let go after one line break.
    fn keys_taken(api: &dyn X11Api, pressed: &[(bool, u8)]) {
        let deadline = Instant::now() + Duration::from_millis(DESKTOP_GROUP_WAIT_MS);
        while api.keys_down().is_some_and(|down| pressed.iter().any(|(_, keycode)| !down.contains(keycode))) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(DESKTOP_GROUP_POLL_MS));
        }
    }

    /// `complete_action`: the Enter the keyboards were taken with goes to its window (`deliver`), or is dropped, and the
    /// keyboards go after it with everything typed behind it. An Enter the watchdog has given to the window already is only
    /// the end of its hold.
    fn complete_enter(&self, deliver: bool, released: Released) -> Result<i32, X11Error> {
        let _inject_inner = lock(&self.inject_lock);
        let enter = {
            let mut hold = lock(&self.hold);
            hold.guarded = false;
            hold.enter.take()
        };
        let (Some(enter), Some(api)) = (enter, self.api()) else { return Ok(0) };
        self.let_go(&*api, Some((enter, deliver)), released)
    }

    /// Lets go of `keycode` on the core keyboard if it is among the keys `down` there: a key the grab took is down for the
    /// server until the user lets it go, and an answer that comes before that typed it into nowhere, as the server drops a
    /// press of a key it has down. The release is the user's own for the engine, as the one that will not come any more.
    fn make_way(&self, api: &dyn X11Api, keycode: u8, down: &[u8]) -> Result<(), X11Error> {
        if down.contains(&keycode) { self.fake(api, &[(false, keycode)]) } else { Ok(()) }
    }

    /// `complete_action`: a paste the grab took goes to the window now (`deliver`), or is dropped. A modifier it was pressed
    /// with and let go of since goes down before it and up after it; one still down is down for the window already. Its
    /// keys come back through RECORD as the backend's.
    fn complete_paste(&self, deliver: bool) -> Result<i32, X11Error> {
        let Some((keycode, modifiers)) = lock(&self.paste_owed).take().filter(|_| deliver) else { return Ok(0) };
        let Some(api) = self.api() else { return Ok(0) };
        // The grabs go first, or the paste typed would come back to KeySwitch.
        self.want_paste(false);
        let _guard = lock(&self.inject_lock);
        let down = api.keys_down().unwrap_or_default();
        let around: Vec<u8> = X11_PASTE_MODIFIER_KEYS
            .iter()
            .filter(|(modifier, keysyms)| {
                modifiers & modifier != 0 && !keysyms.iter().any(|keysym| down.contains(&api.keycode_for_keysym(*keysym)))
            })
            .map(|(_, keysyms)| api.keycode_for_keysym(keysyms[0]))
            .collect();
        self.make_way(api.as_ref(), keycode, &down)?;
        let mut events: Vec<(bool, u8)> = around.iter().map(|modifier| (true, *modifier)).collect();
        events.extend([(true, keycode), (false, keycode)]);
        events.extend(around.iter().rev().map(|modifier| (false, *modifier)));
        self.expect(&[&events]);
        if let Err(error) = self.fake(api.as_ref(), &events) {
            self.forget_expected();
            return Err(error);
        }
        api.flush();
        Ok(events.len().to::<i32>())
    }

    /// `complete_action`: a Tab the grab took goes to the window now (`deliver`), or is dropped; its own keys come back
    /// through RECORD as the backend's.
    fn complete_tab(&self, deliver: bool) -> Result<i32, X11Error> {
        if !self.tab_owed.swap(false, Ordering::SeqCst) || !deliver {
            return Ok(0);
        }
        let Some(api) = self.api() else { return Ok(0) };
        // The grab goes first, or the Tab typed would come back to KeySwitch.
        self.want_tab(false);
        let _guard = lock(&self.inject_lock);
        let keycode = api.keycode_for_keysym(TAB_KEYSYM);
        self.make_way(api.as_ref(), keycode, &api.keys_down().unwrap_or_default())?;
        let events = [(true, keycode), (false, keycode)];
        self.expect(&[&events]);
        if let Err(error) = self.fake(api.as_ref(), &events) {
            self.forget_expected();
            return Err(error);
        }
        api.flush();
        Ok(2)
    }

    /// Whether a key can change the text of the field or where its caret is: a character (a space, Return and Tab among
    /// them, Ctrl+V too), BackSpace, a key that moves the caret or deletes. Pause, a modifier or a function key does neither.
    fn edits(character: &str, key_name: &str) -> bool {
        !character.is_empty() || key_name == BACKSPACE_KEY_NAME || NAVIGATION_KEYS.contains(&key_name)
    }

    fn character_for_keycode(&self, api: &dyn X11Api, keycode: u8, group: usize, state: u16) -> String {
        let shift = u32::from(state) & SHIFT_MASK != 0;
        let caps = u32::from(state) & LOCK_MASK != 0;
        let mut keysym = api.keysym(keycode, group.low::<u8>(), u8::from(shift));
        if keysym == 0 {
            // Common keys such as Space often have only group 0 in XKB. Direct indexing returns NoSymbol for RU; the actual
            // key lookup applies the key's group fallback, just as the editor does.
            let lookup_state = (state & !(XKB_GROUP_STATE_MASK << XKB_GROUP_STATE_SHIFT))
                | ((group.low::<u16>() & XKB_GROUP_STATE_MASK) << XKB_GROUP_STATE_SHIFT);
            match api.lookup_keysym(keycode, lookup_state) {
                Some(resolved) => keysym = resolved,
                None => return String::new(),
            }
        }
        let codepoint = keysym_to_utf32(keysym);
        if codepoint == 0 {
            return String::new();
        }
        let Some(base) = char::from_u32(codepoint) else { return String::new() };
        let mut character = base.to_string();
        if caps && pystr::isalpha(&character) {
            character = if shift { pystr::lower(&character) } else { pystr::upper(&character) };
        }
        if pystr::isprintable(&character) || character == "\t" || character == "\n" { character } else { String::new() }
    }

    fn key_name(&self, api: &dyn X11Api, keycode: u8) -> String {
        crate::keysym_names::keysym_name(api.keysym(keycode, 0, 0)).unwrap_or_default()
    }

    fn consume_expected(&self, pressed: bool, keycode: u8) -> bool {
        let mut expected = lock(&self.expected);
        if !expected.queue.is_empty() && Instant::now() > expected.deadline {
            expected.queue.clear();
        }
        if expected.queue.front() == Some(&(pressed, keycode)) {
            expected.queue.pop_front();
            return true;
        }
        false
    }

    fn current_group(&self) -> i32 {
        self.api().and_then(|api| api.xkb_state()).map_or(-1, |state| i32::from(state.group))
    }

    fn focused_window(&self) -> Option<FocusInfo> {
        let api = self.api()?;
        self.window_in_front(&*api)
    }

    /// The window that has the keyboard as `api` is asked.
    fn window_in_front(&self, api: &dyn X11Api) -> Option<FocusInfo> {
        let focus = api.input_focus()?;
        if focus == 0 || focus == 1 {
            // None or PointerRoot: nobody has the focus.
            return None;
        }
        let (window, own) = self.client_window(api, focus);
        Some(FocusInfo { window: i64::from(window), own, isolated_layout: false })
    }

    /// The window the user works in while `focus` has the keyboard, and whether it is one of ours. A toolkit gives the focus
    /// now to the top-level window, now to a child of it that carries no properties of its own: GTK 4 in Cinnamon moves it
    /// from one to the other when the layout is switched, and the word being typed must not be dropped as if the user had
    /// gone to another window. The window is the nearest of `focus` and its parents that names its program by
    /// `_NET_WM_PID` or `WM_CLASS`, or `focus` itself when none does. Both answers are cached by `focus`.
    fn client_window(&self, api: &dyn X11Api, focus: u32) -> (u32, bool) {
        if let Some(cached) = lock(&self.focus_windows).get(&focus) {
            return *cached;
        }
        let mut client = focus;
        let mut current = focus;
        for _ in 0..MAX_WINDOW_ANCESTOR_DEPTH {
            if api.window_pid(current) != 0 || api.class_hint(current).is_some() {
                client = current;
                break;
            }
            match api.parent_window(current) {
                Some(parent) if parent != 0 && parent != current => current = parent,
                _ => break,
            }
        }
        let answer = (client, Self::process_id_of(api, focus) == std::process::id());
        let mut windows = lock(&self.focus_windows);
        if windows.len() >= MAX_TRACKED_FOCUS_WINDOWS {
            windows.clear();
        }
        windows.insert(focus, answer);
        answer
    }

    fn window_process_id(&self, window: i64) -> u32 {
        match (self.api(), u32::try_from(window)) {
            (Some(api), Ok(window)) => Self::process_id_of(&*api, window),
            _ => 0,
        }
    }

    /// `_NET_WM_PID` of the client owning `window` (GTK sets it). Toolkits give the focus to a child window that carries no
    /// properties of its own, so the search walks up a bounded number of parents.
    fn process_id_of(api: &dyn X11Api, window: u32) -> u32 {
        let mut current = window;
        for _ in 0..MAX_WINDOW_ANCESTOR_DEPTH {
            let process_id = api.window_pid(current);
            if process_id != 0 {
                return process_id;
            }
            match api.parent_window(current) {
                Some(parent) if parent != 0 && parent != current => current = parent,
                _ => return 0,
            }
        }
        0
    }

    fn active_application(&self) -> String {
        let Some(api) = self.api() else { return String::new() };
        let Some(mut current) = api.input_focus() else { return String::new() };
        for _ in 0..MAX_WINDOW_ANCESTOR_DEPTH {
            if current == 0 {
                break;
            }
            if let Some((resource_name, class_name)) = api.class_hint(current) {
                return if class_name.is_empty() { resource_name } else { class_name };
            }
            match api.parent_window(current) {
                Some(parent) if parent != 0 && parent != current => current = parent,
                _ => break,
            }
        }
        String::new()
    }

    fn switch_group(&self, group: i32) -> Result<(), X11Error> {
        if group < 0 || group.to::<usize>() >= self.group_count {
            return Err(failed(format!("Неизвестная группа раскладки {group}")));
        }
        let _inject_inner = lock(&self.inject_lock);
        self.lock_layout(group, "Не удалось переключить XKB-группу на ")
    }

    /// `lock_to` with nothing sent after it.
    fn lock_layout(&self, group: i32, message: &str) -> Result<(), X11Error> {
        let Some(api) = self.api() else { return Err(failed("X11 backend не запущен")) };
        self.lock_to(&*api, group, message)?;
        api.flush();
        Ok(())
    }

    /// A thread the system refused: nothing runs, and the connection goes.
    fn spawn_failed(&self, error: &io::Error) -> X11Error {
        self.running.store(false, Ordering::SeqCst);
        self.close();
        failed(format!("Не удалось запустить поток XRecord: {error}"))
    }

    /// The end of the capture for an Enter: none is taken any more, and one still kept goes to its window.
    fn stop_enters(&self) {
        self.leave_enter();
        if lock(&self.hold).enter.is_some()
            && let Err(error) = self.complete_enter(true, Released::All)
        {
            logsetup::warning(LOGGER, &format!("Придержанный Enter не набран: {error}"));
        }
        let waiting = lock(&self.enter_thread).take();
        if let (Some(ended), Some(api)) = (waiting, self.api()) {
            api.end_enter_wait();
            ended.wait(Duration::from_secs_f64(KEYBOARD_LISTENER_STOP_TIMEOUT_SECONDS));
        }
    }

    fn stop(&self) {
        self.stop_enters();
        let context = *lock(&self.context);
        if self.running.load(Ordering::SeqCst)
            && context != 0
            && let Some(api) = self.api()
        {
            self.running.store(false, Ordering::SeqCst);
            api.record_disable(context);
            api.sync();
        }
        let worker = lock(&self.thread).take();
        if let Some((handle, done)) = worker {
            if handle.thread().id() == thread::current().id() {
                return;
            }
            if done.wait(Duration::from_secs_f64(KEYBOARD_LISTENER_STOP_TIMEOUT_SECONDS)) {
                let _ = handle.join();
            }
        }
    }

    fn close(&self) {
        self.stop();
        let context = std::mem::take(&mut *lock(&self.context));
        let api = lock(&self.api).take();
        if let Some(api) = api {
            if context != 0 {
                api.record_free(context);
            }
            api.flush();
        }
    }

    /// The keys that type each character in each layout group, without Caps Lock: plain before shifted, the lowest keycode
    /// first (the main keys come before the keypad).
    fn typing_tables(&self, api: &dyn X11Api) -> Vec<HashMap<char, KeyChoice>> {
        let mut tables: Vec<HashMap<char, KeyChoice>> = vec![HashMap::new(); self.group_count];
        for keycode in X11_MIN_KEYCODE..=X11_MAX_KEYCODE {
            for (group, table) in tables.iter_mut().enumerate() {
                for shifted in [false, true] {
                    let character = self.character_for_keycode(api, keycode, group, if shifted { SHIFT_MASK.low::<u16>() } else { 0 });
                    let mut chars = character.chars();
                    if let (Some(only), None) = (chars.next(), chars.next()) {
                        table.entry(only).or_insert((i64::from(keycode), shifted));
                    }
                }
            }
        }
        tables
    }

    /// The key the tables name for `letter` in `group`, as RECORD would bring its press (`InputBackend::letter_key`).
    fn letter_key(&self, group: i32, letter: char) -> Option<KeyEvent> {
        let api = self.api()?;
        let &(keycode, shifted) = self.typing_tables(&*api).get(usize::try_from(group).ok()?)?.get(&letter)?;
        let (keycode, state) = (keycode.low::<u8>(), if shifted { SHIFT_MASK } else { 0 });
        Some(KeyEvent {
            pressed: true,
            keycode: u32::from(keycode),
            key_name: self.key_name(&*api, keycode),
            character: letter.to_string(),
            characters: (0..self.group_count).map(|candidate| self.character_for_keycode(&*api, keycode, candidate, state.low::<u16>())).collect(),
            group,
            state,
            ..KeyEvent::default()
        })
    }

    fn fake(&self, api: &dyn X11Api, events: &[(bool, u8)]) -> Result<(), X11Error> {
        let gap = *lock(&self.key_gap);
        let left = |sent: &Mutex<Option<Instant>>, rest: Duration| lock(sent).and_then(|sent| rest.checked_sub(sent.elapsed())).unwrap_or_default();
        for &(pressed, keycode) in events {
            // The keys go together without an input method, and none of them is looked at.
            let letter = if pressed && !gap.is_zero() { self.types_a_letter(api, keycode) } else { None };
            let mut remaining = left(&self.last_keys, gap);
            if letter == Some(true) {
                remaining = remaining.max(left(&self.last_without_letter, Duration::from_millis(INPUT_METHOD_LETTER_SETTLE_MS)));
            }
            if !remaining.is_zero() {
                // The key before reaches the server first, and the input method has it before this one comes.
                api.sync();
                thread::sleep(remaining);
            }
            if !api.fake_key(pressed, keycode) {
                return Err(failed(format!("XTest отклонил keycode {keycode}")));
            }
            let now = Instant::now();
            *lock(&self.last_keys) = Some(now);
            if letter == Some(false) {
                *lock(&self.last_without_letter) = Some(now);
            }
            self.step();
        }
        Ok(())
    }

    /// Whether a key types a letter in one of the layouts; None for a modifier, which types nothing. The window gets a letter as text from the
    /// input method and any other key back as a key (`INPUT_METHOD_LETTER_SETTLE_MS`).
    fn types_a_letter(&self, api: &dyn X11Api, keycode: u8) -> Option<bool> {
        if MODIFIER_KEYS.contains(&self.key_name(api, keycode).as_str()) {
            return None;
        }
        Some((0..self.group_count).any(|group| pystr::isalpha(&self.character_for_keycode(api, keycode, group, 0))))
    }

    fn desktop(&self) -> Option<Arc<dyn DesktopLayouts>> {
        lock(&self.desktop).clone()
    }

    /// Locks the group: through the desktop that keeps it, once the server shows it there, and directly otherwise.
    fn lock_to(&self, api: &dyn X11Api, group: i32, message: &str) -> Result<(), X11Error> {
        let wanted = group.low::<u8>();
        if let Some(desktop) = self.desktop() {
            // The group shown already is not asked for again: each switch holds the keys after it back.
            if api.xkb_state().is_some_and(|state| state.group == wanted) {
                return Ok(());
            }
            // Cinnamon switches the IBus engine with the layout: keys sent just before were lost or came out in the next
            // layout (`ghbdtn,` became `ghbdtnб` and `,` on Linux Mint 22.3).
            let sent = *lock(&self.last_keys);
            if let Some(remaining) = sent.and_then(|sent| Duration::from_millis(DESKTOP_SWITCH_SETTLE_MS).checked_sub(sent.elapsed())) {
                self.wait_with_the_user(api, remaining)?;
            }
            self.step();
            let shown = desktop.activate(wanted) && Self::group_shown(api, wanted);
            self.step();
            if shown {
                // And keys sent just after: the first BackSpace of a correction was lost (`cj` came out `cсо`).
                self.wait_with_the_user(api, desktop.engine_settle())?;
                self.rearm_expected();
                return Ok(());
            }
            self.rearm_expected();
        }
        if api.lock_group(wanted) { Ok(()) } else { Err(failed(format!("{message}{group}"))) }
    }

    /// Waits `span`, and meanwhile lets go of keys as the user does (`let_go_with_the_user`).
    fn wait_with_the_user(&self, api: &dyn X11Api, span: Duration) -> Result<(), X11Error> {
        let until = Instant::now() + span;
        loop {
            self.let_go_with_the_user(api)?;
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            thread::sleep(left.min(Duration::from_millis(HOLD_SETTLE_POLL_MS)));
        }
    }

    /// Lets go through XTest each key the user has let go of since the hold began and the core keyboard still has down: one typed
    /// right before the hold, whose release the grab took, or one the replay typed again. The server repeats such a key into the
    /// window after half a second, and a desktop takes as long for a change of the layout: the letter typed right after an English
    /// word came out as `нннна` where the layout went back behind it (GNOME 46 on Xorg). A modifier does not repeat, and one down
    /// through XTest may be another program's (the Shift of a remote-control tool): of those only the replay's own goes, and not where
    /// the hold has its release behind the keys typed under it (`Hold::held_from_before`). A key
    /// that is up is left alone, it may be one the correction is still to press (`keep_held`).
    fn let_go_with_the_user(&self, api: &dyn X11Api) -> Result<(), X11Error> {
        let (grabbed, replayed, held) = {
            let hold = lock(&self.hold);
            (hold.grabbed, hold.xtest_down.clone(), hold.held_from_before.clone())
        };
        if !grabbed && replayed.is_empty() {
            return Ok(());
        }
        // Asked first: a key let go between the two answers is up on the core keyboard as well, and its release goes nowhere.
        let core = Self::core_down(api)?;
        let Some(physical) = api.physical_keys_down() else { return Ok(()) };
        let types = |keycode: u8| !MODIFIER_KEYS.contains(&self.key_name(api, keycode).as_str());
        let let_go: Vec<(bool, u8)> = core
            .into_iter()
            .filter(|keycode| !physical.contains(keycode) && !held.contains(keycode) && (replayed.contains(keycode) || grabbed && types(*keycode)))
            .map(|keycode| (false, keycode))
            .collect();
        lock(&self.hold).xtest_down.retain(|keycode| !let_go.contains(&(false, *keycode)));
        self.fake(api, &let_go)?;
        api.flush();
        Ok(())
    }

    /// The keys that type each sign of `literal` in `group` itself, when there are such keys for all of them.
    fn signs_in_group(&self, api: &dyn X11Api, literal: &[&KeyEvent], group: i32) -> Option<Vec<(bool, u8)>> {
        let tables = self.typing_tables(api);
        let table = tables.get(group.to::<usize>())?;
        let shift_keycode = api.keycode_for_keysym(SHIFT_L_KEYSYM);
        let mut events = Vec::new();
        for stroke in literal {
            let mut characters = stroke.character.chars();
            let (Some(sign), None) = (characters.next(), characters.next()) else {
                return None;
            };
            let &(keycode, shifted) = table.get(&sign)?;
            if shifted {
                events.push((true, shift_keycode));
            }
            events.push((true, keycode.low::<u8>()));
            events.push((false, keycode.low::<u8>()));
            if shifted {
                events.push((false, shift_keycode));
            }
        }
        Some(events)
    }

    /// Whether the server shows the group within `DESKTOP_GROUP_WAIT_MS`: the desktop locks it through its own connection,
    /// and keys sent before that would be typed in the group before it.
    fn group_shown(api: &dyn X11Api, group: u8) -> bool {
        let deadline = Instant::now() + Duration::from_millis(DESKTOP_GROUP_WAIT_MS);
        loop {
            if api.xkb_state().is_some_and(|state| state.group == group) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(DESKTOP_GROUP_POLL_MS));
        }
    }

    /// How long keys sent are waited for to come back.
    fn expected_span(count: usize) -> Duration {
        Duration::from_secs_f64(MIN_INJECTION_DEADLINE_SECONDS.max(count.to::<f64>() * INJECTION_SECONDS_PER_EVENT))
    }

    fn expect(&self, sequences: &[&[(bool, u8)]]) {
        let total: usize = sequences.iter().map(|sequence| sequence.len()).sum();
        let mut expected = lock(&self.expected);
        for sequence in sequences {
            expected.queue.extend(sequence.iter().copied());
        }
        expected.deadline = Instant::now() + Self::expected_span(total);
    }

    /// The keys still expected are waited for again from now: a switch through the desktop takes its own time before they are
    /// sent (two calls of up to `CINNAMON_DBUS_CALL_TIMEOUT_MS` and the waits around them), and past the deadline the
    /// backend's own keys came back as the user's typing.
    fn rearm_expected(&self) {
        let mut expected = lock(&self.expected);
        let deadline = Instant::now() + Self::expected_span(expected.queue.len());
        expected.deadline = expected.deadline.max(deadline);
    }

    fn forget_expected(&self) {
        lock(&self.expected).queue.clear();
    }

    /// Whether the user pressed a key or a mouse button after the newest key an expansion knows (`AroundText::known`).
    /// X11 holds no key back: such a key is in the window already, and the Backspaces would erase it instead of the
    /// abbreviation. The server's clock wraps, so a time is newer by a difference that is positive as a signed number.
    fn typed_after(&self, known: Option<u32>) -> bool {
        let last = *lock(&self.last_typed);
        last.zip(known).is_some_and(|(last, known)| last.wrapping_sub(known).bits::<i32>() > 0)
    }

    /// Whether an expansion may erase its abbreviation now; the caller holds `inject_lock`. It goes as a correction does: the
    /// keys an earlier hold left down on the XTEST device are let go first (`settle_xtest`), or a Shift the user let go since
    /// would drop the Shift of a capital of the text, and nothing is erased once input came past the hold (`hold_lost`) or a
    /// key came after the newest one the expansion knows (`typed_after`). A key typed after the abbreviation and still down is
    /// let go (`release_lingering`): the same letter in the text, the V of the paste and the key itself were lost under it.
    /// Gives the server to the expansion from that look on (`server_grab`).
    fn may_erase<'a>(&self, api: &'a dyn X11Api, around: &AroundText<'_>) -> Result<Option<ServerGrab<'a>>, X11Error> {
        self.settle_xtest(api)?;
        self.lift_keys(api).map_err(|error| refused(error.to_string()))?;
        self.release_lingering(api, around.typed).map_err(|error| refused(error.to_string()))?;
        let alone = self.server_grab(api);
        self.hold_lost_by_now(api, "Подстановка отменена, текст не тронут")
            .map_err(|error| if matches!(error, BackendError::Overtaken(_)) { error } else { refused(error.to_string()) })?;
        if self.typed_after(around.known) {
            return Err(overtaken(X11_KEYS_TYPED_MEANWHILE));
        }
        Ok(alone)
    }

    /// Takes the physical keyboards for a correction (see the module's comment) and waits for the keys typed before to reach
    /// the listener. A hold in place goes on, with the keys it has: a correction that input came past is tried again under
    /// it, and only that input is counted anew.
    fn hold(self: &Arc<Self>) -> Result<(), X11Error> {
        let Some(api) = self.api() else { return Ok(()) };
        let held = {
            let mut hold = lock(&self.hold);
            let held = hold.guarded;
            if !held {
                hold.begin();
            }
            held
        };
        if held {
            self.step();
        } else {
            self.take_keyboards(&*api)?;
        }
        // A key the server took just before the grab is on its way to the listener: the engine collects it as typed after
        // the word only once it is there.
        let input = self.record_barrier(&*api);
        lock(&self.hold).baseline = input;
        Ok(())
    }

    /// Takes the keyboards for the hold just begun. Keyboards the server does not give (another client holds them, no
    /// XInput 2) stay with the windows: then the correction does not erase text once input has come past it (`hold_lost`).
    fn take_keyboards(self: &Arc<Self>, api: &dyn X11Api) -> Result<(), X11Error> {
        match api.grab_keyboards() {
            Ok(0) => Ok(()),
            Ok(_) => self.keyboards_taken(api),
            Err(error) => {
                // Said once: a server without XInput 2 answers so at every correction.
                if std::mem::replace(&mut *lock(&self.grab_refusal), error.clone()) != error {
                    logsetup::warning(LOGGER, &format!("Клавиатуры не придержаны на время замены: {error}"));
                }
                Ok(())
            }
        }
    }

    /// The keyboards are held from now on, and a watchdog looks after them: one for a hold, whoever took the keyboards first,
    /// a correction or an Enter.
    fn keyboards_taken(self: &Arc<Self>, api: &dyn X11Api) -> Result<(), X11Error> {
        let (generation, replayed) = {
            let mut hold = lock(&self.hold);
            if std::mem::replace(&mut hold.grabbed, true) {
                return Ok(());
            }
            (hold.generation, hold.xtest_down.clone())
        };
        let mut modifiers = replayed;
        modifiers.retain(|keycode| MODIFIER_KEYS.contains(&self.key_name(api, *keycode).as_str()));
        if !modifiers.is_empty() {
            let physical = api.physical_keys_down().unwrap_or_default();
            modifiers.retain(|keycode| physical.contains(keycode));
            self.of_hold(generation, &|hold| hold.held_from_before.clone_from(&modifiers));
        }
        let shared = self.clone();
        let watchdog = thread::Builder::new().name("keyswitch-hold".to_owned()).spawn(move || shared.watch_hold(generation));
        watchdog.map(drop).map_err(|error| self.unwatched_hold(api, &error))
    }

    /// A hold no watchdog thread looks after is not kept: the keyboards go at once, with what they held, and the correction
    /// fails.
    fn unwatched_hold(&self, api: &dyn X11Api, error: &io::Error) -> X11Error {
        let _inject_inner = lock(&self.inject_lock);
        let enter = {
            let mut hold = lock(&self.hold);
            hold.guarded = false;
            hold.enter.take()
        };
        let lost = self.let_go(api, enter.map(|enter| (enter, true)), Released::All).err().map_or_else(String::new, |replay| format!("; придержанные клавиши не набраны: {replay}"));
        failed(format!("Не удалось запустить сторож удержания клавиатур: {error}{lost}"))
    }

    /// The correction under way took a step: the watchdog waits again.
    fn step(&self) {
        let mut hold = lock(&self.hold);
        if hold.grabbed {
            hold.progress = Some(Instant::now());
        }
    }

    /// Waits until hold `generation` has taken no step for `idle` while no thread is inside the backend, and gives the lock
    /// that keeps them out, with the hold marked broken. A correction thread inside the backend holds `inject_lock` and takes
    /// a step when its typing or its wait for the desktop is done, each of them bounded: the watchdog acts on a correction
    /// that stopped outside, never on one that types. A thread inside that takes no step for `hard` is stuck all the same,
    /// in a wait nothing bounds: the keyboards go without the lock.
    fn stalled(&self, generation: u64, idle: Duration, hard: Duration) -> Stall<'_> {
        let mut hold = lock(&self.hold);
        loop {
            if !hold.grabbed || hold.generation != generation {
                return Stall::Ended;
            }
            let quiet = hold.progress.map_or(idle, |progress| progress.elapsed());
            let wait = match idle.checked_sub(quiet).filter(|left| !left.is_zero()) {
                Some(left) => left,
                None => match try_lock(&self.inject_lock) {
                    Some(inject_inner) => {
                        hold.broken = true;
                        return Stall::Free(inject_inner);
                    }
                    None if quiet >= hard => {
                        hold.broken = true;
                        return Stall::Stuck;
                    }
                    None => Duration::from_millis(HOLD_WATCHDOG_RETRY_MS),
                },
            };
            hold = self.hold_changed.wait_timeout(hold, wait).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// The watchdog of hold `generation`: lets the keyboards go when the correction takes no step for `hold_watchdog`, as the
    /// end of a correction does (`let_go`), and then looks after the keys the replay left down (`settle_after`).
    fn watch_hold(&self, generation: u64) {
        let idle = *lock(&self.hold_watchdog);
        let hard = *lock(&self.hold_watchdog_hard);
        match self.stalled(generation, idle, hard) {
            Stall::Ended => {}
            Stall::Free(_inject_inner) => self.give_up(&format!("Замена не продвигалась {} мс", idle.as_millis())),
            Stall::Stuck => self.give_up(&format!("Замена застряла внутри бэкенда на {} мс", hard.as_millis())),
        }
        self.settle_after(generation);
    }

    /// The watchdog lets the keyboards go, and says why.
    fn give_up(&self, why: &str) {
        logsetup::warning(LOGGER, &format!("{why}: клавиатуры отпущены сторожем"));
        // An Enter nobody has answered goes to its window with the word before it as typed.
        let enter = lock(&self.hold).enter.take();
        if let Some(api) = self.api()
            && let Err(error) = self.let_go(&*api, enter.map(|enter| (enter, true)), Released::All)
        {
            logsetup::warning(LOGGER, &format!("Придержанные клавиши не набраны: {error}"));
        }
    }

    /// After hold `generation`, a key the replay pressed while the user still held it is let go on the XTEST device once the
    /// keyboard has it up (`settle_xtest`), for `HOLD_SETTLE_WATCH_MS` at most: until then the server dropped a press of it
    /// typed through XTest by another program (a Shift of Onboard, of xdotool, of a remote-control tool). The next hold and
    /// the next correction take over from it.
    fn settle_after(&self, generation: u64) {
        let deadline = Instant::now() + *lock(&self.hold_settle_watch);
        loop {
            {
                let hold = lock(&self.hold);
                if hold.generation != generation || hold.xtest_down.is_empty() || Instant::now() >= deadline {
                    return;
                }
            }
            thread::sleep(Duration::from_millis(HOLD_SETTLE_POLL_MS));
            if let (Some(_inject_inner), Some(api)) = (try_lock(&self.inject_lock), self.api())
                && let Err(error) = self.settle_xtest(&*api)
            {
                logsetup::warning(LOGGER, &format!("Клавиши XTest после удержания не отпущены: {error}"));
                return;
            }
        }
    }

    /// An error, which says that `what` was cancelled, where the correction must not erase text: the watchdog let the
    /// keyboards go, or input that edits came past the hold since it began (`BackendError::Overtaken`: a key where nothing is
    /// held, one the grab could not take, typed through XTest by another program or on a keyboard it did not take, or a click,
    /// which may have moved the caret). Erased blindly, the text after the word would go instead of the word. A key that
    /// edits nothing (a second Pause, a modifier) does not stop it.
    fn hold_lost(&self, what: &str) -> Result<(), X11Error> {
        let hold = lock(&self.hold);
        if !hold.guarded {
            return Ok(());
        }
        if hold.broken {
            return Err(failed(format!("{what}: клавиатуры отпущены сторожем")));
        }
        if self.user_input.load(Ordering::SeqCst) != hold.baseline {
            return Err(overtaken(format!("{what}: пришёл ввод, который нельзя придержать")));
        }
        Ok(())
    }

    /// `hold_lost` as the last thing before text is erased: every key the server has taken by now is counted first, one still
    /// on its way to the listener too.
    fn hold_lost_by_now(&self, api: &dyn X11Api, what: &str) -> Result<(), X11Error> {
        if lock(&self.hold).guarded {
            self.record_barrier(api);
        }
        self.hold_lost(what)
    }

    /// The server to this correction alone, where nothing in it waits for another program: with an input method each key has
    /// to reach it before the next is sent, and a desktop that keeps the layout switches it with requests of its own. The
    /// caller asks nothing over another connection of KeySwitch until the grab is dropped (`physical_keys_down`).
    fn server_grab<'a>(&self, api: &'a dyn X11Api) -> Option<ServerGrab<'a>> {
        (self.desktop().is_none() && lock(&self.key_gap).is_zero()).then(|| {
            api.grab_server(true);
            ServerGrab(api)
        })
    }

    /// Ends the hold (`let_go`) and says how many events were typed for the user.
    fn release_hold(&self) -> Result<i32, X11Error> {
        let _inject_inner = lock(&self.inject_lock);
        self.end_hold()
    }

    /// `release_hold` for a caller that holds `inject_lock` already. The layout of a correction given up goes back first: the
    /// held keys are typed again in the one they were typed in. With an Enter still to be answered the hold goes on: the
    /// Enter comes after the correction, and what was typed behind it after the Enter.
    fn end_hold(&self) -> Result<i32, X11Error> {
        let (grabbed, lingering, layout) = {
            let mut hold = lock(&self.hold);
            if !hold.guarded {
                return Ok(0);
            }
            hold.guarded = hold.enter.is_some();
            // A watchdog that broke the hold lets the keyboards go itself. One that found the correction stuck does it without
            // `inject_lock`, and may still be at it as the correction comes back: let go here too, the held keys would be typed
            // by two threads at once.
            (hold.grabbed && !hold.broken && !hold.guarded, hold.lingering, hold.layout_before.take())
        };
        let restored = layout.map_or(Ok(()), |group| self.lock_layout(group, "Не удалось вернуть XKB-группу "));
        let outcome = self.api().filter(|_| grabbed).map_or(Ok(0), |api| self.let_go(&*api, None, Released::ToTheNextEnter));
        if lock(&self.hold).broken {
            return Err(failed("Клавиатуры отпущены сторожем до конца замены; проверьте текст в приложении"));
        }
        restored.and(outcome.map(|typed| typed + lingering))
    }

    /// Lets the keyboards go, for the end of a correction and for the watchdog alike; one thread does it at a time: every
    /// caller holds `inject_lock` but the watchdog of a stuck correction, and `release_hold` leaves to it a hold it broke.
    /// Keys the replay left down earlier and the keyboard has up are let go first; the held keys
    /// are typed again in rounds while the keyboards are still taken, the keys that came meanwhile in the next round; only
    /// then do they go. Let go first, a key the user let go at once had its release dropped by the server (it had no such key
    /// down), and the press typed after it repeated without end. The few keys that came between the last round and the
    /// release are typed last, and a key the keyboard has up by then is let go on the XTEST device. Says how many events
    /// reached the core keyboard, once the RECORD stream has brought them back.
    ///
    /// The Enter the hold went on for comes first, and whether it goes to its window (`type_enter`). An Enter pressed behind
    /// it, or while a correction was typed, may have a word before it to correct as well: a correction takes a third of a
    /// second where the desktop switches the layout, and the Enter after the last word of a message was pressed within it.
    /// It is kept back in its turn (`Released::ToTheNextEnter`), and the hold goes on.
    fn let_go(&self, api: &dyn X11Api, enter: Option<(KeptEnter, bool)>, released: Released) -> Result<i32, X11Error> {
        let (generation, by_enter) = {
            let hold = lock(&self.hold);
            (hold.generation, hold.taken_by_enter)
        };
        let mut outcome = self.settle_xtest(api);
        let mut entered = Ok(0);
        let mut sent = Vec::new();
        if let Some((enter, deliver)) = enter {
            entered = self.type_enter(api, &enter, deliver);
            sent = enter.behind;
        }
        for _ in 0..HOLD_RELEASE_ROUNDS {
            if outcome.is_err() {
                break;
            }
            let mut keys = std::mem::take(&mut sent);
            keys.extend(api.held_keys(by_enter));
            if keys.is_empty() {
                break;
            }
            let next = self.enter_among(api, &keys).filter(|_| released == Released::ToTheNextEnter);
            let behind = keys.split_off(next.map_or(keys.len(), |place| place + 1));
            let enter = keys.pop_if(|_| next.is_some());
            outcome = outcome.and_then(|typed| self.replay(api, &keys).map(|count| typed + count));
            if let Some(enter) = enter {
                let press = self.enter_event(api, enter);
                let kept = lock(&self.hold).keep(&press, enter, behind);
                if kept {
                    self.tell_of_enter(api, press);
                }
                return entered.and_then(|entered| outcome.map(|typed| typed + entered));
            }
        }
        // The keys typed again wait in the buffer of the connection that types them, and the keyboards go on another: they
        // reach the server first, or the user's next key came to the window ahead of them.
        api.sync();
        // An injection failure must never leave the keyboards taken. An Enter pressed on another keyboard by now, or as these go,
        // has begun a hold of its own.
        self.of_hold(generation, &|hold| {
            hold.grabbed = false;
            hold.held_from_before.clear();
        });
        api.ungrab_keyboards(by_enter);
        let outcome = outcome
            .and_then(|typed| self.replay(api, &api.held_keys(by_enter)).map(|count| typed + count))
            .and_then(|typed| self.settle_xtest(api).map(|count| typed + count));
        // Whatever the keyboards sent is read: the next Enter may be waited for.
        self.of_hold(generation, &|hold| hold.taken_by_enter = false);
        self.record_barrier(api);
        entered.and_then(|entered| outcome.map(|typed| typed + entered))
    }

    /// Changes hold `generation` and tells those who wait for it, unless another hold has begun since.
    fn of_hold(&self, generation: u64, change: &dyn Fn(&mut Hold)) {
        let mut hold = lock(&self.hold);
        if hold.generation == generation {
            change(&mut hold);
            self.hold_changed.notify_all();
        }
    }

    /// Types held keys again through XTest, in order, and says how many events went. The core keyboard takes a press of a key
    /// it has up and a release of a key it has down, and drops the rest (a press of a key held since before the hold, a
    /// release that came already): those are left out, they would never come back through RECORD. A repeat goes as the server
    /// sends one, a release and a press: two presses in a row give one (`T5` of the server probe), and a key held through
    /// the hold typed once.
    fn replay(&self, api: &dyn X11Api, keys: &[HeldKey]) -> Result<i32, X11Error> {
        if keys.is_empty() {
            return Ok(0);
        }
        let mut down = Self::core_down(api)?;
        let mut events = Vec::new();
        {
            let mut hold = lock(&self.hold);
            for key in keys {
                let keycode = key.keycode;
                let core = down.contains(&keycode);
                if key.repeat {
                    if core {
                        events.push((false, keycode));
                        events.push((true, keycode));
                        hold.xtest_down.retain(|other| *other != keycode);
                        hold.xtest_down.push(keycode);
                    }
                    continue;
                }
                if key.pressed == core {
                    continue;
                }
                hold.xtest_down.retain(|other| *other != keycode);
                if key.pressed {
                    down.push(keycode);
                    hold.xtest_down.push(keycode);
                } else {
                    down.retain(|other| *other != keycode);
                }
                events.push((key.pressed, keycode));
            }
        }
        self.fake(api, &events)?;
        Ok(events.len().to::<i32>())
    }

    /// The keys the core keyboard has down.
    fn core_down(api: &dyn X11Api) -> Result<Vec<u8>, X11Error> {
        api.keys_down().ok_or_else(|| failed("X-сервер не сообщил нажатые клавиши"))
    }

    /// Whether a Shift somebody holds is down on the core keyboard, which the windows read: on a keyboard, or through XTest by a
    /// remote-control tool that types what is typed on the other computer. One the replay left down is nobody's, and goes up before
    /// anything is typed (`settle_xtest`).
    fn shift_is_held(&self, api: &dyn X11Api) -> Result<bool, X11Error> {
        let shifts = [SHIFT_L_KEYSYM, SHIFT_R_KEYSYM].map(|keysym| api.keycode_for_keysym(keysym));
        let core = Self::core_down(api)?;
        let (replayed, held) = {
            let hold = lock(&self.hold);
            (hold.xtest_down.clone(), hold.held_from_before.clone())
        };
        let physical = api.physical_keys_down().unwrap_or_default();
        Ok(shifts.iter().any(|keycode| core.contains(keycode) && (physical.contains(keycode) || held.contains(keycode) || !replayed.contains(keycode))))
    }

    /// Lets go through XTest each key the replay pressed that is not down both on a physical keyboard and on the core one: the
    /// user let it go, or pressed it again into the next hold. The XTEST device still has it down and drops a later press of a
    /// modifier through XTest (the Shift of a capital), and when the user let it go before the press was typed, the core
    /// keyboard has it down and repeats it. Says how many of the releases reached the core keyboard: a release of a key it has
    /// up reaches no window.
    fn settle_xtest(&self, api: &dyn X11Api) -> Result<i32, X11Error> {
        let (pressed, held) = {
            let hold = lock(&self.hold);
            (hold.xtest_down.clone(), hold.held_from_before.clone())
        };
        if pressed.is_empty() {
            return Ok(0);
        }
        // Without the keyboards' own state nothing is let go: the next correction asks again.
        let Some(physical) = api.physical_keys_down() else { return Ok(0) };
        let core = Self::core_down(api)?;
        let stale: Vec<u8> = pressed.into_iter().filter(|keycode| !(physical.contains(keycode) || held.contains(keycode)) || !core.contains(keycode)).collect();
        lock(&self.hold).xtest_down.retain(|keycode| !stale.contains(keycode));
        let releases: Vec<(bool, u8)> = stale.iter().map(|keycode| (false, *keycode)).collect();
        self.fake(api, &releases)?;
        // Sent now: after a hold nothing else is (`settle_after`), and the key stayed down until the next correction.
        api.flush();
        Ok(stale.iter().filter(|keycode| core.contains(keycode)).count().to::<i32>())
    }

    /// Lets go through XTest each key typed after the word that the core keyboard still has down: the hold has its release,
    /// or the user still holds it. The server drops a press of a key it has down, and typed again after the word the key came
    /// out as nothing (`ghbdtn,` typed fast became `привт,` on GNOME 46). The release reaches the window and the listener as
    /// the user's own; the one the hold has is then left out of the replay. The next key is often down while the word before it
    /// is replaced: at a quick typist's speed (a key every 115 ms) one sentence in four lost a letter without it.
    fn release_lingering(&self, api: &dyn X11Api, late: &[KeyEvent]) -> Result<Vec<u8>, X11Error> {
        if late.is_empty() {
            return Ok(Vec::new());
        }
        let down = Self::core_down(api)?;
        let mut lingering: Vec<(bool, u8)> = Vec::new();
        for keycode in late.iter().map(|stroke| stroke.keycode.low::<u8>()) {
            if down.contains(&keycode) && !lingering.contains(&(false, keycode)) {
                lingering.push((false, keycode));
            }
        }
        self.fake(api, &lingering)?;
        lock(&self.hold).lingering += lingering.len().to::<i32>();
        Ok(lingering.into_iter().map(|(_, keycode)| keycode).collect())
    }

    /// The keys typed after the word, as they are typed again: a key let go first (`release_lingering`) that the user still
    /// holds goes down without its last release, while the keyboards are held. Released, it stayed up on the core keyboard, and the keyboard's own repeats
    /// of the key held on went nowhere: a key held through a correction typed one letter where it typed 30. The XTEST device
    /// then has it down until the keyboard lets it go (`settle_xtest`).
    fn keep_held(&self, api: &dyn X11Api, lingering: &[u8], late: &[(bool, u8)]) -> Vec<(bool, u8)> {
        let mut events = late.to_vec();
        // Without the grab no watchdog thread follows the key: let go on the keyboard before it is pressed again, it would stay
        // down and repeat without end.
        if lingering.is_empty() || !lock(&self.hold).grabbed {
            return events;
        }
        let physical = api.physical_keys_down().unwrap_or_default();
        for keycode in lingering.iter().copied().filter(|keycode| physical.contains(keycode)) {
            let last = events.iter().rposition(|event| *event == (false, keycode)).expect("every key typed after the word is typed as a tap");
            events.remove(last);
            let mut hold = lock(&self.hold);
            hold.xtest_down.retain(|other| *other != keycode);
            hold.xtest_down.push(keycode);
        }
        events
    }

    /// Waits until the RECORD stream has brought back a marker sent now, or one sent after it (by another thread: the watchdog
    /// lets the keyboards go on its own): every key the server took before it has reached the listener. A stream that does not
    /// bring it within `RECORD_MARKER_WAIT_MS` is not waited for longer. The numbers wrap, so a marker is as late as this one
    /// by a difference that is not negative as a signed number.
    ///
    /// Gives `user_input` as the marker came. A key right behind the marker is counted a moment before the listener has it:
    /// taken for one the engine knows of, it was missed by the engine and by `hold_lost` alike.
    fn record_barrier(&self, api: &dyn X11Api) -> u64 {
        if !self.running.load(Ordering::SeqCst) {
            return self.user_input.load(Ordering::SeqCst);
        }
        let marker = {
            let mut markers = lock(&self.markers);
            markers.sent = markers.sent.wrapping_add(1);
            markers.sent
        };
        api.send_marker(marker);
        let markers = lock(&self.markers);
        let wait = Duration::from_millis(RECORD_MARKER_WAIT_MS);
        let earlier = |markers: &mut Markers| markers.seen.wrapping_sub(marker).bits::<i32>() < 0;
        let (markers, timeout) = self.marker_seen.wait_timeout_while(markers, wait, earlier).unwrap_or_else(PoisonError::into_inner);
        let input = markers.input;
        drop(markers);
        if timeout.timed_out() {
            logsetup::warning(LOGGER, &format!("XRecord не вернул метку за {RECORD_MARKER_WAIT_MS} мс"));
            return self.user_input.load(Ordering::SeqCst);
        }
        input
    }

    /// The markers in requests of the control connection the RECORD stream brought: each a `NoOperation` with its number after
    /// the header.
    fn markers_seen(&self, data: &[u8]) {
        let mut offset = 0;
        let mut last = None;
        while let Some(header) = data.get(offset..offset + X11_REQUEST_HEADER_BYTES) {
            // The length counts the header too; a request is never shorter than it.
            let length = usize::from(u16::from_ne_bytes([header[2], header[3]])).max(1) * X11_REQUEST_UNIT_BYTES;
            if let (X11_NO_OPERATION_OPCODE, Some(&[first, second, third, fourth])) = (header[0], data.get(offset + X11_REQUEST_HEADER_BYTES..offset + length)) {
                last = Some(u32::from_ne_bytes([first, second, third, fourth]));
            }
            offset += length;
        }
        if let Some(marker) = last {
            let mut markers = lock(&self.markers);
            markers.seen = marker;
            markers.input = self.user_input.load(Ordering::SeqCst);
            drop(markers);
            self.marker_seen.notify_all();
        }
    }

    fn inject_correction(&self, injection: Injection<'_>) -> Result<i32, X11Error> {
        let Some(api) = self.api() else { return Err(failed("X11 backend не запущен")) };
        let Injection { strokes, target_group, boundary, source_group, late, trailing, kept_tail, erased, .. } = injection;
        if kept_tail != 0 && (kept_tail >= strokes.len() || source_group.is_none()) {
            return Err(failed("Некорректная граница сохраняемого слова; замена отменена"));
        }
        let literal: Vec<&KeyEvent> = trailing.iter().chain(boundary).collect();
        let Some(keyboard_state) = api.xkb_state() else {
            return Err(failed("Не удалось прочитать состояние Caps Lock перед заменой"));
        };
        let caps_lock = u32::from(keyboard_state.locked_mods) & LOCK_MASK != 0;
        let shifted = |stroke: &KeyEvent, group: i32| -> bool {
            stroke.shift() ^ (pystr::isalpha(stroke.character_for(group)) && stroke.caps_lock() != caps_lock)
        };
        let backspace_keycode = api.keycode_for_keysym(BACKSPACE_KEYSYM);
        let shift_keycode = api.keycode_for_keysym(SHIFT_L_KEYSYM);
        if backspace_keycode == 0 || shift_keycode == 0 {
            return Err(failed("X-сервер не вернул keycode для BackSpace/Shift"));
        }
        let tap = |target: &mut Vec<(bool, u8)>, keycode: u8, with_shift: bool| {
            if with_shift {
                target.push((true, shift_keycode));
            }
            target.push((true, keycode));
            target.push((false, keycode));
            if with_shift {
                target.push((false, shift_keycode));
            }
        };
        let mut sequence: Vec<(bool, u8)> = Vec::new();
        let delete_count = erased.unwrap_or(strokes.len()) + literal.len() + late.len();
        for _ in 0..delete_count {
            tap(&mut sequence, backspace_keycode, false);
        }
        let rendered_source_group = match source_group {
            Some(group) => group,
            None => strokes.first().map_or(target_group, |stroke| stroke.group),
        };
        let final_group = if kept_tail != 0 { rendered_source_group } else { target_group };
        let converted = &strokes[..strokes.len() - kept_tail];
        for stroke in converted {
            tap(&mut sequence, stroke.keycode.low::<u8>(), shifted(stroke, target_group));
        }
        // A kept word is typed again in its own layout, after the switch back.
        let mut kept_sequence: Vec<(bool, u8)> = Vec::new();
        for stroke in &strokes[converted.len()..] {
            tap(&mut kept_sequence, stroke.keycode.low::<u8>(), shifted(stroke, final_group));
        }
        // Keys typed after the word are deleted with it and typed again in the new layout. They are left out of `expected` on
        // purpose: the engine must see them come back as the user's own input.
        let mut late_sequence: Vec<(bool, u8)> = Vec::new();
        for stroke in late {
            tap(&mut late_sequence, stroke.keycode.low::<u8>(), shifted(stroke, final_group));
        }
        let preserve_boundary_layout = literal.iter().any(|stroke| stroke.character_for(target_group) != stroke.character);
        let literal_group = literal.first().map_or(rendered_source_group, |stroke| stroke.group);
        if literal_group < 0 || literal_group.to::<usize>() >= self.group_count || literal.iter().any(|stroke| stroke.group != literal_group) {
            return Err(failed("Некорректная раскладка пунктуации; замена отменена"));
        }
        let mut boundary_sequence: Vec<(bool, u8)> = Vec::new();
        for stroke in &literal {
            tap(&mut boundary_sequence, stroke.keycode.low::<u8>(), shifted(stroke, literal_group));
        }
        // A desktop that keeps the group is asked for it once: a sign that keeps its glyph goes in the target layout, by the
        // key that types it there (`,` is Shift and the key of `.` in the Russian layout).
        let signs_in_target = if preserve_boundary_layout && kept_tail == 0 && self.desktop().is_some() {
            self.signs_in_group(&*api, &literal, target_group)
        } else {
            None
        };
        let (boundary_sequence, preserve_boundary_layout) = match signs_in_target {
            Some(keys) => (keys, false),
            None => (boundary_sequence, preserve_boundary_layout),
        };
        let none: Vec<(bool, u8)> = Vec::new();
        let target_boundary_sequence = if preserve_boundary_layout || kept_tail != 0 { &none } else { &boundary_sequence };
        let source_boundary_sequence = if preserve_boundary_layout && kept_tail == 0 { &boundary_sequence } else { &none };
        // After a kept word the boundary follows it in the same layout.
        let kept_boundary_sequence = if kept_tail != 0 { &boundary_sequence } else { &none };
        let _inject_inner = lock(&self.inject_lock);
        self.lift_keys(&*api)?;
        self.expect(&[&sequence, target_boundary_sequence, source_boundary_sequence, &kept_sequence, kept_boundary_sequence]);
        api.grab_control(true);
        let outcome = (|| -> Result<(), X11Error> {
            let untouched = "Замена отменена, текст не тронут";
            self.settle_xtest(&*api)?;
            self.hold_lost(untouched)?;
            // A correction given up before its first Backspace leaves the layout to the end of the hold (`end_hold`). A desktop
            // takes tenths of a second for each switch: put back at once, the layout gave the keys another program types the
            // time to come ahead of every attempt, some of them in each layout.
            lock(&self.hold).layout_before.get_or_insert(i32::from(keyboard_state.group));
            self.lock_to(&*api, target_group, "Не удалось включить XKB-группу ")?;
            let lingering = self.release_lingering(&*api, late)?;
            let mut late_sequence = self.keep_held(&*api, &lingering, &late_sequence);
            // The first letters of a word in capitals are typed again while the user still holds the Shift of its last ones: they come out in
            // capitals under it, and the release of a Shift of KeySwitch's own would let theirs go. Asked here and not before the switch: a
            // desktop takes tenths of a second for it, and a Shift let go meanwhile left the letters small (GNOME 46, 28.12.2026).
            if strokes.iter().all(KeyEvent::shift) && self.shift_is_held(&*api)? {
                for keys in [&mut sequence, &mut late_sequence] {
                    keys.retain(|(_, keycode)| *keycode != shift_keycode);
                }
                self.forget_expected();
                self.expect(&[&sequence, target_boundary_sequence, source_boundary_sequence, &kept_sequence, kept_boundary_sequence]);
            }
            let _alone = self.server_grab(&*api);
            self.hold_lost_by_now(&*api, untouched)?;
            lock(&self.hold).layout_before = None;
            self.fake(&*api, &sequence)?;
            self.fake(&*api, target_boundary_sequence)?;
            if !source_boundary_sequence.is_empty() {
                self.lock_to(&*api, literal_group, "Не удалось временно включить XKB-группу ")?;
                self.fake(&*api, source_boundary_sequence)?;
                self.lock_to(&*api, target_group, "Не удалось восстановить XKB-группу ")?;
            }
            if kept_tail != 0 {
                self.lock_to(&*api, final_group, "Не удалось вернуть XKB-группу ")?;
                self.fake(&*api, &kept_sequence)?;
                self.fake(&*api, kept_boundary_sequence)?;
            }
            self.fake(&*api, &late_sequence)?;
            api.sync();
            Ok(())
        })();
        if outcome.is_err() {
            self.forget_expected();
        }
        api.grab_control(false);
        api.flush();
        outcome.map(|()| 0)
    }

    /// The clipboard, over a connection of its own (`X11Backend::use_clipboard`).
    fn clipboard(&self) -> Result<X11Clipboard, X11Error> {
        let Some(connector) = lock(&self.clipboard).clone() else { return Err(refused("Буфер обмена здесь не читается")) };
        X11Clipboard::connect(&connector).map_err(refused)
    }

    /// The clipboard's text for `{clipboard}` (`InputBackend::read_clipboard_text`).
    fn read_clipboard_text(&self, limit: usize) -> Result<String, X11Error> {
        let deadline = Instant::now() + Duration::from_secs_f64(CLIPBOARD_ANSWER_TIMEOUT_SECONDS);
        self.clipboard()?.read_text(limit, deadline).map_err(refused)
    }

    /// Put the text of an abbreviation in place of its keys (`InputBackend::inject_text_expansion`).
    ///
    /// A line the layouts type is typed key by key (`type_expansion`). Lines, the clipboard's text (`paste`) and a line
    /// with a character no layout types are pasted with Ctrl+V (`paste_expansion`): typed, a line feed would be an Enter,
    /// which sends a message or a form. A terminal gets typed text only: Ctrl+V pastes nothing there, and a line typed with
    /// its Enter runs as a command, so lines, the clipboard's text and a line the layouts do not type are refused there.
    ///
    /// Whatever stops it before the abbreviation is erased is a refusal (`BackendError::Refused`), which leaves the screen as
    /// it was.
    fn inject_text_expansion(&self, expansion: TextExpansion<'_>) -> Result<i32, X11Error> {
        let TextExpansion { erase, text, boundary, late, paste, .. } = expansion;
        let Some(api) = self.api() else { return Err(refused("X11 backend не запущен")) };
        let Some(keyboard_state) = api.xkb_state() else {
            return Err(refused("Не удалось прочитать состояние клавиатуры перед подстановкой"));
        };
        let caps_lock = u32::from(keyboard_state.locked_mods) & LOCK_MASK != 0;
        let original_group = i32::from(keyboard_state.group);
        let backspace_keycode = api.keycode_for_keysym(BACKSPACE_KEYSYM);
        let shift_keycode = api.keycode_for_keysym(SHIFT_L_KEYSYM);
        if backspace_keycode == 0 || shift_keycode == 0 {
            return Err(refused("X-сервер не вернул keycode для BackSpace/Shift"));
        }
        let terminal = terminal_application(&self.active_application());
        if terminal && text.contains('\n') {
            return Err(refused("В окне терминала текст из нескольких строк не вставляется: строки выполнились бы как команды"));
        }
        let tap = |target: &mut Vec<(bool, u8)>, keycode: u8, with_shift: bool| {
            if with_shift {
                target.push((true, shift_keycode));
            }
            target.push((true, keycode));
            target.push((false, keycode));
            if with_shift {
                target.push((false, shift_keycode));
            }
        };
        // The boundary and the keys after it are typed again as the user typed them, in the group the window has.
        let shifted = |stroke: &KeyEvent| stroke.shift() ^ (pystr::isalpha(stroke.character_for(original_group)) && stroke.caps_lock() != caps_lock);
        let known = late.last().or(boundary).map(|stroke| stroke.timestamp.low::<u32>());
        let mut around = AroundText { erase: Vec::new(), boundary: Vec::new(), late: Vec::new(), typed: late, known };
        for _ in 0..erase + usize::from(boundary.is_some()) + late.len() {
            tap(&mut around.erase, backspace_keycode, false);
        }
        if let Some(stroke) = boundary {
            tap(&mut around.boundary, stroke.keycode.low::<u8>(), shifted(stroke));
        }
        for stroke in late {
            tap(&mut around.late, stroke.keycode.low::<u8>(), shifted(stroke));
        }
        // A line feed is typed as Enter (`typing_tables`): a text that has one is never typed.
        let planned = if paste || text.chars().any(char::is_control) {
            None
        } else {
            typing_runs(text, &self.typing_tables(&*api), i64::from(original_group)).ok()
        };
        let runs = planned.map(|planned| {
            let mut characters = text.chars();
            let mut runs: Vec<(i32, Vec<(bool, u8)>)> = Vec::new();
            for (group, keys) in planned {
                let mut events: Vec<(bool, u8)> = Vec::new();
                for ((keycode, shifted), character) in keys.into_iter().zip(characters.by_ref()) {
                    // Caps Lock turns a letter over, and Shift turns it back.
                    let with_shift = shifted ^ (pystr::isalpha(&character.to_string()) && caps_lock);
                    tap(&mut events, keycode.low::<u8>(), with_shift);
                }
                runs.push((group.low::<i32>(), events));
            }
            runs
        });
        match runs {
            Some(runs) => self.type_expansion(&*api, &runs, &around, original_group),
            None if terminal && paste => Err(refused("В окне терминала текст из буфера обмена не вставляется: Ctrl+V там не вставляет")),
            None if terminal => Err(refused("В окне терминала этот текст не набрать: его символов нет в раскладках, а Ctrl+V там не вставляет")),
            None => self.paste_expansion(&*api, text, boundary, &around),
        }
    }

    /// The text typed key by key, each run in its group, then the boundary and the keys after it in the group the window
    /// had. That group comes back on every way out, and a failure once the abbreviation is erased still types the boundary
    /// and the keys after it again (`type_after`).
    fn type_expansion(&self, api: &dyn X11Api, runs: &[(i32, Vec<(bool, u8)>)], around: &AroundText<'_>, original_group: i32) -> Result<i32, X11Error> {
        let typed: Vec<(bool, u8)> = runs.iter().flat_map(|(_, events)| events.iter().copied()).collect();
        let _inject_inner = lock(&self.inject_lock);
        let _alone = self.may_erase(api, around)?;
        self.expect(&[&around.erase, &typed, &around.boundary]);
        api.grab_control(true);
        let mut group = original_group;
        let mut switched = false;
        let mut erased = false;
        let mut outcome = (|| -> Result<(), X11Error> {
            self.fake(api, &around.erase)?;
            erased = true;
            for (run_group, events) in runs {
                if *run_group != group {
                    switched = true;
                    group = *run_group;
                    self.lock_to(api, group, "Не удалось включить XKB-группу ")?;
                }
                self.fake(api, events)?;
            }
            Ok(())
        })();
        // After a failure the group may be any of those asked for.
        if switched && (outcome.is_err() || group != original_group) {
            outcome = outcome.and(self.lock_to(api, original_group, "Не удалось восстановить XKB-группу "));
        }
        let outcome = self.type_after(api, outcome, erased, around);
        api.sync();
        api.grab_control(false);
        api.flush();
        outcome.map(|()| 0)
    }

    /// The text pasted with Ctrl+V, the boundary at its end: a window asks for the clipboard once it has the shortcut, after
    /// keys sent behind it, so a boundary typed as a key would come before the text. What the clipboard held is put aside
    /// whole first (`X11Clipboard::snapshot`), and a clipboard that cannot be leaves the abbreviation as it is. The keys
    /// typed after the abbreviation follow once the window asked for the text (`TEXT_EXPANSION_LATE_KEYS_DELAY_SECONDS`).
    /// The clipboard gets back what it held once the window had the time to read the text
    /// (`TEXT_EXPANSION_PASTE_SETTLE_SECONDS`), unless another program took it meanwhile: what it holds then is the user's.
    /// One not given back is no failure of the text, which went in: the log says so. A key the user pressed while the
    /// clipboard was put aside is in the window already: then nothing is erased (`may_erase`).
    fn paste_expansion(&self, api: &dyn X11Api, text: &str, boundary: Option<&KeyEvent>, around: &AroundText<'_>) -> Result<i32, X11Error> {
        let control_keycode = api.keycode_for_keysym(CONTROL_L_KEYSYM);
        let v_keycode = api.keycode_for_keysym(V_KEYSYM);
        if control_keycode == 0 || v_keycode == 0 {
            return Err(refused("X-сервер не вернул keycode для Ctrl/V"));
        }
        let answer_time = Duration::from_secs_f64(CLIPBOARD_ANSWER_TIMEOUT_SECONDS);
        let deadline = Instant::now() + answer_time;
        let mut clipboard = self.clipboard()?;
        let saved = clipboard.snapshot(deadline).map_err(refused)?;
        let pasted = format!("{text}{}", boundary.map_or("", |stroke| stroke.character.as_str()));
        // None or PointerRoot: nobody has the focus.
        clipboard.wait_for(api.input_focus().filter(|window| *window > 1));
        clipboard.lend(&pasted, deadline).map_err(refused)?;
        let shortcut = [(true, control_keycode), (true, v_keycode), (false, v_keycode), (false, control_keycode)];
        let _inject_inner = lock(&self.inject_lock);
        // Putting the clipboard aside may take a second, while its owner answers.
        let alone = match self.may_erase(api, around) {
            Ok(alone) => alone,
            Err(error) => {
                Self::give_back_clipboard(clipboard, saved, answer_time);
                return Err(error);
            }
        };
        self.expect(&[&around.erase, &shortcut]);
        api.grab_control(true);
        let mut outcome = self.fake(api, &around.erase);
        let erased = outcome.is_ok();
        if erased {
            outcome = self.fake(api, &shortcut);
            if outcome.is_err() {
                // Ctrl held down would turn the next keys into shortcuts.
                api.fake_key(false, v_keycode);
                api.fake_key(false, control_keycode);
            }
        }
        let pasted_out = outcome.is_ok();
        let settled = Instant::now() + Duration::from_secs_f64(TEXT_EXPANSION_PASTE_SETTLE_SECONDS);
        if !pasted_out {
            outcome = self.type_after(api, outcome, erased, around);
        }
        // The keys sent lie in the connection's buffer until something flushes it: the window waited for them as long as this
        // waits for the window, and had the late keys first and the user's clipboard in place of the text. The window asks the
        // server for that text, which is everyone's again.
        api.sync();
        drop(alone);
        if pasted_out {
            Self::serve_clipboard(&mut clipboard, settled, Some(Duration::from_secs_f64(TEXT_EXPANSION_LATE_KEYS_DELAY_SECONDS)));
            outcome = self.fake(api, &around.late);
            api.sync();
        }
        api.grab_control(false);
        api.flush();
        if pasted_out {
            // The user's keys come after the text now. Held as long as the window may still read it, they were half a second
            // late.
            outcome = outcome.and(self.end_hold().map(drop));
            Self::serve_clipboard(&mut clipboard, settled, None);
        }
        Self::give_back_clipboard(clipboard, saved, answer_time);
        outcome.map(|()| 0)
    }

    /// What the clipboard held put back (`X11Clipboard::give_back`); one that cannot be is for the log.
    fn give_back_clipboard(clipboard: X11Clipboard, saved: Option<SavedClipboard>, answer_time: Duration) {
        match clipboard.give_back(saved, Instant::now() + answer_time) {
            Ok(Some(kept)) => kept.keep(),
            Ok(None) => {}
            Err(error) => logsetup::error(LOGGER, &format!("Буфер обмена не удалось вернуть: {error}")),
        }
    }

    /// The boundary and the keys after it typed again after the text, and after a failure once the abbreviation was
    /// erased: what the user typed after it comes back either way. What a failure leaves expected is forgotten.
    fn type_after(&self, api: &dyn X11Api, outcome: Result<(), X11Error>, erased: bool, around: &AroundText<'_>) -> Result<(), X11Error> {
        if outcome.is_err() {
            self.forget_expected();
            if !erased {
                return outcome;
            }
            self.expect(&[&around.boundary]);
        }
        let after = self.fake(api, &around.boundary).and_then(|()| self.fake(api, &around.late));
        if after.is_err() {
            self.forget_expected();
        }
        outcome.and(after)
    }

    /// Answers for the clipboard until `until` (`X11Clipboard::serve`); a connection that failed meanwhile is for the log.
    fn serve_clipboard(clipboard: &mut X11Clipboard, until: Instant, after_asked: Option<Duration>) {
        if let Err(error) = clipboard.serve(until, after_asked) {
            logsetup::warning(LOGGER, &format!("Буфер обмена перестал отвечать: {error}"));
        }
    }

    fn read_selection(&self, application: &str, window: i64, process: ProcessForWindow) -> Result<ReportedSelection, SelectionError> {
        let mut source = lock(&self.selection_source);
        if source.is_none() {
            match &self.selection_factory {
                Some(factory) => *source = Some(factory(process)),
                None => return Err(SelectionRefused::new(RefusalReason::Unsupported).into()),
            }
        }
        source.as_mut().expect("just built").read_selection(application, window)
    }

    fn replace_selection(&self, selected: &SelectedText, replacement: &str, final_group: Option<i32>) -> Result<bool, SelectionError> {
        let Some(api) = self.api() else { return Err(failed("X11 backend не запущен").into()) };
        let written = {
            // The field writes the text itself while the keyboards are held: nothing must come past the hold first, and the
            // watchdog must not type the held keys into the field meanwhile.
            let _inject_inner = lock(&self.inject_lock);
            self.hold_lost_by_now(&*api, "Замена выделения отменена")?;
            match lock(&self.selection_source).as_mut() {
                Some(source) => source.write_selection(selected, replacement)?,
                None => None,
            }
        };
        if let Some(written) = written {
            if let Some(group) = final_group {
                self.switch_group(group)?;
            }
            return Ok(written);
        }
        let Some(keyboard_state) = api.xkb_state() else {
            return Err(failed("Не удалось прочитать состояние клавиатуры перед заменой выделения").into());
        };
        let caps_lock = u32::from(keyboard_state.locked_mods) & LOCK_MASK != 0;
        let original_group = i32::from(keyboard_state.group);
        let shift_keycode = api.keycode_for_keysym(SHIFT_L_KEYSYM);
        let left_keycode = api.keycode_for_keysym(LEFT_KEYSYM);
        if shift_keycode == 0 || left_keycode == 0 {
            return Err(failed("X-сервер не вернул keycode для Shift/Left").into());
        }
        let tables = self.typing_tables(&*api);
        let mut runs: Vec<(i32, Vec<(bool, u8)>)> = Vec::new();
        let mut characters = replacement.chars();
        for (group, keys) in typing_runs(replacement, &tables, i64::from(original_group))? {
            let mut events: Vec<(bool, u8)> = Vec::new();
            for ((keycode, shifted), character) in keys.into_iter().zip(characters.by_ref()) {
                // Caps Lock turns a letter over, and Shift turns it back.
                let with_shift = shifted ^ (pystr::isalpha(&character.to_string()) && caps_lock);
                if with_shift {
                    events.push((true, shift_keycode));
                }
                events.push((true, keycode.low::<u8>()));
                events.push((false, keycode.low::<u8>()));
                if with_shift {
                    events.push((false, shift_keycode));
                }
            }
            runs.push((group.low::<i32>(), events));
        }
        let steps = caret_steps(replacement);
        let mut reselect: Vec<(bool, u8)> = Vec::new();
        if let Some(steps) = steps {
            reselect.push((true, shift_keycode));
            for _ in 0..steps {
                reselect.push((true, left_keycode));
                reselect.push((false, left_keycode));
            }
            reselect.push((false, shift_keycode));
        }
        let typed: Vec<(bool, u8)> = runs.iter().flat_map(|(_, events)| events.iter().copied()).collect();
        let _inject_inner = lock(&self.inject_lock);
        self.expect(&[&typed, &reselect]);
        api.grab_control(true);
        let outcome = (|| -> Result<(), X11Error> {
            self.settle_xtest(&*api)?;
            self.hold_lost_by_now(&*api, "Замена выделения отменена")?;
            let last = (final_group.unwrap_or(original_group), reselect.clone());
            for (group, events) in runs.iter().chain(std::iter::once(&last)) {
                self.lock_to(&*api, *group, "Не удалось включить XKB-группу ")?;
                self.fake(&*api, events)?;
            }
            api.sync();
            Ok(())
        })();
        if outcome.is_err() {
            self.forget_expected();
        }
        api.grab_control(false);
        api.flush();
        outcome?;
        Ok(steps.is_some())
    }
}

impl InputBackend for X11Backend {
    fn start(&self, listener: KeyListener) -> Result<(), BackendError> {
        self.shared.start(listener)
    }

    /// Accepted for the shared backend contract and deliberately ignored.
    ///
    /// `XRecord` is a passive observer: X11 delivers the key to the focused client no matter what this process decides, so a
    /// key can never be withheld the way the Windows hook withholds it. The keys the engine asks for beforehand are grabbed
    /// (`want_enter`, `want_tab`, `want_paste`).
    fn set_key_filter(&self, _predicate: Option<KeyFilter>) {}

    fn filters_keys(&self) -> bool {
        false
    }

    /// False for a sign that Shift alone does not give (the right Alt of `lv3:ralt_switch` and `misc:typo`): a correction
    /// types a key again with Shift or without it, and `«ghbdtn»` converted by hand became `бприветю`. Its word stays as typed.
    fn types_again(&self, stroke: &KeyEvent) -> bool {
        let state = stroke.state.low::<u16>();
        let again = state & ((XKB_GROUP_STATE_MASK << XKB_GROUP_STATE_SHIFT) | X11_SHIFT_MODIFIER | X11_NUM_LOCK_MODIFIER);
        let keycode = stroke.keycode.low::<u8>();
        self.shared.api().is_none_or(|api| api.lookup_keysym(keycode, state & !X11_LOCK_MODIFIER) == api.lookup_keysym(keycode, again))
    }

    fn letter_key(&self, group: i32, letter: char) -> Option<KeyEvent> {
        self.shared.letter_key(group, letter)
    }

    /// Takes the physical keyboards for a correction where it needs them (see the module's comment): their keys wait, and
    /// `release_input` types them again. A keyboard the server does not give is not an error: the correction then refuses to
    /// erase text once input has come past it.
    fn hold_input(&self) {
        let _ = self.try_hold_input();
    }

    fn try_hold_input(&self) -> Result<(), BackendError> {
        if let Some(place) = self.shared.password_asked() {
            // The word before it, decided once its pause ran out: the keys would go into the password.
            return Err(failed(format!("{place}; замена отменена")));
        }
        self.shared.hold()
    }

    /// None of the keys typed again is counted for the engine: RECORD brings each back as a key of its own, and the text
    /// before them stays what stands before the next word. Counted, every correction with a letter of the next word down
    /// took that text from it.
    fn release_input(&self) -> Result<i32, BackendError> {
        self.shared.release_hold().map(|_| 0)
    }

    /// `XRecord` cannot defer actions, but for a Tab grabbed while the text of an abbreviation is shown (`want_tab`), a
    /// paste grabbed while the `@` shown for a quote stands (`want_paste`) and an Enter taken after a word (`want_enter`):
    /// the one taken is typed now, or dropped.
    fn complete_action(&self, deliver: bool) -> Result<i32, BackendError> {
        let typed = self.shared.complete_tab(deliver)? + self.shared.complete_paste(deliver)?;
        Ok(typed + self.shared.complete_enter(deliver, Released::ToTheNextEnter)?)
    }

    /// Tab is grabbed from the windows while the text of an abbreviation is shown at the caret; its press comes marked
    /// `deferred`, and `complete_action` types it or drops it.
    fn want_tab(&self, wanted: bool) {
        self.shared.want_tab(wanted);
    }

    /// The chords `want_paste` grabs, as the engine knows a paste kept back by them (`X11_PASTE_GRABS`). Left empty, the
    /// engine took the grabbed press for no paste, and the paste never reached the window.
    fn kept_paste_chords(&self) -> &'static [(u32, &'static str)] {
        &PASTE_CHORDS
    }

    /// Ctrl+V, Ctrl+Shift+V and Shift+Insert are grabbed from the windows while the `@` shown for a quote stands at the
    /// caret; a press of one comes marked `deferred`, and `complete_action` types it with its modifiers or drops it.
    fn want_paste(&self, wanted: bool) {
        self.shared.want_paste(wanted);
    }

    /// Enter is taken from the physical keyboards while there is something to correct before it, alone or with Shift and
    /// Ctrl (`X11_ENTER_MODIFIERS`), and every key behind it waits; its press comes marked `deferred`, and
    /// `complete_action` types it with its modifiers or drops it. One another program types through XTest goes to the
    /// window, as every other key of its does.
    fn want_enter(&self, wanted: bool) {
        self.shared.want_enter(wanted);
    }

    /// The modifiers `want_enter` takes an Enter with (`X11_ENTER_MODIFIERS`).
    fn kept_enter_modifiers(&self) -> u32 {
        CONTROL_MASK | SHIFT_MASK
    }

    fn stop(&self) {
        self.shared.stop();
    }

    fn close(&self) {
        self.shared.close();
    }

    fn current_group(&self) -> Result<i32, BackendError> {
        Ok(self.shared.current_group())
    }

    fn switch_group(&self, group: i32) -> Result<(), BackendError> {
        self.shared.switch_group(group)
    }

    fn active_application(&self) -> String {
        self.shared.active_application()
    }

    fn focused_window(&self) -> Option<FocusInfo> {
        self.shared.focused_window()
    }

    fn probe(&self) -> BackendProbe {
        self.shared.probe()
    }

    fn inject_correction(&self, injection: Injection<'_>) -> Result<i32, BackendError> {
        self.shared.inject_correction(injection)
    }

    fn supports_selection(&self) -> bool {
        true
    }

    /// The XKB options of the desktop (`system_keys`).
    fn system_takes_both_shifts(&self) -> bool {
        crate::system_keys::both_shifts_taken().is_some()
    }

    /// The text selected in the focused field, read through AT-SPI.
    fn read_selection(&self, application: &str, window: i64) -> Result<SelectedText, SelectionError> {
        self.read_reported_selection(application, window).map(|reported| reported.selected)
    }

    /// AT-SPI is the one source of the selection here (`AtspiSelectionReader`): nothing is ever copied.
    fn read_reported_selection(&self, application: &str, window: i64) -> Result<ReportedSelection, SelectionError> {
        self.shared.read_selection(application, window, self.process_for_window())
    }

    /// Writes `replacement` over the selection, then leaves the layout group in `final_group`.
    ///
    /// A field with AT-SPI's `EditableText` takes the text from the reader itself, any character included. Otherwise it is
    /// typed: `XTest` types keys, not characters, so each character goes on the key and in the group that type it, and a run of
    /// one script is typed in one group. A character no key of either group types leaves the selection as it is, with nothing
    /// typed: a paste would need the clipboard, whose owner on X11 has to answer every program that asks for it. Typed text
    /// is selected back with Shift+Left, and the group is left in `final_group` or where it was.
    fn replace_selection(&self, selected: &SelectedText, replacement: &str, final_group: Option<i32>) -> Result<bool, SelectionError> {
        self.shared.replace_selection(selected, replacement, final_group)
    }

    fn read_clipboard_text(&self, limit: usize) -> Result<String, BackendError> {
        self.shared.read_clipboard_text(limit)
    }

    fn inject_text_expansion(&self, expansion: TextExpansion<'_>) -> Result<i32, BackendError> {
        self.shared.inject_text_expansion(expansion)
    }

    fn input_anchor(&self) -> Option<ScreenAnchor> {
        let api = self.shared.api()?;
        let (x, y) = api.pointer()?;
        let window = api.input_focus().filter(|window| *window != 0).map(i64::from);
        Some(ScreenAnchor { x, y, window })
    }

    fn restore_window(&self, window: Option<i64>) -> bool {
        match (self.shared.api(), window.and_then(|window| u32::try_from(window).ok())) {
            (Some(api), Some(window)) => {
                api.set_input_focus(window);
                api.flush();
                true
            }
            _ => false,
        }
    }
}

impl Drop for X11Backend {
    fn drop(&mut self) {
        self.shared.close();
    }
}

#[cfg(test)]
#[path = "x11_backend_tests.rs"]
mod tests;
