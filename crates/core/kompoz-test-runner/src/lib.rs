//! The runner of KompozR's `harness = false` test programs: the one loop every such program's `main` runs its tests
//! through.
//!
//! Composition runs on one thread, so a test program of the UI runs its tests one after the other on the thread its
//! `main` is on (Rust's default harness runs them on threads side by side). This is that loop, once:
//!
//! - the tests named by the program's arguments run (a test runs when its name contains one of them; all without
//!   any; arguments starting with `-` are cargo's and are left alone), in the order given;
//! - a test that panics has failed: `FAILED <name>` and the others go on; `ok     <name>` otherwise; a line with
//!   the counts at the end, and the exit code 1 if one failed;
//! - **no test waits forever**: each has a deadline ([`DEFAULT_DEADLINE`]; `KOMPOZ_TEST_DEADLINE=<seconds>` in the
//!   environment sets another default; a program gives a slow test its own with [`Runner::deadline_of`]). A test
//!   still running past it ends the program at once, with the exit code [`TIMED_OUT_EXIT_CODE`], after saying on the
//!   standard error which test it was, its last step if it named any ([`step`]), and what every thread of the program
//!   was doing: its stack, the test's own thread first (Linux, Android and macOS; elsewhere the threads aren't read).
//!   A test that hangs costs its deadline, not the hours a CI job is given, and leaves the place it hung at in the
//!   log.
//!
//! ```no_run
//! fn adds() {
//!     assert_eq!(1 + 1, 2);
//! }
//! fn main() {
//!     kompoz_test_runner::run(&[("adds", adds)]);
//! }
//! ```
//!
//! A program whose tests aren't plain functions — closures over what `main` set up, tests skipped for a reason, a
//! verdict of its own at the end — drives a [`Run`]: [`Runner::start`], [`Run::test`] for each, [`Run::finish`].
//!
//! A UI test program makes its thread the UI thread first (`kompoz_runtime::set_ui_thread()`); `kompoz-test`'s
//! `run_tests` and `tests!` do both.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
#[cfg(not(target_family = "wasm"))]
use std::{fmt::Write as _, sync::Condvar, time::Instant};

mod threads;

/// How long a test may run unless it is given another deadline: five minutes, several times what the slowest of
/// KompozR's own tests but the showcase's pictures take on CI's slowest runner.
pub const DEFAULT_DEADLINE: Duration = Duration::from_secs(300);

/// The environment variable that sets another default deadline, in seconds (a slow machine, a debugger; a short
/// one to see where a test hangs).
pub const DEADLINE_ENV: &str = "KOMPOZ_TEST_DEADLINE";

/// The exit code of a program ended for a test past its deadline (as `timeout`'s).
pub const TIMED_OUT_EXIT_CODE: i32 = 124;

/// Whether a test past its deadline is reported with every thread's stack on this platform (Linux, Android, macOS).
pub const THREAD_STACKS: bool = threads::READS_STACKS;

/// Runs `tests` (see the [crate]'s rules) and exits with 1 if one failed.
pub fn run(tests: &[(&str, fn())]) {
    Runner::new().run(tests).exit_if_failed();
}

/// Says what the running test does now (`"opening the stream"`, `"waiting for the first frame"`): the step a test
/// past its deadline is reported with. Each test starts with none.
pub fn step(what: impl Into<String>) {
    lock().step = Some(what.into());
}

/// How a test program's tests run: which of them, and their deadlines.
#[derive(Clone, Debug)]
pub struct Runner {
    filters: Vec<String>,
    deadline: Duration,
    deadlines: Vec<(String, Duration)>,
}

impl Default for Runner {
    fn default() -> Runner {
        Runner::new()
    }
}

impl Runner {
    /// The program's arguments as its filters, the default deadline ([`DEFAULT_DEADLINE`], or [`DEADLINE_ENV`]'s).
    pub fn new() -> Runner {
        let deadline = std::env::var(DEADLINE_ENV)
            .ok()
            .and_then(|seconds| seconds.trim().parse::<u64>().ok())
            .filter(|&seconds| seconds > 0)
            .map_or(DEFAULT_DEADLINE, Duration::from_secs);
        Runner {
            filters: std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect(),
            deadline,
            deadlines: Vec::new(),
        }
    }

    /// Other filters than the program's arguments (where a program has none: a page's on the web).
    pub fn filters(mut self, filters: Vec<String>) -> Runner {
        self.filters = filters;
        self
    }

    /// Another deadline for this program's tests (the environment's, if set, still wins: it is the user's).
    pub fn deadline(mut self, deadline: Duration) -> Runner {
        if std::env::var_os(DEADLINE_ENV).is_none() {
            self.deadline = deadline;
        }
        self
    }

    /// The deadline of the test named `test` alone (one known to take long), whatever the default is.
    pub fn deadline_of(mut self, test: &str, deadline: Duration) -> Runner {
        self.deadlines.push((test.to_string(), deadline));
        self
    }

    /// Starts a run whose tests the program gives one by one ([`Run::test`]).
    pub fn start(self) -> Run {
        Run { watchdog: Watchdog::start(), runner: self, ran: 0, failed: Vec::new() }
    }

    /// Runs `tests` in order and says the counts.
    pub fn run(self, tests: &[(&str, fn())]) -> Outcome {
        let mut run = self.start();
        for (name, test) in tests {
            run.test(name, test);
        }
        run.finish()
    }
}

/// A run in progress: the tests given to it run at once, on the caller's thread.
pub struct Run {
    runner: Runner,
    ran: usize,
    failed: Vec<String>,
    watchdog: Watchdog,
}

impl Run {
    /// Whether the filters name `name` (a test's, or anything a program runs by name).
    pub fn selects(&self, name: &str) -> bool {
        self.runner.filters.is_empty() || self.runner.filters.iter().any(|f| name.contains(f.as_str()))
    }

    /// Runs `test` under its deadline if the filters name it: whether it passed (didn't panic); `None` if it wasn't
    /// run.
    pub fn test(&mut self, name: &str, test: impl FnOnce()) -> Option<bool> {
        if !self.selects(name) {
            return None;
        }
        let passed = self.under_deadline(name, test).is_ok();
        self.ran += 1;
        if passed {
            println!("ok     {name}");
        } else {
            println!("FAILED {name}");
            self.failed.push(name.to_string());
        }
        Some(passed)
    }

    /// Runs `test` under the deadline of the test named `name` and gives what it returned, or its panic; nothing is
    /// printed nor counted: for a program that says and counts its tests' outcomes its own way (checks that fail
    /// without a panic, a page's output on the web) and asks [`Run::selects`] itself.
    pub fn under_deadline<T>(&self, name: &str, test: impl FnOnce() -> T) -> std::thread::Result<T> {
        let deadline = self.runner.deadlines.iter().find(|(n, _)| n == name).map_or(self.runner.deadline, |(_, d)| *d);
        self.watchdog.arm(name, deadline);
        let outcome = catch_unwind(AssertUnwindSafe(test));
        self.watchdog.disarm();
        outcome
    }

    /// Says that the test `name` isn't run here and `why` (a tool this machine lacks), if the filters name it.
    pub fn skip(&mut self, name: &str, why: &str) {
        if self.selects(name) {
            println!("skipped {name}: {why}");
        }
    }

    /// Counts a failure that isn't a test's panic (a check after the tests, a requirement of the whole program).
    pub fn fail(&mut self, what: &str) {
        println!("FAILED {what}");
        self.failed.push(what.to_string());
    }

    /// Ends the run: the counts said, the deadline's thread stopped.
    pub fn finish(mut self) -> Outcome {
        self.watchdog.stop();
        println!("\n{} run, {} failed", self.ran, self.failed.len());
        Outcome { ran: self.ran, failed: std::mem::take(&mut self.failed) }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.watchdog.stop();
    }
}

/// What a run did.
#[derive(Clone, Debug)]
#[must_use = "a run that failed must fail its program: exit_if_failed()"]
pub struct Outcome {
    /// How many tests ran.
    pub ran: usize,
    /// The names of those that failed.
    pub failed: Vec<String>,
}

impl Outcome {
    pub fn passed(&self) -> bool {
        self.failed.is_empty()
    }

    /// Exits with 1 if a test failed.
    pub fn exit_if_failed(self) {
        if !self.passed() {
            std::process::exit(1);
        }
    }
}

// ---- The deadline --------------------------------------------------------------------------------------------------

/// The test running now and its last step: what the deadline's thread watches.
struct Watched {
    #[cfg(not(target_family = "wasm"))]
    running: Option<Running>,
    step: Option<String>,
    #[cfg(not(target_family = "wasm"))]
    stop: bool,
}

#[cfg(not(target_family = "wasm"))]
struct Running {
    name: String,
    since: Instant,
    deadline: Duration,
    thread: threads::ThreadId,
}

#[cfg(not(target_family = "wasm"))]
static WATCHED: Mutex<Watched> = Mutex::new(Watched { running: None, step: None, stop: false });
#[cfg(target_family = "wasm")]
static WATCHED: Mutex<Watched> = Mutex::new(Watched { step: None });
#[cfg(not(target_family = "wasm"))]
static CHANGED: Condvar = Condvar::new();

fn lock() -> MutexGuard<'static, Watched> {
    WATCHED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The thread that ends the program when a test is past its deadline (none on the web, which has no threads: a
/// page's tests are ended by what runs the browser).
struct Watchdog {
    #[cfg(not(target_family = "wasm"))]
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(not(target_family = "wasm"))]
impl Watchdog {
    fn start() -> Watchdog {
        lock().stop = false;
        let thread = std::thread::Builder::new().name("kompoz-test-deadline".into()).spawn(watch);
        if let Err(why) = &thread {
            eprintln!("kompoz-test-runner: the tests run without deadlines (no thread for them: {why})");
        }
        Watchdog { thread: thread.ok() }
    }

    fn arm(&self, name: &str, deadline: Duration) {
        let mut watched = lock();
        watched.step = None;
        watched.running =
            Some(Running { name: name.to_string(), since: Instant::now(), deadline, thread: threads::current() });
        CHANGED.notify_all();
    }

    fn disarm(&self) {
        let mut watched = lock();
        watched.running = None;
        watched.step = None;
        CHANGED.notify_all();
    }

    fn stop(&mut self) {
        let Some(thread) = self.thread.take() else { return };
        {
            let mut watched = lock();
            watched.running = None;
            watched.stop = true;
            CHANGED.notify_all();
        }
        let _ = thread.join();
    }
}

#[cfg(target_family = "wasm")]
impl Watchdog {
    fn start() -> Watchdog {
        Watchdog {}
    }
    fn arm(&self, _: &str, _: Duration) {
        lock().step = None;
    }
    fn disarm(&self) {}
    fn stop(&mut self) {}
}

#[cfg(not(target_family = "wasm"))]
fn watch() {
    let mut watched = lock();
    loop {
        if watched.stop {
            return;
        }
        let left = match &watched.running {
            None => None,
            Some(running) => match running.deadline.checked_sub(running.since.elapsed()) {
                Some(left) if !left.is_zero() => Some(left),
                _ => {
                    let (name, deadline, thread) = (running.name.clone(), running.deadline, running.thread);
                    let step = watched.step.clone();
                    drop(watched);
                    timed_out(&name, deadline, step.as_deref(), thread);
                }
            },
        };
        watched = match left {
            None => CHANGED.wait(watched).unwrap_or_else(|e| e.into_inner()),
            Some(left) => CHANGED.wait_timeout(watched, left).unwrap_or_else(|e| e.into_inner()).0,
        };
    }
}

/// Says which test is past its deadline, its last step and every thread's stack, and ends the program.
#[cfg(not(target_family = "wasm"))]
fn timed_out(name: &str, deadline: Duration, step: Option<&str>, thread: threads::ThreadId) -> ! {
    let mut report = String::new();
    let _ = writeln!(
        report,
        "\nTIMED OUT {name}: still running after {} s, its deadline ({DEADLINE_ENV}=<seconds> sets another default)",
        deadline.as_secs_f64()
    );
    if let Some(step) = step {
        let _ = writeln!(report, "  its last step: {step}");
    }
    eprint!("{report}");
    threads::dump(thread);
    eprintln!("kompoz-test-runner: the test program is ended (exit code {TIMED_OUT_EXIT_CODE})");
    threads::exit_now(TIMED_OUT_EXIT_CODE)
}
