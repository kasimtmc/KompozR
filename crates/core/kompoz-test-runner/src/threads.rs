//! Every thread's stack, for a test past its deadline, and the program's end.
//!
//! Rust has no way to read another thread's stack, so each thread is asked for its own: a signal sent to it
//! (`SIGUSR2`), whose handler captures the stack it interrupted (`std::backtrace`) and writes it. A handler may only
//! call what is async-signal-safe, and capturing a stack isn't (it allocates and takes the symbolizer's lock): a thread
//! interrupted while it held one of those locks doesn't answer. That is accepted here and nowhere else: the program
//! is about to be ended, each thread is waited for two seconds and the whole dump for thirty, and a thread that
//! didn't answer is said so. The only `unsafe` code of the crate is this file's: the C library's `signal` and
//! `_exit`, Linux's `tgkill`, macOS's Mach calls that list a task's threads.

/// A thread as this platform's dump names it (Linux: its tid; macOS: its `pthread_t`).
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) type ThreadId = i32;
#[cfg(target_os = "macos")]
pub(crate) type ThreadId = usize;
// (the web has no watchdog: no thread is named there)
#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos", target_family = "wasm")))]
pub(crate) type ThreadId = ();

/// Ends the program at once: no `atexit` handler nor a library's static destructor runs (one of them may wait for
/// the very thread that hangs).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn exit_now(code: i32) -> ! {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn _exit(code: std::ffi::c_int) -> !;
        }
        // SAFETY: the C library's `_exit`, which takes any code and doesn't return.
        unsafe { _exit(code) }
    }
    #[cfg(not(unix))]
    std::process::exit(code)
}

#[cfg(all(any(target_os = "linux", target_os = "android", target_os = "macos"), not(miri)))]
mod signals {
    use std::ffi::c_int;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    #[cfg(target_os = "macos")]
    pub(super) const SIGUSR2: c_int = 31;
    /// (Linux's number on the architectures the stacks are read on; MIPS' and SPARC's differ.)
    #[cfg(not(target_os = "macos"))]
    pub(super) const SIGUSR2: c_int = 12;

    /// How long one thread is waited for, and all of them.
    const EACH: Duration = Duration::from_secs(2);
    const ALL: Duration = Duration::from_secs(30);

    static ANSWERED: AtomicBool = AtomicBool::new(false);

    unsafe extern "C" {
        fn signal(signum: c_int, handler: usize) -> usize;
    }

    /// The frames of `backtrace`'s text from the one that was interrupted on: those of the capture and of this
    /// handler left out.
    pub(super) fn interrupted_frames(backtrace: &str) -> String {
        let is_frame = |line: &str| line.trim_start().split_once(": ").is_some_and(|(n, _)| n.parse::<u32>().is_ok());
        let lines: Vec<&str> = backtrace.lines().collect();
        let handler = lines.iter().rposition(|l| is_frame(l) && l.contains("on_dump_signal"));
        let from = match handler {
            Some(handler) => lines[handler + 1..].iter().position(|l| is_frame(l)).map(|next| handler + 1 + next),
            None => Some(0),
        };
        let mut text = String::new();
        for line in &lines[from.unwrap_or(lines.len())..] {
            text.push_str("    ");
            text.push_str(line.trim_end());
            text.push('\n');
        }
        text
    }

    extern "C" fn on_dump_signal(_: c_int) {
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        eprint!("{}", interrupted_frames(&backtrace));
        ANSWERED.store(true, Ordering::Release);
    }

    /// The handler in place (it stays: the program ends after the dump).
    pub(super) fn install() {
        let handler: extern "C" fn(c_int) = on_dump_signal;
        // SAFETY: the C library's `signal`, given a handler of the signature it calls.
        unsafe { signal(SIGUSR2, handler as usize) };
    }

    /// Asks one thread for its stack with `send` (whether the signal was sent) and waits for it; `until`: when the
    /// whole dump gives up.
    pub(super) fn ask(send: impl FnOnce() -> bool, until: Instant) {
        if Instant::now() >= until {
            eprintln!("    (not asked: the dump took too long)");
            return;
        }
        ANSWERED.store(false, Ordering::Release);
        if !send() {
            eprintln!("    (it took no signal: it ended, or isn't a thread signals reach)");
            return;
        }
        let end = Instant::now() + EACH;
        while !ANSWERED.load(Ordering::Acquire) {
            if Instant::now() >= end {
                eprintln!("    (no answer: it blocks the signal, or was interrupted holding a lock the answer needs)");
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    pub(super) fn deadline() -> Instant {
        Instant::now() + ALL
    }
}

// ---- Linux and Android: the tasks of /proc/self/task, each sent the signal with tgkill ----

#[cfg(all(any(target_os = "linux", target_os = "android"), not(miri)))]
mod os {
    use super::signals;
    use std::ffi::{c_int, c_long};

    /// The system calls' numbers, `gettid`'s and `tgkill`'s (the C libraries have wrappers for both only since
    /// glibc 2.30), on the architectures KompozR is built for; none elsewhere: the threads aren't read there.
    #[cfg(target_arch = "x86_64")]
    const CALLS: Option<(c_long, c_long)> = Some((186, 234));
    #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
    const CALLS: Option<(c_long, c_long)> = Some((178, 131));
    #[cfg(target_arch = "x86")]
    const CALLS: Option<(c_long, c_long)> = Some((224, 270));
    #[cfg(target_arch = "arm")]
    const CALLS: Option<(c_long, c_long)> = Some((224, 268));
    #[cfg(not(any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "riscv64",
        target_arch = "x86",
        target_arch = "arm"
    )))]
    const CALLS: Option<(c_long, c_long)> = None;

    pub(crate) const READS_STACKS: bool = CALLS.is_some();

    unsafe extern "C" {
        fn syscall(number: c_long, ...) -> c_long;
    }

    pub(crate) fn current() -> i32 {
        // SAFETY: `gettid` takes nothing and gives the calling thread's id.
        CALLS.map_or(0, |(gettid, _)| unsafe { syscall(gettid) as i32 })
    }

    /// A task's name and what it does (`/proc/self/task/<tid>/status`' `Name:` and `State:`).
    fn describe(tid: i32) -> (String, String) {
        let status = std::fs::read_to_string(format!("/proc/self/task/{tid}/status")).unwrap_or_default();
        let field = |key: &str| {
            status.lines().find_map(|l| l.strip_prefix(key)).map(|v| v.trim().to_string()).unwrap_or_default()
        };
        (field("Name:"), field("State:"))
    }

    pub(crate) fn dump(test_thread: i32) {
        let Some((_, tgkill)) = CALLS else {
            eprintln!("  (the threads' stacks aren't read on this architecture)");
            return;
        };
        let me = current();
        let process = std::process::id() as c_int;
        let mut tasks: Vec<i32> = std::fs::read_dir("/proc/self/task")
            .map(|dir| dir.filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok()).collect())
            .unwrap_or_default();
        tasks.retain(|&t| t != me);
        // (the test's own thread first: where it hangs)
        tasks.sort_by_key(|&t| (t != test_thread, t));
        eprintln!("  the program's threads ({}, and the deadline's own):", tasks.len());
        signals::install();
        let until = signals::deadline();
        for tid in tasks {
            let (name, state) = describe(tid);
            let role = if tid == test_thread { ", the test's thread" } else { "" };
            eprintln!("  thread {tid} {name:?}{role}, {state}:");
            // SAFETY: `tgkill` of a task of this process with a signal whose handler is installed; a task that ended
            // meanwhile is an error it returns.
            signals::ask(|| unsafe { syscall(tgkill, process, tid as c_int, signals::SIGUSR2) } == 0, until);
        }
    }
}

// ---- macOS: the task's threads from Mach, each sent the signal with pthread_kill ----

#[cfg(all(target_os = "macos", not(miri)))]
mod os {
    use super::signals;
    use std::ffi::{c_char, c_int};

    pub(crate) const READS_STACKS: bool = true;

    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_threads(task: u32, threads: *mut *mut u32, count: *mut u32) -> c_int;
        fn pthread_from_mach_thread_np(thread: u32) -> usize;
        fn pthread_self() -> usize;
        fn pthread_kill(thread: usize, signal: c_int) -> c_int;
        fn pthread_getname_np(thread: usize, name: *mut c_char, len: usize) -> c_int;
    }

    pub(crate) fn current() -> usize {
        // SAFETY: `pthread_self` takes nothing and gives the calling thread.
        unsafe { pthread_self() }
    }

    fn name(thread: usize) -> String {
        let mut buffer = [0 as c_char; 64];
        // SAFETY: a live thread's name copied into a buffer of the length given, NUL-terminated by the call.
        let named = unsafe { pthread_getname_np(thread, buffer.as_mut_ptr(), buffer.len()) } == 0;
        if !named {
            return String::new();
        }
        // SAFETY: the buffer the call above terminated (zeroed before it).
        unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) }.to_string_lossy().into_owned()
    }

    pub(crate) fn dump(test_thread: usize) {
        let me = current();
        let (mut list, mut count): (*mut u32, u32) = (std::ptr::null_mut(), 0);
        // SAFETY: this task's threads listed into memory Mach allocates (left to the program's end, which follows);
        // on an error nothing is read.
        let listed = unsafe { task_threads(mach_task_self_, &mut list, &mut count) } == 0 && !list.is_null();
        let mut threads: Vec<usize> = Vec::new();
        if listed {
            // SAFETY: `count` thread ports at `list`, as the call above gave them.
            let ports = unsafe { std::slice::from_raw_parts(list, count as usize) };
            // SAFETY: each a thread port of this task; one that isn't a pthread's gives 0.
            threads = ports.iter().map(|&port| unsafe { pthread_from_mach_thread_np(port) }).collect();
        }
        threads.retain(|&t| t != 0 && t != me);
        threads.sort_by_key(|&t| t != test_thread);
        eprintln!("  the program's threads ({}, and the deadline's own):", threads.len());
        signals::install();
        let until = signals::deadline();
        for thread in threads {
            let role = if thread == test_thread { ", the test's thread" } else { "" };
            eprintln!("  thread {thread:#x} {:?}{role}:", name(thread));
            // SAFETY: `pthread_kill` of a thread listed just now with a signal whose handler is installed; the
            // system's own work-queue threads refuse it (an error it returns).
            signals::ask(|| unsafe { pthread_kill(thread, signals::SIGUSR2) } == 0, until);
        }
    }
}

// ---- Elsewhere (Windows, the web, Miri): the threads aren't read ----

#[cfg(not(all(any(target_os = "linux", target_os = "android", target_os = "macos"), not(miri))))]
mod os {
    pub(crate) const READS_STACKS: bool = false;

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn current() -> super::ThreadId {
        Default::default()
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn dump(_: super::ThreadId) {
        eprintln!("  (the threads' stacks aren't read on this platform)");
    }
}

pub(crate) use os::READS_STACKS;
#[cfg(not(target_family = "wasm"))]
pub(crate) use os::{current, dump};

#[cfg(all(test, any(target_os = "linux", target_os = "android", target_os = "macos"), not(miri)))]
mod tests {
    #[test]
    fn the_frames_before_the_interrupted_one_are_left_out() {
        let text = "   0: std::backtrace::Backtrace::force_capture\n             at /rustc/x/backtrace.rs:1:1\n   \
                    1: kompoz_test_runner::threads::signals::on_dump_signal\n             at ./src/threads.rs:9:9\n   \
                    2: __restore_rt\n   3: std::thread::sleep\n             at /rustc/x/mod.rs:2:2\n   4: main\n";
        assert_eq!(
            super::signals::interrupted_frames(text),
            "       2: __restore_rt\n       3: std::thread::sleep\n                 at /rustc/x/mod.rs:2:2\n       4: main\n"
        );
        // (a handler frame that isn't found: everything is kept)
        assert_eq!(super::signals::interrupted_frames("   0: main\n"), "       0: main\n");
    }
}
