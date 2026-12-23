//! The X server reached with `x11rb`: the Python's ctypes calls into libX11, libXtst and libxkbcommon, spoken as protocol.
//!
//! Two connections are opened, as the Python opens two displays: the control connection sends requests, and the data
//! connection only receives the RECORD stream (a blocked read on it must not hold the control one). A third one, opened on
//! the first hold, grabs the physical keyboards and receives their keys meanwhile. Every call that can fail returns the
//! failure as a value; nothing here panics on a server's answer.

use ks_cast::To as _;
use std::io::IoSlice;
use std::sync::{Arc, Mutex, PoisonError};

use x11rb::connection::{Connection, RequestConnection as _};
use x11rb::protocol::Event;
use x11rb::protocol::record::{self, ConnectionExt as _};
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xkb::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{self, AtomEnum, ConnectionExt as _};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

use crate::constants::{
    BITS_PER_BYTE, X11_BUTTON_PRESS, X11_KEY_PRESS, X11_KEY_RELEASE, X11_MARKER_BYTES, X11_NO_OPERATION_OPCODE, X11_REQUEST_HEADER_BYTES,
    X11_REQUEST_UNIT_BYTES, XINPUT_MAJOR_VERSION, XINPUT_MINOR_VERSION, XKB_USE_CORE_KBD, XRECORD_ALL_CLIENTS, XTEST_DEVICE_NAME_MARK,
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
        key_grab: Mutex::new(None),
    }))
}

/// The connection that grabs the physical keyboards, and the devices it holds.
struct Grab {
    connection: RustConnection,
    root: u32,
    devices: Vec<u16>,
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
        Ok(Grab { connection, root, devices: Vec::new() })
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

    /// Grabs every physical keyboard. Every request goes before the first answer is read: one round trip for all of them. An
    /// error is one of the connection: the caller closes it, and the server lets go of whatever it had taken.
    fn take(&mut self) -> Result<usize, String> {
        let mask = [u32::from(xinput::XIEventMask::KEY_PRESS | xinput::XIEventMask::KEY_RELEASE)];
        let mut cookies = Vec::new();
        for device in self.keyboards()? {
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
        for (device, cookie) in cookies {
            // A keyboard another client holds (`AlreadyGrabbed`) is left with it.
            if cookie.reply().map_err(|error| error.to_string())?.status == xproto::GrabStatus::SUCCESS {
                self.devices.push(device);
            }
        }
        Ok(self.devices.len())
    }

    /// The keys the physical keyboards have down, by `QueryDeviceState` of XInput 1.
    fn physical_keys(&self) -> Option<Vec<u8>> {
        let mut cookies = Vec::new();
        // The keyboards this connection has grabbed float meanwhile, and are no slave keyboards to `keyboards`.
        let devices = self.keyboards().ok()?.into_iter().chain(self.devices.iter().copied());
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
pub struct XcbApi {
    control: RustConnection,
    record: RustConnection,
    screen: usize,
    display: String,
    xkb_version: String,
    keymap: Mutex<Option<Arc<KeyMap>>>,
    pid_atom: Mutex<Option<u32>>,
    grab: Mutex<Option<Grab>>,
    /// The connection that grabs Tab while the text of an abbreviation is shown (`grab_key`), opened the first time.
    key_grab: Mutex<Option<RustConnection>>,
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
        Some(XkbState { group: u8::from(reply.group), locked_mods: u16::from(reply.locked_mods).low::<u8>() })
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
        let taken = grab.as_mut().expect("just opened").take();
        if taken.is_err() {
            // Closed, the connection lets go of what it took, and the next hold opens another.
            *grab = None;
        }
        taken
    }

    fn held_keys(&self) -> Vec<HeldKey> {
        let mut guard = locked(&self.grab);
        let Some(grab) = guard.as_ref() else { return Vec::new() };
        if !grab.sync() {
            *guard = None;
            return Vec::new();
        }
        let mut keys = Vec::new();
        while let Ok(Some(event)) = grab.connection.poll_for_event() {
            let (pressed, event) = if let Event::XinputKeyPress(event) = event {
                (true, event)
            } else if let Event::XinputKeyRelease(event) = event {
                (false, event)
            } else {
                continue;
            };
            let Ok(keycode) = u8::try_from(event.detail) else { continue };
            keys.push(HeldKey { pressed, keycode, repeat: event.flags.contains(xinput::KeyEventFlags::KEY_REPEAT) });
        }
        keys
    }

    fn ungrab_keyboards(&self) {
        let mut guard = locked(&self.grab);
        let Some(grab) = guard.as_mut() else { return };
        for device in std::mem::take(&mut grab.devices) {
            let _ = grab.connection.xinput_xi_ungrab_device(x11rb::CURRENT_TIME, device);
        }
        if !grab.sync() {
            *guard = None;
        }
    }

    fn physical_keys_down(&self) -> Option<Vec<u8>> {
        let mut guard = locked(&self.grab);
        if guard.is_none() {
            *guard = Grab::open(&self.display, self.screen).ok();
        }
        guard.as_ref()?.physical_keys()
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
