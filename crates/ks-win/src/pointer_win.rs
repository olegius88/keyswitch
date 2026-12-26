//! The mouse pointer on Windows for `ks_ui::pointer_aside`: where it is and what it covers, the window and the screen it is
//! on, and the pointer moved. The caret is the system's own where the field has one (`GetGUIThreadInfo`), and where it draws
//! its own, UI Automation is asked.
//!
//! The process is aware of the scale of each monitor, so all of it is in pixels of the screen, whichever monitor it is on.
#![expect(unsafe_code, reason = "calls into the Win32 libraries")]

use std::cell::OnceCell;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

use ks_cast::To as _;
use ks_ui::pointer_aside::{Area, DesktopMaker, Pointer, PointerDesktop, TextLine, drawn_part};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, GetObjectW, HBITMAP,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromRect, MonitorFromWindow, ReleaseDC,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, GUITHREADINFO, GetClipCursor, GetCursorInfo, GetForegroundWindow, GetGUIThreadInfo, GetIconInfo, GetSystemMetrics,
    GetWindowRect, GetWindowThreadProcessId, HCURSOR, ICONINFO, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SPI_GETACTIVEWINDOWTRACKING, SetCursorPos,
    SystemParametersInfoW,
};

use crate::constants::{
    CURSOR_ALPHA_SHIFT, CURSOR_DRAWN_ALPHA_MIN, CURSOR_PIXEL_BITS, CURSOR_RGB_MASK, CURSOR_SIZE_VALUE, CURSOR_USUAL_DPI, CURSOR_USUAL_SIZE, CURSORS_KEY,
};
use crate::windows_context::WindowsFieldReader;
use crate::windows_native::wide;

struct WindowsPointer {
    /// UI Automation, made at the first field without a caret of the system.
    reader: OnceCell<Option<WindowsFieldReader>>,
}

/// Makes the Windows answers on the thread that looks after the pointer.
pub fn maker() -> DesktopMaker {
    Box::new(|| {
        let desktop: Box<dyn PointerDesktop> = Box::new(WindowsPointer { reader: OnceCell::new() });
        Some(desktop)
    })
}

fn area(rect: &RECT) -> Area {
    Area { left: f64::from(rect.left), top: f64::from(rect.top), right: f64::from(rect.right), bottom: f64::from(rect.bottom) }
}

/// The pixels of a bitmap from its top row down, 32 bits each, with its width.
fn pixels(bitmap: HBITMAP) -> Option<(usize, Vec<u32>)> {
    if bitmap.is_null() {
        return None;
    }
    // SAFETY: the structures are plain data; `bitmap` is alive, the buffer has room for every row asked for, and the device
    // context is given back.
    unsafe {
        let mut about: BITMAP = zeroed();
        if GetObjectW(bitmap, size_of::<BITMAP>().to::<i32>(), (&raw mut about).cast::<c_void>()) == 0 {
            return None;
        }
        let mut wanted: BITMAPINFO = zeroed();
        wanted.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>().to::<u32>(),
            biWidth: about.bmWidth,
            biHeight: -about.bmHeight,
            biPlanes: 1,
            biBitCount: CURSOR_PIXEL_BITS,
            biCompression: BI_RGB,
            ..zeroed()
        };
        let mut data = vec![0u32; about.bmWidth.to::<usize>() * about.bmHeight.to::<usize>()];
        let screen = GetDC(null_mut());
        let rows = GetDIBits(screen, bitmap, 0, about.bmHeight.to::<u32>(), data.as_mut_ptr().cast::<c_void>(), &raw mut wanted, DIB_RGB_COLORS);
        ReleaseDC(null_mut(), screen);
        (rows == about.bmHeight).then_some((about.bmWidth.to::<usize>(), data))
    }
}

/// How many times larger than its picture, `width` pixels wide, the pointer is shown at `point`: by the «Mouse pointer size» of
/// the settings, which the picture says nothing of (at size 80 a bar 16 pixels tall in its picture was 41 on the screen of a
/// Windows 11 virtual machine), and by the scale of the monitor, where the picture was not made for it.
fn enlargement(point: POINT, width: usize) -> f64 {
    let (mut size, mut bytes) = (CURSOR_USUAL_SIZE, size_of::<u32>().to::<u32>());
    let (mut across, mut down) = (CURSOR_USUAL_DPI, CURSOR_USUAL_DPI);
    let (key, name) = (wide(CURSORS_KEY), wide(CURSOR_SIZE_VALUE));
    // SAFETY: both names end with a zero; the numbers are written by the calls, which leave them as they are when they fail.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, null_mut(), (&raw mut size).cast::<c_void>(), &raw mut bytes);
        GetDpiForMonitor(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &raw mut across, &raw mut down);
    }
    (f64::from(size) * f64::from(down) / f64::from(CURSOR_USUAL_DPI) / width.to::<f64>()).max(1.0)
}

/// What a pointer covers at `point`.
fn shape_of(cursor: HCURSOR, point: POINT) -> Option<Area> {
    // SAFETY: the structure is plain data the call fills; the two bitmaps it makes are ours to delete.
    let (hot, mask, colour) = unsafe {
        let mut about: ICONINFO = zeroed();
        if GetIconInfo(cursor, &raw mut about) == 0 {
            return None;
        }
        let read = (pixels(about.hbmMask), pixels(about.hbmColor));
        DeleteObject(about.hbmMask);
        DeleteObject(about.hbmColor);
        ((f64::from(about.xHotspot), f64::from(about.yHotspot)), read.0?, read.1)
    };
    let (width, mask) = mask;
    let drawn = match colour {
        // A picture with opacity: its shadow hides no letter.
        Some((_, colour)) if colour.iter().any(|pixel| pixel >> CURSOR_ALPHA_SHIFT != 0) => {
            drawn_part(width, hot, colour.iter().map(|pixel| pixel >> CURSOR_ALPHA_SHIFT >= CURSOR_DRAWN_ALPHA_MIN))
        }
        // Where the mask is white the screen shows through, unless the picture turns its colours over there.
        Some((_, colour)) => drawn_part(width, hot, mask.iter().zip(&colour).map(|(mask, colour)| mask & CURSOR_RGB_MASK == 0 || colour & CURSOR_RGB_MASK != 0)),
        // One bitmap with the mask above and the picture below it.
        None => {
            let (mask, picture) = mask.split_at(mask.len() / 2);
            drawn_part(width, hot, mask.iter().zip(picture).map(|(mask, picture)| mask & CURSOR_RGB_MASK == 0 || picture & CURSOR_RGB_MASK != 0))
        }
    }?;
    let times = enlargement(point, width);
    Some(Area { left: drawn.left * times, top: drawn.top * times, right: drawn.right * times, bottom: drawn.bottom * times })
}

/// A program keeps the pointer inside a part of the screen: a game does.
fn confined() -> bool {
    let mut clip = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: the rectangle is written by the call; the rest are plain questions.
    unsafe {
        GetClipCursor(&raw mut clip) != 0 && (clip.right - clip.left < GetSystemMetrics(SM_CXVIRTUALSCREEN) || clip.bottom - clip.top < GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}

/// The scale of the monitor over the scale the window draws itself in: more than 1 for a program that does not know of the
/// scale and is enlarged by Windows.
fn stretched(window: HWND) -> f64 {
    let (mut across, mut down) = (CURSOR_USUAL_DPI, CURSOR_USUAL_DPI);
    // SAFETY: the numbers are written by the call, which leaves them as they are when it fails; a stale window has no scale.
    let own = unsafe {
        GetDpiForMonitor(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &raw mut across, &raw mut down);
        GetDpiForWindow(window)
    };
    if own == 0 { 1.0 } else { f64::from(down) / f64::from(own) }
}

/// The caret of the system in the window in front, where its field has one.
///
/// The corner of a window comes in pixels of the screen, and the place of the caret in it in those of the program: on a
/// monitor scaled to 125 % the caret of a program that knows nothing of it stood at 75 where the screen showed it at 94.
fn system_caret(window: HWND) -> Option<Area> {
    // SAFETY: the structure is plain data with its size set; a stale window makes the calls fail.
    unsafe {
        let mut info: GUITHREADINFO = zeroed();
        info.cbSize = size_of::<GUITHREADINFO>().to::<u32>();
        if GetGUIThreadInfo(GetWindowThreadProcessId(window, null_mut()), &raw mut info) == 0 || info.hwndCaret.is_null() {
            return None;
        }
        let mut corner = POINT { x: 0, y: 0 };
        if info.rcCaret.bottom <= info.rcCaret.top || ClientToScreen(info.hwndCaret, &raw mut corner) == 0 {
            return None;
        }
        let (caret, times) = (area(&info.rcCaret), stretched(info.hwndCaret));
        let caret = Area { left: caret.left * times, top: caret.top * times, right: caret.right * times, bottom: caret.bottom * times };
        Some(caret.moved(f64::from(corner.x), f64::from(corner.y)))
    }
}

impl WindowsPointer {
    fn drawn_caret(&self, window: HWND) -> Option<Area> {
        let reader = self.reader.get_or_init(|| WindowsFieldReader::new().ok()).as_ref()?;
        let [left, top, width, height] = reader.caret_rectangle(window.to::<isize>().to::<i64>()).ok()??;
        Some(Area { left, top, right: left + width, bottom: top + height })
    }
}

impl PointerDesktop for WindowsPointer {
    fn pointer(&self) -> Option<Pointer> {
        // SAFETY: the structure is plain data with its size set; the rest are plain questions.
        let info = unsafe {
            let mut info: CURSORINFO = zeroed();
            info.cbSize = size_of::<CURSORINFO>().to::<u32>();
            let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2].iter().any(|button| GetAsyncKeyState(i32::from(*button)) < 0);
            if pressed || GetCursorInfo(&raw mut info) == 0 || info.flags != CURSOR_SHOWING || confined() {
                return None;
            }
            info
        };
        // Read each time: the handle of a pointer stays the same when its size is changed in the settings of Windows.
        Some(Pointer { x: f64::from(info.ptScreenPos.x), y: f64::from(info.ptScreenPos.y), shape: shape_of(info.hCursor, info.ptScreenPos)? })
    }

    fn window(&self) -> Option<Area> {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: the rectangle is written by the call; no window in front makes it fail.
        (unsafe { GetWindowRect(GetForegroundWindow(), &raw mut rect) } != 0).then(|| area(&rect))
    }

    fn line(&self) -> Option<TextLine> {
        // SAFETY: a plain question.
        let window = unsafe { GetForegroundWindow() };
        let caret = system_caret(window).or_else(|| self.drawn_caret(window))?;
        let rect = RECT { left: caret.left.to::<i32>(), top: caret.top.to::<i32>(), right: caret.right.to::<i32>(), bottom: caret.bottom.to::<i32>() };
        // SAFETY: the structures are plain data the calls fill; the size is set.
        let (screen, follows) = unsafe {
            let mut about: MONITORINFO = zeroed();
            about.cbSize = size_of::<MONITORINFO>().to::<u32>();
            if GetMonitorInfoW(MonitorFromRect(&raw const rect, MONITOR_DEFAULTTONEAREST), &raw mut about) == 0 {
                return None;
            }
            let mut follows = 0i32;
            SystemParametersInfoW(SPI_GETACTIVEWINDOWTRACKING, 0, (&raw mut follows).cast::<c_void>(), 0);
            (area(&about.rcMonitor), follows != 0)
        };
        // The setting «Activate a window by hovering over it with the mouse»: off the window, the pointer would take the
        // keyboard along.
        let room = if follows { screen.common(&self.window()?) } else { screen };
        Some(TextLine { caret, room })
    }

    /// `SetCursorPos` presses nothing, and the hook of the mouse reports presses and turns of the wheel alone.
    fn move_pointer(&self, x: f64, y: f64) {
        // SAFETY: a plain call with values.
        unsafe { SetCursorPos(x.to::<i32>(), y.to::<i32>()) };
    }
}
