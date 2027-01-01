//! The backend over a fake server: the tests of the Python's `test_x11_backend.py` that pin a decision.

use super::*;
use crate::x11_clipboard::tests::{self as clipboard_fake, Server};
use crate::x11_clipboard::{PropertyValue, SelectionEvent};
use crate::xkb_keymap::{KeyMap, KeySyms, KeyType, TypeEntry};
use crate::constants::X11_CONTROL_MODIFIER;
use ks_backend::KeyDisposition;
use ks_backend::selected_text::SelectionError;
use std::sync::mpsc;

const A: u8 = 38;
const COMMA: u8 = 59;
/// The key of `/` in the US layout and of `.` and `,` in the Russian one.
const SLASH: u8 = 61;
const SPACE: u8 = 65;
const BACKSPACE: u8 = 22;
const SHIFT_L: u8 = 50;
const LEFT: u8 = 113;
const RETURN: u8 = 36;
/// The Enter of the keypad.
const KP_ENTER: u8 = 104;
const ALT_L: u8 = 64;
const TAB: u8 = 23;
const BACK_TAB: u8 = 24;
const EMOJI: u8 = 25;
const SURROGATE: u8 = 26;
const LINE_FEED: u8 = 27;
/// Ctrl+V, which pastes the text of an abbreviation.
const CONTROL_L: u8 = 37;
const V: u8 = 55;
/// Shift+Insert and a Ctrl+V with the right Ctrl, the pastes grabbed while the `@` shown for a quote stands.
const INSERT: u8 = 118;
const CONTROL_R: u8 = 105;
const SHIFT: u32 = SHIFT_MASK;

fn sym(keysyms: &[u32]) -> Vec<u32> {
    keysyms.to_vec()
}

/// A `us,ru` keyboard of a few keys.
fn keymap() -> KeyMap {
    let alphabetic = KeyType {
        mods_mask: 0x3,
        num_levels: 2,
        entries: vec![TypeEntry { active: true, mods_mask: 1, level: 1 }, TypeEntry { active: true, mods_mask: 2, level: 1 }],
    };
    let one_level = KeyType { mods_mask: 0, num_levels: 1, entries: vec![] };
    let two_level = KeyType { mods_mask: 0x1, num_levels: 2, entries: vec![TypeEntry { active: true, mods_mask: 1, level: 1 }] };
    let mut keys = vec![KeySyms::default(); 120 - 8 + 1];
    let mut put = |keycode: u8, kt: u8, groups: u8, width: u8, syms: Vec<u32>| {
        keys[usize::from(keycode - 8)] = KeySyms { kt_index: [kt, kt, kt, kt], group_info: groups, width, syms };
    };
    put(A, 0, 2, 2, sym(&[0x61, 0x41, 0x6c6, 0x6e6]));
    put(COMMA, 2, 2, 2, sym(&[0x2c, 0x3c, 0x6c2, 0x6e2]));
    put(SLASH, 2, 2, 2, sym(&[0x2f, 0x3f, 0x2e, 0x2c]));
    put(SPACE, 1, 1, 1, sym(&[0x20]));
    put(BACKSPACE, 1, 1, 1, sym(&[0xff08]));
    put(SHIFT_L, 1, 1, 1, sym(&[0xffe1]));
    put(LEFT, 1, 1, 1, sym(&[0xff51]));
    put(RETURN, 1, 1, 1, sym(&[0xff0d]));
    put(TAB, 1, 1, 1, sym(&[0xff09]));
    put(BACK_TAB, 1, 1, 1, sym(&[0xfe20]));
    put(EMOJI, 1, 1, 1, sym(&[0x0101_f600]));
    put(SURROGATE, 1, 1, 1, sym(&[0x0100_d800]));
    put(LINE_FEED, 1, 1, 1, sym(&[0xff0a]));
    put(CONTROL_L, 1, 1, 1, sym(&[0xffe3]));
    put(KP_ENTER, 1, 1, 1, sym(&[0xff8d]));
    put(ALT_L, 1, 1, 1, sym(&[0xffe9]));
    put(V, 0, 2, 2, sym(&[0x76, 0x56, 0x6cd, 0x6ed]));
    put(INSERT, 1, 1, 1, sym(&[0xff63]));
    put(CONTROL_R, 1, 1, 1, sym(&[0xffe4]));
    KeyMap { min_keycode: 8, max_keycode: 120, types: vec![alphabetic, one_level, two_level], keys }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    Lock(u8),
    Fake(bool, u8),
    Grab(bool),
    Sync,
    Flush,
    /// The physical keyboards taken and let go, and a marker sent through the RECORD stream.
    TakeKeyboards,
    LetKeyboardsGo,
    Marker(u32),
    /// Tab grabbed while the text of an abbreviation is shown, and a paste while the `@` shown for a quote stands, with
    /// the modifiers held with it; let go, and the keyboard its press took given back.
    GrabKey(u8, u16),
    UngrabKey(u8),
    EndKeyGrab,
    /// Enter grabbed on the keyboards while there is something to correct before it, and let go.
    GrabEnter(Vec<u8>),
    UngrabEnter,
}

#[derive(Default)]
struct FakeState {
    calls: Vec<Call>,
    locks_seen: usize,
    fakes_seen: usize,
    /// The n-th (from 0) lock or fake call that fails.
    fail_lock: Option<usize>,
    fail_fake: Option<usize>,
    group: u8,
    locked_mods: u8,
    chunks: Vec<RecordChunk>,
    block_record: bool,
    disabled: bool,
    record_error: bool,
    record_version_error: bool,
    focus: Option<u32>,
    parents: HashMap<u32, u32>,
    pids: HashMap<u32, u32>,
    classes: HashMap<u32, (String, String)>,
    pid_queries: usize,
    focus_queries: usize,
    no_context: bool,
    no_keyboard_state: bool,
    missing_keysyms: Vec<u32>,
    /// How many keyboards a grab takes, and why it takes none.
    keyboards: usize,
    grab_error: Option<String>,
    /// What each later call of `held_keys` brings, a batch a call; once they are gone, the keys the user typed into the grab.
    held: VecDeque<Vec<HeldKey>>,
    /// The core keyboard as the server keeps it: the keys it has down (None: the server does not answer), and what it gave
    /// the window. It takes a press of a key it has up and a release of a key it has down, and drops the rest.
    down: Option<Vec<u8>>,
    window: Vec<(bool, u8)>,
    /// The XTEST device: the keys pressed through XTest and not let go. A press of a modifier it has down goes nowhere.
    xtest: Vec<u8>,
    /// The keys sent through XTest that lie in the buffer of their connection yet: the next flush or question on it takes
    /// them to the server, and what goes over the connection of the grab does not.
    unsent: Vec<(bool, u8)>,
    /// The physical keyboards: the keys the user has down (None: the server does not answer), whether they are grabbed, the
    /// keys they sent into the grab, and what the user does right after they are let go.
    physical: Option<Vec<u8>>,
    grabbed: bool,
    typed_in_grab: Vec<HeldKey>,
    after_ungrab: Vec<(bool, u8)>,
    /// Whether the RECORD stream brings markers back.
    echo_markers: bool,
    /// What the RECORD stream brings right behind the next marker; the backend goes on once the stream has handed over both.
    behind_marker: Option<Vec<u8>>,
    /// Whether the RECORD stream is handing chunks over.
    handing: bool,
    /// What is looked at as the keyboards go, and as the server is let go.
    as_ungrabbed: Option<Box<dyn FnOnce() + Send>>,
    as_server_goes: Option<Box<dyn FnOnce() + Send>>,
    /// How often the connection that types took the server, whether it has it, and the keys of another program that wait
    /// for it meanwhile.
    server_grabs: usize,
    server_taken: bool,
    waiting: Vec<(bool, u8)>,
    /// Another program types through XTest: these keys, once the backend has sent that many.
    others: Option<(usize, Vec<(bool, u8)>)>,
    /// Whether another client grabs Tab already, or that one key with those modifiers.
    key_taken: bool,
    refused_grab: Option<(u8, u16)>,
    /// The keys grabbed on the keyboards themselves with the modifiers they are grabbed with (`grab_enter`), the presses of
    /// them the thread that waits has not taken yet, whether it was told to wait no more, and whether its connection is gone.
    /// The keyboards such a press took, and what they sent behind it.
    enter_grab: Vec<(u8, u16)>,
    enters: VecDeque<HeldKey>,
    taken_with_enter: bool,
    typed_behind_enter: Vec<HeldKey>,
    enter_ended: bool,
    enter_lost: bool,
    /// How many threads wait for an Enter now.
    enter_waits: usize,
    /// The desktop has the keyboard frozen for so many more looks at the keys down: what is typed waits in the server.
    frozen_looks: usize,
}

impl FakeState {
    /// A key event reaching the core keyboard.
    fn core(&mut self, pressed: bool, keycode: u8) {
        let Some(down) = self.down.as_mut() else { return };
        if pressed == down.contains(&keycode) {
            return;
        }
        down.retain(|key| *key != keycode);
        if pressed {
            down.push(keycode);
        }
        self.window.push((pressed, keycode));
    }

    /// The buffer of the connection that types reaches the server.
    fn sent(&mut self) {
        if self.frozen_looks != 0 {
            return;
        }
        for (pressed, keycode) in std::mem::take(&mut self.unsent) {
            if pressed && keycode == SHIFT_L && self.xtest.contains(&keycode) {
                continue;
            }
            self.xtest.retain(|key| *key != keycode);
            if pressed {
                self.xtest.push(keycode);
            }
            self.core(pressed, keycode);
        }
    }

    /// A request over another connection than the one that types: no answer comes while that one has the server, and the
    /// correction waits for it with the whole desktop.
    fn asked_elsewhere(&self) {
        assert!(!self.server_taken, "the desktop stands still");
    }

    /// Keys another program types through XTest.
    fn typed_by_another(&mut self, keys: Vec<(bool, u8)>) {
        if self.server_taken {
            self.waiting.extend(keys);
            return;
        }
        for (pressed, keycode) in keys {
            self.core(pressed, keycode);
        }
    }

    /// The modifiers the core keyboard has down.
    fn mods(&self) -> u8 {
        let held = |keycode: u8, modifier: u16| if self.down.as_ref().is_some_and(|down| down.contains(&keycode)) { modifier.low::<u8>() } else { 0 };
        held(SHIFT_L, X11_SHIFT_MODIFIER) | held(CONTROL_L, X11_CONTROL_MODIFIER)
    }

    /// Whether no key is down on the core keyboard or on the XTEST device, with nothing on its way.
    fn sent_and_let_go(&self) -> bool {
        self.unsent.is_empty() && self.xtest.is_empty() && self.down.as_ref().is_some_and(Vec::is_empty)
    }

    /// The user presses or lets go of a key on the keyboard itself, or the keyboard repeats it.
    fn user(&mut self, pressed: bool, keycode: u8, repeat: bool) {
        if let Some(physical) = self.physical.as_mut() {
            physical.retain(|key| *key != keycode);
            if pressed {
                physical.push(keycode);
            }
        }
        if self.taken_with_enter {
            self.typed_behind_enter.push(HeldKey { pressed, keycode, repeat, time: 8 });
        } else if self.grabbed {
            self.typed_in_grab.push(HeldKey { pressed, keycode, repeat, time: 8 });
        } else if pressed && self.enter_grab.contains(&(keycode, u16::from(self.mods()))) {
            // The keyboards are taken with it, whenever the thread that waits for it comes to it.
            self.taken_with_enter = true;
            self.enters.push_back(HeldKey { pressed, keycode, repeat, time: 7 });
        } else {
            self.core(pressed, keycode);
        }
    }
}

struct Fake {
    map: KeyMap,
    state: Mutex<FakeState>,
    wake: Condvar,
}

impl Fake {
    fn new() -> Arc<Fake> {
        let state = FakeState { keyboards: 1, down: Some(Vec::new()), physical: Some(Vec::new()), echo_markers: true, ..FakeState::default() };
        Arc::new(Fake { map: keymap(), state: Mutex::new(state), wake: Condvar::new() })
    }

    fn with<R>(&self, work: impl FnOnce(&mut FakeState) -> R) -> R {
        work(&mut lock(&self.state))
    }

    fn calls(&self) -> Vec<Call> {
        self.with(|state| state.calls.clone())
    }

    fn backend(self: &Arc<Self>) -> X11Backend {
        let api = self.clone();
        X11Backend::new(Box::new(move || Ok(api.clone())), None)
    }
}

impl X11Api for Fake {
    fn xkb_version(&self) -> String {
        "1.0".to_owned()
    }
    fn record_version(&self) -> Result<(u16, u16), String> {
        if self.with(|state| state.record_version_error) { Err("no".to_owned()) } else { Ok((1, 13)) }
    }
    fn xtest_version(&self) -> Result<(u8, u16), String> {
        Ok((2, 2))
    }
    fn record_create_context(&self) -> Result<u32, String> {
        Ok(if self.with(|state| state.no_context) { 0 } else { 77 })
    }
    fn record_enable(&self, _context: u32, sink: &mut dyn FnMut(RecordChunk)) -> Result<(), String> {
        loop {
            let chunks = self.with(|state| {
                state.handing = true;
                std::mem::take(&mut state.chunks)
            });
            for chunk in chunks {
                sink(chunk);
            }
            let mut state = lock(&self.state);
            state.handing = false;
            if !state.block_record || state.disabled {
                return if state.record_error { Err("broken".to_owned()) } else { Ok(()) };
            }
            // Chunks sent meanwhile (a marker) are handed over as they come.
            while state.chunks.is_empty() && !state.disabled {
                state = self.wake.wait(state).unwrap_or_else(PoisonError::into_inner);
            }
        }
    }
    fn record_disable(&self, _context: u32) {
        self.with(|state| state.disabled = true);
        self.wake.notify_all();
    }
    fn record_free(&self, _context: u32) {}
    fn sync(&self) {
        self.with(|state| {
            state.calls.push(Call::Sync);
            state.sent();
        });
    }
    fn flush(&self) {
        self.with(|state| {
            state.calls.push(Call::Flush);
            state.sent();
        });
    }
    fn keysym(&self, keycode: u8, group: u8, level: u8) -> u32 {
        self.map.keysym(keycode, group, level)
    }
    fn lookup_keysym(&self, keycode: u8, state: u16) -> Option<u32> {
        self.map.lookup_keysym(keycode, state)
    }
    fn keycode_for_keysym(&self, keysym: u32) -> u8 {
        if self.with(|state| state.missing_keysyms.contains(&keysym)) {
            return 0;
        }
        self.map.keycode_for_keysym(keysym)
    }
    fn xkb_state(&self) -> Option<XkbState> {
        if self.with(|state| state.no_keyboard_state) {
            return None;
        }
        self.with(|state| {
            state.sent();
            Some(XkbState { group: state.group, mods: state.mods(), locked_mods: state.locked_mods })
        })
    }
    fn lock_group(&self, group: u8) -> bool {
        self.with(|state| {
            let index = state.locks_seen;
            state.locks_seen += 1;
            state.sent();
            state.calls.push(Call::Lock(group));
            state.group = group;
            state.fail_lock != Some(index)
        })
    }
    fn fake_key(&self, pressed: bool, keycode: u8) -> bool {
        self.with(|state| {
            let index = state.fakes_seen;
            state.fakes_seen += 1;
            state.calls.push(Call::Fake(pressed, keycode));
            if state.fail_fake == Some(index) {
                return false;
            }
            state.unsent.push((pressed, keycode));
            if let Some((_, keys)) = state.others.take_if(|(sent, _)| *sent == state.fakes_seen) {
                state.sent();
                state.typed_by_another(keys);
            }
            true
        })
    }
    fn grab_control(&self, impervious: bool) {
        self.with(|state| state.calls.push(Call::Grab(impervious)));
    }
    fn grab_server(&self, taken: bool) {
        self.with(|state| {
            state.sent();
            state.server_grabs += usize::from(taken);
            state.server_taken = taken;
            if taken {
                return;
            }
            let keys = std::mem::take(&mut state.waiting);
            state.typed_by_another(keys);
            if let Some(look) = state.as_server_goes.take() {
                look();
            }
        });
    }
    fn input_focus(&self) -> Option<u32> {
        self.with(|state| {
            state.sent();
            state.focus_queries += 1;
            state.focus
        })
    }
    fn pointer(&self) -> Option<(i32, i32)> {
        Some((10, 20))
    }
    fn parent_window(&self, window: u32) -> Option<u32> {
        self.with(|state| state.parents.get(&window).copied())
    }
    fn window_pid(&self, window: u32) -> u32 {
        self.with(|state| {
            state.pid_queries += 1;
            state.pids.get(&window).copied().unwrap_or(0)
        })
    }
    fn class_hint(&self, window: u32) -> Option<(String, String)> {
        self.with(|state| state.classes.get(&window).cloned())
    }
    fn set_input_focus(&self, _window: u32) {}
    fn move_raise(&self, _window: u32, _x: i32, _y: i32) {}
    fn grab_keyboards(&self) -> Result<usize, String> {
        self.with(|state| {
            state.asked_elsewhere();
            state.calls.push(Call::TakeKeyboards);
            state.grabbed = state.grab_error.is_none() && state.keyboards > 0;
            state.grab_error.clone().map_or(Ok(state.keyboards), Err)
        })
    }
    fn held_keys(&self, with_enter: bool) -> Vec<HeldKey> {
        self.with(|state| {
            state.asked_elsewhere();
            let mut keys = state.held.pop_front().unwrap_or_else(|| std::mem::take(&mut state.typed_in_grab));
            if with_enter {
                keys.append(&mut state.typed_behind_enter);
            }
            keys
        })
    }
    fn ungrab_keyboards(&self, with_enter: bool) {
        let look = self.with(|state| {
            state.asked_elsewhere();
            state.calls.push(Call::LetKeyboardsGo);
            state.grabbed = false;
            state.taken_with_enter &= !with_enter;
            state.as_ungrabbed.take()
        });
        if let Some(look) = look {
            look();
        }
        self.with(|state| {
            for (pressed, keycode) in std::mem::take(&mut state.after_ungrab) {
                state.user(pressed, keycode, false);
            }
        });
    }
    fn send_marker(&self, marker: u32) {
        let more = self.with(|state| {
            state.calls.push(Call::Marker(marker));
            state.sent();
            if state.echo_markers {
                let mut request = vec![X11_NO_OPERATION_OPCODE, 0];
                request.extend(2u16.to_ne_bytes());
                request.extend(marker.to_ne_bytes());
                state.chunks.push(RecordChunk { category: XRECORD_FROM_CLIENT, client_swapped: false, client: MARKER_CLIENT, data: request });
            }
            let behind = state.behind_marker.take();
            let more = behind.is_some();
            state.chunks.extend(behind.map(|data| chunk(XRECORD_FROM_SERVER, data)));
            more
        });
        self.wake.notify_all();
        if more {
            until(|| self.with(|state| state.chunks.is_empty() && !state.handing));
        }
    }
    fn marker_client(&self) -> u32 {
        MARKER_CLIENT
    }
    fn keys_down(&self) -> Option<Vec<u8>> {
        self.with(|state| {
            state.sent();
            state.frozen_looks = state.frozen_looks.saturating_sub(1);
            state.down.clone()
        })
    }
    fn physical_keys_down(&self) -> Option<Vec<u8>> {
        self.with(|state| {
            state.asked_elsewhere();
            state.physical.clone()
        })
    }
    fn grab_key(&self, keycode: u8, modifiers: u16) -> bool {
        self.with(|state| {
            state.calls.push(Call::GrabKey(keycode, modifiers));
            !state.key_taken && state.refused_grab != Some((keycode, modifiers))
        })
    }
    fn ungrab_key(&self, keycode: u8) {
        self.with(|state| state.calls.push(Call::UngrabKey(keycode)));
    }
    fn end_key_grab(&self) {
        self.with(|state| state.calls.push(Call::EndKeyGrab));
    }
    fn grab_enter(&self, keycodes: &[u8], modifiers: &[u16]) -> Result<usize, String> {
        self.with(|state| {
            state.calls.push(Call::GrabEnter(keycodes.to_vec()));
            let keyboards = state.grab_error.clone().map_or(Ok(state.keyboards), Err)?;
            state.enter_grab = keycodes.iter().flat_map(|keycode| modifiers.iter().map(|held| (*keycode, *held))).collect();
            Ok(keyboards)
        })
    }
    fn ungrab_enter(&self) {
        self.with(|state| {
            state.calls.push(Call::UngrabEnter);
            state.enter_grab.clear();
        });
    }
    fn wait_enter(&self) -> Option<HeldKey> {
        self.with(|state| state.enter_waits += 1);
        let mut state = lock(&self.state);
        let press = loop {
            if state.enter_lost || std::mem::take(&mut state.enter_ended) {
                break None;
            }
            if let Some(press) = state.enters.pop_front() {
                break Some(press);
            }
            state = self.wake.wait_timeout(state, Duration::from_millis(2)).unwrap_or_else(PoisonError::into_inner).0;
        };
        state.enter_waits -= 1;
        press
    }
    fn end_enter_wait(&self) {
        self.with(|state| state.enter_ended = true);
    }
}

/// The resource id base of the fake's control connection.
const MARKER_CLIENT: u32 = 0x0420_0000;

fn payload(event_type: u8, keycode: u8, state: u16, timestamp: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 32];
    bytes[0] = event_type;
    bytes[1] = keycode;
    bytes[4..8].copy_from_slice(&timestamp.to_ne_bytes());
    bytes[28..30].copy_from_slice(&state.to_ne_bytes());
    bytes
}

fn stroke(shifted: bool) -> KeyEvent {
    KeyEvent {
        pressed: true,
        keycode: u32::from(A),
        key_name: "a".to_owned(),
        character: if shifted { "A" } else { "a" }.to_owned(),
        characters: vec!["a".to_owned(), "ф".to_owned()],
        group: 0,
        state: if shifted { SHIFT } else { 0 },
        timestamp: 1,
        ..KeyEvent::default()
    }
}

fn key(keycode: u8, name: &str, character: &str, group: i32, state: u32) -> KeyEvent {
    let both = vec![character.to_owned(), character.to_owned()];
    KeyEvent { pressed: true, keycode: u32::from(keycode), key_name: name.to_owned(), character: character.to_owned(), characters: both, group, state, timestamp: 1, ..KeyEvent::default() }
}

fn comma(group: i32, state: u32) -> KeyEvent {
    KeyEvent { characters: vec![",".to_owned(), "б".to_owned()], group, ..key(COMMA, "comma", ",", group, state) }
}

fn tap(keycode: u8) -> [Call; 2] {
    [Call::Fake(true, keycode), Call::Fake(false, keycode)]
}

fn shifted_tap(keycode: u8) -> [Call; 4] {
    [Call::Fake(true, SHIFT_L), Call::Fake(true, keycode), Call::Fake(false, keycode), Call::Fake(false, SHIFT_L)]
}

/// The calls that type: locks and fakes, without the grab, flush and sync around them.
fn typing(fake: &Fake) -> Vec<Call> {
    fake.calls().into_iter().filter(|call| matches!(call, Call::Lock(_) | Call::Fake(..))).collect()
}

fn injection<'a>(strokes: &'a [KeyEvent], target_group: i32, boundary: Option<&'a KeyEvent>) -> Injection<'a> {
    Injection { strokes, target_group, boundary, source_group: None, late: &[], trailing: &[], kept_tail: 0, erased: None, mode: "boundary" }
}

fn opened(fake: &Arc<Fake>) -> X11Backend {
    let backend = fake.backend();
    backend.shared.open().expect("fake server opens");
    backend
}

fn expected_len(backend: &X11Backend) -> usize {
    lock(&backend.shared.expected).queue.len()
}

// ---------------------------------------------------------------------------------------------------------- events

#[test]
fn a_key_event_carries_its_characters_in_every_group() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let event = backend.shared.decode_event(&*fake, &payload(2, A, 0, 77)).expect("a key");
    assert_eq!((event.pressed, event.keycode, event.key_name.as_str()), (true, u32::from(A), "a"));
    assert_eq!((event.character.as_str(), event.characters.clone(), event.group, event.timestamp), ("a", vec!["a".to_owned(), "ф".to_owned()], 0, 77));
    let second_group = backend.shared.decode_event(&*fake, &payload(3, A, 1 << 13 | 1, 5)).expect("a release");
    assert!(!second_group.pressed && second_group.group == 1);
    assert_eq!((second_group.character.as_str(), second_group.characters.clone()), ("Ф", vec!["A".to_owned(), "Ф".to_owned()]));
}

/// The press a letter nobody pressed is typed with is the one RECORD would bring of its key.
#[test]
fn a_letter_names_the_press_that_types_it() {
    let fake = Fake::new();
    assert_eq!(fake.backend().letter_key(1, 'ф'), None, "no server");
    let backend = opened(&fake);
    for (letter, shift) in [('ф', 0), ('Ф', 1)] {
        let pressed = backend.shared.decode_event(&*fake, &payload(2, A, 1 << 13 | shift, 0)).expect("a key");
        assert_eq!(backend.letter_key(1, letter), Some(KeyEvent { state: u32::from(shift), ..pressed }));
    }
    // A letter no key types, one of the other layout, and groups the keyboard does not have.
    for (group, letter) in [(1, 'ё'), (1, 'a'), (2, 'ф'), (-1, 'ф')] {
        assert_eq!(backend.letter_key(group, letter), None, "{group} {letter}");
    }
}

/// A correction types a key again with Shift or without it, and never with the right Alt (`lv3:ralt_switch`, `misc:typo`): the
/// quote of `«ghbdtn»` came back as the comma of its key, `бприветю`. Shift, Caps Lock and Num Lock change nothing here, and
/// neither does the right Alt with a key that has no third level.
#[test]
fn a_sign_typed_with_the_right_alt_is_not_typed_again_as_the_plain_key() {
    let mut map = keymap();
    let levels = [(0x1, 1), (0x80, 2), (0x81, 3)];
    let entries = levels.map(|(mods_mask, level)| TypeEntry { active: true, mods_mask, level }).to_vec();
    map.types.push(KeyType { mods_mask: 0x81, num_levels: 4, entries });
    map.keys[usize::from(COMMA - map.min_keycode)] =
        KeySyms { kt_index: [3; 4], group_info: 2, width: 4, syms: sym(&[0x2c, 0x3c, 0xab, 0x201e, 0x6c2, 0x6e2, 0xab, 0x201e]) };
    let state = FakeState { down: Some(Vec::new()), ..FakeState::default() };
    let fake = Arc::new(Fake { map, state: Mutex::new(state), wake: Condvar::new() });
    let backend = opened(&fake);
    let again = |keycode: u8, state: u16| {
        let event = backend.shared.decode_event(&*fake, &payload(2, keycode, state, 1)).expect("a key");
        backend.types_again(&event)
    };
    for group in [0, 1 << 13] {
        for quote in [0x80, 0x81, 0x82, 0x90] {
            assert!(!again(COMMA, group | quote), "{quote:#x}");
        }
        for plain in [0, 0x1, 0x2, 0x10, 0x13] {
            assert!(again(COMMA, group | plain) && again(A, group | plain), "{plain:#x}");
        }
        assert!(again(A, group | 0x80), "no third level");
    }
}

/// A press names the window that has the keyboard as the key is read, as `focused_window` names it: the window of the
/// program, not the child that holds the focus. Nobody having the keyboard is no window. A release and one of
/// KeySwitch's own keys name none, and the server is not asked for them.
#[test]
fn a_press_names_the_window_that_has_the_keyboard() {
    let fake = Fake::new();
    let backend = opened(&fake);
    assert_eq!(backend.shared.decode_event(&*fake, &payload(2, A, 0, 1)).expect("a key").window, 0, "nobody has the keyboard");
    fake.with(|state| {
        state.focus = Some(300);
        state.parents.insert(300, 200);
        state.classes.insert(200, ("editor".to_owned(), "Editor".to_owned()));
    });
    let pressed = backend.shared.decode_event(&*fake, &payload(2, A, 0, 2)).expect("a key");
    assert_eq!((pressed.window, backend.focused_window().expect("a window").window), (200, 200));
    let asked = fake.with(|state| state.focus_queries);
    assert_eq!(backend.shared.decode_event(&*fake, &payload(3, A, 0, 3)).expect("a release").window, 0);
    lock(&backend.shared.expected).queue.push_back((true, A));
    lock(&backend.shared.expected).deadline = Instant::now() + Duration::from_secs(60);
    let own = backend.shared.decode_event(&*fake, &payload(2, A, 0, 4)).expect("a key of its own");
    assert!(own.synthetic && own.window == 0);
    assert_eq!(fake.with(|state| state.focus_queries), asked, "neither asks the server");
}

/// What is typed into the lock screen is a password, though the window before it still has the focus: the engine hears of a
/// click and nothing of the key, and types no correction there. The modifiers and the releases it hears of as before.
#[test]
fn a_key_typed_into_the_lock_screen_or_a_prompt_of_the_desktop_is_not_read() {
    let places: [(fn(&X11Backend, bool), &str); 2] =
        [(X11Backend::screen_locked, "Экран заблокирован; замена отменена"), (X11Backend::field_hidden, "Рабочий стол спрашивает пароль; замена отменена")];
    for (password_asked, refusal) in places {
        let fake = Fake::new();
        let backend = opened(&fake);
        password_asked(&backend, true);
        let key = backend.shared.decode_event(&*fake, &payload(2, A, 0, 7)).expect("an event");
        assert_eq!((key.key_name.as_str(), key.character.as_str(), key.keycode, key.pressed, key.timestamp), ("Pointer", "", 0, true, 7));
        assert!(key.characters.iter().all(String::is_empty));
        assert_eq!(*lock(&backend.shared.last_typed), None, "no key of the window");
        let released = backend.shared.decode_event(&*fake, &payload(3, A, 0, 8)).expect("a release");
        assert_eq!((released.key_name.as_str(), released.pressed), ("a", false), "a key down as the screen locked comes up");
        assert_eq!(backend.shared.decode_event(&*fake, &payload(2, SHIFT_L, 0, 9)).expect("a modifier").key_name, "Shift_L");
        assert_eq!(backend.try_hold_input(), Err(failed(refusal)));
        password_asked(&backend, false);
        assert_eq!(backend.shared.decode_event(&*fake, &payload(2, A, 0, 10)).expect("a key").character, "a");
        assert_eq!(backend.try_hold_input(), Ok(()));
    }
}

#[test]
fn the_group_is_the_one_in_the_event_state_and_a_missing_one_gives_no_character() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let third = backend.shared.decode_event(&*fake, &payload(2, A, 2 << 13, 1)).expect("a key");
    assert_eq!((third.group, third.character.as_str()), (2, ""), "two characters are known, the group is the third");
}

#[test]
fn return_and_tab_carry_their_control_characters_and_a_wheel_is_only_a_turn() {
    let fake = Fake::new();
    let backend = opened(&fake);
    assert_eq!(backend.shared.decode_event(&*fake, &payload(2, RETURN, 0, 1)).expect("return").character, "\n");
    assert_eq!(backend.shared.decode_event(&*fake, &payload(2, TAB, 0, 1)).expect("tab").character, "\t");
    for button in [4, 5, 6, 7] {
        let turn = backend.shared.decode_event(&*fake, &payload(4, button, 0, 1)).expect("a turn of the wheel");
        assert_eq!((turn.key_name.as_str(), turn.pressed, turn.timestamp), ("Wheel", false, 1), "the wheel moves the view, not the caret");
    }
    let click = backend.shared.decode_event(&*fake, &payload(4, 1, 0, 9)).expect("a click");
    assert_eq!((click.key_name.as_str(), click.group, click.timestamp, click.characters.len()), ("Pointer", -1, 9, 2));
    assert!(backend.shared.decode_event(&*fake, &payload(6, 1, 0, 9)).is_none(), "a motion is not a key");
}

/// While the text of an abbreviation is shown, Tab is grabbed: its press comes `deferred` and gives the keyboard back at
/// once, its release comes `deferred` too, and the engine's answer types it or drops it. A Tab with Shift or Ctrl, a Tab
/// when nothing is shown, and one the server would not grab are the window's, as every key is on X11.
#[test]
fn a_tab_grabbed_while_a_text_is_shown_waits_for_the_engine() {
    let fake = Fake::new();
    let unopened = fake.backend();
    unopened.want_tab(true);
    assert!(fake.calls().is_empty(), "no server, nothing grabbed");
    let backend = opened(&fake);
    let tab = |state: u16| backend.shared.decode_event(&*fake, &payload(2, TAB, state, 1)).expect("tab");
    assert!(!tab(0).deferred, "nothing shown: the window's");
    assert_eq!(backend.complete_action(true), Ok(0), "no Tab owed");
    backend.want_tab(true);
    backend.want_tab(true);
    assert_eq!(fake.calls(), [Call::GrabKey(TAB, 0)], "grabbed once");
    for modifiers in [1, 4, 8] {
        assert!(!tab(modifiers).deferred, "Shift, Ctrl, Alt: not grabbed");
    }
    // Caps Lock, Num Lock and the group change no Tab.
    let taken = tab(2 | 16 | 1 << 13);
    assert!(taken.deferred && fake.calls().ends_with(&[Call::EndKeyGrab]));
    let typed = *lock(&backend.shared.last_typed);
    assert!(backend.shared.decode_event(&*fake, &payload(3, TAB, 0, 2)).expect("its release").deferred);
    assert!(!backend.shared.decode_event(&*fake, &payload(3, TAB, 0, 3)).expect("a release after").deferred);
    assert_eq!(*lock(&backend.shared.last_typed), typed, "no key typed in the window");
    // Typed now: the grab goes first, and the Tab comes back as the backend's own.
    assert_eq!(backend.complete_action(true), Ok(2));
    let grabs: Vec<Call> = fake.calls().into_iter().filter(|call| matches!(call, Call::GrabKey(..) | Call::UngrabKey(_) | Call::EndKeyGrab | Call::Fake(..))).collect();
    assert!(grabs.ends_with(&[Call::EndKeyGrab, Call::UngrabKey(TAB), Call::Fake(true, TAB), Call::Fake(false, TAB)]), "{grabs:?}");
    assert!(backend.shared.decode_event(&*fake, &payload(2, TAB, 0, 4)).expect("its echo").synthetic);
    // Dropped: the text went in for it.
    backend.want_tab(true);
    assert!(tab(0).deferred);
    backend.want_tab(false);
    let before = fake.calls().len();
    assert_eq!(backend.complete_action(false), Ok(0));
    assert_eq!(fake.calls().len(), before, "nothing typed");
    // A key XTest refuses fails the answer.
    backend.want_tab(true);
    assert!(tab(0).deferred);
    fake.with(|state| state.fail_fake = Some(state.fakes_seen));
    assert!(backend.complete_action(true).is_err());
    assert_eq!(expected_len(&backend), 0);
    // A server that grabs nothing, or a keymap with no Tab, leaves Tab to the window.
    fake.with(|state| state.key_taken = true);
    backend.want_tab(true);
    assert!(!tab(0).deferred);
    backend.want_tab(false);
    fake.with(|state| {
        state.key_taken = false;
        state.missing_keysyms.push(TAB_KEYSYM);
    });
    let before = fake.calls().len();
    backend.want_tab(true);
    assert_eq!(fake.calls().len(), before, "no key 0 grabbed: that would be every key");
    // A Tab owed to a backend closed meanwhile is typed nowhere.
    unopened.shared.tab_owed.store(true, Ordering::SeqCst);
    assert_eq!(unopened.complete_action(true), Ok(0));
}

/// While the `@` shown for a quote stands, Ctrl+V, Ctrl+Shift+V and Shift+Insert are grabbed: a press of one comes
/// `deferred` and gives the keyboard back at once, its release comes `deferred` too, and the engine's answer types it, the
/// grabs let go first, or drops it. A modifier let go of meanwhile is typed around the paste; one still down, with either
/// of its keys, is not. Another chord, a paste when nothing is shown, and pastes the server would not grab are the
/// window's.
#[test]
fn a_paste_grabbed_while_the_at_sign_stands_waits_for_the_engine() {
    let fake = Fake::new();
    let unopened = fake.backend();
    unopened.want_paste(true);
    assert!(fake.calls().is_empty(), "no server, nothing grabbed");
    let backend = opened(&fake);
    let press = |keycode: u8, state: u16| backend.shared.decode_event(&*fake, &payload(2, keycode, state, 1)).expect("a key");
    let release = |keycode: u8| backend.shared.decode_event(&*fake, &payload(3, keycode, 4, 2)).expect("a release");
    let grabs = || -> Vec<Call> {
        fake.calls().into_iter().filter(|call| matches!(call, Call::GrabKey(..) | Call::UngrabKey(_) | Call::EndKeyGrab | Call::Fake(..))).collect()
    };
    assert!(!press(V, 4).deferred, "nothing shown: the window's");
    backend.want_paste(false);
    backend.want_paste(true);
    backend.want_paste(true);
    assert_eq!(fake.calls(), [Call::GrabKey(V, 4), Call::GrabKey(V, 5), Call::GrabKey(INSERT, 1)], "grabbed once");
    // Every chord grabbed is one the engine knows for a paste kept back (`Shared::is_kept_paste`), Caps Lock and Num Lock
    // aside: a grabbed press it did not know went its usual way, and the paste never reached the window.
    let known = |event: &KeyEvent| {
        let chord = event.state & ks_backend::constants::CHORD_MODIFIERS_MASK;
        backend.kept_paste_chords().iter().any(|(held, key)| *held == chord && event.key_name.to_lowercase() == *key)
    };
    for (keycode, modifiers) in [(V, 4), (V, 5), (INSERT, 1), (V, 4 | 2 | 16)] {
        let event = press(keycode, modifiers);
        assert!(event.deferred && known(&event), "{keycode} {modifiers}: {event:?}");
        assert!(release(keycode).deferred);
        assert_eq!(backend.complete_action(false), Ok(0));
        backend.want_paste(true);
    }
    for (keycode, modifiers) in [(V, 0), (V, 1), (V, 4 | 8), (INSERT, 4), (A, 4)] {
        assert!(!press(keycode, modifiers).deferred, "not a paste chord: {keycode} {modifiers}");
    }
    // Caps Lock, Num Lock and the group change no paste; Ctrl still down types none around it.
    fake.with(|state| state.down = Some(vec![CONTROL_L]));
    assert!(press(V, 4 | 2 | 16 | 1 << 13).deferred && fake.calls().ends_with(&[Call::EndKeyGrab]));
    let typed = *lock(&backend.shared.last_typed);
    assert!(release(V).deferred);
    assert!(!release(V).deferred, "a release after");
    assert!(!backend.shared.paste_taken(&*fake, 0, false, 0), "no release is owed for no key");
    assert_eq!(*lock(&backend.shared.last_typed), typed, "no key typed in the window");
    assert_eq!(backend.complete_action(true), Ok(2));
    assert!(grabs().ends_with(&[Call::UngrabKey(V), Call::UngrabKey(INSERT), Call::Fake(true, V), Call::Fake(false, V)]), "{:?}", grabs());
    assert!(backend.shared.decode_event(&*fake, &payload(2, V, 4, 3)).expect("its echo").synthetic);
    // Ctrl+Shift+V with both let go: they go down before it and up after it.
    fake.with(|state| state.down = Some(Vec::new()));
    backend.want_paste(true);
    assert!(press(V, 5).deferred);
    assert_eq!(backend.complete_action(true), Ok(6));
    assert!(typing(&fake).ends_with(&[
        Call::Fake(true, CONTROL_L),
        Call::Fake(true, SHIFT_L),
        Call::Fake(true, V),
        Call::Fake(false, V),
        Call::Fake(false, SHIFT_L),
        Call::Fake(false, CONTROL_L)
    ]));
    // The right Ctrl down is Ctrl down; Shift+Insert with Shift let go gets its Shift.
    fake.with(|state| state.down = Some(vec![CONTROL_R]));
    backend.want_paste(true);
    assert!(press(V, 4).deferred);
    assert_eq!(backend.complete_action(true), Ok(2));
    fake.with(|state| state.down = None);
    backend.want_paste(true);
    assert!(press(INSERT, 1).deferred);
    assert_eq!(backend.complete_action(true), Ok(4), "a server that does not tell its keys: Shift typed around");
    // Dropped: the `@` stays before the text, typed by the engine.
    backend.want_paste(true);
    assert!(press(V, 4).deferred);
    backend.want_paste(false);
    let before = fake.calls().len();
    assert_eq!(backend.complete_action(false), Ok(0));
    assert_eq!(fake.calls().len(), before, "nothing typed");
    assert_eq!(backend.complete_action(true), Ok(0), "no paste owed");
    // A key XTest refuses fails the answer.
    backend.want_paste(true);
    assert!(press(V, 4).deferred);
    fake.with(|state| state.fail_fake = Some(state.fakes_seen));
    assert!(backend.complete_action(true).is_err());
    assert_eq!(expected_len(&backend), 0);
    // A server that refuses one chord leaves them all to the window.
    fake.with(|state| state.refused_grab = Some((V, 5)));
    let before = fake.calls().len();
    backend.want_paste(true);
    assert_eq!(fake.calls()[before..], [Call::GrabKey(V, 4), Call::GrabKey(V, 5), Call::UngrabKey(V), Call::UngrabKey(INSERT)]);
    assert!(!press(V, 4).deferred);
    // A keyboard with no Insert has no Shift+Insert to grab: a grab of key 0 would be every key.
    fake.with(|state| {
        state.refused_grab = None;
        state.missing_keysyms.push(crate::constants::INSERT_KEYSYM);
    });
    let before = fake.calls().len();
    backend.want_paste(true);
    assert_eq!(fake.calls()[before..], [Call::GrabKey(V, 4), Call::GrabKey(V, 5)]);
    // A paste owed to a backend closed meanwhile is typed nowhere.
    *lock(&unopened.shared.paste_owed) = Some((V, 4));
    assert_eq!(unopened.complete_action(true), Ok(0));
}

#[test]
fn characters_follow_shift_caps_lock_and_the_group_fallback() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let shared = &backend.shared;
    assert_eq!(shared.character_for_keycode(&*fake, A, 0, 0), "a");
    assert_eq!(shared.character_for_keycode(&*fake, A, 0, SHIFT_MASK.low::<u16>()), "A");
    assert_eq!(shared.character_for_keycode(&*fake, A, 0, LOCK_MASK.low::<u16>()), "A", "caps lock turns a letter over");
    assert_eq!(shared.character_for_keycode(&*fake, A, 0, (LOCK_MASK | SHIFT_MASK).low::<u16>()), "a", "shift and caps lock cancel");
    assert_eq!(shared.character_for_keycode(&*fake, COMMA, 1, 0), "б");
    assert_eq!(shared.character_for_keycode(&*fake, COMMA, 0, LOCK_MASK.low::<u16>()), ",", "caps lock leaves a sign");
    // Space has only group 0: the lookup applies the group fallback.
    assert_eq!(shared.character_for_keycode(&*fake, SPACE, 1, 0), " ");
    // Backspace is no printable character, and an unknown key has none.
    assert_eq!(shared.character_for_keycode(&*fake, BACKSPACE, 0, 0), "");
    assert_eq!(shared.character_for_keycode(&*fake, 99, 0, 0), "");
    assert_eq!(shared.key_name(&*fake, A), "a");
    assert_eq!(shared.key_name(&*fake, BACKSPACE), "BackSpace");
    assert_eq!(shared.key_name(&*fake, 99), "");
}

#[test]
fn expected_keys_are_recognised_once_in_order_and_forgotten_after_the_deadline() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let shared = &backend.shared;
    assert!(!shared.consume_expected(true, A));
    shared.expect(&[&[(true, A), (false, A)]]);
    assert!(!shared.consume_expected(false, A), "the head of the queue is the press");
    assert!(shared.consume_expected(true, A));
    assert!(shared.consume_expected(false, A));
    assert!(!shared.consume_expected(false, A));
    shared.expect(&[&[(true, A)]]);
    lock(&shared.expected).deadline = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
    assert!(!shared.consume_expected(true, A));
    assert_eq!(expected_len(&backend), 0, "a late key empties the queue");
}

// ------------------------------------------------------------------------------------------------- open and probe

#[test]
fn the_group_count_is_clamped_and_the_filter_is_ignored() {
    let fake = Fake::new();
    let connector = |fake: &Arc<Fake>| -> Connector {
        let api = fake.clone();
        Box::new(move || Ok(api.clone()))
    };
    assert_eq!(X11Backend::with_group_count(1, connector(&fake), None).shared.group_count, 2);
    assert_eq!(X11Backend::with_group_count(9, connector(&fake), None).shared.group_count, 4);
    let backend = fake.backend();
    assert!(!backend.running());
    backend.set_key_filter(Some(Arc::new(|_| KeyDisposition::Consume)));
    assert!(!backend.filters_keys(), "the filter is taken and never asked: every key has reached the window");
    backend.hold_input();
    assert_eq!((backend.release_input(), backend.complete_action(true)), (Ok(0), Ok(0)));
}

#[test]
fn a_probe_reports_the_versions_and_closes_a_connection_it_opened() {
    let fake = Fake::new();
    let backend = fake.backend();
    let probe = backend.probe();
    assert!(probe.available && probe.error.is_empty());
    assert_eq!((probe.record_version.as_str(), probe.xtest_version.as_str(), probe.xkb_version.as_str()), ("1.13", "2.2", "1.0"));
    assert_eq!(probe.current_group, 0);
    assert!(backend.shared.api().is_none(), "the temporary connection is closed");
    fake.with(|state| state.record_version_error = true);
    let failed = backend.probe();
    assert!(!failed.available && failed.error == "Расширение XRecord недоступно" && failed.record_version == "—" && failed.current_group == -1);
}

#[test]
fn a_connector_that_fails_makes_an_unavailable_probe_with_its_message() {
    let backend = X11Backend::new(Box::new(|| Err(failed("Переменная DISPLAY не задана"))), None);
    let probe = backend.probe();
    assert!(!probe.available && probe.error == "Переменная DISPLAY не задана" && probe.xkb_version == "—");
}

// --------------------------------------------------------------------------------------------------------- capture

fn chunk(category: u8, data: Vec<u8>) -> RecordChunk {
    RecordChunk { category, client_swapped: false, client: 0, data }
}

#[test]
fn start_hands_every_key_of_a_reply_to_the_listener_and_stop_ends_the_thread() {
    let fake = Fake::new();
    let backend = fake.backend();
    let mut data = payload(2, A, 0, 1);
    data.extend(payload(3, A, 0, 2));
    fake.with(|state| {
        state.block_record = true;
        state.chunks = vec![
            chunk(XRECORD_START_OF_DATA, vec![]),
            RecordChunk { category: 0, client_swapped: true, client: 0, data: payload(2, A, 0, 9) },
            chunk(0, data),
            chunk(0, vec![]),
        ];
    });
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let watched = Arc::new(Mutex::new(Vec::new()));
    let watching = watched.clone();
    backend.watch_keys(Arc::new(move |event| lock(&watching).push((event.pressed, event.timestamp))));
    backend.start(Arc::new(move |event| lock(&sink).push((event.pressed, event.timestamp)))).expect("starts");
    assert!(backend.running());
    // The replies after the start-of-data one are handled on the capture thread, after `start` returns.
    let deadline = Instant::now() + Duration::from_secs(2);
    while lock(&seen).len() < 2 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(*lock(&seen), vec![(true, 1), (false, 2)], "the swapped and the empty replies are skipped");
    assert_eq!(*lock(&watched), *lock(&seen), "the watcher hears what the engine does");
    backend.start(Arc::new(|_| {})).expect("a second start does nothing");
    backend.stop();
    assert!(!backend.running());
    backend.close();
    assert!(backend.shared.api().is_none());
}

#[test]
fn start_needs_the_server_to_confirm_the_capture() {
    let fake = Fake::new();
    let backend = fake.backend();
    // The stream ends without a start-of-data reply.
    let error = backend.start(Arc::new(|_| {})).expect_err("no confirmation");
    assert_eq!(error.to_string(), "XRecord завершился до подтверждения запуска");
    assert!(backend.shared.api().is_none(), "a failed start closes the connection");
    fake.with(|state| state.record_version_error = true);
    assert_eq!(backend.start(Arc::new(|_| {})).expect_err("no record").to_string(), "XRecord не поддерживается X-сервером");
}

#[test]
fn a_stream_that_breaks_while_running_clears_the_running_flag() {
    let fake = Fake::new();
    let backend = fake.backend();
    fake.with(|state| {
        state.chunks = vec![chunk(XRECORD_START_OF_DATA, vec![])];
        state.record_error = true;
    });
    backend.start(Arc::new(|_| {})).expect("started before it broke");
    let deadline = Instant::now() + Duration::from_secs(2);
    while backend.running() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!backend.running());
}

// ------------------------------------------------------------------------------------------------------ groups

#[test]
fn the_group_is_read_and_switched_inside_the_known_range() {
    let fake = Fake::new();
    let backend = fake.backend();
    assert_eq!(backend.current_group(), Ok(-1), "no connection");
    assert_eq!(backend.switch_group(1).expect_err("not running").to_string(), "X11 backend не запущен");
    backend.shared.open().expect("open");
    fake.with(|state| state.group = 1);
    assert_eq!(backend.current_group(), Ok(1));
    assert_eq!(backend.switch_group(2).expect_err("unknown").to_string(), "Неизвестная группа раскладки 2");
    assert!(backend.switch_group(0).is_ok());
    assert_eq!(fake.calls(), vec![Call::Lock(0), Call::Flush]);
    fake.with(|state| state.fail_lock = Some(1));
    assert_eq!(backend.switch_group(1).expect_err("refused").to_string(), "Не удалось переключить XKB-группу на 1");
}

/// A desktop that keeps the group: it notes each request, and when it takes one the server shows the group, unless it never
/// gets round to it.
/// What a desktop does while it is asked for a group.
type WhileAsked = Box<dyn Fn() + Send + Sync>;

struct Desktop {
    fake: Arc<Fake>,
    takes: AtomicBool,
    shows: bool,
    asked: Mutex<Vec<u8>>,
    while_asked: Mutex<Option<WhileAsked>>,
}

impl DesktopLayouts for Desktop {
    fn activate(&self, group: u8) -> bool {
        lock(&self.asked).push(group);
        let takes = self.takes.load(Ordering::SeqCst);
        if let Some(work) = lock(&self.while_asked).as_ref() {
            work();
        }
        if takes && self.shows {
            self.fake.with(|state| state.group = group);
        }
        takes
    }
}

fn with_desktop(fake: &Arc<Fake>, takes: bool, shows: bool) -> (X11Backend, Arc<Desktop>) {
    let backend = opened(fake);
    let desktop = keeping_layouts(fake, &backend, takes, shows);
    (backend, desktop)
}

fn keeping_layouts(fake: &Arc<Fake>, backend: &X11Backend, takes: bool, shows: bool) -> Arc<Desktop> {
    let desktop = Arc::new(Desktop { fake: fake.clone(), takes: AtomicBool::new(takes), shows, asked: Mutex::new(Vec::new()), while_asked: Mutex::new(None) });
    backend.use_desktop_layouts(desktop.clone());
    desktop
}

#[test]
fn a_desktop_that_keeps_the_group_is_asked_for_it_and_xkb_is_left_alone() {
    let fake = Fake::new();
    let (backend, desktop) = with_desktop(&fake, true, true);
    let started = Instant::now();
    assert!(backend.switch_group(1).is_ok());
    assert!(started.elapsed() >= Duration::from_millis(DESKTOP_ENGINE_SETTLE_MS), "the keys after a switch are held back");
    assert_eq!(backend.current_group(), Ok(1));
    let strokes = [stroke(true)];
    assert_eq!(backend.inject_correction(Injection { source_group: Some(0), ..injection(&strokes, 1, None) }), Ok(0));
    // The group it shows already is not asked for again.
    assert_eq!(*lock(&desktop.asked), vec![1]);
    let mut want = tap(BACKSPACE).to_vec();
    want.extend(shifted_tap(A));
    assert_eq!(typing(&fake), want, "no group is locked past the desktop");
}

#[test]
fn a_sign_that_keeps_its_glyph_is_typed_in_the_target_layout_where_the_desktop_keeps_the_group() {
    let fake = Fake::new();
    let (backend, desktop) = with_desktop(&fake, true, true);
    let boundary = comma(0, 0);
    let strokes = [stroke(true)];
    assert_eq!(backend.inject_correction(Injection { source_group: Some(0), ..injection(&strokes, 1, Some(&boundary)) }), Ok(0));
    // One switch: the comma of the Russian layout is Shift and the key of `/`.
    assert_eq!(*lock(&desktop.asked), vec![1]);
    let mut want = tap(BACKSPACE).to_vec();
    want.extend(tap(BACKSPACE));
    want.extend(shifted_tap(A));
    want.extend(shifted_tap(SLASH));
    assert_eq!(typing(&fake), want);
    // The period of the Russian layout is the same key without Shift.
    let fake = Fake::new();
    let (backend, desktop) = with_desktop(&fake, true, true);
    let period = KeyEvent { character: ".".to_owned(), characters: vec![".".to_owned(), "ю".to_owned()], ..comma(0, 0) };
    assert_eq!(backend.inject_correction(Injection { source_group: Some(0), ..injection(&strokes, 1, Some(&period)) }), Ok(0));
    assert_eq!(*lock(&desktop.asked), vec![1]);
    let mut want = tap(BACKSPACE).to_vec();
    want.extend(tap(BACKSPACE));
    want.extend(shifted_tap(A));
    want.extend(tap(SLASH));
    assert_eq!(typing(&fake), want);
    // A sign of two characters has no one key: the layout is switched for it, a moment after the keys before it.
    let fake = Fake::new();
    let (backend, desktop) = with_desktop(&fake, true, true);
    let wide = KeyEvent { character: ",,".to_owned(), ..comma(0, 0) };
    let started = Instant::now();
    assert_eq!(backend.inject_correction(Injection { source_group: Some(0), ..injection(&strokes, 1, Some(&wide)) }), Ok(0));
    assert_eq!(*lock(&desktop.asked), vec![1, 0, 1]);
    assert!(started.elapsed() >= Duration::from_millis(DESKTOP_SWITCH_SETTLE_MS), "the keys before a switch are given time");
}

#[test]
fn a_desktop_that_refuses_or_never_shows_the_group_leaves_it_to_xkb() {
    let fake = Fake::new();
    let (backend, desktop) = with_desktop(&fake, false, false);
    assert!(backend.switch_group(1).is_ok());
    assert_eq!((lock(&desktop.asked).clone(), typing(&fake)), (vec![1], vec![Call::Lock(1)]));
    let fake = Fake::new();
    let (backend, desktop) = with_desktop(&fake, true, false);
    assert!(backend.switch_group(1).is_ok());
    assert_eq!((lock(&desktop.asked).clone(), typing(&fake)), (vec![1], vec![Call::Lock(1)]));
}

#[test]
fn cinnamon_is_known_by_its_name_and_its_layouts_give_the_groups() {
    assert!(is_cinnamon_desktop("X-Cinnamon"));
    assert!(is_cinnamon_desktop("ubuntu:cinnamon"));
    assert!(!is_cinnamon_desktop("ubuntu:GNOME"));
    assert!(!is_cinnamon_desktop(""));
    let source = |kind: &str, index: i32| (kind.to_owned(), index);
    // An input method between two layouts has no group of its own.
    let sources = [source("xkb", 0), source("ibus", 1), source("xkb", 2)];
    assert_eq!((0..3).map(|group| cinnamon_source_for_group(&sources, group)).collect::<Vec<_>>(), vec![Some(0), Some(2), None]);
    let four: Vec<(String, i32)> = (0..4).map(|index| source("xkb", index)).collect();
    assert_eq!(cinnamon_source_for_group(&four, 0), None, "more layouts than one keymap holds");
}

// ---------------------------------------------------------------------------------------------------- injection

#[test]
fn an_injection_needs_an_open_backend_and_the_keys_it_types() {
    let fake = Fake::new();
    let backend = fake.backend();
    assert!(backend.inject_correction(injection(&[], 1, None)).expect_err("closed").to_string().contains("не запущен"));
    // A server without BackSpace has nothing to delete with.
    struct NoBackspace(Arc<Fake>);
    impl X11Api for NoBackspace {
        fn xkb_version(&self) -> String { self.0.xkb_version() }
        fn record_version(&self) -> Result<(u16, u16), String> { self.0.record_version() }
        fn xtest_version(&self) -> Result<(u8, u16), String> { self.0.xtest_version() }
        fn record_create_context(&self) -> Result<u32, String> { self.0.record_create_context() }
        fn record_enable(&self, context: u32, sink: &mut dyn FnMut(RecordChunk)) -> Result<(), String> { self.0.record_enable(context, sink) }
        fn record_disable(&self, context: u32) { self.0.record_disable(context) }
        fn record_free(&self, context: u32) { self.0.record_free(context) }
        fn sync(&self) { self.0.sync() }
        fn flush(&self) { self.0.flush() }
        fn keysym(&self, keycode: u8, group: u8, level: u8) -> u32 { self.0.keysym(keycode, group, level) }
        fn lookup_keysym(&self, keycode: u8, state: u16) -> Option<u32> { self.0.lookup_keysym(keycode, state) }
        fn keycode_for_keysym(&self, keysym: u32) -> u8 { if keysym == BACKSPACE_KEYSYM { 0 } else { self.0.keycode_for_keysym(keysym) } }
        fn xkb_state(&self) -> Option<XkbState> { self.0.xkb_state() }
        fn lock_group(&self, group: u8) -> bool { self.0.lock_group(group) }
        fn fake_key(&self, pressed: bool, keycode: u8) -> bool { self.0.fake_key(pressed, keycode) }
        fn grab_control(&self, impervious: bool) { self.0.grab_control(impervious) }
        fn grab_server(&self, taken: bool) { self.0.grab_server(taken) }
        fn input_focus(&self) -> Option<u32> { self.0.input_focus() }
        fn pointer(&self) -> Option<(i32, i32)> { self.0.pointer() }
        fn parent_window(&self, window: u32) -> Option<u32> { self.0.parent_window(window) }
        fn window_pid(&self, window: u32) -> u32 { self.0.window_pid(window) }
        fn class_hint(&self, window: u32) -> Option<(String, String)> { self.0.class_hint(window) }
        fn set_input_focus(&self, window: u32) { self.0.set_input_focus(window) }
        fn move_raise(&self, window: u32, x: i32, y: i32) { self.0.move_raise(window, x, y) }
        fn grab_keyboards(&self) -> Result<usize, String> { self.0.grab_keyboards() }
        fn held_keys(&self, with_enter: bool) -> Vec<HeldKey> { self.0.held_keys(with_enter) }
        fn ungrab_keyboards(&self, with_enter: bool) { self.0.ungrab_keyboards(with_enter) }
        fn send_marker(&self, marker: u32) { self.0.send_marker(marker) }
        fn marker_client(&self) -> u32 { self.0.marker_client() }
        fn keys_down(&self) -> Option<Vec<u8>> { self.0.keys_down() }
        fn physical_keys_down(&self) -> Option<Vec<u8>> { self.0.physical_keys_down() }
        fn grab_key(&self, keycode: u8, modifiers: u16) -> bool { self.0.grab_key(keycode, modifiers) }
        fn ungrab_key(&self, keycode: u8) { self.0.ungrab_key(keycode) }
        fn end_key_grab(&self) { self.0.end_key_grab() }
        fn grab_enter(&self, keycodes: &[u8], modifiers: &[u16]) -> Result<usize, String> { self.0.grab_enter(keycodes, modifiers) }
        fn ungrab_enter(&self) { self.0.ungrab_enter() }
        fn wait_enter(&self) -> Option<HeldKey> { self.0.wait_enter() }
        fn end_enter_wait(&self) { self.0.end_enter_wait() }
    }
    let api: Arc<dyn X11Api> = Arc::new(NoBackspace(Fake::new()));
    let broken = X11Backend::new(Box::new(move || Ok(api.clone())), None);
    broken.shared.open().expect("open");
    assert!(broken.inject_correction(injection(&[], 1, None)).expect_err("no BackSpace").to_string().contains("BackSpace"));
}

#[test]
fn a_correction_deletes_the_word_then_types_it_in_the_target_group_with_its_boundary() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let boundary = comma(0, SHIFT);
    let strokes = [stroke(true)];
    assert_eq!(backend.inject_correction(Injection { source_group: Some(0), ..injection(&strokes, 1, Some(&boundary)) }), Ok(0));
    // The comma key types a letter in the target group, so the boundary is kept as typed: target, source, target.
    let mut want = vec![Call::Lock(1)];
    want.extend(tap(BACKSPACE));
    want.extend(tap(BACKSPACE));
    want.extend(shifted_tap(A));
    want.extend([Call::Lock(0)]);
    want.extend(shifted_tap(COMMA));
    want.push(Call::Lock(1));
    assert_eq!(typing(&fake), want);
    let calls = fake.calls();
    assert_eq!(calls[0], Call::Grab(true));
    assert_eq!(calls[calls.len() - 2..], [Call::Grab(false), Call::Flush]);
    assert!(calls.contains(&Call::Sync));
    assert_eq!(expected_len(&backend), 4 + 4 + 4, "the deletes, the word and the boundary are expected echoes");
}

#[test]
fn a_boundary_that_means_the_same_in_both_layouts_goes_with_the_word() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let space = key(SPACE, "space", " ", 0, 0);
    assert_eq!(backend.inject_correction(injection(&[], 1, Some(&space))), Ok(0));
    let mut want = vec![Call::Lock(1)];
    want.extend(tap(BACKSPACE));
    want.extend(tap(SPACE));
    assert_eq!(typing(&fake), want);
    assert_eq!(expected_len(&backend), 4);
}

#[test]
fn caps_lock_flips_the_shift_of_a_letter_and_only_of_a_letter() {
    let fake = Fake::new();
    let backend = opened(&fake);
    fake.with(|state| state.locked_mods = LOCK_MASK.low::<u8>());
    // The user typed with caps lock on: the stroke is a lower-case letter at the shift level. Typed again with the lock on,
    // the letter needs a shift of its own to come out as it was.
    let mut typed = stroke(false);
    typed.state = LOCK_MASK;
    backend.inject_correction(injection(&[typed], 1, None)).expect("injects");
    let mut want = vec![Call::Lock(1)];
    want.extend(tap(BACKSPACE));
    want.extend(tap(A));
    assert_eq!(typing(&fake), want, "the stroke carried the lock itself: nothing to flip");
}

/// The first letters of a word in capitals are typed again while its Shift is still held: they need none of their own, and the release of
/// one would let theirs go: the Shift of a keyboard, and that of a remote-control tool, which types through XTest. One the replay left
/// down is let go first, and the capitals take a Shift of their own.
#[test]
fn capitals_are_typed_under_the_shift_that_is_held() {
    for (physical, replayed, own) in [(vec![SHIFT_L], vec![], false), (vec![SHIFT_L], vec![SHIFT_L], false), (vec![], vec![], false), (vec![], vec![SHIFT_L], true)] {
        let fake = Fake::new();
        let backend = opened(&fake);
        fake.with(|state| {
            state.down = Some(vec![SHIFT_L]);
            state.physical = Some(physical);
        });
        lock(&backend.shared.hold).xtest_down = replayed;
        backend.inject_correction(injection(&[stroke(true), stroke(true)], 1, None)).expect("injects");
        let mut want = if own { vec![Call::Fake(false, SHIFT_L)] } else { Vec::new() };
        want.push(Call::Lock(1));
        want.extend([tap(BACKSPACE), tap(BACKSPACE)].concat());
        want.extend(if own { [shifted_tap(A), shifted_tap(A)].concat() } else { [tap(A), tap(A)].concat() });
        assert_eq!(typing(&fake), want);
    }
}

/// The Shift the replay of one hold pressed is let go within the next one behind a letter: `HTML` came out as `HTMl` on GNOME 46.
#[test]
fn the_keys_typed_under_a_shift_within_a_hold_are_typed_again_under_it() {
    let fake = Fake::new();
    let (backend, _seen) = watched(&fake);
    let desktop = keeping_layouts(&fake, &backend, true, true);
    // One hold types the user's Shift again; the next begins while it is still down, and the desktop's switch takes long enough for one
    // more letter and for the user to let go.
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.user(true, SHIFT_L, false));
    assert_eq!(backend.shared.release_hold(), Ok(1));
    let user = fake.clone();
    *lock(&desktop.while_asked) = Some(Box::new(move || user.with(|state| {
        state.user(true, V, false);
        state.user(false, V, false);
        state.user(false, SHIFT_L, false);
    })));
    assert_eq!(backend.try_hold_input(), Ok(()));
    window(&fake);
    assert_eq!(backend.inject_correction(Injection { source_group: Some(0), ..injection(&[stroke(true), stroke(true)], 1, None) }), Ok(0));
    let typed = [(true, BACKSPACE), (false, BACKSPACE), (true, BACKSPACE), (false, BACKSPACE), (true, A), (false, A), (true, A), (false, A)];
    assert_eq!(window(&fake), typed, "the Shift of the replay is still down for them");
    assert_eq!(backend.shared.release_hold(), Ok(3));
    assert_eq!(window(&fake), [(true, V), (false, V), (false, SHIFT_L)]);
    until(|| fake.with(|state| state.sent_and_let_go()));
}

/// A desktop takes tenths of a second to change the layout. The user lets go of Shift meanwhile, and the capitals take one of KeySwitch's
/// own: `HTML` came out as `html` on GNOME 46.
#[test]
fn a_shift_let_go_while_the_desktop_switches_the_layout_leaves_the_capitals_capitals() {
    let fake = Fake::new();
    let (backend, desktop) = with_desktop(&fake, true, true);
    fake.with(|state| {
        state.down = Some(vec![SHIFT_L]);
        state.physical = Some(vec![SHIFT_L]);
    });
    let user = fake.clone();
    *lock(&desktop.while_asked) = Some(Box::new(move || user.with(|state| {
        state.down = Some(Vec::new());
        state.physical = Some(Vec::new());
    })));
    backend.inject_correction(Injection { source_group: Some(0), ..injection(&[stroke(true), stroke(true)], 1, None) }).expect("injects");
    let mut want = [tap(BACKSPACE), tap(BACKSPACE)].concat();
    want.extend([shifted_tap(A), shifted_tap(A)].concat());
    assert_eq!(typing(&fake), want);
    assert_eq!(expected_len(&backend), want.len());
}

#[test]
fn late_keys_are_deleted_and_typed_again_outside_the_expected_echo() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let strokes = [stroke(false)];
    let late = [stroke(true)];
    assert_eq!(backend.inject_correction(Injection { late: &late, ..injection(&strokes, 1, None) }), Ok(0));
    let mut want = vec![Call::Lock(1)];
    want.extend(tap(BACKSPACE));
    want.extend(tap(BACKSPACE));
    want.extend(tap(A));
    want.extend(shifted_tap(A));
    assert_eq!(typing(&fake), want);
    assert_eq!(expected_len(&backend), 3 * 2, "the late taps are not expected: the engine must see them as typed");
    fake.with(|state| state.fail_fake = Some(state.fakes_seen + 6));
    assert!(backend.inject_correction(Injection { late: &late, ..injection(&strokes, 1, None) }).is_err());
    assert_eq!(expected_len(&backend), 0);
}

#[test]
fn a_refused_lock_or_key_clears_the_expected_keys_and_lets_go_of_the_grab() {
    for lock_fails in [true, false] {
        let fake = Fake::new();
        let backend = opened(&fake);
        fake.with(|state| if lock_fails { state.fail_lock = Some(0) } else { state.fail_fake = Some(1) });
        let strokes = [stroke(false)];
        assert!(backend.inject_correction(injection(&strokes, 1, None)).is_err());
        assert_eq!(expected_len(&backend), 0);
        let calls = fake.calls();
        assert_eq!(calls[calls.len() - 2..], [Call::Grab(false), Call::Flush]);
    }
}

#[test]
fn a_refused_key_is_named_by_its_keycode() {
    let fake = Fake::new();
    let backend = opened(&fake);
    fake.with(|state| state.fail_fake = Some(2));
    let space = key(SPACE, "space", " ", 0, 0);
    assert_eq!(backend.inject_correction(injection(&[], 1, Some(&space))).expect_err("refused").to_string(), format!("XTest отклонил keycode {SPACE}"));
}

#[test]
fn a_kept_tail_is_typed_back_in_the_source_group_where_the_layout_stays() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let space = key(SPACE, "space", " ", 1, 0);
    let mut word = stroke(false);
    word.group = 1;
    let strokes = [word.clone(), space.clone(), word.clone()];
    let late = [stroke(false)];
    let outcome = backend.inject_correction(Injection { source_group: Some(1), late: &late, kept_tail: 1, ..injection(&strokes, 0, Some(&space)) });
    assert_eq!(outcome, Ok(0));
    let mut want = vec![Call::Lock(0)];
    for _ in 0..=(3 + 1) {
        want.extend(tap(BACKSPACE));
    }
    want.extend(tap(A));
    want.extend(tap(SPACE));
    want.push(Call::Lock(1));
    want.extend(tap(A));
    want.extend(tap(SPACE));
    want.extend(tap(A));
    assert_eq!(typing(&fake), want, "converted keys in the target group; the kept word, the boundary and the late key in the source");
    assert_eq!(expected_len(&backend), (5 + 2 + 1 + 1) * 2);
    for refused in [
        Injection { kept_tail: strokes.len(), source_group: Some(1), ..injection(&strokes, 0, Some(&space)) },
        Injection { kept_tail: 1, source_group: None, ..injection(&strokes, 0, Some(&space)) },
    ] {
        let error = backend.inject_correction(refused).expect_err("refused");
        assert!(error.to_string().contains("сохраняемого слова"));
    }
}

#[test]
fn a_kept_tail_whose_group_or_key_is_refused_fails_and_clears_the_expected_keys() {
    let space = key(SPACE, "space", " ", 1, 0);
    let mut word = stroke(false);
    word.group = 1;
    let strokes = [word.clone(), space.clone(), word];
    for lock_fails in [true, false] {
        let fake = Fake::new();
        let backend = opened(&fake);
        if lock_fails {
            fake.with(|state| state.fail_lock = Some(1));
        } else {
            // The five deletes and the two converted keys go through; the kept one fails.
            fake.with(|state| state.fail_fake = Some((5 + 2) * 2));
        }
        let outcome = backend.inject_correction(Injection { source_group: Some(1), kept_tail: 1, ..injection(&strokes, 0, Some(&space)) });
        assert!(outcome.is_err());
        assert_eq!(expected_len(&backend), 0);
    }
}

#[test]
fn a_boundary_of_two_layouts_is_refused_before_any_key_is_sent() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let first = comma(0, 0);
    let second = comma(1, 0);
    let trailing = [first];
    let error = backend.inject_correction(Injection { trailing: &trailing, ..injection(&[], 1, Some(&second)) }).expect_err("refused");
    assert!(error.to_string().contains("раскладка пунктуации"));
    assert!(fake.calls().is_empty());
}

#[test]
fn an_erased_count_replaces_the_number_of_strokes_in_the_deletes() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let strokes = [stroke(false)];
    backend.inject_correction(Injection { erased: Some(3), ..injection(&strokes, 1, None) }).expect("injects");
    let deletes = typing(&fake).iter().filter(|call| **call == Call::Fake(true, BACKSPACE)).count();
    assert_eq!(deletes, 3);
}

#[test]
fn the_preserved_boundary_errors_name_the_group_that_failed() {
    let boundary = comma(0, 0);
    let strokes = [stroke(false)];
    for (failing_lock, message) in [(1usize, "Не удалось временно включить XKB-группу 0"), (2, "Не удалось восстановить XKB-группу 1")] {
        let fake = Fake::new();
        let backend = opened(&fake);
        fake.with(|state| state.fail_lock = Some(failing_lock));
        let error = backend.inject_correction(Injection { source_group: Some(0), ..injection(&strokes, 1, Some(&boundary)) }).expect_err("refused");
        assert_eq!(error.to_string(), message);
        assert_eq!(expected_len(&backend), 0);
    }
}

// --------------------------------------------------------------------------------------------- windows and anchor

#[test]
fn the_focused_window_is_own_by_the_pid_of_it_or_of_a_parent_and_the_verdict_is_cached() {
    let fake = Fake::new();
    let backend = opened(&fake);
    assert!(backend.focused_window().is_none(), "no focus");
    fake.with(|state| state.focus = Some(1));
    assert!(backend.focused_window().is_none(), "PointerRoot is nobody");
    fake.with(|state| {
        state.focus = Some(300);
        state.parents.insert(300, 200);
        state.parents.insert(200, 100);
        state.pids.insert(100, std::process::id());
    });
    let focus = backend.focused_window().expect("a window");
    assert_eq!((focus.window, focus.own, focus.isolated_layout), (100, true, false), "the window is the one that names its program");
    let queries = fake.with(|state| state.pid_queries);
    assert!(backend.focused_window().expect("again").own);
    assert_eq!(fake.with(|state| state.pid_queries), queries, "the verdict is cached");
    fake.with(|state| {
        state.focus = Some(400);
        state.pids.insert(400, std::process::id() + 1);
    });
    assert!(!backend.focused_window().expect("foreign").own);
    assert_eq!(backend.window_process_id(300), std::process::id());
    assert_eq!(backend.window_process_id(-5), 0);
}

#[test]
fn the_focus_moving_between_a_window_and_its_child_stays_in_the_one_window() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let window = |focus: u32| {
        fake.with(|state| state.focus = Some(focus));
        backend.focused_window().expect("a window").window
    };
    fake.with(|state| {
        // GTK 4: the top-level window carries the process and the class, the child that takes the focus carries nothing.
        state.pids.insert(500, std::process::id() + 1);
        state.classes.insert(500, (String::new(), String::new()));
        state.parents.insert(501, 500);
        state.parents.insert(500, 1);
        // A program that names itself by its class alone.
        state.classes.insert(610, ("xterm".to_owned(), "XTerm".to_owned()));
        state.parents.insert(611, 610);
        // Nothing up the tree names a program, the tree loops, or it is deeper than the walk goes.
        state.parents.insert(700, 701);
        state.parents.insert(710, 0);
        state.parents.insert(800, 800);
        for deep in 900..940u32 {
            state.parents.insert(deep, deep + 1);
        }
        state.pids.insert(939, 7);
    });
    assert_eq!((window(501), window(500), window(501)), (500, 500, 500));
    assert_eq!((window(611), window(610)), (610, 610));
    assert_eq!((window(700), window(710), window(800), window(900)), (700, 710, 800, 900), "the focused window itself");
}

#[test]
fn the_ancestor_walk_is_bounded_and_stops_at_a_loop() {
    let fake = Fake::new();
    let backend = opened(&fake);
    fake.with(|state| {
        for window in 1..40u32 {
            state.parents.insert(window, window + 1);
        }
        state.pids.insert(30, 5);
    });
    assert_eq!(backend.window_process_id(1), 0, "more than sixteen levels up is not searched");
    assert_eq!(backend.window_process_id(20), 5);
    fake.with(|state| {
        state.parents.insert(50, 50);
    });
    assert_eq!(backend.window_process_id(50), 0);
}

#[test]
fn the_active_application_is_the_class_of_the_window_or_of_its_nearest_parent() {
    let fake = Fake::new();
    let backend = fake.backend();
    assert_eq!(backend.active_application(), "");
    backend.shared.open().expect("open");
    assert_eq!(backend.active_application(), "", "no focus");
    fake.with(|state| {
        state.focus = Some(30);
        state.parents.insert(30, 20);
        state.parents.insert(20, 10);
        state.classes.insert(10, ("navigator".to_owned(), "Firefox".to_owned()));
    });
    assert_eq!(backend.active_application(), "Firefox");
    fake.with(|state| state.classes.insert(10, ("navigator".to_owned(), String::new())));
    assert_eq!(backend.active_application(), "navigator", "the resource name when the class is empty");
    fake.with(|state| state.classes.clear());
    assert_eq!(backend.active_application(), "");
}

#[test]
fn the_anchor_is_the_pointer_and_the_focused_window() {
    let fake = Fake::new();
    let backend = opened(&fake);
    fake.with(|state| state.focus = Some(0));
    assert_eq!(backend.input_anchor(), Some(ScreenAnchor { x: 10, y: 20, window: None }));
    fake.with(|state| state.focus = Some(44));
    assert_eq!(backend.input_anchor(), Some(ScreenAnchor { x: 10, y: 20, window: Some(44) }));
    assert!(backend.restore_window(Some(44)) && !backend.restore_window(None));
    assert!(backend.position_window(44, 1, 2) && !backend.position_window(0, 1, 2));
}

// ---------------------------------------------------------------------------------------------------- selection

/// The backend a field reports to when it writes, for input that comes while it does.
type Writing = Arc<Mutex<Option<Arc<Shared>>>>;

struct Source {
    written: Option<bool>,
    writes: Arc<AtomicU64>,
    /// Input that comes past the hold while the field writes.
    input_while_writing: Writing,
}

impl SelectionSource for Source {
    fn read_selection(&mut self, _application: &str, _window: i64) -> Result<ReportedSelection, SelectionError> {
        Ok(ReportedSelection { selected: SelectedText { text: "ghbdtn".to_owned(), source: "atspi".to_owned() }, whole_field: true })
    }
    fn write_selection(&mut self, _selected: &SelectedText, _replacement: &str) -> Result<Option<bool>, SelectionError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        if let Some(shared) = lock(&self.input_while_writing).as_ref() {
            shared.user_input.fetch_add(1, Ordering::SeqCst);
        }
        Ok(self.written)
    }
}

fn selection_backend(fake: &Arc<Fake>, written: Option<bool>) -> X11Backend {
    counted_selection_backend(fake, written, Arc::new(AtomicU64::new(0)), Writing::default())
}

/// The same, counting what the field is asked to write.
fn counted_selection_backend(fake: &Arc<Fake>, written: Option<bool>, writes: Arc<AtomicU64>, input_while_writing: Writing) -> X11Backend {
    let api = fake.clone();
    let factory: SelectionFactory =
        Box::new(move |_| Box::new(Source { written, writes: writes.clone(), input_while_writing: input_while_writing.clone() }));
    let backend = X11Backend::new(Box::new(move || Ok(api.clone())), Some(factory));
    backend.shared.open().expect("open");
    backend
}

#[test]
fn a_selection_written_by_the_field_leaves_the_group_where_asked_and_types_nothing() {
    let fake = Fake::new();
    let backend = selection_backend(&fake, Some(true));
    let selected = backend.read_selection("app", 5).expect("selected");
    let reported = backend.read_reported_selection("app", 5).expect("reported");
    assert_eq!((&reported.selected, reported.whole_field), (&selected, true), "the field's own answer, as it is");
    assert_eq!(backend.replace_selection(&selected, "привет", Some(1)), Ok(true));
    assert_eq!(typing(&fake), vec![Call::Lock(1)]);
}

#[test]
fn a_selection_is_typed_by_runs_and_selected_again() {
    let fake = Fake::new();
    let backend = selection_backend(&fake, None);
    let selected = backend.read_selection("app", 5).expect("selected");
    // Group 0 types `a`, group 1 types `ф`: two runs, then the group is set and the text selected back with Shift+Left.
    assert_eq!(backend.replace_selection(&selected, "aф", Some(1)), Ok(true));
    let mut want = vec![Call::Lock(0)];
    want.extend(tap(A));
    want.push(Call::Lock(1));
    want.extend(tap(A));
    want.push(Call::Lock(1));
    want.push(Call::Fake(true, SHIFT_L));
    for _ in 0..2 {
        want.extend(tap(LEFT));
    }
    want.push(Call::Fake(false, SHIFT_L));
    assert_eq!(typing(&fake), want);
    assert_eq!(expected_len(&backend), 2 + 2 + 2 + 4 + 2 - 2, "the typed taps and the reselection are expected echoes");
}

#[test]
fn a_character_no_key_types_leaves_the_selection_alone() {
    let fake = Fake::new();
    let backend = selection_backend(&fake, None);
    let selected = backend.read_selection("app", 5).expect("selected");
    let refused = backend.replace_selection(&selected, "a—", None);
    assert!(matches!(refused, Err(SelectionError::Refused(_))), "{refused:?}");
    assert!(typing(&fake).is_empty());
}

#[test]
fn without_a_reader_the_selection_is_unsupported() {
    let fake = Fake::new();
    let backend = opened(&fake);
    assert!(matches!(backend.read_selection("app", 5), Err(SelectionError::Refused(_))));
}

// ---------------------------------------------------------------- a long walk

/// A small generator with a fixed start: the walk is the same on every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit.to::<u64>()).to::<usize>()
    }
    fn of<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
    fn one_in(&mut self, odds: usize) -> bool {
        self.below(odds) == 0
    }
}

const WALK_KEYS: [u8; 9] = [A, COMMA, SPACE, BACKSPACE, SHIFT_L, LEFT, RETURN, TAB, 200];

fn walk_stroke(dice: &mut Dice) -> KeyEvent {
    let code = *dice.of(&WALK_KEYS);
    key(code, dice.of(&["a", "comma", "space", "Return", "ISO_Left_Tab"]), dice.of(&["a", "A", ",", " ", ""]), *dice.of(&[0, 0, 1, 1, -1, 5]), *dice.of(&[0, 0, SHIFT, LOCK_MASK]))
}

#[test]
fn a_long_walk_through_the_backend_stops_nowhere() {
    for seed in 1..=300_u64 {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ seed.wrapping_mul(0xbf58_476d_1ce4_e5b9));
        let fake = Fake::new();
        let backend = opened(&fake);
        let api = backend.shared.api().expect("open");
        for _ in 0..60 {
            let code = *dice.of(&WALK_KEYS);
            match dice.below(24) {
                0..=7 => {
                    let state = *dice.of(&[0_u16, 0, 1, 2, 0x2000, 0x2001, 0x4000]);
                    backend.shared.handle_record_data(&*api, RecordChunk { category: 0, client_swapped: false, client: 0, data: payload(2, code, state, 1) });
                    backend.shared.handle_record_data(&*api, RecordChunk { category: 0, client_swapped: false, client: 0, data: payload(3, code, state, 2) });
                }
                8 => backend.shared.handle_record_data(&*api, RecordChunk { category: 0, client_swapped: false, client: 0, data: payload(*dice.of(&[4_u8, 5, 6, 33]), code, 0, 3) }),
                9 => backend.shared.handle_record_data(&*api, RecordChunk { category: 0, client_swapped: false, client: 0, data: vec![2, 3] }),
                10..=12 => {
                    let strokes: Vec<KeyEvent> = (0..dice.below(4)).map(|_| walk_stroke(&mut dice)).collect();
                    let trailing: Vec<KeyEvent> = (0..dice.below(2)).map(|_| walk_stroke(&mut dice)).collect();
                    let late: Vec<KeyEvent> = (0..dice.below(2)).map(|_| walk_stroke(&mut dice)).collect();
                    let boundary = dice.one_in(2).then(|| walk_stroke(&mut dice));
                    let _ = backend.inject_correction(Injection {
                        strokes: &strokes,
                        target_group: *dice.of(&[0, 1, -1, 7]),
                        boundary: boundary.as_ref(),
                        source_group: *dice.of(&[None, None, Some(0), Some(1), Some(-1), Some(9)]),
                        late: &late,
                        trailing: &trailing,
                        kept_tail: *dice.of(&[0, 0, 1, 9]),
                        erased: *dice.of(&[None, None, Some(1)]),
                        mode: "boundary",
                    });
                }
                13 => fake.with(|state| {
                    state.fail_lock = *dice.of(&[None, None, Some(0), Some(1)]);
                    state.fail_fake = *dice.of(&[None, None, Some(0), Some(1)]);
                    state.locks_seen = 0;
                    state.fakes_seen = 0;
                }),
                14 => fake.with(|state| state.focus = *dice.of(&[None, Some(0), Some(1), Some(5)])),
                15 => fake.with(|state| {
                    state.parents.insert(5, *dice.of(&[0, 5, 6]));
                    state.parents.insert(6, 0);
                    state.pids.insert(6, *dice.of(&[0, 42, std::process::id()]));
                    state.classes.insert(6, ("instance".to_owned(), "Class".to_owned()));
                }),
                16 => fake.with(|state| {
                    state.group = *dice.of(&[0, 1, 2]);
                    state.locked_mods = *dice.of(&[0, 2]);
                }),
                17 => {
                    let _ = backend.switch_group(*dice.of(&[0, 1, -1, 9]));
                }
                18 => {
                    let _ = backend.position_window(*dice.of(&[0, 5, 6]), 1, 2);
                    let _ = backend.window_process_id(*dice.of(&[0, 5, 6]));
                    let _ = (backend.process_for_window())(5);
                }
                19 => {
                    let _ = backend.character_for_keycode(code, *dice.of(&[0, 1, 5]), *dice.of(&[0, 1, 2]));
                }
                20 => backend.hold_input(),
                21 => {
                    let _ = backend.release_input();
                    let _ = backend.complete_action(dice.one_in(2));
                }
                _ => {
                    let _ = (backend.current_group(), backend.active_application(), backend.focused_window(), backend.probe(), backend.input_anchor());
                }
            }
        }
        backend.close_backend();
        assert!(backend.shared.api().is_none());
    }
}

#[test]
fn a_connection_is_opened_once_and_a_start_uses_it() {
    let fake = Fake::new();
    let backend = fake.backend();
    backend.open().expect("open");
    backend.open().expect("already open");
    assert!(backend.supports_selection());
    assert_eq!(backend.system_takes_both_shifts(), crate::system_keys::both_shifts_taken().is_some());
    fake.with(|state| state.block_record = true);
    *lock(&backend.shared.context) = 5;
    let starts = thread::scope(|scope| {
        let starting = scope.spawn(|| backend.start(Arc::new(|_| {})));
        thread::sleep(Duration::from_millis(50));
        backend.shared.capture_ready.set();
        backend.shared.capture_start_finished.set();
        starting.join().unwrap()
    });
    assert!(starts.is_ok());
    backend.close();
}

#[test]
fn a_context_the_server_refuses_or_a_capture_it_never_confirms_stops_the_start() {
    let fake = Fake::new();
    fake.with(|state| state.no_context = true);
    let backend = fake.backend();
    assert_eq!(backend.start(Arc::new(|_| {})).expect_err("no context").to_string(), "Не удалось создать контекст XRecord");
    let fake = Fake::new();
    fake.with(|state| state.block_record = true);
    let backend = fake.backend();
    assert!(backend.start(Arc::new(|_| {})).expect_err("no answer").to_string().contains("не подтвердил"));
    assert!(backend.shared.api().is_none());
    assert!(fake.backend().shared.spawn_failed(&io::Error::other("no threads")).to_string().contains("no threads"));
}

#[test]
fn keys_of_rare_keysyms_read_as_what_they_type() {
    let fake = Fake::new();
    let backend = opened(&fake);
    assert_eq!(backend.character_for_keycode(EMOJI, 0, 0), "😀");
    assert_eq!(backend.character_for_keycode(SURROGATE, 0, 0), "");
    assert_eq!(backend.character_for_keycode(LINE_FEED, 0, 0), "\u{a}");
    assert_eq!(backend.character_for_keycode(BACKSPACE, 0, 0), "");
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    fake.with(|state| {
        state.chunks = vec![chunk(4, Vec::new()), chunk(0, payload(2, BACK_TAB, 0, 1))];
    });
    backend.start(Arc::new(move |event| lock(&sink).push(event))).expect("started");
    let deadline = Instant::now() + Duration::from_secs(5);
    while lock(&events).is_empty() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(1));
    }
    backend.stop();
    assert_eq!(lock(&events).first().map(|event: &KeyEvent| event.character.clone()), Some("\t".to_owned()));
}

#[test]
fn the_list_of_focused_windows_is_kept_short() {
    let fake = Fake::new();
    let backend = opened(&fake);
    for window in 0..u32::try_from(MAX_TRACKED_FOCUS_WINDOWS).unwrap() + 2 {
        fake.with(|state| state.focus = Some(window + 1000));
        let _ = backend.focused_window();
    }
    assert!(lock(&backend.shared.focus_windows).len() <= MAX_TRACKED_FOCUS_WINDOWS);
}

#[test]
fn a_stop_waits_for_the_capture_only_so_long_and_never_for_itself() {
    let fake = Fake::new();
    // Marked running with no context, and with a context and no connection.
    let backend = fake.backend();
    backend.shared.running.store(true, Ordering::SeqCst);
    backend.stop();
    *lock(&backend.shared.context) = 5;
    backend.stop();
    backend.shared.running.store(false, Ordering::SeqCst);
    // A capture that does not end in time is left behind.
    let slow = thread::spawn(|| thread::sleep(Duration::from_secs(3)));
    *lock(&backend.shared.thread) = Some((slow, Arc::new(Event::default())));
    let began = Instant::now();
    backend.stop();
    assert!(began.elapsed() < Duration::from_secs(3));
    // A stop from the capture's own thread.
    let backend = Arc::new(fake.backend());
    let go = Arc::new(Event::default());
    let (worker, signal) = (backend.clone(), go.clone());
    let handle = thread::spawn(move || {
        assert!(signal.wait(Duration::from_secs(5)));
        worker.stop();
    });
    *lock(&backend.shared.thread) = Some((handle, Arc::new(Event::default())));
    go.set();
    let deadline = Instant::now() + Duration::from_secs(5);
    while lock(&backend.shared.thread).is_some() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(1));
    }
    assert!(lock(&backend.shared.thread).is_none());
}

#[test]
fn a_correction_needs_the_state_of_the_keyboard_and_a_shift_key() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let strokes = [stroke(false)];
    fake.with(|state| state.no_keyboard_state = true);
    assert!(backend.inject_correction(injection(&strokes, 1, None)).expect_err("no state").to_string().contains("Caps Lock"));
    fake.with(|state| {
        state.no_keyboard_state = false;
        state.missing_keysyms = vec![SHIFT_L_KEYSYM];
    });
    assert!(backend.inject_correction(injection(&strokes, 1, None)).expect_err("no shift").to_string().contains("BackSpace/Shift"));
}

#[test]
fn a_selection_is_read_and_written_as_far_as_the_server_lets_it() {
    let selected = SelectedText { text: "ghbdtn".to_owned(), source: "atspi".to_owned() };
    // Nothing open yet.
    let fake = Fake::new();
    let backend = fake.backend();
    assert!(backend.replace_selection(&selected, "a", None).is_err());
    let backend = selection_backend(&fake, None);
    // Read twice: one source.
    assert!(backend.read_selection("app", 5).is_ok());
    assert!(backend.read_selection("app", 5).is_ok());
    // A field that writes it itself and no layout asked for.
    let written = selection_backend(&fake, Some(false));
    assert!(written.read_selection("app", 5).is_ok());
    assert_eq!(written.replace_selection(&selected, "привет", None), Ok(false));
    // A field nobody read yet takes the keys.
    let unread = opened(&fake);
    assert_eq!(unread.replace_selection(&selected, "a", None), Ok(true));
    // What the keys need.
    fake.with(|state| state.no_keyboard_state = true);
    assert!(backend.replace_selection(&selected, "a", None).is_err());
    fake.with(|state| {
        state.no_keyboard_state = false;
        state.missing_keysyms = vec![SHIFT_L_KEYSYM];
    });
    assert!(backend.replace_selection(&selected, "a", None).is_err());
    fake.with(|state| state.missing_keysyms = vec![LEFT_KEYSYM]);
    assert!(backend.replace_selection(&selected, "a", None).is_err());
    fake.with(|state| state.missing_keysyms.clear());
    // A capital with Shift, a capital and a sign under Caps Lock, a character the caret cannot be counted over.
    assert_eq!(backend.replace_selection(&selected, "A", None), Ok(true));
    assert!(fake.calls().contains(&Call::Fake(true, SHIFT_L)));
    fake.with(|state| state.locked_mods = u8::try_from(LOCK_MASK).unwrap());
    assert_eq!(backend.replace_selection(&selected, "A,", None), Ok(true));
    fake.with(|state| state.locked_mods = 0);
    assert_eq!(backend.replace_selection(&selected, "😀", None), Ok(false));
    // A key the server refuses is forgotten with what was expected.
    fake.with(|state| {
        state.fakes_seen = 0;
        state.fail_fake = Some(0);
    });
    assert!(backend.replace_selection(&selected, "a", None).is_err());
    assert_eq!(expected_len(&backend), 0);
}

// ------------------------------------------------------------------------------------------------- text expansion

fn space() -> KeyEvent {
    key(SPACE, "space", " ", 0, 0)
}

fn expansion<'a>(erase: usize, text: &'a str, boundary: Option<&'a KeyEvent>, late: &'a [KeyEvent], paste: bool) -> TextExpansion<'a> {
    TextExpansion { erase, typed: "", text, boundary, late, paste }
}

fn backspaces(count: usize) -> Vec<Call> {
    (0..count).flat_map(|_| tap(BACKSPACE)).collect()
}

fn ctrl_v() -> Vec<Call> {
    vec![Call::Fake(true, CONTROL_L), Call::Fake(true, V), Call::Fake(false, V), Call::Fake(false, CONTROL_L)]
}

/// `keys` between the grab and the flush that go around every batch.
fn grabbed(keys: &[&[Call]]) -> Vec<Call> {
    let mut calls = vec![Call::Grab(true)];
    calls.extend(keys.iter().flat_map(|keys| keys.iter().cloned()));
    calls.extend([Call::Sync, Call::Grab(false), Call::Flush]);
    calls
}

/// The backend over `fake`, its calls of opening forgotten.
fn ready(fake: &Arc<Fake>) -> X11Backend {
    let backend = opened(fake);
    fake.with(|state| state.calls.clear());
    backend
}

/// The backend over `fake`, with the clipboard of `server`, and what says the clipboard's connection was closed.
fn pasting(fake: &Arc<Fake>, server: Server) -> (X11Backend, Arc<Mutex<Server>>, mpsc::Receiver<()>) {
    let backend = ready(fake);
    let server = Arc::new(Mutex::new(server));
    let (connector, said) = clipboard_fake::connector(&server);
    backend.use_clipboard(connector);
    (backend, server, said)
}

/// What the user copied: text, as its owner lists it.
fn copied() -> Server {
    Server::new()
        .answer("TARGETS", Some(clipboard_fake::atoms(&["TARGETS", "UTF8_STRING"])))
        .answer("UTF8_STRING", Some(clipboard_fake::bytes("UTF8_STRING", b"copied")))
}

/// The calls the backend made over its own clipboard connection, past the atoms every connection asks for as it opens.
fn clipboard_calls(server: &Arc<Mutex<Server>>) -> Vec<String> {
    let mut calls = server.lock().unwrap().calls.clone();
    let opening = clipboard_fake::opening_calls();
    let rest = calls.split_off(opening.len());
    assert_eq!(calls, opening, "one connection, opened once");
    rest
}

/// The calls that put aside what `copied` holds and lend the clipboard the text.
const LENT: [&str; 10] =
    ["owner", "convert TARGETS", "wait", "read 4096", "convert UTF8_STRING", "wait", "read 1000", "stamp", "wait", "own 1000"];

#[test]
fn a_line_is_typed_in_its_layouts_and_the_window_keeps_its_group() {
    let fake = Fake::new();
    let backend = ready(&fake);
    let (boundary, late) = (space(), [stroke(false)]);
    // The abbreviation, the boundary and the key after it are erased; the boundary and that key come back after the text.
    assert_eq!(backend.inject_text_expansion(expansion(2, "a", Some(&boundary), &late, false)), Ok(0));
    assert_eq!(fake.calls(), grabbed(&[&backspaces(4), &tap(A), &tap(SPACE), &tap(A)]));
    assert_eq!(expected_len(&backend), 8 + 2 + 2, "the key typed after the abbreviation is the user's");
    backend.shared.forget_expected();
    // A run in the other layout, and the group back after it.
    fake.with(|state| state.calls.clear());
    assert_eq!(backend.inject_text_expansion(expansion(1, "aф", None, &[], false)), Ok(0));
    assert_eq!(fake.calls(), grabbed(&[&backspaces(1), &tap(A), &[Call::Lock(1)], &tap(A), &[Call::Lock(0)]]));
    // A text that ends in the window's own layout is not switched back to it once more.
    fake.with(|state| state.calls.clear());
    assert_eq!(backend.inject_text_expansion(expansion(1, "фa", None, &[], false)), Ok(0));
    assert_eq!(fake.calls(), grabbed(&[&backspaces(1), &[Call::Lock(1)], &tap(A), &[Call::Lock(0)], &tap(A)]));
    // Caps Lock turns a letter over, and Shift turns it back.
    fake.with(|state| {
        state.calls.clear();
        state.locked_mods = LOCK_MASK.low::<u8>();
    });
    assert_eq!(backend.inject_text_expansion(expansion(1, "Aa", None, &[], false)), Ok(0));
    assert_eq!(fake.calls(), grabbed(&[&backspaces(1), &tap(A), &shifted_tap(A)]));
}

#[test]
fn a_failure_midway_brings_back_the_group_and_the_keys_after_the_abbreviation() {
    let fake = Fake::new();
    let backend = ready(&fake);
    let (boundary, late) = (space(), [stroke(false)]);
    fake.with(|state| state.fail_lock = Some(0));
    assert_eq!(
        backend.inject_text_expansion(expansion(1, "aф", Some(&boundary), &late, false)),
        Err(failed("Не удалось включить XKB-группу 1"))
    );
    assert_eq!(fake.calls(), grabbed(&[&backspaces(3), &tap(A), &[Call::Lock(1), Call::Lock(0)], &tap(SPACE), &tap(A)]));
    assert_eq!(expected_len(&backend), 2, "only the boundary typed again is the backend's");
    // A failure before anything was erased types nothing again.
    fake.with(|state| {
        state.calls.clear();
        state.fakes_seen = 0;
        state.fail_fake = Some(0);
    });
    assert_eq!(backend.inject_text_expansion(expansion(1, "a", Some(&boundary), &late, false)), Err(failed("XTest отклонил keycode 22")));
    assert_eq!(fake.calls(), grabbed(&[&[Call::Fake(true, BACKSPACE)]]));
    assert_eq!(expected_len(&backend), 0);
    // A boundary the server refuses leaves nothing expected.
    fake.with(|state| {
        state.calls.clear();
        state.fakes_seen = 0;
        state.fail_fake = Some(6);
    });
    assert_eq!(backend.inject_text_expansion(expansion(1, "a", Some(&boundary), &[], false)), Err(failed("XTest отклонил keycode 65")));
    assert_eq!(fake.calls(), grabbed(&[&backspaces(2), &tap(A), &[Call::Fake(true, SPACE)]]));
    assert_eq!(expected_len(&backend), 0);
}

#[test]
fn an_expansion_that_cannot_go_in_is_refused_before_anything_is_erased() {
    let refused_with = |message: &str| Err(refused(message));
    let unstarted = Fake::new();
    assert_eq!(unstarted.backend().inject_text_expansion(expansion(1, "a", None, &[], false)), refused_with("X11 backend не запущен"));
    let fake = Fake::new();
    let backend = ready(&fake);
    fake.with(|state| state.no_keyboard_state = true);
    assert_eq!(
        backend.inject_text_expansion(expansion(1, "a", None, &[], false)),
        refused_with("Не удалось прочитать состояние клавиатуры перед подстановкой")
    );
    fake.with(|state| state.no_keyboard_state = false);
    for missing in [BACKSPACE_KEYSYM, SHIFT_L_KEYSYM] {
        fake.with(|state| state.missing_keysyms = vec![missing]);
        assert_eq!(backend.inject_text_expansion(expansion(1, "a", None, &[], false)), refused_with("X-сервер не вернул keycode для BackSpace/Shift"));
    }
    assert!(fake.calls().is_empty());
}

#[test]
fn a_terminal_gets_a_typed_line_only() {
    let fake = Fake::new();
    let backend = ready(&fake);
    fake.with(|state| {
        state.focus = Some(300);
        state.classes.insert(300, ("xterm".to_owned(), "XTerm".to_owned()));
    });
    assert_eq!(
        backend.inject_text_expansion(expansion(1, "a\nb", None, &[], false)),
        Err(refused("В окне терминала текст из нескольких строк не вставляется: строки выполнились бы как команды"))
    );
    assert_eq!(
        backend.inject_text_expansion(expansion(1, "a", None, &[], true)),
        Err(refused("В окне терминала текст из буфера обмена не вставляется: Ctrl+V там не вставляет"))
    );
    assert_eq!(
        backend.inject_text_expansion(expansion(1, "€", None, &[], false)),
        Err(refused("В окне терминала этот текст не набрать: его символов нет в раскладках, а Ctrl+V там не вставляет"))
    );
    assert!(typing(&fake).is_empty());
    assert_eq!(backend.inject_text_expansion(expansion(1, "a", None, &[], false)), Ok(0));
    assert_eq!(typing(&fake), [backspaces(1), tap(A).to_vec()].concat());
}

#[test]
fn terminals_are_known_by_the_class_of_their_window() {
    for class in ["XTerm", "UXTerm", "Xfce4-terminal", "Gnome-terminal", "org.wezfurlong.wezterm", "Alacritty", "kitty", "st-256color", "foot"] {
        assert!(terminal_application(class), "{class}");
    }
    for class in ["firefox", "Code", "stats", "Gedit", ""] {
        assert!(!terminal_application(class), "{class}");
    }
}

#[test]
fn lines_are_pasted_and_the_clipboard_gets_back_what_it_held() {
    let fake = Fake::new();
    let server = Server {
        on_own: [vec![SelectionEvent::Requested(clipboard_fake::request("UTF8_STRING", 0))], vec![SelectionEvent::Requested(clipboard_fake::request("TARGETS", 0))]]
            .into(),
        ..copied()
    };
    let (backend, server, said) = pasting(&fake, server);
    let (boundary, late) = (space(), [stroke(false)]);
    assert_eq!(backend.inject_text_expansion(expansion(2, "a\nb", Some(&boundary), &late, false)), Ok(0));
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    // The key typed after the abbreviation goes once the window has asked for the text.
    // The server has the paste before that wait: a request lies in the connection's buffer until something sends it.
    assert_eq!(fake.calls(), grabbed(&[&backspaces(4), &ctrl_v(), &[Call::Sync], &tap(A)]));
    assert_eq!(expected_len(&backend), 8 + 4);
    let mut calls = LENT.map(str::to_owned).to_vec();
    calls.extend(["wait", "answer UTF8_STRING", "wait", "wait", "stamp", "wait", "own 1000", "wait forever", "answer TARGETS", "wait forever"].map(str::to_owned));
    assert_eq!(clipboard_calls(&server), calls);
    // The window got the text with the boundary at its end; then the clipboard held what the user copied.
    assert_eq!(
        server.lock().unwrap().answered,
        [
            (clipboard_fake::request("UTF8_STRING", 0), Some(clipboard_fake::bytes("UTF8_STRING", b"a\nb "))),
            (clipboard_fake::request("TARGETS", 0), Some(clipboard_fake::atoms(&["TARGETS", "TIMESTAMP", "UTF8_STRING"]))),
        ]
    );
}

#[test]
fn the_clipboard_text_and_characters_no_layout_has_are_pasted_too() {
    for (text, paste) in [("a", true), ("€", false)] {
        let fake = Fake::new();
        let (backend, server, said) = pasting(&fake, copied());
        assert_eq!(backend.inject_text_expansion(expansion(1, text, None, &[], paste)), Ok(0));
        said.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(fake.calls(), grabbed(&[&backspaces(1), &ctrl_v(), &[Call::Sync]]));
        assert!(clipboard_calls(&server).starts_with(&LENT.map(str::to_owned)));
    }
}

#[test]
fn a_copy_made_while_the_window_reads_the_text_is_left_alone() {
    let fake = Fake::new();
    let (backend, server, said) = pasting(&fake, Server { on_own: [vec![SelectionEvent::Cleared]].into(), ..copied() });
    let boundary = space();
    assert_eq!(backend.inject_text_expansion(expansion(2, "a\nb", Some(&boundary), &[], false)), Ok(0));
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(fake.calls(), grabbed(&[&backspaces(3), &ctrl_v(), &[Call::Sync]]));
    let mut calls = LENT.map(str::to_owned).to_vec();
    calls.push("wait".to_owned());
    assert_eq!(clipboard_calls(&server), calls, "nothing is given back over the copy");
}

/// The keys typed on while a text is pasted wait until the window has asked for it, and no longer: held until the clipboard
/// was given back, they came to the window half a second late.
#[test]
fn the_keyboards_go_once_the_window_has_asked_for_the_pasted_text() {
    let fake = Fake::new();
    let asked = vec![SelectionEvent::Requested(clipboard_fake::request("UTF8_STRING", 0))];
    let (backend, server, said) = pasting(&fake, Server { on_own: [asked].into(), ..copied() });
    let (by_then, alone) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
    let look = |at: &Arc<Mutex<Vec<String>>>| -> Box<dyn FnOnce() + Send> {
        let (clipboard, at) = (server.clone(), at.clone());
        Box::new(move || *lock(&at) = clipboard_calls(&clipboard))
    };
    let (going, server_goes) = (look(&by_then), look(&alone));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.user(true, A, false);
        state.user(false, A, false);
        state.as_ungrabbed = Some(going);
        state.as_server_goes = Some(server_goes);
    });
    assert_eq!(backend.inject_text_expansion(expansion(1, "a\nb", None, &[], false)), Ok(0));
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut calls = LENT.map(str::to_owned).to_vec();
    assert_eq!(*lock(&alone), calls, "the server is everyone's before the window asks it for the text");
    calls.extend(["wait", "answer UTF8_STRING", "wait"].map(str::to_owned));
    assert_eq!(*lock(&by_then), calls, "the window has the text, and the clipboard is not given back yet");
    calls.extend(["wait", "stamp", "wait", "own 1000", "wait forever"].map(str::to_owned));
    assert_eq!(clipboard_calls(&server), calls);
    let paste = [(true, CONTROL_L), (true, V), (false, V), (false, CONTROL_L)];
    assert_eq!(window(&fake), [vec![(true, BACKSPACE), (false, BACKSPACE)], paste.to_vec(), vec![(true, A), (false, A)]].concat());
    // The engine's release finds the hold over.
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(fake.calls().iter().filter(|call| **call == Call::LetKeyboardsGo).count(), 1);
}

#[test]
fn an_empty_clipboard_is_left_empty() {
    let fake = Fake::new();
    let (backend, server, said) = pasting(&fake, Server { owner: 0, ..Server::new() });
    assert_eq!(backend.inject_text_expansion(expansion(1, "a\nb", None, &[], false)), Ok(0));
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(clipboard_calls(&server), ["owner", "stamp", "wait", "own 1000", "wait", "wait"], "the connection closes, and the clipboard with it");
}

#[test]
fn a_clipboard_that_cannot_be_given_back_leaves_the_abbreviation_as_typed() {
    let incremental = PropertyValue { kind: clipboard_fake::atom("INCR"), format: 32, bytes: vec![0; 4], more: false };
    let mut silent = copied();
    silent.answers.clear();
    let cases = [
        (copied().answer("UTF8_STRING", Some(incremental)), "Буфер обмена не вернуть таким, как он есть, поэтому текст не вставлен"),
        (silent, "Буфер обмена не ответил вовремя, поэтому текст не вставлен"),
        (Server { refuse_ownership: true, ..copied() }, "Буфер обмена не удалось занять, поэтому текст не вставлен"),
    ];
    for (server, message) in cases {
        let fake = Fake::new();
        let (backend, _, _) = pasting(&fake, server);
        assert_eq!(backend.inject_text_expansion(expansion(1, "a\nb", None, &[], false)), Err(refused(message)));
        assert!(fake.calls().is_empty(), "{message}");
    }
    let fake = Fake::new();
    let backend = ready(&fake);
    assert_eq!(backend.inject_text_expansion(expansion(1, "a\nb", None, &[], false)), Err(refused("Буфер обмена здесь не читается")));
    backend.use_clipboard(Arc::new(|| Err("no display".to_owned())));
    assert_eq!(backend.inject_text_expansion(expansion(1, "a\nb", None, &[], false)), Err(refused("Буфер обмена недоступен: no display")));
    for missing in [CONTROL_L_KEYSYM, V_KEYSYM] {
        fake.with(|state| state.missing_keysyms = vec![missing]);
        assert_eq!(backend.inject_text_expansion(expansion(1, "a\nb", None, &[], false)), Err(refused("X-сервер не вернул keycode для Ctrl/V")));
    }
    assert!(fake.calls().is_empty());
}

#[test]
fn a_paste_that_fails_after_the_erase_types_the_keys_after_the_abbreviation_again() {
    let fake = Fake::new();
    let (backend, server, said) = pasting(&fake, copied());
    let (boundary, late) = (space(), [stroke(false)]);
    // The V of the shortcut is refused: Ctrl comes up, and the boundary and the key after it are typed again.
    fake.with(|state| state.fail_fake = Some(9));
    assert_eq!(backend.inject_text_expansion(expansion(2, "a\nb", Some(&boundary), &late, false)), Err(failed("XTest отклонил keycode 55")));
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(fake.calls(), grabbed(&[&backspaces(4), &ctrl_v(), &tap(SPACE), &tap(A)]));
    assert_eq!(expected_len(&backend), 2);
    let mut calls = LENT.map(str::to_owned).to_vec();
    calls.extend(["stamp", "wait", "own 1000", "wait forever"].map(str::to_owned));
    assert_eq!(clipboard_calls(&server), calls, "given back at once: nothing was pasted");
    // Nothing erased: nothing typed again.
    fake.with(|state| {
        state.calls.clear();
        state.fakes_seen = 0;
        state.fail_fake = Some(0);
    });
    assert_eq!(backend.inject_text_expansion(expansion(2, "a\nb", Some(&boundary), &late, false)), Err(failed("XTest отклонил keycode 22")));
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(fake.calls(), grabbed(&[&[Call::Fake(true, BACKSPACE)]]));
}

/// The user's press as the RECORD thread hears it: an X event of `kind`, its key or button, at `time` on the server's
/// clock.
fn heard(shared: &Shared, kind: u8, code: u8, time: u32) {
    let api = shared.api().expect("open");
    shared.handle_record_data(&*api, RecordChunk { category: XRECORD_FROM_SERVER, client_swapped: false, client: 0, data: payload(kind, code, 0, time) });
}

#[test]
fn a_key_typed_while_the_clipboard_is_put_aside_leaves_the_abbreviation_as_typed() {
    // The boundary is pressed at 1. A letter or a click after it is in the window already: the Backspaces would erase it
    // instead of the abbreviation. Shift for the next capital, the wheel, and a key the expansion knows change nothing there.
    let cases = [
        (X11_KEY_PRESS, A, 2, true),
        (X11_BUTTON_PRESS, 1, 2, true),
        (X11_KEY_PRESS, SHIFT_L, 2, false),
        (X11_BUTTON_PRESS, X11_WHEEL_BUTTONS[0], 2, false),
        (X11_KEY_PRESS, A, 1, false),
    ];
    for (kind, code, time, typed) in cases {
        let fake = Fake::new();
        let (backend, server, said) = pasting(&fake, copied());
        let shared = backend.shared.clone();
        server.lock().unwrap().meanwhile = Some(Box::new(move || heard(&shared, kind, code, time)));
        let boundary = space();
        let outcome = backend.inject_text_expansion(expansion(2, "a\nb", Some(&boundary), &[], false));
        said.recv_timeout(Duration::from_secs(5)).unwrap();
        let mut calls = LENT.map(str::to_owned).to_vec();
        if typed {
            assert_eq!(outcome, Err(overtaken(X11_KEYS_TYPED_MEANWHILE)), "{kind} {code}");
            assert!(fake.calls().is_empty(), "nothing erased");
            assert!(!fake.with(|state| state.server_taken));
            assert_eq!(expected_len(&backend), 0);
            calls.extend(["stamp", "wait", "own 1000", "wait forever"].map(str::to_owned));
            assert_eq!(clipboard_calls(&server), calls, "the clipboard given back at once");
        } else {
            assert_eq!(outcome, Ok(0), "{kind} {code}");
            assert_eq!(fake.calls(), grabbed(&[&backspaces(3), &ctrl_v(), &[Call::Sync]]));
        }
    }
    // A line typed key by key: a key heard before the expansion began and not given to it.
    let fake = Fake::new();
    let backend = ready(&fake);
    heard(&backend.shared, X11_KEY_PRESS, A, 7);
    let (boundary, late) = (space(), [KeyEvent { timestamp: 5, ..stroke(false) }]);
    assert_eq!(backend.inject_text_expansion(expansion(2, "a", Some(&boundary), &late, false)), Err(overtaken(X11_KEYS_TYPED_MEANWHILE)));
    assert!(fake.calls().is_empty());
    let late = [KeyEvent { timestamp: 7, ..stroke(false) }];
    assert_eq!(backend.inject_text_expansion(expansion(2, "a", Some(&boundary), &late, false)), Ok(0), "the last key it knows is the last heard");
    // The server's clock went round: a time just past zero is newer than one just before the end.
    heard(&backend.shared, X11_KEY_PRESS, A, 3);
    let late = [KeyEvent { timestamp: i64::from(u32::MAX), ..stroke(false) }];
    assert_eq!(backend.inject_text_expansion(expansion(2, "a", Some(&boundary), &late, false)), Err(overtaken(X11_KEYS_TYPED_MEANWHILE)));
}

#[test]
fn an_expansion_in_a_hold_lets_a_shift_left_down_go_first_and_erases_nothing_once_input_came_past_the_hold() {
    // The user held Shift past a hold and let it go once the hold no longer looked after it: the XTEST device still has it
    // down, and the Shift of the capital, a second press of it there, would go nowhere.
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    *lock(&backend.shared.hold_settle_watch) = Duration::ZERO;
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.user(true, SHIFT_L, false));
    assert_eq!(backend.shared.release_hold(), Ok(1));
    fake.with(|state| state.user(false, SHIFT_L, false));
    assert_eq!(lock(&backend.shared.hold).xtest_down, vec![SHIFT_L]);
    window(&fake);
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(backend.inject_text_expansion(expansion(1, "A", None, &[], false)), Ok(0));
    assert_eq!(backend.release_input(), Ok(0));
    assert!(lock(&backend.shared.hold).xtest_down.is_empty());
    let capital = [(true, SHIFT_L), (true, A), (false, A), (false, SHIFT_L)];
    assert_eq!(window(&fake)[2..], capital, "Backspace, then the capital with its Shift");
    // Input that came past the hold (a key another program typed through XTest, a click) stands in the window: nothing is
    // erased, the typed line as the pasted one, and the clipboard gets back what it held.
    let typed = [(false, "a"), (true, "a\nb")];
    for (paste, text) in typed {
        let fake = Fake::new();
        let (backend, server, said) = pasting(&fake, copied());
        backend.pace_for_input_method(|variable: &str| (variable == "GTK_IM_MODULE").then(|| "ibus".to_owned()));
        assert_eq!(backend.try_hold_input(), Ok(()));
        backend.shared.user_input.fetch_add(1, Ordering::SeqCst);
        fake.with(|state| state.calls.clear());
        let refusal = backend.inject_text_expansion(expansion(1, text, None, &[], paste)).expect_err("input came past the hold");
        assert_eq!(refusal, overtaken("Подстановка отменена, текст не тронут: пришёл ввод, который нельзя придержать"));
        assert!(!fake.calls().iter().any(|call| matches!(call, Call::Fake(..))), "nothing erased: {:?}", fake.calls());
        assert_eq!(backend.release_input(), Ok(0));
        if paste {
            said.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(clipboard_calls(&server).ends_with(&["stamp", "wait", "own 1000", "wait forever"].map(str::to_owned)), "given back");
        }
    }
    // Keyboards the watchdog let go leave the abbreviation for good: that is a refusal, and nothing to ask again.
    let fake = Fake::new();
    let backend = ready(&fake);
    backend.pace_for_input_method(|variable: &str| (variable == "GTK_IM_MODULE").then(|| "ibus".to_owned()));
    assert_eq!(backend.try_hold_input(), Ok(()));
    lock(&backend.shared.hold).broken = true;
    let refusal = backend.inject_text_expansion(expansion(1, "a", None, &[], false)).expect_err("the watchdog was there first");
    assert_eq!(refusal, refused("Подстановка отменена, текст не тронут: клавиатуры отпущены сторожем"));
}

#[test]
fn a_clipboard_that_stops_answering_after_the_paste_is_only_logged() {
    let fake = Fake::new();
    let server = Server {
        on_own: [vec![SelectionEvent::Requested(clipboard_fake::request("UTF8_STRING", 0))]].into(),
        tick: 5,
        failing: vec!["answer UTF8_STRING".to_owned(), "own 1005".to_owned()],
        ..copied()
    };
    let (backend, server, said) = pasting(&fake, server);
    let late = [stroke(false)];
    assert_eq!(backend.inject_text_expansion(expansion(1, "a\nb", None, &late, false)), Ok(0));
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(fake.calls(), grabbed(&[&backspaces(2), &ctrl_v(), &[Call::Sync], &tap(A)]));
    assert!(clipboard_calls(&server).ends_with(&["answer UTF8_STRING", "wait", "stamp", "wait", "own 1005"].map(str::to_owned)));
}

#[test]
fn the_clipboard_text_is_read_through_its_own_connection() {
    let fake = Fake::new();
    let backend = ready(&fake);
    assert_eq!(backend.read_clipboard_text(100), Err(refused("Буфер обмена здесь не читается")));
    let (backend, _, said) = pasting(&fake, copied());
    assert_eq!(backend.read_clipboard_text(100), Ok("copied".to_owned()));
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    let (backend, _, _) = pasting(&fake, Server::new());
    assert_eq!(backend.read_clipboard_text(100), Err(refused("Буфер обмена не ответил вовремя")));
}

// ------------------------------------------------------------------------------------------------- input methods

#[test]
fn a_session_names_its_input_method_by_a_toolkit_module_or_by_xmodifiers() {
    let session = |pairs: &'static [(&'static str, &'static str)]| {
        move |variable: &str| pairs.iter().find(|(name, _)| *name == variable).map(|(_, value)| (*value).to_owned())
    };
    assert!(input_method_takes_keys(session(&[("GTK_IM_MODULE", "ibus")])));
    assert!(input_method_takes_keys(session(&[("QT_IM_MODULE", " Fcitx5 ")])));
    assert!(input_method_takes_keys(session(&[("XMODIFIERS", "@im=ibus")])));
    assert!(!input_method_takes_keys(session(&[])));
    assert!(!input_method_takes_keys(session(&[("GTK_IM_MODULE", "xim"), ("XMODIFIERS", "@im=none")])));
    assert!(!input_method_takes_keys(session(&[("XMODIFIERS", "@im=")])));
    assert!(!input_method_takes_keys(session(&[("XMODIFIERS", "ibus")])));
}

#[test]
fn with_an_input_method_each_key_waits_for_the_one_before() {
    let fake = Fake::new();
    let backend = opened(&fake);
    backend.pace_for_input_method(|variable: &str| (variable == "GTK_IM_MODULE").then(|| "ibus".to_owned()));
    let strokes = [stroke(true)];
    let started = Instant::now();
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    let calls = fake.calls();
    let keys = calls.iter().filter(|call| matches!(call, Call::Fake(..))).count();
    assert!(keys >= 2, "a correction sends more than one key: {calls:?}");
    // Every key after the first is sent once the one before is with the server.
    let first = calls.iter().position(|call| matches!(call, Call::Fake(..))).expect("a key");
    let paced = calls[first + 1..].windows(2).filter(|pair| matches!(pair, [Call::Sync, Call::Fake(..)])).count();
    assert_eq!(paced, keys - 1, "{calls:?}");
    let least = Duration::from_millis(INPUT_METHOD_KEY_GAP_MS) * u32::try_from(keys - 1).expect("few keys");
    assert!(started.elapsed() >= least, "the keys were not spaced out");
    // Without one, the keys go together.
    let fake = Fake::new();
    let backend = opened(&fake);
    backend.pace_for_input_method(|_: &str| None);
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    let calls = fake.calls();
    let first = calls.iter().position(|call| matches!(call, Call::Fake(..))).expect("a key");
    let last = calls.iter().rposition(|call| matches!(call, Call::Fake(..))).expect("a key");
    assert!(calls[first..=last].iter().all(|call| matches!(call, Call::Fake(..))), "{calls:?}");
}

#[test]
fn with_an_input_method_a_letter_waits_for_the_space_before_it() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let types = |keycode: u8| backend.shared.types_a_letter(&*fake, keycode);
    // A comma of the English layout is a letter of the Russian one; a full stop and a slash are signs in both.
    assert_eq!([A, COMMA].map(types), [Some(true); 2]);
    assert_eq!([SPACE, BACKSPACE, SLASH].map(types), [Some(false); 3]);
    assert_eq!(types(SHIFT_L), None);
    let settle = Duration::from_millis(INPUT_METHOD_LETTER_SETTLE_MS);
    let send = |keys: &[(bool, u8)]| {
        let started = Instant::now();
        backend.shared.fake(&*fake, keys).expect("the keys go out");
        started.elapsed()
    };
    // Without an input method no key is looked at, and none waits.
    send(&[(true, SPACE), (false, SPACE), (true, A), (false, A)]);
    assert_eq!(*lock(&backend.shared.last_without_letter), None);
    backend.pace_for_input_method(|variable: &str| (variable == "GTK_IM_MODULE").then(|| "ibus".to_owned()));
    // A Shift pressed between the two changes nothing, and letters behind a letter wait for the key before alone.
    for keys in [&[(true, SPACE), (false, SPACE), (true, A)][..], &[(true, BACKSPACE), (false, BACKSPACE), (true, SHIFT_L), (true, A)]] {
        assert!(send(keys) >= settle, "the letter did not wait: {keys:?}");
    }
    let space = *lock(&backend.shared.last_without_letter);
    send(&[(false, A), (true, A), (false, A)]);
    assert_eq!(*lock(&backend.shared.last_without_letter), space);
}

// ------------------------------------------------------------------------------------------------------------ hold

/// `watched` in a session whose input method paces the keys of a correction.
fn held(fake: &Arc<Fake>) -> (X11Backend, Arc<Mutex<Vec<(bool, u32, bool)>>>) {
    let (backend, seen) = watched(fake);
    backend.pace_for_input_method(|variable: &str| (variable == "GTK_IM_MODULE").then(|| "ibus".to_owned()));
    (backend, seen)
}

/// A backend whose RECORD stream runs; the listener notes each key as (pressed, keycode, synthetic).
fn watched(fake: &Arc<Fake>) -> (X11Backend, Arc<Mutex<Vec<(bool, u32, bool)>>>) {
    fake.with(|state| {
        state.block_record = true;
        state.chunks = vec![chunk(XRECORD_START_OF_DATA, vec![])];
    });
    let backend = fake.backend();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    backend.start(Arc::new(move |event| lock(&sink).push((event.pressed, event.keycode, event.synthetic)))).expect("starts");
    (backend, seen)
}

/// A reply of the RECORD stream that comes while the backend runs.
fn arrive(fake: &Fake, data: Vec<u8>, seen: &Mutex<Vec<(bool, u32, bool)>>) {
    let before = lock(seen).len();
    fake.with(|state| state.chunks.push(chunk(XRECORD_FROM_SERVER, data)));
    fake.wake.notify_all();
    let deadline = Instant::now() + Duration::from_secs(2);
    while lock(seen).len() == before && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(2));
    }
}

fn press(keycode: u8, repeat: bool) -> HeldKey {
    HeldKey { pressed: true, keycode, repeat, time: 1 }
}

fn release(keycode: u8) -> HeldKey {
    HeldKey { pressed: false, keycode, repeat: false, time: 1 }
}

/// The calls of the hold: the keyboards taken and let go, the markers, and the keys typed.
fn holding(fake: &Fake) -> Vec<Call> {
    fake.calls().into_iter().filter(|call| matches!(call, Call::TakeKeyboards | Call::LetKeyboardsGo | Call::Marker(_) | Call::Fake(..))).collect()
}

/// Waits for what the threads of the backend do, two seconds at most.
fn until(done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !done() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
}

/// What the window got from the core keyboard since the last look.
fn window(fake: &Fake) -> Vec<(bool, u8)> {
    fake.with(|state| std::mem::take(&mut state.window))
}

/// A correction typed at once takes a few milliseconds, and a key pressed within them went for a letter of the word: the
/// keyboards are held there too, not only where an input method or the desktop makes it long.
#[test]
fn every_correction_holds_the_keyboards_and_nothing_is_held_before_the_backend_is_open() {
    let fake = Fake::new();
    let (backend, _seen) = watched(&fake);
    fake.with(|state| state.held = [vec![press(COMMA, false), release(COMMA)]].into());
    assert_eq!(backend.try_hold_input(), Ok(()));
    let strokes = [stroke(false)];
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    assert_eq!(backend.release_input(), Ok(0), "no key is counted: each comes back as one of its own");
    let calls = holding(&fake);
    assert_eq!(calls[..2], [Call::TakeKeyboards, Call::Marker(1)], "{calls:?}");
    assert!(calls.ends_with(&[Call::Fake(true, COMMA), Call::Fake(false, COMMA), Call::LetKeyboardsGo, Call::Marker(3)]), "{calls:?}");
    // Not before the backend is open.
    let closed = fake.backend();
    closed.pace_for_input_method(|variable: &str| (variable == "XMODIFIERS").then(|| "@im=ibus".to_owned()));
    assert_eq!(closed.try_hold_input(), Ok(()));
    assert_eq!(closed.release_input(), Ok(0));
}

#[test]
fn keys_typed_in_the_hold_come_out_after_the_correction_in_order_and_a_repeat_as_the_server_repeats() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    // The Shift went down on the keyboard before the hold: the core keyboard has it.
    fake.with(|state| state.user(true, SHIFT_L, false));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.user(false, SHIFT_L, false);
        state.user(true, A, false);
        state.user(true, A, true);
        state.user(true, A, true);
        state.user(false, A, false);
    });
    assert!(window(&fake).iter().all(|event| *event == (true, SHIFT_L)), "nothing reaches the window in the hold");
    let strokes = [stroke(false)];
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    // A repeat goes as a release and a press, as the server delivers one; two presses in a row would give one.
    assert_eq!(backend.shared.release_hold(), Ok(7));
    let mut want = vec![(true, BACKSPACE), (false, BACKSPACE), (true, A), (false, A), (false, SHIFT_L)];
    want.extend([(true, A), (false, A), (true, A), (false, A), (true, A), (false, A)]);
    assert_eq!(window(&fake), want);
    let calls = holding(&fake);
    let gone = calls.iter().position(|call| *call == Call::LetKeyboardsGo).expect("let go");
    assert_eq!(calls[gone - 1], Call::Fake(false, A), "the keyboards go once their keys are typed: {calls:?}");
    assert_eq!(calls.last(), Some(&Call::Marker(3)));
    fake.with(|state| assert!(state.xtest.is_empty() && state.down.as_ref().is_some_and(Vec::is_empty)));
    assert_eq!(backend.release_input(), Ok(0), "the hold is over");
    backend.close();

    // A desktop that switches the layout holds the keys without an input method.
    let fake = Fake::new();
    let (backend, _desktop) = with_desktop(&fake, true, true);
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(fake.calls().first(), Some(&Call::TakeKeyboards));
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(holding(&fake), vec![Call::TakeKeyboards, Call::LetKeyboardsGo], "no RECORD stream runs: no marker");
}

#[test]
fn a_key_held_since_before_the_hold_repeats_through_it_and_is_let_go_where_the_keyboard_lets_it_go() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    fake.with(|state| state.user(true, COMMA, false));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.user(true, COMMA, true);
        state.user(true, COMMA, true);
    });
    window(&fake);
    // Still held when the keyboards go: each repeat is typed, and the key stays down on the XTEST device as on the keyboard.
    assert_eq!(backend.shared.release_hold(), Ok(4));
    assert_eq!(window(&fake), vec![(false, COMMA), (true, COMMA), (false, COMMA), (true, COMMA)]);
    assert_eq!(lock(&backend.shared.hold).xtest_down, vec![COMMA]);
    fake.with(|state| state.user(false, COMMA, false));
    until(|| lock(&backend.shared.hold).xtest_down.is_empty());
    assert_eq!(window(&fake), vec![(false, COMMA)]);
}

#[test]
fn a_key_let_go_right_after_the_keyboards_go_is_not_left_down() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    // Pressed in the hold and let go as soon as the keyboards go: its press is typed before.
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.user(true, A, false);
        state.after_ungrab = vec![(false, A)];
    });
    assert_eq!(backend.shared.release_hold(), Ok(1));
    assert_eq!(window(&fake), vec![(true, A), (false, A)]);
    fake.with(|state| assert!(state.xtest.is_empty() && state.down.as_ref().is_some_and(Vec::is_empty), "{:?}", state.down));
    // Pressed between the last round and the release, let go right after it: the server dropped that release, and the
    // replayed press is let go as the keyboard has it.
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.physical = Some(vec![A]);
        state.held = VecDeque::from([Vec::new(), vec![press(A, false)]]);
        state.after_ungrab = vec![(false, A)];
    });
    assert_eq!(backend.shared.release_hold(), Ok(2));
    assert_eq!(window(&fake), vec![(true, A), (false, A)]);
    fake.with(|state| assert!(state.xtest.is_empty() && state.down.as_ref().is_some_and(Vec::is_empty)));
}

/// The keys are typed over one connection and the keyboards let go over another: the first has to reach the server before
/// the second does, or the next key of the user came to the window ahead of the ones typed before it.
#[test]
fn a_key_typed_as_the_keyboards_go_comes_after_the_held_ones() {
    let fake = Fake::new();
    let (backend, _seen) = watched(&fake);
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.user(true, A, false);
        state.user(false, A, false);
        state.after_ungrab = vec![(true, COMMA), (false, COMMA)];
    });
    assert_eq!(backend.shared.release_hold(), Ok(2));
    assert_eq!(window(&fake), vec![(true, A), (false, A), (true, COMMA), (false, COMMA)]);
}

/// A key held on through a correction is let go on the XTEST device once the keyboard has it up, and at once: with nothing
/// else to send, the release lay in the buffer and the key stayed down until the next correction.
#[test]
fn a_key_let_go_after_the_hold_does_not_stay_down() {
    let fake = Fake::new();
    let (backend, _seen) = watched(&fake);
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.user(true, A, false));
    assert_eq!(backend.shared.release_hold(), Ok(1));
    assert_eq!(lock(&backend.shared.hold).xtest_down, vec![A]);
    fake.with(|state| state.user(false, A, false));
    until(|| lock(&backend.shared.hold).xtest_down.is_empty());
    until(|| fake.with(|state| state.xtest.is_empty()));
    fake.with(|state| assert!(state.xtest.is_empty() && state.unsent.is_empty(), "{:?} {:?}", state.xtest, state.unsent));
}

/// A desktop that keeps the layout takes half a second for a switch, and the server repeats a key down on the XTEST device that
/// long: a key typed again after one correction and let go within the next one is let go there at once, not after the switch.
#[test]
fn a_key_let_go_while_the_desktop_switches_the_layout_does_not_repeat() {
    let fake = Fake::new();
    let (backend, _seen) = watched(&fake);
    let desktop = keeping_layouts(&fake, &backend, true, true);
    let user = fake.clone();
    *lock(&desktop.while_asked) = Some(Box::new(move || user.with(|state| state.user(false, COMMA, false))));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.user(true, COMMA, false));
    assert_eq!(backend.shared.release_hold(), Ok(1));
    assert_eq!(window(&fake), [(true, COMMA)]);
    assert_eq!(backend.try_hold_input(), Ok(()));
    let strokes = [stroke(false)];
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    assert_eq!(window(&fake), [(false, COMMA), (true, BACKSPACE), (false, BACKSPACE), (true, A), (false, A)]);
    assert_eq!(backend.release_input(), Ok(0));
    fake.with(|state| assert!(state.sent_and_let_go()));
    // A key the keyboard itself had down as the hold began, its release taken by the grab. The Shift another program holds
    // meanwhile stays.
    fake.with(|state| {
        state.user(true, COMMA, false);
        state.core(true, SHIFT_L);
    });
    assert_eq!(backend.try_hold_input(), Ok(()));
    window(&fake);
    assert_eq!(backend.switch_group(0), Ok(()));
    assert_eq!(window(&fake), [(false, COMMA)]);
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(window(&fake), [], "the release the hold has goes nowhere");
    fake.with(|state| state.core(false, SHIFT_L));
    // A server that does not tell what the keyboards have down has nothing let go.
    fake.with(|state| state.user(true, COMMA, false));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.physical = None);
    window(&fake);
    assert_eq!(backend.switch_group(1), Ok(()));
    assert_eq!(window(&fake), []);
    fake.with(|state| {
        state.physical = Some(vec![COMMA]);
        state.user(false, COMMA, false);
    });
    assert_eq!(backend.release_input(), Ok(0));
    until(|| fake.with(|state| state.sent_and_let_go()));
    // With the keyboards back in their windows only the replay's own key goes: another one down is another program's.
    let user = fake.clone();
    *lock(&desktop.while_asked) = Some(Box::new(move || user.with(|state| state.user(false, COMMA, false))));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.user(true, COMMA, false));
    assert_eq!(backend.release_input(), Ok(0));
    fake.with(|state| state.core(true, V));
    window(&fake);
    assert_eq!(backend.switch_group(0), Ok(()));
    assert_eq!(window(&fake), [(false, COMMA)]);
    fake.with(|state| state.core(false, V));
    assert_eq!(backend.switch_group(1), Ok(()));
    // A key typed after the word and held on is pressed again only behind a sign of the other layout: up on the core keyboard
    // while the layout goes there and back, it is not forgotten, and is let go with the user.
    fake.with(|state| state.user(true, A, false));
    assert_eq!(backend.try_hold_input(), Ok(()));
    let (late, wide) = ([stroke(false)], KeyEvent { character: ",,".to_owned(), ..comma(0, 0) });
    *lock(&desktop.while_asked) = None;
    lock(&desktop.asked).clear();
    assert_eq!(backend.inject_correction(Injection { source_group: Some(0), late: &late, ..injection(&strokes, 1, Some(&wide)) }), Ok(0));
    assert_eq!(*lock(&desktop.asked), [0, 1]);
    assert_eq!(lock(&backend.shared.hold).xtest_down, [A]);
    assert_eq!(backend.release_input(), Ok(0));
    fake.with(|state| state.user(false, A, false));
    until(|| fake.with(|state| state.sent_and_let_go()));
    fake.with(|state| assert!(state.sent_and_let_go()));
}

#[test]
fn a_user_who_types_on_and_on_has_the_keyboards_let_go_after_a_few_rounds() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    let rounds = HOLD_RELEASE_ROUNDS + 2;
    fake.with(|state| state.held = (0..rounds).map(|_| vec![press(A, false), release(A)]).collect());
    assert_eq!(backend.try_hold_input(), Ok(()));
    let typed = i32::try_from(2 * (HOLD_RELEASE_ROUNDS + 1)).expect("few keys");
    assert_eq!(backend.shared.release_hold(), Ok(typed), "the rounds and the last keys after the keyboards were let go");
    assert_eq!(fake.with(|state| state.held.len()), 1, "a batch came after");
}

#[test]
fn input_that_comes_past_the_hold_keeps_the_correction_from_erasing_text() {
    let fake = Fake::new();
    let (backend, seen) = held(&fake);
    // The grab takes no keyboard: the user's keys still go to the window.
    fake.with(|state| state.keyboards = 0);
    assert_eq!(backend.try_hold_input(), Ok(()));
    arrive(&fake, payload(2, A, 0, 7), &seen);
    let strokes = [stroke(false)];
    let refused = backend.inject_correction(injection(&strokes, 1, None)).expect_err("a key came past the hold");
    assert!(refused.to_string().contains("текст не тронут"), "{refused}");
    assert!(typing(&fake).is_empty(), "nothing is erased and no layout is switched");
    assert_eq!(expected_len(&backend), 0, "what was expected is forgotten");
    assert_eq!(backend.release_input(), Ok(0), "nothing was held");
    // A click may move the caret, and a selection is not typed over either; the wheel moves only the view.
    fake.with(|state| {
        state.keyboards = 1;
        state.grab_error = Some("AlreadyGrabbed".to_owned());
    });
    assert_eq!(backend.try_hold_input(), Ok(()));
    arrive(&fake, payload(4, 5, 0, 8), &seen);
    let selected = SelectedText { text: "ghbdtn".to_owned(), source: "atspi".to_owned() };
    assert_eq!(backend.replace_selection(&selected, "a", None), Ok(true), "a wheel turn is no input");
    arrive(&fake, payload(4, 1, 0, 9), &seen);
    let refused = backend.replace_selection(&selected, "a", None).expect_err("a click came past the hold");
    assert!(format!("{refused:?}").contains("нельзя придержать"), "{refused:?}");
    assert_eq!(backend.release_input(), Ok(0));
    // Why the server gives no keyboard is said once, however many corrections it answers so.
    assert_eq!(*lock(&backend.shared.grab_refusal), "AlreadyGrabbed");
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(backend.release_input(), Ok(0));
    // A key typed before the hold is no reason: it is collected with the word.
    fake.with(|state| state.grab_error = None);
    arrive(&fake, payload(2, A, 0, 10), &seen);
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    assert_eq!(backend.release_input(), Ok(0));
}

/// A key another program types right behind the marker of the hold is counted a moment before the listener has it, and the
/// engine may look for the keys typed in that moment: it came past the hold. Taken for one the engine knew of, it was erased
/// for a letter of the word.
#[test]
fn a_key_right_behind_the_marker_of_the_hold_came_past_it() {
    let fake = Fake::new();
    let (backend, seen) = watched(&fake);
    fake.with(|state| state.behind_marker = Some(payload(X11_KEY_PRESS, A, 0, 10)));
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(*lock(&seen), [(true, u32::from(A), false)], "the stream has brought it by now");
    let strokes = [stroke(false)];
    let correction = || backend.inject_correction(injection(&strokes, 1, None));
    assert!(matches!(correction(), Err(BackendError::Overtaken(_))));
    // The engine looks again under the hold, and knows of it then.
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(correction(), Ok(0));
    assert_eq!(backend.release_input(), Ok(0));
}

/// What another program types through XTest while a correction is typed waits for its end: a key that came between the
/// Backspaces and the letters was erased for a letter of the word, or stood in the middle of it (`vмир` for `мир`).
#[test]
fn a_key_another_program_types_in_the_middle_of_a_correction_comes_after_it() {
    let fake = Fake::new();
    let (backend, _seen) = watched(&fake);
    let strokes = [stroke(false)];
    let correction = || backend.inject_correction(injection(&strokes, 1, None));
    let expansion = || backend.inject_text_expansion(expansion(1, "a", None, &[], false));
    let typings: [&dyn Fn() -> Result<i32, BackendError>; 2] = [&correction, &expansion];
    for (typing, sent) in typings.into_iter().flat_map(|typing| (1..=4).map(move |sent| (typing, sent))) {
        fake.with(|state| state.others = Some((state.fakes_seen + sent, vec![(true, COMMA), (false, COMMA)])));
        assert_eq!(backend.try_hold_input(), Ok(()));
        assert_eq!(typing(), Ok(0));
        assert_eq!(backend.release_input(), Ok(0));
        assert_eq!(window(&fake), [(true, BACKSPACE), (false, BACKSPACE), (true, A), (false, A), (true, COMMA), (false, COMMA)], "after {sent} keys");
    }
    assert_eq!(fake.with(|state| state.server_grabs), 8);
    // The server is let go where the correction types nothing and where it fails in the middle.
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.chunks.push(chunk(XRECORD_FROM_SERVER, payload(X11_KEY_PRESS, A, 0, 10))));
    assert!(matches!(correction(), Err(BackendError::Overtaken(_))));
    assert_eq!(fake.with(|state| (state.server_grabs, state.server_taken)), (9, false));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.fail_fake = Some(state.fakes_seen + 1));
    assert_eq!(correction(), Err(failed("XTest отклонил keycode 22")));
    assert_eq!(fake.with(|state| (state.server_grabs, state.server_taken)), (10, false));
    assert_eq!(backend.release_input(), Ok(0));
}

/// A correction that waits for another program in its middle leaves the server to all: an input method takes each key before
/// the next is sent, and a desktop that keeps the layout switches it with requests of its own.
#[test]
fn a_correction_that_waits_for_another_program_does_not_take_the_server() {
    let strokes = [stroke(false)];
    let fake = Fake::new();
    let (paced, _seen) = held(&fake);
    assert_eq!(paced.inject_correction(injection(&strokes, 1, None)), Ok(0));
    assert_eq!(fake.with(|state| state.server_grabs), 0);
    let fake = Fake::new();
    let (switched, _desktop) = with_desktop(&fake, true, true);
    assert_eq!(switched.inject_correction(injection(&strokes, 1, None)), Ok(0));
    assert_eq!(fake.with(|state| state.server_grabs), 0);
}

/// A correction that input came past is tried again under the same hold: let go in between, the keyboards gave the window
/// what the user had typed into the hold, in the layout the desktop had just been switched to.
#[test]
fn a_correction_tried_again_stays_in_its_hold() {
    let fake = Fake::new();
    let (backend, _seen) = watched(&fake);
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.user(true, COMMA, false);
        state.user(false, COMMA, false);
    });
    backend.shared.user_input.fetch_add(1, Ordering::SeqCst);
    let strokes = [stroke(false)];
    let correction = || backend.inject_correction(injection(&strokes, 1, None));
    assert!(matches!(correction(), Err(BackendError::Overtaken(_))));
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(window(&fake), [], "the keys wait on");
    assert_eq!(correction(), Ok(0));
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(window(&fake), [(true, BACKSPACE), (false, BACKSPACE), (true, A), (false, A), (true, COMMA), (false, COMMA)]);
    let keyboards: Vec<Call> = fake.calls().into_iter().filter(|call| matches!(call, Call::TakeKeyboards | Call::LetKeyboardsGo)).collect();
    assert_eq!(keyboards, [Call::TakeKeyboards, Call::LetKeyboardsGo]);
}

/// A correction given up before its first Backspace leaves the layout to the end of its hold. Put back at once by a desktop
/// that takes tenths of a second for each switch, it gave another program's keys the time to come ahead of every attempt, some
/// of them in each layout.
#[test]
fn a_correction_given_up_leaves_the_layout_where_the_held_keys_were_typed() {
    let strokes = [stroke(false)];
    let correction = |backend: &X11Backend| backend.inject_correction(Injection { source_group: Some(0), ..injection(&strokes, 1, None) });
    // Input came while the layout was switched: the stream has the key as the marker of the last look wakes it. The key held
    // meanwhile is typed again in the layout it was typed in.
    let fake = Fake::new();
    let (backend, _seen) = watched(&fake);
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.user(true, COMMA, false);
        state.user(false, COMMA, false);
        state.chunks.push(chunk(XRECORD_FROM_SERVER, payload(X11_KEY_PRESS, A, 0, 10)));
    });
    assert!(matches!(correction(&backend), Err(BackendError::Overtaken(_))), "asked again, it may be typed");
    assert_eq!(typing(&fake), [Call::Lock(1)], "nothing is erased");
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(typing(&fake), [Call::Lock(1), Call::Lock(0), Call::Fake(true, COMMA), Call::Fake(false, COMMA)]);

    // A desktop that keeps the layout. Input came before the switch: it is not asked.
    let fake = Fake::new();
    let (backend, desktop) = with_desktop(&fake, true, true);
    fake.with(|state| state.keyboards = 0);
    assert_eq!(backend.try_hold_input(), Ok(()));
    backend.shared.user_input.fetch_add(1, Ordering::SeqCst);
    assert!(correction(&backend).expect_err("cancelled").to_string().contains("текст не тронут"));
    assert!(lock(&desktop.asked).is_empty());
    assert_eq!(backend.release_input(), Ok(0));
    // It came during the switch: the next attempt has nothing to wait for, and once it has typed, the layout stays.
    let shared = backend.shared.clone();
    *lock(&desktop.while_asked) = Some(Box::new(move || {
        shared.user_input.fetch_add(1, Ordering::SeqCst);
    }));
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert!(matches!(correction(&backend), Err(BackendError::Overtaken(_))));
    assert!(!typing(&fake).contains(&Call::Fake(true, BACKSPACE)), "nothing is erased");
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(correction(&backend), Ok(0));
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(*lock(&desktop.asked), vec![1]);
    // No other attempt is made, or the watchdog let the keyboards go meanwhile: the layout goes back at the end.
    for broken in [false, true] {
        *lock(&desktop.while_asked) = None;
        assert_eq!(backend.switch_group(0), Ok(()));
        lock(&desktop.asked).clear();
        let shared = backend.shared.clone();
        *lock(&desktop.while_asked) = Some(Box::new(move || {
            shared.user_input.fetch_add(1, Ordering::SeqCst);
            lock(&shared.hold).broken = broken;
        }));
        assert_eq!(backend.try_hold_input(), Ok(()));
        let error = correction(&backend).expect_err("cancelled");
        assert_eq!(matches!(&error, BackendError::Failed(message) if message.contains("клавиатуры отпущены сторожем")), broken, "{error:?}");
        assert_eq!(*lock(&desktop.asked), vec![1]);
        assert_eq!(backend.release_input().is_err(), broken);
        assert_eq!(*lock(&desktop.asked), vec![1, 0]);
        assert_eq!(backend.current_group(), Ok(0));
    }
    // A layout that does not go back is said.
    let shared = backend.shared.clone();
    *lock(&desktop.while_asked) = Some(Box::new(move || {
        shared.user_input.fetch_add(1, Ordering::SeqCst);
    }));
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert!(matches!(correction(&backend), Err(BackendError::Overtaken(_))));
    desktop.takes.store(false, Ordering::SeqCst);
    fake.with(|state| {
        state.locks_seen = 0;
        state.fail_lock = Some(0);
    });
    assert_eq!(backend.release_input(), Err(failed("Не удалось вернуть XKB-группу 0")));
}

#[test]
fn the_watchdog_lets_the_keyboards_go_as_a_correction_does_and_the_correction_then_fails() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    *lock(&backend.shared.hold_watchdog) = Duration::from_millis(30);
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.user(true, A, false);
        state.after_ungrab = vec![(false, A)];
    });
    until(|| fake.with(|state| state.xtest.is_empty() && state.window.len() == 2));
    let calls = holding(&fake);
    let typed = calls.iter().position(|call| *call == Call::Fake(true, A)).expect("typed");
    let gone = calls.iter().position(|call| *call == Call::LetKeyboardsGo).expect("let go");
    assert!(typed < gone, "the held key is typed while the keyboards are still taken: {calls:?}");
    assert_eq!(window(&fake), vec![(true, A), (false, A)], "and its release is not lost");
    let strokes = [stroke(false)];
    let refused = backend.inject_correction(injection(&strokes, 1, None)).expect_err("the keyboards went");
    assert!(refused.to_string().contains("сторожем"), "{refused}");
    assert!(backend.release_input().expect_err("the correction is unsafe").to_string().contains("сторожем"));
    // A watchdog whose keys the server refuses says so; one of a closed backend has nothing to let go.
    fake.with(|state| {
        state.held = VecDeque::from([vec![press(COMMA, false)]]);
        state.fakes_seen = 0;
        state.fail_fake = Some(0);
    });
    assert_eq!(backend.try_hold_input(), Ok(()));
    until(|| fake.with(|state| state.held.is_empty()));
    assert!(backend.release_input().is_err());
    fake.with(|state| state.fail_fake = None);
    assert_eq!(backend.try_hold_input(), Ok(()));
    backend.close();
    until(|| lock(&backend.shared.hold).broken);
    assert!(lock(&backend.shared.hold).broken);
}

#[test]
fn the_watchdog_waits_while_the_correction_is_inside_the_backend() {
    let fake = Fake::new();
    let (backend, desktop) = with_desktop(&fake, true, true);
    // The desktop takes far longer than the watchdog waits: the correction is waiting for it, not hanging.
    *lock(&backend.shared.hold_watchdog) = Duration::from_millis(100);
    *lock(&desktop.while_asked) = Some(Box::new(|| thread::sleep(Duration::from_millis(400))));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.user(true, A, false));
    let strokes = [stroke(false)];
    assert_eq!(backend.inject_correction(Injection { source_group: Some(0), ..injection(&strokes, 1, None) }), Ok(0));
    assert!(!fake.calls().contains(&Call::LetKeyboardsGo), "the keyboards stayed taken through the correction");
    assert_eq!(backend.shared.release_hold(), Ok(1));
    assert!(!lock(&backend.shared.hold).broken);
    // The user still holds the key: it stays down until the keyboard lets it go, then goes on the XTEST device too.
    fake.with(|state| assert_eq!(state.xtest, vec![A]));
    window(&fake);
    fake.with(|state| state.user(false, A, false));
    until(|| fake.with(|state| state.xtest.is_empty()));
    assert_eq!(window(&fake), vec![(false, A)], "one release reaches the window, the user's");
    assert!(lock(&backend.shared.hold).xtest_down.is_empty());
}

#[test]
fn a_shift_held_past_the_hold_is_let_go_on_the_xtest_device_soon_after_the_keyboard_lets_it_go() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.user(true, SHIFT_L, false));
    assert_eq!(backend.shared.release_hold(), Ok(1));
    fake.with(|state| assert_eq!(state.xtest, vec![SHIFT_L], "held still"));
    fake.with(|state| state.user(false, SHIFT_L, false));
    until(|| fake.with(|state| state.xtest.is_empty()));
    // Without a correction in between, a Shift typed through XTest by another program goes through again.
    assert!(fake.fake_key(true, SHIFT_L));
    fake.sync();
    assert_eq!(window(&fake).last(), Some(&(true, SHIFT_L)));
    assert!(fake.fake_key(false, SHIFT_L));
}

#[test]
fn the_keys_left_down_after_a_hold_are_looked_after_only_so_long_and_only_by_their_hold() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    let left_down = |backend: &X11Backend| {
        assert_eq!(backend.try_hold_input(), Ok(()));
        fake.with(|state| state.user(true, A, false));
        assert_eq!(backend.shared.release_hold(), Ok(1));
    };
    // Past its time the hold no longer looks; the next correction lets the key go.
    *lock(&backend.shared.hold_settle_watch) = Duration::from_millis(20);
    left_down(&backend);
    thread::sleep(Duration::from_millis(150));
    fake.with(|state| state.user(false, A, false));
    thread::sleep(Duration::from_millis(150));
    assert_eq!(lock(&backend.shared.hold).xtest_down, vec![A]);
    let strokes = [stroke(false)];
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    assert!(lock(&backend.shared.hold).xtest_down.is_empty());
    // A thread inside the backend keeps it waiting; a server that does not answer ends the looking.
    *lock(&backend.shared.hold_settle_watch) = Duration::from_secs(2);
    left_down(&backend);
    let inside = lock(&backend.shared.inject_lock);
    fake.with(|state| state.user(false, A, false));
    thread::sleep(Duration::from_millis(150));
    assert_eq!(lock(&backend.shared.hold).xtest_down, vec![A]);
    fake.with(|state| state.down = None);
    drop(inside);
    thread::sleep(Duration::from_millis(150));
    assert_eq!(lock(&backend.shared.hold).xtest_down, vec![A], "the server did not answer");
    fake.with(|state| state.down = Some(Vec::new()));
    // A new hold takes over from the last one, and a closed backend is not looked after.
    left_down(&backend);
    fake.with(|state| state.user(false, A, false));
    left_down(&backend);
    backend.close();
    fake.with(|state| state.user(false, A, false));
    thread::sleep(Duration::from_millis(150));
    assert_eq!(lock(&backend.shared.hold).xtest_down, vec![A]);
}

#[test]
fn the_lock_is_taken_when_nobody_holds_it() {
    let mutex = Arc::new(Mutex::new(()));
    assert!(try_lock(&mutex).is_some());
    let held = lock(&mutex);
    assert!(try_lock(&mutex).is_none());
    drop(held);
    let poisoned = mutex.clone();
    let _ = thread::spawn(move || {
        let _guard = lock(&poisoned);
        panic!("the lock is poisoned");
    })
    .join();
    assert!(try_lock(&mutex).is_some(), "a poisoned lock is still a lock");
}

#[test]
fn a_watchdog_of_another_hold_or_of_none_leaves_at_once() {
    let fake = Fake::new();
    let backend = opened(&fake);
    backend.shared.watch_hold(3);
    {
        let mut hold = lock(&backend.shared.hold);
        hold.grabbed = true;
        hold.generation = 4;
    }
    backend.shared.watch_hold(3);
    assert!(!lock(&backend.shared.hold).broken);
    // Without a watchdog the keyboards go at once, with their keys, and the hold fails.
    fake.with(|state| state.held = VecDeque::from([vec![press(A, false)]]));
    let error = backend.shared.unwatched_hold(&*fake, &io::Error::other("no threads"));
    assert!(error.to_string().contains("no threads"), "{error}");
    assert_eq!(window(&fake), vec![(true, A), (false, A)], "the keyboard has the key up: it goes on the XTEST device too");
    let hold = lock(&backend.shared.hold);
    assert!(!hold.grabbed && !hold.guarded);
    drop(hold);
    fake.with(|state| {
        state.held = VecDeque::from([vec![press(COMMA, false)]]);
        state.down = None;
    });
    assert!(backend.shared.unwatched_hold(&*fake, &io::Error::other("no threads")).to_string().contains("не набраны"));
}

#[test]
fn a_replay_the_server_refuses_still_lets_the_keyboards_go() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    fake.with(|state| {
        state.held = VecDeque::from([vec![press(A, false)], vec![press(COMMA, false)]]);
        state.fakes_seen = 0;
        state.fail_fake = Some(0);
    });
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert!(backend.release_input().is_err());
    assert!(fake.calls().contains(&Call::LetKeyboardsGo));
    assert!(!fake.calls().contains(&Call::Fake(true, COMMA)), "the last keys are not typed after a failure");
    // A key left down that the keyboards have up: without their state it stays; a server that does not tell its own or
    // refuses the release fails, and a hold that cannot let it go first types nothing.
    let shared = &backend.shared;
    lock(&shared.hold).xtest_down = vec![A];
    fake.with(|state| state.physical = None);
    assert_eq!(shared.settle_xtest(&*fake), Ok(0));
    fake.with(|state| {
        state.physical = Some(Vec::new());
        state.down = None;
    });
    assert!(shared.settle_xtest(&*fake).is_err());
    fake.with(|state| {
        state.down = Some(Vec::new());
        state.fakes_seen = 0;
        state.fail_fake = Some(0);
    });
    assert!(shared.settle_xtest(&*fake).is_err());
    lock(&shared.hold).xtest_down = vec![A];
    fake.with(|state| {
        state.fakes_seen = 0;
        state.held = VecDeque::from([vec![press(COMMA, false)]]);
    });
    assert!(shared.let_go(&*fake, None, Released::All).is_err());
    assert!(!fake.calls().contains(&Call::Fake(true, COMMA)));
}

#[test]
fn a_key_typed_after_the_word_and_still_down_is_let_go_before_it_is_typed_again() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    // The key went down before the hold; the hold has its release, and a press of a key the core keyboard has down is lost.
    fake.with(|state| state.user(true, A, false));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        state.user(false, A, false);
        // A repeat of a key the core keyboard has up is no key of its: it is left out too.
        state.user(true, LEFT, true);
        state.user(true, COMMA, false);
        state.user(false, COMMA, false);
    });
    window(&fake);
    let strokes = [stroke(false)];
    let late = [stroke(false), stroke(false)];
    assert_eq!(backend.inject_correction(Injection { late: &late, ..injection(&strokes, 1, None) }), Ok(0));
    let typed = typing(&fake);
    assert_eq!(typed[..2], [Call::Lock(1), Call::Fake(false, A)], "one release for the key, before the word is erased");
    assert_eq!(window(&fake).iter().filter(|event| **event == (true, A)).count(), 3, "the word and the two keys after it");
    // The release the hold has is no longer the core keyboard's: it is left out, and the release typed counts.
    assert_eq!(backend.shared.release_hold(), Ok(3));
    assert!(holding(&fake).ends_with(&[Call::Fake(true, COMMA), Call::Fake(false, COMMA), Call::LetKeyboardsGo, Call::Marker(3)]), "{:?}", holding(&fake));
    // A key typed after the word and already up, and none at all, need nothing.
    fake.with(|state| state.calls.clear());
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(backend.inject_correction(Injection { late: &late[..1], ..injection(&strokes, 1, None) }), Ok(0));
    assert_eq!(typing(&fake)[1], Call::Fake(true, BACKSPACE));
    fake.with(|state| state.down = None);
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0), "no keys asked of the server");
    assert!(backend.inject_correction(Injection { late: &late[..1], ..injection(&strokes, 1, None) }).is_err(), "a server that does not answer");
    assert_eq!(backend.release_input(), Ok(0));
}

#[test]
fn a_key_typed_after_the_word_and_still_held_goes_on_repeating_after_the_correction() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    // Pressed before the hold and held through it: let go for the correction, typed again down, as the keyboard has it.
    fake.with(|state| state.user(true, A, false));
    assert_eq!(backend.try_hold_input(), Ok(()));
    window(&fake);
    let strokes = [stroke(false)];
    let late = [stroke(false)];
    assert_eq!(backend.inject_correction(Injection { late: &late, ..injection(&strokes, 1, None) }), Ok(0));
    let typed = window(&fake);
    assert_eq!((typed.first(), typed.last()), (Some(&(false, A)), Some(&(true, A))), "{typed:?}");
    assert_eq!(lock(&backend.shared.hold).xtest_down, vec![A]);
    // The keyboard's repeats of it reach the window, and its release; then the XTEST device lets it go too.
    fake.with(|state| state.user(true, A, true));
    assert_eq!(backend.shared.release_hold(), Ok(3));
    fake.with(|state| state.user(false, A, false));
    until(|| lock(&backend.shared.hold).xtest_down.is_empty());
    assert_eq!(window(&fake), vec![(false, A), (true, A), (false, A)]);
    fake.with(|state| assert!(state.xtest.is_empty()));
    // A server that does not tell what the keyboards hold types the whole tap, as before.
    fake.with(|state| state.user(true, A, false));
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.physical = None);
    window(&fake);
    assert_eq!(backend.inject_correction(Injection { late: &late, ..injection(&strokes, 1, None) }), Ok(0));
    assert_eq!(window(&fake).last(), Some(&(false, A)));
    assert!(backend.release_input().is_ok());
}

#[test]
fn without_the_grab_a_key_typed_after_the_word_is_typed_again_whole() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    // Another client holds the keyboard: no watchdog would follow a key left down.
    fake.with(|state| {
        state.keyboards = 0;
        state.user(true, A, false);
    });
    assert_eq!(backend.try_hold_input(), Ok(()));
    window(&fake);
    let strokes = [stroke(false)];
    let late = [stroke(false)];
    assert_eq!(backend.inject_correction(Injection { late: &late, ..injection(&strokes, 1, None) }), Ok(0));
    assert_eq!(window(&fake).last(), Some(&(false, A)));
    assert!(lock(&backend.shared.hold).xtest_down.is_empty());
    assert_eq!(backend.shared.release_hold(), Ok(1), "the release typed first");
}

/// A key the hold cannot keep (another program types it through XTest, another client has the keyboard) may reach the window
/// between the engine's look at the keys typed and the first Backspace. It went for a letter of the word: `hello слово`
/// came out as `hellсловов`. The keys are looked at once more, those still on their way to the listener too.
#[test]
fn a_key_that_comes_ahead_of_a_correction_stops_it() {
    let fake = Fake::new();
    fake.with(|state| state.keyboards = 0);
    let (backend, seen) = watched(&fake);
    let strokes = [stroke(false)];
    let late = [stroke(false)];
    let correction = |late: &[KeyEvent]| backend.inject_correction(Injection { source_group: Some(0), late, ..injection(&strokes, 1, None) });
    let selected = SelectedText { text: "ghbdtn".to_owned(), source: "atspi".to_owned() };
    assert_eq!(backend.try_hold_input(), Ok(()));
    window(&fake);
    fake.with(|state| state.chunks.push(chunk(XRECORD_FROM_SERVER, payload(2, A, 0, 7))));
    fake.wake.notify_all();
    assert_eq!(correction(&[]), Err(overtaken("Замена отменена, текст не тронут: пришёл ввод, который нельзя придержать")));
    assert!(window(&fake).is_empty(), "nothing is typed");
    assert_eq!(expected_len(&backend), 0);
    let refusal = backend.replace_selection(&selected, "a", None).expect_err("nor is a selection typed over");
    assert!(format!("{refusal:?}").contains("нельзя придержать"), "{refusal:?}");
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(backend.current_group(), Ok(0), "the layout is the one the key was typed in");
    // Asked again with that key among those typed after the word, it goes in; a key let go and a modifier are no reason.
    assert_eq!(backend.try_hold_input(), Ok(()));
    arrive(&fake, payload(3, A, 0, 8), &seen);
    arrive(&fake, payload(2, SHIFT_L, 0, 9), &seen);
    assert_eq!(correction(&late), Ok(0));
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(window(&fake).iter().filter(|event| **event == (true, A)).count(), 2, "the word and the key after it");
}

/// The next key is often down as a correction is typed: the letter after an early switch, the word after the space. The
/// server drops a press of a key it has down, held keyboards or not.
#[test]
fn a_key_typed_after_the_word_and_still_down_is_typed_again_without_a_hold_too() {
    let fake = Fake::new();
    let backend = opened(&fake);
    fake.with(|state| state.user(true, A, false));
    window(&fake);
    let strokes = [stroke(false)];
    let late = [stroke(false)];
    assert_eq!(backend.inject_correction(Injection { late: &late, ..injection(&strokes, 1, None) }), Ok(0));
    let typed = window(&fake);
    assert_eq!(typed.iter().filter(|event| **event == (true, A)).count(), 2, "the word and the key after it: {typed:?}");
    assert_eq!(typed.first(), Some(&(false, A)), "let go before anything is erased");
    assert_eq!(expected_len(&backend), 2 * 2 + 2, "that release is the user's for the engine");
    // The keyboard's own release finds the key up, and nothing stays down.
    fake.with(|state| state.user(false, A, false));
    assert!(window(&fake).is_empty());
    fake.with(|state| assert!(state.xtest.is_empty() && state.down == Some(Vec::new())));
}

/// The text of an abbreviation goes in over a key the user still has down as a correction does: the first letter of the
/// text that is the same key, the V of the paste and the key itself were lost.
#[test]
fn a_key_typed_after_an_abbreviation_and_still_down_loses_no_letter_of_its_text() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let boundary = space();
    let late = [stroke(false)];
    fake.with(|state| state.user(true, A, false));
    window(&fake);
    assert_eq!(backend.inject_text_expansion(expansion(1, "aa", Some(&boundary), &late, false)), Ok(0));
    let typed = window(&fake);
    assert_eq!(typed.iter().filter(|event| **event == (true, A)).count(), 3, "two letters and the key after them: {typed:?}");
    // Pasted, with the V of Ctrl+V down.
    let fake = Fake::new();
    let (backend, _, said) = pasting(&fake, copied());
    let late = [key(V, "v", "v", 0, 0)];
    fake.with(|state| state.user(true, V, false));
    window(&fake);
    assert_eq!(backend.inject_text_expansion(expansion(1, "a\nb", Some(&boundary), &late, false)), Ok(0));
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    let typed = window(&fake);
    assert_eq!(typed.iter().filter(|event| **event == (true, V)).count(), 2, "the paste and the key after it: {typed:?}");
    // A server that does not tell its keys: refused, with nothing erased.
    let fake = Fake::new();
    let backend = ready(&fake);
    fake.with(|state| state.down = None);
    let refusal = backend.inject_text_expansion(expansion(1, "a", Some(&boundary), &late, false));
    assert_eq!(refusal, Err(refused("X-сервер не сообщил нажатые клавиши")));
    assert!(!fake.calls().iter().any(|call| matches!(call, Call::Fake(..))));
}

/// The engine may answer for a kept-back Tab or paste at its press (`action_unclaimed`), with the key still down.
#[test]
fn a_kept_back_key_still_down_reaches_the_window() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let press = |keycode: u8, state: u16| backend.shared.decode_event(&*fake, &payload(2, keycode, state, 1)).expect("a key");
    let release = |keycode: u8| backend.shared.decode_event(&*fake, &payload(3, keycode, 0, 2)).expect("a release");
    backend.want_tab(true);
    fake.with(|state| state.user(true, TAB, false));
    window(&fake);
    assert!(press(TAB, 0).deferred);
    assert_eq!(backend.complete_action(true), Ok(2));
    assert_eq!(window(&fake), vec![(false, TAB), (true, TAB), (false, TAB)]);
    // The release that made way for it is the key's own, kept back as its press was; the two after it are the backend's.
    assert!(release(TAB).deferred);
    assert!(press(TAB, 0).synthetic && release(TAB).synthetic);
    backend.want_paste(true);
    fake.with(|state| {
        state.user(true, CONTROL_L, false);
        state.user(true, V, false);
    });
    window(&fake);
    assert!(press(V, 4).deferred);
    assert_eq!(backend.complete_action(true), Ok(2));
    assert_eq!(window(&fake), vec![(false, V), (true, V), (false, V)], "under the Ctrl the user has down");
    assert!(release(V).deferred);
    // A server that refuses the release fails the answer, with nothing expected.
    backend.want_tab(true);
    fake.with(|state| state.user(true, TAB, false));
    assert!(press(TAB, 0).deferred);
    fake.with(|state| state.fail_fake = Some(state.fakes_seen));
    assert!(backend.complete_action(true).is_err());
}

#[test]
fn a_correction_stuck_inside_the_backend_has_the_keyboards_let_go_all_the_same() {
    let fake = Fake::new();
    let (backend, _seen) = held(&fake);
    *lock(&backend.shared.hold_watchdog) = Duration::from_millis(20);
    *lock(&backend.shared.hold_watchdog_hard) = Duration::from_millis(200);
    let started = Instant::now();
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| state.user(true, A, false));
    // A wait nothing bounds, inside the backend: the lock stays taken.
    let inside = lock(&backend.shared.inject_lock);
    until(|| fake.calls().contains(&Call::LetKeyboardsGo));
    assert!(started.elapsed() >= Duration::from_millis(150), "not before the hard limit: {:?}", started.elapsed());
    assert!(fake.calls().contains(&Call::Fake(true, A)), "the held key is typed");
    drop(inside);
    assert!(backend.release_input().expect_err("the correction is unsafe").to_string().contains("сторожем"));
    // A correction that comes back while that watchdog is still letting go leaves the keyboards to it: the held keys are
    // typed by one thread.
    {
        let mut hold = lock(&backend.shared.hold);
        hold.guarded = true;
        hold.grabbed = true;
        hold.broken = true;
    }
    fake.with(|state| {
        state.calls.clear();
        state.held = VecDeque::from([vec![press(COMMA, false)]]);
    });
    assert!(backend.release_input().expect_err("the correction is unsafe").to_string().contains("сторожем"));
    assert!(holding(&fake).is_empty(), "nothing typed, nothing let go: {:?}", fake.calls());
}

// ----------------------------------------------------------------------------------------------------- a kept Enter

/// A running backend with a window in front, and every event its listener is told of.
fn listening(fake: &Arc<Fake>) -> (X11Backend, Arc<Mutex<Vec<KeyEvent>>>) {
    fake.with(|state| {
        state.block_record = true;
        state.chunks = vec![chunk(XRECORD_START_OF_DATA, vec![])];
        state.focus = Some(300);
        state.pids.insert(300, 1);
    });
    let backend = fake.backend();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = heard.clone();
    backend.start(Arc::new(move |event| lock(&sink).push(event))).expect("starts");
    (backend, heard)
}

/// The Enter is asked for and pressed: the press as the engine hears of it.
fn entered(fake: &Fake, backend: &X11Backend, heard: &Mutex<Vec<KeyEvent>>) -> KeyEvent {
    lock(heard).clear();
    backend.want_enter(true);
    fake.with(|state| state.user(true, RETURN, false));
    until(|| !lock(heard).is_empty());
    lock(heard).pop().expect("the engine hears of the Enter")
}

/// Whether the keyboards are the windows' again, and nothing of an Enter is left.
fn all_let_go(fake: &Fake, backend: &X11Backend) -> bool {
    let hold = lock(&backend.shared.hold);
    !hold.guarded && !hold.grabbed && hold.enter.is_none() && !hold.taken_by_enter && fake.with(|state| !state.grabbed && !state.taken_with_enter)
}

/// The full stop of `php.` stayed the slash of its key: on X11 the Enter was in the window before the engine heard of it.
/// While there is something to correct, the keyboards give their Enter to KeySwitch: the correction comes first, then the
/// Enter, then what was typed behind it. The next Enter is the window's until the engine asks again.
#[test]
fn an_enter_after_a_word_waits_for_the_correction_and_the_keys_behind_it_wait_for_the_enter() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    fake.with(|state| {
        state.group = 1;
        state.user(true, A, false);
        state.user(false, A, false);
    });
    window(&fake);
    let enter = entered(&fake, &backend, &heard);
    assert_eq!((enter.key_name.as_str(), enter.character.as_str(), enter.pressed, enter.deferred), ("Return", "\n", true, true));
    assert_eq!((enter.group, enter.state, enter.timestamp, enter.window), (1, 1 << 13, 7, 300));
    fake.with(|state| {
        state.user(true, V, false);
        state.user(false, RETURN, false);
        state.user(false, V, false);
    });
    assert!(window(&fake).is_empty(), "nothing reaches the window");
    // The engine corrects the word under the hold of the Enter, which goes on after it.
    let strokes = [stroke(false)];
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(window(&fake), [(true, BACKSPACE), (false, BACKSPACE), (true, A), (false, A)]);
    assert!(!fake.calls().contains(&Call::TakeKeyboards) && !fake.calls().contains(&Call::LetKeyboardsGo), "{:?}", fake.calls());
    assert_eq!(backend.complete_action(true), Ok(4));
    assert_eq!(window(&fake), [(true, RETURN), (true, V), (false, RETURN), (false, V)]);
    until(|| all_let_go(&fake, &backend));
    assert!(all_let_go(&fake, &backend));
    fake.with(|state| assert!(state.xtest.is_empty() && state.down.as_ref().is_some_and(Vec::is_empty)));
    // The Enter typed is the backend's own; its release is the user's, who let the key go.
    let queue: Vec<(bool, u8)> = lock(&backend.shared.expected).queue.iter().copied().collect();
    assert_eq!(queue.last(), Some(&(true, RETURN)));
    // One Enter for one wish: with the grab left standing, the repeats of one held on came to KeySwitch too.
    assert!(fake.calls().contains(&Call::UngrabEnter));
    fake.with(|state| {
        state.user(true, RETURN, false);
        state.user(false, RETURN, false);
    });
    assert_eq!(window(&fake), [(true, RETURN), (false, RETURN)]);
    assert!(lock(&heard).is_empty());
    assert!(entered(&fake, &backend, &heard).deferred, "asked again, the thread that waited goes on");
    assert_eq!(backend.complete_action(true), Ok(1));
}

/// An Enter with nothing before it to correct is answered while its key is still down: only the press is typed, and the key
/// goes on as the user holds it, to its repeats and its release.
#[test]
fn an_enter_answered_with_its_key_down_stays_down_until_the_user_lets_it_go() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    assert!(entered(&fake, &backend, &heard).deferred);
    assert_eq!(backend.complete_action(true), Ok(1));
    assert_eq!(window(&fake), [(true, RETURN)]);
    assert_eq!(lock(&backend.shared.hold).xtest_down, [RETURN]);
    fake.with(|state| state.user(false, RETURN, false));
    assert_eq!(window(&fake), [(false, RETURN)], "the keyboard's own release");
    until(|| fake.with(|state| state.sent_and_let_go()));
    assert!(fake.with(|state| state.sent_and_let_go()));
    // A repeat of an Enter the window has down already (asked for while it was held on) goes as the server repeats a key.
    fake.with(|state| state.user(true, RETURN, false));
    window(&fake);
    assert!(entered(&fake, &backend, &heard).deferred);
    assert_eq!(backend.complete_action(true), Ok(1));
    assert_eq!(window(&fake), [(false, RETURN), (true, RETURN)]);
}

/// An input method hands an Enter over later than the text of a letter sent right behind it: the letter waits, or it went into
/// the message the Enter sends.
#[test]
fn what_is_typed_behind_a_kept_enter_gives_the_input_method_time_for_it() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    backend.pace_for_input_method(|variable: &str| (variable == "GTK_IM_MODULE").then(|| "ibus".to_owned()));
    assert!(entered(&fake, &backend, &heard).deferred);
    fake.with(|state| state.user(true, V, false));
    let started = Instant::now();
    assert_eq!(backend.complete_action(true), Ok(2));
    assert!(started.elapsed() >= Duration::from_millis(INPUT_METHOD_ENTER_SETTLE_MS));
    assert_eq!(window(&fake), [(true, RETURN), (true, V)]);
}

/// A desktop that switches the layout freezes the keyboard for a moment, and the Enter typed then waits in the server: asked
/// at once what is down, the server had Return up, and an Enter held on was let go after one line break.
#[test]
fn an_enter_typed_while_the_desktop_has_the_keyboard_frozen_stays_down() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    assert!(entered(&fake, &backend, &heard).deferred);
    fake.with(|state| state.frozen_looks = 5);
    assert_eq!(backend.complete_action(true), Ok(1));
    assert_eq!(window(&fake), [(true, RETURN)], "held on");
    fake.with(|state| state.user(false, RETURN, false));
    assert_eq!(window(&fake), [(false, RETURN)]);
    // One that stays frozen is waited for only so long: the keyboards go all the same.
    assert!(entered(&fake, &backend, &heard).deferred);
    fake.with(|state| state.frozen_looks = usize::MAX);
    let started = Instant::now();
    assert!(backend.complete_action(true).is_ok());
    assert!(started.elapsed() >= Duration::from_millis(DESKTOP_GROUP_WAIT_MS) && fake.with(|state| !state.taken_with_enter));
}

/// Shift+Enter breaks a line in many programs, Ctrl+Enter sends it: the correction before one is typed without the
/// modifier, which goes down again ahead of the Enter. So does a key of the word that was still down as Enter was pressed:
/// typed again, it went nowhere. The engine hears of the release of that key, which the user's own cannot tell it of any
/// more, and of nothing done to the modifier.
#[test]
fn a_correction_before_a_chord_is_typed_without_its_modifier_and_the_enter_with_it() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    assert_eq!(backend.kept_enter_modifiers(), CONTROL_MASK | SHIFT_MASK);
    fake.with(|state| {
        for keycode in [SHIFT_L, A] {
            state.user(true, keycode, false);
        }
    });
    window(&fake);
    let enter = entered(&fake, &backend, &heard);
    assert!(enter.deferred && enter.shift() && !enter.control());
    let strokes = [stroke(false)];
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    assert_eq!(window(&fake), [(false, A), (false, SHIFT_L), (true, BACKSPACE), (false, BACKSPACE), (true, A), (false, A)]);
    let queue = || -> Vec<(bool, u8)> { std::mem::take(&mut lock(&backend.shared.expected).queue).into() };
    assert_eq!(queue(), [(false, SHIFT_L), (true, BACKSPACE), (false, BACKSPACE), (true, A), (false, A)], "of `a` the engine hears");
    assert_eq!(backend.release_input(), Ok(0));
    // Shift is still held as the Enter goes, and the letter let go meanwhile: its release is known already.
    fake.with(|state| {
        state.user(false, A, false);
        state.user(false, RETURN, false);
    });
    assert_eq!(backend.complete_action(true), Ok(3));
    assert_eq!(window(&fake), [(true, SHIFT_L), (true, RETURN), (false, RETURN)]);
    assert_eq!(queue(), [(true, SHIFT_L), (true, RETURN)]);
    fake.with(|state| state.user(false, SHIFT_L, false));
    assert_eq!(window(&fake), [(false, SHIFT_L)]);
    // With nothing to correct nothing is let go of: the Enter is typed under the Ctrl the window has down.
    fake.with(|state| state.user(true, CONTROL_L, false));
    window(&fake);
    assert!(entered(&fake, &backend, &heard).control());
    assert_eq!(backend.complete_action(true), Ok(1));
    assert_eq!(window(&fake), [(true, RETURN)]);
    // A server that refuses a release has the correction fail with nothing erased; the Enter is still to be answered.
    for refused in [0, 1] {
        fake.with(|state| {
            for keycode in [RETURN, CONTROL_L, A] {
                state.user(false, keycode, false);
            }
            state.user(true, SHIFT_L, false);
            state.user(true, A, false);
        });
        assert!(entered(&fake, &backend, &heard).deferred);
        assert_eq!(backend.try_hold_input(), Ok(()));
        queue();
        fake.with(|state| state.fail_fake = Some(state.fakes_seen + refused));
        window(&fake);
        assert!(backend.inject_correction(injection(&strokes, 1, None)).is_err());
        assert!(!window(&fake).contains(&(true, BACKSPACE)));
        assert_eq!(expected_len(&backend), 0);
        assert_eq!(backend.release_input(), Ok(0));
        assert!(backend.complete_action(true).is_ok());
    }
}

/// An abbreviation before the Enter is replaced as a word is corrected: the keys of it still down go up first.
#[test]
fn an_abbreviation_before_a_kept_enter_goes_in_before_it() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    fake.with(|state| state.user(true, A, false));
    assert!(entered(&fake, &backend, &heard).deferred);
    window(&fake);
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(backend.inject_text_expansion(expansion(1, "a", None, &[], false)), Ok(0));
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(backend.complete_action(true), Ok(1));
    assert_eq!(window(&fake), [(false, A), (true, BACKSPACE), (false, BACKSPACE), (true, A), (false, A), (true, RETURN)]);
}

/// The engine drops an Enter whose correction failed as it was typed, or one that answered a question of KeySwitch's own: the
/// window gets the keys behind it alone, and the engine hears of the release that will never come.
#[test]
fn an_enter_the_engine_drops_goes_nowhere() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    assert!(entered(&fake, &backend, &heard).deferred);
    fake.with(|state| {
        state.user(false, RETURN, false);
        state.user(true, A, false);
        state.user(false, A, false);
    });
    assert_eq!(backend.complete_action(false), Ok(2));
    assert_eq!(window(&fake), [(true, A), (false, A)]);
    let release = lock(&heard).pop().expect("the release");
    assert_eq!((release.keycode, release.pressed, release.deferred), (u32::from(RETURN), false, false));
    assert_eq!(backend.complete_action(true), Ok(0), "answered once");
}

/// An Enter pressed for one window is not given to another that came to the front before it was answered.
#[test]
fn an_enter_is_not_given_to_a_window_it_was_not_pressed_for() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    assert!(entered(&fake, &backend, &heard).deferred);
    fake.with(|state| {
        state.focus = Some(400);
        state.user(true, A, false);
    });
    assert_eq!(backend.complete_action(true), Err(failed("Enter не передан: место ввода изменилось")));
    assert_eq!(window(&fake), [(true, A)], "the keys behind it are typed as before");
    assert!(!lock(&heard).pop().expect("the release").pressed);
    until(|| all_let_go(&fake, &backend));
    assert!(all_let_go(&fake, &backend));
}

/// The engine hangs: the watchdog gives the Enter and the keys behind it to the window as typed. A correction that comes
/// after that types nothing, and the late answer is no second Enter.
#[test]
fn an_enter_nobody_answers_goes_to_its_window_as_typed() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    *lock(&backend.shared.hold_watchdog) = Duration::from_millis(40);
    assert!(entered(&fake, &backend, &heard).deferred);
    fake.with(|state| {
        state.user(false, RETURN, false);
        state.user(true, A, false);
        state.user(false, A, false);
    });
    until(|| fake.with(|state| !state.taken_with_enter));
    until(|| !lock(&backend.shared.hold).taken_by_enter);
    assert_eq!(window(&fake), [(true, RETURN), (false, RETURN), (true, A), (false, A)]);
    let strokes = [stroke(false)];
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert!(backend.inject_correction(injection(&strokes, 1, None)).expect_err("too late").to_string().contains("сторожем"));
    assert!(backend.release_input().is_err());
    assert_eq!(backend.complete_action(true), Ok(0));
    assert!(window(&fake).is_empty());
    // One nobody answers at all ends its hold with the next Enter, which begins another.
    assert!(entered(&fake, &backend, &heard).deferred);
    until(|| fake.with(|state| !state.taken_with_enter));
    until(|| !lock(&backend.shared.hold).taken_by_enter);
    assert!(lock(&backend.shared.hold).broken);
    fake.with(|state| state.user(false, RETURN, false));
    *lock(&backend.shared.hold_watchdog) = Duration::from_secs(60);
    assert!(entered(&fake, &backend, &heard).deferred);
    assert!(!lock(&backend.shared.hold).broken);
    window(&fake);
    assert_eq!(backend.complete_action(true), Ok(1));
    assert_eq!(window(&fake), [(true, RETURN)]);
    // A hold no thread can look after is not kept: the Enter goes with it.
    fake.with(|state| state.user(false, RETURN, false));
    assert!(entered(&fake, &backend, &heard).deferred);
    window(&fake);
    assert!(backend.shared.unwatched_hold(&*fake, &io::Error::other("no threads")).to_string().contains("no threads"));
    assert_eq!(window(&fake), [(true, RETURN)]);
}

/// Enter pressed on another keyboard in the milliseconds in which a correction takes them: the correction is made, and the
/// hold goes on for the Enter with the watchdog it has.
#[test]
fn an_enter_pressed_as_a_correction_begins_waits_for_it() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    backend.want_enter(true);
    assert_eq!(backend.try_hold_input(), Ok(()));
    let generation = lock(&backend.shared.hold).generation;
    fake.with(|state| {
        state.enters.push_back(press(RETURN, false));
        state.user(true, V, false);
        state.user(false, V, false);
    });
    until(|| !lock(&heard).is_empty());
    let strokes = [stroke(false)];
    assert_eq!(backend.inject_correction(injection(&strokes, 1, None)), Ok(0));
    assert_eq!(backend.release_input(), Ok(0));
    assert!(!fake.calls().contains(&Call::LetKeyboardsGo));
    window(&fake);
    assert_eq!(backend.complete_action(true), Ok(4));
    assert_eq!(window(&fake), [(true, RETURN), (true, V), (false, V), (false, RETURN)], "nobody has Return down: it goes up at the end");
    assert_eq!(lock(&backend.shared.hold).generation, generation);
}

/// Where the desktop switches the layout a correction takes a third of a second, and the Enter after the last word of a
/// message is pressed within it: it waits for its own correction as one pressed later does, and so does the Enter of the
/// message behind it. The keys between them reach the engine first.
#[test]
fn an_enter_pressed_while_a_correction_is_typed_is_kept_back_in_its_turn() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    backend.want_enter(true);
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        for (pressed, keycode) in [(true, A), (false, A), (true, RETURN), (false, RETURN), (true, V), (true, KP_ENTER), (false, V), (false, KP_ENTER), (true, A)] {
            state.user(pressed, keycode, false);
        }
    });
    window(&fake);
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(window(&fake), [(true, A), (false, A)]);
    let kept = lock(&heard).pop().expect("the first Enter");
    assert_eq!((kept.key_name.as_str(), kept.pressed, kept.deferred, kept.timestamp, kept.window), ("Return", true, true, 8, 300));
    assert!(fake.calls().contains(&Call::UngrabEnter) && !fake.calls().contains(&Call::LetKeyboardsGo), "{:?}", fake.calls());
    assert!(backend.complete_action(true).is_ok());
    assert_eq!(window(&fake), [(true, RETURN), (false, RETURN), (true, V)]);
    assert_eq!(lock(&heard).pop().expect("the second").key_name, "KP_Enter");
    assert!(!fake.calls().contains(&Call::LetKeyboardsGo));
    // Answered at last, or not at all: then the watchdog lets everything go, a third Enter too.
    fake.with(|state| {
        state.user(true, RETURN, false);
        state.user(false, RETURN, false);
    });
    backend.shared.give_up("nobody answers");
    assert_eq!(window(&fake), [(false, V), (true, KP_ENTER), (false, KP_ENTER), (true, A), (true, RETURN), (false, RETURN)]);
    assert_eq!(backend.complete_action(true), Ok(0));
    assert!(lock(&heard).is_empty() && all_let_go(&fake, &backend));
    // An Enter held on is one Enter; one with Alt is another command, and the window's.
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        for keycode in [ALT_L, RETURN] {
            state.user(true, keycode, false);
        }
        state.user(false, ALT_L, false);
        state.user(true, RETURN, true);
    });
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(window(&fake)[..2], [(true, ALT_L), (true, RETURN)]);
    assert!(lock(&heard).is_empty() && all_let_go(&fake, &backend));
}

/// Enter pressed on two keyboards at once: the second waits for the answer to the first.
#[test]
fn an_enter_on_another_keyboard_waits_behind_the_first() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    assert!(entered(&fake, &backend, &heard).deferred);
    backend.shared.enter_pressed(&*fake, press(KP_ENTER, false));
    assert!(lock(&heard).is_empty());
    window(&fake);
    assert_eq!(backend.complete_action(true), Ok(1));
    assert_eq!(window(&fake), [(true, RETURN)]);
    assert_eq!(lock(&heard).pop().expect("the second").key_name, "KP_Enter");
    assert!(backend.complete_action(true).is_ok());
    assert_eq!(window(&fake)[0], (true, KP_ENTER));
    until(|| all_let_go(&fake, &backend));
    // The first is found among the keys of a correction, once the other has begun a hold of its own.
    lock(&heard).clear();
    assert_eq!(backend.try_hold_input(), Ok(()));
    fake.with(|state| {
        for (pressed, keycode) in [(false, RETURN), (true, RETURN), (false, RETURN)] {
            state.user(pressed, keycode, false);
        }
    });
    lock(&backend.shared.hold).guarded = false;
    backend.shared.enter_pressed(&*fake, press(KP_ENTER, false));
    assert_eq!(lock(&heard).pop().expect("the other").key_name, "KP_Enter");
    assert!(backend.shared.let_go(&*fake, None, Released::ToTheNextEnter).is_ok());
    assert!(lock(&heard).is_empty(), "it waits for the answer to the other");
    assert!(backend.complete_action(true).is_ok());
    assert_eq!(lock(&heard).pop().expect("the first").key_name, "Return");
    assert!(backend.complete_action(true).is_ok());
    assert!(all_let_go(&fake, &backend));
}

/// Enter pressed right as the keyboards go after a correction begins a hold of its own while the last one is still ending:
/// the end of that one lets go of nothing the Enter took, and what is typed behind the Enter waits for its answer.
#[test]
fn an_enter_pressed_as_a_hold_ends_begins_its_own() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    assert_eq!(backend.try_hold_input(), Ok(()));
    let (shared, server) = (backend.shared.clone(), fake.clone());
    fake.with(|state| {
        state.as_ungrabbed = Some(Box::new(move || {
            server.with(|state| {
                state.taken_with_enter = true;
                state.user(true, V, false);
            });
            shared.enter_pressed(&*server, press(RETURN, false));
        }));
    });
    assert_eq!(backend.release_input(), Ok(0));
    assert!(lock(&heard).pop().expect("the Enter").deferred);
    {
        let hold = lock(&backend.shared.hold);
        assert!(hold.guarded && hold.grabbed && hold.taken_by_enter && hold.enter.is_some());
    }
    assert!(window(&fake).is_empty() && fake.with(|state| state.taken_with_enter), "the letter waits behind the Enter");
    assert!(backend.complete_action(true).is_ok());
    assert_eq!(window(&fake)[..2], [(true, RETURN), (true, V)]);
    assert!(all_let_go(&fake, &backend));
}

/// A server with no keyboard to give, or without XInput 2, a screen that is locked, a capture that is over: the Enter is the
/// window's, as it was.
#[test]
fn an_enter_that_cannot_be_taken_is_the_windows() {
    let fake = Fake::new();
    let unopened = fake.backend();
    *lock(&unopened.shared.enter_grabbed) = true;
    unopened.want_enter(false);
    assert!(!*lock(&unopened.shared.enter_grabbed), "the server is gone, and the grab with it");
    unopened.shared.tell(KeyEvent::default());
    let backend = opened(&fake);
    backend.want_enter(true);
    assert!(fake.calls().is_empty(), "no capture, no Enter");
    backend.want_enter(false);
    let (backend, _heard) = listening(&fake);
    let grabs = |fake: &Fake| fake.calls().into_iter().filter(|call| matches!(call, Call::GrabEnter(_) | Call::UngrabEnter)).collect::<Vec<_>>();
    for (keyboards, error) in [(0, None), (1, Some("no XInput 2".to_owned()))] {
        fake.with(|state| (state.keyboards, state.grab_error) = (keyboards, error));
        backend.want_enter(true);
        assert!(!*lock(&backend.shared.enter_grabbed));
        assert!(lock(&backend.shared.enter_thread).is_none(), "nothing to wait for");
    }
    fake.with(|state| {
        (state.keyboards, state.grab_error) = (1, None);
        state.calls.clear();
        state.missing_keysyms.push(KP_ENTER_KEYSYM);
    });
    backend.want_enter(true);
    backend.want_enter(true);
    assert_eq!(grabs(&fake), [Call::GrabEnter(vec![RETURN])], "once, and never key 0: that would be every key");
    // The Enter after a password belongs to the lock screen, whatever the engine asks for.
    backend.screen_locked(true);
    backend.want_enter(true);
    assert_eq!(grabs(&fake), [Call::GrabEnter(vec![RETURN]), Call::UngrabEnter]);
    backend.screen_locked(false);
    fake.with(|state| state.missing_keysyms.clear());
    backend.want_enter(true);
    assert_eq!(grabs(&fake)[2..], [Call::GrabEnter(vec![RETURN, KP_ENTER])]);
    // So does the one after a password the desktop's shell asks for.
    backend.field_hidden(true);
    backend.want_enter(true);
    assert_eq!(grabs(&fake)[3..], [Call::UngrabEnter]);
    backend.field_hidden(false);
    fake.with(|state| state.calls.clear());
    backend.want_enter(true);
    assert_eq!(grabs(&fake), [Call::GrabEnter(vec![RETURN, KP_ENTER])]);
    backend.want_enter(false);
    backend.want_enter(false);
    assert_eq!(grabs(&fake)[1..], [Call::UngrabEnter]);
}

/// The thread that waits for an Enter ends with its connection and begins again with the next one asked for; the end of the
/// capture ends it and gives a kept Enter to its window.
#[test]
fn the_end_of_the_capture_gives_a_kept_enter_to_its_window() {
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    backend.want_enter(true);
    until(|| fake.with(|state| state.enter_waits == 1));
    fake.with(|state| state.enter_lost = true);
    until(|| !*lock(&backend.shared.enter_grabbed));
    assert!(!*lock(&backend.shared.enter_grabbed), "the grab went with the connection");
    until(|| lock(&backend.shared.enter_thread).as_ref().is_some_and(|ended| ended.is_set()));
    fake.with(|state| state.enter_lost = false);
    assert!(entered(&fake, &backend, &heard).deferred);
    backend.stop();
    assert_eq!(window(&fake), [(true, RETURN)]);
    assert!(all_let_go(&fake, &backend));
    assert!(lock(&backend.shared.enter_thread).is_none() && fake.with(|state| state.enter_waits == 0));
    // XTest that refuses the key is for the log: the keyboards go all the same, and the thread ends.
    let fake = Fake::new();
    let (backend, heard) = listening(&fake);
    assert!(entered(&fake, &backend, &heard).deferred);
    fake.with(|state| state.fail_fake = Some(state.fakes_seen));
    backend.close();
    assert!(all_let_go(&fake, &backend) && fake.with(|state| state.enter_waits == 0));
    assert_eq!(expected_len(&backend), 0);
}

/// A desktop that answers on its `answers`-th question.
struct Late {
    answers: usize,
    asked: Mutex<Vec<bool>>,
}

impl DesktopLayouts for Late {
    fn activate(&self, _group: u8) -> bool {
        false
    }
    fn answers(&self, may_enable: bool) -> bool {
        let mut asked = lock(&self.asked);
        asked.push(may_enable);
        asked.len() >= self.answers
    }
}

#[test]
fn a_desktop_is_used_once_it_answers_turned_on_eagerly_first_and_then_only_looked_for() {
    let fake = Fake::new();
    let backend = Arc::new(opened(&fake));
    let late = Arc::new(Late { answers: 4, asked: Mutex::new(Vec::new()) });
    let gap = Duration::from_millis(1);
    attach_when_answering(&Arc::downgrade(&backend), late.clone(), 2, gap, gap);
    assert_eq!(*lock(&late.asked), vec![true, true, false, false], "what the user turned off later is left off");
    assert!(backend.shared.desktop().is_some());
    // A desktop that answers at once is used at once; a backend gone is not waited for.
    let backend = Arc::new(opened(&fake));
    let at_once = Arc::new(Late { answers: 1, asked: Mutex::new(Vec::new()) });
    attach_when_answering(&Arc::downgrade(&backend), at_once.clone(), 2, gap, gap);
    assert!(backend.shared.desktop().is_some());
    let gone = Arc::downgrade(&Arc::new(opened(&fake)));
    let never = Arc::new(Late { answers: usize::MAX, asked: Mutex::new(Vec::new()) });
    attach_when_answering(&gone, never.clone(), 2, gap, gap);
    assert!(lock(&never.asked).is_empty());
    // The desktop of the tests answers as any desktop without such a question does.
    let (_backend, desktop) = with_desktop(&fake, true, true);
    assert!(desktop.answers(true));
}

#[test]
fn a_selection_the_field_writes_is_not_written_once_input_came_past_the_hold() {
    let fake = Fake::new();
    let writes = Arc::new(AtomicU64::new(0));
    let backend = counted_selection_backend(&fake, Some(true), writes.clone(), Writing::default());
    backend.pace_for_input_method(|variable: &str| (variable == "GTK_IM_MODULE").then(|| "ibus".to_owned()));
    let selected = backend.read_selection("app", 5).expect("selected");
    assert_eq!(backend.try_hold_input(), Ok(()));
    backend.shared.user_input.fetch_add(1, Ordering::SeqCst);
    let refused = backend.replace_selection(&selected, "привет", None).expect_err("input came past the hold");
    assert!(format!("{refused:?}").contains("нельзя придержать"), "{refused:?}");
    assert_eq!(writes.load(Ordering::SeqCst), 0, "the field was not asked to write");
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(backend.try_hold_input(), Ok(()));
    assert_eq!(backend.replace_selection(&selected, "привет", None), Ok(true));
    assert_eq!(writes.load(Ordering::SeqCst), 1);
    assert_eq!(backend.release_input(), Ok(0));
    // A field that cannot write it while input comes past the hold: nothing is typed over the selection either.
    let writing = Writing::default();
    let typed = counted_selection_backend(&fake, None, Arc::new(AtomicU64::new(0)), writing.clone());
    typed.pace_for_input_method(|variable: &str| (variable == "GTK_IM_MODULE").then(|| "ibus".to_owned()));
    let selected = typed.read_selection("app", 5).expect("selected");
    *lock(&writing) = Some(typed.shared.clone());
    assert_eq!(typed.try_hold_input(), Ok(()));
    fake.with(|state| state.calls.clear());
    assert!(format!("{:?}", typed.replace_selection(&selected, "a", None)).contains("нельзя придержать"));
    assert!(typing(&fake).is_empty());
    assert_eq!(typed.release_input(), Ok(0));
}

#[test]
fn a_session_whose_desktop_keeps_the_layout_reads_the_group_of_a_key_from_the_server() {
    let fake = Fake::new();
    let (backend, _desktop) = with_desktop(&fake, true, true);
    // Recorded while the desktop froze the keyboard, the key says group 0; the server shows group 1.
    fake.with(|state| state.group = 1);
    let event = backend.shared.decode_event(&*fake, &payload(2, A, 0, 1)).expect("a key");
    assert_eq!((event.group, event.character.as_str(), event.state >> 13), (1, "ф", 1));
    // A server that does not answer leaves the key's own group, and so does a session without such a desktop.
    fake.with(|state| state.no_keyboard_state = true);
    assert_eq!(backend.shared.decode_event(&*fake, &payload(2, A, 0, 1)).expect("a key").group, 0);
    fake.with(|state| state.no_keyboard_state = false);
    assert_eq!(opened(&fake).shared.decode_event(&*fake, &payload(2, A, 0, 1)).expect("a key").group, 0);
}

#[test]
fn a_marker_comes_back_through_the_record_stream_or_is_not_waited_for_long() {
    let fake = Fake::new();
    let backend = opened(&fake);
    // No stream runs: no marker is sent.
    backend.shared.record_barrier(&*fake);
    assert!(!fake.calls().iter().any(|call| matches!(call, Call::Marker(_))));
    let (backend, _seen) = held(&fake);
    fake.with(|state| state.echo_markers = false);
    let started = Instant::now();
    backend.shared.record_barrier(&*fake);
    assert!(started.elapsed() >= Duration::from_millis(RECORD_MARKER_WAIT_MS), "a marker that does not come back is waited for");
    // A later marker came back first (another thread's barrier): the keys before this one are in, and it is not waited for,
    // across the wrap of the numbers too.
    for sent in [5, u32::MAX] {
        {
            let mut markers = lock(&backend.shared.markers);
            markers.sent = sent;
            markers.seen = sent.wrapping_add(3);
        }
        let started = Instant::now();
        backend.shared.record_barrier(&*fake);
        assert!(started.elapsed() < Duration::from_millis(RECORD_MARKER_WAIT_MS), "overtaken after {sent}");
    }
    // The markers of the control connection are read from its requests; another client's are not.
    let shared = &backend.shared;
    let mut other = vec![1, 0];
    other.extend(3u16.to_ne_bytes());
    other.extend([0; 8]);
    let mut marker = vec![X11_NO_OPERATION_OPCODE, 0];
    marker.extend(2u16.to_ne_bytes());
    marker.extend(7u32.to_ne_bytes());
    let mut data = other.clone();
    data.extend(&marker);
    // A header that counts no units still moves on, and a marker cut short is none.
    data.extend([X11_NO_OPERATION_OPCODE, 0, 0, 0]);
    data.extend([X11_NO_OPERATION_OPCODE, 0, 2, 0]);
    shared.handle_record_data(&*fake, RecordChunk { category: XRECORD_FROM_CLIENT, client_swapped: false, client: MARKER_CLIENT + 1, data: marker.clone() });
    assert_ne!(lock(&shared.markers).seen, 7);
    shared.handle_record_data(&*fake, RecordChunk { category: XRECORD_FROM_CLIENT, client_swapped: false, client: MARKER_CLIENT, data });
    assert_eq!(lock(&shared.markers).seen, 7);
    shared.handle_record_data(&*fake, RecordChunk { category: XRECORD_FROM_CLIENT, client_swapped: false, client: MARKER_CLIENT, data: other });
    assert_eq!(lock(&shared.markers).seen, 7, "no marker in it");
}

#[test]
fn keys_and_clicks_of_the_user_are_counted_and_the_backends_own_and_the_wheel_are_not() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let shared = &backend.shared;
    let count = || shared.user_input.load(Ordering::SeqCst);
    let _ = shared.decode_event(&*fake, &payload(2, A, 0, 1));
    let _ = shared.decode_event(&*fake, &payload(3, A, 0, 2));
    let _ = shared.decode_event(&*fake, &payload(4, 1, 0, 3));
    let _ = shared.decode_event(&*fake, &payload(4, 4, 0, 4));
    assert_eq!(count(), 2);
    // BackSpace and a key that moves the caret edit; a key of no character and no such name (Pause, a modifier) does not.
    let _ = shared.decode_event(&*fake, &payload(2, BACKSPACE, 0, 6));
    let _ = shared.decode_event(&*fake, &payload(2, LEFT, 0, 7));
    let _ = shared.decode_event(&*fake, &payload(2, SHIFT_L, 0, 8));
    let _ = shared.decode_event(&*fake, &payload(2, 99, 0, 9));
    assert_eq!(count(), 4);
    shared.expect(&[&[(true, A)]]);
    let _ = shared.decode_event(&*fake, &payload(2, A, 0, 5));
    assert_eq!(count(), 4, "the backend's own key");
}

#[test]
fn keys_still_expected_are_waited_for_again_after_a_switch_through_the_desktop() {
    let fake = Fake::new();
    let backend = opened(&fake);
    let shared = &backend.shared;
    shared.expect(&[&[(true, A)]]);
    lock(&shared.expected).deadline = Instant::now();
    shared.rearm_expected();
    let left = lock(&shared.expected).deadline.saturating_duration_since(Instant::now());
    assert!(left > Duration::from_secs_f64(MIN_INJECTION_DEADLINE_SECONDS) / 2, "{left:?}");
    // A desktop that refuses the group re-arms them too, before XKB is locked.
    let (backend, _desktop) = with_desktop(&fake, false, false);
    backend.shared.expect(&[&[(true, A)]]);
    lock(&backend.shared.expected).deadline = Instant::now();
    assert!(backend.switch_group(1).is_ok());
    assert!(lock(&backend.shared.expected).deadline > Instant::now());
}

#[test]
fn gnome_shell_is_known_by_its_name_and_its_sources_give_the_groups() {
    assert!(is_gnome_shell_desktop("GNOME"));
    assert!(is_gnome_shell_desktop("ubuntu:GNOME"));
    assert!(is_gnome_shell_desktop("GNOME-Classic:gnome"));
    assert!(!is_gnome_shell_desktop("GNOME-Flashback:GNOME"), "Flashback runs without the Shell");
    assert!(!is_gnome_shell_desktop("X-Cinnamon"));
    assert_eq!(gnome_source_for_group(2, 1), Some(1));
    assert_eq!(gnome_source_for_group(2, 2), None, "no third source");
    assert_eq!(gnome_source_for_group(GNOME_LAYOUTS_PER_KEYMAP + 1, 0), None, "more layouts than one keymap holds");
}
