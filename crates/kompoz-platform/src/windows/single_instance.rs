//! (stage 19) An app of a single instance on Windows ([`crate::single_instance`]'s): a named mutex of the session
//! (`Local\`), whose creator is the first launch; it reads a named pipe of the app's id and the session (local clients
//! only; the pipe's default security: the user, the system and the administrators), a later launch writing its
//! command line there once it has let the first take the foreground (`AllowSetForegroundWindow` for the pipe's
//! server process: Windows' focus stealing prevention lets only the launch the user just started give it).

#![allow(unsafe_code)]

use crate::single_instance::{Claim, MAX_MESSAGE, channel_name, decode, deliver, encode};
use crate::system::log;
use ::windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use ::windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use ::windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use ::windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use ::windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
use ::windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use ::windows::core::{HSTRING, PCWSTR};
use kompoz_ui::single_instance::SecondInstance;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::{Duration, Instant};

/// How long a later launch tries to reach the first (which may be starting: its mutex made, its pipe not yet).
const PATIENCE: Duration = Duration::from_secs(5);

/// The session this process runs in (0 if Windows doesn't say).
fn session() -> u32 {
    let mut session = 0;
    // SAFETY: the process's own id; `session` written.
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    session
}

/// Claims `app_id` for this launch (`launch`).
pub(crate) fn claim(app_id: &str, launch: &SecondInstance) -> Claim {
    let name = channel_name(app_id);
    let mutex = HSTRING::from(format!("Local\\kompoz-{name}-instance"));
    let pipe = HSTRING::from(format!("\\\\.\\pipe\\kompoz-{name}-{}", session()));
    // SAFETY: a name of ours; the handle kept for the process's life (the mutex is the first launch's while it runs).
    let made = unsafe { CreateMutexW(None, false, &mutex) };
    // SAFETY: read right after the call it tells of.
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let Ok(handle) = made else {
        log("kompoz: single instance: no mutex; this launch runs on its own");
        return Claim::First;
    };
    if !existed {
        // SAFETY: the handle just made, owned from here on (and never closed: see above).
        std::mem::forget(unsafe { OwnedHandle::from_raw_handle(handle.0) });
        serve(pipe);
        return Claim::First;
    }
    // SAFETY: the handle just made: closed once (this launch hands over).
    let _ = unsafe { CloseHandle(handle) };
    if hand_over(&pipe, launch) {
        Claim::HandedOver
    } else {
        log("kompoz: single instance: the first launch didn't answer; this one runs on its own");
        Claim::First
    }
}

/// The pipe opened (waiting while the first makes it or is busy with another), the first let take the foreground,
/// this launch written; whether it was.
fn hand_over(pipe: &HSTRING, launch: &SecondInstance) -> bool {
    let start = Instant::now();
    let path = pipe.to_string_lossy();
    let mut file = loop {
        match OpenOptions::new().write(true).open(&path) {
            Ok(file) => break file,
            Err(_) if start.elapsed() < PATIENCE => {
                // (busy: wait for an instance of it; not there yet: a moment)
                // SAFETY: a name of ours.
                if !unsafe { WaitNamedPipeW(pipe, 200) }.as_bool() {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            Err(_) => return false,
        }
    };
    let mut server = 0;
    // SAFETY: the pipe's handle, open; `server` written.
    if unsafe { GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut server) }.is_ok() {
        // SAFETY: a process id; nothing else asked.
        let _ = unsafe { AllowSetForegroundWindow(server) };
    }
    file.write_all(&encode(launch)).is_ok() && file.flush().is_ok()
}

/// The first launch's listener: each instance of the pipe made in turn, waited on, read to its end (the writer's
/// close), what it says delivered.
fn serve(pipe: HSTRING) {
    let spawned = std::thread::Builder::new().name("kompoz-instance".into()).spawn(move || {
        let mut first = true;
        loop {
            let mode = PIPE_ACCESS_INBOUND | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { Default::default() };
            // SAFETY: a name of ours; the default security (the user's, the system's, the administrators').
            let handle = unsafe {
                CreateNamedPipeW(
                    PCWSTR(pipe.as_ptr()),
                    mode,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    0,
                    64 * 1024,
                    0,
                    None,
                )
            };
            if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
                log("kompoz: single instance: no pipe to hear the later launches on");
                return;
            }
            first = false;
            // SAFETY: the pipe's handle just made, owned by the file from here on (closed as it goes).
            let file = unsafe { File::from_raw_handle(handle.0) };
            // SAFETY: the pipe's handle, open; no overlapped I/O.
            let connected = unsafe { ConnectNamedPipe(handle, None) };
            // SAFETY: read right after the call it tells of.
            if connected.is_ok() || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED {
                let mut bytes = Vec::new();
                // (the writer's close ends it: std reads a broken pipe as the end)
                if (&file).take(MAX_MESSAGE as u64).read_to_end(&mut bytes).is_ok()
                    && let Some(instance) = decode(&bytes)
                {
                    deliver(instance);
                }
                // SAFETY: the pipe's handle, still the file's.
                let _ = unsafe { DisconnectNamedPipe(handle) };
            }
            drop(file);
        }
    });
    if spawned.is_err() {
        log("kompoz: single instance: no thread to hear the later launches on");
    }
}
