//! The clipboard over a fake server: what it asks, in order, and what it answers the programs that ask it. The backend's
//! tests paste through the same fake (`connector`).

use super::*;
use ks_cast::To as _;
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard};

/// The atoms the fake server knows, numbered from `FIRST_ATOM` in this order.
const NAMES: [&str; 15] = [
    "TARGETS", "TIMESTAMP", "INCR", "ATOM", "INTEGER", "UTF8_STRING", "TEXT", "text/plain;charset=utf-8", "STRING", "MULTIPLE",
    "SAVE_TARGETS", "DELETE", "INSERT_SELECTION", "INSERT_PROPERTY", "image/png",
];
const FIRST_ATOM: u32 = 100;
/// The window of the program that holds the clipboard, and of one that asks for it.
const OWNER: u32 = 7;
const REQUESTOR: u32 = 9;
/// A window of another program, which reads whatever is copied.
const MANAGER: u32 = 0xE0_0001;
const PROPERTY: u32 = 55;
/// The server's time when the clipboard is taken.
pub(crate) const NOW: u32 = 1000;
const LIMIT: usize = 100;
const MAX_VALUE: usize = 1000;

pub(crate) fn atom(name: &str) -> u32 {
    FIRST_ATOM + NAMES.iter().position(|known| *known == name).unwrap().to::<u32>()
}

fn name(atom: u32) -> &'static str {
    NAMES[(atom - FIRST_ATOM).to::<usize>()]
}

pub(crate) fn bytes(kind: &str, data: &[u8]) -> PropertyValue {
    PropertyValue { kind: atom(kind), format: PROPERTY_FORMAT_BYTES, bytes: data.to_vec(), more: false }
}

pub(crate) fn atoms(names: &[&str]) -> PropertyValue {
    PropertyValue { kind: atom("ATOM"), format: PROPERTY_FORMAT_WORDS, bytes: units(&names.iter().map(|name| atom(name)).collect::<Vec<_>>()), more: false }
}

/// A program asks for `target`, as of server time `time`.
pub(crate) fn request(target: &str, time: u32) -> SelectionRequest {
    SelectionRequest { requestor: REQUESTOR, target: atom(target), property: PROPERTY, time }
}

fn soon() -> Instant {
    Instant::now() + Duration::from_secs(5)
}

/// The server and the program that holds the clipboard, as the tests set them up.
#[derive(Default)]
pub(crate) struct Server {
    pub(crate) calls: Vec<String>,
    /// The calls that fail, by the text they are logged with.
    pub(crate) failing: Vec<String>,
    pub(crate) owner: u32,
    /// What the owner answers each target with: a value, or None to refuse it. A target not here is not answered.
    pub(crate) answers: HashMap<u32, Option<PropertyValue>>,
    /// The events to come, the answers of the owner and the server after those queued by the test.
    pub(crate) events: VecDeque<SelectionEvent>,
    /// What comes after each time the clipboard is taken, in turn: the window that asks for the text, another program
    /// that takes the clipboard.
    pub(crate) on_own: VecDeque<Vec<SelectionEvent>>,
    /// The values the owner wrote, for `read`.
    pub(crate) written: VecDeque<PropertyValue>,
    /// The server's time `stamp` brings, and how much later the next one is; None: the server does not answer it.
    pub(crate) time: Option<u32>,
    pub(crate) tick: u32,
    /// The server gives the clipboard to someone else instead.
    pub(crate) refuse_ownership: bool,
    pub(crate) max_value: usize,
    /// How long each wait for an event could last.
    pub(crate) waits: Vec<Option<Duration>>,
    pub(crate) answered: Vec<(SelectionRequest, Option<PropertyValue>)>,
    /// What happens elsewhere while the owner is first asked for the clipboard: a key the user types meanwhile.
    pub(crate) meanwhile: Option<Box<dyn FnOnce() + Send>>,
}

impl Server {
    pub(crate) fn new() -> Server {
        Server { owner: OWNER, time: Some(NOW), max_value: MAX_VALUE, ..Server::default() }
    }

    pub(crate) fn answer(mut self, target: &str, value: Option<PropertyValue>) -> Server {
        self.answers.insert(atom(target), value);
        self
    }
}

/// A connector to `server`, and what says each of its connections was closed.
pub(crate) fn connector(server: &Arc<Mutex<Server>>) -> (SelectionConnector, mpsc::Receiver<()>) {
    let (closed, said) = mpsc::channel();
    let server = server.clone();
    let connector: SelectionConnector =
        Arc::new(move || -> Result<Box<dyn SelectionLink>, String> { Ok(Box::new(Link { server: server.clone(), closed: closed.clone() })) });
    (connector, said)
}

struct Link {
    server: Arc<Mutex<Server>>,
    /// Says the connection was closed.
    closed: mpsc::Sender<()>,
}

impl Link {
    fn call(&self, call: String) -> Result<MutexGuard<'_, Server>, String> {
        let mut server = self.server.lock().unwrap();
        let fails = server.failing.contains(&call);
        server.calls.push(call.clone());
        if fails { Err(format!("{call}: broken")) } else { Ok(server) }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.closed.send(()).ok();
    }
}

impl SelectionLink for Link {
    fn atom(&self, name: &str) -> Result<u32, String> {
        self.call(format!("atom {name}")).map(drop)?;
        Ok(atom(name))
    }

    fn owner(&self) -> Result<u32, String> {
        Ok(self.call("owner".to_owned())?.owner)
    }

    fn convert(&self, target: u32) -> Result<(), String> {
        let meanwhile = {
            let mut server = self.call(format!("convert {}", name(target)))?;
            if let Some(answer) = server.answers.get(&target).cloned() {
                server.events.push_back(SelectionEvent::Converted { target, delivered: answer.is_some() });
                server.written.extend(answer);
            }
            server.meanwhile.take()
        };
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        Ok(())
    }

    fn read(&self, limit: usize) -> Result<PropertyValue, String> {
        let mut server = self.call(format!("read {limit}"))?;
        let mut value = server.written.pop_front().unwrap();
        value.more |= value.bytes.len() > limit;
        value.bytes.truncate(limit);
        Ok(value)
    }

    fn stamp(&self) -> Result<(), String> {
        let mut server = self.call("stamp".to_owned())?;
        let time = server.time;
        server.events.extend(time.map(SelectionEvent::Stamp));
        server.time = time.map(|time| time + server.tick);
        Ok(())
    }

    fn own(&self, time: u32) -> Result<bool, String> {
        let mut server = self.call(format!("own {time}"))?;
        let then = server.on_own.pop_front().unwrap_or_default();
        server.events.extend(then);
        Ok(!server.refuse_ownership)
    }

    fn answer(&self, request: &SelectionRequest, value: Option<&PropertyValue>) -> Result<(), String> {
        let mut server = self.call(format!("answer {}", name(request.target)))?;
        server.answered.push((*request, value.cloned()));
        Ok(())
    }

    fn next_event(&self, timeout: Option<Duration>) -> Result<Option<SelectionEvent>, String> {
        let mut server = self.call(timeout.map_or("wait forever", |_| "wait").to_owned())?;
        server.waits.push(timeout);
        Ok(server.events.pop_front())
    }

    fn max_value_bytes(&self) -> usize {
        self.server.lock().unwrap().max_value
    }
    fn same_client(&self, _window: u32, requestor: u32) -> bool {
        requestor != MANAGER
    }
}

/// A link to `server`, and what says it was closed.
fn link(server: &Arc<Mutex<Server>>) -> (Box<Link>, mpsc::Receiver<()>) {
    let (closed, said) = mpsc::channel();
    (Box::new(Link { server: server.clone(), closed }), said)
}

/// The clipboard over `server`, opened, with the calls of opening forgotten, and what says its connection was closed.
fn clipboard_closing(server: Server) -> (Arc<Mutex<Server>>, X11Clipboard, mpsc::Receiver<()>) {
    let server = Arc::new(Mutex::new(server));
    let (link, said) = link(&server);
    let clipboard = X11Clipboard::open(link).unwrap();
    server.lock().unwrap().calls.clear();
    (server, clipboard, said)
}

fn opened(server: Server) -> (Arc<Mutex<Server>>, X11Clipboard) {
    let (server, clipboard, _) = clipboard_closing(server);
    (server, clipboard)
}

/// A clipboard of a little text.
fn holding_text() -> Server {
    Server::new().answer("UTF8_STRING", Some(bytes("UTF8_STRING", b"x")))
}

fn calls(server: &Arc<Mutex<Server>>) -> Vec<String> {
    server.lock().unwrap().calls.clone()
}

fn failing(server: Server, call: &str) -> Server {
    Server { failing: vec![call.to_owned()], ..server }
}

fn queue(server: &Arc<Mutex<Server>>, events: &[SelectionEvent]) {
    server.lock().unwrap().events.extend(events.iter().copied());
}

fn answered(server: &Arc<Mutex<Server>>) -> Vec<(SelectionRequest, Option<PropertyValue>)> {
    server.lock().unwrap().answered.clone()
}

/// The calls a connection makes as it opens: the atom of every name it uses.
pub(crate) fn opening_calls() -> Vec<String> {
    let names = [
        "TARGETS", "TIMESTAMP", "INCR", "ATOM", "INTEGER", "UTF8_STRING", "TEXT", "text/plain;charset=utf-8", "STRING", "TARGETS", "TIMESTAMP",
        "MULTIPLE", "SAVE_TARGETS", "DELETE", "INSERT_SELECTION", "INSERT_PROPERTY",
    ];
    names.iter().map(|name| format!("atom {name}")).collect()
}

#[test]
fn opening_asks_for_every_atom_and_a_broken_connection_is_unavailable() {
    let server = Arc::new(Mutex::new(Server::new()));
    assert!(X11Clipboard::open(link(&server).0).is_ok());
    assert_eq!(calls(&server), opening_calls());
    for name in &NAMES[..14] {
        let server = Arc::new(Mutex::new(failing(Server::new(), &format!("atom {name}"))));
        assert_eq!(X11Clipboard::open(link(&server).0).err(), Some(format!("Буфер обмена недоступен: atom {name}: broken")));
    }
}

#[test]
fn text_is_read_as_utf8() {
    let (server, mut clipboard) = opened(Server::new().answer("UTF8_STRING", Some(bytes("UTF8_STRING", "привет".as_bytes()))));
    assert_eq!(clipboard.read_text(LIMIT, soon()), Ok("привет".to_owned()));
    assert_eq!(calls(&server), ["owner", "convert UTF8_STRING", "wait", "read 400"]);
}

#[test]
fn latin1_text_is_read_when_utf8_is_refused() {
    let server = Server::new().answer("UTF8_STRING", None).answer("STRING", Some(bytes("STRING", &[b'c', b'a', b'f', 0xE9])));
    let (server, mut clipboard) = opened(server);
    // An event of no interest and the answer to another question come first.
    queue(&server, &[SelectionEvent::Other, SelectionEvent::Converted { target: atom("STRING"), delivered: true }]);
    assert_eq!(clipboard.read_text(LIMIT, soon()), Ok("café".to_owned()));
    assert_eq!(calls(&server), ["owner", "convert UTF8_STRING", "wait", "wait", "wait", "convert STRING", "wait", "read 400"]);
}

#[test]
fn an_empty_clipboard_and_one_without_text_read_as_empty() {
    let (server, mut clipboard) = opened(Server { owner: 0, ..Server::new() });
    assert_eq!(clipboard.read_text(LIMIT, soon()), Ok(String::new()));
    assert_eq!(calls(&server), ["owner"]);
    let (server, mut clipboard) = opened(Server::new().answer("UTF8_STRING", None).answer("STRING", None));
    assert_eq!(clipboard.read_text(LIMIT, soon()), Ok(String::new()));
    assert_eq!(calls(&server), ["owner", "convert UTF8_STRING", "wait", "convert STRING", "wait"]);
}

#[test]
fn text_longer_than_the_limit_is_refused() {
    let refused = Err("В буфере обмена больше 3 символов".to_owned());
    let incremental = PropertyValue { kind: atom("INCR"), format: PROPERTY_FORMAT_WORDS, bytes: units(&[100_000]), more: false };
    for value in [incremental, bytes("UTF8_STRING", b"abcdefghijklm"), bytes("UTF8_STRING", b"abcd")] {
        let (_, mut clipboard) = opened(Server::new().answer("UTF8_STRING", Some(value)));
        assert_eq!(clipboard.read_text(3, soon()), refused);
    }
    let (_, mut clipboard) = opened(Server::new().answer("UTF8_STRING", Some(bytes("UTF8_STRING", "абв".as_bytes()))));
    assert_eq!(clipboard.read_text(3, soon()), Ok("абв".to_owned()));
}

#[test]
fn an_owner_that_does_not_answer_is_late() {
    let (server, mut clipboard) = opened(Server::new());
    assert_eq!(clipboard.read_text(LIMIT, soon()), Err("Буфер обмена не ответил вовремя".to_owned()));
    assert_eq!(calls(&server), ["owner", "convert UTF8_STRING", "wait"]);
}

#[test]
fn a_broken_connection_is_unavailable_when_reading() {
    for call in ["owner", "convert UTF8_STRING", "wait", "read 400"] {
        let (_, mut clipboard) = opened(failing(holding_text(), call));
        assert_eq!(clipboard.read_text(LIMIT, soon()), Err(format!("Буфер обмена недоступен: {call}: broken")));
    }
}

/// What a clipboard of text and a picture lists, with a target listed twice and targets that are no data.
fn holding_text_and_picture() -> Server {
    let listed = atoms(&["TARGETS", "TIMESTAMP", "UTF8_STRING", "MULTIPLE", "UTF8_STRING", "image/png", "SAVE_TARGETS"]);
    Server::new()
        .answer("TARGETS", Some(listed))
        .answer("UTF8_STRING", Some(bytes("UTF8_STRING", b"copied")))
        .answer("image/png", Some(bytes("image/png", &[0x89, b'P', b'N', b'G'])))
}

#[test]
fn a_snapshot_keeps_every_target_whole() {
    let (server, mut clipboard) = opened(holding_text_and_picture());
    let saved = clipboard.snapshot(soon()).unwrap().unwrap();
    assert_eq!(
        saved.items,
        [(atom("UTF8_STRING"), bytes("UTF8_STRING", b"copied")), (atom("image/png"), bytes("image/png", &[0x89, b'P', b'N', b'G']))]
    );
    assert_eq!(
        calls(&server),
        ["owner", "convert TARGETS", "wait", "read 4096", "convert UTF8_STRING", "wait", "read 1000", "convert image/png", "wait", "read 1000"]
    );
}

#[test]
fn a_snapshot_of_an_empty_clipboard_is_none() {
    let (server, mut clipboard) = opened(Server { owner: 0, ..Server::new() });
    assert_eq!(clipboard.snapshot(soon()), Ok(None));
    assert_eq!(calls(&server), ["owner"]);
}

#[test]
fn a_clipboard_that_cannot_be_read_whole_is_refused() {
    let not_whole = Err(NOT_WHOLE.to_owned());
    let picture = |value: Option<PropertyValue>| holding_text_and_picture().answer("image/png", value);
    let incremental = PropertyValue { kind: atom("INCR"), format: PROPERTY_FORMAT_WORDS, bytes: units(&[100_000]), more: false };
    let cases = [
        holding_text_and_picture().answer("TARGETS", None),
        holding_text_and_picture().answer("TARGETS", Some(bytes("ATOM", b"abcd"))),
        holding_text_and_picture().answer("TARGETS", Some(incremental.clone())),
        picture(Some(incremental)),
        picture(Some(bytes("image/png", &[0; MAX_VALUE + 1]))),
    ];
    for server in cases {
        let (_, mut clipboard) = opened(server);
        assert_eq!(clipboard.snapshot(soon()), not_whole);
    }
}

#[test]
fn a_target_its_owner_refuses_is_left_out() {
    let (_, mut clipboard) = opened(holding_text_and_picture().answer("image/png", None));
    let saved = clipboard.snapshot(soon()).unwrap().unwrap();
    assert_eq!(saved.items, [(atom("UTF8_STRING"), bytes("UTF8_STRING", b"copied"))]);
}

#[test]
fn a_connection_is_opened_for_the_clipboard() {
    let server = Arc::new(Mutex::new(Server::new()));
    let (connector, said) = connector(&server);
    assert!(X11Clipboard::connect(&connector).is_ok());
    assert_eq!(calls(&server).len(), 16);
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    let refused: SelectionConnector = Arc::new(|| Err("no display".to_owned()));
    assert_eq!(X11Clipboard::connect(&refused).err(), Some("Буфер обмена недоступен: no display".to_owned()));
}

#[test]
fn a_snapshot_of_an_owner_that_does_not_answer_is_late() {
    let late = Err("Буфер обмена не ответил вовремя, поэтому текст не вставлен".to_owned());
    let mut silent = holding_text_and_picture();
    silent.answers.remove(&atom("TARGETS"));
    let mut slow = holding_text_and_picture();
    slow.answers.remove(&atom("image/png"));
    for server in [silent, slow] {
        let (_, mut clipboard) = opened(server);
        assert_eq!(clipboard.snapshot(soon()), late);
    }
    let (_, mut clipboard) = opened(failing(holding_text_and_picture(), "owner"));
    assert_eq!(clipboard.snapshot(soon()), Err("Буфер обмена недоступен: owner: broken".to_owned()));
}

#[test]
fn lent_text_is_answered_for_each_text_target() {
    let (server, mut clipboard) = opened(Server::new());
    // An event that comes before the server's time is passed by.
    queue(&server, &[SelectionEvent::Other]);
    assert_eq!(clipboard.lend("café", soon()), Ok(()));
    assert_eq!(calls(&server), ["stamp", "wait", "wait", "own 1000"]);
    let obsolete = SelectionRequest { property: 0, ..request("UTF8_STRING", 0) };
    queue(
        &server,
        &[
            SelectionEvent::Requested(request("TARGETS", NOW)),
            SelectionEvent::Requested(request("TIMESTAMP", NOW + 1)),
            SelectionEvent::Requested(obsolete),
            SelectionEvent::Requested(request("TEXT", NOW)),
            SelectionEvent::Requested(request("text/plain;charset=utf-8", NOW)),
            SelectionEvent::Requested(request("STRING", NOW)),
            SelectionEvent::Requested(request("image/png", NOW)),
            SelectionEvent::Requested(request("UTF8_STRING", NOW - 1)),
        ],
    );
    assert_eq!(clipboard.serve(soon(), None), Ok(()));
    let utf8 = |kind: &str| bytes(kind, "café".as_bytes());
    assert_eq!(
        answered(&server),
        [
            (request("TARGETS", NOW), Some(atoms(&["TARGETS", "TIMESTAMP", "UTF8_STRING", "TEXT", "text/plain;charset=utf-8", "STRING"]))),
            (request("TIMESTAMP", NOW + 1), Some(PropertyValue { kind: atom("INTEGER"), format: PROPERTY_FORMAT_WORDS, bytes: units(&[NOW]), more: false })),
            (SelectionRequest { property: atom("UTF8_STRING"), ..obsolete }, Some(utf8("UTF8_STRING"))),
            (request("TEXT", NOW), Some(utf8("UTF8_STRING"))),
            (request("text/plain;charset=utf-8", NOW), Some(utf8("text/plain;charset=utf-8"))),
            (request("STRING", NOW), Some(bytes("STRING", &[b'c', b'a', b'f', 0xE9]))),
            (request("image/png", NOW), None),
            (request("UTF8_STRING", NOW - 1), None),
        ]
    );
}

#[test]
fn text_beyond_latin1_is_not_offered_as_string() {
    let (server, mut clipboard) = opened(Server::new());
    assert_eq!(clipboard.lend("привет", soon()), Ok(()));
    queue(&server, &[SelectionEvent::Requested(request("TARGETS", 0))]);
    assert_eq!(clipboard.serve(soon(), None), Ok(()));
    assert_eq!(answered(&server), [(request("TARGETS", 0), Some(atoms(&["TARGETS", "TIMESTAMP", "UTF8_STRING", "TEXT", "text/plain;charset=utf-8"])))]);
}

#[test]
fn a_clipboard_that_cannot_be_taken_leaves_the_text_out() {
    let (_, mut clipboard) = opened(Server { refuse_ownership: true, ..Server::new() });
    assert_eq!(clipboard.lend("x", soon()), Err("Буфер обмена не удалось занять, поэтому текст не вставлен".to_owned()));
    let (_, mut clipboard) = opened(Server { time: None, ..Server::new() });
    assert_eq!(clipboard.lend("x", soon()), Err("X-сервер не ответил вовремя".to_owned()));
    for call in ["stamp", "wait", "own 1000"] {
        let (_, mut clipboard) = opened(failing(Server::new(), call));
        assert_eq!(clipboard.lend("x", soon()), Err(format!("Буфер обмена недоступен: {call}: broken")));
    }
}

#[test]
fn a_request_before_the_clipboard_is_taken_is_refused() {
    let (server, mut clipboard) = opened(Server::new());
    queue(&server, &[SelectionEvent::Requested(request("UTF8_STRING", 0))]);
    assert_eq!(clipboard.serve(soon(), None), Ok(()));
    assert_eq!(answered(&server), [(request("UTF8_STRING", 0), None)]);
}

#[test]
fn serving_ends_soon_after_the_text_is_taken() {
    let (server, mut clipboard) = opened(Server::new());
    assert_eq!(clipboard.lend("x", soon()), Ok(()));
    server.lock().unwrap().waits.clear();
    queue(&server, &[SelectionEvent::Requested(request("UTF8_STRING", 0)), SelectionEvent::Requested(request("UTF8_STRING", 0))]);
    assert_eq!(clipboard.serve(soon(), Some(Duration::ZERO)), Ok(()));
    let waits = server.lock().unwrap().waits.clone();
    assert_eq!(waits.len(), 3);
    assert!(waits[0] > Some(Duration::from_secs(1)));
    assert_eq!(waits[1..], [Some(Duration::ZERO), Some(Duration::ZERO)]);
    assert_eq!(answered(&server).len(), 2);
}

#[test]
fn a_clipboard_manager_that_takes_the_text_first_does_not_end_the_wait_for_the_window() {
    let serving = |window: Option<u32>| {
        let (server, mut clipboard) = opened(Server::new());
        clipboard.wait_for(window);
        assert_eq!(clipboard.lend("x", soon()), Ok(()));
        server.lock().unwrap().waits.clear();
        let manager = SelectionRequest { requestor: MANAGER, ..request("UTF8_STRING", 0) };
        queue(&server, &[SelectionEvent::Requested(manager), SelectionEvent::Requested(request("UTF8_STRING", 0))]);
        assert_eq!(clipboard.serve(soon(), Some(Duration::ZERO)), Ok(()));
        assert_eq!(answered(&server).len(), 2, "a manager gets the text all the same");
        let waits = server.lock().unwrap().waits.clone();
        waits.iter().take_while(|wait| **wait > Some(Duration::from_secs(1))).count()
    };
    assert_eq!(serving(Some(1 << 21)), 2, "the wait goes on past the manager, up to the window's request");
    assert_eq!(serving(None), 1, "with no window known, whoever asks counts");
}

#[test]
fn serving_ends_when_another_program_takes_the_clipboard() {
    let (server, mut clipboard) = opened(Server::new());
    assert_eq!(clipboard.lend("x", soon()), Ok(()));
    queue(&server, &[SelectionEvent::Cleared, SelectionEvent::Requested(request("UTF8_STRING", 0))]);
    assert_eq!(clipboard.serve(soon(), None), Ok(()));
    assert!(answered(&server).is_empty());
    assert_eq!(server.lock().unwrap().events.len(), 1);
    // A copy made meanwhile is the user's: nothing is given back over it.
    let saved = SavedClipboard { items: vec![(atom("UTF8_STRING"), bytes("UTF8_STRING", b"copied"))] };
    server.lock().unwrap().calls.clear();
    assert!(clipboard.give_back(Some(saved), soon()).unwrap().is_none());
    assert!(calls(&server).is_empty());
}

#[test]
fn a_copy_made_as_the_clipboard_is_given_back_is_left_alone() {
    let (server, mut clipboard) = opened(Server::new());
    assert_eq!(clipboard.lend("x", soon()), Ok(()));
    // Another program takes the clipboard once the serving is over, before the server tells its time for the giving back.
    queue(&server, &[SelectionEvent::Cleared]);
    server.lock().unwrap().calls.clear();
    let saved = SavedClipboard { items: vec![(atom("UTF8_STRING"), bytes("UTF8_STRING", b"copied"))] };
    assert!(clipboard.give_back(Some(saved), soon()).unwrap().is_none());
    assert_eq!(calls(&server), ["stamp", "wait", "wait"], "not taken over the copy");
}

#[test]
fn serving_over_a_broken_connection_is_unavailable() {
    let (_, mut clipboard) = opened(failing(Server::new(), "wait"));
    assert_eq!(clipboard.serve(soon(), None), Err("Буфер обмена недоступен: wait: broken".to_owned()));
    let (server, mut clipboard) = opened(failing(Server::new(), "answer UTF8_STRING"));
    queue(&server, &[SelectionEvent::Requested(request("UTF8_STRING", 0))]);
    assert_eq!(clipboard.serve(soon(), None), Err("Буфер обмена недоступен: answer UTF8_STRING: broken".to_owned()));
}

#[test]
fn the_saved_clipboard_is_given_back_and_kept_until_taken() {
    let (server, mut clipboard, said) = clipboard_closing(holding_text_and_picture());
    let saved = clipboard.snapshot(soon()).unwrap();
    assert_eq!(clipboard.lend("x", soon()), Ok(()));
    server.lock().unwrap().calls.clear();
    server.lock().unwrap().time = Some(NOW + 5);
    let kept = clipboard.give_back(saved, soon()).unwrap().unwrap();
    assert_eq!(calls(&server), ["stamp", "wait", "own 1005"]);
    queue(&server, &[SelectionEvent::Requested(request("TARGETS", 0)), SelectionEvent::Requested(request("image/png", 0)), SelectionEvent::Cleared]);
    kept.keep();
    said.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        answered(&server),
        [
            (request("TARGETS", 0), Some(atoms(&["TARGETS", "TIMESTAMP", "UTF8_STRING", "image/png"]))),
            (request("image/png", 0), Some(bytes("image/png", &[0x89, b'P', b'N', b'G']))),
        ]
    );
}

#[test]
fn an_empty_clipboard_is_given_back_by_letting_it_go() {
    let (server, mut clipboard, said) = clipboard_closing(Server::new());
    assert_eq!(clipboard.lend("x", soon()), Ok(()));
    server.lock().unwrap().calls.clear();
    assert!(clipboard.give_back(None, soon()).unwrap().is_none());
    assert!(calls(&server).is_empty());
    said.recv_timeout(Duration::from_secs(5)).unwrap();
}

#[test]
fn a_clipboard_not_taken_back_is_not_kept() {
    let saved = || Some(SavedClipboard { items: vec![(atom("UTF8_STRING"), bytes("UTF8_STRING", b"copied"))] });
    let (server, clipboard) = opened(Server::new());
    server.lock().unwrap().refuse_ownership = true;
    assert!(clipboard.give_back(saved(), soon()).unwrap().is_none());
    let (_, clipboard) = opened(failing(Server::new(), "stamp"));
    assert_eq!(clipboard.give_back(saved(), soon()).err(), Some("Буфер обмена недоступен: stamp: broken".to_owned()));
}

#[test]
fn a_kept_clipboard_stops_with_its_connection() {
    let (server, mut clipboard) = opened(Server::new());
    assert_eq!(clipboard.lend("x", soon()), Ok(()));
    server.lock().unwrap().calls.clear();
    // The server has nothing more to say: the connection is gone.
    clipboard.serve_until_cleared();
    assert_eq!(calls(&server), ["wait forever"]);
    let (server, mut clipboard) = opened(failing(Server::new(), "answer UTF8_STRING"));
    assert_eq!(clipboard.lend("x", soon()), Ok(()));
    server.lock().unwrap().calls.clear();
    queue(&server, &[SelectionEvent::Requested(request("UTF8_STRING", 0)), SelectionEvent::Requested(request("UTF8_STRING", 0))]);
    clipboard.serve_until_cleared();
    assert_eq!(calls(&server), ["wait forever", "answer UTF8_STRING"]);
}

#[test]
fn a_thread_the_system_refuses_is_logged() {
    thread_refused(io::Error::other("no threads"));
}

#[test]
fn server_time_wraps_around() {
    assert!(earlier(5, 10));
    assert!(!earlier(10, 10));
    assert!(!earlier(10, 5));
    assert!(earlier(u32::MAX, 3));
    assert!(!earlier(3, u32::MAX));
}
