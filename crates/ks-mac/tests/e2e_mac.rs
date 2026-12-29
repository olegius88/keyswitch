//! The real thing on a Mac: the program, `TextEdit` in front, keys posted at the HID level, the document read back through
//! the accessibility tree. Started from a Terminal that holds the Accessibility permission, by `packaging/e2e-mac.command`,
//! with `KS_E2E_BINARY` naming the program; otherwise, and on other systems, it says so and passes.

#![cfg_attr(target_os = "macos", expect(unsafe_code, reason = "calls into the macOS system libraries"))]
#![cfg_attr(target_os = "macos", expect(clippy::disallowed_macros, clippy::disallowed_methods, reason = "temporary: these tests still build and read their JSON as untyped trees; step 7 of the strict-json plan types them and removes this"))]
#[cfg(not(target_os = "macos"))]
fn main() {
    println!("the Mac end-to-end test runs on macOS only, skipped");
}

#[cfg(target_os = "macos")]
fn main() {
    scenario::main();
}

#[cfg(target_os = "macos")]
mod scenario {
    use ks_cast::To as _;
    use std::cell::Cell;
    use std::ffi::{CString, c_char, c_long, c_ulong, c_void};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use ks_backend::InputBackend;
    use ks_config::config::SettingsStore;
    use ks_config::constants::{
        DETECTION_CONVERT_LAST_KEY, DETECTION_EARLY_SWITCH, DETECTION_ENGLISH_KEY, ENABLED, GENERAL_HINTS, HOTKEYS_CONVERT_LAST, HOTKEYS_SELECTION_LAYOUT, HOTKEYS_TOGGLE, SNIPPETS_FILE_NAME,
    };
    use ks_config::snippets::SnippetStore;
    use ks_mac::constants::{CF_STRING_ENCODING_UTF8, HINT_MARKER_INSET_POINTS, HINT_PANEL_GAP_POINTS};
    use ks_mac::hint_place::{CaretAnchor, Frame, caret_anchor};
    use ks_mac::macos_app::VERSION;
    use ks_mac::macos_backend::MacBackend;
    use ks_mac::macos_context::{AccessibilityAPI, SelectionAccessibilityAPI};
    use ks_mac::macos_native::{NativeAccessibility, NativeMacAPI, pointer_location};
    use ks_mac::macos_objc::{Id, frontmost_application, string};
    use ks_mac::settings_window::{PAGE_LIST_WIDTH, PAGES, Size};
    use objc2::{class, msg_send};
    use ks_ui::constants::HINT_CARD_WIDTH_PIXELS;
    use ks_config::learning::LearningStore;
    use ks_ui::hints::{HINT_NEVER_LABEL, HINT_OK_LABEL, HINT_UNDO_REMEMBERED_LABEL, HintState};
    use ks_ui::windows_ui_model::HINTS_SETTING_TITLE;
    use serde_json::json;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: *const c_void;
        fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: bool) -> i32;
        fn CFRelease(object: *const c_void);
        fn CFArrayGetCount(array: *const c_void) -> c_long;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: c_long) -> *const c_void;
        fn CFDictionaryGetValue(dictionary: *const c_void, key: *const c_void) -> *const c_void;
        fn CFNumberGetValue(number: *const c_void, kind: c_long, value: *mut c_void) -> bool;
        fn CFStringCreateWithCString(allocator: *const c_void, text: *const c_char, encoding: u32) -> *const c_void;
        fn CFGetTypeID(object: *const c_void) -> c_ulong;
        fn CFArrayGetTypeID() -> c_ulong;
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGRect {
        origin: CGPoint,
        width: f64,
        height: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        static kCGWindowOwnerPID: *const c_void;
        static kCGWindowLayer: *const c_void;
        static kCGWindowBounds: *const c_void;
        fn CGEventSourceCreate(state: i32) -> *const c_void;
        fn CGEventSourceFlagsState(state: i32) -> u64;
        fn CGEventCreateKeyboardEvent(source: *const c_void, keycode: u16, down: bool) -> *const c_void;
        fn CGEventCreateMouseEvent(source: *const c_void, kind: u32, position: CGPoint, button: u32) -> *const c_void;
        fn CGEventPost(tap: u32, event: *const c_void);
        fn CGEventSetType(event: *const c_void, kind: u32);
        fn CGEventSetFlags(event: *const c_void, flags: u64);
        fn CGWindowListCopyWindowInfo(option: u32, window: u32) -> *const c_void;
        fn CGRectMakeWithDictionaryRepresentation(dictionary: *const c_void, rectangle: *mut CGRect) -> bool;
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXUIElementCreateApplication(process: i32) -> *const c_void;
        fn AXUIElementCopyAttributeValue(element: *const c_void, name: *const c_void, value: *mut *const c_void) -> i32;
        fn AXUIElementPerformAction(element: *const c_void, action: *const c_void) -> i32;
        fn AXValueGetValue(value: *const c_void, kind: u32, output: *mut c_void) -> bool;
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const c_char) -> *const c_void;
        fn IOServiceGetMatchingService(port: u32, matching: *const c_void) -> u32;
        fn IOServiceOpen(service: u32, task: u32, kind: u32, connect: *mut u32) -> i32;
        fn IOHIDSetModifierLockState(connect: u32, selector: i32, state: bool) -> i32;
        fn IOServiceClose(connect: u32) -> i32;
        static mach_task_self_: u32;
    }

    const HID_TAP: u32 = 0;
    const HID_SYSTEM_STATE: i32 = 1;
    const CAPS_LOCK_SELECTOR: i32 = 1;
    const IOHID_PARAM_CONNECT: u32 = 1;
    const SHIFT: u16 = 0x38;
    const RIGHT_SHIFT: u16 = 0x3C;
    /// `kVK_RightControl`: the conversion key of this test (`convert_key`).
    const RIGHT_CONTROL: u16 = 0x3E;
    const CONTROL: u16 = 0x3B;
    const OPTION: u16 = 0x3A;
    const COMMAND: u16 = 0x37;
    const BACKSPACE: u16 = 0x33;
    /// `kVK_Function`, the Fn key.
    const FUNCTION: u16 = 0x3F;
    /// `kCGEventFlagsChanged`.
    const FLAGS_CHANGED: u32 = 12;
    const NO_FLAGS: u64 = 0;
    /// `kCGEventSourceStateCombinedSessionState`, and the flags of Shift, Control, Option, Command and Fn.
    const COMBINED_SESSION_STATE: i32 = 0;
    const HELD_FLAGS: u64 = 0x0002_0000 | 0x0004_0000 | 0x0008_0000 | 0x0010_0000 | 0x0080_0000;
    /// The flag of each modifier key of a combination.
    const MODIFIER_FLAGS: [(u16, u64); 4] = [(SHIFT, 0x0002_0000), (CONTROL, 0x0004_0000), (OPTION, 0x0008_0000), (COMMAND, 0x0010_0000)];
    /// `kVK_F13`: the pause hotkey of this test.
    const F13: u16 = 0x69;
    const KEY_PAUSE: Duration = Duration::from_millis(50);
    const AFTER_KEY: Duration = Duration::from_millis(60);
    const SETTLED: Duration = Duration::from_millis(2500);
    const CHANGE_DEADLINE: Duration = Duration::from_secs(4);
    const PROGRAM_STARTS: Duration = Duration::from_secs(15);
    const DOCUMENT_OPENS: Duration = Duration::from_secs(5);
    const FRONT_ATTEMPTS: u32 = 3;
    const RUSSIAN_KEYS: [(char, char); 27] = [
        ('й', 'q'), ('ц', 'w'), ('у', 'e'), ('к', 'r'), ('е', 't'), ('н', 'y'), ('г', 'u'), ('ш', 'i'), ('щ', 'o'), ('з', 'p'), ('ф', 'a'), ('ы', 's'), ('в', 'd'),
        ('а', 'f'), ('п', 'g'), ('р', 'h'), ('о', 'j'), ('л', 'k'), ('д', 'l'), ('я', 'z'), ('ч', 'x'), ('с', 'c'), ('м', 'v'), ('и', 'b'), ('т', 'n'), ('ь', 'm'), ('э', '\''),
    ];
    const SENTINEL: &str = "KSProbe-pasteboard-sentinel";
    const EDITOR: &str = "TextEdit";
    /// `kVK_RightArrow`.
    const RIGHT_ARROW: u16 = 0x7C;
    /// A page is loaded and its field has the caret.
    const PAGE_OPENS: Duration = Duration::from_secs(8);
    const RETURN: u16 = 0x24;
    /// `kCGEventMouseMoved`, and how long the mouse is let stand before the text comes to it (`POINTER_STILL_SECONDS`).
    const MOUSE_MOVED: u32 = 5;
    const POINTER_STANDS: Duration = Duration::from_millis(600);
    /// `kCGEventLeftMouseDown`, `kCGEventLeftMouseUp`, `kCGMouseButtonLeft`.
    const MOUSE_DOWN: u32 = 1;
    const MOUSE_UP: u32 = 2;
    const LEFT_BUTTON: u32 = 0;
    /// `kCGWindowListOptionOnScreenOnly`, and the layer `NSFloatingWindowLevel` and the menu bar items are drawn on.
    const ON_SCREEN_ONLY: u32 = 1;
    const FLOATING_LAYER: i32 = 3;
    const STATUS_ITEM_LAYER: i32 = 25;
    /// `kCFNumberSInt32Type`, `kAXValueCGPointType`, `kAXValueCGSizeType`.
    const NUMBER_SINT32: c_long = 3;
    const AX_POINT: u32 = 1;
    const AX_SIZE: u32 = 2;
    const AX_SEARCH_DEPTH: usize = 12;
    /// A hint at the caret is due a second after the typing stops, and the tick that draws it comes a quarter of a second later.
    const CARET_HINT_APPEARS: Duration = Duration::from_secs(4);
    /// The first-start hint waits five seconds after the engine runs, and the models load first.
    const TRAY_HINT_APPEARS: Duration = Duration::from_secs(40);
    const WINDOW_APPEARS: Duration = Duration::from_secs(20);
    const CARD_APPEARS: Duration = Duration::from_secs(3);
    const HINT_GOES: Duration = Duration::from_secs(2);

    fn keycode(name: char) -> Option<u16> {
        Some(match name {
            'a' => 0x00,
            's' => 0x01,
            'd' => 0x02,
            'f' => 0x03,
            'h' => 0x04,
            'g' => 0x05,
            'z' => 0x06,
            'x' => 0x07,
            'c' => 0x08,
            'v' => 0x09,
            'b' => 0x0B,
            'q' => 0x0C,
            'w' => 0x0D,
            'e' => 0x0E,
            'r' => 0x0F,
            'y' => 0x10,
            't' => 0x11,
            'o' => 0x1F,
            'u' => 0x20,
            'i' => 0x22,
            'p' => 0x23,
            'l' => 0x25,
            'j' => 0x26,
            'k' => 0x28,
            'n' => 0x2D,
            'm' => 0x2E,
            // `kVK_ANSI_Semicolon`: the first key of the abbreviations of `abbreviations`.
            ';' => 0x29,
            // `kVK_ANSI_Quote`: the key of э.
            '\'' => 0x27,
            ' ' => 0x31,
            _ => return None,
        })
    }

    /// Lets `HIToolbox` hear about layout changes: without a run loop this process keeps a stale one.
    fn pump(seconds: f64) {
        // SAFETY: the mode is the framework's constant.
        unsafe {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, false);
        }
    }

    fn real_caps_lock(on: bool) -> Result<(), String> {
        let name = CString::new("IOHIDSystem").expect("a name");
        // SAFETY: the name is NUL-terminated; the matching dictionary is consumed by the lookup; the connection is closed.
        unsafe {
            let service = IOServiceGetMatchingService(0, IOServiceMatching(name.as_ptr()));
            let mut connect = 0_u32;
            let status = IOServiceOpen(service, mach_task_self_, IOHID_PARAM_CONNECT, &raw mut connect);
            if status != 0 {
                return Err(format!("IOServiceOpen: {status}"));
            }
            let status = IOHIDSetModifierLockState(connect, CAPS_LOCK_SELECTOR, on);
            IOServiceClose(connect);
            if status == 0 { Ok(()) } else { Err(format!("IOHIDSetModifierLockState: {status}")) }
        }
    }

    struct Driver {
        source: *const c_void,
        ax: NativeAccessibility,
        backend: Arc<MacBackend>,
        document: String,
        failures: std::cell::RefCell<Vec<String>>,
        /// The program the keys go to: `TextEdit`, and the browser while `selection_in_a_browser` runs.
        front: std::cell::RefCell<String>,
        /// The process of the program under test, and its data folder.
        program: Cell<i32>,
        data: std::cell::RefCell<PathBuf>,
    }

    impl Driver {
        /// Stops the run unless the program under the keys is in front: no key may reach another one.
        fn guard(&self) -> Result<(), String> {
            let front = self.front.borrow().clone();
            for _ in 0..FRONT_ATTEMPTS {
                if frontmost_application().1 == front {
                    return Ok(());
                }
                if front == EDITOR {
                    let _ = Command::new("open").args(["-a", EDITOR, &self.document]).status();
                }
                // The system tells this process of a change of the program in front through its run loop.
                pump(2.0);
            }
            Err(format!("{front} is not in front: {:?}", frontmost_application()))
        }

        fn key(&self, code: u16, down: bool) -> Result<(), String> {
            if down {
                self.guard()?;
            }
            // SAFETY: the source lives as long as the driver; the event is released after it is posted.
            unsafe {
                let event = CGEventCreateKeyboardEvent(self.source, code, down);
                CGEventPost(HID_TAP, event);
                CFRelease(event);
            }
            std::thread::sleep(KEY_PAUSE);
            Ok(())
        }

        /// Every modifier up, and the modifier flags the system holds cleared. A posted F-key sets the Fn flag
        /// (`kCGEventFlagMaskSecondaryFn`) and its release leaves it set: after `function_key` every key of the next run
        /// went with Fn, and Fn brought the Emoji palette and Dictation over the editor, which then took no keys.
        fn release_modifiers(&self) -> Result<(), String> {
            for code in [SHIFT, CONTROL, OPTION, COMMAND] {
                self.key(code, false)?;
            }
            // SAFETY: the source lives as long as the driver; the event is released after it is posted.
            unsafe {
                let event = CGEventCreateKeyboardEvent(self.source, FUNCTION, false);
                CGEventSetType(event, FLAGS_CHANGED);
                CGEventSetFlags(event, NO_FLAGS);
                CGEventPost(HID_TAP, event);
                CFRelease(event);
            }
            std::thread::sleep(KEY_PAUSE);
            Ok(())
        }

        /// A key under others. An event takes the flags the system holds as it is made, and a loaded machine takes a posted key later
        /// than `KEY_PAUSE`: the Command+A of a browser just opened typed an `a` into its field. So each modifier is waited for.
        fn chord(&self, name: char, modifiers: &[u16]) -> Result<(), String> {
            let code = keycode(name).ok_or_else(|| format!("no key for {name:?}"))?;
            for modifier in modifiers {
                self.key(*modifier, true)?;
                let flag = MODIFIER_FLAGS.iter().find(|(key, _)| key == modifier).map_or(NO_FLAGS, |(_, flag)| *flag);
                // SAFETY: takes the state by value.
                let taken = || unsafe { CGEventSourceFlagsState(HID_SYSTEM_STATE) } & flag == flag;
                wait_for(CHANGE_DEADLINE, || taken().then_some(())).ok_or_else(|| format!("the system did not take the modifier {modifier:#x}"))?;
            }
            self.key(code, true)?;
            self.key(code, false)?;
            for modifier in modifiers.iter().rev() {
                self.key(*modifier, false)?;
            }
            std::thread::sleep(AFTER_KEY);
            Ok(())
        }

        /// Keys, in physical terms; `russian` reads the text by the Russian layout's keys.
        fn type_keys(&self, text: &str, russian: bool) -> Result<(), String> {
            for character in text.chars() {
                let lower = character.to_lowercase().next().unwrap_or(character);
                let name = if russian { RUSSIAN_KEYS.iter().find(|(letter, _)| *letter == lower).map_or(lower, |(_, key)| *key) } else { lower };
                if character == lower {
                    let code = keycode(name).ok_or_else(|| format!("no key for {name:?}"))?;
                    self.key(code, true)?;
                    self.key(code, false)?;
                } else {
                    self.chord(name, &[SHIFT])?;
                }
                std::thread::sleep(AFTER_KEY);
            }
            Ok(())
        }

        fn attribute(&self, name: &str) -> Option<String> {
            let element = self.ax.focused_element();
            let value = self.ax.string_attribute(element, name);
            self.ax.release(element);
            value
        }

        fn value(&self) -> String {
            self.attribute("AXValue").unwrap_or_default()
        }

        fn put_text(&self, text: &str) -> Result<(), String> {
            self.chord('a', &[COMMAND])?;
            let element = self.ax.focused_element();
            if !self.value().is_empty() || !text.is_empty() {
                self.ax.set_string_attribute(element, "AXSelectedText", text);
            }
            self.ax.release(element);
            std::thread::sleep(Duration::from_millis(300));
            Ok(())
        }

        fn select(&self, group: i32) -> Result<(), String> {
            pump(0.3);
            if self.backend.current_group().map_err(|error| format!("{error:?}"))? != group {
                self.backend.switch_group(group).map_err(|error| format!("{error:?}"))?;
                pump(1.0);
            }
            Ok(())
        }

        fn group(&self) -> i32 {
            pump(0.3);
            self.backend.current_group().unwrap_or(-1)
        }

        fn wait_change(&self, before: &str) -> String {
            let deadline = Instant::now() + CHANGE_DEADLINE;
            while self.value() == before && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(100));
            }
            std::thread::sleep(Duration::from_millis(400));
            self.value()
        }

        fn check(&self, name: &str, holds: bool, detail: &str) {
            println!("{} {name}: {detail}", if holds { "OK  " } else { "FAIL" });
            if !holds {
                self.failures.borrow_mut().push(name.to_owned());
            }
        }
    }

    fn wait_for<T>(deadline: Duration, ask: impl Fn() -> Option<T>) -> Option<T> {
        let end = Instant::now() + deadline;
        loop {
            let answer = ask();
            if answer.is_some() || Instant::now() >= end {
                return answer;
            }
            pump(0.1);
        }
    }

    /// A window as the window server lists it: the corner is the top left one, in the coordinates of Quartz.
    #[derive(Clone, Copy, Debug)]
    struct Window {
        owner: i32,
        layer: i32,
        frame: Frame,
    }

    fn windows_of(process: i32) -> Vec<Window> {
        windows_on_screen().into_iter().filter(|window| window.owner == process).collect()
    }

    fn windows_on_screen() -> Vec<Window> {
        let mut found = Vec::new();
        // SAFETY: the list is released below and its entries read only before that; the numbers and the rectangle are
        // written by the calls.
        unsafe {
            let list = CGWindowListCopyWindowInfo(ON_SCREEN_ONLY, 0);
            if list.is_null() {
                return found;
            }
            for index in 0..CFArrayGetCount(list) {
                let entry = CFArrayGetValueAtIndex(list, index);
                let (mut owner, mut layer) = (0_i32, 0_i32);
                CFNumberGetValue(CFDictionaryGetValue(entry, kCGWindowOwnerPID), NUMBER_SINT32, (&raw mut owner).cast());
                CFNumberGetValue(CFDictionaryGetValue(entry, kCGWindowLayer), NUMBER_SINT32, (&raw mut layer).cast());
                let mut bounds = CGRect::default();
                if CGRectMakeWithDictionaryRepresentation(CFDictionaryGetValue(entry, kCGWindowBounds), &raw mut bounds) {
                    found.push(Window { owner, layer, frame: Frame { x: bounds.origin.x, y: bounds.origin.y, width: bounds.width, height: bounds.height } });
                }
            }
            CFRelease(list);
        }
        found
    }

    /// The hint panel on screen: the program's floating window of the card's width.
    fn hint_window(process: i32) -> Option<Frame> {
        windows_of(process).into_iter().find(|window| window.layer == FLOATING_LAYER && (window.frame.width - f64::from(HINT_CARD_WIDTH_PIXELS)).abs() < 2.0).map(|window| window.frame)
    }

    /// The window of the program's menu bar item: its own, or, since macOS 26 gives the windows of all items to the Control
    /// Center, the one around the button the program's accessibility tree names. With two displays the item has a window in the
    /// menu bar of each, and the one nearest to `panel` is of the display the hint stands on.
    fn status_item_window(process: i32, panel: Frame) -> Option<Frame> {
        let mut items: Vec<Window> = windows_on_screen().into_iter().filter(|window| window.layer == STATUS_ITEM_LAYER).collect();
        let away = |frame: &Frame| (frame.x + frame.width / 2.0 - panel.x - panel.width / 2.0).abs();
        let own = items.iter().filter(|window| window.owner == process).map(|window| window.frame);
        if let Some(own) = own.min_by(|one, other| away(one).total_cmp(&away(other))) {
            return Some(own);
        }
        // SAFETY: creates a reference kept for the short life of this test.
        let application = unsafe { AXUIElementCreateApplication(process) }.to::<usize>();
        let bar = ax_attribute(application, "AXExtrasMenuBar");
        if bar.is_null() {
            return None;
        }
        let button = ax_elements(bar.to::<usize>(), "AXChildren").into_iter().find_map(ax_frame)?;
        let center = button.x + button.width / 2.0;
        println!("the button of the item is {button:?}, the windows of items are {items:?}");
        items.retain(|window| window.frame.x <= center && center <= window.frame.right());
        items.into_iter().map(|window| window.frame).min_by(|one, other| one.width.total_cmp(&other.width))
    }

    /// Over the caret's character, right above its line or, with no room left there, right under it.
    fn stands_at_the_caret(panel: Frame, caret: Frame) -> bool {
        let reach = HINT_PANEL_GAP_POINTS + 2.0;
        let (above, under) = (panel.top() <= caret.y && caret.y - panel.top() <= reach, panel.y >= caret.top() && panel.y - caret.top() <= reach);
        (above || under) && panel.x <= caret.x && caret.x <= panel.right()
    }

    /// Under the item and over it in the width of the panel, at the gap: not in the middle of the screen.
    fn stands_under_the_item(panel: Frame, item: Frame) -> bool {
        let center = item.x + item.width / 2.0;
        panel.y >= item.top() && panel.y <= item.top() + HINT_PANEL_GAP_POINTS + 2.0 && panel.x <= center && center <= panel.right()
    }

    fn cf_string(text: &str) -> *const c_void {
        let text = CString::new(text).expect("a name without NUL");
        // SAFETY: the text outlives the call, which copies it; the result is kept for the short life of this test.
        unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), CF_STRING_ENCODING_UTF8) }
    }

    /// The accessibility tree of the program under test, read the way an assistive program reads it. Elements are usize as in
    /// `AccessibilityAPI`, and kept for the short life of this test.
    fn ax_attribute(element: usize, name: &str) -> *const c_void {
        let mut value: *const c_void = std::ptr::null();
        // SAFETY: the element is valid and the name lives through the call; the value is written by the call.
        unsafe { AXUIElementCopyAttributeValue(element.pointer::<c_void>(), cf_string(name), &raw mut value) };
        value
    }

    fn ax_elements(element: usize, name: &str) -> Vec<usize> {
        let value = ax_attribute(element, name);
        if value.is_null() {
            return Vec::new();
        }
        // SAFETY: the value is an array of elements, which is kept alive for the rest of the test.
        unsafe {
            if CFGetTypeID(value) != CFArrayGetTypeID() {
                return Vec::new();
            }
            (0..CFArrayGetCount(value)).map(|index| CFArrayGetValueAtIndex(value, index).to::<usize>()).collect()
        }
    }

    fn ax_frame(element: usize) -> Option<Frame> {
        let (position, size) = (ax_attribute(element, "AXPosition"), ax_attribute(element, "AXSize"));
        if position.is_null() || size.is_null() {
            return None;
        }
        let (mut origin, mut extent) = (CGPoint::default(), CGPoint::default());
        // SAFETY: the values wrap a point and a size, written by the calls.
        unsafe {
            AXValueGetValue(position, AX_POINT, (&raw mut origin).cast());
            AXValueGetValue(size, AX_SIZE, (&raw mut extent).cast());
        }
        Some(Frame { x: origin.x, y: origin.y, width: extent.x, height: extent.y })
    }

    fn ax_press(element: usize) -> bool {
        // SAFETY: the element is valid and the name lives through the call.
        unsafe { AXUIElementPerformAction(element.pointer::<c_void>(), cf_string("AXPress")) == 0 }
    }

    fn ax_windows(process: i32) -> Vec<usize> {
        // SAFETY: creates a reference kept for the short life of this test.
        let application = unsafe { AXUIElementCreateApplication(process) }.to::<usize>();
        ax_elements(application, "AXWindows")
    }

    /// What has the keyboard in the program.
    fn ax_focus(process: i32) -> Option<usize> {
        // SAFETY: creates a reference kept for the short life of this test.
        let application = unsafe { AXUIElementCreateApplication(process) }.to::<usize>();
        let element = ax_attribute(application, "AXFocusedUIElement");
        (!element.is_null()).then(|| element.to::<usize>())
    }

    impl Driver {
        fn string(&self, element: usize, name: &str) -> String {
            self.ax.string_attribute(element, name).unwrap_or_default()
        }

        /// The first element under `element`, depth first, of this role and whose title and value hold `text`.
        fn ax_find(&self, element: usize, role: &str, text: &str, depth: usize) -> Option<usize> {
            let (found_role, title, value) = (self.string(element, "AXRole"), self.string(element, "AXTitle"), self.string(element, "AXValue"));
            if found_role == role && (title.contains(text) || value.contains(text)) {
                return Some(element);
            }
            if depth == 0 {
                return None;
            }
            ax_elements(element, "AXChildren").into_iter().find_map(|child| self.ax_find(child, role, text, depth - 1))
        }

        /// The element of the program's windows of this role and text.
        fn on_screen(&self, role: &str, text: &str) -> Option<usize> {
            ax_windows(self.program.get()).into_iter().find_map(|window| self.ax_find(window, role, text, AX_SEARCH_DEPTH))
        }

        /// The first button under `element` with no title: the one laid over a text.
        fn ax_untitled_button(&self, element: usize, depth: usize) -> Option<usize> {
            if self.string(element, "AXRole") == "AXButton" && self.string(element, "AXTitle").is_empty() && !self.has_close_action(element) {
                return Some(element);
            }
            if depth == 0 {
                return None;
            }
            ax_elements(element, "AXChildren").into_iter().find_map(|child| self.ax_untitled_button(child, depth - 1))
        }

        /// The standard buttons of a window have no title either: those carry a subrole.
        fn has_close_action(&self, element: usize) -> bool {
            !self.string(element, "AXSubrole").is_empty()
        }

        /// Whether some group under `element` surrounds `frame` closely: the marker of a setting. The page is a group around it too.
        fn ax_group_around(&self, element: usize, frame: Frame, depth: usize) -> bool {
            if self.string(element, "AXRole") == "AXGroup"
                && ax_frame(element).is_some_and(|group| group.x < frame.x && group.right() > frame.right() && group.y < frame.y && group.top() > frame.top() && group.height < frame.height + 4.0 * HINT_MARKER_INSET_POINTS)
            {
                return true;
            }
            depth > 0 && ax_elements(element, "AXChildren").into_iter().any(|child| self.ax_group_around(child, frame, depth - 1))
        }

        /// A real click, through the window server, on the middle of an element.
        fn click(&self, frame: Frame) {
            let point = CGPoint { x: frame.x + frame.width / 2.0, y: frame.y + frame.height / 2.0 };
            for kind in [MOUSE_DOWN, MOUSE_UP] {
                // SAFETY: the source lives as long as the driver; the event is released after it is posted.
                unsafe {
                    let event = CGEventCreateMouseEvent(self.source, kind, point, LEFT_BUTTON);
                    CGEventPost(HID_TAP, event);
                    CFRelease(event);
                }
                std::thread::sleep(KEY_PAUSE);
            }
        }

        /// Opens a page by a click on its name in the list at the left of the settings window; what the page is to show is `shown`. A click into a
        /// program that is not in front yet only brings it there.
        fn open_page<T>(&self, title: &str, shown: impl Fn() -> Option<T>) -> Option<T> {
            let name = self.on_screen("AXStaticText", title).and_then(ax_frame);
            self.check("the page in the list", name.is_some(), title);
            let name = name?;
            (0..3).find_map(|_| {
                self.click(name);
                wait_for(CARD_APPEARS, &shown)
            })
        }

        /// The mouse moved by the hand.
        fn move_mouse(&self, point: CGPoint) {
            // SAFETY: the source lives as long as the driver; the event is released after it is posted.
            unsafe {
                let event = CGEventCreateMouseEvent(self.source, MOUSE_MOVED, point, LEFT_BUTTON);
                CGEventPost(HID_TAP, event);
                CFRelease(event);
            }
            std::thread::sleep(KEY_PAUSE);
        }

        fn front(&self) -> String {
            frontmost_application().1
        }

        /// How the hint `id` went away, by the file the hints keep.
        fn how(&self, id: &str) -> String {
            std::fs::read_to_string(self.data.borrow().join("hints.json")).ok().and_then(|text| HintState::parse(&text)).and_then(|state| state.how(id)).unwrap_or_default()
        }

        /// Whether the panel went away and the file of the hints says how.
        fn went_away(&self, id: &str, how: &str) -> bool {
            wait_for(HINT_GOES, || (hint_window(self.program.get()).is_none() && self.how(id) == how).then_some(())).is_some()
        }
    }

    /// Writes the file of the hints as an earlier run would have left it.
    fn seed_hints(data: &Path, content: &str) -> Result<(), String> {
        std::fs::create_dir_all(data).map_err(|error| error.to_string())?;
        std::fs::write(data.join("hints.json"), content).map_err(|error| error.to_string())
    }

    /// The first correction brought its hint at the caret. It takes the focus from nothing: the editor stays in front, the
    /// undo hotkey and Return work as before, and a real click on «Понятно» leaves the editor in front.
    fn hint_at_the_caret(driver: &Driver) -> Result<(), String> {
        let process = driver.program.get();
        let Some(panel) = wait_for(CARET_HINT_APPEARS, || hint_window(process)) else {
            driver.check("a hint after the first correction", false, &format!("windows {:?}", windows_of(process)));
            return Ok(());
        };
        driver.check("a hint after the first correction", true, &format!("{panel:?}"));
        driver.check("the editor stays in front of a hint", driver.front() == "TextEdit", &driver.front());
        match caret_anchor(&driver.ax) {
            CaretAnchor::At(caret) => driver.check("the hint stands at the caret", stands_at_the_caret(panel, caret), &format!("panel {panel:?}, caret {caret:?}")),
            CaretAnchor::Unknown => {
                let item = status_item_window(process, panel).ok_or("no menu bar item")?;
                driver.check("the hint stands under the menu bar item", stands_under_the_item(panel, item), &format!("panel {panel:?}, item {item:?}"));
            }
        }
        let corrected = driver.value();
        driver.chord('z', &[CONTROL, OPTION])?;
        let undone = driver.wait_change(&corrected);
        driver.check("undo hotkey with a hint on screen", corrected == "the привет " && undone == "the ghbdtn ", &format!("{corrected:?} then {undone:?}"));
        driver.key(RETURN, true)?;
        driver.key(RETURN, false)?;
        let entered = driver.wait_change(&undone);
        driver.check("Return reaches the field past a hint", entered == "the ghbdtn \n", &format!("{entered:?}"));
        let Some(button) = driver.on_screen("AXButton", HINT_OK_LABEL).and_then(ax_frame) else {
            driver.check("the button of a hint", false, "no button in the accessibility tree");
            return Ok(());
        };
        driver.click(button);
        driver.check("a click takes the hint away", driver.went_away("first_correction_undo", "ok"), &format!("{:?}", driver.how("first_correction_undo")));
        driver.check("a click on a hint leaves the editor in front", driver.front() == "TextEdit", &driver.front());
        driver.type_keys("x", false)?;
        std::thread::sleep(Duration::from_millis(400));
        driver.check("the field still takes keys", driver.value() == "the ghbdtn \nx", &driver.value());
        Ok(())
    }

    /// A fresh start of the program; everything but `root`'s hints file is new.
    fn start_program(binary: &Path, folder: &Path, hidden: bool) -> Result<Child, String> {
        let settings = SettingsStore::new(Some(folder.join("config/config.json")));
        for (path, value) in [("general.autostart", json!(false)), ("updates.check_automatically", json!(false)), ("diagnostics.technical_logging", json!(true))] {
            settings.set(path, value, true).map_err(|error| format!("{error:?}"))?;
        }
        let mut command = Command::new(binary);
        if hidden {
            command.arg("--hidden");
        }
        command.env("KEYSWITCH_CONFIG_DIR", folder.join("config")).env("KEYSWITCH_DATA_DIR", folder.join("data")).spawn().map_err(|error| error.to_string())
    }

    fn program_id(child: &Child) -> i32 {
        i32::try_from(child.id()).expect("a process id fits")
    }

    /// The hint for a new installation: under the menu bar item, the editor keeps the front, and a real click on the second
    /// button turns the hints off where the settings show them.
    fn hint_at_the_item(driver: &Driver, binary: &Path, folder: &Path) -> Result<(), String> {
        let data = folder.join("data");
        seed_hints(&data, &format!(r#"{{"last_run_version": "{VERSION}", "fresh_install": true}}"#))?;
        let mut child = start_program(binary, folder, true)?;
        driver.program.set(program_id(&child));
        *driver.data.borrow_mut() = data;
        let outcome = at_the_item(driver, folder);
        let _ = child.kill();
        let _ = child.wait();
        outcome
    }

    fn at_the_item(driver: &Driver, folder: &Path) -> Result<(), String> {
        let process = driver.program.get();
        let Some(panel) = wait_for(TRAY_HINT_APPEARS, || hint_window(process)) else {
            driver.check("the hint of a new installation", false, &format!("windows {:?}", windows_of(process)));
            return Ok(());
        };
        driver.check("the hint of a new installation", driver.how("first_start") == "shown", &format!("{panel:?}, how {:?}", driver.how("first_start")));
        let item = status_item_window(process, panel).ok_or("no menu bar item")?;
        driver.check("the hint stands under the menu bar item", stands_under_the_item(panel, item), &format!("panel {panel:?}, item {item:?}"));
        driver.check("the editor stays in front of a hint at the item", driver.front() == "TextEdit", &driver.front());
        let Some(never) = driver.on_screen("AXButton", HINT_NEVER_LABEL).and_then(ax_frame) else {
            driver.check("the second button of a hint", false, "no button in the accessibility tree");
            return Ok(());
        };
        driver.click(never);
        let turned_off = wait_for(HINT_GOES, || (SettingsStore::new(Some(folder.join("config/config.json"))).read(GENERAL_HINTS) == Some(false)).then_some(()));
        driver.check("«Больше не показывать» turns the hints off", driver.went_away("first_start", "forever") && turned_off.is_some(), &format!("{:?}", driver.how("first_start")));
        driver.check("a click on a hint at the item leaves the editor in front", driver.front() == "TextEdit", &driver.front());
        Ok(())
    }

    /// The cards of the settings window: one on the page in front, one on the page of a setting, the setting it is about
    /// marked, and the checkbox that turns the hints off. Everything but the clicks on the list of the pages goes through the accessibility tree.
    fn hints_in_the_settings_window(driver: &Driver, binary: &Path, folder: &Path) -> Result<(), String> {
        let data = folder.join("data");
        // An update from before the switch key: a card of news waits on the page of hotkeys.
        seed_hints(&data, r#"{"last_run_version": "0.69.0"}"#)?;
        let mut child = start_program(binary, folder, false)?;
        driver.program.set(program_id(&child));
        *driver.data.borrow_mut() = data;
        in_the_window(driver, folder);
        let _ = child.kill();
        let _ = child.wait();
        Ok(())
    }

    /// How wide `text` is in the font of the system, in which the list of the pages is written.
    fn text_width(text: &str) -> f64 {
        objc2::rc::autoreleasepool(|_| {
            // SAFETY: plain messages to objects made here.
            unsafe {
                let font: Id = msg_send![class!(NSFont), systemFontOfSize: 0.0_f64];
                let attributes: Id = msg_send![class!(NSDictionary), dictionaryWithObject: font, forKey: string("NSFont")];
                let size: Size = msg_send![string(text), sizeWithAttributes: attributes];
                size.width
            }
        })
    }

    fn in_the_window(driver: &Driver, folder: &Path) {
        let process = driver.program.get();
        let card = wait_for(WINDOW_APPEARS, || driver.on_screen("AXStaticText", "короткие подсказки"));
        let focus = wait_for(CARD_APPEARS, || ax_focus(process).filter(|&element| driver.string(element, "AXRole") == "AXTextField"));
        driver.check("the keyboard is in the field to try a word in", focus.is_some(), &ax_focus(process).map_or_else(String::new, |element| driver.string(element, "AXRole")));
        driver.check("the card of the first page", card.is_some(), &format!("how {:?}", driver.how("hints_intro")));
        // The text of the card leads to the setting it names: the transparent button over it is the one with no title.
        let over_text = ax_windows(process).into_iter().find_map(|window| driver.ax_untitled_button(window, AX_SEARCH_DEPTH));
        driver.check("the text of the card is a button", over_text.is_some(), "");
        if let Some(over_text) = over_text {
            driver.check("the button over the text answers", ax_press(over_text), "");
        }
        let gone = wait_for(CARD_APPEARS, || (driver.on_screen("AXStaticText", "короткие подсказки").is_none() && driver.how("hints_intro") == "click").then_some(()));
        driver.check("the card goes away and its setting comes up", gone.is_some(), &driver.how("hints_intro"));
        let checkbox = wait_for(CARD_APPEARS, || driver.on_screen("AXCheckBox", HINTS_SETTING_TITLE));
        driver.check("the text of the card leads to the page of the setting", checkbox.is_some(), "");
        let marked = checkbox.and_then(ax_frame).is_some_and(|control| ax_windows(process).into_iter().any(|window| driver.ax_group_around(window, control, AX_SEARCH_DEPTH)));
        driver.check("the setting the card led to is marked", marked, "");
        // The names of the pages stand whole in their list (#98): a name cut short is narrower than its text, and none reaches past the list.
        let edge = ax_windows(process).into_iter().find_map(ax_frame).map_or(0.0, |window| window.x + PAGE_LIST_WIDTH);
        for (_, title) in PAGES {
            let name = driver.on_screen("AXStaticText", title).and_then(ax_frame);
            driver.check("the name of a page stands whole in the list", name.as_ref().is_some_and(|name| name.width >= text_width(title) && name.right() <= edge), &format!("{title} {name:?} {} {edge}", text_width(title)));
        }
        // Other pages, one by one: the hotkeys page shows its card.
        let news = driver.open_page("Горячие клавиши", || driver.on_screen("AXStaticText", "одной клавишей — "));
        driver.check("the card of the hotkeys page", news.is_some(), &driver.how("new_0_70_switch_layout_key"));
        // The marker lies around the control the card is about: it is a group whose frame holds the control's.
        let control = driver.on_screen("AXPopUpButton", "Выключено").or_else(|| driver.on_screen("AXPopUpButton", "")).and_then(ax_frame);
        let marked = control.is_some_and(|control| {
            ax_windows(process).into_iter().any(|window| driver.ax_group_around(window, control, AX_SEARCH_DEPTH))
        });
        driver.check("the setting of the card is marked", marked, &format!("{control:?}"));
        if let Some(ok) = driver.on_screen("AXButton", HINT_OK_LABEL) {
            ax_press(ok);
        }
        let checkbox = driver.open_page("Внешний вид", || driver.on_screen("AXCheckBox", HINTS_SETTING_TITLE));
        driver.check("the setting of the hints in the window", checkbox.is_some(), "");
        if let Some(checkbox) = checkbox {
            ax_press(checkbox);
            let off = wait_for(HINT_GOES, || (SettingsStore::new(Some(folder.join("config/config.json"))).read(GENERAL_HINTS) == Some(false)).then_some(()));
            driver.check("the checkbox turns the hints off", off.is_some(), "");
        }
    }

    /// The locale `pbcopy` and `pbpaste` read and write text in. It is given as the one that wins over all the others: a category
    /// of a locale macOS does not have (`LC_COLLATE=C.UTF-8`, taken over from a Linux session) sends both back to the plain C
    /// locale, and Cyrillic text comes out spoilt.
    const PASTEBOARD_LOCALE: &str = "en_US.UTF-8";

    fn pasteboard() -> String {
        Command::new("pbpaste").env("LC_ALL", PASTEBOARD_LOCALE).output().map_or_else(|_| String::new(), |output| String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn set_pasteboard(text: &str) -> Result<(), String> {
        use std::io::Write;
        let mut child = Command::new("pbcopy").env("LC_ALL", PASTEBOARD_LOCALE).stdin(Stdio::piped()).spawn().map_err(|error| error.to_string())?;
        child.stdin.as_mut().ok_or("no input")?.write_all(text.as_bytes()).map_err(|error| error.to_string())?;
        child.wait().map_err(|error| error.to_string())?;
        Ok(())
    }

    fn typing(driver: &Driver) -> Result<(), String> {
        // A correction in the middle of a sentence.
        driver.put_text("")?;
        driver.select(0)?;
        driver.type_keys("the ghbdtn ", false)?;
        std::thread::sleep(SETTLED);
        driver.check("correction", driver.value() == "the привет ", &driver.value());
        hint_at_the_caret(driver)?;
        // Shift held for the first letter.
        driver.put_text("")?;
        driver.select(0)?;
        driver.type_keys("the Ghbdtn ", false)?;
        std::thread::sleep(SETTLED);
        driver.check("shift on the first letter", driver.value() == "the Привет ", &driver.value());
        // The real Caps Lock engaged while the word is typed.
        driver.put_text("")?;
        driver.select(0)?;
        driver.type_keys("the ", false)?;
        real_caps_lock(true)?;
        pump(0.5);
        driver.type_keys("ghbdtn ", false)?;
        std::thread::sleep(SETTLED);
        let locked = driver.value();
        real_caps_lock(false)?;
        pump(1.0);
        // The first key after the lock goes off may still carry it: a throwaway key and its erasure take that.
        driver.type_keys("x", false)?;
        driver.key(BACKSPACE, true)?;
        driver.key(BACKSPACE, false)?;
        std::thread::sleep(Duration::from_secs(1));
        driver.check("Caps Lock", locked == "the ПРИВЕТ ", &locked);
        // A correction, then the undo hotkey, twice over.
        for attempt in ["first", "second"] {
            driver.put_text("")?;
            driver.select(0)?;
            driver.type_keys("the ghbdtn ", false)?;
            std::thread::sleep(SETTLED);
            let corrected = driver.value();
            driver.chord('z', &[CONTROL, OPTION])?;
            std::thread::sleep(SETTLED);
            let undone = driver.value();
            driver.check(&format!("undo hotkey, {attempt}"), corrected == "the привет " && undone == "the ghbdtn ", &format!("{corrected:?} then {undone:?}"));
        }
        Ok(())
    }

    /// The signs of the layout «Русская» of macOS, each by the key it is on there with Shift: the comma on that of 6, the full stop on 7,
    /// the colon on 5, the semicolon on 8, the question mark on that of the slash.
    const RUSSIAN_SIGNS: [(char, u16); 5] = [(',', 0x16), ('.', 0x1A), (':', 0x17), (';', 0x1C), ('?', 0x2C)];

    /// The keys of the round brackets, in either layout with Shift.
    const KEY_9: u16 = 0x19;
    const KEY_0: u16 = 0x1D;

    /// A person who never switches: every letter by the key of its script, every sign by that of the Russian layout. The sign after an
    /// English word comes out as meant, after the first of the line as well as after one typed in the English layout the program put on,
    /// and so do a letter alone and the brackets of a call.
    fn signs(driver: &Driver) -> Result<(), String> {
        for text in ["это docker, но ", "это docker. вот так ", "это docker; вот так ", "это docker: вот так ", "есть в Google Chrome? ", "купил iPhone, а зарядки нет ", "для массива из n элементов ", "поставь docker, и nginx ", "открой папку в VS Code ", "компонент на vue и вот ", "вчера мы пришли домой "] {
            driver.put_text("")?;
            driver.select(1)?;
            for character in text.chars() {
                if let Some((_, code)) = RUSSIAN_SIGNS.iter().find(|(sign, _)| *sign == character) {
                    driver.key(SHIFT, true)?;
                    driver.key(*code, true)?;
                    driver.key(*code, false)?;
                    driver.key(SHIFT, false)?;
                    std::thread::sleep(AFTER_KEY);
                } else {
                    driver.type_keys(&character.to_string(), !character.is_ascii())?;
                }
            }
            std::thread::sleep(SETTLED);
            driver.check("a sign after an English word", driver.value() == text, &format!("{text:?} is {:?}", driver.value()));
        }
        // The English layout was on for that word alone: at the space the Russian one is on again, with nobody's hand on it.
        driver.put_text("")?;
        driver.select(1)?;
        driver.type_keys("поставь ", true)?;
        driver.type_keys("docker ", false)?;
        std::thread::sleep(SETTLED);
        let group = driver.group();
        driver.check("the Russian layout after an English word", group == 1 && driver.value() == "поставь docker ", &format!("{:?}, layout {group}", driver.value()));
        // Shift is held to the end of a word in capitals: its first letters are put right under it, and the rest of them go on in capitals.
        driver.put_text("")?;
        driver.select(1)?;
        driver.type_keys("запрос ", true)?;
        driver.key(SHIFT, true)?;
        for letter in "sele".chars() {
            driver.type_keys(&letter.to_string(), false)?;
        }
        std::thread::sleep(SETTLED);
        let held = driver.value();
        driver.type_keys("ct", false)?;
        driver.key(SHIFT, false)?;
        driver.type_keys(" ", false)?;
        std::thread::sleep(SETTLED);
        driver.check("a word in capitals under its Shift", (held.as_str(), driver.value().as_str()) == ("запрос SELE", "запрос SELECT "), &format!("{held:?} then {:?}", driver.value()));
        // Both brackets under one Shift, the second down before the first is up.
        driver.put_text("")?;
        driver.select(1)?;
        driver.type_keys("метод ", true)?;
        driver.type_keys("map", false)?;
        for (code, down) in [(SHIFT, true), (KEY_9, true), (KEY_0, true), (KEY_9, false), (KEY_0, false), (SHIFT, false)] {
            driver.key(code, down)?;
        }
        driver.type_keys(" ", false)?;
        driver.type_keys("и вот ", true)?;
        std::thread::sleep(SETTLED);
        driver.check("the brackets of a call under one Shift", driver.value() == "метод map() и вот ", &driver.value());
        Ok(())
    }

    /// A word converted by itself, erased and typed again as first typed: it stays, a notice at the caret says it is
    /// remembered, and a real click on its «Отменить» takes the rule back.
    fn remembered_word(driver: &Driver, root: &Path) -> Result<(), String> {
        let remembered = || LearningStore::new(Some(root.join("data/learning.json")), None).is_ok_and(|store| store.keeps(1, "руддщ"));
        // The Russian layout picked by hand protects the next word: that word is spent, and the one after it is converted.
        driver.put_text("")?;
        driver.select(1)?;
        driver.type_keys("тест ", true)?;
        std::thread::sleep(SETTLED);
        driver.type_keys("руддщ ", true)?;
        std::thread::sleep(SETTLED);
        driver.check("the word converted by itself", driver.value() == "тест hello ", &driver.value());
        for _ in "hello ".chars() {
            driver.key(BACKSPACE, true)?;
            driver.key(BACKSPACE, false)?;
        }
        driver.select(1)?;
        driver.type_keys("руддщ ", true)?;
        std::thread::sleep(SETTLED);
        driver.check("the word typed again as first typed stays", driver.value() == "тест руддщ ", &driver.value());
        driver.check("and is remembered", wait_for(HINT_GOES, || remembered().then_some(())).is_some(), "");
        let process = driver.program.get();
        let notice = wait_for(CARET_HINT_APPEARS, || hint_window(process).and(driver.on_screen("AXStaticText", "«руддщ» запомнено")));
        driver.check("a notice of the remembered word", notice.is_some(), &format!("windows {:?}", windows_of(process)));
        let Some(undo) = driver.on_screen("AXButton", HINT_UNDO_REMEMBERED_LABEL).and_then(ax_frame) else {
            driver.check("the «Отменить» of the notice", false, "no button in the accessibility tree");
            return Ok(());
        };
        driver.click(undo);
        let taken_back = wait_for(HINT_GOES, || (!remembered() && hint_window(process).is_none()).then_some(()));
        driver.check("«Отменить» takes the rule back", taken_back.is_some(), "");
        driver.check("a click on «Отменить» leaves the editor in front", driver.front() == "TextEdit", &driver.front());
        Ok(())
    }

    fn selection(driver: &Driver) -> Result<(), String> {
        // Control+Option+K converts the last word, and with none, the selection the editor reports, as Control+Option+L does.
        const CASES: [(&str, Option<&str>, char, &str, Option<i32>); 8] = [
            ("conversion hotkey", Some("ghbdtn vbh"), 'k', "привет мир", Some(1)),
            ("layout", Some("ghbdtn vbh"), 'l', "привет мир", Some(1)),
            ("layout mixed", Some("привет vbh"), 'l', "привет мир", None),
            ("layout back", Some("руддщ цщкдв"), 'l', "hello world", Some(0)),
            ("case 1", Some("привет мир"), 'u', "ПРИВЕТ МИР", None),
            ("case 2 (reselected)", None, 'u', "Привет Мир", None),
            ("translit", Some("Щука"), 't', "Shchuka", None),
            ("translit back (reselected)", None, 't', "Щука", None),
        ];
        for (name, text, letter, want, want_group) in CASES {
            if let Some(text) = text {
                driver.select(0)?;
                driver.put_text(text)?;
                driver.chord('a', &[COMMAND])?;
            }
            set_pasteboard(SENTINEL)?;
            let before = driver.value();
            driver.chord(letter, &[CONTROL, OPTION])?;
            let after = driver.wait_change(&before);
            let kept = pasteboard() == SENTINEL;
            let group = driver.group();
            driver.check(&format!("selection {name}"), after == want && kept && want_group.is_none_or(|wanted| wanted == group), &format!("{before:?} became {after:?}, pasteboard kept: {kept}, group {group}"));
        }
        Ok(())
    }

    /// The selection hotkeys in a browser, whose accessibility tree is off until an assistive program asks for it: nothing
    /// is told of the field then, and the selection goes through the pasteboard, which the user gets back. The second run
    /// has the tree on. `KS_E2E_CHROMIUM` names the application, a Chrome or another program built on Chromium.
    fn selection_in_a_browser(driver: &Driver, root: &Path) -> Result<(), String> {
        let Some(browser) = std::env::var_os("KS_E2E_CHROMIUM").map(PathBuf::from) else {
            println!("SKIP selection in a browser: KS_E2E_CHROMIUM is not set");
            return Ok(());
        };
        let name = browser.file_stem().ok_or("the browser has no name")?.to_string_lossy().into_owned();
        let page = root.join("field.html");
        std::fs::write(&page, "<!doctype html><meta charset=utf-8><title>field</title><textarea id=a rows=4 cols=40></textarea><script>a.focus()</script>").map_err(|error| error.to_string())?;
        for (tree, flags) in [("tree off", &[][..]), ("tree on", &["--force-renderer-accessibility"][..])] {
            let profile = root.join(format!("browser {tree}"));
            let status = Command::new("open").arg("-n").arg("-a").arg(&browser).arg("--args").arg(format!("--user-data-dir={}", profile.display())).args(["--no-first-run", "--no-default-browser-check", "--use-mock-keychain"]).args(flags).arg(format!("--app=file://{}", page.display())).status();
            status.map_err(|error| error.to_string())?;
            std::thread::sleep(PAGE_OPENS);
            driver.front.replace(name.clone());
            let outcome = browser_selections(driver, tree);
            // Not asked to quit: it would stay in front of the editor for as long as it takes to close.
            let _ = Command::new("pkill").args(["-9", "-f"]).arg(&profile).status();
            driver.front.replace(EDITOR.to_owned());
            std::thread::sleep(Duration::from_secs(2));
            outcome?;
        }
        Ok(())
    }

    fn browser_selections(driver: &Driver, tree: &str) -> Result<(), String> {
        const TRANSLITERATED: &str = "Shchuka";
        const OF_TWO_LAYOUTS: &str = "для массива из n элементов ";
        // The second press of a hotkey works only where the first one left its result selected.
        const CASES: [(&str, &str, &[char], &str, Option<i32>); 5] = [
            ("layout", "ghbdtn vbh", &['l'], "привет мир", Some(1)),
            ("layout back", "руддщ цщкдв", &['l'], "hello world", Some(0)),
            ("case", "привет мир", &['u'], "ПРИВЕТ МИР", None),
            ("case, pressed twice", "привет мир", &['u', 'u'], "Привет Мир", None),
            ("translit", "Щука", &['t'], TRANSLITERATED, None),
        ];
        // Read as a person would: the whole field copied.
        let whole = || -> Result<String, String> {
            set_pasteboard("")?;
            driver.chord('a', &[COMMAND])?;
            driver.chord('c', &[COMMAND])?;
            std::thread::sleep(Duration::from_millis(400));
            Ok(pasteboard())
        };
        for (name, text, presses, want, want_group) in CASES {
            driver.select(0)?;
            set_pasteboard(text)?;
            driver.chord('a', &[COMMAND])?;
            driver.chord('v', &[COMMAND])?;
            std::thread::sleep(Duration::from_millis(400));
            driver.chord('a', &[COMMAND])?;
            set_pasteboard(SENTINEL)?;
            for letter in presses {
                driver.chord(*letter, &[CONTROL, OPTION])?;
                std::thread::sleep(SETTLED);
            }
            let (kept, group) = (pasteboard() == SENTINEL, driver.group());
            // The result is selected back with Shift and the arrow, a key that can leave Fn held: Fn+E opens the emoji then.
            // SAFETY: takes the state by value.
            let held = unsafe { (CGEventSourceFlagsState(COMBINED_SESSION_STATE) | CGEventSourceFlagsState(HID_SYSTEM_STATE)) & HELD_FLAGS };
            driver.check(&format!("no modifier left held in a browser, {tree}, {name}"), held == NO_FLAGS, &format!("{held:#x}"));
            let after = whole()?;
            driver.check(&format!("selection in a browser, {tree}, {name}"), after == want && kept && want_group.is_none_or(|wanted| wanted == group), &format!("the field holds {after:?}, pasteboard kept: {kept}, group {group}"));
        }
        driver.key(RIGHT_ARROW, true)?;
        driver.key(RIGHT_ARROW, false)?;
        // An arrow leaves the Fn flag set, as a function key does.
        driver.release_modifiers()?;
        set_pasteboard(SENTINEL)?;
        driver.chord('l', &[CONTROL, OPTION])?;
        std::thread::sleep(SETTLED);
        let kept = pasteboard() == SENTINEL;
        let after = whole()?;
        driver.check(&format!("nothing selected in a browser, {tree}"), after == TRANSLITERATED && kept, &format!("the field holds {after:?}, pasteboard kept: {kept}"));
        // A correction typed in two layouts, over what the field held.
        driver.select(1)?;
        driver.chord('a', &[COMMAND])?;
        for character in OF_TWO_LAYOUTS.chars() {
            driver.type_keys(&character.to_string(), !character.is_ascii())?;
        }
        std::thread::sleep(SETTLED);
        let after = whole()?;
        driver.check(&format!("a letter alone in a browser, {tree}"), after == OF_TWO_LAYOUTS, &after);
        Ok(())
    }

    /// The text expander: each abbreviation of `ABBREVIATIONS` (written to the data folder before the program starts) is
    /// replaced with its text, `;sig` typed in the Russian layout too, and the pasteboard holds what the user put there.
    fn abbreviations(driver: &Driver) -> Result<(), String> {
        const CASES: [(&str, i32, &str, &str); 4] = [
            ("one line", 0, ";sig ", "Привет, мир "),
            ("two lines", 0, ";addr ", "Строка 1\nСтрока 2 "),
            ("the pasteboard's text", 0, ";clip ", "<KSProbe-pasteboard-sentinel> "),
            ("typed in the Russian layout", 1, ";sig ", "Привет, мир "),
        ];
        for (name, group, keys, want) in CASES {
            driver.put_text("")?;
            driver.select(group)?;
            set_pasteboard(SENTINEL)?;
            driver.type_keys(keys, false)?;
            std::thread::sleep(SETTLED);
            let (value, board) = (driver.value(), pasteboard());
            driver.check(&format!("abbreviation, {name}"), value == want && board == SENTINEL, &format!("{value:?}, pasteboard {board:?}"));
        }
        Ok(())
    }

    fn words(driver: &Driver) -> Result<(), String> {
        for (name, group, keys, want) in [("russian typo", 1, "нромально ", "нормально "), ("double capitals", 1, "ПРивет ", "Привет "), ("english typo off by default", 0, "recieve ", "recieve ")] {
            driver.put_text("")?;
            driver.select(group)?;
            driver.type_keys(keys, group == 1)?;
            std::thread::sleep(Duration::from_secs(2));
            driver.check(&format!("typing {name}"), driver.value() == want, &driver.value());
        }
        driver.put_text("")?;
        driver.select(1)?;
        driver.type_keys("нромально ", true)?;
        std::thread::sleep(Duration::from_millis(1500));
        let corrected = driver.value();
        driver.chord('z', &[CONTROL, OPTION])?;
        let undone = driver.wait_change(&corrected);
        driver.type_keys("нромально ", true)?;
        std::thread::sleep(Duration::from_secs(2));
        let again = driver.value();
        driver.check("the undo of a typo correction, then the word typed again stays", corrected == "нормально " && undone == "нромально " && again == "нромально нромально ", &format!("{corrected:?}, {undone:?}, {again:?}"));
        Ok(())
    }

    /// Pause has no key on a Mac: the conversion hotkey is Control+Option+K there. The word is one no correction at a pause
    /// would touch, so only the hotkey converts it.
    fn conversion(driver: &Driver) -> Result<(), String> {
        driver.put_text("")?;
        driver.select(0)?;
        driver.type_keys("the hello", false)?;
        let typed = driver.value();
        driver.chord('k', &[CONTROL, OPTION])?;
        let converted = driver.wait_change(&typed);
        driver.check("conversion hotkey", converted == "the руддщ" && driver.group() == 1, &format!("{typed:?} became {converted:?}"));
        Ok(())
    }

    /// The mouse pointer stands on the line ahead of the text (`general.pointer_aside`): it goes up off the line as the text
    /// comes to it, in the middle of a word, and the word is corrected at its space all the same.
    fn pointer_off_the_line(driver: &Driver) -> Result<(), String> {
        driver.put_text("")?;
        driver.select(0)?;
        driver.type_keys("the ", false)?;
        let CaretAnchor::At(letter) = caret_anchor(&driver.ax) else { return Err("TextEdit does not say where its caret is".to_owned()) };
        let on_the_line = CGPoint { x: letter.right() + 4.0 * letter.height, y: letter.y + letter.height / 2.0 };
        driver.move_mouse(on_the_line);
        // The first word finds the pointer where it is, and the hand has let go of it long before the last one ends.
        driver.type_keys("house garden ", false)?;
        std::thread::sleep(POINTER_STANDS);
        driver.type_keys("ghbdtn ", false)?;
        let text = wait_for(CHANGE_DEADLINE, || Some(driver.value()).filter(|text| text.contains("привет"))).unwrap_or_else(|| driver.value());
        let (x, y) = pointer_location().ok_or("no pointer")?;
        driver.check("the pointer goes up off the line", y < letter.y && (x - on_the_line.x).abs() < 1.0, &format!("from {:?} to {:?}, the line at {letter:?}", (on_the_line.x, on_the_line.y), (x, y)));
        let wanted = "the house garden привет ";
        driver.check("the word typed meanwhile is corrected", text == wanted, &format!("{text:?}"));
        Ok(())
    }

    /// The layout switch key (Left Shift here): a lone tap switches the layout and keeps the next word as typed; Right
    /// Shift and Shift held over a letter switch nothing.
    fn layout_key(driver: &Driver) -> Result<(), String> {
        driver.put_text("")?;
        driver.select(0)?;
        driver.key(SHIFT, true)?;
        driver.key(SHIFT, false)?;
        std::thread::sleep(Duration::from_millis(500));
        let tapped = driver.group();
        driver.check("layout key tap", tapped == 1, &format!("group {tapped}"));
        driver.type_keys("hello ", false)?;
        std::thread::sleep(SETTLED);
        driver.check("the word after the tap stays as typed", driver.value() == "руддщ ", &driver.value());
        driver.key(RIGHT_SHIFT, true)?;
        driver.key(RIGHT_SHIFT, false)?;
        driver.chord('a', &[SHIFT])?;
        std::thread::sleep(Duration::from_millis(500));
        let kept = driver.group();
        driver.check("right shift and shift with a letter", kept == 1 && driver.value() == "руддщ Ф", &format!("group {kept}, {:?}", driver.value()));
        driver.key(SHIFT, true)?;
        driver.key(SHIFT, false)?;
        std::thread::sleep(Duration::from_millis(500));
        let back = driver.group();
        driver.check("layout key tap back", back == 0, &format!("group {back}"));
        Ok(())
    }

    /// The conversion key (Right Control here): a lone tap converts the word just typed, as Control+Option+K does; Right
    /// Control held over a letter converts nothing.
    fn convert_key(driver: &Driver) -> Result<(), String> {
        driver.put_text("")?;
        driver.select(0)?;
        driver.type_keys("the hello", false)?;
        let typed = driver.value();
        driver.key(RIGHT_CONTROL, true)?;
        driver.key(RIGHT_CONTROL, false)?;
        let converted = driver.wait_change(&typed);
        driver.check("conversion key tap", (converted.as_str(), driver.group()) == ("the руддщ", 1), &format!("{typed:?} became {converted:?}"));
        driver.chord('e', &[RIGHT_CONTROL])?;
        std::thread::sleep(Duration::from_millis(500));
        let kept = driver.value();
        driver.check("right control with a letter", (kept.as_str(), driver.group()) == ("the руддщ", 1), &format!("{kept:?}, group {}", driver.group()));
        Ok(())
    }

    /// The English key (`detection.english_key` set to Left Control): a lone tap turns the English layout on, and a second
    /// tap keeps it. The Russian key is the same setting for the other layout.
    fn english_key(driver: &Driver) -> Result<(), String> {
        driver.put_text("")?;
        driver.select(1)?;
        for tap in ["first", "second"] {
            driver.key(CONTROL, true)?;
            driver.key(CONTROL, false)?;
            std::thread::sleep(Duration::from_millis(500));
            driver.check(&format!("{tap} tap of the English key"), driver.group() == 0, &format!("group {}", driver.group()));
        }
        Ok(())
    }

    /// One combination for the last word and the selection's layout, Control+Option+K for both, in a program started for it:
    /// a word just typed is converted; text selected with no word typed is converted once the keys are up, the pasteboard
    /// kept as the user left it.
    fn shared_hotkey(driver: &Driver, binary: &Path, folder: &Path) -> Result<(), String> {
        let data = folder.join("data");
        seed_hints(&data, &format!(r#"{{"last_run_version": "{VERSION}"}}"#))?;
        let settings = SettingsStore::new(Some(folder.join("config/config.json")));
        for key in [DETECTION_EARLY_SWITCH, GENERAL_HINTS] {
            settings.write(key, false, true).map_err(|error| format!("{error:?}"))?;
        }
        for hotkey in [HOTKEYS_CONVERT_LAST, HOTKEYS_SELECTION_LAYOUT] {
            settings.write(hotkey, "Ctrl+Alt+K".to_owned(), true).map_err(|error| format!("{error:?}"))?;
        }
        let mut child = start_program(binary, folder, true)?;
        driver.program.set(program_id(&child));
        *driver.data.borrow_mut() = data;
        std::thread::sleep(PROGRAM_STARTS);
        let outcome = (|| -> Result<(), String> {
            driver.put_text("")?;
            driver.select(0)?;
            driver.type_keys("the hello", false)?;
            let typed = driver.value();
            driver.chord('k', &[CONTROL, OPTION])?;
            let converted = driver.wait_change(&typed);
            driver.check("one combination for both: the word", (converted.as_str(), driver.group()) == ("the руддщ", 1), &format!("{typed:?} became {converted:?}"));
            // Past the double press, which would take the word back.
            std::thread::sleep(SETTLED);
            driver.select(0)?;
            driver.put_text("ghbdtn vbh")?;
            driver.chord('a', &[COMMAND])?;
            set_pasteboard(SENTINEL)?;
            let before = driver.value();
            driver.chord('k', &[CONTROL, OPTION])?;
            let after = driver.wait_change(&before);
            let (kept, group) = (pasteboard() == SENTINEL, driver.group());
            driver.check("one combination for both: the selection", (after.as_str(), kept, group) == ("привет мир", true, 1), &format!("{before:?} became {after:?}, pasteboard kept: {kept}, group {group}"));
            Ok(())
        })();
        let _ = child.kill();
        let _ = child.wait();
        outcome
    }

    /// The Shift keys of a new installation (`detection.double_tap_converts`, `detection.both_shifts_toggle`): two quick
    /// taps of the layout switch key convert the word just typed, as Control+Option+K does, and both Shifts pause the
    /// automatic switching and let it go on.
    fn shift_keys(driver: &Driver, root: &Path) -> Result<(), String> {
        // Longer than a double tap after the taps of the phases before.
        std::thread::sleep(Duration::from_millis(700));
        driver.put_text("")?;
        driver.select(0)?;
        driver.type_keys("the hello", false)?;
        let typed = driver.value();
        for _ in 0..2 {
            driver.key(SHIFT, true)?;
            driver.key(SHIFT, false)?;
        }
        let converted = driver.wait_change(&typed);
        driver.check("a double tap of the layout switch key", (converted.as_str(), driver.group()) == ("the руддщ", 1), &format!("{typed:?} became {converted:?}"));
        std::thread::sleep(Duration::from_millis(700));
        let enabled = |wanted: bool| wait_for(CHANGE_DEADLINE, || (SettingsStore::new(Some(root.join("config/config.json"))).read(ENABLED) == Some(wanted)).then_some(())).is_some();
        for wanted in [false, true] {
            driver.key(SHIFT, true)?;
            driver.key(RIGHT_SHIFT, true)?;
            driver.key(RIGHT_SHIFT, false)?;
            driver.key(SHIFT, false)?;
            let changed = enabled(wanted);
            driver.check("both Shifts", changed && driver.group() == 1, &format!("wanted {wanted}, group {}", driver.group()));
        }
        Ok(())
    }

    /// A function key is a hotkey by its name: F13 pauses the program here, and F13 again lets it go on.
    fn function_key(driver: &Driver, root: &Path) -> Result<(), String> {
        let enabled = |wanted: bool| wait_for(CHANGE_DEADLINE, || (SettingsStore::new(Some(root.join("config/config.json"))).read(ENABLED) == Some(wanted)).then_some(())).is_some();
        driver.key(F13, true)?;
        driver.key(F13, false)?;
        let paused = enabled(false);
        driver.key(F13, true)?;
        driver.key(F13, false)?;
        let resumed = enabled(true);
        driver.check("a function key as a hotkey", paused && resumed, &format!("paused {paused}, resumed {resumed}"));
        Ok(())
    }

    fn run(binary: &Path) -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("keyswitch-e2e-{}", std::process::id()));
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        // Seen before: the first correction of this run brings the hint at the caret, and a start of this version no news.
        seed_hints(&root.join("data"), &format!(r#"{{"last_run_version": "{VERSION}"}}"#))?;
        let settings = SettingsStore::new(Some(root.join("config/config.json")));
        for (path, value) in [("general.autostart", json!(false)), ("updates.check_automatically", json!(false)), ("diagnostics.technical_logging", json!(true)), ("detection.early_switch", json!(false)), ("detection.layout_switch_key", json!("Shift_L")), ("detection.double_tap_converts", json!(true)), ("detection.both_shifts_toggle", json!(true))] {
            settings.set(path, value, true).map_err(|error| format!("{error:?}"))?;
        }
        // The pause hotkey is a function key (`function_key`).
        settings.write(HOTKEYS_TOGGLE, "F13".to_owned(), true).map_err(|error| format!("{error:?}"))?;
        // The conversion key is Right Control (`convert_key`).
        settings.write(DETECTION_CONVERT_LAST_KEY, "Control_R".to_owned(), true).map_err(|error| format!("{error:?}"))?;
        // The English key is Left Control (`english_key`).
        settings.write(DETECTION_ENGLISH_KEY, "Control_L".to_owned(), true).map_err(|error| format!("{error:?}"))?;
        // The abbreviations of `abbreviations`, read by the program when it starts.
        let snippets = SnippetStore::open(root.join("data").join(SNIPPETS_FILE_NAME));
        for (trigger, text) in [(";sig", "Привет, мир"), (";addr", "Строка 1\nСтрока 2"), (";clip", "<{clipboard}>")] {
            snippets.save(None, trigger, text).map_err(|error| error.to_string())?;
        }
        let mut child: Child = Command::new(binary).arg("--hidden").env("KEYSWITCH_CONFIG_DIR", root.join("config")).env("KEYSWITCH_DATA_DIR", root.join("data")).spawn().map_err(|error| error.to_string())?;
        std::thread::sleep(PROGRAM_STARTS);
        let document = root.join("document.txt").to_string_lossy().into_owned();
        std::fs::write(&document, "").map_err(|error| error.to_string())?;
        // The system's own corrections would change the text under the program's.
        let _ = Command::new("open").args(["-a", "TextEdit", &document, "--args", "-CorrectSpellingAutomatically", "NO", "-NSAutomaticCapitalizationEnabled", "NO", "-NSAutomaticSpellingCorrectionEnabled", "NO", "-NSAutomaticQuoteSubstitutionEnabled", "NO", "-NSAutomaticDashSubstitutionEnabled", "NO", "-NSAutomaticPeriodSubstitutionEnabled", "NO", "-NSAutomaticTextReplacementEnabled", "NO"]).status();
        std::thread::sleep(DOCUMENT_OPENS);
        // SAFETY: takes the state by value.
        let source = unsafe { CGEventSourceCreate(HID_SYSTEM_STATE) };
        let backend = Arc::new(MacBackend::new(Some(Arc::new(NativeMacAPI::new()))).map_err(|error| format!("{error:?}"))?);
        let driver = Driver { source, ax: NativeAccessibility::new(), backend, document, failures: std::cell::RefCell::default(), front: std::cell::RefCell::new(EDITOR.to_owned()), program: Cell::new(program_id(&child)), data: std::cell::RefCell::new(root.join("data")) };
        let outcome = (|| -> Result<(), String> {
            driver.release_modifiers()?;
            typing(&driver)?;
            signs(&driver)?;
            remembered_word(&driver, &root)?;
            selection(&driver)?;
            selection_in_a_browser(&driver, &root)?;
            abbreviations(&driver)?;
            words(&driver)?;
            conversion(&driver)?;
            pointer_off_the_line(&driver)?;
            layout_key(&driver)?;
            convert_key(&driver)?;
            english_key(&driver)?;
            shift_keys(&driver, &root)?;
            function_key(&driver, &root)?;
            driver.release_modifiers()?;
            let _ = child.kill();
            let _ = child.wait();
            shared_hotkey(&driver, binary, &root.join("shared"))?;
            hint_at_the_item(&driver, binary, &root.join("tray"))?;
            hints_in_the_settings_window(&driver, binary, &root.join("settings"))
        })();
        let _ = child.kill();
        let _ = child.wait();
        let _ = Command::new("pkill").args(["-x", "TextEdit"]).status();
        let failures = driver.failures.borrow().clone();
        if (!failures.is_empty() || outcome.is_err())
            && let Ok(log) = std::fs::read_to_string(root.join("data/keyswitch.log")) {
                println!("{}", log.lines().rev().take(30).collect::<Vec<&str>>().join("\n"));
            }
        let _ = std::fs::remove_dir_all(&root);
        outcome?;
        if failures.is_empty() { Ok(()) } else { Err(failures.join(", ")) }
    }

    pub(crate) fn main() {
        let Some(binary) = std::env::var_os("KS_E2E_BINARY") else {
            println!("KS_E2E_BINARY is not set: no program to drive, skipped");
            return;
        };
        match run(Path::new(&binary)) {
            Ok(()) => println!("MAC_E2E_OK"),
            Err(error) => {
                println!("MAC_E2E_FAILED: {error}");
                std::process::exit(1);
            }
        }
    }
}
