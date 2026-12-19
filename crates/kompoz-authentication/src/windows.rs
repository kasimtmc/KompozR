//! (stage 18 D) The authentication prompt on Windows: Windows Hello's (`UserConsentVerifier`), over the app's window
//! (`IUserConsentVerifierInterop`: the UI thread's active window as the prompt is asked for; Windows 10's own placing
//! where there is none or the interop isn't there), asked and waited for on a thread of
//! its own. Hello takes a face, a fingerprint or its PIN, as the user chooses: neither a biometric nor the PIN alone
//! can be asked for.

#![allow(unsafe_code)]

use crate::{
    AllowedAuthenticators, AuthenticationAnswer, AuthenticationAvailability, AuthenticationCancel,
    AuthenticationFailure, AuthenticationRequest, AuthenticationResult,
};
use ::windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};
use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::System::WinRT::{
    IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
};
use ::windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use ::windows::core::{HSTRING, factory};
use std::sync::{Arc, Mutex};

/// `f` on a thread of its own in the multithreaded apartment; whether it started.
fn on_thread(f: impl FnOnce() + Send + 'static) -> bool {
    let thread = std::thread::Builder::new().name("kompoz-hello".into()).spawn(move || {
        // SAFETY: this thread's own apartment, left as it ends if it was joined.
        let joined = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        f();
        if joined {
            // SAFETY: as above; `f`'s WinRT objects are gone.
            unsafe { RoUninitialize() };
        }
    });
    thread.is_ok()
}

fn availability_of(a: UserConsentVerifierAvailability) -> AuthenticationAvailability {
    match a {
        UserConsentVerifierAvailability::Available => AuthenticationAvailability::Available,
        UserConsentVerifierAvailability::NotConfiguredForUser => AuthenticationAvailability::NoneEnrolled,
        UserConsentVerifierAvailability::DeviceBusy => AuthenticationAvailability::TemporarilyUnavailable,
        _ => AuthenticationAvailability::NotAvailable,
    }
}

fn result_of(r: UserConsentVerificationResult) -> AuthenticationResult {
    let reason = match r {
        UserConsentVerificationResult::Verified => return AuthenticationResult::Succeeded,
        UserConsentVerificationResult::Canceled => return AuthenticationResult::Cancelled,
        UserConsentVerificationResult::DeviceNotPresent | UserConsentVerificationResult::DisabledByPolicy => {
            AuthenticationFailure::NotAvailable
        }
        UserConsentVerificationResult::NotConfiguredForUser => AuthenticationFailure::NoneEnrolled,
        UserConsentVerificationResult::DeviceBusy => AuthenticationFailure::Busy,
        UserConsentVerificationResult::RetriesExhausted => AuthenticationFailure::Lockout,
        _ => AuthenticationFailure::Error,
    };
    AuthenticationResult::failed(reason, "")
}

/// Whether Hello can be asked.
pub fn availability(allowed: AllowedAuthenticators, answer: AuthenticationAnswer<AuthenticationAvailability>) {
    if allowed != AllowedAuthenticators::BiometricOrDeviceCredential {
        return answer.give(AuthenticationAvailability::NotAvailable);
    }
    // (a thread that can't start drops the answer: not available)
    on_thread(move || {
        // (wine, a Windows without it: an error)
        let told = UserConsentVerifier::CheckAvailabilityAsync().and_then(|asked| asked.join());
        answer.give(told.map_or(AuthenticationAvailability::NotAvailable, availability_of));
    });
}

/// The prompt's answer, until the system or the app's cancelling gives it; its operation once it is shown.
struct Prompt {
    answer: Option<AuthenticationAnswer<AuthenticationResult>>,
    /// Cancels its operation.
    cancel: Option<Box<dyn FnOnce() + Send>>,
}

/// Hello's prompt over the app's active window (asked for on the UI thread: its active window is the app's); what it
/// returns takes it away.
pub fn authenticate(
    request: &AuthenticationRequest,
    answer: AuthenticationAnswer<AuthenticationResult>,
) -> Option<AuthenticationCancel> {
    // SAFETY: a plain query of this thread's state.
    let hwnd = unsafe { GetActiveWindow() }.0 as isize;
    if request.allowed_authenticators != AllowedAuthenticators::BiometricOrDeviceCredential {
        let why = "kompoz: Windows Hello can't ask for a biometric or the PIN alone";
        answer.give(AuthenticationResult::failed(AuthenticationFailure::NotAvailable, why));
        return None;
    }
    let message = HSTRING::from(request.message());
    let prompt = Arc::new(Mutex::new(Prompt { answer: Some(answer), cancel: None }));
    let lock =
        |p: &Arc<Mutex<Prompt>>, f: &mut dyn FnMut(&mut Prompt)| f(&mut p.lock().unwrap_or_else(|e| e.into_inner()));
    let p = prompt.clone();
    let started = on_thread(move || {
        let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>().ok().filter(|_| hwnd != 0);
        let shown = match interop {
            // SAFETY: the interop's own call with a window's handle (one gone meanwhile is an error) and a live string.
            Some(i) => unsafe { i.RequestVerificationForWindowAsync(HWND(hwnd as *mut _), &message) },
            None => UserConsentVerifier::RequestVerificationAsync(&message),
        };
        let result = shown.and_then(|operation| {
            let cancelled = operation.clone();
            let mut cancel: Option<Box<dyn FnOnce() + Send>> = Some(Box::new(move || drop(cancelled.Cancel())));
            let mut wanted = false;
            lock(&p, &mut |prompt| {
                wanted = prompt.answer.is_some();
                prompt.cancel = cancel.take();
            });
            if !wanted {
                let _ = operation.Cancel(); // (cancelled before it was there)
            }
            operation.join()
        });
        let mut answer = None;
        lock(&p, &mut |prompt| {
            answer = prompt.answer.take();
            prompt.cancel = None;
        });
        if let Some(answer) = answer {
            answer.give(match result {
                Ok(r) => result_of(r),
                Err(e) => AuthenticationResult::failed(AuthenticationFailure::NotAvailable, e.message()),
            });
        }
    });
    if !started {
        return None; // (the answer dropped with the prompt: failed)
    }
    Some(Box::new(move || {
        let (mut answer, mut cancel) = (None, None);
        lock(&prompt, &mut |prompt| (answer, cancel) = (prompt.answer.take(), prompt.cancel.take()));
        if let Some(cancel) = cancel {
            cancel();
        }
        // (answered here: Hello may leave a cancelled prompt up until the user closes it; another asked for meanwhile
        // is told the device is busy)
        if let Some(answer) = answer {
            answer.give(AuthenticationResult::Cancelled);
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hellos_answers_are_told_apart() {
        assert!(availability_of(UserConsentVerifierAvailability::Available).is_available());
        let none = availability_of(UserConsentVerifierAvailability::NotConfiguredForUser);
        assert_eq!(none, AuthenticationAvailability::NoneEnrolled);
        assert!(result_of(UserConsentVerificationResult::Verified).is_succeeded());
        assert_eq!(result_of(UserConsentVerificationResult::Canceled), AuthenticationResult::Cancelled);
        let exhausted = result_of(UserConsentVerificationResult::RetriesExhausted);
        assert_eq!(exhausted, AuthenticationResult::failed(AuthenticationFailure::Lockout, ""));
    }

    /// Asked of the system itself (wine, CI's machines: not available, or nothing enrolled): an answer comes.
    #[test]
    fn the_system_answers() {
        let (sent, told) = std::sync::mpsc::channel();
        let answer = AuthenticationAnswer::new(AuthenticationAvailability::NotAvailable, move |a| {
            let _ = sent.send(a);
        });
        availability(AllowedAuthenticators::BiometricOrDeviceCredential, answer);
        told.recv_timeout(std::time::Duration::from_secs(20)).expect("an answer");
    }
}
