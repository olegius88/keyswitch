//! The few Objective-C runtime calls the macOS layers share. `AppKit` has no C interface, so reaching it means sending
//! messages, and those are written once here.
#![cfg_attr(target_os = "macos", expect(unsafe_code, reason = "calls into the macOS system libraries"))]
use ks_cast::To as _;
use std::cell::Cell;
use std::ffi::{CStr, CString, c_char};

use ks_ui::constants::CORRECTION_SOUND_LONGEST_SECONDS;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{class, msg_send};

use crate::constants::MODAL_RESPONSE_OK;
use crate::macos_native::run_on_main_after;
use crate::macos_system::application_name;

pub type Id = *mut AnyObject;

/// An autoreleased `NSString`.
pub fn string(text: &str) -> Id {
    let text = CString::new(text.replace('\0', "")).unwrap_or_default();
    // SAFETY: the C string outlives the message, which copies it.
    unsafe { msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()] }
}

/// The characters of an `NSString`.
#[cfg_attr(target_os = "macos", expect(clippy::not_unsafe_ptr_arg_deref, reason = "the reference is an object the system handed over"))]
pub fn text_of(reference: Id) -> String {
    if reference.is_null() {
        return String::new();
    }
    // SAFETY: the object is an NSString; the bytes stay valid for this conversion.
    unsafe {
        let characters: *const c_char = msg_send![reference, UTF8String];
        if characters.is_null() { String::new() } else { CStr::from_ptr(characters).to_string_lossy().into_owned() }
    }
}

/// The process the user is working in, and its name (`application_name`). `NSWorkspace` answers directly; the
/// accessibility tree answers only once its connection is established, which it is not when a program has just started.
#[must_use]
pub fn frontmost_application() -> (i32, String) {
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: plain messages to shared objects of AppKit.
        unsafe {
            let workspace: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let application: Id = msg_send![workspace, frontmostApplication];
            if application.is_null() {
                return (0, String::new());
            }
            let process: i32 = msg_send![application, processIdentifier];
            let name: Id = msg_send![application, localizedName];
            // Null for a program with no bundle.
            let bundle: Id = msg_send![application, bundleURL];
            let path: Id = if bundle.is_null() { bundle } else { msg_send![bundle, path] };
            (process, application_name(&text_of(name), &text_of(path)))
        }
    })
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    fn NSBeep();
}

/// The system's own alert sound.
pub fn beep() {
    // SAFETY: no arguments and no state of ours.
    unsafe { NSBeep() };
}

thread_local! {
    /// The `NSSound` of the correction playing now, owned (`alloc`/`init`); null when none plays.
    static ACTIVE_SOUND: Cell<Id> = const { Cell::new(std::ptr::null_mut()) };
    /// Counts the sounds started, so that the time limit of one sound does not stop the next.
    static SOUND_NUMBER: Cell<u64> = const { Cell::new(0) };
}

/// The correction sound: the file at `path` through `NSSound`, or the system's alert sound when no file is set or the
/// file does not play. A new sound stops the one before, and a long file stops after `CORRECTION_SOUND_LONGEST_SECONDS`.
/// Says whether the chosen file played (true when none is set). Main thread only.
#[must_use]
pub fn play_correction_sound(path: &str) -> bool {
    stop_sound();
    let path = path.trim();
    if path.is_empty() {
        beep();
        return true;
    }
    let played = play_sound_file(path);
    if !played {
        beep();
    }
    played
}

/// `play` returns at once and the sound goes on by itself (`NSSound.h`: "sound is played asynchronously").
fn play_sound_file(path: &str) -> bool {
    let started = objc2::rc::autoreleasepool(|_| {
        // SAFETY: on the main thread; the sound is owned (`alloc`/`init`) and is either released here or kept in
        // `ACTIVE_SOUND` until `stop_sound` releases it.
        unsafe {
            let allocated: Id = msg_send![class!(NSSound), alloc];
            let sound: Id = msg_send![allocated, initWithContentsOfFile: string(path), byReference: true];
            if sound.is_null() {
                return false;
            }
            let started: bool = msg_send![sound, play];
            if started {
                ACTIVE_SOUND.with(|slot| slot.set(sound));
            } else {
                let _: () = msg_send![sound, release];
            }
            started
        }
    });
    if started {
        let number = SOUND_NUMBER.with(|count| {
            let next = count.get().wrapping_add(1);
            count.set(next);
            next
        });
        run_on_main_after(
            CORRECTION_SOUND_LONGEST_SECONDS.to::<f64>(),
            Box::new(move || {
                if SOUND_NUMBER.with(Cell::get) == number {
                    stop_sound();
                }
            }),
        );
    }
    started
}

/// Stops the correction sound playing now, if any, and lets go of it.
fn stop_sound() {
    let sound = ACTIVE_SOUND.with(|slot| slot.replace(std::ptr::null_mut()));
    if sound.is_null() {
        return;
    }
    // SAFETY: on the main thread; the sound was owned through `ACTIVE_SOUND`, which no longer holds it. `stop` returns
    // a BOOL (`NSSound.h`).
    unsafe {
        let _: bool = msg_send![sound, stop];
        let _: () = msg_send![sound, release];
    }
}

/// The system's open panel for the correction sound: it offers the files `NSSound` reads (`soundUnfilteredTypes`). The
/// chosen file's path; None when the user cancelled. Main thread only; the panel runs modally.
#[must_use]
pub fn choose_sound_file(message: &str) -> Option<String> {
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: messages on the main thread to a panel AppKit hands over autoreleased, with autoreleased arguments.
        unsafe {
            let panel: Id = msg_send![class!(NSOpenPanel), openPanel];
            let _: () = msg_send![panel, setCanChooseFiles: true];
            let _: () = msg_send![panel, setCanChooseDirectories: false];
            let _: () = msg_send![panel, setAllowsMultipleSelection: false];
            let types: Id = msg_send![class!(NSSound), soundUnfilteredTypes];
            let _: () = msg_send![panel, setAllowedFileTypes: types];
            let _: () = msg_send![panel, setMessage: string(message)];
            let response: isize = msg_send![panel, runModal];
            if response != MODAL_RESPONSE_OK {
                return None;
            }
            let url: Id = msg_send![panel, URL];
            if url.is_null() {
                return None;
            }
            let chosen: Id = msg_send![url, path];
            Some(text_of(chosen)).filter(|chosen| !chosen.is_empty())
        }
    })
}

/// The global `AppleInterfaceStyle` default: `Dark` in the dark appearance, empty when it is not set.
#[must_use]
pub fn interface_style() -> String {
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: plain messages to the shared defaults object.
        unsafe {
            let defaults: Id = msg_send![class!(NSUserDefaults), standardUserDefaults];
            let value: Id = msg_send![defaults, stringForKey: string("AppleInterfaceStyle")];
            text_of(value)
        }
    })
}

/// Show a file or a folder in the Finder.
#[must_use]
pub fn open_path(path: &str) -> bool {
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: plain messages to shared objects of AppKit with autoreleased arguments.
        unsafe {
            let workspace: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let url: Id = msg_send![class!(NSURL), fileURLWithPath: string(path)];
            if url.is_null() {
                return false;
            }
            let opened: bool = msg_send![workspace, openURL: url];
            opened
        }
    })
}

/// A correction shown in Notification Center. Older than its replacement, which would ask for a permission of its own
/// first; where the system no longer has it nothing is shown.
pub fn notify(title: &str, message: &str) {
    let (Some(kind), Some(center_kind)) = (AnyClass::get(c"NSUserNotification"), AnyClass::get(c"NSUserNotificationCenter")) else {
        return;
    };
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: messages on the main thread; the notification is released once the centre holds it.
        unsafe {
            let notification: Id = msg_send![kind, new];
            let _: () = msg_send![notification, setTitle: string(title)];
            let _: () = msg_send![notification, setInformativeText: string(message)];
            let center: Id = msg_send![center_kind, defaultUserNotificationCenter];
            if !center.is_null() {
                let _: () = msg_send![center, deliverNotification: notification];
            }
            let _: () = msg_send![notification, release];
        }
    });
}
