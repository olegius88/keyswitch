//! The settings window (the Python's `DesktopApplication` window): a page list on the left, one scrolling panel per page
//! on the right, in plain Win32.
//!
//! The frame window is made at start and stays hidden; the controls are made when the window is first shown and every
//! page when it is first opened, and all of it is destroyed again when the window is hidden, so a program that lives in
//! the tray holds no window resources. The window's state is the settings, the history and the rules, not its controls:
//! each page reads them when it is built.
//!
//! One thread, the message loop's, owns everything here. State sits in one `Ui` kept in a thread-local; no `RefCell` of it
//! is held across a call that can send a message back into the window.

#![cfg_attr(windows, expect(unsafe_code, reason = "calls into Win32"))]
use ks_cast::To as _;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::{NonNull, null, null_mut};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use ks_backend::backend::InputBackend;
use ks_config::config::SettingsStore;
use ks_config::constants::{APPEARANCE_ACCENT, APPEARANCE_WINDOW_SCALE, GENERAL_AUTOSTART, GENERAL_SOUND_FILE};
use ks_config::history::{HistoryStore, data_dir};
use ks_config::indicator::layout_label;
use ks_config::logsetup::{self, log_directory, log_path, log_status, rotation_summary};
use ks_engine::EngineSnapshot;
use ks_engine::engine::single_key_conflict;
use ks_engine::engine_loader::{DeferredEngine, LOADING_ACTION};
use ks_engine::rule_editor::{RuleDraft, build_rule, draft_from_rule};
use ks_ui::constants::NAVIGATION_HOVER_OPACITY;
use ks_ui::hints::{Click, HintView, Place, SettingsPage};
use serde_json::{Map, Value, json};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, DT_CENTER, DT_LEFT, EndPaint, HBRUSH, HDC, PAINTSTRUCT};
use windows_sys::Win32::System::SystemServices::{SS_ENDELLIPSIS, SS_LEFT, SS_NOPREFIX, SS_NOTIFY};
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, NM_KILLFOCUS, NM_SETFOCUS, ODS_DISABLED, SetScrollInfo, TTM_NEWTOOLRECTW, WM_MOUSELEAVE,
    ICC_STANDARD_CLASSES, ICC_UPDOWN_CLASS, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NM_DBLCLK, NMHDR, NMUPDOWN,
    TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_SETMAXTIPWIDTH, TTM_SETTIPBKCOLOR, TTM_SETTIPTEXTCOLOR, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
    UDM_SETPOS32, UDM_SETRANGE32, UDN_DELTAPOS, UDS_ARROWKEYS, UDS_NOTHOUSANDS,
};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, ReleaseCapture, SetCapture, SetFocus};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, CB_SETCURSEL, CBN_CLOSEUP, CBN_DROPDOWN, CS_DBLCLKS, GetCursorPos, LBN_KILLFOCUS, LBN_SETFOCUS, MSG, WM_LBUTTONDBLCLK, WM_LBUTTONUP, SW_SHOWNA, WM_CAPTURECHANGED, WM_NCPAINT, WM_UPDATEUISTATE, WS_CLIPSIBLINGS,
    WM_MOUSEMOVE, WM_NCMOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR,
    BS_NOTIFY, BS_OWNERDRAW, BS_PUSHBUTTON, BeginDeferWindowPos, CBN_SELCHANGE, CBS_DROPDOWNLIST, CW_USEDEFAULT, SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE, SIF_TRACKPOS,
    DefWindowProcW, DeferWindowPos, EN_KILLFOCUS, EN_SETFOCUS, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, ES_WANTRETURN,
    EndDeferWindowPos, GetScrollInfo, GetWindowRect, IDC_ARROW, IsWindowVisible, IsZoomed, KillTimer, LBS_NOTIFY, LoadCursorW, LoadIconW,
    MINMAXINFO, MoveWindow, RegisterClassW, SB_BOTTOM, SB_CTL, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBTRACK, SB_TOP, SBS_VERT,
    SW_HIDE, SW_SHOW,
    SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOREDRAW, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetTimer, SetWindowPos, ShowWindow, WINDOWPOS, WM_COMMAND,
    WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DPICHANGED, WM_DRAWITEM, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_NOTIFY, WM_PAINT, WM_PRINTCLIENT, WM_SETTINGCHANGE, WM_SHOWWINDOW, WM_SIZE, WM_SYSCOLORCHANGE, WM_THEMECHANGED,
    WM_TIMER, WM_VSCROLL, WM_WINDOWPOSCHANGED, WNDCLASSW, WS_BORDER, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_EX_CONTROLPARENT, WS_EX_LAYERED,
    WS_OVERLAPPEDWINDOW, WS_POPUP, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use crate::constants::{PICK_HOTKEY_BUTTON_WIDTH_PIXELS, PICK_HOTKEY_CANCEL_LABEL, PICK_HOTKEY_LABEL, PICK_HOTKEY_MODIFIER_PROMPT, PICK_HOTKEY_NO_HOOK, PICK_HOTKEY_PROMPT, CARD_CORNER_PIXELS, COLUMN_NAME_INSET_PIXELS, FACE_CORNER_PIXELS, FIELD_INSET_PIXELS, FOCUS_LINE_PIXELS, GLASS_CLASS, ICON_CHEVRON_DOWN, ICON_CHEVRON_UP, INK_SUBCLASS_ID, LIST_INSET_PIXELS, BAR_CLASS, BAR_REPEAT_DELAY_MS, BAR_REPEAT_MS, BAR_TIMER_ID, PAGE_FADE_MS, SCROLLED_SUBCLASS_ID, THUMB_INSET_PIXELS, THUMB_LEAST_PIXELS, THUMB_WIDE_PIXELS, THUMB_WIDTH_PIXELS, VK_DOWN, VK_PRIOR, SETTINGS_WINDOW_CLASS, PAGE_CLASS, SIDEBAR_CLASS, MAIN_WINDOW_WIDTH_PIXELS, MAIN_WINDOW_HEIGHT_PIXELS, BASE_DPI, MAIN_WINDOW_MIN_WIDTH_PIXELS, MAIN_WINDOW_MIN_HEIGHT_PIXELS, DESKTOP_SIDEBAR_WIDTH_PIXELS, SIDEBAR_PADDING_X_PIXELS, SIDEBAR_PADDING_Y_PIXELS, SIDEBAR_ITEM_PADDING_X_PIXELS, SIDEBAR_BRAND_PADDING_BOTTOM_PIXELS, SIDEBAR_SUBTITLE_PADDING_BOTTOM_PIXELS, NAVIGATION_BUTTON_HEIGHT_PIXELS, NAVIGATION_BUTTON_SPACING_PIXELS, SIDEBAR_SEPARATOR_PADDING_Y_PIXELS, SIDEBAR_STATUS_PADDING_TOP_PIXELS, PAGE_CAPTION_PADDING_TOP_PIXELS, PAGE_PADDING_X_PIXELS, PAGE_CONTENT_PADDING_Y_PIXELS, SECTION_BOTTOM_MARGIN_PIXELS, PAGE_SCROLL_STEP_PIXELS, WHEEL_STEPS_PER_NOTCH, WHEEL_DELTA, APPLICATION_CAPTURE_DELAY_MS, SECTION_PADDING_X_PIXELS, SECTION_PADDING_Y_PIXELS, AUTOCORRECTION_COLUMN_GAP_PIXELS, AUTOCORRECTION_PRIMARY_COLUMN_WEIGHT, AUTOCORRECTION_SECONDARY_COLUMN_WEIGHT, SETTING_ROW_PADDING_PIXELS, MODIFIED_MARKER_COLUMN_PIXELS, RESET_BUTTON_COLUMN_PIXELS, DESCRIPTION_INDENT_PIXELS, TEXT_COLUMN_LEAST_WIDTH_PIXELS, CHOICE_CONTROL_WIDTH_PIXELS, NUMBER_CONTROL_WIDTH_PIXELS, TEXT_CONTROL_WIDTH_PIXELS, SETTING_CONTROL_PADDING_LEFT_PIXELS, ROW_HEIGHT_PIXELS, UPDOWN_WIDTH_PIXELS, MODIFIED_MARKER_WIDTH_PIXELS, BUTTON_PADDING_X_PIXELS, BUTTON_HEIGHT_PIXELS, CARD_TITLE_GAP_PIXELS, STATUS_LINE_GAP_PIXELS, TEST_ENTRY_PADDING_TOP_PIXELS, TEST_ENTRY_PADDING_BOTTOM_PIXELS, LAYOUT_LANGUAGE_LABEL_PADDING_TOP_PIXELS, LAYOUT_LANGUAGE_LABEL_PADDING_BOTTOM_PIXELS, MANUAL_SWITCH_NOTE_PADDING_TOP_PIXELS, STANDARD_GAP_PIXELS, APPLICATION_LIST_HEIGHT_ROWS, GROUP_GAP_PIXELS, WORD_LIST_HEIGHT_ROWS, HISTORY_TIME_COLUMN_WIDTH_PIXELS, HISTORY_WORD_COLUMN_WIDTH_PIXELS, HISTORY_APPLICATION_COLUMN_WIDTH_PIXELS, HISTORY_CONFIDENCE_COLUMN_WIDTH_PIXELS, HISTORY_TREE_MIN_ROWS, LEARNING_WORD_COLUMN_WIDTH_PIXELS, LEARNING_CONDITION_COLUMN_WIDTH_PIXELS, LEARNING_ACTION_COLUMN_WIDTH_PIXELS, LEARNING_TREE_HEIGHT_ROWS, DIAGNOSTICS_TEXT_HEIGHT_ROWS, SETTINGS_TOOLTIP_WIDTH_PIXELS};
use crate::hint_layout::settings_page;
use crate::portable::Placement;
use crate::win32_controls::{self as w32, Brushes, Fonts, Ink, MessageKind, Themed, scaled};
use crate::windows_backend::{HotkeyPicker, PickedHotkey, key_name_exists};
use crate::windows_native::wide;
use crate::windows_system::{WindowsApplicationCatalog, open_directory};
use crate::windows_ui_model::{ACCENT, accent_colour, colours, BackdropSystem, DwmBackdrop, Glass, Rgb, ShowMessage, Span, WindowBackdrop, backdrop_key, changes_look, dwm_backdrop_request, glass, inside_any, look_rebuilds, window_backdrop};
use crate::windows_ui_model::{description_parts, hotkey_refusal, is_hotkey_setting, settings_window_title, window_scale_factor, window_scaled_dpi, PROMPT_BORDER, UpdateController, SettingSpec, ControlKind, UpdateView, dark_from_apps_use_light_theme, update_view, PAGE_NAMES, UpdateSnapshot, py_str, truthy, Palette, palette, dark_theme, stepped_text, choice_value, parse_number, control_text, status_line, string_list, sorted_casefold, with_application, capture_hint_text, catalog_label, with_word, without, history_row, learning_count_text, rule_row, log_state_text, DiagnosticsInput, diagnostics_text, RESET_BUTTON_LABEL, RESET_BUTTON_HINT, autocorrection_settings, trigger_settings, application_settings, manual_switch_settings, windows_accent_setting, windows_hotkey_settings, windows_system_settings, windows_sound_file_problem, sound_file_head, update_settings, diagnostic_settings, rule_settings, locations_text, snippet_template_hint, snippet_count_text, snippet_row, snippet_settings, SnippetEditor};

const LOGGER: &str = "keyswitch.desktop_ui";
const ID_BASE: usize = 1000;
const IDOK: usize = 1;
const BN_CLICKED: u32 = 0;
const BN_DOUBLECLICKED: u32 = 5;
const BN_KILLFOCUS: u32 = 7;
const TIMER_CAPTURE: usize = 4;
const WM_APP_REFRESH_RULES: u32 = 0x8000 + 40;
/// The window tells itself to say why a hotkey was not stored, once the field that held it has let the keyboard go.
const WM_APP_HOTKEY_PROBLEM: u32 = 0x8000 + 41;
/// The sound thread tells the window why the file «Проверить звук» asked for did not play; the text waits in
/// `SOUND_PROBLEM`.
const WM_APP_SOUND_PROBLEM: u32 = 0x8000 + 42;
static SOUND_PROBLEM: Mutex<Option<String>> = Mutex::new(None);

// ------------------------------------------------------------------------------------------------------- the model

/// What the window needs from the rest of the program.
pub struct Services {
    pub settings: Arc<SettingsStore>,
    pub history: Arc<HistoryStore>,
    pub engine: Arc<DeferredEngine>,
    pub backend: Arc<dyn InputBackend>,
    /// `WindowsBackend::pick_hotkey`.
    pub pick_hotkey: Box<dyn Fn(Option<HotkeyPicker>)>,
    pub updates: Arc<dyn UpdateController>,
    pub catalog: Option<WindowsApplicationCatalog>,
    /// `_autostart_diagnostics`: what the next logon will do, for the report.
    pub autostart_report: Box<dyn Fn() -> Value>,
    /// Messages the frame does not handle itself (the tray, the timers of the application, closing).
    pub host: fn(HWND, u32, WPARAM, LPARAM) -> Option<LRESULT>,
    pub hints: HintCards,
}

/// What the cards of the hints need from the application.
pub struct HintCards {
    /// The window began to show: each page may have a card again.
    pub opened: Box<dyn Fn()>,
    /// The card to put on top of a page now being built, if there is one.
    pub card: Box<dyn Fn(SettingsPage) -> Option<HintView>>,
    /// What the user did to a card. Said from the message of the button itself, which goes away with the card, so this only
    /// posts what it does.
    pub clicked: Box<dyn Fn(&'static str, Click)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Button {
    RefreshDiagnostics,
    CopyDiagnostics,
    AddActive,
    PickExecutable,
    PickSoundFile,
    PickAccent,
    TestSound,
    RemoveApplication,
    LoadCatalog,
    AddCatalog,
    AddManual,
    AddWord,
    RemoveWord,
    RefreshHistory,
    ClearHistory,
    CheckUpdates,
    InstallUpdate,
    OpenRelease,
    AddRule,
    EditRule,
    DeleteRules,
    ClearRules,
    SaveSnippet,
    NewSnippet,
    DeleteSnippets,
    ClearSnippets,
    ResetSettings,
    OpenLogDirectory,
}

#[derive(Clone, Copy)]
enum Action {
    Navigate(usize),
    Setting(usize),
    Reset(usize),
    /// The hotkey of a setting is taken from the keys pressed.
    PickHotkey(usize),
    Button(Button),
    Hint(&'static str, Click),
    TestField,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LabelStyle {
    Normal,
    Muted,
    Error,
    CardTitle,
    CardTitleModified,
    /// The setting a hint points at.
    CardTitleHint,
    PageTitle,
    PageSubtitle,
}

struct SettingControl {
    spec: SettingSpec,
    title: HWND,
    control: HWND,
    updown: HWND,
    /// «Задать» beside a hotkey, null beside anything else.
    pick: HWND,
    reset: HWND,
    description: HWND,
}

struct Label {
    hwnd: HWND,
    style: LabelStyle,
    indent: i32,
    top: i32,
}

struct RowCell {
    hwnd: HWND,
    /// Pixels; zero fills what the other cells leave.
    width: i32,
    height: i32,
    gap: i32,
}

struct SettingNode {
    index: usize,
    kind: ControlKind,
    title: HWND,
    control: HWND,
    updown: HWND,
    pick: HWND,
    reset: HWND,
    description: HWND,
    marker: RECT,
}

enum Node {
    Label(Label),
    Row { cells: Vec<RowCell>, top: i32 },
    Setting(SettingNode),
    Section { title: String, children: Vec<Node>, rect: RECT },
    Columns { left: Vec<Node>, right: Vec<Node> },
    /// A list with a fixed height, or one that takes what the viewport leaves (`fill`) but not less than `height`.
    List { hwnd: HWND, height: i32, top: i32, fill: bool },
    /// A hint on top of a page: a section with its text and its two buttons, until one of them is pressed.
    HintCard { id: &'static str, title: String, children: Vec<Node>, rect: RECT, windows: Vec<HWND> },
}

/// What the layer under the page draws behind a control over a material; the control itself draws its text alone.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FaceKind {
    Button,
    /// A drop-down list.
    Choice,
    /// A box for a line of text, the arrows of a number at its right end if it has them.
    Line { arrows: bool },
    /// A list, a table, or a text of many lines.
    List,
}

/// The face of a control and where the layout put it, in the page's coordinates.
#[derive(Clone, Copy)]
struct Face {
    kind: FaceKind,
    rect: RECT,
}

impl FaceKind {
    /// A field or a list, not something to press.
    fn holds_text(self) -> bool {
        matches!(self, FaceKind::Line { .. } | FaceKind::List)
    }
}

/// A scroll bar the window draws over a material, on top of the one of Windows, which would fill a strip of its own.
#[derive(Clone, Copy)]
struct Bar {
    window: HWND,
    /// The list or the text it scrolls.
    control: HWND,
    /// What it told of when it was drawn last.
    shown: Option<Span>,
}

/// A press of the mouse on a scroll bar of the window's own, which is still held.
#[derive(Clone, Copy)]
struct Grab {
    bar: HWND,
    /// How far down the bar the mouse was pressed, and beside the thumb where it is now.
    at: i32,
    /// What the bar told of as its thumb was pressed; none beside the thumb, where the list goes on page by page.
    thumb: Option<Span>,
}

struct Page {
    panel: HWND,
    /// Over a material the layer under the page with the cards and the faces of the controls (`Glass`); null with the solid
    /// background, where the page draws them itself.
    glass: HWND,
    /// The controls that have a face there, by window.
    faces: RefCell<HashMap<isize, Face>>,
    /// The place the layout gave each control last, by window: only what gets another one is moved and painted again.
    placed: RefCell<HashMap<isize, RECT>>,
    /// Over a material the scroll bars of its lists, which the window draws.
    bars: RefCell<Vec<Bar>>,
    /// The columns of its tables as wide as they were designed.
    columns: RefCell<HashMap<isize, Vec<i32>>>,
    nodes: RefCell<Vec<Node>>,
    scroll: Cell<i32>,
    content_height: Cell<i32>,
    styles: RefCell<HashMap<isize, LabelStyle>>,
    /// The setting a hint points at, marked on the left of its row.
    marked: RefCell<Option<String>>,
}

impl Page {
    /// The windows the page is made of, the lower first.
    fn layers(&self) -> impl Iterator<Item = HWND> {
        [self.glass, self.panel].into_iter().filter(|layer| !layer.is_null())
    }

    /// The control on whose face the point of the page lies.
    fn face_at(&self, point: POINT) -> Option<(HWND, FaceKind)> {
        let faces = self.faces.borrow();
        let on = |rect: &RECT| inside_any(&[(rect.left, rect.top, rect.right, rect.bottom)], (point.x, point.y));
        faces.iter().map(|(control, face)| (control.pointer_mut::<std::ffi::c_void>(), face)).find(|(control, face)| on(&face.rect) && w32::not_hidden(*control)).map(|(control, face)| (control, face.kind))
    }
}

#[derive(Default)]
struct Controls {
    sidebar_layout: HWND,
    sidebar_status: HWND,
    navigation: Vec<HWND>,
    overview_status: HWND,
    overview_layout: HWND,
    overview_count: HWND,
    overview_last: HWND,
    overview_error: HWND,
    application_list: HWND,
    word_list: HWND,
    catalog_combo: HWND,
    manual_application: HWND,
    manual_word: HWND,
    history_list: HWND,
    learning_list: HWND,
    learning_text: HWND,
    snippets_list: HWND,
    snippets_text: HWND,
    snippet_trigger: HWND,
    snippet_replacement: HWND,
    snippet_status: HWND,
    update_version: HWND,
    update_status: HWND,
    update_progress: HWND,
    update_check: HWND,
    update_install: HWND,
    update_release: HWND,
    log_state: HWND,
    diagnostics: HWND,
    tooltip: HWND,
    sidebar_labels: Vec<HWND>,
}

struct Resources {
    fonts: Fonts,
    brushes: Brushes,
    /// The colour key of the sidebar and the pages over a material (`backdrop_key`): what is painted with it lets the
    /// material through.
    key: HBRUSH,
}

struct State {
    status: String,
    layout: String,
    count: String,
    last_action: String,
    error: String,
    /// Why Windows does not start the program at the logon (`set_start_problem`).
    start_problem: String,
    /// What keeps the words typed now from being corrected (`Trouble::advice`).
    trouble: String,
    updates: UpdateView,
    catalog: Vec<(String, String)>,
    rules: Vec<ks_config::learning::LearnedRule>,
    snippets: Vec<ks_config::snippets::Snippet>,
    /// What the fields of abbreviations work on: the one whose row was double-clicked, which saving changes in place, or a
    /// new one.
    snippet_editor: SnippetEditor,
    snapshot: EngineSnapshot,
}

struct Ui {
    window: HWND,
    services: Services,
    resources: RefCell<Option<Resources>>,
    dark: Cell<Option<bool>>,
    /// The background the window shows, and what it last asked of DWM for it.
    backdrop: Cell<WindowBackdrop>,
    accent: Cell<Rgb>,
    /// The colours of the scheme, the background and the accent colour together.
    colours: Cell<(Palette, Glass)>,
    dwm: Cell<DwmBackdrop>,
    /// The page of the sidebar, the scroll bar, or over a material the face of a control the pointer is over; null when it is
    /// over none.
    hovered: Cell<HWND>,
    grabbed: Cell<Option<Grab>>,
    /// Under the sidebar over a material the layer that lights up the page the pointer is at.
    sidebar_glass: Cell<HWND>,
    /// The sidebar's own window while the window shows a material; null with the solid background, where the sidebar is
    /// painted on the frame.
    sidebar: Cell<HWND>,
    /// The scroll bar of the page that is open, at the right edge of the window: the pages are moved under it.
    scroll_bar: Cell<HWND>,
    /// The DPI the contents are laid out and drawn at (`contents_dpi`): the monitor's, grown by `text_scale` and the size
    /// chosen in the settings. The frame stays at the monitor's (`GetDpiForWindow`).
    dpi: Cell<i32>,
    /// The text size of Windows as the window last read it (`w32::text_scale_factor`): at its making, at each opening and when
    /// another size of the windows is chosen.
    text_scale: Cell<f64>,
    active: Cell<usize>,
    pages: RefCell<Vec<Option<Rc<Page>>>>,
    controls: RefCell<Controls>,
    settings_controls: RefCell<Vec<SettingControl>>,
    /// Why the hotkey just typed was not stored, until the window has said it.
    hotkey_problem: RefCell<Option<String>>,
    /// The setting whose hotkey the keys pressed now are.
    picking: Cell<Option<usize>>,
    actions: RefCell<Vec<Action>>,
    state: RefCell<State>,
    built: Cell<bool>,
    /// The window was opened and is not hidden since: the steps of an opening are done once for each.
    opened: Cell<bool>,
    /// The controls were made while the window was hidden: its layers are painted once it is on the screen.
    unpainted: Cell<bool>,
    test_focused: Cell<bool>,
}

thread_local! {
    static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) };
}

fn ui() -> Option<Rc<Ui>> {
    UI.with(|slot| slot.borrow().clone())
}

fn with_ui(action: impl FnOnce(&Rc<Ui>)) {
    if let Some(ui) = ui() {
        action(&ui);
    }
}

// ---------------------------------------------------------------------------------------------------- entry points

fn system_dark() -> bool {
    dark_from_apps_use_light_theme(crate::windows_registry::NativeWindowsRegistry.read_apps_use_light_theme())
}

/// What the background of the window depends on in the system, read now.
fn backdrop_system() -> BackdropSystem {
    let (major, _, build) = w32::windows_version();
    BackdropSystem {
        major,
        build,
        transparency: crate::windows_registry::NativeWindowsRegistry.read_enable_transparency(),
        high_contrast: w32::high_contrast(),
    }
}

/// Registers the classes and makes the hidden frame window.
pub fn create(services: Services) -> Option<HWND> {
    let controls = INITCOMMONCONTROLSEX {
        dwSize: (size_of::<INITCOMMONCONTROLSEX>()).low::<u32>(),
        dwICC: ICC_WIN95_CLASSES | ICC_STANDARD_CLASSES | ICC_UPDOWN_CLASS,
    };
    // SAFETY: the structure is fully initialised and lives through the call; the class descriptions point at strings that
    // live through RegisterClassW, which copies them; the cursor and icon loads take system or module resources.
    unsafe {
        InitCommonControlsEx(&raw const controls);
        let instance = w32::hinstance();
        let class = wide(SETTINGS_WINDOW_CLASS);
        let frame = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(frame_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: LoadIconW(instance, std::ptr::without_provenance::<u16>(1)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        if RegisterClassW(&raw const frame) == 0 {
            return None;
        }
        let page_class = wide(PAGE_CLASS);
        let page = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(page_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: page_class.as_ptr(),
        };
        if RegisterClassW(&raw const page) == 0 {
            return None;
        }
        let sidebar_class = wide(SIDEBAR_CLASS);
        let sidebar = WNDCLASSW { lpfnWndProc: Some(sidebar_proc), lpszClassName: sidebar_class.as_ptr(), ..page };
        if RegisterClassW(&raw const sidebar) == 0 {
            return None;
        }
        // A double click there is one on the control over it.
        let glass_class = wide(GLASS_CLASS);
        let glass = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(glass_proc), lpszClassName: glass_class.as_ptr(), ..page };
        if RegisterClassW(&raw const glass) == 0 {
            return None;
        }
        let bar_class = wide(BAR_CLASS);
        let bar = WNDCLASSW { lpfnWndProc: Some(bar_proc), lpszClassName: bar_class.as_ptr(), ..page };
        if RegisterClassW(&raw const bar) == 0 {
            return None;
        }
    }
    let dpi = unsafe_system_dpi();
    let text_scale = w32::text_scale_factor();
    let work = w32::work_area_at(POINT { x: 0, y: 0 });
    let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    let place = frame_place(contents_dpi(&services.settings, text_scale, dpi, work), dpi, work);
    let window = w32::create_window(SETTINGS_WINDOW_CLASS, &settings_window_title(crate::windows_app::VERSION), style, 0, null_mut(), 0, place);
    if window.is_null() {
        return None;
    }
    // Windows places a frame without a look at its height: a tall one hung below the taskbar.
    // SAFETY: plain queries and a move of the window just made; the rectangle is ours.
    let window_dpi = unsafe {
        let mut frame = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(window, &raw mut frame);
        let (left, top) = kept_on_screen(frame, work_area_of(frame));
        SetWindowPos(window, null_mut(), left, top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        GetDpiForWindow(window).bits::<i32>()
    };
    let layout_dpi = contents_dpi(&services.settings, text_scale, if window_dpi > 0 { window_dpi } else { dpi }, work);
    let snapshot = services.engine.snapshot();
    let updates = update_view(&services.updates.snapshot());
    let state = State {
        status: "Подготовка движка…".to_owned(),
        layout: "Раскладка: —".to_owned(),
        count: "Исправлений: 0".to_owned(),
        last_action: "Ожидание ввода".to_owned(),
        error: String::new(),
        start_problem: String::new(),
        trouble: String::new(),
        updates,
        catalog: Vec::new(),
        rules: Vec::new(),
        snippets: Vec::new(),
        snippet_editor: SnippetEditor::default(),
        snapshot,
    };
    let instance = Rc::new(Ui {
        window,
        services,
        resources: RefCell::new(None),
        dark: Cell::new(None),
        backdrop: Cell::new(WindowBackdrop::Solid),
        accent: Cell::new(ACCENT),
        colours: Cell::new((palette(false), glass(false, WindowBackdrop::Solid))),
        dwm: Cell::new(DwmBackdrop::Untouched),
        hovered: Cell::new(null_mut()),
        grabbed: Cell::new(None),
        sidebar_glass: Cell::new(null_mut()),
        sidebar: Cell::new(null_mut()),
        scroll_bar: Cell::new(null_mut()),
        dpi: Cell::new(layout_dpi),
        text_scale: Cell::new(text_scale),
        active: Cell::new(0),
        pages: RefCell::new((0..PAGE_NAMES.len()).map(|_| None).collect()),
        controls: RefCell::new(Controls::default()),
        settings_controls: RefCell::new(Vec::new()),
        hotkey_problem: RefCell::new(None),
        picking: Cell::new(None),
        actions: RefCell::new(Vec::new()),
        state: RefCell::new(state),
        built: Cell::new(false),
        opened: Cell::new(false),
        unpainted: Cell::new(false),
        test_focused: Cell::new(false),
    });
    UI.with(|slot| *slot.borrow_mut() = Some(instance.clone()));
    let theme = instance.theme_setting();
    instance.apply_theme(&theme, false);
    Some(window)
}

/// The DPI the windows of the program lay their contents out at on a monitor of `monitor_dpi` with the work area `work`:
/// grown by the text size of Windows (`text_scale`) and by the size chosen in the settings (`appearance.window_scale`), by
/// this one as far as the screen is wide enough for the settings window (`window_scaled_dpi`).
pub(crate) fn contents_dpi(settings: &SettingsStore, text_scale: f64, monitor_dpi: i32, work: RECT) -> i32 {
    let window_scale = settings.read(APPEARANCE_WINDOW_SCALE).map_or(1.0, |stored| window_scale_factor(&stored));
    window_scaled_dpi(monitor_dpi, text_scale, window_scale, (work.right - work.left) * BASE_DPI / MAIN_WINDOW_MIN_WIDTH_PIXELS)
}

/// The work area of the monitor the middle of `frame` is on.
fn work_area_of(frame: RECT) -> RECT {
    w32::work_area_at(POINT { x: i32::midpoint(frame.left, frame.right), y: i32::midpoint(frame.top, frame.bottom) })
}

/// Where the frame goes and how big it is, for contents laid out at `layout_dpi` in a frame at the monitor's `window_dpi`:
/// the designed size where the work area has room for it, left for Windows to place; otherwise as much of it as the work
/// area holds, in its middle. At a large scale or text size the designed size is taller than a laptop's screen, and a
/// frame Windows places would hang below it, with the bottom of the pages out of reach.
fn frame_place(layout_dpi: i32, window_dpi: i32, work: RECT) -> (i32, i32, i32, i32) {
    let mut frame = RECT { left: 0, top: 0, right: scaled(MAIN_WINDOW_WIDTH_PIXELS, layout_dpi), bottom: scaled(MAIN_WINDOW_HEIGHT_PIXELS, layout_dpi) };
    // SAFETY: fills the rectangle it is given.
    unsafe { AdjustWindowRectExForDpi(&raw mut frame, WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, 0, 0, window_dpi.bits::<u32>()) };
    let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
    let (room_width, room_height) = (work.right - work.left, work.bottom - work.top);
    if width <= room_width && height <= room_height {
        return (CW_USEDEFAULT, CW_USEDEFAULT, width, height);
    }
    let (width, height) = (width.min(room_width), height.min(room_height));
    (work.left + (room_width - width) / 2, work.top + (room_height - height) / 2, width, height)
}

/// The left and top of `frame`, moved no more than leaves no part of it out of the work area `work`.
fn kept_on_screen(frame: RECT, work: RECT) -> (i32, i32) {
    let (left, top) = (work.right - (frame.right - frame.left), work.bottom - (frame.bottom - frame.top));
    (frame.left.min(left).max(work.left), frame.top.min(top).max(work.top))
}

fn unsafe_system_dpi() -> i32 {
    // SAFETY: a plain query.
    let dpi = (unsafe { GetDpiForSystem() }).bits::<i32>();
    if dpi > 0 { dpi } else { BASE_DPI }
}

impl State {
    /// What the first page says is wrong: the engine first, then what keeps the words from being corrected.
    fn shown_error(&self) -> &String {
        [&self.error, &self.trouble].into_iter().find(|text| !text.is_empty()).unwrap_or(&self.start_problem)
    }
}

/// Messages the application's own code sends or posts to the frame; true when the frame has taken it.
#[must_use]
pub fn is_dialog_message(message: &MSG) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsDialogMessageW;
    if crate::rule_editor_dialog::is_dialog_message(message) {
        return true;
    }
    let Some(ui) = ui() else { return false };
    if !ui.built.get() {
        return false;
    }
    match message.message {
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_NCMOUSEMOVE => ui.follow_pointer(message),
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => w32::hide_keyboard(ui.window),
        // Page Up and Down, End and Home, and the arrows, one after another in the codes of the keys.
        WM_KEYDOWN if (VK_PRIOR..=VK_DOWN).contains(&message.wParam.low::<u32>()) => w32::show_keyboard(ui.window),
        _ => {}
    }
    // SAFETY: plain queries around a call for our window with the message the loop just read.
    let (before, taken, after) = unsafe { (GetFocus(), IsDialogMessageW(ui.window, message) != 0, GetFocus()) };
    if message.message == WM_KEYDOWN && after != before {
        // Tab or an arrow key took the keyboard to another control, which may be out of view.
        ui.show_focused();
    }
    taken
}

/// `show_page` (the page opens when the window is next shown if it is hidden now).
pub fn show_page(name: &str) {
    with_ui(|ui| {
        if let Some(index) = PAGE_NAMES.iter().position(|(page, _)| *page == name) {
            ui.show_page(index);
        }
    });
}

pub fn apply_snapshot(snapshot: &EngineSnapshot) {
    with_ui(|ui| ui.apply_snapshot(snapshot));
}

pub fn set_error(text: &str) {
    with_ui(|ui| {
        text.clone_into(&mut ui.state.borrow_mut().error);
        ui.refresh_status_labels();
    });
}

/// What keeps the words typed now from being corrected (`Trouble::advice`), or nothing: on the first page and in the report.
/// Whether it is another one than before.
#[must_use]
pub fn set_trouble(text: &str) -> bool {
    let mut changed = false;
    with_ui(|ui| {
        changed = ui.state.borrow().trouble != text;
        if changed {
            text.clone_into(&mut ui.state.borrow_mut().trouble);
            ui.refresh_status_labels();
        }
    });
    changed
}

/// Why Windows does not start the program at the logon, or nothing when it does: on the first page, and under the setting itself.
pub fn set_start_problem(text: &str) {
    with_ui(|ui| ui.show_start_problem(text));
}

pub fn set_status_override(text: &str) {
    with_ui(|ui| {
        text.clone_into(&mut ui.state.borrow_mut().status);
        ui.refresh_status_labels();
    });
}

/// The menu of the icon is about to show: it takes the scheme of the window, which the system may have changed since.
pub fn follow_menu_scheme() {
    with_ui(|ui| w32::set_menu_scheme(dark_theme(&ui.theme_setting(), system_dark)));
}

/// The settings store told of a change (`_apply_setting`): the controls follow, the lists and the theme are refreshed.
pub fn apply_setting(path: &str, value: &Value) {
    with_ui(|ui| ui.apply_setting(path, value));
}

pub fn apply_update_snapshot(snapshot: &UpdateSnapshot) {
    with_ui(|ui| ui.apply_update_snapshot(snapshot));
}

pub fn refresh_history() {
    with_ui(|ui| ui.refresh_history());
}

pub fn refresh_learning() {
    with_ui(|ui| ui.refresh_learning());
}

pub fn refresh_snippets() {
    with_ui(|ui| ui.refresh_snippets());
}

/// The rule window, for a request of the engine (the window the user typed in gets the keyboard back when it closes).
pub fn open_rule_editor(draft: RuleDraft, return_window: Option<i64>) {
    with_ui(|ui| ui.open_rule_editor(draft, return_window));
}

#[must_use]
pub fn dark() -> bool {
    ui().and_then(|ui| ui.dark.get()).unwrap_or(false)
}

/// The card of the hint `id` goes away, from whichever page it is on.
pub fn hide_hint_card(id: &str) {
    with_ui(|ui| ui.hide_hint_card(id));
}

/// A hint led here: the setting on the open page is marked and brought into view.
pub fn mark_setting(path: &str) {
    with_ui(|ui| ui.mark_setting(path));
}

/// A hint's page of the web, in the user's browser.
pub fn open_url(url: &str) {
    with_ui(|ui| {
        ui.shell_open(url);
    });
}

/// The window the user is looking at is the frame itself.
#[must_use]
pub fn frame_window() -> Option<HWND> {
    ui().map(|ui| ui.window)
}

/// `present`'s theme step: a window that follows the system asks again each time it is brought forward.
pub fn refresh_theme() {
    with_ui(|ui| {
        let theme = ui.theme_setting();
        ui.apply_theme(&theme, true);
    });
}

/// The test field leaves the keyboard when the window goes away, so the engine does not wait for it.
pub fn destroy_state() {
    with_ui(|ui| ui.release());
    UI.with(|slot| slot.borrow_mut().take());
}

// ------------------------------------------------------------------------------------------------------- window procs

unsafe extern "system" fn frame_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(ui) = ui() else {
        // SAFETY: the default procedure takes the arguments the system gave this one.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    if let Some(result) = ui.frame_message(message, wparam, lparam) {
        if message == WM_DPICHANGED {
            // The host draws the tray icon for the new scale too.
            let _ = (ui.services.host)(window, message, wparam, lparam);
        }
        return result;
    }
    if let Some(result) = (ui.services.host)(window, message, wparam, lparam) {
        return result;
    }
    // SAFETY: as above.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

unsafe extern "system" fn page_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(ui) = ui()
        && let Some(result) = ui.page_message(window, message, wparam, lparam)
    {
        return result;
    }
    // SAFETY: the default procedure takes the arguments the system gave this one.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// The sidebar's window over a material: what its controls tell their parent is what they tell the frame otherwise.
unsafe extern "system" fn sidebar_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(ui) = ui()
        && let Some(result) = ui.sidebar_message(window, message, wparam, lparam)
    {
        return result;
    }
    // SAFETY: the default procedure takes the arguments the system gave this one.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// The layer under a page over a material (`Page::glass`).
unsafe extern "system" fn glass_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(ui) = ui()
        && let Some(result) = ui.glass_message(window, message, wparam, lparam)
    {
        return result;
    }
    // SAFETY: the default procedure takes the arguments the system gave this one.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// A scroll bar the window draws (`Bar`).
unsafe extern "system" fn bar_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(ui) = ui()
        && let Some(result) = ui.bar_message(window, message, wparam, lparam)
    {
        return result;
    }
    // SAFETY: the default procedure takes the arguments the system gave this one.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// A list whose scroll bar the window draws: the bar follows it.
unsafe extern "system" fn scrolled_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
    // SAFETY: passes the message on with the arguments the system gave.
    let result = unsafe { DefSubclassProc(window, message, wparam, lparam) };
    if matches!(message, WM_PAINT | WM_NCPAINT | WM_SIZE | WM_VSCROLL | WM_MOUSEWHEEL | WM_KEYDOWN)
        && let Some(ui) = ui()
    {
        ui.follow_scrolled(window);
    }
    result
}

/// A drop-down list, the arrows of a number or the header of a table over a material: the window draws what is on their
/// face (`paint_ink`).
unsafe extern "system" fn ink_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if message == WM_ERASEBKGND {
        return 1;
    }
    if w32::asks_to_paint(message)
        && let Some(result) = ui().and_then(|ui| ui.paint_ink(window, message, wparam))
    {
        return result;
    }
    // SAFETY: passes the message on with the arguments the system gave.
    let result = unsafe { DefSubclassProc(window, message, wparam, lparam) };
    if message == CB_SETCURSEL {
        // A choice the program makes, by the reset button, is told by no notification (`repaint_told`).
        w32::invalidate(window);
    }
    result
}

fn low_word(value: usize) -> usize {
    value & 0xFFFF
}

fn high_word(value: usize) -> u32 {
    ((value >> 16) & 0xFFFF).low::<u32>()
}

impl Ui {
    fn settings(&self) -> &SettingsStore {
        &self.services.settings
    }

    fn theme_setting(&self) -> String {
        self.settings().get("appearance.theme").map_or_else(|| "system".to_owned(), |value| py_str(&value))
    }

    fn backdrop_setting(&self) -> String {
        self.settings().get(ks_config::constants::APPEARANCE_BACKDROP.path()).map_or_else(String::new, |value| py_str(&value))
    }

    /// Windows draws a material behind the window: the sidebar and the pages are layers that let it through their key.
    fn has_backdrop(&self) -> bool {
        self.backdrop.get() != WindowBackdrop::Solid
    }

    fn setting_bool(&self, path: &str, default: bool) -> bool {
        self.settings().get(path).map_or(default, |value| truthy(&value))
    }

    fn palette(&self) -> Palette {
        self.colours.get().0
    }

    /// The accent colour the settings ask for, which may be the one of Windows.
    fn accent_setting(&self) -> Rgb {
        accent_colour(&self.settings().read(APPEARANCE_ACCENT).unwrap_or_default(), crate::windows_registry::NativeWindowsRegistry.read_accent_color())
    }

    // ------------------------------------------------------------------------------------------------- the frame

    fn frame_message(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            // A non-zero lParam tells of another window, an owner or one maximized: not a ShowWindow call on the frame.
            WM_SHOWWINDOW if lparam == 0 => {
                self.showing(ShowMessage::ShowWindow(wparam != 0));
                None
            }
            WM_WINDOWPOSCHANGED => {
                // SAFETY: for this message `lparam` points at the structure the system gave.
                let flags = unsafe { (*lparam.pointer::<WINDOWPOS>()).flags };
                if flags & SWP_SHOWWINDOW != 0 {
                    self.showing(ShowMessage::PositionChanged(true));
                } else if flags & SWP_HIDEWINDOW != 0 {
                    self.showing(ShowMessage::PositionChanged(false));
                }
                None
            }
            WM_SIZE => {
                self.layout_frame();
                None
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                // The transparency effects switched, another accent colour was chosen (WM_SETTINGCHANGE "ImmersiveColorSet") or
                // a contrast theme came or went (all three): the look follows. The host still sees the message.
                self.refresh_look();
                None
            }
            WM_VSCROLL if lparam.pointer_mut::<std::ffi::c_void>() == self.scroll_bar.get() => {
                self.scroll_by_bar(low_word(wparam).low::<i32>());
                Some(0)
            }
            WM_MOUSEWHEEL => {
                // The page's background lets the mouse through to the frame along with the material, and the scroll bar hands
                // the wheel to the frame: over both it still scrolls the page.
                let panel = self.open_page()?.panel;
                let over = w32::screen_point_over(panel, lparam) || w32::screen_point_over(self.scroll_bar.get(), lparam);
                over.then(|| w32::send(panel, message, wparam, lparam))
            }
            WM_LBUTTONDOWN if self.has_backdrop() && w32::client_point_over(self.window, lparam, self.scroll_bar.get()) => {
                // Above and below its thumb the scroll bar lets the mouse through too.
                Some(w32::send_mouse(self.window, self.scroll_bar.get(), message, wparam, w32::point_of(lparam)))
            }
            WM_LBUTTONDOWN if self.has_backdrop() => {
                // A layered window takes the mouse only where it is not the colour key: a click beside the letters of a
                // page's name passes through the sidebar to the frame, which opens the page the button would and gives
                // the button the keyboard focus a click on it gives, so the focus frame does not stay on another page's name.
                let (index, button) = self.controls.borrow().navigation.iter().copied().enumerate().find(|&(_, button)| w32::client_point_over(self.window, lparam, button))?;
                // SAFETY: the button is ours and lives on this thread.
                unsafe { SetFocus(button) };
                self.show_page(index);
                Some(0)
            }
            WM_GETMINMAXINFO => {
                let dpi = self.dpi.get();
                let mut outer = RECT { left: 0, top: 0, right: scaled(MAIN_WINDOW_MIN_WIDTH_PIXELS, dpi), bottom: scaled(MAIN_WINDOW_MIN_HEIGHT_PIXELS, dpi) };
                // SAFETY: fills the rectangle with the frame of the monitor's DPI (the contents' may be grown by the text
                // size); `lparam` points at the structure the system gave for this message.
                unsafe {
                    AdjustWindowRectExForDpi(&raw mut outer, WS_OVERLAPPEDWINDOW, 0, 0, GetDpiForWindow(self.window));
                    // The least size is never more than the screen holds: the pages scroll.
                    let mut shown = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    GetWindowRect(self.window, &raw mut shown);
                    let work = work_area_of(shown);
                    let info = &mut *lparam.pointer_mut::<MINMAXINFO>();
                    info.ptMinTrackSize = POINT { x: (outer.right - outer.left).min(work.right - work.left), y: (outer.bottom - outer.top).min(work.bottom - work.top) };
                }
                Some(0)
            }
            WM_DPICHANGED => {
                let dpi = low_word(wparam).low::<i32>();
                // SAFETY: for this message `lparam` points at the suggested rectangle.
                let suggested = unsafe { *lparam.pointer::<RECT>() };
                self.dpi.set(contents_dpi(self.settings(), self.text_scale.get(), dpi, work_area_of(suggested)));
                self.release();
                // SAFETY: the window is ours.
                unsafe {
                    SetWindowPos(
                        self.window,
                        null_mut(),
                        suggested.left,
                        suggested.top,
                        suggested.right - suggested.left,
                        suggested.bottom - suggested.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                // SAFETY: a plain query.
                if unsafe { IsWindowVisible(self.window) } != 0 {
                    self.build();
                }
                Some(0)
            }
            WM_ERASEBKGND => {
                self.erase_frame(wparam.pointer_mut::<std::ffi::c_void>());
                Some(1)
            }
            WM_CTLCOLORBTN => Some(w32::no_brush().to::<LRESULT>()),
            WM_CTLCOLORSTATIC => self.frame_ctlcolor(wparam.pointer_mut::<std::ffi::c_void>(), lparam.pointer_mut::<std::ffi::c_void>()),
            WM_DRAWITEM => {
                // SAFETY: for this message `lparam` points at the structure the system gave.
                let item = unsafe { &*lparam.pointer::<DRAWITEMSTRUCT>() };
                self.draw_item(item);
                Some(1)
            }
            WM_COMMAND => {
                self.command(low_word(wparam), high_word(wparam), lparam.pointer_mut::<std::ffi::c_void>());
                Some(0)
            }
            WM_TIMER if wparam == TIMER_CAPTURE => {
                // SAFETY: the timer belongs to this window.
                unsafe { KillTimer(self.window, TIMER_CAPTURE) };
                self.capture_active_application();
                Some(0)
            }
            WM_APP_REFRESH_RULES => {
                self.refresh_learning();
                Some(0)
            }
            WM_APP_HOTKEY_PROBLEM => {
                let problem = self.hotkey_problem.borrow_mut().take();
                if let Some(problem) = problem {
                    w32::message_box(self.window, "Горячая клавиша не сохранена", &problem, MessageKind::Information);
                }
                Some(0)
            }
            WM_APP_SOUND_PROBLEM => {
                let problem = SOUND_PROBLEM.lock().unwrap_or_else(PoisonError::into_inner).take();
                if let Some(problem) = problem {
                    w32::message_box(self.window, "Звуковой файл", &format!("{problem}\nВместо него звучит системный звук."), MessageKind::Error);
                }
                Some(0)
            }
            _ => None,
        }
    }

    /// The window is shown or hidden. An opening tells the hints and asks the system's scheme again, once, on whichever
    /// message says so first: `WM_SHOWWINDOW` does not come when ShowWindow also restores a window hidden while maximized
    /// or minimized, so the controls of such a window were never made and it came up empty (#81). The controls live while
    /// the window is shown: the tray keeps none.
    fn showing(&self, message: ShowMessage) {
        if !message.shown() {
            self.opened.set(false);
            self.release();
            return;
        }
        if !self.opened.replace(true) {
            // The controls take it from the frame as they are made.
            w32::hide_keyboard(self.window);
            (self.services.hints.opened)();
            self.follow_scale();
            let theme = self.theme_setting();
            self.apply_theme(&theme, true);
        }
        // After the scheme, which may have changed the background.
        if message == ShowMessage::ShowWindow(true) {
            // The controls are made before the window appears, but its layers keep nothing of what is painted in a hidden
            // window (Windows 11 build 26200): it stays out of sight on the screen until they are painted there.
            w32::set_cloaked(self.window, true);
            self.build();
            self.unpainted.set(true);
        } else if self.unpainted.replace(false) {
            self.paint_layers();
            w32::set_cloaked(self.window, false);
        } else {
            // Windows did not say it was coming (#81). A window that has its controls keeps them.
            self.build();
        }
    }

    /// Paints the layers of the window, and what is still to be painted of the rest of it.
    fn paint_layers(&self) {
        let (glass, page) = self.open_page().map_or((null_mut(), null_mut()), |page| (page.glass, page.panel));
        for layer in [self.sidebar_glass.get(), self.sidebar.get(), glass, page, self.scroll_bar.get()] {
            if !layer.is_null() {
                w32::paint_now(layer);
            }
        }
        w32::update_now(self.window);
    }

    /// The contents follow what they are grown by (`contents_dpi`): the text size of Windows, which may have changed while
    /// the window was closed, and the size chosen in the window itself. At another DPI they are laid out anew, and the frame
    /// takes the size designed for them, as much of it as the screen holds, where it stands or as near to it as the work area
    /// has room; a maximized frame stays as it is. Whether the controls were made again.
    fn follow_scale(&self) -> bool {
        self.text_scale.set(w32::text_scale_factor());
        // SAFETY: plain queries of the window, which is ours.
        let (window_dpi, shown, maximized) = unsafe {
            let mut shown = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetWindowRect(self.window, &raw mut shown);
            (GetDpiForWindow(self.window).bits::<i32>(), shown, IsZoomed(self.window) != 0)
        };
        let work = work_area_of(shown);
        let layout_dpi = contents_dpi(self.settings(), self.text_scale.get(), window_dpi, work);
        if layout_dpi == self.dpi.get() {
            return false;
        }
        self.rebuild(|| {
            self.dpi.set(layout_dpi);
            if maximized {
                return;
            }
            let (_, _, width, height) = frame_place(layout_dpi, window_dpi, work);
            let (left, top) = kept_on_screen(RECT { right: shown.left + width, bottom: shown.top + height, ..shown }, work);
            // SAFETY: the window is ours.
            unsafe { SetWindowPos(self.window, null_mut(), left, top, width, height, SWP_NOZORDER | SWP_NOACTIVATE) };
        })
    }

    /// Makes the controls again around `change`, if the window has any: they are gone while it runs. The setting that had
    /// the keyboard, as a rule the one just changed, has it again, its row in view. Whether the controls were made again:
    /// those of a window that is not built yet are made when it is shown.
    fn rebuild(&self, change: impl FnOnce()) -> bool {
        let built = self.built.get();
        let focused = self.focused_setting();
        self.release();
        change();
        if built {
            self.build();
            if let Some(path) = focused {
                self.focus_setting(&path);
            }
        }
        built
    }

    /// The setting one of whose controls has the keyboard.
    fn focused_setting(&self) -> Option<String> {
        // SAFETY: a plain query.
        let focus = NonNull::new(unsafe { GetFocus() })?.as_ptr();
        self.settings_controls.borrow().iter().find(|setting| [setting.title, setting.control, setting.pick, setting.reset].contains(&focus)).map(|setting| setting.spec.path.clone())
    }

    /// The setting `path` of the open page has the keyboard, its row in view.
    fn focus_setting(&self, path: &str) {
        let control = self.settings_controls.borrow().iter().find(|setting| setting.spec.path == path).map(|setting| if setting.control.is_null() { setting.title } else { setting.control });
        if let Some(control) = control {
            // SAFETY: the control is ours.
            unsafe { SetFocus(control) };
            self.show_focused();
        }
    }

    /// The page is scrolled as little as shows the whole of the control that has the keyboard, of a setting its whole row.
    fn show_focused(&self) {
        // SAFETY: a plain query.
        let focus = unsafe { GetFocus() };
        let Some(page) = self.open_page().filter(|page| w32::parent_of(focus) == page.panel) else { return };
        let row = self.focused_setting().and_then(|path| self.setting_row(&page, &path)).unwrap_or_else(|| window_rect_in(page.panel, focus));
        let margin = scaled(PAGE_CONTENT_PADDING_Y_PIXELS, self.dpi.get());
        self.scroll_to(&page, page.scroll.get().max(row.bottom + margin - self.page_place().bottom).min(row.top - margin));
    }

    /// Whether the controls were made again.
    fn apply_theme(&self, theme: &str, when_changed: bool) -> bool {
        self.apply_look(dark_theme(theme, system_dark), when_changed)
    }

    /// The scheme stays, the background and the accent colour are asked again: of the settings and of the system. Whether the
    /// controls were made again.
    fn refresh_look(&self) -> bool {
        self.dark.get().is_some_and(|dark| self.apply_look(dark, true))
    }

    /// Whether the controls were made again: those of a window that is not built yet are made when it is shown.
    fn apply_look(&self, dark: bool, when_changed: bool) -> bool {
        let (wanted, accent) = (window_backdrop(&self.backdrop_setting(), backdrop_system()), self.accent_setting());
        let shown = self.dark.get().map(|shown| (shown, self.backdrop.get()));
        let recoloured = self.accent.replace(accent) != accent;
        if !look_rebuilds(shown, (dark, wanted), when_changed) {
            if recoloured {
                self.set_colours(dark);
                if let Some(resources) = self.resources.borrow_mut().as_mut() {
                    resources.brushes.palette = self.palette();
                }
                // The controls stay: made again, they left the window empty until they were there. Painting the frame with all
                // its children does not reach the layers.
                w32::paint_now(self.window);
                self.paint_layers();
            }
            return false;
        }
        self.rebuild(|| {
            self.dark.set(Some(dark));
            w32::set_title_bar_dark(self.window, dark);
            self.apply_backdrop(wanted);
            self.set_colours(dark);
        })
    }

    fn set_colours(&self, dark: bool) {
        let (backdrop, accent) = (self.backdrop.get(), self.accent.get());
        self.colours.set(colours(dark, backdrop, accent));
    }

    /// Asks DWM for the material, only when it changes; one Windows refuses leaves the window solid.
    fn apply_backdrop(&self, wanted: WindowBackdrop) {
        let mut shown = wanted;
        if let Some(request) = dwm_backdrop_request(wanted, self.dwm.get()) {
            if w32::set_window_backdrop(self.window, request) {
                self.dwm.set(request);
            } else {
                crate::log::error(LOGGER, &format!("DWM did not take the window background {request:?}; the window stays solid"));
                w32::set_window_backdrop(self.window, DwmBackdrop::Default);
                self.dwm.set(DwmBackdrop::Default);
                shown = WindowBackdrop::Solid;
            }
        }
        self.backdrop.set(shown);
        w32::set_clip_children(self.window, shown == WindowBackdrop::Solid);
    }

    /// Makes the controls of the frame and of the page that is open.
    fn build(&self) {
        if self.built.get() {
            return;
        }
        self.built.set(true);
        let dark = self.dark.get().unwrap_or(false);
        let dpi = self.dpi.get();
        let key = w32::solid_brush(self.key());
        *self.resources.borrow_mut() = Some(Resources { fonts: Fonts::new(dpi), brushes: Brushes::new(self.palette()), key });
        // The frame takes the colours of the new look at once: after a material was given up it kept the black that had
        // let the material through, and showed it for as long as the controls took to make.
        w32::erase_now(self.window);
        self.actions.borrow_mut().clear();
        self.build_sidebar();
        // Over a material the window draws the bar, a thumb alone: the one of Windows runs in a strip that hides the material.
        let bar = if self.has_backdrop() {
            w32::create_window(BAR_CLASS, "", WS_CHILD | WS_VISIBLE, WS_EX_LAYERED, self.window, 0, (0, 0, 0, 0))
        } else {
            w32::create_window("SCROLLBAR", "", WS_CHILD | WS_VISIBLE | SBS_VERT.to::<u32>(), WS_EX_LAYERED, self.window, 0, (0, 0, 0, 0))
        };
        w32::set_layer(bar, None, 0);
        w32::apply_control_theme(bar, dark, Themed::Explorer);
        self.scroll_bar.set(bar);
        self.layout_frame();
        // The sidebar and the page come up together, painted.
        let sidebar = self.sidebar.get();
        if !sidebar.is_null() {
            w32::paint_now(sidebar);
        }
        self.show_page(self.active.get());
        if !sidebar.is_null() {
            w32::set_layer(sidebar, self.layer_key(), u8::MAX);
            w32::paint_now(self.sidebar_glass.get());
            w32::set_layer(self.sidebar_glass.get(), self.layer_key(), NAVIGATION_HOVER_OPACITY);
        }
        w32::set_menu_scheme(dark);
        w32::update_now(self.window);
    }

    /// Destroys every control and releases the fonts and brushes.
    fn release(&self) {
        if !self.built.get() {
            return;
        }
        self.save_typed();
        self.built.set(false);
        if self.test_focused.replace(false) {
            self.services.engine.set_test_field_focused(false);
        }
        let pages: Vec<Option<Rc<Page>>> = self.pages.borrow_mut().iter_mut().map(Option::take).collect();
        for page in pages.into_iter().flatten() {
            w32::destroy(page.panel);
            w32::destroy(page.glass);
        }
        self.hovered.set(null_mut());
        let controls = std::mem::take(&mut *self.controls.borrow_mut());
        for hwnd in controls.navigation.iter().chain(controls.sidebar_labels.iter()) {
            w32::destroy(*hwnd);
        }
        w32::destroy(controls.tooltip);
        w32::destroy(self.sidebar.replace(null_mut()));
        w32::destroy(self.sidebar_glass.replace(null_mut()));
        self.grabbed.set(None);
        w32::destroy(self.scroll_bar.replace(null_mut()));
        // The fields of the abbreviation editor are gone with the page: what they show next is a new abbreviation.
        self.state.borrow_mut().snippet_editor.start_new();
        self.end_picking();
        self.settings_controls.borrow_mut().clear();
        self.actions.borrow_mut().clear();
        if let Some(resources) = self.resources.borrow_mut().take() {
            resources.fonts.destroy();
            resources.brushes.destroy();
            w32::delete_object(resources.key);
        }
    }

    /// Saves the field that has the keyboard, before it is destroyed. A field saves what was typed into it when it lets the
    /// keyboard go, and one destroyed first never did: the window is told that it is about to be hidden while the field
    /// still has the keyboard, so a value typed just before the window was closed was lost without a word.
    fn save_typed(&self) {
        // SAFETY: a plain query.
        let focus = unsafe { GetFocus() };
        let typed = |kind| matches!(kind, ControlKind::Int | ControlKind::Float | ControlKind::Text);
        let index = self.settings_controls.borrow().iter().position(|setting| setting.control == focus && typed(setting.spec.kind));
        if let Some(index) = index {
            self.save_control(index);
        }
    }

    fn new_id(&self, action: Action) -> usize {
        let mut actions = self.actions.borrow_mut();
        actions.push(action);
        ID_BASE + actions.len() - 1
    }

    fn fonts(&self) -> std::cell::Ref<'_, Fonts> {
        std::cell::Ref::map(self.resources.borrow(), |resources| &resources.as_ref().expect("built").fonts)
    }

    fn build_sidebar(&self) {
        let dpi = self.dpi.get();
        let mut controls = Controls::default();
        // Over a material the sidebar is a layer of its own, painted in the colour key where the material shows; with the
        // solid background its controls sit on the frame, as they always have.
        let parent = if self.has_backdrop() {
            let client = w32::client_rect(self.window);
            let sidebar = w32::create_window(
                SIDEBAR_CLASS,
                "",
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
                WS_EX_CONTROLPARENT | WS_EX_LAYERED,
                self.window,
                0,
                (0, 0, scaled(DESKTOP_SIDEBAR_WIDTH_PIXELS, dpi), client.bottom),
            );
            w32::set_layer(sidebar, self.layer_key(), 0);
            self.sidebar.set(sidebar);
            // Made later, it lies under the sidebar.
            let glass = w32::create_window(GLASS_CLASS, "", WS_CHILD | WS_VISIBLE, WS_EX_LAYERED, self.window, 0, (0, 0, scaled(DESKTOP_SIDEBAR_WIDTH_PIXELS, dpi), client.bottom));
            w32::set_layer(glass, self.layer_key(), 0);
            self.sidebar_glass.set(glass);
            sidebar
        } else {
            self.window
        };
        let label = |text: &str, font: windows_sys::Win32::Graphics::Gdi::HFONT| {
            let hwnd = w32::create_window("STATIC", text, WS_CHILD | WS_VISIBLE | SS_LEFT | SS_NOPREFIX | SS_ENDELLIPSIS, 0, parent, 0, (0, 0, 10, 10));
            w32::set_font(hwnd, font);
            hwnd
        };
        let fonts = self.fonts();
        controls.sidebar_labels.push(label("KeySwitch", fonts.brand));
        controls.sidebar_labels.push(label("умная раскладка EN / RU", fonts.base));
        for (index, (_, title)) in PAGE_NAMES.iter().enumerate() {
            let id = self.new_id(Action::Navigate(index));
            let button = w32::create_window("BUTTON", title, WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW.to::<u32>(), 0, parent, id, (0, 0, 10, 10));
            controls.navigation.push(button);
        }
        let state = self.state.borrow();
        controls.sidebar_layout = label(&state.layout, fonts.base);
        controls.sidebar_status = label(&state.status, fonts.base);
        controls.sidebar_labels.push(controls.sidebar_layout);
        controls.sidebar_labels.push(controls.sidebar_status);
        drop(state);
        // The tooltip of the reset buttons.
        let tooltip = w32::create_window("tooltips_class32", "", WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX, 0, self.window, 0, (CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT));
        // The visual style would ignore the colours: the Python's hint is white on #2b3040 in both schemes.
        let empty = wide("");
        // SAFETY: the strings are NUL-terminated and live through the call.
        unsafe { windows_sys::Win32::UI::Controls::SetWindowTheme(tooltip, empty.as_ptr(), empty.as_ptr()) };
        // After the style: a tooltip takes the system's own font again when its style changes, and stayed small beside the
        // text of a larger window.
        w32::set_font(tooltip, fonts.base);
        w32::send(tooltip, TTM_SETTIPBKCOLOR, 0x0040_302b, 0);
        w32::send(tooltip, TTM_SETTIPTEXTCOLOR, 0x00ff_ffff, 0);
        // A whole description wraps instead of running across the screen.
        w32::send(tooltip, TTM_SETMAXTIPWIDTH, 0, scaled(SETTINGS_TOOLTIP_WIDTH_PIXELS, dpi).to::<isize>());
        controls.tooltip = tooltip;
        drop(fonts);
        *self.controls.borrow_mut() = controls;
    }

    /// Places the sidebar and the page panels.
    fn layout_frame(&self) {
        if !self.built.get() {
            return;
        }
        let dpi = self.dpi.get();
        let client = w32::client_rect(self.window);
        let sidebar_width = scaled(DESKTOP_SIDEBAR_WIDTH_PIXELS, dpi);
        let (pad_x, pad_y, item_x) =
            (scaled(SIDEBAR_PADDING_X_PIXELS, dpi), scaled(SIDEBAR_PADDING_Y_PIXELS, dpi), scaled(SIDEBAR_ITEM_PADDING_X_PIXELS, dpi));
        let controls = self.controls.borrow();
        let fonts = self.fonts();
        let inner = sidebar_width - 2 * pad_x;
        let mut y = pad_y;
        let place = |hwnd: HWND, x: i32, y: i32, w: i32, h: i32| {
            // SAFETY: the control is ours.
            unsafe { MoveWindow(hwnd, x, y, w, h, 1) };
        };
        let brand_height = w32::line_height(fonts.brand);
        place(controls.sidebar_labels[0], pad_x + item_x, y, inner - item_x, brand_height);
        y += brand_height + scaled(SIDEBAR_BRAND_PADDING_BOTTOM_PIXELS, dpi);
        let line = w32::line_height(fonts.base);
        place(controls.sidebar_labels[1], pad_x + item_x, y, inner - item_x, line);
        y += line + scaled(SIDEBAR_SUBTITLE_PADDING_BOTTOM_PIXELS, dpi);
        for button in &controls.navigation {
            let height = scaled(NAVIGATION_BUTTON_HEIGHT_PIXELS, dpi);
            place(*button, pad_x, y, inner, height);
            y += height + scaled(NAVIGATION_BUTTON_SPACING_PIXELS, dpi);
        }
        y += scaled(SIDEBAR_SEPARATOR_PADDING_Y_PIXELS, dpi) * 2 + 1;
        place(controls.sidebar_layout, pad_x + item_x, y, inner - item_x, line);
        y += line + scaled(SIDEBAR_STATUS_PADDING_TOP_PIXELS, dpi);
        place(controls.sidebar_status, pad_x + item_x, y, inner - item_x, line);
        drop(fonts);
        drop(controls);
        // Painted before the window shows its new size.
        self.relayout_open();
        let sidebar = self.sidebar.get();
        if !sidebar.is_null() && w32::client_rect(sidebar).bottom != client.bottom {
            let layers = [self.sidebar_glass.get(), sidebar];
            for layer in layers {
                place(layer, 0, 0, sidebar_width, client.bottom);
            }
            w32::paint_whole(&layers);
        }
        w32::invalidate(self.window);
    }

    fn erase_frame(&self, hdc: HDC) {
        if self.has_backdrop() {
            // The material shows through all of the frame: the sidebar and the pages are layers over it.
            w32::fill_rect(hdc, &w32::client_rect(self.window), w32::material_brush());
            return;
        }
        // Under the pages lies their own background: Windows now and then shows a page moved a frame before the part of it
        // that came into view.
        let Some(resources) = self.resources.borrow().as_ref().map(|resources| (resources.brushes.sidebar, resources.brushes.content, resources.brushes.palette)) else {
            return;
        };
        let (sidebar, content, palette) = resources;
        let dpi = self.dpi.get();
        let client = w32::client_rect(self.window);
        let width = scaled(DESKTOP_SIDEBAR_WIDTH_PIXELS, dpi);
        w32::fill_rect(hdc, &RECT { left: 0, top: 0, right: width, bottom: client.bottom }, sidebar);
        w32::fill_rect(hdc, &RECT { left: width, top: 0, right: client.right, bottom: client.bottom }, content);
        // The separator under the navigation.
        if let Some(button) = self.controls.borrow().navigation.last().copied() {
            let rect = window_rect_in(self.window, button);
            let y = rect.bottom + scaled(SIDEBAR_SEPARATOR_PADDING_Y_PIXELS, dpi);
            let pad = scaled(SIDEBAR_PADDING_X_PIXELS, dpi);
            let brush = w32::solid_brush(palette.sidebar_muted);
            w32::fill_rect(hdc, &RECT { left: pad, top: y, right: width - pad, bottom: y + 1 }, brush);
            w32::delete_object(brush);
        }
    }

    fn frame_ctlcolor(&self, hdc: HDC, control: HWND) -> Option<LRESULT> {
        let resources = self.resources.borrow();
        let resources = resources.as_ref()?;
        let palette = resources.brushes.palette;
        let controls = self.controls.borrow();
        let muted = controls.sidebar_labels.get(1) == Some(&control) || controls.sidebar_status == control;
        if self.has_backdrop() {
            // Over the material: the text of the pages, on the colour key.
            w32::set_label_colors(hdc, if muted { self.fills().muted } else { palette.foreground }.colorref(), self.key_color());
            return Some(resources.key.to::<LRESULT>());
        }
        w32::set_label_colors(hdc, if muted { palette.sidebar_muted } else { palette.sidebar_text }.colorref(), palette.sidebar.colorref());
        Some(resources.brushes.sidebar.to::<LRESULT>())
    }

    /// The colour key of the layers over the material, for the scheme and the material of the window.
    fn key(&self) -> Rgb {
        backdrop_key(self.dark.get().unwrap_or(false), self.backdrop.get())
    }

    fn key_color(&self) -> u32 {
        self.key().colorref()
    }

    /// The fills of the pages over the material.
    fn fills(&self) -> Glass {
        self.colours.get().1
    }

    /// What the controls that draw themselves are drawn with over a material.
    fn ink(&self) -> Option<Ink> {
        self.has_backdrop().then(|| Ink { key: self.key(), accent: self.fills().accent_text })
    }

    /// The colour key of a layer of the window; none with the solid background, where a layer is opaque all over.
    fn layer_key(&self) -> Option<u32> {
        self.has_backdrop().then(|| self.key_color())
    }

    /// The sidebar's layer over the material: the colour key, and the separator under the navigation.
    fn sidebar_message(&self, sidebar: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_ERASEBKGND => {
                let hdc = wparam.pointer_mut::<std::ffi::c_void>();
                let resources = self.resources.borrow();
                let resources = resources.as_ref()?;
                let brushes = &resources.brushes;
                let client = w32::client_rect(sidebar);
                w32::fill_rect(hdc, &client, resources.key);
                if let Some(button) = self.controls.borrow().navigation.last().copied() {
                    let dpi = self.dpi.get();
                    let y = window_rect_in(sidebar, button).bottom + scaled(SIDEBAR_SEPARATOR_PADDING_Y_PIXELS, dpi);
                    let pad = scaled(SIDEBAR_PADDING_X_PIXELS, dpi);
                    let brush = w32::solid_brush(brushes.palette.line);
                    w32::fill_rect(hdc, &RECT { left: pad, top: y, right: client.right - pad, bottom: y + 1 }, brush);
                    w32::delete_object(brush);
                }
                Some(1)
            }
            WM_CTLCOLORBTN => Some(w32::no_brush().to::<LRESULT>()),
            WM_CTLCOLORSTATIC => self.frame_ctlcolor(wparam.pointer_mut::<std::ffi::c_void>(), lparam.pointer_mut::<std::ffi::c_void>()),
            WM_DRAWITEM => {
                // SAFETY: for this message `lparam` points at the structure the system gave.
                let item = unsafe { &*lparam.pointer::<DRAWITEMSTRUCT>() };
                self.draw_item(item);
                Some(1)
            }
            WM_COMMAND => {
                self.command(low_word(wparam), high_word(wparam), lparam.pointer_mut::<std::ffi::c_void>());
                Some(0)
            }
            _ => None,
        }
    }

    fn draw_item(&self, item: &DRAWITEMSTRUCT) {
        w32::at_once(item.hDC, &item.rcItem, |hdc| self.draw_item_on(&DRAWITEMSTRUCT { hDC: hdc, ..*item }));
    }

    fn draw_item_on(&self, item: &DRAWITEMSTRUCT) {
        let id = item.CtlID.to::<usize>();
        let action = id.checked_sub(ID_BASE).and_then(|index| self.actions.borrow().get(index).copied());
        let resources = self.resources.borrow();
        let Some(resources) = resources.as_ref() else { return };
        match action {
            Some(Action::Navigate(index)) => {
                let selected = index == self.active.get();
                let (palette, dpi) = (resources.brushes.palette, self.dpi.get());
                // Over the material the names of the pages are in the colour of the pages' text.
                let (ground, radius, text) = if self.has_backdrop() {
                    (self.key(), scaled(FACE_CORNER_PIXELS, dpi), palette.foreground)
                } else {
                    (palette.sidebar, 0, palette.sidebar_text)
                };
                let (face, text) = if selected {
                    (palette.open, palette.on_open)
                } else if self.hovered.get() == item.hwndItem && !self.has_backdrop() {
                    (palette.navigation_hover, text)
                } else {
                    // Over the material the page under the pointer is lit by the layer under the sidebar.
                    (ground, text)
                };
                w32::draw_navigation(item, face, ground, radius, text, resources.fonts.base, dpi);
            }
            Some(Action::Setting(_)) => w32::draw_choice(item, &resources.brushes, resources.fonts.base, self.dpi.get(), false, self.ink()),
            Some(Action::Button(_) | Action::Reset(_) | Action::PickHotkey(_) | Action::Hint(..)) => {
                let (hdc, rect, palette) = (item.hDC, item.rcItem, resources.brushes.palette);
                w32::fill_rect(hdc, &rect, resources.key);
                if w32::shown_focus(item) {
                    self.draw_focus(hdc, &rect, palette);
                }
                let color = if item.itemState & ODS_DISABLED == 0 { palette.foreground } else { self.fills().muted };
                w32::draw_line(hdc, &w32::text_of(item.hwndItem), &rect, w32::font_of(item.hwndItem), color.colorref(), DT_CENTER);
                self.repaint_face(item.hwndItem);
            }
            _ => {}
        }
    }

    // ----------------------------------------------------------------------------------------------- the pages

    fn show_page(&self, index: usize) {
        let before = self.active.replace(index);
        if !self.built.get() {
            return;
        }
        if before == index && self.open_page().is_some_and(|page| w32::not_hidden(page.panel)) {
            // The page in sight stays as it is: it was painted anew on the screen, half drawn for a moment, and its lists went
            // back to their beginning.
            return;
        }
        // The sidebar tells of the press at once: a page opened for the first time takes a moment to make.
        for button in [before, index] {
            w32::paint_now(self.controls.borrow().navigation[button]);
        }
        let page = self.ensure_page(index);
        match PAGE_NAMES[index].0 {
            "history" => self.refresh_history(),
            "exclusions" => {
                self.refresh_exclusion_lists();
                if self.state.borrow().catalog.is_empty() {
                    self.load_catalog();
                }
            }
            "updates" => self.show_update_view(&update_view(&self.services.updates.snapshot())),
            "maintenance" => {
                self.refresh_learning();
                self.refresh_snippets();
                self.refresh_log_state();
            }
            "about" => self.refresh_diagnostics(),
            _ => {}
        }
        self.relayout(&page);
        self.reveal(&page);
    }

    /// Shows the page in place of the one that was open once it is painted whole: the page before stays in sight until
    /// then, and gives way to it over a few frames of the screen. A page shown first and painted by the message loop came
    /// up white over a material, its texts and fields one after another.
    fn reveal(&self, page: &Page) {
        for layer in page.layers() {
            if w32::make_layer(layer, true) {
                w32::set_layer(layer, self.layer_key(), 0);
            }
            // SAFETY: the window is ours.
            unsafe { ShowWindow(layer, SW_SHOW) };
            w32::paint_now(layer);
        }
        let others: Vec<Rc<Page>> = self.pages.borrow().iter().flatten().filter(|other| other.panel != page.panel).cloned().collect();
        self.show_scroll_bar(page);
        if others.iter().any(|other| w32::not_hidden(other.panel)) {
            w32::for_frames(PAGE_FADE_MS, |part| {
                for other in others.iter().filter(|other| w32::not_hidden(other.panel)) {
                    self.set_opacity(other, u8::MAX - part);
                }
                self.set_opacity(page, part);
            });
        }
        for other in &others {
            self.set_opacity(other, 0);
        }
        self.set_opacity(page, u8::MAX);
        for other in others {
            for layer in other.layers() {
                // SAFETY: the window is ours.
                unsafe { ShowWindow(layer, SW_HIDE) };
                // Its picture is given back: the page is painted anew when it is opened again.
                w32::make_layer(layer, false);
            }
        }
    }

    /// How much of the page is seen, of 255: at 0 nothing of its layers is.
    fn set_opacity(&self, page: &Page, part: u8) {
        if !page.glass.is_null() {
            w32::set_layer(page.glass, self.layer_key(), (u32::from(self.fills().opacity) * u32::from(part) / 255).low::<u8>());
        }
        w32::set_layer(page.panel, self.layer_key(), part);
    }

    fn ensure_page(&self, index: usize) -> Rc<Page> {
        if let Some(page) = self.pages.borrow()[index].clone() {
            return page;
        }
        // The page is a layer: opaque, over a material save its background in the colour key, where the material shows. It
        // is not seen before it is painted (`reveal`).
        let panel = w32::create_window(PAGE_CLASS, "", WS_CHILD | WS_CLIPCHILDREN, WS_EX_CONTROLPARENT | WS_EX_LAYERED, self.window, 0, (0, 0, 0, 0));
        // A child window made later lies under the earlier ones: this one, with the fills of the page, under the page.
        let glass = if self.has_backdrop() { w32::create_window(GLASS_CLASS, "", WS_CHILD, WS_EX_LAYERED, self.window, 0, (0, 0, 0, 0)) } else { null_mut() };
        let page = Rc::new(Page {
            panel,
            glass,
            faces: RefCell::new(HashMap::new()),
            placed: RefCell::new(HashMap::new()),
            bars: RefCell::new(Vec::new()),
            columns: RefCell::new(HashMap::new()),
            nodes: RefCell::new(Vec::new()),
            scroll: Cell::new(0),
            content_height: Cell::new(0),
            styles: RefCell::new(HashMap::new()),
            marked: RefCell::new(None),
        });
        self.set_opacity(&page, 0);
        self.pages.borrow_mut()[index] = Some(page.clone());
        let hint = settings_page(index).and_then(|hint_page| (self.services.hints.card)(hint_page));
        let nodes = {
            let mut builder = Builder { ui: self, page: &page, panel };
            let (title, subtitle) = self.page_texts(index);
            let mut nodes = vec![
                builder.label(&title, LabelStyle::PageTitle, 0, 0),
                builder.label(&subtitle, LabelStyle::PageSubtitle, 0, scaled(PAGE_CAPTION_PADDING_TOP_PIXELS, self.dpi.get())),
            ];
            if let Some(view) = &hint {
                nodes.push(builder.hint_card(view));
            }
            nodes.extend(match PAGE_NAMES[index].0 {
                "overview" => builder.overview(),
                "autocorrection" => builder.autocorrection(),
                "layouts" => builder.layouts(),
                "hotkeys" => builder.hotkeys(),
                "exclusions" => builder.exclusions(),
                "appearance" => builder.appearance(),
                "history" => builder.history(),
                "updates" => builder.updates(),
                "maintenance" => builder.maintenance(),
                _ => builder.about(),
            });
            nodes
        };
        *page.nodes.borrow_mut() = nodes;
        if let Some(HintView { place: Place::Settings { control: Some(control), .. }, .. }) = hint {
            self.set_marked(&page, Some(control));
        }
        page
    }

    fn page_texts(&self, index: usize) -> (String, String) {
        let (title, subtitle) = match PAGE_NAMES[index].0 {
            // No claim that the program works: the lines under it may say why it does not.
            "overview" => ("Обзор", "Автоматическая замена раскладки выполняется локально после завершения слова."),
            "autocorrection" => ("Автокоррекция", "Настройте точность распознавания, обучение и события завершения слова."),
            "layouts" => ("Раскладки EN / RU", "KeySwitch находит установленные английскую и русскую HKL и сохраняет выбранный пользователем язык."),
            "hotkeys" => ("Горячие клавиши", "Комбинации работают глобально. Нажмите «Задать» и само сочетание или впишите его: Ctrl, Alt, Shift, Super (клавиша Win), Pause, буквы."),
            "exclusions" => ("Исключения", "В исключённых программах KeySwitch наблюдает раскладку, но не заменяет введённые слова."),
            "appearance" => ("Внешний вид и система", "Настройте автозагрузку после входа в Windows, трей, уведомления и локальную историю."),
            "history" => ("История исправлений", "Сохраняются только пары слов, время, приложение и уверенность — не полный поток клавиатуры."),
            "updates" => ("Обновления", "KeySwitch проверяет стабильные выпуски, сверяет SHA-256 и может тихо обновиться с автоматическим перезапуском."),
            "maintenance" => ("Обслуживание", "Управляйте локальными правилами, настройками и расположением данных KeySwitch."),
            _ => return (format!("KeySwitch {}", crate::windows_app::VERSION), "Локальное приложение автоматического исправления раскладки для Windows, Linux и macOS.".to_owned()),
        };
        (title.to_owned(), subtitle.to_owned())
    }

    fn page_of(&self, panel: HWND) -> Option<Rc<Page>> {
        self.pages.borrow().iter().flatten().find(|page| page.panel == panel).cloned()
    }

    // ------------------------------------------------------------------------------------------ page layout

    /// The place the window has for a page, its scroll bar included: all that the sidebar leaves.
    fn page_place(&self) -> RECT {
        let client = w32::client_rect(self.window);
        let left = scaled(DESKTOP_SIDEBAR_WIDTH_PIXELS, self.dpi.get());
        RECT { left, top: 0, right: client.right.max(left), bottom: client.bottom }
    }

    /// The background of a page: over a material the colour key, where the material shows.
    fn page_brush(&self) -> Option<HBRUSH> {
        let backdrop = self.has_backdrop();
        self.resources.borrow().as_ref().map(|resources| if backdrop { resources.key } else { resources.brushes.content })
    }

    fn open_page(&self) -> Option<Rc<Page>> {
        self.pages.borrow().get(self.active.get()).cloned().flatten()
    }

    /// Lays the page out as wide as its place, less the scroll bar when it is taller than that, and as tall as its
    /// contents: it is painted whole, and the window shows the part it is scrolled to.
    /// A page that is not open is laid out when it is opened (`show_page`).
    fn relayout(&self, page: &Rc<Page>) {
        let Ok(mut nodes) = page.nodes.try_borrow_mut() else { return };
        if !self.built.get() || !self.open_page().is_some_and(|open| Rc::ptr_eq(&open, page)) {
            return;
        }
        let place = self.page_place();
        let mut width = place.right - place.left;
        let (mut content, mut moves) = self.lay_out(page, &mut nodes, width, place.bottom);
        if content > place.bottom {
            width = (width - w32::scroll_bar_width(self.window)).max(0);
            (content, moves) = self.lay_out(page, &mut nodes, width, place.bottom);
        }
        drop(nodes);
        page.content_height.set(content);
        page.scroll.set(page.scroll.get().clamp(0, (content - place.bottom).max(0)));
        if self.has_backdrop() {
            self.set_into_faces(page, &mut moves);
        }
        {
            let mut placed = page.placed.borrow_mut();
            moves.retain(|&(control, x, y, width, height)| {
                let place = RECT { left: x, top: y, right: x + width, bottom: y + height };
                !placed.insert(control.to::<isize>(), place).is_some_and(|before| w32::same(&before, &place))
            });
        }
        for &(control, ..) in &moves {
            self.place_tip(page, control);
        }
        // Each window moved is painted anew rather than from its old pixels: a text that wraps at another width kept the
        // pieces of its old lines where they still fell inside the new rectangle.
        // Nothing is painted before all stand where they go. The scroll bars of the lists are shown and hidden meanwhile (`follow_scrolled`).
        let bars: Vec<HWND> = page.bars.borrow().iter().map(|bar| bar.window).collect();
        w32::held_still(moves.iter().map(|&(control, ..)| control).filter(|control| !bars.contains(control)), || {
            apply_moves(&moves, SWP_NOCOPYBITS | SWP_NOREDRAW);
            for &(control, _, _, width, _) in &moves {
                let columns = page.columns.borrow().get(&control.to::<isize>()).cloned();
                if let Some(columns) = columns {
                    w32::list_view_fit(control, &columns, width - w32::scroll_bar_width(self.window));
                }
            }
        });
        let (before, height) = (w32::client_rect(page.panel), content.max(place.bottom));
        apply_moves(&page.layers().map(|layer| (layer, place.left, -page.scroll.get(), width, height)).collect::<Vec<_>>(), 0);
        // A page that is not in sight is painted whole when it is shown (`reveal`).
        // SAFETY: a plain query.
        if unsafe { IsWindowVisible(page.panel) } == 0 {
            return;
        }
        // With nothing moved the page is as it was, and is not painted again.
        if !moves.is_empty() || (before.right, before.bottom) != (width, height) {
            if let Some(brush) = self.page_brush() {
                page.layers().for_each(|layer| w32::fill_grown(layer, &before, brush));
            }
            w32::paint_whole(&page.layers().collect::<Vec<_>>());
        }
        self.show_scroll_bar(page);
    }

    /// Where every control of the page goes at this width, and how tall the page is then.
    fn lay_out(&self, page: &Page, nodes: &mut [Node], width: i32, viewport: i32) -> (i32, Vec<(HWND, i32, i32, i32, i32)>) {
        let dpi = self.dpi.get();
        let (pad_x, pad_y) = (scaled(PAGE_PADDING_X_PIXELS, dpi), scaled(PAGE_CONTENT_PADDING_Y_PIXELS, dpi));
        let fonts = self.fonts();
        let mut context = Layout { cards: self.has_backdrop(), dpi, fonts: &fonts, moves: Vec::new(), viewport, page };
        let end = layout_nodes(nodes, pad_x, (width - 2 * pad_x).max(scaled(120, dpi)), pad_y, &mut context);
        (end + pad_y - scaled(SECTION_BOTTOM_MARGIN_PIXELS, dpi).min(end), context.moves)
    }

    /// The scroll bar says where the open page stands, and is not seen beside one the window shows whole.
    fn show_scroll_bar(&self, page: &Page) {
        let (bar, place, content) = (self.scroll_bar.get(), self.page_place(), page.content_height.get());
        let width = w32::scroll_bar_width(self.window);
        if self.has_backdrop() {
            // SAFETY: the bar is ours.
            unsafe { SetWindowPos(bar, null_mut(), place.right - width, 0, width, place.bottom, SWP_NOZORDER | SWP_NOACTIVATE) };
            w32::paint_now(bar);
            w32::set_layer(bar, self.layer_key(), if content > place.bottom { u8::MAX } else { 0 });
            return;
        }
        let info = SCROLLINFO { cbSize: (size_of::<SCROLLINFO>()).low::<u32>(), fMask: SIF_RANGE | SIF_PAGE | SIF_POS, nMin: 0, nMax: content.max(1) - 1, nPage: place.bottom.max(0).bits::<u32>(), nPos: page.scroll.get(), nTrackPos: 0 };
        // SAFETY: the bar is ours; the structure is fully initialised and lives through the call.
        unsafe {
            SetWindowPos(bar, null_mut(), place.right - width, 0, width, place.bottom, SWP_NOZORDER | SWP_NOACTIVATE);
            SetScrollInfo(bar, SB_CTL, &raw const info, 1);
        }
        w32::paint_now(bar);
        w32::set_layer(bar, None, if content > place.bottom { u8::MAX } else { 0 });
    }

    /// Shows the page from `target` down. Nothing is painted: the page is a layer that has all of itself painted, and
    /// Windows shows another part of it. Moved as pixels of the window, with the strip that came into view painted after,
    /// a page smeared: the strip waited for a pause of the wheel, and each step moved it on as it was, a line repeated
    /// down to the edge.
    fn scroll_to(&self, page: &Page, target: i32) {
        let place = self.page_place();
        let target = target.clamp(0, (page.content_height.get() - place.bottom).max(0));
        if target == page.scroll.get() {
            return;
        }
        page.scroll.set(target);
        let info = SCROLLINFO { cbSize: (size_of::<SCROLLINFO>()).low::<u32>(), fMask: SIF_POS, nMin: 0, nMax: 0, nPage: 0, nPos: target, nTrackPos: 0 };
        apply_moves(&page.layers().map(|layer| (layer, place.left, -target, 0, 0)).collect::<Vec<_>>(), SWP_NOSIZE);
        if self.has_backdrop() {
            w32::invalidate(self.scroll_bar.get());
            return;
        }
        // SAFETY: the bar is ours; the structure is fully initialised and lives through the call.
        unsafe { SetScrollInfo(self.scroll_bar.get(), SB_CTL, &raw const info, 1) };
    }

    /// A press on the scroll bar or a pull of its thumb: `code` of `WM_VSCROLL`.
    fn scroll_by_bar(&self, code: i32) {
        let Some(page) = self.open_page() else { return };
        let (step, height, current) = (scaled(PAGE_SCROLL_STEP_PIXELS, self.dpi.get()), self.page_place().bottom, page.scroll.get());
        let mut info = SCROLLINFO { cbSize: (size_of::<SCROLLINFO>()).low::<u32>(), fMask: SIF_TRACKPOS, nMin: 0, nMax: 0, nPage: 0, nPos: 0, nTrackPos: 0 };
        // SAFETY: the structure is initialised and lives through the call.
        unsafe { GetScrollInfo(self.scroll_bar.get(), SB_CTL, &raw mut info) };
        let target = match code {
            SB_LINEUP => current - step,
            SB_LINEDOWN => current + step,
            SB_PAGEUP => current - height,
            SB_PAGEDOWN => current + height,
            SB_TOP => 0,
            SB_BOTTOM => page.content_height.get(),
            SB_THUMBTRACK => info.nTrackPos,
            _ => current,
        };
        self.scroll_to(&page, target);
    }

    fn page_message(&self, panel: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_ERASEBKGND => {
                w32::fill_rect(wparam.pointer_mut::<std::ffi::c_void>(), &w32::client_rect(panel), self.page_brush()?);
                Some(1)
            }
            WM_PAINT => {
                self.paint_page(panel);
                Some(0)
            }
            WM_PRINTCLIENT => {
                self.paint_cards(panel, wparam.pointer_mut::<std::ffi::c_void>());
                Some(0)
            }
            WM_UPDATEUISTATE => {
                // Windows does not know of the line around a list that has the keyboard, which the window draws.
                // SAFETY: a plain query.
                let focus = unsafe { GetFocus() };
                if w32::parent_of(focus) == panel {
                    self.repaint_face(focus);
                    w32::invalidate(focus);
                }
                None
            }
            WM_MOUSEWHEEL => {
                let page = self.page_of(panel)?;
                let notches = ((wparam >> 16).low::<u16>()).bits::<i16>().to::<i32>();
                let lines = -notches * WHEEL_STEPS_PER_NOTCH * scaled(PAGE_SCROLL_STEP_PIXELS, self.dpi.get()) / WHEEL_DELTA;
                self.scroll_to(&page, page.scroll.get() + lines);
                Some(0)
            }
            WM_COMMAND => {
                let (code, control) = (high_word(wparam), lparam.pointer_mut::<std::ffi::c_void>());
                self.repaint_told(control, code);
                self.command(low_word(wparam), code, control);
                Some(0)
            }
            WM_NOTIFY => {
                // SAFETY: for this message `lparam` points at a notification structure that starts with an NMHDR.
                let header = unsafe { &*lparam.pointer::<NMHDR>() };
                if matches!(header.code, NM_SETFOCUS | NM_KILLFOCUS) {
                    self.repaint_face(header.hwndFrom);
                }
                Some(self.notify(header, lparam))
            }
            WM_DRAWITEM => {
                // SAFETY: for this message `lparam` points at the structure the system gave.
                let item = unsafe { &*lparam.pointer::<DRAWITEMSTRUCT>() };
                self.draw_item(item);
                Some(1)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
                let page = self.page_of(panel)?;
                let resources = self.resources.borrow();
                let resources = resources.as_ref()?;
                let palette = resources.brushes.palette;
                let hdc = wparam.pointer_mut::<std::ffi::c_void>();
                let control = lparam.pointer_mut::<std::ffi::c_void>();
                if message == WM_CTLCOLORBTN && w32::drawn_by_parent(control) {
                    // Filled before it was drawn, a check box was now and then on the screen empty.
                    return Some(w32::no_brush().to::<LRESULT>());
                }
                // Over a material all that stands on the page is on the colour key, through which its card or its face shows.
                let ink = self.ink().map(|ink| (ink, self.fills().muted));
                if message == WM_CTLCOLOREDIT || message == WM_CTLCOLORLISTBOX {
                    // The list a drop-down list drops is a window of its own over the page.
                    let (ground, brush) = match ink {
                        Some((ink, _)) if w32::parent_of(control) == panel => (ink.key, resources.key),
                        _ => (palette.field, resources.brushes.field),
                    };
                    w32::set_label_colors(hdc, palette.foreground.colorref(), ground.colorref());
                    return Some(brush.to::<LRESULT>());
                }
                let (ground, brush) = ink.map_or((palette.content, resources.brushes.content), |(ink, _)| (ink.key, resources.key));
                let style = page.styles.borrow().get(&control.to::<isize>()).copied().unwrap_or(LabelStyle::Normal);
                let color = match style {
                    LabelStyle::Normal | LabelStyle::CardTitle | LabelStyle::PageTitle => palette.foreground,
                    LabelStyle::Muted | LabelStyle::PageSubtitle => ink.map_or(palette.muted, |(_, muted)| muted),
                    LabelStyle::Error => palette.error,
                    LabelStyle::CardTitleModified => ink.map_or(palette.accent_text, |(ink, _)| ink.accent),
                    // The colour of the mark beside it is too dark for letters on a dark card over a material.
                    LabelStyle::CardTitleHint => ink.map_or(PROMPT_BORDER, |(ink, _)| ink.accent),
                };
                w32::set_label_colors(hdc, color.colorref(), ground.colorref());
                Some(brush.to::<LRESULT>())
            }
            _ => None,
        }
    }

    fn paint_page(&self, panel: HWND) {
        // SAFETY: PAINTSTRUCT is plain data filled by BeginPaint.
        let mut paint: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        // SAFETY: balanced with EndPaint below on the same window.
        let hdc = unsafe { BeginPaint(panel, &raw mut paint) };
        self.paint_cards(panel, hdc);
        // SAFETY: ends the paint begun above.
        unsafe { EndPaint(panel, &raw const paint) };
    }

    /// The sections of the page, their titles and the marks of the settings, drawn into `hdc`.
    fn paint_cards(&self, panel: HWND, hdc: HDC) {
        if let (Some(page), Some(resources)) = (self.page_of(panel), self.resources.borrow().as_ref()) {
            let palette = resources.brushes.palette;
            let dpi = self.dpi.get();
            if let Ok(nodes) = page.nodes.try_borrow() {
                let marked = page.marked.borrow();
                paint_nodes(&nodes, hdc, &PaintContext { cards: self.ink().map(|ink| ink.key), dpi, palette, frame_font: resources.fonts.frame, settings: self.settings(), controls: &self.settings_controls.borrow(), marked: marked.as_deref() });
            }
            // A field and a list stand inside their faces: the line around the one that has the keyboard is the page's.
            // SAFETY: a plain query.
            let focus = unsafe { GetFocus() };
            // A field shows it always, as it is typed in; a list while the keyboard is used.
            let shown = |kind: FaceKind| matches!(kind, FaceKind::Line { .. }) || kind == FaceKind::List && w32::shows_keyboard(focus);
            if let Some(face) = page.faces.borrow().get(&focus.to::<isize>()).filter(|face| shown(face.kind)) {
                self.draw_focus(hdc, &face.rect, palette);
            }
        }
    }

    // ------------------------------------------------------------------------------ the layer under a page over a material

    /// Puts each control that has a face into it: the layer under the page draws the face where the control would stand, and
    /// a text or a list stands inside it.
    fn set_into_faces(&self, page: &Page, moves: &mut Vec<(HWND, i32, i32, i32, i32)>) {
        let dpi = self.dpi.get();
        let mut faces = page.faces.borrow_mut();
        let mut bars = Vec::new();
        for (control, x, y, width, height) in moves.iter_mut() {
            let Some(face) = faces.get_mut(&control.to::<isize>()) else { continue };
            face.rect = RECT { left: *x, top: *y, right: *x + *width, bottom: *y + *height };
            match face.kind {
                FaceKind::Button | FaceKind::Choice => {}
                FaceKind::Line { arrows } => {
                    let (inset, line) = (scaled(FIELD_INSET_PIXELS, dpi), w32::line_height(w32::font_of(*control)));
                    face.rect.right += if arrows { scaled(UPDOWN_WIDTH_PIXELS, dpi) } else { 0 };
                    (*x, *y) = (*x + inset, *y + (*height - line) / 2);
                    (*width, *height) = (*width - inset - if arrows { 0 } else { inset }, line);
                }
                FaceKind::List => {
                    let inset = scaled(LIST_INSET_PIXELS, dpi);
                    (*x, *y, *width, *height) = (*x + inset, *y + inset, *width - 2 * inset, *height - 2 * inset);
                    let strip = w32::scroll_bar_width(self.window);
                    bars.extend(page.bars.borrow().iter().filter(|bar| bar.control == *control).map(|bar| (bar.window, *x + *width - strip, *y, strip, *height)));
                }
            }
        }
        drop(faces);
        moves.extend(bars);
    }

    /// The place of the layer under the page whose tip is that of the control over it (`Builder::add_tooltip`). A control
    /// without a tip has none there either.
    fn place_tip(&self, page: &Page, control: HWND) {
        if page.glass.is_null() {
            return;
        }
        // SAFETY: TTTOOLINFOW is plain data.
        let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = (size_of::<TTTOOLINFOW>()).low::<u32>();
        info.hwnd = page.glass;
        info.uId = control.to::<usize>();
        if let Some(place) = page.placed.borrow().get(&control.to::<isize>()).filter(|_| w32::not_hidden(control)) {
            info.rect = *place;
        }
        w32::send(self.controls.borrow().tooltip, TTM_NEWTOOLRECTW, 0, std::ptr::from_ref(&info).to::<LPARAM>());
    }

    /// Paints the layer under a page: its cards, and the faces of its controls. None when the page is not there to ask.
    fn paint_glass(&self, page: &Page, message: u32, wparam: WPARAM) -> Option<LRESULT> {
        let resources = self.resources.borrow();
        let (resources, nodes) = (resources.as_ref()?, page.nodes.try_borrow().ok()?);
        let (fills, key, dpi) = (self.fills(), self.key(), self.dpi.get());
        let mut cards = Vec::new();
        card_rects(&nodes, &mut cards);
        w32::paint(page.glass, message, wparam, |hdc, part| {
            w32::fill_rect(hdc, part, resources.key);
            for &(left, top, right, bottom) in &cards {
                w32::frame_round(hdc, &RECT { left, top, right, bottom }, scaled(CARD_CORNER_PIXELS, dpi), 1, fills.card_line, fills.card, key);
            }
            for (&control, face) in page.faces.borrow().iter() {
                let control = control.pointer_mut::<std::ffi::c_void>();
                if !w32::not_hidden(control) {
                    continue;
                }
                let held = match face.kind {
                    FaceKind::Button => w32::is_held(control),
                    FaceKind::Choice => w32::is_dropped(control),
                    FaceKind::Line { .. } | FaceKind::List => false,
                };
                let (fill, line) = if face.kind.holds_text() {
                    (fills.field, fills.field_line)
                } else if held || !w32::is_enabled(control) {
                    (fills.button_pressed, fills.button_line)
                } else {
                    (if self.hovered.get() == control { fills.button_hover } else { fills.button }, fills.button_line)
                };
                let ground = if inside_any(&cards, (face.rect.left, face.rect.top)) { fills.card } else { key };
                w32::frame_round(hdc, &face.rect, scaled(FACE_CORNER_PIXELS, dpi), 1, line, fill, ground);
            }
        });
        Some(0)
    }

    /// What stands on the face of a drop-down list, of the arrows of a number or of the header of a table, on the colour key.
    fn paint_ink(&self, control: HWND, message: u32, wparam: WPARAM) -> Option<LRESULT> {
        let resources = self.resources.borrow();
        let resources = resources.as_ref()?;
        let (rect, dpi, palette, icons) = (w32::client_rect(control), self.dpi.get(), resources.brushes.palette, resources.fonts.icons);
        let (color, font) = (palette.foreground.colorref(), w32::font_of(control));
        let page = self.page_of(w32::parent_of(control));
        w32::paint(control, message, wparam, |hdc, part| {
            w32::fill_rect(hdc, part, resources.key);
            if page.is_none() {
                // The header stands in its table.
                for (name, place) in w32::header_names(control) {
                    let text = RECT { left: place.left + scaled(COLUMN_NAME_INSET_PIXELS, dpi), ..place };
                    w32::draw_line(hdc, &name, &text, font, color, DT_LEFT);
                }
                w32::fill_round(hdc, &RECT { top: rect.bottom - 1, ..rect }, 0, palette.line, palette.line);
            } else if page.is_some_and(|page| page.faces.borrow().contains_key(&control.to::<isize>())) {
                // SAFETY: a plain query.
                if unsafe { GetFocus() } == control && w32::shows_keyboard(control) {
                    self.draw_focus(hdc, &rect, palette);
                }
                let sign = RECT { left: rect.right - scaled(UPDOWN_WIDTH_PIXELS + FIELD_INSET_PIXELS / 2, dpi), ..rect };
                let text = RECT { left: rect.left + scaled(FIELD_INSET_PIXELS, dpi), right: sign.left, ..rect };
                w32::draw_line(hdc, &w32::combo_selected_text(control).unwrap_or_default(), &text, font, color, DT_LEFT);
                w32::draw_line(hdc, ICON_CHEVRON_DOWN, &sign, icons, color, DT_CENTER);
            } else {
                let middle = rect.bottom / 2;
                w32::draw_line(hdc, ICON_CHEVRON_UP, &RECT { bottom: middle, ..rect }, icons, color, DT_CENTER);
                w32::draw_line(hdc, ICON_CHEVRON_DOWN, &RECT { top: middle, ..rect }, icons, color, DT_CENTER);
            }
        });
        Some(0)
    }

    /// The line around what has the keyboard over a material.
    fn draw_focus(&self, hdc: HDC, rect: &RECT, palette: Palette) {
        let dpi = self.dpi.get();
        w32::frame_round(hdc, rect, scaled(FACE_CORNER_PIXELS, dpi), scaled(FOCUS_LINE_PIXELS, dpi), palette.accent, self.key(), self.key());
    }

    /// The face of a control is drawn again, and the line around it where the page draws that.
    fn repaint_face(&self, control: HWND) {
        let Some(page) = self.page_of(w32::parent_of(control)) else { return };
        let Some(face) = page.faces.borrow().get(&control.to::<isize>()).copied() else { return };
        w32::invalidate_rect(page.glass, &face.rect);
        if face.kind.holds_text() {
            w32::invalidate_rect(page.panel, &face.rect);
        }
    }

    /// A control says in `code` of `WM_COMMAND` that the keyboard came or went, or a drop-down list that its list did.
    fn repaint_told(&self, control: HWND, code: u32) {
        let kind = self.page_of(w32::parent_of(control)).and_then(|page| page.faces.borrow().get(&control.to::<isize>()).map(|face| face.kind));
        let told = match kind {
            Some(FaceKind::Line { .. }) => matches!(code, EN_SETFOCUS | EN_KILLFOCUS),
            Some(FaceKind::List) => matches!(code, EN_SETFOCUS | EN_KILLFOCUS | LBN_SETFOCUS | LBN_KILLFOCUS),
            Some(FaceKind::Choice) => {
                w32::invalidate(control);
                matches!(code, CBN_DROPDOWN | CBN_CLOSEUP)
            }
            Some(FaceKind::Button) | None => false,
        };
        if told {
            self.repaint_face(control);
        }
    }

    /// The pointer moved or left: the page of the sidebar under it, and over a material the button, the drop-down list or the
    /// scroll bar, is drawn as the one a click would press. Over the letters of a button it is over the button, beside them
    /// over the layer that has its face (`glass_message`).
    fn follow_pointer(&self, message: &MSG) {
        let over = if w32::frame_at(message.pt) == self.window { self.pressed_at(message.pt) } else { null_mut() };
        let before = self.hovered.replace(over);
        if before != over {
            self.repaint_hovered(before);
            self.repaint_hovered(over);
        }
        if message.message == WM_MOUSEMOVE && !over.is_null() {
            w32::tell_leave(message.hwnd);
        }
    }

    /// What a click at the point of the screen would press; null where nothing the window lights up is.
    fn pressed_at(&self, point: POINT) -> HWND {
        let over = |window: HWND| w32::over_window(window, point);
        if let Some(&page) = self.controls.borrow().navigation.iter().find(|&&page| over(page)) {
            return page;
        }
        if !self.has_backdrop() {
            return null_mut();
        }
        if over(self.scroll_bar.get()) {
            return self.scroll_bar.get();
        }
        let Some(page) = self.open_page() else { return null_mut() };
        if let Some(bar) = page.bars.borrow().iter().find(|bar| w32::not_hidden(bar.window) && over(bar.window)) {
            return bar.window;
        }
        page.face_at(w32::client_point(page.panel, point)).map_or(null_mut(), |(control, kind)| if kind.holds_text() { null_mut() } else { control })
    }

    fn repaint_hovered(&self, control: HWND) {
        let glass = self.sidebar_glass.get();
        if control.is_null() {
        } else if !self.controls.borrow().navigation.contains(&control) {
            self.repaint_face(control);
            if self.is_bar(control) {
                w32::invalidate(control);
            }
        } else if glass.is_null() {
            w32::invalidate(control);
        } else {
            w32::invalidate_rect(glass, &window_rect_in(glass, control));
        }
    }

    // ------------------------------------------------------------------------------------ the scroll bars over a material

    fn is_bar(&self, window: HWND) -> bool {
        window == self.scroll_bar.get() || self.open_page().is_some_and(|page| page.bars.borrow().iter().any(|bar| bar.window == window))
    }

    /// The list a bar scrolls; none for the bar of the page.
    fn scrolled_by(&self, bar: HWND) -> Option<HWND> {
        self.open_page()?.bars.borrow().iter().find(|own| own.window == bar).map(|own| own.control)
    }

    /// What a bar tells of: a list, or the open page.
    fn bar_span(&self, bar: HWND) -> Option<Span> {
        if let Some(control) = self.scrolled_by(bar) {
            return w32::scrolled_span(control);
        }
        let page = self.open_page()?;
        Some(Span { whole: page.content_height.get(), seen: self.page_place().bottom, from: page.scroll.get() })
    }

    fn scroll_bar_to(&self, bar: HWND, from: i32) {
        let Some(span) = self.bar_span(bar) else { return };
        let from = from.clamp(0, (span.whole - span.seen).max(0));
        if let Some(control) = self.scrolled_by(bar) {
            w32::scroll_control_to(control, from);
        } else if let Some(page) = self.open_page() {
            self.scroll_to(&page, from);
        }
    }

    /// A press beside the thumb takes the list a page towards the pointer, which is `at` pixels down the bar.
    fn turn_bar(&self, bar: HWND, at: i32) {
        let Some(span) = self.bar_span(bar) else { return };
        let Some((top, length)) = span.thumb(w32::client_rect(bar).bottom, scaled(THUMB_LEAST_PIXELS, self.dpi.get())) else { return };
        if at < top {
            self.scroll_bar_to(bar, span.from - span.seen);
        } else if at >= top + length {
            self.scroll_bar_to(bar, span.from + span.seen);
        }
    }

    /// A list was scrolled, filled or given another size: its bar tells of it as it is, and is there while the list has one.
    fn follow_scrolled(&self, control: HWND) {
        let Some(page) = self.page_of(w32::parent_of(control)) else { return };
        let span = w32::scrolled_span(control);
        let Some(bar) = page.bars.borrow_mut().iter_mut().find(|bar| bar.control == control).filter(|bar| bar.shown != span).map(|bar| {
            bar.shown = span;
            bar.window
        }) else {
            return;
        };
        // SAFETY: the bar is ours.
        unsafe { ShowWindow(bar, if span.is_some() { SW_SHOWNA } else { SW_HIDE }) };
        w32::invalidate(bar);
    }

    fn bar_message(&self, bar: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        let dpi = self.dpi.get();
        let (size, least) = (w32::client_rect(bar), scaled(THUMB_LEAST_PIXELS, dpi));
        let grab = self.grabbed.get().filter(|grab| grab.bar == bar);
        match message {
            WM_ERASEBKGND => Some(1),
            WM_PAINT | WM_PRINTCLIENT => {
                let resources = self.resources.borrow();
                let key = resources.as_ref()?.key;
                let thumb = self.bar_span(bar).and_then(|span| span.thumb(size.bottom, least));
                let wide = grab.is_some_and(|grab| grab.thumb.is_some()) || self.hovered.get() == bar;
                w32::paint(bar, message, wparam, |hdc, part| {
                    w32::fill_rect(hdc, part, key);
                    if let Some((top, length)) = thumb {
                        // The bar is as wide as that of Windows, which does not grow with the contents (`appearance.window_scale`).
                        let width = scaled(if wide { THUMB_WIDE_PIXELS } else { THUMB_WIDTH_PIXELS }, dpi).min(size.right * 2 / 3);
                        let right = size.right - scaled(THUMB_INSET_PIXELS, dpi).min((size.right - width) / 2);
                        w32::fill_round(hdc, &RECT { left: right - width, top, right, bottom: top + length }, width / 2, self.fills().thumb, self.key());
                    }
                });
                Some(0)
            }
            // The second press of a quick pair comes as a double one from the layer under a page.
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let span = self.bar_span(bar)?;
                let (top, length) = span.thumb(size.bottom, least)?;
                let at = w32::point_of(lparam).y;
                let on_thumb = (top..top + length).contains(&at);
                self.grabbed.set(Some(Grab { bar, at, thumb: on_thumb.then_some(span) }));
                // SAFETY: plain requests for a window of this thread.
                unsafe {
                    SetCapture(bar);
                    if !on_thumb {
                        SetTimer(bar, BAR_TIMER_ID, BAR_REPEAT_DELAY_MS, None);
                    }
                }
                self.turn_bar(bar, at);
                w32::invalidate(bar);
                Some(0)
            }
            WM_TIMER => {
                let grab = grab.filter(|grab| grab.thumb.is_none())?;
                self.turn_bar(bar, grab.at);
                // SAFETY: a timer of a window of this thread, set again.
                unsafe { SetTimer(bar, BAR_TIMER_ID, BAR_REPEAT_MS, None) };
                Some(0)
            }
            WM_MOUSEMOVE => {
                let grab = grab?;
                let at = w32::point_of(lparam).y;
                if let Some(span) = grab.thumb {
                    self.scroll_bar_to(bar, span.pulled(size.bottom, least, at - grab.at));
                } else {
                    self.grabbed.set(Some(Grab { at, ..grab }));
                }
                Some(0)
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                grab?;
                self.grabbed.set(None);
                // SAFETY: a timer of a window of this thread; one that is not set is left.
                unsafe { KillTimer(bar, BAR_TIMER_ID) };
                w32::invalidate(bar);
                if message == WM_LBUTTONUP {
                    // SAFETY: gives back what the press took; taken by another window, it is that one's.
                    unsafe { ReleaseCapture() };
                }
                Some(0)
            }
            WM_MOUSEWHEEL => Some(w32::send(self.scrolled_by(bar).or_else(|| Some(self.open_page()?.panel))?, message, wparam, lparam)),
            _ => None,
        }
    }

    /// The layer under a page has the mouse wherever the page shows it: beside the letters of a control. It is the control's.
    fn glass_message(&self, glass: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        if glass == self.sidebar_glass.get() {
            return self.sidebar_glass_message(glass, message, wparam, lparam);
        }
        let page = self.pages.borrow().iter().flatten().find(|page| page.glass == glass).cloned()?;
        let under = |point: POINT| w32::control_at(page.panel, point).or_else(|| page.face_at(point).map(|(control, _)| control)).filter(|&control| w32::is_enabled(control));
        match message {
            WM_ERASEBKGND => Some(1),
            WM_PAINT | WM_PRINTCLIENT => self.paint_glass(&page, message, wparam),
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP => {
                let point = w32::point_of(lparam);
                under(point).map(|control| w32::send_mouse(page.panel, control, message, wparam, point))
            }
            WM_MOUSEWHEEL => {
                let point = w32::client_point(page.panel, w32::point_of(lparam));
                Some(w32::send(under(point).unwrap_or(page.panel), message, wparam, lparam))
            }
            WM_SETCURSOR => {
                let mut point = POINT { x: 0, y: 0 };
                // SAFETY: fills the point it is given.
                unsafe { GetCursorPos(&raw mut point) };
                under(w32::client_point(page.panel, point)).map(|control| {
                    w32::send(control, message, control.to::<usize>(), lparam);
                    1
                })
            }
            _ => None,
        }
    }

    /// The layer under the sidebar has the pill of the page the pointer is at, and there the mouse beside the page's name.
    fn sidebar_glass_message(&self, glass: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_ERASEBKGND => Some(1),
            WM_PAINT | WM_PRINTCLIENT => {
                let resources = self.resources.borrow();
                let resources = resources.as_ref()?;
                let controls = self.controls.borrow();
                let lit = controls.navigation.iter().enumerate().find(|&(index, &page)| page == self.hovered.get() && index != self.active.get());
                w32::paint(glass, message, wparam, |hdc, part| {
                    w32::fill_rect(hdc, part, resources.key);
                    if let Some((_, &page)) = lit {
                        w32::fill_round(hdc, &window_rect_in(glass, page), scaled(FACE_CORNER_PIXELS, self.dpi.get()), resources.brushes.palette.open, self.key());
                    }
                });
                Some(0)
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                let point = w32::point_of(lparam);
                let page = w32::control_at(self.sidebar.get(), point)?;
                Some(w32::send_mouse(glass, page, message, wparam, point))
            }
            _ => None,
        }
    }

    // ------------------------------------------------------------------------------------------- the commands

    fn command(&self, id: usize, code: u32, control: HWND) {
        if !self.built.get() {
            return;
        }
        if id == IDOK {
            // Enter in a text or number box saves it, as the Python's <Return> binding does.
            // SAFETY: a plain query.
            let focus = unsafe { GetFocus() };
            let index = self.settings_controls.borrow().iter().position(|setting| setting.control == focus);
            if let Some(index) = index {
                self.save_control(index);
            } else if self.page_of(w32::parent_of(focus)).is_some_and(|page| page.faces.borrow().get(&focus.to::<isize>()).is_some_and(|face| face.kind == FaceKind::Button)) {
                // Windows presses a push button on Enter itself, but not one the window draws.
                w32::send(focus, BM_CLICK, 0, 0);
            }
            return;
        }
        // The second click of a quick pair on a button the window draws comes as a double one.
        let clicked = matches!(code, BN_CLICKED | BN_DOUBLECLICKED);
        let Some(action) = id.checked_sub(ID_BASE).and_then(|index| self.actions.borrow().get(index).copied()) else { return };
        match action {
            Action::Navigate(index) if clicked => self.show_page(index),
            Action::Setting(index) => {
                let kind = self.settings_controls.borrow().get(index).map(|setting| setting.spec.kind);
                match kind {
                    Some(ControlKind::Bool) if clicked => {
                        let checked = !w32::is_checked(control);
                        w32::set_checked(control, checked);
                        self.save_control(index);
                    }
                    Some(ControlKind::Choice) if code == CBN_SELCHANGE => self.save_control(index),
                    Some(ControlKind::Int | ControlKind::Float | ControlKind::Text) if code == EN_KILLFOCUS => self.save_control(index),
                    _ => {}
                }
            }
            Action::Reset(index) if clicked => self.restore_default(index),
            // The second click of a quick pair is no wish to give up; after a hotkey picked in between it is a new beginning.
            Action::PickHotkey(index) if clicked && (code == BN_CLICKED || self.picking.get().is_none()) => self.pick_hotkey(index),
            // The keyboard went elsewhere, with the window or without it: the keys pressed now are for that place.
            Action::PickHotkey(_) if code == BN_KILLFOCUS => self.end_picking(),
            Action::Button(button) if clicked => self.button(button),
            Action::Hint(id, click) if clicked => (self.services.hints.clicked)(id, click),
            Action::TestField => match code {
                EN_SETFOCUS => {
                    self.test_focused.set(true);
                    self.services.engine.set_test_field_focused(true);
                }
                EN_KILLFOCUS => {
                    self.test_focused.set(false);
                    self.services.engine.set_test_field_focused(false);
                }
                _ => {}
            },
            Action::Navigate(_) | Action::Reset(_) | Action::PickHotkey(_) | Action::Button(_) | Action::Hint(..) | Action::Other => {}
        }
    }

    fn notify(&self, header: &NMHDR, lparam: LPARAM) -> LRESULT {
        if header.code == NM_DBLCLK && header.hwndFrom == self.controls.borrow().learning_list {
            self.edit_selected_rule();
            return 0;
        }
        if header.code == NM_DBLCLK && header.hwndFrom == self.controls.borrow().snippets_list {
            self.edit_selected_snippet();
            return 0;
        }
        if header.code == UDN_DELTAPOS {
            // SAFETY: for this notification `lparam` points at an NMUPDOWN.
            let delta = unsafe { (*lparam.pointer::<NMUPDOWN>()).iDelta };
            let index = self.settings_controls.borrow().iter().position(|setting| setting.updown == header.hwndFrom);
            if let Some(index) = index {
                // The arrow up moves towards the end of the range (`UDM_SETRANGE32`), a positive delta, and raises the value.
                let (spec, edit) = {
                    let settings = self.settings_controls.borrow();
                    (settings[index].spec.clone(), settings[index].control)
                };
                let shown = stepped_text(&spec, &w32::text_of(edit), delta);
                w32::set_text(edit, &shown);
                self.save_control(index);
            }
            // Keep the arrows' own position where it is: the value is the text.
            return 1;
        }
        0
    }

    fn button(&self, button: Button) {
        match button {
            Button::RefreshDiagnostics | Button::CopyDiagnostics => {
                if button == Button::CopyDiagnostics {
                    w32::set_clipboard_text(self.window, &self.diagnostics());
                } else {
                    self.refresh_diagnostics();
                }
            }
            Button::AddActive => self.add_active_application(),
            Button::PickExecutable => self.pick_executable(),
            Button::PickSoundFile => {
                let Some(chosen) = w32::pick_sound_file(self.window, "Выберите звуковой файл") else { return };
                // The dialog gives a full path to a file it has just shown; its length or its kind can stand in the way.
                if let Some(problem) = windows_sound_file_problem(&chosen, &sound_file_head) {
                    w32::message_box(self.window, "Звуковой файл", &problem, MessageKind::Error);
                } else if let Err(error) = self.settings().write(GENERAL_SOUND_FILE, chosen, true) {
                    logsetup::warning(LOGGER, &format!("Не удалось сохранить настройку {}: {error}", GENERAL_SOUND_FILE.path()));
                }
            }
            Button::PickAccent => {
                if let Some(chosen) = w32::pick_color(self.window, self.accent.get())
                    && let Err(error) = self.settings().write(APPEARANCE_ACCENT, chosen.hex(), true)
                {
                    logsetup::warning(LOGGER, &format!("Не удалось сохранить настройку {}: {error}", APPEARANCE_ACCENT.path()));
                }
            }
            Button::TestSound => {
                // A path typed into the field counts even if the field has not yet let the focus go.
                let field = self.settings_controls.borrow().iter().position(|setting| setting.spec.path == GENERAL_SOUND_FILE.path());
                if let Some(index) = field {
                    self.save_control(index);
                }
                let sound_file = self.settings().get(GENERAL_SOUND_FILE.path()).map_or_else(String::new, |value| py_str(&value));
                // The sound thread says why the file did not play; the window shows it on its own thread.
                let window = self.window.to::<isize>();
                w32::play_correction_sound(
                    &sound_file,
                    Some(Box::new(move |problem| {
                        *SOUND_PROBLEM.lock().unwrap_or_else(PoisonError::into_inner) = Some(problem);
                        // SAFETY: a message posted to the settings window, which lives as long as the program.
                        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window.pointer_mut::<std::ffi::c_void>(), WM_APP_SOUND_PROBLEM, 0, 0) };
                    })),
                );
            }
            Button::RemoveApplication => self.remove_listed("exclusions.applications", self.controls.borrow().application_list),
            Button::LoadCatalog => self.load_catalog(),
            Button::AddCatalog => self.add_catalog_application(),
            Button::AddManual => self.add_manual_application(),
            Button::AddWord => self.add_word(),
            Button::RemoveWord => self.remove_listed("exclusions.words", self.controls.borrow().word_list),
            Button::RefreshHistory => self.refresh_history(),
            Button::ClearHistory => {
                if w32::message_box(self.window, "Очистить историю", "Удалить все сохранённые пары исправлений?", MessageKind::Question)
                    && let Err(error) = self.services.history.clear()
                {
                    logsetup::warning(LOGGER, &format!("Не удалось очистить историю: {error}"));
                }
            }
            Button::CheckUpdates => {
                if !self.services.updates.check(false, false) {
                    self.show_update_status("Проверка обновлений уже выполняется");
                }
            }
            Button::InstallUpdate => {
                if !self.services.updates.install_available() {
                    self.show_update_status("Сначала проверьте наличие новой версии");
                }
            }
            Button::OpenRelease => self.open_update_release(),
            Button::AddRule => self.open_rule_editor(RuleDraft::default(), None),
            Button::EditRule => self.edit_selected_rule(),
            Button::DeleteRules => {
                for rule in self.selected_rules() {
                    let _ = self.services.engine.learning.remove_rule(&rule);
                }
                self.refresh_learning();
            }
            Button::ClearRules => {
                if w32::message_box(self.window, "Удалить все правила", "Удалить все правила переключения? Отменить это нельзя.", MessageKind::Question) {
                    let _ = self.services.engine.learning.clear();
                    self.refresh_learning();
                }
            }
            Button::SaveSnippet => self.save_snippet(),
            Button::NewSnippet => self.new_snippet(),
            Button::DeleteSnippets => {
                let failed = self.selected_snippets().iter().find_map(|snippet| self.services.engine.snippets.remove(&snippet.trigger).err());
                self.refresh_snippets();
                if let Some(error) = failed {
                    w32::message_box(self.window, "Сокращение не удалено", &error.to_string(), MessageKind::Information);
                }
            }
            Button::ClearSnippets => {
                if w32::message_box(self.window, "Удалить все сокращения", "Удалить все текстовые сокращения? Отменить это нельзя.", MessageKind::Question) {
                    let cleared = self.services.engine.snippets.clear();
                    self.refresh_snippets();
                    if let Err(error) = cleared {
                        w32::message_box(self.window, "Сокращения не удалены", &error.to_string(), MessageKind::Information);
                    }
                }
            }
            Button::ResetSettings => {
                if w32::message_box(self.window, "Сбросить настройки", "Вернуть все параметры KeySwitch по умолчанию?", MessageKind::Question)
                    && let Err(error) = self.settings().reset()
                {
                    logsetup::warning(LOGGER, &format!("Не удалось сбросить настройки: {error}"));
                }
            }
            Button::OpenLogDirectory => {
                if let Err(error) = open_directory(&log_directory(), None) {
                    logsetup::error(LOGGER, &format!("Не удалось открыть папку журнала: {error}"));
                    w32::message_box(self.window, "Папка журнала", &format!("Не удалось открыть папку журнала: {error}"), MessageKind::Error);
                }
            }
        }
    }

    // ----------------------------------------------------------------------------------------------- settings

    /// `_save_boolean`, `_save_choice`, `_save_number` and `_save_text`: the control's value goes to the store.
    fn save_control(&self, index: usize) {
        let (spec, control) = {
            let settings = self.settings_controls.borrow();
            let Some(setting) = settings.get(index) else { return };
            (setting.spec.clone(), setting.control)
        };
        let title = self.settings_controls.borrow()[index].title;
        let stored = match spec.kind {
            ControlKind::Bool => Some(Value::Bool(w32::is_checked(title))),
            ControlKind::Choice => {
                let chosen = w32::combo_selected_text(control).map(|label| choice_value(&spec, &label));
                let problem = chosen.as_deref().and_then(|key| single_key_conflict(self.settings(), &spec.path, key));
                if let Some(problem) = problem {
                    // A key the other setting of a lone tap has is not stored: the list takes back what it had, and the
                    // window says why once the list has finished with its change.
                    w32::combo_select_text(control, &control_text(&spec, self.settings().get(&spec.path).as_ref()));
                    *self.hotkey_problem.borrow_mut() = Some(problem);
                    // SAFETY: a message posted to this window, which lives as long as the program.
                    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(self.window, WM_APP_HOTKEY_PROBLEM, 0, 0) };
                    None
                } else {
                    chosen.map(Value::String)
                }
            }
            ControlKind::Int | ControlKind::Float => if let Some((value, shown)) = parse_number(&spec, &w32::text_of(control)) {
                w32::set_text(control, &shown);
                Some(value)
            } else {
                let stored = self.settings().get(&spec.path).map_or_else(|| py_str(&json!(spec.minimum)), |value| py_str(&value));
                w32::set_text(control, &stored);
                None
            },
            ControlKind::Text => {
                let value = w32::text_of(control);
                let value = ks_text::pystr::strip(&value);
                let problem =
                    if is_hotkey_setting(&spec.path) && !value.is_empty() { hotkey_refusal(self.settings(), &spec.path, value, key_name_exists) } else { None };
                if let Some(problem) = problem {
                    // A hotkey that can never fire, or one another command has, is not stored: the field takes back what
                    // it had, and the window says why once this field has let the keyboard go (a box opened from inside
                    // the loss of focus fights it).
                    w32::set_text(control, &control_text(&spec, self.settings().get(&spec.path).as_ref()));
                    *self.hotkey_problem.borrow_mut() = Some(problem);
                    // SAFETY: a message posted to this window, which lives as long as the program.
                    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(self.window, WM_APP_HOTKEY_PROBLEM, 0, 0) };
                    None
                } else if value.is_empty() && is_hotkey_setting(&spec.path) {
                    None
                } else {
                    Some(Value::String(value.to_owned()))
                }
            }
        };
        if let Some(value) = stored {
            let saved = self.settings().set(&spec.path, value, true);
            if let Err(error) = &saved {
                logsetup::warning(LOGGER, &format!("Не удалось сохранить настройку {}: {error}", spec.path));
            }
            // A stored setting of the look is left to the store's word through the queue (`apply_setting`), which makes
            // the controls again first: hidden here, the reset button left a hole in the card, the material showing
            // through it, for as long as the new controls took to make. When storing failed no word comes.
            if saved.is_err() || !changes_look(&spec.path) {
                self.show_change(&spec.path);
            }
        }
    }

    /// «Задать» beside a hotkey: the next keys pressed are the hotkey, and nothing else gets them. Pressed again, it gives up.
    fn pick_hotkey(&self, index: usize) {
        let again = self.picking.get() == Some(index);
        self.end_picking();
        if again {
            return;
        }
        // While the models load the keys come a moment later; a keyboard hook that failed to start gives none at all.
        let engine = self.services.engine.snapshot();
        if !engine.running && !engine.last_error.is_empty() {
            w32::message_box(self.window, "Горячие клавиши", PICK_HOTKEY_NO_HOOK, MessageKind::Information);
            return;
        }
        self.picking.set(Some(index));
        self.show_picking(index, PICK_HOTKEY_PROMPT, PICK_HOTKEY_CANCEL_LABEL);
        (self.services.pick_hotkey)(Some(Arc::new(|picked| crate::desktop_app::post(Box::new(move || with_ui(|ui| ui.hotkey_picked(picked)))))));
    }

    fn show_picking(&self, index: usize, text: &str, label: &str) {
        let settings = self.settings_controls.borrow();
        let Some(setting) = settings.get(index) else { return };
        w32::set_text(setting.control, text);
        w32::set_text(setting.pick, label);
        self.repaint_face(setting.control);
        self.repaint_face(setting.pick);
    }

    /// The window waits for no hotkey any more, and the field says the one that is set.
    fn end_picking(&self) {
        let Some(index) = self.picking.take() else { return };
        (self.services.pick_hotkey)(None);
        let stored = self.settings_controls.borrow().get(index).map(|setting| control_text(&setting.spec, self.settings().get(&setting.spec.path).as_ref()));
        if let Some(stored) = stored {
            self.show_picking(index, &stored, PICK_HOTKEY_LABEL);
        }
    }

    fn hotkey_picked(&self, picked: PickedHotkey) {
        let Some(index) = self.picking.get() else { return };
        match picked {
            PickedHotkey::NeedsModifier => self.show_picking(index, PICK_HOTKEY_MODIFIER_PROMPT, PICK_HOTKEY_CANCEL_LABEL),
            PickedHotkey::Cancelled | PickedHotkey::LeftToWindows => self.end_picking(),
            PickedHotkey::Keys(keys) => {
                self.end_picking();
                self.show_picking(index, &keys, PICK_HOTKEY_LABEL);
                self.save_control(index);
            }
        }
    }

    fn restore_default(&self, index: usize) {
        let path = self.settings_controls.borrow()[index].spec.path.clone();
        // A setting of the look is left to the queue, which makes the controls again first (`save_control` says why).
        if !matches!(self.settings().restore_default(&path), Ok(true)) || changes_look(&path) {
            return;
        }
        // The controls follow the store through the queue; showing the restored value now keeps the button honest.
        let value = self.settings().get(&path);
        self.apply_control_value(&path, value.as_ref());
        self.show_change(&path);
    }

    /// A setting was changed in its row: the mark, the button and its face, which lie on two layers, come up together.
    fn show_change(&self, path: &str) {
        self.update_modified(path);
        self.relayout_open();
        for layer in self.open_page().iter().flat_map(|page| page.layers()) {
            w32::update_now(layer);
        }
    }

    /// `_apply_control_value`: every control of this setting shows the stored value.
    fn apply_control_value(&self, path: &str, value: Option<&Value>) {
        for setting in self.settings_controls.borrow().iter().filter(|setting| setting.spec.path == path) {
            match setting.spec.kind {
                ControlKind::Bool => w32::set_checked(setting.title, value.is_some_and(truthy)),
                ControlKind::Choice => {
                    w32::combo_select_text(setting.control, &control_text(&setting.spec, value));
                }
                ControlKind::Int | ControlKind::Float | ControlKind::Text => w32::set_text(setting.control, &control_text(&setting.spec, value)),
            }
        }
    }

    /// `_update_modified_indicator`: the marker, the reset button and the label colour of a setting changed from its default.
    fn update_modified(&self, path: &str) {
        let modified = !self.settings().is_default(path);
        for setting in self.settings_controls.borrow().iter().filter(|setting| setting.spec.path == path) {
            // SAFETY: the reset button is ours.
            unsafe { ShowWindow(setting.reset, if modified { SW_SHOW } else { SW_HIDE }) };
            if setting.spec.kind == ControlKind::Bool {
                w32::set_modified(setting.title, modified);
            } else if let Some(page) = self.pages.borrow().iter().flatten().find(|page| page.styles.borrow().contains_key(&setting.title.to::<isize>())) {
                page.styles.borrow_mut().insert(
                    setting.title.to::<isize>(),
                    if modified { LabelStyle::CardTitleModified } else { LabelStyle::CardTitle },
                );
                w32::invalidate(setting.title);
            }
            // The mark beside the row is the page's, the face of the reset button and the place of its tip the layer's under it.
            if let Some(page) = self.page_of(w32::parent_of(setting.title)) {
                if let Some(row) = self.setting_row(&page, path) {
                    w32::invalidate_rect(page.panel, &row);
                }
                self.repaint_face(setting.reset);
                self.place_tip(&page, setting.reset);
            }
        }
    }

    /// Lays the open page out again.
    fn relayout_open(&self) {
        if let Some(page) = self.open_page() {
            self.relayout(&page);
        }
    }

    /// The look goes first: when it makes the controls again, they take the stored values as they are made, and the old
    /// ones are left alone. Laid out again just before they went, the old page lost its background at once and had no
    /// time to paint the cards over it: over a material, the material showed through the cards (where the reset button
    /// hid, or the whole card) for as long as the new controls took to make.
    fn apply_setting(&self, path: &str, value: &Value) {
        if path == "*" {
            // The size first: the controls made again for it are made once more only if the scheme or the background changed too.
            let resized = self.follow_scale();
            let theme = self.theme_setting();
            if self.apply_theme(&theme, resized) || resized {
                return;
            }
            let paths: Vec<String> = self.settings_controls.borrow().iter().map(|setting| setting.spec.path.clone()).collect();
            for path in paths {
                let value = self.settings().get(&path);
                self.apply_control_value(&path, value.as_ref());
                self.update_modified(&path);
            }
            self.relayout_open();
            self.refresh_exclusion_lists();
            return;
        }
        let rebuilt = match path {
            _ if path == ks_config::constants::APPEARANCE_THEME.path() => self.apply_theme(&py_str(value), false),
            _ if path == ks_config::constants::APPEARANCE_BACKDROP.path() => self.refresh_look(),
            _ if path == APPEARANCE_ACCENT.path() => {
                self.list_accents(&py_str(value));
                self.refresh_look()
            }
            _ if path == APPEARANCE_WINDOW_SCALE.path() => self.follow_scale(),
            _ => false,
        };
        if rebuilt {
            return;
        }
        self.update_modified(path);
        self.apply_control_value(path, Some(value));
        self.relayout_open();
        if matches!(path, "exclusions.applications" | "exclusions.words") {
            self.refresh_exclusion_lists();
        }
    }

    /// The list of the accent colours gains the user's own one, which only the button under it chooses. Any other choice leaves
    /// it as it is: the list may be open, led by the arrow keys, and one emptied then ended the program inside Windows.
    fn list_accents(&self, stored: &str) {
        let spec = windows_accent_setting(stored);
        let lists: Vec<HWND> = self.settings_controls.borrow_mut().iter_mut().filter(|setting| setting.spec.path == spec.path && setting.spec.choices.iter().all(|(key, _)| key != stored)).map(|setting| {
            setting.spec = spec.clone();
            setting.control
        }).collect();
        for list in lists {
            w32::combo_reset(list, &spec.labels());
        }
    }

    // --------------------------------------------------------------------------------------------- the status

    fn apply_snapshot(&self, snapshot: &EngineSnapshot) {
        {
            let mut state = self.state.borrow_mut();
            status_line(snapshot.enabled, snapshot.running).clone_into(&mut state.status);
            state.layout = format!("Раскладка: {}", layout_label(snapshot.current_group));
            state.count = format!("Исправлений: {}", snapshot.correction_count);
            state.last_action.clone_from(&snapshot.last_action);
            state.error.clone_from(&snapshot.last_error);
            state.snapshot = snapshot.clone();
        }
        self.refresh_status_labels();
    }

    /// The words of the engine come with every snapshot of it, and took this problem off the window as soon as the models were loaded:
    /// it has a place of its own.
    fn show_start_problem(&self, text: &str) {
        text.clone_into(&mut self.state.borrow_mut().start_problem);
        self.refresh_status_labels();
        let row = self.settings_controls.borrow().iter().find(|setting| setting.spec.path == GENERAL_AUTOSTART.path()).map(|setting| (setting.description, setting.spec.description.clone()));
        let Some((label, description)) = row else { return };
        let Some(page) = self.page_of(w32::parent_of(label)) else { return };
        let (shown, style) = if text.is_empty() { (description_parts(&description).0, LabelStyle::Muted) } else { (text.to_owned(), LabelStyle::Error) };
        page.styles.borrow_mut().insert(label.to::<isize>(), style);
        w32::set_text(label, &shown);
        self.relayout(&page);
    }

    fn refresh_status_labels(&self) {
        if !self.built.get() {
            return;
        }
        let state = self.state.borrow();
        let controls = self.controls.borrow();
        let error = state.shown_error();
        let pairs = [
            (controls.sidebar_layout, &state.layout),
            (controls.sidebar_status, &state.status),
            (controls.overview_status, &state.status),
            (controls.overview_layout, &state.layout),
            (controls.overview_count, &state.count),
            (controls.overview_last, &state.last_action),
            (controls.overview_error, error),
        ];
        for (hwnd, text) in pairs {
            if !hwnd.is_null() && w32::text_of(hwnd) != *text {
                w32::set_text(hwnd, text);
            }
        }
        drop(controls);
        drop(state);
        let overview = self.pages.borrow()[0].clone();
        if let Some(page) = overview {
            self.relayout(&page);
        }
    }

    fn apply_update_snapshot(&self, snapshot: &UpdateSnapshot) {
        let view = update_view(snapshot);
        self.show_update_view(&view);
    }

    fn show_update_view(&self, view: &UpdateView) {
        self.state.borrow_mut().updates = view.clone();
        let controls = self.controls.borrow();
        if controls.update_status.is_null() {
            return;
        }
        w32::set_text(controls.update_version, &view.version);
        w32::set_text(controls.update_status, &view.status);
        w32::set_text(controls.update_progress, &view.progress);
        // A copy the installer does not update (`portable`) has nothing to install.
        let install_enabled = view.install_enabled && !crate::portable::updated_by_hand();
        for (button, enabled) in [(controls.update_check, view.check_enabled), (controls.update_install, install_enabled), (controls.update_release, view.release_enabled)] {
            // SAFETY: the button is ours.
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(button, i32::from(enabled)) };
        }
        drop(controls);
        let page = self.pages.borrow()[PAGE_NAMES.iter().position(|(name, _)| *name == "updates").unwrap_or(0)].clone();
        if let Some(page) = page {
            self.relayout(&page);
        }
    }

    fn show_update_status(&self, text: &str) {
        let status = self.controls.borrow().update_status;
        if !status.is_null() {
            w32::set_text(status, text);
        }
    }

    fn shell_open(&self, url: &str) -> bool {
        let verb = wide("open");
        let target = wide(url);
        // SAFETY: both strings are NUL-terminated and outlive the call.
        let result = unsafe { windows_sys::Win32::UI::Shell::ShellExecuteW(self.window, verb.as_ptr(), target.as_ptr(), null(), null(), 1) };
        result.to::<isize>() > 32
    }

    fn open_update_release(&self) {
        let url = self.services.updates.snapshot().release_url;
        if url.is_empty() {
            self.show_update_status("Сначала проверьте наличие новой версии");
            return;
        }
        if !self.shell_open(&url) {
            self.show_update_status("Не удалось открыть страницу выпуска");
        }
    }

    // ------------------------------------------------------------------------------------------------ the hints

    fn hide_hint_card(&self, id: &str) {
        let pages: Vec<Rc<Page>> = self.pages.borrow().iter().flatten().cloned().collect();
        for page in pages {
            let removed = {
                let Ok(mut nodes) = page.nodes.try_borrow_mut() else { continue };
                nodes.iter().position(|node| matches!(node, Node::HintCard { id: shown, .. } if *shown == id)).map(|at| nodes.remove(at))
            };
            if let Some(Node::HintCard { windows, .. }) = removed {
                for window in windows {
                    page.faces.borrow_mut().remove(&window.to::<isize>());
                    page.placed.borrow_mut().remove(&window.to::<isize>());
                    w32::destroy(window);
                }
                self.set_marked(&page, None);
                self.relayout_open();
            }
        }
    }

    /// The setting `path` on `page` gets the mark of a hint, and whatever had it loses it.
    fn set_marked(&self, page: &Rc<Page>, path: Option<&str>) {
        if let Some(previous) = page.marked.replace(path.map(str::to_owned)) {
            self.update_modified(&previous);
        }
        if let Some(path) = path {
            for setting in self.settings_controls.borrow().iter().filter(|setting| setting.spec.path == path && setting.spec.kind != ControlKind::Bool) {
                page.styles.borrow_mut().insert(setting.title.to::<isize>(), LabelStyle::CardTitleHint);
                w32::invalidate(setting.title);
            }
        }
        w32::invalidate(page.panel);
    }

    fn mark_setting(&self, path: &str) {
        let page = self.pages.borrow()[self.active.get()].clone();
        let Some(page) = page else { return };
        self.set_marked(&page, Some(path));
        if let Some(row) = self.setting_row(&page, path) {
            self.scroll_to(&page, row.top - scaled(PAGE_CONTENT_PADDING_Y_PIXELS, self.dpi.get()));
        }
    }

    /// The row of the setting `path` in the page's coordinates, where the page has it.
    fn setting_row(&self, page: &Page, path: &str) -> Option<RECT> {
        setting_row(&page.nodes.try_borrow().ok()?, &self.settings_controls.borrow(), path)
    }

    // ----------------------------------------------------------------------------------------------- exclusions

    fn string_list(&self, path: &str) -> Vec<String> {
        string_list(self.settings().get(path).as_ref())
    }

    fn refresh_exclusion_lists(&self) {
        let controls = self.controls.borrow();
        if !controls.application_list.is_null() {
            w32::listbox_reset(controls.application_list, &sorted_casefold(self.string_list("exclusions.applications")));
        }
        if !controls.word_list.is_null() {
            w32::listbox_reset(controls.word_list, &sorted_casefold(self.string_list("exclusions.words")));
        }
    }

    fn store_list(&self, path: &str, list: Vec<String>) {
        let value = Value::Array(list.into_iter().map(Value::String).collect());
        if let Err(error) = self.settings().set(path, value, true) {
            logsetup::warning(LOGGER, &format!("Не удалось сохранить настройку {path}: {error}"));
        }
    }

    fn add_application(&self, identifier: &str) {
        if let Some(list) = with_application(self.string_list("exclusions.applications"), identifier) {
            self.store_list("exclusions.applications", list);
        }
    }

    fn add_active_application(&self) {
        w32::message_box(self.window, "Выбор окна", &capture_hint_text(), MessageKind::Information);
        {
            "Выберите приложение-исключение…".clone_into(&mut self.state.borrow_mut().status);
        }
        self.refresh_status_labels();
        // SAFETY: the window and the timer are ours.
        unsafe {
            ShowWindow(self.window, SW_HIDE);
            SetTimer(self.window, TIMER_CAPTURE, APPLICATION_CAPTURE_DELAY_MS, None);
        }
    }

    fn capture_active_application(&self) {
        let identifier = self.services.backend.active_application();
        if identifier.is_empty() {
            w32::message_box(self.window, "KeySwitch", "Не удалось определить выбранное приложение.", MessageKind::Information);
        } else {
            self.add_application(&identifier);
            self.state.borrow_mut().status = format!("Добавлено исключение: {identifier}");
        }
        self.show_page(PAGE_NAMES.iter().position(|(name, _)| *name == "exclusions").unwrap_or(0));
        self.present();
    }

    /// `present`: the window comes forward, in the colours the system has now.
    fn present(&self) {
        // SAFETY: the window is ours; SW_RESTORE shows a hidden or minimised window.
        unsafe {
            ShowWindow(self.window, windows_sys::Win32::UI::WindowsAndMessaging::SW_RESTORE);
            windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(self.window);
        }
    }

    fn pick_executable(&self) {
        if let Some(path) = w32::pick_executable(self.window, "Выберите приложение-исключение")
            && let Some(application) = WindowsApplicationCatalog::from_executable(&path)
        {
            self.add_application(&application.identifier);
        }
    }

    fn load_catalog(&self) {
        let Some(catalog) = self.services.catalog.as_ref() else { return };
        match catalog.installed() {
            Ok(applications) => {
                let items: Vec<(String, String)> = applications
                    .into_iter()
                    .map(|application| (catalog_label(&application.name, &application.identifier), application.identifier))
                    .collect();
                let labels: Vec<String> = items.iter().map(|(label, _)| label.clone()).collect();
                let combo = self.controls.borrow().catalog_combo;
                if !combo.is_null() {
                    w32::combo_reset(combo, &labels);
                    if let Some(first) = labels.first() {
                        w32::combo_select_text(combo, first);
                    }
                }
                self.state.borrow_mut().catalog = items;
            }
            Err(error) => {
                self.state.borrow_mut().error = format!("Каталог приложений: {error}");
                self.refresh_status_labels();
            }
        }
    }

    fn add_catalog_application(&self) {
        let combo = self.controls.borrow().catalog_combo;
        let Some(index) = w32::combo_selected_index(combo) else { return };
        let identifier = self.state.borrow().catalog.get(index).map(|(_, identifier)| identifier.clone());
        if let Some(identifier) = identifier {
            self.add_application(&identifier);
        }
    }

    fn add_manual_application(&self) {
        let entry = self.controls.borrow().manual_application;
        if let Some(application) = WindowsApplicationCatalog::from_executable(&w32::text_of(entry)) {
            self.add_application(&application.identifier);
            w32::set_text(entry, "");
        }
    }

    fn add_word(&self) {
        let entry = self.controls.borrow().manual_word;
        let word = w32::text_of(entry);
        if ks_text::pystr::strip(&word).is_empty() {
            return;
        }
        if let Some(list) = with_word(self.string_list("exclusions.words"), &word) {
            self.store_list("exclusions.words", list);
        }
        w32::set_text(entry, "");
    }

    fn remove_listed(&self, path: &str, list: HWND) {
        if let Some(value) = w32::listbox_selected(list) {
            self.store_list(path, without(self.string_list(path), &value));
        }
    }

    // ------------------------------------------------------------------------------------- history and rules

    fn refresh_history(&self) {
        let list = self.controls.borrow().history_list;
        if list.is_null() {
            return;
        }
        let rows: Vec<Vec<String>> = self.services.history.read(None).iter().rev().map(|entry| history_row(entry).to_vec()).collect();
        w32::list_view_set_rows(list, &rows);
    }

    fn refresh_learning(&self) {
        let rules = self.services.engine.learning.rules();
        let count = self.services.engine.learning.count();
        let (list, text) = {
            let controls = self.controls.borrow();
            (controls.learning_list, controls.learning_text)
        };
        if !text.is_null() {
            w32::set_text(text, &learning_count_text(count));
        }
        if !list.is_null() {
            let rows: Vec<Vec<String>> = rules.iter().map(|rule| rule_row(rule).to_vec()).collect();
            w32::list_view_set_rows(list, &rows);
        }
        self.state.borrow_mut().rules = rules;
    }

    fn selected_rules(&self) -> Vec<ks_config::learning::LearnedRule> {
        let list = self.controls.borrow().learning_list;
        let state = self.state.borrow();
        w32::list_view_selected(list).into_iter().filter_map(|index| state.rules.get(index).cloned()).collect()
    }

    fn edit_selected_rule(&self) {
        if let Some(rule) = self.selected_rules().first() {
            self.open_rule_editor(draft_from_rule(rule), None);
        }
    }

    fn refresh_snippets(&self) {
        let snippets = self.services.engine.snippets.list();
        let count = snippets.len();
        let (list, text) = {
            let controls = self.controls.borrow();
            (controls.snippets_list, controls.snippets_text)
        };
        if !text.is_null() {
            w32::set_text(text, &snippet_count_text(count));
        }
        if !list.is_null() {
            let rows: Vec<Vec<String>> = snippets.iter().map(|snippet| snippet_row(snippet).to_vec()).collect();
            w32::list_view_set_rows(list, &rows);
        }
        {
            let mut state = self.state.borrow_mut();
            // An abbreviation removed while the fields held it is gone: what is saved next is a new one.
            state.snippet_editor.list_changed(&snippets);
            state.snippets = snippets;
        }
        self.show_snippet_editor();
    }

    /// Says above the fields what saving does.
    fn show_snippet_editor(&self) {
        let status = self.controls.borrow().snippet_status;
        if !status.is_null() {
            w32::set_text(status, &self.state.borrow().snippet_editor.status());
        }
    }

    /// «Новое»: the fields emptied, and what is saved next is added to the list.
    fn new_snippet(&self) {
        let (trigger, replacement) = {
            let controls = self.controls.borrow();
            (controls.snippet_trigger, controls.snippet_replacement)
        };
        for field in [trigger, replacement] {
            if !field.is_null() {
                w32::set_text(field, "");
            }
        }
        self.state.borrow_mut().snippet_editor.start_new();
        self.show_snippet_editor();
    }

    fn selected_snippets(&self) -> Vec<ks_config::snippets::Snippet> {
        let list = self.controls.borrow().snippets_list;
        let state = self.state.borrow();
        w32::list_view_selected(list).into_iter().filter_map(|index| state.snippets.get(index).cloned()).collect()
    }

    fn edit_selected_snippet(&self) {
        let Some(snippet) = self.selected_snippets().into_iter().next() else {
            return;
        };
        let (trigger, replacement) = {
            let controls = self.controls.borrow();
            (controls.snippet_trigger, controls.snippet_replacement)
        };
        if !trigger.is_null() {
            w32::set_text(trigger, &snippet.trigger);
        }
        if !replacement.is_null() {
            w32::set_text(replacement, &snippet.replacement.replace('\n', "\r\n"));
        }
        self.state.borrow_mut().snippet_editor.edit(&snippet.trigger);
        self.show_snippet_editor();
    }

    fn save_snippet(&self) {
        let (trigger_hwnd, replacement_hwnd) = {
            let controls = self.controls.borrow();
            (controls.snippet_trigger, controls.snippet_replacement)
        };
        let trigger = w32::text_of(trigger_hwnd);
        let replacement = w32::text_of(replacement_hwnd);
        let editing = self.state.borrow().snippet_editor.editing().map(str::to_owned);
        match self.services.engine.snippets.save(editing.as_deref(), &trigger, &replacement) {
            Ok(_) => {
                w32::set_text(trigger_hwnd, "");
                w32::set_text(replacement_hwnd, "");
                self.state.borrow_mut().snippet_editor.start_new();
                self.refresh_snippets();
            }
            Err(error) => {
                w32::message_box(self.window, "Сокращение не сохранено", &error.to_string(), MessageKind::Information);
            }
        }
    }

    fn open_rule_editor(&self, draft: RuleDraft, return_window: Option<i64>) {
        if crate::rule_editor_dialog::is_open() {
            crate::rule_editor_dialog::lift();
            return;
        }
        let engine = self.services.engine.clone();
        let backend = self.services.backend.clone();
        let accept_engine = engine.clone();
        let window = self.window;
        let accept = Box::new(move |draft: &RuleDraft| -> String {
            let rule = match build_rule(draft) {
                Ok(rule) => rule,
                Err(error) => return error.0,
            };
            match accept_engine.add_learning_rule(rule, draft.editing.as_ref(), &draft.application) {
                Ok(_) => {
                    // The rules list is refreshed once the dialog is done with its own state.
                    // SAFETY: posting to a window is allowed from any code of this thread; a stale handle fails the call.
                    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(window, WM_APP_REFRESH_RULES, 0, 0) };
                    String::new()
                }
                Err(error) => match error {
                    ks_config::learning::LearningError::Invalid(invalid) => invalid.0,
                    other @ (ks_config::learning::LearningError::Io(_) |
ks_config::learning::LearningError::Value(_)) => format!("Правило не сохранено: {other}"),
                },
            }
        });
        let focused_engine = engine;
        let closed_backend = backend.clone();
        let closed = Box::new(move || {
            if let Some(window) = return_window {
                // The window the user typed in gets the keyboard back.
                closed_backend.restore_window(Some(window));
            }
        });
        let activate_backend = backend;
        crate::rule_editor_dialog::open(crate::rule_editor_dialog::Arguments {
            draft,
            palette: self.palette(),
            dpi: self.dpi.get(),
            accept,
            closed,
            focused: Box::new(move |focused| focused_engine.set_rule_editor_open(focused)),
            activate: Box::new(move |handle| {
                activate_backend.restore_window(Some(handle));
            }),
        });
    }

    // -------------------------------------------------------------------------------------------- the report

    fn refresh_log_state(&self) {
        let control = self.controls.borrow().log_state;
        if control.is_null() {
            return;
        }
        let text = log_state_text(&log_status(), &log_path().display().to_string(), &rotation_summary(true));
        w32::set_text(control, &text);
        let page = self.pages.borrow()[PAGE_NAMES.iter().position(|(name, _)| *name == "maintenance").unwrap_or(0)].clone();
        if let Some(page) = page {
            self.relayout(&page);
        }
    }

    fn diagnostics(&self) -> String {
        let probe = self.services.backend.probe();
        let ready = self.services.engine.ready();
        let snapshot = self.services.engine.snapshot();
        let built = if ready { self.services.engine.engine().ok() } else { None };
        // From the report the handle keeps: the running worker holds the core itself.
        let (intent, context, prefix) = if let Some(models) = built.as_ref().map(|engine| engine.models()) { (
            models.intent.as_dict(),
            Map::from_iter([("available".to_owned(), json!(models.context_available)), ("status".to_owned(), json!(models.context_status))]),
            Map::from_iter([("available".to_owned(), json!(models.prefix_available)), ("status".to_owned(), json!(models.prefix_version))]),
        ) } else {
            let status = if snapshot.last_error.is_empty() { LOADING_ACTION.to_owned() } else { snapshot.last_error.clone() };
            (
                json!({"status": status}),
                Map::from_iter([("available".to_owned(), json!(false)), ("status".to_owned(), json!(status))]),
                Map::from_iter([("available".to_owned(), json!(false)), ("status".to_owned(), json!(status))]),
            )
        };
        let input = DiagnosticsInput {
            version: crate::windows_app::VERSION.to_owned(),
            available: probe.available,
            session_type: probe.session_type,
            display: probe.display,
            record_version: probe.record_version,
            xtest_version: probe.xtest_version,
            xkb_version: probe.xkb_version,
            current_group: i64::from(probe.current_group),
            current_layout: layout_label(i64::from(probe.current_group)).to_owned(),
            intent_model: intent,
            context_model: context,
            prefix_model: prefix,
            autostart: (self.services.autostart_report)(),
            technical_logging: self.setting_bool("diagnostics.technical_logging", false),
            technical_log: log_path().display().to_string(),
            log: log_status(),
            settings: self.settings().path.display().to_string(),
            data: data_dir().display().to_string(),
            error: probe.error,
            trouble: self.state.borrow().trouble.clone(),
        };
        diagnostics_text(
            &input,
            self.settings().get("detection.context_policy").unwrap_or_else(|| json!("assist")),
            self.settings().get("detection.context_read_field").unwrap_or_else(|| json!(false)),
            &snapshot.context_action,
            self.settings().get("detection.early_switch").unwrap_or_else(|| json!(true)),
        )
    }

    fn refresh_diagnostics(&self) {
        let control = self.controls.borrow().diagnostics;
        if control.is_null() {
            return;
        }
        w32::set_text(control, &self.diagnostics().replace('\n', "\r\n"));
    }
}

fn window_rect_in(parent: HWND, child: HWND) -> RECT {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: fills the rectangle; the mapping converts screen coordinates to the parent's client ones.
    unsafe {
        GetWindowRect(child, &raw mut rect);
        let mut points = [POINT { x: rect.left, y: rect.top }, POINT { x: rect.right, y: rect.bottom }];
        windows_sys::Win32::Graphics::Gdi::MapWindowPoints(null_mut(), parent, points.as_mut_ptr(), 2);
        RECT { left: points[0].x, top: points[0].y, right: points[1].x, bottom: points[1].y }
    }
}

// ------------------------------------------------------------------------------------------------ layout of a page

struct Layout<'a> {
    /// The sections are cards over a material (`paint_nodes`).
    cards: bool,
    dpi: i32,
    fonts: &'a Fonts,
    moves: Vec<(HWND, i32, i32, i32, i32)>,
    viewport: i32,
    page: &'a Page,
}

/// Moves the windows, all in one frame of the screen.
fn apply_moves(moves: &[(HWND, i32, i32, i32, i32)], flags: u32) {
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | flags;
    // SAFETY: the windows are ours; a window that failed to move leaves the batch intact.
    unsafe {
        let mut batch = BeginDeferWindowPos(moves.len().low::<i32>());
        for (hwnd, x, y, w, h) in moves {
            if batch.is_null() {
                break;
            }
            batch = DeferWindowPos(batch, *hwnd, null_mut(), *x, *y, *w, *h, flags);
        }
        if !batch.is_null() {
            EndDeferWindowPos(batch);
        }
    }
}

fn label_font(fonts: &Fonts, style: LabelStyle) -> windows_sys::Win32::Graphics::Gdi::HFONT {
    match style {
        LabelStyle::PageTitle => fonts.title,
        LabelStyle::CardTitle | LabelStyle::CardTitleModified | LabelStyle::CardTitleHint => fonts.semibold,
        LabelStyle::Normal | LabelStyle::Muted | LabelStyle::Error | LabelStyle::PageSubtitle => fonts.base,
    }
}

fn layout_nodes(nodes: &mut [Node], x: i32, width: i32, mut y: i32, context: &mut Layout<'_>) -> i32 {
    let dpi = context.dpi;
    for node in nodes {
        match node {
            Node::Label(label) => {
                y += label.top;
                let text = w32::text_of(label.hwnd);
                let style = context.page.styles.borrow().get(&label.hwnd.to::<isize>()).copied().unwrap_or(label.style);
                let height = context.fonts.wrapped_height(label_font(context.fonts, style), &text, width - label.indent);
                context.moves.push((label.hwnd, x + label.indent, y, width - label.indent, height));
                y += height;
            }
            Node::Row { cells, top } => {
                y += *top;
                let fixed: i32 = cells.iter().filter(|cell| cell.width > 0).map(|cell| cell.width + cell.gap).sum::<i32>()
                    + cells.iter().filter(|cell| cell.width == 0).map(|cell| cell.gap).sum::<i32>();
                let fill = (width - fixed).max(scaled(40, dpi));
                let height = cells.iter().map(|cell| cell.height).max().unwrap_or(0);
                let mut cursor = x;
                for cell in cells.iter() {
                    cursor += cell.gap;
                    let cell_width = if cell.width == 0 { fill } else { cell.width };
                    if !cell.hwnd.is_null() {
                        context.moves.push((cell.hwnd, cursor, y + (height - cell.height) / 2, cell_width, cell.height));
                    }
                    cursor += cell_width;
                }
                y += height;
            }
            Node::Setting(setting) => y = layout_setting(setting, x, width, y, context),
            Node::Section { title, children, rect } | Node::HintCard { title, children, rect, .. } => {
                let _ = title;
                let title_height = w32::line_height(context.fonts.frame);
                let inner_x = x + scaled(SECTION_PADDING_X_PIXELS, dpi);
                let inner_width = width - 2 * scaled(SECTION_PADDING_X_PIXELS, dpi);
                let start = y;
                // A frame has its title on its top line; a card over the material has it above, on the page's
                // background, and the card starts under it.
                let (top, first) = if context.cards {
                    let top = start + title_height + scaled(CARD_TITLE_GAP_PIXELS, dpi);
                    (top, top + scaled(SECTION_PADDING_Y_PIXELS, dpi))
                } else {
                    (start + title_height / 2, y + title_height + scaled(SECTION_PADDING_Y_PIXELS, dpi) / 2)
                };
                let end = layout_nodes(children, inner_x, inner_width, first, context);
                *rect = RECT { left: x, top, right: x + width, bottom: end + scaled(SECTION_PADDING_Y_PIXELS, dpi) };
                y = rect.bottom + scaled(SECTION_BOTTOM_MARGIN_PIXELS, dpi);
            }
            Node::Columns { left, right } => {
                let gap = scaled(AUTOCORRECTION_COLUMN_GAP_PIXELS, dpi);
                let total = AUTOCORRECTION_PRIMARY_COLUMN_WEIGHT + AUTOCORRECTION_SECONDARY_COLUMN_WEIGHT;
                let left_width = (width - gap) * AUTOCORRECTION_PRIMARY_COLUMN_WEIGHT / total;
                let right_width = width - gap - left_width;
                let left_end = layout_nodes(left, x, left_width, y, context);
                let right_end = layout_nodes(right, x + left_width + gap, right_width, y, context);
                y = left_end.max(right_end);
            }
            Node::List { hwnd, height, top, fill } => {
                y += *top;
                let height = if *fill { (*height).max(context.viewport - y - scaled(PAGE_CONTENT_PADDING_Y_PIXELS, dpi)) } else { *height };
                context.moves.push((*hwnd, x, y, width, height));
                y += height;
            }
        }
    }
    y
}

fn layout_setting(setting: &mut SettingNode, x: i32, width: i32, mut y: i32, context: &mut Layout<'_>) -> i32 {
    let dpi = context.dpi;
    let fonts = context.fonts;
    let pad = scaled(SETTING_ROW_PADDING_PIXELS, dpi);
    y += pad;
    let row_top = y;
    let marker_column = scaled(MODIFIED_MARKER_COLUMN_PIXELS, dpi);
    let reset_column = scaled(RESET_BUTTON_COLUMN_PIXELS, dpi);
    let body_x = x + marker_column;
    let body_width = (width - marker_column - reset_column).max(scaled(120, dpi));
    // The description of a setting at `top`, as wide as it is told; where it ends.
    let description = w32::text_of(setting.description);
    let describe = |moves: &mut Vec<(HWND, i32, i32, i32, i32)>, indent: i32, top: i32, width: i32| {
        let height = fonts.wrapped_height(fonts.base, &description, width - indent);
        moves.push((setting.description, body_x + indent, top, width - indent, height));
        top + height
    };
    if setting.kind == ControlKind::Bool {
        let box_width = scaled(16 + 8, dpi);
        let text = w32::text_of(setting.title);
        let height = fonts.wrapped_height(fonts.base, &text, body_width - box_width).max(scaled(18, dpi));
        context.moves.push((setting.title, body_x, y, body_width, height));
        y = describe(&mut context.moves, scaled(DESCRIPTION_INDENT_PIXELS, dpi), y + height, body_width);
    } else {
        let designed_width = scaled(
            match setting.kind {
                ControlKind::Choice => CHOICE_CONTROL_WIDTH_PIXELS,
                ControlKind::Int | ControlKind::Float => NUMBER_CONTROL_WIDTH_PIXELS,
                ControlKind::Bool | ControlKind::Text => TEXT_CONTROL_WIDTH_PIXELS,
            },
            dpi,
        );
        let picks = if setting.pick.is_null() { 0 } else { scaled(PICK_HOTKEY_BUTTON_WIDTH_PIXELS + STANDARD_GAP_PIXELS, dpi) };
        let beside = body_width - picks - designed_width - scaled(SETTING_CONTROL_PADDING_LEFT_PIXELS, dpi);
        // The title and the description keep to a column of their own beside the control, and no text runs on under it. Where that column would
        // be too narrow, the control stands under them.
        let stacked = beside < scaled(TEXT_COLUMN_LEAST_WIDTH_PIXELS, dpi);
        let title_width = if stacked { body_width } else { beside };
        let title = w32::text_of(setting.title);
        let title_height = fonts.wrapped_height(fonts.semibold, &title, title_width);
        let control_height = scaled(ROW_HEIGHT_PIXELS, dpi);
        let row_height = if stacked { title_height } else { title_height.max(control_height) };
        context.moves.push((setting.title, body_x, y + (row_height - title_height) / 2, title_width, title_height));
        let described = describe(&mut context.moves, 0, y + row_height, title_width);
        let control_width = designed_width.min(body_width - picks);
        let (control_x, control_y) = if stacked { (body_x, described + pad) } else { (body_x + body_width - picks - control_width, y + (row_height - control_height) / 2) };
        match setting.kind {
            ControlKind::Choice => context.moves.push((setting.control, control_x, control_y, control_width, control_height)),
            ControlKind::Int | ControlKind::Float => {
                let arrows = scaled(UPDOWN_WIDTH_PIXELS, dpi);
                context.moves.push((setting.control, control_x, control_y, control_width - arrows, control_height));
                // Over a material they stand inside the face of the field, and leave room for the line around it.
                let inset = if context.cards { scaled(FOCUS_LINE_PIXELS, dpi) } else { 0 };
                context.moves.push((setting.updown, control_x + control_width - arrows, control_y + inset, arrows - inset, control_height - 2 * inset));
            }
            ControlKind::Bool | ControlKind::Text => context.moves.push((setting.control, control_x, control_y, control_width, control_height)),
        }
        if picks > 0 {
            let button = scaled(PICK_HOTKEY_BUTTON_WIDTH_PIXELS, dpi);
            context.moves.push((setting.pick, control_x + control_width + picks - button, control_y, button, control_height));
        }
        y = if stacked { control_y + control_height } else { described };
    }
    context.moves.push((setting.reset, x + width - reset_column + scaled(4, dpi), row_top, reset_column - scaled(4, dpi), scaled(22, dpi)));
    setting.marker = RECT { left: x, top: row_top, right: x + scaled(MODIFIED_MARKER_WIDTH_PIXELS, dpi), bottom: y };
    y + pad
}

struct PaintContext<'a> {
    /// Over a material its colour key: the sections are cards there, which the layer under the page has, their titles above
    /// them.
    cards: Option<Rgb>,
    dpi: i32,
    palette: Palette,
    frame_font: windows_sys::Win32::Graphics::Gdi::HFONT,
    settings: &'a SettingsStore,
    controls: &'a [SettingControl],
    marked: Option<&'a str>,
}

/// The rectangles of the sections and hint cards of a page, as `(left, top, right, bottom)` in the page's coordinates.
fn card_rects(nodes: &[Node], cards: &mut Vec<(i32, i32, i32, i32)>) {
    for node in nodes {
        match node {
            Node::Section { children, rect, .. } | Node::HintCard { children, rect, .. } => {
                cards.push((rect.left, rect.top, rect.right, rect.bottom));
                card_rects(children, cards);
            }
            Node::Columns { left, right } => {
                card_rects(left, cards);
                card_rects(right, cards);
            }
            Node::Label(_) | Node::Row { .. } | Node::List { .. } | Node::Setting(_) => {}
        }
    }
}

/// The place of the mark beside the row of the setting `path`, as high as the row, where `nodes` have it.
fn setting_row(nodes: &[Node], controls: &[SettingControl], path: &str) -> Option<RECT> {
    nodes.iter().find_map(|node| match node {
        Node::Setting(setting) if controls.get(setting.index).is_some_and(|control| control.spec.path == path) => Some(setting.marker),
        Node::Section { children, .. } | Node::HintCard { children, .. } => setting_row(children, controls, path),
        Node::Columns { left, right } => setting_row(left, controls, path).or_else(|| setting_row(right, controls, path)),
        Node::Label(_) | Node::Row { .. } | Node::List { .. } | Node::Setting(_) => None,
    })
}

fn paint_nodes(nodes: &[Node], hdc: HDC, context: &PaintContext<'_>) {
    for node in nodes {
        match node {
            Node::Section { title, children, rect } | Node::HintCard { title, children, rect, .. } => {
                let hint = matches!(node, Node::HintCard { .. });
                let frame = if hint { PROMPT_BORDER } else { context.palette.line };
                if let Some(key) = context.cards {
                    if hint {
                        w32::frame_round(hdc, rect, scaled(CARD_CORNER_PIXELS, context.dpi), 1, frame, key, key);
                    }
                    let height = w32::line_height(context.frame_font);
                    let top = rect.top - scaled(CARD_TITLE_GAP_PIXELS, context.dpi) - height;
                    let mut title_rect = RECT { left: rect.left, top, right: rect.right, bottom: top + height };
                    w32::draw_label_text(hdc, title, &mut title_rect, context.frame_font, context.palette.foreground.colorref());
                    paint_nodes(children, hdc, context);
                    continue;
                }
                w32::frame_rect(hdc, rect, frame.colorref());
                let title_text = format!(" {title} ");
                let mut text_rect = RECT {
                    left: rect.left + scaled(SECTION_PADDING_X_PIXELS - 6, context.dpi),
                    top: rect.top - w32::line_height(context.frame_font) / 2,
                    right: rect.right,
                    bottom: rect.top + w32::line_height(context.frame_font),
                };
                let width = w32::text_width(context.frame_font, &title_text);
                let brush = w32::solid_brush(context.palette.content);
                w32::fill_rect(hdc, &RECT { left: text_rect.left, top: text_rect.top, right: text_rect.left + width, bottom: text_rect.bottom }, brush);
                w32::delete_object(brush);
                w32::draw_label_text(hdc, &title_text, &mut text_rect, context.frame_font, context.palette.foreground.colorref());
                paint_nodes(children, hdc, context);
            }
            Node::Columns { left, right } => {
                paint_nodes(left, hdc, context);
                paint_nodes(right, hdc, context);
            }
            Node::Setting(setting) => {
                let control = context.controls.get(setting.index);
                let marked = control.is_some_and(|control| context.marked == Some(control.spec.path.as_str()));
                let modified = control.is_some_and(|control| !context.settings.is_default(&control.spec.path));
                if marked || modified {
                    let brush = w32::solid_brush(if marked { PROMPT_BORDER } else { context.palette.accent });
                    w32::fill_rect(hdc, &setting.marker, brush);
                    w32::delete_object(brush);
                }
            }
            Node::Label(_) | Node::Row { .. } | Node::List { .. } => {}
        }
    }
}

// ------------------------------------------------------------------------------------------------------- builders

struct Builder<'a> {
    ui: &'a Ui,
    page: &'a Page,
    panel: HWND,
}

fn flow_row(cells: Vec<RowCell>, top: i32) -> Node {
    Node::Row { cells, top }
}

impl Builder<'_> {
    fn dpi(&self) -> i32 {
        self.ui.dpi.get()
    }

    fn px(&self, pixels: i32) -> i32 {
        scaled(pixels, self.dpi())
    }

    fn label_window(&self, text: &str, style: LabelStyle) -> HWND {
        let hwnd = w32::create_window("STATIC", text, WS_CHILD | WS_VISIBLE | SS_LEFT | SS_NOPREFIX, 0, self.panel, 0, (0, 0, 10, 10));
        w32::set_font(hwnd, label_font(&self.ui.fonts(), style));
        self.page.styles.borrow_mut().insert(hwnd.to::<isize>(), style);
        hwnd
    }

    fn label(&mut self, text: &str, style: LabelStyle, indent: i32, top: i32) -> Node {
        Node::Label(Label { hwnd: self.label_window(text, style), style, indent, top })
    }

    /// A label whose text the window changes later; its handle comes back with it.
    fn dynamic_label(&mut self, text: &str, style: LabelStyle, top: i32) -> (Node, HWND) {
        let hwnd = self.label_window(text, style);
        (Node::Label(Label { hwnd, style, indent: 0, top: self.px(top) }), hwnd)
    }

    fn id(&self, action: Action) -> usize {
        self.ui.new_id(action)
    }

    /// Over a material the control has its face in the layer under the page (`Page::faces`).
    fn face(&self, hwnd: HWND, kind: FaceKind) {
        if !self.ui.has_backdrop() {
            return;
        }
        self.page.faces.borrow_mut().insert(hwnd.to::<isize>(), Face { kind, rect: RECT { left: 0, top: 0, right: 0, bottom: 0 } });
        if kind == FaceKind::List {
            // The bar of the window's own lies over the one of Windows, which leaves it out.
            w32::add_style(hwnd, WS_CLIPSIBLINGS);
            let bar = w32::create_window(BAR_CLASS, "", WS_CHILD, 0, self.panel, 0, (0, 0, 0, 0));
            w32::raise(bar);
            self.page.bars.borrow_mut().push(Bar { window: bar, control: hwnd, shown: None });
            // SAFETY: the procedure is a plain function that outlives the window.
            unsafe { SetWindowSubclass(hwnd, Some(scrolled_proc), SCROLLED_SUBCLASS_ID, 0) };
        }
    }

    /// Over a material the window draws what stands on the control's face as well (`paint_ink`).
    fn drawn(&self, hwnd: HWND) {
        if self.ui.has_backdrop() {
            // SAFETY: the procedure is a plain function that outlives the window.
            unsafe { SetWindowSubclass(hwnd, Some(ink_proc), INK_SUBCLASS_ID, 0) };
        }
    }

    /// `style` with the solid background; over a material nothing, where the face in the layer under the page stands for it.
    fn edge(&self, style: u32) -> u32 {
        if self.ui.has_backdrop() { 0 } else { style }
    }

    fn push_button(&self, text: &str, style: u32, id: usize, font: windows_sys::Win32::Graphics::Gdi::HFONT) -> HWND {
        let kind = if self.ui.has_backdrop() { BS_OWNERDRAW } else { BS_PUSHBUTTON };
        let hwnd = w32::create_window("BUTTON", text, WS_CHILD | WS_TABSTOP | style | kind.to::<u32>(), 0, self.panel, id, (0, 0, 10, 10));
        w32::set_font(hwnd, font);
        w32::apply_control_theme(hwnd, self.ui.dark.get().unwrap_or(false), Themed::Explorer);
        self.face(hwnd, FaceKind::Button);
        hwnd
    }

    fn drop_down(&self, id: usize) -> HWND {
        let hwnd = w32::create_window("COMBOBOX", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST.to::<u32>(), 0, self.panel, id, (0, 0, 10, 10));
        w32::set_font(hwnd, self.ui.fonts().base);
        w32::apply_control_theme(hwnd, self.ui.dark.get().unwrap_or(false), Themed::Field);
        w32::combo_list_theme(hwnd, self.ui.dark.get().unwrap_or(false));
        w32::combo_set_field_height(hwnd, self.px(ROW_HEIGHT_PIXELS) - 6);
        w32::guard_wheel(hwnd);
        self.face(hwnd, FaceKind::Choice);
        self.drawn(hwnd);
        hwnd
    }

    fn button_cell(&self, text: &str, button: Button, gap: i32) -> (RowCell, HWND) {
        self.action_button(text, Action::Button(button), gap)
    }

    fn action_button(&self, text: &str, action: Action, gap: i32) -> (RowCell, HWND) {
        let fonts = self.ui.fonts();
        let hwnd = self.push_button(text, WS_VISIBLE, self.id(action), fonts.base);
        let width = w32::text_width(fonts.base, text) + 2 * self.px(BUTTON_PADDING_X_PIXELS);
        (RowCell { hwnd, width, height: self.px(BUTTON_HEIGHT_PIXELS), gap: self.px(gap) }, hwnd)
    }

    fn spacer(&self) -> RowCell {
        RowCell { hwnd: null_mut(), width: 0, height: 0, gap: 0 }
    }

    /// A box for a line of text, with room at its right end for the arrows of a number.
    fn edit_window(&self, text: &str, id: usize, font: windows_sys::Win32::Graphics::Gdi::HFONT, arrows: bool) -> HWND {
        let hwnd = w32::create_window("EDIT", text, WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL.to::<u32>(), self.edge(WS_EX_CLIENTEDGE), self.panel, id, (0, 0, 10, 10));
        w32::set_font(hwnd, font);
        w32::apply_control_theme(hwnd, self.ui.dark.get().unwrap_or(false), Themed::Field);
        self.face(hwnd, FaceKind::Line { arrows });
        hwnd
    }

    /// A box for a text of many lines. In the dark scheme the style of the fields left its scroll bar white.
    fn text_window(&self, style: i32, ex_style: u32) -> HWND {
        let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | self.edge(WS_BORDER) | (ES_MULTILINE | ES_AUTOVSCROLL | style).to::<u32>();
        let hwnd = w32::create_window("EDIT", "", style, self.edge(ex_style), self.panel, 0, (0, 0, 10, 10));
        w32::set_font(hwnd, self.ui.fonts().base);
        w32::apply_control_theme(hwnd, self.ui.dark.get().unwrap_or(false), Themed::Explorer);
        self.face(hwnd, FaceKind::List);
        hwnd
    }

    fn edit_cell(&self, gap: i32) -> (RowCell, HWND) {
        let hwnd = self.edit_window("", 0, self.ui.fonts().base, false);
        (RowCell { hwnd, width: 0, height: self.px(ROW_HEIGHT_PIXELS), gap: self.px(gap) }, hwnd)
    }

    fn list_box(&self, rows: i32) -> (Node, HWND) {
        let hwnd = w32::create_window(
            "LISTBOX",
            "",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | self.edge(WS_BORDER) | LBS_NOTIFY.to::<u32>(),
            0,
            self.panel,
            0,
            (0, 0, 10, 10),
        );
        w32::set_font(hwnd, self.ui.fonts().base);
        w32::apply_control_theme(hwnd, self.ui.dark.get().unwrap_or(false), Themed::Explorer);
        self.face(hwnd, FaceKind::List);
        let height = rows * w32::line_height(self.ui.fonts().base) + self.px(6);
        (Node::List { hwnd, height, top: 0, fill: false }, hwnd)
    }

    fn list_view(&self, columns: &[(&str, i32)], rows: i32, top: i32, fill: bool) -> (Node, HWND) {
        let hwnd = w32::create_window(w32::LIST_VIEW_CLASS, "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | self.edge(WS_BORDER) | w32::list_view_styles(), 0, self.panel, 0, (0, 0, 10, 10));
        w32::set_font(hwnd, self.ui.fonts().base);
        w32::apply_control_theme(hwnd, self.ui.dark.get().unwrap_or(false), Themed::Explorer);
        let widths: Vec<i32> = columns.iter().map(|(_, width)| self.px(*width)).collect();
        w32::list_view_setup(hwnd, &columns.iter().map(|(title, _)| *title).zip(widths.iter().copied()).collect::<Vec<_>>());
        self.page.columns.borrow_mut().insert(hwnd.to::<isize>(), widths);
        let palette = self.ui.palette();
        let ground = if self.ui.has_backdrop() { self.ui.key() } else { palette.field };
        w32::list_view_colors(hwnd, ground.colorref(), palette.foreground.colorref());
        self.face(hwnd, FaceKind::List);
        if self.ui.has_backdrop() {
            self.drawn(w32::list_view_header(hwnd));
        } else if palette.dark {
            w32::list_view_dark_header(hwnd, palette.foreground.colorref());
        }
        let height = rows * (w32::line_height(self.ui.fonts().base) + self.px(6)) + self.px(28);
        (Node::List { hwnd, height, top: self.px(top), fill }, hwnd)
    }

    /// A hint on top of the page: its text, which leads where the hint leads when it leads anywhere, and its two buttons.
    fn hint_card(&mut self, view: &HintView) -> Node {
        let text_id = if view.opens.is_some() { self.id(Action::Hint(view.id, Click::Text)) } else { 0 };
        let text = w32::create_window("STATIC", &view.text, WS_CHILD | WS_VISIBLE | SS_LEFT | SS_NOPREFIX | SS_NOTIFY, 0, self.panel, text_id, (0, 0, 10, 10));
        w32::set_font(text, self.ui.fonts().base);
        self.page.styles.borrow_mut().insert(text.to::<isize>(), LabelStyle::Normal);
        let (ok, ok_window) = self.action_button(view.ok, Action::Hint(view.id, Click::Ok), 0);
        let (never, never_window) = self.action_button(view.never, Action::Hint(view.id, Click::Never), STANDARD_GAP_PIXELS);
        let row = flow_row(vec![ok, never, self.spacer()], self.px(CARD_TITLE_GAP_PIXELS));
        let children = vec![Node::Label(Label { hwnd: text, style: LabelStyle::Normal, indent: 0, top: 0 }), row];
        Node::HintCard {
            id: view.id,
            title: view.title.to_owned(),
            children,
            rect: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            windows: vec![text, ok_window, never_window],
        }
    }

    fn section(&self, title: &str, children: Vec<Node>) -> Node {
        Node::Section { title: title.to_owned(), children, rect: RECT { left: 0, top: 0, right: 0, bottom: 0 } }
    }

    /// `_add_setting`: marker, label, control, description and the reset button of one setting.
    fn setting(&mut self, spec: &SettingSpec) -> Node {
        let ui = self.ui;
        let stored = ui.settings().get(&spec.path);
        let dark = ui.dark.get().unwrap_or(false);
        let index = ui.settings_controls.borrow().len();
        let id = self.id(Action::Setting(index));
        let (title, control, updown);
        let fonts = ui.fonts();
        if spec.kind == ControlKind::Bool {
            title = w32::create_window("BUTTON", &spec.title, WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW.to::<u32>(), 0, self.panel, id, (0, 0, 10, 10));
            w32::set_checked(title, stored.as_ref().is_some_and(truthy));
            control = null_mut();
            updown = null_mut();
        } else {
            title = self.label_window(&spec.title, LabelStyle::CardTitle);
            updown = null_mut();
            match spec.kind {
                ControlKind::Choice => {
                    control = self.drop_down(id);
                    w32::combo_reset(control, &spec.labels());
                    w32::combo_select_text(control, &control_text(spec, stored.as_ref()));
                }
                ControlKind::Int | ControlKind::Float => {
                    control = self.edit_window(&control_text(spec, stored.as_ref()), id, fonts.base, true);
                    w32::guard_wheel(control);
                }
                ControlKind::Bool | ControlKind::Text => control = self.edit_window(&control_text(spec, stored.as_ref()), id, fonts.base, false),
            }
        }
        let updown = if matches!(spec.kind, ControlKind::Int | ControlKind::Float) {
            let arrows = w32::create_window("msctls_updown32", "", WS_CHILD | WS_VISIBLE | UDS_ARROWKEYS | UDS_NOTHOUSANDS, 0, self.panel, self.id(Action::Other), (0, 0, 10, 10));
            w32::send(arrows, UDM_SETRANGE32, 0, 100);
            w32::send(arrows, UDM_SETPOS32, 0, 50);
            w32::apply_control_theme(arrows, dark, Themed::Explorer);
            self.drawn(arrows);
            arrows
        } else {
            updown
        };
        let pick = if is_hotkey_setting(&spec.path) {
            // BS_NOTIFY: it says when it loses the keyboard.
            self.push_button(PICK_HOTKEY_LABEL, WS_VISIBLE | BS_NOTIFY.to::<u32>(), self.id(Action::PickHotkey(index)), fonts.base)
        } else {
            null_mut()
        };
        // The first sentence under the title; the whole description when the pointer rests on it (SS_NOTIFY lets the
        // label have the mouse, and with it the tooltip).
        let (shown, whole) = description_parts(&spec.description);
        let problem = if spec.path == GENERAL_AUTOSTART.path() { ui.state.borrow().start_problem.clone() } else { String::new() };
        let description = if problem.is_empty() { self.label_window(&shown, LabelStyle::Muted) } else { self.label_window(&problem, LabelStyle::Error) };
        if let Some(whole) = whole {
            w32::add_style(description, SS_NOTIFY);
            self.add_tooltip(description, &whole);
        }
        let reset_id = self.id(Action::Reset(index));
        let reset = self.push_button(RESET_BUTTON_LABEL, 0, reset_id, fonts.small);
        self.add_tooltip(reset, RESET_BUTTON_HINT);
        drop(fonts);
        ui.settings_controls.borrow_mut().push(SettingControl { spec: spec.clone(), title, control, updown, pick, reset, description });
        let modified = !ui.settings().is_default(&spec.path);
        if modified {
            // SAFETY: the reset button is ours.
            unsafe { ShowWindow(reset, SW_SHOW) };
            if spec.kind == ControlKind::Bool {
                w32::set_modified(title, true);
            } else {
                self.page.styles.borrow_mut().insert(title.to::<isize>(), LabelStyle::CardTitleModified);
            }
        }
        Node::Setting(SettingNode { index, kind: spec.kind, title, control, updown, pick, reset, description, marker: RECT { left: 0, top: 0, right: 0, bottom: 0 } })
    }

    fn add_tooltip(&self, tool: HWND, text: &str) {
        let tooltip = self.ui.controls.borrow().tooltip;
        if tooltip.is_null() {
            return;
        }
        let text = wide(text);
        // SAFETY: TTTOOLINFOW is plain data; the text lives through the call, which copies it.
        let mut info: TTTOOLINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = (size_of::<TTTOOLINFOW>()).low::<u32>();
        info.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
        info.hwnd = self.panel;
        info.uId = tool.to::<usize>();
        info.lpszText = text.as_ptr().cast_mut();
        w32::send(tooltip, TTM_ADDTOOLW, 0, std::ptr::from_ref(&info).to::<LPARAM>());
        if !self.page.glass.is_null() {
            // Beside the letters of the control the layer under the page has the mouse: the tip is that of the place there,
            // which the layout tells it (`place_tips`).
            (info.uFlags, info.hwnd) = (TTF_SUBCLASS, self.page.glass);
            w32::send(tooltip, TTM_ADDTOOLW, 0, std::ptr::from_ref(&info).to::<LPARAM>());
        }
    }

    fn settings_section(&mut self, title: &str, specs: &[SettingSpec]) -> Node {
        let children = specs.iter().map(|spec| self.setting(spec)).collect();
        self.section(title, children)
    }

    fn overview(&mut self) -> Vec<Node> {
        let state_texts = {
            let state = self.ui.state.borrow();
            (state.status.clone(), state.layout.clone(), state.count.clone(), state.last_action.clone(), state.shown_error().clone())
        };
        let (status_node, status) = self.dynamic_label(&state_texts.0, LabelStyle::CardTitle, 0);
        let (layout_node, layout) = self.dynamic_label(&state_texts.1, LabelStyle::Normal, CARD_TITLE_GAP_PIXELS);
        let (count_node, count) = self.dynamic_label(&state_texts.2, LabelStyle::Normal, STATUS_LINE_GAP_PIXELS);
        let (last_node, last) = self.dynamic_label(&state_texts.3, LabelStyle::Normal, STATUS_LINE_GAP_PIXELS);
        let (error_node, error) = self.dynamic_label(&state_texts.4, LabelStyle::Error, STATUS_LINE_GAP_PIXELS);
        {
            let mut controls = self.ui.controls.borrow_mut();
            controls.overview_status = status;
            controls.overview_layout = layout;
            controls.overview_count = count;
            controls.overview_last = last;
            controls.overview_error = error;
        }
        let enabled = self.setting(&autocorrection_settings()[0]);
        let state = self.section("Состояние", vec![status_node, layout_node, count_node, last_node, error_node, enabled]);
        let hint = self.label(
            "Напечатайте ghbdtn, если сейчас раскладка EN, или руддщ, если RU: после паузы появится «привет» или hello. Можно также нажать пробел. Раскладку перед проверкой не переключайте: первое слово после ручной смены программа обычно оставляет как набрано.",
            LabelStyle::Normal,
            0,
            0,
        );
        // The field is typed in as any other program is, and the engine has to be told when it has the keyboard.
        let id = self.id(Action::TestField);
        let entry = self.edit_window("", id, self.ui.fonts().test, false);
        let height = w32::line_height(self.ui.fonts().test) + self.px(8);
        let row = flow_row(vec![RowCell { hwnd: entry, width: 0, height, gap: 0 }], self.px(TEST_ENTRY_PADDING_TOP_PIXELS));
        let note = self.label("Поле обрабатывается тем же глобальным Win32 backend, что и другие приложения.", LabelStyle::Muted, 0, self.px(TEST_ENTRY_PADDING_BOTTOM_PIXELS));
        vec![state, self.section("Проверка в реальном поле", vec![hint, row, note])]
    }

    fn autocorrection(&mut self) -> Vec<Node> {
        let behavior = self.settings_section("Распознавание", &autocorrection_settings());
        let triggers = self.settings_section("Когда проверять слово", &trigger_settings());
        let quirks = self.settings_section("Особенности программ", &application_settings());
        vec![Node::Columns { left: vec![behavior], right: vec![triggers] }, quirks]
    }

    fn layouts(&mut self) -> Vec<Node> {
        let top = self.px(LAYOUT_LANGUAGE_LABEL_PADDING_TOP_PIXELS);
        let bottom = self.px(LAYOUT_LANGUAGE_LABEL_PADDING_BOTTOM_PIXELS);
        let children = vec![
            self.label("Английская раскладка", LabelStyle::CardTitle, 0, 0),
            self.label("EN — primary language 0x09", LabelStyle::Normal, 0, top),
            self.label("Русская раскладка", LabelStyle::CardTitle, 0, bottom),
            self.label("RU — primary language 0x19", LabelStyle::Normal, 0, top),
            {
                let (cell, _) = self.button_cell("Обновить диагностику", Button::RefreshDiagnostics, 0);
                flow_row(vec![cell, self.spacer()], bottom)
            },
        ];
        let system = self.section("Системная пара", children);
        let mut manual: Vec<Node> = manual_switch_settings().iter().map(|spec| self.setting(spec)).collect();
        manual.push(self.label(
            "Когда вы сами меняете язык перед вводом, первое завершённое слово остаётся в выбранной раскладке. Следующие слова снова анализируются автоматически.",
            LabelStyle::Normal,
            0,
            self.px(MANUAL_SWITCH_NOTE_PADDING_TOP_PIXELS),
        ));
        vec![system, self.section("Ручное переключение", manual)]
    }

    fn hotkeys(&mut self) -> Vec<Node> {
        vec![self.settings_section("Глобальные команды", &windows_hotkey_settings())]
    }

    fn appearance(&mut self) -> Vec<Node> {
        let (major, _, build) = w32::windows_version();
        let mut children = Vec::new();
        for spec in windows_system_settings(major, build, &self.ui.settings().read(APPEARANCE_ACCENT).unwrap_or_default()) {
            children.push(self.setting(&spec));
            if spec.path == APPEARANCE_ACCENT.path() {
                let (pick, _) = self.button_cell("Выбрать свой цвет…", Button::PickAccent, 0);
                children.push(flow_row(vec![pick, self.spacer()], self.px(STANDARD_GAP_PIXELS)));
            }
            if spec.path == GENERAL_SOUND_FILE.path() {
                // The buttons go right under the field they fill and play, not at the end of the section.
                let (pick, _) = self.button_cell("Выбрать звук…", Button::PickSoundFile, 0);
                let (test, _) = self.button_cell("Проверить звук", Button::TestSound, STANDARD_GAP_PIXELS);
                children.push(flow_row(vec![pick, test, self.spacer()], self.px(STANDARD_GAP_PIXELS)));
            }
        }
        vec![self.section("Интеграция с Windows", children)]
    }

    fn exclusions(&mut self) -> Vec<Node> {
        let gap = STANDARD_GAP_PIXELS;
        let (applications, application_list) = self.list_box(APPLICATION_LIST_HEIGHT_ROWS);
        let (active, _) = self.button_cell("Активное окно", Button::AddActive, 0);
        let (pick, _) = self.button_cell("Выбрать .exe…", Button::PickExecutable, gap);
        let (remove, _) = self.button_cell("Удалить", Button::RemoveApplication, 0);
        let buttons = flow_row(vec![active, pick, self.spacer(), remove], self.px(GROUP_GAP_PIXELS));
        let combo = self.drop_down(self.id(Action::Other));
        let (refresh, _) = self.button_cell("Обновить список", Button::LoadCatalog, gap);
        let (from_list, _) = self.button_cell("Добавить из списка", Button::AddCatalog, gap);
        let catalog = flow_row(
            vec![RowCell { hwnd: combo, width: 0, height: self.px(ROW_HEIGHT_PIXELS), gap: 0 }, refresh, from_list],
            self.px(gap),
        );
        let (entry, manual_application) = self.edit_cell(0);
        let (add_manual, _) = self.button_cell("Добавить вручную", Button::AddManual, gap);
        let manual = flow_row(vec![entry, add_manual], self.px(gap));
        let programs = self.section("Программы", vec![applications, buttons, catalog, manual]);
        let (words, word_list) = self.list_box(WORD_LIST_HEIGHT_ROWS);
        let (word_entry, manual_word) = self.edit_cell(0);
        let (add, _) = self.button_cell("Добавить", Button::AddWord, gap);
        let (delete, _) = self.button_cell("Удалить", Button::RemoveWord, gap);
        let word_row = flow_row(vec![word_entry, add, delete], self.px(gap));
        let words = self.section("Слова", vec![words, word_row]);
        {
            let mut controls = self.ui.controls.borrow_mut();
            controls.application_list = application_list;
            controls.word_list = word_list;
            controls.catalog_combo = combo;
            controls.manual_application = manual_application;
            controls.manual_word = manual_word;
        }
        // The catalog combo's entries come from the last listing.
        let labels: Vec<String> = self.ui.state.borrow().catalog.iter().map(|(label, _)| label.clone()).collect();
        w32::combo_reset(combo, &labels);
        if let Some(first) = labels.first() {
            w32::combo_select_text(combo, first);
        }
        vec![programs, words]
    }

    fn history(&mut self) -> Vec<Node> {
        let (refresh, _) = self.button_cell("Обновить", Button::RefreshHistory, 0);
        let (clear, _) = self.button_cell("Очистить историю", Button::ClearHistory, 0);
        let toolbar = flow_row(vec![refresh, self.spacer(), clear], 0);
        let columns = [
            ("Время UTC", HISTORY_TIME_COLUMN_WIDTH_PIXELS),
            ("Было", HISTORY_WORD_COLUMN_WIDTH_PIXELS),
            ("Стало", HISTORY_WORD_COLUMN_WIDTH_PIXELS),
            ("Приложение", HISTORY_APPLICATION_COLUMN_WIDTH_PIXELS),
            ("Уверенность", HISTORY_CONFIDENCE_COLUMN_WIDTH_PIXELS),
        ];
        let (list, hwnd) = self.list_view(&columns, HISTORY_TREE_MIN_ROWS, GROUP_GAP_PIXELS, true);
        self.ui.controls.borrow_mut().history_list = hwnd;
        vec![toolbar, list]
    }

    fn updates(&mut self) -> Vec<Node> {
        let view = self.ui.state.borrow().updates.clone();
        let (version_node, version) = self.dynamic_label(&view.version, LabelStyle::CardTitle, 0);
        let (status_node, status) = self.dynamic_label(&view.status, LabelStyle::Normal, CARD_TITLE_GAP_PIXELS);
        let (progress_node, progress) = self.dynamic_label(&view.progress, LabelStyle::Muted, STATUS_LINE_GAP_PIXELS);
        let state = self.section("Состояние", vec![version_node, status_node, progress_node]);
        let policy = self.settings_section("Политика", &update_settings());
        let gap = STANDARD_GAP_PIXELS;
        let (check, check_button) = self.button_cell("Проверить сейчас", Button::CheckUpdates, 0);
        let (install, install_button) = self.button_cell("Установить сейчас", Button::InstallUpdate, gap);
        let (release, release_button) = self.button_cell("Открыть выпуск", Button::OpenRelease, gap);
        let row = flow_row(vec![check, install, release, self.spacer()], 0);
        let note = self.label(
            match crate::portable::placement() {
                Some(Placement::Portable { updatable: true, .. }) => {
                    "Это портативная копия: настройки и данные лежат в папках config и data рядом с KeySwitch.exe. Обновляется она прямо в своей папке, настройки и данные при этом сохраняются. При обновлении окно закроется и KeySwitch запустится снова."
                }
                Some(Placement::Portable { .. }) => {
                    "Это портативная копия: настройки и данные лежат в папках config и data рядом с KeySwitch.exe. Саму программу в этой папке заменить нельзя, поэтому обновляется она вручную: откройте выпуск, скачайте архив для своей системы, закройте KeySwitch и распакуйте архив поверх этой папки."
                }
                Some(Placement::Unwritable { .. }) => {
                    "Это портативная копия, но в её папку нельзя записывать: настройки и данные хранятся в профиле пользователя. Обновляется она вручную: откройте выпуск, скачайте архив для своей системы, закройте KeySwitch и распакуйте архив поверх папки программы."
                }
                Some(Placement::NotInstalled) => {
                    "Эта копия запущена не из папки, в которую KeySwitch ставит установщик, поэтому обновляется она вручную: откройте выпуск и скачайте установщик или архив для своей системы."
                }
                Some(Placement::Profile) | None => {
                    "Автоустановка работает для Setup EXE текущего пользователя и не требует прав администратора. Прежняя версия закроется, только когда новая запустится на этом компьютере."
                }
            },
            LabelStyle::Muted,
            0,
            self.px(GROUP_GAP_PIXELS),
        );
        {
            let mut controls = self.ui.controls.borrow_mut();
            controls.update_version = version;
            controls.update_status = status;
            controls.update_progress = progress;
            controls.update_check = check_button;
            controls.update_install = install_button;
            controls.update_release = release_button;
        }
        let actions = self.section("Действия", vec![row, note]);
        vec![state, policy, actions]
    }

    fn maintenance(&mut self) -> Vec<Node> {
        let (count_node, count) = self.dynamic_label(&learning_count_text(self.ui.services.engine.learning.count()), LabelStyle::Normal, 0);
        let columns = [
            ("Сочетание", LEARNING_WORD_COLUMN_WIDTH_PIXELS),
            ("В другой раскладке", LEARNING_WORD_COLUMN_WIDTH_PIXELS),
            ("Условие", LEARNING_CONDITION_COLUMN_WIDTH_PIXELS),
            ("Действие", LEARNING_ACTION_COLUMN_WIDTH_PIXELS),
        ];
        let (list, rules) = self.list_view(&columns, LEARNING_TREE_HEIGHT_ROWS, GROUP_GAP_PIXELS, false);
        let note = self.label(
            "Правило говорит, что делать со словом, которое совпадает с сочетанием букв, начинается с него или содержит его: переводить в другую раскладку или нет. Правило важнее решения модели. Чтобы добавить правило для последнего слова, дважды нажмите клавишу ручного преобразования (Pause), затем Enter: окно правила откроется уже заполненным. Правило появляется только по кнопке OK.",
            LabelStyle::Muted,
            0,
            self.px(STANDARD_GAP_PIXELS),
        );
        let gap = STANDARD_GAP_PIXELS;
        let mut cells = Vec::new();
        for (index, (text, button)) in
            [("Добавить…", Button::AddRule), ("Изменить…", Button::EditRule), ("Удалить выбранное", Button::DeleteRules), ("Удалить все", Button::ClearRules)].into_iter().enumerate()
        {
            cells.push(self.button_cell(text, button, if index == 0 { 0 } else { gap }).0);
        }
        cells.push(self.spacer());
        let actions = flow_row(cells, self.px(GROUP_GAP_PIXELS));
        let mut learning_rows = vec![count_node, list, note, actions];
        learning_rows.extend(rule_settings().iter().map(|spec| self.setting(spec)));
        let learning = self.section("Правила переключения", learning_rows);
        let (snippets_count_node, snippets_count) = self.dynamic_label(&snippet_count_text(self.ui.services.engine.snippets.count()), LabelStyle::Normal, 0);
        let snippet_columns = [("Сокращение", 160), ("Текст подстановки", 400)];
        let (snippets_list_node, snippets_list) = self.list_view(&snippet_columns, 5, GROUP_GAP_PIXELS, false);
        // What saving does: changes the abbreviation double-clicked in the list, or adds a new one.
        let (snippet_status_node, snippet_status) = self.dynamic_label(&SnippetEditor::default().status(), LabelStyle::Muted, GROUP_GAP_PIXELS);
        let (trigger_cell, snippet_trigger) = self.edit_cell(0);
        let (save_snippet_cell, _) = self.button_cell("Сохранить", Button::SaveSnippet, gap);
        let (new_snippet_cell, _) = self.button_cell("Новое", Button::NewSnippet, gap);
        let trigger_row = flow_row(vec![trigger_cell, save_snippet_cell, new_snippet_cell], self.px(STANDARD_GAP_PIXELS));
        let snippet_replacement = self.text_window(ES_WANTRETURN, WS_EX_CLIENTEDGE);
        let replacement_height = 4 * w32::line_height(self.ui.fonts().base) + self.px(10);
        let replacement_node = Node::List { hwnd: snippet_replacement, height: replacement_height, top: self.px(STANDARD_GAP_PIXELS), fill: false };
        let snippet_hint = self.label(&snippet_template_hint(true), LabelStyle::Muted, 0, self.px(STANDARD_GAP_PIXELS));
        let (del_snippet, _) = self.button_cell("Удалить выбранное", Button::DeleteSnippets, 0);
        let (clear_snippets, _) = self.button_cell("Удалить все", Button::ClearSnippets, gap);
        let snippet_actions = flow_row(vec![del_snippet, clear_snippets, self.spacer()], self.px(STANDARD_GAP_PIXELS));
        let mut snippet_rows: Vec<Node> = snippet_settings(true, true, true).iter().map(|spec| self.setting(spec)).collect();
        snippet_rows.extend([snippets_count_node, snippets_list_node, snippet_status_node, trigger_row, replacement_node, snippet_hint, snippet_actions]);
        let snippets_section = self.section("Сокращения (расширитель текста)", snippet_rows);
        let reset_note = self.label("Вернуть все параметры по умолчанию. История и правила переключения сохранятся.", LabelStyle::Normal, 0, 0);
        let (reset, _) = self.button_cell("Сбросить настройки", Button::ResetSettings, 0);
        let settings = self.section("Настройки", vec![reset_note, flow_row(vec![reset, self.spacer()], self.px(GROUP_GAP_PIXELS))]);
        let mut diagnostics: Vec<Node> = diagnostic_settings().iter().map(|spec| self.setting(spec)).collect();
        let (log_node, log_state) = self.dynamic_label("", LabelStyle::Normal, STANDARD_GAP_PIXELS);
        diagnostics.push(log_node);
        let (open, _) = self.button_cell("Открыть папку журнала", Button::OpenLogDirectory, 0);
        diagnostics.push(flow_row(vec![open, self.spacer()], self.px(STANDARD_GAP_PIXELS)));
        let diagnostics = self.section("Технический журнал", diagnostics);
        let locations = locations_text(
            &self.ui.settings().path.display().to_string(),
            &self.ui.services.history.path.display().to_string(),
            &self.ui.services.engine.learning.path.display().to_string(),
            &log_path().display().to_string(),
        );
        let locations_label = self.label(&locations, LabelStyle::Normal, 0, 0);
        let locations = self.section("Локальные файлы", vec![locations_label]);
        {
            let mut controls = self.ui.controls.borrow_mut();
            controls.learning_list = rules;
            controls.learning_text = count;
            controls.snippets_list = snippets_list;
            controls.snippets_text = snippets_count;
            controls.snippet_trigger = snippet_trigger;
            controls.snippet_replacement = snippet_replacement;
            controls.snippet_status = snippet_status;
            controls.log_state = log_state;
        }
        vec![learning, snippets_section, settings, diagnostics, locations]
    }

    fn about(&mut self) -> Vec<Node> {
        let text = self.text_window(ES_READONLY, 0);
        let height = DIAGNOSTICS_TEXT_HEIGHT_ROWS * w32::line_height(self.ui.fonts().base) + self.px(6);
        let (refresh, _) = self.button_cell("Обновить", Button::RefreshDiagnostics, 0);
        let (copy, _) = self.button_cell("Копировать", Button::CopyDiagnostics, STANDARD_GAP_PIXELS);
        let buttons = flow_row(vec![refresh, copy, self.spacer()], self.px(GROUP_GAP_PIXELS));
        self.ui.controls.borrow_mut().diagnostics = text;
        let details = self.section("Диагностика Win32 backend", vec![Node::List { hwnd: text, height, top: 0, fill: false }, buttons]);
        let license = self.label("Лицензия: GNU GPL-3.0-or-later · https://github.com/olegius88/keyswitch", LabelStyle::Muted, 0, 0);
        vec![details, license]
    }
}
