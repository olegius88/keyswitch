//! Win32 API numbers, Windows-specific limits and the timing of this crate, each value once, as in the Python's
//! `constants` folder (`windows.py`, and from `timing.py`, `text.py`, `units.py`, `macos.py` what these modules use).

// ------------------------------------------------------------------------------------------------ constants/timing.py

/// How long the application has to confirm a layout switch. A busy application runs the request late: VS Code Insiders
/// confirmed one about a second after it was posted, when the correction had already been given up after half a second
/// and the switch that arrived was taken for the user's own.
pub const WINDOWS_LAYOUT_SWITCH_TIMEOUT_SECONDS: f64 = 1.5;
/// Step at which a native backend polls for the layout it asked the operating system to switch to.
pub const LAYOUT_SWITCH_POLL_SECONDS: f64 = 0.01;
/// The finer step of the first moments after a layout request: a window takes the layout within a few milliseconds, and
/// a word converted as it is typed goes only once the layout is confirmed, so each step there is a delay the user sees.
/// A sleep this short is kept on Windows 10 1803 and later, where the standard library sleeps on a
/// high-resolution waitable timer.
pub const LAYOUT_SWITCH_FAST_POLL_SECONDS: f64 = 0.001;
/// How long after the request the layout is polled at the finer step; a window that has not taken it by then is busy,
/// and is asked at the usual step.
pub const LAYOUT_SWITCH_FAST_POLL_WINDOW_SECONDS: f64 = 0.03;
/// How long a layout asked of the focused control may take before the window in front is asked as well, once. A control
/// takes a request at once or not at all (the field of the Windows 11 file dialog took it at once, the dialog dropped
/// it); a window that has not shown the layout this long after its control was asked is asked itself.
pub const LAYOUT_SWITCH_WINDOW_FALLBACK_SECONDS: f64 = 0.08;
/// Windows 11 confirms the layout before its text service has it and loses keys sent at once: `клавиатура ` typed
/// right after the switch came out as `кла`, and whole after a Backspace burst and 30 ms, or after 100 ms (03.11.2026).
/// The Backspaces wait with the letters and go in their call (`Inner::inject_correction_inner`): sent before the pause,
/// they left the letters a call of their own, and Notepad of Windows 11 lost such letters.
pub const WINDOWS_LAYOUT_SETTLE_SECONDS: f64 = 0.05;
/// How long a window is given to take in each key event this program typed before a layout is asked of it, and the most
/// that is ever waited. A layout request is a posted message, and a window reads its posted messages before the keys
/// still waiting in its input queue: asked at once, the layout changed under keys already typed. In Notepad of Windows 10
/// a request posted right after forty keys left eight of them in their layout, one posted 80 ms later left them all
/// (about 1 ms an event; measured 12.11.2026); the allowance is five times that.
pub const WINDOWS_TYPED_EVENT_SETTLE_SECONDS: f64 = 0.005;
pub const WINDOWS_TYPED_SETTLE_MAX_SECONDS: f64 = 0.5;
/// How long a layout chosen in the tray menu waits for the window the user worked in to come back to the front with its
/// keyboard focus, before it is switched wherever the front is.
pub const WORK_WINDOW_RETURN_TIMEOUT_SECONDS: f64 = 1.0;
/// A modifier the Windows hook saw go down is checked against the keyboard when the next key comes this many
/// milliseconds later or in another window: its release may have gone where the hook does not reach (a UAC prompt, the
/// Ctrl+Alt+Del screen, an elevated window).
pub const MODIFIER_RECHECK_GAP_MS: i64 = 1000;
/// How many translations of a key the hook keeps (`Inner::translated`): every key, with and without Shift and Caps Lock, in
/// both layouts, is a few hundred; past this number the kept ones are forgotten and asked again.
pub const TRANSLATIONS_KEPT_MAX: usize = 4096;
/// How long `hold_input` waits for a key the hook is answering at that moment to reach the engine's queue. The hook
/// answers a key in tens of microseconds; a hook thread kept from the processor for longer than this is not waited for,
/// and the hold begins without that key, as every hold did before.
pub const KEY_IN_FLIGHT_WAIT_SECONDS: f64 = 0.005;
/// Step at which `hold_input` looks again for that key.
pub const KEY_IN_FLIGHT_POLL_SECONDS: f64 = 0.0005;
/// How long a correction waits for the key-up of a Ctrl, Alt or Win the hook has answered to reach the window
/// (`Inner::shortcut_keys_are_up`): until then the Backspaces would be shortcuts. Every hook of another program answers the
/// key in between, in 3 ms at the slowest tried; past this the key is taken as held and the text is left as it is.
pub const SHORTCUT_KEY_UP_WAIT_SECONDS: f64 = 0.5;
/// Step at which it looks again.
pub const SHORTCUT_KEY_UP_POLL_SECONDS: f64 = 0.001;
/// How long a held key that `SendInput` did not take is offered again, counted anew after each key it took, before the
/// keys still held are given up. A refusal that passes ("the input was already blocked by another thread", SendInput,
/// Microsoft Learn) then costs the user nothing; one that lasts is not waited out: typed later, the keys would land in
/// another window.
pub const HELD_KEY_RETRY_SECONDS: f64 = 0.25;
/// Step at which a held key that was not taken is offered again.
pub const HELD_KEY_RETRY_POLL_SECONDS: f64 = 0.01;
/// How long an Enter or Tab may stay withheld before the backend lets the keyboard go by itself. The engine gives a
/// withheld key up 2 s after it was pressed and types a correction within three waits for a layout
/// (`WINDOWS_LAYOUT_SWITCH_TIMEOUT_SECONDS`), so one withheld this long is one the engine never answered.
pub const WITHHELD_ACTION_MAX_MS: i64 = 10_000;
/// How long a hold the engine began for a correction counts as the engine's. A correction is typed within three waits
/// for a layout (`WINDOWS_LAYOUT_SWITCH_TIMEOUT_SECONDS`) and the retries of its held keys; a hold this old is one a
/// failed engine left behind, and the job that gives the keyboard back no longer leaves the held keys to it.
pub const ENGINE_HOLD_MAX_MS: i64 = 10_000;
/// How long a hold may last with nobody at work to end it: no Enter or Tab withheld for the engine (which has its own
/// bound, `WITHHELD_ACTION_MAX_MS`) and no engine typing a correction (`ENGINE_HOLD_MAX_MS`). The job that types owed
/// key-ups ends the hold begun for it as soon as the engine has done typing; a hold this old was left behind, by a job
/// or an engine that failed, and the next key of the user's has the keyboard given back.
pub const UNOWNED_HOLD_MAX_MS: i64 = 10_000;
/// How long `start()` waits for the keyboard hook to confirm it runs.
pub const KEYBOARD_LISTENER_START_TIMEOUT_SECONDS: f64 = 5.0;
/// How often a program that found no English or no Russian layout looks whether Windows has them now.
pub const LAYOUTS_LOOK_INTERVAL_MS: u32 = 2_000;
/// How long `stop()` waits for the keyboard hook's thread to finish.
pub const KEYBOARD_LISTENER_STOP_TIMEOUT_SECONDS: f64 = 2.0;
/// Milliseconds UI Automation may take to reach a provider and to finish one request.
pub const UIA_CONNECTION_TIMEOUT_MS: u32 = 200;
pub const UIA_TRANSACTION_TIMEOUT_MS: u32 = 200;
/// How long an input time no hook got may wait before it counts as passing them with no later hook event either: a hook
/// thread kept from the processor got its keys at most 4.8 s late in VM runs under CPU load, while a program in front
/// that reads the keyboard as raw input and has a keyboard hook of its own keeps every keyboard hook silent for good.
pub const HOOK_SILENCE_MS: i64 = 10_000;
/// How many input times `GetLastInputInfo` must have moved through for input to count as kept from the hooks. A single
/// such input followed by events the hooks got is no program keeping keys away: inputs no hook got also came in Explorer,
/// Task Manager and `KeySwitch`'s own window, in the middle of words the hook saw typed.
pub const UNSEEN_INPUT_MIN_TIMES: usize = 3;
/// The selection hotkeys copy the selection where UI Automation cannot read it: the clipboard has this long to change,
/// to open for reading and to take the user's own data back. A copy that has not arrived by then is taken for no
/// selection, and the clipboard is left as it was.
pub const SELECTION_CLIPBOARD_TIMEOUT_SECONDS: f64 = 1.0;
/// Step at which the clipboard is looked at again while it has not changed or another program holds it open.
pub const SELECTION_CLIPBOARD_POLL_SECONDS: f64 = 0.02;
/// A selection hotkey's result pasted on Windows (`SLOW_INPUT_FIELD_CLASSES)`: the field takes the text when it handles
/// Ctrl+V, and the user's clipboard comes back once UI Automation shows the result selected, or after this long.
pub const SELECTION_PASTE_CONFIRM_SECONDS: f64 = 1.0;
/// The longest pause `applications.remote_key_interval_ms` sets after each key typed into a remote-control window; a
/// longer one is taken as this. At it a twelve-letter word with its boundary (26 keys) takes 1.3 s, and the keys of a
/// correction stay within the bounds of a hold (`ENGINE_HOLD_MAX_MS`, `WITHHELD_ACTION_MAX_MS`) up to 200 keys.
pub const REMOTE_KEY_INTERVAL_MAX_MS: i64 = 50;
/// How long the text of an abbreviation stays on the clipboard after its Ctrl+V before the user's clipboard comes back.
/// Nobody says when the window has read it, and one that reads it after the clipboard came back pastes the user's own
/// text. Espanso waits 300 ms by default (`restore_clipboard_delay`, espanso.org/docs/configuration/options); half a
/// second leaves room for a busy window.
pub const TEXT_EXPANSION_PASTE_SETTLE_SECONDS: f64 = 0.5;
/// The most keys the text of an abbreviation may take in a window that sends the keys on to another computer, where they
/// go one to a call (`typing_pace`): its Backspaces, its characters and the keys typed again after it. At the longest
/// pause (`REMOTE_KEY_INTERVAL_MAX_MS`) that is 8 s, within the bounds of a hold (`ENGINE_HOLD_MAX_MS`).
pub const TEXT_EXPANSION_REMOTE_MAX_KEYS: usize = 160;
/// How long a field that handles keys late (`SLOW_INPUT_FIELD_CLASSES`) has to show the abbreviation and the keys after it
/// before the caret, on top of `SLOW_FIELD_WAIT_PER_KEY_SECONDS` for each of their characters. Notepad of Windows 11
/// with its spell check on handles a key sent right after the user's typing 35–40 ms late (a virtual machine,
/// 04.12.2026); at the longest abbreviation (`SNIPPET_TRIGGER_MAX_CHARACTERS`, 64) with its boundary the wait stays under
/// 5 s, within the bounds of a hold (`ENGINE_HOLD_MAX_MS`).
pub const SLOW_FIELD_WAIT_SECONDS: f64 = 0.5;
pub const SLOW_FIELD_WAIT_PER_KEY_SECONDS: f64 = 0.06;
/// Step at which such a field is read again while it does not show them.
pub const SLOW_FIELD_POLL_SECONDS: f64 = 0.02;
/// The longest text, in UTF-16 units, of a field that handles keys late in which an abbreviation is replaced. Each reading
/// copies the whole document (`WM_GETTEXT`), and a Rich Edit field gives at most "64K" so (its documentation sends a
/// longer text to `EM_STREAMOUT`): 64 KiB of UTF-16, the smaller of the two ways to read that, and one copy every
/// `SLOW_FIELD_POLL_SECONDS` stays small.
pub const SLOW_FIELD_MAX_TEXT_UNITS: usize = 32_768;
/// How long each answer of a field about its text and selection is waited for; a field busy longer is read again.
pub const FIELD_TEXT_TIMEOUT_MS: u32 = 100;
/// How long a field has to take a message that selects or puts in text (`EM_SETSEL`, `EM_REPLACESEL`).
pub const FIELD_MESSAGE_TIMEOUT_MS: u32 = 1000;

// -------------------------------------------------------------------------------------------------- constants/text.py

/// Characters a platform field reader reads after the caret; the before side is bounded by
/// `FIELD_CONTEXT_MAX_CHARACTERS`, a different limit.
pub const FIELD_AFTER_CARET_MAX_CHARACTERS: i32 = 128;
/// How much text a range that ends at the caret is asked for, in UTF-16 units (`windows_context::text_to_the_caret`): twice the characters it
/// reaches back over, since a line break and an emoji take two, and where that is cut, once more this much.
pub const FIELD_BEFORE_CARET_UNITS: [i32; 2] = [1024, 16_384];
/// The longest selection a selection hotkey changes (layout, case, transliteration). The replacement is typed key by
/// key, so the bound keeps one press of the hotkey within a moment of typing, and it bounds the read too: UI Automation
/// and the clipboard hand over no more than one character past it.
pub const SELECTION_COMMAND_MAX_CHARACTERS: usize = 1000;
/// The most bytes of the user's clipboard a selection hotkey keeps to put back after borrowing it; a bigger clipboard
/// is not borrowed.
pub const CLIPBOARD_SNAPSHOT_MAX_BYTES: usize = 64 * BYTES_PER_MEBIBYTE;

// ------------------------------------------------------------------------------------------------- constants/units.py

pub const MILLISECONDS_PER_SECOND: f64 = 1000.0;
pub const BYTES_PER_MEBIBYTE: usize = 1024 * 1024;

// ------------------------------------------------------------------------------------------------- constants/macos.py

/// A UTF-16 code unit is two bytes.
pub const UTF16_CODE_UNIT_BYTES: usize = 2;

// ----------------------------------------------------------------------------------------------- constants/windows.py

/// Win32 primary language ids of the two supported layouts.
pub const LANG_ENGLISH: i64 = 0x09;
pub const LANG_RUSSIAN: i64 = 0x19;
/// The keyboards «США» and «Русская» themselves, the high word of a layout: Windows adds either to any language, and the
/// low word names that language. «США» added to «Русский» is 0x04090419 (a probe on Windows 11 26100, 30.12.2026).
pub const KEYBOARD_US: i64 = 0x0409;
pub const KEYBOARD_RUSSIAN: i64 = 0x0419;
/// The key that tells the letters of a layout apart: `f` on the Latin ones, `а` on the Russian ones.
pub const VK_F: u32 = 0x46;
pub const SCAN_CODE_F: u32 = 0x21;
pub const NO_ENGLISH_LAYOUT: &str = "В Windows нет английской раскладки, поэтому KeySwitch не исправляет слова. Добавьте её в параметрах Windows, \
    раздел «Время и язык». KeySwitch начнёт работать сам.";
pub const NO_RUSSIAN_LAYOUT: &str = "В Windows нет русской раскладки, поэтому KeySwitch не исправляет слова. Добавьте её в параметрах Windows, \
    раздел «Время и язык». KeySwitch начнёт работать сам.";
/// LOWORD(hkl) & PRIMARYLANGID(lgid), the Win32 macros `primary_language` inlines.
pub const LOWORD_MASK: i64 = 0xFFFF;
pub const PRIMARY_LANGID_MASK: i64 = 0x03FF;
/// The low 32 bits of an HKL, for display, and of a tick count; HKL is pointer-sized but only the low word carries the
/// language id and the high word the layout id.
pub const DWORD_MASK: i64 = 0xFFFF_FFFF;
/// The key and pointer event times the hook thread keeps for the check of input it never got (`take_unseen_input)`: about
/// four seconds of a mouse reporting a thousand times a second, eight checks of the engine's timer.
pub const HOOK_INPUT_TIMES_KEPT: usize = 4096;
pub const VK_BACK: u32 = 0x08;
pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_SHIFT: u32 = 0x10;
pub const VK_CONTROL: u32 = 0x11;
pub const VK_MENU: u32 = 0x12;
pub const VK_PAUSE: u32 = 0x13;
pub const VK_CAPITAL: u32 = 0x14;
pub const VK_ESCAPE: u32 = 0x1B;
/// The keys besides F1 to F24 that neither type nor edit nor move the caret: a hotkey of one of them alone takes nothing from the text.
pub const HOTKEYS_OF_ONE_KEY: [u32; 3] = [VK_PAUSE, VK_INSERT, VK_SCROLL];
/// With Alt these turn to another window, close the one in front or open its menu: chords of Windows itself.
pub const CHORDS_OF_WINDOWS_WITH_ALT: [u32; 4] = [VK_TAB, VK_ESCAPE, VK_SPACE, VK_F4];
/// Ctrl+Pause comes as this key, and a hotkey written `Ctrl+Pause` fires on it (`HOTKEY_KEY_ALIASES`).
pub const VK_CANCEL: u32 = 0x03;
pub const VK_SPACE: u32 = 0x20;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_NEXT: u32 = 0x22;
pub const VK_END: u32 = 0x23;
pub const VK_HOME: u32 = 0x24;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_INSERT: u32 = 0x2D;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_LWIN: u32 = 0x5B;
pub const VK_RWIN: u32 = 0x5C;
pub const VK_LSHIFT: u32 = 0xA0;
pub const VK_RSHIFT: u32 = 0xA1;
/// The scan codes of the two Shift keys (set 1), as a keyboard sends them: KeySwitch types its own Shift so, and lets go the
/// one the user holds by its own code.
pub const SCAN_CODE_LEFT_SHIFT: u32 = 0x2A;
pub const SCAN_CODE_RIGHT_SHIFT: u32 = 0x36;
pub const VK_NUMLOCK: u32 = 0x90;
/// The slash of the numeric keypad and its name as a key (`key_name`). It has the scan code of the main slash key and
/// the extended flag to tell them apart; it types a slash in every layout, the main key a full stop in the Russian one.
pub const VK_DIVIDE: u32 = 0x6F;
pub const KEYPAD_SLASH_KEY_NAME: &str = "VK_6F";
/// The keys whose scan code, as the hook reports it, names another key to `SendInput`, so a key held back is typed again
/// by its virtual key with the scan code beside it. Pause comes as 0x45, the code of Num Lock; Num Lock and the right
/// Shift come with the extended flag, and with it `SendInput` finds no key for their codes. On Windows 10 (19045), by a
/// probe that injected each and read what a hook was told: 0x45 by scan code arrived as Num Lock and switched it, 0x45
/// and 0x36 with the extended flag arrived as no key at all, each of the three sent by its virtual key arrived as itself
/// with its scan code, and 0x36 by scan code without the flag arrived as the right Shift (12.11.2026).
pub const KEYS_TYPED_BY_VIRTUAL_KEY: [u32; 3] = [VK_PAUSE, VK_NUMLOCK, VK_RSHIFT];
pub const VK_LCONTROL: u32 = 0xA2;
pub const VK_RCONTROL: u32 = 0xA3;
pub const VK_LMENU: u32 = 0xA4;
pub const VK_RMENU: u32 = 0xA5;
// Punctuation keys of the US layout; named after the X11 keysyms so the log reads the same on both platforms instead of
// showing "VK_BC" for a comma.
pub const VK_OEM_1: u32 = 0xBA;
pub const VK_OEM_PLUS: u32 = 0xBB;
pub const VK_OEM_COMMA: u32 = 0xBC;
pub const VK_OEM_MINUS: u32 = 0xBD;
pub const VK_OEM_PERIOD: u32 = 0xBE;
pub const VK_OEM_2: u32 = 0xBF;
pub const VK_OEM_3: u32 = 0xC0;
pub const VK_OEM_4: u32 = 0xDB;
pub const VK_OEM_5: u32 = 0xDC;
pub const VK_OEM_6: u32 = 0xDD;
pub const VK_OEM_7: u32 = 0xDE;
/// A key event that carries a Unicode character in its scan code field (`SendInput` with `KEYEVENTF_UNICODE)`: remote
/// control and on-screen keyboards type with it.
pub const VK_PACKET: u32 = 0xE7;
/// A virtual key that types nothing ("Unassigned", Virtual-Key Codes, Microsoft Learn), pressed while Alt or Win is held
/// under a hotkey key `KeySwitch` keeps from the window: the window then sees a key between that modifier's press and its
/// release, which would otherwise open its menu bar (the Start menu for Win). `AutoHotkey` calls such a key the menu mask
/// key (`A_MenuMaskKey`) and names vkE8 as a good choice.
pub const VK_MENU_MASK: u32 = 0xE8;
// Alphanumeric keys: winuser.h defines no VK_0.. VK_9 / VK_A.. VK_Z constants because their values equal the ASCII
// digits and upper-case letters.
pub const VK_0: u32 = 0x30;
pub const VK_9: u32 = 0x39;
pub const VK_A: u32 = 0x41;
pub const VK_V: u32 = 0x56;
pub const VK_Z: u32 = 0x5A;
/// Scroll Lock, whose name a hotkey can use (Punto Switcher transliterates the selection with Alt+Scroll Lock).
pub const VK_SCROLL: u32 = 0x91;
/// The function keys run from F1 to F24 without a gap; the backend names them as X11 does (`F9`).
pub const VK_F1: u32 = 0x70;
pub const VK_F4: u32 = 0x73;
pub const VK_F24: u32 = 0x87;
/// The largest virtual-key code.
pub const VK_LAST: u32 = 0xFF;
/// UI Automation `TextPattern` id. `GetCurrentPattern` answers `S_OK` with a null pointer when the element does not support
/// it: a field without text is an ordinary answer.
pub const UIA_TEXT_PATTERN_ID: i32 = 10014;
/// `UIA_ProcessIdPropertyId`, `UIA_IsPasswordPropertyId` and `UIA_AutomationIdPropertyId` (Property Identifiers,
/// UIAutomationClient.h): what the field reader asks of the focused element, fetched with it in one request.
pub const UIA_PROCESS_ID_PROPERTY_ID: i32 = 30002;
pub const UIA_IS_PASSWORD_PROPERTY_ID: i32 = 30019;
pub const UIA_AUTOMATION_ID_PROPERTY_ID: i32 = 30011;
/// `UIA_HasKeyboardFocusPropertyId` and `UIA_FrameworkIdPropertyId` (UIAutomationClient.h): whether an element has the
/// keyboard focus, and the UI framework that made it.
pub const UIA_HAS_KEYBOARD_FOCUS_PROPERTY_ID: i32 = 30008;
pub const UIA_FRAMEWORK_ID_PROPERTY_ID: i32 = 30024;
/// `UIA_NativeWindowHandlePropertyId` (UIAutomationClient.h): the window an element is, none for one drawn inside a
/// window.
pub const UIA_NATIVE_WINDOW_HANDLE_PROPERTY_ID: i32 = 30020;
/// `UIA_E_ELEMENTNOTAVAILABLE` (UIAutomationCoreApi.h): the element is gone, as a field destroyed since it was found.
pub const UIA_E_ELEMENT_NOT_AVAILABLE: u32 = 0x8004_0201;
/// The frameworks whose element says truly whether it still has the keyboard focus, so that the field reader takes the
/// element it read before without looking the focus up again: a classic window's edit control (`Win32`: Notepad, a rich
/// edit) and a Windows Forms one (`WinForm`), each a window of its own (`Focused::window`). In 2320 checks after moves of
/// the focus in a VM (Tab and clicks between fields, another program, an element destroyed, a field turned into a
/// password field) the check never took a field that had lost the focus for one that had it. Chromium (`Chrome`: Edge,
/// Electron) answers whether an element is focused within its page: after Ctrl+L into the address bar, a switch of tab or
/// the focus moved into DevTools, the field left behind still said it had the focus (21.11.2026), so it is looked up
/// every time, as is any element drawn inside a window, whatever its framework says.
pub const UIA_FOCUS_TRUSTED_FRAMEWORKS: [&str; 2] = ["Win32", "WinForm"];
/// The framework whose `GetText` joins the blocks of a page (Firefox): the text of two paragraphs comes without a break
/// between them, and only a `<br>` gives one (`UiaTextRange::GetText` appends the text of the leaves one to another). It
/// does tell where a paragraph begins (`TextUnit_Paragraph`).
pub const UIA_JOINED_BLOCKS_FRAMEWORK: &str = "Gecko";
/// How many line breaks before the caret are put back in such a field: the engine reads the line typed on and the one
/// above it.
pub const FIELD_BREAKS_BEFORE_CARET: usize = 4;
/// `TextPatternRangeEndpoint_Start` and _End, `TextUnit_Character` and `TextUnit_Paragraph` (UIAutomationClient.h).
pub const ENDPOINT_START: i32 = 0;
pub const ENDPOINT_END: i32 = 1;
pub const UNIT_CHARACTER: i32 = 0;
pub const UNIT_PARAGRAPH: i32 = 4;
/// `CoCreateInstance`'s context in comtypes: an in-process or a local server.
pub const CLSCTX_SERVER: u32 = 5;
/// What a browser's text range reports in place of an embedded object, and as the whole text of an empty input (Edge):
/// a placeholder, never typed text.
pub const UIA_EMBEDDED_OBJECT_CHARACTER: char = '\u{FFFC}';
/// `UIA_IsReadOnlyAttributeId` (`VT_BOOL`), asked of a selection before a selection hotkey types over it: text that says it
/// is read-only is left alone (Text Attribute Identifiers, UIAutomationClient.h).
pub const UIA_IS_READ_ONLY_ATTRIBUTE_ID: i32 = 40015;
/// `UIA_EditControlTypeId` (Control Type Identifiers, UIAutomationClient.h): a focused element of this type is a field the
/// user types into, which lets the selection hotkeys copy its selection where it has no text pattern.
pub const UIA_EDIT_CONTROL_TYPE_ID: i32 = 50004;
/// The window classes of the console host and of Windows Terminal (`CONSOLE_WINDOW_CLASS` in
/// src/interactivity/win32/window.cpp and `XAML_HOSTING_WINDOW_CLASS_NAME` in src/cascadia/WindowsTerminal/IslandWindow.cpp
/// of microsoft/terminal). Typing does not replace text selected in a console, and Ctrl+C there stops the running
/// program when nothing is selected, so the selection hotkeys stay out of them.
pub const CONSOLE_WINDOW_CLASSES: [&str; 2] = ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"];
/// Terminals with a window of their own, which `CONSOLE_WINDOW_CLASSES` do not catch: they paste with Shift+Insert, and
/// Ctrl+V goes to the program in them as a key. PuTTY, PuTTYtel and pterm name their window class after themselves, with
/// `.ansi` after the name for a window without Unicode (`terminal_window_class_w` and `terminal_window_class_a` in
/// windows/window.c, the names in windows/CMakeLists.txt, PuTTY 0.85), and paste with Shift-Ins (section 3.1.1 of the
/// PuTTY manual).
pub const PUTTY_WINDOW_CLASSES: [&str; 6] = ["PuTTY", "PuTTY.ansi", "PuTTYtel", "PuTTYtel.ansi", "pterm", "pterm.ansi"];
/// mintty (the terminal of Git for Windows, Cygwin and MSYS2) names its window class `mintty`, `mintty_<N>` with tabs
/// kept in sync above level 1 and `mintty-<process id>` for a window that starts tabs of its own (src/winmain.c and
/// docs/mintty.1 of mintty, where Shift+Ins pastes); a class the user gives it (`--class`) is not known.
pub const MINTTY_WINDOW_CLASS: &str = "mintty";
pub const MINTTY_SYNC_CLASS_PREFIX: &str = "mintty_";
pub const MINTTY_TABS_CLASS_PREFIX: &str = "mintty-";
/// The field of Notepad of Windows 11. Its text service takes keys sent in one burst asynchronously and loses some when
/// they replace a selection: `привет мир` typed over one came out as `привет `, and pasted it was whole. A selection
/// hotkey pastes its result there (`WindowsBackend::pasted_selection`), and the text of an abbreviation goes there by the
/// field's own messages (`WindowsBackend::replace_in_slow_field`).
pub const SLOW_INPUT_FIELD_CLASSES: [&str; 1] = ["RichEditD2DPT"];
/// The programs whose window sends the keys typed into it on to another computer: remote control (TeamViewer, AnyDesk,
/// RustDesk, Parsec, the VNC viewers of RealVNC, TigerVNC, UltraVNC and TightVNC), Remote Desktop (`mstsc`, and `msrdc`
/// of the Remote Desktop app), and the consoles of virtual machines (Hyper-V's `vmconnect`, VirtualBox, VMware
/// Workstation and Player). A correction typed into such a window in one `SendInput` call reached a Linux desktop
/// controlled through TeamViewer with letters lost and a later one repeated; there it goes key by key, with the pause of
/// `applications.remote_key_interval_ms` after each key (`typing_pace` in `windows_backend`). Matched as the user's excluded
/// programs are: the process name of the window in front, casefolded, contains one of these.
pub const REMOTE_INPUT_APPLICATIONS: [&str; 12] = [
    "teamviewer",
    "anydesk",
    "rustdesk",
    "parsec",
    "vncviewer",
    "tvnviewer",
    "mstsc",
    "msrdc",
    "vmconnect",
    "virtualbox",
    "vmware",
    "vmplayer",
];
/// The top-level window of Chrome, Edge and every Electron program. Chromium builds its accessibility tree the first time
/// a program asks; until it is there, UI Automation answers for the window and not for the field in it, so the first
/// selection hotkey in such a window found no field and the next one worked.
pub const CHROMIUM_WINDOW_CLASS: &str = "Chrome_WidgetWin_1";
/// How long a selection hotkey waits for that tree, and how often it asks.
pub const SELECTION_ACCESSIBILITY_WAIT_SECONDS: f64 = 1.5;
pub const SELECTION_ACCESSIBILITY_POLL_SECONDS: f64 = 0.1;
/// The shell's taskbars, on the main monitor and on the others, and the flyouts of the hidden notification icons of
/// Windows 10 and of Windows 11 22H2 and later (`IsSystemClass` in src/modules/GrabAndMove/GrabAndMove/main.cpp of
/// microsoft/PowerToys). A click on the tray icon brings them to the front, and what the user types in is not there: a
/// layout chosen in the tray menu goes past them to the window the user worked in.
pub const SHELL_TRAY_WINDOW_CLASSES: [&str; 4] =
    ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland"];
/// "The maximum length for lpszClassName is 256" (WNDCLASSW): `GetClassNameW` needs no longer buffer than this and its
/// terminating zero.
pub const WINDOW_CLASS_NAME_MAX_CHARACTERS: usize = 256;
/// Clipboard formats (Standard Clipboard Formats, winuser.h). `CF_UNICODETEXT` is what a selection copies as.
pub const CF_UNICODETEXT: u32 = 13;
pub const CF_BITMAP: u32 = 2;
pub const CF_METAFILEPICT: u32 = 3;
pub const CF_PALETTE: u32 = 9;
pub const CF_DIB: u32 = 8;
pub const CF_ENHMETAFILE: u32 = 14;
pub const CF_DIBV5: u32 = 17;
pub const CF_OWNERDISPLAY: u32 = 0x0080;
pub const CF_DSPBITMAP: u32 = 0x0082;
pub const CF_DSPMETAFILEPICT: u32 = 0x0083;
pub const CF_DSPENHMETAFILE: u32 = 0x008E;
pub const CF_PRIVATEFIRST: u32 = 0x0200;
pub const CF_PRIVATELAST: u32 = 0x02FF;
/// Formats whose data is a GDI object or a handle the owner frees, not a block of memory: their bytes cannot be kept and
/// put back. A bitmap and its palette come back by themselves from a DIB kept beside them (Synthesized Clipboard
/// Formats); anything else of this kind makes the clipboard one the selection hotkeys do not borrow.
pub const CLIPBOARD_HANDLE_FORMATS: [u32; 8] = [
    CF_BITMAP,
    CF_METAFILEPICT,
    CF_PALETTE,
    CF_ENHMETAFILE,
    CF_OWNERDISPLAY,
    CF_DSPBITMAP,
    CF_DSPMETAFILEPICT,
    CF_DSPENHMETAFILE,
];
pub const CLIPBOARD_FORMATS_SYNTHESIZED_FROM_DIB: [u32; 2] = [CF_BITMAP, CF_PALETTE];
pub const CLIPBOARD_DIB_FORMATS: [u32; 2] = [CF_DIB, CF_DIBV5];
/// The registered format whose DWORD zero keeps a clipboard item out of the clipboard history: the user's own data put
/// back after a copy is no new item (Cloud Clipboard and Clipboard History Formats).
pub const CLIPBOARD_HISTORY_FORMAT_NAME: &str = "CanIncludeInClipboardHistory";
/// `GlobalAlloc` flag the clipboard requires of the memory `SetClipboardData` takes.
pub const GMEM_MOVEABLE: u32 = 0x0002;
pub const ERROR_ALREADY_EXISTS: u32 = 183;
pub const SW_RESTORE: i32 = 9;
pub const WH_KEYBOARD_LL: i32 = 13;
pub const WH_MOUSE_LL: i32 = 14;
pub const HC_ACTION: i32 = 0;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_QUIT: u32 = 0x0012;
pub const WM_USER: u32 = 0x0400;
/// The first message number a program keeps for its own windows (`WM_APP`, winuser.h).
pub const WM_APP: u32 = 0x8000;
/// What the shell sends the settings window for a mouse event on the tray icon (the icon's callback message); the live
/// test sends it as the shell does.
pub const WM_TRAY: u32 = WM_APP + 2;
pub const WM_INPUTLANGCHANGEREQUEST: u32 = 0x0050;
/// The messages that read a field's text and selection and put text into it (winuser.h): numbers below `WM_USER`, which
/// Windows marshals to the window of another process ("The system only does marshalling for system messages (those in
/// the range 0 to (WM_USER-1))", `SendMessage` on Microsoft Learn).
pub const WM_GETTEXT: u32 = 0x000D;
pub const WM_GETTEXTLENGTH: u32 = 0x000E;
pub const EM_GETSEL: u32 = 0x00B0;
pub const EM_SETSEL: u32 = 0x00B1;
pub const EM_REPLACESEL: u32 = 0x00C2;
/// The class of the window of Scintilla, the editor of Notepad++, Notepad4 and other programs. It has no accessibility
/// interface on Windows (nothing in win32/ScintillaWin.cxx answers `WM_GETOBJECT`), so UI Automation finds a pane without
/// text there; it answers messages of its own (Scintilla.h, scintilla.org/ScintillaDoc.html). Those below take and give
/// numbers alone, which reach the window of another process as they are; its messages with a text take an address in its
/// own process.
pub const SCINTILLA_WINDOW_CLASS: &str = "Scintilla";
pub const SCI_GETLENGTH: u32 = 2006;
pub const SCI_GETCHARAT: u32 = 2007;
pub const SCI_GETCODEPAGE: u32 = 2137;
pub const SCI_GETREADONLY: u32 = 2140;
pub const SCI_GETSELECTIONSTART: u32 = 2143;
pub const SCI_GETSELECTIONEND: u32 = 2145;
pub const SCI_GETSELECTIONS: u32 = 2570;
/// Takes the end of the selection the caret stands at, then the other one.
pub const SCI_SETSELECTION: u32 = 2572;
pub const SCI_GETSELECTIONEMPTY: u32 = 2650;
/// The bytes of a selection read from Scintilla at most: those of one character past `SELECTION_COMMAND_MAX_CHARACTERS`,
/// so that a longer selection is told apart, each of four bytes, the longest in UTF-8.
pub const SCINTILLA_SELECTION_MAX_BYTES: usize = 4 * (SELECTION_COMMAND_MAX_CHARACTERS + 1);
/// The bytes of the longest line break, CR-LF.
pub const LINE_BREAK_MAX_BYTES: usize = 2;
/// What the log names a selection read by the messages of Scintilla.
pub const SOURCE_SCINTILLA: &str = "scintilla";
/// `SendMessageTimeout` returns at once for a window that does not answer at all (winuser.h).
pub const SMTO_ABORTIFHUNG: u32 = 0x0002;
pub const PM_NOREMOVE: u32 = 0x0000;
// Mouse messages; a button press invalidates the caret position. Observed only, never suppressed (see
// run_keyboard_hook's mouse_callback).
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_XBUTTONDOWN: u32 = 0x020B;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_MOUSEHWHEEL: u32 = 0x020E;
pub const LLKHF_EXTENDED: u32 = 0x01;
pub const LLKHF_INJECTED: u32 = 0x10;
pub const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
pub const KEYEVENTF_KEYUP: u32 = 0x0002;
pub const KEYEVENTF_UNICODE: u32 = 0x0004;
pub const KEYEVENTF_SCANCODE: u32 = 0x0008;
pub const INPUT_KEYBOARD: u32 = 1;
pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
// dwExtraInfo marks on the keys KeySwitch sends itself (synthetic) and replays; a replay of a key another program
// injected carries its own mark, so it is still known as injected.
pub const KEYSWITCH_EXTRA_INFO: usize = 0x4B53_5743;
pub const KEYSWITCH_REPLAY_INFO: usize = 0x4B53_5752;
pub const KEYSWITCH_FOREIGN_REPLAY_INFO: usize = 0x4B53_5746;
pub const GA_ROOT: u32 = 2;
pub const GWL_EXSTYLE: i32 = -20;
pub const WS_EX_TOOLWINDOW: i32 = 0x0000_0080;
pub const WS_EX_NOACTIVATE: i32 = 0x0800_0000;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_FRAMECHANGED: u32 = 0x0020;
/// A pointer to a 256-byte array holding one keyboard-state byte per virtual key (`ToUnicodeEx`'s lpKeyState /
/// `GetKeyboardState`). High bit set means down.
pub const KEYBOARD_STATE_ARRAY_SIZE: usize = 256;
pub const VK_STATE_DOWN_BIT: u8 = 0x80;
/// `GetAsyncKeyState` sets the most significant bit of its SHORT while the key is down.
pub const ASYNC_KEY_DOWN_BIT: i32 = 0x8000;
/// `SetThreadPriority`: one step above the normal priority of the process.
pub const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
pub const VIRTUAL_KEY_BYTE_MASK: u32 = 0xFF;
/// `VkKeyScanExW` when no key of the layout types the character: "both the low-order and high-order bytes contain –1".
pub const VK_KEY_SCAN_NOT_FOUND: i16 = -1;
/// `VkKeyScanExW` gives the virtual key in its low byte and the shift state in its high byte.
pub const VK_KEY_SCAN_SHIFT_STATE_OFFSET: u32 = 8;
/// The shift states of `VkKeyScanExW`'s high byte a key may be typed again in: none, and Shift alone (1). Ctrl (2) and
/// Alt (4), and the right Alt that is both, would make a shortcut of the key.
pub const VK_KEY_SCAN_UNSHIFTED: u32 = 0;
pub const VK_KEY_SCAN_SHIFT: u32 = 1;
/// `MapVirtualKeyExW`'s `MAPVK_VK_TO_VSC`: the scan code of a virtual key; 0 when there is none.
pub const MAPVK_VK_TO_VSC: u32 = 0;
pub const TRANSLATED_TEXT_BUFFER_CHARACTERS: usize = 8;
/// `ToUnicodeEx` wFlags bit 2 (Windows 10 1607+): keyboard state is not changed.
pub const TO_UNICODE_KEEP_KEYBOARD_STATE_FLAG: u32 = 0x04;
/// `QueryFullProcessImageNameW`'s output buffer, in wide characters.
pub const PROCESS_IMAGE_NAME_BUFFER_CHARACTERS: usize = 32768;
/// StartupApproved\Run's first byte: 0x02 and 0x06 mean enabled, anything else (0x03 from Task Manager, 0x01 from older
/// builds) means the value is skipped.
pub const STARTUP_APPROVAL_ENABLED_BYTES: [u8; 2] = [0x02, 0x06];
pub const SHIFT_KEYS: [u32; 3] = [VK_SHIFT, VK_LSHIFT, VK_RSHIFT];
pub const CONTROL_KEYS: [u32; 3] = [VK_CONTROL, VK_LCONTROL, VK_RCONTROL];
pub const ALT_KEYS: [u32; 3] = [VK_MENU, VK_LMENU, VK_RMENU];
pub const SUPER_KEYS: [u32; 2] = [VK_LWIN, VK_RWIN];
/// `SHIFT_KEYS`, `CONTROL_KEYS`, `ALT_KEYS` and `SUPER_KEYS` together, in ascending order: the log names forgotten modifiers
/// in this order.
pub const MODIFIER_KEYS: [u32; 11] = [
    VK_SHIFT,
    VK_CONTROL,
    VK_MENU,
    VK_LWIN,
    VK_RWIN,
    VK_LSHIFT,
    VK_RSHIFT,
    VK_LCONTROL,
    VK_RCONTROL,
    VK_LMENU,
    VK_RMENU,
];
/// The modifiers an Enter may be pressed with and still be kept back (`InputBackend::kept_enter_modifiers`), each with
/// the key `complete_action` types around the Enter where the modifier is up by then and the keys that hold it down: Ctrl
/// and Shift. An Enter with Alt or Win goes on to the window as it is pressed.
pub const KEPT_ENTER_CHORD_KEYS: [(u32, u32, [u32; 3]); 2] =
    [(ks_backend::constants::CONTROL_MASK, VK_CONTROL, CONTROL_KEYS), (ks_backend::constants::SHIFT_MASK, VK_SHIFT, SHIFT_KEYS)];
/// Not the wheel: a scroll moves the view, not the caret. Reported as a click it discarded the word being typed and the
/// words before it, 141 times a minute while a page was scrolled.
pub const POINTER_INVALIDATING_MESSAGES: [u32; 4] = [WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN, WM_XBUTTONDOWN];
/// The wheel, both ways: reported only as a turn, which ends a lone press of the layout switch key (Ctrl+wheel zooms,
/// Shift+wheel scrolls sideways).
pub const WHEEL_MESSAGES: [u32; 2] = [WM_MOUSEWHEEL, WM_MOUSEHWHEEL];

// ---------------------------------------------------------------------------- windows_registry.py, windows_instance_native.py

pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Task Manager's Startup tab and Settings -> Apps -> Startup keep one approval value per Run entry here; a value marked
/// disabled is skipped at logon however often Run is rewritten.
pub const STARTUP_APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// The policy «Do not process the legacy run list» (`Logon.admx` of Windows): while its number is not zero for the user or for the
/// computer, Windows starts nothing from `RUN_KEY` of the user, and the Startup folder works on (seen on Windows 11 26100).
pub const EXPLORER_POLICIES_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
pub const IGNORED_RUN_LIST_VALUE: &str = "DisableCurrentUserRun";
/// The compatibility marks of a program, under its full path: of the user, and of every user of the computer. One marked to run as
/// administrator is not started at the logon: Windows would have to ask for it, and passes it over without a word.
pub const COMPATIBILITY_LAYERS_KEY: &str = r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";
pub const RUN_AS_ADMINISTRATOR_LAYER: &str = "RUNASADMIN";
/// The switch of UAC: 0 while it is off.
pub const SYSTEM_POLICIES_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\System";
pub const UAC_VALUE: &str = "EnableLUA";
pub const APP_PATHS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths";
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
/// The entry of `KeySwitch` there (`AppId` of KeySwitch.iss), and its value with the folder the installer updates.
pub const INSTALLED_COPY_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{8E630D23-C19A-4B31-9D59-0F75F925BB95}_is1";
pub const INSTALLED_COPY_FOLDER_VALUE: &str = "Inno Setup: App Path";
/// The user's light or dark mode for apps, where the darkdetect library reads it.
pub const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
pub const APPS_USE_LIGHT_THEME_VALUE: &str = "AppsUseLightTheme";
/// Settings -> Personalization -> Colors -> Transparency effects: 1 on, 0 off. Microsoft documents no such value; the
/// switch was seen writing it on Windows 11 build 26200, and Windows then tells every window `WM_SETTINGCHANGE` with
/// "ImmersiveColorSet".
pub const ENABLE_TRANSPARENCY_VALUE: &str = "EnableTransparency";
/// Settings -> Personalization -> Colors -> Accent color, a COLORREF. Microsoft documents no such value either: it was the
/// colour `UISettings.GetColorValue` gives as the accent one on Windows 10 build 19045 and Windows 11 build 26200, and
/// Windows tells of its change as it does of the transparency effects'.
pub const DWM_KEY: &str = r"Software\Microsoft\Windows\DWM";
pub const ACCENT_COLOR_VALUE: &str = "AccentColor";
/// "Key name: 255 characters" (Registry element size limits, Microsoft Learn), and the terminating zero.
pub const REGISTRY_KEY_NAME_BUFFER_CHARACTERS: usize = 256;
/// The first read of a value; a longer one is asked again at the size the system names.
pub const REGISTRY_VALUE_FIRST_BUFFER_BYTES: usize = 512;
pub const AUTOSTART_VALUE_NAME: &str = "KeySwitch";
pub const MUTEX_NAME: &str = r"Local\io.github.olegius88.KeySwitch";
/// The private window class of the settings window. A second start finds the running program by this class: the title
/// `KeySwitch` is shared with the learning prompt, which must not be the window brought forward.
pub const SETTINGS_WINDOW_CLASS: &str = "KeySwitchSettingsWindow";

// -------------------------------------------------------------------------- windows_app.py, desktop_ui.py, tray (this crate)

/// `--smoke-ui` closes the window this long after it is shown (constants/timing.py).
pub const SMOKE_UI_QUIT_AFTER_MS: u32 = 300;
/// How long quitting waits for the engine to stop before the process ends anyway: a loader or hook thread that does not
/// answer must never keep the program from exiting (the installer check of 0.66.0 hung at exit on Windows on Arm).
pub const ENGINE_STOP_WAIT_SECONDS: f64 = 5.0;
/// The window the tray icon belongs to, which is also the settings window until the real pages exist.
pub const SETTINGS_WINDOW_CLIENT_WIDTH_PIXELS: i32 = 560;
pub const SETTINGS_WINDOW_CLIENT_HEIGHT_PIXELS: i32 = 260;
pub const SETTINGS_WINDOW_MARGIN_PIXELS: i32 = 16;
pub const SETTINGS_BUTTON_WIDTH_PIXELS: i32 = 220;
pub const SETTINGS_BUTTON_HEIGHT_PIXELS: i32 = 30;
pub const SETTINGS_FONT_HEIGHT_PIXELS: i32 = 15;
pub const SETTINGS_OPEN_FOLDER_LABEL: &str = "Открыть папку настроек";
/// The unit of the device's DPI at which sizes are written.
pub const BASE_DPI: i32 = 96;
pub const BACKEND_LABEL: &str = "Win32 hook + SendInput";

// ----------------------------------------------------------------------------------------- constants/ui_desktop.py
// Pixels are at 96 dpi; the window scales them to the monitor's dpi.

pub const PAGE_SCROLL_STEP_PIXELS: i32 = 20;
pub const WHEEL_STEPS_PER_NOTCH: i32 = 3;
pub const WHEEL_DELTA: i32 = 120;
pub const MODIFIED_MARKER_WIDTH_PIXELS: i32 = 3;
pub const MODIFIED_MARKER_COLUMN_PIXELS: i32 = 12;
pub const RESET_BUTTON_COLUMN_PIXELS: i32 = 54;
pub const DESCRIPTION_INDENT_PIXELS: i32 = 24;
pub const PAGE_PADDING_X_PIXELS: i32 = 30;
pub const PAGE_CONTENT_PADDING_Y_PIXELS: i32 = 24;
pub const PAGE_CAPTION_PADDING_TOP_PIXELS: i32 = 3;
pub const PAGE_CAPTION_PADDING_BOTTOM_PIXELS: i32 = 18;
pub const PAGE_TITLE_FONT_SIZE_POINTS: i32 = 22;
pub const CARD_TITLE_FONT_SIZE_POINTS: i32 = 10;
pub const BRAND_LABEL_FONT_SIZE_POINTS: i32 = 20;
pub const LABELFRAME_TITLE_FONT_SIZE_POINTS: i32 = 11;
pub const RESET_BUTTON_FONT_SIZE_POINTS: i32 = 8;
pub const TEST_ENTRY_FONT_SIZE_POINTS: i32 = 14;
pub const BASE_FONT_SIZE_POINTS: i32 = 10;
pub const SETTING_ROW_PADDING_PIXELS: i32 = 5;
pub const SETTING_CONTROL_PADDING_LEFT_PIXELS: i32 = 16;
/// The narrowest column the title and the description of a setting keep to beside its control.
pub const TEXT_COLUMN_LEAST_WIDTH_PIXELS: i32 = 180;
pub const CHOICE_CONTROL_WIDTH_PIXELS: i32 = 170;
pub const NUMBER_CONTROL_WIDTH_PIXELS: i32 = 90;
pub const TEXT_CONTROL_WIDTH_PIXELS: i32 = 190;
/// The button beside the field of a hotkey that takes the hotkey from the keys pressed.
pub const PICK_HOTKEY_BUTTON_WIDTH_PIXELS: i32 = 76;
pub const PICK_HOTKEY_LABEL: &str = "Задать";
pub const PICK_HOTKEY_CANCEL_LABEL: &str = "Отмена";
/// What the field says while it waits for the keys, and after a key that is no hotkey without another beside it.
pub const PICK_HOTKEY_PROMPT: &str = "Нажмите сочетание…";
/// Why no hotkey can be pressed while the keyboard hook does not run (one of the two layouts is missing, for one).
pub const PICK_HOTKEY_NO_HOOK: &str = "KeySwitch сейчас не видит клавиатуру, поэтому нажать сочетание нельзя. Впишите его в поле";
pub const PICK_HOTKEY_MODIFIER_PROMPT: &str = "Добавьте Ctrl, Alt или Win";
pub const MAIN_WINDOW_WIDTH_PIXELS: i32 = 1080;
pub const MAIN_WINDOW_HEIGHT_PIXELS: i32 = 760;
pub const MAIN_WINDOW_MIN_WIDTH_PIXELS: i32 = 900;
pub const MAIN_WINDOW_MIN_HEIGHT_PIXELS: i32 = 640;
pub const DESKTOP_SIDEBAR_WIDTH_PIXELS: i32 = 225;
pub const SIDEBAR_PADDING_X_PIXELS: i32 = 16;
pub const SIDEBAR_PADDING_Y_PIXELS: i32 = 18;
pub const SIDEBAR_ITEM_PADDING_X_PIXELS: i32 = 8;
pub const SIDEBAR_BRAND_PADDING_BOTTOM_PIXELS: i32 = 2;
pub const SIDEBAR_SUBTITLE_PADDING_BOTTOM_PIXELS: i32 = 18;
pub const SIDEBAR_SEPARATOR_PADDING_Y_PIXELS: i32 = 16;
pub const SIDEBAR_STATUS_PADDING_TOP_PIXELS: i32 = 4;
pub const NAVIGATION_BUTTON_PADDING_X_PIXELS: i32 = 12;
pub const NAVIGATION_BUTTON_HEIGHT_PIXELS: i32 = 34;
pub const NAVIGATION_BUTTON_SPACING_PIXELS: i32 = 2;
pub const SECTION_PADDING_X_PIXELS: i32 = 18;
pub const SECTION_PADDING_Y_PIXELS: i32 = 14;
pub const SECTION_BOTTOM_MARGIN_PIXELS: i32 = 14;
pub const SECTION_TITLE_HEIGHT_PIXELS: i32 = 22;
pub const STANDARD_GAP_PIXELS: i32 = 8;
pub const GROUP_GAP_PIXELS: i32 = 10;
pub const CARD_TITLE_GAP_PIXELS: i32 = 6;
pub const STATUS_LINE_GAP_PIXELS: i32 = 4;
pub const TEST_ENTRY_PADDING_TOP_PIXELS: i32 = 12;
pub const TEST_ENTRY_PADDING_BOTTOM_PIXELS: i32 = 2;
pub const AUTOCORRECTION_PRIMARY_COLUMN_WEIGHT: i32 = 3;
pub const AUTOCORRECTION_SECONDARY_COLUMN_WEIGHT: i32 = 2;
pub const AUTOCORRECTION_COLUMN_GAP_PIXELS: i32 = 14;
pub const QUIRKS_TOP_MARGIN_PIXELS: i32 = 14;
pub const MANUAL_SWITCH_NOTE_PADDING_TOP_PIXELS: i32 = 8;
pub const LAYOUT_LANGUAGE_LABEL_PADDING_TOP_PIXELS: i32 = 2;
pub const LAYOUT_LANGUAGE_LABEL_PADDING_BOTTOM_PIXELS: i32 = 10;
pub const APPLICATION_LIST_HEIGHT_ROWS: i32 = 6;
pub const WORD_LIST_HEIGHT_ROWS: i32 = 5;
pub const LEARNING_TREE_HEIGHT_ROWS: i32 = 6;
pub const HISTORY_TREE_MIN_ROWS: i32 = 14;
pub const HISTORY_TIME_COLUMN_WIDTH_PIXELS: i32 = 165;
pub const HISTORY_WORD_COLUMN_WIDTH_PIXELS: i32 = 130;
pub const HISTORY_APPLICATION_COLUMN_WIDTH_PIXELS: i32 = 150;
pub const HISTORY_CONFIDENCE_COLUMN_WIDTH_PIXELS: i32 = 100;
pub const LEARNING_WORD_COLUMN_WIDTH_PIXELS: i32 = 150;
pub const LEARNING_CONDITION_COLUMN_WIDTH_PIXELS: i32 = 200;
pub const LEARNING_ACTION_COLUMN_WIDTH_PIXELS: i32 = 160;
pub const DIAGNOSTICS_TEXT_HEIGHT_ROWS: i32 = 15;
pub const RULE_EDITOR_PATTERN_WIDTH_PIXELS: i32 = 300;
pub const RULE_EDITOR_TEXT_WRAP_PIXELS: i32 = 340;
pub const ROW_HEIGHT_PIXELS: i32 = 23;
pub const BUTTON_HEIGHT_PIXELS: i32 = 26;
pub const BUTTON_PADDING_X_PIXELS: i32 = 16;
pub const UPDOWN_WIDTH_PIXELS: i32 = 18;

// ------------------------------------------------------------------------------------------- constants/timing.py
pub const LEARNING_PROMPT_SHOW_DELAY_MS: u32 = 200;
/// constants/updates.py: the first automatic check after the start, and the interval between checks.
pub const UPDATE_CHECK_INITIAL_DELAY_MS: u32 = 30_000;

// ------------------------------------------------------------------------------------ constants/learning_prompt.py
pub const LEARNING_PROMPT_CARD_PADDING_X_PIXELS: i32 = 16;
pub const LEARNING_PROMPT_CARD_PADDING_Y_PIXELS: i32 = 12;
pub const LEARNING_PROMPT_TITLE_FONT_SIZE_POINTS: i32 = 10;
pub const LEARNING_PROMPT_WORD_FONT_SIZE_POINTS: i32 = 11;
pub const LEARNING_PROMPT_WORD_PADDING_TOP_PIXELS: i32 = 5;
pub const LEARNING_PROMPT_WORD_PADDING_BOTTOM_PIXELS: i32 = 2;
pub const LEARNING_PROMPT_HINT_FONT_SIZE_POINTS: i32 = 9;
pub const LEARNING_PROMPT_MINIMUM_WIDTH_PIXELS: i32 = 390;
pub const LEARNING_PROMPT_ANCHOR_GAP_PIXELS: i32 = 12;
pub const LEARNING_PROMPT_SCREEN_MARGIN_PIXELS: i32 = 8;
pub const LEARNING_PROMPT_CLASS: &str = "KeySwitchLearningPrompt";
// The one-time hint card (`hint_card`): the card of the rule prompt with a longer text, and two links on the last line.
pub const HINT_CARD_CLASS: &str = "KeySwitchHintCard";
pub const HINT_CARD_BORDER_PIXELS: i32 = 1;
pub const HINT_CARD_LINE_GAP_PIXELS: i32 = 6;
pub const HINT_CARD_LINK_GAP_PIXELS: i32 = 18;
/// The caret's anchor is the bottom of the caret: a card this far above it stays off a line of ordinary text.
pub const HINT_CARD_CARET_GAP_PIXELS: i32 = 28;
pub const RULE_EDITOR_CLASS: &str = "KeySwitchRuleEditor";
pub const PAGE_CLASS: &str = "KeySwitchPage";
/// The sidebar of the settings window as a window of its own: it exists only while Windows draws a material behind the
/// window (`appearance.backdrop`); with the solid background the sidebar is painted on the frame.
pub const SIDEBAR_CLASS: &str = "KeySwitchSidebar";
/// How long a page of the settings window takes to give way to the next one.
pub const PAGE_FADE_MS: u32 = 130;
/// The layer of the settings window's cards, buttons and fields under the text of a page, when the window shows a system
/// material (`ks_ui::windows_ui_model::glass`).
pub const GLASS_CLASS: &str = "KeySwitchGlass";
/// The corners of what that layer has: of a card, and of a button, a field or a page of the sidebar.
pub const CARD_CORNER_PIXELS: i32 = 8;
pub const FACE_CORNER_PIXELS: i32 = 4;
/// Between the edge of a field in that layer and its text.
pub const FIELD_INSET_PIXELS: i32 = 8;
/// Between the edge of a list there and the list.
pub const LIST_INSET_PIXELS: i32 = 3;
/// The scroll bars there: a thumb without a strip, wider under the pointer, and long enough to be caught.
pub const BAR_CLASS: &str = "KeySwitchScrollBar";
pub const THUMB_WIDTH_PIXELS: i32 = 4;
pub const THUMB_WIDE_PIXELS: i32 = 8;
pub const THUMB_LEAST_PIXELS: i32 = 28;
/// Between the thumb and the edge its bar stands at.
pub const THUMB_INSET_PIXELS: i32 = 4;
/// A press held beside the thumb goes on page by page, first after the longer time.
pub const BAR_TIMER_ID: usize = 1;
pub const BAR_REPEAT_DELAY_MS: u32 = 300;
pub const BAR_REPEAT_MS: u32 = 60;
/// The line around what has the keyboard there.
pub const FOCUS_LINE_PIXELS: i32 = 2;
/// The signs of the lists and the arrows there are letters of this font, which comes with Windows 11
/// (https://learn.microsoft.com/en-us/windows/apps/design/style/segoe-fluent-icons-font): `ChevronDown` and `ChevronUp`.
pub const ICON_FONT: &str = "Segoe Fluent Icons";
pub const ICON_FONT_SIZE_POINTS: i32 = 6;
pub const ICON_CHEVRON_DOWN: &str = "\u{e70d}";
pub const ICON_CHEVRON_UP: &str = "\u{e70e}";
/// The subclass of a combo box or number box that hands the mouse wheel to the page.
pub const WHEEL_GUARD_SUBCLASS_ID: usize = 1;
/// The subclass of a list that gives the names of its columns the text colour of the dark scheme.
pub const HEADER_TEXT_SUBCLASS_ID: usize = 2;
/// Between the edge of a column of a table and its name, where the window draws the header over a material.
pub const COLUMN_NAME_INSET_PIXELS: i32 = 6;
/// The longest name of a column there, with the NUL that ends it.
pub const COLUMN_NAME_MAX_CHARACTERS: usize = 64;
/// The subclass of a drop-down list, the arrows of a number or the header of a table the window draws over a material.
pub const INK_SUBCLASS_ID: usize = 3;
/// The subclass of a list whose scroll bar the window draws over a material.
pub const SCROLLED_SUBCLASS_ID: usize = 4;
/// The first build of Windows whose uxtheme.dll takes the scheme of the menus of a program (Windows 10 1903), by a function
/// it exports under a number alone; the next number makes the menus follow. Windows documents neither, and programs with a
/// scheme of their own use them (Notepad++, wxWidgets, SumatraPDF): there is no other way to a dark menu but to draw it.
pub const MENU_SCHEME_MIN_BUILD: u32 = 18_362;
pub const SET_PREFERRED_APP_MODE_ORDINAL: usize = 135;
pub const FLUSH_MENU_THEMES_ORDINAL: usize = 136;

// ---------------------------------------------------------------------------- constants/settings_defaults.py (UI)

// Shared with the macOS platform: they live in `ks-ui`.
pub use ks_ui::constants::{
    APPLICATION_CAPTURE_DELAY_MS, CONFIDENCE_SETTING_STEP, HISTORY_LIMIT_SETTING_MAX, HISTORY_LIMIT_SETTING_MIN,
    HISTORY_LIMIT_SETTING_STEP, NUMBER_DISPLAY_DECIMAL_PLACES, PAUSE_DELAY_SETTING_STEP_SECONDS, UPDATE_CHECK_INTERVAL_MS,
};

// ------------------------------------------------------------------------------------------ tray_icon.rs: the flag

/// A flag is as wide as the icon and 11/16 of it tall, centred: wider than tall, as a flag is (2:3 for Russia, 10:19 for
/// the United States), and not the square of a badge. At 16 pixels that is 16 by 11, with whole pixels for the bands.
pub const FLAG_HEIGHT_NUMERATOR: usize = 11;
pub const FLAG_HEIGHT_DENOMINATOR: usize = 16;
/// The corners of a flag are rounded by one icon pixel.
pub const FLAG_CORNER_RADIUS_ICON_PIXELS: usize = 1;
/// The edge of a flag, one canvas pixel wide (a quarter of an icon pixel): the white of the Russian flag keeps its outline
/// on a light taskbar.
pub const FLAG_EDGE_RGBA: [u8; 4] = [96, 96, 96, 255];
/// The dark rim of the slash across a switched-off flag, this much wider than the slash on the 64-pixel picture.
pub const FLAG_SLASH_RIM_PIXELS: f64 = 3.0;
pub const FLAG_SLASH_RIM_RGBA: [u8; 4] = [64, 64, 64, 255];
/// The stars of the canton, in icon pixels: the first row and column of them, and the step between them.
pub const US_FLAG_STAR_FIRST_ROW: usize = 1;
pub const US_FLAG_STAR_STEP: usize = 2;

/// The widest a tooltip of the settings window gets before its text wraps: the whole description of a setting
/// (`windows_ui_model::description_parts`).
pub const SETTINGS_TOOLTIP_WIDTH_PIXELS: i32 = 420;

// ------------------------------------------------------------------------------------------- portable.rs: the copy

/// The file the portable archive puts next to `KeySwitch.exe` and the installer does not: the copy beside it keeps its
/// settings and data in its own folder.
pub const PORTABLE_MARKER_FILE_NAME: &str = "portable.txt";
/// The folders of a portable copy, next to the program: the settings (`%APPDATA%\KeySwitch` of an installed copy) and the
/// data (`%LOCALAPPDATA%\KeySwitch`: the rules, the history, the hints, the log).
pub const PORTABLE_CONFIG_FOLDER_NAME: &str = "config";
pub const PORTABLE_DATA_FOLDER_NAME: &str = "data";
/// The file written and removed at once to learn whether the program's folder can be written.
pub const PORTABLE_WRITE_CHECK_FILE_NAME: &str = ".keyswitch-write-check";
/// The folder of downloaded updates in the data folder: a portable copy does not copy it from the profile.
pub const UPDATES_FOLDER_NAME: &str = "updates";

// ---------------------------------------------------------------------------- pointer_win.rs

/// The pictures of the mouse pointer are read with this many bits a pixel: its colour, and its opacity above it. What is less
/// opaque than the least here is the soft shadow under the pointer, which hides no letter.
pub const CURSOR_PIXEL_BITS: u16 = 32;
pub const CURSOR_RGB_MASK: u32 = 0x00FF_FFFF;
pub const CURSOR_ALPHA_SHIFT: u32 = 24;
pub const CURSOR_DRAWN_ALPHA_MIN: u32 = 0x60;
/// Where the settings of Windows keep the size of the pointer («Mouse pointer size», 32 to 256), its usual size, and the
/// dots per inch of a monitor with no scale.
pub const CURSORS_KEY: &str = r"Control Panel\Cursors";
pub const CURSOR_SIZE_VALUE: &str = "CursorBaseSize";
pub const CURSOR_USUAL_SIZE: u32 = 32;
pub const CURSOR_USUAL_DPI: u32 = 96;
