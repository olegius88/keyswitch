//! The engine built on a worker thread, and the window's calls before and after it is ready.
#![cfg(any(not(debug_assertions), coverage))]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ks_config::learning::{LearnedRule, LearningStore};
use ks_engine::engine::{EngineError, KeySwitchEngine};
use ks_engine::engine_loader::{Build, DeferredEngine, Post, StartFailed, LOADING_ACTION};
use ks_backend::KeyEvent;
use ks_replay::harness::{Backend, Bundle, KEYS};

type Posted = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

fn learning() -> Arc<LearningStore> {
    Arc::new(LearningStore::new(None, None).unwrap())
}

fn posting() -> (Post, Posted) {
    let posted: Posted = Arc::default();
    let queue = posted.clone();
    (Arc::new(move |call| queue.lock().unwrap().push(call)), posted)
}

fn run(posted: &Posted) {
    let calls: Vec<_> = posted.lock().unwrap().drain(..).collect();
    for call in calls {
        call();
    }
}

fn counting() -> (StartFailed, Arc<Mutex<Vec<String>>>) {
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = heard.clone();
    (Arc::new(move |error: &str| sink.lock().unwrap().push(error.to_owned())), heard)
}

#[test]
fn a_build_that_fails_is_heard_once() {
    let (post, posted) = posting();
    let build: Build = Box::new(|| Err(EngineError("no models".to_owned())));
    let deferred = DeferredEngine::new(build, learning(), true, post, false);
    assert!(!deferred.ready());
    assert_eq!(deferred.snapshot().last_error, "no models");
    assert!(deferred.engine().is_err());
    assert!(deferred.learning_prompt().is_none());
    assert!(!deferred.confirm_learning_prompt(None) && !deferred.dismiss_learning_prompt(None));
    deferred.set_rule_editor_open(true);
    run(&posted);
    let (failed, heard) = counting();
    deferred.start(failed).unwrap();
    run(&posted);
    run(&posted);
    assert_eq!(*heard.lock().unwrap(), ["no models"]);
    deferred.stop();
}

/// The program without a window has no other thread to hand the call to.
#[test]
fn a_failed_build_is_heard_where_calls_are_made_at_once() {
    let build: Build = Box::new(|| Err(EngineError("no models".to_owned())));
    let deferred = DeferredEngine::new(build, learning(), false, Arc::new(|call| call()), false);
    let (failed, heard) = counting();
    deferred.start(failed).unwrap();
    assert_eq!(*heard.lock().unwrap(), ["no models"]);
}

#[test]
fn calls_wait_for_the_engine_and_reach_it() {
    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    let core = session.core;
    let (post, posted) = posting();
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    let open = gate.clone();
    let build: Build = Box::new(move || {
        drop(open.lock().unwrap());
        Ok(KeySwitchEngine::of(core))
    });
    let deferred = DeferredEngine::new(build, learning(), true, post, true);
    assert_eq!(deferred.snapshot().last_action, LOADING_ACTION);
    let subscribed = Arc::new(Mutex::new(0));
    let (count, _) = (subscribed.clone(), ());
    deferred.when_built(Box::new(move |_engine| *count.lock().unwrap() += 1));
    let (failed, heard) = counting();
    deferred.start(failed.clone()).unwrap();
    // Stopped for an update that could not be installed, while the models still load.
    deferred.stop();
    deferred.start(failed.clone()).unwrap();
    drop(held);
    assert!(deferred.engine().is_ok() && deferred.ready());
    // The builder posts its calls just after the engine is ready.
    let deadline = Instant::now() + Duration::from_secs(10);
    while *subscribed.lock().unwrap() == 0 && Instant::now() < deadline {
        run(&posted);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(*subscribed.lock().unwrap(), 1);
    assert!(heard.lock().unwrap().is_empty());
    let count = subscribed.clone();
    deferred.when_built(Box::new(move |_engine| *count.lock().unwrap() += 1));
    assert_eq!(*subscribed.lock().unwrap(), 2);
    assert!(deferred.snapshot().running, "the last call was a start");
    assert!(deferred.snapshot().last_action != LOADING_ACTION);
    assert!(deferred.learning_prompt().is_none());
    assert!(!deferred.confirm_learning_prompt(None) && !deferred.dismiss_learning_prompt(None));
    deferred.set_rule_editor_open(false);
    deferred.start(failed).unwrap();
    deferred.stop();
    deferred.stop();
}

#[test]
fn a_window_closed_while_the_models_load_never_starts_the_engine() {
    let mut bundle = Bundle::load(None);
    let core = bundle.session("app", 0, Vec::new()).core;
    let (post, posted) = posting();
    let build: Build = Box::new(move || Ok(KeySwitchEngine::of(core)));
    let deferred = DeferredEngine::new(build, learning(), false, post, false);
    deferred.stop();
    run(&posted);
    assert!(!deferred.snapshot().enabled || deferred.ready());
}

/// The worker goes on after a failure nobody foresaw: the word is forgotten and the next one is corrected.
#[test]
fn the_worker_survives_what_nobody_foresaw() {
    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    let backend = session.backend.clone();
    let engine = KeySwitchEngine::of(session.core);
    engine.start().unwrap();
    let press = |character: char| {
        let key = KEYS.iter().find(|key| key.characters[0] == character).expect("a key of the first layout");
        engine.enqueue(KeyEvent { pressed: true, keycode: key.keycode, key_name: character.to_string(), character: character.to_string(), characters: key.strings(), ..KeyEvent::default() });
    };
    let wait_for = |what: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !what() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(what());
    };
    backend.set_panicking(true);
    press('a');
    press(' ');
    wait_for(&|| engine.snapshot().last_error.contains("nobody foresaw"));
    backend.set_panicking(false);
    press('b');
    wait_for(&|| engine.snapshot().current_word == "b");
    engine.stop();
    bundle.clean();
}

#[test]
fn an_engine_starts_once_and_says_why_it_cannot() {
    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    let backend = session.backend.clone();
    let engine = KeySwitchEngine::of(session.core);
    assert!(!engine.select_alternate_group(), "not running");
    backend.set_failing(true);
    assert!(engine.start().is_err());
    assert_eq!(engine.snapshot().backend, "недоступен");
    backend.set_failing(false);
    engine.stop();
    // What kept it from starting is over.
    starts_again(&engine, &backend);
    // The keyboard is listened to, and only the layout cannot be read: the keyboard is let go of.
    let stops = backend.stops();
    backend.set_layout_unread(true);
    assert!(engine.start().is_err());
    assert_eq!(backend.stops(), stops + 1);
    backend.set_layout_unread(false);
    starts_again(&engine, &backend);
    bundle.clean();

    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    let backend = session.backend.clone();
    let engine = KeySwitchEngine::of(session.core);
    engine.start().unwrap();
    assert!(engine.start().is_ok(), "already running");
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = heard.clone();
    engine.subscribe(Arc::new(move |snapshot| sink.lock().unwrap().push(snapshot.last_action.clone())));
    engine.subscribe_corrections(Arc::new(|_| {}));
    engine.subscribe_selection_notices(Arc::new(|_| {}));
    engine.subscribe_learning_prompts(Arc::new(|_| {}));
    engine.subscribe_rule_requests(Arc::new(|_| {}));
    engine.set_test_field_focused(true);
    engine.set_test_field_focused(false);
    engine.set_rule_editor_open(true);
    engine.set_rule_editor_open(false);
    assert!(engine.learning().count() < 1_000);
    assert!(engine.select_alternate_group(), "from the first layout to the second");
    backend.set_group(5);
    let deadline = Instant::now() + Duration::from_secs(5);
    while engine.snapshot().current_group != 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!heard.lock().unwrap().is_empty());
    engine.stop();
    engine.stop();
    starts_again(&engine, &backend);
    bundle.clean();
}

/// The engine starts, says it runs, does what it is asked to, and stops.
fn starts_again(engine: &KeySwitchEngine, backend: &Backend) {
    backend.set_group(0);
    engine.start().unwrap();
    assert!(engine.snapshot().running && engine.select_alternate_group());
    let deadline = Instant::now() + Duration::from_secs(5);
    while engine.snapshot().current_group != 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(engine.snapshot().current_group, 1);
    engine.stop();
}

/// The rest of a word begun before the engine was stopped is a word of its own to the next start: put together with the
/// beginning it would be corrected in a window the engine did not follow meanwhile.
#[test]
fn nothing_typed_before_a_stop_is_left_for_the_next_start() {
    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    let backend = session.backend.clone();
    let engine = KeySwitchEngine::of(session.core);
    let press = |character: char| {
        let key = KEYS.iter().find(|key| key.characters[0] == character).expect("a key of the first layout");
        let event = |pressed| KeyEvent { pressed, keycode: key.keycode, key_name: character.to_string(), character: character.to_string(), characters: key.strings(), ..KeyEvent::default() };
        engine.enqueue(event(true));
        engine.enqueue(event(false));
    };
    let handled = || {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !engine.shared.queued().is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    engine.start().unwrap();
    "gh".chars().for_each(press);
    handled();
    assert_eq!(engine.snapshot().current_word, "gh");
    engine.stop();
    // A key of the time in between, late from the hook.
    press('b');
    backend.set_group(0);
    engine.start().unwrap();
    assert_eq!(engine.snapshot().current_word, "");
    press('d');
    handled();
    assert_eq!(engine.snapshot().current_word, "d");
    engine.stop();
    bundle.clean();
}

/// A rule of the user's that could not be written is written by the engine itself, once it can be.
#[test]
fn a_file_of_the_user_that_could_not_be_written_is_written_later() {
    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    let engine = KeySwitchEngine::of(session.core);
    let path = engine.learning().path.clone();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let in_the_way = path.with_extension("json.tmp");
    std::fs::create_dir(&in_the_way).unwrap();
    assert!(engine.add_learning_rule(LearnedRule::new("слово", 1, 0), None, "").is_err());
    engine.start().unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(!path.exists());
    std::fs::remove_dir(&in_the_way).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !path.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    engine.stop();
    assert_eq!(LearningStore::new(Some(path), None).unwrap().count(), 1);
    bundle.clean();
}

#[test]
fn a_loader_thread_the_system_refuses_reads_as_a_failed_build() {
    let (post, posted) = posting();
    let build: Build = Box::new(|| Err(EngineError("no models".to_owned())));
    let deferred = DeferredEngine::new(build, learning(), true, post, false);
    deferred.note_spawned(&Ok(()));
    deferred.note_spawned::<()>(&Err(std::io::Error::other("no threads")));
    assert_eq!(deferred.snapshot().last_error, "no threads");
    run(&posted);
}

#[test]
fn a_built_engine_starts_when_it_can_and_says_when_it_cannot() {
    let mut bundle = Bundle::load(None);
    // Nobody asked for the start yet: the built engine waits.
    let session = bundle.session("app", 0, Vec::new());
    let (post, posted) = posting();
    let core = session.core;
    let build: Build = Box::new(move || Ok(KeySwitchEngine::of(core)));
    let deferred = DeferredEngine::new(build, learning(), false, post, false);
    run(&posted);
    assert!(deferred.ready());
    let _ = deferred.select_alternate_group();
    deferred.stop();
    run(&posted);
    bundle.clean();
    // Asked before it was built, and the backend refuses.
    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    session.backend.set_failing(true);
    let (post, posted) = posting();
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    let open = gate.clone();
    let core = session.core;
    let build: Build = Box::new(move || {
        drop(open.lock().unwrap());
        Ok(KeySwitchEngine::of(core))
    });
    let deferred = DeferredEngine::new(build, learning(), true, post, true);
    let (failed, heard) = counting();
    deferred.start(failed).unwrap();
    drop(held);
    let deadline = Instant::now() + Duration::from_secs(30);
    while !deferred.ready() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    run(&posted);
    assert_eq!(heard.lock().unwrap().len(), 1);
    deferred.stop();
    bundle.clean();
}

#[test]
fn stopping_does_not_wait_for_ever_nor_for_itself() {
    let mut bundle = Bundle::load(None);
    // Marked running with no worker: nothing to wait for.
    let session = bundle.session("app", 0, Vec::new());
    let engine = KeySwitchEngine::of(session.core);
    engine.shared.running.store(true, std::sync::atomic::Ordering::Relaxed);
    engine.stop();
    bundle.clean();
    // A worker that hangs in the backend: the stop gives up after its time and the window goes on.
    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    let backend = session.backend.clone();
    let engine = KeySwitchEngine::of(session.core);
    engine.start().unwrap();
    backend.set_stall(Duration::from_secs(5));
    let key = KEYS.iter().find(|key| key.characters[0] == 'a').expect("a key of the first layout");
    engine.enqueue(KeyEvent { pressed: true, keycode: key.keycode, key_name: "a".to_owned(), character: "a".to_owned(), characters: key.strings(), ..KeyEvent::default() });
    std::thread::sleep(Duration::from_millis(200));
    let began = Instant::now();
    engine.stop();
    assert!(began.elapsed() < Duration::from_secs(4));
    backend.set_stall(Duration::ZERO);
    // The worker still has the core: a second one does not start beside it. Once it is over, the engine starts again, and
    // the word to stop that the busy worker never took does not end the new one.
    assert!(engine.start().unwrap_err().to_string().contains("ещё останавливается"));
    starts_again(&engine, &backend);
    bundle.clean();
    // A stop asked from the worker itself must not wait for the worker.
    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    let engine = Arc::new(KeySwitchEngine::of(session.core));
    let worker_side = Arc::downgrade(&engine);
    let once = std::sync::Once::new();
    engine.subscribe(Arc::new(move |_| {
        if std::thread::current().name() == Some("keyswitch-engine")
            && let Some(engine) = worker_side.upgrade()
        {
            once.call_once(|| engine.stop());
        }
    }));
    engine.start().unwrap();
    let key = KEYS.iter().find(|key| key.characters[0] == 'a').expect("a key of the first layout");
    engine.enqueue(KeyEvent { pressed: true, keycode: key.keycode, key_name: "a".to_owned(), character: "a".to_owned(), characters: key.strings(), ..KeyEvent::default() });
    let deadline = Instant::now() + Duration::from_secs(10);
    while engine.shared.running.load(std::sync::atomic::Ordering::Relaxed) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!engine.shared.running.load(std::sync::atomic::Ordering::Relaxed));
    engine.stop();
    bundle.clean();
    // A listener that fails while the worker gets over a failure of its own: the worker is gone, the stop still returns.
    let mut bundle = Bundle::load(None);
    let session = bundle.session("app", 0, Vec::new());
    let backend = session.backend.clone();
    let engine = KeySwitchEngine::of(session.core);
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let trigger = armed.clone();
    engine.subscribe(Arc::new(move |_| {
        assert!(!(trigger.load(std::sync::atomic::Ordering::Relaxed) && std::thread::current().name() == Some("keyswitch-engine")), "a listener failed");
    }));
    engine.start().unwrap();
    armed.store(true, std::sync::atomic::Ordering::Relaxed);
    backend.set_panicking(true);
    let key = KEYS.iter().find(|key| key.characters[0] == 'a').expect("a key of the first layout");
    engine.enqueue(KeyEvent { pressed: true, keycode: key.keycode, key_name: "a".to_owned(), character: "a".to_owned(), characters: key.strings(), ..KeyEvent::default() });
    std::thread::sleep(Duration::from_millis(500));
    engine.stop();
    backend.set_panicking(false);
    bundle.clean();
}
