//! The mouse pointer on a Mac for `ks_ui::pointer_aside`: where it is and what it covers, the window and the display it is
//! on, and the pointer moved. The caret is asked of the accessibility tree (`hint_place::caret_anchor`), whose coordinates
//! are those of Quartz: points from the top left corner of the primary display, y growing down.
#![expect(unsafe_code, reason = "calls into the macOS system libraries")]

use ks_ui::pointer_aside::{Area, DesktopMaker, Pointer, PointerDesktop, TextLine};
use objc2::{class, msg_send};

use crate::constants::{COMBINED_SESSION_STATE, DISPLAYS_MAX, MACOS_MAIN_THREAD_WAIT_SECONDS, MOUSE_BUTTONS};
use crate::hint_place::{CaretAnchor, Frame, caret_anchor};
use crate::macos_native::{CGRect, MAIN_THREAD, NativeAccessibility, front_window_frame, pointer_location};
use crate::macos_objc::Id;
use crate::settings_window::{Point, Size};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    fn CGGetActiveDisplayList(capacity: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGWarpMouseCursorPosition(point: Point) -> i32;
    fn CGAssociateMouseAndMouseCursorPosition(connected: i32) -> i32;
}

struct MacPointer {
    accessibility: NativeAccessibility,
}

/// Makes the Mac's answers on the thread that looks after the pointer.
pub fn maker() -> DesktopMaker {
    Box::new(|| {
        let desktop: Box<dyn PointerDesktop> = Box::new(MacPointer { accessibility: NativeAccessibility::new() });
        Some(desktop)
    })
}

fn area(frame: &Frame) -> Area {
    Area { left: frame.x, top: frame.y, right: frame.right(), bottom: frame.top() }
}

/// What the pointer the system shows now covers, whichever program chose it. `AppKit` answers on the main thread.
fn shape() -> Option<Area> {
    MAIN_THREAD.call(
        || {
            // SAFETY: plain questions on the main thread; the pointer and its picture are autoreleased and read at once.
            unsafe {
                let cursor: Id = msg_send![class!(NSCursor), currentSystemCursor];
                if cursor.is_null() {
                    return None;
                }
                let hot: Point = msg_send![cursor, hotSpot];
                let picture: Id = msg_send![cursor, image];
                let size: Size = msg_send![picture, size];
                Some(Area { left: -hot.x, top: -hot.y, right: size.width - hot.x, bottom: size.height - hot.y })
            }
        },
        None,
        MACOS_MAIN_THREAD_WAIT_SECONDS,
    )
}

impl PointerDesktop for MacPointer {
    /// Whether the pointer shows is not known: `CGCursorIsVisible` is «No longer supported» since OS X 10.9 and answers no on
    /// macOS 13 whatever is on the screen. Many programs hide it while the user types, until the mouse moves; the warp is no
    /// movement of the mouse, and a hidden pointer stays hidden.
    fn pointer(&self) -> Option<Pointer> {
        // SAFETY: plain questions about the mouse of this session.
        if unsafe { (0..MOUSE_BUTTONS).any(|button| CGEventSourceButtonState(COMBINED_SESSION_STATE, button)) } {
            return None;
        }
        let (x, y) = pointer_location()?;
        Some(Pointer { x, y, shape: shape()? })
    }

    fn window(&self) -> Option<Area> {
        front_window_frame().as_ref().map(area)
    }

    fn line(&self) -> Option<TextLine> {
        let CaretAnchor::At(frame) = caret_anchor(&self.accessibility) else { return None };
        let caret = area(&frame);
        let mut displays = [0u32; DISPLAYS_MAX];
        let mut count = 0u32;
        // SAFETY: the list has room for as many displays as is said; the count is written by the call.
        let listed = unsafe { CGGetActiveDisplayList(u32::try_from(DISPLAYS_MAX).ok()?, displays.as_mut_ptr(), &raw mut count) };
        let known = displays.iter().take(if listed == 0 { usize::try_from(count).ok()? } else { 0 });
        // SAFETY: a plain question about a display the system has just named.
        let mut areas = known.map(|display| unsafe { CGDisplayBounds(*display) }).map(|bounds| bounds.area());
        areas.find(|room| room.meets(&caret)).map(|room| TextLine { caret, room })
    }

    /// The warp sends no event of the mouse, so the tap hears none. Right after it the system holds the movements of the
    /// mouse back for a quarter of a second; joining the mouse to the pointer again ends that.
    fn move_pointer(&self, x: f64, y: f64) {
        // SAFETY: plain calls with values.
        unsafe {
            CGWarpMouseCursorPosition(Point { x, y });
            CGAssociateMouseAndMouseCursorPosition(1);
        }
    }
}
