//! KompozR's haptics engine, a KompozR library (stage 18 H; its own crate from stage 20): haptics of the app's own, as
//! Apple's Core Haptics has them, beside Compose's `LocalHapticFeedback`
//! (which asks for the system's own feedback by its meaning): [`LocalHapticEngine`]'s [`HapticEngine`] performs
//! ready-made effects ([`HapticEffect`]: UIKit's feedback generators) and plays patterns ([`HapticPattern`]: taps and
//! vibrations with an intensity and a sharpness, curves moving both over time), each by a [`HapticPlayer`] prepared
//! ahead, that starts at once, stops, loops and follows its intensity and sharpness while it plays.
//!
//! The vibrator is one: what starts stops what was playing, and everything stops as the app is hidden.
//!
//! What a platform does is its [`PlatformHaptics`]: a player asks it for a stretch of its pattern
//! ([`HapticStretch`]), plays that, and at the stretch's end (on the app's main dispatcher, Kotlin's
//! `Dispatchers.Main`) the next. This library's own backends, set by its installer as the platform starts: Android
//! (`android`, with the Kotlin half in this crate's `android/` Gradle module, :kompoz-haptics): its vibrator. The web
//! (`web`, with its JavaScript, `haptics.js`): the Vibration API. Linux (`linux`): feedbackd (phones). macOS (`macos`):
//! the trackpad's feedback, the effects alone. Not available on Windows and headless. See docs/limits.md. A test sets
//! its own ([`set_haptics_backend`]).
//!
//! On Android `android.permission.VIBRATE` is declared by this library's module (a normal permission: the user isn't
//! asked). An app that took it out of its merged manifest plays nothing, a line in the log says so, and
//! [`HapticCapabilities::is_permission_missing`] is true.
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it (`kompoz::haptics`, its names in the prelude); an
//! app on the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_haptics);`. The line with the
//! core: Compose's `LocalHapticFeedback` (the system's own feedback by its meaning — a long press's, a text handle's —,
//! what the core's components ask for) stays the core's, a host's platform's; this engine, the app's own effects and
//! patterns, is this library's. A hidden app's player stops through the core's hook on the app's lifecycle
//! (`kompoz_ui::host::on_lifecycle_changed`).

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]
// (Compose's names: `LocalHapticEngine`)
#![allow(non_upper_case_globals)]

// What the platforms share (a pattern's stretch worked into steps, a switched motor's, the trackpad's feedback), plain
// Rust tested on every host, and the platforms' backends (stage 20 WP4: kompoz-platform's until then); Android's and
// the web's forms are worked out on every host.
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[allow(dead_code)] // (each platform uses its part)
mod shared;
#[cfg(any(target_family = "wasm", test))]
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
mod web;

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

kompoz_runtime::tls::thread_local! {
    /// The platform's haptics (its installer's: on the UI thread), made as they are first asked for.
    static SYSTEM: std::cell::Cell<Option<fn() -> Option<Rc<dyn PlatformHaptics>>>> = const { std::cell::Cell::new(None) };
    /// A test's, in place of the platform's.
    static BACKEND: RefCell<Option<Rc<dyn PlatformHaptics>>> = const { RefCell::new(None) };
}

/// The library's installer: the platform's haptics as a platform starts (on its UI thread). None on Windows and the
/// headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    #[cfg_attr(windows, allow(unused_imports))] // (none on Windows)
    use kompoz_platform_sys::library::PlatformKind;
    let system: Option<fn() -> Option<Rc<dyn PlatformHaptics>>> = match start.platform {
        #[cfg(target_os = "linux")]
        PlatformKind::Wayland | PlatformKind::X11 => Some(linux::haptics),
        #[cfg(target_os = "macos")]
        PlatformKind::MacOs => Some(macos::haptics),
        #[cfg(target_os = "android")]
        PlatformKind::Android => Some(android::haptics),
        #[cfg(all(target_family = "wasm", target_os = "unknown"))]
        PlatformKind::Web => Some(web::haptics),
        _ => None,
    };
    SYSTEM.with(|s| s.set(system));
    on_lifecycle_changed(lifecycle_changed);
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-haptics").on_jni_load(jni_load).on_start(start)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-haptics").on_start(start));

/// The haptics in place of the platform's on this thread (a test's; none: the platform's again).
pub fn set_haptics_backend(backend: Option<Rc<dyn PlatformHaptics>>) {
    BACKEND.with(|b| *b.borrow_mut() = backend);
    on_lifecycle_changed(lifecycle_changed);
}

/// The haptics of this thread: a test's, else the platform's.
pub fn haptics_backend() -> Option<Rc<dyn PlatformHaptics>> {
    BACKEND.with(|b| b.borrow().clone()).or_else(|| SYSTEM.with(Cell::get).and_then(|system| system()))
}

use kompoz_coroutines::{CoroutineScope, Dispatcher, Job, delay};
use kompoz_lifecycle::LifecycleState;
use kompoz_runtime::kt::KtToString;
use kompoz_runtime::{
    DisposableEffect, KompozitionLocal, KotlinProperties, MutableState, kompozable, mutable_state_of, named,
    on_dispose, remember_keyed,
};
use kompoz_ui::host::on_lifecycle_changed;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

/// How long a transient event counts in its pattern's length, in milliseconds: no platform's pulse is longer.
pub const HAPTIC_TRANSIENT_MILLIS: i32 = 30;
/// The longest continuous event, in milliseconds (Core Haptics').
pub const HAPTIC_MAX_CONTINUOUS_MILLIS: i32 = 30_000;
/// The shortest time between two changes given to a pattern as it plays, in nanoseconds (each starts its rest anew).
const CHANGE_INTERVAL: i64 = 50_000_000;
const MILLI: i64 = 1_000_000;

/// An event of a [`HapticPattern`] (Core Haptics' CHHapticEvent): a tap ([`HapticTransient`]) or a vibration
/// ([`HapticContinuous`]).
#[derive(Clone, Copy, PartialEq, Debug, KotlinProperties)]
pub struct HapticEvent {
    /// When it starts, from the pattern's start.
    pub time_millis: i32,
    /// How long it vibrates; 0: a tap.
    pub duration_millis: i32,
    /// How strong it is, 0 to 1.
    pub intensity: f32,
    /// How crisp it is, from a dull thump (0) to a precise click (1).
    pub sharpness: f32,
}

impl HapticEvent {
    /// Whether it is a tap.
    pub fn is_transient(&self) -> bool {
        self.duration_millis == 0
    }
    /// When it is over, a tap [`HAPTIC_TRANSIENT_MILLIS`] after it starts.
    fn end(&self) -> i64 {
        let length = if self.is_transient() { HAPTIC_TRANSIENT_MILLIS } else { self.duration_millis };
        self.time_millis as i64 + length as i64
    }
}

/// A tap (Core Haptics' hapticTransient).
///
/// Kotlin: `HapticTransient(timeMillis: Int = 0, intensity: Float = 1f, sharpness: Float = 0.5f): HapticEvent`
#[named]
pub fn HapticTransient(
    #[default(0)] time_millis: i32,
    #[default(1.0)] intensity: f32,
    #[default(0.5)] sharpness: f32,
) -> HapticEvent {
    HapticEvent { time_millis, duration_millis: 0, intensity, sharpness }
}

/// A vibration of `duration_millis`, at most 30 seconds (Core Haptics' hapticContinuous).
///
/// Kotlin: `HapticContinuous(durationMillis: Int, timeMillis: Int = 0, intensity: Float = 1f, sharpness: Float = 0.5f): HapticEvent`
#[named]
pub fn HapticContinuous(
    duration_millis: i32,
    #[default(0)] time_millis: i32,
    #[default(1.0)] intensity: f32,
    #[default(0.5)] sharpness: f32,
) -> HapticEvent {
    // (0 would make a tap of it: refused by the pattern, as every length below 1)
    let duration_millis = if duration_millis == 0 { -1 } else { duration_millis };
    HapticEvent { time_millis, duration_millis, intensity, sharpness }
}

/// What a [`HapticParameterCurve`] moves.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HapticParameter {
    /// The events' intensity multiplied, by 0 to 1 (1 before its first curve).
    Intensity,
    /// Added to the events' sharpness, -1 to 1 (0 before its first curve).
    Sharpness,
}

/// A point of a [`HapticParameterCurve`].
#[derive(Clone, Copy, PartialEq, Debug, KotlinProperties)]
pub struct HapticCurvePoint {
    /// From the curve's start.
    pub time_millis: i32,
    pub value: f32,
}

/// A [`HapticCurvePoint`] of its values.
///
/// Kotlin: `HapticCurvePoint(timeMillis: Int, value: Float)`
#[named(type)]
pub fn HapticCurvePoint(time_millis: i32, value: f32) -> HapticCurvePoint {
    HapticCurvePoint { time_millis, value }
}

/// A parameter of the whole pattern moved over time (Core Haptics' CHHapticParameterCurve): straight from point to
/// point (two at one time: a jump), its last value kept until the parameter's next curve.
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct HapticParameterCurve {
    pub parameter: HapticParameter,
    pub points: Vec<HapticCurvePoint>,
    /// When it starts, from the pattern's start.
    pub time_millis: i32,
}

/// A [`HapticParameterCurve`] of its values.
///
/// Kotlin: `HapticParameterCurve(parameter: HapticParameter, points: List<HapticCurvePoint>, timeMillis: Int = 0)`
#[named(type)]
pub fn HapticParameterCurve(
    parameter: HapticParameter,
    points: Vec<HapticCurvePoint>,
    #[default(0)] time_millis: i32,
) -> HapticParameterCurve {
    HapticParameterCurve { parameter, points, time_millis }
}

/// Why a [`HapticPattern`] can't be made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HapticPatternError(String);

impl fmt::Display for HapticPatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HapticPatternError {}

#[derive(PartialEq, Debug)]
struct PatternData {
    events: Vec<HapticEvent>,
    curves: Vec<HapticParameterCurve>,
    duration_millis: i32,
}

/// What is felt (Core Haptics' CHHapticPattern): events, and curves over them. Plain data, checked as it is made.
/// Where events overlap, the strongest is felt.
#[derive(Clone, PartialEq, Debug)]
pub struct HapticPattern {
    data: Arc<PatternData>,
}

/// A pattern of `events`, as [`HapticPattern::checked`] makes it; throws an IllegalArgumentException (panics) saying
/// what is wrong with them.
///
/// Kotlin: `HapticPattern(events: List<HapticEvent>, curves: List<HapticParameterCurve> = emptyList(), durationMillis: Int? = null)`
#[named(type)]
pub fn HapticPattern(
    events: Vec<HapticEvent>,
    #[default(Vec::new())] curves: Vec<HapticParameterCurve>,
    #[default(None)] duration_millis: Option<i32>,
) -> HapticPattern {
    match HapticPattern::checked(events, curves, duration_millis) {
        Ok(pattern) => pattern,
        Err(e) => kompoz_runtime::kt::panic_kt("IllegalArgumentException", &e.0),
    }
}

impl HapticPattern {
    /// A pattern of `events` with `curves` over them, `duration_millis` long (none: to the last event's end): how long
    /// a round of a looping player lasts, with the silence after its last event. Otherwise what is wrong with them.
    pub fn checked(
        mut events: Vec<HapticEvent>,
        mut curves: Vec<HapticParameterCurve>,
        duration_millis: Option<i32>,
    ) -> Result<HapticPattern, HapticPatternError> {
        let wrong = |what: String| Err(HapticPatternError(what));
        if events.is_empty() {
            return wrong("a haptic pattern needs an event".into());
        }
        for e in &events {
            if e.time_millis < 0 {
                return wrong(format!("a haptic event can't start at {} ms", e.time_millis));
            }
            if !(0..=HAPTIC_MAX_CONTINUOUS_MILLIS).contains(&e.duration_millis) {
                return wrong(format!("a continuous haptic event lasts 1 to {HAPTIC_MAX_CONTINUOUS_MILLIS} ms"));
            }
            for (name, value) in [("intensity", e.intensity), ("sharpness", e.sharpness)] {
                if !(0.0..=1.0).contains(&value) {
                    return wrong(format!("a haptic event's {name} is 0 to 1, not {value}"));
                }
            }
        }
        for c in &curves {
            let Some(first) = c.points.first() else { return wrong("a haptic curve needs a point".into()) };
            if c.time_millis < 0 || first.time_millis < 0 {
                return wrong("a haptic curve can't start before its pattern".into());
            }
            if c.points.windows(2).any(|p| p[1].time_millis < p[0].time_millis) {
                return wrong("a haptic curve's points come in their times' order".into());
            }
            let least = if c.parameter == HapticParameter::Intensity { 0.0 } else { -1.0 };
            if let Some(p) = c.points.iter().find(|p| !(least..=1.0).contains(&p.value)) {
                return wrong(format!("a curve of {:?} has values of {least} to 1, not {}", c.parameter, p.value));
            }
        }
        events.sort_by_key(|e| e.time_millis);
        curves.sort_by_key(|c| c.time_millis);
        for parameter in [HapticParameter::Intensity, HapticParameter::Sharpness] {
            let mut free = 0;
            for c in curves.iter().filter(|c| c.parameter == parameter) {
                let at = |p: &HapticCurvePoint| c.time_millis as i64 + p.time_millis as i64;
                if at(&c.points[0]) < free {
                    return wrong(format!("two curves of {parameter:?} overlap"));
                }
                free = c.points.last().map_or(free, at);
            }
        }
        // (no round is shorter than a tap: a loop of them doesn't keep the app busy)
        let end = events.iter().map(HapticEvent::end).max().unwrap_or(0).max(HAPTIC_TRANSIENT_MILLIS as i64);
        let Ok(end) = i32::try_from(end) else { return wrong("a haptic pattern can't be that long".into()) };
        let duration = duration_millis.unwrap_or(end);
        if duration < end {
            return wrong(format!("a haptic pattern of {duration} ms can't hold events of {end} ms"));
        }
        Ok(HapticPattern { data: Arc::new(PatternData { events, curves, duration_millis: duration }) })
    }

    /// Its events, in their times' order.
    pub fn events(&self) -> Vec<HapticEvent> {
        self.data.events.clone()
    }
    /// Its curves, in their times' order.
    pub fn curves(&self) -> Vec<HapticParameterCurve> {
        self.data.curves.clone()
    }
    /// How long it lasts, in milliseconds.
    pub fn duration_millis(&self) -> i32 {
        self.data.duration_millis
    }
}

/// Ready-made feedback (UIKit's feedback generators).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HapticEffect {
    /// Small, light things met.
    ImpactLight,
    ImpactMedium,
    /// Large, heavy things met.
    ImpactHeavy,
    /// Soft, yielding things met.
    ImpactSoft,
    /// Hard things met.
    ImpactRigid,
    /// A selection moved: a picker's, a slider's step.
    Selection,
    /// A task is done.
    Success,
    /// Something needs a look.
    Warning,
    /// A task failed.
    Error,
}

impl HapticEffect {
    /// What it is made of where the platform has nothing of its own for it, `intensity` (0 to 1) times as strong.
    pub fn pattern(&self, intensity: f32) -> HapticPattern {
        // (when, the intensity, the sharpness)
        let taps: &[(i32, f32, f32)] = match self {
            HapticEffect::ImpactLight => &[(0, 0.45, 0.7)],
            HapticEffect::ImpactMedium => &[(0, 0.7, 0.6)],
            HapticEffect::ImpactHeavy => &[(0, 1.0, 0.4)],
            HapticEffect::ImpactSoft => &[(0, 0.45, 0.1)],
            HapticEffect::ImpactRigid => &[(0, 0.9, 1.0)],
            HapticEffect::Selection => &[(0, 0.35, 0.9)],
            HapticEffect::Success => &[(0, 0.6, 0.6), (130, 1.0, 0.7)],
            HapticEffect::Warning => &[(0, 1.0, 0.6), (180, 0.6, 0.6)],
            HapticEffect::Error => &[(0, 0.8, 0.7), (100, 0.8, 0.7), (200, 1.0, 0.7), (320, 0.5, 0.3)],
        };
        let intensity = unit(intensity);
        let tap = |&(time_millis, i, sharpness): &(i32, f32, f32)| HapticEvent {
            time_millis,
            duration_millis: 0,
            intensity: i * intensity,
            sharpness,
        };
        HapticPattern(taps.iter().map(tap).collect())
    }
}

/// What a vibrator may have of its own (Android's `VibrationEffect.Composition` primitives).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HapticPrimitive {
    Click,
    Thud,
    Spin,
    QuickRise,
    SlowRise,
    QuickFall,
    Tick,
    LowTick,
}

impl HapticPrimitive {
    /// All of them, in Android's order (its number for each: the place here, from 1).
    pub const ALL: [HapticPrimitive; 8] = [
        HapticPrimitive::Click,
        HapticPrimitive::Thud,
        HapticPrimitive::Spin,
        HapticPrimitive::QuickRise,
        HapticPrimitive::SlowRise,
        HapticPrimitive::QuickFall,
        HapticPrimitive::Tick,
        HapticPrimitive::LowTick,
    ];
}

/// What the device can do.
#[derive(Clone, PartialEq, Eq, Debug, Default, KotlinProperties)]
pub struct HapticCapabilities {
    /// There is a vibrator, which plays patterns.
    pub has_vibrator: bool,
    /// It vibrates stronger and weaker; otherwise an intensity is the share of the time it is on.
    pub has_amplitude_control: bool,
    /// A vibration's sharpness is the hardware's; otherwise only taps are told apart by theirs.
    pub has_sharpness_control: bool,
    /// [`HapticEffect`]s are performed (a Mac's trackpad performs them without playing patterns).
    pub has_effects: bool,
    /// The primitives it has (Android 11 and later).
    pub primitives: Vec<HapticPrimitive>,
    /// The app's Android manifest doesn't declare `android.permission.VIBRATE`: the rest says there is nothing.
    pub is_permission_missing: bool,
}

/// `toString()` as a Kotlin data class writes it (an app's own data class can hold them).
macro_rules! data_text {
    ($($t:ident($($name:literal: $value:ident $(($($call:tt)*))?),*);)*) => {$(
        impl KtToString for $t {
            fn kt_write(&self, out: &mut String) {
                let fields = [$(($name, self.$value $(($($call)*))?.kt_to_string())),*];
                let fields = fields.map(|(name, value)| format!("{name}={value}"));
                out.push_str(&format!("{}({})", stringify!($t), fields.join(", ")));
            }
        }
    )*};
}
data_text! {
    HapticEvent("timeMillis": time_millis, "durationMillis": duration_millis, "intensity": intensity, "sharpness": sharpness);
    HapticCurvePoint("timeMillis": time_millis, "value": value);
    HapticParameterCurve("parameter": parameter, "points": points, "timeMillis": time_millis);
    HapticPattern("events": events(), "curves": curves(), "durationMillis": duration_millis());
    HapticCapabilities("hasVibrator": has_vibrator, "hasAmplitudeControl": has_amplitude_control,
        "hasSharpnessControl": has_sharpness_control, "hasEffects": has_effects, "primitives": primitives,
        "isPermissionMissing": is_permission_missing);
}

impl HapticCapabilities {
    /// Whether it has `primitive`.
    pub fn supports(&self, primitive: HapticPrimitive) -> bool {
        self.primitives.contains(&primitive)
    }
}

/// The part of a pattern a player asks its platform to play.
#[derive(Clone, PartialEq, Debug)]
pub struct HapticStretch {
    pub pattern: HapticPattern,
    /// Where in the pattern it starts, in milliseconds.
    pub from_millis: i32,
    /// Whether the pattern starts again at its end.
    pub is_looping: bool,
    /// What the events' intensity is multiplied by, 0 to 1.
    pub intensity: f32,
    /// What is added to the events' sharpness, -1 to 1.
    pub sharpness: f32,
    /// Whether the player was changed as it played (a vibration already felt goes on).
    pub is_changed: bool,
}

impl HapticStretch {
    /// All of `pattern`, once, as it is.
    pub fn new(pattern: HapticPattern) -> HapticStretch {
        HapticStretch { pattern, from_millis: 0, is_looping: false, intensity: 1.0, sharpness: 0.0, is_changed: false }
    }
}

/// A [`HapticStretch`] ready to be played.
pub struct PreparedHaptic {
    /// Starts it in place of what is felt (nothing left to feel: stops that); whether the system took it.
    pub play: Box<dyn Fn() -> bool>,
    /// Where in the pattern it ends (the pattern's duration: at the round's end); none: it loops by itself until it is
    /// cancelled.
    pub until_millis: Option<i32>,
}

/// A platform's haptics: on the UI thread, the same object each time it is asked for.
pub trait PlatformHaptics {
    fn capabilities(&self) -> HapticCapabilities;
    /// Performs `effect`, `intensity` (above 0, to 1) times as strong where it can; whether the system was asked to.
    fn perform(&self, effect: HapticEffect, intensity: f32) -> bool;
    /// `stretch` made ready (asked only where there is a vibrator).
    fn prepare(&self, stretch: &HapticStretch) -> PreparedHaptic;
    /// Stops what is felt.
    fn cancel(&self);
    /// Something was to be played that [`capabilities`](Self::capabilities) say can't be: logs why, if the app can
    /// do something about it.
    fn not_played(&self) {}
}

fn unit(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value.clamp(0.0, 1.0) }
}

/// The device's haptics ([`LocalHapticEngine`]'s).
#[derive(Clone, Default, PartialEq)]
pub struct HapticEngine {
    /// The app's main dispatcher, whose time the players keep (as a player is made: none outside a host, where
    /// nothing plays).
    dispatcher: Option<Dispatcher>,
}

kompoz_runtime::tls::thread_local! {
    /// The player that plays (the vibrator is the device's, whatever the windows).
    static PLAYING: RefCell<Weak<PlayerState>> = const { RefCell::new(Weak::new()) };
}

fn playing() -> Option<Rc<PlayerState>> {
    PLAYING.with(|p| p.borrow().upgrade()).filter(|p| p.is_playing.peek())
}

#[named]
impl HapticEngine {
    /// What the device can do (nothing, where the platform has no haptics).
    pub fn capabilities(&self) -> HapticCapabilities {
        haptics_backend().map(|h| h.capabilities()).unwrap_or_default()
    }

    /// Performs `effect`, at once, `intensity` (0 to 1) times as strong where the platform can; whether the system was
    /// asked to. It stops the player that plays.
    ///
    /// Kotlin: `perform(effect: HapticEffect, intensity: Float = 1f): Boolean`
    pub fn perform(&self, effect: HapticEffect, #[default(1.0)] intensity: f32) -> bool {
        self.perform_with(effect, intensity)
    }

    /// Kotlin's `perform(effect, intensity)`, in plain Rust.
    pub fn perform_with(&self, effect: HapticEffect, intensity: f32) -> bool {
        let intensity = unit(intensity);
        let Some(haptics) = haptics_backend().filter(|_| intensity > 0.0) else { return false };
        if !haptics.capabilities().has_effects {
            haptics.not_played();
            return false;
        }
        if let Some(p) = playing() {
            p.stop();
        }
        haptics.perform(effect, intensity)
    }

    /// A player of `pattern`, made ready: [`start`](HapticPlayer::start) has only to tell the system. `is_looping`:
    /// the pattern starts again at its end (its `durationMillis`) until the player is stopped.
    ///
    /// Kotlin: `prepare(pattern: HapticPattern, isLooping: Boolean = false): HapticPlayer`
    pub fn prepare(&self, pattern: HapticPattern, #[default(false)] is_looping: bool) -> HapticPlayer {
        self.prepare_with(pattern, is_looping)
    }

    /// Kotlin's `prepare(pattern, isLooping)`, in plain Rust.
    pub fn prepare_with(&self, pattern: HapticPattern, is_looping: bool) -> HapticPlayer {
        let state = Rc::new(PlayerState {
            engine: HapticEngine { dispatcher: self.dispatcher.clone().or_else(Dispatcher::try_main) },
            pattern,
            is_looping,
            intensity: Cell::new(1.0),
            sharpness: Cell::new(0.0),
            is_playing: mutable_state_of(false),
            ready: RefCell::new(None),
            begun: Cell::new(0),
            is_changed: Cell::new(false),
            changed_at: Cell::new(i64::MIN),
            loops_itself: Cell::new(false),
            following: RefCell::new(None),
            changing: RefCell::new(None),
        });
        state.make_ready();
        HapticPlayer { state }
    }

    /// Plays `pattern` once, now: its player, already started.
    pub fn play(&self, pattern: HapticPattern) -> HapticPlayer {
        let player = self.prepare(pattern);
        player.start();
        player
    }
}

impl HapticEngine {
    /// An engine whose players keep `dispatcher`'s time (a host's other than the app's main one).
    pub fn with_dispatcher(dispatcher: Dispatcher) -> HapticEngine {
        HapticEngine { dispatcher: Some(dispatcher) }
    }
}

/// A host's lifecycle moved (the core's hook): hidden, the player of its dispatcher stops (a hidden app isn't let
/// vibrate).
fn lifecycle_changed(dispatcher: &Dispatcher, state: LifecycleState) {
    if state < LifecycleState::Started
        && let Some(p) = playing().filter(|p| p.engine.dispatcher.as_ref() == Some(dispatcher))
    {
        p.stop();
    }
}

/// A round's stretch from its start, kept with whom it was made by and from what.
struct Ready {
    by: Rc<dyn PlatformHaptics>,
    stretch: HapticStretch,
    haptic: Rc<PreparedHaptic>,
}

struct PlayerState {
    engine: HapticEngine,
    pattern: HapticPattern,
    is_looping: bool,
    intensity: Cell<f32>,
    sharpness: Cell<f32>,
    is_playing: MutableState<bool>,
    ready: RefCell<Option<Ready>>,
    /// When the round that plays began (the dispatcher's time).
    begun: Cell<i64>,
    /// Changed since it started, and when last.
    is_changed: Cell<bool>,
    changed_at: Cell<i64>,
    /// What plays goes on by itself until it is cancelled.
    loops_itself: Cell<bool>,
    /// What waits for the stretch's end, and for a change's turn.
    following: RefCell<Option<Job>>,
    changing: RefCell<Option<Job>>,
}

impl PlayerState {
    fn vibrator(&self) -> Option<Rc<dyn PlatformHaptics>> {
        haptics_backend().filter(|h| h.capabilities().has_vibrator)
    }

    fn now(&self) -> i64 {
        self.engine.dispatcher.as_ref().map_or(0, Dispatcher::now)
    }

    fn stretch(&self, from_millis: i32) -> HapticStretch {
        HapticStretch {
            pattern: self.pattern.clone(),
            from_millis,
            is_looping: self.is_looping,
            intensity: self.intensity.get(),
            sharpness: self.sharpness.get(),
            is_changed: self.is_changed.get(),
        }
    }

    /// A round from its start, made ready if it isn't.
    fn round(&self, haptics: &Rc<dyn PlatformHaptics>) -> Rc<PreparedHaptic> {
        let stretch = self.stretch(0);
        if let Some(r) = &*self.ready.borrow()
            && Rc::ptr_eq(&r.by, haptics)
            && r.stretch == stretch
        {
            return r.haptic.clone();
        }
        let haptic = Rc::new(haptics.prepare(&stretch));
        *self.ready.borrow_mut() = Some(Ready { by: haptics.clone(), stretch, haptic: haptic.clone() });
        haptic
    }

    /// Ready for the next start.
    fn make_ready(&self) {
        self.is_changed.set(false);
        if let Some(h) = self.vibrator() {
            self.round(&h);
        }
    }

    fn start(self: &Rc<Self>) -> bool {
        let (Some(haptics), Some(_)) = (self.vibrator(), &self.engine.dispatcher) else {
            if let Some(h) = haptics_backend() {
                h.not_played();
            }
            return false;
        };
        if let Some(p) = playing() {
            p.end();
            // (the system may keep what loops over what doesn't)
            if p.loops_itself.get() {
                haptics.cancel();
            }
        }
        self.is_changed.set(false);
        self.changed_at.set(i64::MIN);
        let round = self.round(&haptics);
        if !(round.play)() {
            return false;
        }
        self.begun.set(self.now());
        self.is_playing.set(true);
        PLAYING.with(|p| *p.borrow_mut() = Rc::downgrade(self));
        self.follow(round.until_millis);
        true
    }

    /// Waits for the end of the stretch that plays, and plays what comes after it. (Of what loops by itself there is
    /// no end: the wait only keeps the player.)
    fn follow(self: &Rc<Self>, until_millis: Option<i32>) {
        self.loops_itself.set(until_millis.is_none());
        if let Some(job) = self.following.take() {
            job.cancel();
        }
        let Some(dispatcher) = &self.engine.dispatcher else { return };
        let me = self.clone();
        let job = CoroutineScope::new(dispatcher).launch(async move {
            let mut until_millis = until_millis;
            while let Some(until) = until_millis {
                let left = me.begun.get() + until as i64 * MILLI - me.now();
                delay(Duration::from_nanos(left.max(0) as u64)).await;
                let mut from = until;
                if from >= me.pattern.duration_millis() {
                    if !me.is_looping {
                        me.end();
                        return me.make_ready();
                    }
                    // (later than a whole round, as after the process slept: from now on)
                    let length = me.pattern.duration_millis() as i64 * MILLI;
                    let next = me.begun.get() + length;
                    me.begun.set(if me.now() - next >= length { me.now() } else { next });
                    from = 0;
                }
                let Some(haptics) = me.vibrator() else { return me.end() };
                let next = if from == 0 { me.round(&haptics) } else { Rc::new(haptics.prepare(&me.stretch(from))) };
                if !(next.play)() {
                    return me.end();
                }
                // (a stretch is a millisecond at least)
                until_millis = next.until_millis.map(|u| u.max(from + 1));
            }
            me.loops_itself.set(true);
            std::future::pending::<()>().await;
        });
        *self.following.borrow_mut() = Some(job);
    }

    /// No longer playing; what is felt is left to itself.
    fn end(&self) {
        self.is_playing.set(false);
        for job in [self.changing.take(), self.following.take()].into_iter().flatten() {
            job.cancel();
        }
    }

    fn stop(&self) {
        if !self.is_playing.peek() {
            return;
        }
        self.end();
        if let Some(h) = haptics_backend() {
            h.cancel();
        }
        self.make_ready();
    }

    /// The intensity or the sharpness changed: what is left of the pattern played with them, not more often than
    /// [`CHANGE_INTERVAL`] and not over a tap being felt; not playing, the round made ready with them.
    fn changed(self: &Rc<Self>) {
        if !self.is_playing.peek() {
            return self.make_ready();
        }
        if self.changing.borrow().is_some() {
            return;
        }
        let now = self.now();
        let position = self.position(now);
        let events = self.pattern.data.events.iter();
        let taps = events.filter(|e| e.is_transient() && e.time_millis as i64 * MILLI <= position);
        let tap_left = taps.map(|e| e.end() * MILLI - position).max().unwrap_or(0);
        let wait = self.changed_at.get().saturating_add(CHANGE_INTERVAL).saturating_sub(now).max(tap_left);
        let Some(dispatcher) = self.engine.dispatcher.as_ref().filter(|_| wait > 0) else { return self.change() };
        let me = self.clone();
        let job = CoroutineScope::new(dispatcher).launch(async move {
            delay(Duration::from_nanos(wait as u64)).await;
            drop(me.changing.take());
            me.change();
        });
        *self.changing.borrow_mut() = Some(job);
    }

    /// Where in its round it is, in nanoseconds.
    fn position(&self, now: i64) -> i64 {
        let position = (now - self.begun.get()).max(0);
        if self.is_looping { position % (self.pattern.duration_millis() as i64 * MILLI) } else { position }
    }

    fn change(self: &Rc<Self>) {
        let now = self.now();
        let position = self.position(now);
        if position >= self.pattern.duration_millis() as i64 * MILLI {
            return; // (over: `follow` is about to say so)
        }
        let Some(haptics) = self.vibrator() else { return self.end() };
        self.begun.set(now - position);
        self.changed_at.set(now);
        self.is_changed.set(true);
        let rest = haptics.prepare(&self.stretch((position / MILLI) as i32));
        // (the system may keep what loops over what doesn't)
        if self.loops_itself.get() && rest.until_millis.is_some() {
            haptics.cancel();
        }
        if (rest.play)() { self.follow(rest.until_millis) } else { self.end() }
    }
}

/// Plays a [`HapticPattern`] (Core Haptics' CHHapticAdvancedPatternPlayer): [`HapticEngine::prepare`]'s, or
/// [`remember_haptic_player`]'s. What plays goes on without its handles.
#[derive(Clone)]
pub struct HapticPlayer {
    state: Rc<PlayerState>,
}

impl PartialEq for HapticPlayer {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
    }
}

impl fmt::Debug for HapticPlayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HapticPlayer").field("pattern", &self.state.pattern).finish_non_exhaustive()
    }
}

impl HapticPlayer {
    /// Plays the pattern from its start, now; what was playing stops. False where there is no vibrator (or, on Android,
    /// no `VIBRATE` permission), or the system refused.
    pub fn start(&self) -> bool {
        self.state.start()
    }
    /// Stops it, at once.
    pub fn stop(&self) {
        self.state.stop();
    }
    /// Whether it plays (a state: what reads it composes again as it changes).
    pub fn is_playing(&self) -> bool {
        self.state.is_playing.get()
    }
    pub fn pattern(&self) -> HapticPattern {
        self.state.pattern.clone()
    }
    pub fn is_looping(&self) -> bool {
        self.state.is_looping
    }
    /// What the events' intensity is multiplied by (1 at first).
    pub fn intensity(&self) -> f32 {
        self.state.intensity.get()
    }
    /// Multiplies the events' intensity by `value`, 0 to 1 (Core Haptics' hapticIntensityControl): as it plays too,
    /// at most every 50 ms.
    pub fn set_intensity(&self, value: f32) {
        let value = unit(value);
        if self.state.intensity.replace(value) != value {
            self.state.changed();
        }
    }
    /// What is added to the events' sharpness (0 at first).
    pub fn sharpness(&self) -> f32 {
        self.state.sharpness.get()
    }
    /// Adds `value`, -1 to 1, to the events' sharpness (Core Haptics' hapticSharpnessControl): as it plays too, for
    /// what the platform can still sharpen then.
    pub fn set_sharpness(&self, value: f32) {
        let value = if value.is_nan() { 0.0 } else { value.clamp(-1.0, 1.0) };
        if self.state.sharpness.replace(value) != value {
            self.state.changed();
        }
    }
}

/// A player of `pattern`, made ready as it is composed and stopped as it leaves the composition (or as `pattern` or
/// `is_looping` change, which make another).
///
/// Kotlin: `rememberHapticPlayer(pattern: HapticPattern, isLooping: Boolean = false): HapticPlayer`
#[kompozable]
pub fn remember_haptic_player(pattern: HapticPattern, #[default(false)] is_looping: bool) -> HapticPlayer {
    let mut engine = LocalHapticEngine.current();
    if engine.dispatcher.is_none() {
        // (the host's own: its player stops as that host is hidden)
        engine.dispatcher = kompoz_coroutines::LocalDispatcher.current();
    }
    let key = (engine.clone(), pattern.clone(), is_looping);
    let player = remember_keyed(key, move || engine.prepare_with(pattern, is_looping));
    let p = player.clone();
    DisposableEffect(player.clone(), move || on_dispose(move || p.stop()));
    player
}

/// The device's haptics: the platform's (this library's backend, set as the platform starts).
pub static LocalHapticEngine: KompozitionLocal<HapticEngine> = KompozitionLocal::new_static(HapticEngine::default);
