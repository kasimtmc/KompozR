//! The server's child processes (its rust-analyzers: the proxied one, the shadow's) and how they end: at the
//! editor's `exit` (or its stream's end) each is told `exit`, all of them are waited for until one deadline, and
//! those still running then are killed. An editor gives a server about two seconds after `exit` before it kills it
//! (and so leaves its children behind): the server's own deadline is shorter.

use crate::json::Json;
use crate::rpc;
use std::io::Read;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// How long the children get, together, to exit after the editor's `exit` before they are killed.
pub const EXIT_GRACE: Duration = Duration::from_millis(1500);

/// A child process speaking LSP: the process, and the sender of its messages (dropped: its stdin closed once what
/// was sent is written).
pub struct Process {
    pub child: Child,
    pub tx: Option<Sender<Json>>,
}

impl Process {
    pub fn new(child: Child, tx: Sender<Json>) -> Process {
        Process { child, tx: Some(tx) }
    }

    /// Sends it a message (none once it is being stopped).
    pub fn send(&self, m: Json) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(m);
        }
    }
}

/// Stops `processes` together: each told `exit` (its stdin closed after it), all waited for until `deadline`, the
/// ones still running then killed (and reaped). Returns by `deadline` and the kills.
pub fn stop_all(processes: Vec<Process>, deadline: Instant) {
    let mut children: Vec<Child> = processes
        .into_iter()
        .map(|mut p| {
            p.send(rpc::notification("exit", Json::Null));
            p.tx = None;
            p.child
        })
        .collect();
    loop {
        // (gone, or not waitable: either way nothing to wait for)
        children.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        if children.is_empty() || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for mut c in children {
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// `cmd`'s output, as [`Command::output`] gives it (its stdout and stderr read whole), but given up once `stop` is
/// set: the command killed and reaped, an error returned (a worker's step that runs a command ends when the worker
/// is stopped, leaving no process behind).
pub fn output_until(cmd: &mut Command, stop: &AtomicBool) -> std::io::Result<Output> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut out);
            }
            out
        })
    };
    let stdout = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let stderr = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if stop.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "stopped"));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    Ok(Output { status, stdout: stdout.join().unwrap_or_default(), stderr: stderr.join().unwrap_or_default() })
}

/// Waits for `thread` until `deadline`: joined when it has ended by then, else left to end with the process (a
/// thread can't be stopped from outside; one that checks its stop flag between steps ends at its next one).
pub fn join_until(thread: std::thread::JoinHandle<()>, deadline: Instant) {
    while !thread.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    if thread.is_finished() {
        let _ = thread.join();
    }
}

// (the tests run Unix commands: `sleep`, `echo`, `cat`, `kill`)
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A command that runs on is killed once the flag is set; one that ends gives its output.
    #[test]
    fn output_until_stops_a_running_command() {
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let r = output_until(Command::new("sleep").arg("60"), &stop);
        assert!(r.is_err() && started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        let out = output_until(Command::new("echo").arg("hi"), &AtomicBool::new(false)).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, b"hi\n");
    }

    /// A child that reads nothing and never exits by itself: killed at the deadline, reaped.
    #[test]
    fn a_child_that_ignores_exit_is_killed_at_the_deadline() {
        let child = Command::new("sleep").arg("60").stdin(Stdio::piped()).spawn().unwrap();
        let pid = child.id();
        let (tx, _rx) = std::sync::mpsc::channel();
        let started = Instant::now();
        stop_all(vec![Process::new(child, tx)], Instant::now() + Duration::from_millis(300));
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(300) && took < Duration::from_secs(2), "{took:?}");
        // (reaped: no such process, not even a zombie)
        let alive = Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status();
        assert!(alive.is_ok_and(|s| !s.success()), "pid {pid} still there");
    }

    /// A child that exits when its stdin ends: not waited for to the deadline.
    #[test]
    fn a_child_that_exits_is_not_waited_for() {
        let mut child = Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let tx = rpc::writer(child.stdin.take().unwrap());
        let started = Instant::now();
        stop_all(vec![Process::new(child, tx)], Instant::now() + Duration::from_secs(5));
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    }
}
