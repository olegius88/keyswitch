//! Read a bounded caret range through Windows UI Automation.
//!
//! Called on the engine worker, never on the keyboard hook's thread. `IUIAutomation2` timeouts bound provider calls.
//! Password and selected fields are identified before any `GetText` call. See Microsoft UI Automation `TextPattern` Overview /
//! `IUIAutomation2`.
//!
//! The COM calls go through the vtables directly, with only `windows-sys` beneath them. Each slot number below is the
//! position of the method in its interface, the base interface's methods counted; they and the signatures were compared
//! with the `_Vtbl` structures of the `windows` crate 0.62, which are generated from the Windows SDK's metadata.
//!
//! The failures carry what the Python's exceptions carried into the log, and nothing else (`ReaderFailure`): a failed call
//! is `COMError` with its HRESULT, a null interface where comtypes would raise on the first use of it is `ValueError`, and
//! a null string where the Python would call a method on None is `AttributeError`. A field without a text pattern is no
//! failure: Chromium and Qt windows expose a focused element long before they expose its text.
//!
//! Each property asked of an element as it is now (`Current…`) is a call into the program that owns the field. The reader
//! asks for the focused element together with the properties and the text pattern it needs (a cache request), so one call
//! brings them all; where the cache does not answer, the reader asks as it did before, and so gets what it got before.

#![cfg_attr(windows, expect(unsafe_code, reason = "calls into Win32"))]
use ks_cast::To as _;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::{transmute_copy, zeroed};
use std::ptr::{NonNull, null, null_mut};
use std::thread::{self, ThreadId};
use std::time::Instant;

use ks_backend::constants::FIELD_CONTEXT_MAX_CHARACTERS;
use ks_backend::selected_text::SOURCE_UIA;
use ks_backend::{
    BackendError, FieldContext, FieldRole, ManagedFieldReader, ReaderFailure, RefusalReason, ReportedSelection, SelectedText,
    SelectionError, SelectionRefused,
};
use ks_text::pystr;
use windows_sys::Win32::Foundation::{SysFreeString, SysStringLen};
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED, SAFEARRAY};
use windows_sys::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetDim, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData,
};
use windows_sys::Win32::System::Variant::{VARENUM, VARIANT, VT_BOOL, VT_UNKNOWN, VariantClear};
use windows_sys::Win32::UI::Accessibility::CUIAutomation8;
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows_sys::core::{BSTR, GUID, HRESULT};

use crate::constants::{
    CLSCTX_SERVER, ENDPOINT_END, ENDPOINT_START, FIELD_AFTER_CARET_MAX_CHARACTERS, FIELD_BEFORE_CARET_UNITS, FIELD_BREAKS_BEFORE_CARET, MILLISECONDS_PER_SECOND,
    SELECTION_COMMAND_MAX_CHARACTERS, UIA_AUTOMATION_ID_PROPERTY_ID, UIA_CONNECTION_TIMEOUT_MS, UIA_EDIT_CONTROL_TYPE_ID, UIA_EMBEDDED_OBJECT_CHARACTER,
    UIA_E_ELEMENT_NOT_AVAILABLE, UIA_FOCUS_TRUSTED_FRAMEWORKS, UIA_FRAMEWORK_ID_PROPERTY_ID, UIA_HAS_KEYBOARD_FOCUS_PROPERTY_ID,
    UIA_IS_PASSWORD_PROPERTY_ID, UIA_IS_READ_ONLY_ATTRIBUTE_ID, UIA_JOINED_BLOCKS_FRAMEWORK, UIA_NATIVE_WINDOW_HANDLE_PROPERTY_ID,
    UIA_PROCESS_ID_PROPERTY_ID, UIA_TEXT_PATTERN_ID, UIA_TRANSACTION_TIMEOUT_MS, UNIT_CHARACTER, UNIT_PARAGRAPH,
};
use crate::windows_backend::SelectionReader;

const IID_IUIAUTOMATION2: GUID = GUID::from_u128(0x34723aff_0c9d_49d0_9896_7ab52df8cd8a);
const IID_IUIAUTOMATION_TEXT_PATTERN: GUID = GUID::from_u128(0x32eba289_3583_42c9_9c59_3b6d9a1e9b6a);
const CONTEXT_LIMIT: i32 = ks_cast::const_i32(FIELD_CONTEXT_MAX_CHARACTERS);

// Vtable slots: IUnknown
const QUERY_INTERFACE: usize = 0;
const ADD_REF: usize = 1;
const RELEASE: usize = 2;
// IUIAutomation : IUnknown
const AUTOMATION_GET_FOCUSED_ELEMENT: usize = 8;
const AUTOMATION_GET_FOCUSED_ELEMENT_BUILD_CACHE: usize = 12;
const AUTOMATION_RAW_VIEW_CONDITION: usize = 17;
const AUTOMATION_CREATE_CACHE_REQUEST: usize = 20;
const AUTOMATION_RESERVED_MIXED_ATTRIBUTE_VALUE: usize = 55;
// IUIAutomationCacheRequest : IUnknown
const CACHE_REQUEST_ADD_PROPERTY: usize = 3;
const CACHE_REQUEST_ADD_PATTERN: usize = 4;
const CACHE_REQUEST_PUT_TREE_FILTER: usize = 9;
// IUIAutomation2 : IUIAutomation, which has 58 slots
const AUTOMATION2_PUT_CONNECTION_TIMEOUT: usize = 61;
const AUTOMATION2_PUT_TRANSACTION_TIMEOUT: usize = 63;
// IUIAutomationElement : IUnknown
const ELEMENT_GET_RUNTIME_ID: usize = 4;
const ELEMENT_BUILD_UPDATED_CACHE: usize = 9;
const ELEMENT_GET_CURRENT_PATTERN: usize = 16;
const ELEMENT_GET_CACHED_PATTERN: usize = 17;
const ELEMENT_CURRENT_PROCESS_ID: usize = 20;
const ELEMENT_CURRENT_CONTROL_TYPE: usize = 21;
const ELEMENT_CURRENT_AUTOMATION_ID: usize = 29;
const ELEMENT_CURRENT_IS_PASSWORD: usize = 35;
const ELEMENT_CURRENT_FRAMEWORK_ID: usize = 40;
const ELEMENT_CACHED_PROCESS_ID: usize = 52;
const ELEMENT_CACHED_HAS_KEYBOARD_FOCUS: usize = 58;
const ELEMENT_CACHED_AUTOMATION_ID: usize = 61;
const ELEMENT_CACHED_IS_PASSWORD: usize = 67;
const ELEMENT_CACHED_NATIVE_WINDOW_HANDLE: usize = 68;
const ELEMENT_CACHED_FRAMEWORK_ID: usize = 72;
// IUIAutomationTextPattern : IUnknown
const PATTERN_GET_SELECTION: usize = 5;
const PATTERN_DOCUMENT_RANGE: usize = 7;
// IUIAutomationTextRangeArray : IUnknown
const RANGES_LENGTH: usize = 3;
const RANGES_GET_ELEMENT: usize = 4;
// IUIAutomationTextRange : IUnknown
const RANGE_CLONE: usize = 3;
const RANGE_COMPARE_ENDPOINTS: usize = 5;
const RANGE_EXPAND_TO_ENCLOSING_UNIT: usize = 6;
const RANGE_GET_ATTRIBUTE_VALUE: usize = 9;
const RANGE_GET_BOUNDING_RECTANGLES: usize = 10;
const RANGE_GET_TEXT: usize = 12;
const RANGE_MOVE_ENDPOINT_BY_UNIT: usize = 14;
const RANGE_MOVE_ENDPOINT_BY_RANGE: usize = 15;

type Getter = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
type NumberGetter = unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT;
type IndexedGetter = unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT;

fn com_error(code: HRESULT) -> ReaderFailure {
    ReaderFailure { failure_type: "provider_error", failure_name: "COMError", failure_code: Some(i64::from(code)), permanent: false }
}

/// comtypes raises `ValueError` at the first use of an interface a call answered `S_OK` and null with.
fn value_error() -> ReaderFailure {
    ReaderFailure { failure_type: "provider_error", failure_name: "ValueError", failure_code: None, permanent: false }
}

/// `AttributeError`: the Python calls a string method on the None a null BSTR becomes.
fn attribute_error() -> ReaderFailure {
    ReaderFailure { failure_type: "provider_error", failure_name: "AttributeError", failure_code: None, permanent: false }
}

/// comtypes' `CoInitializeEx` and `CoCreateInstance` raise `OSError`, which carries no `hresult` for the log.
fn os_error() -> ReaderFailure {
    ReaderFailure { failure_type: "os_error", failure_name: "OSError", failure_code: None, permanent: false }
}

fn check(code: HRESULT) -> Result<(), ReaderFailure> {
    if code < 0 { Err(com_error(code)) } else { Ok(()) }
}

/// The method in slot `index` of the vtable of `object`, as a function of type `F`.
///
/// # Safety
/// `object` is a live COM interface whose vtable has that slot, and `F` is a pointer to a function of that method's
/// signature.
unsafe fn method<F: Copy>(object: *mut c_void, index: usize) -> F {
    const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
    // SAFETY: a COM interface pointer points at a pointer to its vtable, an array of function pointers; the caller vouches
    // for the slot and the signature.
    unsafe {
        let vtable = *object.cast::<*const *const c_void>();
        transmute_copy(&*vtable.add(index))
    }
}

/// A COM interface this reader owns one reference to.
struct ComPtr(NonNull<c_void>);

impl ComPtr {
    fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    /// One more reference to the same object, owned by the copy.
    fn add_ref(&self) -> ComPtr {
        type AddRef = unsafe extern "system" fn(*mut c_void) -> u32;
        // SAFETY: every COM interface starts with IUnknown, whose slot has this signature; the copy owns what it adds.
        unsafe { method::<AddRef>(self.raw(), ADD_REF)(self.raw()) };
        ComPtr(self.0)
    }

    /// `object.Name`, or a method of no arguments that gives an interface.
    fn get(&self, slot: usize) -> Result<Option<ComPtr>, ReaderFailure> {
        let mut out = null_mut();
        // SAFETY: every caller names a slot of this interface with the signature of `Getter`, and `out` is a valid place.
        check(unsafe { method::<Getter>(self.raw(), slot)(self.raw(), &raw mut out) })?;
        Ok(NonNull::new(out).map(ComPtr))
    }

    /// As `get`, for an interface the next line uses at once.
    fn get_used(&self, slot: usize) -> Result<ComPtr, ReaderFailure> {
        self.get(slot)?.ok_or_else(value_error)
    }

    fn get_indexed(&self, slot: usize, index: i32) -> Result<Option<ComPtr>, ReaderFailure> {
        let mut out = null_mut();
        // SAFETY: every caller names a slot of this interface with the signature of `IndexedGetter`, and `out` is valid.
        check(unsafe { method::<IndexedGetter>(self.raw(), slot)(self.raw(), index, &raw mut out) })?;
        Ok(NonNull::new(out).map(ComPtr))
    }

    fn get_number(&self, slot: usize) -> Result<i32, ReaderFailure> {
        let mut value = 0;
        // SAFETY: every caller names a slot of this interface with the signature of `NumberGetter`, and `value` is valid.
        check(unsafe { method::<NumberGetter>(self.raw(), slot)(self.raw(), &raw mut value) })?;
        Ok(value)
    }

    /// `supported.QueryInterface(interface)`.
    fn query_interface(&self, interface: &GUID) -> Result<ComPtr, ReaderFailure> {
        type QueryInterface = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
        let mut out = null_mut();
        // SAFETY: every COM interface starts with IUnknown, whose first slot has this signature; `out` is valid.
        check(unsafe { method::<QueryInterface>(self.raw(), QUERY_INTERFACE)(self.raw(), interface, &raw mut out) })?;
        NonNull::new(out).map(ComPtr).ok_or_else(value_error)
    }
}

impl Drop for ComPtr {
    fn drop(&mut self) {
        type Release = unsafe extern "system" fn(*mut c_void) -> u32;
        // SAFETY: this owns one reference, given back once; every COM interface starts with IUnknown.
        unsafe { method::<Release>(self.raw(), RELEASE)(self.raw()) };
    }
}

/// Takes the string a call handed over, frees it, and gives its text; None for a null BSTR.
fn take_bstr(value: BSTR) -> Option<String> {
    if value.is_null() {
        return None;
    }
    // SAFETY: `value` is a live BSTR this code owns, SysStringLen gives its length in units, and it is freed once, after
    // the copy.
    unsafe {
        let units = std::slice::from_raw_parts(value, SysStringLen(value).to::<usize>());
        let text = String::from_utf16_lossy(units);
        SysFreeString(value);
        Some(text)
    }
}

fn get_string(object: &ComPtr, slot: usize) -> Result<Option<String>, ReaderFailure> {
    type StringGetter = unsafe extern "system" fn(*mut c_void, *mut BSTR) -> HRESULT;
    let mut value: BSTR = null();
    // SAFETY: every caller names a slot of this interface with this signature, and `value` is a valid place.
    check(unsafe { method::<StringGetter>(object.raw(), slot)(object.raw(), &raw mut value) })?;
    Ok(take_bstr(value))
}

fn focused_element(automation: &ComPtr) -> Result<ComPtr, ReaderFailure> {
    automation.get_used(AUTOMATION_GET_FOCUSED_ELEMENT)
}

/// A cache request for `properties` and `patterns` of the element itself, in the raw view of the tree: every focused
/// element gets its cache, as every one of them answers `Current…` (the default filter caches only control elements).
fn cache_request(automation: &ComPtr, properties: &[i32], patterns: &[i32]) -> Result<ComPtr, ReaderFailure> {
    type Add = unsafe extern "system" fn(*mut c_void, i32) -> HRESULT;
    type PutFilter = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT;
    let request = automation.get_used(AUTOMATION_CREATE_CACHE_REQUEST)?;
    for (slot, ids) in [(CACHE_REQUEST_ADD_PROPERTY, properties), (CACHE_REQUEST_ADD_PATTERN, patterns)] {
        for &id in ids {
            // SAFETY: both slots of IUIAutomationCacheRequest take one id by value.
            check(unsafe { method::<Add>(request.raw(), slot)(request.raw(), id) })?;
        }
    }
    let raw_view = automation.get_used(AUTOMATION_RAW_VIEW_CONDITION)?;
    // SAFETY: the slot takes a live IUIAutomationCondition, which the request keeps a reference of its own to.
    check(unsafe { method::<PutFilter>(request.raw(), CACHE_REQUEST_PUT_TREE_FILTER)(request.raw(), raw_view.raw()) })?;
    Ok(request)
}

/// The focused element, and whether it came with the cache of a request: then its properties and its text pattern are
/// read from that cache, and otherwise asked of it as it is.
struct Focused {
    element: ComPtr,
    cached: bool,
    /// Whether it is a password field, as a check of the element held from the request before answered just now
    /// (`still_focused`); None where it was looked up, and the cache or the element tells.
    password: Option<bool>,
    /// Whether it says truly whether it still has the keyboard focus: its framework is one of
    /// `UIA_FOCUS_TRUSTED_FRAMEWORKS` and it is a window of its own, the one that has the focus (`window`).
    trusted: bool,
    /// The window it is, from the lookup's cache; 0 for an element drawn inside a window or a lookup without a cache.
    window: i64,
}

/// The focused element of the last request: the window the request was for, and whether it came with the cache of a read
/// (its text pattern and automation id) or only with that of a password question.
struct Held {
    focused: Focused,
    window: i64,
    readable: bool,
}

impl Focused {
    /// The focused element with what `request` names in its cache; the plain focused element where there is no request
    /// or that call fails, whose properties are then asked one by one, as before.
    fn get(automation: &ComPtr, request: Option<&ComPtr>) -> Result<Focused, ReaderFailure> {
        type BuildCache = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
        if let Some(request) = request {
            let mut out = null_mut();
            // SAFETY: the slot of IUIAutomation has this signature, `request` is a live cache request, and `out` is valid.
            let answered = unsafe {
                method::<BuildCache>(automation.raw(), AUTOMATION_GET_FOCUSED_ELEMENT_BUILD_CACHE)(automation.raw(), request.raw(), &raw mut out)
            };
            if answered >= 0
                && let Some(element) = NonNull::new(out).map(ComPtr)
            {
                // Only a request that names the framework and the window (`read_request`, `sensitive_request`) can make
                // it trusted: neither is asked of the element on its own, and without them the focus is looked up each
                // time. A field drawn inside a window is never trusted: the checks measured were of fields that are
                // windows, and a program answering through the older accessibility interface may call a field of a
                // page `Win32` and say it has the focus as Chromium does.
                let trusted = get_string(&element, ELEMENT_CACHED_FRAMEWORK_ID)
                    .ok()
                    .flatten()
                    .is_some_and(|framework| UIA_FOCUS_TRUSTED_FRAMEWORKS.contains(&framework.as_str()));
                let window = cached_window(&element);
                return Ok(Focused { element, cached: true, password: None, trusted: trusted && window != 0, window });
            }
        }
        Ok(Focused { element: focused_element(automation)?, cached: false, password: None, trusted: false, window: 0 })
    }

    /// The same element and what is known of it, with a reference of its own.
    fn again(&self) -> Focused {
        Focused { element: self.element.add_ref(), cached: self.cached, password: self.password, trusted: self.trusted, window: self.window }
    }

    /// Whether it is a password field: as the check of a held element answered, or from the cache or the element.
    fn is_password(&self) -> Result<bool, ReaderFailure> {
        match self.password {
            Some(password) => Ok(password),
            None => Ok(self.number(ELEMENT_CACHED_IS_PASSWORD, ELEMENT_CURRENT_IS_PASSWORD)? != 0),
        }
    }

    /// A number property: from the cache, or, where the cache does not hold it, asked of the element.
    fn number(&self, cached: usize, current: usize) -> Result<i32, ReaderFailure> {
        if self.cached
            && let Ok(value) = self.element.get_number(cached)
        {
            return Ok(value);
        }
        self.element.get_number(current)
    }

    /// A string property: from the cache, or asked of the element.
    fn string(&self, cached: usize, current: usize) -> Result<Option<String>, ReaderFailure> {
        if self.cached
            && let Ok(value) = get_string(&self.element, cached)
        {
            return Ok(value);
        }
        get_string(&self.element, current)
    }

    /// The text pattern: from the cache, which holds it or says the element has none, or asked of the element.
    fn text_pattern(&self) -> Result<Option<ComPtr>, ReaderFailure> {
        if self.cached
            && let Ok(pattern) = self.element.get_indexed(ELEMENT_GET_CACHED_PATTERN, UIA_TEXT_PATTERN_ID)
        {
            return Ok(pattern);
        }
        self.element.get_indexed(ELEMENT_GET_CURRENT_PATTERN, UIA_TEXT_PATTERN_ID)
    }
}

/// The window `element` is, from its cache (`UIA_NATIVE_WINDOW_HANDLE_PROPERTY_ID`); 0 for none or a cache without it.
fn cached_window(element: &ComPtr) -> i64 {
    type HandleGetter = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    let mut out = null_mut();
    // SAFETY: the slot of IUIAutomationElement has this signature; what it writes is a window handle, no interface, and is
    // not released.
    if unsafe { method::<HandleGetter>(element.raw(), ELEMENT_CACHED_NATIVE_WINDOW_HANDLE)(element.raw(), &raw mut out) } < 0 {
        return 0;
    }
    out.to::<isize>().to::<i64>()
}

fn element_process_id(element: &ComPtr) -> Result<i32, ReaderFailure> {
    element.get_number(ELEMENT_CURRENT_PROCESS_ID)
}

fn element_is_password(element: &ComPtr) -> Result<bool, ReaderFailure> {
    Ok(element.get_number(ELEMENT_CURRENT_IS_PASSWORD)? != 0)
}

/// `tuple(element.GetRuntimeId())`: a null array and one of no dimensions are empty, as comtypes unpacks them.
fn runtime_id(element: &ComPtr) -> Result<Vec<i32>, ReaderFailure> {
    type GetRuntimeId = unsafe extern "system" fn(*mut c_void, *mut *mut SAFEARRAY) -> HRESULT;
    let mut array = null_mut();
    // SAFETY: the slot has this signature, and `array` is a valid place.
    check(unsafe { method::<GetRuntimeId>(element.raw(), ELEMENT_GET_RUNTIME_ID)(element.raw(), &raw mut array) })?;
    // SAFETY: the call hands over a SAFEARRAY of VT_I4, or null.
    Ok(unsafe { take_array::<i32>(array) })
}

/// What a `SAFEARRAY` of one dimension holds; the array is destroyed. A null one and one of no dimensions are empty.
///
/// # Safety
/// `array` is null, or a live array of `T` this code owns.
unsafe fn take_array<T: Copy>(array: *mut SAFEARRAY) -> Vec<T> {
    if array.is_null() {
        return Vec::new();
    }
    // SAFETY: the array is live and destroyed once, after the copy. The data pointer is used only between AccessData and
    // UnaccessData, and within the bounds the array states.
    unsafe {
        let mut items = Vec::new();
        if SafeArrayGetDim(array) == 1 {
            let (mut lower, mut upper) = (0, 0);
            let mut data = null_mut();
            if SafeArrayGetLBound(array, 1, &raw mut lower) >= 0
                && SafeArrayGetUBound(array, 1, &raw mut upper) >= 0
                && SafeArrayAccessData(array, &raw mut data) >= 0
            {
                let count = usize::try_from(i64::from(upper) + 1 - i64::from(lower)).unwrap_or(0);
                // An empty array may have no data at all.
                if count > 0 && !data.is_null() {
                    items.extend_from_slice(std::slice::from_raw_parts(data.cast::<T>(), count));
                }
                SafeArrayUnaccessData(array);
            }
        }
        SafeArrayDestroy(array);
        items
    }
}

/// The rectangles of a range, a line each, as UI Automation gives them: left, top, width and height, one after another. None
/// for a range with nothing to show.
fn bounding_rectangles(range: &ComPtr) -> Result<Vec<f64>, ReaderFailure> {
    type GetBoundingRectangles = unsafe extern "system" fn(*mut c_void, *mut *mut SAFEARRAY) -> HRESULT;
    let mut array = null_mut();
    // SAFETY: the slot has this signature, and `array` is a valid place.
    check(unsafe { method::<GetBoundingRectangles>(range.raw(), RANGE_GET_BOUNDING_RECTANGLES)(range.raw(), &raw mut array) })?;
    // SAFETY: the call hands over a SAFEARRAY of VT_R8, or null.
    Ok(unsafe { take_array::<f64>(array) })
}

fn selection_ranges(pattern: &ComPtr) -> Result<ComPtr, ReaderFailure> {
    pattern.get_used(PATTERN_GET_SELECTION)
}

fn compare_endpoints(range: &ComPtr, endpoint: i32, other: &ComPtr, other_endpoint: i32) -> Result<i32, ReaderFailure> {
    type CompareEndpoints = unsafe extern "system" fn(*mut c_void, i32, *mut c_void, i32, *mut i32) -> HRESULT;
    let mut order = 0;
    // SAFETY: the slot has this signature, `other` is a live range, and `order` is a valid place.
    check(unsafe {
        method::<CompareEndpoints>(range.raw(), RANGE_COMPARE_ENDPOINTS)(range.raw(), endpoint, other.raw(), other_endpoint, &raw mut order)
    })?;
    Ok(order)
}

/// Moves an end of the range by `count` units and says by how many it moved.
fn move_endpoint_by_unit(range: &ComPtr, endpoint: i32, unit: i32, count: i32) -> Result<i32, ReaderFailure> {
    type MoveEndpointByUnit = unsafe extern "system" fn(*mut c_void, i32, i32, i32, *mut i32) -> HRESULT;
    let mut moved = 0;
    // SAFETY: the slot has this signature, and `moved` is a valid place.
    check(unsafe {
        method::<MoveEndpointByUnit>(range.raw(), RANGE_MOVE_ENDPOINT_BY_UNIT)(range.raw(), endpoint, unit, count, &raw mut moved)
    })?;
    Ok(moved)
}

/// The paragraph one end of `range` stands in.
fn paragraph_of(range: &ComPtr, endpoint: i32) -> Result<ComPtr, ReaderFailure> {
    type ExpandToEnclosingUnit = unsafe extern "system" fn(*mut c_void, i32) -> HRESULT;
    let paragraph = range.get_used(RANGE_CLONE)?;
    let other = if endpoint == ENDPOINT_START { ENDPOINT_END } else { ENDPOINT_START };
    move_endpoint_by_range(&paragraph, other, range, endpoint)?;
    // SAFETY: the slot has this signature.
    check(unsafe { method::<ExpandToEnclosingUnit>(paragraph.raw(), RANGE_EXPAND_TO_ENCLOSING_UNIT)(paragraph.raw(), UNIT_PARAGRAPH) })?;
    Ok(paragraph)
}

fn move_endpoint_by_range(range: &ComPtr, endpoint: i32, other: &ComPtr, other_endpoint: i32) -> Result<(), ReaderFailure> {
    type MoveEndpointByRange = unsafe extern "system" fn(*mut c_void, i32, *mut c_void, i32) -> HRESULT;
    // SAFETY: the slot has this signature, and `other` is a live range.
    check(unsafe {
        method::<MoveEndpointByRange>(range.raw(), RANGE_MOVE_ENDPOINT_BY_RANGE)(range.raw(), endpoint, other.raw(), other_endpoint)
    })
}

fn get_text(range: &ComPtr, maximum: i32) -> Result<Option<String>, ReaderFailure> {
    type GetText = unsafe extern "system" fn(*mut c_void, i32, *mut BSTR) -> HRESULT;
    let mut value: BSTR = null();
    // SAFETY: the slot has this signature, and `value` is a valid place.
    check(unsafe { method::<GetText>(range.raw(), RANGE_GET_TEXT)(range.raw(), maximum, &raw mut value) })?;
    Ok(take_bstr(value))
}

/// A text as the engine reads it: without the placeholder of an embedded object, its lines broken by `\n` alone. A rich text
/// field breaks them with a lone `\r`, and the word after one was not taken for the first of its line.
fn as_read(text: &str) -> String {
    text.replace(UIA_EMBEDDED_OBJECT_CHARACTER, "").replace("\r\n", "\n").replace('\r', "\n")
}

/// The beginning of a range, `maximum` UTF-16 units at most.
fn text_without_placeholder(range: &ComPtr, maximum: i32) -> Result<String, ReaderFailure> {
    Ok(as_read(&get_text(range, maximum)?.ok_or_else(attribute_error)?))
}

/// The text of a range up to its end, the caret; None for one longer than any number of characters it reaches back over makes it.
///
/// `GetText` cuts a long text at its end, and counts UTF-16 units where the range was made of characters: a line break of a Windows
/// text field and an emoji are one character and two units. Asked for as many units as characters, the text of a field with more than
/// 512 of them came without its last letters, as many as it had such characters, and every word typed there was refused as one typed
/// into another text: in Notepad of Windows Server, with a word or two on a line, nothing was corrected from the ninetieth line on.
fn text_to_the_caret(range: &ComPtr) -> Result<Option<String>, ReaderFailure> {
    for maximum in FIELD_BEFORE_CARET_UNITS {
        let text = get_text(range, maximum)?.ok_or_else(attribute_error)?;
        if text.encode_utf16().count().to::<i64>() < i64::from(maximum) {
            return Ok(Some(as_read(&text)));
        }
    }
    Ok(None)
}

/// The text before the caret, from a program that joins its paragraphs (`UIA_JOINED_BLOCKS_FRAMEWORK`), with a line break
/// where each of the last ones begins. Without it a word typed on a new line read as typed on into the last word of the line
/// above: the first `z` of a line under `docker` was left as it was, and a Russian `я` there was made `z`.
fn lines_before(before: &ComPtr) -> Result<Option<String>, ReaderFailure> {
    let rest = before.get_used(RANGE_CLONE)?;
    let line = paragraph_of(before, ENDPOINT_END)?;
    let mut lines = Vec::new();
    while lines.len() < FIELD_BREAKS_BEFORE_CARET && compare_endpoints(&line, ENDPOINT_START, &rest, ENDPOINT_START)? > 0 {
        let piece = rest.get_used(RANGE_CLONE)?;
        move_endpoint_by_range(&piece, ENDPOINT_START, &line, ENDPOINT_START)?;
        let Some(piece) = text_to_the_caret(&piece)? else {
            return Ok(None);
        };
        lines.push(piece);
        move_endpoint_by_range(&rest, ENDPOINT_END, &line, ENDPOINT_START)?;
        if move_endpoint_by_unit(&line, ENDPOINT_START, UNIT_PARAGRAPH, -1)? == 0 {
            break;
        }
    }
    let Some(mut text) = text_to_the_caret(&rest)? else {
        return Ok(None);
    };
    for line in lines.iter().rev() {
        next_line(&mut text, line);
    }
    Ok(Some(text))
}

/// The text after the caret in such a program: the rest of the caret's line, a break, and what follows. Without the break
/// the first word of the next paragraph read as the end of the word typed.
fn lines_after(after: &ComPtr) -> Result<String, ReaderFailure> {
    let line = paragraph_of(after, ENDPOINT_START)?;
    if compare_endpoints(&line, ENDPOINT_END, after, ENDPOINT_END)? >= 0 {
        return text_without_placeholder(after, FIELD_AFTER_CARET_MAX_CHARACTERS);
    }
    let rest = after.get_used(RANGE_CLONE)?;
    move_endpoint_by_range(&rest, ENDPOINT_START, &line, ENDPOINT_END)?;
    move_endpoint_by_range(&line, ENDPOINT_START, after, ENDPOINT_START)?;
    let mut text = text_without_placeholder(&line, FIELD_AFTER_CARET_MAX_CHARACTERS)?;
    next_line(&mut text, &text_without_placeholder(&rest, FIELD_AFTER_CARET_MAX_CHARACTERS)?);
    Ok(text)
}

/// `line` put after `text` on a line of its own; a paragraph that ends with a `<br>` has its break already.
fn next_line(text: &mut String, line: &str) {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(line);
}

/// Whether the selection says it is read-only: `VT_BOOL` comes back as a bool. A selection partly read-only answers with the
/// mixed-attribute token (`IUIAutomation::ReservedMixedAttributeValue`), and a provider without the attribute with another
/// token. comtypes compares the tokens by their pointers.
fn selection_is_read_only(automation: &ComPtr, selection: &ComPtr) -> Result<bool, ReaderFailure> {
    type GetAttributeValue = unsafe extern "system" fn(*mut c_void, i32, *mut VARIANT) -> HRESULT;
    // SAFETY: VARIANT is plain data and zero is VT_EMPTY.
    let mut value: VARIANT = unsafe { zeroed() };
    // SAFETY: the slot has this signature, and `value` is a valid, empty VARIANT.
    check(unsafe {
        method::<GetAttributeValue>(selection.raw(), RANGE_GET_ATTRIBUTE_VALUE)(selection.raw(), UIA_IS_READ_ONLY_ATTRIBUTE_ID, &raw mut value)
    })?;
    // SAFETY: the call filled the VARIANT: `vt` says which member of the union holds the value, and only that one is read.
    let (kind, flag, token): (VARENUM, bool, *mut c_void) = unsafe {
        let inner = &value.Anonymous.Anonymous;
        match inner.vt {
            VT_BOOL => (VT_BOOL, inner.Anonymous.boolVal != 0, null_mut()),
            VT_UNKNOWN => (VT_UNKNOWN, false, inner.Anonymous.punkVal),
            other => (other, false, null_mut()),
        }
    };
    let answer = if kind == VT_BOOL && flag {
        Ok(true)
    } else {
        // The token is read only here, as the Python's `or` asks for it. The VARIANT keeps `token` alive meanwhile.
        automation
            .get(AUTOMATION_RESERVED_MIXED_ATTRIBUTE_VALUE)
            .map(|mixed| !token.is_null() && mixed.is_some_and(|mixed| mixed.raw() == token))
    };
    // SAFETY: `value` was filled by the call above and is cleared once.
    unsafe { VariantClear(&raw mut value) };
    answer
}

fn process_for_window(window: i64) -> i64 {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid place; a stale window leaves it 0.
    unsafe { GetWindowThreadProcessId(window.to::<isize>().pointer_mut::<c_void>(), &raw mut pid) };
    i64::from(pid)
}

fn uia_field(application: &str, field_id: String) -> FieldContext {
    let mut field = FieldContext::new(application, field_id);
    SOURCE_UIA.clone_into(&mut field.source);
    field
}

fn password_field(application: &str, field_id: String) -> FieldContext {
    let mut field = uia_field(application, field_id);
    field.role = FieldRole::Password;
    field.sensitive = true;
    field
}

pub struct WindowsFieldReader {
    automation: Option<ComPtr>,
    /// What `read` asks of the focused element first, in one call: its process, whether it is a password field, its
    /// automation id and its text pattern. None where the request could not be made: `read` then asks one by one.
    read_request: Option<ComPtr>,
    /// What `read` asks of the focused element once more after the text, to see that the focus stayed.
    check_request: Option<ComPtr>,
    /// What `sensitive` asks of the focused element, in one call: its process and whether it is a password field. With
    /// `read_request`, the framework that made it too (`Focused::trusted`).
    sensitive_request: Option<ComPtr>,
    /// What the check of a held element asks of it, in one call: whether it still has the keyboard focus, and whether it
    /// is a password field now (`still_focused`).
    focus_request: Option<ComPtr>,
    /// The focused element of the last `read` or `sensitive`, kept until a lookup replaces it.
    ///
    /// UI Automation serves a client's connections to the programs it reads on one I/O thread, which ends when the last
    /// element of the last connection is let go: with every element released at the end of each request, each read and
    /// each password question started and ended that thread (729 threads while 1529 keys were typed into Notepad, 0.35 s
    /// of CPU per 1000 keys, in a VM, 20.11.2026). One element kept keeps the connection to the field's program, and the
    /// thread, alive; held so, 500 reads in a row started none.
    ///
    /// The lookup of the focused element was half the engine's CPU while typing (7.6-8.3 M cycles each, 0.78 a key), and
    /// a check of the held element costs an eighth of it: where its framework is trusted (`Focused::trusted`), a request
    /// for the same window takes the held element while the check says it has the focus.
    held: RefCell<Option<Held>>,
    thread: ThreadId,
    /// This thread entered the apartment and owes it one `CoUninitialize`.
    com: bool,
}

// SAFETY: the object comes from the multithreaded apartment (COINIT_MULTITHREADED), whose interfaces may be called from
// any of its threads, and the backend keeps the reader behind a mutex. In practice only the engine's worker ever uses it,
// as in the Python.
unsafe impl Send for WindowsFieldReader {}

impl WindowsFieldReader {
    /// The worker thread has its own COM apartment. No UIA objects are passed between the hook/UI and worker threads.
    pub fn new() -> Result<Self, ReaderFailure> {
        // SAFETY: the reserved pointer must be null. S_FALSE also counts as an entry to the apartment that needs its
        // CoUninitialize; a thread already in another apartment gets RPC_E_CHANGED_MODE.
        if unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED.to::<u32>()) } < 0 {
            return Err(os_error());
        }
        let mut reader = WindowsFieldReader {
            automation: None,
            read_request: None,
            check_request: None,
            sensitive_request: None,
            focus_request: None,
            held: RefCell::new(None),
            thread: thread::current().id(),
            com: true,
        };
        let mut out = null_mut();
        // SAFETY: both GUIDs are valid for the call, no outer object is passed, and `out` is a valid place.
        let created =
            unsafe { CoCreateInstance(&CUIAutomation8, null_mut(), CLSCTX_SERVER, &IID_IUIAUTOMATION2, &raw mut out) };
        if created < 0 {
            return Err(os_error());
        }
        let automation = NonNull::new(out).map(ComPtr).ok_or_else(value_error)?;
        // Both are milliseconds. UI Automation's own defaults are seconds (IUIAutomation2::put_TransactionTimeout: "The
        // default transaction timeout value is 20 seconds"), which would stall the engine worker, so KeySwitch bounds them
        // hard. The earlier bound of 50 ms was tighter than Chromium and Qt windows can answer on a first, cold request, and
        // every such timeout counted as a broken provider; the budget below still keeps a word's decision inside a fraction
        // of a second, and `last_read_ms` reports what it costs.
        for (slot, timeout) in [
            (AUTOMATION2_PUT_CONNECTION_TIMEOUT, UIA_CONNECTION_TIMEOUT_MS),
            (AUTOMATION2_PUT_TRANSACTION_TIMEOUT, UIA_TRANSACTION_TIMEOUT_MS),
        ] {
            type PutTimeout = unsafe extern "system" fn(*mut c_void, u32) -> HRESULT;
            // SAFETY: the object was asked for as IUIAutomation2, whose slots these are, with this signature.
            check(unsafe { method::<PutTimeout>(automation.raw(), slot)(automation.raw(), timeout) })?;
        }
        reader.read_request = cache_request(
            &automation,
            &[
                UIA_PROCESS_ID_PROPERTY_ID,
                UIA_IS_PASSWORD_PROPERTY_ID,
                UIA_AUTOMATION_ID_PROPERTY_ID,
                UIA_FRAMEWORK_ID_PROPERTY_ID,
                UIA_NATIVE_WINDOW_HANDLE_PROPERTY_ID,
            ],
            &[UIA_TEXT_PATTERN_ID],
        )
        .ok();
        reader.check_request = cache_request(&automation, &[UIA_IS_PASSWORD_PROPERTY_ID], &[]).ok();
        reader.sensitive_request = cache_request(
            &automation,
            &[UIA_PROCESS_ID_PROPERTY_ID, UIA_IS_PASSWORD_PROPERTY_ID, UIA_FRAMEWORK_ID_PROPERTY_ID, UIA_NATIVE_WINDOW_HANDLE_PROPERTY_ID],
            &[],
        )
        .ok();
        reader.focus_request = cache_request(&automation, &[UIA_HAS_KEYBOARD_FOCUS_PROPERTY_ID, UIA_IS_PASSWORD_PROPERTY_ID], &[]).ok();
        reader.automation = Some(automation);
        Ok(reader)
    }

    fn automation(&self) -> Result<&ComPtr, ReaderFailure> {
        // A closed reader has no `automation` attribute in the Python either.
        self.automation.as_ref().ok_or_else(attribute_error)
    }

    /// The field around the caret. None for a field that cannot be read at all.
    pub fn read(&self, application: &str, window: i64) -> Result<Option<FieldContext>, ReaderFailure> {
        let automation = self.automation()?;
        let focused = self.focused(automation, self.read_request.as_ref(), window, true)?;
        let element = &focused.element;
        if i64::from(focused.number(ELEMENT_CACHED_PROCESS_ID, ELEMENT_CURRENT_PROCESS_ID)?) != process_for_window(window) {
            return Ok(None);
        }
        let identity = runtime_id(element)?;
        let field_id = identity.iter().map(i32::to_string).collect::<Vec<_>>().join(":");
        if focused.is_password()? {
            return Ok(Some(password_field(application, field_id)));
        }
        let Some(supported) = focused.text_pattern()? else {
            // Chromium and Qt windows expose a focused element long before they expose its text. That is a field KeySwitch
            // cannot read, not a provider that has to be rebuilt: GetCurrentPattern answers S_OK with a null pointer.
            return Ok(None);
        };
        let pattern = supported.query_interface(&IID_IUIAUTOMATION_TEXT_PATTERN)?;
        let ranges = selection_ranges(&pattern)?;
        let count = ranges.get_number(RANGES_LENGTH)?;
        if count > 1 {
            let mut field = uia_field(application, field_id);
            field.selection = true;
            return Ok(Some(field));
        }
        if count != 1 {
            return Ok(None);
        }
        let caret = ranges.get_indexed(RANGES_GET_ELEMENT, 0)?.ok_or_else(value_error)?;
        if compare_endpoints(&caret, ENDPOINT_START, &caret, ENDPOINT_END)? != 0 {
            let mut field = uia_field(application, field_id);
            field.selection = true;
            return Ok(Some(field));
        }
        // The caret's own range is needed no more: it becomes the range after the caret, one copy fewer.
        let before = caret.get_used(RANGE_CLONE)?;
        let after = caret;
        move_endpoint_by_unit(&before, ENDPOINT_START, UNIT_CHARACTER, -CONTEXT_LIMIT)?;
        move_endpoint_by_unit(&after, ENDPOINT_END, UNIT_CHARACTER, FIELD_AFTER_CARET_MAX_CHARACTERS)?;
        // A browser's text ranges run through the whole page: Chromium moves an endpoint past the edge of the focused input
        // into the text around it. An empty input in Edge read 512 characters of the paragraph above it and the fields below,
        // and an empty chat box in VS Code read the conversation above it: every read in VS Code held 450 or more characters
        // before the caret and some after it, and a Russian `ты` typed there became `ns`. Firefox reads there looked the same.
        // The field's own document range is its text alone, so both reads stop at its edges.
        let field = pattern.get_used(PATTERN_DOCUMENT_RANGE)?;
        if compare_endpoints(&before, ENDPOINT_START, &field, ENDPOINT_START)? < 0 {
            move_endpoint_by_range(&before, ENDPOINT_START, &field, ENDPOINT_START)?;
        }
        if compare_endpoints(&after, ENDPOINT_END, &field, ENDPOINT_END)? > 0 {
            move_endpoint_by_range(&after, ENDPOINT_END, &field, ENDPOINT_END)?;
        }
        let framework = focused.string(ELEMENT_CACHED_FRAMEWORK_ID, ELEMENT_CURRENT_FRAMEWORK_ID).ok().flatten();
        let (prefix, suffix) = if framework.as_deref() == Some(UIA_JOINED_BLOCKS_FRAMEWORK) {
            (lines_before(&before)?, lines_after(&after)?)
        } else {
            (text_to_the_caret(&before)?, text_without_placeholder(&after, FIELD_AFTER_CARET_MAX_CHARACTERS)?)
        };
        let Some(prefix) = prefix else {
            return Ok(None);
        };
        // Whether the focus stayed in the field read, and whether it is a password field now: a trusted element says it
        // itself, any other is told by a lookup of the focus that finds the same element.
        let (stayed, password) = if focused.trusted && self.focus_request.is_some() {
            match self.still_focused(element) {
                Ok(answer) => answer.map_or((false, false), |password| (true, password)),
                // A field destroyed since it was read has lost the focus: the field changed, as a lookup that finds
                // another element says, and no failure of the reader.
                Err(failure) if failure.failure_code == Some(i64::from(UIA_E_ELEMENT_NOT_AVAILABLE.cast_signed())) => (false, false),
                Err(failure) => return Err(failure),
            }
        } else {
            let current = Focused::get(automation, self.check_request.as_ref())?;
            (runtime_id(&current.element)? == identity, current.is_password()?)
        };
        if password {
            return Ok(Some(password_field(application, field_id)));
        }
        if !stayed {
            // Explicit contradictory evidence, not an unsupported provider. An empty native suffix makes the policy reject
            // stale strokes.
            return Ok(Some(uia_field(application, field_id)));
        }
        let automation_id = focused.string(ELEMENT_CACHED_AUTOMATION_ID, ELEMENT_CURRENT_AUTOMATION_ID)?.ok_or_else(attribute_error)?;
        let mut result = uia_field(application, field_id);
        result.before = prefix;
        result.after = suffix;
        result.role = if pystr::casefold(&automation_id).contains("search") { FieldRole::Search } else { FieldRole::Text };
        Ok(Some(result.bounded()))
    }

    /// Whether the focused field of `window` is a password field, as `read` says it before it reads any text: the focused
    /// element's process and password flag, in one call where the cache request could be made. None for an element of
    /// another process, which `read` does not read either. `read` gives no field for an element without a text pattern
    /// either; it is no password field there, so the answer is the same.
    pub fn sensitive(&self, window: i64) -> Result<Option<bool>, ReaderFailure> {
        let focused = self.focused(self.automation()?, self.sensitive_request.as_ref(), window, false)?;
        if i64::from(focused.number(ELEMENT_CACHED_PROCESS_ID, ELEMENT_CURRENT_PROCESS_ID)?) != process_for_window(window) {
            return Ok(None);
        }
        Ok(Some(focused.is_password()?))
    }

    /// The focused element for a request about `window`.
    ///
    /// The element held from the request before stands for it when it is trusted, it is the window the request is about
    /// and was taken for that window, it came with a read's cache where `read` asks (its text pattern and automation id),
    /// and a check of it says it still has the keyboard focus; its password flag is then the one the check gave. Otherwise
    /// the focus is looked up with `request`, and the element found is held from then on in place of the one before, which
    /// goes only once the new one exists.
    fn focused(&self, automation: &ComPtr, request: Option<&ComPtr>, window: i64, read: bool) -> Result<Focused, ReaderFailure> {
        if let Some(held) = self.held.borrow().as_ref()
            && window != 0
            && held.window == window
            && held.focused.window == window
            && held.focused.trusted
            && (held.readable || !read)
            && let Ok(Some(password)) = self.still_focused(&held.focused.element)
        {
            return Ok(Focused { password: Some(password), ..held.focused.again() });
        }
        let focused = Focused::get(automation, request)?;
        *self.held.borrow_mut() = Some(Held { focused: focused.again(), window, readable: read });
        Ok(focused)
    }

    /// Whether `element` still has the keyboard focus, and if it has, whether it is a password field now: both in one
    /// request (`focus_request`). None for no focus, or no request to ask with; an error where the call fails, as an
    /// element destroyed since answers (`UIA_E_ELEMENTNOTAVAILABLE`).
    fn still_focused(&self, element: &ComPtr) -> Result<Option<bool>, ReaderFailure> {
        type BuildUpdatedCache = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
        let Some(request) = self.focus_request.as_ref() else {
            return Ok(None);
        };
        let mut out = null_mut();
        // SAFETY: the slot of IUIAutomationElement has this signature, `request` is a live cache request, and `out` is valid.
        check(unsafe { method::<BuildUpdatedCache>(element.raw(), ELEMENT_BUILD_UPDATED_CACHE)(element.raw(), request.raw(), &raw mut out) })?;
        let updated = NonNull::new(out).map(ComPtr).ok_or_else(value_error)?;
        if updated.get_number(ELEMENT_CACHED_HAS_KEYBOARD_FOCUS)? == 0 {
            return Ok(None);
        }
        Ok(Some(updated.get_number(ELEMENT_CACHED_IS_PASSWORD)? != 0))
    }

    /// The text selected in the focused field of `window`.
    ///
    /// None where UI Automation cannot say (no text pattern, another process in focus): the clipboard is asked then.
    /// `SelectionRefused` where it can and the selection is not one to type over: a password field, no selection or several,
    /// text that says it is read-only, or an embedded object (a picture in a rich editor) that typing would delete. One
    /// character past the hotkeys' bound is read, so that a longer selection is told apart. The selection covers the field
    /// when both its ends are those of the field's document range.
    pub fn read_selection(&self, window: i64) -> Result<Option<ReportedSelection>, SelectionFailure> {
        let automation = self.automation()?;
        let element = focused_element(automation)?;
        if i64::from(element_process_id(&element)?) != process_for_window(window) {
            return Ok(None);
        }
        if element_is_password(&element)? {
            return Err(RefusalReason::SensitiveField.into());
        }
        let Some(supported) = element.get_indexed(ELEMENT_GET_CURRENT_PATTERN, UIA_TEXT_PATTERN_ID)? else {
            return Ok(None);
        };
        let pattern = supported.query_interface(&IID_IUIAUTOMATION_TEXT_PATTERN)?;
        let ranges = selection_ranges(&pattern)?;
        if ranges.get_number(RANGES_LENGTH)? > 1 {
            return Err(RefusalReason::MultipleSelection.into());
        }
        if ranges.get_number(RANGES_LENGTH)? != 1 {
            return Err(RefusalReason::NoSelection.into());
        }
        let selection = ranges.get_indexed(RANGES_GET_ELEMENT, 0)?.ok_or_else(value_error)?;
        if compare_endpoints(&selection, ENDPOINT_START, &selection, ENDPOINT_END)? == 0 {
            return Err(RefusalReason::NoSelection.into());
        }
        if selection_is_read_only(automation, &selection)? {
            return Err(RefusalReason::ReadOnly.into());
        }
        let text = get_text(&selection, (SELECTION_COMMAND_MAX_CHARACTERS + 1).low::<i32>())?.ok_or_else(attribute_error)?;
        if text.contains(UIA_EMBEDDED_OBJECT_CHARACTER) {
            return Err(RefusalReason::Untypeable.into());
        }
        let field = pattern.get_used(PATTERN_DOCUMENT_RANGE)?;
        let whole_field = compare_endpoints(&selection, ENDPOINT_START, &field, ENDPOINT_START)? == 0
            && compare_endpoints(&selection, ENDPOINT_END, &field, ENDPOINT_END)? == 0;
        Ok(Some(ReportedSelection { selected: SelectedText { text, source: SOURCE_UIA.to_owned() }, whole_field }))
    }

    /// The letter before the caret of the focused field of `window`, on the screen: left, top, width and height. Only the
    /// place is asked for, never the text. None for a password field, and where UI Automation cannot say.
    pub fn caret_rectangle(&self, window: i64) -> Result<Option<[f64; 4]>, ReaderFailure> {
        let focused = self.focused(self.automation()?, self.read_request.as_ref(), window, true)?;
        if i64::from(focused.number(ELEMENT_CACHED_PROCESS_ID, ELEMENT_CURRENT_PROCESS_ID)?) != process_for_window(window) || focused.is_password()? {
            return Ok(None);
        }
        let Some(supported) = focused.text_pattern()? else {
            return Ok(None);
        };
        let ranges = selection_ranges(&supported.query_interface(&IID_IUIAUTOMATION_TEXT_PATTERN)?)?;
        if ranges.get_number(RANGES_LENGTH)? != 1 {
            return Ok(None);
        }
        let caret = ranges.get_indexed(RANGES_GET_ELEMENT, 0)?.ok_or_else(value_error)?;
        move_endpoint_by_range(&caret, ENDPOINT_START, &caret, ENDPOINT_END)?;
        move_endpoint_by_unit(&caret, ENDPOINT_START, UNIT_CHARACTER, -1)?;
        Ok(bounding_rectangles(&caret)?.rchunks_exact(4).next().and_then(|last| last.try_into().ok()))
    }

    /// Whether the focused element of `window` is an edit field, which may still have no text pattern.
    pub fn focused_editable(&self, window: i64) -> Result<bool, ReaderFailure> {
        let element = focused_element(self.automation()?)?;
        Ok(i64::from(element_process_id(&element)?) == process_for_window(window)
            && element.get_number(ELEMENT_CURRENT_CONTROL_TYPE)? == UIA_EDIT_CONTROL_TYPE_ID)
    }

    pub fn close(&mut self) {
        if self.com && thread::current().id() == self.thread {
            // Drop all apartment-bound interface references before uninit.
            self.read_request = None;
            self.check_request = None;
            self.sensitive_request = None;
            self.focus_request = None;
            *self.held.get_mut() = None;
            self.automation = None;
            // SAFETY: this thread entered the apartment in `new`, and `com` makes this the one matching call.
            unsafe { CoUninitialize() };
            self.com = false;
        }
    }
}

impl Drop for WindowsFieldReader {
    fn drop(&mut self) {
        self.close();
    }
}

/// `read_selection` has two ways of not answering, as the Python raises two kinds of exception.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionFailure {
    Refused(RefusalReason),
    Failed(ReaderFailure),
}

impl From<RefusalReason> for SelectionFailure {
    fn from(reason: RefusalReason) -> Self {
        SelectionFailure::Refused(reason)
    }
}

impl From<ReaderFailure> for SelectionFailure {
    fn from(failure: ReaderFailure) -> Self {
        SelectionFailure::Failed(failure)
    }
}

impl From<SelectionFailure> for SelectionError {
    fn from(failure: SelectionFailure) -> Self {
        match failure {
            SelectionFailure::Refused(reason) => SelectionRefused::new(reason).into(),
            SelectionFailure::Failed(failure) => BackendError::Failed(failure.failure_name.to_owned()).into(),
        }
    }
}

impl ManagedFieldReader for WindowsFieldReader {
    fn read(&self, application: &str, window: i64) -> Result<Option<FieldContext>, ReaderFailure> {
        WindowsFieldReader::read(self, application, window)
    }

    fn sensitive(&self, _application: &str, window: i64) -> Result<Option<bool>, ReaderFailure> {
        WindowsFieldReader::sensitive(self, window)
    }

    fn close(&mut self) {
        WindowsFieldReader::close(self);
    }
}

impl SelectionReader for WindowsFieldReader {
    fn read_selection(&self, window: i64) -> Result<Option<ReportedSelection>, SelectionError> {
        WindowsFieldReader::read_selection(self, window).map_err(SelectionError::from)
    }

    fn focused_editable(&self, window: i64) -> Result<bool, SelectionError> {
        WindowsFieldReader::focused_editable(self, window)
            .map_err(|failure| BackendError::Failed(failure.failure_name.to_owned()).into())
    }
}

/// What the explicit diagnostic readiness probe found; each None is a key the Python's dictionary leaves out, but for
/// `focused_text_pattern`, which it writes as null after a failure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiaProbe {
    pub available: bool,
    pub error: Option<&'static str>,
    pub focused_text_pattern: Option<bool>,
    pub focused_probe_ms: Option<i64>,
    pub focused_error: Option<&'static str>,
    pub hresult: Option<i64>,
}

/// Explicit diagnostic readiness probe; no field text is read.
///
/// Besides building the bridge it asks the focused element whether it offers `TextPattern` at all and how long that answer
/// took. Both are facts about the provider, not about what the user typed: no range is ever read here.
pub fn probe_uia() -> UiaProbe {
    let mut reader = match WindowsFieldReader::new() {
        Ok(reader) => reader,
        Err(failure) => {
            return UiaProbe {
                available: false,
                error: Some(failure.failure_name),
                hresult: failure.failure_code,
                ..UiaProbe::default()
            };
        }
    };
    let started = Instant::now();
    let answer = reader.automation().and_then(focused_element).and_then(|element| {
        element.get_indexed(ELEMENT_GET_CURRENT_PATTERN, UIA_TEXT_PATTERN_ID)
    });
    let probe = match answer {
        Ok(pattern) => UiaProbe {
            available: true,
            focused_text_pattern: Some(pattern.is_some()),
            focused_probe_ms: Some(((started.elapsed().as_secs_f64() * MILLISECONDS_PER_SECOND).round_ties_even()).to::<i64>()),
            ..UiaProbe::default()
        },
        Err(failure) => UiaProbe {
            available: true,
            focused_error: Some(failure.failure_name),
            hresult: failure.failure_code,
            ..UiaProbe::default()
        },
    };
    reader.close();
    probe
}
