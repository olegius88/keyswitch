//! Thin helpers over the standard Win32 controls: creating them, fonts and brushes at the monitor's DPI, the dark
//! scheme, the owner-drawn check boxes, radio buttons and navigation buttons, lists and combo boxes. Everything here is
//! a call or two of the API behind a safe signature; the windows that use it keep the layout and the behaviour.

#![cfg_attr(windows, expect(unsafe_code, reason = "calls into Win32"))]
// The raw pointers these functions take are window, font and brush handles: opaque numbers the system looks up, never
// dereferenced here, so a stale one fails the call and does nothing worse.
#![expect(clippy::not_unsafe_ptr_arg_deref, reason = "a window, font or brush handle is opaque: a stale one fails the call")]
use ks_cast::To as _;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{NonNull, null, null_mut};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use ks_ui::constants::CORRECTION_SOUND_LONGEST_SECONDS;
use ks_ui::windows_ui_model::{sound_file_head, windows_sound_file_problem};
use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWMSBT_AUTO, DWMSBT_MAINWINDOW, DWMSBT_TRANSIENTWINDOW, DWMWA_CLOAK, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea, DwmFlush, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    InvalidateRect, RDW_ALLCHILDREN, RDW_ERASE, RDW_ERASENOW, RDW_FRAME, RDW_INVALIDATE, RDW_NOERASE, RDW_NOFRAME, RDW_UPDATENOW, RDW_VALIDATE, RedrawWindow,
    ANTIALIASED_QUALITY, NULL_BRUSH, BLACK_BRUSH, BeginPaint, EndPaint, PAINTSTRUCT, CLEARTYPE_QUALITY, ClientToScreen, FONT_QUALITY, CreateFontIndirectW, CreateFontW, CreatePen, CreateSolidBrush, DCX_CACHE, DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_END_ELLIPSIS, DT_VCENTER, DT_WORDBREAK, DeleteObject, DrawFocusRect, DrawTextW, Ellipse, FillRect, GetDC, GetDCEx, GetDeviceCaps, GetStockObject,
    GetTextExtentPoint32W, HBRUSH, HFONT, HGDIOBJ, LOGPIXELSY, LineTo, MapWindowPoints, MoveToEx, PS_SOLID, Rectangle, ReleaseDC, ScreenToClient, SelectObject,
    ExcludeClipRect, IntersectClipRect, OffsetViewportOrgEx, RestoreDC, SaveDC,
    SetBkMode, SetPixelV, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW, GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_PATHMUSTEXIST, OPENFILENAMEW};
use windows_sys::Win32::UI::Controls::{
    CloseThemeData, DrawThemeBackground, DrawThemeParentBackground, EP_EDITBORDER_NOSCROLL, EPSN_DISABLED, EPSN_FOCUSED, EPSN_NORMAL, LBCP_BORDER_NOSCROLL, LBPSN_FOCUSED, OpenThemeData,
    COMBOBOXINFO, GetComboBoxInfo,
    BPBF_COMPATIBLEBITMAP, BeginBufferedPaint, EndBufferedPaint,
    CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, DRAWITEMSTRUCT, LVM_GETITEMRECT, LVM_SCROLL, ODS_FOCUS, ODS_NOFOCUSRECT,
    HDI_TEXT, HDITEMW, HDM_GETITEMCOUNT, HDM_GETITEMRECT, HDM_GETITEMW, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS, LVM_GETHEADER, LVM_GETNEXTITEM,
    LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMCOUNT, LVM_SETITEMTEXTW, LVM_SETBKCOLOR,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVNI_SELECTED, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_REPORT,
    LVS_SHOWSELALWAYS, MARGINS, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR, SetWindowTheme,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi, SystemParametersInfoForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GW_CHILD, GW_HWNDLAST, GW_HWNDPREV, GetSystemMetrics, GetWindow, HideCaret, ShowCaret, PRF_CHILDREN, PRF_CLIENT, PRF_ERASEBKGND, PRF_NONCLIENT, SM_CXBORDER, SM_CXEDGE, WM_PAINT, WM_PRINT, WM_PRINTCLIENT, WS_BORDER, WS_EX_CLIENTEDGE,
    BS_OWNERDRAW, BS_TYPEMASK, GetClassNameW, GetScrollInfo, HWND_TOP, SB_THUMBPOSITION, SB_VERT, SCROLLINFO, SIF_ALL, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, UIS_CLEAR, UIS_SET, UISF_HIDEFOCUS, WM_CHANGEUISTATE, WM_QUERYUISTATE, WM_VSCROLL, WS_VSCROLL,
    BM_GETSTATE, BST_PUSHED, GetQueueStatus, QS_KEY, QS_MOUSEBUTTON, SPI_GETCLIENTAREAANIMATION, CB_GETDROPPEDSTATE, GA_ROOT, GetAncestor, RealChildWindowFromPoint, WindowFromPoint,
    CB_ADDSTRING, CB_FINDSTRINGEXACT, CB_GETCURSEL, CB_GETLBTEXT, CB_GETLBTEXTLEN, CB_RESETCONTENT, CB_SETCURSEL, CB_SETITEMHEIGHT,
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_EXSTYLE, GWL_STYLE, GWLP_USERDATA, GetClientRect, GetParent, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, LB_ADDSTRING, LB_GETCURSEL, LB_GETTEXT, LB_GETTEXTLEN, LB_RESETCONTENT, LWA_ALPHA,
    LWA_COLORKEY, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO, MessageBoxW, NONCLIENTMETRICSW, SM_CXVSCROLL,
    SPI_GETHIGHCONTRAST, SPI_GETNONCLIENTMETRICS, SendMessageW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowTextW,
    SystemParametersInfoW, WM_GETFONT, WM_MOUSEWHEEL, WM_NOTIFY, WM_SETFONT, WM_SETREDRAW, WS_CLIPCHILDREN, WS_EX_LAYERED, WS_VISIBLE,
};

use crate::constants::{FLUSH_MENU_THEMES_ORDINAL, MENU_SCHEME_MIN_BUILD, SET_PREFERRED_APP_MODE_ORDINAL, COLUMN_NAME_MAX_CHARACTERS, HEADER_TEXT_SUBCLASS_ID, WHEEL_GUARD_SUBCLASS_ID};
use crate::windows_native::wide;
use crate::windows_ui_model::{Heights, Span, CORNER_POINTS, DwmBackdrop, Palette, Rgb, corner_cover, inside_any};

// The Windows Runtime calls of `text_scale_factor`, as `roapi.h` and `winstring.h` declare them (library RuntimeObject.lib,
// https://learn.microsoft.com/en-us/windows/win32/api/roapi/nf-roapi-roactivateinstance); windows-sys leaves them out.
#[link(name = "runtimeobject")]
unsafe extern "system" {
    fn RoInitialize(init_type: i32) -> i32;
    fn RoUninitialize();
    fn RoActivateInstance(class_id: *mut c_void, instance: *mut Option<NonNull<c_void>>) -> i32;
    fn WindowsCreateString(source: *const u16, length: u32, string: *mut *mut c_void) -> i32;
    fn WindowsDeleteString(string: *mut c_void) -> i32;
}

/// `RO_INIT_MULTITHREADED`.
const RO_INIT_MULTITHREADED: i32 = 1;
const UI_SETTINGS_CLASS: &str = "Windows.UI.ViewManagement.UISettings";
/// `IUISettings2`, the interface of `UISettings.TextScaleFactor`.
const IID_IUISETTINGS2: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0xbad8_2401_2721_44f9_bb91_2bb2_28be_442f);

/// The start of every Windows Runtime interface: `IUnknown`, then the three calls of `IInspectable`.
#[repr(C)]
struct InspectableTable {
    query_interface: unsafe extern "system" fn(*mut c_void, *const windows_sys::core::GUID, *mut Option<NonNull<c_void>>) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_iids: *const c_void,
    get_runtime_class_name: *const c_void,
    get_trust_level: *const c_void,
}

/// `IUISettings2`: its first call reads the factor.
#[repr(C)]
struct UiSettings2Table {
    inspectable: InspectableTable,
    text_scale_factor: unsafe extern "system" fn(*mut c_void, *mut f64) -> i32,
}

/// The «Text size» of Windows (Settings, Accessibility, Text size) as a factor, 1 to 2.25; 1 when the system does not say
/// (`UISettings.TextScaleFactor`, https://learn.microsoft.com/en-us/uwp/api/windows.ui.viewmanagement.uisettings.textscalefactor).
/// Windows does not grow the text of a desktop program's own windows by it (the settings window of 0.84.1 kept its text
/// at 150 % while the taskbar's grew, Windows 11 24H2), so the windows of the program grow by it themselves. It is asked
/// on a thread of its own, which initializes the Windows Runtime for this alone and leaves the window's thread as it is.
#[must_use]
pub fn text_scale_factor() -> f64 {
    std::thread::spawn(|| {
        // SAFETY: the thread initializes the Windows Runtime before the call and ends it after.
        unsafe {
            if RoInitialize(RO_INIT_MULTITHREADED) < 0 {
                return None;
            }
            let factor = read_text_scale_factor();
            RoUninitialize();
            factor
        }
    })
    .join()
    .ok()
    .flatten()
    .unwrap_or(ks_ui::constants::TEXT_SCALE_FACTOR_MIN)
}

/// # Safety
/// The calling thread has initialized the Windows Runtime.
unsafe fn read_text_scale_factor() -> Option<f64> {
    let name: Vec<u16> = UI_SETTINGS_CLASS.encode_utf16().collect();
    // SAFETY: the string is made from the name and deleted after the activation; each interface is released once, after
    // its last call; the tables are those the interfaces asked for begin with.
    unsafe {
        let mut class = null_mut();
        if WindowsCreateString(name.as_ptr(), name.len().low::<u32>(), &raw mut class) < 0 {
            return None;
        }
        let mut settings = None;
        let activated = RoActivateInstance(class, &raw mut settings);
        WindowsDeleteString(class);
        let settings = settings.filter(|_| activated >= 0)?;
        let table = settings.cast::<*const InspectableTable>().read();
        let mut second = None;
        let interface = IID_IUISETTINGS2;
        let asked = ((*table).query_interface)(settings.as_ptr(), &raw const interface, &raw mut second);
        ((*table).release)(settings.as_ptr());
        let second = second.filter(|_| asked >= 0)?;
        let table = second.cast::<*const UiSettings2Table>().read();
        let mut factor = ks_ui::constants::TEXT_SCALE_FACTOR_MIN;
        let read = ((*table).text_scale_factor)(second.as_ptr(), &raw mut factor);
        ((*table).inspectable.release)(second.as_ptr());
        (read >= 0).then_some(factor)
    }
}

/// How wide Windows makes a vertical scroll bar of `window` at the DPI of its monitor.
#[must_use]
pub fn scroll_bar_width(window: HWND) -> i32 {
    // SAFETY: plain queries.
    unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, GetDpiForWindow(window)) }
}

/// The work area (the screen without the taskbar) of the monitor nearest to `point`, in physical pixels.
#[must_use]
pub fn work_area_at(point: POINT) -> RECT {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
    // SAFETY: the structure is plain data whose size the call is told.
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>().low::<u32>();
        GetMonitorInfoW(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), &raw mut info);
        info.rcWork
    }
}

#[must_use]
pub fn scaled(pixels: i32, dpi: i32) -> i32 {
    // Round half up, as MulDiv does.
    (pixels * dpi + crate::constants::BASE_DPI / 2) / crate::constants::BASE_DPI
}

#[must_use]
pub fn hinstance() -> *mut c_void {
    // SAFETY: a null name asks for the module of the running executable.
    unsafe { GetModuleHandleW(null()) }
}

pub fn send(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the message is sent to a window of this thread (or a stale handle, which the call rejects); the callers
    // pass pointers that live through the call.
    unsafe { SendMessageW(window, message, wparam, lparam) }
}

pub fn destroy(window: HWND) {
    if !window.is_null() {
        // SAFETY: the window belongs to this thread; a stale handle fails the call.
        unsafe { DestroyWindow(window) };
    }
}

pub fn parent_of(window: HWND) -> HWND {
    // SAFETY: takes a handle by value.
    unsafe { GetParent(window) }
}

pub fn client_rect(window: HWND) -> RECT {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: fills the structure it is given.
    unsafe { GetClientRect(window, &raw mut rect) };
    rect
}

/// `rect` of the window is to be painted again.
pub fn invalidate_rect(window: HWND, rect: &RECT) {
    // SAFETY: a plain request for a window of this thread; the rectangle lives through the call.
    unsafe { InvalidateRect(window, rect, 1) };
}

pub fn invalidate(window: HWND) {
    // SAFETY: takes a handle by value; a null rectangle is the whole client area.
    unsafe { InvalidateRect(window, null(), 1) };
}

/// Erases the whole client area of the window now, before the function returns, rather than when the message loop
/// next comes to paint it.
pub fn erase_now(window: HWND) {
    // SAFETY: takes a handle by value; null rectangle and region are the whole client area.
    unsafe { RedrawWindow(window, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW) };
}

/// Paints the whole window, its scroll bars and its controls before the function returns.
pub fn paint_now(window: HWND) {
    // SAFETY: takes a handle by value; null rectangle and region are the whole client area.
    unsafe { RedrawWindow(window, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW) };
}

/// Runs `change` while none of `controls` can draw on the screen; what is drawn after it shows them again. Told not to redraw (`SWP_NOREDRAW`), a
/// drop-down list still paints itself as it is moved, a table as its columns are, and a list its edge: the text of a list stood in its new place
/// over a page still in the old one. The texts and the buttons, most of a page, do as they are told, and are left alone: holding each costs time.
pub fn held_still(controls: impl Iterator<Item = HWND>, change: impl FnOnce()) {
    let held: Vec<HWND> = controls.filter(|&control| not_hidden(control) && !matches!(class_of(control).as_str(), "Static" | "Button")).collect();
    // SAFETY: the default answer to the message takes the visible style off a window of this thread, or puts it back, and does nothing else; the
    // control itself is not told.
    let draws = |yes: WPARAM| held.iter().for_each(|&control| unsafe { _ = DefWindowProcW(control, WM_SETREDRAW, yes, 0) });
    draws(0);
    change();
    draws(1);
}

/// Draws the windows, the layers of a page, and their controls into pictures and puts them on the screen one right after another. Painted piece by
/// piece, a page laid out anew came up over several frames of the screen: a drop-down list in its new place, its text still in the old one.
pub fn paint_whole(windows: &[HWND]) {
    let Some((&window, others)) = windows.split_first() else { return };
    // SAFETY: a device context of the window out of the system's cache, which does not leave out its controls; it is given back at once. What
    // is drawn needs no other painting. The caret of a field, which Windows draws over it, is away meanwhile.
    unsafe {
        HideCaret(null_mut());
        // Before too: a table asked for its picture paints on the screen what its header still has to paint.
        let painted = || RedrawWindow(window, null(), null_mut(), RDW_VALIDATE | RDW_NOERASE | RDW_NOFRAME | RDW_ALLCHILDREN);
        painted();
        let hdc = GetDCEx(window, null_mut(), DCX_CACHE);
        at_once(hdc, &client_rect(window), |whole| {
            draw_with_controls(window, whole);
            paint_whole(others);
        });
        ReleaseDC(window, hdc);
        painted();
        ShowCaret(null_mut());
    }
}

/// Draws the window into the picture, and over it its controls, the lowest first: Windows draws them the other way round, and a list then covers
/// the scroll bar that stands over it.
fn draw_with_controls(window: HWND, hdc: *mut c_void) {
    send(window, WM_PRINT, hdc.to::<usize>(), (PRF_CLIENT | PRF_ERASEBKGND).to::<isize>());
    // SAFETY: plain queries of the controls of a window of this thread, and drawing into a device context whose origin and clipping are put back
    // after each.
    unsafe {
        let mut control = GetWindow(window, GW_CHILD);
        if !control.is_null() {
            control = GetWindow(control, GW_HWNDLAST);
        }
        while !control.is_null() {
            if not_hidden(control) {
                let mut place = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                GetWindowRect(control, &raw mut place);
                MapWindowPoints(null_mut(), window, (&raw mut place).cast::<POINT>(), 2);
                let size = RECT { left: 0, top: 0, right: place.right - place.left, bottom: place.bottom - place.top };
                let before = SaveDC(hdc);
                OffsetViewportOrgEx(hdc, place.left, place.top, null_mut());
                IntersectClipRect(hdc, 0, 0, size.right, size.bottom);
                send(control, WM_PRINT, hdc.to::<usize>(), (PRF_NONCLIENT | PRF_CLIENT | PRF_ERASEBKGND | PRF_CHILDREN).to::<isize>());
                draw_edge(control, hdc, &size);
                RestoreDC(hdc, before);
            }
            control = GetWindow(control, GW_HWNDPREV);
        }
    }
}

/// The edge of a field or a list in its picture, by its theme, as it stands on the screen: asked for a picture, both draw the edge of old times, a
/// field in white. The other controls draw their own.
fn draw_edge(control: HWND, hdc: *mut c_void, size: &RECT) {
    // SAFETY: plain queries of a control of this thread, and drawing into the device context its picture is in.
    unsafe {
        let (style, extended) = (GetWindowLongPtrW(control, GWL_STYLE).to::<isize>(), GetWindowLongPtrW(control, GWL_EXSTYLE).to::<isize>());
        let (class, part, focused, edge) = if extended & WS_EX_CLIENTEDGE.to::<isize>() != 0 {
            ("EDIT", EP_EDITBORDER_NOSCROLL, EPSN_FOCUSED, GetSystemMetrics(SM_CXEDGE))
        } else if style & WS_BORDER.to::<isize>() != 0 && class_of(control).eq_ignore_ascii_case("LISTBOX") {
            ("LISTBOX", LBCP_BORDER_NOSCROLL, LBPSN_FOCUSED, GetSystemMetrics(SM_CXBORDER))
        } else {
            return;
        };
        // The other states of the two are numbered alike.
        let state = if !is_enabled(control) { EPSN_DISABLED } else if control == GetFocus() { focused } else { EPSN_NORMAL };
        let theme = OpenThemeData(control, wide(class).as_ptr());
        ExcludeClipRect(hdc, edge, edge, size.right - edge, size.bottom - edge);
        // Windows 11 rounds the corners off: the page shows in them.
        DrawThemeParentBackground(control, hdc, size);
        DrawThemeBackground(theme, hdc, part, state, size, null());
        CloseThemeData(theme);
    }
}

/// Fills what a layer gained since it was as large as `before`, the places of its controls too: a layer is black where
/// nothing has painted it yet.
pub fn fill_grown(window: HWND, before: &RECT, brush: HBRUSH) {
    let RECT { right, bottom, .. } = client_rect(window);
    // SAFETY: a device context of the window out of the system's cache, which does not leave out its controls; it is given
    // back at once.
    unsafe {
        let hdc = GetDCEx(window, null_mut(), DCX_CACHE);
        FillRect(hdc, &RECT { left: before.right.min(right), top: 0, right, bottom }, brush);
        FillRect(hdc, &RECT { left: 0, top: before.bottom.min(bottom), right, bottom }, brush);
        ReleaseDC(window, hdc);
    }
}

/// Paints what is still to be painted of the window and its controls before the function returns.
pub fn update_now(window: HWND) {
    // SAFETY: takes a handle by value; nothing more is invalidated.
    unsafe { RedrawWindow(window, null(), null_mut(), RDW_ALLCHILDREN | RDW_UPDATENOW) };
}

/// `CreateWindowExW` with a class given by name; the id goes in the menu parameter, as for a child control.
pub fn create_window(class: &str, text: &str, style: u32, ex_style: u32, parent: HWND, id: usize, rect: (i32, i32, i32, i32)) -> HWND {
    let class = wide(class);
    let text = wide(text);
    // SAFETY: both strings are NUL-terminated and outlive the call; the parent is a window of this thread.
    unsafe {
        CreateWindowExW(
            ex_style,
            class.as_ptr(),
            text.as_ptr(),
            style,
            rect.0,
            rect.1,
            rect.2,
            rect.3,
            parent,
            id.pointer_mut::<c_void>(),
            hinstance(),
            null(),
        )
    }
}

/// The font a control was given (`set_font`).
#[must_use]
pub fn font_of(window: HWND) -> HFONT {
    send(window, WM_GETFONT, 0, 0).pointer_mut::<c_void>()
}

/// Whether the window itself is not hidden; the one it stands in may be.
#[must_use]
pub fn not_hidden(window: HWND) -> bool {
    // SAFETY: reads the style word of a window of this thread.
    unsafe { GetWindowLongPtrW(window, GWL_STYLE).to::<isize>() & WS_VISIBLE.to::<isize>() != 0 }
}

pub fn set_font(window: HWND, font: HFONT) {
    send(window, WM_SETFONT, font.to::<WPARAM>(), 1);
}

pub fn set_text(window: HWND, text: &str) {
    let text = wide(text);
    // SAFETY: the text is NUL-terminated and outlives the call.
    unsafe { SetWindowTextW(window, text.as_ptr()) };
}

pub fn text_of(window: HWND) -> String {
    // SAFETY: the buffer is as long as the length the control reported, plus the terminator.
    unsafe {
        let length = GetWindowTextLengthW(window).max(0).to::<usize>();
        let mut buffer = vec![0u16; length + 1];
        let copied = (GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len().low::<i32>()).max(0)).to::<usize>();
        String::from_utf16_lossy(&buffer[..copied])
    }
}

// ----------------------------------------------------------------------------------------------------------- fonts

/// The fonts of one DPI: the system's message font (Segoe UI at the user's size) and the sizes the Python's styles use.
pub struct Fonts {
    pub dpi: i32,
    pub base: HFONT,
    pub semibold: HFONT,
    pub title: HFONT,
    pub brand: HFONT,
    pub frame: HFONT,
    pub small: HFONT,
    pub test: HFONT,
    pub prompt_title: HFONT,
    pub prompt_word: HFONT,
    pub prompt_hint: HFONT,
    pub mono: HFONT,
    /// The signs drawn over a material (`ICON_FONT`).
    pub icons: HFONT,
    /// How tall the texts of the pages stand in these fonts (`wrapped_height`).
    heights: RefCell<HashMap<(HFONT, String), Heights>>,
}

fn face_font(face: &str, points: i32, dpi: i32) -> HFONT {
    smooth_font(face, points, dpi, CLEARTYPE_QUALITY)
}

fn smooth_font(face: &str, points: i32, dpi: i32, quality: FONT_QUALITY) -> HFONT {
    let face = wide(face);
    // SAFETY: the face name is NUL-terminated; the font is a GDI object this module's owner deletes.
    unsafe { CreateFontW(-(points * dpi + 36) / 72, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, quality.to::<u32>(), 0, face.as_ptr()) }
}

impl Fonts {
    #[must_use]
    pub fn new(dpi: i32) -> Fonts {
        // SAFETY: NONCLIENTMETRICSW is plain data; the call fills it for the size it is told.
        let metrics = unsafe {
            let mut metrics: NONCLIENTMETRICSW = std::mem::zeroed();
            metrics.cbSize = (size_of::<NONCLIENTMETRICSW>()).low::<u32>();
            let filled = SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, metrics.cbSize, std::ptr::from_mut(&mut metrics).cast::<c_void>(), 0, dpi.bits::<u32>());
            if filled == 0 { None } else { Some(metrics) }
        };
        let (base, semibold) = match metrics {
            Some(metrics) => {
                let mut regular = metrics.lfMessageFont;
                regular.lfWeight = 400;
                let mut heavy = regular;
                let face: Vec<u16> = "Segoe UI Semibold".encode_utf16().collect();
                heavy.lfFaceName = [0; 32];
                heavy.lfFaceName[..face.len()].copy_from_slice(&face);
                // SAFETY: the structures are fully initialised LOGFONTs; the fonts are deleted by `destroy`.
                unsafe { (CreateFontIndirectW(&raw const regular), CreateFontIndirectW(&raw const heavy)) }
            }
            None => (face_font("Segoe UI", 9, dpi), face_font("Segoe UI Semibold", 9, dpi)),
        };
        let mono = face_font("Consolas", 9, dpi);
        Fonts {
            dpi,
            base,
            semibold,
            title: face_font("Segoe UI Semibold", crate::constants::PAGE_TITLE_FONT_SIZE_POINTS, dpi),
            brand: face_font("Segoe UI Semibold", crate::constants::BRAND_LABEL_FONT_SIZE_POINTS, dpi),
            frame: face_font("Segoe UI Semibold", crate::constants::LABELFRAME_TITLE_FONT_SIZE_POINTS, dpi),
            small: face_font("Segoe UI", crate::constants::RESET_BUTTON_FONT_SIZE_POINTS, dpi),
            test: face_font("Segoe UI", crate::constants::TEST_ENTRY_FONT_SIZE_POINTS, dpi),
            prompt_title: face_font("Segoe UI Semibold", crate::constants::LEARNING_PROMPT_TITLE_FONT_SIZE_POINTS, dpi),
            prompt_word: face_font("Segoe UI Semibold", crate::constants::LEARNING_PROMPT_WORD_FONT_SIZE_POINTS, dpi),
            prompt_hint: face_font("Segoe UI", crate::constants::LEARNING_PROMPT_HINT_FONT_SIZE_POINTS, dpi),
            mono,
            // Smoothed in grey: ClearType gave the thin lines of a small sign a blue or an orange edge.
            icons: smooth_font(crate::constants::ICON_FONT, crate::constants::ICON_FONT_SIZE_POINTS, dpi, ANTIALIASED_QUALITY),
            heights: RefCell::default(),
        }
    }

    /// The height `text` takes when it wraps at `width` in `font`, one of these. A page has some fifty texts, and measuring them all took a third of
    /// the time of each step of a window being stretched: they are measured only where their height is not known yet.
    pub fn wrapped_height(&self, font: HFONT, text: &str, width: i32) -> i32 {
        self.heights.borrow_mut().entry((font, text.to_owned())).or_default().at(width, |width| wrapped_height(font, text, width))
    }

    pub fn destroy(&self) {
        for font in [
            self.base, self.semibold, self.title, self.brand, self.frame, self.small, self.test, self.prompt_title, self.prompt_word,
            self.prompt_hint, self.mono, self.icons,
        ] {
            delete_object(font);
        }
    }
}

pub fn delete_object(object: HGDIOBJ) {
    if !object.is_null() {
        // SAFETY: the object was created by this program and is no longer selected into a device context.
        unsafe { DeleteObject(object) };
    }
}

/// The brushes of one scheme.
pub struct Brushes {
    pub palette: Palette,
    pub content: HBRUSH,
    pub sidebar: HBRUSH,
    pub field: HBRUSH,
}

impl Brushes {
    #[must_use]
    pub fn new(palette: Palette) -> Brushes {
        // SAFETY: plain colour brushes, deleted by `destroy`.
        unsafe {
            Brushes {
                palette,
                content: CreateSolidBrush(palette.content.colorref()),
                sidebar: CreateSolidBrush(palette.sidebar.colorref()),
                field: CreateSolidBrush(palette.field.colorref()),
            }
        }
    }

    pub fn destroy(&self) {
        for brush in [self.content, self.sidebar, self.field] {
            delete_object(brush);
        }
    }
}

// ------------------------------------------------------------------------------------------------------ measuring

/// The width of one line of `text` in `font`.
pub fn text_width(font: HFONT, text: &str) -> i32 {
    let wide_text: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the device context is the screen's, released at once; the font is selected and put back.
    unsafe {
        let hdc = GetDC(null_mut());
        let old = SelectObject(hdc, font);
        let mut size = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(hdc, wide_text.as_ptr(), wide_text.len().low::<i32>(), &raw mut size);
        SelectObject(hdc, old);
        ReleaseDC(null_mut(), hdc);
        size.cx
    }
}

/// The height `text` takes when it wraps at `width`.
pub fn wrapped_height(font: HFONT, text: &str, width: i32) -> i32 {
    let mut wide_text: Vec<u16> = text.encode_utf16().collect();
    if wide_text.is_empty() {
        wide_text.push((b' ').to::<u16>());
    }
    let mut rect = RECT { left: 0, top: 0, right: width.max(1), bottom: 0 };
    // SAFETY: as in `text_width`; DT_CALCRECT only measures.
    unsafe {
        let hdc = GetDC(null_mut());
        let old = SelectObject(hdc, font);
        DrawTextW(hdc, wide_text.as_ptr(), wide_text.len().low::<i32>(), &raw mut rect, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_LEFT);
        SelectObject(hdc, old);
        ReleaseDC(null_mut(), hdc);
    }
    rect.bottom - rect.top
}

/// The height of one line of `font`.
pub fn line_height(font: HFONT) -> i32 {
    wrapped_height(font, "Ag", 10_000)
}

#[must_use]
pub fn pixels_per_inch() -> i32 {
    // SAFETY: the screen's device context, released at once.
    unsafe {
        let hdc = GetDC(null_mut());
        let dpi = GetDeviceCaps(hdc, LOGPIXELSY.bits::<i32>());
        ReleaseDC(null_mut(), hdc);
        if dpi > 0 { dpi } else { crate::constants::BASE_DPI }
    }
}

// ------------------------------------------------------------------------------------------------- the dark scheme

/// What `SetWindowTheme` should be told for a control of this kind in the dark scheme.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Themed {
    /// Push buttons, list views, scroll bars.
    Explorer,
    /// Edit boxes and combo boxes.
    Field,
}

pub fn apply_control_theme(window: HWND, dark: bool, kind: Themed) {
    let name = match (dark, kind) {
        (false, _) => "Explorer",
        (true, Themed::Explorer) => "DarkMode_Explorer",
        (true, Themed::Field) => "DarkMode_CFD",
    };
    let name = wide(name);
    // SAFETY: the name is NUL-terminated and a null class list keeps the control's own.
    unsafe { SetWindowTheme(window, name.as_ptr(), null()) };
}

/// The title bar of the window in the dark scheme (Windows 10 1809 and later; an older Windows keeps its light one).
pub fn set_title_bar_dark(window: HWND, dark: bool) {
    let value: i32 = i32::from(dark);
    // SAFETY: the attribute's value is a BOOL of four bytes that lives through the call.
    unsafe {
        DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE.to::<u32>(), std::ptr::from_ref(&value).cast::<c_void>(), 4);
    }
}

/// Keeps a window that is on the screen out of sight, or shows it: DWM goes on composing it, and all of it is painted.
pub fn set_cloaked(window: HWND, cloaked: bool) {
    let value: i32 = i32::from(cloaked);
    // SAFETY: the attribute's value is a BOOL of four bytes that lives through the call.
    unsafe {
        DwmSetWindowAttribute(window, DWMWA_CLOAK.to::<u32>(), std::ptr::from_ref(&value).cast::<c_void>(), 4);
    }
}

// ------------------------------------------------------------------------------------------ the system backdrop

/// The running Windows major, minor and build numbers as `RtlGetVersion` reports them: the real ones, which no
/// compatibility manifest changes (Windows 11 reports major 10).
#[must_use]
pub fn windows_version() -> (u32, u32, u32) {
    // SAFETY: RtlGetVersion fills the structure whose size it is told.
    unsafe {
        let mut info: OSVERSIONINFOW = std::mem::zeroed();
        info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>().low::<u32>();
        RtlGetVersion(&raw mut info);
        (info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber)
    }
}

/// Asks DWM for the material behind the window (`DWMWA_SYSTEMBACKDROP_TYPE`) and lays the frame over the whole client
/// area for a material, or takes both back to what every window has; true when DWM took both calls.
pub fn set_window_backdrop(window: HWND, backdrop: DwmBackdrop) -> bool {
    let (kind, extent): (DWM_SYSTEMBACKDROP_TYPE, i32) = match backdrop {
        DwmBackdrop::Untouched | DwmBackdrop::Default => (DWMSBT_AUTO, 0),
        DwmBackdrop::Mica => (DWMSBT_MAINWINDOW, -1),
        DwmBackdrop::Acrylic => (DWMSBT_TRANSIENTWINDOW, -1),
    };
    let margins = MARGINS { cxLeftWidth: extent, cxRightWidth: extent, cyTopHeight: extent, cyBottomHeight: extent };
    // SAFETY: the margins and the attribute's value (a DWORD of four bytes) are plain values that live through the calls.
    unsafe {
        let extended = DwmExtendFrameIntoClientArea(window, &raw const margins);
        let typed = DwmSetWindowAttribute(window, DWMWA_SYSTEMBACKDROP_TYPE.to::<u32>(), std::ptr::from_ref(&kind).cast::<c_void>(), 4);
        extended >= 0 && typed >= 0
    }
}

/// A contrast theme is on (`SPI_GETHIGHCONTRAST`, `HCF_HIGHCONTRASTON`); false when the system does not say.
#[must_use]
pub fn high_contrast() -> bool {
    let mut info = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>().low::<u32>(), dwFlags: 0, lpszDefaultScheme: null_mut() };
    // SAFETY: the structure is initialised with its size and lives through the call, which fills it.
    let answered = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cbSize, (&raw mut info).cast::<c_void>(), 0) };
    answered != 0 && info.dwFlags & HCF_HIGHCONTRASTON != 0
}

/// Gives a layered window (`WS_EX_LAYERED`) its opacity, 255 for one that hides what lies behind it, save the pixels
/// painted in `key` if it has one, which show it: for a child window, its parent and the material behind the parent. Its
/// mouse messages pass through those pixels too. At 0 none of it is seen while it is painted all the same: a layer starts
/// out white, and one shown before its controls had painted flashed white.
pub fn set_layer(window: HWND, key: Option<u32>, opacity: u8) {
    let flags = LWA_ALPHA | if key.is_some() { LWA_COLORKEY } else { 0 };
    // SAFETY: a plain call on a window of this thread.
    unsafe { SetLayeredWindowAttributes(window, key.unwrap_or(0), opacity, flags) };
}

/// Makes the window a layer, or a plain window again, and says whether it was not that before. Windows keeps the picture of
/// a layer, which over a material takes megabytes for a page, as long as the window is one: hidden, and made small too.
pub fn make_layer(window: HWND, layer: bool) -> bool {
    // SAFETY: reads and writes the extended style word of a window of this thread.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE).to::<isize>();
        let flag = WS_EX_LAYERED.to::<isize>();
        let wanted = if layer { style | flag } else { style & !flag };
        if wanted != style {
            SetWindowLongPtrW(window, GWL_EXSTYLE, wanted.to());
        }
        wanted != style
    }
}

/// Whether the window's painting leaves out the areas of its child windows (`WS_CLIPCHILDREN`). Over a material the
/// frame paints under its layers too, so that no colour left there from the solid background shows through their key.
pub fn set_clip_children(window: HWND, clip: bool) {
    // SAFETY: reads and writes the style word of a window of this thread.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_STYLE).to::<isize>();
        let flag = WS_CLIPCHILDREN.to::<isize>();
        let wanted = if clip { style | flag } else { style & !flag };
        if wanted != style {
            SetWindowLongPtrW(window, GWL_STYLE, wanted.to());
        }
    }
}

/// Adds `flags` to the style word of a window of this thread (a label's `SS_NOTIFY`, set once it has a tooltip).
pub fn add_style(window: HWND, flags: u32) {
    // SAFETY: reads and writes the style word of a window of this thread.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_STYLE).to::<isize>();
        SetWindowLongPtrW(window, GWL_STYLE, (style | flags.to::<isize>()).to());
    }
}

/// The stock black brush: in a window whose frame covers the client area its pixels, alpha included, are all zero, and
/// DWM shows the material there.
#[must_use]
pub fn material_brush() -> HBRUSH {
    // SAFETY: a stock object of the system, never deleted.
    unsafe { GetStockObject(BLACK_BRUSH) }
}

/// Whether the point on the screen a mouse message carries in `lparam` lies over the window.
#[must_use]
pub fn screen_point_over(window: HWND, lparam: LPARAM) -> bool {
    over_window(window, point_of(lparam))
}

/// Whether the point of the screen lies over the window.
#[must_use]
pub fn over_window(window: HWND, POINT { x, y }: POINT) -> bool {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: fills the rectangle it is given; a stale window fails the call and leaves it empty.
    unsafe { GetWindowRect(window, &raw mut rect) };
    inside_any(&[(rect.left, rect.top, rect.right, rect.bottom)], (x, y))
}

/// The point a message carries in `lparam`.
#[must_use]
pub fn point_of(lparam: LPARAM) -> POINT {
    POINT { x: lparam.low::<u16>().bits::<i16>().to::<i32>(), y: (lparam >> 16).low::<u16>().bits::<i16>().to::<i32>() }
}

/// `point` on the screen in the client coordinates of the window.
#[must_use]
pub fn client_point(window: HWND, mut point: POINT) -> POINT {
    // SAFETY: fills the structure it is given; a stale window fails the call and leaves it as it was.
    unsafe { ScreenToClient(window, &raw mut point) };
    point
}

/// The control of `parent` at a point of its client area, or a part of that control which is a window too, as the header
/// of a table is; none where its own background is. `ChildWindowFromPointEx` finds nothing where a layered parent shows
/// what lies behind it.
#[must_use]
pub fn control_at(parent: HWND, point: POINT) -> Option<HWND> {
    // SAFETY: a plain query.
    let found = unsafe { RealChildWindowFromPoint(parent, point) };
    if found.is_null() || found == parent {
        return None;
    }
    let mut inner = point;
    // SAFETY: converts the one point it is given.
    unsafe { MapWindowPoints(parent, found, &raw mut inner, 1) };
    control_at(found, inner).or(Some(found))
}

/// Gives the control a mouse message of `parent` at `point` of its client area.
pub fn send_mouse(parent: HWND, control: HWND, message: u32, wparam: WPARAM, mut point: POINT) -> LRESULT {
    // SAFETY: converts the one point it is given.
    unsafe { MapWindowPoints(parent, control, &raw mut point, 1) };
    send(control, message, wparam, ((point.y & 0xFFFF) << 16 | point.x & 0xFFFF).to::<LPARAM>())
}

/// The frame of the window that has the point of the screen.
#[must_use]
pub fn frame_at(point: POINT) -> HWND {
    // SAFETY: plain queries.
    unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) }
}

/// Asks for `WM_MOUSELEAVE` once the pointer has left the window.
pub fn tell_leave(window: HWND) {
    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>().low::<u32>(), dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
    // SAFETY: the structure is fully initialised and lives through the call.
    unsafe { TrackMouseEvent(&raw mut track) };
}

/// Whether a push button is held down.
#[must_use]
pub fn is_held(button: HWND) -> bool {
    send(button, BM_GETSTATE, 0, 0) & BST_PUSHED.to::<isize>() != 0
}

/// Whether a drop-down list shows its list.
#[must_use]
pub fn is_dropped(combo: HWND) -> bool {
    send(combo, CB_GETDROPPEDSTATE, 0, 0) != 0
}

#[must_use]
pub fn is_enabled(window: HWND) -> bool {
    // SAFETY: a plain query.
    unsafe { IsWindowEnabled(window) != 0 }
}

/// Hides where the keyboard is in the window and its controls, until a key that moves it is pressed: `IsDialogMessage` shows
/// it then. A click tells by itself what it was on.
pub fn hide_keyboard(window: HWND) {
    if shows_keyboard(window) {
        send(window, WM_CHANGEUISTATE, (UIS_SET | UISF_HIDEFOCUS << 16).to::<WPARAM>(), 0);
    }
}

/// Shows where the keyboard is: `IsDialogMessage` does it for the keys that go from one control to another, and a list keeps
/// the arrow keys to itself.
pub fn show_keyboard(window: HWND) {
    if !shows_keyboard(window) {
        send(window, WM_CHANGEUISTATE, (UIS_CLEAR | UISF_HIDEFOCUS << 16).to::<WPARAM>(), 0);
    }
}

/// Whether the window shows where the keyboard is.
#[must_use]
pub fn shows_keyboard(window: HWND) -> bool {
    send(window, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS.to::<isize>() == 0
}

/// Whether a drawn item has the keyboard and shows it.
#[must_use]
pub fn shown_focus(item: &DRAWITEMSTRUCT) -> bool {
    item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS
}

/// Whether the button is drawn by its parent, all of it: Windows need not fill it before.
#[must_use]
pub fn drawn_by_parent(button: HWND) -> bool {
    // SAFETY: reads the style word of a window of this thread.
    unsafe { GetWindowLongPtrW(button, GWL_STYLE).to::<isize>() & BS_TYPEMASK.to::<isize>() == BS_OWNERDRAW.to::<isize>() }
}

/// A brush that paints nothing.
#[must_use]
pub fn no_brush() -> HBRUSH {
    // SAFETY: a stock object of the system, never deleted.
    unsafe { GetStockObject(NULL_BRUSH) }
}

/// What the vertical scroll bar of a list or of a text of many lines tells of, none while it has no such bar.
#[must_use]
pub fn scrolled_span(control: HWND) -> Option<Span> {
    let mut info = SCROLLINFO { cbSize: size_of::<SCROLLINFO>().low::<u32>(), fMask: SIF_ALL, nMin: 0, nMax: 0, nPage: 0, nPos: 0, nTrackPos: 0 };
    // SAFETY: reads the style word of a window of this thread, and fills the structure, which is initialised with its size.
    let shown = unsafe { GetWindowLongPtrW(control, GWL_STYLE).to::<isize>() & WS_VSCROLL.to::<isize>() != 0 && GetScrollInfo(control, SB_VERT, &raw mut info) != 0 };
    shown.then(|| Span { whole: info.nMax - info.nMin + 1, seen: info.nPage.bits::<i32>(), from: info.nPos - info.nMin })
}

/// Scrolls a list or a text of many lines so that the part in view begins at `from` of its `scrolled_span`.
pub fn scroll_control_to(control: HWND, from: i32) {
    let Some(span) = scrolled_span(control) else { return };
    if from == span.from {
        return;
    }
    let mut row = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if class_of(control) == LIST_VIEW_CLASS && send(control, LVM_GETITEMRECT, 0, std::ptr::from_mut(&mut row).to::<LPARAM>()) != 0 {
        // A table is scrolled by pixels, by whole rows.
        send(control, LVM_SCROLL, 0, ((from - span.from) * (row.bottom - row.top)).to::<LPARAM>());
        return;
    }
    send(control, WM_VSCROLL, (SB_THUMBPOSITION.bits::<u32>() | from.bits::<u32>() << 16).to::<WPARAM>(), 0);
}

fn class_of(window: HWND) -> String {
    let mut name = [0_u16; 64];
    // SAFETY: the buffer lives through the call and is as long as the call is told.
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len().low::<i32>()) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

/// Puts the window above its siblings.
pub fn raise(window: HWND) {
    // SAFETY: a plain request for a window of this thread.
    unsafe { SetWindowPos(window, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

/// The menus of the program, that of the icon and those of the fields, in the scheme of its windows (`MENU_SCHEME_MIN_BUILD`).
/// Not at all on an older Windows, where they stay as the system has them.
pub fn set_menu_scheme(dark: bool) {
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    if windows_version().2 < MENU_SCHEME_MIN_BUILD {
        return;
    }
    let library = wide("uxtheme.dll");
    // SAFETY: the library is loaded with the program's controls and stays; the functions, looked up by the numbers they are
    // exported under, take and return what the types say.
    unsafe {
        let library = GetModuleHandleW(library.as_ptr());
        let choose = GetProcAddress(library, std::ptr::without_provenance(SET_PREFERRED_APP_MODE_ORDINAL));
        let flush = GetProcAddress(library, std::ptr::without_provenance(FLUSH_MENU_THEMES_ORDINAL));
        if let (Some(choose), Some(flush)) = (choose, flush) {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(i32) -> i32>(choose)(if dark { FORCE_DARK } else { FORCE_LIGHT });
            std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn()>(flush)();
        }
    }
}

/// Whether the point a mouse button message of `parent` carries in `lparam`, in `parent`'s client coordinates, lies
/// over the window.
pub fn client_point_over(parent: HWND, lparam: LPARAM, window: HWND) -> bool {
    let mut point = point_of(lparam);
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: both calls fill the structure they are given; a stale window fails the call and leaves it as it was.
    unsafe {
        ClientToScreen(parent, &raw mut point);
        GetWindowRect(window, &raw mut rect);
    }
    inside_any(&[(rect.left, rect.top, rect.right, rect.bottom)], (point.x, point.y))
}

// -------------------------------------------------------------------------------------- owner-drawn buttons

const STATE_CHECKED: isize = 1;
const STATE_MODIFIED: isize = 2;

pub fn is_checked(window: HWND) -> bool {
    // SAFETY: reads the word this module stores in the window's user data.
    unsafe { GetWindowLongPtrW(window, GWLP_USERDATA).to::<isize>() & STATE_CHECKED != 0 }
}

pub fn set_checked(window: HWND, checked: bool) {
    // SAFETY: as above, and a repaint request.
    unsafe {
        let state = GetWindowLongPtrW(window, GWLP_USERDATA).to::<isize>() & !STATE_CHECKED;
        SetWindowLongPtrW(window, GWLP_USERDATA, (state | if checked { STATE_CHECKED } else { 0 }).to());
    }
    invalidate(window);
}

/// A setting changed away from its default shows its label in the accent colour.
pub fn set_modified(window: HWND, modified: bool) {
    // SAFETY: as above.
    unsafe {
        let state = GetWindowLongPtrW(window, GWLP_USERDATA).to::<isize>() & !STATE_MODIFIED;
        SetWindowLongPtrW(window, GWLP_USERDATA, (state | if modified { STATE_MODIFIED } else { 0 }).to());
    }
    invalidate(window);
}

fn rgb(color: Rgb) -> u32 {
    color.colorref()
}

fn with_pen_and_brush(hdc: *mut c_void, pen_color: u32, pen_width: i32, brush: HBRUSH, draw: impl FnOnce()) {
    // SAFETY: the pen is made, selected, used and deleted here; the previous objects are selected back.
    unsafe {
        let pen = CreatePen(PS_SOLID, pen_width, pen_color);
        let old_pen = SelectObject(hdc, pen);
        let old_brush = SelectObject(hdc, brush);
        draw();
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(pen);
    }
}

fn draw_text(hdc: *mut c_void, text: &str, rect: &mut RECT, flags: u32) {
    let text: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the buffer and the rectangle live through the call.
    unsafe { DrawTextW(hdc, text.as_ptr(), text.len().low::<i32>(), rect, flags) };
}

/// What a control is drawn with over a material: on the colour key `key`, through which its card shows, and the text of a
/// setting changed from its default in `accent`.
#[derive(Clone, Copy)]
pub struct Ink {
    pub key: Rgb,
    pub accent: Rgb,
}

/// Draws a check box or a radio button (the owner-drawn kind keeps its colours in both schemes).
pub fn draw_choice(item: &DRAWITEMSTRUCT, brushes: &Brushes, font: HFONT, dpi: i32, radio: bool, ink: Option<Ink>) {
    let palette = &brushes.palette;
    let hdc = item.hDC;
    let rect = item.rcItem;
    // SAFETY: reads the state word of the item's window.
    let state = (unsafe { GetWindowLongPtrW(item.hwndItem, GWLP_USERDATA) }).to::<isize>();
    let (checked, modified) = (state & STATE_CHECKED != 0, state & STATE_MODIFIED != 0);
    let size = scaled(16, dpi);
    let top = rect.top + scaled(1, dpi);
    // SAFETY: draws into the device context the system gave for this paint; the font is selected and put back.
    unsafe {
        let (left, right, bottom) = (rect.left + 1, rect.left + 1 + size, top + size);
        if let Some(Ink { key, .. }) = ink {
            let ground = solid_brush(key);
            FillRect(hdc, &raw const rect, ground);
            DeleteObject(ground);
            let (line, inside) = if checked { (palette.accent, palette.accent) } else { (palette.muted, key) };
            frame_round(hdc, &RECT { left, top, right, bottom }, scaled(crate::constants::FACE_CORNER_PIXELS, dpi), 1, line, inside, key);
        } else {
            FillRect(hdc, &raw const rect, brushes.content);
            let face = if checked && !radio { CreateSolidBrush(rgb(palette.accent)) } else { CreateSolidBrush(rgb(palette.field)) };
            let outline = if checked { rgb(palette.accent) } else { rgb(palette.muted) };
            with_pen_and_brush(hdc, outline, 1, face, || {
                if radio {
                    Ellipse(hdc, left, top, right, bottom);
                } else {
                    Rectangle(hdc, left, top, right, bottom);
                }
            });
            DeleteObject(face);
        }
        let old_font = SelectObject(hdc, font);
        if checked {
            if radio {
                let dot = CreateSolidBrush(rgb(palette.accent));
                let inset = scaled(4, dpi);
                with_pen_and_brush(hdc, rgb(palette.accent), 1, dot, || {
                    Ellipse(hdc, left + inset, top + inset, right - inset, bottom - inset);
                });
                DeleteObject(dot);
            } else {
                let pen = CreatePen(PS_SOLID, scaled(2, dpi).max(2), rgb(palette.on_accent));
                let old_pen = SelectObject(hdc, pen);
                let unit = size.to::<f32>() / 16.0;
                let at = |x: f32, y: f32| ((left.to::<f32>() + x * unit).to::<i32>(), (top.to::<f32>() + y * unit).to::<i32>());
                let (x1, y1) = at(3.5, 8.5);
                let (x2, y2) = at(6.5, 11.5);
                let (x3, y3) = at(12.5, 4.5);
                MoveToEx(hdc, x1, y1, null_mut());
                LineTo(hdc, x2, y2);
                LineTo(hdc, x3, y3);
                SelectObject(hdc, old_pen);
                DeleteObject(pen);
            }
        }
        SetBkMode(hdc, TRANSPARENT.bits::<i32>());
        SetTextColor(hdc, if modified { rgb(ink.map_or(palette.accent_text, |ink| ink.accent)) } else { rgb(palette.foreground) });
        let mut text_rect = RECT { left: right + scaled(8, dpi), top: rect.top, right: rect.right, bottom: rect.bottom };
        let text = text_of(item.hwndItem);
        draw_text(hdc, &text, &mut text_rect, DT_WORDBREAK | DT_NOPREFIX | DT_LEFT);
        if shown_focus(item) {
            DrawFocusRect(hdc, &RECT { left: text_rect.left - 2, top: rect.top, right: rect.right, bottom: rect.bottom });
        }
        SelectObject(hdc, old_font);
    }
}

/// Draws one of the sidebar's navigation buttons: flat, in `face` on `ground`, its corners rounded by `radius`.
pub fn draw_navigation(item: &DRAWITEMSTRUCT, face: Rgb, ground: Rgb, radius: i32, text: Rgb, font: HFONT, dpi: i32) {
    let hdc = item.hDC;
    let mut rect = item.rcItem;
    fill_round(hdc, &rect, 0, ground, ground);
    if face != ground {
        fill_round(hdc, &rect, radius, face, ground);
    }
    if shown_focus(item) {
        frame_round(hdc, &shrunk(&rect, 2), radius, 1, text, face, face);
    }
    // SAFETY: draws into the device context of this paint; the font is selected and put back.
    unsafe {
        let old_font = SelectObject(hdc, font);
        SetBkMode(hdc, TRANSPARENT.bits::<i32>());
        SetTextColor(hdc, text.colorref());
        rect.left += scaled(crate::constants::NAVIGATION_BUTTON_PADDING_X_PIXELS, dpi);
        draw_text(hdc, &text_of(item.hwndItem), &mut rect, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX);
        SelectObject(hdc, old_font);
    }
}

pub fn fill_rect(hdc: *mut c_void, rect: &RECT, brush: HBRUSH) {
    // SAFETY: draws into a device context of this thread.
    unsafe { FillRect(hdc, rect, brush) };
}

/// Whether the message asks for the contents of a window: `WM_PAINT`, or `WM_PRINTCLIENT`, which gives the picture to draw them into
/// (`paint_whole`).
#[must_use]
pub fn asks_to_paint(message: u32) -> bool {
    matches!(message, WM_PAINT | WM_PRINTCLIENT)
}

/// Answers a message that asks for the contents of the window (`asks_to_paint`) with what `draw` puts into the device context it is given,
/// all of it at once (`at_once`). `draw` is told what part of the window is to be painted.
pub fn paint(window: HWND, message: u32, wparam: WPARAM, draw: impl FnOnce(*mut c_void, &RECT)) {
    if message == WM_PRINTCLIENT {
        draw(wparam.pointer_mut::<c_void>(), &client_rect(window));
        return;
    }
    // SAFETY: PAINTSTRUCT is plain data BeginPaint fills; EndPaint balances it on the same window.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(window, &raw mut paint);
        at_once(hdc, &paint.rcPaint, |hdc| draw(hdc, &paint.rcPaint));
        EndPaint(window, &raw const paint);
    }
}

/// Puts all that `draw` draws in `rect` into the device context at once: drawn piece by piece, a check box was now and then
/// on the screen with its box filled and without its tick and its text.
pub fn at_once(hdc: *mut c_void, rect: &RECT, draw: impl FnOnce(*mut c_void)) {
    let mut whole = null_mut();
    // SAFETY: the rectangle lives through the call, which gives the device context of the buffer.
    let buffer = unsafe { BeginBufferedPaint(hdc, rect, BPBF_COMPATIBLEBITMAP, null(), &raw mut whole) };
    draw(if buffer == 0 { hdc } else { whole });
    if buffer != 0 {
        // SAFETY: ends the buffer begun above.
        unsafe { EndBufferedPaint(buffer, 1) };
    }
}

/// Calls `draw` for every frame of the screen in the next `milliseconds` with a part of 255 that grows, faster at first:
/// something gives way to something else. Not at all where the animations of Windows are off; and it ends early for a press
/// that waits, so that quick clicks are not held up.
pub fn for_frames(milliseconds: u32, mut draw: impl FnMut(u8)) {
    let mut animated: i32 = 1;
    // SAFETY: fills the BOOL it is given.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animated).cast::<c_void>(), 0) };
    if animated == 0 {
        return;
    }
    let start = Instant::now();
    loop {
        let left = milliseconds.saturating_sub(start.elapsed().as_millis().low::<u32>());
        // SAFETY: a plain query of the messages of this thread.
        let pressed = unsafe { GetQueueStatus(QS_KEY | QS_MOUSEBUTTON) } >> 16;
        if left == 0 || pressed != 0 {
            return;
        }
        draw((255 - 255 * left * left / (milliseconds * milliseconds)).low::<u8>());
        // SAFETY: waits for the next frame of the compositor; one that is not there fails the call.
        if unsafe { DwmFlush() } < 0 {
            return;
        }
    }
}

#[must_use]
pub fn same(one: &RECT, other: &RECT) -> bool {
    (one.left, one.top, one.right, one.bottom) == (other.left, other.top, other.right, other.bottom)
}

/// `rect` less `by` pixels on every side.
#[must_use]
pub fn shrunk(rect: &RECT, by: i32) -> RECT {
    RECT { left: rect.left + by, top: rect.top + by, right: rect.right - by, bottom: rect.bottom - by }
}

/// Fills `rect` with `color`, its corners rounded by `radius` and softened against `ground`, the colour it stands on.
pub fn fill_round(hdc: *mut c_void, rect: &RECT, radius: i32, color: Rgb, ground: Rgb) {
    let radius = radius.min((rect.right - rect.left) / 2).min((rect.bottom - rect.top) / 2).max(0);
    let brush = solid_brush(color);
    fill_rect(hdc, &RECT { top: rect.top + radius, bottom: rect.bottom - radius, ..*rect }, brush);
    for y in 0..radius {
        let (above, below) = (rect.top + y, rect.bottom - 1 - y);
        let mut x = 0;
        while x < radius && corner_cover(radius, x, y) < CORNER_POINTS {
            let shade = color.mixed(ground, corner_cover(radius, x, y), CORNER_POINTS).colorref();
            for (at, row) in [(rect.left + x, above), (rect.right - 1 - x, above), (rect.left + x, below), (rect.right - 1 - x, below)] {
                // SAFETY: draws into a device context of this thread.
                unsafe { SetPixelV(hdc, at, row, shade) };
            }
            x += 1;
        }
        for row in [above, below] {
            fill_rect(hdc, &RECT { left: rect.left + x, top: row, right: rect.right - x, bottom: row + 1 }, brush);
        }
    }
    delete_object(brush);
}

/// A line `width` pixels wide along the inside of `rect` rounded by `radius`, around `inside`.
pub fn frame_round(hdc: *mut c_void, rect: &RECT, radius: i32, width: i32, line: Rgb, inside: Rgb, ground: Rgb) {
    fill_round(hdc, rect, radius, line, ground);
    fill_round(hdc, &shrunk(rect, width), radius - width, inside, line);
}

/// One line of `text` in the middle of the height of `rect`, `side` (`DT_LEFT`, `DT_CENTER`) across it, cut with dots where
/// it does not fit.
pub fn draw_line(hdc: *mut c_void, text: &str, rect: &RECT, font: HFONT, color: u32, side: u32) {
    let mut rect = *rect;
    // SAFETY: the font is selected into the device context of this paint and put back.
    unsafe {
        let old = SelectObject(hdc, font);
        SetBkMode(hdc, TRANSPARENT.bits::<i32>());
        SetTextColor(hdc, color);
        draw_text(hdc, text, &mut rect, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | side);
        SelectObject(hdc, old);
    }
}

pub fn draw_label_text(hdc: *mut c_void, text: &str, rect: &mut RECT, font: HFONT, color: u32) {
    // SAFETY: the font is selected into the device context of this paint and put back.
    unsafe {
        let old = SelectObject(hdc, font);
        SetBkMode(hdc, TRANSPARENT.bits::<i32>());
        SetTextColor(hdc, color);
        draw_text(hdc, text, rect, DT_SINGLELINE | DT_LEFT | DT_NOPREFIX);
        SelectObject(hdc, old);
    }
}

/// `text` wrapped at the width of `rect`, as `wrapped_height` measures it.
pub fn draw_wrapped_text(hdc: *mut c_void, text: &str, rect: &mut RECT, font: HFONT, color: u32) {
    // SAFETY: the font is selected into the device context of this paint and put back.
    unsafe {
        let old = SelectObject(hdc, font);
        SetBkMode(hdc, TRANSPARENT.bits::<i32>());
        SetTextColor(hdc, color);
        draw_text(hdc, text, rect, DT_WORDBREAK | DT_LEFT | DT_NOPREFIX);
        SelectObject(hdc, old);
    }
}

/// The outline of a section: a one-pixel rectangle.
pub fn frame_rect(hdc: *mut c_void, rect: &RECT, color: u32) {
    // SAFETY: a pen made and deleted here; a null brush leaves the inside as it is.
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color);
        let old_pen = SelectObject(hdc, pen);
        let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
        Rectangle(hdc, rect.left, rect.top, rect.right, rect.bottom);
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
        DeleteObject(pen);
    }
}

// ------------------------------------------------------------------------------------------------------ the wheel

unsafe extern "system" fn wheel_guard(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if message == WM_MOUSEWHEEL {
        // The wheel scrolls the page; it never changes the value of a combo box or a number box the pointer is over.
        send(parent_of(window), WM_MOUSEWHEEL, wparam, lparam);
        return 0;
    }
    // SAFETY: passes the message on with the arguments the system gave.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

pub fn guard_wheel(window: HWND) {
    // SAFETY: the procedure is a plain function that outlives the window.
    unsafe { SetWindowSubclass(window, Some(wheel_guard), WHEEL_GUARD_SUBCLASS_ID, 0) };
}

// ------------------------------------------------------------------------------------------------- list boxes

pub fn listbox_reset(window: HWND, items: &[String]) {
    send(window, LB_RESETCONTENT, 0, 0);
    for item in items {
        let text = wide(item);
        send(window, LB_ADDSTRING, 0, text.as_ptr().to::<LPARAM>());
    }
}

pub fn listbox_selected(window: HWND) -> Option<String> {
    let index = send(window, LB_GETCURSEL, 0, 0);
    if index < 0 {
        return None;
    }
    let length = (send(window, LB_GETTEXTLEN, index.bits::<WPARAM>(), 0).max(0)).bits::<usize>();
    let mut buffer = vec![0u16; length + 1];
    send(window, LB_GETTEXT, index.bits::<WPARAM>(), buffer.as_mut_ptr().to::<LPARAM>());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

// ------------------------------------------------------------------------------------------------------ combos

/// A drop-down list with its selection field `field_height` tall and room for `rows` entries.
pub fn combo_set_field_height(window: HWND, field_height: i32) {
    send(window, CB_SETITEMHEIGHT, usize::MAX, field_height.to::<LPARAM>());
}

/// The list a drop-down list drops takes the scheme by itself: in the dark one its scroll bar stayed white.
pub fn combo_list_theme(window: HWND, dark: bool) {
    // SAFETY: COMBOBOXINFO is plain data that lives through the call.
    let list = unsafe {
        let mut info: COMBOBOXINFO = std::mem::zeroed();
        info.cbSize = (size_of::<COMBOBOXINFO>()).low::<u32>();
        if GetComboBoxInfo(window, &raw mut info) == 0 { null_mut() } else { info.hwndList }
    };
    if !list.is_null() {
        apply_control_theme(list, dark, Themed::Explorer);
    }
}

pub fn combo_reset(window: HWND, items: &[String]) {
    send(window, CB_RESETCONTENT, 0, 0);
    for item in items {
        let text = wide(item);
        send(window, CB_ADDSTRING, 0, text.as_ptr().to::<LPARAM>());
    }
}

/// Selects the entry with exactly this text; false when there is none.
pub fn combo_select_text(window: HWND, text: &str) -> bool {
    let wide_text = wide(text);
    let found = send(window, CB_FINDSTRINGEXACT, usize::MAX, wide_text.as_ptr().to::<LPARAM>());
    if found < 0 {
        send(window, CB_SETCURSEL, usize::MAX, 0);
        return false;
    }
    send(window, CB_SETCURSEL, found.bits::<WPARAM>(), 0);
    true
}

pub fn combo_selected_text(window: HWND) -> Option<String> {
    let index = send(window, CB_GETCURSEL, 0, 0);
    if index < 0 {
        return None;
    }
    let length = (send(window, CB_GETLBTEXTLEN, index.bits::<WPARAM>(), 0).max(0)).bits::<usize>();
    let mut buffer = vec![0u16; length + 1];
    send(window, CB_GETLBTEXT, index.bits::<WPARAM>(), buffer.as_mut_ptr().to::<LPARAM>());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

pub fn combo_selected_index(window: HWND) -> Option<usize> {
    usize::try_from(send(window, CB_GETCURSEL, 0, 0)).ok()
}

// ----------------------------------------------------------------------------------------------------- list views

pub const LIST_VIEW_CLASS: &str = "SysListView32";

#[must_use]
pub fn list_view_styles() -> u32 {
    LVS_REPORT | LVS_SHOWSELALWAYS
}

/// Report-style list with whole-row selection and the given columns (title, width).
pub fn list_view_setup(window: HWND, columns: &[(&str, i32)]) {
    send(window, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER).to::<LPARAM>());
    for (index, (title, width)) in columns.iter().enumerate() {
        let mut text = wide(title);
        // SAFETY: LVCOLUMNW is plain data; the text pointer lives through the SendMessage call.
        let mut column: LVCOLUMNW = unsafe { std::mem::zeroed() };
        column.mask = LVCF_TEXT | LVCF_WIDTH;
        column.cx = *width;
        column.pszText = text.as_mut_ptr();
        send(window, LVM_INSERTCOLUMNW, index, std::ptr::from_ref(&column).to::<LPARAM>());
    }
}

/// The columns of a table, `designed` as wide, all narrower by the same share where it has no `room` for them: a table wider
/// than its place is scrolled sideways, on a bar of Windows.
pub fn list_view_fit(window: HWND, designed: &[i32], room: i32) {
    let whole = designed.iter().sum::<i32>().max(1);
    for (index, width) in designed.iter().enumerate() {
        send(window, LVM_SETCOLUMNWIDTH, index, (width * room.min(whole) / whole).to::<LPARAM>());
    }
}

pub fn list_view_colors(window: HWND, background: u32, text: u32) {
    send(window, LVM_SETBKCOLOR, 0, background.to::<LPARAM>());
    send(window, LVM_SETTEXTBKCOLOR, 0, background.to::<LPARAM>());
    send(window, LVM_SETTEXTCOLOR, 0, text.to::<LPARAM>());
}

/// The names of the columns in the dark scheme: a list hands its own theme and colours to its rows alone, and the names
/// stayed black on white. The theme of the header draws its dark background, the list gives its text the colour `text`.
/// The header of a table: the names of its columns.
#[must_use]
pub fn list_view_header(window: HWND) -> HWND {
    send(window, LVM_GETHEADER, 0, 0).pointer_mut::<c_void>()
}

/// The names of the columns of a table and the places of them in its header.
#[must_use]
pub fn header_names(header: HWND) -> Vec<(String, RECT)> {
    let count = usize::try_from(send(header, HDM_GETITEMCOUNT, 0, 0)).unwrap_or(0);
    let mut names = Vec::with_capacity(count);
    for index in 0..count {
        let (mut buffer, mut place) = ([0_u16; COLUMN_NAME_MAX_CHARACTERS], RECT { left: 0, top: 0, right: 0, bottom: 0 });
        // SAFETY: HDITEMW is plain data.
        let mut item: HDITEMW = unsafe { std::mem::zeroed() };
        item.mask = HDI_TEXT;
        item.pszText = buffer.as_mut_ptr();
        item.cchTextMax = COLUMN_NAME_MAX_CHARACTERS.low::<i32>();
        send(header, HDM_GETITEMW, index, std::ptr::from_mut(&mut item).to::<LPARAM>());
        send(header, HDM_GETITEMRECT, index, std::ptr::from_mut(&mut place).to::<LPARAM>());
        let length = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
        names.push((String::from_utf16_lossy(&buffer[..length]), place));
    }
    names
}

pub fn list_view_dark_header(window: HWND, text: u32) {
    let header = list_view_header(window);
    let theme = wide("DarkMode_ItemsView");
    // SAFETY: the name is NUL-terminated and a null class list keeps the header's own; the procedure is a plain function
    // that outlives the list.
    unsafe {
        SetWindowTheme(header, theme.as_ptr(), null());
        SetWindowSubclass(window, Some(header_text), HEADER_TEXT_SUBCLASS_ID, text.to::<usize>());
    }
}

/// The header of a list asks the list, its parent, how to draw each name of a column; `color` is the text's.
unsafe extern "system" fn header_text(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, color: usize) -> LRESULT {
    if message == WM_NOTIFY {
        // SAFETY: for this message `lparam` points at a notification that starts with an NMHDR; the one of this code is an
        // NMCUSTOMDRAW whose device context is good for the call.
        unsafe {
            if (*lparam.pointer::<NMHDR>()).code == NM_CUSTOMDRAW {
                let draw = &*lparam.pointer::<NMCUSTOMDRAW>();
                if draw.dwDrawStage == CDDS_PREPAINT {
                    return CDRF_NOTIFYITEMDRAW.to::<LRESULT>();
                }
                SetTextColor(draw.hdc, color.low::<u32>());
                return CDRF_DODEFAULT.to::<LRESULT>();
            }
        }
    }
    // SAFETY: passes the message on with the arguments the system gave.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

pub fn list_view_set_rows(window: HWND, rows: &[Vec<String>]) {
    send(window, LVM_DELETEALLITEMS, 0, 0);
    send(window, LVM_SETITEMCOUNT, rows.len(), 0);
    for (index, row) in rows.iter().enumerate() {
        for (column, cell) in row.iter().enumerate() {
            let mut text = wide(cell);
            // SAFETY: LVITEMW is plain data; the text pointer lives through the SendMessage call.
            let mut item: LVITEMW = unsafe { std::mem::zeroed() };
            item.mask = LVIF_TEXT;
            item.iItem = index.low::<i32>();
            item.iSubItem = column.low::<i32>();
            item.pszText = text.as_mut_ptr();
            if column == 0 {
                send(window, LVM_INSERTITEMW, 0, std::ptr::from_ref(&item).to::<LPARAM>());
            } else {
                send(window, LVM_SETITEMTEXTW, index, std::ptr::from_ref(&item).to::<LPARAM>());
            }
        }
    }
}

pub fn list_view_selected(window: HWND) -> Vec<usize> {
    let mut selected = Vec::new();
    let mut from: isize = -1;
    loop {
        let next = send(window, LVM_GETNEXTITEM, from.bits::<WPARAM>(), LVNI_SELECTED.to::<LPARAM>());
        if next < 0 {
            break;
        }
        selected.push(next.bits::<usize>());
        from = next;
    }
    selected
}


// ------------------------------------------------------------------------------------------------- the dialogs

/// A message box over `owner`: an information box, an error, or a question answered yes or no.
pub fn message_box(owner: HWND, title: &str, text: &str, kind: MessageKind) -> bool {
    let (title, text) = (wide(title), wide(text));
    let style = match kind {
        MessageKind::Information => MB_OK | MB_ICONINFORMATION,
        MessageKind::Error => MB_OK | MB_ICONERROR,
        MessageKind::Question => MB_YESNO | MB_ICONQUESTION,
    };
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let answer = unsafe { MessageBoxW(owner, text.as_ptr(), title.as_ptr(), style) };
    answer == windows_sys::Win32::UI::WindowsAndMessaging::IDYES || kind != MessageKind::Question
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    Information,
    Error,
    Question,
}

fn pick_file(owner: HWND, title: &str, filter_spec: &str) -> Option<String> {
    let title = wide(title);
    let mut filter: Vec<u16> = filter_spec.encode_utf16().collect();
    filter.push(0);
    let mut buffer = vec![0u16; 1024];
    // SAFETY: OPENFILENAMEW is plain data; the buffers and strings live through the call.
    unsafe {
        let mut dialog: OPENFILENAMEW = std::mem::zeroed();
        dialog.lStructSize = (size_of::<OPENFILENAMEW>()).low::<u32>();
        dialog.hwndOwner = owner;
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrFile = buffer.as_mut_ptr();
        dialog.nMaxFile = buffer.len().low::<u32>();
        dialog.lpstrTitle = title.as_ptr();
        dialog.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY;
        if GetOpenFileNameW(&raw mut dialog) == 0 {
            return None;
        }
    }
    let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}

/// The open-file dialog for programs: `*.exe` first, then every file. None when the user cancels.
pub fn pick_executable(owner: HWND, title: &str) -> Option<String> {
    pick_file(owner, title, "Приложения Windows\0*.exe\0Все файлы\0*.*\0")
}

/// The open-file dialog for custom correction sounds (`*.wav`). None when the user cancels.
pub fn pick_sound_file(owner: HWND, title: &str) -> Option<String> {
    pick_file(owner, title, "Звуковые файлы WAV\0*.wav\0Все файлы\0*.*\0")
}

/// The colour dialog of Windows with `current` chosen in it, which is also the first of the colours it offers as the user's
/// own. None when the user cancels.
pub fn pick_color(owner: HWND, current: Rgb) -> Option<Rgb> {
    let mut own = [0x00ff_ffff_u32; 16];
    own[0] = current.colorref();
    // SAFETY: CHOOSECOLORW is plain data; the sixteen colours it points at live through the call.
    unsafe {
        let mut dialog: CHOOSECOLORW = std::mem::zeroed();
        dialog.lStructSize = (size_of::<CHOOSECOLORW>()).low::<u32>();
        dialog.hwndOwner = owner;
        dialog.rgbResult = current.colorref();
        dialog.lpCustColors = own.as_mut_ptr();
        dialog.Flags = CC_RGBINIT | CC_FULLOPEN;
        (ChooseColorW(&raw mut dialog) != 0).then(|| Rgb::from_colorref(dialog.rgbResult))
    }
}

/// Hears, on the sound thread, why the chosen file did not play, in words for the user.
pub type SoundReport = Box<dyn FnOnce(String) + Send>;

/// A correction sound asked for: `general.sound_file` as stored, and who hears why it did not play.
struct SoundRequest {
    file: String,
    report: Option<SoundReport>,
}

/// The correction sound's thread, started with the first sound; None when the system refused a thread.
static SOUND_THREAD: OnceLock<Option<SyncSender<SoundRequest>>> = OnceLock::new();

/// The correction sound: the WAV file at `sound_file` through `PlaySound`, or the system's alert sound when no file is
/// set or the file cannot play. A thread of its own looks at the file and plays it, so a slow disk or a share out of
/// reach never holds the window or the tray; a sound asked for while that thread is still busy with the one before is
/// dropped. `report` hears why the file did not play.
pub fn play_correction_sound(sound_file: &str, report: Option<SoundReport>) {
    let thread = SOUND_THREAD.get_or_init(|| {
        let (sender, inbox) = sync_channel::<SoundRequest>(1);
        std::thread::Builder::new().name("ks-sound".to_owned()).spawn(move || play_sounds(&inbox)).ok().map(|_| sender)
    });
    if let Some(sender) = thread {
        let _ = sender.try_send(SoundRequest { file: sound_file.to_owned(), report });
    }
}

/// The sound thread. A file plays by itself (SND_ASYNC) while the thread waits for the next sound: the next one stops it
/// (`PlaySound` without `SND_NOSTOP`), and so does the end of `CORRECTION_SOUND_LONGEST_SECONDS`. The time is counted
/// for the sound that plays now alone, so it never cuts off a later one.
fn play_sounds(inbox: &Receiver<SoundRequest>) {
    let mut next = inbox.recv().ok();
    while let Some(request) = next {
        next = if play_sound(request) {
            match inbox.recv_timeout(Duration::from_secs(CORRECTION_SOUND_LONGEST_SECONDS)) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => {
                    stop_sound();
                    inbox.recv().ok()
                }
                Err(RecvTimeoutError::Disconnected) => None,
            }
        } else {
            inbox.recv().ok()
        };
    }
}

/// Starts the file of `request`, or rings the system's alert sound and tells `report` why the file did not play. Says
/// whether the file plays.
fn play_sound(request: SoundRequest) -> bool {
    let path = ks_text::pystr::strip(&request.file);
    let problem = if path.is_empty() {
        None
    } else if let Some(problem) = windows_sound_file_problem(path, &sound_file_head) {
        Some(problem)
    } else {
        let name = wide(path);
        // SAFETY: `name` is NUL-terminated and lives through the call; SND_ASYNC returns at once, and SND_NODEFAULT
        // keeps the default sound from standing in for a file that does not play.
        let played = unsafe { PlaySoundW(name.as_ptr(), null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
        if played != 0 {
            return true;
        }
        Some(format!("Windows не сыграла файл {path}. Она играет только файлы WAV."))
    };
    stop_sound();
    // SAFETY: plays the system alert sound.
    unsafe { windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(MB_OK) };
    if let (Some(problem), Some(report)) = (problem, request.report) {
        report(problem);
    }
    false
}

/// Stops the file that plays, if any.
fn stop_sound() {
    // SAFETY: a null name stops the waveform sound playing now ("If this parameter is NULL, any currently playing
    // waveform sound is stopped").
    unsafe { PlaySoundW(null(), null_mut(), 0) };
}

/// Puts text on the clipboard as Unicode text; false when the clipboard is held by another program.
pub fn set_clipboard_text(owner: HWND, text: &str) -> bool {
    let units = wide(text);
    let bytes = units.len() * 2;
    // SAFETY: the memory block is sized for the text and handed to the clipboard, which owns it after SetClipboardData; the
    // clipboard is closed on every path that opened it.
    unsafe {
        if OpenClipboard(owner) == 0 {
            return false;
        }
        EmptyClipboard();
        let block = GlobalAlloc(GMEM_MOVEABLE, bytes);
        let mut stored = false;
        if !block.is_null() {
            let target = GlobalLock(block).cast::<u16>();
            if !target.is_null() {
                std::ptr::copy_nonoverlapping(units.as_ptr(), target, units.len());
                GlobalUnlock(block);
                // CF_UNICODETEXT
                stored = !SetClipboardData(13, block).is_null();
            }
        }
        CloseClipboard();
        stored
    }
}

/// A brush of one colour; the caller deletes it with `delete_object`.
#[must_use]
pub fn solid_brush(color: Rgb) -> HBRUSH {
    // SAFETY: a plain colour brush.
    unsafe { CreateSolidBrush(color.colorref()) }
}

/// The colours a control's paint uses when the system asks the parent (`WM_CTLCOLOR*`).
pub fn set_label_colors(hdc: *mut c_void, foreground: u32, background: u32) {
    // SAFETY: sets colours of the device context the system gave for this message.
    unsafe {
        SetTextColor(hdc, foreground);
        windows_sys::Win32::Graphics::Gdi::SetBkColor(hdc, background);
    }
}

pub fn control_with_id(parent: HWND, id: usize) -> HWND {
    // SAFETY: takes a handle and a number by value.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(parent, id.low::<i32>()) }
}
