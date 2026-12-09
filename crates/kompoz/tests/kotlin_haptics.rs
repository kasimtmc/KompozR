//! (stage 18 H) The haptics engine in Kotlin's syntax, over a vibrator of the test's: the ready-made effects, patterns
//! and what is wrong with them, a player started, stopped, looping, changed as it plays, gone with its composable and
//! as the app is hidden.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::haptics::{HapticStretch, PlatformHaptics, PreparedHaptic};
use kompoz::ui::platform::PlatformCallbacks;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

kompoz! {
    val heartbeat = HapticPattern(
        listOf(HapticTransient(), HapticTransient(timeMillis = 150, intensity = 0.6f, sharpness = 0.2f)),
        durationMillis = 900,
    )

    val swell = HapticPattern(
        events = listOf(HapticContinuous(durationMillis = 400, intensity = 0.8f)),
        curves = listOf(
            HapticParameterCurve(HapticParameter.Intensity, listOf(HapticCurvePoint(0, 0f), HapticCurvePoint(400, 1f))),
        ),
    )

    data class Sample(val name: String, val pattern: HapticPattern)

    fun sampleText(): String = "${Sample("kabarma", swell)}"

    @Kompozable
    fun Feedback() {
        val haptics = LocalHapticEngine.current
        val can = haptics.capabilities()
        var answer by remember { mutableStateOf("") }
        Column {
            Text("motor: ${can.hasVibrator} güç: ${can.hasAmplitudeControl} tık: ${can.supports(HapticPrimitive.Tick)}")
            Text("yanıt: $answer")
            if (can.isPermissionMissing) Text("izin yok")
            Button(onClick = { answer = "${haptics.perform(HapticEffect.Success)}" }) { Text("Başarı") }
            Button(onClick = { haptics.perform(HapticEffect.ImpactRigid, intensity = 0.5f) }) { Text("Sert") }
            Button(onClick = { haptics.play(swell) }) { Text("Kabarma") }
            Button(onClick = {
                answer = try {
                    HapticPattern(listOf(HapticTransient(intensity = 2f)))
                    "oldu"
                } catch (e: IllegalArgumentException) {
                    e.message ?: ""
                }
            }) { Text("Yanlış") }
        }
    }

    @Kompozable
    fun Heart(shown: Boolean) {
        if (shown) {
            val player = rememberHapticPlayer(heartbeat, isLooping = true)
            Column {
                Text(if (player.isPlaying()) "atıyor" else "duruyor")
                Button(onClick = { if (player.isPlaying()) player.stop() else player.start() }) { Text("Kalp") }
                Button(onClick = { player.intensity = player.intensity / 2 }) { Text("Yarısı") }
                Button(onClick = {
                    player.intensity = 0.25f
                    player.sharpness = 0.2f
                    player.sharpness = 0.5f
                }) { Text("Keskin") }
            }
        }
    }
}

/// A vibrator that writes down what it is asked.
struct FakeVibrator {
    log: Rc<RefCell<Vec<String>>>,
    /// It loops by itself what loops.
    loops: Cell<bool>,
    /// The most milliseconds it plays of a pattern at once.
    most: Cell<i32>,
    /// The app hasn't Android's permission.
    forbidden: Cell<bool>,
}

impl PlatformHaptics for FakeVibrator {
    fn capabilities(&self) -> HapticCapabilities {
        if self.forbidden.get() {
            return HapticCapabilities { is_permission_missing: true, ..HapticCapabilities::default() };
        }
        HapticCapabilities {
            has_vibrator: true,
            has_amplitude_control: true,
            has_sharpness_control: false,
            has_effects: true,
            primitives: vec![HapticPrimitive::Tick],
            is_permission_missing: false,
        }
    }
    fn perform(&self, effect: HapticEffect, intensity: f32) -> bool {
        self.log.borrow_mut().push(format!("{effect:?} {intensity}"));
        true
    }
    fn prepare(&self, s: &HapticStretch) -> PreparedHaptic {
        let name = format!("{} x{} +{}", s.from_millis, s.intensity, s.sharpness);
        self.log.borrow_mut().push(format!("ready {name}"));
        let log = self.log.clone();
        let play = move || {
            log.borrow_mut().push(format!("play {name}"));
            true
        };
        let until = s.pattern.duration_millis().min(s.from_millis.saturating_add(self.most.get()));
        PreparedHaptic { play: Box::new(play), until_millis: (!(self.loops.get() && s.is_looping)).then_some(until) }
    }
    fn cancel(&self) {
        self.log.borrow_mut().push("cancel".into());
    }
    fn not_played(&self) {
        self.log.borrow_mut().push("not played".into());
    }
}

struct Device(Rc<FakeVibrator>);

impl PlatformCallbacks for Device {
    fn haptics(&self) -> Option<Rc<dyn PlatformHaptics>> {
        Some(self.0.clone())
    }
}

impl FakeVibrator {
    fn new() -> Rc<FakeVibrator> {
        Rc::new(FakeVibrator {
            log: Rc::default(),
            loops: Cell::new(false),
            most: Cell::new(i32::MAX),
            forbidden: Cell::new(false),
        })
    }
    fn took(&self) -> Vec<String> {
        self.log.take()
    }
}

/// `content` with the vibrator there from the start, the clock the test's.
fn rule_with(vibrator: &Rc<FakeVibrator>, content: impl Content + 'static) -> KompozTestRule {
    let rule = KompozTestRule::new(content);
    rule.host().set_callbacks(Rc::new(Device(vibrator.clone())));
    rule.wait_for_idle();
    rule.main_clock().set_auto_advance(false);
    rule
}

fn click(rule: &KompozTestRule, text: &str) {
    rule.on_node_with_text(text).perform_click();
    rule.main_clock().advance_time_by_frame();
}

fn effects_and_patterns() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| Feedback()));
    rule.on_node_with_text("motor: false güç: false tık: false").assert_exists();
    rule.on_node_with_text("Başarı").perform_click(); // (a host without a platform: nothing)
    rule.wait_for_idle();
    rule.on_node_with_text("yanıt: false").assert_exists();

    let vibrator = FakeVibrator::new();
    rule.host().set_callbacks(Rc::new(Device(vibrator.clone())));
    rule.host().invalidate();
    for button in ["Başarı", "Sert"] {
        rule.on_node_with_text(button).perform_click();
        rule.wait_for_idle();
    }
    rule.on_node_with_text("yanıt: true").assert_exists();
    assert_eq!(vibrator.took(), ["Success 1", "ImpactRigid 0.5"]);
    rule.main_clock().set_auto_advance(false);
    rule.on_node_with_text("Kabarma").perform_click();
    assert_eq!(vibrator.took(), ["ready 0 x1 +0", "play 0 x1 +0"]);
    // (an effect takes the vibrator from a player)
    rule.on_node_with_text("Başarı").perform_click();
    assert_eq!(vibrator.took(), ["cancel", "Success 1"]);
    rule.main_clock().set_auto_advance(true);
    rule.on_node_with_text("Yanlış").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("yanıt: a haptic event's intensity is 0 to 1, not 2").assert_exists();
}

fn a_player_loops_and_stops() {
    let vibrator = FakeVibrator::new();
    let shown = mutable_state_of(true);
    let s = shown.clone();
    let rule = rule_with(&vibrator, kompozable_lambda!(move || Heart(s.get())));
    vibrator.took();
    click(&rule, "Kalp");
    rule.on_node_with_text("atıyor").assert_exists();
    assert_eq!(vibrator.took().last().unwrap(), "play 0 x1 +0");
    // A round every 900 ms, nothing made anew for it.
    rule.main_clock().advance_time_by(850);
    assert!(vibrator.took().is_empty());
    rule.main_clock().advance_time_by(100);
    assert_eq!(vibrator.took(), ["play 0 x1 +0"]);
    rule.main_clock().advance_time_by(1800);
    assert_eq!(vibrator.took(), ["play 0 x1 +0", "play 0 x1 +0"]);
    click(&rule, "Kalp");
    rule.on_node_with_text("duruyor").assert_exists();
    assert_eq!(vibrator.took(), ["cancel"]);
    rule.main_clock().advance_time_by(2000);
    assert!(vibrator.took().is_empty());

    // Hidden, it stops; gone from the composition too.
    click(&rule, "Kalp");
    rule.host().set_lifecycle_state(LifecycleState::Created);
    assert_eq!(vibrator.took(), ["play 0 x1 +0", "cancel"]);
    rule.host().set_lifecycle_state(LifecycleState::Resumed);
    rule.main_clock().advance_time_by_frame();
    click(&rule, "Kalp");
    shown.set(false);
    rule.main_clock().advance_time_by(100);
    assert_eq!(vibrator.took(), ["play 0 x1 +0", "cancel"]);
}

/// Where in the pattern `played` starts, with its intensity and sharpness.
fn from_of(played: &str) -> (i32, String) {
    let (from, rest) = played.strip_prefix("play ").expect(played).split_once(' ').unwrap();
    (from.parse().unwrap(), rest.to_string())
}

fn a_player_is_changed_as_it_plays() {
    let vibrator = FakeVibrator::new();
    vibrator.loops.set(true);
    let rule = rule_with(&vibrator, kompozable_lambda!(|| Heart(true)));
    click(&rule, "Kalp");
    vibrator.took();
    rule.main_clock().advance_time_by(2000); // (it loops by itself; into the third round)
    assert!(vibrator.took().is_empty());
    click(&rule, "Yarısı");
    let took = vibrator.took();
    assert_eq!(took.len(), 2, "{took:?}");
    let (from, with) = from_of(&took[1]);
    assert!((180..300).contains(&from) && with == "x0.5 +0", "{took:?}");
    rule.main_clock().advance_time_by(100);
    // Three changes at once: the first now, the others in one, 50 ms after it.
    click(&rule, "Keskin");
    rule.main_clock().advance_time_by(200);
    let played: Vec<_> = vibrator.took().iter().filter(|t| t.starts_with("play")).map(|t| from_of(t)).collect();
    let [(first, with), (second, with_all)] = &played[..] else { panic!("{played:?}") };
    assert_eq!((with.as_str(), with_all.as_str()), ("x0.25 +0", "x0.25 +0.5"));
    assert!((first + 50..first + 90).contains(second), "{played:?}");
    click(&rule, "Kalp");
    assert_eq!(vibrator.took(), ["cancel", "ready 0 x0.25 +0.5"]); // (ready for the next start)
}

fn a_pattern_goes_in_parts() {
    let vibrator = FakeVibrator::new();
    vibrator.most.set(150);
    let rule = rule_with(&vibrator, kompozable_lambda!(|| Feedback()));
    rule.on_node_with_text("Kabarma").perform_click();
    rule.main_clock().advance_time_by(600);
    let played: Vec<String> = vibrator.took().into_iter().filter(|t| t.starts_with("play")).collect();
    assert_eq!(played, ["play 0 x1 +0", "play 150 x1 +0", "play 300 x1 +0"]);
}

/// Without the permission the app is told, and the platform hears of each thing that wasn't played (it logs why).
fn without_the_permission() {
    let vibrator = FakeVibrator::new();
    vibrator.forbidden.set(true);
    let shown = mutable_state_of(false);
    let s = shown.clone();
    let rule = rule_with(
        &vibrator,
        kompozable_lambda!(move || if s.get() {
            Feedback()
        }),
    );
    rule.main_clock().set_auto_advance(true);
    shown.set(true);
    rule.wait_for_idle();
    rule.on_node_with_text("izin yok").assert_exists();
    for button in ["Başarı", "Kabarma"] {
        rule.on_node_with_text(button).perform_click();
        rule.wait_for_idle();
    }
    rule.on_node_with_text("yanıt: false").assert_exists();
    assert_eq!(vibrator.took(), ["not played", "not played"]);
}

fn patterns_are_checked() {
    assert_eq!(
        sample_text(),
        "Sample(name=kabarma, pattern=HapticPattern(events=[HapticEvent(timeMillis=0, durationMillis=400, \
         intensity=0.8, sharpness=0.5)], curves=[HapticParameterCurve(parameter=Intensity, \
         points=[HapticCurvePoint(timeMillis=0, value=0.0), HapticCurvePoint(timeMillis=400, value=1.0)], \
         timeMillis=0)], durationMillis=400))"
    );
    let tap = |time_millis: i32| HapticEvent { time_millis, duration_millis: 0, intensity: 1.0, sharpness: 0.5 };
    let curve = |time_millis: i32, points: &[(i32, f32)]| HapticParameterCurve {
        parameter: HapticParameter::Sharpness,
        points: points.iter().map(|&(time_millis, value)| HapticCurvePoint { time_millis, value }).collect(),
        time_millis,
    };
    let wrong = |events: &[HapticEvent], curves: &[HapticParameterCurve], duration: Option<i32>| {
        HapticPattern::checked(events.to_vec(), curves.to_vec(), duration).unwrap_err().to_string()
    };
    let pattern = HapticPattern::checked(vec![tap(200), tap(0)], vec![], None).unwrap();
    assert_eq!((pattern.events()[0], pattern.duration_millis()), (tap(0), 230));
    assert_eq!(wrong(&[], &[], None), "a haptic pattern needs an event");
    assert_eq!(wrong(&[tap(-1)], &[], None), "a haptic event can't start at -1 ms");
    assert_eq!(wrong(&[tap(i32::MAX)], &[], None), "a haptic pattern can't be that long");
    assert_eq!(wrong(&[tap(100)], &[], Some(120)), "a haptic pattern of 120 ms can't hold events of 130 ms");
    let long = HapticEvent { duration_millis: 30_001, ..tap(0) };
    assert_eq!(wrong(&[long], &[], None), "a continuous haptic event lasts 1 to 30000 ms");
    let blunt = HapticEvent { sharpness: f32::NAN, ..tap(0) };
    assert_eq!(wrong(&[blunt], &[], None), "a haptic event's sharpness is 0 to 1, not NaN");
    assert_eq!(wrong(&[tap(0)], &[curve(0, &[])], None), "a haptic curve needs a point");
    assert_eq!(wrong(&[tap(0)], &[curve(-5, &[(0, 0.0)])], None), "a haptic curve can't start before its pattern");
    let back = curve(0, &[(10, 0.0), (5, 0.0)]);
    assert_eq!(wrong(&[tap(0)], &[back], None), "a haptic curve's points come in their times' order");
    assert_eq!(
        wrong(&[tap(0)], &[curve(0, &[(0, -1.5)])], None),
        "a curve of Sharpness has values of -1 to 1, not -1.5"
    );
    let two = [curve(0, &[(0, 0.0), (50, 0.0)]), curve(40, &[(0, 0.0)])];
    assert_eq!(wrong(&[tap(0)], &two, None), "two curves of Sharpness overlap");
}

tests!(
    effects_and_patterns,
    a_player_loops_and_stops,
    a_player_is_changed_as_it_plays,
    a_pattern_goes_in_parts,
    without_the_permission,
    patterns_are_checked
);
