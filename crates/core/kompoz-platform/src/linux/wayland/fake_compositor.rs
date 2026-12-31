//! (tests) A compositor of a test's own on the other end of a socket: the globals it is made with told on the
//! registry, each `wl_display.sync` answered, every request read recorded (its object, opcode and argument words);
//! the events the test sends written as the protocol's wire format. What it serves is only what a test needs of
//! the platform's input, its windows' objects made by the test itself (no buffers, no GPU).

use super::ffi::{Connection, Interface};
use super::generated::WlSurface;
use super::{Role, WaylandPlatform, Window};
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// The window of `role` on `surface`, made by the test (no buffers, nothing committed).
pub(super) fn window_of(p: &WaylandPlatform, surface: WlSurface, role: Role) -> Window {
    Window {
        icon: None,
        appmenu: None,
        edges: Default::default(),
        input_shape: None,
        frame_callback: None,
        inhibitor: None,
        exported: None,
        imported: None,
        blur: None,
        blur_applied: None,
        role,
        viewport: None,
        _fractional: None,
        commits: super::ffi::CommitGate::new(&p.connection, &surface),
        surface: std::rc::Rc::new(surface),
    }
}

/// A request read: the object's id, the opcode, its arguments' words (a string: its length, then its bytes in words).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Request {
    pub object: u32,
    pub opcode: u16,
    pub args: Vec<u32>,
}

/// An event's argument, as the wire has it.
pub(super) enum Arg {
    Uint(u32),
    Fixed(f64),
}

pub(super) struct FakeCompositor {
    /// The globals: their interfaces and versions (the global's name: its place in the list, from 1).
    globals: Vec<(&'static Interface, u32)>,
    requests: Arc<Mutex<Vec<Request>>>,
    /// Its end of the socket, for the test's events (written while the client waits on nothing: never at the
    /// same time as the thread's answers, which come only while the client is in a roundtrip).
    socket: UnixStream,
    thread: Option<JoinHandle<()>>,
    /// The next id of an object the compositor makes (the server's range).
    next_id: u32,
}

impl FakeCompositor {
    /// A compositor with `globals`, and the client's connection to it.
    pub fn new(globals: &[(&'static Interface, u32)]) -> (FakeCompositor, Connection) {
        let (client, server) = UnixStream::pair().expect("a socket pair");
        let connection = Connection::connect_to_fd(OwnedFd::from(client)).expect("libwayland-client");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let globals = globals.to_vec();
        let (read, told, list) = (server.try_clone().expect("the socket again"), requests.clone(), globals.clone());
        let thread = std::thread::spawn(move || serve(read, &told, &list));
        let fake = FakeCompositor { globals, requests, socket: server, thread: Some(thread), next_id: 0xff00_0000 };
        (fake, connection)
    }

    /// The requests read so far (all those sent before the client's last roundtrip).
    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }

    /// The id the client bound global `interface` with.
    pub fn bound(&self, interface: &Interface) -> u32 {
        let name = 1 + self.globals.iter().position(|(i, _)| std::ptr::eq(*i, interface)).expect("a global") as u32;
        let registry = self.made_by(1, request_opcode(&super::generated::WL_DISPLAY_INTERFACE, "get_registry"), 0);
        // (wl_registry.bind: the name, the interface's name as a string, its version, the new id)
        let bind = self.requests().into_iter().find(|r| r.object == registry && r.opcode == 0 && r.args[0] == name);
        *bind.expect("the global bound").args.last().unwrap()
    }

    /// The id of the object request `opcode` of `object` made (its argument `at` the new id), the first time.
    pub fn made_by(&self, object: u32, opcode: u16, at: usize) -> u32 {
        let made = self.requests().into_iter().find(|r| r.object == object && r.opcode == opcode);
        made.unwrap_or_else(|| panic!("request {opcode} of object {object}")).args[at]
    }

    /// The id the next object the compositor makes (an event's new id) has, taken.
    pub fn new_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }

    /// Event `name` of `interface` sent on `object`.
    pub fn send(&mut self, object: u32, interface: &Interface, name: &str, args: &[Arg]) {
        let opcode = interface.events().iter().position(|m| m.name().to_bytes() == name.as_bytes());
        let opcode = opcode.unwrap_or_else(|| panic!("event {name}")) as u16;
        let mut words = Vec::new();
        for a in args {
            match *a {
                Arg::Uint(v) => words.push(v),
                Arg::Fixed(v) => words.push((v * 256.0) as i32 as u32),
            }
        }
        self.socket.write_all(&message(object, opcode, &words)).expect("an event written");
    }
}

impl Drop for FakeCompositor {
    /// (after the client's connection is gone: its thread ends as the socket closes)
    fn drop(&mut self) {
        let _ = self.socket.shutdown(std::net::Shutdown::Both);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Request `name`'s opcode in `interface`.
pub(super) fn request_opcode(interface: &Interface, name: &str) -> u16 {
    let at = interface.requests().iter().position(|m| m.name().to_bytes() == name.as_bytes());
    at.unwrap_or_else(|| panic!("request {name}")) as u16
}

fn string(words: &mut Vec<u32>, s: &str) {
    let mut bytes = s.as_bytes().to_vec();
    bytes.push(0);
    words.push(bytes.len() as u32);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    words.extend(bytes.chunks(4).map(|c| u32::from_ne_bytes(c.try_into().unwrap())));
}

fn message(object: u32, opcode: u16, words: &[u32]) -> Vec<u8> {
    let size = 8 + 4 * words.len() as u32;
    [object, (size << 16) | u32::from(opcode)].iter().chain(words).flat_map(|w| w.to_ne_bytes()).collect()
}

/// The thread: requests read until the client goes; the registry's globals told, syncs answered.
fn serve(mut socket: UnixStream, requests: &Mutex<Vec<Request>>, globals: &[(&'static Interface, u32)]) {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match socket.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
        }
        let word = |b: &[u8], at: usize| u32::from_ne_bytes(b[at..at + 4].try_into().unwrap());
        while bytes.len() >= 8 {
            let size = (word(&bytes, 4) >> 16) as usize;
            if size < 8 || bytes.len() < size {
                break;
            }
            let object = word(&bytes, 0);
            let opcode = (word(&bytes, 4) & 0xffff) as u16;
            let args: Vec<u32> = (8..size).step_by(4).map(|at| word(&bytes, at)).collect();
            bytes.drain(..size);
            let mut answer = Vec::new();
            match (object, opcode) {
                // wl_display.sync: done, the callback's id let go.
                (1, 0) => {
                    answer.extend(message(args[0], 0, &[0]));
                    answer.extend(message(1, 1, &[args[0]]));
                }
                // wl_display.get_registry: the globals.
                (1, 1) => {
                    for (i, (interface, version)) in globals.iter().enumerate() {
                        let mut words = vec![i as u32 + 1];
                        string(&mut words, interface.name().to_str().unwrap());
                        words.push(*version);
                        answer.extend(message(args[0], 0, &words));
                    }
                }
                _ => {}
            }
            requests.lock().unwrap().push(Request { object, opcode, args });
            if !answer.is_empty() && socket.write_all(&answer).is_err() {
                return;
            }
        }
    }
}
