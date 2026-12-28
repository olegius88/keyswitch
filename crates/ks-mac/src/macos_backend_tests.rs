//! `tests/test_macos_backend.py`: the decision half of the macOS backend over a fake of the system.

use std::sync::atomic::AtomicUsize;
use std::sync::Condvar;

use super::*;
use crate::constants::EVENT_FLAG_ALTERNATE;
use crate::macos_context::SelectionAfter;
use ks_backend::constants::{ALT_MASK, COMPLETED_ACTION_EVENT_COUNT};

const ABC: &str = "com.apple.keylayout.ABC";
const RUSSIAN: &str = "com.apple.keylayout.Russian";
const RUSSIAN_PC: &str = "com.apple.keylayout.RussianWin";
const BRITISH: &str = "com.apple.keylayout.British";
const UKRAINIAN: &str = "com.apple.keylayout.Ukrainian";
const GERMAN: &str = "com.apple.keylayout.German";
const KEY_Z: u32 = 0x06;
const KEY_Q: u32 = 0x0C;
/// и of the Russian layout and і of the Ukrainian one.
const KEY_B: u32 = 0x0B;
/// The key of ё in `Russian`, not in `RussianWin`.
const KEY_BACKSLASH: u32 = 0x2A;
/// The full stop of `ABC`, and the key that has that of `Russian` with Shift.
const KEY_PERIOD: u32 = 0x2F;
const KEY_SEVEN: u32 = 0x1A;

#[derive(Default)]
struct Board {
    changes: Mutex<i64>,
    contents: Mutex<Option<PasteboardContents>>,
    snapshot: Mutex<Option<PasteboardContents>>,
    text: Mutex<String>,
    complete: bool,
    no_put: AtomicBool,
    no_write: AtomicBool,
    moved: AtomicBool,
    /// Its plain text (`pasteboard_text`), and whether the main thread fails to answer for it.
    plain: Mutex<String>,
    silent: AtomicBool,
    /// Its data of other types (`pasteboard_data`).
    other: Mutex<Vec<(&'static str, Vec<u8>)>>,
}

impl MacPasteboardAPI for Board {
    fn pasteboard_change_count(&self) -> i64 {
        *self.changes.lock().unwrap() + i64::from(self.moved.load(Ordering::SeqCst))
    }
    fn read_pasteboard(&self, _limit: usize) -> PasteboardContents {
        if let Some(snapshot) = self.snapshot.lock().unwrap().clone() {
            return snapshot;
        }
        PasteboardContents { items: vec![vec![("public.utf8-plain-text".into(), b"mine".to_vec())]], complete: self.complete, oversized: false }
    }
    fn write_pasteboard(&self, contents: &PasteboardContents) -> bool {
        *self.contents.lock().unwrap() = Some(contents.clone());
        !self.no_write.load(Ordering::SeqCst)
    }
    fn put_text(&self, text: &str) -> Option<i64> {
        if self.no_put.load(Ordering::SeqCst) {
            return None;
        }
        *self.text.lock().unwrap() = text.to_owned();
        *self.changes.lock().unwrap() += 1;
        Some(*self.changes.lock().unwrap())
    }
    fn pasteboard_text(&self, limit_units: usize) -> Option<(String, usize)> {
        if self.silent.load(Ordering::SeqCst) {
            return None;
        }
        let text = self.plain.lock().unwrap().clone();
        let units = text.encode_utf16().count();
        Some((if units > limit_units { String::new() } else { text }, units))
    }
    fn pasteboard_data(&self, kind: &str) -> Option<Vec<u8>> {
        self.other.lock().unwrap().iter().find(|(name, _)| *name == kind).map(|(_, data)| data.clone())
    }
}

struct FakeMac {
    sources: Vec<String>,
    /// Layouts the user put in the list while the program runs.
    added: Mutex<Vec<&'static str>>,
    /// Layouts the user took out of the list while the program runs: macOS no longer selects them, and they type nothing.
    gone: Mutex<Vec<&'static str>>,
    current: Mutex<String>,
    /// A switch the system accepts but never confirms.
    switch_ignored: AtomicBool,
    posted: Mutex<Vec<NativeInput>>,
    /// How many events of a post the system takes; None for all.
    take: Mutex<Option<usize>>,
    caps: AtomicBool,
    trusted: AtomicBool,
    window: AtomicU64,
    tap: Mutex<Option<TapListener>>,
    tap_stopped: (Mutex<bool>, Condvar),
    tap_error: Mutex<Option<MacBackendError>>,
    enabled: AtomicUsize,
    board: Board,
    /// How many more posts the system takes; None for all.
    fails_after: Mutex<Option<usize>>,
    refuses_switch: AtomicBool,
    no_board: AtomicBool,
    /// Runs once after the next post, as the tap's answer to a key posted again does.
    after_post: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    application: Mutex<String>,
}

impl FakeMac {
    fn new() -> Arc<FakeMac> {
        Arc::new(FakeMac {
            sources: vec![ABC.into(), RUSSIAN.into()],
            added: Mutex::new(Vec::new()),
            gone: Mutex::new(Vec::new()),
            current: Mutex::new(ABC.into()),
            switch_ignored: AtomicBool::new(false),
            posted: Mutex::new(Vec::new()),
            take: Mutex::new(None),
            caps: AtomicBool::new(false),
            trusted: AtomicBool::new(true),
            window: AtomicU64::new(10),
            tap: Mutex::new(None),
            tap_stopped: (Mutex::new(false), Condvar::new()),
            tap_error: Mutex::new(None),
            enabled: AtomicUsize::new(0),
            board: Board { complete: true, ..Board::default() },
            fails_after: Mutex::new(None),
            refuses_switch: AtomicBool::new(false),
            no_board: AtomicBool::new(false),
            after_post: Mutex::new(None),
            application: Mutex::new("TextEdit".to_owned()),
        })
    }

    fn posted(&self) -> Vec<NativeInput> {
        self.posted.lock().unwrap().clone()
    }
}

impl MacAPI for FakeMac {
    fn input_sources(&self) -> Result<Vec<String>, MacBackendError> {
        let gone = self.gone.lock().unwrap().clone();
        let added = self.added.lock().unwrap().iter().map(|source| (*source).to_owned()).collect::<Vec<_>>();
        Ok(self.sources.iter().cloned().chain(added).filter(|source| !gone.contains(&source.as_str())).collect())
    }
    fn current_input_source(&self) -> String {
        self.current.lock().unwrap().clone()
    }
    fn select_input_source(&self, identifier: &str) -> bool {
        // `TISSelectInputSource`: "the input source must be enabled".
        if self.refuses_switch.load(Ordering::SeqCst) || self.gone.lock().unwrap().contains(&identifier) {
            return false;
        }
        if !self.switch_ignored.load(Ordering::SeqCst) {
            *self.current.lock().unwrap() = identifier.to_owned();
        }
        true
    }
    fn translate_key(&self, keycode: u32, state: u32, source: &str) -> String {
        if self.gone.lock().unwrap().contains(&source) {
            return String::new();
        }
        let shifted = state & SHIFT_MASK != 0;
        let letter = match (keycode, source) {
            (0x31, _) => " ",
            (KEY_SEVEN, _) if !shifted => "7",
            (KEY_SEVEN, RUSSIAN) => ".",
            (KEY_SEVEN, _) => "&",
            (KEY_PERIOD, ABC) if !shifted => ".",
            (KEY_Z, ABC | BRITISH) => "z",
            (KEY_Z, GERMAN) => "y",
            (KEY_Q, ABC | BRITISH | GERMAN) => "q",
            (KEY_B, ABC | BRITISH | GERMAN) => "b",
            (KEY_Z, RUSSIAN | RUSSIAN_PC | UKRAINIAN) => "я",
            (KEY_Q, RUSSIAN | RUSSIAN_PC | UKRAINIAN) => "й",
            (KEY_B, RUSSIAN | RUSSIAN_PC) => "и",
            (KEY_B, UKRAINIAN) => "і",
            (KEY_BACKSLASH, RUSSIAN) => "ё",
            _ => return String::new(),
        };
        if state & (SHIFT_MASK | LOCK_MASK) != 0 { letter.to_uppercase() } else { letter.to_owned() }
    }
    fn post_inputs(&self, inputs: &[NativeInput]) -> usize {
        if let Some(left) = self.fails_after.lock().unwrap().as_mut() {
            if *left == 0 {
                return 0;
            }
            *left -= 1;
        }
        let count = self.take.lock().unwrap().map_or(inputs.len(), |limit| limit.min(inputs.len()));
        self.posted.lock().unwrap().extend_from_slice(&inputs[..count]);
        let after = self.after_post.lock().unwrap().take();
        if let Some(after) = after {
            after();
        }
        count
    }
    fn active_application(&self) -> String {
        self.application.lock().unwrap().clone()
    }
    fn front_window(&self) -> (i64, i32) {
        let window = self.window.load(Ordering::SeqCst).bits::<i64>();
        (window, if window == 99 { 4242 } else { 1 })
    }
    fn current_process_id(&self) -> i32 {
        4242
    }
    fn input_anchor(&self) -> Option<ScreenAnchor> {
        None
    }
    fn caps_lock_enabled(&self) -> bool {
        self.caps.load(Ordering::SeqCst)
    }
    fn accessibility_trusted(&self, _prompt: bool) -> bool {
        self.trusted.load(Ordering::SeqCst)
    }
    fn open_accessibility_settings(&self) -> bool {
        true
    }
    fn layout_follows_window(&self) -> bool {
        false
    }
    fn run_event_tap(&self, listener: TapListener, ready: TapReady) -> Result<(), MacBackendError> {
        if let Some(error) = self.tap_error.lock().unwrap().clone() {
            return Err(error);
        }
        *self.tap.lock().unwrap() = Some(listener);
        ready();
        let (flag, signal) = &self.tap_stopped;
        let mut stopped = flag.lock().unwrap();
        while !*stopped {
            stopped = signal.wait(stopped).unwrap();
        }
        Ok(())
    }
    fn enable_event_tap(&self) {
        self.enabled.fetch_add(1, Ordering::SeqCst);
    }
    fn stop_event_tap(&self) {
        *self.tap_stopped.0.lock().unwrap() = true;
        self.tap_stopped.1.notify_all();
    }
    fn pasteboard(&self) -> Option<&dyn MacPasteboardAPI> {
        if self.no_board.load(Ordering::SeqCst) {
            return None;
        }
        Some(&self.board)
    }
}

/// A clock that moves only when slept on.
#[derive(Default)]
struct StepClock(Mutex<f64>);

impl Clock for StepClock {
    fn monotonic(&self) -> f64 {
        *self.0.lock().unwrap()
    }
    fn sleep(&self, seconds: f64) {
        *self.0.lock().unwrap() += seconds;
    }
}

fn backend(api: &Arc<FakeMac>) -> MacBackend {
    let parts = BackendParts { clock: Arc::new(StepClock::default()), ..BackendParts::default() };
    MacBackend::with_parts(api.clone(), parts)
}

fn collector() -> (KeyListener, Arc<Mutex<Vec<KeyEvent>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    (Arc::new(move |event| sink.lock().unwrap().push(event)), events)
}

fn native(pressed: bool, keycode: u32) -> NativeKeyEvent {
    NativeKeyEvent { pressed, keycode, timestamp: 5, ..NativeKeyEvent::default() }
}

/// A key as the tap sees it with modifiers held: each event carries them in its flags, a modifier's own press too.
fn flagged(pressed: bool, keycode: u32, flags: u64) -> NativeKeyEvent {
    NativeKeyEvent { flags, ..native(pressed, keycode) }
}

/// A stroke of the engine: the key, its characters in both layouts, and the layout it was typed in.
fn stroke(keycode: u32, group: i32, state: u32) -> KeyEvent {
    let (english, russian) = match keycode {
        KEY_Z => ("z", "я"),
        KEY_Q => ("q", "й"),
        KEY_SEVEN => ("&", "."),
        KEY_BACKSLASH => ("\\", "ё"),
        _ => (" ", " "),
    };
    let cased = |text: &str| if state & SHIFT_MASK != 0 { text.to_uppercase() } else { text.to_owned() };
    let characters = vec![cased(english), cased(russian)];
    KeyEvent {
        pressed: true,
        keycode,
        key_name: english.to_owned(),
        character: characters[group.to::<usize>()].clone(),
        characters,
        group,
        state,
        ..KeyEvent::default()
    }
}

fn injection(strokes: &[KeyEvent], target_group: i32) -> Injection<'_> {
    Injection { strokes, target_group, boundary: None, source_group: None, late: &[], trailing: &[], kept_tail: 0, erased: None, mode: "boundary" }
}

#[test]
fn a_modifier_is_down_by_its_own_side_bit_where_the_event_has_one() {
    let both_shifts = EVENT_FLAG_DEVICE_LEFT_SHIFT_BIT | EVENT_FLAG_DEVICE_RIGHT_SHIFT_BIT;
    assert!(modifier_pressed(MAC_VK_SHIFT, both_shifts));
    // The left Shift went up while the right one is held: the shared bit is still set, the left bit is not.
    assert!(!modifier_pressed(MAC_VK_SHIFT, EVENT_FLAG_SHIFT | EVENT_FLAG_DEVICE_RIGHT_SHIFT_BIT));
    assert!(modifier_pressed(MAC_VK_RIGHT_SHIFT, EVENT_FLAG_SHIFT | EVENT_FLAG_DEVICE_RIGHT_SHIFT_BIT));
    // No side bits at all: the shared bit decides.
    assert!(modifier_pressed(MAC_VK_COMMAND, EVENT_FLAG_COMMAND));
    assert!(!modifier_pressed(MAC_VK_COMMAND, 0));
    // Caps Lock is never a held key, whatever its flag says.
    assert!(!modifier_pressed(MAC_VK_CAPS_LOCK, crate::constants::EVENT_FLAG_ALPHA_SHIFT));
}

const EVENT_FLAG_DEVICE_LEFT_SHIFT_BIT: u64 = EVENT_FLAG_DEVICE_LEFT_SHIFT;
const EVENT_FLAG_DEVICE_RIGHT_SHIFT_BIT: u64 = crate::constants::EVENT_FLAG_DEVICE_RIGHT_SHIFT;

#[test]
fn the_layouts_are_chosen_by_what_a_key_types() {
    let translate = |_: u32, _: u32, source: &str| match source {
        "us" | "british" => "q".to_owned(),
        "ru-win" => "й".to_owned(),
        _ => String::new(),
    };
    let sources: Vec<String> = ["emoji", "british", "us", "ru-win", "british"].iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(select_source_pair(&sources, &translate), Ok(("british".to_owned(), "ru-win".to_owned())));
    // A key that types something of neither alphabet chooses nothing, and a second English layout is no Russian one.
    let others = |_: u32, _: u32, source: &str| match source {
        "greek" => "\u{3b1}".to_owned(),
        "digit" => "1".to_owned(),
        "ru-other" => "ц".to_owned(),
        other => translate(0, 0, other),
    };
    let mixed: Vec<String> = ["greek", "digit", "us", "british", "ru-win", "ru-other"].iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(select_source_pair(&mixed, &others), Ok(("us".to_owned(), "ru-win".to_owned())));
    let no_russian: Vec<String> = vec!["us".to_owned()];
    assert!(select_source_pair(&no_russian, &translate).is_err());
    assert!(select_source_pair(&["ru-win".to_owned()], &translate).is_err());
}

/// Q types й in the Ukrainian layout and a Latin letter in the German one: listed first, they were taken for the pair, and
/// `ghbdtn` was typed again with the Ukrainian letters. Neither is, where a layout with the letters in their places stands
/// beside it; alone, it is still better than none.
#[test]
fn a_neighbour_of_the_english_and_the_russian_layout_is_not_taken_for_it() {
    let api = FakeMac::new();
    let translate = |keycode: u32, state: u32, source: &str| api.translate_key(keycode, state, source);
    let named = |sources: &[&str]| select_source_pair(&sources.iter().map(|source| (*source).to_owned()).collect::<Vec<_>>(), &translate);
    let pair = |english: &str, russian: &str| Ok((english.to_owned(), russian.to_owned()));
    assert_eq!(named(&[ABC, UKRAINIAN, RUSSIAN]), pair(ABC, RUSSIAN));
    assert_eq!(named(&[GERMAN, UKRAINIAN, RUSSIAN_PC, BRITISH]), pair(BRITISH, RUSSIAN_PC));
    assert_eq!(named(&[GERMAN, UKRAINIAN]), pair(GERMAN, UKRAINIAN));
}

/// A third layout has no language model: the engine leaves its words as typed when it is told of none (-1). A second
/// layout of English or of Russian types the same letters, and is that layout.
#[test]
fn a_layout_beside_the_pair_is_of_no_group_unless_it_types_the_same_letters() {
    let mut api = FakeMac::new();
    Arc::get_mut(&mut api).unwrap().sources = [ABC, RUSSIAN, BRITISH, RUSSIAN_PC, UKRAINIAN, GERMAN].map(str::to_owned).to_vec();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    // Asked twice: the second answer is the one remembered.
    for (source, group) in [(ABC, 0), (RUSSIAN, 1), (BRITISH, 0), (RUSSIAN_PC, 1), (UKRAINIAN, -1), (UKRAINIAN, -1), (GERMAN, -1), ("com.apple.inputmethod.SCIM", -1), ("", -1)] {
        source.clone_into(&mut api.current.lock().unwrap());
        assert_eq!(backend.current_group(), Ok(group), "{source}");
        assert!(!backend.handle_native(native(true, KEY_B)));
        assert_eq!(events.lock().unwrap().last().map(|event| event.group), Some(group), "{source}");
    }
}

/// A layout of the pair taken out of the list while the program runs, the Russian one put away for Russian – PC: macOS
/// selects no layout that is not enabled (`TISSelectInputSource`), the pair was named once at the start, and every word
/// typed after that kept its English letters, as typed, until a restart.
#[test]
fn a_layout_of_the_pair_replaced_while_the_program_runs_is_found_again() {
    let api = FakeMac::new();
    let typed = backend(&api);
    let (listener, events) = collector();
    typed.set_listener(Some(listener));
    assert_eq!(typed.sources(), Ok((ABC.to_owned(), RUSSIAN.to_owned())));
    api.added.lock().unwrap().push(RUSSIAN_PC);
    api.gone.lock().unwrap().push(RUSSIAN);
    // Typed on in English: a word converted goes to the Russian layout there is now.
    assert_eq!(typed.switch_group(1), Ok(()));
    assert_eq!(*api.current.lock().unwrap(), RUSSIAN_PC);
    assert_eq!(typed.current_group(), Ok(1));
    assert!(!typed.handle_native(native(true, KEY_B)));
    assert_eq!(events.lock().unwrap().last().map(|event| event.characters.clone()), Some(vec!["b".to_owned(), "и".to_owned()]));
    // Picked by the user before any word: the same.
    let api = FakeMac::new();
    let picked = backend(&api);
    picked.set_listener(Some(collector().0));
    assert_eq!(picked.current_group(), Ok(0));
    api.added.lock().unwrap().push(RUSSIAN_PC);
    api.gone.lock().unwrap().push(RUSSIAN);
    RUSSIAN_PC.clone_into(&mut api.current.lock().unwrap());
    assert_eq!(picked.current_group(), Ok(1));
    assert_eq!(picked.sources(), Ok((ABC.to_owned(), RUSSIAN_PC.to_owned())));
    assert_eq!((picked.switch_group(0), picked.switch_group(1)), (Ok(()), Ok(())));
    assert_eq!(*api.current.lock().unwrap(), RUSSIAN_PC);
    // The English one the same way.
    api.added.lock().unwrap().push(BRITISH);
    api.gone.lock().unwrap().push(ABC);
    BRITISH.clone_into(&mut api.current.lock().unwrap());
    assert_eq!(picked.current_group(), Ok(0));
    // Taken away with none in its place: the pair known stands, and the switch fails as it did.
    api.gone.lock().unwrap().push(RUSSIAN_PC);
    assert!(picked.switch_group(1).is_err());
    assert_eq!(picked.sources(), Ok((BRITISH.to_owned(), RUSSIAN_PC.to_owned())));
    // One macOS refuses all the same is an error, the pair there is now remembered.
    let api = FakeMac::new();
    let refused = backend(&api);
    assert_eq!(refused.sources(), Ok((ABC.to_owned(), RUSSIAN.to_owned())));
    api.added.lock().unwrap().push(RUSSIAN_PC);
    api.gone.lock().unwrap().push(RUSSIAN);
    api.refuses_switch.store(true, Ordering::SeqCst);
    assert!(refused.switch_group(1).is_err());
    assert_eq!(refused.sources(), Ok((ABC.to_owned(), RUSSIAN_PC.to_owned())));
}

#[test]
fn keys_are_named_by_position_then_by_their_english_letter() {
    assert_eq!(key_name(MAC_VK_RETURN, ""), "Return");
    assert_eq!(key_name(MAC_VK_RIGHT_OPTION, "x"), "Alt_R");
    assert_eq!(key_name(KEY_Z, "Z"), "z");
    assert_eq!(key_name(0x2B, ","), "VK_2B");
    assert_eq!(key_name(0x7F, ""), "VK_7F");
    assert_eq!(key_name(0x2B, "я"), "VK_2B");
    // The function keys by their own names, as on the other systems: `F13` in a hotkey is this key.
    assert_eq!((key_name(MAC_VK_F1, ""), key_name(MAC_VK_F13, ""), key_name(MAC_VK_F20, "")), ("F1".to_owned(), "F13".to_owned(), "F20".to_owned()));
    assert!(key_name_exists("f13") && key_name_exists("k") && key_name_exists("7") && key_name_exists("page_up") && key_name_exists("vk_2b"));
    assert!(!key_name_exists("левый ctrl") && !key_name_exists("pause") && !key_name_exists("я") && !key_name_exists("kk"));
    assert!(!key_name_exists("vk_zz") && !key_name_exists("vk_2") && !key_name_exists("-") && !key_name_exists(""));
}

#[test]
fn the_probe_reports_the_permission_before_anything_else() {
    let api = FakeMac::new();
    api.trusted.store(false, Ordering::SeqCst);
    let probe = backend(&api).probe();
    assert!(!probe.available);
    assert_eq!((probe.error.as_str(), probe.current_group), (PERMISSION_MISSING_MESSAGE, -1));
    api.trusted.store(true, Ordering::SeqCst);
    *api.current.lock().unwrap() = RUSSIAN.to_owned();
    let probe = backend(&api).probe();
    assert!(probe.available);
    assert_eq!((probe.xkb_version.as_str(), probe.current_group, probe.record_version.as_str()), (format!("{ABC},{RUSSIAN}").as_str(), 1, "CGEventTap"));
}

#[test]
fn a_key_reaches_the_engine_with_both_layouts_and_the_modifiers_held() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    assert!(!backend.handle_native(flagged(true, MAC_VK_SHIFT, EVENT_FLAG_SHIFT)));
    assert!(!backend.handle_native(flagged(true, KEY_Z, EVENT_FLAG_SHIFT)));
    let events = events.lock().unwrap();
    let key = &events[1];
    assert_eq!((key.key_name.as_str(), key.character.as_str(), key.group), ("z", "Z", 0));
    assert_eq!(key.characters, vec!["Z".to_owned(), "Я".to_owned()]);
    assert_eq!(key.state, SHIFT_MASK);
    assert!(!key.synthetic);
}

/// The press a letter nobody pressed is typed with is the one the tap would tell of. Another layout of the same letters in
/// front stays through a correction, and where the letter is on another key there, as `ё` is in `Russian – PC`, none is
/// named.
#[test]
fn a_letter_names_the_press_that_types_it() {
    let api = FakeMac::new();
    let subject = backend(&api);
    let (listener, events) = collector();
    subject.set_listener(Some(listener));
    for (letter, group, front, keycode, flags) in [('ё', 1, RUSSIAN, KEY_BACKSLASH, 0), ('z', 0, ABC, KEY_Z, 0), ('Я', 1, RUSSIAN, KEY_Z, EVENT_FLAG_SHIFT)] {
        front.clone_into(&mut api.current.lock().unwrap());
        assert!(!subject.handle_native(flagged(true, keycode, flags)));
        let pressed = events.lock().unwrap().last().unwrap().clone();
        assert_eq!(subject.letter_key(group, letter), Some(KeyEvent { timestamp: 0, window: 0, ..pressed }));
    }
    // Asked with the English layout in front: the correction switches to the Russian one of the pair.
    ABC.clone_into(&mut api.current.lock().unwrap());
    assert!(subject.letter_key(1, 'ё').is_some());
    api.added.lock().unwrap().push(RUSSIAN_PC);
    RUSSIAN_PC.clone_into(&mut api.current.lock().unwrap());
    assert!(subject.letter_key(1, 'ё').is_none() && subject.letter_key(1, 'я').is_some());
    // A letter no key types, a group of no layout, and no Russian layout at all.
    assert_eq!((subject.letter_key(1, 'ъ'), subject.letter_key(2, 'ё')), (None, None));
    let api = FakeMac::new();
    api.gone.lock().unwrap().push(RUSSIAN);
    assert_eq!(backend(&api).letter_key(1, 'ё'), None);
}

#[test]
fn a_name_does_not_follow_the_modifiers() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    let _ = backend.handle_native(flagged(true, MAC_VK_CONTROL, EVENT_FLAG_CONTROL));
    let _ = backend.handle_native(flagged(true, KEY_Z, EVENT_FLAG_CONTROL));
    assert_eq!(events.lock().unwrap()[1].key_name, "z");
}

#[test]
fn the_state_carries_caps_lock_and_the_modifiers_of_the_event() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    let state = |event| {
        assert!(!backend.handle_native(event));
        events.lock().unwrap().last().unwrap().state
    };
    api.caps.store(true, Ordering::SeqCst);
    assert_eq!(state(flagged(true, MAC_VK_OPTION, EVENT_FLAG_ALTERNATE)), LOCK_MASK | ALT_MASK);
    assert_eq!(state(flagged(true, MAC_VK_RIGHT_COMMAND, EVENT_FLAG_ALTERNATE | EVENT_FLAG_COMMAND)), LOCK_MASK | ALT_MASK | SUPER_MASK);
    assert_eq!(state(flagged(false, MAC_VK_OPTION, EVENT_FLAG_COMMAND)), LOCK_MASK | SUPER_MASK);
    assert_eq!(state(native(false, MAC_VK_RIGHT_COMMAND)), LOCK_MASK);
}

/// macOS shows the tap no key while a password is typed, and a Command let go of there never came up by the count of the
/// keys seen: every letter after it passed for a shortcut, until Command was pressed again.
#[test]
fn a_modifier_let_go_of_where_the_tap_does_not_see_is_not_held() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    assert!(!backend.handle_native(flagged(true, MAC_VK_COMMAND, EVENT_FLAG_COMMAND)));
    assert!(!backend.handle_native(native(true, KEY_Z)));
    let events = events.lock().unwrap();
    assert_eq!((events[1].state, events[1].character.as_str()), (0, "z"));
}

/// A clipboard manager pastes with V flagged with Command and no Command key: no letter of the word typed before it.
#[test]
fn a_shortcut_another_program_posts_is_known_by_its_flags() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    assert!(!backend.handle_native(flagged(true, MAC_VK_ANSI_V, EVENT_FLAG_COMMAND)));
    assert_eq!(events.lock().unwrap()[0].state, SUPER_MASK);
}

#[test]
fn a_pointer_press_is_an_event_of_its_own() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    assert!(!backend.handle_native(NativeKeyEvent { pointer: true, pressed: true, timestamp: 9, ..NativeKeyEvent::default() }));
    let events = events.lock().unwrap();
    assert_eq!((events[0].key_name.as_str(), events[0].group, events[0].timestamp), ("Pointer", POINTER_EVENT_GROUP, 9));
    assert_eq!(backend.inner.pointer_epoch.load(Ordering::SeqCst), 1);
}

#[test]
fn a_scroll_is_reported_as_a_turn_and_moves_no_pointer_epoch() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let scroll = NativeKeyEvent { event_type: EVENT_SCROLL_WHEEL, timestamp: 9, ..NativeKeyEvent::default() };
    // No listener yet: the turn goes nowhere.
    assert!(!backend.handle_native(scroll));
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    assert!(!backend.handle_native(scroll));
    let events = events.lock().unwrap();
    assert_eq!((events[0].key_name.as_str(), events[0].pressed, events[0].group, events[0].timestamp), ("Wheel", false, POINTER_EVENT_GROUP, 9));
    assert_eq!(backend.inner.pointer_epoch.load(Ordering::SeqCst), 0);
}

#[test]
fn a_tap_the_system_switched_off_is_switched_on_again() {
    let api = FakeMac::new();
    let backend = backend(&api);
    assert!(backend.take_hook_gap().is_none());
    let swallowed = backend.handle_native(NativeKeyEvent { event_type: EVENT_TAP_DISABLED_BY_TIMEOUT, ..NativeKeyEvent::default() });
    assert!(!swallowed);
    assert_eq!((api.enabled.load(Ordering::SeqCst), backend.tap_revivals()), (1, 1));
    // The keys typed until then passed it by, and the engine is told once.
    assert!(backend.take_hook_gap().is_some() && backend.take_hook_gap().is_none());
}

#[test]
fn a_filtered_key_is_withheld_and_so_is_its_release() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    backend.set_key_filter(Some(Arc::new(|event: &KeyEvent| if event.keycode == KEY_Z { KeyDisposition::Consume } else { KeyDisposition::Pass })));
    assert!(backend.handle_native(native(true, KEY_Z)));
    // The auto-repeat is withheld too, and the engine hears of it once.
    assert!(backend.handle_native(NativeKeyEvent { repeat: true, ..native(true, KEY_Z) }));
    assert!(backend.handle_native(native(false, KEY_Z)));
    assert!(!backend.handle_native(native(false, KEY_Z)));
    assert!(!backend.handle_native(native(true, KEY_Q)));
    assert_eq!(events.lock().unwrap().len(), 4);
}

/// The release of a withheld key goes unseen while the tap is switched off or a password is typed. The next press of the
/// key is a press: taken for a repeat, it was lost, an Enter that did nothing.
#[test]
fn a_withheld_key_pressed_again_after_a_release_nobody_saw_is_a_new_press() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    let answer = Arc::new(Mutex::new(KeyDisposition::Consume));
    let said = answer.clone();
    backend.set_key_filter(Some(Arc::new(move |_: &KeyEvent| *said.lock().unwrap())));
    assert!(backend.handle_native(native(true, KEY_Z)));
    let _ = backend.handle_native(NativeKeyEvent { event_type: EVENT_TAP_DISABLED_BY_TIMEOUT, ..NativeKeyEvent::default() });
    *answer.lock().unwrap() = KeyDisposition::Pass;
    assert!(!backend.handle_native(native(true, KEY_Z)));
    assert!(!backend.handle_native(native(false, KEY_Z)));
    assert_eq!(events.lock().unwrap().len(), 3);
    // An Enter waiting for its correction: a repeat of it is part of it, a new press follows it.
    *answer.lock().unwrap() = KeyDisposition::Defer;
    assert!(backend.handle_native(native(true, MAC_VK_RETURN)));
    assert!(backend.handle_native(NativeKeyEvent { repeat: true, ..native(true, MAC_VK_RETURN) }));
    assert!(lock(&backend.inner.hold).held.is_empty());
    assert!(backend.handle_native(native(true, MAC_VK_RETURN)));
    assert_eq!(lock(&backend.inner.hold).held.len(), 1);
}

/// A press names the window in front as the tap answers it, as `focused_window` names it. A release, one of KeySwitch's
/// own keys, a click and a turn of the wheel name none.
#[test]
fn a_press_names_the_window_in_front() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    let last = || events.lock().unwrap().last().cloned().unwrap();
    assert!(!backend.handle_native(native(true, KEY_Z)));
    assert_eq!((last().window, backend.focused_window().unwrap().window), (10, 10));
    api.window.store(99, Ordering::SeqCst);
    assert!(!backend.handle_native(native(false, KEY_Z)));
    assert_eq!(last().window, 0);
    assert!(!backend.handle_native(native(true, KEY_Z)));
    assert_eq!(last().window, 99);
    assert!(!backend.handle_native(NativeKeyEvent { injected: true, ..native(true, KEY_Z) }));
    assert!(last().synthetic && last().window == 0);
    assert!(!backend.handle_native(NativeKeyEvent { pointer: true, ..native(true, 0) }));
    assert_eq!((last().key_name.as_str(), last().window), (POINTER_KEY_NAME, 0));
    assert!(!backend.handle_native(NativeKeyEvent { event_type: EVENT_SCROLL_WHEEL, ..native(false, 0) }));
    assert_eq!(last().window, 0);
}

#[test]
fn the_backends_own_keys_are_never_filtered() {
    let api = FakeMac::new();
    let backend = backend(&api);
    backend.set_key_filter(Some(Arc::new(|_: &KeyEvent| KeyDisposition::Consume)));
    assert!(!backend.handle_native(NativeKeyEvent { injected: true, ..native(true, KEY_Z) }));
}

#[test]
fn keys_typed_during_a_correction_are_held_and_posted_again_as_replays() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    backend.hold_input();
    assert!(backend.handle_native(native(true, KEY_Q)));
    assert!(backend.handle_native(native(false, KEY_Q)));
    assert!(events.lock().unwrap().is_empty());
    assert_eq!(backend.release_input(), Ok(2));
    assert_eq!(api.posted(), vec![again(true, KEY_Q, 0), again(false, KEY_Q, 0)]);
    // Released: the next key goes through.
    assert!(!backend.handle_native(native(true, KEY_Q)));
}

/// A key kept back, posted again with the flags it came with.
fn again(pressed: bool, keycode: u32, flags: u64) -> NativeInput {
    NativeInput { replayed: true, own_flags: Some(flags), ..NativeInput::new(pressed, keycode) }
}

/// A modifier posted on its own does not reach the keys after it, so a capital typed during a correction came out small,
/// and Command+S typed `s` into the text. Each key goes out with its own flags, and with no others: not with those of a
/// key posted before it.
#[test]
fn keys_typed_during_a_correction_go_out_with_the_modifiers_they_were_typed_with() {
    let api = FakeMac::new();
    let backend = backend(&api);
    backend.hold_input();
    let command = EVENT_FLAG_COMMAND | EVENT_FLAG_DEVICE_LEFT_COMMAND;
    let typed = [
        flagged(true, MAC_VK_SHIFT, EVENT_FLAG_SHIFT),
        flagged(true, KEY_Q, EVENT_FLAG_SHIFT),
        flagged(false, KEY_Q, EVENT_FLAG_SHIFT),
        native(false, MAC_VK_SHIFT),
        flagged(true, MAC_VK_COMMAND, command),
        flagged(true, KEY_Z, command),
        NativeKeyEvent { repeat: true, ..flagged(true, KEY_Z, command) },
        flagged(false, KEY_Z, command),
        native(false, MAC_VK_COMMAND),
    ];
    for event in typed {
        assert!(backend.handle_native(event));
    }
    assert_eq!(backend.release_input(), Ok(9));
    let posted = api.posted();
    let flags: Vec<u64> = posted.iter().map(|input| input.flags(EVENT_FLAG_SECONDARY_FN)).collect();
    assert_eq!(flags, typed.map(|event| event.flags));
    assert_eq!(posted.iter().map(|input| (input.keycode, input.pressed, input.repeat)).collect::<Vec<_>>(), typed.map(|event| (event.keycode, event.pressed, event.repeat)));
}

#[test]
fn a_replayed_key_is_never_held() {
    let api = FakeMac::new();
    let backend = backend(&api);
    backend.hold_input();
    assert!(!backend.handle_native(NativeKeyEvent { replayed: true, ..native(true, KEY_Q) }));
}

#[test]
fn a_failed_repost_still_ends_the_hold() {
    let api = FakeMac::new();
    let backend = backend(&api);
    backend.hold_input();
    let _ = backend.handle_native(native(true, KEY_Q));
    *api.take.lock().unwrap() = Some(0);
    assert!(backend.release_input().is_err());
    assert!(!backend.handle_native(native(true, KEY_Q)));
}

#[test]
fn a_withheld_enter_is_delivered_once_and_the_text_behind_it_follows() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    backend.set_key_filter(Some(Arc::new(|event: &KeyEvent| if event.keycode == MAC_VK_RETURN { KeyDisposition::Defer } else { KeyDisposition::Pass })));
    assert!(backend.handle_native(native(true, MAC_VK_RETURN)));
    assert!(events.lock().unwrap()[0].deferred);
    // Typed while the Enter waits: held, not lost.
    assert!(backend.handle_native(native(true, KEY_Z)));
    assert_eq!(backend.release_input(), Ok(0));
    assert_eq!(backend.complete_action(true), Ok(COMPLETED_ACTION_EVENT_COUNT));
    assert_eq!(
        api.posted(),
        vec![
            NativeInput::new(true, MAC_VK_RETURN),
            NativeInput::new(false, MAC_VK_RETURN),
            again(true, KEY_Z, 0),
        ]
    );
}

/// Command+Enter sends where Enter breaks the line: a withheld Enter goes flagged with every modifier it was pressed with.
/// One let go of by then is posted down before it and up after it, as a shortcut's Command is; one still held is down for
/// the window already, and is not posted again, or its key-up would let it go under the user's finger.
#[test]
fn a_withheld_enter_goes_with_the_modifiers_it_was_pressed_with() {
    let api = FakeMac::new();
    let backend = backend(&api);
    assert_eq!(backend.kept_enter_modifiers(), CONTROL_MASK | SHIFT_MASK | SUPER_MASK);
    let (listener, events) = collector();
    backend.set_listener(Some(listener));
    backend.set_key_filter(Some(Arc::new(|event: &KeyEvent| if event.keycode == MAC_VK_RETURN { KeyDisposition::Defer } else { KeyDisposition::Pass })));
    let mut held = 0;
    for (modifier, flag) in [(MAC_VK_CONTROL, EVENT_FLAG_CONTROL), (MAC_VK_SHIFT, EVENT_FLAG_SHIFT), (MAC_VK_COMMAND, EVENT_FLAG_COMMAND)] {
        held |= flag;
        assert!(!backend.handle_native(flagged(true, modifier, held)));
    }
    assert!(backend.handle_native(flagged(true, MAC_VK_RETURN, held)));
    assert!(events.lock().unwrap().last().is_some_and(|event| event.deferred && event.state == CONTROL_MASK | SHIFT_MASK | SUPER_MASK));
    assert!(backend.handle_native(native(false, MAC_VK_RETURN)));
    // Control and Command come up before the word is corrected, Shift stays down.
    assert!(!backend.handle_native(native(false, MAC_VK_COMMAND)));
    assert!(!backend.handle_native(native(false, MAC_VK_CONTROL)));
    assert_eq!(backend.complete_action(true), Ok(COMPLETED_ACTION_EVENT_COUNT + 4));
    let enter = |pressed| NativeInput { shift: true, command: true, control: true, ..NativeInput::new(pressed, MAC_VK_RETURN) };
    assert_eq!(
        api.posted(),
        vec![
            NativeInput::new(true, MAC_VK_CONTROL),
            NativeInput::new(true, MAC_VK_COMMAND),
            enter(true),
            enter(false),
            NativeInput::new(false, MAC_VK_COMMAND),
            NativeInput::new(false, MAC_VK_CONTROL),
        ]
    );
    // Not delivered, it posts nothing at all.
    assert!(backend.handle_native(flagged(true, MAC_VK_RETURN, EVENT_FLAG_SHIFT)));
    assert_eq!(backend.complete_action(false), Ok(0));
    assert_eq!(api.posted().len(), 6);
}

/// Shift+Enter, and the capital of the next line typed with the same Shift before the Enter went on: the letter is kept
/// back with the Enter, and the Shift's key-up goes to the window at once. Posted again after it without the Shift flag,
/// the letter came out small; it goes flagged with Shift, and a key typed after the Shift came up does not.
#[test]
fn keys_kept_back_under_the_shift_of_an_enter_are_posted_with_it() {
    let api = FakeMac::new();
    let backend = backend(&api);
    backend.set_key_filter(Some(Arc::new(|event: &KeyEvent| if event.keycode == MAC_VK_RETURN { KeyDisposition::Defer } else { KeyDisposition::Pass })));
    assert!(!backend.handle_native(flagged(true, MAC_VK_SHIFT, EVENT_FLAG_SHIFT)));
    assert!(backend.handle_native(flagged(true, MAC_VK_RETURN, EVENT_FLAG_SHIFT)));
    assert!(backend.handle_native(flagged(false, MAC_VK_RETURN, EVENT_FLAG_SHIFT)));
    assert!(backend.handle_native(flagged(true, KEY_Z, EVENT_FLAG_SHIFT)));
    assert!(backend.handle_native(flagged(false, KEY_Z, EVENT_FLAG_SHIFT)));
    assert!(!backend.handle_native(native(false, MAC_VK_SHIFT)));
    assert!(backend.handle_native(native(true, KEY_Q)));
    assert_eq!(backend.complete_action(true), Ok(COMPLETED_ACTION_EVENT_COUNT + 2));
    assert_eq!(
        // The Enter goes between the Shift posted down and up again (four events), then the keys kept back.
        api.posted()[4..],
        [again(true, KEY_Z, EVENT_FLAG_SHIFT), again(false, KEY_Z, EVENT_FLAG_SHIFT), again(true, KEY_Q, 0)]
    );
}

/// A paste the engine asks for is kept back as Command+Enter is (`kept_paste_chords`: Command+V and Command+Shift+V), and
/// goes flagged with Command once the quote is written back; Command, let go of by then, is posted around it.
#[test]
fn a_withheld_paste_goes_with_its_command() {
    let api = FakeMac::new();
    let backend = backend(&api);
    assert_eq!(backend.kept_paste_chords(), [(SUPER_MASK, "v"), (SUPER_MASK | SHIFT_MASK, "v")]);
    backend.set_key_filter(Some(Arc::new(|event: &KeyEvent| if event.keycode == MAC_VK_ANSI_V { KeyDisposition::Defer } else { KeyDisposition::Pass })));
    assert!(!backend.handle_native(flagged(true, MAC_VK_COMMAND, EVENT_FLAG_COMMAND)));
    assert!(backend.handle_native(flagged(true, MAC_VK_ANSI_V, EVENT_FLAG_COMMAND)));
    assert!(backend.handle_native(native(false, MAC_VK_ANSI_V)));
    assert!(!backend.handle_native(native(false, MAC_VK_COMMAND)));
    assert_eq!(backend.complete_action(true), Ok(COMPLETED_ACTION_EVENT_COUNT + 2));
    let v = |pressed| NativeInput { command: true, ..NativeInput::new(pressed, MAC_VK_ANSI_V) };
    assert_eq!(api.posted(), vec![NativeInput::new(true, MAC_VK_COMMAND), v(true), v(false), NativeInput::new(false, MAC_VK_COMMAND)]);
}

#[test]
fn a_withheld_enter_is_dropped_when_the_place_of_input_changed() {
    let api = FakeMac::new();
    let backend = backend(&api);
    backend.set_key_filter(Some(Arc::new(|event: &KeyEvent| if event.keycode == MAC_VK_RETURN { KeyDisposition::Defer } else { KeyDisposition::Pass })));
    let _ = backend.handle_native(native(true, MAC_VK_RETURN));
    api.window.store(11, Ordering::SeqCst);
    assert!(backend.complete_action(true).is_err());
    assert!(api.posted().is_empty());
    // Forgotten: the keyboard is free again.
    assert!(!backend.handle_native(native(true, KEY_Q)));
}

#[test]
fn a_correction_deletes_the_word_switches_the_layout_and_types_it_again() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let strokes = [stroke(KEY_Z, 0, 0), stroke(KEY_Q, 0, 0)];
    let boundary = stroke(0x31, 0, 0);
    let held = backend.inject_correction(Injection { boundary: Some(&boundary), ..injection(&strokes, 1) });
    assert_eq!(held, Ok(0));
    assert_eq!(api.current_input_source(), RUSSIAN);
    let posted = api.posted();
    let keys: Vec<(bool, u32)> = posted.iter().map(|input| (input.pressed, input.keycode)).collect();
    // Three backspaces (two letters and the boundary), the two letters, the boundary.
    let expected: Vec<(bool, u32)> = [MAC_VK_BACKSPACE; 3]
        .iter()
        .flat_map(|key| [(true, *key), (false, *key)])
        .chain([(true, KEY_Z), (false, KEY_Z), (true, KEY_Q), (false, KEY_Q), (true, 0x31), (false, 0x31)])
        .collect();
    assert_eq!(keys, expected);
    assert!(posted.iter().all(|input| !input.replayed));
}

#[test]
fn a_capital_is_typed_with_the_shift_flag_on_the_key_itself() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let strokes = [stroke(KEY_Z, 0, SHIFT_MASK)];
    backend.inject_correction(injection(&strokes, 1)).unwrap();
    let posted = api.posted();
    let tail = &posted[2..];
    assert_eq!(
        tail,
        &[
            NativeInput::new(true, MAC_VK_SHIFT),
            NativeInput { shift: true, text: Some('Я'), ..NativeInput::new(true, KEY_Z) },
            NativeInput { shift: true, text: Some('Я'), ..NativeInput::new(false, KEY_Z) },
            NativeInput::new(false, MAC_VK_SHIFT),
        ]
    );
}

/// A Shift let go of here would be the user's own for the program: the capital goes out with the flag alone.
#[test]
fn a_capital_typed_under_the_users_shift_takes_no_shift_of_its_own() {
    for held in [MAC_VK_SHIFT, MAC_VK_RIGHT_SHIFT] {
        let api = FakeMac::new();
        let backend = backend(&api);
        lock(&backend.inner.tap).pressed.push(held);
        backend.inject_correction(injection(&[stroke(KEY_Z, 0, SHIFT_MASK)], 1)).unwrap();
        let capital = |pressed| NativeInput { shift: true, text: Some('Я'), ..NativeInput::new(pressed, KEY_Z) };
        assert_eq!(api.posted()[2..], [capital(true), capital(false)]);
    }
}

#[test]
fn a_key_of_no_printed_character_goes_out_as_a_key_alone() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let strokes = [stroke(KEY_Z, 0, 0)];
    let typed = |characters: &str| {
        api.posted.lock().unwrap().clear();
        let boundary = KeyEvent { character: characters.to_owned(), characters: vec![characters.to_owned(); 2], ..stroke(MAC_VK_RETURN, 1, 0) };
        backend.inject_correction(Injection { boundary: Some(&boundary), ..injection(&strokes, 1) }).unwrap();
        api.posted().last().map(|input| (input.keycode, input.text))
    };
    assert_eq!(typed("\r"), Some((MAC_VK_RETURN, None)));
    assert_eq!(typed("ab"), Some((MAC_VK_RETURN, None)));
    assert_eq!(typed(""), Some((MAC_VK_RETURN, None)));
}

#[test]
fn caps_lock_flips_what_the_shift_means_for_a_letter() {
    let api = FakeMac::new();
    api.caps.store(true, Ordering::SeqCst);
    let backend = backend(&api);
    // Typed with Caps Lock off and no Shift: with it on, the same key needs Shift to stay lower case... and a stroke that
    // was typed under Caps Lock needs none.
    let lower = stroke(KEY_Z, 0, 0);
    let under_caps = stroke(KEY_Z, 0, LOCK_MASK);
    let strokes = [lower, under_caps];
    backend.inject_correction(injection(&strokes, 1)).unwrap();
    let shifts: Vec<bool> = api.posted()[4..].iter().filter(|input| input.keycode == KEY_Z && input.pressed).map(|input| input.shift).collect();
    assert_eq!(shifts, vec![true, false]);
}

#[test]
fn a_typo_correction_erases_the_length_it_names() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let strokes = [stroke(KEY_Z, 0, 0)];
    backend.inject_correction(Injection { erased: Some(3), ..injection(&strokes, 0) }).unwrap();
    let backspaces = api.posted().iter().filter(|input| input.keycode == MAC_VK_BACKSPACE && input.pressed).count();
    assert_eq!(backspaces, 3);
}

#[test]
fn keys_typed_after_the_word_are_typed_again_as_the_users_own() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let strokes = [stroke(KEY_Z, 0, 0)];
    let late = [stroke(KEY_Q, 0, 0)];
    backend.inject_correction(Injection { late: &late, ..injection(&strokes, 1) }).unwrap();
    let posted = api.posted();
    let last = posted.last().unwrap();
    assert_eq!((last.keycode, last.replayed), (KEY_Q, true));
    let backspaces = posted.iter().filter(|input| input.keycode == MAC_VK_BACKSPACE && input.pressed).count();
    assert_eq!(backspaces, 2);
}

/// The full stop typed again after an English word goes by its key of the English layout, which stays on; a sign that layout has on no
/// key is typed in its own.
#[test]
fn a_sign_goes_by_the_key_of_the_layout_that_is_on() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let typed = |sign: KeyEvent| {
        api.posted.lock().unwrap().clear();
        let signs = [sign, stroke(0x31, 1, 0)];
        backend.inject_correction(Injection { source_group: Some(0), trailing: &signs, mode: "sign", ..injection(&[], 0) }).unwrap();
        assert_eq!(api.current_input_source(), ABC);
        api.posted().iter().filter(|input| input.pressed && ![MAC_VK_BACKSPACE, MAC_VK_SHIFT].contains(&input.keycode)).map(|input| (input.keycode, input.shift)).collect::<Vec<(u32, bool)>>()
    };
    assert_eq!(typed(stroke(KEY_SEVEN, 1, SHIFT_MASK)), [(KEY_PERIOD, false), (0x31, false)]);
    assert_eq!(typed(stroke(KEY_BACKSLASH, 1, 0)), [(KEY_BACKSLASH, false), (0x31, false)]);
    // What is no single character has no key to look for.
    assert_eq!(typed(KeyEvent { character: "..".to_owned(), ..stroke(KEY_SEVEN, 1, SHIFT_MASK) }), [(KEY_SEVEN, true), (0x31, false)]);
}

#[test]
fn a_kept_word_is_typed_in_its_own_layout_and_the_layout_stays_there() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let strokes = [stroke(KEY_Z, 0, 0), stroke(KEY_Q, 0, 0)];
    backend.inject_correction(Injection { kept_tail: 1, source_group: Some(0), ..injection(&strokes, 1) }).unwrap();
    assert_eq!(api.current_input_source(), ABC);
    // Each key goes out with the character it is typed for, whichever layout the program has heard of.
    let typed: Vec<char> = api.posted().iter().filter(|input| input.pressed).filter_map(|input| input.text).collect();
    assert_eq!(typed, ['я', 'q']);
    let mut bad = injection(&strokes, 1);
    bad.kept_tail = 1;
    assert!(backend.inject_correction(bad).is_err());
}

#[test]
fn bad_arguments_change_nothing() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let strokes = [stroke(KEY_Z, 0, 0)];
    assert!(backend.inject_correction(injection(&strokes, 5)).is_err());
    assert!(backend.inject_correction(Injection { source_group: Some(7), ..injection(&strokes, 1) }).is_err());
    assert!(api.posted().is_empty());
}

#[test]
fn a_post_the_system_cut_short_is_an_error_naming_the_count() {
    let api = FakeMac::new();
    let backend = backend(&api);
    *api.take.lock().unwrap() = Some(1);
    let strokes = [stroke(KEY_Z, 0, 0)];
    let error = backend.inject_correction(injection(&strokes, 1)).unwrap_err();
    assert!(error.to_string().starts_with("macOS приняла 1 из "), "{error}");
}

#[test]
fn a_layout_the_system_never_confirms_is_reported_as_unconfirmed() {
    let api = FakeMac::new();
    api.switch_ignored.store(true, Ordering::SeqCst);
    let backend = backend(&api);
    let strokes = [stroke(KEY_Z, 0, 0)];
    let error = backend.inject_correction(injection(&strokes, 1)).unwrap_err();
    assert!(matches!(error, BackendError::LayoutSwitchUnconfirmed { group: 1, .. }), "{error:?}");
    assert!(api.posted().is_empty());
}

#[test]
fn the_place_of_input_must_not_change_between_the_hold_and_the_replacement() {
    let api = FakeMac::new();
    let backend = backend(&api);
    backend.hold_input();
    api.window.store(11, Ordering::SeqCst);
    let strokes = [stroke(KEY_Z, 0, 0)];
    let error = backend.inject_correction(injection(&strokes, 0)).unwrap_err();
    assert_eq!(error.to_string(), "Место ввода изменилось до замены; текст не изменён");
    // The hold ended with the failed correction.
    assert!(!backend.handle_native(native(true, KEY_Q)));
}

#[test]
fn the_group_follows_the_current_input_source() {
    let api = FakeMac::new();
    let backend = backend(&api);
    assert_eq!(backend.current_group(), Ok(0));
    backend.switch_group(1).unwrap();
    assert_eq!(backend.current_group(), Ok(1));
    *api.current.lock().unwrap() = "com.apple.keylayout.Other".to_owned();
    assert_eq!(backend.current_group(), Ok(-1));
    assert!(backend.switch_group(2).is_err());
}

#[test]
fn the_focused_window_knows_whether_it_is_ours() {
    let api = FakeMac::new();
    let backend = backend(&api);
    assert_eq!(backend.focused_window(), Some(FocusInfo { window: 10, own: false, isolated_layout: false }));
    api.window.store(99, Ordering::SeqCst);
    assert!(backend.focused_window().unwrap().own);
    api.window.store(0, Ordering::SeqCst);
    assert_eq!(backend.focused_window(), None);
}

#[test]
fn the_tap_starts_delivers_and_stops() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, events) = collector();
    let watched = Arc::new(Mutex::new(Vec::new()));
    let watching = watched.clone();
    backend.watch_keys(Arc::new(move |event| watching.lock().unwrap().push(event.clone())));
    backend.start(listener).unwrap();
    assert!(backend.running());
    let tap = api.tap.lock().unwrap().clone().unwrap();
    assert!(!tap(native(true, KEY_Q)));
    assert_eq!(events.lock().unwrap().len(), 1);
    assert_eq!(*watched.lock().unwrap(), *events.lock().unwrap(), "the watcher hears what the engine does");
    backend.stop();
    assert!(!backend.running());
}

#[test]
fn a_tap_that_cannot_start_is_an_error_and_not_running() {
    let api = FakeMac::new();
    *api.tap_error.lock().unwrap() = Some(failed("macOS отказала в перехвате клавиатуры"));
    let backend = backend(&api);
    let (listener, _events) = collector();
    assert_eq!(backend.start(listener), Err(failed("macOS отказала в перехвате клавиатуры")));
    assert!(!backend.running());
}

#[test]
fn the_permission_is_asked_for_and_its_pane_opened_while_it_is_missing() {
    let api = FakeMac::new();
    api.trusted.store(false, Ordering::SeqCst);
    let backend = backend(&api);
    assert!(!backend.permission_granted());
    assert!(!backend.request_permission());
    assert!(backend.open_permission_settings());
    api.trusted.store(true, Ordering::SeqCst);
    assert!(backend.request_permission());
}

/// A selection the test scripts: what `replace` answers and what the keyboard then sees.
struct FakeSelection {
    replace: Mutex<Option<Result<SelectionAfter, SelectionError>>>,
    caret: Option<(i64, i64)>,
}

impl SelectionAccess for FakeSelection {
    fn read(&self) -> Result<Option<ReportedSelection>, SelectionError> {
        Ok(Some(ReportedSelection { selected: selected(), whole_field: true }))
    }
    fn selected_range(&self, _selected: &str) -> Result<Option<(i64, i64)>, SelectionError> {
        Ok(Some((0, 6)))
    }
    fn caret_range(&self) -> Option<(i64, i64)> {
        self.caret
    }
    fn replace(&self, _selected: &str, _replacement: &str) -> Result<SelectionAfter, SelectionError> {
        self.replace.lock().unwrap().take().unwrap()
    }
}

fn selecting(api: &Arc<FakeMac>, replace: Result<SelectionAfter, SelectionError>, caret: Option<(i64, i64)>) -> MacBackend {
    let cell = Mutex::new(Some((replace, caret)));
    let factory: SelectionAccessFactory = Box::new(move || {
        let (replace, caret) = cell.lock().unwrap().take().unwrap();
        Box::new(FakeSelection { replace: Mutex::new(Some(replace)), caret })
    });
    let parts = BackendParts { clock: Arc::new(StepClock::default()), selection_access_factory: factory, ..BackendParts::default() };
    MacBackend::with_parts(api.clone(), parts)
}

fn selected() -> SelectedText {
    SelectedText { text: "ghbdtn".to_owned(), source: "ax".to_owned() }
}

#[test]
fn a_selection_the_field_keeps_selected_needs_no_keys() {
    let api = FakeMac::new();
    let backend = selecting(&api, Ok(SelectionAfter::Kept), None);
    assert_eq!(backend.read_selection("TextEdit", 10).unwrap().text, "ghbdtn");
    assert_eq!(backend.replace_selection(&selected(), "привет", Some(1)), Ok(true));
    assert!(api.posted().is_empty());
    assert_eq!(api.current_input_source(), RUSSIAN);
}

#[test]
fn a_caret_left_after_the_replacement_is_selected_back_with_shift_and_left() {
    let api = FakeMac::new();
    let backend = selecting(&api, Ok(SelectionAfter::CaretAfter), None);
    assert_eq!(backend.replace_selection(&selected(), "ab", None), Ok(true));
    let posted = api.posted();
    assert_eq!(posted.len(), 2 + 4);
    assert_eq!((posted[0], posted[5]), (NativeInput::new(true, MAC_VK_SHIFT), NativeInput::new(false, MAC_VK_SHIFT)));
    assert!(posted[1..5].iter().all(|input| input.keycode == MAC_VK_LEFT_ARROW && input.shift));
}

#[test]
fn a_modifier_let_go_after_an_arrow_takes_no_fn_along() {
    let arrow = EVENT_FLAG_SECONDARY_FN | EVENT_FLAG_NUMERIC_PAD;
    // The release was made while the arrow's Fn was still among the flags of the session.
    assert_eq!(NativeInput::new(false, MAC_VK_SHIFT).flags(arrow | EVENT_FLAG_COMMAND), EVENT_FLAG_COMMAND);
    assert_eq!(NativeInput::new(false, MAC_VK_COMMAND).flags(arrow), 0);
    // The arrow itself keeps its own, and every key the flags of Shift and Command it goes out with.
    let back = NativeInput { shift: true, ..NativeInput::new(false, MAC_VK_LEFT_ARROW) };
    assert_eq!(back.flags(arrow), arrow | EVENT_FLAG_SHIFT | EVENT_FLAG_DEVICE_LEFT_SHIFT);
    assert_eq!(NativeInput::new(true, MAC_VK_SHIFT).flags(arrow), arrow);
    assert_eq!(command_chord(MAC_VK_ANSI_V)[1].flags(0), EVENT_FLAG_COMMAND | EVENT_FLAG_DEVICE_LEFT_COMMAND);
    // A kept Return let go with Control held goes out with the flags of Control.
    let chord = NativeInput { control: true, ..NativeInput::new(true, MAC_VK_RETURN) };
    assert_eq!(chord.flags(0), EVENT_FLAG_CONTROL | EVENT_FLAG_DEVICE_LEFT_CONTROL);
}

#[test]
fn a_replacement_that_cannot_be_counted_in_steps_is_left_unselected() {
    let api = FakeMac::new();
    let backend = selecting(&api, Ok(SelectionAfter::CaretAfter), None);
    assert_eq!(backend.replace_selection(&selected(), "a😀", None), Ok(false));
    assert!(api.posted().is_empty());
}

#[test]
fn a_field_that_cannot_be_written_gets_a_paste_and_gives_the_pasteboard_back() {
    let api = FakeMac::new();
    let refusal = Err(SelectionError::Refused(SelectionRefused::new(RefusalReason::NotSettable)));
    let backend = selecting(&api, refusal, Some((0, 0)));
    assert_eq!(backend.replace_selection(&selected(), "привет", None), Ok(false));
    assert_eq!(
        api.posted(),
        vec![
            NativeInput::new(true, MAC_VK_COMMAND),
            NativeInput { command: true, ..NativeInput::new(true, MAC_VK_ANSI_V) },
            NativeInput { command: true, ..NativeInput::new(false, MAC_VK_ANSI_V) },
            NativeInput::new(false, MAC_VK_COMMAND),
        ]
    );
    assert_eq!(*api.board.text.lock().unwrap(), "привет");
    assert_eq!(api.board.contents.lock().unwrap().as_ref().unwrap().items[0][0].1, b"mine".to_vec());
}

#[test]
fn a_pasteboard_that_cannot_be_given_back_is_not_borrowed() {
    let api = FakeMac::new();
    let mut fake = Arc::try_unwrap(api).ok().unwrap();
    fake.board.complete = false;
    let api = Arc::new(fake);
    let refusal = Err(SelectionError::Refused(SelectionRefused::new(RefusalReason::NotSettable)));
    let backend = selecting(&api, refusal, None);
    assert_eq!(backend.replace_selection(&selected(), "x", None), Err(refused(RefusalReason::ClipboardUnrestorable)));
    assert!(api.posted().is_empty());
}

#[test]
fn other_refusals_pass_through_untouched() {
    let api = FakeMac::new();
    let backend = selecting(&api, Err(refused(RefusalReason::FocusChanged)), None);
    assert_eq!(backend.replace_selection(&selected(), "x", None), Err(refused(RefusalReason::FocusChanged)));
}

/// A field that takes the writing of its selection and shows the old one at first: the new one after `late` looks, or never.
struct LateField {
    late: Option<usize>,
    looks: AtomicUsize,
}

impl SelectionAccess for LateField {
    fn read(&self) -> Result<Option<ReportedSelection>, SelectionError> {
        Ok(Some(ReportedSelection { selected: selected(), whole_field: false }))
    }
    fn selected_range(&self, _selected: &str) -> Result<Option<(i64, i64)>, SelectionError> {
        let looked = self.looks.fetch_add(1, Ordering::SeqCst);
        if self.late.is_some_and(|late| looked >= late) { Err(refused(RefusalReason::FocusChanged)) } else { Ok(Some((0, 6))) }
    }
    fn caret_range(&self) -> Option<(i64, i64)> {
        Some((2, 0))
    }
    fn replace(&self, _selected: &str, _replacement: &str) -> Result<SelectionAfter, SelectionError> {
        Ok(SelectionAfter::Unchanged)
    }
}

#[test]
fn a_field_that_only_says_it_was_written_gets_a_paste() {
    // Chrome never changes the field; another program is given a moment. Then the caret after the text is selected back.
    for (late, pasted, reselected) in [(None, true, true), (Some(3), false, true), (Some(0), false, false)] {
        let api = FakeMac::new();
        let factory: SelectionAccessFactory = Box::new(move || Box::new(LateField { late, looks: AtomicUsize::new(0) }));
        let parts = BackendParts { clock: Arc::new(StepClock::default()), selection_access_factory: factory, ..BackendParts::default() };
        let backend = MacBackend::with_parts(api.clone(), parts);
        assert_eq!(backend.replace_selection(&selected(), "ab", None), Ok(reselected), "{late:?}");
        assert_eq!(api.posted().starts_with(&paste_keys()), pasted, "{late:?}");
        assert_eq!(*api.board.text.lock().unwrap(), if pasted { "ab" } else { "" }, "{late:?}");
    }
}

/// A backend over a program whose accessibility tree is off, as Chrome's and VS Code's are: nothing is named as in focus.
fn untold(api: &Arc<FakeMac>) -> MacBackend {
    struct NoTree;
    impl SelectionAccess for NoTree {
        fn read(&self) -> Result<Option<ReportedSelection>, SelectionError> {
            Ok(None)
        }
        fn selected_range(&self, _selected: &str) -> Result<Option<(i64, i64)>, SelectionError> {
            Err(refused(RefusalReason::FocusChanged))
        }
        fn caret_range(&self) -> Option<(i64, i64)> {
            None
        }
        fn replace(&self, _selected: &str, _replacement: &str) -> Result<SelectionAfter, SelectionError> {
            Err(refused(RefusalReason::FocusChanged))
        }
    }
    let factory: SelectionAccessFactory = Box::new(|| Box::new(NoTree));
    let parts = BackendParts { clock: Arc::new(StepClock::default()), selection_access_factory: factory, ..BackendParts::default() };
    MacBackend::with_parts(api.clone(), parts)
}

/// The program's answer to Cmd+C: `text` on the pasteboard, with data of other types beside it.
fn copies(api: &Arc<FakeMac>, text: &str, other: Vec<(&'static str, Vec<u8>)>) {
    let (mac, text) = (api.clone(), text.to_owned());
    *api.after_post.lock().unwrap() = Some(Box::new(move || {
        *mac.board.plain.lock().unwrap() = text;
        *mac.board.other.lock().unwrap() = other;
        *mac.board.changes.lock().unwrap() += 1;
    }));
}

#[test]
fn a_selection_the_program_does_not_tell_is_copied_and_pasted_over() {
    let api = FakeMac::new();
    let backend = untold(&api);
    copies(&api, "ghbdtn", Vec::new());
    let selected = backend.read_selection("Google Chrome", 10).unwrap();
    assert_eq!((selected.text.as_str(), selected.source.as_str()), ("ghbdtn", "clipboard"));
    assert_eq!(api.posted(), command_chord(MAC_VK_ANSI_C));
    // The user's own pasteboard is back, after the copy and after the paste.
    assert_eq!(api.board.contents.lock().unwrap().take(), Some(mine()));
    api.posted.lock().unwrap().clear();
    assert_eq!(backend.replace_selection(&selected, "при", Some(1)), Ok(true));
    assert_eq!(*api.board.text.lock().unwrap(), "при");
    assert_eq!(api.board.contents.lock().unwrap().take(), Some(mine()));
    // Pasted, then selected back: Shift held over one Left for each character.
    let posted = api.posted();
    assert_eq!(posted[..4], paste_keys());
    assert_eq!(posted.len(), 4 + 2 + 3 * 2);
    assert_eq!(api.current_input_source(), RUSSIAN);
}

#[test]
fn a_copy_that_is_no_selected_text_is_refused_and_the_pasteboard_comes_back() {
    let marked = |text: &str| vec![(CHROMIUM_CUSTOM_DATA_TYPE, text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>())];
    let cases = [
        // VS Code copies the whole line of the caret when nothing is selected, and says so beside it.
        ("ghbdtn vbh\n", marked("vscode-editor-data{\"version\":1,\"isFromEmptySelection\":true,\"mode\":\"plaintext\"}"), Some(RefusalReason::NoSelection)),
        ("ghbdtn", marked("vscode-editor-data{\"version\":1,\"isFromEmptySelection\":false,\"mode\":\"plaintext\"}"), None),
        ("notes.txt", vec![(FILE_URL_TYPE, b"file:///notes.txt".to_vec())], Some(RefusalReason::Unsupported)),
        // A picture has no text.
        ("", Vec::new(), Some(RefusalReason::NoSelection)),
    ];
    for (text, other, reason) in cases {
        let api = FakeMac::new();
        let backend = untold(&api);
        copies(&api, text, other);
        let answer = backend.read_selection("Code", 10);
        assert_eq!(answer.err(), reason.map(refused), "{text:?}");
        assert_eq!(api.board.contents.lock().unwrap().take(), Some(mine()), "{text:?}");
    }
    let api = FakeMac::new();
    let backend = untold(&api);
    copies(&api, &"я".repeat(SELECTION_COMMAND_MAX_CHARACTERS * 2 + 3), Vec::new());
    assert_eq!(backend.read_selection("Code", 10), Err(refused(RefusalReason::TooLong)));
}

#[test]
fn a_reported_selection_is_what_the_accessibility_tree_says_and_nothing_is_copied() {
    let api = FakeMac::new();
    let reported = selecting(&api, Ok(SelectionAfter::Unchanged), None).read_reported_selection("TextEdit", 10).unwrap();
    assert_eq!((reported.selected, reported.whole_field), (selected(), true));
    // Chrome, Firefox and VS Code tell nothing until their tree is on: the selection is unknown, and Cmd+C is not pressed.
    copies(&api, "ghbdtn", Vec::new());
    assert_eq!(untold(&api).read_reported_selection("Code", 10), Err(refused(RefusalReason::Unsupported)));
    assert_eq!(untold(&api).read_reported_selection("Terminal", 10), Err(refused(RefusalReason::Terminal)));
    assert!(api.posted().is_empty());
    assert!(api.board.contents.lock().unwrap().is_none());
}

#[test]
fn a_copy_is_not_asked_for_where_it_could_do_harm_and_says_what_went_wrong() {
    // Nothing was copied: the pasteboard is untouched, and so it stays.
    let api = FakeMac::new();
    assert_eq!(untold(&api).read_selection("Code", 10), Err(refused(RefusalReason::NoSelection)));
    assert!(api.board.contents.lock().unwrap().is_none());
    // A terminal's selection is of text already printed.
    for terminal in ["Terminal", "Терминал", "iTerm2"] {
        assert_eq!(untold(&api).read_selection(terminal, 10), Err(refused(RefusalReason::Terminal)));
    }
    // No pasteboard; one that cannot be put back; a main thread that does not answer; a window that changed.
    let api = FakeMac::new();
    api.no_board.store(true, Ordering::SeqCst);
    assert_eq!(untold(&api).read_selection("Code", 10), Err(refused(RefusalReason::Unsupported)));
    let api = FakeMac::new();
    *api.board.snapshot.lock().unwrap() = Some(PasteboardContents { complete: false, ..mine() });
    assert_eq!(untold(&api).read_selection("Code", 10), Err(refused(RefusalReason::ClipboardUnrestorable)));
    let api = FakeMac::new();
    *api.board.changes.lock().unwrap() = -1;
    assert_eq!(untold(&api).read_selection("Code", 10), Err(refused(RefusalReason::ClipboardBusy)));
    let api = FakeMac::new();
    let backend = untold(&api);
    backend.hold_input();
    api.window.store(11, Ordering::SeqCst);
    assert_eq!(backend.read_selection("Code", 10), Err(refused(RefusalReason::FocusChanged)));
    let _ = backend.release_input();
    assert!(api.posted().is_empty());
    // The keys did not go; the pasteboard could not be put back.
    let api = FakeMac::new();
    *api.take.lock().unwrap() = Some(0);
    assert!(matches!(untold(&api).read_selection("Code", 10), Err(SelectionError::Failed(_))));
    let api = FakeMac::new();
    copies(&api, "ghbdtn", Vec::new());
    api.board.no_write.store(true, Ordering::SeqCst);
    assert_eq!(untold(&api).read_selection("Code", 10), Err(failed("Буфер обмена не удалось вернуть: в нём осталось скопированное выделение").into()));
}

#[test]
fn the_real_clock_moves_and_sleeps() {
    let clock = SystemClock::default();
    let first = clock.monotonic();
    clock.sleep(0.001);
    assert!(clock.monotonic() > first);
}

#[test]
fn a_mac_answers_for_itself() {
    let api = FakeMac::new();
    let mac = backend(&api);
    assert!(mac.swallows_hotkeys());
    assert!(mac.supports_selection());
    assert_eq!(mac.active_application(), api.active_application());
    let _ = mac.input_anchor();
    assert!(!mac.restore_window(None));
    assert!(!mac.keep_window_inactive(1));
    assert!(mac.sources().is_ok());
    let dynamic: Arc<dyn MacAPI> = api;
    assert!(MacBackend::new(Some(dynamic)).is_ok());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn without_the_system_access_nothing_can_be_read_of_a_selection() {
    use crate::macos_context::{AccessibilityAPI as _, SelectionAccessibilityAPI as _};
    let access = default_selection_access();
    assert_eq!(access.read(), Ok(None));
    assert!(access.selected_range("a").is_err());
    assert!(access.replace("a", "b").is_err());
    assert_eq!(access.caret_range(), None);
    let none = NoAccessibility;
    assert_eq!(none.focused_element(), 0);
    assert_eq!(none.string_attribute(0, "x"), None);
    assert_eq!(none.range_attribute(0, "x"), None);
    none.release(0);
    assert!(!none.attribute_settable(0, "x"));
    assert!(!none.set_string_attribute(0, "x", "y"));
}

/// A small generator with a fixed start: the walk is the same on every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit.to::<u64>()).to::<usize>()
    }
    fn of<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
    fn one_in(&mut self, odds: usize) -> bool {
        self.below(odds) == 0
    }
}

const WALK_KEYS: [u32; 12] = [KEY_Z, KEY_Q, MAC_VK_SHIFT, MAC_VK_CONTROL, MAC_VK_COMMAND, MAC_VK_OPTION, MAC_VK_CAPS_LOCK, 36, 48, 51, 49, 999];

fn walk_stroke(dice: &mut Dice) -> KeyEvent {
    let code = *dice.of(&[KEY_Z, KEY_Q, 49]);
    let mut made = stroke(code, *dice.of(&[0, 1]), *dice.of(&[0, 0, SHIFT_MASK]));
    made.group = *dice.of(&[0, 0, 1, 1, 1, -1, 5]);
    made
}

#[test]
fn a_long_walk_through_the_backend_stops_nowhere() {
    for seed in 1..=300_u64 {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ seed.wrapping_mul(0xbf58_476d_1ce4_e5b9));
        let api = FakeMac::new();
        let mac = backend(&api);
        for _ in 0..60 {
            let code = *dice.of(&WALK_KEYS);
            match dice.below(30) {
                0..=11 => {
                    let _ = mac.handle_native(native(true, code));
                    let _ = mac.handle_native(native(false, code));
                }
                12..=14 => {
                    let _ = mac.handle_native(native(true, code));
                }
                15 => {
                    let _ = mac.handle_native(NativeKeyEvent { injected: true, ..native(dice.one_in(2), code) });
                }
                16 => {
                    let _ = mac.handle_native(NativeKeyEvent { replayed: true, ..native(dice.one_in(2), code) });
                }
                17 => {
                    let _ = mac.handle_native(NativeKeyEvent { pointer: true, ..native(true, 0) });
                }
                18..=19 => mac.hold_input(),
                20 => {
                    let _ = mac.release_input();
                }
                21 => {
                    let _ = mac.complete_action(dice.one_in(2));
                }
                22 => {
                    let strokes: Vec<KeyEvent> = (0..dice.below(4)).map(|_| walk_stroke(&mut dice)).collect();
                    let trailing: Vec<KeyEvent> = (0..dice.below(2)).map(|_| walk_stroke(&mut dice)).collect();
                    let late: Vec<KeyEvent> = (0..dice.below(2)).map(|_| walk_stroke(&mut dice)).collect();
                    let boundary = dice.one_in(2).then(|| walk_stroke(&mut dice));
                    let _ = mac.inject_correction(Injection {
                        strokes: &strokes,
                        target_group: *dice.of(&[0, 1, -1, 7]),
                        boundary: boundary.as_ref(),
                        source_group: *dice.of(&[None, None, Some(0), Some(1), Some(-1), Some(9)]),
                        late: &late,
                        trailing: &trailing,
                        kept_tail: *dice.of(&[0, 0, 1, 9]),
                        erased: *dice.of(&[None, None, Some(1)]),
                        mode: "boundary",
                    });
                }
                23 => match dice.below(4) {
                    0 => mac.set_key_filter(Some(Arc::new(|event: &KeyEvent| if event.key_name == " " { KeyDisposition::Defer } else { KeyDisposition::Pass }))),
                    1 => mac.set_key_filter(Some(Arc::new(|_: &KeyEvent| KeyDisposition::Consume))),
                    2 => mac.set_key_filter(Some(Arc::new(|_: &KeyEvent| KeyDisposition::Defer))),
                    _ => mac.set_key_filter(None),
                },
                24 => api.window.store(*dice.of(&[0, 1, 2]), Ordering::SeqCst),
                25 => api.caps.store(dice.one_in(2), Ordering::SeqCst),
                26 => {
                    *api.take.lock().unwrap() = *dice.of(&[None, None, Some(0), Some(1)]);
                    api.switch_ignored.store(dice.one_in(40), Ordering::SeqCst);
                }
                27 => {
                    let _ = mac.switch_group(*dice.of(&[0, 1, -1, 9]));
                }
                _ => {
                    let _ = (mac.current_group(), mac.active_application(), mac.focused_window(), mac.probe(), mac.input_anchor());
                }
            }
        }
        let _ = mac.complete_action(false);
        let _ = mac.release_input();
    }
}

#[test]
fn starting_twice_is_starting_once_and_a_refused_thread_stops_it() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let (listener, _) = collector();
    backend.inner.running.store(true, Ordering::Release);
    assert_eq!(backend.start(listener), Ok(()));
    assert!(backend.inner.spawn_failed(&std::io::Error::other("no threads")).to_string().contains("no threads"));
    assert!(!backend.inner.running.load(Ordering::Acquire));
    api.refuses_switch.store(true, Ordering::SeqCst);
    assert!(backend.switch_group(1).is_err());
}

#[test]
fn the_stop_of_a_tap_that_never_had_a_thread_or_is_its_own_thread_waits_for_nothing() {
    let api = FakeMac::new();
    let backend = backend(&api);
    backend.inner.running.store(true, Ordering::Release);
    backend.stop();
    assert!(!backend.inner.running.load(Ordering::Acquire));
    let (finished_sender, finished) = mpsc::channel::<()>();
    backend.inner.running.store(true, Ordering::Release);
    *lock(&backend.inner.thread) = Some(TapThread { id: thread::current().id(), finished });
    backend.stop();
    drop(finished_sender);
}

#[test]
fn a_tap_switched_off_by_the_person_is_switched_on_again_too() {
    let api = FakeMac::new();
    let backend = backend(&api);
    let mut event = native(true, KEY_Z);
    event.event_type = EVENT_TAP_DISABLED_BY_USER_INPUT;
    assert!(!backend.handle_native(event));
    assert_eq!(api.enabled.load(Ordering::SeqCst), 1);
}

#[test]
fn with_no_layouts_a_key_passes() {
    let mut api = FakeMac::new();
    Arc::get_mut(&mut api).unwrap().sources = Vec::new();
    let backend = backend(&api);
    assert!(!backend.handle_native(native(true, KEY_Z)));
}

#[test]
fn a_second_enter_posted_again_lets_only_the_key_ups_before_it_through() {
    let api = FakeMac::new();
    let backend = backend(&api);
    {
        let mut hold = lock(&backend.inner.hold);
        hold.holding = true;
        hold.held.push_back(native(true, MAC_VK_RETURN));
        hold.held.push_back(native(true, KEY_Q));
        hold.held.push_back(native(false, KEY_Z));
    }
    // The tap answers the Enter posted again by holding it back, with `z` still down from before it.
    let inner = backend.inner.clone();
    *api.after_post.lock().unwrap() = Some(Box::new(move || {
        let mut hold = lock(&inner.hold);
        hold.deferred_action = Some(native(true, MAC_VK_RETURN));
        hold.action_prior_keys = vec![KEY_Z];
    }));
    assert_eq!(backend.release_input(), Ok(2));
    let posted: Vec<(bool, u32)> = api.posted().iter().map(|input| (input.pressed, input.keycode)).collect();
    assert_eq!(posted, [(true, MAC_VK_RETURN), (false, KEY_Z)]);
    let hold = lock(&backend.inner.hold);
    assert!(hold.holding);
    assert_eq!(hold.held.len(), 1);
}

#[test]
fn a_post_that_fails_at_any_step_of_a_correction_is_an_error_and_ends_the_hold() {
    let strokes = [stroke(KEY_Z, 0, 0), stroke(KEY_Z, 0, 0)];
    let late = [stroke(KEY_Q, 0, 0)];
    let boundary = stroke(KEY_Q, 0, 0);
    for fails_after in 0..8 {
        for (keep, with_boundary) in [(0, false), (1, false), (0, true)] {
            let api = FakeMac::new();
            let backend = backend(&api);
            let (listener, _) = collector();
            backend.set_listener(Some(listener));
            backend.hold_input();
            // A key held for later: its post is the last thing a correction does.
            assert!(backend.handle_native(native(true, KEY_Q)));
            *api.fails_after.lock().unwrap() = Some(fails_after);
            let answer = backend.inject_correction(Injection { late: &late, kept_tail: keep, boundary: with_boundary.then_some(&boundary), ..injection(&strokes, 1) });
            assert!(answer.is_ok() || fails_after < 8, "{fails_after} {keep} {with_boundary}");
            if fails_after == 0 {
                assert!(answer.is_err());
            }
            assert!(!lock(&backend.inner.hold).holding);
        }
    }
}

#[test]
fn a_selection_is_not_replaced_after_the_input_moved() {
    let api = FakeMac::new();
    let backend = selecting(&api, Ok(SelectionAfter::Kept), None);
    backend.hold_input();
    api.window.store(11, Ordering::SeqCst);
    assert_eq!(
        backend.replace_selection(&selected(), "привет", None),
        Err(SelectionError::Refused(SelectionRefused::new(RefusalReason::FocusChanged)))
    );
    let _ = backend.release_input();
}

#[test]
fn a_paste_says_what_kept_the_pasteboard_from_coming_back() {
    let refused_field = || Err(SelectionError::Refused(SelectionRefused::new(RefusalReason::NotSettable)));
    // No pasteboard at all.
    let api = FakeMac::new();
    api.no_board.store(true, Ordering::SeqCst);
    assert!(selecting(&api, refused_field(), Some((0, 0))).replace_selection(&selected(), "привет", None).is_err());
    // The system took no text.
    let api = FakeMac::new();
    api.board.no_put.store(true, Ordering::SeqCst);
    assert!(selecting(&api, refused_field(), Some((0, 0))).replace_selection(&selected(), "привет", None).is_err());
    assert!(api.posted().is_empty());
    // The keys did not go.
    let api = FakeMac::new();
    *api.take.lock().unwrap() = Some(0);
    assert!(selecting(&api, refused_field(), Some((0, 0))).replace_selection(&selected(), "привет", None).is_err());
    // Something else was copied meanwhile: that is the person's, and it stays.
    let api = FakeMac::new();
    api.board.moved.store(true, Ordering::SeqCst);
    assert!(selecting(&api, refused_field(), Some((0, 0))).replace_selection(&selected(), "привет", None).is_ok());
    assert!(api.board.contents.lock().unwrap().is_none());
    // It could not be put back.
    let api = FakeMac::new();
    api.board.no_write.store(true, Ordering::SeqCst);
    assert!(selecting(&api, refused_field(), Some((0, 0))).replace_selection(&selected(), "привет", None).is_err());
}

fn expansion<'a>(erase: usize, text: &'a str, boundary: Option<&'a KeyEvent>, late: &'a [KeyEvent]) -> TextExpansion<'a> {
    TextExpansion { erase, typed: "", text, boundary, late, paste: false }
}

fn backspaces(count: usize) -> Vec<NativeInput> {
    (0..count).flat_map(|_| [NativeInput::new(true, MAC_VK_BACKSPACE), NativeInput::new(false, MAC_VK_BACKSPACE)]).collect()
}

fn paste_keys() -> [NativeInput; 4] {
    [
        NativeInput::new(true, MAC_VK_COMMAND),
        NativeInput { command: true, ..NativeInput::new(true, MAC_VK_ANSI_V) },
        NativeInput { command: true, ..NativeInput::new(false, MAC_VK_ANSI_V) },
        NativeInput::new(false, MAC_VK_COMMAND),
    ]
}

fn mine() -> PasteboardContents {
    PasteboardContents { items: vec![vec![("public.utf8-plain-text".into(), b"mine".to_vec())]], complete: true, oversized: false }
}

fn not_put_in(message: &str) -> Result<i32, BackendError> {
    Err(BackendError::Refused(message.to_owned()))
}

#[test]
fn the_pasteboard_text_is_read_alone_whole_or_not_at_all() {
    let api = FakeMac::new();
    let subject = backend(&api);
    "при😀".clone_into(&mut api.board.plain.lock().unwrap());
    assert_eq!(subject.read_clipboard_text(4).as_deref(), Ok("при😀"));
    for longer in ["приве", "😀😀😀😀😀"] {
        longer.clone_into(&mut api.board.plain.lock().unwrap());
        assert_eq!(subject.read_clipboard_text(4), not_put_in("В буфере обмена больше 4 символов").map(|_| String::new()), "{longer}");
    }
    api.board.plain.lock().unwrap().clear();
    assert_eq!(subject.read_clipboard_text(4).as_deref(), Ok(""));
    // The snapshot a paste keeps is never read for it.
    assert!(api.board.contents.lock().unwrap().is_none());
    api.board.silent.store(true, Ordering::SeqCst);
    assert_eq!(subject.read_clipboard_text(4), Err(BackendError::Refused("Буфер обмена не ответил вовремя".to_owned())));
    api.no_board.store(true, Ordering::SeqCst);
    assert_eq!(subject.read_clipboard_text(4), Err(BackendError::Refused("Буфер обмена здесь не читается".to_owned())));
}

#[test]
fn the_text_the_boundary_and_the_late_keys_go_in_one_post_and_the_pasteboard_comes_back() {
    let api = FakeMac::new();
    let subject = backend(&api);
    let boundary = stroke(KEY_Q, 0, 0);
    let late = [stroke(KEY_Z, 0, 0)];
    assert_eq!(subject.inject_text_expansion(expansion(2, "Строка 1\nСтрока 2", Some(&boundary), &late)), Ok(0));
    let mut expected = backspaces(4);
    expected.extend(paste_keys());
    expected.extend([true, false].map(|pressed| NativeInput { text: Some('q'), ..NativeInput::new(pressed, KEY_Q) }));
    expected.extend([true, false].map(|pressed| NativeInput { replayed: true, text: Some('z'), ..NativeInput::new(pressed, KEY_Z) }));
    assert_eq!(api.posted(), expected);
    assert_eq!(*api.board.text.lock().unwrap(), "Строка 1\nСтрока 2");
    assert_eq!(*api.board.contents.lock().unwrap(), Some(mine()));

    // Copied meanwhile: the user's, and it stays.
    *api.board.contents.lock().unwrap() = None;
    api.board.moved.store(true, Ordering::SeqCst);
    assert_eq!(subject.inject_text_expansion(expansion(1, "x", None, &[])), Ok(0));
    assert!(api.board.contents.lock().unwrap().is_none());
    api.board.moved.store(false, Ordering::SeqCst);

    // One that cannot be given back leaves the text in place all the same.
    api.board.no_write.store(true, Ordering::SeqCst);
    assert_eq!(subject.inject_text_expansion(expansion(1, "x", None, &[])), Ok(0));
    api.board.no_write.store(false, Ordering::SeqCst);

    // A post that fails is the answer, and the pasteboard still comes back.
    *api.board.contents.lock().unwrap() = None;
    *api.fails_after.lock().unwrap() = Some(0);
    assert_eq!(subject.inject_text_expansion(expansion(1, "x", None, &[])), Err(failed("macOS приняла 0 из 6 событий ввода")));
    assert_eq!(*api.board.contents.lock().unwrap(), Some(mine()));
    *api.fails_after.lock().unwrap() = None;
}

#[test]
fn nothing_is_erased_where_the_text_cannot_go_in() {
    let api = FakeMac::new();
    let subject = backend(&api);
    "Terminal".clone_into(&mut api.application.lock().unwrap());
    assert_eq!(
        subject.inject_text_expansion(expansion(2, "a\nb", None, &[])),
        not_put_in("В окне терминала текст из нескольких строк не вставляется: строки выполнились бы как команды")
    );
    // A line goes into a terminal as anywhere.
    assert_eq!(subject.inject_text_expansion(expansion(1, "ab", None, &[])), Ok(0));
    api.posted.lock().unwrap().clear();
    *api.board.contents.lock().unwrap() = None;
    "TextEdit".clone_into(&mut api.application.lock().unwrap());

    api.no_board.store(true, Ordering::SeqCst);
    assert_eq!(subject.inject_text_expansion(expansion(1, "x", None, &[])), not_put_in("Буфер обмена недоступен"));
    api.no_board.store(false, Ordering::SeqCst);
    *api.board.snapshot.lock().unwrap() = Some(PasteboardContents { items: Vec::new(), complete: false, oversized: false });
    assert_eq!(
        subject.inject_text_expansion(expansion(1, "x", None, &[])),
        not_put_in("Буфер обмена не вернуть таким, как он есть, поэтому текст не вставлен")
    );
    // A pasteboard too large to keep says so, a line of text too: the status line tells what to do.
    *api.board.snapshot.lock().unwrap() = Some(PasteboardContents { items: Vec::new(), complete: false, oversized: true });
    assert_eq!(
        subject.inject_text_expansion(expansion(1, "x", None, &[])),
        not_put_in("В буфере обмена больше 64 МиБ, а текст сокращения вставляется через буфер, и такой буфер потом не вернуть: скопируйте что-нибудь поменьше")
    );
    *api.board.snapshot.lock().unwrap() = None;
    api.board.no_put.store(true, Ordering::SeqCst);
    assert_eq!(subject.inject_text_expansion(expansion(1, "x", None, &[])), not_put_in("macOS не положила текст в буфер обмена"));
    // The pasteboard was emptied for the text it did not take: it is given back.
    let refused = subject.inner.api.pasteboard().unwrap().read_pasteboard(0);
    assert_eq!(*api.board.contents.lock().unwrap(), Some(refused));
    *api.board.contents.lock().unwrap() = None;
    api.board.no_put.store(false, Ordering::SeqCst);
    subject.hold_input();
    api.window.store(77, Ordering::SeqCst);
    assert_eq!(subject.inject_text_expansion(expansion(1, "x", None, &[])), not_put_in("Место ввода изменилось до вставки"));
    assert!(api.posted().is_empty());
    assert!(api.board.contents.lock().unwrap().is_none(), "nothing was borrowed");
}
