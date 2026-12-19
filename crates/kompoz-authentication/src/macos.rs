//! (stage 18 D) The authentication prompt on macOS: LocalAuthentication's (`LAContext`: Touch ID, an Apple Watch, the
//! account's password), through objc2's messages. The password alone can't be asked for. Its text is the system's
//! "<app> is trying to <reason>", the reason the request's texts.

#![allow(unsafe_code)]

use crate::{
    AllowedAuthenticators, AuthenticationAnswer, AuthenticationAvailability, AuthenticationCancel,
    AuthenticationFailure, AuthenticationRequest, AuthenticationResult,
};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSError, NSString};
use std::sync::Mutex;

#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {
    static LAErrorDomain: &'static NSString;
}

// LAPolicy.
const WITH_BIOMETRICS: isize = 1;
const DEVICE_OWNER: isize = 2;

// LAError's codes.
const AUTHENTICATION_FAILED: isize = -1;
const USER_CANCEL: isize = -2;
const USER_FALLBACK: isize = -3;
const SYSTEM_CANCEL: isize = -4;
const PASSCODE_NOT_SET: isize = -5;
const BIOMETRY_NOT_AVAILABLE: isize = -6;
const BIOMETRY_NOT_ENROLLED: isize = -7;
const BIOMETRY_LOCKOUT: isize = -8;
const APP_CANCEL: isize = -9;
const WATCH_NOT_AVAILABLE: isize = -11;
const BIOMETRY_NOT_PAIRED: isize = -12;
const BIOMETRY_DISCONNECTED: isize = -13;
const NOT_INTERACTIVE: isize = -1004;

fn policy(allowed: AllowedAuthenticators) -> Option<isize> {
    match allowed {
        AllowedAuthenticators::BiometricOrDeviceCredential => Some(DEVICE_OWNER),
        AllowedAuthenticators::Biometric => Some(WITH_BIOMETRICS),
        AllowedAuthenticators::DeviceCredential => None,
    }
}

fn availability_of(code: isize) -> AuthenticationAvailability {
    match code {
        PASSCODE_NOT_SET | BIOMETRY_NOT_ENROLLED => AuthenticationAvailability::NoneEnrolled,
        BIOMETRY_LOCKOUT | BIOMETRY_DISCONNECTED => AuthenticationAvailability::TemporarilyUnavailable,
        _ => AuthenticationAvailability::NotAvailable,
    }
}

fn result_of(code: isize, message: String) -> AuthenticationResult {
    let reason = match code {
        USER_CANCEL | USER_FALLBACK | SYSTEM_CANCEL | APP_CANCEL => return AuthenticationResult::Cancelled,
        AUTHENTICATION_FAILED => AuthenticationFailure::NotRecognized,
        PASSCODE_NOT_SET | BIOMETRY_NOT_ENROLLED => AuthenticationFailure::NoneEnrolled,
        BIOMETRY_LOCKOUT => AuthenticationFailure::Lockout,
        BIOMETRY_NOT_AVAILABLE
        | WATCH_NOT_AVAILABLE
        | BIOMETRY_NOT_PAIRED
        | BIOMETRY_DISCONNECTED
        | NOT_INTERACTIVE => AuthenticationFailure::NotAvailable,
        _ => AuthenticationFailure::Error,
    };
    AuthenticationResult::failed(reason, message)
}

/// An error's code in LocalAuthentication's domain (another's: 0, which is none of its codes), and its text.
fn code_of(error: Option<&NSError>) -> (isize, String) {
    let Some(error) = error else { return (0, String::new()) };
    // SAFETY: the framework's constant string (linked above).
    let own = *error.domain() == *unsafe { LAErrorDomain };
    (if own { error.code() } else { 0 }, error.localizedDescription().to_string())
}

fn context() -> Option<Retained<AnyObject>> {
    // SAFETY: LAContext's plain `new`.
    unsafe { msg_send![class!(LAContext), new] }
}

/// Whether the user can be asked.
pub fn availability(allowed: AllowedAuthenticators) -> AuthenticationAvailability {
    let (Some(policy), Some(context)) = (policy(allowed), context()) else {
        return AuthenticationAvailability::NotAvailable;
    };
    let mut error: Option<Retained<NSError>> = None;
    // SAFETY: LAContext's canEvaluatePolicy:error:, its error written as an autoreleased NSError.
    let can: bool = unsafe { msg_send![&*context, canEvaluatePolicy: policy, error: &mut error] };
    if can { AuthenticationAvailability::Available } else { availability_of(code_of(error.as_deref()).0) }
}

/// The system's prompt; what it returns takes it away (and keeps it: a context let go ends its prompt).
pub fn authenticate(
    request: &AuthenticationRequest,
    answer: AuthenticationAnswer<AuthenticationResult>,
) -> Option<AuthenticationCancel> {
    let (Some(policy), Some(context)) = (policy(request.allowed_authenticators), context()) else {
        let why = "kompoz: macOS can't ask for the password alone";
        answer.give(AuthenticationResult::failed(AuthenticationFailure::NotAvailable, why));
        return None;
    };
    // (an empty reason is an exception)
    let reason =
        Some(request.message()).filter(|m| !m.trim().is_empty()).unwrap_or_else(kompoz_platform_sys::system::app_id);
    let answer = Mutex::new(Some(answer));
    let reply = RcBlock::new(move |succeeded: Bool, error: *mut NSError| {
        let Some(answer) = answer.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        // SAFETY: the error the system calls this with, null or alive during the call.
        let (code, message) = code_of(unsafe { error.as_ref() });
        answer.give(if succeeded.as_bool() { AuthenticationResult::Succeeded } else { result_of(code, message) });
    });
    // SAFETY: LAContext's own messages with strings and a block, which the system copies; the block is called once, on
    // a queue of the system's: what it holds (the answer, in a mutex) is Send.
    unsafe {
        if policy == WITH_BIOMETRICS {
            // (no "Enter Password": the app takes a biometric alone)
            let _: () = msg_send![&*context, setLocalizedFallbackTitle: &*NSString::from_str("")];
            if let Some(text) = request.negative_button_text.as_ref().filter(|t| !t.is_empty()) {
                let _: () = msg_send![&*context, setLocalizedCancelTitle: &*NSString::from_str(text)];
            }
        }
        let _: () = msg_send![
            &*context,
            evaluatePolicy: policy,
            localizedReason: &*NSString::from_str(&reason),
            reply: &*reply,
        ];
    }
    Some(Box::new(move || {
        // SAFETY: LAContext's invalidate: the prompt goes, the block is called with LAErrorAppCancel.
        unsafe {
            let _: () = msg_send![&*context, invalidate];
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_authentications_errors_are_told_apart() {
        assert_eq!(availability_of(BIOMETRY_NOT_ENROLLED), AuthenticationAvailability::NoneEnrolled);
        assert_eq!(availability_of(BIOMETRY_NOT_AVAILABLE), AuthenticationAvailability::NotAvailable);
        assert_eq!(result_of(USER_CANCEL, String::new()), AuthenticationResult::Cancelled);
        let failed = AuthenticationResult::failed(AuthenticationFailure::NotRecognized, "no");
        assert_eq!(result_of(AUTHENTICATION_FAILED, "no".into()), failed);
        // (the framework itself asked: an answer, whatever the machine has; the password alone never)
        availability(AllowedAuthenticators::BiometricOrDeviceCredential);
        let alone = availability(AllowedAuthenticators::DeviceCredential);
        assert_eq!(alone, AuthenticationAvailability::NotAvailable);
    }
}
