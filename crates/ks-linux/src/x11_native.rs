//! The X server reached with `x11rb`: the Python's ctypes calls into libX11, libXtst and libxkbcommon, spoken as protocol.
//!
//! Two connections are opened, as the Python opens two displays: the control connection sends requests, and the data
//! connection only receives the RECORD stream (a blocked read on it must not hold the control one). A third one, opened on
//! the first hold, grabs the physical keyboards and receives their keys meanwhile; a fourth, opened with the first Enter
//! wanted, grabs that key and the keyboards behind it, so that a thread may wait for its events alone. Every call that can
//! fail returns the failure as a value; nothing here panics on a server's answer.

use ks_cast::To as _;
use std::io::IoSlice;
use std::sync::{Arc, Mutex, PoisonError};

use x11rb::connection::{Connection, RequestConnection as _};
use x11rb::errors::ReplyError;
use x11rb::protocol::Event;
use x11rb::protocol::record::{self, ConnectionExt as _};
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{self, AtomEnum, ConnectionExt as _};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use crate::constants::{
    BITS_PER_BYTE, X11_BUTTON_PRESS, X11_KEY_PRESS, X11_KEY_RELEASE, X11_LOCK_MODIFIER, X11_MARKER_BYTES,
    X11_NO_OPERATION_OPCODE, X11_NUM_LOCK_MODIFIER, X11_REQUEST_HEADER_BYTES, X11_REQUEST_UNIT_BYTES, XINPUT_MAJOR_VERSION,
    XINPUT_ANY_MODIFIER, XINPUT_MINOR_VERSION, XKB_USE_CORE_KBD, XRECORD_ALL_CLIENTS, XTEST_DEVICE_NAME_MARK,
};
use crate::x11_backend::{HeldKey, RecordChunk, X11Api, X11Error, XkbState};
use crate::xkb_keymap::{KeyMap, KeySyms, KeyType, TypeEntry};

/// Opens the display named by `DISPLAY`, twice, and checks that XKB answers.
pub fn connect() -> Result<Arc<dyn X11Api>, X11Error> {
    let display = std::env::var("DISPLAY").unwrap_or_default();
    if display.is_empty() {
        return Err(X11Error::Failed("Переменная DISPLAY не задана".to_owned()));
    }
    let open = || RustConnection::connect(Some(&display));
    let (Ok((control, screen)), Ok((record, _))) = (open(), open()) else {
        return Err(X11Error::Failed(format!("Не удалось открыть X11 display {display}")));
    };
    let unavailable = || X11Error::Failed("Расширение XKB недоступно или несовместимо".to_owned());
    let used = control.xkb_use_extension(1, 0).map_err(|_| unavailable())?.reply().map_err(|_| unavailable())?;
    if !used.supported {
        return Err(unavailable());
    }
    // A change of the keyboard map makes the cached one stale (libX11 refreshes its own the same way). `MapNotify` is chosen
    // by the parts of the map: asked for with none, it never came, and the keys `xmodmap` moved were read as before it.
    let parts = xkb::MapPart::KEY_TYPES | xkb::MapPart::KEY_SYMS;
    let selected = control
        .xkb_select_events(
        XKB_USE_CORE_KBD,
        0u16.into(),
        xkb::EventType::NEW_KEYBOARD_NOTIFY | xkb::EventType::MAP_NOTIFY,
        parts,
        parts,
        &xkb::SelectEventsAux::default(),
    )
        .is_ok();
    if !selected {
        return Err(unavailable());
    }
    Ok(Arc::new(XcbApi {
        control,
        record,
        screen,
        display,
        xkb_version: format!("{}.{}", used.server_major, used.server_minor),
        keymap: Mutex::new(None),
        pid_atom: Mutex::new(None),
        grab: Mutex::new(None),
        enter: Mutex::new(None),
        key_grab: Mutex::new(None),
    }))
}

/// The connection that grabs the physical keyboards, and the devices it holds.
struct Grab {
    connection: RustConnection,
    root: u32,
    devices: Mutex<Vec<u16>>,
}

/// The connection that grabs Enter (`grab_enter`), and the keyboards from an Enter to its answer.
struct EnterGrab {
    grab: Grab,
    /// The keycodes grabbed and the keyboards they are grabbed on.
    keys: Mutex<(Vec<u8>, Vec<u16>)>,
    /// A window of its own, never shown, for the message that ends the wait (`end_enter_wait`).
    window: u32,
}

impl Grab {
    /// Opens the display once more and announces XInput 2, without which the server sends no XI2 events.
    fn open(display: &str, screen: usize) -> Result<Grab, String> {
        let (connection, _) = RustConnection::connect(Some(display)).map_err(|error| error.to_string())?;
        let version = connection
            .xinput_xi_query_version(XINPUT_MAJOR_VERSION, XINPUT_MINOR_VERSION)
            .map_err(|error| error.to_string())?
            .reply()
            .map_err(|error| error.to_string())?;
        if (version.major_version, version.minor_version) < (XINPUT_MAJOR_VERSION, 0) {
            return Err(format!("XInput {}.{} без XI2", version.major_version, version.minor_version));
        }
        let root = connection.setup().roots.get(screen).map_or(0, |screen| screen.root);
        Ok(Grab { connection, root, devices: Mutex::new(Vec::new()) })
    }

    /// A round trip: every event the server sent before it is in the connection's queue after it. False on a connection
    /// that failed.
    fn sync(&self) -> bool {
        self.connection.get_input_focus().is_ok_and(|cookie| cookie.reply().is_ok())
    }

    /// The slave keyboards of real devices: every one but the XTest one.
    fn keyboards(&self) -> Result<Vec<u16>, String> {
        let devices = self.connection.xinput_xi_query_device(xinput::Device::ALL).map_err(|error| error.to_string())?.reply().map_err(|error| error.to_string())?;
        Ok(devices
            .infos
            .into_iter()
            .filter(|device| {
                device.type_ == xinput::DeviceType::SLAVE_KEYBOARD && device.enabled && !String::from_utf8_lossy(&device.name).contains(XTEST_DEVICE_NAME_MARK)
            })
            .map(|device| device.deviceid)
            .collect())
    }

    /// Grabs every physical keyboard. An error is one of the connection: the caller closes it, and the server lets go of
    /// whatever it had taken.
    fn take(&self) -> Result<usize, String> {
        self.take_devices(self.keyboards()?)
    }

    /// Grabs these keyboards. Every request goes before the first answer is read: one round trip for all of them.
    fn take_devices(&self, devices: Vec<u16>) -> Result<usize, String> {
        let mask = key_events();
        let mut cookies = Vec::new();
        for device in devices {
            let cookie = self.connection.xinput_xi_grab_device(
                self.root,
                x11rb::CURRENT_TIME,
                x11rb::NONE,
                device,
                xproto::GrabMode::ASYNC,
                xproto::GrabMode::ASYNC,
                xinput::GrabOwner::NO_OWNER,
                &mask,
            );
            cookies.push((device, cookie.map_err(|error| error.to_string())?));
        }
        let mut taken = locked(&self.devices);
        for (device, cookie) in cookies {
            // A keyboard another client holds (`AlreadyGrabbed`) is left with it.
            if cookie.reply().map_err(|error| error.to_string())?.status == xproto::GrabStatus::SUCCESS {
                taken.push(device);
            }
        }
        Ok(taken.len())
    }

    /// The keys the keyboards taken sent so far, in order, after a round trip; None on a connection that failed.
    fn keys(&self) -> Option<Vec<HeldKey>> {
        if !self.sync() {
            return None;
        }
        let mut keys = Vec::new();
        while let Ok(Some(event)) = self.connection.poll_for_event() {
            if let Event::XinputKeyPress(event) = event {
                keys.push(held_key(true, &event));
            } else if let Event::XinputKeyRelease(event) = event {
                keys.push(held_key(false, &event));
            }
        }
        Some(keys)
    }

    /// Lets go of the keyboards taken; false on a connection that failed.
    fn let_go(&self) -> bool {
        for device in std::mem::take(&mut *locked(&self.devices)) {
            let _ = self.connection.xinput_xi_ungrab_device(x11rb::CURRENT_TIME, device);
        }
        self.sync()
    }

    /// The keys the physical keyboards have down, by `QueryDeviceState` of XInput 1.
    fn physical_keys(&self, taken_by_enter: Vec<u16>) -> Option<Vec<u8>> {
        let mut cookies = Vec::new();
        // The keyboards KeySwitch has grabbed float meanwhile, and are no slave keyboards to `keyboards`.
        let taken = locked(&self.devices).clone();
        let devices = self.keyboards().ok()?.into_iter().chain(taken).chain(taken_by_enter);
        // XInput 1 names a device by a byte; a keyboard past it cannot be asked.
        for device in devices.filter_map(|device| u8::try_from(device).ok()) {
            cookies.push(self.connection.xinput_query_device_state(device).ok()?);
        }
        let mut down = Vec::new();
        for cookie in cookies {
            for class in cookie.reply().ok()?.classes {
                if let xinput::InputStateData::Key(state) = class.data {
                    for keycode in keys_in(&state.keys) {
                        if !down.contains(&keycode) {
                            down.push(keycode);
                        }
                    }
                }
            }
        }
        Some(down)
    }
}

impl EnterGrab {
    fn open(display: &str, screen: usize) -> Result<EnterGrab, String> {
        let grab = Grab::open(display, screen)?;
        let window = grab.connection.generate_id().map_err(|error| error.to_string())?;
        let (depth, border, visual) = (0, 0, x11rb::COPY_FROM_PARENT);
        let aux = xproto::CreateWindowAux::new();
        grab.connection
            .create_window(depth, window, grab.root, 0, 0, 1, 1, border, xproto::WindowClass::INPUT_ONLY, visual, &aux)
            .map_err(|error| error.to_string())?;
        Ok(EnterGrab { grab, keys: Mutex::new((Vec::new(), Vec::new())), window })
    }

    /// Asks for `keycodes` on every physical keyboard, with each of the core `modifiers`, whatever Caps Lock and Num Lock are:
    /// they are modifiers of the state too, and a grab names each way they may stand.
    fn ask(&self, keycodes: &[u8], modifiers: &[u16]) -> Result<usize, String> {
        let locks = [0, X11_LOCK_MODIFIER, X11_NUM_LOCK_MODIFIER, X11_LOCK_MODIFIER | X11_NUM_LOCK_MODIFIER];
        let states: Vec<u32> = modifiers.iter().flat_map(|held| locks.map(|lock| u32::from(held | lock))).collect();
        let keyboards = self.grab.keyboards()?;
        let mut cookies = Vec::new();
        for device in &keyboards {
            for keycode in keycodes {
                let cookie = self.grab.connection.xinput_xi_passive_grab_device(
                    x11rb::CURRENT_TIME,
                    self.grab.root,
                    x11rb::NONE,
                    u32::from(*keycode),
                    *device,
                    xinput::GrabType::KEYCODE,
                    xinput::GrabMode22::ASYNC,
                    xproto::GrabMode::ASYNC,
                    xinput::GrabOwner::NO_OWNER,
                    &key_events(),
                    &states,
                );
                cookies.push(cookie.map_err(|error| error.to_string())?);
            }
        }
        for cookie in cookies {
            // A chord another client has grabbed on the keyboard, or a keyboard unplugged meanwhile, goes where it went before.
            if let Err(ReplyError::ConnectionError(error)) = cookie.reply() {
                return Err(error.to_string());
            }
        }
        let asked = keyboards.len();
        *locked(&self.keys) = (keycodes.to_vec(), keyboards);
        Ok(asked)
    }

    fn ask_no_more(&self) {
        let (keycodes, keyboards) = std::mem::take(&mut *locked(&self.keys));
        for device in keyboards {
            for keycode in &keycodes {
                let _ = self.grab.connection.xinput_xi_passive_ungrab_device(self.grab.root, u32::from(*keycode), device, xinput::GrabType::KEYCODE, &[XINPUT_ANY_MODIFIER]);
            }
        }
        let _ = self.grab.connection.flush();
    }

    /// The next Enter, with the keyboards taken: its own first, which the grab of the key gives only until the key comes up.
    fn next(&self) -> Result<Option<xinput::KeyPressEvent>, String> {
        loop {
            let event = self.grab.connection.wait_for_event().map_err(|error| error.to_string())?;
            if let Event::XinputKeyPress(event) = event {
                self.grab.take_devices(vec![event.deviceid])?;
                self.grab.take()?;
                return Ok(Some(event));
            }
            if matches!(event, Event::ClientMessage(_)) {
                return Ok(None);
            }
        }
    }
}

pub struct XcbApi {
    control: RustConnection,
    record: RustConnection,
    screen: usize,
    display: String,
    xkb_version: String,
    keymap: Mutex<Option<Arc<KeyMap>>>,
    pid_atom: Mutex<Option<u32>>,
    grab: Mutex<Option<Grab>>,
    /// The connection that grabs Enter, opened the first time it is wanted.
    enter: Mutex<Option<Arc<EnterGrab>>>,
    /// The connection that grabs Tab while the text of an abbreviation is shown (`grab_key`), opened the first time.
    key_grab: Mutex<Option<RustConnection>>,
}

/// A key of a grabbed keyboard; the keycodes of the server fit a byte.
fn held_key(pressed: bool, event: &xinput::KeyPressEvent) -> HeldKey {
    HeldKey { pressed, keycode: event.detail.low::<u8>(), repeat: event.flags.contains(xinput::KeyEventFlags::KEY_REPEAT), time: event.time }
}

/// The events of a grabbed keyboard, as XInput 2 masks them.
fn key_events() -> [u32; 1] {
    [u32::from(xinput::XIEventMask::KEY_PRESS | xinput::XIEventMask::KEY_RELEASE)]
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl XcbApi {
    fn root_window(&self) -> u32 {
        self.control.setup().roots.get(self.screen).map_or(0, |screen| screen.root)
    }

    /// The keyboard map, read again after the server announced a change.
    fn keymap(&self) -> Option<Arc<KeyMap>> {
        let mut stale = false;
        while let Ok(Some(_event)) = self.control.poll_for_event() {
            stale = true;
        }
        let mut cached = locked(&self.keymap);
        if stale {
            *cached = None;
        }
        if cached.is_none() {
            *cached = self.read_keymap().map(Arc::new);
        }
        cached.clone()
    }

    fn read_keymap(&self) -> Option<KeyMap> {
        let setup = self.control.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let device = XKB_USE_CORE_KBD;
        let count = self
            .control
            .xkb_get_map(device, xkb::MapPart::KEY_TYPES, 0u16.into(), 0, 0, min, 0, 0, 0, 0, 0, 0u16.into(), 0, 0, 0, 0, 0, 0)
            .ok()?
            .reply()
            .ok()?
            .total_types;
        let parts = xkb::MapPart::KEY_TYPES | xkb::MapPart::KEY_SYMS;
        let reply = self
            .control
            .xkb_get_map(device, parts, 0u16.into(), 0, count, min, max - min + 1, 0, 0, 0, 0, 0u16.into(), 0, 0, 0, 0, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let types = reply
            .map
            .types_rtrn?
            .into_iter()
            .map(|key_type| KeyType {
                mods_mask: u16::from(key_type.mods_mask).low::<u8>(),
                num_levels: key_type.num_levels,
                entries: key_type
                    .map
                    .iter()
                    .map(|entry| TypeEntry { active: entry.active, mods_mask: u16::from(entry.mods_mask).low::<u8>(), level: entry.level })
                    .collect(),
            })
            .collect();
        let keys = reply
            .map
            .syms_rtrn?
            .into_iter()
            .map(|map| KeySyms { kt_index: map.kt_index, group_info: map.group_info, width: map.width, syms: map.syms })
            .collect();
        Some(KeyMap { min_keycode: min, max_keycode: max, types, keys })
    }

    /// The connection of the Enter, where it is opened and `asked` for.
    fn enter_grab(&self, asked: bool) -> Option<Arc<EnterGrab>> {
        locked(&self.enter).clone().filter(|_| asked)
    }

    /// The connection of the Enter failed: the server lets go of what it took, and the next Enter wanted opens another.
    fn forget_enter(&self, failed: &Arc<EnterGrab>) {
        locked(&self.enter).take_if(|enter| Arc::ptr_eq(enter, failed));
    }

    fn pid_atom(&self) -> u32 {
        let mut atom = locked(&self.pid_atom);
        *atom.get_or_insert_with(|| {
            self.control
                .intern_atom(true, b"_NET_WM_PID")
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .map_or(0, |reply| reply.atom)
        })
    }
}

impl X11Api for XcbApi {
    fn xkb_version(&self) -> String {
        self.xkb_version.clone()
    }

    fn record_version(&self) -> Result<(u16, u16), String> {
        let reply = self.control.record_query_version(1, 13).map_err(|error| error.to_string())?.reply().map_err(|error| error.to_string())?;
        Ok((reply.major_version, reply.minor_version))
    }

    fn xtest_version(&self) -> Result<(u8, u16), String> {
        let reply = self.control.xtest_get_version(2, 2).map_err(|error| error.to_string())?.reply().map_err(|error| error.to_string())?;
        Ok((reply.major_version, reply.minor_version))
    }

    fn record_create_context(&self) -> Result<u32, String> {
        let context = self.control.generate_id().map_err(|error| error.to_string())?;
        // The backend's own `NoOperation` comes back as a marker after the keys before it (`record_barrier`).
        let range = record::Range {
            device_events: record::Range8 { first: X11_KEY_PRESS, last: X11_BUTTON_PRESS },
            core_requests: record::Range8 { first: X11_NO_OPERATION_OPCODE, last: X11_NO_OPERATION_OPCODE },
            ..record::Range::default()
        };
        self.control
            .record_create_context(context, 0, &[XRECORD_ALL_CLIENTS], &[range])
            .map_err(|error| error.to_string())?
            .check()
            .map_err(|error| error.to_string())?;
        Ok(context)
    }

    fn record_enable(&self, context: u32, sink: &mut dyn FnMut(RecordChunk)) -> Result<(), String> {
        for reply in self.record.record_enable_context(context).map_err(|error| error.to_string())? {
            let reply = reply.map_err(|error| error.to_string())?;
            sink(RecordChunk { category: reply.category, client_swapped: reply.client_swapped, client: reply.xid_base, data: reply.data });
        }
        Ok(())
    }

    fn record_disable(&self, context: u32) {
        let _ = self.control.record_disable_context(context);
        let _ = self.control.flush();
    }

    fn record_free(&self, context: u32) {
        let _ = self.control.record_free_context(context);
        let _ = self.control.flush();
    }

    fn sync(&self) {
        if let Ok(cookie) = self.control.get_input_focus() {
            let _ = cookie.reply();
        }
    }

    fn flush(&self) {
        let _ = self.control.flush();
    }

    fn keysym(&self, keycode: u8, group: u8, level: u8) -> u32 {
        self.keymap().map_or(0, |map| map.keysym(keycode, group, level))
    }

    fn lookup_keysym(&self, keycode: u8, state: u16) -> Option<u32> {
        self.keymap()?.lookup_keysym(keycode, state)
    }

    fn keycode_for_keysym(&self, keysym: u32) -> u8 {
        self.keymap().map_or(0, |map| map.keycode_for_keysym(keysym))
    }

    fn xkb_state(&self) -> Option<XkbState> {
        let reply = self.control.xkb_get_state(XKB_USE_CORE_KBD).ok()?.reply().ok()?;
        let [mods, locked_mods] = [reply.mods, reply.locked_mods].map(|mods| u16::from(mods).low::<u8>());
        Some(XkbState { group: u8::from(reply.group), mods, locked_mods })
    }

    fn lock_group(&self, group: u8) -> bool {
        self.control
            .xkb_latch_lock_state(XKB_USE_CORE_KBD, 0u16.into(), 0u16.into(), true, xkb::Group::from(group), 0u16.into(), false, 0)
            .is_ok()
    }

    fn fake_key(&self, pressed: bool, keycode: u8) -> bool {
        let kind = if pressed { X11_KEY_PRESS } else { X11_KEY_RELEASE };
        self.control.xtest_fake_input(kind, keycode, 0, 0, 0, 0, 0).is_ok()
    }

    fn grab_control(&self, impervious: bool) {
        let _ = self.control.xtest_grab_control(impervious);
    }

    fn grab_server(&self, taken: bool) {
        let _ = if taken { self.control.grab_server() } else { self.control.ungrab_server() };
        let _ = self.control.flush();
    }

    fn input_focus(&self) -> Option<u32> {
        Some(self.control.get_input_focus().ok()?.reply().ok()?.focus)
    }

    fn pointer(&self) -> Option<(i32, i32)> {
        let reply = self.control.query_pointer(self.root_window()).ok()?.reply().ok()?;
        reply.same_screen.then_some((i32::from(reply.root_x), i32::from(reply.root_y)))
    }

    fn parent_window(&self, window: u32) -> Option<u32> {
        Some(self.control.query_tree(window).ok()?.reply().ok()?.parent)
    }

    fn window_pid(&self, window: u32) -> u32 {
        let atom = self.pid_atom();
        if atom == 0 {
            return 0;
        }
        let Some(reply) = self.control.get_property(false, window, atom, AtomEnum::CARDINAL, 0, 1).ok().and_then(|cookie| cookie.reply().ok()) else {
            return 0;
        };
        match reply.value.get(..4) {
            Some(bytes) if reply.format == 32 && reply.value_len >= 1 => u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            _ => 0,
        }
    }

    fn class_hint(&self, window: u32) -> Option<(String, String)> {
        let reply = self.control.get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256).ok()?.reply().ok()?;
        if reply.type_ != u32::from(AtomEnum::STRING) || reply.format != 8 || reply.value.is_empty() {
            return None;
        }
        let mut parts = reply.value.split(|byte| *byte == 0);
        let resource_name = String::from_utf8_lossy(parts.next().unwrap_or_default()).into_owned();
        let class_name = String::from_utf8_lossy(parts.next().unwrap_or_default()).into_owned();
        Some((resource_name, class_name))
    }

    fn set_input_focus(&self, window: u32) {
        let _ = self.control.set_input_focus(xproto::InputFocus::PARENT, window, 0u32);
    }

    fn move_raise(&self, window: u32, x: i32, y: i32) {
        let aux = xproto::ConfigureWindowAux::new().x(x).y(y).stack_mode(xproto::StackMode::ABOVE);
        let _ = self.control.configure_window(window, &aux);
    }

    fn grab_keyboards(&self) -> Result<usize, String> {
        let mut grab = locked(&self.grab);
        if grab.is_none() {
            *grab = Some(Grab::open(&self.display, self.screen)?);
        }
        let taken = grab.as_ref().expect("just opened").take();
        if taken.is_err() {
            // Closed, the connection lets go of what it took, and the next hold opens another.
            *grab = None;
        }
        taken
    }

    fn held_keys(&self, with_enter: bool) -> Vec<HeldKey> {
        let mut guard = locked(&self.grab);
        let held = guard.as_ref().map(Grab::keys);
        if matches!(held, Some(None)) {
            *guard = None;
        }
        // A keyboard is held by one connection alone, a correction's or the Enter's, and so are its keys.
        let mut keys = held.flatten().unwrap_or_default();
        keys.extend(self.enter_grab(with_enter).and_then(|enter| enter.grab.keys()).unwrap_or_default());
        keys
    }

    fn ungrab_keyboards(&self, with_enter: bool) {
        let mut guard = locked(&self.grab);
        if guard.as_ref().is_some_and(|grab| !grab.let_go()) {
            *guard = None;
        }
        if let Some(enter) = self.enter_grab(with_enter) {
            enter.grab.let_go();
        }
    }

    fn grab_enter(&self, keycodes: &[u8], modifiers: &[u16]) -> Result<usize, String> {
        let enter = {
            let mut enter = locked(&self.enter);
            match enter.as_ref() {
                Some(open) => open.clone(),
                None => enter.insert(Arc::new(EnterGrab::open(&self.display, self.screen)?)).clone(),
            }
        };
        enter.ask(keycodes, modifiers).inspect_err(|_| self.forget_enter(&enter))
    }

    fn ungrab_enter(&self) {
        if let Some(enter) = self.enter_grab(true) {
            enter.ask_no_more();
        }
    }

    fn wait_enter(&self) -> Option<HeldKey> {
        let enter = self.enter_grab(true)?;
        let event = enter.next().inspect_err(|_| self.forget_enter(&enter)).ok()??;
        Some(held_key(true, &event))
    }

    fn end_enter_wait(&self) {
        if let Some(enter) = self.enter_grab(true) {
            let message = xproto::ClientMessageEvent::new(32, enter.window, AtomEnum::ANY, [0; 5]);
            // With no mask the event goes to the client that made the window.
            let _ = self.control.send_event(false, enter.window, xproto::EventMask::NO_EVENT, message);
            let _ = self.control.flush();
        }
    }

    fn physical_keys_down(&self) -> Option<Vec<u8>> {
        let mut guard = locked(&self.grab);
        if guard.is_none() {
            *guard = Grab::open(&self.display, self.screen).ok();
        }
        let taken_by_enter = self.enter_grab(true).map_or_else(Vec::new, |enter| locked(&enter.grab.devices).clone());
        guard.as_ref()?.physical_keys(taken_by_enter)
    }

    fn send_marker(&self, marker: u32) {
        let units = ((X11_REQUEST_HEADER_BYTES + X11_MARKER_BYTES) / X11_REQUEST_UNIT_BYTES).low::<u16>().to_ne_bytes();
        let number = marker.to_ne_bytes();
        let request = [X11_NO_OPERATION_OPCODE, 0, units[0], units[1], number[0], number[1], number[2], number[3]];
        let _ = self.control.send_request_without_reply(&[IoSlice::new(&request)], Vec::new());
        // The server keeps what RECORD has to tell until it has something to send to any client, and a `NoOperation` is
        // answered with nothing: the marker lay there until the next key or the next redraw, 15 ms and more on a quiet
        // desktop. A request with a reply sends it off at once.
        self.sync();
    }

    fn marker_client(&self) -> u32 {
        self.control.setup().resource_id_base
    }

    fn keys_down(&self) -> Option<Vec<u8>> {
        let reply = self.control.query_keymap().ok()?.reply().ok()?;
        Some(keys_in(&reply.keys).collect())
    }

    fn grab_key(&self, keycode: u8, modifiers: u16) -> bool {
        let mut guard = locked(&self.key_grab);
        if guard.is_none() {
            *guard = RustConnection::connect(Some(&self.display)).ok().map(|(connection, _)| connection);
        }
        let Some(connection) = guard.as_ref() else { return false };
        let root = connection.setup().roots.get(self.screen).map_or(0, |screen| screen.root);
        // Caps Lock and Num Lock are modifiers of the state too: a grab names each way they may stand.
        let lock = xproto::ModMask::LOCK;
        let num_lock = xproto::ModMask::M2;
        let held = xproto::ModMask::from(modifiers);
        let grabbed = [xproto::ModMask::from(0u16), lock, num_lock, lock | num_lock].into_iter().all(|locks| {
            connection
                .grab_key(false, root, held | locks, keycode, xproto::GrabMode::ASYNC, xproto::GrabMode::ASYNC)
                .is_ok_and(|cookie| cookie.check().is_ok())
        });
        if !grabbed {
            let _ = connection.ungrab_key(keycode, root, xproto::ModMask::ANY);
            let _ = connection.flush();
        }
        grabbed
    }

    fn ungrab_key(&self, keycode: u8) {
        let guard = locked(&self.key_grab);
        let Some(connection) = guard.as_ref() else { return };
        let root = connection.setup().roots.get(self.screen).map_or(0, |screen| screen.root);
        let _ = connection.ungrab_key(keycode, root, xproto::ModMask::ANY);
        let _ = connection.ungrab_keyboard(x11rb::CURRENT_TIME);
        let _ = connection.get_input_focus().map(x11rb::cookie::Cookie::reply);
        // The presses the grab brought here are of no use: RECORD told of them.
        while let Ok(Some(_event)) = connection.poll_for_event() {}
    }

    fn end_key_grab(&self) {
        let guard = locked(&self.key_grab);
        let Some(connection) = guard.as_ref() else { return };
        let _ = connection.ungrab_keyboard(x11rb::CURRENT_TIME);
        let _ = connection.flush();
    }
}

/// The keycodes a key bitmap of the server has set (`QueryKeymap`, `QueryDeviceState`): a bit a key, the lowest first.
fn keys_in(bitmap: &[u8]) -> impl Iterator<Item = u8> + '_ {
    (u8::MIN..=u8::MAX).filter(|keycode| {
        let bit = usize::from(*keycode);
        bitmap.get(bit / BITS_PER_BYTE).is_some_and(|byte| byte & (1 << (bit % BITS_PER_BYTE)) != 0)
    })
}
