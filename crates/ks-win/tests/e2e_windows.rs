//! The real thing on Windows: the low-level hook, then the installed program against an edit control of this process,
//! keys through `SendInput`, corrections through `SendInput` back. Runs with `KS_E2E_BINARY` naming the program; otherwise,
//! and on other systems, it says so and passes.

#![cfg_attr(windows, expect(unsafe_code, reason = "calls into Win32"))]
#![cfg_attr(windows, expect(clippy::disallowed_types, clippy::disallowed_macros, clippy::disallowed_methods, reason = "temporary: these tests still build and read their JSON as untyped trees; step 7 of the strict-json plan types them and removes this"))]
#[cfg(not(windows))]
fn main() {
    println!("the Windows end-to-end test runs on Windows only, skipped");
}

#[cfg(windows)]
fn main() {
    scenario::main();
}

#[cfg(windows)]
mod scenario {
    use ks_cast::To as _;

    use std::path::{Path, PathBuf};
    use std::process::{Child, Command};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use ks_config::config::SettingsStore;
    use ks_config::constants::{APPEARANCE_WINDOW_SCALE, DETECTION_CONTEXT_AWARE, DETECTION_CONVERT_LAST_KEY, DETECTION_EARLY_SWITCH, DETECTION_ENGLISH_KEY, DETECTION_INJECTED_INPUT, ENABLED, HOTKEYS_SELECTION_LAYOUT, HOTKEYS_TOGGLE};
    use ks_config::history::HistoryStore;
    use ks_config::learning::LearningStore;
    use ks_config::snippets::SnippetStore;
    use ks_ui::constants::{HINT_TYPING_SETTLE_SECONDS, WINDOW_SCALE_PERCENTS};
    use ks_ui::hints::catalogue::LAYOUT_SWITCH_KEY_TITLE;
    use ks_ui::hints::{Click, HINT_NEVER_LABEL, HINT_OK_LABEL, HINT_UNDO_REMEMBERED_LABEL, REMEMBERED_HINT_ID};
    use ks_ui::tray_model::{SETTINGS_LABEL, TROUBLE_PREFIX};
    use ks_ui::trouble::Trouble;
    use ks_win::constants::{BAR_CLASS, BASE_DPI, CF_UNICODETEXT, CLIPBOARD_SNAPSHOT_MAX_BYTES, CHOICE_CONTROL_WIDTH_PIXELS, HINT_CARD_CLASS, MAIN_WINDOW_MIN_WIDTH_PIXELS, PAGE_CLASS, SCI_GETCHARAT, SCI_GETCODEPAGE, SCI_GETLENGTH, SCI_GETSELECTIONEMPTY, SCI_GETSELECTIONEND, SCI_GETSELECTIONS, SCINTILLA_WINDOW_CLASS, SETTINGS_WINDOW_CLASS, SHELL_TRAY_WINDOW_CLASSES, VK_BACK, VK_CAPITAL, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LSHIFT, VK_LCONTROL, VK_PAUSE, VK_RCONTROL, VK_RETURN, VK_RSHIFT, VK_SHIFT, VK_TAB, WM_TRAY, PICK_HOTKEY_LABEL, PICK_HOTKEY_PROMPT, PICK_HOTKEY_MODIFIER_PROMPT, VK_CONTROL, VK_MENU};
    use ks_win::hint_card::link_areas;
    use ks_win::hint_layout::Area;
    use ks_win::pointer_win;
    use ks_ui::pointer_aside::Area as ScreenArea;
    use ks_win::win32_controls::{scaled, set_clipboard_text, text_scale_factor, work_area_at};
    use ks_win::windows_backend::{
        ClipboardContents, ClipboardVersion, ClipboardWrite, NativeInput, NativeKeyEvent, WindowsAPI, WindowsBackendError, WindowsSelectionAPI,
    };
    use ks_win::windows_context::WindowsFieldReader;
    use ks_win::windows_app::VERSION;
    use ks_win::windows_native::NativeWindowsAPI;
    use ks_win::windows_ui_model::{HINTS_SETTING_TITLE, PAGE_NAMES, RESET_BUTTON_LABEL, autocorrection_settings, window_scaled_dpi, windows_accent_setting, windows_backdrop_setting};
    use serde_json::{Value, json};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, S_OK, WPARAM};
    use windows_sys::Win32::Globalization::CP_UTF8;
    use windows_sys::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, DCX_CACHE, GetDC, GetDCEx, GetDIBits, PatBlt, RDW_ALLCHILDREN,
        RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow, ReleaseDC, SRCCOPY, SelectObject, WHITENESS,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, GetKeyboardLayout, INPUT, INPUT_0, INPUT_MOUSE, LoadKeyboardLayoutW, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput,
        SetFocus,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };
    use windows_sys::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, BM_CLICK, CB_SHOWDROPDOWN, EnumChildWindows, FindWindowExW, GUITHREADINFO, GetCaretPos, GetGUIThreadInfo, GetMenuItemCount, GetMenuItemRect,
        GetMenuStringW, GetWindowRect, GetWindowThreadProcessId, HMENU, IsWindow, IsWindowVisible, MF_BYPOSITION, MN_GETHMENU, MenuItemFromPoint, PostMessageW,
        SPI_GETTHREADLOCALINPUTSETTINGS, SPI_SETTHREADLOCALINPUTSETTINGS, SPIF_SENDCHANGE, SendMessageW, SetCursorPos, SystemParametersInfoW,
        WM_GETTEXT, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONUP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateCaret, CreateWindowExW, DefWindowProcW, DestroyCaret, DestroyWindow, DispatchMessageW, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GetClientRect, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, IsZoomed, MSG, MoveWindow, PM_REMOVE,
        PeekMessageW, RegisterClassW, SB_BOTTOM, SB_LINEUP, SB_PAGEUP, SB_TOP, SC_CLOSE, SC_MAXIMIZE, SW_HIDE, SW_MAXIMIZE, SW_SHOW, SetWindowTextW, ShowWindow, TranslateMessage, WM_CHAR, WM_KILLFOCUS, WM_MOUSEWHEEL, WM_SETFOCUS, WM_SIZE, WM_SYSCOMMAND, WM_VSCROLL, WNDCLASSW, WS_BORDER, WS_CHILD,
        WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    const VK_F24: u32 = 0x87;
    const SCAN_G: u32 = 0x22;
    const SCAN_H: u32 = 0x23;
    const SCAN_B: u32 = 0x30;
    const SCAN_D: u32 = 0x20;
    const SCAN_T: u32 = 0x14;
    const SCAN_N: u32 = 0x31;
    const SCAN_E: u32 = 0x12;
    const SCAN_L: u32 = 0x26;
    const SCAN_O: u32 = 0x18;
    const SCAN_SPACE: u32 = 0x39;
    const SCAN_C: u32 = 0x2E;
    const SCAN_S: u32 = 0x1F;
    const SCAN_J: u32 = 0x24;
    const SCAN_F: u32 = 0x21;
    const SCAN_M: u32 = 0x32;
    const SCAN_K: u32 = 0x25;
    const SCAN_R: u32 = 0x13;
    /// F9, the pause hotkey of this test: the function keys follow F1 one by one.
    const VK_F9: u32 = VK_F1 + 8;
    const SCAN_ENTER: u32 = 0x1C;
    const SCAN_LEFT_SHIFT: u32 = 0x2A;
    const SCAN_RIGHT_SHIFT: u32 = 0x36;
    const SCAN_CAPS_LOCK: u32 = 0x3A;
    const PRIVET: [u32; 6] = [SCAN_G, SCAN_H, SCAN_B, SCAN_D, SCAN_T, SCAN_N];
    const HELLO: [u32; 5] = [SCAN_H, SCAN_E, SCAN_L, SCAN_L, SCAN_O];
    /// `поставь` and `docker`.
    const POSTAV: [u32; 7] = [SCAN_G, SCAN_J, SCAN_C, SCAN_N, SCAN_F, SCAN_D, SCAN_M];
    const DOCKER: [u32; 6] = [SCAN_D, SCAN_O, SCAN_C, SCAN_K, SCAN_E, SCAN_R];
    const ENGLISH: u32 = 0x409;
    const RUSSIAN: u32 = 0x419;
    const STANDARD: u64 = 5_000;
    const LONG: u64 = 10_000;
    /// How far apart two shades of one dot may be and look the same.
    const SHADES_ALIKE: u8 = 3;
    const PHASE_START: u64 = 100;
    /// How often a layout not yet taken is asked for again.
    const LAYOUT_ASKED_AGAIN: u64 = 300;
    const PHASE_SETTLE: u64 = 300;
    /// Lines of a text longer than the engine reads before the caret (`FIELD_CONTEXT_MAX_CHARACTERS`).
    const LONG_TEXT_LINES: usize = 60;
    /// Two taps of the layout switch key further apart than a double tap (`LAYOUT_DOUBLE_TAP_SECONDS`), as two switches.
    const TAPS_APART: u64 = 700;
    /// The time between the two taps of a double tap made at a person's pace.
    const TAPS_OF_A_DOUBLE_TAP_APART: u64 = 120;
    const WINDOW_OPENS: u64 = 1_000;
    const START_ATTEMPTS: u32 = 4;
    /// As many presses of Tab as take the keyboard past the lower edge of the window on the page of the corrections: the
    /// names of the pages come first.
    const TABS_PAST_THE_WINDOW: u32 = 30;
    const PROBE_ATTEMPTS: u32 = 3;
    const SURFACE_CLOSES: u64 = 1_000;
    const PROGRAM_SETTLES: u64 = 1_500;
    /// The class of the popup menus of Windows (`#32768`, the menu class of About Window Classes on Microsoft Learn).
    const MENU_CLASS: &str = "#32768";
    /// The line of the tray menu that switches the layout begins so; its end names the layout it switches to.
    const SWITCH_LINE: &str = "Переключить на ";
    const MENU_LINE_CHARACTERS: usize = 128;
    /// The longest a program restarted takes to load its models, on a runner or a virtual machine with something else to do.
    const ENGINE_READY: u64 = 60_000;
    /// A hint at the caret shows once the typing stopped for `HINT_TYPING_SETTLE_SECONDS`; this much longer is enough for
    /// the check that none shows.
    const HINT_NOT_SHOWN_MARGIN: u64 = 2_000;
    /// The first hint of a new installation comes 5 seconds after the engine started, the engine takes its models first.
    const TRAY_HINT_APPEARS: u64 = 30_000;
    /// How far the card above the icon may be from it, in pixels of a monitor at any scale.
    const CARD_NEAR_ICON_PIXELS: i32 = 200;
    /// A line of text in the test's reads of a child window.
    const CHILD_TEXT_CHARACTERS: usize = 512;
    /// More than any text this test puts on the clipboard.
    const CLIPBOARD_CHECK_CHARACTERS: usize = 256;

    /// How long Firefox may take to start and to give the text of its field.
    const FIREFOX_ANSWERS: u64 = 90_000;
    const FIREFOX_SETTINGS: &str = r#"user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("termsofuse.bypassNotification", true);
"#;
    /// A field whose lines are paragraphs, the caret after `z`: of a caret at the end of its line Firefox does not say what
    /// follows. Nor does it speak of a field that had the focus before the first question came, so the page takes the focus
    /// out of it and back.
    const FIREFOX_PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>KeySwitch lines</title>
<div id="field" contenteditable="true"><p>первая</p><p>вторая docker</p><p>z конец</p><p>ниже</p></div><input id="other">
<script>
const field = document.getElementById("field"), other = document.getElementById("other");
setInterval(() => {
  other.focus();
  setTimeout(() => { field.focus(); getSelection().collapse(field.children[2].firstChild, 1); }, 300);
}, 2500);
</script>
"#;

    /// What stands before and after the caret there.
    const FIREFOX_LINES: (&str, &str) = ("первая\nвторая docker\nz", " конец\nниже");

    /// The group of a keyboard layout by its language: 0 English, 1 Russian, -1 another.
    fn group_of_layout(layout: i64) -> i32 {
        match layout.bits::<u64>().low::<u32>() & 0xffff {
            ENGLISH => 0,
            RUSSIAN => 1,
            _ => -1,
        }
    }

    /// A key as a person's: no mark of this program on it.
    fn user(pressed: bool) -> NativeInput {
        NativeInput { synthetic: false, ..NativeInput::new(pressed) }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    extern "system" fn window_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if message == WM_SIZE {
            let edit = EDIT.load(Ordering::SeqCst);
            if edit != 0 {
                // SAFETY: RECT is plain integers, and all zeros is a valid one.
                    let mut area = unsafe { std::mem::zeroed() };
                // SAFETY: the rectangle is ours and both windows belong to this thread.
                unsafe {
                    GetClientRect(window, &raw mut area);
                    MoveWindow(edit.pointer_mut::<std::ffi::c_void>(), 0, 0, area.right, area.bottom, 1);
                }
            }
        }
        // SAFETY: the arguments are the ones this window procedure was given.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    static EDIT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    /// The window typed into: a multi-line edit, so that an Enter that reaches it can be seen in its text.
    struct Editor {
        window: HWND,
        edit: HWND,
        api: Arc<NativeWindowsAPI>,
        layouts: (i64, i64),
    }

    impl Editor {
        fn new(api: Arc<NativeWindowsAPI>) -> Result<Editor, String> {
            let class = wide("KeySwitchE2E");
            let title = wide("KeySwitch E2E");
            let edit_class = wide("EDIT");
            let empty = wide("");
            // SAFETY: every pointer stays alive for its call; the handles returned are checked.
            unsafe {
                let instance = GetModuleHandleW(std::ptr::null());
                let mut description: WNDCLASSW = std::mem::zeroed();
                description.lpfnWndProc = Some(window_procedure);
                description.hInstance = instance;
                description.lpszClassName = class.as_ptr();
                RegisterClassW(&raw const description);
                let window = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100, 640, 240, std::ptr::null_mut(), std::ptr::null_mut(), instance, std::ptr::null());
                if window.is_null() {
                    return Err("the window was not created".to_owned());
                }
                let style = WS_CHILD | WS_VISIBLE | WS_BORDER | (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL).to::<u32>();
                let edit = CreateWindowExW(0, edit_class.as_ptr(), empty.as_ptr(), style, 0, 0, 620, 200, window, std::ptr::null_mut(), instance, std::ptr::null());
                if edit.is_null() {
                    return Err("the edit control was not created".to_owned());
                }
                EDIT.store(edit.to::<isize>(), Ordering::SeqCst);
                ShowWindow(window, SW_SHOW);
                let english = ((LoadKeyboardLayoutW(wide("00000409").as_ptr(), 0)).to::<isize>()).to::<i64>();
                let russian = ((LoadKeyboardLayoutW(wide("00000419").as_ptr(), 0)).to::<isize>()).to::<i64>();
                if english == 0 || russian == 0 {
                    return Err("the layouts could not be loaded".to_owned());
                }
                Ok(Editor { window, edit, api, layouts: (english, russian) })
            }
        }

        fn text(&self) -> String {
            // SAFETY: the buffer has room for the length asked of the control and its terminator.
            unsafe {
                let length = GetWindowTextLengthW(self.edit);
                let mut buffer = vec![0_u16; length.to::<usize>() + 2];
                let written = GetWindowTextW(self.edit, buffer.as_mut_ptr(), buffer.len().low::<i32>());
                String::from_utf16_lossy(&buffer[..written.max(0).to::<usize>()])
            }
        }

        /// The field empty, for a phase that starts its own program: nothing is running to be told.
        fn empty(&self) {
            let empty = wide("");
            // SAFETY: the text is NUL-terminated and outlives the call; the control belongs to this thread.
            unsafe { SetWindowTextW(self.edit, empty.as_ptr()) };
        }

        fn group(&self) -> i32 {
            // SAFETY: the layout of this thread, which owns the edit control.
            group_of_layout(((unsafe { GetKeyboardLayout(0) }).to::<isize>()).to::<i64>())
        }

        /// Runs this thread's messages until the condition holds or the time is out.
        fn pump_until(&self, milliseconds: u64, mut condition: impl FnMut(&Editor) -> bool) -> bool {
            let deadline = Instant::now() + Duration::from_millis(milliseconds);
            loop {
                // SAFETY: MSG is plain data, and all zeros is a valid one.
        let mut message: MSG = unsafe { std::mem::zeroed() };
                // SAFETY: the message is ours for the length of the calls.
                unsafe {
                    while PeekMessageW(&raw mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&raw const message);
                        DispatchMessageW(&raw const message);
                    }
                }
                if condition(self) {
                    return true;
                }
                if Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn pump(&self, milliseconds: u64) {
            self.pump_until(milliseconds, |_| false);
        }

        /// A system surface can hold the foreground of a fresh session (seen on the Arm runner: search, the web host):
        /// nothing typed reaches a window until Escape closes it.
        fn close_surface_over_this(&self) -> Result<(), String> {
            // SAFETY: takes nothing.
            if unsafe { GetForegroundWindow() } != self.window {
                self.virtual_key(VK_ESCAPE)?;
                self.pump(SURFACE_CLOSES);
            }
            Ok(())
        }

        /// The program and the window class in front, for a failure that finds this window behind another one.
        fn front(&self) -> String {
            // SAFETY: takes nothing.
            let window = unsafe { GetForegroundWindow() };
            format!("{:?} ({:?})", self.api.active_application(), self.api.window_class((window.to::<isize>()).to::<i64>()))
        }

        fn activate(&self) {
            self.api.activate_window((self.window.to::<isize>()).to::<i64>());
            // SAFETY: the edit control belongs to this thread.
            unsafe {
                SetFocus(self.edit);
            }
        }

        fn maximize(&self) {
            // SAFETY: the window belongs to this thread.
            unsafe {
                ShowWindow(self.window, SW_MAXIMIZE);
            }
        }

        fn is_zoomed(&self) -> bool {
            // SAFETY: the window belongs to this thread.
            unsafe { IsZoomed(self.window) != 0 }
        }

        fn send(&self, inputs: &[NativeInput]) -> Result<(), String> {
            match self.api.send_inputs(inputs) {
                Ok(count) if count == inputs.len() => Ok(()),
                other => Err(format!("SendInput took {other:?} of {} events", inputs.len())),
            }
        }

        fn scans(&self, codes: &[u32]) -> Result<(), String> {
            let inputs: Vec<NativeInput> = codes.iter().flat_map(|code| [true, false].map(|pressed| NativeInput { scan_code: *code, ..user(pressed) })).collect();
            self.send(&inputs)
        }

        /// A word and the space after it, as a person types them: the space comes once the letters stand in the field. Sent in
        /// one piece with them, it has the engine read a slow field in the middle of the word, and the word waits.
        fn word(&self, codes: &[u32]) -> Result<(), String> {
            self.scans(codes)?;
            self.pump_until(STANDARD, |editor| editor.text().chars().count() >= codes.len());
            self.scans(&[SCAN_SPACE])
        }

        fn virtual_key(&self, key: u32) -> Result<(), String> {
            self.send(&[NativeInput { virtual_key: key, ..user(true) }, NativeInput { virtual_key: key, ..user(false) }])
        }

        /// Through the keyboard, so that the engine sees the edit: Home and Shift+End select the line in both layouts.
        fn clear(&self) -> Result<(), String> {
            let key = |pressed: bool, virtual_key: u32, extended: bool| NativeInput { virtual_key, extended, ..user(pressed) };
            self.send(&[key(true, VK_HOME, true), key(false, VK_HOME, true), key(true, VK_SHIFT, false), key(true, VK_END, true), key(false, VK_END, true), key(false, VK_SHIFT, false), key(true, VK_BACK, false), key(false, VK_BACK, false)])?;
            if self.pump_until(STANDARD, |editor| editor.text().is_empty()) { Ok(()) } else { Err(format!("the field did not clear: {:?}", self.text())) }
        }

        /// Foreground, an empty field, the layout: everything a phase starts from.
        fn prepare(&self, group: i32) -> Result<(), String> {
            self.activate();
            self.clear()?;
            let layout = if group == 0 { self.layouts.0 } else { self.layouts.1 };
            if !self.api.request_layout(layout) {
                return Err(format!("the layout {group} could not be requested"));
            }
            self.pump(PHASE_START);
            let mut asked = Instant::now();
            let ready = self.pump_until(STANDARD, |editor| {
                editor.activate();
                if editor.group() == group {
                    return true;
                }
                // The request goes to the window in front, and the window of a program that has just gone can leave another one there.
                if asked.elapsed() >= Duration::from_millis(LAYOUT_ASKED_AGAIN) {
                    editor.api.request_layout(layout);
                    asked = Instant::now();
                }
                false
            });
            if ready { Ok(()) } else { Err(format!("the layout did not become {group}: it is {}, and {:?} is in front", self.group(), self.api.active_application())) }
        }

        fn expect(&self, text: &str, group: i32, milliseconds: u64) -> Result<(), String> {
            if !self.pump_until(milliseconds, |editor| editor.text() == text) {
                return Err(format!("waited for {text:?}, the field holds {:?}", self.text()));
            }
            if self.group() != group {
                return Err(format!("{text:?} came with the layout {}, not {group}", self.group()));
            }
            Ok(())
        }

        /// Foreground and focus can both hold while injected keys still go nowhere: a lone space proves the field receives.
        fn probe(&self) -> Result<(), String> {
            for _ in 0..PROBE_ATTEMPTS {
                self.activate();
                self.pump(PHASE_START);
                self.close_surface_over_this()?;
                self.activate();
                self.pump(PHASE_START);
                self.scans(&[SCAN_SPACE])?;
                if self.pump_until(STANDARD, |editor| editor.text() == " ") {
                    return self.clear();
                }
            }
            Err(format!("injected input never reached the field: {:?}", self.text()))
        }
    }

    impl Drop for Editor {
        fn drop(&mut self) {
            // SAFETY: the window belongs to this thread.
            unsafe {
                DestroyWindow(self.window);
            }
        }
    }

    /// The hook sees an injected key, and marks it as foreign to the program.
    fn hook(api: &Arc<NativeWindowsAPI>) -> Result<(), String> {
        let events: Arc<Mutex<Vec<NativeKeyEvent>>> = Arc::default();
        let (ready, received) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (hook_api, listening, marked, seen) = (api.clone(), events.clone(), ready.clone(), received.clone());
        let thread = std::thread::spawn(move || {
            let listener = Arc::new(move |event: NativeKeyEvent| {
                if event.virtual_key == VK_F24 {
                    seen.store(true, Ordering::SeqCst);
                }
                listening.lock().expect("the events").push(event);
                false
            });
            hook_api.run_keyboard_hook(listener, Box::new(move || marked.store(true, Ordering::SeqCst)))
        });
        let wait = |flag: &AtomicBool| {
            let deadline = Instant::now() + Duration::from_millis(STANDARD);
            while !flag.load(Ordering::SeqCst) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            flag.load(Ordering::SeqCst)
        };
        let outcome = (|| {
            if !wait(&ready) {
                return Err("WH_KEYBOARD_LL did not become ready".to_owned());
            }
            let key = |pressed| NativeInput { virtual_key: VK_F24, synthetic: true, ..user(pressed) };
            if api.send_inputs(&[key(true), key(false)]).ok() != Some(2) {
                return Err("SendInput did not accept the F24 sequence".to_owned());
            }
            if !wait(&received) {
                return Err("WH_KEYBOARD_LL did not observe the injected F24".to_owned());
            }
            if !events.lock().expect("the events").iter().any(|event| event.virtual_key == VK_F24 && event.injected) {
                return Err("the injected event was not marked synthetic".to_owned());
            }
            Ok(())
        })();
        api.stop_keyboard_hook();
        thread.join().map_err(|_| "the hook thread panicked".to_owned())?.map_err(|error| format!("{error:?}"))?;
        outcome
    }

    fn configure(root: &Path, extra: &[(&str, Value)]) -> Result<(), String> {
        let settings = SettingsStore::new(Some(root.join("config/config.json")));
        let base = [
            ("general.autostart", json!(false)),
            ("appearance.show_indicator", json!(true)),
            ("general.notifications", json!(false)),
            ("detection.respect_manual_layout", json!(false)),
            // Synthetic typing has no gaps between keys; prefix switching would race with the burst here.
            ("detection.early_switch", json!(false)),
            ("updates.check_automatically", json!(false)),
            // The phases about typing run without the cards of the hints; `hints` has phases of its own.
            ("general.hints", json!(false)),
            // The scenario types with SendInput, which Windows marks as injected by another program; the setting
            // lets the program treat it as typing.
            ("detection.injected_input", json!(true)),
            // A scenario that fails on a runner cannot be examined afterwards: the log says what the engine saw.
            ("diagnostics.technical_logging", json!(true)),
        ];
        for (path, value) in base.iter().cloned().chain(extra.iter().cloned()) {
            settings.set(path, value, true).map_err(|error| format!("{error:?}"))?;
        }
        // The pause hotkey is a function key (`function_key`).
        settings.write(HOTKEYS_TOGGLE, "F9".to_owned(), true).map_err(|error| format!("{error:?}"))?;
        Ok(())
    }

    /// A copy left running holds the single instance and its own settings: this one would leave at once and nothing would
    /// answer the keys.
    fn start(binary: &Path, root: &Path) -> Result<Child, String> {
        launch(binary, root, &["--hidden"])
    }

    fn launch(binary: &Path, root: &Path, arguments: &[&str]) -> Result<Child, String> {
        let _ = Command::new("taskkill").args(["/IM", "KeySwitch.exe", "/F"]).output();
        let mut child = Command::new(binary).args(arguments).env("KEYSWITCH_CONFIG_DIR", root.join("config")).env("KEYSWITCH_DATA_DIR", root.join("data")).spawn().map_err(|error| error.to_string())?;
        std::thread::sleep(Duration::from_millis(PROGRAM_SETTLES));
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            return Err(format!("the program left at once: {status}"));
        }
        Ok(child)
    }

    /// The log's latest line saying an engine came up. Its time stamp tells a program restarted over the same data from the
    /// one before, whether or not the start began a new log.
    fn engine_ready_line(root: &Path) -> Option<String> {
        let log = std::fs::read_to_string(root.join("data/keyswitch.log")).ok()?;
        log.lines().rev().find(|line| line.contains("\"engine_initialized\"")).map(str::to_owned)
    }

    fn history_of(root: &Path) -> Vec<(String, String)> {
        let history = HistoryStore::new(Some(root.join("data/history.jsonl")), 200);
        history.read(None).into_iter().map(|item| (item.original, item.replacement)).collect()
    }

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
    }

    fn tail(items: Vec<(String, String)>, count: usize) -> Vec<(String, String)> {
        let skip = items.len().saturating_sub(count);
        items.into_iter().skip(skip).collect()
    }

    /// The hook comes up after the process: the first word is typed again until the engine answers.
    fn first_correction(editor: &Editor) -> Result<(), String> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            editor.prepare(0)?;
            editor.scans(&PRIVET)?;
            match editor.expect("привет", 1, LONG) {
                Ok(()) => return Ok(()),
                Err(error) if attempt >= START_ATTEMPTS => return Err(error),
                Err(_) => editor.pump(PHASE_SETTLE),
            }
        }
    }

    fn corrections(editor: &Editor, root: &Path) -> Result<(), String> {
        first_correction(editor)?;
        println!("WINDOWS_EN_TO_RU_E2E_OK");
        editor.pump(PHASE_SETTLE);
        // Another window can take the foreground of a runner in the middle of a correction, and the engine rightly gives
        // the correction up: the word is typed again.
        let mut attempt = 0;
        loop {
            attempt += 1;
            editor.prepare(1)?;
            editor.word(&HELLO)?;
            match editor.expect("hello ", 0, LONG) {
                Ok(()) => break,
                Err(error) if attempt >= START_ATTEMPTS => return Err(error),
                Err(_) => editor.pump(PHASE_SETTLE),
            }
        }
        // The engine records a correction after it has typed it.
        let wanted = pairs(&[("ghbdtn", "привет"), ("руддщ", "hello")]);
        if !editor.pump_until(STANDARD, |_| tail(history_of(root), 2) == wanted) {
            return Err(format!("unexpected correction history: {:?}", tail(history_of(root), 2)));
        }
        // An English word in a Russian phrase: the English layout is on for it alone, and at the space the Russian one is on again.
        let mut attempt = 0;
        loop {
            attempt += 1;
            editor.prepare(1)?;
            editor.word(&POSTAV)?;
            editor.word(&DOCKER)?;
            match editor.expect("поставь docker ", 1, LONG) {
                Ok(()) => break,
                Err(error) if attempt >= START_ATTEMPTS => return Err(error),
                Err(_) => editor.pump(PHASE_SETTLE),
            }
        }
        println!("WINDOWS_RU_TO_EN_E2E_OK");
        editor.pump(PHASE_SETTLE);
        Ok(())
    }

    fn learning(editor: &Editor, root: &Path) -> Result<(), String> {
        let store = LearningStore::new(Some(root.join("data/learning.json")), None).map_err(|error| format!("{error:?}"))?;
        editor.maximize();
        editor.prepare(0)?;
        editor.scans(&HELLO)?;
        editor.expect("hello", 0, LONG)?;
        // A double press: the first converts the word, the second offers a rule.
        editor.virtual_key(VK_PAUSE)?;
        editor.virtual_key(VK_PAUSE)?;
        editor.expect("руддщ", 1, LONG)?;
        editor.pump(WINDOW_OPENS);
        // Enter on the offer opens the rule window, which takes the keyboard; nothing is stored yet.
        editor.virtual_key(VK_RETURN)?;
        // SAFETY: takes nothing.
        if !editor.pump_until(LONG, |editor| unsafe { GetForegroundWindow() } != editor.window) {
            return Err("Enter on the offer opened no rule window".to_owned());
        }
        // SAFETY: takes nothing.
        let rule = unsafe { GetForegroundWindow() };
        editor.pump(WINDOW_OPENS);
        store.load().map_err(|error| format!("{error:?}"))?;
        if store.count() != 0 {
            return Err("a rule was stored before OK in the rule window".to_owned());
        }
        println!("WINDOWS_RULE_WINDOW_E2E_OK");
        // Enter in the rule window is OK. Another window can take the foreground of a runner while this one opens, and Enter
        // would go there: the rule window is brought back first, as a person does with a click.
        // SAFETY: takes nothing.
        let in_front = |_: &Editor| unsafe { GetForegroundWindow() } == rule;
        if !in_front(editor) {
            println!("the rule window is behind {}", editor.front());
            editor.api.activate_window((rule.to::<isize>()).to::<i64>());
            if !editor.pump_until(STANDARD, in_front) {
                return Err(format!("the rule window stays behind {}", editor.front()));
            }
        }
        editor.virtual_key(VK_RETURN)?;
        let stored = editor.pump_until(STANDARD, |_| {
            let _ = store.load();
            store.forced_target(0, "hello") == Some(1)
        });
        if !stored {
            return Err(format!("OK in the rule window stored nothing: {:?}", store.rules()));
        }
        editor.pump(PHASE_SETTLE);
        if !editor.is_zoomed() {
            return Err("the rule offer changed the maximized target window".to_owned());
        }
        if editor.text() != "руддщ" {
            return Err(format!("the rule offer changed the field: {:?}", editor.text()));
        }
        println!("WINDOWS_PROMPT_ENTER_NO_LEAK_E2E_OK");
        Ok(())
    }

    /// The windows of `process` with `class`, top-level, in the order Windows lists them.
    fn windows_of(process: u32, class: &str) -> Vec<HWND> {
        let class = wide(class);
        let mut found = Vec::new();
        let mut after: HWND = std::ptr::null_mut();
        loop {
            // SAFETY: the class name is NUL-terminated and lives through the call; a null parent means top-level windows.
            after = unsafe { FindWindowExW(std::ptr::null_mut(), after, class.as_ptr(), std::ptr::null()) };
            if after.is_null() {
                return found;
            }
            let mut owner = 0_u32;
            // SAFETY: `owner` is a valid place for the id.
            unsafe { GetWindowThreadProcessId(after, &raw mut owner) };
            if owner == process {
                found.push(after);
            }
        }
    }

    /// The tray menu the program shows, once it is on the screen: its menu and its line that begins with `start`.
    fn shown_menu(process: u32, start: &str) -> Option<(HMENU, u32, String)> {
        for window in windows_of(process, MENU_CLASS) {
            // SAFETY: the window is a menu window of the program, which answers MN_GETHMENU with its menu.
            let menu = unsafe {
                if IsWindowVisible(window) == 0 {
                    continue;
                }
                SendMessageW(window, MN_GETHMENU, 0, 0)
            };
            let menu: HMENU = menu.pointer_mut::<std::ffi::c_void>();
            // SAFETY: the menu handle came from its window; a menu gone meanwhile answers -1 and empty lines.
            let count = unsafe { GetMenuItemCount(menu) };
            for index in 0..count.max(0).to::<u32>() {
                let mut line = [0_u16; MENU_LINE_CHARACTERS];
                // SAFETY: the buffer holds the number of characters given.
                let length = unsafe { GetMenuStringW(menu, index, line.as_mut_ptr(), line.len().low::<i32>(), MF_BYPOSITION) };
                let line = String::from_utf16_lossy(&line[..length.max(0).to::<usize>()]);
                if line.starts_with(start) {
                    return Some((menu, index, line));
                }
            }
        }
        None
    }

    /// The tray menu, opened by the message the shell sends the settings window for a click on the icon: its line that
    /// begins with `start`.
    fn tray_menu_line(editor: &Editor, window: HWND, process: u32, start: &str) -> Result<(HMENU, u32, String), String> {
        // SAFETY: the message is the icon's callback, which carries the mouse message in its lParam.
        if unsafe { PostMessageW(window, WM_TRAY, 1, WM_RBUTTONUP.to::<LPARAM>()) } == 0 {
            return Err("the tray message could not be posted".to_owned());
        }
        let mut shown = None;
        editor.pump_until(STANDARD, |_| {
            shown = shown_menu(process, start);
            shown.is_some()
        });
        shown.ok_or_else(|| format!("the tray menu did not open with a line {start:?}"))
    }

    /// The line `index` of a menu on the screen, clicked as a person clicks it.
    fn click_menu_line(menu: HMENU, index: u32) -> Result<(), String> {
        let mut place = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a null window lets the call find the window of the popup menu; the rectangle is ours.
        if unsafe { GetMenuItemRect(std::ptr::null_mut(), menu, index, &raw mut place) } == 0 {
            return Err("the place of the menu line is unknown".to_owned());
        }
        let point = POINT { x: i32::midpoint(place.left, place.right), y: i32::midpoint(place.top, place.bottom) };
        // SAFETY: plain calls with values.
        unsafe {
            SetCursorPos(point.x, point.y);
            if MenuItemFromPoint(std::ptr::null_mut(), menu, point).to::<i64>() != i64::from(index) {
                return Err(format!("the cursor at {}, {} is not on the menu line", point.x, point.y));
            }
        }
        click()
    }

    /// A press and a release of the left button where the cursor is.
    fn click() -> Result<(), String> {
        buttons(&[MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP])
    }

    /// The buttons of the mouse go down and up where the cursor is.
    fn buttons(events: &[MOUSE_EVENT_FLAGS]) -> Result<(), String> {
        let inputs: Vec<INPUT> = events
            .iter()
            .map(|&flags| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } })
            .collect();
        // SAFETY: the inputs are initialised and their size is the one passed.
        let sent = unsafe { SendInput(inputs.len().low::<u32>(), inputs.as_ptr(), size_of::<INPUT>().low::<i32>()) };
        if sent.to::<usize>() == inputs.len() { Ok(()) } else { Err(format!("SendInput took {sent} of {} button events", inputs.len())) }
    }

    /// What is in front when the shell tells the program of the click on its icon.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Front {
        /// The field typed in.
        Field,
        /// The taskbar, which a click on the icon brings to the front a moment before.
        TaskbarClicked,
        /// The taskbar, long enough for the engine to have looked at what is in front.
        TaskbarAWhile,
    }

    fn taskbar() -> Result<HWND, String> {
        let class = wide(SHELL_TRAY_WINDOW_CLASSES[0]);
        // SAFETY: the class name is NUL-terminated and lives through the call.
        let taskbar = unsafe { FindWindowExW(std::ptr::null_mut(), std::ptr::null_mut(), class.as_ptr(), std::ptr::null()) };
        if taskbar.is_null() { Err("the runner has no taskbar".to_owned()) } else { Ok(taskbar) }
    }

    fn bring_taskbar_forward(editor: &Editor) -> Result<HWND, String> {
        let taskbar = taskbar()?;
        editor.api.activate_window((taskbar.to::<isize>()).to::<i64>());
        // SAFETY: takes nothing.
        if editor.pump_until(STANDARD, |_| unsafe { GetForegroundWindow() } == taskbar) {
            Ok(taskbar)
        } else {
            Err("the taskbar did not come to the front".to_owned())
        }
    }

    /// The layout chosen in the tray menu goes to the window the user typed in, although the menu has taken the front from
    /// it, and that window has the front back afterwards. The program's settings window gets the message the shell sends
    /// for a click on the icon, with `front` in front; the line of the menu is clicked as a person clicks it.
    fn tray_switch(editor: &Editor, process: u32, group: i32, front: Front) -> Result<(), String> {
        let wanted = if group == 0 { "(EN)" } else { "(RU)" };
        let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
        // The engine follows the layout of the window in front at its next wake.
        editor.pump(PROGRAM_SETTLES);
        // The shell lets the program of a clicked icon take the front, and so does this.
        // SAFETY: takes the process id by value.
        unsafe { AllowSetForegroundWindow(process) };
        if front != Front::Field {
            bring_taskbar_forward(editor)?;
        }
        if front == Front::TaskbarAWhile {
            editor.pump(PROGRAM_SETTLES);
            let taskbar_group = group_of_layout(editor.api.foreground_layout());
            if taskbar_group != group {
                return Err(format!("the taskbar has the layout {taskbar_group}, not the one the menu is to offer"));
            }
        }
        let (menu, index, line) = tray_menu_line(editor, window, process, SWITCH_LINE)?;
        if !line.ends_with(wanted) {
            return Err(format!("the tray menu offers {line:?}, not the switch to {wanted}"));
        }
        click_menu_line(menu, index)?;
        // SAFETY: takes nothing.
        let switched = editor.pump_until(LONG, |editor| editor.group() == group && unsafe { GetForegroundWindow() } == editor.window);
        if !switched {
            // SAFETY: takes nothing.
            let front = unsafe { GetForegroundWindow() } == editor.window;
            return Err(format!(
                "after {line:?} the field's layout is {}, and the field is {}",
                editor.group(),
                if front { "in front".to_owned() } else { format!("behind {}", editor.front()) }
            ));
        }
        Ok(())
    }

    /// Whether each window keeps a layout of its own («Позволить выбирать метод ввода для каждого окна приложения», «Let
    /// me use a different input method for each app window»): the per-thread scope of the input settings, against the
    /// session's (SPI_GETTHREADLOCALINPUTSETTINGS of SystemParametersInfoW on Microsoft Learn).
    fn layout_per_window() -> Result<bool, String> {
        let mut local = 0;
        // SAFETY: the call writes one BOOL into `local`.
        if unsafe { SystemParametersInfoW(SPI_GETTHREADLOCALINPUTSETTINGS, 0, (&raw mut local).cast(), 0) } == 0 {
            return Err("the scope of the input settings could not be read".to_owned());
        }
        Ok(local != 0)
    }

    fn set_layout_per_window(per_window: bool) -> Result<(), String> {
        // SAFETY: this action takes the BOOL itself in the pointer's place; nothing is written to the profile.
        let set = unsafe { SystemParametersInfoW(SPI_SETTHREADLOCALINPUTSETTINGS, 0, isize::from(per_window).pointer_mut::<std::ffi::c_void>(), SPIF_SENDCHANGE) };
        if set == 0 || layout_per_window()? != per_window {
            return Err(format!("the layout could not be made {}", if per_window { "per window" } else { "shared" }));
        }
        Ok(())
    }

    /// With a layout for each window the taskbar keeps one of its own. The field gets the other one, and the taskbar stays in
    /// front long enough for the engine to look: the program still tells the engine the field's layout, so the menu offers
    /// the field's other layout, which is the taskbar's.
    fn tray_switch_past_the_taskbar(editor: &Editor, process: u32) -> Result<(), String> {
        // On a slow runner the taskbar takes the layout the windows shared until a moment ago only after it has been in front
        // for a while: it is asked again beside the field's new layout, until the two differ.
        let settled = || {
            bring_taskbar_forward(editor)?;
            editor.pump(PROGRAM_SETTLES);
            match group_of_layout(editor.api.foreground_layout()) {
                group @ (0 | 1) => Ok(group),
                other => Err(format!("the taskbar's layout is neither English nor Russian: {other}")),
            }
        };
        let mut taskbar_group = settled()?;
        for _ in 0..START_ATTEMPTS {
            editor.prepare(1 - taskbar_group)?;
            let now = settled()?;
            if now == taskbar_group {
                editor.activate();
                return tray_switch(editor, process, taskbar_group, Front::TaskbarAWhile);
            }
            println!("the taskbar went over to the layout {now}");
            taskbar_group = now;
        }
        Err("the taskbar follows the layout of the field, though each window keeps its own".to_owned())
    }

    /// The tray switch with one layout shared by every window, as Windows has it by default, and with a layout for each
    /// window, where only the window that takes the request changes. The setting of the runner is put back afterwards.
    fn tray_switches(editor: &Editor, process: u32) -> Result<(), String> {
        let before = layout_per_window()?;
        let outcome = (|| {
            for per_window in [false, true] {
                set_layout_per_window(per_window)?;
                editor.prepare(0)?;
                tray_switch(editor, process, 1, Front::Field)?;
                tray_switch(editor, process, 0, Front::TaskbarClicked)?;
                println!("WINDOWS_TRAY_SWITCH_{}_E2E_OK", if per_window { "PER_WINDOW" } else { "SHARED" });
            }
            tray_switch_past_the_taskbar(editor, process)?;
            println!("WINDOWS_TRAY_SWITCH_PAST_THE_TASKBAR_E2E_OK");
            Ok(())
        })();
        set_layout_per_window(before)?;
        outcome
    }

    fn correct_before_enter(editor: &Editor) -> Result<(), String> {
        editor.prepare(0)?;
        let inputs: Vec<NativeInput> = PRIVET.iter().chain(&[SCAN_ENTER]).flat_map(|code| [true, false].map(|pressed| NativeInput { scan_code: *code, ..user(pressed) })).collect();
        editor.send(&inputs)?;
        if !editor.pump_until(LONG, |editor| editor.text().contains('\n')) {
            return Err(format!("the intercepted Enter never reached the field: {:?}", editor.text()));
        }
        editor.pump(PHASE_SETTLE);
        if editor.text() != "привет\r\n" {
            return Err(format!("Enter submitted an uncorrected or duplicate message: {:?}", editor.text()));
        }
        println!("WINDOWS_CORRECT_BEFORE_ENTER_E2E_OK");
        Ok(())
    }

    /// A word typed at the end of a long text of many lines. A line break of a Windows text field is one character and two units of its
    /// text: read back over the most characters the engine takes, the text before the caret came without its last letters, and no word
    /// was corrected there.
    fn correct_in_a_long_text(editor: &Editor) -> Result<(), String> {
        editor.prepare(0)?;
        let lines = "строка текста\r\n".repeat(LONG_TEXT_LINES);
        // SAFETY: the text is NUL-terminated and outlives the call; the control belongs to this thread.
        unsafe { SetWindowTextW(editor.edit, wide(&lines).as_ptr()) };
        let key = |pressed: bool, virtual_key: u32, extended: bool| NativeInput { virtual_key, extended, ..user(pressed) };
        editor.send(&[key(true, VK_CONTROL, false), key(true, VK_END, true), key(false, VK_END, true), key(false, VK_CONTROL, false)])?;
        editor.pump(PHASE_SETTLE);
        editor.scans(&PRIVET)?;
        editor.pump_until(STANDARD, |editor| editor.text().len() > lines.len());
        editor.pump(PHASE_SETTLE);
        editor.scans(&[SCAN_SPACE])?;
        editor.expect(&format!("{lines}привет "), 1, LONG)?;
        editor.empty();
        println!("WINDOWS_LONG_TEXT_E2E_OK");
        Ok(())
    }

    /// The mouse pointer moved off the line (`pointer_win`) in the middle of a word: the field says where its caret is, the
    /// pointer goes where it is sent, and the word typed on is corrected as if nothing had moved.
    fn pointer_moved_in_a_word(editor: &Editor) -> Result<(), String> {
        let desktop = pointer_win::maker()().ok_or("no answers about the pointer")?;
        let mut attempt = 0;
        loop {
            attempt += 1;
            editor.prepare(0)?;
            let (head, rest) = PRIVET.split_at(PRIVET.len() / 2);
            editor.scans(head)?;
            editor.pump(PHASE_START);
            let line = desktop.line().ok_or("the field does not say where its caret is")?;
            let window = desktop.window().ok_or("no window in front")?;
            if !line.caret.meets(&ScreenArea { right: window.right + 1.0, ..window }) || line.caret.height() <= 0.0 {
                return Err(format!("the caret {:?} is not in the window {window:?}", line.caret));
            }
            let place = (line.caret.left.round(), (line.caret.bottom + line.caret.height()).round());
            desktop.move_pointer(place.0, place.1);
            // A machine with no mouse shows no pointer.
            if let Some(pointer) = desktop.pointer()
                && (pointer.x, pointer.y) != place
            {
                return Err(format!("the pointer is at {}, {}, not at {place:?}", pointer.x, pointer.y));
            }
            editor.scans(rest)?;
            match editor.expect("привет", 1, LONG) {
                Ok(()) => break,
                Err(error) if attempt >= START_ATTEMPTS => return Err(error),
                Err(_) => editor.pump(PHASE_SETTLE),
            }
        }
        println!("WINDOWS_POINTER_MOVED_IN_A_WORD_E2E_OK");
        editor.pump(PHASE_SETTLE);
        Ok(())
    }

    /// A function key is a hotkey by its name: F9 pauses the program here, and F9 again lets it go on.
    fn function_key(editor: &Editor, root: &Path) -> Result<(), String> {
        let enabled = |wanted: bool| SettingsStore::new(Some(root.join("config/config.json"))).read(ENABLED) == Some(wanted);
        editor.activate();
        editor.virtual_key(VK_F9)?;
        if !editor.pump_until(LONG, |_| enabled(false)) {
            return Err("F9 did not pause the program".to_owned());
        }
        editor.virtual_key(VK_F9)?;
        if !editor.pump_until(LONG, |_| enabled(true)) {
            return Err("F9 did not let the program go on".to_owned());
        }
        println!("WINDOWS_FUNCTION_KEY_E2E_OK");
        Ok(())
    }

    /// The layout switch key (`detection.layout_switch_key` set to Left Shift): a lone tap switches the layout of the
    /// window and back; Right Shift, and Left Shift held over a letter, switch nothing.
    fn layout_key(editor: &Editor) -> Result<(), String> {
        // The Enter of the phase before left a second, empty line, which Home and Shift+End do not select: one Backspace
        // takes it away first.
        editor.activate();
        editor.virtual_key(VK_BACK)?;
        editor.pump(PHASE_SETTLE);
        editor.prepare(0)?;
        let shift = |virtual_key: u32, scan_code: u32, pressed: bool| NativeInput { virtual_key, scan_code, ..user(pressed) };
        for wanted in [1, 0] {
            editor.send(&[shift(VK_LSHIFT, SCAN_LEFT_SHIFT, true), shift(VK_LSHIFT, SCAN_LEFT_SHIFT, false)])?;
            if !editor.pump_until(STANDARD, |editor| editor.group() == wanted) {
                return Err(format!("a tap of Left Shift left the layout {}, not {wanted}", editor.group()));
            }
            editor.pump(TAPS_APART);
        }
        editor.send(&[shift(VK_RSHIFT, SCAN_RIGHT_SHIFT, true), shift(VK_RSHIFT, SCAN_RIGHT_SHIFT, false)])?;
        let letter = |pressed: bool| NativeInput { scan_code: SCAN_H, ..user(pressed) };
        editor.send(&[shift(VK_LSHIFT, SCAN_LEFT_SHIFT, true), letter(true), letter(false), shift(VK_LSHIFT, SCAN_LEFT_SHIFT, false)])?;
        editor.expect("H", 0, LONG)?;
        editor.pump(PHASE_SETTLE);
        if editor.group() != 0 {
            return Err(format!("Right Shift or Shift with a letter switched the layout to {}", editor.group()));
        }
        println!("WINDOWS_LAYOUT_KEY_E2E_OK");
        Ok(())
    }

    /// The conversion key (`detection.convert_last_key` set to Right Ctrl): a lone tap converts the word just typed, as
    /// Pause does; Right Ctrl held over a letter converts nothing.
    fn convert_key(editor: &Editor) -> Result<(), String> {
        editor.prepare(0)?;
        editor.scans(&HELLO)?;
        editor.expect("hello", 0, LONG)?;
        let control = |pressed: bool| NativeInput { virtual_key: VK_RCONTROL, extended: true, ..user(pressed) };
        editor.send(&[control(true), control(false)])?;
        editor.expect("руддщ", 1, LONG)?;
        let letter = |pressed: bool| NativeInput { scan_code: SCAN_C, ..user(pressed) };
        editor.send(&[control(true), letter(true), letter(false), control(false)])?;
        editor.pump(PHASE_SETTLE);
        editor.expect("руддщ", 1, STANDARD)?;
        println!("WINDOWS_CONVERT_KEY_E2E_OK");
        Ok(())
    }

    /// The English key (`detection.english_key` set to Left Ctrl): a lone tap turns the English layout on, a second tap
    /// keeps it, and the keys typed after it type English. The Russian key is the same setting for the other layout.
    fn english_key(editor: &Editor) -> Result<(), String> {
        editor.prepare(1)?;
        let control = |pressed: bool| NativeInput { virtual_key: VK_LCONTROL, ..user(pressed) };
        for _ in 0..2 {
            editor.send(&[control(true), control(false)])?;
            if !editor.pump_until(LONG, |editor| editor.group() == 0) {
                return Err(format!("Left Ctrl left the layout at {}", editor.group()));
            }
            editor.pump(TAPS_APART);
        }
        editor.scans(&HELLO)?;
        editor.pump(PHASE_SETTLE);
        editor.expect("hello", 0, LONG)?;
        println!("WINDOWS_LANGUAGE_KEY_E2E_OK");
        Ok(())
    }

    /// The Shift keys of a new installation (`detection.double_tap_converts`, `detection.both_shifts_toggle`): two quick
    /// taps of the layout switch key convert the word just typed as Pause does, both sent at once and at a person's pace,
    /// and both Shifts pause the automatic switching and let it go on. Windows sends a key-up of Ctrl as the window takes
    /// the English layout: from English, the switch back the double tap makes sends it as the conversion begins; from
    /// Russian, the first tap's switch sends it between the taps.
    fn shift_keys(editor: &Editor, root: &Path) -> Result<(), String> {
        let enabled = |wanted: bool| SettingsStore::new(Some(root.join("config/config.json"))).read(ENABLED) == Some(wanted);
        editor.pump(TAPS_APART);
        editor.prepare(0)?;
        editor.scans(&HELLO)?;
        editor.expect("hello", 0, LONG)?;
        let shift = |virtual_key: u32, scan_code: u32, pressed: bool| NativeInput { virtual_key, scan_code, ..user(pressed) };
        let left = |pressed: bool| shift(VK_LSHIFT, SCAN_LEFT_SHIFT, pressed);
        let right = |pressed: bool| shift(VK_RSHIFT, SCAN_RIGHT_SHIFT, pressed);
        editor.send(&[left(true), left(false), left(true), left(false)])?;
        editor.expect("руддщ", 1, LONG)?;
        editor.pump(TAPS_APART);
        editor.send(&[left(true), left(false)])?;
        editor.pump(TAPS_OF_A_DOUBLE_TAP_APART);
        editor.send(&[left(true), left(false)])?;
        editor.expect("hello", 0, LONG)?;
        editor.pump(TAPS_APART);
        for wanted in [false, true] {
            editor.send(&[left(true), right(true), right(false), left(false)])?;
            if !editor.pump_until(LONG, |_| enabled(wanted)) {
                return Err(format!("both Shifts did not turn the automatic switching {}", if wanted { "on" } else { "off" }));
            }
            editor.pump(PHASE_SETTLE);
        }
        if editor.group() != 0 {
            return Err(format!("both Shifts switched the layout to {}", editor.group()));
        }
        println!("WINDOWS_SHIFT_KEYS_E2E_OK");
        Ok(())
    }

    // ---------------------------------------------------------------------------------------------------- the hints

    fn hint_card(process: u32) -> Option<HWND> {
        // SAFETY: the window comes from the list of windows just read; a window gone meanwhile is simply not visible.
        windows_of(process, HINT_CARD_CLASS).into_iter().find(|window| unsafe { IsWindowVisible(*window) } != 0)
    }

    fn window_rect(window: HWND) -> RECT {
        let mut place = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: the rectangle is ours; a window gone fails the call and leaves the zeros.
        unsafe { GetWindowRect(window, &raw mut place) };
        place
    }

    fn in_front(editor: &Editor, what: &str) -> Result<(), String> {
        // SAFETY: takes nothing.
        if unsafe { GetForegroundWindow() } == editor.window { Ok(()) } else { Err(format!("{what}: the window typed in lost the front to {}", editor.front())) }
    }

    fn hints_file(root: &Path) -> Value {
        std::fs::read_to_string(root.join("data/hints.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null)
    }

    /// What the file says of a hint that has been drawn: how it left the screen, `shown` while it is on it.
    fn hint_how(root: &Path, id: &str) -> Option<String> {
        hints_file(root).get("seen")?.get(id)?.get("how")?.as_str().map(str::to_owned)
    }

    fn config(root: &Path, path: &[&str]) -> Value {
        let text = std::fs::read_to_string(root.join("config/config.json")).unwrap_or_default();
        let mut value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        for key in path {
            value = value.get(*key).cloned().unwrap_or(Value::Null);
        }
        value
    }

    /// The card is over the caret or below it, never on the line typed: the caret is in the edit control of this thread.
    fn clear_of_the_caret(editor: &Editor, card: HWND) -> Result<(), String> {
        let mut point = POINT { x: 0, y: 0 };
        // SAFETY: both calls write only into the point; the caret and the control belong to this thread.
        let known = unsafe { GetCaretPos(&raw mut point) != 0 && ClientToScreen(editor.edit, &raw mut point) != 0 };
        if !known {
            return Err("the place of the caret is unknown".to_owned());
        }
        let place = window_rect(card);
        if place.bottom > point.y && place.top < point.y {
            return Err(format!("the card at {}..{} covers the caret at {}", place.top, place.bottom, point.y));
        }
        Ok(())
    }

    /// A click on the card, the way a person makes one: the middle of a link, or the text, by screen coordinates. `second`
    /// is what the card's second link says.
    fn click_on_card(card: HWND, link: Click, second: &str) -> Result<(), String> {
        let place = window_rect(card);
        // SAFETY: a plain query; the card was found visible just before.
        let dpi = (unsafe { GetDpiForWindow(card) }).bits::<i32>();
        let size = (place.right - place.left, place.bottom - place.top);
        let (ok, never) = link_areas(dpi, size, HINT_OK_LABEL, second);
        let middle = |area: Area| (place.left + i32::midpoint(area.left, area.right), place.top + i32::midpoint(area.top, area.bottom));
        let (x, y) = match link {
            Click::Ok => middle(ok),
            Click::Never => middle(never),
            Click::Text | Click::Closed | Click::Choice(_) => (i32::midpoint(place.left, place.right), i32::midpoint(place.top, place.bottom)),
        };
        // SAFETY: a plain call with values.
        unsafe { SetCursorPos(x, y) };
        click()
    }

    /// The window typed in loses nothing to the card, the keys go on arriving, and the card goes when it is clicked.
    fn caret_hint(editor: &Editor, root: &Path, process: u32, link: Click) -> Result<(), String> {
        first_correction(editor)?;
        if !editor.pump_until(LONG, |_| hint_card(process).is_some()) {
            return Err("no hint appeared after the first correction".to_owned());
        }
        let card = hint_card(process).ok_or("the hint card went at once")?;
        in_front(editor, "the card appeared")?;
        clear_of_the_caret(editor, card)?;
        // The file is written right after the card is drawn.
        if !editor.pump_until(STANDARD, |_| hint_how(root, "first_correction_undo").is_some()) {
            return Err(format!("the hint on the screen was not written down: {}", hints_file(root)));
        }
        // Enter and a key after it go where they would have gone without the card.
        editor.scans(&[SCAN_ENTER])?;
        editor.expect("привет\r\n", 1, LONG)?;
        editor.scans(&[SCAN_SPACE])?;
        editor.expect("привет\r\n ", 1, LONG)?;
        in_front(editor, "typing went on under the card")?;
        if hint_card(process).is_none() {
            return Err("typing took the card away".to_owned());
        }
        click_on_card(card, link, HINT_NEVER_LABEL)?;
        // SAFETY: the card is a window of another process; the call takes it by value and fails if it is gone.
        if !editor.pump_until(STANDARD, |_| unsafe { IsWindow(card) } == 0) {
            return Err("a click on the card did not take it away".to_owned());
        }
        let wanted = match link {
            Click::Ok | Click::Choice(_) => "ok",
            Click::Never => "forever",
            Click::Text | Click::Closed => "click",
        };
        if !editor.pump_until(STANDARD, |_| hint_how(root, "first_correction_undo").as_deref() == Some(wanted)) {
            return Err(format!("the click was written down as {:?}, not {wanted}", hint_how(root, "first_correction_undo")));
        }
        if link == Click::Text {
            let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
            // SAFETY: takes the window by value and fails if it is gone.
            if !editor.pump_until(LONG, |_| unsafe { IsWindowVisible(window) } != 0 && unsafe { GetForegroundWindow() } == window) {
                return Err("a click on the text did not bring up the settings window".to_owned());
            }
            println!("WINDOWS_HINT_OPENS_SETTINGS_E2E_OK");
        } else {
            in_front(editor, "a click on the card")?;
            editor.scans(&[SCAN_SPACE])?;
            editor.expect("привет\r\n  ", 1, LONG)?;
        }
        if link == Click::Never && config(root, &["general", "hints"]) != json!(false) {
            return Err(format!("«больше не показывать» left the setting at {}", config(root, &["general", "hints"])));
        }
        Ok(())
    }

    /// With the setting off, a correction brings no card and writes down no hint.
    fn hints_off(editor: &Editor, root: &Path, process: u32) -> Result<(), String> {
        first_correction(editor)?;
        editor.pump(HINT_NOT_SHOWN_MARGIN + (HINT_TYPING_SETTLE_SECONDS * 1_000.0).to::<u64>());
        if hint_card(process).is_some() || hint_how(root, "first_correction_undo").is_some() {
            return Err("a hint showed with general.hints off".to_owned());
        }
        in_front(editor, "the hints are off")
    }

    /// The first hint of a new installation, near the tray icon: a card over the icon when the shell tells where the icon is,
    /// its balloon otherwise. Neither takes the front.
    fn tray_hint(editor: &Editor, root: &Path, process: u32) -> Result<(), String> {
        editor.activate();
        if !editor.pump_until(TRAY_HINT_APPEARS, |_| hint_how(root, "first_start").is_some()) {
            return Err(format!("the hint of the first start never showed: {}", hints_file(root)));
        }
        editor.pump(PROGRAM_SETTLES);
        in_front(editor, "the hint near the tray")?;
        if let Some(card) = hint_card(process) {
            let place = window_rect(card);
            let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
            // SAFETY: plain data, for which all zeros is valid (no GUID).
            let mut identifier: NOTIFYICONIDENTIFIER = unsafe { std::mem::zeroed() };
            identifier.cbSize = size_of::<NOTIFYICONIDENTIFIER>().low::<u32>();
            identifier.hWnd = window;
            identifier.uID = 1;
            let mut icon = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            // SAFETY: both structures live through the call.
            if unsafe { Shell_NotifyIconGetRect(&raw const identifier, &raw mut icon) } == S_OK
                && (i32::midpoint(place.left, place.right) - i32::midpoint(icon.left, icon.right)).abs() > (place.right - place.left) / 2 + CARD_NEAR_ICON_PIXELS
            {
                return Err("the card near the tray is far from the icon".to_owned());
            }
            println!("the card near the tray is at {}..{} x {}..{}, the icon at {}..{} x {}..{}", place.left, place.right, place.top, place.bottom, icon.left, icon.right, icon.top, icon.bottom);
            println!("WINDOWS_HINT_TRAY_CARD_E2E_OK");
        } else {
            println!("WINDOWS_HINT_TRAY_BALLOON_E2E_OK");
        }
        Ok(())
    }

    unsafe extern "system" fn collect_child(window: HWND, list: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: `list` is the vector `children_of` passes, alive for the whole enumeration.
        unsafe { (*list.pointer_mut::<Vec<HWND>>()).push(window) };
        1
    }

    fn children_of(window: HWND) -> Vec<HWND> {
        let mut children: Vec<HWND> = Vec::new();
        // SAFETY: the callback writes into this vector, which outlives the call.
        unsafe { EnumChildWindows(window, Some(collect_child), (&raw mut children).to::<LPARAM>()) };
        children
    }

    /// The text of a child window of another program: `WM_GETTEXT`, as GetWindowText does not reach another process's child.
    fn child_text(window: HWND) -> String {
        let mut text = vec![0_u16; CHILD_TEXT_CHARACTERS];
        // SAFETY: the buffer holds the number of characters given.
        let length = unsafe { SendMessageW(window, WM_GETTEXT, CHILD_TEXT_CHARACTERS, text.as_mut_ptr().to::<LPARAM>()) };
        String::from_utf16_lossy(&text[..length.max(0).to::<usize>()])
    }

    fn children_saying(window: HWND, part: &str) -> Vec<HWND> {
        children_of(window).into_iter().filter(|child| child_text(*child).contains(part)).collect()
    }

    fn press_button(button: HWND) {
        // SAFETY: the message takes no pointers; a button gone just does not answer.
        unsafe { SendMessageW(button, BM_CLICK, 0, 0) };
    }

    /// The cards of the settings window: on top of the page it opens on, and on the page of what is news, with its buttons.
    fn settings_hints(editor: &Editor, root: &Path, process: u32) -> Result<(), String> {
        let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
        // SAFETY: takes the window by value and fails if it is gone.
        if !editor.pump_until(LONG, |_| unsafe { IsWindowVisible(window) } != 0) {
            return Err("the settings window did not open".to_owned());
        }
        if !editor.pump_until(LONG, |_| hint_how(root, "hints_intro").is_some() && !children_saying(window, HINTS_SETTING_TITLE).is_empty()) {
            return Err(format!("no card on the overview page: {}", hints_file(root)));
        }
        let ok = *children_saying(window, HINT_OK_LABEL).first().ok_or("the card has no OK button")?;
        press_button(ok);
        // SAFETY: as above.
        if !editor.pump_until(STANDARD, |_| unsafe { IsWindow(ok) } == 0 && children_saying(window, HINTS_SETTING_TITLE).is_empty()) {
            return Err("OK did not take the card away".to_owned());
        }
        if hint_how(root, "hints_intro").as_deref() != Some("ok") {
            return Err(format!("OK was written down as {:?}", hint_how(root, "hints_intro")));
        }
        let hotkeys = *children_saying(window, PAGE_NAMES[3].1).first().ok_or("no navigation button to the hotkeys page")?;
        press_button(hotkeys);
        if !editor.pump_until(LONG, |_| children_saying(window, LAYOUT_SWITCH_KEY_TITLE).len() >= 2 && hint_how(root, "new_0_70_switch_layout_key").is_some()) {
            return Err(format!("no card of the news on the hotkeys page: {}", hints_file(root)));
        }
        let never = *children_saying(window, HINT_NEVER_LABEL).first().ok_or("the card has no «never» button")?;
        press_button(never);
        if !editor.pump_until(STANDARD, |_| config(root, &["general", "hints"]) == json!(false) && children_saying(window, HINT_NEVER_LABEL).is_empty()) {
            return Err("«больше не показывать» did not turn the hints off".to_owned());
        }
        let system = *children_saying(window, PAGE_NAMES[5].1).first().ok_or("no navigation button to the system page")?;
        press_button(system);
        if !editor.pump_until(LONG, |_| !children_saying(window, HINTS_SETTING_TITLE).is_empty()) {
            return Err("the system page has no checkbox of the hints".to_owned());
        }
        Ok(())
    }

    /// A word converted by itself, erased with Backspace and typed again as first typed: it stays, a rule of the user's keeps
    /// it, a notice at the caret says so with the hints off, and a click on its «Отменить» takes the rule back. The layout
    /// picked by hand protects no word here (`detection.respect_manual_layout` is off): the word typed again stays all the
    /// same.
    fn remembered_word(editor: &Editor, root: &Path, process: u32) -> Result<(), String> {
        let store = LearningStore::new(Some(root.join("data/learning.json")), None).map_err(|error| format!("{error:?}"))?;
        let remembered = || {
            let _ = store.load();
            store.keeps(1, "руддщ")
        };
        // The hook comes up after the process: the first word is typed again until the engine answers.
        let mut attempt = 0;
        loop {
            attempt += 1;
            editor.prepare(1)?;
            editor.word(&HELLO)?;
            match editor.expect("hello ", 0, LONG) {
                Ok(()) => break,
                Err(error) if attempt >= START_ATTEMPTS => return Err(error),
                Err(_) => editor.pump(PHASE_SETTLE),
            }
        }
        // Read, then erased key by key: no Home or click between, which would make it another place.
        editor.pump(WINDOW_OPENS);
        for _ in "hello ".chars() {
            editor.virtual_key(VK_BACK)?;
        }
        editor.expect("", 0, LONG)?;
        if !editor.api.request_layout(editor.layouts.1) || !editor.pump_until(STANDARD, |editor| editor.group() == 1) {
            return Err(format!("the Russian layout was not picked: {}", editor.group()));
        }
        editor.word(&HELLO)?;
        editor.expect("руддщ ", 1, LONG)?;
        if !editor.pump_until(STANDARD, |_| remembered()) {
            return Err(format!("the word typed again was not remembered: {:?}", store.rules()));
        }
        if !editor.pump_until(LONG, |_| hint_card(process).is_some()) {
            return Err("no notice of the remembered word".to_owned());
        }
        let card = hint_card(process).ok_or("the notice went at once")?;
        in_front(editor, "the notice appeared")?;
        click_on_card(card, Click::Never, HINT_UNDO_REMEMBERED_LABEL)?;
        // SAFETY: the card is a window of another process; the call takes it by value and fails if it is gone.
        if !editor.pump_until(STANDARD, |_| unsafe { IsWindow(card) } == 0) {
            return Err("a click on «Отменить» did not take the notice away".to_owned());
        }
        if !editor.pump_until(STANDARD, |_| !remembered()) {
            return Err(format!("«Отменить» left the rule: {:?}", store.rules()));
        }
        if hint_how(root, REMEMBERED_HINT_ID).is_some() {
            return Err(format!("the notice was written down as a hint: {}", hints_file(root)));
        }
        in_front(editor, "a click on «Отменить»")
    }

    /// The settings window, opened from the tray, maximized and closed to the tray, comes up with its controls when it is
    /// opened again (#81). ShowWindow(SW_RESTORE) of a window hidden while maximized restores it without the
    /// WM_SHOWWINDOW the window used to make its controls on: it came up empty.
    fn settings_reopened_maximized(editor: &Editor, _root: &Path, process: u32) -> Result<(), String> {
        let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
        // SAFETY: takes the window by value and fails if it is gone.
        let visible = || unsafe { IsWindowVisible(window) } != 0;
        // The navigation of the window is a control of it: its first line names the first page.
        let built = || !children_saying(window, PAGE_NAMES[0].1).is_empty();
        let open = |when: &str| -> Result<(), String> {
            // The shell lets the program of a clicked icon take the front, and so does this.
            // SAFETY: takes the process id by value.
            unsafe { AllowSetForegroundWindow(process) };
            let (menu, index, _) = tray_menu_line(editor, window, process, SETTINGS_LABEL)?;
            click_menu_line(menu, index)?;
            if editor.pump_until(LONG, |_| visible() && built()) {
                Ok(())
            } else {
                Err(format!("the settings window opened {when} is {}, with {} child windows", if visible() { "shown" } else { "hidden" }, children_of(window).len()))
            }
        };
        open("from the tray")?;
        // As the buttons of its title bar do.
        // SAFETY: the message takes no pointers.
        unsafe { PostMessageW(window, WM_SYSCOMMAND, SC_MAXIMIZE.to::<WPARAM>(), 0) };
        // SAFETY: takes the window by value and fails if it is gone.
        if !editor.pump_until(STANDARD, |_| unsafe { IsZoomed(window) } != 0) {
            return Err("the settings window was not maximized".to_owned());
        }
        // SAFETY: as above.
        unsafe { PostMessageW(window, WM_SYSCOMMAND, SC_CLOSE.to::<WPARAM>(), 0) };
        if !editor.pump_until(STANDARD, |_| !visible() && children_of(window).is_empty()) {
            return Err(format!("the maximized window closed to the tray is {}, with {} child windows", if visible() { "shown" } else { "hidden" }, children_of(window).len()));
        }
        open("again after it was closed maximized")
    }

    /// The window of another program's thread that has the keyboard of that thread.
    fn keyboard_of(window: HWND) -> HWND {
        // SAFETY: plain data, for which all zeros is valid.
        let mut thread: GUITHREADINFO = unsafe { std::mem::zeroed() };
        thread.cbSize = size_of::<GUITHREADINFO>().low::<u32>();
        // SAFETY: the structure is ours and says its size; a window gone gives the thread 0, the one in front.
        unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(window, std::ptr::null_mut()), &raw mut thread) };
        thread.hwndFocus
    }

    /// The size of the windows (`appearance.window_scale`) chosen with the arrow keys in its list: the open window takes it
    /// at once, on the page it shows, the list keeps the keyboard and stays in view, and the frame stays on the screen. The
    /// contents grow as far as the screen is wide enough for them (`window_scaled_dpi`), on the small one of a runner no
    /// further than its first steps. A maximized window stays maximized.
    fn settings_resized(editor: &Editor, root: &Path, process: u32) -> Result<(), String> {
        let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
        if !editor.pump_until(LONG, |_| !children_saying(window, PAGE_NAMES[5].1).is_empty()) {
            return Err("the settings window did not open".to_owned());
        }
        press_button(children_saying(window, PAGE_NAMES[5].1)[0]);
        let list = |percent: u32| children_saying(window, &format!("{percent} %")).first().copied();
        if !editor.pump_until(LONG, |_| list(100).is_some()) {
            return Err("the system page has no list of the sizes at 100 %".to_owned());
        }
        let first = list(100).ok_or("the list of the sizes went at once")?;
        // A click gives the list the keyboard and drops it down; the arrow keys choose in a closed one.
        // SAFETY: the messages take no pointers.
        unsafe {
            PostMessageW(first, WM_LBUTTONDOWN, 1, 0x0005_0005);
            PostMessageW(first, WM_LBUTTONUP, 0, 0x0005_0005);
        }
        if !editor.pump_until(STANDARD, |_| keyboard_of(window) == first) {
            return Err("a click did not give the list of the sizes the keyboard".to_owned());
        }
        // SAFETY: as above.
        unsafe { SendMessageW(first, CB_SHOWDROPDOWN, 0, 0) };
        let frame = window_rect(window);
        let work = work_area_at(POINT { x: i32::midpoint(frame.left, frame.right), y: i32::midpoint(frame.top, frame.bottom) });
        // SAFETY: a plain query.
        let monitor_dpi = (unsafe { GetDpiForWindow(window) }).bits::<i32>();
        let widest = (work.right - work.left) * BASE_DPI / MAIN_WINDOW_MIN_WIDTH_PIXELS;
        let dpi_at = |percent: u32| window_scaled_dpi(monitor_dpi, text_scale_factor(), f64::from(percent) / 100.0, widest);
        // SAFETY: takes the window by value and fails if it is gone.
        let maximized = |_: &Editor| unsafe { IsZoomed(window) } != 0;
        let mut before = (first, dpi_at(100));
        let mut choose = |key: u32, percent: u32| -> Result<(), String> {
            let dpi = dpi_at(percent);
            // The key goes where the keyboard is: a list that lost it with the controls made again would not take the next one.
            // SAFETY: the message takes no pointers.
            unsafe { PostMessageW(keyboard_of(window), WM_KEYDOWN, key.to::<WPARAM>(), 1) };
            let shown = || {
                let list = list(percent)?;
                let place = window_rect(list);
                Some((list != before.0, keyboard_of(window) == list, place.right - place.left))
            };
            let wanted = Some((dpi != before.1, true, scaled(CHOICE_CONTROL_WIDTH_PIXELS, dpi)));
            if !editor.pump_until(LONG, |_| shown() == wanted) {
                return Err(format!("{percent} %: the list is made again, has the keyboard, is so wide: {:?}, not {wanted:?}", shown()));
            }
            before = (list(percent).ok_or("the list went at once")?, dpi);
            let (place, frame) = (window_rect(before.0), window_rect(window));
            if place.top < frame.top || place.bottom > frame.bottom || place.right > frame.right {
                return Err(format!("{percent} %: the list at {}..{} is out of the window at {}..{}", place.top, place.bottom, frame.top, frame.bottom));
            }
            if !maximized(editor) && (frame.left < work.left || frame.top < work.top || frame.right > work.right || frame.bottom > work.bottom) {
                return Err(format!("{percent} %: the window at {}..{} x {}..{} hangs over the edge of the screen", frame.left, frame.right, frame.top, frame.bottom));
            }
            let stored = SettingsStore::new(Some(root.join("config/config.json"))).read(APPEARANCE_WINDOW_SCALE);
            if stored == Some(percent.to_string()) { Ok(()) } else { Err(format!("{percent} % is stored as {stored:?}")) }
        };
        for percent in &WINDOW_SCALE_PERCENTS[1..] {
            choose(VK_DOWN, *percent)?;
        }
        choose(VK_HOME, WINDOW_SCALE_PERCENTS[0])?;
        // SAFETY: the message takes no pointers.
        unsafe { PostMessageW(window, WM_SYSCOMMAND, SC_MAXIMIZE.to::<WPARAM>(), 0) };
        if !editor.pump_until(STANDARD, maximized) {
            return Err("the settings window was not maximized".to_owned());
        }
        choose(VK_END, WINDOW_SCALE_PERCENTS[WINDOW_SCALE_PERCENTS.len() - 1])?;
        if maximized(editor) { Ok(()) } else { Err("another size took the window out of being maximized".to_owned()) }
    }

    /// The page of the settings window that is open: the ones opened before it are hidden.
    fn open_page(window: HWND) -> HWND {
        let class = wide(PAGE_CLASS);
        let mut page: HWND = std::ptr::null_mut();
        loop {
            // SAFETY: the class name is NUL-terminated and lives through the call.
            page = unsafe { FindWindowExW(window, page, class.as_ptr(), std::ptr::null()) };
            // SAFETY: takes the window by value.
            if page.is_null() || unsafe { IsWindowVisible(page) } != 0 {
                return page;
            }
        }
    }

    /// The picture the page keeps of itself, dot by dot.
    fn picture_of(page: HWND) -> Vec<u8> {
        look_at(page).1
    }

    /// How many dots wide the page is, and its picture.
    fn look_at(page: HWND) -> (usize, Vec<u8>) {
        let mut size = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: fills the rectangle; the device contexts and the bitmap are made, used and given back here, and the buffer holds all its rows.
        unsafe {
            GetClientRect(page, &raw mut size);
            let mut dots = vec![0u8; (size.right * size.bottom * 4).to::<usize>()];
            let (hdc, memory) = (GetDC(page), CreateCompatibleDC(std::ptr::null_mut()));
            let bitmap = CreateCompatibleBitmap(hdc, size.right, size.bottom);
            let before = SelectObject(memory, bitmap);
            BitBlt(memory, 0, 0, size.right, size.bottom, hdc, 0, 0, SRCCOPY);
            SelectObject(memory, before);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>().low::<u32>(), biWidth: size.right, biHeight: -size.bottom, biPlanes: 1, biBitCount: 32, ..info.bmiHeader };
            GetDIBits(memory, bitmap, 0, size.bottom.bits::<u32>(), dots.as_mut_ptr().cast(), &raw mut info, DIB_RGB_COLORS);
            DeleteObject(bitmap);
            DeleteDC(memory);
            ReleaseDC(page, hdc);
            (size.right.to::<usize>(), dots)
        }
    }

    /// How many dots of two pictures of a page look different, and the first of them. Letters smoothed in a picture come out a shade beside those
    /// smoothed on the screen.
    fn differing(one: &[u8], other: &[u8]) -> Option<(usize, usize)> {
        if one.len() != other.len() {
            return Some((one.len().abs_diff(other.len()) / 4, 0));
        }
        let look_different = |one: &[u8; 4], other: &[u8; 4]| one.iter().zip(other).any(|(one, other)| one.abs_diff(*other) > SHADES_ALIKE);
        let pairs = one.as_chunks::<4>().0.iter().zip(other.as_chunks::<4>().0);
        let mut dots = pairs.enumerate().filter(|(_, (one, other))| look_different(one, other)).map(|(dot, _)| dot).peekable();
        let first = *dots.peek()?;
        Some((dots.count(), first))
    }

    /// Where a control stands on its page.
    fn rect_on(page: HWND, control: HWND) -> RECT {
        let (page, control) = (window_rect(page), window_rect(control));
        RECT { left: control.left - page.left, top: control.top - page.top, right: control.right - page.left, bottom: control.bottom - page.top }
    }

    /// Where the controls of this class stand on the page.
    fn controls_of(page: HWND, class: &str) -> Vec<RECT> {
        let (class, mut found, mut control) = (wide(class), Vec::new(), std::ptr::null_mut());
        loop {
            // SAFETY: the class name is NUL-terminated and lives through the call.
            control = unsafe { FindWindowExW(page, control, class.as_ptr(), std::ptr::null()) };
            if control.is_null() {
                return found;
            }
            found.push(window_rect(control));
        }
    }

    /// The window made wider and narrower by its edge (#59): the page is painted as it would be anew, to the dot, and no description
    /// stands under the control of its setting.
    fn settings_stretched(editor: &Editor, _root: &Path, process: u32) -> Result<(), String> {
        let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
        let mut wrong: Vec<String> = Vec::new();
        // A control under the pointer is drawn lit.
        // SAFETY: a plain call by value.
        unsafe { SetCursorPos(0, 0) };
        for (name, title) in [PAGE_NAMES[3], PAGE_NAMES[1], PAGE_NAMES[4], PAGE_NAMES[8]] {
            if !editor.pump_until(LONG, |_| !children_saying(window, title).is_empty()) {
                return Err("the settings window did not open".to_owned());
            }
            press_button(children_saying(window, title)[0]);
            let frame = window_rect(window);
            // SAFETY: a plain query.
            let least = scaled(MAIN_WINDOW_MIN_WIDTH_PIXELS, (unsafe { GetDpiForWindow(window) }).bits::<i32>());
            for width in [least + 160, least + 60, least + 120, least + 20] {
                // SAFETY: plain calls by value; the drawing goes into a device context that is given back.
                let (page, stretched) = unsafe {
                    SetWindowPos(window, std::ptr::null_mut(), frame.left, frame.top, width, frame.bottom - frame.top, SWP_NOACTIVATE | SWP_NOZORDER);
                    let page = open_page(window);
                    let stretched = picture_of(page);
                    // What stands there is blotted out with its controls, and the page is told to paint itself anew.
                    let hdc = GetDCEx(page, std::ptr::null_mut(), DCX_CACHE);
                    PatBlt(hdc, 0, 0, width, frame.bottom, WHITENESS);
                    ReleaseDC(page, hdc);
                    RedrawWindow(page, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
                    (page, stretched)
                };
                if page.is_null() || stretched.is_empty() {
                    return Err(format!("{name} at {width}: no page is open"));
                }
                if !editor.pump_until(LONG, |_| differing(&stretched, &picture_of(page)).is_none()) {
                    let anew = picture_of(page);
                    let (count, dot) = differing(&stretched, &anew).ok_or("the pictures came to agree at last")?;
                    let wide = window_rect(page).right - window_rect(page).left;
                    let (x, y) = (dot.to::<i32>() % wide, dot.to::<i32>() / wide);
                    let shades = |picture: &[u8]| picture.get(dot * 4..dot * 4 + 3).map(<[u8]>::to_vec);
                    let there: Vec<(String, RECT)> = children_of(page).into_iter().map(|child| (child_text(child), rect_on(page, child))).filter(|(_, place)| (place.left..place.right).contains(&x) && (place.top..place.bottom).contains(&y)).collect();
                    let there: Vec<String> = there.iter().map(|(text, place)| format!("{text:?} at {}..{} x {}..{}", place.left, place.right, place.top, place.bottom)).collect();
                    wrong.push(format!("{name} stretched to {width} is not the page painted anew: {count} dots differ, the first at {x}, {y} ({there:?}): {:?} and {:?}", shades(&stretched), shades(&anew)));
                }
                let (lists, texts) = (controls_of(open_page(window), "ComboBox"), controls_of(open_page(window), "Static"));
                for control in lists {
                    if let Some(text) = texts.iter().find(|text| (control.top..=control.bottom).contains(&text.top) && text.right > control.left && text.left < control.right) {
                        return Err(format!("{name} at {width}: a text at {}..{} runs under the list at {}", text.left, text.right, control.left));
                    }
                }
            }
        }
        if wrong.is_empty() { Ok(()) } else { Err(wrong.join("; ")) }
    }

    /// While the window is stretched its page is seen as it was and then as it is, never a part of it in its new place over the rest in the old one
    /// (#59): a drop-down list painted itself as it was moved, long before its page.
    fn settings_stretched_whole(editor: &Editor, _root: &Path, process: u32) -> Result<(), String> {
        let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
        // The list of the programs is as wide as the page leaves it.
        let (name, title) = PAGE_NAMES[4];
        if !editor.pump_until(LONG, |_| !children_saying(window, title).is_empty()) {
            return Err("the settings window did not open".to_owned());
        }
        // SAFETY: a plain call by value.
        unsafe { SetCursorPos(0, 0) };
        press_button(children_saying(window, title)[0]);
        let frame = window_rect(window);
        // SAFETY: a plain query.
        let least = scaled(MAIN_WINDOW_MIN_WIDTH_PIXELS, (unsafe { GetDpiForWindow(window) }).bits::<i32>());
        for width in [least + 160, least + 60, least + 130, least + 20, least + 160] {
            let page = open_page(window).to::<isize>();
            let before = settled_look(editor, page.pointer_mut::<std::ffi::c_void>());
            if page == 0 || before.1.is_empty() {
                return Err(format!("{name}: no page is open"));
            }
            let (watched, done) = (std::sync::Barrier::new(2), AtomicBool::new(false));
            let looks = std::thread::scope(|scope| {
                let watch = scope.spawn(|| {
                    let mut looks = vec![look_at(page.pointer_mut::<std::ffi::c_void>())];
                    watched.wait();
                    while !done.load(Ordering::Relaxed) {
                        let size = window_rect(page.pointer_mut::<std::ffi::c_void>());
                        let look = look_at(page.pointer_mut::<std::ffi::c_void>());
                        let now = window_rect(page.pointer_mut::<std::ffi::c_void>());
                        // A page that has become smaller meanwhile leaves the rest of the picture empty.
                        let whole = (size.right - size.left, size.bottom - size.top) == (now.right - now.left, now.bottom - now.top);
                        if whole && looks.last() != Some(&look) {
                            looks.push(look);
                        }
                    }
                    looks
                });
                watched.wait();
                // SAFETY: a plain call by value; it is back once the program has laid the page out.
                unsafe { SetWindowPos(window, std::ptr::null_mut(), frame.left, frame.top, width, frame.bottom - frame.top, SWP_NOACTIVATE | SWP_NOZORDER) };
                done.store(true, Ordering::Relaxed);
                watch.join()
            });
            let looks = looks.map_err(|_| "the page could not be watched".to_owned())?;
            let after = settled_look(editor, page.pointer_mut::<std::ffi::c_void>());
            if let Some((from_before, from_after)) = looks.iter().find_map(|look| apart(look, &before).zip(apart(look, &after))) {
                return Err(format!("{name} stretched to {width} is seen neither as it was nor as it is: dots that differ and the first of them, x and y, {from_before:?} and {from_after:?}"));
            }
        }
        Ok(())
    }

    /// The look of the page once it stays the same: a page just opened comes up over some frames.
    fn settled_look(editor: &Editor, page: HWND) -> (usize, Vec<u8>) {
        let mut look = look_at(page);
        for _ in 0..LONG / PHASE_SETTLE {
            editor.pump(PHASE_SETTLE);
            let next = look_at(page);
            if next == look {
                break;
            }
            look = next;
        }
        look
    }

    /// How many dots of two looks of a page differ where both have it, and where the first of them is.
    fn apart(one: &(usize, Vec<u8>), other: &(usize, Vec<u8>)) -> Option<(usize, usize, usize)> {
        let wide = one.0.min(other.0);
        let part = |look: &(usize, Vec<u8>)| look.1.chunks_exact((look.0 * 4).max(1)).map(|row| row[..wide * 4].to_vec()).collect::<Vec<_>>();
        let (one, other) = (part(one), part(other));
        let tall = one.len().min(other.len());
        differing(&one[..tall].concat(), &other[..tall].concat()).map(|(count, first)| (count, first % wide, first / wide))
    }

    /// A page of the settings window taller than the window goes to its end and back as a whole (#59): by the wheel, one
    /// turn as far as the other, and by the commands of the scroll bar. It stops at both ends.
    fn settings_scrolled(editor: &Editor, _root: &Path, process: u32) -> Result<(), String> {
        let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
        if !editor.pump_until(LONG, |_| !children_saying(window, PAGE_NAMES[1].1).is_empty()) {
            return Err("the settings window did not open".to_owned());
        }
        press_button(children_saying(window, PAGE_NAMES[1].1)[0]);
        let (page, bar_class) = (open_page(window), wide("SCROLLBAR"));
        // SAFETY: the class name is NUL-terminated and lives through the call.
        let bar = unsafe { FindWindowExW(window, std::ptr::null_mut(), bar_class.as_ptr(), std::ptr::null()) };
        let (mut view, mut corner) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, POINT { x: 0, y: 0 });
        // SAFETY: both fill the structure they are given.
        unsafe {
            GetClientRect(window, &raw mut view);
            ClientToScreen(window, &raw mut corner);
        }
        let place = window_rect(page);
        // Where the top of the page stands, 0 at its beginning and less further down, and where it stands at the end.
        let top = || window_rect(page).top - corner.y;
        let end = view.bottom - (place.bottom - place.top);
        if top() != 0 || end >= 0 {
            return Err(format!("the page at {}..{} is not a tall one from its beginning in a window of {}", place.top, place.bottom, view.bottom));
        }
        // SAFETY: the message takes no pointers.
        let turn = |notches: i16| unsafe { SendMessageW(page, WM_MOUSEWHEEL, usize::from((notches * 120).bits::<u16>()) << 16, 0) };
        turn(-1);
        let step = top();
        turn(-1);
        if step >= 0 || top() != (2 * step).max(end) {
            return Err(format!("two turns of the wheel took the page to {step} and {}", top()));
        }
        for _ in 0..end / step {
            turn(-1);
        }
        if top() != end {
            return Err(format!("the wheel took the page to {}, not to its end at {end}", top()));
        }
        turn(1);
        if top() != end - step {
            return Err(format!("the wheel took the page back from {end} to {}, not by {}", top(), -step));
        }
        for (command, wanted) in [(SB_TOP, 0), (SB_BOTTOM, end), (SB_PAGEUP, (end + view.bottom).min(0)), (SB_TOP, 0), (SB_LINEUP, 0)] {
            // SAFETY: the message carries the handle of the scroll bar and no pointers.
            unsafe { SendMessageW(window, WM_VSCROLL, command.to::<WPARAM>(), bar.to::<LPARAM>()) };
            if top() != wanted {
                return Err(format!("the command {command} of the scroll bar took the page to {}, not to {wanted}", top()));
            }
        }
        // Tab takes the keyboard from the name of the page, which the press above gave it to, down the page, and the page
        // follows: whatever has the keyboard is in view.
        for step in 0..TABS_PAST_THE_WINDOW {
            let before = keyboard_of(window);
            // SAFETY: the message takes no pointers.
            unsafe { PostMessageW(before, WM_KEYDOWN, VK_TAB.to::<WPARAM>(), 1) };
            let in_view = || {
                let (now, place) = (keyboard_of(window), window_rect(keyboard_of(window)));
                now != before && place.top >= corner.y && place.bottom <= corner.y + view.bottom
            };
            if !editor.pump_until(STANDARD, |_| in_view()) {
                let place = window_rect(keyboard_of(window));
                return Err(format!("Tab {step} left the keyboard at {}..{} in a window at {}..{}", place.top, place.bottom, corner.y, corner.y + view.bottom));
            }
        }
        if top() == 0 { Err("Tab took the keyboard down the page, and the page stayed where it was".to_owned()) } else { Ok(()) }
    }

    /// A click of the mouse at the point of the screen, the window under it kept above the others.
    fn click_in(window: HWND, (x, y): (i32, i32)) -> Result<(), String> {
        // SAFETY: plain calls with values.
        unsafe {
            SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            SetCursorPos(x, y);
        }
        click()
    }

    /// The thumb of the scroll bar the window draws over a material takes the page with it as the mouse pulls it, and stays
    /// where it is let go. A window with the solid background has the bar of Windows.
    fn thumb_pulled(editor: &Editor, window: HWND) -> Result<(), String> {
        let class = wide(BAR_CLASS);
        // SAFETY: the class name is NUL-terminated and lives through the call.
        let bar = unsafe { FindWindowExW(window, std::ptr::null_mut(), class.as_ptr(), std::ptr::null()) };
        if bar.is_null() {
            return Ok(());
        }
        let page = open_page(window);
        let top = || window_rect(page).top;
        let (place, before) = (window_rect(bar), top());
        let at = |y: i32| (place.right - 6, place.top + y);
        // SAFETY: takes values.
        let point = |(x, y): (i32, i32)| unsafe { SetCursorPos(x, y) };
        point(at(12));
        buttons(&[MOUSEEVENTF_LEFTDOWN])?;
        point(at(112));
        let pulled = editor.pump_until(STANDARD, |_| top() < before);
        buttons(&[MOUSEEVENTF_LEFTUP])?;
        if !pulled {
            return Err(format!("the thumb pulled down left the page at {}", top()));
        }
        point(at(12));
        let left = top();
        editor.pump_until(200, |_| false);
        if top() == left { Ok(()) } else { Err(format!("let go at {left}, the page went on to {}", top())) }
    }

    /// The controls of the settings window take a click all over, not at their letters alone: over a material (Mica), which
    /// is chosen first where this Windows has it, a page lets the mouse through wherever its card shows. The arrows of a
    /// number lead it the way they point. The accent colour of Windows is taken too.
    fn settings_clicked(editor: &Editor, root: &Path, process: u32) -> Result<(), String> {
        let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
        // SAFETY: takes the window by value and fails if it is gone.
        let seen = |text: &str| children_saying(window, text).into_iter().find(|child| unsafe { IsWindowVisible(*child) } != 0);
        let open = |name: &str| -> Result<(), String> {
            let title = PAGE_NAMES.iter().find(|(page, _)| *page == name).map_or("", |(_, title)| *title);
            if !editor.pump_until(LONG, |_| seen(title).is_some()) {
                return Err(format!("the settings window has no page {name}"));
            }
            press_button(seen(title).ok_or("the button of the page went away")?);
            Ok(())
        };
        open("appearance")?;
        // Mica, and the colour of Windows: the second line of each list, opened and led by the keys. The background makes the
        // controls again as soon as the line is reached, the colour does not.
        for (name, choices, anew) in [("backdrop", windows_backdrop_setting().choices, true), ("accent", windows_accent_setting("").choices, false)] {
            let (first, second) = (&choices[0].1, &choices[1]);
            let Some(list) = seen(first) else { continue };
            // SAFETY: the messages take no pointers.
            unsafe {
                SendMessageW(list, CB_SHOWDROPDOWN, 1, 0);
                PostMessageW(list, WM_KEYDOWN, VK_DOWN.to::<WPARAM>(), 1);
            }
            let chosen = || config(root, &["appearance", name]).as_str() == Some(second.0.as_str());
            if !editor.pump_until(STANDARD, |_| chosen() && seen(&second.1).is_some_and(|shown| (shown != list) == anew)) {
                return Err(format!("the settings window did not take the {name}"));
            }
            // SAFETY: as above; a list that is gone takes nothing.
            unsafe { PostMessageW(list, WM_KEYDOWN, VK_RETURN.to::<WPARAM>(), 1) };
            editor.pump_until(200, |_| false);
            if seen(&second.1).is_none() {
                return Err(format!("the list of the {name} lost its line as it was closed"));
            }
        }
        open("autocorrection")?;
        let title = autocorrection_settings().into_iter().find(|spec| spec.path == DETECTION_CONTEXT_AWARE.path()).ok_or("the page has no such setting")?.title;
        let context = || config(root, &["detection", "context_aware"]).as_bool();
        if !editor.pump_until(STANDARD, |_| seen(&title).is_some()) {
            return Err("the check box is not on the page".to_owned());
        }
        let box_ = seen(&title).ok_or("the check box went away")?;
        // Past the end of its text.
        let place = window_rect(box_);
        click_in(window, (place.right - 6, i32::midpoint(place.top, place.bottom)))?;
        if !editor.pump_until(STANDARD, |_| context() == Some(false)) {
            return Err(format!("a click beside the text of the check box left the setting at {:?}", context()));
        }
        // The button that takes it back came up with the change; its corner has no letters.
        let reset = seen(RESET_BUTTON_LABEL).ok_or("no button takes the change back")?;
        let place = window_rect(reset);
        click_in(window, (place.left + 5, place.top + 5))?;
        if !editor.pump_until(STANDARD, |_| context() == Some(true)) {
            return Err(format!("a click beside the letters of the reset button left the setting at {:?}", context()));
        }
        let class = wide("msctls_updown32");
        let mut arrows: HWND = std::ptr::null_mut();
        for page in children_of(window) {
            // SAFETY: the class name is NUL-terminated and lives through the call.
            let first = unsafe { FindWindowExW(page, std::ptr::null_mut(), class.as_ptr(), std::ptr::null()) };
            // SAFETY: takes the window by value.
            if !first.is_null() && unsafe { IsWindowVisible(first) } != 0 {
                arrows = first;
                break;
            }
        }
        if arrows.is_null() {
            return Err("no number on the page has arrows".to_owned());
        }
        let number = || config(root, &["detection", "minimum_length"]).as_i64().unwrap_or_default();
        let (place, start) = (window_rect(arrows), number());
        for (row, wanted) in [(place.top + 4, start + 1), (place.bottom - 4, start)] {
            click_in(window, (i32::midpoint(place.left, place.right), row))?;
            if !editor.pump_until(STANDARD, |_| number() == wanted) {
                return Err(format!("the arrow took the number to {}, not to {wanted}", number()));
            }
        }
        thumb_pulled(editor, window)
    }

    /// A hotkey is taken from the keys pressed: «Задать» beside its field, a letter that is no hotkey alone, then the hotkey. The
    /// hotkey it was does not fire meanwhile, and after that fires no more.
    fn hotkey_picked(editor: &Editor, root: &Path, process: u32) -> Result<(), String> {
        let window = *windows_of(process, SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
        // SAFETY: takes the window by value and fails if it is gone.
        let seen = |text: &str| children_saying(window, text).into_iter().find(|child| unsafe { IsWindowVisible(*child) } != 0);
        let title_of = |name: &str| PAGE_NAMES.iter().find(|(page, _)| *page == name).map_or("", |(_, title)| *title);
        let title = title_of("hotkeys");
        if !editor.pump_until(LONG, |_| seen(title).is_some()) {
            return Err("the settings window has no page of the hotkeys".to_owned());
        }
        press_button(seen(title).ok_or("the button of the page went away")?);
        // The first button of the page: that of the pause of the program, F9 here. The line under the title names it too.
        let first = || children_saying(window, PICK_HOTKEY_LABEL).into_iter().find(|child| child_text(*child) == PICK_HOTKEY_LABEL);
        if !editor.pump_until(STANDARD, |_| first().is_some()) {
            return Err("no hotkey can be taken from the keys".to_owned());
        }
        let button = first().ok_or("the button went away")?;
        let place = window_rect(button);
        let paused = || config(root, &["enabled"]).as_bool() == Some(false);
        let press = |keys: &[u32]| -> Result<(), String> {
            let of = |pressed: bool| move |&virtual_key: &u32| NativeInput { virtual_key, ..user(pressed) };
            editor.send(&keys.iter().map(of(true)).chain(keys.iter().rev().map(of(false))).collect::<Vec<NativeInput>>())
        };
        for (keys, wanted) in [([VK_CONTROL, VK_MENU, u32::from(b'K')], "Ctrl+Alt+K"), ([VK_CONTROL, VK_MENU, u32::from(b'J')], "Ctrl+Alt+J")] {
            click_in(window, (i32::midpoint(place.left, place.right), i32::midpoint(place.top, place.bottom)))?;
            if !editor.pump_until(STANDARD, |_| seen(PICK_HOTKEY_PROMPT).is_some()) {
                return Err("the field does not wait for the keys".to_owned());
            }
            press(&keys[2..])?;
            if !editor.pump_until(STANDARD, |_| seen(PICK_HOTKEY_MODIFIER_PROMPT).is_some()) {
                return Err("a letter alone was not refused".to_owned());
            }
            press(&keys)?;
            if !editor.pump_until(STANDARD, |_| config(root, &["hotkeys", "toggle"]).as_str() == Some(wanted) && seen(wanted).is_some()) {
                return Err(format!("the hotkey is {}, not {wanted}", config(root, &["hotkeys", "toggle"])));
            }
        }
        if paused() {
            return Err("the hotkey fired while another was picked for it".to_owned());
        }
        press(&[VK_CONTROL, VK_MENU, u32::from(b'K')])?;
        press(&[VK_CONTROL, VK_MENU, u32::from(b'J')])?;
        if !editor.pump_until(STANDARD, |_| paused()) {
            return Err("the hotkey picked does not fire".to_owned());
        }
        Ok(())
    }

    /// The settings window as it is opened and closed, at another size, its pages scrolled, and its controls under the mouse.
    fn settings_window(editor: &Editor, binary: &Path) -> Result<(), String> {
        with_program(editor, binary, "maximized", false, None, &["--hidden"], settings_reopened_maximized)?;
        println!("WINDOWS_SETTINGS_REOPENED_MAXIMIZED_E2E_OK");
        with_program(editor, binary, "resized", false, None, &[], settings_resized)?;
        println!("WINDOWS_SETTINGS_RESIZED_E2E_OK");
        with_program(editor, binary, "stretched", false, None, &[], settings_stretched)?;
        println!("WINDOWS_SETTINGS_STRETCHED_E2E_OK");
        with_program(editor, binary, "stretched-whole", false, None, &[], settings_stretched_whole)?;
        println!("WINDOWS_SETTINGS_STRETCHED_WHOLE_E2E_OK");
        with_program(editor, binary, "scrolled", false, None, &[], settings_scrolled)?;
        println!("WINDOWS_SETTINGS_SCROLLED_E2E_OK");
        with_program(editor, binary, "clicked", false, None, &[], settings_clicked)?;
        println!("WINDOWS_SETTINGS_CLICKED_E2E_OK");
        with_program(editor, binary, "picked", false, None, &[], hotkey_picked)?;
        println!("WINDOWS_HOTKEY_PICKED_E2E_OK");
        Ok(())
    }

    /// A phase with a program of its own, with a clean data folder holding `seed` as `hints.json`.
    fn with_program(
        editor: &Editor, binary: &Path, name: &str, setting: bool, seed: Option<String>, arguments: &[&str],
        phase: impl FnOnce(&Editor, &Path, u32) -> Result<(), String>,
    ) -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("keyswitch-e2e-hints-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        editor.empty();
        std::fs::create_dir_all(root.join("data")).map_err(|error| error.to_string())?;
        configure(&root, &[("general.hints", json!(setting))])?;
        if let Some(seed) = seed {
            std::fs::write(root.join("data/hints.json"), seed).map_err(|error| error.to_string())?;
        }
        let mut child = launch(binary, &root, arguments)?;
        let outcome = phase(editor, &root, child.id());
        let _ = child.kill();
        let _ = child.wait();
        if outcome.is_err()
            && let Ok(log) = std::fs::read_to_string(root.join("data/keyswitch.log"))
        {
            println!("{}", log.lines().rev().take(30).collect::<Vec<&str>>().join("\n"));
        }
        let _ = std::fs::remove_dir_all(&root);
        outcome.map_err(|error| format!("{name}: {error}"))
    }

    /// What `ask` answers once no other program holds the clipboard.
    fn with_clipboard<T>(mut ask: impl FnMut() -> Result<Option<T>, WindowsBackendError>) -> Result<T, String> {
        let deadline = Instant::now() + Duration::from_millis(STANDARD);
        loop {
            match ask() {
                Ok(Some(answer)) => return Ok(answer),
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                Ok(None) => return Err("another program holds the clipboard".to_owned()),
                Err(error) => return Err(format!("{error:?}")),
            }
        }
    }

    fn clipboard_text(api: &NativeWindowsAPI) -> Result<(String, ClipboardVersion), String> {
        with_clipboard(|| Ok(api.clipboard_text(CLIPBOARD_CHECK_CHARACTERS)))
    }

    /// The text of the clipboard as the calls of the program put it there, in place of `over`: its version, or None when the
    /// clipboard holds something else by then.
    fn put_text(api: &NativeWindowsAPI, text: &str, over: ClipboardVersion) -> Result<Option<ClipboardVersion>, String> {
        let bytes = wide(text).into_iter().flat_map(u16::to_le_bytes).collect();
        let contents = ClipboardContents { formats: vec![(CF_UNICODETEXT, bytes)], complete: true };
        with_clipboard(|| api.write_clipboard(&contents, over, None)).map(|write| match write {
            ClipboardWrite::Written(version) => Some(version),
            ClipboardWrite::Changed => None,
        })
    }

    /// The clipboard of Windows under the calls the program borrows it with: what is put there keeps its number, a copy made
    /// by a window since is left alone, and what was there before goes back whole.
    fn clipboard_calls(editor: &Editor) -> Result<(), String> {
        let api = &editor.api;
        let (before, version) = with_clipboard(|| Ok(api.read_clipboard(CLIPBOARD_SNAPSHOT_MAX_BYTES)))?;
        if !before.complete {
            println!("WINDOWS_CLIPBOARD_SKIPPED: it holds what cannot be kept as bytes");
            return Ok(());
        }
        let ours = put_text(api, "первое", version)?.ok_or("the clipboard changed while nobody copied")?;
        // Long enough for the clipboard history and any other listener to have read it.
        editor.pump(PHASE_SETTLE);
        let found = clipboard_text(api)?;
        if (found.0.as_str(), found.1.sequence) != ("первое", ours.sequence) || api.clipboard_version().sequence != ours.sequence {
            return Err(format!("our own text under {ours:?} is found as {found:?}"));
        }
        // A copy of a window, as the user makes it.
        if !set_clipboard_text(editor.edit, "второе") {
            return Err("the window could not copy".to_owned());
        }
        let copied = clipboard_text(api)?;
        if copied.0 != "второе" || copied.1.owner != editor.edit.to::<isize>().to::<i64>() {
            return Err(format!("the copy of the window is found as {copied:?}"));
        }
        if let Some(version) = put_text(api, "третье", ours)? {
            return Err(format!("a text went over the copy of the window: {version:?}"));
        }
        let kept = clipboard_text(api)?;
        if kept != copied {
            return Err(format!("the copy of the window became {kept:?}"));
        }
        let last = put_text(api, "третье", copied.1)?.ok_or("the copy of the window was not replaced")?;
        match with_clipboard(|| api.write_clipboard(&before, last, None))? {
            ClipboardWrite::Written(_) => {}
            ClipboardWrite::Changed => return Err("the clipboard was not given back".to_owned()),
        }
        let (after, _) = with_clipboard(|| Ok(api.read_clipboard(CLIPBOARD_SNAPSHOT_MAX_BYTES)))?;
        if before.formats.iter().any(|format| !after.formats.contains(format)) {
            return Err(format!("of {} formats the clipboard has {} back", before.formats.len(), after.formats.len()));
        }
        println!("WINDOWS_CLIPBOARD_E2E_OK");
        Ok(())
    }

    /// A field with a caret that shows its text to nobody, as in programs that draw their own: its text, all of it selected or
    /// none. Ctrl+Insert copies it. It answers the messages of Scintilla too, in UTF-8, of which `KeySwitch` asks a field of
    /// that class alone.
    static OWN_FIELD: Mutex<(String, bool)> = Mutex::new((String::new(), false));
    /// How many times Ctrl+Insert was pressed in it.
    static OWN_FIELD_COPIES: AtomicUsize = AtomicUsize::new(0);

    extern "system" fn own_field_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let mut field = OWN_FIELD.lock().expect("the field");
        match message {
            // SAFETY: the caret is of this window, which has the keyboard now.
            WM_SETFOCUS => unsafe {
                CreateCaret(window, std::ptr::null_mut(), 2, 16);
            },
            // SAFETY: as above: the caret goes with the keyboard.
            WM_KILLFOCUS => unsafe {
                DestroyCaret();
            },
            // SAFETY: takes a key by value.
            WM_KEYDOWN if wparam == VK_INSERT.to::<usize>() && unsafe { GetKeyState(VK_CONTROL.to::<i32>()) } < 0 => {
                OWN_FIELD_COPIES.fetch_add(1, Ordering::Relaxed);
                if field.1 {
                    set_clipboard_text(window, &field.0);
                }
            }
            WM_CHAR => {
                if let Some(character) = char::from_u32(wparam.low::<u32>()).filter(|character| !character.is_control()) {
                    if field.1 {
                        field.0.clear();
                    }
                    field.1 = false;
                    field.0.push(character);
                }
            }
            SCI_GETSELECTIONEMPTY => return LRESULT::from(!field.1),
            SCI_GETSELECTIONS => return 1,
            SCI_GETSELECTIONEND | SCI_GETLENGTH => return field.0.len().to::<LRESULT>(),
            SCI_GETCODEPAGE => return CP_UTF8.to::<LRESULT>(),
            // A signed character, as Scintilla gives it.
            SCI_GETCHARAT => return field.0.as_bytes().get(wparam).map_or(0, |byte| LRESULT::from(byte.bits::<i8>())),
            _ => {
                // The default handling may send a message back to this procedure; it answers 0 to the start of the selection
                // and to whether the text can only be read.
                drop(field);
                // SAFETY: the arguments are the ones this window procedure was given.
                return unsafe { DefWindowProcW(window, message, wparam, lparam) };
            }
        }
        0
    }

    /// The field of `own_field_procedure`, of the class `class`, over the edit of the editor, with the keyboard and `text` in
    /// it, all selected.
    fn own_field(editor: &Editor, class: &str, text: &str) -> Result<HWND, String> {
        let class = wide(class);
        *OWN_FIELD.lock().expect("the field") = (text.to_owned(), true);
        // SAFETY: every pointer stays alive for its call; the window is of this thread, and the handle returned is checked.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let mut description: WNDCLASSW = std::mem::zeroed();
            description.lpfnWndProc = Some(own_field_procedure);
            description.hInstance = instance;
            description.lpszClassName = class.as_ptr();
            RegisterClassW(&raw const description);
            let field = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), WS_CHILD | WS_VISIBLE, 0, 0, 620, 200, editor.window, std::ptr::null_mut(), instance, std::ptr::null());
            if field.is_null() {
                return Err("the field was not created".to_owned());
            }
            ShowWindow(editor.edit, SW_HIDE);
            SetFocus(field);
            Ok(field)
        }
    }

    /// The own field goes, and the edit of the editor is in its place again.
    fn end_own_field(editor: &Editor, field: HWND) {
        // SAFETY: both windows are of this thread.
        unsafe {
            DestroyWindow(field);
            ShowWindow(editor.edit, SW_SHOW);
        }
    }

    /// The editor of Scintilla (Notepad++), whose text UI Automation does not see: its selection is read by its own messages
    /// and converted, and with nothing selected the press switches the layout. Nothing is copied either time.
    fn scintilla_selection(editor: &Editor) -> Result<(), String> {
        editor.prepare(1)?;
        let copies = OWN_FIELD_COPIES.load(Ordering::Relaxed);
        let field = own_field(editor, SCINTILLA_WINDOW_CLASS, "привет")?;
        let outcome = (|| -> Result<(), String> {
            for (what, group) in [("the selection", 0), ("nothing selected", 1)] {
                editor.pump(TAPS_APART);
                editor.virtual_key(VK_PAUSE)?;
                if !editor.pump_until(LONG, |editor| OWN_FIELD.lock().expect("the field").0 == "ghbdtn" && editor.group() == group) {
                    let shown = OWN_FIELD.lock().expect("the field").clone();
                    return Err(format!("{what} in Scintilla: the field holds {shown:?} with the layout {}", editor.group()));
                }
            }
            Ok(())
        })();
        end_own_field(editor, field);
        outcome?;
        if OWN_FIELD_COPIES.load(Ordering::Relaxed) == copies { Ok(()) } else { Err("the selection in Scintilla was copied".to_owned()) }
    }

    /// The program borrows the clipboard twice: for the text of an abbreviation it pastes, and for a selection only a copy can
    /// read. Each time the user's own text is on it again afterwards.
    fn clipboard_borrowed(editor: &Editor, binary: &Path) -> Result<(), String> {
        const THEIRS: &str = "скопировано раньше";
        let api = &editor.api;
        let (before, version) = with_clipboard(|| Ok(api.read_clipboard(CLIPBOARD_SNAPSHOT_MAX_BYTES)))?;
        if !before.complete {
            println!("WINDOWS_CLIPBOARD_SKIPPED: it holds what cannot be kept as bytes");
            return Ok(());
        }
        let root = std::env::temp_dir().join(format!("keyswitch-e2e-clipboard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        editor.empty();
        std::fs::create_dir_all(root.join("data")).map_err(|error| error.to_string())?;
        configure(&root, &[])?;
        SettingsStore::new(Some(root.join("config/config.json"))).write(HOTKEYS_SELECTION_LAYOUT, "Pause".to_owned(), true).map_err(|error| format!("{error:?}"))?;
        SnippetStore::open(root.join("data/snippets.json")).save(None, "lhd", "первая строка\nвторая ✓").map_err(|error| error.to_string())?;
        put_text(api, THEIRS, version)?.ok_or("the clipboard changed while nobody copied")?;
        let given_back = |what: &str| {
            if editor.pump_until(STANDARD, |_| clipboard_text(api).is_ok_and(|(text, _)| text == THEIRS)) { Ok(()) } else { Err(format!("{what}: the clipboard holds {:?}", clipboard_text(api))) }
        };
        let mut child = start(binary, &root)?;
        let outcome = (|| -> Result<(), String> {
            if !editor.pump_until(ENGINE_READY, |_| engine_ready_line(&root).is_some()) {
                return Err("the program never brought its engine up".to_owned());
            }
            editor.pump(WINDOW_OPENS);
            // The first word after a start waits for the hook, as in `first_correction`.
            let mut attempt = 0;
            loop {
                attempt += 1;
                editor.prepare(0)?;
                editor.scans(&[SCAN_L, SCAN_H, SCAN_D, SCAN_SPACE])?;
                match editor.expect("первая строка\r\nвторая ✓ ", 0, LONG) {
                    Ok(()) => break,
                    Err(error) if attempt >= START_ATTEMPTS => return Err(format!("the abbreviation: {error}")),
                    Err(_) => {
                        // Two lines, which `prepare` does not clear.
                        editor.empty();
                        editor.pump(TAPS_APART);
                    }
                }
            }
            given_back("after the abbreviation")?;
            println!("WINDOWS_ABBREVIATION_PASTED_E2E_OK");
            editor.empty();
            editor.prepare(0)?;
            let field = own_field(editor, "KeySwitchE2EField", "ghbdtn")?;
            editor.pump(TAPS_APART);
            editor.virtual_key(VK_PAUSE)?;
            let converted = editor.pump_until(LONG, |editor| OWN_FIELD.lock().expect("the field").0 == "привет" && editor.group() == 1);
            let shown = OWN_FIELD.lock().expect("the field").clone();
            end_own_field(editor, field);
            if !converted {
                return Err(format!("the selection only a copy can read: the field holds {shown:?} with the layout {}", editor.group()));
            }
            given_back("after the selection")?;
            println!("WINDOWS_COPIED_SELECTION_E2E_OK");
            scintilla_selection(editor)?;
            println!("WINDOWS_SCINTILLA_SELECTION_E2E_OK");
            Ok(())
        })();
        let _ = child.kill();
        let _ = child.wait();
        if outcome.is_err()
            && let Ok(log) = std::fs::read_to_string(root.join("data/keyswitch.log"))
        {
            println!("{}", log.lines().rev().take(30).collect::<Vec<&str>>().join("\n"));
        }
        let _ = std::fs::remove_dir_all(&root);
        // What was there before the test.
        let (_, version) = clipboard_text(api)?;
        with_clipboard(|| api.write_clipboard(&before, version, None))?;
        editor.activate();
        outcome
    }

    /// The settings file held by another program as KeySwitch starts, as an antivirus holds one: the program corrects nothing
    /// meanwhile, for the user may have turned it off in there; let go, the file is in force, and as it was.
    fn settings_held(editor: &Editor, binary: &Path) -> Result<(), String> {
        use std::os::windows::fs::OpenOptionsExt as _;
        let root = std::env::temp_dir().join(format!("keyswitch-e2e-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        editor.empty();
        std::fs::create_dir_all(root.join("data")).map_err(|error| error.to_string())?;
        configure(&root, &[])?;
        let path = root.join("config/config.json");
        let before = std::fs::read(&path).map_err(|error| error.to_string())?;
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).map_err(|error| error.to_string())?;
        let mut child = start(binary, &root)?;
        let outcome = (|| -> Result<(), String> {
            // The line that says the engine is up is written only where the settings ask for it, and they are not read.
            editor.pump(LONG);
            editor.prepare(0)?;
            editor.scans(&PRIVET)?;
            editor.scans(&[SCAN_SPACE])?;
            editor.pump(HINT_NOT_SHOWN_MARGIN);
            editor.expect("ghbdtn ", 0, STANDARD).map_err(|error| format!("with the settings held: {error}"))?;
            drop(held);
            // Read again within the longest wait of the engine's worker.
            let mut attempt = 0;
            loop {
                attempt += 1;
                editor.pump(WINDOW_OPENS);
                editor.prepare(0)?;
                editor.scans(&PRIVET)?;
                editor.scans(&[SCAN_SPACE])?;
                match editor.expect("привет ", 1, STANDARD) {
                    Ok(()) => break,
                    Err(error) if attempt >= START_ATTEMPTS => return Err(format!("with the settings let go: {error}")),
                    Err(_) => {}
                }
            }
            let files: Vec<String> = std::fs::read_dir(root.join("config")).map_err(|error| error.to_string())?.filter_map(Result::ok).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
            if files != ["config.json"] || std::fs::read(&path).map_err(|error| error.to_string())? != before {
                return Err(format!("the settings are not as they were: {files:?}"));
            }
            println!("WINDOWS_SETTINGS_HELD_E2E_OK");
            Ok(())
        })();
        let _ = child.kill();
        let _ = child.wait();
        if outcome.is_err()
            && let Ok(log) = std::fs::read_to_string(root.join("data/keyswitch.log"))
        {
            println!("{}", log.lines().rev().take(30).collect::<Vec<&str>>().join("\n"));
        }
        let _ = std::fs::remove_dir_all(&root);
        outcome
    }

    /// A word in capitals in a Russian phrase, typed at a person's pace in a program that switches at the first letters: Shift is held to
    /// the end of the word, the first letters are put right under it, and the rest of them go on in capitals.
    fn capitals_under_shift(editor: &Editor, binary: &Path) -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("keyswitch-e2e-capitals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        editor.empty();
        std::fs::create_dir_all(root.join("data")).map_err(|error| error.to_string())?;
        configure(&root, &[])?;
        SettingsStore::new(Some(root.join("config/config.json"))).write(DETECTION_EARLY_SWITCH, true, true).map_err(|error| format!("{error:?}"))?;
        let mut child = start(binary, &root)?;
        let shift = |pressed: bool| NativeInput { virtual_key: VK_LSHIFT, scan_code: SCAN_LEFT_SHIFT, ..user(pressed) };
        let typed = || -> Result<(), String> {
            editor.prepare(1)?;
            editor.word(&POSTAV)?;
            editor.expect("поставь ", 1, LONG)?;
            editor.send(&[shift(true)])?;
            for code in [SCAN_S, SCAN_E, SCAN_L, SCAN_E] {
                editor.scans(&[code])?;
                editor.pump(TAPS_OF_A_DOUBLE_TAP_APART);
            }
            let held = editor.expect("поставь SELE", 0, STANDARD);
            editor.scans(&[SCAN_C])?;
            editor.pump(TAPS_OF_A_DOUBLE_TAP_APART);
            editor.scans(&[SCAN_T])?;
            editor.pump(TAPS_OF_A_DOUBLE_TAP_APART);
            editor.send(&[shift(false)])?;
            editor.scans(&[SCAN_SPACE])?;
            held?;
            // The word stands as meant already as the space comes, and the Russian layout is back a moment later.
            if editor.pump_until(LONG, |editor| (editor.text().as_str(), editor.group()) == ("поставь SELECT ", 1)) {
                Ok(())
            } else {
                Err(format!("after the space the field holds {:?} with the layout {}", editor.text(), editor.group()))
            }
        };
        let outcome = (|| -> Result<(), String> {
            if !editor.pump_until(ENGINE_READY, |_| engine_ready_line(&root).is_some()) {
                return Err("the program never brought its engine up".to_owned());
            }
            editor.pump(WINDOW_OPENS);
            // The first word after a start waits for the hook, as in `first_correction`.
            let mut attempt = 0;
            loop {
                attempt += 1;
                match typed() {
                    Ok(()) => return Ok(()),
                    Err(error) if attempt >= START_ATTEMPTS => return Err(error),
                    Err(_) => editor.pump(PHASE_SETTLE),
                }
            }
        })();
        let _ = child.kill();
        let _ = child.wait();
        if outcome.is_err()
            && let Ok(log) = std::fs::read_to_string(root.join("data/keyswitch.log"))
        {
            println!("{}", log.lines().rev().take(30).collect::<Vec<&str>>().join("\n"));
        }
        let _ = std::fs::remove_dir_all(&root);
        outcome.map_err(|error| format!("a word in capitals under its Shift: {error}"))
    }

    /// Caps Lock as the layout switch key, in a program started for it: a press switches the layout once however long it is
    /// held and turns no capitals on, Shift+Caps Lock turns them on and off, a double tap converts the word; paused, the
    /// program leaves the key its own meaning, and so does Windows once the program is gone.
    fn caps_lock_key(editor: &Editor, binary: &Path) -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("keyswitch-e2e-caps-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        editor.empty();
        std::fs::create_dir_all(root.join("data")).map_err(|error| error.to_string())?;
        configure(&root, &[
            ("detection.layout_switch_key", json!("Caps_Lock")),
            ("detection.double_tap_converts", json!(true)),
            ("detection.correct_on_pause", json!(false)),
        ])?;
        let mut child = start(binary, &root)?;
        let caps = |pressed: bool| NativeInput { virtual_key: VK_CAPITAL, scan_code: SCAN_CAPS_LOCK, ..user(pressed) };
        let shift = |pressed: bool| NativeInput { virtual_key: VK_LSHIFT, scan_code: SCAN_LEFT_SHIFT, ..user(pressed) };
        let capitals = |wanted: bool, when: &str| {
            if editor.pump_until(STANDARD, |editor| editor.api.caps_lock_enabled() == wanted) {
                Ok(())
            } else {
                Err(format!("{when}: capitals are {}", if wanted { "off" } else { "on" }))
            }
        };
        let layout = |wanted: i32, when: &str| {
            if !editor.pump_until(LONG, |editor| editor.group() == wanted) {
                return Err(format!("{when}: the layout is {}", editor.group()));
            }
            editor.pump(TAPS_APART);
            if editor.group() == wanted { Ok(()) } else { Err(format!("{when}: the layout went on to {}", editor.group())) }
        };
        let with_shift = [shift(true), caps(true), caps(false), shift(false)];
        let enabled = || SettingsStore::new(Some(root.join("config/config.json"))).read(ENABLED);
        let pause = |wanted: bool| {
            editor.virtual_key(VK_F9)?;
            if editor.pump_until(LONG, |_| enabled() == Some(wanted)) {
                Ok(())
            } else {
                Err(format!("F9 did not turn the automatic switching {}", if wanted { "on" } else { "off" }))
            }
        };
        let typed = || -> Result<(), String> {
            // What an attempt given up half-way left: the pause, and the capitals of a press the hook was not yet there for.
            if enabled() == Some(false) {
                pause(true)?;
            }
            if editor.api.caps_lock_enabled() {
                editor.send(&with_shift)?;
                capitals(false, "Shift+Caps Lock")?;
            }
            editor.prepare(0)?;
            editor.send(&[caps(true), caps(false)])?;
            layout(1, "a press")?;
            capitals(false, "a press")?;
            editor.send(&[caps(true), caps(true), caps(true), caps(false)])?;
            layout(0, "a press held down")?;
            editor.scans(&[SCAN_H])?;
            editor.expect("h", 0, LONG)?;
            editor.send(&with_shift)?;
            capitals(true, "Shift+Caps Lock")?;
            layout(0, "Shift+Caps Lock")?;
            editor.send(&[caps(true), caps(false)])?;
            layout(1, "a press with capitals on")?;
            editor.scans(&[SCAN_H])?;
            editor.expect("hР", 1, LONG)?;
            editor.send(&with_shift)?;
            capitals(false, "Shift+Caps Lock again")?;
            pause(false)?;
            for wanted in [true, false] {
                editor.send(&[caps(true), caps(false)])?;
                capitals(wanted, "a press while paused")?;
            }
            layout(1, "the presses while paused")?;
            pause(true)?;
            editor.send(&[caps(true), caps(false)])?;
            layout(0, "a press after the pause")?;
            capitals(false, "a press after the pause")?;
            editor.prepare(0)?;
            editor.scans(&HELLO)?;
            editor.expect("hello", 0, LONG)?;
            editor.send(&[caps(true), caps(false), caps(true), caps(false)])?;
            editor.expect("руддщ", 1, LONG)
        };
        let outcome = (|| -> Result<(), String> {
            if !editor.pump_until(ENGINE_READY, |_| engine_ready_line(&root).is_some()) {
                return Err("the program never brought its engine up".to_owned());
            }
            editor.pump(WINDOW_OPENS);
            // The first key after a start waits for the hook, as in `first_correction`.
            let mut attempt = 0;
            loop {
                attempt += 1;
                match typed() {
                    Ok(()) => return Ok(()),
                    Err(error) if attempt >= START_ATTEMPTS => return Err(error),
                    Err(error) => println!("Caps Lock, attempt {attempt}: {error}"),
                }
                editor.pump(PHASE_SETTLE);
            }
        })();
        let _ = child.kill();
        let _ = child.wait();
        let outcome = outcome.and_then(|()| {
            for wanted in [true, false] {
                editor.send(&[caps(true), caps(false)])?;
                capitals(wanted, "a press with the program gone")?;
            }
            layout(1, "the presses with the program gone")
        });
        if outcome.is_err()
            && let Ok(log) = std::fs::read_to_string(root.join("data/keyswitch.log"))
        {
            println!("{}", log.lines().rev().take(30).collect::<Vec<&str>>().join("\n"));
        }
        let _ = std::fs::remove_dir_all(&root);
        outcome.map_err(|error| format!("Caps Lock as the layout switch key: {error}"))
    }

    /// Pause in a program started for it: the word just typed is converted, and the line selected with no word typed is
    /// converted in its place. With `shared` the selection's layout has Pause too, and the selection is converted as that
    /// command converts it; without, Pause converts the selection UI Automation reports.
    fn shared_hotkey(editor: &Editor, binary: &Path, shared: bool) -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("keyswitch-e2e-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        editor.empty();
        std::fs::create_dir_all(root.join("data")).map_err(|error| error.to_string())?;
        configure(&root, &[])?;
        if shared {
            SettingsStore::new(Some(root.join("config/config.json"))).write(HOTKEYS_SELECTION_LAYOUT, "Pause".to_owned(), true).map_err(|error| format!("{error:?}"))?;
        }
        let mut child = start(binary, &root)?;
        let outcome = (|| -> Result<(), String> {
            if !editor.pump_until(ENGINE_READY, |_| engine_ready_line(&root).is_some()) {
                return Err("the program never brought its engine up".to_owned());
            }
            editor.pump(WINDOW_OPENS);
            // The first word after a start waits for the hook, as in `first_correction`.
            let mut attempt = 0;
            loop {
                attempt += 1;
                editor.prepare(0)?;
                editor.scans(&HELLO)?;
                editor.expect("hello", 0, LONG)?;
                editor.virtual_key(VK_PAUSE)?;
                match editor.expect("руддщ", 1, LONG) {
                    Ok(()) => break,
                    Err(error) if attempt >= START_ATTEMPTS => return Err(format!("the word: {error}")),
                    Err(_) => editor.pump(TAPS_APART),
                }
            }
            // Past the double press, which would take the word back. Home and Shift+End select the line and let the word go.
            editor.pump(TAPS_APART);
            let key = |pressed: bool, virtual_key: u32, extended: bool| NativeInput { virtual_key, extended, ..user(pressed) };
            editor.send(&[key(true, VK_HOME, true), key(false, VK_HOME, true), key(true, VK_SHIFT, false), key(true, VK_END, true), key(false, VK_END, true), key(false, VK_SHIFT, false)])?;
            editor.pump(PHASE_SETTLE);
            editor.virtual_key(VK_PAUSE)?;
            // The new text is in the field before the window takes the layout the command switched to.
            if editor.pump_until(LONG, |editor| editor.text() == "hello" && editor.group() == 0) {
                Ok(())
            } else {
                Err(format!("the selection: the field holds {:?} with the layout {}", editor.text(), editor.group()))
            }
        })();
        let _ = child.kill();
        let _ = child.wait();
        if outcome.is_err()
            && let Ok(log) = std::fs::read_to_string(root.join("data/keyswitch.log"))
        {
            println!("{}", log.lines().rev().take(30).collect::<Vec<&str>>().join("\n"));
        }
        let _ = std::fs::remove_dir_all(&root);
        outcome.map_err(|error| format!("{}: {error}", if shared { "one combination for both" } else { "Pause on a selection" }))
    }

    /// A program that cannot correct says why: with the keys of other programs left alone, as by default, the word this test
    /// types stays, and the first line of the tray menu names the reason and opens the page that tells what to do.
    fn says_why(editor: &Editor, binary: &Path) -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("keyswitch-e2e-why-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        editor.empty();
        std::fs::create_dir_all(root.join("data")).map_err(|error| error.to_string())?;
        configure(&root, &[])?;
        SettingsStore::new(Some(root.join("config/config.json"))).write(DETECTION_INJECTED_INPUT, false, true).map_err(|error| format!("{error:?}"))?;
        let mut child = start(binary, &root)?;
        let outcome = (|| -> Result<(), String> {
            if !editor.pump_until(ENGINE_READY, |_| engine_ready_line(&root).is_some()) {
                return Err("the program never brought its engine up".to_owned());
            }
            editor.pump(WINDOW_OPENS);
            editor.prepare(0)?;
            editor.word(&PRIVET)?;
            editor.expect("ghbdtn ", 0, LONG)?;
            let window = *windows_of(child.id(), SETTINGS_WINDOW_CLASS).first().ok_or("the program has no settings window")?;
            // SAFETY: takes the process id by value.
            unsafe { AllowSetForegroundWindow(child.id()) };
            let (menu, index, line) = tray_menu_line(editor, window, child.id(), TROUBLE_PREFIX)?;
            if index != 0 || !line.ends_with(&Trouble::TypedByProgram.short()) {
                return Err(format!("the line {index} of the tray menu says {line:?}"));
            }
            click_menu_line(menu, index)?;
            let advice = Trouble::TypedByProgram.advice();
            // SAFETY: a plain query.
            if editor.pump_until(LONG, |_| unsafe { IsWindowVisible(window) } != 0 && !children_saying(window, &advice).is_empty()) {
                Ok(())
            } else {
                Err("the settings window does not say why".to_owned())
            }
        })();
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&root);
        editor.activate();
        outcome.map_err(|error| format!("the reason why nothing is corrected: {error}"))
    }

    /// The window of the page Firefox shows (`FIREFOX_PAGE`), null while there is none.
    fn firefox_window() -> HWND {
        let class = wide("MozillaWindowClass");
        let mut window: HWND = std::ptr::null_mut();
        loop {
            // SAFETY: the class name is NUL-terminated and lives through the call; a null parent means top-level windows.
            window = unsafe { FindWindowExW(std::ptr::null_mut(), window, class.as_ptr(), std::ptr::null()) };
            let mut title = [0_u16; CHILD_TEXT_CHARACTERS];
            // SAFETY: the buffer has room for the characters asked for; a window that has gone gives no text.
            let written = if window.is_null() { 0 } else { unsafe { GetWindowTextW(window, title.as_mut_ptr(), CHILD_TEXT_CHARACTERS.low::<i32>()) } };
            if window.is_null() || String::from_utf16_lossy(&title[..written.max(0).to::<usize>()]).starts_with("KeySwitch lines") {
                return window;
            }
        }
    }

    /// The lines of a field of a web page in Firefox, read as the engine reads them. Firefox joins the paragraphs of a page
    /// in the text it gives, and the first word of a line passed for the end of the last word above. Nothing is typed; a
    /// computer without Firefox has nothing to read.
    fn lines_in_firefox(editor: &Editor) -> Result<(), String> {
        // A 32-bit test finds the 64-bit folder under the first name.
        let folders = ["ProgramW6432", "ProgramFiles"].into_iter().filter_map(std::env::var_os);
        let Some(firefox) = folders.map(|folder| Path::new(&folder).join("Mozilla Firefox").join("firefox.exe")).find(|file| file.is_file()) else {
            println!("no Firefox here: the lines of its fields are not read");
            return Ok(());
        };
        let root = std::env::temp_dir().join(format!("keyswitch-e2e-firefox-{}", std::process::id()));
        let profile = root.join("profile");
        std::fs::create_dir_all(&profile).map_err(|error| error.to_string())?;
        std::fs::write(profile.join("user.js"), FIREFOX_SETTINGS).map_err(|error| error.to_string())?;
        std::fs::write(root.join("page.html"), FIREFOX_PAGE).map_err(|error| error.to_string())?;
        let page = format!("file:///{}", root.join("page.html").display()).replace('\\', "/");
        let mut child = Command::new(firefox).args(["-no-remote", "-profile"]).arg(&profile).args(["-new-window", &page]).spawn().map_err(|error| error.to_string())?;
        let reader = WindowsFieldReader::new().map_err(|failure| failure.failure_name.to_owned())?;
        let mut last = "no window".to_owned();
        let read = editor.pump_until(FIREFOX_ANSWERS, |editor| {
            std::thread::sleep(Duration::from_millis(PHASE_START));
            let window = firefox_window().to::<isize>().to::<i64>();
            if window == 0 {
                return false;
            }
            editor.api.activate_window(window);
            match reader.read("firefox", window) {
                Ok(Some(field)) => {
                    last = format!("{:?} and {:?}", field.before, field.after);
                    (field.before.as_str(), field.after.as_str()) == FIREFOX_LINES
                }
                Ok(None) => false,
                Err(failure) => {
                    failure.failure_name.clone_into(&mut last);
                    false
                }
            }
        });
        // The window is of another process than the one started, which only launches it.
        let mut owner = 0_u32;
        // SAFETY: `owner` is a valid place for the id; a null window gives none.
        unsafe { GetWindowThreadProcessId(firefox_window(), &raw mut owner) };
        if owner != 0 {
            let _ = Command::new("taskkill").args(["/PID", &owner.to_string(), "/T", "/F"]).output();
        }
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&root);
        if !read {
            return Err(format!("the lines in Firefox: {last}"));
        }
        println!("WINDOWS_FIREFOX_LINES_E2E_OK");
        Ok(())
    }

    /// Every place a hint shows on Windows, and that the card never takes the front or a key.
    fn hints(editor: &Editor, binary: &Path) -> Result<(), String> {
        for (name, link) in [("ok", Click::Ok), ("never", Click::Never), ("text", Click::Text)] {
            with_program(editor, binary, name, true, None, &["--hidden"], |editor, root, process| caret_hint(editor, root, process, link))?;
            println!("WINDOWS_HINT_CARET_{}_E2E_OK", name.to_uppercase());
            editor.activate();
        }
        with_program(editor, binary, "off", false, None, &["--hidden"], hints_off)?;
        println!("WINDOWS_HINTS_OFF_E2E_OK");
        with_program(editor, binary, "remembered", false, None, &["--hidden"], remembered_word)?;
        println!("WINDOWS_REMEMBERED_WORD_E2E_OK");
        editor.activate();
        // The file says this is the first start of a new installation, as a run on a clean system would have written.
        let fresh = format!("{{\"last_run_version\": \"{VERSION}\", \"fresh_install\": true}}");
        with_program(editor, binary, "tray", true, Some(fresh), &["--hidden"], tray_hint)?;
        // The file of a version with no hints: the layout switch key is news.
        let updated = "{\"last_run_version\": \"0.66.0\"}".to_owned();
        with_program(editor, binary, "settings", true, Some(updated), &[], settings_hints)?;
        println!("WINDOWS_HINT_SETTINGS_E2E_OK");
        Ok(())
    }

    fn run(binary: &Path) -> Result<(), String> {
        // The links of the hint card are clicked by screen coordinates, and those mean pixels only in a program aware of
        // the scale of the monitor.
        // SAFETY: a process-wide switch, set before any window of this process exists.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let api = Arc::new(NativeWindowsAPI::new());
        hook(&api)?;
        println!("WINDOWS_HOOK_E2E_OK");
        let root: PathBuf = std::env::temp_dir().join(format!("keyswitch-e2e-{}", std::process::id()));
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        configure(&root, &[])?;
        let editor = Editor::new(api)?;
        editor.pump(PHASE_SETTLE);
        editor.probe()?;
        clipboard_calls(&editor)?;
        lines_in_firefox(&editor)?;
        let mut child = start(binary, &root)?;
        let outcome = (|| -> Result<(), String> {
            corrections(&editor, &root)?;
            learning(&editor, &root)?;
            editor.prepare(0)?;
            editor.word(&HELLO)?;
            editor.expect("руддщ ", 1, LONG)?;
            let wanted = pairs(&[("руддщ", "hello"), ("вщслук", "docker"), ("hello", "руддщ")]);
            if !editor.pump_until(STANDARD, |_| tail(history_of(&root), 3) == wanted) {
                return Err(format!("unexpected learned history: {:?}", tail(history_of(&root), 3)));
            }
            println!("WINDOWS_LEARNING_PROMPT_E2E_OK");
            pointer_moved_in_a_word(&editor)?;
            correct_in_a_long_text(&editor)?;
            tray_switches(&editor, child.id())?;
            let _ = child.kill();
            let _ = child.wait();
            configure(
                &root,
                &[
                    ("detection.correct_on_pause", json!(false)),
                    ("detection.correct_on_enter", json!(true)),
                    ("detection.layout_switch_key", json!("Shift_L")),
                    ("detection.double_tap_converts", json!(true)),
                    ("detection.both_shifts_toggle", json!(true)),
                ],
            )?;
            let stored = SettingsStore::new(Some(root.join("config/config.json")));
            stored.write(DETECTION_CONVERT_LAST_KEY, "Control_R".to_owned(), true).map_err(|error| format!("{error:?}"))?;
            stored.write(DETECTION_ENGLISH_KEY, "Control_L".to_owned(), true).map_err(|error| format!("{error:?}"))?;
            let engine_before = engine_ready_line(&root);
            let restarted = Instant::now();
            child = start(binary, &root)?;
            // Here an Enter that comes too early is delivered at once and spends an attempt, so the models are waited for.
            if !editor.pump_until(ENGINE_READY, |_| engine_ready_line(&root).is_some_and(|line| Some(line) != engine_before)) {
                return Err("the restarted program never brought its engine up".to_owned());
            }
            println!("the restarted engine was up after {} ms", restarted.elapsed().as_millis());
            editor.pump(WINDOW_OPENS);
            // The first word after a start waits for the hook, as above.
            let mut attempt = 0;
            loop {
                attempt += 1;
                match correct_before_enter(&editor) {
                    Ok(()) => break,
                    Err(error) if attempt >= START_ATTEMPTS => return Err(error),
                    Err(_) => {
                        editor.activate();
                        editor.send(&[NativeInput { virtual_key: VK_BACK, ..user(true) }, NativeInput { virtual_key: VK_BACK, ..user(false) }])?;
                        editor.pump(PHASE_SETTLE);
                    }
                }
            }
            layout_key(&editor)?;
            convert_key(&editor)?;
            english_key(&editor)?;
            shift_keys(&editor, &root)?;
            function_key(&editor, &root)
        })();
        let _ = child.kill();
        let _ = child.wait();
        let outcome = outcome.and_then(|()| capitals_under_shift(&editor, binary)).inspect(|()| println!("WINDOWS_CAPITALS_UNDER_SHIFT_E2E_OK")).and_then(|()| caps_lock_key(&editor, binary)).inspect(|()| println!("WINDOWS_CAPS_LOCK_KEY_E2E_OK")).and_then(|()| shared_hotkey(&editor, binary, true)).inspect(|()| println!("WINDOWS_SHARED_HOTKEY_E2E_OK")).and_then(|()| shared_hotkey(&editor, binary, false)).inspect(|()| println!("WINDOWS_PAUSE_SELECTION_E2E_OK")).and_then(|()| says_why(&editor, binary)).inspect(|()| println!("WINDOWS_SAYS_WHY_E2E_OK")).and_then(|()| clipboard_borrowed(&editor, binary)).and_then(|()| settings_held(&editor, binary)).and_then(|()| hints(&editor, binary)).and_then(|()| settings_window(&editor, binary));
        if outcome.is_err() {
            println!("field={:?} group={}", editor.text(), editor.group());
            if let Ok(log) = std::fs::read_to_string(root.join("data/keyswitch.log")) {
                println!("{}", log.lines().rev().take(30).collect::<Vec<&str>>().join("\n"));
            }
        }
        drop(editor);
        let _ = std::fs::remove_dir_all(&root);
        outcome
    }

    pub(crate) fn main() {
        let Some(binary) = std::env::var_os("KS_E2E_BINARY") else {
            println!("KS_E2E_BINARY is not set: no installed program to drive, skipped");
            return;
        };
        match run(Path::new(&binary)) {
            Ok(()) => println!("WINDOWS_E2E_OK"),
            Err(error) => {
                println!("WINDOWS_E2E_FAILED: {error}");
                std::process::exit(1);
            }
        }
    }
}
