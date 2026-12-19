//! (stage 20 WP4) A D-Bus of a test's own: a `dbus-daemon` started on an abstract socket, nothing of the desktop's
//! touched — what the core's D-Bus tests and the KompozR libraries' (the secret store's Secret Service, the
//! notifications' server, the tray's watcher, polkit, feedbackd …) play the desktop's services on.
//!
//! Without `dbus-daemon` [`TestBus::start`] gives none (the test skipped, said on stdout), unless
//! `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

use super::Connection;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How long a test waits for the bus, and for what it was told to come.
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// A dbus-daemon of the tests' own, on an abstract socket, stopped (and its directory gone) when dropped.
pub struct TestBus {
    child: Child,
    /// Its address (`unix:abstract=…`).
    pub address: String,
    dir: PathBuf,
}

impl TestBus {
    /// One started; none without dbus-daemon (a failure with KOMPOZ_DBUS_REQUIRED=1).
    pub fn start() -> Option<TestBus> {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("kompoz-tests-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst));
        let address = format!("unix:abstract={name}");
        let dir = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\" \
                 \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
                 <busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth>\
                 <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
                 <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>\n"
            ),
        )
        .unwrap();
        let spawned = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--nopidfile"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => Some(TestBus { child, address, dir }),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                if std::env::var_os("KOMPOZ_DBUS_REQUIRED").is_some_and(|v| v == "1") {
                    panic!("no dbus-daemon ({e}), and KOMPOZ_DBUS_REQUIRED=1");
                }
                println!("  (no dbus-daemon: skipped)");
                None
            }
        }
    }

    /// A connection to it, once it listens.
    pub fn connect(&self) -> Connection {
        let start = Instant::now();
        loop {
            match Connection::open(&self.address) {
                Ok(c) => return c,
                Err(e) if start.elapsed() > TIMEOUT => panic!("the test bus doesn't answer: {e}"),
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }
}

impl Drop for TestBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Until `done`, at most `timeout`; whether it was.
pub fn wait_for(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    done()
}

/// Runs the tests of a `harness = false` test program in sequence, those whose names contain one of the command
/// line's filters (all without one), and exits with 1 if one failed.
pub fn run_tests(tests: &[(&str, fn())]) {
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = 0;
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        let ok = std::panic::catch_unwind(test).is_ok();
        failed += usize::from(!ok);
        println!("{} {name}", if ok { "ok    " } else { "FAILED" });
    }
    if failed > 0 {
        std::process::exit(1);
    }
}
