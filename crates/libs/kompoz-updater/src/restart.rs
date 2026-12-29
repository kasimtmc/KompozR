//! The restart into the new version, without a shell, and only when the app asks (`restart()`): after a desktop
//! install the old process keeps running the old version (a file manager may be in the middle of a copy) until the
//! app decides. Then the new program (`/usr/bin/<prog>`, `$APPIMAGE`, the tar's program, the new `.exe`) is started
//! directly with the original arguments and `KOMPOZ_UPDATE_WAIT=<old pid>`, and the old one quits as the app always
//! does (`exit_application`: its windows close, its state is saved).
//!
//! The new one, as the library registers — before the app claims its single instance (the app core runs the
//! libraries' register hooks first) —, waits up to 10 s for the old one to end, so that it is the first instance
//! and not handed over to the one that is quitting.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The variable the new program is started with: the old one's process id.
pub const WAIT_VARIABLE: &str = "KOMPOZ_UPDATE_WAIT";
/// How long the new program waits for the old one at most.
pub(crate) const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// How an installed update is started.
#[allow(dead_code)] // (made by the installs: none yet)
pub(crate) enum Restart {
    /// `program` started with `args` and `KOMPOZ_UPDATE_WAIT`, then this process quits.
    Program { program: PathBuf, args: Vec<OsString> },
    /// An install's own way (the Flatpak portal's `Spawn`, macOS's `open -n` once this process ended): it starts the
    /// new version and asks this one to quit itself.
    Own(Box<dyn FnOnce() -> Result<(), String>>),
}

impl std::fmt::Debug for Restart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Restart::Program { program, args } => {
                f.debug_struct("Program").field("program", program).field("args", args).finish()
            }
            Restart::Own(_) => f.write_str("Own"),
        }
    }
}

/// `program` started with `args`, told this process's id to wait for.
pub(crate) fn start(program: &std::path::Path, args: &[OsString]) -> std::io::Result<()> {
    std::process::Command::new(program).args(args).env(WAIT_VARIABLE, std::process::id().to_string()).spawn()?;
    Ok(())
}

/// The library's register hook's part: started by a `restart()` (`KOMPOZ_UPDATE_WAIT` set), wait for the old
/// process to end, at most 10 s.
pub(crate) fn finish_restart() {
    let Some(pid) = kompoz_runtime::environment::var(WAIT_VARIABLE).and_then(|v| v.trim().parse::<u32>().ok()) else {
        return;
    };
    if pid == std::process::id() {
        return;
    }
    if !wait_for(pid, WAIT_LIMIT) {
        kompoz_platform_sys::system::log(&format!(
            "kompoz-updater: the old version (process {pid}) still runs after {} s: this one starts anyway",
            WAIT_LIMIT.as_secs()
        ));
    }
}

/// Waits up to `limit` for the process `pid` (the one that started this one) to end; whether it did.
pub(crate) fn wait_for(pid: u32, limit: Duration) -> bool {
    #[cfg(unix)]
    {
        let start = Instant::now();
        loop {
            if !runs(pid) {
                return true;
            }
            if start.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    #[cfg(windows)]
    {
        let _ = Instant::now;
        windows::wait_for(pid, limit)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (pid, limit, Instant::now);
        true
    }
}

/// Whether the process `pid` still runs: still this one's parent (a child outlives its parent: then it has another),
/// or, on Linux, there and not a zombie (one that started this one from elsewhere, in this pid namespace); on
/// macOS there at all (`kill(pid, 0)`: `open -n` starts the new version through launchd, whose child it is).
#[cfg(unix)]
fn runs(pid: u32) -> bool {
    if std::os::unix::process::parent_id() == pid {
        return true;
    }
    #[cfg(target_os = "linux")]
    {
        // `/proc/<pid>/stat`: `<pid> (<comm>) <state> …`, the name may hold `)`: the state after the last one.
        if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            && let Some((_, after)) = stat.rsplit_once(')')
        {
            return !matches!(after.trim_start().chars().next(), Some('Z' | 'X' | 'x') | None);
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        macos::exists(pid)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    false
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }

    /// Whether a process `pid` is there (signal 0: nothing sent; `EPERM`: there, another user's).
    pub(super) fn exists(pid: u32) -> bool {
        let Ok(pid) = i32::try_from(pid) else { return false };
        if pid <= 0 {
            return false;
        }
        // SAFETY: signal 0 only checks that the process is there.
        let sent = unsafe { kill(pid, 0) };
        sent == 0 || std::io::Error::last_os_error().raw_os_error() == Some(1)
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use ::windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use ::windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    use std::time::Duration;

    /// Waits up to `limit` for the process `pid` to end (one that can't be opened: gone).
    pub(super) fn wait_for(pid: u32, limit: Duration) -> bool {
        // SAFETY: a handle asked for waiting only, closed below.
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else { return true };
        // SAFETY: the handle opened above.
        let waited = unsafe { WaitForSingleObject(handle, limit.as_millis().min(u32::MAX as u128) as u32) };
        // SAFETY: the handle opened above, closed once.
        let _ = unsafe { CloseHandle(handle) };
        waited == WAIT_OBJECT_0
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn the_new_program_is_told_the_old_ones_id_and_its_wait_ends_with_it() {
        // The new program (a shell here) started with the arguments and the variable.
        let dir = std::env::temp_dir().join(format!("kompoz-updater-restart-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("told");
        let script = format!("printf %s \"${WAIT_VARIABLE}:$1\" > '{}'", out.display());
        start(std::path::Path::new("/bin/sh"), &["-c".into(), script.into(), "sh".into(), "--open".into()]).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while std::fs::read_to_string(&out).map(|t| t.is_empty()).unwrap_or(true) {
            assert!(Instant::now() < deadline, "the program wasn't started");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(std::fs::read_to_string(&out).unwrap(), format!("{}:--open", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        // The wait: for a process that runs it waits until it ends; for one that ended (or this one's parent
        // running, the test runner, for the limit only) as told.
        let mut sleeper = std::process::Command::new("/bin/sh").args(["-c", "sleep 0.3"]).spawn().unwrap();
        let pid = sleeper.id();
        let reaper = std::thread::spawn(move || sleeper.wait());
        let start = Instant::now();
        assert!(wait_for(pid, Duration::from_secs(5)), "it ended");
        assert!(start.elapsed() >= Duration::from_millis(200), "waited for it: {:?}", start.elapsed());
        reaper.join().unwrap().unwrap();
        assert!(wait_for(pid, Duration::from_secs(5)), "gone: at once");
        // This one's parent runs on: the limit.
        let start = Instant::now();
        assert!(!wait_for(std::os::unix::process::parent_id(), Duration::from_millis(100)));
        assert!(start.elapsed() >= Duration::from_millis(100));
    }
}
