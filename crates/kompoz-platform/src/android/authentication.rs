//! (stage 18 D) The authentication prompt on Android: KompozAuthentication (a Kotlin object of this crate's `android/`
//! module) shows the framework's BiometricPrompt, or Android 10's credential screen, and answers with the system's
//! codes; what they mean is plain Rust, tested on every host.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use kompoz_ui::authentication::{AuthenticationAvailability, AuthenticationFailure, AuthenticationResult};

// BiometricPrompt's and BiometricManager's codes (android.hardware.biometrics.BiometricConstants).
const SUCCESS: i32 = 0;
const HW_UNAVAILABLE: i32 = 1;
const TIMEOUT: i32 = 3;
const CANCELED: i32 = 5;
const LOCKOUT: i32 = 7;
const LOCKOUT_PERMANENT: i32 = 9;
const USER_CANCELED: i32 = 10;
const NO_BIOMETRICS: i32 = 11;
const HW_NOT_PRESENT: i32 = 12;
const NEGATIVE_BUTTON: i32 = 13;
const NO_DEVICE_CREDENTIAL: i32 = 14;
const SECURITY_UPDATE_REQUIRED: i32 = 15;
// KompozAuthentication's own: the app's manifest doesn't declare USE_BIOMETRIC.
const NO_PERMISSION: i32 = -2;

/// What KompozAuthentication's `availability` says.
pub fn availability_of(code: i32) -> AuthenticationAvailability {
    match code {
        SUCCESS => AuthenticationAvailability::Available,
        NO_BIOMETRICS | NO_DEVICE_CREDENTIAL => AuthenticationAvailability::NoneEnrolled,
        HW_UNAVAILABLE | LOCKOUT | LOCKOUT_PERMANENT => AuthenticationAvailability::TemporarilyUnavailable,
        NO_PERMISSION => AuthenticationAvailability::MissingPermission,
        _ => AuthenticationAvailability::NotAvailable,
    }
}

/// What came of a prompt that answered `code`, with the system's text.
pub fn result_of(code: i32, message: String) -> AuthenticationResult {
    let reason = match code {
        SUCCESS => return AuthenticationResult::Succeeded,
        CANCELED | USER_CANCELED | NEGATIVE_BUTTON => return AuthenticationResult::Cancelled,
        HW_NOT_PRESENT | SECURITY_UPDATE_REQUIRED => AuthenticationFailure::NotAvailable,
        NO_BIOMETRICS | NO_DEVICE_CREDENTIAL => AuthenticationFailure::NoneEnrolled,
        LOCKOUT | LOCKOUT_PERMANENT => AuthenticationFailure::Lockout,
        TIMEOUT => AuthenticationFailure::Timeout,
        NO_PERMISSION => AuthenticationFailure::MissingPermission,
        _ => AuthenticationFailure::Error,
    };
    AuthenticationResult::failed(reason, message)
}

#[cfg(target_os = "android")]
pub(super) use java::{authenticate, availability, load};

#[cfg(target_os = "android")]
mod java {
    use super::{AuthenticationAvailability, AuthenticationResult, availability_of, result_of};
    use crate::android::app::VM;
    use crate::android::jni::{Env, Global, JNIEnv, JObject, MethodId, Vm, jint, jlong, jvalue, native};
    use crate::android::log_error;
    use crate::android::natives::{env, guard};
    use kompoz_ui::authentication::{
        AllowedAuthenticators, AuthenticationAnswer, AuthenticationCancel, AuthenticationFailure, AuthenticationRequest,
    };
    use std::cell::{Cell, OnceCell, RefCell};
    use std::collections::HashMap;
    use std::ffi::c_void;

    /// KompozAuthentication's class and its static methods.
    struct Java {
        class: Global,
        availability: MethodId,
        show: MethodId,
        cancel: MethodId,
    }

    kompoz_runtime::tls::thread_local! {
        // (the UI thread's: the library loads, the app asks and the system answers there)
        static JAVA: OnceCell<Java> = const { OnceCell::new() };
        static PENDING: RefCell<HashMap<jlong, AuthenticationAnswer<AuthenticationResult>>> = RefCell::default();
        static NEXT: Cell<jlong> = const { Cell::new(1) };
    }

    /// KompozAuthentication found and its native registered (JNI_OnLoad); logged if it isn't there (the prompt is then
    /// not available).
    pub(in crate::android) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/KompozAuthentication")?;
            let java = Java {
                availability: env.static_method(&class, c"availability", c"(I)J")?,
                show: env.static_method(&class, c"show", c"(JI[B[B[B[BZ)V")?,
                cancel: env.static_method(&class, c"cancel", c"(J)V")?,
                class: env.new_global(class.object())?,
            };
            let natives = [native(c"nativeOnResult", c"(JI[B)V", native_on_result as *mut c_void)];
            env.register_natives(&class, &natives).then_some(java)
        })();
        match found {
            Some(java) => JAVA.with(|j| drop(j.set(java))),
            None => log_error("kompoz: KompozAuthentication isn't there: no authentication prompt"),
        }
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        let env = VM.get().and_then(Vm::env)?;
        JAVA.with(|j| f(&env, j.get()?))
    }

    pub(in crate::android) fn availability(allowed: AllowedAuthenticators) -> AuthenticationAvailability {
        with_java(|env, java| {
            env.call_static_long(java.class.object(), java.availability, &[jvalue::from(allowed as i32)])
        })
        .map_or(AuthenticationAvailability::NotAvailable, |code| availability_of(code as i32))
    }

    /// The prompt over the app's activity; what it returns takes it away.
    pub(in crate::android) fn authenticate(
        request: &AuthenticationRequest,
        answer: AuthenticationAnswer<AuthenticationResult>,
    ) -> Option<AuthenticationCancel> {
        if JAVA.with(|j| j.get().is_none()) {
            let why = "kompoz: dev.kompozr.KompozAuthentication isn't in the app";
            answer.give(AuthenticationResult::failed(AuthenticationFailure::NotAvailable, why));
            return None;
        }
        let id = NEXT.with(|n| n.replace(n.get() + 1));
        PENDING.with(|p| p.borrow_mut().insert(id, answer));
        let shown = with_java(|env, java| {
            let text = |t: Option<&String>| env.new_bytes(t.map_or(&[][..], |t| t.as_bytes()));
            let title = text(Some(&request.title))?;
            let subtitle = text(request.subtitle.as_ref())?;
            let description = text(request.description.as_ref())?;
            let negative = text(request.negative_button_text.as_ref())?;
            let args = [
                jvalue::from(id),
                jvalue::from(request.allowed_authenticators as i32),
                jvalue::from(title.object()),
                jvalue::from(subtitle.object()),
                jvalue::from(description.object()),
                jvalue::from(negative.object()),
                jvalue::from(request.confirmation_required),
            ];
            env.call_static_void(java.class.object(), java.show, &args).then_some(())
        });
        if shown.is_none() {
            drop(take(id)); // (answers that it failed)
            return None;
        }
        Some(Box::new(move || {
            with_java(|env, java| {
                env.call_static_void(java.class.object(), java.cancel, &[jvalue::from(id)]).then_some(())
            });
        }))
    }

    fn take(id: jlong) -> Option<AuthenticationAnswer<AuthenticationResult>> {
        PENDING.with(|p| p.borrow_mut().remove(&id))
    }

    /// KompozAuthentication's answer (a second one to the same request: none waits for it).
    extern "system" fn native_on_result(raw: *mut JNIEnv, _: JObject, request: jlong, code: jint, message: JObject) {
        guard("KompozAuthentication.nativeOnResult", (), || {
            // SAFETY: the env of this native call.
            let env = unsafe { env(raw) };
            if let Some(answer) = take(request) {
                answer.give(result_of(code, env.utf8(message).unwrap_or_default()));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn androids_codes_are_told_apart() {
        use AuthenticationAvailability::*;
        assert_eq!(availability_of(SUCCESS), Available);
        assert_eq!(availability_of(NO_BIOMETRICS), NoneEnrolled);
        assert_eq!(availability_of(NO_DEVICE_CREDENTIAL), NoneEnrolled);
        assert_eq!(availability_of(HW_UNAVAILABLE), TemporarilyUnavailable);
        assert_eq!(availability_of(HW_NOT_PRESENT), NotAvailable);
        assert_eq!(availability_of(NO_PERMISSION), MissingPermission);
        let of = |code| result_of(code, "why".into());
        assert!(of(SUCCESS).is_succeeded());
        for code in [CANCELED, USER_CANCELED, NEGATIVE_BUTTON] {
            assert_eq!(of(code), AuthenticationResult::Cancelled);
        }
        assert_eq!(of(LOCKOUT_PERMANENT), AuthenticationResult::failed(AuthenticationFailure::Lockout, "why"));
        assert_eq!(of(TIMEOUT), AuthenticationResult::failed(AuthenticationFailure::Timeout, "why"));
        assert_eq!(of(NO_PERMISSION), AuthenticationResult::failed(AuthenticationFailure::MissingPermission, "why"));
        assert_eq!(of(-1), AuthenticationResult::failed(AuthenticationFailure::Error, "why"));
    }
}
