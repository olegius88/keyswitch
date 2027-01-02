//! The settings window in `AppKit`: pages built from the same setting descriptions as on Windows, the list of them at the left as there, the
//! lists and actions beside the settings, the learning prompt and the rule editor.
#![cfg_attr(target_os = "macos", expect(unsafe_code, reason = "calls into the macOS system libraries"))]
use ks_cast::To as _;
use std::cell::RefCell;
use std::sync::Arc;

use ks_config::constants::GENERAL_SOUND_FILE;
use ks_config::history::data_dir;
use ks_config::snippets::Snippet;
use ks_config::learning::{RuleAction, RuleMatch};
use ks_engine::LearningPrompt;
use ks_engine::engine::single_key_conflict;
use ks_engine::rule_editor::{RuleDraft, build_rule, draft_from_prompt, layout_hint, prompt_word_line};
use ks_ui::hints::{HintView, Place};
use ks_ui::windows_ui_model::{description_parts, hotkey_refusal, is_hotkey_setting, settings_window_title, SettingSpec, truthy, ControlKind, control_text, choice_value, parse_number, status_line, string_list, history_row, learning_count_text, rule_row, catalog_label, mac_autocorrection_settings, trigger_settings, application_settings, manual_switch_settings, hotkey_settings, system_settings, diagnostic_settings, rule_settings, sound_file_problem, update_view, snippet_template_hint, snippet_count_text, snippet_row, snippet_settings, with_application, SnippetEditor};
use ks_updates::UpdateSnapshot;
use objc2::encode::{Encode, Encoding, RefEncode};
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use serde_json::{Value, json};

use crate::constants::{BOX_TITLE_NONE, BOX_TYPE_CUSTOM, HINT_CARD_CORNER_POINTS, HINT_MARKER_BORDER_POINTS, HINT_MARKER_CORNER_POINTS, HINT_MARKER_INSET_POINTS, SOUND_BUTTON_GAP_POINTS, SOUND_BUTTON_WIDTH_POINTS, SOUND_FILE_FORMATS, WINDOW_ORDER_BELOW, ALERT_FIRST_BUTTON_RETURN, MATERIAL_SIDEBAR, TABLE_STYLE_SOURCE_LIST, TAB_VIEW_WITHOUT_TABS};
use crate::desktop_app::{self, Services, awaiting_permission, quit};
use crate::hint_panel::{card_view, hint_target};
use crate::hint_place::{page_slot, settings_page};
use crate::macos_app::{PERMISSION_WAIT_STATUS, VERSION};
use crate::macos_backend::key_name_exists;
use crate::macos_native::{run_dialog_on_main, run_on_main};
use crate::macos_system::MacApplicationCatalog;
use crate::macos_update::mac_update_settings;
use crate::macos_objc::{Id, choose_sound_file, open_path, play_correction_sound, string, text_of};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rect {
    pub origin: Point,
    pub size: Size,
}

// SAFETY: the layouts are those of CGPoint, CGSize and CGRect, as their encodings say.
unsafe impl Encode for Point {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
}
// SAFETY: as above.
unsafe impl Encode for Size {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
}
// SAFETY: as above.
unsafe impl Encode for Rect {
    const ENCODING: Encoding = Encoding::Struct("CGRect", &[Point::ENCODING, Size::ENCODING]);
}
// SAFETY: as above.
unsafe impl RefEncode for Rect {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING);
}

#[must_use]
pub fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { origin: Point { x, y }, size: Size { width, height } }
}

/// The list of the pages: their names stand in it whole, which a strip of ten tabs cut short (#98).
pub const PAGE_LIST_WIDTH: f64 = 200.0;
/// A page and the scroll bar beside it.
const CONTENT_WIDTH: f64 = 720.0;
const WINDOW_WIDTH: f64 = PAGE_LIST_WIDTH + CONTENT_WIDTH;
const WINDOW_HEIGHT: f64 = 620.0;
const PAGE_WIDTH: f64 = 700.0;
const MARGIN: f64 = 16.0;
const STYLE_TITLED_CLOSABLE_MINIATURIZABLE: u64 = 1 | 2 | 4;
pub const STYLE_PANEL_NONACTIVATING: u64 = 1 << 7;
pub const BUFFERED: u64 = 2;
const BUTTON_TYPE_SWITCH: u64 = 3;
pub const WINDOW_LEVEL_FLOATING: isize = 3;

pub const PAGES: [(&str, &str); 10] = [
    ("overview", "Обзор"),
    ("autocorrection", "Автокоррекция"),
    ("layouts", "Раскладки"),
    ("hotkeys", "Горячие клавиши"),
    ("exclusions", "Исключения"),
    ("appearance", "Внешний вид"),
    ("history", "История"),
    ("updates", "Обновления"),
    ("maintenance", "Обслуживание"),
    ("about", "О программе"),
];

// The actions of the plain buttons, by their tags.
const ACTION_SAVE_EXCLUSIONS: isize = 1;
const ACTION_REFRESH_HISTORY: isize = 2;
const RELEASES_PAGE: &str = "https://github.com/olegius88/keyswitch/releases";
const UPDATES_NOTE: &str = "Обновления берутся только из выпусков KeySwitch на GitHub: архив сверяется по SHA-256, новая версия — по подписи разработчика, поэтому разрешение «Универсальный доступ» сохраняется. Если новая версия не запустится, вернётся прежняя.";
const ACTION_OPEN_RELEASES: isize = 3;
const ACTION_CHECK_UPDATES: isize = 11;
const ACTION_INSTALL_UPDATE: isize = 12;
const ACTION_ADD_RULE: isize = 4;
const ACTION_CLEAR_RULES: isize = 5;
const ACTION_SAVE_SNIPPET: isize = 15;
const ACTION_REMOVE_SNIPPET: isize = 16;
const ACTION_CLEAR_SNIPPETS: isize = 17;
const ACTION_OPEN_SNIPPET: isize = 18;
const ACTION_NEW_SNIPPET: isize = 19;
const ACTION_OPEN_LOGS: isize = 6;
const ACTION_RESET_SETTINGS: isize = 7;
const ACTION_QUIT: isize = 8;
const ACTION_ADD_APPLICATION: isize = 10;
const ACTION_PICK_SOUND: isize = 13;
const ACTION_TEST_SOUND: isize = 14;

struct Ui {
    services: Arc<Services>,
    window: Id,
    page_list: Id,
    tabs: Id,
    target: Id,
    specs: Vec<SettingSpec>,
    controls: Vec<Id>,
    status: Id,
    /// The field of the first page to try a word in: the keyboard goes there as the window opens on that page.
    trial: Id,
    catalog: Id,
    catalog_items: Vec<(String, String)>,
    applications: Id,
    words: Id,
    history: Id,
    rules: Id,
    snippets: Id,
    snippet_trigger: Id,
    snippet_replacement: Id,
    /// What saving does: changes the abbreviation opened with «Изменить», or adds a new one.
    snippet_status: Id,
    snippet_editor: SnippetEditor,
    prompt: Id,
    prompt_text: Id,
    pages: Vec<PageView>,
    cards: Vec<HintCard>,
    /// The control a hint led to when its text was clicked.
    marked: Id,
    /// The Updates page: what the manager says, the version found, the download, and the buttons that depend on them.
    update_status: Id,
    update_version: Id,
    update_progress: Id,
    update_check: Id,
    update_install: Id,
    update_release: Id,
    release_url: String,
}

/// A page's scrolling view and how tall it is now.
struct PageView {
    identifier: &'static str,
    document: Id,
    height: f64,
}

/// A hint on top of a page: the page's controls moved down by `shift` to make room.
struct HintCard {
    id: &'static str,
    slot: isize,
    page: usize,
    view: Id,
    marker: Id,
    shift: f64,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

fn with_ui<T>(action: impl FnOnce(&mut Ui) -> T) -> Option<T> {
    UI.with(|ui| ui.try_borrow_mut().ok().and_then(|mut ui| ui.as_mut().map(action)))
}

extern "C-unwind" fn control_changed(_this: &AnyObject, _selector: Sel, sender: *mut AnyObject) {
    // SAFETY: the sender is the control AppKit passes for the time of this call.
    let tag: isize = unsafe { msg_send![sender, tag] };
    let index = tag.bits::<usize>();
    run_on_main(Box::new(move || {
        with_ui(|ui| ui.save_control(index));
    }));
}

/// Closing the window hides it, or ends the program when the setting says so and nothing else is left to reach it.
extern "C-unwind" fn window_will_close(_this: &AnyObject, _selector: Sel, notification: *mut AnyObject) {
    // The red button leaves the field being edited as it is, and what was typed there would stay on the screen unsaved.
    // Taking the focus from the field ends the edit, so its action puts the save ahead of the block below, which may end
    // the program.
    // SAFETY: AppKit passes the notification, whose object is the closing window; nil takes the focus from every control.
    unsafe {
        let window: Id = msg_send![notification, object];
        let _: bool = msg_send![window, makeFirstResponder: std::ptr::null_mut::<AnyObject>()];
    }
    run_on_main(Box::new(|| {
        // A card counts as shown once drawn: the next opening of the window does not bring it back.
        remove_hint_cards();
        let keep = with_ui(|ui| setting_is_on(ui, "general.close_to_tray") && setting_is_on(ui, "appearance.show_indicator"));
        if keep == Some(false) {
            quit();
        }
    }));
}

/// Another page is in front: the hints may have something to say on it.
extern "C-unwind" fn tab_selected(_this: &AnyObject, _selector: Sel, _tabs: *mut AnyObject, _item: *mut AnyObject) {
    run_on_main(Box::new(show_page_card));
}

/// The list of the pages has one row for each.
extern "C-unwind" fn page_count(_this: &AnyObject, _selector: Sel, _list: *mut AnyObject) -> isize {
    PAGES.len().to::<isize>()
}

/// The name of a page in the list, in the middle of its row and as wide as it is.
extern "C-unwind" fn page_name(_this: &AnyObject, _selector: Sel, _list: *mut AnyObject, _column: *mut AnyObject, row: isize) -> *mut AnyObject {
    let Some((_, title)) = usize::try_from(row).ok().and_then(|row| PAGES.get(row)) else { return std::ptr::null_mut() };
    // SAFETY: messages on the main thread; the list keeps the view it is given.
    unsafe {
        let cell: Id = msg_send![class!(NSTableCellView), new];
        let cell: Id = msg_send![cell, autorelease];
        let name: Id = msg_send![class!(NSTextField), labelWithString: string(title)];
        let _: () = msg_send![name, setTranslatesAutoresizingMaskIntoConstraints: false];
        add(cell, name);
        let _: () = msg_send![cell, setTextField: name];
        let (middle, middle_of_row): (Id, Id) = (msg_send![name, centerYAnchor], msg_send![cell, centerYAnchor]);
        let (start, start_of_row): (Id, Id) = (msg_send![name, leadingAnchor], msg_send![cell, leadingAnchor]);
        for (one, other) in [(middle, middle_of_row), (start, start_of_row)] {
            let held: Id = msg_send![one, constraintEqualToAnchor: other];
            let _: () = msg_send![held, setActive: true];
        }
        cell
    }
}

/// Another page was chosen in the list.
extern "C-unwind" fn page_chosen(_this: &AnyObject, _selector: Sel, _notification: *mut AnyObject) {
    run_on_main(Box::new(|| {
        with_ui(|ui| ui.open_chosen_page());
    }));
}

fn setting_is_on(ui: &Ui, path: &str) -> bool {
    ui.services.settings.get(path).as_ref().is_none_or(truthy)
}

extern "C-unwind" fn button_pressed(_this: &AnyObject, _selector: Sel, sender: *mut AnyObject) {
    // SAFETY: the sender is the button AppKit passes for the time of this call.
    let tag: isize = unsafe { msg_send![sender, tag] };
    // Many of the buttons open a dialog.
    run_dialog_on_main(Box::new(move || action(tag)));
}

extern "C-unwind" fn is_flipped(_this: &AnyObject, _selector: Sel) -> Bool {
    Bool::YES
}

fn register_classes() -> Option<&'static AnyClass> {
    let mut flipped = ClassBuilder::new(c"KeySwitchFlippedView", class!(NSView))?;
    // SAFETY: the function has the signature of the selector.
    unsafe { flipped.add_method(sel!(isFlipped), { let method: extern "C-unwind" fn(_, _) -> _ = is_flipped; method }) };
    flipped.register();
    let mut target = ClassBuilder::new(c"KeySwitchSettingsTarget", class!(NSObject))?;
    // SAFETY: the functions have the signatures of these selectors.
    unsafe {
        target.add_method(sel!(controlChanged:), { let method: extern "C-unwind" fn(_, _, _) = control_changed; method });
        target.add_method(sel!(buttonPressed:), { let method: extern "C-unwind" fn(_, _, _) = button_pressed; method });
        target.add_method(sel!(windowWillClose:), { let method: extern "C-unwind" fn(_, _, _) = window_will_close; method });
        target.add_method(sel!(tabView:didSelectTabViewItem:), { let method: extern "C-unwind" fn(_, _, _, _) = tab_selected; method });
        target.add_method(sel!(numberOfRowsInTableView:), { let method: extern "C-unwind" fn(_, _, _) -> _ = page_count; method });
        target.add_method(sel!(tableView:viewForTableColumn:row:), { let method: extern "C-unwind" fn(_, _, _, _, _) -> _ = page_name; method });
        target.add_method(sel!(tableViewSelectionDidChange:), { let method: extern "C-unwind" fn(_, _, _) = page_chosen; method });
    }
    Some(target.register())
}

fn add(parent: Id, child: Id) {
    // SAFETY: messages on the main thread to live views.
    unsafe {
        let _: () = msg_send![parent, addSubview: child];
    }
}

/// A wrapping label placed at `y`; says how tall it came out.
fn label(parent: Id, text: &str, y: f64, small: bool) -> f64 {
    label_with_tip(parent, text, None, y, small)
}

/// A label that shows `tip` when the pointer rests on it.
fn label_with_tip(parent: Id, text: &str, tip: Option<&str>, y: f64, small: bool) -> f64 {
    // SAFETY: messages on the main thread; the label stays alive as a subview of its parent.
    unsafe {
        let field: Id = msg_send![class!(NSTextField), wrappingLabelWithString: string(text)];
        if let Some(tip) = tip {
            let _: () = msg_send![field, setToolTip: string(tip)];
        }
        if small {
            let font: Id = msg_send![class!(NSFont), systemFontOfSize: 11.0_f64];
            let _: () = msg_send![field, setFont: font];
            let color: Id = msg_send![class!(NSColor), secondaryLabelColor];
            let _: () = msg_send![field, setTextColor: color];
        }
        let fitted: Size = msg_send![field, sizeThatFits: Size { width: PAGE_WIDTH - 2.0 * MARGIN, height: 10000.0 }];
        let _: () = msg_send![field, setFrame: rect(MARGIN, y, PAGE_WIDTH - 2.0 * MARGIN, fitted.height)];
        add(parent, field);
        fitted.height
    }
}

/// A label whose text changes, `height` tall.
fn changing_label(parent: Id, y: f64, height: f64, small: bool) -> Id {
    // SAFETY: messages on the main thread; the label stays alive as a subview of its parent.
    unsafe {
        let field: Id = msg_send![class!(NSTextField), wrappingLabelWithString: string("")];
        if small {
            let color: Id = msg_send![class!(NSColor), secondaryLabelColor];
            let _: () = msg_send![field, setTextColor: color];
        }
        let _: () = msg_send![field, setFrame: rect(MARGIN, y, PAGE_WIDTH - 2.0 * MARGIN, height)];
        add(parent, field);
        field
    }
}

fn set_enabled(control: Id, enabled: bool) {
    if !control.is_null() {
        // SAFETY: a message on the main thread to a live control.
        unsafe {
            let _: () = msg_send![control, setEnabled: enabled];
        }
    }
}

fn button(parent: Id, target: Id, title: &str, tag: isize, x: f64, y: f64, width: f64) -> Id {
    // SAFETY: messages on the main thread; the button stays alive as a subview of its parent.
    unsafe {
        let made: Id = msg_send![class!(NSButton), buttonWithTitle: string(title), target: target, action: sel!(buttonPressed:)];
        let _: () = msg_send![made, setTag: tag];
        let _: () = msg_send![made, setFrame: rect(x, y, width, 28.0)];
        add(parent, made);
        made
    }
}

fn text_area(parent: Id, y: f64, height: f64, editable: bool) -> Id {
    // SAFETY: messages on the main thread; the views stay alive through their parents.
    unsafe {
        let scroll: Id = msg_send![class!(NSTextView), scrollableTextView];
        let _: () = msg_send![scroll, setFrame: rect(MARGIN, y, PAGE_WIDTH - 2.0 * MARGIN, height)];
        let view: Id = msg_send![scroll, documentView];
        let _: () = msg_send![view, setEditable: editable];
        let _: () = msg_send![view, setRichText: false];
        // Quotes and dashes typed into a list must stay as typed.
        let _: () = msg_send![view, setAutomaticQuoteSubstitutionEnabled: false];
        let _: () = msg_send![view, setAutomaticDashSubstitutionEnabled: false];
        let _: () = msg_send![view, setAutomaticTextReplacementEnabled: false];
        add(parent, scroll);
        view
    }
}

fn set_area(view: Id, text: &str) {
    if view.is_null() {
        return;
    }
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: a message on the main thread to a live text view.
        unsafe {
            let _: () = msg_send![view, setString: string(text)];
        }
    });
}

fn area_text(view: Id) -> String {
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: a message on the main thread to a live text view.
        let value: Id = unsafe { msg_send![view, string] };
        text_of(value)
    })
}

/// The entries of a list typed one to a line.
fn area_lines(view: Id) -> Vec<String> {
    area_text(view).lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

fn set_label(field: Id, text: &str) {
    if field.is_null() {
        return;
    }
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: a message on the main thread to a live control.
        unsafe {
            let _: () = msg_send![field, setStringValue: string(text)];
        }
    });
}

/// The list of the pages at the left of the window.
fn page_list(window_view: Id, target: Id) -> Id {
    let place = rect(0.0, 0.0, PAGE_LIST_WIDTH, WINDOW_HEIGHT);
    // SAFETY: messages on the main thread; the views stay alive through their parents.
    unsafe {
        let allocated: Id = msg_send![class!(NSVisualEffectView), alloc];
        let ground: Id = msg_send![allocated, initWithFrame: place];
        let _: () = msg_send![ground, setMaterial: MATERIAL_SIDEBAR];
        let allocated: Id = msg_send![class!(NSScrollView), alloc];
        let scroll: Id = msg_send![allocated, initWithFrame: place];
        let _: () = msg_send![scroll, setDrawsBackground: false];
        let list: Id = msg_send![class!(NSTableView), new];
        let allocated: Id = msg_send![class!(NSTableColumn), alloc];
        let column: Id = msg_send![allocated, initWithIdentifier: string("page")];
        let _: () = msg_send![list, addTableColumn: column];
        let _: () = msg_send![list, setHeaderView: std::ptr::null_mut::<AnyObject>()];
        let _: () = msg_send![list, setStyle: TABLE_STYLE_SOURCE_LIST];
        let _: () = msg_send![list, setAllowsEmptySelection: false];
        let _: () = msg_send![list, setAccessibilityLabel: string("Страницы настроек")];
        let _: () = msg_send![list, setDataSource: target];
        let _: () = msg_send![list, setDelegate: target];
        let _: () = msg_send![scroll, setDocumentView: list];
        let _: () = msg_send![list, sizeLastColumnToFit];
        add(ground, scroll);
        add(window_view, ground);
        list
    }
}

fn new_page() -> Id {
    let class = AnyClass::get(c"KeySwitchFlippedView").unwrap_or(class!(NSView));
    // SAFETY: an owned view handed to the tab item, which keeps it.
    unsafe {
        let allocated: Id = msg_send![class, alloc];
        msg_send![allocated, initWithFrame: rect(0.0, 0.0, PAGE_WIDTH, 2000.0)]
    }
}

impl Ui {
    fn setting(&self, path: &str) -> Option<Value> {
        self.services.settings.get(path)
    }

    /// One setting: its control and its description; says where the next one starts.
    fn add_spec(&mut self, page: Id, spec: &SettingSpec, y: f64) -> f64 {
        let index = self.controls.len();
        let stored = self.setting(&spec.path);
        let control: Id;
        let mut y = y;
        // SAFETY: messages on the main thread; each control stays alive as a subview of the page.
        unsafe {
            match spec.kind {
                ControlKind::Bool => {
                    control = msg_send![class!(NSButton), checkboxWithTitle: string(mac_wording(&spec.title)), target: self.target, action: sel!(controlChanged:)];
                    let _: () = msg_send![control, setButtonType: BUTTON_TYPE_SWITCH];
                    let on: isize = stored.as_ref().is_some_and(truthy).into();
                    let _: () = msg_send![control, setState: on];
                    let _: () = msg_send![control, setFrame: rect(MARGIN, y, PAGE_WIDTH - 2.0 * MARGIN, 22.0)];
                    y += 24.0;
                }
                ControlKind::Choice => {
                    y += label(page, mac_wording(&spec.title), y, false) + 2.0;
                    let allocated: Id = msg_send![class!(NSPopUpButton), alloc];
                    control = msg_send![allocated, initWithFrame: rect(MARGIN, y, 320.0, 26.0), pullsDown: false];
                    for (_, title) in &spec.choices {
                        let _: () = msg_send![control, addItemWithTitle: string(title)];
                    }
                    let _: () = msg_send![control, selectItemWithTitle: string(&control_text(spec, stored.as_ref()))];
                    let _: () = msg_send![control, setTarget: self.target];
                    let _: () = msg_send![control, setAction: sel!(controlChanged:)];
                    y += 28.0;
                }
                ControlKind::Int | ControlKind::Float | ControlKind::Text => {
                    y += label(page, mac_wording(&spec.title), y, false) + 2.0;
                    control = msg_send![class!(NSTextField), textFieldWithString: string(&control_text(spec, stored.as_ref()))];
                    let width = if spec.kind == ControlKind::Text { 320.0 } else { 100.0 };
                    let _: () = msg_send![control, setFrame: rect(MARGIN, y, width, 24.0)];
                    let _: () = msg_send![control, setTarget: self.target];
                    let _: () = msg_send![control, setAction: sel!(controlChanged:)];
                    let cell: Id = msg_send![control, cell];
                    let _: () = msg_send![cell, setSendsActionOnEndEditing: true];
                    if spec.path == GENERAL_SOUND_FILE.path() {
                        // The path can be typed, but the open panel finds the file, and «Проверить» plays it now.
                        let pick = MARGIN + width + SOUND_BUTTON_GAP_POINTS;
                        button(page, self.target, "Выбрать…", ACTION_PICK_SOUND, pick, y - 2.0, SOUND_BUTTON_WIDTH_POINTS);
                        let test = pick + SOUND_BUTTON_WIDTH_POINTS + SOUND_BUTTON_GAP_POINTS;
                        button(page, self.target, "Проверить", ACTION_TEST_SOUND, test, y - 2.0, SOUND_BUTTON_WIDTH_POINTS);
                    }
                    y += 26.0;
                }
            }
            let _: () = msg_send![control, setTag: index.bits::<isize>()];
        }
        add(page, control);
        self.controls.push(control);
        self.specs.push(spec.clone());
        if !spec.description.is_empty() {
            // The first sentence under the control; the whole description when the pointer rests on it.
            let (shown, whole) = description_parts(&spec.description);
            y += label_with_tip(page, &shown, whole.as_deref(), y, true);
        }
        y + 10.0
    }

    fn add_specs(&mut self, page: Id, specs: &[SettingSpec], mut y: f64) -> f64 {
        for spec in specs {
            y = self.add_spec(page, spec, y);
        }
        y
    }

    fn save_control(&mut self, index: usize) {
        let (Some(spec), Some(control)) = (self.specs.get(index).cloned(), self.controls.get(index).copied()) else { return };
        let settings = self.services.settings.clone();
        let value = objc2::rc::autoreleasepool(|_| {
            // SAFETY: messages on the main thread to a live control of this window.
            unsafe {
                match spec.kind {
                    ControlKind::Bool => {
                        let state: isize = msg_send![control, state];
                        Some(json!(state == 1))
                    }
                    ControlKind::Choice => {
                        let title: Id = msg_send![control, titleOfSelectedItem];
                        let chosen = choice_value(&spec, &text_of(title));
                        if let Some(problem) = single_key_conflict(&settings, &spec.path, &chosen) {
                            // A key the other setting of a lone tap has is not stored: the list takes back what it had,
                            // and an alert says why once the list has finished with its change.
                            let _: () = msg_send![control, selectItemWithTitle: string(&control_text(&spec, settings.get(&spec.path).as_ref()))];
                            alert_later(problem);
                            None
                        } else {
                            Some(json!(chosen))
                        }
                    }
                    ControlKind::Int | ControlKind::Float => {
                        let shown: Id = msg_send![control, stringValue];
                        if let Some((value, text)) = parse_number(&spec, &text_of(shown)) {
                            let _: () = msg_send![control, setStringValue: string(&text)];
                            Some(value)
                        } else {
                            let _: () = msg_send![control, setStringValue: string(&control_text(&spec, settings.get(&spec.path).as_ref()))];
                            None
                        }
                    }
                    ControlKind::Text => {
                        let shown: Id = msg_send![control, stringValue];
                        let text = text_of(shown);
                        let problem = if is_hotkey_setting(&spec.path) && !text.trim().is_empty() {
                            hotkey_refusal(&settings, &spec.path, &text, key_name_exists)
                        } else {
                            None
                        };
                        if let Some(problem) = problem {
                            // A hotkey that can never fire, or one another command has, is not stored: the field takes
                            // back what it had, and an alert says why once the field has finished with its change.
                            let _: () = msg_send![control, setStringValue: string(&control_text(&spec, settings.get(&spec.path).as_ref()))];
                            alert_later(problem);
                            None
                        } else if text.trim().is_empty() && is_hotkey_setting(&spec.path) {
                            None
                        } else {
                            // Stored without the spaces around it, as the Windows window stores every text: an
                            // emptied sound file goes back to the system's sound, an emptied hotkey is not stored.
                            Some(json!(text.trim()))
                        }
                    }
                }
            }
        });
        if let Some(value) = value
            && let Err(error) = settings.set(&spec.path, value, true) {
                alert_later(format!("Настройка не сохранена: {error}"));
            }
    }

    fn refresh_status(&self) {
        let snapshot = self.services.engine.snapshot();
        let mut text = format!(
            "{}\nРаскладка: {}\nИсправлений: {}\n{}",
            status_line(snapshot.enabled, snapshot.running),
            ks_config::indicator::layout_label(snapshot.current_group),
            snapshot.correction_count,
            // The engine has not started yet, and its last action would say the models are loading long after they have.
            if awaiting_permission() { PERMISSION_WAIT_STATUS } else { snapshot.last_action.as_str() }
        );
        if !snapshot.last_error.is_empty() {
            text.push_str(&format!("\n{}", snapshot.last_error));
        }
        set_label(self.status, &text);
    }

    fn refresh_exclusions(&self) {
        set_area(self.applications, &string_list(self.setting("exclusions.applications").as_ref()).join("\n"));
        set_area(self.words, &string_list(self.setting("exclusions.words").as_ref()).join("\n"));
    }

    fn refresh_history(&self) {
        let rows = self.services.history.read(None);
        let lines: Vec<String> = rows.iter().rev().map(|entry| {
            let row = history_row(entry);
            format!("{}  {} → {}  ({})", row[0], row[1], row[2], row[3])
        }).collect();
        set_area(self.history, &lines.join("\n"));
    }

    fn refresh_rules(&self) {
        let rules = self.services.learning.rules();
        let mut lines = vec![learning_count_text(rules.len())];
        lines.extend(rules.iter().map(|rule| rule_row(rule).join("  ·  ")));
        set_area(self.rules, &lines.join("\n"));
    }

    fn refresh_snippets(&mut self) {
        let snippets = self.services.engine.snippets.list();
        let mut lines = vec![snippet_count_text(snippets.len())];
        lines.extend(snippets.iter().map(|snippet| snippet_row(snippet).join("  →  ")));
        set_area(self.snippets, &lines.join("\n"));
        // An abbreviation removed while the editor held it is gone: what is saved next is a new one.
        self.snippet_editor.list_changed(&snippets);
        self.show_snippet_editor();
    }

    /// Says above the editor what saving does.
    fn show_snippet_editor(&self) {
        set_label(self.snippet_status, &self.snippet_editor.status());
    }

    fn snippet_trigger_text(&self) -> String {
        objc2::rc::autoreleasepool(|_| {
            // SAFETY: message on the main thread to a live text field of this window.
            let value: Id = unsafe { msg_send![self.snippet_trigger, stringValue] };
            text_of(value)
        })
    }

    /// The editor emptied, or holding `snippet`.
    fn fill_snippet_editor(&self, snippet: Option<&Snippet>) {
        set_label(self.snippet_trigger, snippet.map_or("", |snippet| snippet.trigger.as_str()));
        set_area(self.snippet_replacement, snippet.map_or("", |snippet| snippet.replacement.as_str()));
        self.show_snippet_editor();
    }

    /// «Изменить»: the abbreviation named in the field put in the editor, to be changed by «Сохранить».
    fn open_snippet(&mut self) {
        let snippets = self.services.engine.snippets.list();
        let trigger = self.snippet_trigger_text();
        match self.snippet_editor.open(&snippets, &trigger) {
            Ok(snippet) => self.fill_snippet_editor(Some(snippet)),
            Err(message) => alert_later(message),
        }
    }

    /// «Новое»: the editor emptied, and what is saved next is added to the list.
    fn new_snippet(&mut self) {
        self.snippet_editor.start_new();
        self.fill_snippet_editor(None);
    }

    /// Saves what the editor holds: the abbreviation opened with «Изменить», renamed in place too, or a new one. One
    /// written as another of the list is refused, and the window says so.
    fn save_snippet(&mut self) {
        let trigger = self.snippet_trigger_text();
        let replacement = area_text(self.snippet_replacement);
        match self.services.engine.snippets.save(self.snippet_editor.editing(), &trigger, &replacement) {
            Ok(_) => {
                self.snippet_editor.start_new();
                self.fill_snippet_editor(None);
                self.refresh_snippets();
            }
            Err(error) => alert_later(error.to_string()),
        }
    }

    fn remove_snippet(&mut self) {
        let trigger = self.snippet_trigger_text();
        if trigger.trim().is_empty() {
            return;
        }
        let removed = self.services.engine.snippets.remove(&trigger);
        self.refresh_snippets();
        match removed {
            Ok(true) => {}
            Ok(false) => alert_later(format!("Сокращения «{}» нет в списке", trigger.trim())),
            Err(error) => alert_later(error.to_string()),
        }
    }


    /// The installed programs, read once when the window is first shown.
    fn load_catalog(&mut self) {
        if !self.catalog_items.is_empty() {
            return;
        }
        self.catalog_items = MacApplicationCatalog::default().installed().into_iter().map(|application| (catalog_label(&application.name, &application.identifier), application.identifier)).collect();
        objc2::rc::autoreleasepool(|_| {
            for (title, _) in &self.catalog_items {
                // SAFETY: messages on the main thread to the list of this window.
                unsafe {
                    let _: () = msg_send![self.catalog, addItemWithTitle: string(title)];
                }
            }
        });
    }

    /// The program picked from the list is added to the page as it stands, and the page is saved: a changed setting has
    /// both lists shown anew, and what was typed into them and not saved yet was gone.
    fn add_catalog_application(&self) {
        // SAFETY: a message on the main thread to the list of this window.
        let index: isize = unsafe { msg_send![self.catalog, indexOfSelectedItem] };
        let Some((_, identifier)) = usize::try_from(index).ok().and_then(|index| self.catalog_items.get(index)) else { return };
        if let Some(names) = with_application(area_lines(self.applications), identifier) {
            set_area(self.applications, &names.join("\n"));
            self.save_exclusions();
        }
    }

    fn save_exclusions(&self) {
        let settings = &self.services.settings;
        let saved = settings.set("exclusions.applications", json!(area_lines(self.applications)), true).and_then(|()| settings.set("exclusions.words", json!(area_lines(self.words)), true));
        if let Err(error) = saved {
            alert_later(format!("Исключения не сохранены: {error}"));
        }
    }
}

/// A box drawing only a frame, around `control` and under it, so that the control keeps its clicks. Autoreleased.
fn marker_around(control: Id) -> Id {
    // SAFETY: messages on the main thread; the box stays alive as a subview of the control's page.
    unsafe {
        let frame: Rect = msg_send![control, frame];
        let allocated: Id = msg_send![class!(NSBox), alloc];
        let marker: Id = msg_send![allocated, initWithFrame: rect(frame.origin.x - HINT_MARKER_INSET_POINTS, frame.origin.y - HINT_MARKER_INSET_POINTS, frame.size.width + 2.0 * HINT_MARKER_INSET_POINTS, frame.size.height + 2.0 * HINT_MARKER_INSET_POINTS)];
        let _: Id = msg_send![marker, autorelease];
        let _: () = msg_send![marker, setBoxType: BOX_TYPE_CUSTOM];
        let _: () = msg_send![marker, setTitlePosition: BOX_TITLE_NONE];
        let color: Id = msg_send![class!(NSColor), systemOrangeColor];
        let _: () = msg_send![marker, setBorderColor: color];
        let _: () = msg_send![marker, setBorderWidth: HINT_MARKER_BORDER_POINTS];
        let _: () = msg_send![marker, setCornerRadius: HINT_MARKER_CORNER_POINTS];
        let parent: Id = msg_send![control, superview];
        let _: () = msg_send![parent, addSubview: marker, positioned: WINDOW_ORDER_BELOW, relativeTo: control];
        marker
    }
}

fn remove_from_page(view: Id) {
    if !view.is_null() {
        // SAFETY: a message on the main thread to a live view; its parent gives up its reference.
        unsafe {
            let _: () = msg_send![view, removeFromSuperview];
        }
    }
}

/// Moves every view of a page down by `by`, or up when `by` is negative.
fn shift_views(document: Id, by: f64) {
    // SAFETY: messages on the main thread to the page and its live subviews.
    unsafe {
        let views: Id = msg_send![document, subviews];
        let count: usize = msg_send![views, count];
        for index in 0..count {
            let view: Id = msg_send![views, objectAtIndex: index];
            let frame: Rect = msg_send![view, frame];
            let _: () = msg_send![view, setFrameOrigin: Point { x: frame.origin.x, y: frame.origin.y + by }];
        }
    }
}

impl Ui {
    /// The page in front, if the window is on screen.
    fn shown_page(&mut self) -> Option<(usize, &'static str)> {
        objc2::rc::autoreleasepool(|_| {
            // SAFETY: messages on the main thread to the window this module owns.
            unsafe {
                let visible: bool = msg_send![self.window, isVisible];
                if !visible {
                    return None;
                }
                let item: Id = msg_send![self.tabs, selectedTabViewItem];
                let identifier: Id = msg_send![item, identifier];
                let identifier = text_of(identifier);
                self.pages.iter().position(|page| page.identifier == identifier).map(|index| (index, self.pages[index].identifier))
            }
        })
    }

    /// Opens a page and marks it in the list.
    fn open_page(&self, identifier: &str) {
        let Some(index) = PAGES.iter().position(|(page, _)| *page == identifier) else { return };
        // SAFETY: messages on the main thread to the views of the window this module owns.
        unsafe {
            let row: Id = msg_send![class!(NSIndexSet), indexSetWithIndex: index];
            let _: () = msg_send![self.page_list, selectRowIndexes: row, byExtendingSelection: false];
            let _: () = msg_send![self.tabs, selectTabViewItemAtIndex: index.to::<isize>()];
        }
    }

    /// Opens the page chosen in the list.
    fn open_chosen_page(&self) {
        // SAFETY: messages on the main thread to the views of the window this module owns.
        unsafe {
            let row: isize = msg_send![self.page_list, selectedRow];
            if row >= 0 {
                let _: () = msg_send![self.tabs, selectTabViewItemAtIndex: row];
            }
        }
    }

    fn control_of(&self, path: &str) -> Option<Id> {
        self.specs.iter().position(|spec| spec.path == path).and_then(|index| self.controls.get(index).copied())
    }

    /// Takes the page's views down by the card's height and puts the card on top, the control it is about marked.
    fn add_hint_card(&mut self, index: usize, view: &HintView) {
        let Some(target) = hint_target() else { return };
        let Some(document) = self.pages.get(index).map(|page| page.document) else { return };
        let width = PAGE_WIDTH - 2.0 * MARGIN;
        let (card, shift, marker) = objc2::rc::autoreleasepool(|_| {
            let (content, height) = card_view(view, width, page_slot(index.to::<isize>()), target, Some(view.title));
            let shift = height + MARGIN;
            shift_views(document, shift);
            // SAFETY: messages on the main thread to the page; the card stays alive as its subview.
            let card = unsafe {
                let allocated: Id = msg_send![class!(NSBox), alloc];
                let card: Id = msg_send![allocated, initWithFrame: rect(MARGIN, MARGIN, width, height)];
                let _: Id = msg_send![card, autorelease];
                let _: () = msg_send![card, setBoxType: BOX_TYPE_CUSTOM];
                let _: () = msg_send![card, setTitlePosition: BOX_TITLE_NONE];
                let _: () = msg_send![card, setContentViewMargins: Size { width: 0.0, height: 0.0 }];
                let color: Id = msg_send![class!(NSColor), controlAccentColor];
                let _: () = msg_send![card, setBorderColor: color];
                let _: () = msg_send![card, setCornerRadius: HINT_CARD_CORNER_POINTS];
                let _: () = msg_send![card, setContentView: content];
                card
            };
            add(document, card);
            let marker = if let Place::Settings { control: Some(path), .. } = view.place {
                self.control_of(path).map_or(std::ptr::null_mut(), marker_around)
            } else {
                std::ptr::null_mut()
            };
            (card, shift, marker)
        });
        self.pages[index].height += shift;
        self.fit_page(index, document);
        self.cards.push(HintCard { id: view.id, slot: page_slot(index.to::<isize>()), page: index, view: card, marker, shift });
        // SAFETY: a message on the main thread to the page; the card stands at its top.
        unsafe {
            let _: () = msg_send![document, scrollPoint: Point { x: 0.0, y: 0.0 }];
        }
    }

    fn fit_page(&self, index: usize, document: Id) {
        // SAFETY: a message on the main thread to the page.
        unsafe {
            let _: () = msg_send![document, setFrameSize: Size { width: PAGE_WIDTH, height: self.pages[index].height }];
        }
    }

    fn take_down(&mut self, card: &HintCard) {
        remove_from_page(card.view);
        remove_from_page(card.marker);
        let document = self.pages[card.page].document;
        shift_views(document, -card.shift);
        self.pages[card.page].height -= card.shift;
        self.fit_page(card.page, document);
    }

    fn unmark(&mut self) {
        remove_from_page(self.marked);
        self.marked = std::ptr::null_mut();
    }

    /// Brings a setting into view and marks it.
    fn mark_setting(&mut self, path: &str) {
        self.unmark();
        let Some(control) = self.control_of(path) else { return };
        objc2::rc::autoreleasepool(|_| {
            self.marked = marker_around(control);
            // SAFETY: messages on the main thread to a live control of this window.
            unsafe {
                let bounds: Rect = msg_send![control, bounds];
                let _: bool = msg_send![control, scrollRectToVisible: bounds];
            }
        });
    }
}

fn action(tag: isize) {
    match tag {
        ACTION_SAVE_EXCLUSIONS => {
            with_ui(|ui| ui.save_exclusions());
        }
        ACTION_ADD_APPLICATION => {
            with_ui(|ui| ui.add_catalog_application());
        }
        ACTION_REFRESH_HISTORY => {
            with_ui(|ui| ui.refresh_history());
        }
        ACTION_OPEN_RELEASES => {
            let page = with_ui(|ui| ui.release_url.clone()).filter(|url| !url.is_empty()).unwrap_or_else(|| RELEASES_PAGE.to_owned());
            if let Err(error) = std::process::Command::new("open").arg(page).status() {
                alert_later(format!("Страница выпусков не открылась: {error}"));
            }
        }
        ACTION_CHECK_UPDATES => {
            let Some(updates) = with_ui(|ui| ui.services.updates.clone()) else { return };
            if !updates.check(false, false) {
                alert_later("Проверка или установка обновления уже идёт".to_owned());
            }
        }
        ACTION_INSTALL_UPDATE => {
            let Some(updates) = with_ui(|ui| ui.services.updates.clone()) else { return };
            if !updates.install_available() {
                alert_later("Сначала проверьте, есть ли новая версия".to_owned());
            }
        }
        ACTION_ADD_RULE => rule_editor(None),
        ACTION_CLEAR_RULES => {
            if confirm("Удалить все правила", "Удалить все правила переключения? Отменить это нельзя.") {
                with_ui(|ui| {
                    let cleared = ui.services.learning.clear();
                    ui.refresh_rules();
                    if let Err(error) = cleared {
                        alert_later(format!("Правила не удалены: {error}"));
                    }
                });
            }
        }
        ACTION_SAVE_SNIPPET => {
            with_ui(Ui::save_snippet);
        }
        ACTION_OPEN_SNIPPET => {
            with_ui(Ui::open_snippet);
        }
        ACTION_NEW_SNIPPET => {
            with_ui(Ui::new_snippet);
        }
        ACTION_REMOVE_SNIPPET => {
            with_ui(Ui::remove_snippet);
        }
        ACTION_CLEAR_SNIPPETS => {
            if confirm("Удалить все сокращения", "Удалить все текстовые сокращения? Отменить это нельзя.") {
                with_ui(|ui| {
                    let cleared = ui.services.engine.snippets.clear();
                    ui.refresh_snippets();
                    if let Err(error) = cleared {
                        alert_later(error.to_string());
                    }
                });
            }
        }
        ACTION_OPEN_LOGS => {
            let _ = open_path(&data_dir().display().to_string());
        }
        ACTION_RESET_SETTINGS => {
            if confirm("Сбросить настройки", "Вернуть все параметры KeySwitch по умолчанию?") {
                with_ui(|ui| {
                    if let Err(error) = ui.services.settings.reset() {
                        alert_later(format!("Настройки не сброшены: {error}"));
                    }
                });
            }
        }
        ACTION_QUIT => quit(),
        ACTION_PICK_SOUND => {
            // The panel runs modally: the window is not borrowed meanwhile.
            let Some(chosen) = choose_sound_file("Выберите звуковой файл для сигнала исправления") else { return };
            let Some(settings) = with_ui(|ui| ui.services.settings.clone()) else { return };
            if let Err(error) = settings.write(GENERAL_SOUND_FILE, chosen, true) {
                show_error(&format!("Настройка не сохранена: {error}"));
            }
        }
        ACTION_TEST_SOUND => {
            // A path typed and not yet confirmed counts: the button does not take the focus from the field.
            let Some(settings) = with_ui(|ui| {
                if let Some(index) = ui.specs.iter().position(|spec| spec.path == GENERAL_SOUND_FILE.path()) {
                    ui.save_control(index);
                }
                ui.services.settings.clone()
            }) else {
                return;
            };
            let file = settings.get(GENERAL_SOUND_FILE.path()).and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default();
            if !play_correction_sound(&file) {
                let file = file.trim();
                alert_later(sound_file_problem(file, std::path::Path::new(file).is_file(), SOUND_FILE_FORMATS));
            }
        }
        _ => {}
    }
}

/// Builds the window, hidden: its pages read the settings now and are shown when asked for.
pub fn create(services: Arc<Services>) {
    let Some(target_class) = register_classes() else { return };
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: messages on the main thread; the window and the target are kept for the life of the program.
        unsafe {
            let allocated: Id = msg_send![target_class, alloc];
            let target: Id = msg_send![allocated, init];
            let allocated: Id = msg_send![class!(NSWindow), alloc];
            let window: Id = msg_send![allocated, initWithContentRect: rect(200.0, 200.0, WINDOW_WIDTH, WINDOW_HEIGHT), styleMask: STYLE_TITLED_CLOSABLE_MINIATURIZABLE, backing: BUFFERED, defer: true];
            let _: () = msg_send![window, setReleasedWhenClosed: false];
            let _: () = msg_send![window, setDelegate: target];
            let _: () = msg_send![window, setTitle: string(&settings_window_title(VERSION))];
            let allocated: Id = msg_send![class!(NSTabView), alloc];
            let tabs: Id = msg_send![allocated, initWithFrame: rect(PAGE_LIST_WIDTH, 0.0, CONTENT_WIDTH, WINDOW_HEIGHT)];
            let _: () = msg_send![tabs, setTabViewType: TAB_VIEW_WITHOUT_TABS];
            let view: Id = msg_send![window, contentView];
            let page_list = page_list(view, target);
            add(view, tabs);
            let mut ui = Ui {
                services,
                window,
                page_list,
                tabs,
                target,
                specs: Vec::new(),
                controls: Vec::new(),
                status: std::ptr::null_mut(),
                trial: std::ptr::null_mut(),
                catalog: std::ptr::null_mut(),
                catalog_items: Vec::new(),
                applications: std::ptr::null_mut(),
                words: std::ptr::null_mut(),
                history: std::ptr::null_mut(),
                rules: std::ptr::null_mut(),
                snippets: std::ptr::null_mut(),
                snippet_trigger: std::ptr::null_mut(),
                snippet_replacement: std::ptr::null_mut(),
                snippet_status: std::ptr::null_mut(),
                snippet_editor: SnippetEditor::default(),
                prompt: std::ptr::null_mut(),
                prompt_text: std::ptr::null_mut(),
                pages: Vec::new(),
                cards: Vec::new(),
                marked: std::ptr::null_mut(),
                update_status: std::ptr::null_mut(),
                update_version: std::ptr::null_mut(),
                update_progress: std::ptr::null_mut(),
                update_check: std::ptr::null_mut(),
                update_install: std::ptr::null_mut(),
                update_release: std::ptr::null_mut(),
                release_url: String::new(),
            };
            for (identifier, _) in PAGES {
                let page = new_page();
                let height = build_page(&mut ui, identifier, page);
                let _: () = msg_send![page, setFrame: rect(0.0, 0.0, PAGE_WIDTH, height + MARGIN)];
                ui.pages.push(PageView { identifier, document: page, height: height + MARGIN });
                let scroll: Id = msg_send![class!(NSScrollView), new];
                let _: () = msg_send![scroll, setHasVerticalScroller: true];
                let _: () = msg_send![scroll, setDocumentView: page];
                let allocated: Id = msg_send![class!(NSTabViewItem), alloc];
                let item: Id = msg_send![allocated, initWithIdentifier: string(identifier)];
                let _: () = msg_send![item, setView: scroll];
                let _: () = msg_send![tabs, addTabViewItem: item];
            }
            // After the pages: adding them selects them one by one before anything is on screen.
            let _: () = msg_send![tabs, setDelegate: target];
            ui.open_page(PAGES[0].0);
            ui.refresh_status();
            ui.refresh_exclusions();
            ui.refresh_rules();
            apply_theme(&ui.services.settings.get("appearance.theme").unwrap_or(Value::Null));
            UI.with(|slot| *slot.borrow_mut() = Some(ui));
        }
    });
}

/// The shared descriptions call these things by their Windows names.
fn mac_wording(title: &str) -> &str {
    match title {
        "Запускать вместе с Windows" => "Запускать при входе в систему",
        "Не открывать окно при запуске с Windows" => "Не открывать окно при входе в систему",
        "Закрывать окно в трей" => "Закрывать окно в строку меню",
        "Показывать индикатор в области уведомлений" => "Показывать индикатор в строке меню",
        other => other,
    }
}

fn build_page(ui: &mut Ui, identifier: &str, page: Id) -> f64 {
    let mut y = MARGIN;
    let target = ui.target;
    match identifier {
        "overview" => {
            // SAFETY: messages on the main thread; the label stays alive as a subview of the page.
            unsafe {
                ui.status = msg_send![class!(NSTextField), wrappingLabelWithString: string("")];
                let _: () = msg_send![ui.status, setFrame: rect(MARGIN, y, PAGE_WIDTH - 2.0 * MARGIN, 90.0)];
            }
            add(page, ui.status);
            y += 100.0;
            y += label(page, "Проверка в реальном поле: напечатайте ghbdtn, если сейчас раскладка EN, или руддщ, если RU, — после пробела появится «привет» или hello. Раскладку перед проверкой не переключайте: первое слово после ручной смены программа обычно оставляет как набрано.", y, false) + 6.0;
            // SAFETY: as above.
            unsafe {
                ui.trial = msg_send![class!(NSTextField), textFieldWithString: string("")];
                let _: () = msg_send![ui.trial, setFrame: rect(MARGIN, y, PAGE_WIDTH - 2.0 * MARGIN, 26.0)];
                add(page, ui.trial);
            }
            y += 36.0;
        }
        "autocorrection" => {
            y = ui.add_specs(page, &mac_autocorrection_settings(), y);
            y = ui.add_specs(page, &trigger_settings(), y);
            y = ui.add_specs(page, &application_settings(), y);
        }
        "layouts" => y = ui.add_specs(page, &manual_switch_settings(), y),
        "hotkeys" => y = ui.add_specs(page, &hotkey_settings(), y),
        "exclusions" => {
            y += label(page, "В исключённых программах KeySwitch наблюдает раскладку, но не заменяет введённые слова. По одной записи в строке.", y, false) + 6.0;
            y += label(page, "Программы", y, false) + 2.0;
            // SAFETY: messages on the main thread; the list stays alive as a subview of the page.
            unsafe {
                let allocated: Id = msg_send![class!(NSPopUpButton), alloc];
                ui.catalog = msg_send![allocated, initWithFrame: rect(MARGIN, y, 400.0, 26.0), pullsDown: false];
            }
            add(page, ui.catalog);
            button(page, target, "Добавить", ACTION_ADD_APPLICATION, MARGIN + 410.0, y, 110.0);
            y += 32.0;
            ui.applications = text_area(page, y, 140.0, true);
            y += 150.0;
            y += label(page, "Слова", y, false) + 2.0;
            ui.words = text_area(page, y, 120.0, true);
            y += 130.0;
            button(page, target, "Сохранить", ACTION_SAVE_EXCLUSIONS, MARGIN, y, 140.0);
            y += 36.0;
        }
        "appearance" => y = ui.add_specs(page, &system_settings(), y),
        "history" => {
            button(page, target, "Обновить", ACTION_REFRESH_HISTORY, MARGIN, y, 140.0);
            y += 36.0;
            ui.history = text_area(page, y, 440.0, false);
            y += 450.0;
        }
        "updates" => {
            y += label(page, &format!("Установлена версия {VERSION}"), y, false) + 6.0;
            ui.update_status = changing_label(page, y, 36.0, false);
            y += 40.0;
            ui.update_version = changing_label(page, y, 18.0, false);
            y += 20.0;
            ui.update_progress = changing_label(page, y, 18.0, true);
            y += 26.0;
            y = ui.add_specs(page, &mac_update_settings(), y);
            ui.update_check = button(page, target, "Проверить сейчас", ACTION_CHECK_UPDATES, MARGIN, y, 170.0);
            ui.update_install = button(page, target, "Установить сейчас", ACTION_INSTALL_UPDATE, MARGIN + 180.0, y, 170.0);
            ui.update_release = button(page, target, "Открыть страницу выпуска", ACTION_OPEN_RELEASES, MARGIN + 360.0, y, 230.0);
            y += 40.0;
            y += label(page, UPDATES_NOTE, y, true) + 10.0;
        }
        "maintenance" => {
            y += label(page, "Правила переключения", y, false) + 4.0;
            ui.rules = text_area(page, y, 150.0, false);
            y += 160.0;
            button(page, target, "Добавить…", ACTION_ADD_RULE, MARGIN, y, 140.0);
            button(page, target, "Удалить все", ACTION_CLEAR_RULES, MARGIN + 150.0, y, 140.0);
            y += 40.0;
            y = ui.add_specs(page, &rule_settings(), y);
            y = ui.add_specs(page, &snippet_settings(true, true, true), y);
            y += label(page, "Сокращения (расширитель текста)", y, false) + 4.0;
            ui.snippets = text_area(page, y, 100.0, false);
            y += 110.0;
            // Which abbreviation «Сохранить» changes, or that it adds a new one.
            ui.snippet_status = changing_label(page, y, 18.0, true);
            y += 22.0;
            // SAFETY: messages on the main thread; the text field stays alive as a subview of the page.
            let trigger_field: Id = unsafe {
                let field: Id = msg_send![class!(NSTextField), textFieldWithString: string("")];
                let _: () = msg_send![field, setPlaceholderString: string("Сокращение, например ;sig")];
                let _: () = msg_send![field, setFrame: rect(MARGIN, y, 220.0, 24.0)];
                add(page, field);
                field
            };
            ui.snippet_trigger = trigger_field;
            button(page, target, "Изменить", ACTION_OPEN_SNIPPET, MARGIN + 230.0, y - 2.0, 110.0);
            button(page, target, "Новое", ACTION_NEW_SNIPPET, MARGIN + 350.0, y - 2.0, 100.0);
            y += 34.0;
            ui.snippet_replacement = text_area(page, y, 80.0, true);
            y += 86.0;
            button(page, target, "Сохранить", ACTION_SAVE_SNIPPET, MARGIN, y, 110.0);
            button(page, target, "Удалить", ACTION_REMOVE_SNIPPET, MARGIN + 120.0, y, 100.0);
            button(page, target, "Удалить все", ACTION_CLEAR_SNIPPETS, MARGIN + 230.0, y, 120.0);
            y += 36.0;
            y += label(page, &snippet_template_hint(true), y, true) + 12.0;
            y = ui.add_specs(page, &diagnostic_settings(), y);
            button(page, target, "Открыть папку журнала", ACTION_OPEN_LOGS, MARGIN, y, 200.0);
            button(page, target, "Сбросить настройки", ACTION_RESET_SETTINGS, MARGIN + 210.0, y, 180.0);
            y += 36.0;
        }
        _ => {
            y += label(page, &format!("KeySwitch {VERSION}"), y, false) + 6.0;
            y += label(page, "Локальная автоматическая замена раскладки EN/RU. Набранный текст никуда не отправляется.", y, false) + 6.0;
            y += label(page, &format!("Данные: {}", data_dir().display()), y, true) + 10.0;
            button(page, target, "Выйти из KeySwitch", ACTION_QUIT, MARGIN, y, 200.0);
            y += 36.0;
        }
    }
    y
}

/// Shows the window, on a page when one is named.
pub fn show(page: Option<&'static str>) {
    let opened = with_ui(|ui| {
        // SAFETY: a message on the main thread to the window this module owns.
        let was_visible: bool = unsafe { msg_send![ui.window, isVisible] };
        objc2::rc::autoreleasepool(|_| {
            // SAFETY: messages on the main thread to the window this module owns.
            unsafe {
                if let Some(page) = page {
                    ui.open_page(page);
                }
                let application: Id = msg_send![class!(NSApplication), sharedApplication];
                let _: () = msg_send![application, activateIgnoringOtherApps: true];
                let _: () = msg_send![ui.window, center];
                let _: () = msg_send![ui.window, makeKeyAndOrderFront: std::ptr::null_mut::<AnyObject>()];
                // By itself AppKit gives the keyboard to what stands first, the list of the pages.
                if !was_visible && ui.shown_page().is_some_and(|(index, _)| index == 0) {
                    let _: bool = msg_send![ui.window, makeFirstResponder: ui.trial];
                }
            }
        });
        ui.refresh_status();
        ui.refresh_history();
        ui.refresh_rules();
        ui.refresh_snippets();
        ui.load_catalog();
        !was_visible
    });
    if opened == Some(true) {
        desktop_app::hints_settings_opened();
    }
    run_on_main(Box::new(show_page_card));
}

/// The window on `page`, with the setting a hint is about brought into view and marked.
pub fn show_setting(page: &'static str, setting: Option<&'static str>) {
    show(Some(page));
    if let Some(setting) = setting {
        with_ui(|ui| ui.mark_setting(setting));
    }
}

/// The card of the page in front, when the hints have one for it: it counts as shown once asked for, so only a page the
/// user is looking at asks.
fn show_page_card() {
    let Some((index, identifier)) = with_ui(Ui::shown_page).flatten() else { return };
    let Some(card) = settings_page(identifier).and_then(desktop_app::hint_card) else { return };
    with_ui(|ui| ui.add_hint_card(index, &card));
}

/// Takes down the card of hint `id`, if a page shows it.
pub fn remove_hint_card(id: &str) {
    with_ui(|ui| {
        if let Some(position) = ui.cards.iter().position(|card| card.id == id) {
            let card = ui.cards.remove(position);
            ui.take_down(&card);
        }
    });
}

/// Takes down every card: the window closed, or the hints were turned off.
pub fn remove_hint_cards() {
    with_ui(|ui| {
        for card in std::mem::take(&mut ui.cards) {
            ui.take_down(&card);
        }
        ui.unmark();
    });
}

/// The hint on the card of a button's `slot`.
#[must_use]
pub fn hint_card_id(slot: isize) -> Option<&'static str> {
    with_ui(|ui| ui.cards.iter().find(|card| card.slot == slot).map(|card| card.id)).flatten()
}

/// The program's windows in the chosen appearance; "system" leaves it to macOS.
fn apply_theme(theme: &Value) {
    let name = match theme.as_str() {
        Some("light") => Some("NSAppearanceNameAqua"),
        Some("dark") => Some("NSAppearanceNameDarkAqua"),
        _ => None,
    };
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: messages on the main thread; a nil appearance means the system's.
        unsafe {
            let appearance: Id = match name {
                Some(name) => msg_send![class!(NSAppearance), appearanceNamed: string(name)],
                None => std::ptr::null_mut(),
            };
            let application: Id = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![application, setAppearance: appearance];
        }
    });
}

/// A setting changed elsewhere (the menu bar item, a reset) shows in its control.
pub fn apply_setting(path: &str, value: &Value) {
    with_ui(|ui| {
        for (spec, control) in ui.specs.iter().zip(ui.controls.iter().copied()) {
            if path != "*" && spec.path != path {
                continue;
            }
            let stored = if path == "*" { ui.services.settings.get(&spec.path) } else { Some(value.clone()) };
            // SAFETY: messages on the main thread to a live control of this window.
            unsafe {
                match spec.kind {
                    ControlKind::Bool => {
                        let on: isize = stored.as_ref().is_some_and(truthy).into();
                        let _: () = msg_send![control, setState: on];
                    }
                    ControlKind::Choice => {
                        let _: () = msg_send![control, selectItemWithTitle: string(&control_text(spec, stored.as_ref()))];
                    }
                    ControlKind::Int | ControlKind::Float | ControlKind::Text => {
                        let _: () = msg_send![control, setStringValue: string(&control_text(spec, stored.as_ref()))];
                    }
                }
            }
        }
        if path == "*" || path.starts_with("exclusions.") {
            ui.refresh_exclusions();
        }
        if path == "*" || path == "appearance.theme" {
            apply_theme(&ui.services.settings.get("appearance.theme").unwrap_or(Value::Null));
        }
    });
}

pub fn refresh_history() {
    with_ui(|ui| ui.refresh_history());
}

pub fn refresh_snippets() {
    with_ui(Ui::refresh_snippets);
}

/// The Updates page shows what the update manager says now.
pub fn apply_update_snapshot(snapshot: &UpdateSnapshot) {
    let view = update_view(snapshot);
    with_ui(|ui| {
        set_label(ui.update_status, &view.status);
        set_label(ui.update_version, &view.version);
        set_label(ui.update_progress, &view.progress);
        set_enabled(ui.update_check, view.check_enabled);
        set_enabled(ui.update_install, view.install_enabled);
        set_enabled(ui.update_release, true);
        ui.release_url.clone_from(&snapshot.release_url);
    });
}

/// Whether the settings window is on screen: the program an update starts shows it again.
#[must_use]
pub fn window_shown() -> bool {
    with_ui(|ui| {
        // SAFETY: a message on the main thread to the window this module owns.
        let visible: bool = unsafe { msg_send![ui.window, isVisible] };
        visible
    })
    .unwrap_or(false)
}

pub fn refresh_status() {
    with_ui(|ui| ui.refresh_status());
}

fn show_error(message: &str) {
    alert("KeySwitch", message);
}

/// An alert with OK and Отмена; whether OK was pressed (`NSAlertFirstButtonReturn`).
fn confirm(title: &str, message: &str) -> bool {
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: an alert run modally on the main thread.
        unsafe {
            let alert: Id = msg_send![class!(NSAlert), new];
            let _: () = msg_send![alert, setMessageText: string(title)];
            let _: () = msg_send![alert, setInformativeText: string(message)];
            let _: Id = msg_send![alert, addButtonWithTitle: string("OK")];
            let _: Id = msg_send![alert, addButtonWithTitle: string("Отмена")];
            let answer: isize = msg_send![alert, runModal];
            let _: () = msg_send![alert, release];
            answer == ALERT_FIRST_BUTTON_RETURN
        }
    })
}

fn alert(title: &str, message: &str) {
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: an alert run modally on the main thread.
        unsafe {
            let alert: Id = msg_send![class!(NSAlert), new];
            let _: () = msg_send![alert, setMessageText: string(title)];
            let _: () = msg_send![alert, setInformativeText: string(message)];
            let _: isize = msg_send![alert, runModal];
            let _: () = msg_send![alert, release];
        }
    });
}

/// The learning prompt: a panel that takes no focus, because Enter and Esc reach the engine, not the panel.
pub fn learning_prompt(prompt: Option<&LearningPrompt>) {
    with_ui(|ui| {
        objc2::rc::autoreleasepool(|_| {
            // SAFETY: messages on the main thread to the panel this module owns.
            unsafe {
                if ui.prompt.is_null() {
                    let allocated: Id = msg_send![class!(NSPanel), alloc];
                    ui.prompt = msg_send![allocated, initWithContentRect: rect(0.0, 0.0, 420.0, 90.0), styleMask: (1u64 | STYLE_PANEL_NONACTIVATING), backing: BUFFERED, defer: true];
                    let _: () = msg_send![ui.prompt, setReleasedWhenClosed: false];
                    let _: () = msg_send![ui.prompt, setLevel: WINDOW_LEVEL_FLOATING];
                    let _: () = msg_send![ui.prompt, setTitle: string("KeySwitch")];
                    ui.prompt_text = msg_send![class!(NSTextField), wrappingLabelWithString: string("")];
                    let _: () = msg_send![ui.prompt_text, setFrame: rect(12.0, 10.0, 396.0, 70.0)];
                    let content: Id = msg_send![ui.prompt, contentView];
                    let _: () = msg_send![content, addSubview: ui.prompt_text];
                }
                match prompt {
                    Some(prompt) => {
                        let text = format!("Добавить правило переключения?\n{}\nEnter — да, Esc — нет", prompt_word_line(prompt));
                        let _: () = msg_send![ui.prompt_text, setStringValue: string(&text)];
                        let _: () = msg_send![ui.prompt, center];
                        let _: () = msg_send![ui.prompt, orderFrontRegardless];
                    }
                    None => {
                        let _: () = msg_send![ui.prompt, orderOut: std::ptr::null_mut::<AnyObject>()];
                    }
                }
            }
        });
    });
}

/// The rule editor: an alert with the pattern, the condition and the action.
pub fn rule_editor(prompt: Option<&LearningPrompt>) {
    let Some(engine) = with_ui(|ui| ui.services.engine.clone()) else { return };
    let mut draft = prompt.map_or_else(RuleDraft::default, draft_from_prompt);
    engine.set_rule_editor_open(true);
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: an alert run modally on the main thread with its accessory view; each is released or autoreleased here.
        unsafe {
            let alert: Id = msg_send![class!(NSAlert), new];
            let _: () = msg_send![alert, setMessageText: string("Правило переключения")];
            let hint = layout_hint(&draft);
            let _: () = msg_send![alert, setInformativeText: string(if hint.is_empty() { "Сочетание букв, как оно набирается" } else { &hint })];
            let box_view: Id = msg_send![class!(NSView), new];
            let _: () = msg_send![box_view, setFrame: rect(0.0, 0.0, 340.0, 96.0)];
            let field: Id = msg_send![class!(NSTextField), textFieldWithString: string(&draft.pattern)];
            let _: () = msg_send![field, setFrame: rect(0.0, 68.0, 340.0, 24.0)];
            let allocated: Id = msg_send![class!(NSPopUpButton), alloc];
            let condition: Id = msg_send![allocated, initWithFrame: rect(0.0, 34.0, 340.0, 26.0), pullsDown: false];
            let matches = [RuleMatch::Exact, RuleMatch::Prefix, RuleMatch::Contains];
            for item in matches {
                let _: () = msg_send![condition, addItemWithTitle: string(ks_engine::rule_editor::match_label(item))];
            }
            let selected = matches.iter().position(|item| *item == draft.r#match).unwrap_or(0).bits::<isize>();
            let _: () = msg_send![condition, selectItemAtIndex: selected];
            let allocated: Id = msg_send![class!(NSPopUpButton), alloc];
            let choice: Id = msg_send![allocated, initWithFrame: rect(0.0, 0.0, 340.0, 26.0), pullsDown: false];
            let actions = [RuleAction::Convert, RuleAction::Keep];
            for item in actions {
                let _: () = msg_send![choice, addItemWithTitle: string(ks_engine::rule_editor::action_label(item))];
            }
            let selected = actions.iter().position(|item| *item == draft.action).unwrap_or(0).bits::<isize>();
            let _: () = msg_send![choice, selectItemAtIndex: selected];
            for view in [field, condition, choice] {
                let _: () = msg_send![box_view, addSubview: view];
            }
            let _: () = msg_send![alert, setAccessoryView: box_view];
            let _: Id = msg_send![alert, addButtonWithTitle: string("OK")];
            let _: Id = msg_send![alert, addButtonWithTitle: string("Отмена")];
            let application: Id = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![application, activateIgnoringOtherApps: true];
            let answer: isize = msg_send![alert, runModal];
            // NSAlertFirstButtonReturn.
            if answer == ALERT_FIRST_BUTTON_RETURN {
                let pattern: Id = msg_send![field, stringValue];
                draft.pattern = text_of(pattern);
                let index: isize = msg_send![condition, indexOfSelectedItem];
                draft.r#match = matches[index.max(0).bits::<usize>()];
                let index: isize = msg_send![choice, indexOfSelectedItem];
                draft.action = actions[index.max(0).bits::<usize>()];
                match build_rule(&draft) {
                    Ok(rule) => {
                        if let Err(error) = engine.add_learning_rule(rule, draft.editing.as_ref(), &draft.application) {
                            alert_later(format!("Правило не сохранено: {error}"));
                        }
                    }
                    Err(error) => alert_later(error.to_string()),
                }
            }
            let _: () = msg_send![alert, release];
        }
    });
    engine.set_rule_editor_open(false);
    with_ui(|ui| ui.refresh_rules());
}

/// An alert of its own, once the work under way on the main thread is done.
pub fn alert_later(message: String) {
    run_dialog_on_main(Box::new(move || show_error(&message)));
}
