//! The mouse pointer kept off the line typed on (`general.pointer_aside`): where the text typed comes to the pointer, the
//! pointer is moved up off it, so that the letters are seen.
//!
//! What is here asks no system anything: [`way_off`] says whether a pointer covers the line and where it goes, [`Watch`] when
//! to look and when to leave the pointer to the hand, and [`PointerAside`] runs both on a thread of its own. The keyboard
//! hook only counts a key ([`PointerAside::key`]); a field that is slow to say where its caret is holds up nobody.
//!
//! A platform gives a [`PointerDesktop`], whose coordinates are its own (pixels, or points on a Mac) with y growing down, and
//! moves the pointer in a way the engine does not take for a press of the mouse. Where a field does not say where its caret
//! is, nothing is moved: no guess is made.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use ks_backend::{KeyEvent, KeyListener};
use ks_backend::constants::{ALT_MASK, CONTROL_MASK, SUPER_MASK};
use ks_cast::To as _;
use ks_config::config::SettingsStore;
use ks_config::constants::{DEFAULT_POINTER_ASIDE, GENERAL_POINTER_ASIDE};
use ks_config::logsetup;
use ks_engine::Shared;
use ks_engine::constants::MILLISECONDS_PER_SECOND;

use crate::constants::{
    POINTER_ASK_FAR_SECONDS, POINTER_ASK_NEAR_SECONDS, POINTER_ASK_REST_FACTOR, POINTER_ASK_UNKNOWN_SECONDS, POINTER_CARET_MAX_SCREEN_PART,
    POINTER_ARROW_TO_BAR, POINTER_FAR_ACROSS_LINES, POINTER_FAR_DOWN_LINES, POINTER_GAP_LINES, POINTER_KEY_SETTLE_SECONDS, POINTER_LAST_LOOK_SECONDS, POINTER_SAME_LINE_PART,
    POINTER_SEEN_AHEAD_LINES, POINTER_SEEN_BEHIND_LINES, POINTER_STILL_SECONDS,
};

const LOGGER: &str = "keyswitch.pointer";

/// A rectangle of the screen, y growing down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Area {
    #[must_use]
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    #[must_use]
    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }

    /// The part both rectangles have; one with no area where they have none.
    #[must_use]
    pub fn common(&self, other: &Area) -> Area {
        Area { left: self.left.max(other.left), top: self.top.max(other.top), right: self.right.min(other.right), bottom: self.bottom.min(other.bottom) }
    }

    /// Whether the two have a part in common.
    #[must_use]
    pub fn meets(&self, other: &Area) -> bool {
        let common = self.common(other);
        common.width() > 0.0 && common.height() > 0.0
    }

    #[must_use]
    pub fn moved(&self, x: f64, y: f64) -> Area {
        Area { left: self.left + x, top: self.top + y, right: self.right + x, bottom: self.bottom + y }
    }
}

/// The pointer as it stands on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    /// The point it points with.
    pub x: f64,
    pub y: f64,
    /// What it covers, counted from that point.
    pub shape: Area,
}

/// The line typed on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextLine {
    /// The caret, or the letter before it: where the next letter comes, and how tall the line is.
    pub caret: Area,
    /// Where the pointer may go: the screen the line is on, or the part of it the window has, where a pointer that leaves
    /// the window takes the keyboard from it.
    pub room: Area,
}

/// What a platform answers and does, all of it on the thread of [`PointerAside`].
pub trait PointerDesktop {
    /// The pointer, a cheap question. None where it is not to be moved: it is hidden, a button of the mouse is down, or a
    /// program keeps it to itself.
    fn pointer(&self) -> Option<Pointer>;
    /// The window typed in, a cheap question.
    fn window(&self) -> Option<Area>;
    /// The line typed on, asked of the field; None where the field does not say, and for a password field.
    fn line(&self) -> Option<TextLine>;
    /// Moves the pointer.
    fn move_pointer(&self, x: f64, y: f64);
}

/// Where a pointer goes that covers the letters just typed or the room of the next ones; None for one that does not, or that
/// has nowhere to go. `from` is where the caret was at the look before, on the same line: all typed since has to be seen,
/// however far a quick hand has come meanwhile.
///
/// Up, just far enough for the whole pointer to stand above the line, whichever shape it takes there (over text it is a bar
/// around its point, elsewhere an arrow under it); under the line where the screen ends above it; and where it ends below
/// too, to the far end of the line.
#[must_use]
pub fn way_off(pointer: &Pointer, line: &TextLine, from: Option<f64>) -> Option<(f64, f64)> {
    let (caret, room, shape) = (line.caret, line.room, pointer.shape);
    let height = caret.height();
    let behind = caret.left - POINTER_SEEN_BEHIND_LINES * height;
    let seen = Area { left: from.map_or(behind, |from| from.min(behind)), right: caret.right + POINTER_SEEN_AHEAD_LINES * height, ..caret };
    if !shape.moved(pointer.x, pointer.y).meets(&seen) {
        return None;
    }
    let gap = (POINTER_GAP_LINES * height).ceil();
    let x = pointer.x.min(room.right - 1.0).max(room.left);
    // A pointer that points with its middle is the bar over text, and above the line it may stand as an arrow.
    let tall = if shape.top < 0.0 { shape.height() * POINTER_ARROW_TO_BAR } else { shape.height() };
    let above = (seen.top - gap - tall).floor();
    if above > room.top {
        return Some((x, above));
    }
    let below = (seen.bottom + gap - shape.top).ceil();
    if below < room.bottom {
        return Some((x, below));
    }
    let end = (room.right - gap - shape.width()).floor();
    (end + shape.left >= seen.right).then_some((end, pointer.y))
}

/// What a pointer covers, counted from the point it points with, from its picture: `seen` says of each pixel, row by row,
/// `width` a row, whether anything is drawn there. None for a picture with nothing in it: such a pointer is hidden.
#[must_use]
pub fn drawn_part(width: usize, hot: (f64, f64), seen: impl Iterator<Item = bool>) -> Option<Area> {
    let mut part: Option<Area> = None;
    for index in seen.enumerate().filter_map(|(index, drawn)| drawn.then_some(index)) {
        let (left, top) = ((index % width).to::<f64>(), (index / width).to::<f64>());
        let (right, bottom) = (left + 1.0, top + 1.0);
        part = Some(part.map_or(Area { left, top, right, bottom }, |area| Area {
            left: area.left.min(left),
            top: area.top.min(top),
            right: area.right.max(right),
            bottom: area.bottom.max(bottom),
        }));
    }
    part.map(|area| area.moved(-hot.0, -hot.1))
}

/// Told of every key a backend hears, on the thread of its hook: it must not wait.
pub type KeyWatcher = Arc<dyn Fn(&KeyEvent) + Send + Sync>;

/// What a backend gives its keys to: the engine, and before it the watcher, where there is one.
#[must_use]
pub fn watched(listener: KeyListener, watcher: Option<KeyWatcher>) -> KeyListener {
    match watcher {
        None => listener,
        Some(watcher) => Arc::new(move |event| {
            watcher(&event);
            listener(event);
        }),
    }
}

/// Whether a key puts a letter on the line: a key pressed that has a character, with no modifier that makes a command of it.
#[must_use]
pub fn types_text(event: &KeyEvent) -> bool {
    event.pressed
        && !event.synthetic
        && event.state & (CONTROL_MASK | ALT_MASK | SUPER_MASK) == 0
        && event.characters.iter().any(|text| text.chars().next().is_some_and(|first| !first.is_control()))
}

/// How a field answered where its caret is, for the technical log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Answer {
    /// The field said it, and what it said can be the caret of a line in its window.
    pub known: bool,
    /// The pointer was moved for it.
    pub moved: bool,
    pub seconds: f64,
}

/// When to look at the pointer and when to leave it alone. All times are seconds of one clock.
#[derive(Debug, Default)]
pub struct Watch {
    /// Where the pointer was at the last look, and since when it is known to stand there.
    seen: Option<(f64, f64, f64)>,
    /// The field is not asked before this.
    ask_at: f64,
    /// The caret as the field gave it last, with the pointer standing where it stands now.
    caret: Option<Area>,
    /// The answer of the last look that asked, until it is taken.
    pub answer: Option<Answer>,
}

impl Watch {
    /// One look, after a key typed at `typed`; `clock` is the time now. When to look again, or None to wait for a key.
    pub fn look(&mut self, desktop: &dyn PointerDesktop, clock: &dyn Fn() -> f64, typed: f64) -> Option<f64> {
        let now = clock();
        let pointer = desktop.pointer()?;
        let since = match self.seen {
            Some((x, y, since)) if (x, y) == (pointer.x, pointer.y) => since,
            _ => {
                // The hand has moved it since the last look. It is left where the hand puts it until another key is typed.
                self.seen = Some((pointer.x, pointer.y, now));
                self.ask_at = now;
                self.caret = None;
                return None;
            }
        };
        if typed < since {
            return None;
        }
        let ready = self.ask_at.max(since + POINTER_STILL_SECONDS);
        if now < ready {
            return Some(ready);
        }
        let window = desktop.window()?;
        if !pointer.shape.moved(pointer.x, pointer.y).meets(&window) {
            return None;
        }
        let line = desktop.line().filter(|line| believed(line, &window));
        let answered = clock();
        let rest = line.as_ref().map_or(POINTER_ASK_UNKNOWN_SECONDS, |line| rest_after(&pointer, line));
        self.ask_at = answered + rest.max(((answered - now) * POINTER_ASK_REST_FACTOR).min(POINTER_ASK_UNKNOWN_SECONDS));
        self.answer = Some(Answer { known: line.is_some(), moved: false, seconds: answered - now });
        let before = std::mem::replace(&mut self.caret, line.as_ref().map(|line| line.caret));
        let from = |line: &TextLine| before.filter(|before| (before.top - line.caret.top).abs() <= POINTER_SAME_LINE_PART * line.caret.height()).map(|before| before.left);
        let Some((x, y)) = line.as_ref().and_then(|line| way_off(&pointer, line, from(line))) else {
            return (line.is_some() && answered - typed < POINTER_LAST_LOOK_SECONDS).then_some(self.ask_at);
        };
        // The answer took its time: the hand may have taken the mouse meanwhile.
        if desktop.pointer().is_some_and(|there| (there.x, there.y) == (pointer.x, pointer.y)) {
            desktop.move_pointer(x, y);
            self.answer = self.answer.map(|answer| Answer { moved: true, ..answer });
            // Where it went, as the system says it: a place moved to is no place the hand put it.
            self.seen = desktop.pointer().map(|there| (there.x, there.y, answered));
            self.ask_at = answered + POINTER_ASK_NEAR_SECONDS;
        }
        None
    }
}

/// A caret with a height no taller than a line of text has, in the window typed in.
fn believed(line: &TextLine, window: &Area) -> bool {
    let (caret, height) = (line.caret, line.caret.height());
    height > 0.0
        && height <= line.room.height() * POINTER_CARET_MAX_SCREEN_PART
        && caret.right >= window.left
        && caret.left <= window.right
        && caret.bottom > window.top
        && caret.top < window.bottom
}

/// How long the text cannot have come to the pointer.
fn rest_after(pointer: &Pointer, line: &TextLine) -> f64 {
    let (caret, height) = (line.caret, line.caret.height());
    let near = Area {
        left: caret.left - POINTER_FAR_ACROSS_LINES * height,
        top: caret.top - POINTER_FAR_DOWN_LINES * height,
        right: caret.right + POINTER_FAR_ACROSS_LINES * height,
        bottom: caret.bottom + POINTER_FAR_DOWN_LINES * height,
    };
    if pointer.shape.moved(pointer.x, pointer.y).meets(&near) { POINTER_ASK_NEAR_SECONDS } else { POINTER_ASK_FAR_SECONDS }
}

/// Makes the platform's answers on the thread that asks them; None where the system offers none.
pub type DesktopMaker = Box<dyn FnOnce() -> Option<Box<dyn PointerDesktop>> + Send>;

/// The thread that looks after the pointer. It sleeps until a key is typed.
pub struct PointerAside {
    settings: Arc<SettingsStore>,
    /// The engine, once it is built: it knows a program the user excluded and a password field.
    engine: OnceLock<Arc<Shared>>,
    keys: AtomicU64,
    closed: AtomicBool,
    worker: OnceLock<Thread>,
}

impl PointerAside {
    /// Starts the thread; `make` runs on it at the first key typed with the setting on.
    #[must_use]
    pub fn start(settings: Arc<SettingsStore>, make: DesktopMaker) -> Arc<PointerAside> {
        let aside = Arc::new(PointerAside { settings, engine: OnceLock::new(), keys: AtomicU64::new(0), closed: AtomicBool::new(false), worker: OnceLock::new() });
        let working = aside.clone();
        let worker = thread::spawn(move || working.work(make)).thread().clone();
        let _ = aside.worker.set(worker);
        aside
    }

    /// The engine is built: from now on the pointer is looked after.
    pub fn engine_built(&self, engine: Arc<Shared>) {
        let _ = self.engine.set(engine);
    }

    /// What tells of the keys, for a backend to be given before it starts.
    #[must_use]
    pub fn watcher(self: &Arc<Self>) -> KeyWatcher {
        let aside = self.clone();
        Arc::new(move |event| aside.key(event))
    }

    /// A key a backend heard: a count and a wake-up.
    pub fn key(&self, event: &KeyEvent) {
        if types_text(event) {
            self.keys.fetch_add(1, Ordering::Release);
            self.wake();
        }
    }

    /// The program ends.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.wake();
    }

    fn wake(&self) {
        self.worker.get().into_iter().for_each(Thread::unpark);
    }

    /// Whether the pointer is looked after now: the setting is on, and the engine knows of no password field and no
    /// excluded program in front.
    fn wanted(&self) -> bool {
        self.settings.read(GENERAL_POINTER_ASIDE).unwrap_or(DEFAULT_POINTER_ASIDE)
            && self.engine.get().is_some_and(|engine| !engine.front_excluded() && engine.sensitive_context_window().is_none())
    }

    fn report(&self, answer: &Answer) {
        if self.engine.get().is_some_and(|engine| engine.technical_logging()) {
            let Answer { known, moved, seconds } = answer;
            logsetup::info(LOGGER, &format!("TECHNICAL caret known: {known}, pointer moved: {moved}, answered in {:.0} ms", seconds * MILLISECONDS_PER_SECOND));
        }
    }

    fn work(&self, make: DesktopMaker) {
        let started = Instant::now();
        let clock = move || started.elapsed().as_secs_f64();
        let mut make = Some(make);
        let mut desktop = None;
        let mut watch = Watch::default();
        let (mut counted, mut typed) = (0, 0.0);
        let mut due: Option<f64> = None;
        let mut known = None;
        while !self.closed.load(Ordering::Acquire) {
            let keys = self.keys.load(Ordering::Acquire);
            let now = clock();
            if keys != counted {
                (counted, typed) = (keys, now);
                due = due.or(Some(now + POINTER_KEY_SETTLE_SECONDS));
            }
            match due {
                None => thread::park(),
                Some(at) if at > now => thread::park_timeout(Duration::from_secs_f64(at - now)),
                Some(_) if !self.wanted() => due = None,
                Some(_) => {
                    if let Some(make) = make.take() {
                        desktop = make();
                    }
                    let Some(desktop) = desktop.as_deref() else {
                        logsetup::info(LOGGER, "the pointer cannot be moved here");
                        return;
                    };
                    due = watch.look(desktop, &clock, typed);
                    if let Some(answer) = watch.answer.take() {
                        // Not every answer: a move, and a field that says where its caret is after one that did not.
                        let news = known.replace(answer.known) != Some(answer.known);
                        if answer.moved || news {
                            self.report(&answer);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::sync::Mutex;

    /// An arrow: it points with its upper left corner.
    const ARROW: Area = Area { left: 0.0, top: 0.0, right: 12.0, bottom: 19.0 };
    /// The bar over text: it points with its middle.
    const BAR: Area = Area { left: -4.0, top: -9.0, right: 4.0, bottom: 9.0 };
    const SCREEN: Area = Area { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };

    /// A line 20 high with its caret at `x`, its top at `y`.
    fn line(x: f64, y: f64) -> TextLine {
        TextLine { caret: Area { left: x, top: y, right: x, bottom: y + 20.0 }, room: SCREEN }
    }

    fn at(x: f64, y: f64, shape: Area) -> Pointer {
        Pointer { x, y, shape }
    }

    #[test]
    fn a_pointer_off_the_line_stays_where_it_is() {
        let line = line(500.0, 300.0);
        // Above the line, under it, behind the last letters and ahead of the next ones.
        for (x, y) in [(500.0, 280.0), (500.0, 320.0), (420.0, 305.0), (560.0, 305.0)] {
            assert_eq!(way_off(&at(x, y, ARROW), &line, None), None, "at {x}, {y}");
        }
        // The bar covers what is above its point too.
        assert_eq!(way_off(&at(500.0, 291.0, BAR), &line, None), None);
        assert!(way_off(&at(500.0, 292.0, BAR), &line, None).is_some());
    }

    #[test]
    fn a_pointer_on_the_line_goes_up_until_the_whole_of_it_is_above() {
        let line = line(500.0, 300.0);
        for (x, shape) in [(500.0, ARROW), (555.0, ARROW), (430.0, ARROW), (500.0, BAR)] {
            let (to_x, to_y) = way_off(&at(x, 310.0, shape), &line, None).unwrap();
            assert_eq!((to_x, to_y), (x, if shape == BAR { 272.0 } else { 277.0 }));
            assert_eq!(way_off(&at(to_x, to_y, shape), &line, None), None, "it is off the line there");
            assert_eq!(way_off(&at(to_x, to_y, ARROW), &line, None), None, "and so is an arrow, should it become one");
        }
    }

    #[test]
    fn with_no_room_above_it_goes_under_the_line_and_then_to_its_end() {
        assert_eq!(way_off(&at(500.0, 15.0, BAR), &line(500.0, 10.0), None), Some((500.0, 10.0 + 20.0 + 4.0 + 9.0)));
        // A window one line high that the pointer may not leave.
        let low = Area { left: 100.0, top: 295.0, right: 900.0, bottom: 322.0 };
        let field = TextLine { room: low, ..line(500.0, 300.0) };
        assert_eq!(way_off(&at(500.0, 310.0, ARROW), &field, None), Some((884.0, 310.0)));
        // The text has come to its end too: there is nowhere to go.
        let full = TextLine { room: low, ..line(850.0, 300.0) };
        assert_eq!(way_off(&at(850.0, 310.0, ARROW), &full, None), None);
        // Its point outside the window comes back into it.
        let tall = Area { left: 510.0, top: 0.0, right: 900.0, bottom: 900.0 };
        assert_eq!(way_off(&at(505.0, 310.0, ARROW), &TextLine { room: tall, ..line(512.0, 300.0) }, None).unwrap().0, 510.0);
        let left_of_it = Area { left: 0.0, top: 0.0, right: 505.0, bottom: 900.0 };
        assert_eq!(way_off(&at(520.0, 310.0, ARROW), &TextLine { room: left_of_it, ..line(500.0, 300.0) }, None).unwrap().0, 504.0);
    }

    #[test]
    fn all_typed_since_the_look_before_is_seen() {
        // Forty letters since then: the pointer stands on one of the first.
        let (pointer, line) = (at(320.0, 310.0, BAR), line(700.0, 300.0));
        assert_eq!(way_off(&pointer, &line, None), None);
        assert_eq!(way_off(&pointer, &line, Some(330.0)), None);
        assert_eq!(way_off(&pointer, &line, Some(300.0)), Some((320.0, 272.0)));
        // The caret came back a little: the last letters count all the same.
        assert!(way_off(&at(660.0, 310.0, BAR), &line, Some(720.0)).is_some());
    }

    #[test]
    fn a_second_screen_has_an_edge_of_its_own() {
        // Above and to the left of the first one, with a scale of its own: the line is twice as tall there.
        let second = Area { left: -2560.0, top: -1440.0, right: 0.0, bottom: 0.0 };
        let caret = Area { left: -900.0, top: -1430.0, right: -899.0, bottom: -1390.0 };
        let (x, y) = way_off(&at(-900.0, -1410.0, Area { right: 24.0, bottom: 38.0, ..ARROW }), &TextLine { caret, room: second }, None).unwrap();
        assert_eq!((x, y), (-900.0, -1390.0 + 8.0));
        let lower = Area { top: -700.0, bottom: -660.0, ..caret };
        let (_, y) = way_off(&at(-900.0, -680.0, Area { right: 24.0, bottom: 38.0, ..ARROW }), &TextLine { caret: lower, room: second }, None).unwrap();
        assert_eq!(y, -700.0 - 8.0 - 38.0);
    }

    #[test]
    fn the_shape_of_a_pointer_is_what_its_picture_shows() {
        // Three pixels in a picture five wide, its point in the second column of the second row.
        let mut picture = [false; 20];
        for index in [6, 7, 13] {
            picture[index] = true;
        }
        assert_eq!(drawn_part(5, (1.0, 1.0), picture.into_iter()), Some(Area { left: 0.0, top: 0.0, right: 3.0, bottom: 2.0 }));
        assert_eq!(drawn_part(5, (1.0, 1.0), [false; 20].into_iter()), None);
    }

    fn key(text: &str) -> KeyEvent {
        KeyEvent { pressed: true, characters: vec![text.to_owned(), "я".to_owned()], ..KeyEvent::default() }
    }

    #[test]
    fn only_a_key_that_types_counts() {
        assert!(types_text(&key("z")) && types_text(&key("5")));
        assert!(!types_text(&KeyEvent { pressed: false, ..key("z") }));
        assert!(!types_text(&KeyEvent { synthetic: true, ..key("z") }));
        assert!(!types_text(&KeyEvent { state: CONTROL_MASK, ..key("z") }));
        assert!(!types_text(&KeyEvent { characters: vec![String::new(), String::new()], ..key("z") }), "an arrow, a press of the mouse");
        assert!(!types_text(&KeyEvent { characters: vec!["\u{8}".to_owned()], ..key("z") }));
    }

    #[test]
    fn the_watcher_hears_a_key_and_the_engine_has_it_all_the_same() {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let told = |name: &'static str| {
            let heard = heard.clone();
            move |event: &KeyEvent| heard.lock().unwrap().push((name, event.characters[0].clone()))
        };
        let (engine, watcher) = (told("engine"), told("watcher"));
        let engine: KeyListener = Arc::new(move |event| engine(&event));
        watched(engine.clone(), None)(key("a"));
        watched(engine, Some(Arc::new(watcher)))(key("b"));
        let expected = [("engine", "a"), ("watcher", "b"), ("engine", "b")].map(|(name, text)| (name, text.to_owned()));
        assert_eq!(*heard.lock().unwrap(), expected);
    }

    /// A desktop with one window, whose clock goes on by what its answers take.
    struct Desk {
        now: Cell<f64>,
        pointer: Cell<Option<Pointer>>,
        window: Cell<Option<Area>>,
        line: Cell<Option<TextLine>>,
        /// How long the field takes to answer, and where the hand takes the pointer meanwhile.
        slow: Cell<f64>,
        hand: Cell<Option<(f64, f64)>>,
        asked: Cell<usize>,
        moved: RefCell<Vec<(f64, f64)>>,
    }

    impl Desk {
        fn new() -> Desk {
            Desk {
                now: Cell::new(0.0),
                pointer: Cell::new(Some(at(500.0, 310.0, BAR))),
                window: Cell::new(Some(Area { left: 100.0, top: 100.0, right: 1100.0, bottom: 900.0 })),
                line: Cell::new(Some(line(500.0, 300.0))),
                slow: Cell::new(0.0),
                hand: Cell::new(None),
                asked: Cell::new(0),
                moved: RefCell::default(),
            }
        }

        /// A look at `now` after a key typed just before.
        fn look(&self, watch: &mut Watch, now: f64) -> Option<f64> {
            self.look_after(watch, now, now)
        }

        fn look_after(&self, watch: &mut Watch, now: f64, typed: f64) -> Option<f64> {
            self.now.set(now);
            watch.look(self, &|| self.now.get(), typed)
        }

        /// The pointer has stood still for a while.
        fn watched(&self) -> Watch {
            let mut watch = Watch::default();
            assert_eq!(self.look(&mut watch, 0.0), None);
            watch
        }
    }

    impl PointerDesktop for Desk {
        fn pointer(&self) -> Option<Pointer> {
            self.pointer.get()
        }
        fn window(&self) -> Option<Area> {
            self.window.get()
        }
        fn line(&self) -> Option<TextLine> {
            self.asked.set(self.asked.get() + 1);
            self.now.set(self.now.get() + self.slow.get());
            if let Some((x, y)) = self.hand.get() {
                self.pointer.set(Some(at(x, y, BAR)));
            }
            self.line.get()
        }
        fn move_pointer(&self, x: f64, y: f64) {
            self.moved.borrow_mut().push((x, y));
            self.pointer.set(self.pointer.get().map(|pointer| Pointer { x, y, ..pointer }));
        }
    }

    #[test]
    fn a_pointer_that_stands_still_is_moved_off_the_line_once() {
        let desk = Desk::new();
        let mut watch = desk.watched();
        // The hand let it stand a moment ago: the look waits for the rest of the time.
        assert_eq!(desk.look(&mut watch, 0.1), Some(POINTER_STILL_SECONDS));
        assert_eq!(desk.asked.get(), 0);
        assert_eq!(desk.look_after(&mut watch, 0.5, 0.1), None);
        assert_eq!(*desk.moved.borrow(), [(500.0, 272.0)]);
        // Where it stands now it covers nothing, however much is typed; the text comes on under it.
        desk.line.set(Some(line(520.0, 300.0)));
        for step in 0..10 {
            let _ = desk.look(&mut watch, 1.0 + f64::from(step));
        }
        assert_eq!(desk.moved.borrow().len(), 1);
    }

    #[test]
    fn the_text_that_ran_under_the_pointer_between_two_looks_is_uncovered() {
        // On the line looked at before, and on another one.
        for (top, moved) in [(300.0, 1), (330.0, 0)] {
            let desk = Desk::new();
            desk.line.set(Some(line(400.0, 300.0)));
            let mut watch = desk.watched();
            assert!(desk.look(&mut watch, 1.0).is_some());
            desk.line.set(Some(line(700.0, top)));
            let _ = desk.look(&mut watch, 2.0);
            assert_eq!(desk.moved.borrow().len(), moved);
        }
    }

    #[test]
    fn the_hand_that_moves_the_mouse_has_it() {
        let desk = Desk::new();
        let mut watch = desk.watched();
        // Moved between two looks, it is left alone until it has stood still again and a key has been typed since.
        desk.pointer.set(Some(at(510.0, 311.0, BAR)));
        assert_eq!(desk.look(&mut watch, 5.0), None);
        assert_eq!(desk.look_after(&mut watch, 6.0, 4.9), None);
        assert_eq!(desk.asked.get(), 0);
        assert_eq!(desk.look(&mut watch, 5.2), Some(5.5));
        assert_eq!(desk.look(&mut watch, 5.6), None);
        assert_eq!(desk.moved.borrow().len(), 1);
        // Moved while the field was asked, it stays with the hand.
        desk.pointer.set(Some(at(510.0, 311.0, BAR)));
        assert_eq!(desk.look(&mut watch, 7.0), None);
        desk.hand.set(Some((530.0, 312.0)));
        assert_eq!(desk.look(&mut watch, 8.0), None);
        assert_eq!(desk.moved.borrow().len(), 1);
        // A button went down meanwhile, or the pointer was hidden from the start: nothing is done either.
        desk.pointer.set(None);
        assert_eq!(desk.look(&mut watch, 9.0), None);
        assert_eq!(desk.moved.borrow().len(), 1);
    }

    #[test]
    fn no_guess_is_made_where_the_field_does_not_say() {
        let unbelieved = [
            None,
            // No height, taller than any line, and outside the window typed in: on each side of it.
            Some(TextLine { caret: Area { left: 500.0, top: 310.0, right: 501.0, bottom: 310.0 }, room: SCREEN }),
            Some(TextLine { caret: Area { left: 200.0, top: 200.0, right: 900.0, bottom: 800.0 }, room: SCREEN }),
            Some(line(90.0, 300.0)),
            Some(line(1110.0, 300.0)),
            Some(line(500.0, 80.0)),
            Some(line(500.0, 900.0)),
        ];
        for line in unbelieved {
            let desk = Desk::new();
            desk.line.set(line);
            let mut watch = desk.watched();
            assert_eq!(desk.look(&mut watch, 1.0), None);
            assert_eq!((desk.asked.get(), desk.moved.borrow().len()), (1, 0));
            // And it is not asked again at every key.
            assert_eq!(desk.look(&mut watch, 1.5), Some(1.0 + POINTER_ASK_UNKNOWN_SECONDS));
            assert_eq!(desk.asked.get(), 1);
        }
    }

    #[test]
    fn the_field_is_asked_only_where_the_pointer_could_be_covering_it() {
        let desk = Desk::new();
        desk.pointer.set(Some(at(1500.0, 310.0, BAR)));
        let mut watch = desk.watched();
        assert_eq!(desk.look(&mut watch, 1.0), None);
        desk.window.set(None);
        assert_eq!(desk.look(&mut watch, 2.0), None);
        assert_eq!(desk.asked.get(), 0);
    }

    #[test]
    fn how_soon_the_field_is_asked_again_goes_by_how_near_the_text_is_and_how_slow_the_answer() {
        let desk = Desk::new();
        desk.pointer.set(Some(at(500.0, 340.0, BAR)));
        let mut watch = desk.watched();
        // Near the line, and once more after the last key for a program that draws late.
        assert_eq!(desk.look(&mut watch, 1.0), Some(1.0 + POINTER_ASK_NEAR_SECONDS));
        assert_eq!(desk.look_after(&mut watch, 1.6, 1.0), None);
        // Far below it.
        desk.pointer.set(Some(at(500.0, 700.0, BAR)));
        assert_eq!(desk.look(&mut watch, 10.0), None);
        assert_eq!(desk.look(&mut watch, 11.0), Some(11.0 + POINTER_ASK_FAR_SECONDS));
        // Near it again, with a fifth of a second to answer, and then a whole one.
        desk.pointer.set(Some(at(500.0, 340.0, BAR)));
        assert_eq!(desk.look(&mut watch, 20.0), None);
        desk.slow.set(0.2);
        let again = desk.look(&mut watch, 21.0).unwrap();
        assert!((again - (21.2 + 0.2 * POINTER_ASK_REST_FACTOR)).abs() < 1e-6, "{again}");
        desk.slow.set(1.0);
        assert_eq!(desk.look_after(&mut watch, 30.0, 30.9), Some(31.0 + POINTER_ASK_UNKNOWN_SECONDS));
    }

    // ---- the thread

    use ks_config::constants::DIAGNOSTICS_TECHNICAL_LOGGING;
    use std::sync::mpsc;

    /// A desktop of the thread: it tells what is done with it.
    struct Told(mpsc::Sender<&'static str>);

    impl PointerDesktop for Told {
        fn pointer(&self) -> Option<Pointer> {
            let _ = self.0.send("looked");
            None
        }
        fn window(&self) -> Option<Area> {
            None
        }
        fn line(&self) -> Option<TextLine> {
            None
        }
        fn move_pointer(&self, _x: f64, _y: f64) {}
    }

    const SOON: Duration = Duration::from_secs(10);
    const NOT_AT_ALL: Duration = Duration::from_millis(200);

    fn settings(name: &str) -> Arc<SettingsStore> {
        let folder = std::env::temp_dir().join(format!("ks-ui-pointer-{name}-{}", std::process::id()));
        Arc::new(SettingsStore::new(Some(folder.join("config.json"))))
    }

    fn engine(settings: &Arc<SettingsStore>) -> Arc<Shared> {
        crate::hints::controller::tests::idle_engine(settings.clone())
    }

    #[test]
    fn the_thread_looks_after_a_key_and_only_where_it_is_wanted() {
        let settings = settings("looks");
        let (told, looks) = mpsc::channel();
        let aside = PointerAside::start(settings.clone(), Box::new(move || Some(Box::new(Told(told)))));
        let watcher = aside.watcher();
        // The engine is not built: nobody knows yet what is typed in.
        watcher(&key("a"));
        assert!(looks.recv_timeout(NOT_AT_ALL).is_err());
        let engine = engine(&settings);
        aside.engine_built(engine.clone());
        watcher(&KeyEvent { pressed: false, ..key("a") });
        assert!(looks.recv_timeout(NOT_AT_ALL).is_err());
        watcher(&key("a"));
        assert_eq!(looks.recv_timeout(SOON), Ok("looked"));
        // An excluded program, a password field, the setting turned off.
        engine.set_front_excluded(true);
        watcher(&key("a"));
        assert!(looks.recv_timeout(NOT_AT_ALL).is_err());
        engine.set_front_excluded(false);
        engine.set_sensitive_context_window(Some(7));
        watcher(&key("a"));
        assert!(looks.recv_timeout(NOT_AT_ALL).is_err());
        engine.set_sensitive_context_window(None);
        settings.write(GENERAL_POINTER_ASIDE, false, false).unwrap();
        watcher(&key("a"));
        assert!(looks.recv_timeout(NOT_AT_ALL).is_err());
        settings.write(GENERAL_POINTER_ASIDE, true, false).unwrap();
        watcher(&key("a"));
        assert_eq!(looks.recv_timeout(SOON), Ok("looked"));
        // Closed, the thread lets its desktop go.
        aside.close();
        assert_eq!(looks.recv_timeout(SOON), Err(mpsc::RecvTimeoutError::Disconnected));
    }

    /// A desktop of the thread whose pointer stands on the line.
    struct OnTheLine(Desk, mpsc::Sender<(f64, f64)>);

    impl PointerDesktop for OnTheLine {
        fn pointer(&self) -> Option<Pointer> {
            self.0.pointer()
        }
        fn window(&self) -> Option<Area> {
            self.0.window()
        }
        fn line(&self) -> Option<TextLine> {
            self.0.line()
        }
        fn move_pointer(&self, x: f64, y: f64) {
            self.0.move_pointer(x, y);
            let _ = self.1.send((x, y));
        }
    }

    #[test]
    fn the_thread_moves_the_pointer_with_the_technical_log_on_and_off() {
        for (name, technical) in [("quiet", false), ("told", true)] {
            let settings = settings(name);
            settings.write(DIAGNOSTICS_TECHNICAL_LOGGING, technical, false).unwrap();
            let (told, moves) = mpsc::channel();
            let aside = PointerAside::start(settings.clone(), Box::new(move || Some(Box::new(OnTheLine(Desk::new(), told)))));
            aside.engine_built(engine(&settings));
            // The first key finds out where the pointer stands, the next ones that it stands still.
            aside.key(&key("a"));
            thread::sleep(Duration::from_millis(200));
            aside.key(&key("b"));
            assert_eq!(moves.recv_timeout(SOON), Ok((500.0, 272.0)));
            // Where it stands now nothing covers the line: known as before, the answer is no news.
            aside.key(&key("c"));
            assert!(moves.recv_timeout(Duration::from_secs(1)).is_err());
            aside.close();
        }
    }

    #[test]
    fn a_pointer_beside_the_line_is_left_there_however_long_the_user_types() {
        let settings = settings("beside");
        let (told, moves) = mpsc::channel();
        let desk = || {
            let desk = Desk::new();
            desk.pointer.set(Some(at(500.0, 340.0, BAR)));
            desk
        };
        let aside = PointerAside::start(settings.clone(), Box::new(move || Some(Box::new(OnTheLine(desk(), told)))));
        aside.engine_built(engine(&settings));
        for _ in 0..12 {
            aside.key(&key("a"));
            assert!(moves.recv_timeout(Duration::from_millis(100)).is_err());
        }
        aside.close();
    }

    #[test]
    fn a_system_that_offers_no_pointer_ends_the_thread() {
        let settings = settings("none");
        let (told, asked) = mpsc::channel();
        let aside = PointerAside::start(
            settings.clone(),
            Box::new(move || {
                let _ = told.send(());
                None
            }),
        );
        aside.engine_built(engine(&settings));
        aside.key(&key("a"));
        assert_eq!(asked.recv_timeout(SOON), Ok(()));
        aside.key(&key("a"));
        aside.close();
    }
}
