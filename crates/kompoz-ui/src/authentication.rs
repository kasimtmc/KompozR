//! (stage 18 D) The system's authentication prompt: the user asked to prove it is them with what unlocks the device (a
//! fingerprint, a face, the PIN, the pattern, the password), by the system's own dialog; the app learns only whether
//! they did. [`LocalAuthenticator`]'s [`Authenticator`] answers whether it can be asked
//! ([`availability`](Authenticator::availability): nothing to ask with, nothing enrolled) and asks it
//! ([`authenticate`](Authenticator::authenticate)), both suspending; a coroutine cancelled while it waits takes the
//! prompt away.
//!
//! Android: the framework's `BiometricPrompt` (Android 10 without an enrolled biometric: `KeyguardManager`'s
//! credential screen); the app declares `android.permission.USE_BIOMETRIC` in its own manifest, else both answer
//! `MissingPermission` and the log names it. Windows: Windows Hello (`UserConsentVerifier`). macOS: LocalAuthentication (Touch ID, the
//! watch, the password). Linux: polkit, through the action the app's package installs. Not available on the web
//! (WebAuthn proves a user to a server that registered them, it has no prompt of its own for an app) and headless.
//! See docs/limits.md.
//!
//! What it isn't: a key. The answer is the system's word to this process; nothing is unlocked or decrypted by it.

use crate::platform::PlatformHandle;
use kompoz_runtime::KompozitionLocal;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// What the user may authenticate with (androidx.biometric's `setAllowedAuthenticators`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum AllowedAuthenticators {
    /// A biometric, or the device's PIN, pattern or password (`BIOMETRIC_WEAK or DEVICE_CREDENTIAL`).
    #[default]
    BiometricOrDeviceCredential,
    /// A biometric alone (`BIOMETRIC_WEAK`): Android and macOS.
    Biometric,
    /// The device's PIN, pattern or password alone (`DEVICE_CREDENTIAL`): Android.
    DeviceCredential,
}

/// What the prompt says and asks for.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct AuthenticationRequest {
    /// The prompt's title; on Windows and macOS, whose prompts have their own, the first line of its message.
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    /// The button that cancels a prompt for a [`Biometric`](AllowedAuthenticators::Biometric) alone; none: the
    /// system's "Cancel".
    pub negative_button_text: Option<String>,
    pub allowed_authenticators: AllowedAuthenticators,
    /// Whether a passive biometric (a face) is confirmed by a button (Android's `setConfirmationRequired`).
    pub confirmation_required: bool,
}

/// An [`AuthenticationRequest`] of a title, the rest as given.
///
/// Kotlin: `AuthenticationRequest(title: String, subtitle: String? = null, description: String? = null, negativeButtonText: String? = null, allowedAuthenticators: AllowedAuthenticators = AllowedAuthenticators.BiometricOrDeviceCredential, confirmationRequired: Boolean = true)`
#[kompoz_runtime::named(type)]
pub fn AuthenticationRequest(
    title: impl Into<String>,
    #[default(None)] subtitle: Option<String>,
    #[default(None)] description: Option<String>,
    #[default(None)] negative_button_text: Option<String>,
    #[default(AllowedAuthenticators::BiometricOrDeviceCredential)] allowed_authenticators: AllowedAuthenticators,
    #[default(true)] confirmation_required: bool,
) -> AuthenticationRequest {
    AuthenticationRequest {
        title: title.into(),
        subtitle,
        description,
        negative_button_text,
        allowed_authenticators,
        confirmation_required,
    }
}

impl AuthenticationRequest {
    /// Its texts in one, a line each (the platforms whose prompt shows a message only).
    pub fn message(&self) -> String {
        let lines = [Some(&self.title), self.subtitle.as_ref(), self.description.as_ref()];
        lines.into_iter().flatten().filter(|l| !l.is_empty()).cloned().collect::<Vec<_>>().join("\n")
    }
}

/// Whether the user can be asked.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum AuthenticationAvailability {
    Available,
    /// The device could, but the user set nothing up: no fingerprint or face, no screen lock.
    NoneEnrolled,
    /// Not now: the sensor is busy or locked after too many tries.
    TemporarilyUnavailable,
    /// Android: the app's manifest doesn't declare `android.permission.USE_BIOMETRIC`.
    MissingPermission,
    /// The platform, the device or its policy has no such prompt.
    #[default]
    NotAvailable,
}

impl AuthenticationAvailability {
    pub fn is_available(&self) -> bool {
        *self == AuthenticationAvailability::Available
    }
    /// Whether there is something enrolled to ask for (a locked sensor's is).
    pub fn is_enrolled(&self) -> bool {
        matches!(self, AuthenticationAvailability::Available | AuthenticationAvailability::TemporarilyUnavailable)
    }
}

/// Why an authentication failed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum AuthenticationFailure {
    /// There is no prompt to show ([`AuthenticationAvailability::NotAvailable`]).
    NotAvailable,
    /// Nothing is enrolled.
    NoneEnrolled,
    /// Android: the app's manifest doesn't declare `android.permission.USE_BIOMETRIC`.
    MissingPermission,
    /// Too many wrong tries: the sensor is locked (for a while, or until the device's credential unlocks it).
    Lockout,
    /// The prompt waited too long.
    Timeout,
    /// The user was asked and didn't prove it was them.
    NotRecognized,
    /// Another prompt of the app's is up.
    Busy,
    /// What the system says went wrong otherwise.
    #[default]
    Error,
}

/// What came of asking.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AuthenticationResult {
    Succeeded,
    /// The user closed the prompt, or the system did (the app left, the screen locked).
    Cancelled,
    /// Why, and the system's own text for it (in the system's language; may be empty).
    ///
    /// Kotlin: `AuthenticationResult.Failed(reason: AuthenticationFailure, message: String)`
    Failed {
        reason: AuthenticationFailure,
        message: String,
    },
}

impl AuthenticationResult {
    pub fn failed(reason: AuthenticationFailure, message: impl Into<String>) -> AuthenticationResult {
        AuthenticationResult::Failed { reason, message: message.into() }
    }
    /// Whether the user proved it was them.
    pub fn is_succeeded(&self) -> bool {
        *self == AuthenticationResult::Succeeded
    }
}

/// A failed authentication, as Kotlin's smart cast has it (`if (result is AuthenticationResult.Failed)
/// result.reason`).
///
/// Kotlin: `AuthenticationResult.Failed`
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AuthenticationResultFailed {
    reason: AuthenticationFailure,
    message: String,
}

impl AuthenticationResultFailed {
    /// Why.
    pub fn reason(&self) -> AuthenticationFailure {
        self.reason
    }

    /// The system's own text for it (may be empty).
    pub fn message(&self) -> String {
        self.message.clone()
    }
}

/// Kotlin's `result is AuthenticationResult.Failed`.
impl kompoz_runtime::kt::KtAs<AuthenticationResultFailed> for AuthenticationResult {
    fn kt_as_safe(&self) -> Option<AuthenticationResultFailed> {
        match self {
            AuthenticationResult::Failed { reason, message } => {
                Some(AuthenticationResultFailed { reason: *reason, message: message.clone() })
            }
            _ => None,
        }
    }
}

impl std::fmt::Display for AuthenticationResult {
    /// Kotlin's `toString`: an entry's name, `Failed(reason=Lockout, message=…)`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthenticationResult::Failed { reason, message } => {
                write!(f, "Failed(reason={reason:?}, message={message})")
            }
            entry => write!(f, "{entry:?}"),
        }
    }
}

/// Where a platform's answer goes: given once, from any thread; dropped without one, the answer it was made with is
/// given (so a prompt that goes wrong never leaves a coroutine waiting).
pub struct AuthenticationAnswer<T>(Option<(Box<dyn FnOnce(T) + Send>, T)>);

impl<T> AuthenticationAnswer<T> {
    /// `send` given the answer, `otherwise` if there is none.
    pub fn new(otherwise: T, send: impl FnOnce(T) + Send + 'static) -> AuthenticationAnswer<T> {
        AuthenticationAnswer(Some((Box::new(send), otherwise)))
    }

    /// The answer.
    pub fn give(mut self, answer: T) {
        if let Some((send, _)) = self.0.take() {
            send(answer);
        }
    }
}

impl<T> Drop for AuthenticationAnswer<T> {
    fn drop(&mut self) {
        if let Some((send, otherwise)) = self.0.take() {
            send(otherwise);
        }
    }
}

/// Takes a prompt away (the coroutine waiting for it was cancelled): run on the UI thread, at most once.
pub type AuthenticationCancel = Box<dyn FnOnce()>;

struct Shared<T> {
    answer: Option<T>,
    waker: Option<Waker>,
}

/// An answer waited for; dropped before it came, `cancel` runs.
struct Waiting<T> {
    shared: Arc<Mutex<Shared<T>>>,
    cancel: Option<AuthenticationCancel>,
}

impl<T: Send + 'static> Waiting<T> {
    /// `ask` given where its answer goes.
    fn new(
        otherwise: T,
        ask: impl FnOnce(AuthenticationAnswer<T>) -> Option<AuthenticationCancel>,
        answered: fn(),
    ) -> Waiting<T> {
        let shared = Arc::new(Mutex::new(Shared { answer: None, waker: None }));
        let s = shared.clone();
        let cancel = ask(AuthenticationAnswer::new(otherwise, move |answer| {
            answered();
            let waker = {
                let mut s = s.lock().unwrap_or_else(|e| e.into_inner());
                s.answer = Some(answer);
                s.waker.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        }));
        Waiting { shared, cancel }
    }
}

impl<T> Future for Waiting<T> {
    type Output = T;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let answer = {
            let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            let answer = s.answer.take();
            if answer.is_none() {
                s.waker = Some(cx.waker().clone());
            }
            answer
        };
        match answer {
            Some(a) => {
                self.cancel = None;
                Poll::Ready(a)
            }
            None => Poll::Pending,
        }
    }
}

impl<T> Drop for Waiting<T> {
    fn drop(&mut self) {
        let answered = self.shared.lock().unwrap_or_else(|e| e.into_inner()).answer.is_some();
        if let Some(cancel) = self.cancel.take().filter(|_| !answered) {
            cancel();
        }
    }
}

/// A prompt of the app's is up (the systems show one at a time).
static ASKING: AtomicBool = AtomicBool::new(false);

/// The system's authentication prompt ([`LocalAuthenticator`]'s).
#[derive(Clone, PartialEq, Default)]
pub struct Authenticator(pub(crate) PlatformHandle);

impl Authenticator {
    /// Whether the user can be asked for `allowed_authenticators`, and whether something is enrolled (androidx's
    /// `BiometricManager.canAuthenticate`). On Android the app's manifest declares
    /// `android.permission.USE_BIOMETRIC`; without it: [`MissingPermission`](AuthenticationAvailability::MissingPermission).
    pub async fn availability(&self, allowed_authenticators: AllowedAuthenticators) -> AuthenticationAvailability {
        let platform = self.0.get();
        Waiting::new(
            AuthenticationAvailability::NotAvailable,
            |answer| {
                platform.authentication_availability(allowed_authenticators, answer);
                None
            },
            || {},
        )
        .await
    }

    /// Shows the prompt and waits for what comes of it. Cancelling the coroutine takes the prompt away; while one is
    /// up, another fails ([`Busy`](AuthenticationFailure::Busy)). On Android the app's manifest declares
    /// `android.permission.USE_BIOMETRIC`; without it: [`MissingPermission`](AuthenticationFailure::MissingPermission).
    pub async fn authenticate(&self, request: AuthenticationRequest) -> AuthenticationResult {
        if ASKING.swap(true, Ordering::AcqRel) {
            return AuthenticationResult::failed(AuthenticationFailure::Busy, "");
        }
        let platform = self.0.get();
        Waiting::new(
            AuthenticationResult::failed(AuthenticationFailure::Error, ""),
            |answer| platform.authenticate(&request, answer),
            || ASKING.store(false, Ordering::Release),
        )
        .await
    }
}

/// The system's authentication prompt: the host's platform's.
pub static LocalAuthenticator: KompozitionLocal<Authenticator> = KompozitionLocal::new_static(Authenticator::default);
