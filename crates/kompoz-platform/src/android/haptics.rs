//! (stage 18 H) Haptics on Android: a stretch of a pattern as the best `VibrationEffect` the vibrator has for it
//! ([`translate`], plain Rust, tested on every host) —
//!
//! - taps alone: `VibrationEffect.Composition`'s primitives (Android 11), where the vibrator has those used;
//! - with vibrations: an envelope of intensity and sharpness (`BasicEnvelopeBuilder`, Android 16) where the hardware
//!   takes it and the pattern fits its limits; not for a loop that vibrates across its seam nor for what goes on after
//!   a change (an envelope begins and ends at rest: it would stutter);
//! - otherwise a waveform of amplitudes; without amplitude control, of on and off —
//!
//! made and played by KompozHaptics (a Kotlin object of this crate's `android/` module) as touch feedback, so the
//! user's setting for that decides.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::haptics::{Rendered, Tap, render, steps, switched};
use kompoz_ui::haptics::{HapticCapabilities, HapticEffect, HapticPrimitive, HapticStretch};

/// The most steps of one waveform, the most primitives of one composition (a longer stretch goes on in another).
const MAX_STEPS: usize = 2000;
const MAX_PRIMITIVES: usize = 200;
/// `VibrationEffect.DEFAULT_AMPLITUDE`: on.
const ON: i32 = -1;

/// What the vibrator can do (KompozHaptics's `vibrator()`).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Vibrator {
    pub is_there: bool,
    pub has_amplitude_control: bool,
    /// How long each primitive takes, in milliseconds, in [`HapticPrimitive::ALL`]'s order; none: it hasn't it.
    pub primitives: [Option<i32>; 8],
    pub envelope: Option<Envelope>,
    /// The app's manifest doesn't declare `android.permission.VIBRATE`.
    pub is_permission_missing: bool,
}

/// The limits of an envelope (`VibratorEnvelopeEffectInfo`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Envelope {
    pub max_size: i32,
    pub min_point_millis: i32,
    pub max_point_millis: i32,
    pub max_millis: i32,
}

impl Vibrator {
    /// KompozHaptics's numbers: whether there is one, its amplitude control, the primitives' durations (0: Android 11
    /// doesn't tell; -1: it hasn't it), the envelope's limits (0: none), whether
    /// the permission is missing.
    pub fn decode(values: &[i32]) -> Vibrator {
        let at = |i: usize| values.get(i).copied().unwrap_or(0);
        let mut primitives = [None; 8];
        for (i, p) in primitives.iter_mut().enumerate() {
            *p = match values.get(2 + i).copied().unwrap_or(-1) {
                -1 => None,
                // (a tick is shorter than the others)
                0 => Some(if HapticPrimitive::ALL[i] == HapticPrimitive::Tick { 5 } else { 12 }),
                millis => Some(millis),
            };
        }
        let envelope = Envelope {
            max_size: at(10),
            min_point_millis: at(11).max(1),
            max_point_millis: at(12),
            max_millis: at(13),
        };
        Vibrator {
            is_there: at(0) != 0,
            has_amplitude_control: at(1) != 0,
            primitives,
            envelope: Some(envelope).filter(|e| e.max_size > 0 && e.max_point_millis > 0),
            is_permission_missing: at(14) != 0,
        }
    }

    pub fn capabilities(&self) -> HapticCapabilities {
        HapticCapabilities {
            has_vibrator: self.is_there,
            has_amplitude_control: self.has_amplitude_control,
            has_sharpness_control: self.envelope.is_some(),
            has_effects: self.is_there,
            primitives: HapticPrimitive::ALL.into_iter().filter(|&p| self.duration(p).is_some()).collect(),
            is_permission_missing: self.is_permission_missing,
        }
    }

    fn duration(&self, primitive: HapticPrimitive) -> Option<i32> {
        self.primitives[primitive as usize]
    }
}

/// A primitive of a composition, `delay` milliseconds after the one before it ended.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Played {
    pub primitive: HapticPrimitive,
    pub scale: f32,
    pub delay: i32,
}

/// A `VibrationEffect` to be made.
#[derive(Clone, PartialEq, Debug)]
pub enum Effect {
    /// Nothing to feel.
    Silence,
    Composition(Vec<Played>),
    /// Its points: the intensity, the sharpness, and how long it takes to them in milliseconds.
    Envelope {
        initial_sharpness: f32,
        points: Vec<(f32, f32, i32)>,
    },
    /// How long each step is and its amplitude (0 to 255, or [`ON`]); the step it starts again at (-1: none).
    Waveform {
        timings: Vec<i32>,
        amplitudes: Vec<i32>,
        repeat: i32,
    },
}

/// The effect for `stretch` on `vibrator`, and where in the pattern it ends (none: it loops by itself).
pub fn translate(stretch: &HapticStretch, vibrator: &Vibrator) -> (Effect, Option<i32>) {
    let end = Some(stretch.pattern.duration_millis());
    let rendered = render(stretch);
    if rendered.is_silent() {
        return (Effect::Silence, end);
    }
    if rendered.pieces.is_empty() {
        if let Some((effect, until)) = composition(&rendered.taps, vibrator) {
            return (effect, until.map(|t| stretch.from_millis + t).or(end));
        }
    } else if let Some(limits) = &vibrator.envelope
        && !stretch.is_changed
        && !(stretch.is_looping && vibrates_across_its_seam(stretch))
        && let Some(effect) = envelope(&rendered, limits)
    {
        return (effect, end);
    }
    let amplitudes = |r: &Rendered| if vibrator.has_amplitude_control { steps(r) } else { on_off(r) };
    let mut steps = amplitudes(&rendered);
    if stretch.is_looping {
        let mut round = Vec::new();
        if stretch.from_millis > 0 {
            round = amplitudes(&render(&HapticStretch { from_millis: 0, ..stretch.clone() }));
        }
        if steps.len() + round.len() <= MAX_STEPS {
            let repeat = if round.is_empty() { 0 } else { steps.len() as i32 };
            steps.append(&mut round);
            return (waveform(&steps, repeat), None);
        }
    }
    if steps.len() <= MAX_STEPS {
        return (waveform(&steps, -1), end);
    }
    steps.truncate(MAX_STEPS);
    let length: i32 = steps.iter().map(|s| s.0).sum();
    (waveform(&steps, -1), Some(stretch.from_millis + length))
}

fn waveform(steps: &[(i32, i32)], repeat: i32) -> Effect {
    let (timings, amplitudes) = steps.iter().copied().unzip();
    Effect::Waveform { timings, amplitudes, repeat }
}

/// [`switched`] as steps of a waveform, to the pattern's end.
fn on_off(rendered: &Rendered) -> Vec<(i32, i32)> {
    let mut steps = Vec::new();
    let mut at = 0;
    for (on, off) in switched(rendered) {
        let off = off.min(rendered.length);
        if on > at {
            steps.push((on - at, 0));
        }
        if off > on {
            steps.push((off - on, ON));
        }
        at = off;
    }
    if rendered.length > at {
        steps.push((rendered.length - at, 0));
    }
    steps
}

fn vibrates_across_its_seam(stretch: &HapticStretch) -> bool {
    let round = render(&HapticStretch { from_millis: 0, ..stretch.clone() });
    round.pieces.first().is_some_and(|p| p.start == 0) && round.pieces.last().is_some_and(|p| p.end == round.length)
}

/// `taps` as primitives, and where the composition ends if not with them; none: the vibrator hasn't the primitives.
/// A crisp tap (a sharpness of 0.5 or more) is a click, a weak one a tick; a dull one a low tick, a strong one a click
/// with a low tick after it, where there is time for that before the next.
fn composition(taps: &[Tap], vibrator: &Vibrator) -> Option<(Effect, Option<i32>)> {
    use HapticPrimitive::{Click, LowTick, Tick};
    let (click, tick) = (vibrator.duration(Click)?, vibrator.duration(Tick)?);
    let low_tick = vibrator.duration(LowTick);
    let mut played: Vec<Played> = Vec::new();
    let mut free = 0; // (when the last one is over)
    for (i, tap) in taps.iter().enumerate() {
        if played.len() >= MAX_PRIMITIVES {
            return Some((Effect::Composition(played), Some(tap.at)));
        }
        let mut play = |primitive, scale: f32, at: i32, duration: i32| {
            let delay = (at - free).max(0);
            played.push(Played { primitive, scale: scale.min(1.0), delay });
            free += delay + duration;
        };
        let (strong, dull) = (tap.intensity >= 0.5, tap.sharpness < 0.5);
        match low_tick.filter(|_| dull) {
            Some(low) if !strong => play(LowTick, tap.intensity * 2.0, tap.at, low),
            Some(low) => {
                play(Click, tap.intensity, tap.at, click);
                if taps.get(i + 1).is_none_or(|next| next.at >= tap.at + click + low) {
                    play(LowTick, tap.intensity, tap.at, low);
                }
            }
            None if strong => play(Click, tap.intensity, tap.at, click),
            None => play(Tick, tap.intensity * 2.0, tap.at, tick),
        }
    }
    Some((Effect::Composition(played), None))
}

/// The stretch as an envelope's points; none: it doesn't fit `limits`. A vibration rises and falls in the shortest time
/// between two points, a tap is a peak of two of them.
fn envelope(rendered: &Rendered, limits: &Envelope) -> Option<Effect> {
    let edge = limits.min_point_millis;
    let pieces = &rendered.pieces;
    // (when, the intensity, the sharpness)
    let mut points: Vec<(i32, f32, f32)> = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let at = |t: i32| (t, p.intensity_at(t as f32), p.sharpness_at(t as f32));
        let before = i.checked_sub(1).map(|b| &pieces[b]).filter(|b| b.end == p.start);
        let goes_on = pieces.get(i + 1).is_some_and(|n| n.start == p.end);
        if p.end - p.start < edge * (1 + i32::from(before.is_none() && !goes_on)) {
            return None;
        }
        match before {
            Some(b) => {
                points.push((p.start, b.intensity.1, b.sharpness.1));
                if b.intensity.1 != p.intensity.0 || b.sharpness.1 != p.sharpness.0 {
                    points.push(at(p.start + edge));
                }
            }
            None => points.extend([(p.start, 0.0, p.sharpness.0), at(p.start + edge)]),
        }
        if !goes_on {
            points.extend([at(p.end - edge), (p.end, 0.0, p.sharpness.1)]);
        }
    }
    let felt = |t: i32| pieces.iter().find(|p| p.start < t && t < p.end).map_or(0.0, |p| p.intensity_at(t as f32));
    if rendered.taps.windows(2).any(|t| t[1].at - t[0].at < 2 * edge) {
        return None;
    }
    for tap in &rendered.taps {
        let (peak, over) = (tap.at + edge, tap.at + 2 * edge);
        if tap.intensity <= felt(peak) {
            continue;
        }
        points.retain(|p| p.0 < tap.at || p.0 > over);
        points.extend([
            (tap.at, felt(tap.at), tap.sharpness),
            (peak, tap.intensity, tap.sharpness),
            (over, felt(over), tap.sharpness),
        ]);
    }
    points.sort_by_key(|p| p.0);
    points.dedup();
    if points.windows(2).any(|p| p[1].0 - p[0].0 < edge) {
        return None;
    }
    let initial_sharpness = points.first()?.2;
    let mut control: Vec<(f32, f32, i32)> = Vec::new();
    let (mut time, mut intensity, mut sharpness) = (0, 0.0, initial_sharpness);
    for (t, i, s) in points {
        let length = t - time;
        if length == 0 {
            // (an envelope starts at rest)
            continue;
        }
        if length < edge {
            return None;
        }
        // (no longer than the hardware takes from point to point)
        let parts = (length + limits.max_point_millis - 1) / limits.max_point_millis;
        for n in 1..=parts {
            let share = n as f32 / parts as f32;
            let millis = length * n / parts - length * (n - 1) / parts;
            control.push((intensity + (i - intensity) * share, sharpness + (s - sharpness) * share, millis));
        }
        (time, intensity, sharpness) = (t, i, s);
    }
    let fits = control.len() <= limits.max_size as usize && time <= limits.max_millis && intensity == 0.0;
    fits.then_some(Effect::Envelope { initial_sharpness, points: control })
}

/// Android's predefined effect for `effect` (`VibrationEffect.EFFECT_*`), for a vibrator with neither the primitives
/// nor amplitude control; none: it has no like, the pattern's own pulses are played.
pub fn predefined(effect: HapticEffect) -> Option<i32> {
    const CLICK: i32 = 0;
    const DOUBLE_CLICK: i32 = 1;
    const TICK: i32 = 2;
    const HEAVY_CLICK: i32 = 5;
    match effect {
        HapticEffect::ImpactLight | HapticEffect::ImpactSoft | HapticEffect::Selection => Some(TICK),
        HapticEffect::ImpactMedium | HapticEffect::ImpactRigid => Some(CLICK),
        HapticEffect::ImpactHeavy => Some(HEAVY_CLICK),
        HapticEffect::Success | HapticEffect::Warning => Some(DOUBLE_CLICK),
        HapticEffect::Error => None,
    }
}

#[cfg(target_os = "android")]
pub(super) use java::{haptics, load};

#[cfg(target_os = "android")]
mod java {
    use super::{Effect, Vibrator, predefined, translate};
    use crate::android::app::VM;
    use crate::android::jni::{Env, Global, MethodId, Vm, jvalue};
    use crate::android::log_error;
    use kompoz_ui::haptics::{HapticCapabilities, HapticEffect, HapticStretch, PlatformHaptics, PreparedHaptic};
    use std::cell::{OnceCell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;

    /// KompozHaptics's class and its static methods.
    struct Java {
        class: Global,
        vibrator: MethodId,
        composition: MethodId,
        envelope: MethodId,
        waveform: MethodId,
        predefined: MethodId,
        play: MethodId,
        cancel: MethodId,
    }

    kompoz_runtime::tls::thread_local! {
        // (the UI thread's: the library loads and the app plays there)
        static JAVA: OnceCell<Java> = const { OnceCell::new() };
        static HAPTICS: OnceCell<Rc<AndroidHaptics>> = const { OnceCell::new() };
    }

    /// KompozHaptics found (JNI_OnLoad); logged if it isn't there (there are no haptics then).
    pub(in crate::android) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/KompozHaptics")?;
            Some(Java {
                vibrator: env.static_method(&class, c"vibrator", c"()[I")?,
                composition: env.static_method(&class, c"composition", c"([I[F[I)Landroid/os/VibrationEffect;")?,
                envelope: env.static_method(&class, c"envelope", c"(F[F[I)Landroid/os/VibrationEffect;")?,
                waveform: env.static_method(&class, c"waveform", c"([I[II)Landroid/os/VibrationEffect;")?,
                predefined: env.static_method(&class, c"predefined", c"(I)Landroid/os/VibrationEffect;")?,
                play: env.static_method(&class, c"play", c"(Landroid/os/VibrationEffect;)Z")?,
                cancel: env.static_method(&class, c"cancel", c"()V")?,
                class: env.new_global(class.object())?,
            })
        })();
        match found {
            Some(java) => JAVA.with(|j| drop(j.set(java))),
            None => log_error("kompoz: KompozHaptics isn't there: no haptic patterns"),
        }
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        let env = VM.get().and_then(Vm::env)?;
        JAVA.with(|j| f(&env, j.get()?))
    }

    /// The device's haptics (what its vibrator can do is asked once).
    pub(in crate::android) fn haptics() -> Option<Rc<dyn PlatformHaptics>> {
        JAVA.with(|j| j.get().is_some()).then(|| {
            HAPTICS.with(|h| {
                h.get_or_init(|| {
                    let values = with_java(|env, java| {
                        let array = env.call_static_object(java.class.object(), java.vibrator, &[])?;
                        Some(env.ints(array.object()))
                    });
                    let vibrator = Vibrator::decode(&values.unwrap_or_default());
                    Rc::new(AndroidHaptics { vibrator, effects: RefCell::default() })
                })
                .clone() as Rc<dyn PlatformHaptics>
            })
        })
    }

    struct AndroidHaptics {
        vibrator: Vibrator,
        /// The ready-made effects performed so far, at full intensity.
        effects: RefCell<HashMap<HapticEffect, Rc<Option<Global>>>>,
    }

    /// The VibrationEffect (none: there is nothing to feel, or Android refused it, which it logs).
    fn make(effect: &Effect) -> Option<Global> {
        with_java(|env, java| {
            let class = java.class.object();
            let made = match effect {
                Effect::Silence => return None,
                Effect::Composition(played) => {
                    let ids = env.new_ints(&played.iter().map(|p| p.primitive as i32 + 1).collect::<Vec<_>>())?;
                    let scales = env.new_floats(&played.iter().map(|p| p.scale).collect::<Vec<_>>())?;
                    let delays = env.new_ints(&played.iter().map(|p| p.delay).collect::<Vec<_>>())?;
                    let args = [ids.object(), scales.object(), delays.object()].map(jvalue::from);
                    env.call_static_object(class, java.composition, &args)?
                }
                Effect::Envelope { initial_sharpness, points } => {
                    let values = env.new_floats(&points.iter().flat_map(|p| [p.0, p.1]).collect::<Vec<_>>())?;
                    let millis = env.new_ints(&points.iter().map(|p| p.2).collect::<Vec<_>>())?;
                    let args = [
                        jvalue::from(*initial_sharpness),
                        jvalue::from(values.object()),
                        jvalue::from(millis.object()),
                    ];
                    env.call_static_object(class, java.envelope, &args)?
                }
                Effect::Waveform { timings, amplitudes, repeat } => {
                    let (timings, amplitudes) = (env.new_ints(timings)?, env.new_ints(amplitudes)?);
                    let args =
                        [jvalue::from(timings.object()), jvalue::from(amplitudes.object()), jvalue::from(*repeat)];
                    env.call_static_object(class, java.waveform, &args)?
                }
            };
            env.new_global(made.object())
        })
    }

    fn play(effect: &Global) -> bool {
        with_java(|env, java| {
            Some(env.call_static_boolean(java.class.object(), java.play, &[jvalue::from(effect.object())]))
        }) == Some(true)
    }

    fn cancel() {
        with_java(|env, java| env.call_static_void(java.class.object(), java.cancel, &[]).then_some(()));
    }

    impl AndroidHaptics {
        fn effect(&self, effect: HapticEffect, intensity: f32) -> Option<Global> {
            let stretch = HapticStretch::new(effect.pattern(intensity));
            let translated = translate(&stretch, &self.vibrator).0;
            let pulses_only = matches!(translated, Effect::Waveform { .. }) && !self.vibrator.has_amplitude_control;
            match predefined(effect).filter(|_| pulses_only) {
                Some(id) => with_java(|env, java| {
                    let made = env.call_static_object(java.class.object(), java.predefined, &[jvalue::from(id)])?;
                    env.new_global(made.object())
                }),
                None => make(&translated),
            }
        }
    }

    impl PlatformHaptics for AndroidHaptics {
        fn capabilities(&self) -> HapticCapabilities {
            self.vibrator.capabilities()
        }

        fn perform(&self, effect: HapticEffect, intensity: f32) -> bool {
            let made = if intensity == 1.0 {
                let kept = self.effects.borrow().get(&effect).cloned();
                kept.unwrap_or_else(|| {
                    let made = Rc::new(self.effect(effect, 1.0));
                    self.effects.borrow_mut().insert(effect, made.clone());
                    made
                })
            } else {
                Rc::new(self.effect(effect, intensity))
            };
            (*made).as_ref().is_some_and(play)
        }

        fn prepare(&self, stretch: &HapticStretch) -> PreparedHaptic {
            let (effect, until_millis) = translate(stretch, &self.vibrator);
            if effect == Effect::Silence {
                let silence = || {
                    cancel();
                    true
                };
                return PreparedHaptic { play: Box::new(silence), until_millis };
            }
            let made = make(&effect);
            PreparedHaptic { play: Box::new(move || made.as_ref().is_some_and(play)), until_millis }
        }

        fn cancel(&self) {
            cancel();
        }

        fn not_played(&self) {
            if self.vibrator.is_permission_missing {
                log_error("kompoz: no haptics: the app's manifest doesn't declare android.permission.VIBRATE");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::haptics::tests::{curve, hum, stretch, tap};
    use HapticPrimitive::{Click, LowTick, Tick};
    use kompoz_ui::haptics::HapticParameter;

    fn played(primitive: HapticPrimitive, scale: f32, delay: i32) -> Played {
        Played { primitive, scale, delay }
    }
    fn plain() -> Vibrator {
        Vibrator { is_there: true, has_amplitude_control: true, ..Vibrator::default() }
    }
    fn with_primitives() -> Vibrator {
        Vibrator::decode(&[1, 1, 10, -1, -1, -1, -1, -1, 5, 12])
    }
    fn with_envelope() -> Vibrator {
        Vibrator::decode(&[1, 1, 10, -1, -1, -1, -1, -1, 5, 12, 16, 20, 1000, 16000])
    }
    fn steps_of(timings: &[i32], amplitudes: &[i32], repeat: i32) -> Effect {
        Effect::Waveform { timings: timings.to_vec(), amplitudes: amplitudes.to_vec(), repeat }
    }

    #[test]
    fn the_vibrator_is_told() {
        let v = with_envelope();
        assert_eq!(v.primitives, [Some(10), None, None, None, None, None, Some(5), Some(12)]);
        let limits = Envelope { max_size: 16, min_point_millis: 20, max_point_millis: 1000, max_millis: 16000 };
        assert_eq!(v.envelope, Some(limits));
        let c = v.capabilities();
        assert!(c.has_vibrator && c.has_effects && c.has_amplitude_control && c.has_sharpness_control);
        assert_eq!(c.primitives, [Click, Tick, LowTick]);
        assert!(c.supports(Tick) && !c.supports(HapticPrimitive::Thud));
        // (Android 11: no durations)
        let eleven = Vibrator::decode(&[1, 0, 0, -1, -1, 0, 0, 0, 0, -1]);
        assert_eq!((eleven.primitives[0], eleven.primitives[6], eleven.primitives[7]), (Some(12), Some(5), None));
        assert!(eleven.envelope.is_none());
        assert_eq!(Vibrator::decode(&[]), Vibrator::default());
        // (the app's manifest without the permission)
        let none = Vibrator::decode(&[0, 0, -1, -1, -1, -1, -1, -1, -1, -1, 0, 0, 0, 0, 1]).capabilities();
        assert_eq!(none, HapticCapabilities { is_permission_missing: true, ..HapticCapabilities::default() });
    }

    #[test]
    fn taps_are_primitives() {
        let s = stretch(
            &[tap(50, 0.8, 0.7), tap(100, 0.25, 0.9), tap(200, 0.25, 0.1), tap(300, 1.0, 0.1), tap(310, 0.5, 0.5)],
            vec![],
            Some(1000),
        );
        let expected = vec![
            played(Click, 0.8, 50),
            played(Tick, 0.5, 40),
            played(LowTick, 0.5, 95),
            played(Click, 1.0, 88), // (no time for its low tick)
            played(Click, 0.5, 0),
        ];
        assert_eq!(translate(&s, &with_primitives()), (Effect::Composition(expected), Some(1000)));
        // A dull, strong tap alone; a loop of it is played anew each round.
        let mut heavy = stretch(&[tap(0, 1.0, 0.4)], vec![], Some(500));
        let expected = Effect::Composition(vec![played(Click, 1.0, 0), played(LowTick, 1.0, 0)]);
        assert_eq!(translate(&heavy, &with_envelope()), (expected, Some(500)));
        heavy.is_looping = true;
        assert_eq!(translate(&heavy, &with_primitives()).1, Some(500));
        // Without LOW_TICK (Android 11) a dull tap is as a crisp one; without TICK, a waveform.
        let mut v = with_primitives();
        v.primitives[LowTick as usize] = None;
        let soft = stretch(&[tap(0, 0.25, 0.0)], vec![], None);
        assert_eq!(translate(&soft, &v).0, Effect::Composition(vec![played(Tick, 0.5, 0)]));
        v.primitives[Tick as usize] = None;
        assert_eq!(translate(&soft, &v), (steps_of(&[30], &[64], -1), Some(30)));
    }

    #[test]
    fn many_taps_go_on_in_another_composition() {
        let taps: Vec<_> = (0..250).map(|i| tap(i * 40, 1.0, 1.0)).collect();
        let mut s = stretch(&taps, vec![], None);
        let (Effect::Composition(first), Some(8000)) = translate(&s, &with_primitives()) else { panic!() };
        assert_eq!(first.len(), 200);
        s.from_millis = 8000;
        let (Effect::Composition(rest), Some(9990)) = translate(&s, &with_primitives()) else { panic!() };
        assert_eq!((rest.len(), rest[0]), (50, played(Click, 1.0, 0)));
    }

    #[test]
    fn a_vibration_is_an_envelope() {
        // A tap, then a vibration rising as it gets sharper.
        let up = |p| curve(p, 100, &[(0, 0.0), (200, 1.0)]);
        let s = stretch(
            &[tap(0, 1.0, 0.5), hum(100, 200, 1.0, 0.0)],
            vec![up(HapticParameter::Intensity), up(HapticParameter::Sharpness)],
            None,
        );
        let expected = Effect::Envelope {
            initial_sharpness: 0.5,
            points: vec![
                (1.0, 0.5, 20),
                (0.0, 0.5, 20),
                (0.0, 0.0, 60),
                (0.1, 0.1, 20),
                (0.9, 0.9, 160),
                (0.0, 1.0, 20),
            ],
        };
        assert_eq!(translate(&s, &with_envelope()), (expected, Some(300)));
        // A tap over a vibration.
        let s = stretch(&[hum(0, 200, 0.5, 0.25), tap(100, 1.0, 1.0)], vec![], None);
        let expected = Effect::Envelope {
            initial_sharpness: 0.25,
            points: vec![
                (0.5, 0.25, 20),
                (0.5, 1.0, 80),
                (1.0, 1.0, 20),
                (0.5, 1.0, 20),
                (0.5, 0.25, 40),
                (0.0, 0.25, 20),
            ],
        };
        assert_eq!(translate(&s, &with_envelope()).0, expected);
        // No longer from point to point than the hardware takes.
        let s = stretch(&[hum(0, 2040, 1.0, 0.5)], vec![], None);
        let Effect::Envelope { points, .. } = translate(&s, &with_envelope()).0 else { panic!() };
        assert_eq!(points, [(1.0, 0.5, 20), (1.0, 0.5, 1000), (1.0, 0.5, 1000), (0.0, 0.5, 20)]);
    }

    #[test]
    fn what_fits_no_envelope_is_a_waveform() {
        let short = stretch(&[hum(0, 30, 1.0, 0.5)], vec![], None);
        assert_eq!(translate(&short, &with_envelope()), (steps_of(&[30], &[255], -1), Some(30)));
        let many: Vec<_> = (0..10).map(|i| hum(i * 100, 50, 1.0, 0.5)).collect();
        assert!(matches!(translate(&stretch(&many, vec![], None), &with_envelope()).0, Effect::Waveform { .. }));
        let mut s = stretch(&[hum(0, 100, 1.0, 0.5)], vec![], None);
        assert!(matches!(translate(&s, &with_envelope()).0, Effect::Envelope { .. }));
        s.is_changed = true;
        assert_eq!(translate(&s, &with_envelope()).0, steps_of(&[100], &[255], -1));
        // A loop without a rest has no seam; with one, it is an envelope a round.
        (s.is_changed, s.is_looping) = (false, true);
        assert_eq!(translate(&s, &with_envelope()), (steps_of(&[100], &[255], 0), None));
        let mut rests = stretch(&[hum(0, 100, 1.0, 0.5)], vec![], Some(300));
        rests.is_looping = true;
        let (effect, until) = translate(&rests, &with_envelope());
        assert!(matches!(effect, Effect::Envelope { .. }) && until == Some(300));
    }

    #[test]
    fn a_waveform_loops_by_itself() {
        let mut s = stretch(&[hum(0, 100, 0.4, 0.5)], vec![], Some(300));
        s.is_looping = true;
        assert_eq!(translate(&s, &plain()), (steps_of(&[100, 200], &[102, 0], 0), None));
        // From within a round: what is left of it, then whole rounds.
        s.from_millis = 60;
        assert_eq!(translate(&s, &plain()), (steps_of(&[40, 200, 100, 200], &[102, 0, 102, 0], 2), None));
        s.intensity = 0.0;
        assert_eq!(translate(&s, &plain()), (Effect::Silence, Some(300)));
    }

    #[test]
    fn a_long_waveform_goes_on_in_another() {
        let hums: Vec<_> = (0..1500).map(|i| hum(i * 20, 10, 1.0, 0.5)).collect();
        let mut s = stretch(&hums, vec![], None);
        s.is_looping = true; // (too long to loop by itself)
        let (Effect::Waveform { timings, repeat: -1, .. }, Some(20_000)) = translate(&s, &plain()) else { panic!() };
        assert_eq!(timings.len(), 2000);
        s.from_millis = 20_000;
        assert_eq!(translate(&s, &plain()).1, Some(29_990));
    }

    #[test]
    fn without_amplitudes_the_motor_is_switched() {
        let v = Vibrator { is_there: true, ..Vibrator::default() };
        let s = stretch(&[tap(0, 0.5, 0.5), hum(100, 40, 0.5, 0.5)], vec![], Some(200));
        let expected = steps_of(&[10, 90, 10, 10, 10, 70], &[ON, 0, ON, 0, ON, 0], -1);
        assert_eq!(translate(&s, &v), (expected, Some(200)));
        assert_eq!(predefined(HapticEffect::ImpactHeavy), Some(5));
        assert_eq!(predefined(HapticEffect::Error), None);
    }

    #[test]
    fn the_ready_made_effects() {
        let of = |effect: HapticEffect, intensity: f32| {
            let s = HapticStretch::new(effect.pattern(intensity));
            let Effect::Composition(played) = translate(&s, &with_primitives()).0 else { panic!() };
            played
        };
        assert_eq!(of(HapticEffect::ImpactLight, 1.0), [played(Tick, 0.9, 0)]);
        assert_eq!(of(HapticEffect::ImpactMedium, 1.0), [played(Click, 0.7, 0)]);
        assert_eq!(of(HapticEffect::ImpactHeavy, 1.0), [played(Click, 1.0, 0), played(LowTick, 1.0, 0)]);
        assert_eq!(of(HapticEffect::ImpactSoft, 1.0), [played(LowTick, 0.9, 0)]);
        assert_eq!(of(HapticEffect::ImpactRigid, 1.0), [played(Click, 0.9, 0)]);
        assert_eq!(of(HapticEffect::Selection, 1.0), [played(Tick, 0.7, 0)]);
        assert_eq!(of(HapticEffect::Success, 1.0), [played(Click, 0.6, 0), played(Click, 1.0, 120)]);
        assert_eq!(of(HapticEffect::Warning, 1.0), [played(Click, 1.0, 0), played(Click, 0.6, 170)]);
        assert_eq!(of(HapticEffect::Error, 1.0).len(), 5);
        assert_eq!(of(HapticEffect::ImpactHeavy, 0.25), [played(LowTick, 0.5, 0)]);
    }
}
