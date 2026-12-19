//! KompozR's authentication prompt, a KompozR library (stage 18 D; its own crate from stage 20): the system's
//! authentication prompt: the user asked to prove it is them with what unlocks the device (a
//! fingerprint, a face, the PIN, the pattern, the password), by the system's own dialog; the app learns only whether
//! they did. [`LocalAuthenticator`]'s [`Authenticator`] answers whether it can be asked
//! ([`availability`](Authenticator::availability): nothing to ask with, nothing enrolled) and asks it
//! ([`authenticate`](Authenticator::authenticate)), both suspending; a coroutine cancelled while it waits takes the
//! prompt away.
//!
//! Android: the framework's `BiometricPrompt` (Android 10 without an enrolled biometric: `KeyguardManager`'s
//! credential screen); `android.permission.USE_BIOMETRIC` is declared by this library's module (an app that took it
//! out of its merged manifest gets `MissingPermission`, the log naming it). Windows: Windows Hello
//! (`UserConsentVerifier`). macOS: LocalAuthentication (Touch ID, the watch, the password). Linux: polkit, through the action the app's package installs. Not available on the web
//! (WebAuthn proves a user to a server that registered them, it has no prompt of its own for an app) and headless.
//! See docs/limits.md.
//!
//! What it isn't: a key. The answer is the system's word to this process; nothing is unlocked or decrypted by it.
//!
//! What asks is the platform's [`PlatformAuthentication`] (the process's: [`set_authentication_backend`]), this
//! library's own backends, set by its installer as the platform starts (`linux`, `windows`, `macos`; `android`, with the
//! Kotlin half in this crate's `android/` Gradle module, :kompoz-authentication, whose manifest declares
//! `USE_BIOMETRIC`). A test sets one of its own (or gives an authenticator one: [`Authenticator::with_backend`]).
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it (`kompoz::authentication`, its names in the
//! prelude); an app on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_authentication);`.
//! The secure windows (`LocalActivity`'s `setRecentsScreenshotEnabled`, a window kept out of screenshots) are the
//! core's: a window's, not the prompt's.

#![deny(unsafe_code, unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]
// (Compose's names: `LocalAuthenticator`)
#![allow(non_upper_case_globals)]

// The platforms' backends (stage 20 WP4: kompoz-platform's until then); Android's answers are read on every host.
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

/// The platforms' prompts as the process's (the library's installer: a platform starting; Android's as its natives
/// load, where the app's classes are found). None on the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    use kompoz_platform_sys::library::PlatformKind;
    match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => set_authentication_backend(Some(Arc::new(System))),
        #[cfg(windows)]
        PlatformKind::Windows => set_authentication_backend(Some(Arc::new(System))),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => set_authentication_backend(Some(Arc::new(System))),
        _ => {}
    }
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
    set_authentication_backend(Some(Arc::new(System)));
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-authentication").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-authentication").on_start(start));

/// The system's prompt of the platform this is built for.
#[cfg(any(target_os = "linux", windows, target_os = "macos", target_os = "android"))]
struct System;

#[cfg(any(target_os = "linux", windows, target_os = "macos", target_os = "android"))]
impl PlatformAuthentication for System {
    fn availability(&self, allowed: AllowedAuthenticators, answer: AuthenticationAnswer<AuthenticationAvailability>) {
        #[cfg(target_os = "linux")]
        linux::availability(allowed, answer);
        #[cfg(windows)]
        windows::availability(allowed, answer);
        #[cfg(target_os = "macos")]
        answer.give(macos::availability(allowed));
        #[cfg(target_os = "android")]
        answer.give(android::availability(allowed));
    }

    fn authenticate(
        &self,
        request: &AuthenticationRequest,
        answer: AuthenticationAnswer<AuthenticationResult>,
    ) -> Option<AuthenticationCancel> {
        #[cfg(target_os = "linux")]
        return linux::authenticate(request, answer);
        #[cfg(windows)]
        return windows::authenticate(request, answer);
        #[cfg(target_os = "macos")]
        return macos::authenticate(request, answer);
        #[cfg(target_os = "android")]
        return android::authenticate(request, answer);
    }
}

use kompoz_runtime::KompozitionLocal;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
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
    /// Android: the app's merged manifest doesn't have `android.permission.USE_BIOMETRIC`.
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
    /// Android: the app's merged manifest doesn't have `android.permission.USE_BIOMETRIC`.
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

/// What shows the system's prompt (a platform's, a test's): called on the UI thread.
pub trait PlatformAuthentication: Send + Sync {
    /// Whether the prompt can be shown for `allowed`, and whether something is enrolled: the answer given once, from
    /// any thread.
    fn availability(&self, allowed: AllowedAuthenticators, answer: AuthenticationAnswer<AuthenticationAvailability>);
    /// The prompt shown over the app's window: what came of it given once, from any thread (after the prompt was taken
    /// away too). What it returns takes the prompt away.
    fn authenticate(
        &self,
        request: &AuthenticationRequest,
        answer: AuthenticationAnswer<AuthenticationResult>,
    ) -> Option<AuthenticationCancel>;
}

static BACKEND: RwLock<Option<Arc<dyn PlatformAuthentication>>> = RwLock::new(None);

/// The platform's prompt (set as it starts; a test's).
pub fn set_authentication_backend(backend: Option<Arc<dyn PlatformAuthentication>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's prompt, if it has one.
pub fn authentication_backend() -> Option<Arc<dyn PlatformAuthentication>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The system's authentication prompt ([`LocalAuthenticator`]'s).
#[derive(Clone, Default)]
pub struct Authenticator {
    backend: Option<Arc<dyn PlatformAuthentication>>,
}

impl PartialEq for Authenticator {
    fn eq(&self, other: &Self) -> bool {
        match (&self.backend, &other.backend) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl Authenticator {
    /// This prompt asked of `backend` (a test's), not the platform's.
    pub fn with_backend(backend: Arc<dyn PlatformAuthentication>) -> Authenticator {
        Authenticator { backend: Some(backend) }
    }

    fn backend(&self) -> Option<Arc<dyn PlatformAuthentication>> {
        self.backend.clone().or_else(authentication_backend)
    }

    /// Whether the user can be asked for `allowed_authenticators`, and whether something is enrolled (androidx's
    /// `BiometricManager.canAuthenticate`). On Android the app's merged manifest has
    /// `android.permission.USE_BIOMETRIC` (this library's module declares it); without it: [`MissingPermission`](AuthenticationAvailability::MissingPermission).
    pub async fn availability(&self, allowed_authenticators: AllowedAuthenticators) -> AuthenticationAvailability {
        let backend = self.backend();
        Waiting::new(
            AuthenticationAvailability::NotAvailable,
            |answer| {
                match backend {
                    Some(b) => b.availability(allowed_authenticators, answer),
                    None => answer.give(AuthenticationAvailability::NotAvailable),
                }
                None
            },
            || {},
        )
        .await
    }

    /// Shows the prompt and waits for what comes of it. Cancelling the coroutine takes the prompt away; while one is
    /// up, another fails ([`Busy`](AuthenticationFailure::Busy)). On Android the app's merged manifest has
    /// `android.permission.USE_BIOMETRIC` (this library's module declares it); without it: [`MissingPermission`](AuthenticationFailure::MissingPermission).
    pub async fn authenticate(&self, request: AuthenticationRequest) -> AuthenticationResult {
        if ASKING.swap(true, Ordering::AcqRel) {
            return AuthenticationResult::failed(AuthenticationFailure::Busy, "");
        }
        let backend = self.backend();
        Waiting::new(
            AuthenticationResult::failed(AuthenticationFailure::Error, ""),
            |answer| match backend {
                Some(b) => b.authenticate(&request, answer),
                None => {
                    answer.give(AuthenticationResult::failed(AuthenticationFailure::NotAvailable, ""));
                    None
                }
            },
            || ASKING.store(false, Ordering::Release),
        )
        .await
    }
}

/// The system's authentication prompt: the platform's (this library's backend, set as the platform starts).
pub static LocalAuthenticator: KompozitionLocal<Authenticator> = KompozitionLocal::new_static(Authenticator::default);
