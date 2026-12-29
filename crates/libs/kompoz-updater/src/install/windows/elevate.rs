//! The swap step re-run elevated (UAC): the running program started again with `runas` (`ShellExecuteExW`) and
//! `--kompoz-update-apply <zip> <sha256> <dir>`, waited for, its exit code read. UAC's prompt declined is
//! `NotAuthorized`. The program's register hook runs the step before anything else of the app and exits
//! ([`super::run_from_arguments`]); the restart stays the unelevated app's, so the new version doesn't run elevated.

#![allow(unsafe_code)]

use super::apply::{self, Apply, code};
use crate::state::UpdateError;
use std::os::windows::ffi::OsStrExt;
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::core::{HRESULT, PCWSTR};

/// `step` run by the running program elevated, waited for (on a worker: the prompt and the swap block).
pub(super) fn run(step: &Apply) -> Result<(), UpdateError> {
    let program = std::env::current_exe().map_err(|e| failed(format!("the running program: {e}")))?;
    let program = apply::plain_path(&program);
    let wide = |s: &std::ffi::OsStr| s.encode_wide().collect::<Vec<u16>>();
    let args: Vec<Vec<u16>> = apply::arguments(&Apply { dir: apply::plain_path(&step.dir), ..step.clone() })
        .iter()
        .map(|a| wide(a))
        .collect();
    let mut parameters = apply::command_line(&args);
    parameters.push(0);
    let mut file = wide(program.as_os_str());
    file.push(0);
    let verb: Vec<u16> = "runas\0".encode_utf16().collect();

    // (the shell's verbs want COM on the calling thread, single-threaded)
    // SAFETY: COM for this thread, undone below where it was done here.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        // (SW_HIDE: the step opens no window)
        nShow: 0,
        ..Default::default()
    };
    // SAFETY: the strings above outlive the call; `info` is filled as the call documents.
    let started = unsafe { ShellExecuteExW(&mut info) };
    if com.is_ok() {
        // SAFETY: balancing the successful CoInitializeEx above, on its thread.
        unsafe { CoUninitialize() };
    }
    if let Err(e) = started {
        if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
            return Err(UpdateError::NotAuthorized);
        }
        return Err(UpdateError::InstallFailed { code: Some(e.code().0), message: format!("UAC's step: {e}") });
    }
    let process = info.hProcess;
    if process.is_invalid() {
        return Err(failed("UAC's step started no process".into()));
    }
    let exit = wait(process);
    match exit {
        Ok(code::DONE) => Ok(()),
        Ok(code::MISMATCH) => Err(UpdateError::ChecksumMismatch {
            file: step.zip.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        }),
        Ok(other) => Err(UpdateError::InstallFailed {
            code: Some(other as i32),
            message: apply::step_error(&step.dir)
                .unwrap_or_else(|| format!("the elevated step ended with code {other}")),
        }),
        Err(message) => Err(failed(message)),
    }
}

/// The process's end waited for, its exit code; the handle closed.
fn wait(process: HANDLE) -> Result<u32, String> {
    // SAFETY: the process handle ShellExecuteExW gave (SEE_MASK_NOCLOSEPROCESS), closed once below.
    unsafe {
        WaitForSingleObject(process, INFINITE);
        let mut exit = 0u32;
        let read = GetExitCodeProcess(process, &mut exit);
        let _ = CloseHandle(process);
        read.map(|()| exit).map_err(|e| format!("the elevated step's exit code: {e}"))
    }
}

fn failed(message: String) -> UpdateError {
    UpdateError::InstallFailed { code: None, message }
}
