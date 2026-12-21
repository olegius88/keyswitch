//! The clipboard's own connection to the X server (`x11_clipboard::SelectionLink`), spoken by `x11rb`.
//!
//! A connection of its own, apart from the backend's: the backend's control connection drops every event it reads to
//! notice a new keyboard map (`x11_native`), and the clipboard lives on events. The window of the connection is an
//! unmapped one, as xclip's is: the owner of the clipboard writes its answers into a property of it, and the server says
//! its time through another (`stamp`). Closing the connection destroys the window and lets the clipboard go if it held
//! it. The live tests run this file (`packaging/e2e.sh`).

#![expect(unsafe_code, reason = "poll(2) waits for the connection until a deadline")]

use ks_cast::To as _;
use std::os::fd::AsRawFd as _;
use std::time::{Duration, Instant};

use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE};

use crate::constants::{
    CHANGE_PROPERTY_HEADER_BYTES, CLIPBOARD_DATA_PROPERTY, CLIPBOARD_SELECTION, CLIPBOARD_TIME_PROPERTY, PROPERTY_FORMAT_BYTES, PROPERTY_UNIT_BYTES,
};
use crate::x11_clipboard::{PropertyValue, SelectionEvent, SelectionLink, SelectionRequest};

/// The display named by `DISPLAY`, with a window for the clipboard.
pub fn connect() -> Result<Box<dyn SelectionLink>, String> {
    let display = std::env::var("DISPLAY").unwrap_or_default();
    if display.is_empty() {
        return Err("Переменная DISPLAY не задана".to_owned());
    }
    let (connection, screen) = RustConnection::connect(Some(&display)).map_err(|error| error.to_string())?;
    let root = connection.setup().roots.get(screen).map(|screen| screen.root).ok_or("У X-сервера нет такого экрана")?;
    let window = connection.generate_id().map_err(|error| error.to_string())?;
    let events = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    connection
        .create_window(COPY_DEPTH_FROM_PARENT, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, COPY_FROM_PARENT, &events)
        .map_err(|error| error.to_string())?
        .check()
        .map_err(|error| error.to_string())?;
    let atom = |name: &str| intern(&connection, name);
    let (clipboard, data, time) = (atom(CLIPBOARD_SELECTION)?, atom(CLIPBOARD_DATA_PROPERTY)?, atom(CLIPBOARD_TIME_PROPERTY)?);
    Ok(Box::new(XcbSelection { connection, window, clipboard, data, time }))
}

fn intern(connection: &RustConnection, name: &str) -> Result<u32, String> {
    Ok(connection.intern_atom(false, name.as_bytes()).map_err(|error| error.to_string())?.reply().map_err(|error| error.to_string())?.atom)
}

struct XcbSelection {
    connection: RustConnection,
    window: u32,
    clipboard: u32,
    /// The property of `window` the owner writes its answers in.
    data: u32,
    /// The property of `window` that is changed to learn the server's time.
    time: u32,
}

impl XcbSelection {
    fn flush(&self) -> Result<(), String> {
        self.connection.flush().map_err(|error| error.to_string())
    }

    fn event_of(&self, event: &Event) -> SelectionEvent {
        if let Event::SelectionNotify(notify) = event
            && notify.requestor == self.window
        {
            SelectionEvent::Converted { target: notify.target, delivered: notify.property != NONE }
        } else if let Event::SelectionRequest(request) = event {
            SelectionEvent::Requested(SelectionRequest { requestor: request.requestor, target: request.target, property: request.property, time: request.time })
        } else if let Event::SelectionClear(clear) = event
            && clear.selection == self.clipboard
        {
            SelectionEvent::Cleared
        } else if let Event::PropertyNotify(change) = event
            && change.atom == self.time
            && change.state == Property::NEW_VALUE
        {
            SelectionEvent::Stamp(change.time)
        } else {
            SelectionEvent::Other
        }
    }

    /// Whether the connection has something to read before `timeout` passes.
    fn readable(&self, timeout: Duration) -> bool {
        let mut descriptor = libc::pollfd { fd: self.connection.stream().as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let milliseconds = timeout.as_millis().to::<libc::c_int>();
        // SAFETY: `descriptor` is one live `pollfd` owned by this frame, and the count says one.
        unsafe { libc::poll(&raw mut descriptor, 1, milliseconds) > 0 }
    }
}

impl SelectionLink for XcbSelection {
    fn atom(&self, name: &str) -> Result<u32, String> {
        intern(&self.connection, name)
    }

    fn owner(&self) -> Result<u32, String> {
        Ok(self.connection.get_selection_owner(self.clipboard).map_err(|error| error.to_string())?.reply().map_err(|error| error.to_string())?.owner)
    }

    fn convert(&self, target: u32) -> Result<(), String> {
        self.connection.convert_selection(self.window, self.clipboard, target, self.data, CURRENT_TIME).map_err(|error| error.to_string())?;
        self.flush()
    }

    fn read(&self, limit: usize) -> Result<PropertyValue, String> {
        let units = (limit / PROPERTY_UNIT_BYTES).to::<u32>();
        let reply = self
            .connection
            .get_property(true, self.window, self.data, AtomEnum::ANY, 0, units)
            .map_err(|error| error.to_string())?
            .reply()
            .map_err(|error| error.to_string())?;
        Ok(PropertyValue { kind: reply.type_, format: reply.format, bytes: reply.value, more: reply.bytes_after > 0 })
    }

    fn stamp(&self) -> Result<(), String> {
        self.connection
            .change_property(PropMode::APPEND, self.window, self.time, AtomEnum::STRING, PROPERTY_FORMAT_BYTES, 0, &[])
            .map_err(|error| error.to_string())?;
        self.flush()
    }

    fn own(&self, time: u32) -> Result<bool, String> {
        self.connection.set_selection_owner(self.window, self.clipboard, time).map_err(|error| error.to_string())?;
        Ok(self.owner()? == self.window)
    }

    fn answer(&self, request: &SelectionRequest, value: Option<&PropertyValue>) -> Result<(), String> {
        if let Some(value) = value {
            // The length is counted in units of the format.
            let count = value.bytes.len() / usize::from(value.format / PROPERTY_FORMAT_BYTES).max(1);
            self.connection
                .change_property(PropMode::REPLACE, request.requestor, request.property, value.kind, value.format, count.to::<u32>(), &value.bytes)
                .map_err(|error| error.to_string())?;
        }
        let notify = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: self.clipboard,
            target: request.target,
            property: if value.is_some() { request.property } else { NONE },
        };
        self.connection.send_event(false, request.requestor, EventMask::NO_EVENT, notify).map_err(|error| error.to_string())?;
        self.flush()
    }

    fn next_event(&self, timeout: Option<Duration>) -> Result<Option<SelectionEvent>, String> {
        let Some(timeout) = timeout else {
            let event = self.connection.wait_for_event().map_err(|error| error.to_string())?;
            return Ok(Some(self.event_of(&event)));
        };
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(event) = self.connection.poll_for_event().map_err(|error| error.to_string())? {
                return Ok(Some(self.event_of(&event)));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || !self.readable(left) {
                return Ok(None);
            }
        }
    }

    fn max_value_bytes(&self) -> usize {
        self.connection.maximum_request_bytes().saturating_sub(CHANGE_PROPERTY_HEADER_BYTES)
    }

    fn same_client(&self, window: u32, other: u32) -> bool {
        // The setup's mask covers the part of an id its connection chooses; the rest is the connection's own.
        (window ^ other) & !self.connection.setup().resource_id_mask == 0
    }
}
