//! (stage 18 H) What the platforms share of the haptics (kompoz-ui's `haptics`): a stretch of a pattern with its curves
//! worked in ([`render`]: vibrations in straight pieces, taps), as steps of an amplitude ([`steps`]) and as a motor
//! only switched on and off ([`switched`]); macOS's feedback for an effect. Plain Rust, tested on every host; each
//! platform's own form is its module's.

use kompoz_ui::haptics::{HapticEffect, HapticParameter, HapticStretch};

/// The longest step of an amplitude that changes, in milliseconds.
const STEP_MILLIS: i32 = 20;
/// The time a switched motor's share of is spent on, in milliseconds.
const CYCLE_MILLIS: i32 = 20;
/// The shortest pulse, and the least rest before the next tap, in milliseconds.
const PULSE_MILLIS: i32 = 5;
const REST_MILLIS: i32 = 10;

/// A part of a vibration, from `start` to `end` (milliseconds from the stretch's start): its intensity and sharpness
/// go straight from the first value to the second.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Piece {
    pub start: i32,
    pub end: i32,
    pub intensity: (f32, f32),
    pub sharpness: (f32, f32),
}

impl Piece {
    fn share(&self, at: f32) -> f32 {
        (at - self.start as f32) / (self.end - self.start) as f32
    }
    pub fn intensity_at(&self, at: f32) -> f32 {
        self.intensity.0 + (self.intensity.1 - self.intensity.0) * self.share(at)
    }
    pub fn sharpness_at(&self, at: f32) -> f32 {
        self.sharpness.0 + (self.sharpness.1 - self.sharpness.0) * self.share(at)
    }
    fn is_steady(&self) -> bool {
        self.intensity.0 == self.intensity.1 && self.sharpness.0 == self.sharpness.1
    }
}

/// A tap, `at` milliseconds from the stretch's start.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tap {
    pub at: i32,
    pub intensity: f32,
    pub sharpness: f32,
}

impl Tap {
    /// How long a pulse stands for it: a dull tap 30 ms, a crisp one 10.
    pub fn pulse_millis(&self) -> i32 {
        (30.0 - 20.0 * self.sharpness).round() as i32
    }
}

/// A stretch of a pattern, its curves worked in.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Rendered {
    /// In their order, apart from each other.
    pub pieces: Vec<Piece>,
    /// In their order, one at a time.
    pub taps: Vec<Tap>,
    /// Until the pattern's end.
    pub length: i32,
}

impl Rendered {
    pub fn is_silent(&self) -> bool {
        self.pieces.is_empty() && self.taps.is_empty()
    }
}

/// A parameter's points over the pattern, each with its curve's number.
struct Line {
    points: Vec<(i64, f32, usize)>,
    otherwise: f32,
}

impl Line {
    fn new(stretch: &HapticStretch, parameter: HapticParameter) -> Line {
        let curves = stretch.pattern.curves().into_iter().enumerate().filter(|(_, c)| c.parameter == parameter);
        let points = curves
            .flat_map(|(n, c)| {
                let start = c.time_millis as i64;
                c.points.into_iter().map(move |p| (start + p.time_millis as i64, p.value, n))
            })
            .collect();
        Line { points, otherwise: if parameter == HapticParameter::Intensity { 1.0 } else { 0.0 } }
    }

    /// The value at `t`: at a jump the one after it, or (`before`) the one it comes from.
    fn at(&self, t: i64, before: bool) -> f32 {
        let next = self.points.partition_point(|p| if before { p.0 < t } else { p.0 <= t });
        let Some(&(t0, v0, curve)) = next.checked_sub(1).and_then(|i| self.points.get(i)) else {
            return self.otherwise;
        };
        match self.points.get(next) {
            Some(&(t1, v1, c)) if c == curve => v0 + (v1 - v0) * ((t - t0) as f32 / (t1 - t0) as f32),
            _ => v0,
        }
    }
}

/// `stretch`'s pattern from where it starts, the curves and the player's own intensity and sharpness worked in. Of
/// events at one time the strongest is left.
pub fn render(stretch: &HapticStretch) -> Rendered {
    let from = stretch.from_millis as i64;
    let duration = stretch.pattern.duration_millis() as i64;
    let events = stretch.pattern.events();
    let (strength, sharpening) =
        (Line::new(stretch, HapticParameter::Intensity), Line::new(stretch, HapticParameter::Sharpness));
    let intensity = |of: f32, t: i64, before: bool| of * strength.at(t, before) * stretch.intensity;
    let sharpness = |of: f32, t: i64, before: bool| (of + sharpening.at(t, before) + stretch.sharpness).clamp(0.0, 1.0);

    let mut taps: Vec<Tap> = Vec::new();
    for e in events.iter().filter(|e| e.is_transient() && e.time_millis as i64 >= from) {
        let t = e.time_millis as i64;
        let tap = Tap {
            at: (t - from) as i32,
            intensity: intensity(e.intensity, t, false),
            sharpness: sharpness(e.sharpness, t, false),
        };
        match taps.last_mut() {
            _ if tap.intensity <= 0.0 => {}
            Some(last) if last.at == tap.at => {
                if tap.intensity > last.intensity {
                    *last = tap;
                }
            }
            _ => taps.push(tap),
        }
    }

    let lasting: Vec<_> = events.iter().filter(|e| !e.is_transient()).collect();
    let ends = lasting.iter().flat_map(|e| [e.time_millis as i64, e.time_millis as i64 + e.duration_millis as i64]);
    let turns = strength.points.iter().chain(&sharpening.points).map(|p| p.0);
    let mut times: Vec<i64> = ends.chain(turns).chain([from]).filter(|t| (from..=duration).contains(t)).collect();
    times.sort_unstable();
    times.dedup();
    let mut pieces: Vec<Piece> = Vec::new();
    for w in times.windows(2) {
        let (a, b) = (w[0], w[1]);
        // (a curve multiplies them all: the strongest is so from `a` to `b`)
        let felt = lasting
            .iter()
            .filter(|e| e.time_millis as i64 <= a && e.time_millis as i64 + e.duration_millis as i64 >= b)
            .max_by(|x, y| x.intensity.total_cmp(&y.intensity));
        let Some(e) = felt else { continue };
        let piece = Piece {
            start: (a - from) as i32,
            end: (b - from) as i32,
            intensity: (intensity(e.intensity, a, false), intensity(e.intensity, b, true)),
            sharpness: (sharpness(e.sharpness, a, false), sharpness(e.sharpness, b, true)),
        };
        if piece.intensity.0 <= 0.0 && piece.intensity.1 <= 0.0 {
            continue;
        }
        match pieces.last_mut() {
            Some(last)
                if last.end == piece.start
                    && last.is_steady()
                    && piece.is_steady()
                    && last.intensity == piece.intensity
                    && last.sharpness == piece.sharpness =>
            {
                last.end = piece.end;
            }
            _ => pieces.push(piece),
        }
    }
    Rendered { pieces, taps, length: (duration - from).max(0) as i32 }
}

/// Each tap's pulse (its start, its end), ended early for the next one to be felt apart; `length` tells its length.
fn pulses(taps: &[Tap], length: impl Fn(&Tap) -> i32) -> Vec<(i32, i32)> {
    let pulse = |(i, tap): (usize, &Tap)| {
        let room = taps.get(i + 1).map_or(i32::MAX, |next| next.at - tap.at - REST_MILLIS);
        (tap.at, tap.at + length(tap).min(room).max(PULSE_MILLIS))
    };
    taps.iter().enumerate().map(pulse).collect()
}

/// The stretch as steps of an amplitude (how long in milliseconds, 0 to 255) to the pattern's end: a tap a pulse, a
/// changing intensity a step every [`STEP_MILLIS`]. (A vibration's sharpness isn't in it.)
pub fn steps(rendered: &Rendered) -> Vec<(i32, i32)> {
    let level = |intensity: f32| if intensity <= 0.0 { 0 } else { ((intensity * 255.0).round() as i32).clamp(1, 255) };
    // (from, to, how strong)
    let mut spans: Vec<(i32, i32, i32)> = Vec::new();
    for p in &rendered.pieces {
        let length = p.end - p.start;
        let parts = if p.intensity.0 == p.intensity.1 { 1 } else { (length + STEP_MILLIS - 1) / STEP_MILLIS };
        let edge = |n: i32| p.start + (length as i64 * n as i64 / parts as i64) as i32;
        for n in 0..parts {
            let (a, b) = (edge(n), edge(n + 1));
            spans.push((a, b, level(p.intensity_at((a + b) as f32 / 2.0))));
        }
    }
    let pulses = pulses(&rendered.taps, Tap::pulse_millis);
    let mut edges = vec![0, rendered.length];
    edges.extend(spans.iter().flat_map(|s| [s.0, s.1]));
    edges.extend(pulses.iter().flat_map(|p| [p.0, p.1]));
    edges.sort_unstable();
    edges.dedup();
    let (mut span, mut pulse) = (0, 0);
    let mut steps: Vec<(i32, i32)> = Vec::new();
    for e in edges.windows(2).take_while(|e| e[0] < rendered.length) {
        let (a, b) = (e[0], e[1].min(rendered.length));
        while spans.get(span).is_some_and(|s| s.1 <= a) {
            span += 1;
        }
        while pulses.get(pulse).is_some_and(|p| p.1 <= a) {
            pulse += 1;
        }
        let hum = spans.get(span).filter(|s| s.0 <= a).map_or(0, |s| s.2);
        let tap = pulses.get(pulse).filter(|p| p.0 <= a).map_or(0, |_| level(rendered.taps[pulse].intensity));
        let felt = hum.max(tap);
        match steps.last_mut() {
            Some(last) if last.1 == felt => last.0 += b - a,
            _ => steps.push((b - a, felt)),
        }
    }
    steps
}

/// The stretch for a motor that is only on or off: when it goes on and off (milliseconds from the stretch's start, in
/// order, apart). An intensity is the share of each [`CYCLE_MILLIS`] it is on, a tap's the share of its pulse.
pub fn switched(rendered: &Rendered) -> Vec<(i32, i32)> {
    let length = |tap: &Tap| (tap.pulse_millis() as f32 * tap.intensity).round() as i32;
    let mut on = pulses(&rendered.taps, length);
    for p in &rendered.pieces {
        let mut at = p.start;
        while at < p.end {
            let end = (at + CYCLE_MILLIS).min(p.end);
            let share = p.intensity_at((at + end) as f32 / 2.0);
            let lit = ((end - at) as f32 * share).round() as i32;
            if lit > 0 {
                on.push((at, at + lit));
            }
            at = end;
        }
    }
    on.sort_unstable();
    let mut joined: Vec<(i32, i32)> = Vec::new();
    for (a, b) in on {
        match joined.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => joined.push((a, b)),
        }
    }
    joined
}

/// macOS's NSHapticFeedbackPattern for an effect: 0 generic, 1 alignment (the lightest), 2 a level change.
pub fn trackpad_feedback(effect: HapticEffect) -> isize {
    match effect {
        HapticEffect::Selection | HapticEffect::ImpactLight | HapticEffect::ImpactSoft => 1,
        HapticEffect::ImpactMedium | HapticEffect::ImpactHeavy | HapticEffect::ImpactRigid => 2,
        HapticEffect::Success | HapticEffect::Warning | HapticEffect::Error => 0,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kompoz_ui::haptics::{HapticCurvePoint, HapticEvent, HapticParameterCurve, HapticPattern};

    pub(crate) fn tap(time_millis: i32, intensity: f32, sharpness: f32) -> HapticEvent {
        HapticEvent { time_millis, duration_millis: 0, intensity, sharpness }
    }
    pub(crate) fn hum(time_millis: i32, duration_millis: i32, intensity: f32, sharpness: f32) -> HapticEvent {
        HapticEvent { time_millis, duration_millis, intensity, sharpness }
    }
    pub(crate) fn curve(parameter: HapticParameter, time_millis: i32, points: &[(i32, f32)]) -> HapticParameterCurve {
        let points = points.iter().map(|&(time_millis, value)| HapticCurvePoint { time_millis, value }).collect();
        HapticParameterCurve { parameter, points, time_millis }
    }
    pub(crate) fn stretch(
        events: &[HapticEvent],
        curves: Vec<HapticParameterCurve>,
        duration: Option<i32>,
    ) -> HapticStretch {
        HapticStretch::new(HapticPattern::checked(events.to_vec(), curves, duration).unwrap())
    }
    fn piece(start: i32, end: i32, intensity: (f32, f32), sharpness: (f32, f32)) -> Piece {
        Piece { start, end, intensity, sharpness }
    }

    #[test]
    fn curves_are_worked_in() {
        let s = stretch(
            &[hum(0, 400, 0.8, 0.5), tap(100, 1.0, 0.5), tap(350, 1.0, 0.5)],
            vec![
                curve(HapticParameter::Intensity, 100, &[(0, 0.0), (200, 1.0), (200, 0.5)]),
                curve(HapticParameter::Sharpness, 0, &[(300, 0.25)]),
            ],
            None,
        );
        let r = render(&s);
        assert_eq!(
            r.pieces,
            [
                piece(0, 100, (0.8, 0.8), (0.5, 0.5)), // (1 before the curve)
                piece(100, 300, (0.0, 0.8), (0.5, 0.5)),
                piece(300, 400, (0.4, 0.4), (0.75, 0.75)), // (the jump; the last value kept)
            ]
        );
        assert_eq!(r.taps, [Tap { at: 350, intensity: 0.5, sharpness: 0.75 }]); // (the first one's intensity is 0)
        assert_eq!(r.length, 400);
    }

    #[test]
    fn a_stretch_starts_anywhere() {
        let mut s = stretch(&[hum(0, 100, 1.0, 0.0), tap(20, 1.0, 1.0), tap(60, 1.0, 1.0)], vec![], Some(200));
        (s.from_millis, s.intensity, s.sharpness) = (50, 0.5, -0.25);
        let r = render(&s);
        assert_eq!(r.pieces, [piece(0, 50, (0.5, 0.5), (0.0, 0.0))]);
        assert_eq!(r.taps, [Tap { at: 10, intensity: 0.5, sharpness: 0.75 }]);
        assert_eq!(r.length, 150);
        s.intensity = 0.0;
        assert!(render(&s).is_silent());
    }

    #[test]
    fn the_strongest_is_felt() {
        let s =
            stretch(&[hum(0, 100, 0.4, 0.0), hum(50, 100, 0.6, 1.0), tap(0, 0.5, 0.5), tap(0, 0.7, 0.1)], vec![], None);
        let r = render(&s);
        assert_eq!(r.pieces, [piece(0, 50, (0.4, 0.4), (0.0, 0.0)), piece(50, 150, (0.6, 0.6), (1.0, 1.0))]);
        assert_eq!(r.taps, [Tap { at: 0, intensity: 0.7, sharpness: 0.1 }]);
    }

    #[test]
    fn steps_of_an_amplitude() {
        // A dull tap, a crisp one over a vibration, silence to the end.
        let s = stretch(&[tap(0, 1.0, 0.0), hum(100, 100, 0.4, 0.5), tap(150, 1.0, 1.0)], vec![], Some(250));
        assert_eq!(steps(&render(&s)), [(30, 255), (70, 0), (50, 102), (10, 255), (40, 102), (50, 0)]);
        // A ramp, 20 ms a step.
        let up = vec![curve(HapticParameter::Intensity, 0, &[(0, 0.0), (60, 1.0)])];
        assert_eq!(steps(&render(&stretch(&[hum(0, 60, 1.0, 0.5)], up, None))), [(20, 43), (20, 128), (20, 213)]);
        // Two taps close to each other: the first ends early.
        let close = stretch(&[tap(0, 1.0, 0.0), tap(25, 1.0, 0.0)], vec![], None);
        assert_eq!(steps(&render(&close)), [(15, 255), (10, 0), (30, 255)]);
    }

    #[test]
    fn a_motor_switched() {
        let s = stretch(&[tap(0, 0.5, 0.5), hum(100, 50, 0.5, 0.5), hum(150, 40, 1.0, 0.5)], vec![], None);
        assert_eq!(switched(&render(&s)), [(0, 10), (100, 110), (120, 130), (140, 145), (150, 190)]);
        // (a faint tap is still a pulse)
        assert_eq!(switched(&render(&stretch(&[tap(10, 0.1, 1.0)], vec![], None))), [(10, 15)]);
    }

    #[test]
    fn the_trackpads_feedback() {
        assert_eq!(trackpad_feedback(HapticEffect::Selection), 1);
        assert_eq!(trackpad_feedback(HapticEffect::ImpactHeavy), 2);
        assert_eq!(trackpad_feedback(HapticEffect::Error), 0);
    }
}
