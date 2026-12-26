//! The mouse pointer on X11 for `ks_ui::pointer_aside`: where it is and what it covers, the window and the screen it is on,
//! and the pointer moved. The caret is asked of the accessibility bus (`atspi_caret`).
//!
//! A connection of its own: the keyboard's (`x11_native`) never waits for what is asked here.

use std::cell::{OnceCell, RefCell};

use ks_cast::To as _;
use ks_ui::pointer_aside::{Area, DesktopMaker, Pointer, PointerDesktop, TextLine, drawn_part};
use x11rb::connection::Connection as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{ConnectionExt as _, KeyButMask};
use x11rb::rust_connection::RustConnection;

use crate::atspi_bus;
use crate::atspi_caret::CaretFinder;
use crate::atspi_context::AtspiApi;
use crate::constants::{POINTER_ALPHA_SHIFT, POINTER_DRAWN_ALPHA_MIN, RANDR_VERSION, XFIXES_VERSION};
use crate::x11_backend::ProcessForWindow;

pub struct X11Pointer {
    connection: RustConnection,
    root: u32,
    process_for_window: ProcessForWindow,
    /// The accessibility bus, reached at the first question.
    bus: OnceCell<Option<Box<dyn AtspiApi>>>,
    finder: RefCell<CaretFinder>,
}

impl X11Pointer {
    /// None where the server does not answer or does not show the picture of the pointer (`XFixes`).
    #[must_use]
    pub fn open(process_for_window: ProcessForWindow) -> Option<X11Pointer> {
        let (connection, screen) = RustConnection::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        // Both extensions answer only a client that has named the version it speaks.
        connection.xfixes_query_version(XFIXES_VERSION.0, XFIXES_VERSION.1).ok()?.reply().ok()?;
        connection.randr_query_version(RANDR_VERSION.0, RANDR_VERSION.1).ok()?.reply().ok()?;
        Some(X11Pointer { connection, root, process_for_window, bus: OnceCell::new(), finder: RefCell::new(CaretFinder::default()) })
    }

    /// `open` for the thread that looks after the pointer.
    pub fn maker(process_for_window: ProcessForWindow) -> DesktopMaker {
        Box::new(move || {
            let desktop: Box<dyn PointerDesktop> = Box::new(X11Pointer::open(process_for_window)?);
            Some(desktop)
        })
    }

    /// The window with the keyboard, and the window of the screen it is in: its frame, where a window manager draws one.
    fn windows(&self) -> Option<(u32, u32)> {
        let focus = self.connection.get_input_focus().ok()?.reply().ok()?.focus;
        let mut window = focus;
        loop {
            let parent = self.connection.query_tree(window).ok()?.reply().ok()?.parent;
            if parent == self.root {
                return Some((focus, window));
            }
            window = parent;
        }
    }

    /// The monitor that shows the point, or the whole screen where the server names none.
    fn monitor(&self, x: f64, y: f64) -> Option<Area> {
        let monitors = self.connection.randr_get_monitors(self.root, true).ok()?.reply().ok()?.monitors;
        let mut areas = monitors.iter().map(|monitor| area(monitor.x, monitor.y, monitor.width, monitor.height));
        let shown = areas.find(|area| x >= area.left && x < area.right && y >= area.top && y < area.bottom);
        if shown.is_some() {
            return shown;
        }
        let whole = self.connection.get_geometry(self.root).ok()?.reply().ok()?;
        Some(area(0, 0, whole.width, whole.height))
    }
}

fn area(x: i16, y: i16, width: u16, height: u16) -> Area {
    let (left, top) = (f64::from(x), f64::from(y));
    Area { left, top, right: left + f64::from(width), bottom: top + f64::from(height) }
}

impl PointerDesktop for X11Pointer {
    fn pointer(&self) -> Option<Pointer> {
        let at = self.connection.query_pointer(self.root).ok()?.reply().ok()?;
        let buttons = KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3 | KeyButMask::BUTTON4 | KeyButMask::BUTTON5;
        if !at.same_screen || u16::from(at.mask) & u16::from(buttons) != 0 {
            return None;
        }
        let picture = self.connection.xfixes_get_cursor_image().ok()?.reply().ok()?;
        let drawn = picture.cursor_image.iter().map(|pixel| pixel >> POINTER_ALPHA_SHIFT >= POINTER_DRAWN_ALPHA_MIN);
        let shape = drawn_part(picture.width.to::<usize>(), (f64::from(picture.xhot), f64::from(picture.yhot)), drawn)?;
        Some(Pointer { x: f64::from(at.root_x), y: f64::from(at.root_y), shape })
    }

    fn window(&self) -> Option<Area> {
        let (_, frame) = self.windows()?;
        let geometry = self.connection.get_geometry(frame).ok()?.reply().ok()?;
        Some(area(geometry.x, geometry.y, geometry.width, geometry.height))
    }

    /// The pointer stays in the window: many window managers give the keyboard to the window under it, and moved off the
    /// window it would take the keys along.
    fn line(&self) -> Option<TextLine> {
        let (focus, _) = self.windows()?;
        let bus = self.bus.get_or_init(|| atspi_bus::connect().ok()).as_deref()?;
        let caret = self.finder.borrow_mut().caret(bus, (self.process_for_window)(i64::from(focus)))?;
        Some(TextLine { caret, room: self.monitor(caret.left, caret.top)?.common(&self.window()?) })
    }

    fn move_pointer(&self, x: f64, y: f64) {
        let _ = self.connection.warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x.to::<i16>(), y.to::<i16>());
        let _ = self.connection.flush();
    }
}
