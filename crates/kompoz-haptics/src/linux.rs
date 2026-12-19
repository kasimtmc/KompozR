//! (stage 18 H) Haptics on Linux: feedbackd's, the phones' feedback daemon (Phosh, Plasma Mobile), over the session bus.
//! Its `org.sigxcpu.Feedback.Haptic` interface (`Vibrate(app id, a(du))`) plays steps of a strength (0 to 1) and a time
//! in milliseconds, within the user's feedback settings. Where no such service is on the bus (a desktop), there are no
//! haptics.

use crate::shared::{render, steps};
use crate::{HapticCapabilities, HapticEffect, HapticStretch, PlatformHaptics, PreparedHaptic};
use kompoz_platform_sys::linux::dbus::{Connection, Message, Type, Value, session_bus_address};
use std::cell::OnceCell;
use std::rc::Rc;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

const FEEDBACKD: &str = "org.sigxcpu.Feedback";
const PATH: &str = "/org/sigxcpu/Feedback";
const HAPTIC: &str = "org.sigxcpu.Feedback.Haptic";
/// How long the daemon may take to say what it has (asked once, as the haptics are first used; a bus without it
/// answers at once), and to take a vibration (on a thread of its own).
const TIMEOUT: Duration = Duration::from_secs(1);
/// The most steps of one call.
const MAX_STEPS: usize = 200;

/// A strength, and how many milliseconds of it.
type Steps = Vec<(f64, u32)>;

/// `stretch` as feedbackd takes it (empty: nothing to feel), and where in the pattern it ends.
pub fn vibration(stretch: &HapticStretch) -> (Steps, i32) {
    let mut all = steps(&render(stretch));
    let mut until = stretch.pattern.duration_millis();
    if all.len() > MAX_STEPS {
        all.truncate(MAX_STEPS);
        until = stretch.from_millis + all.iter().map(|s| s.0).sum::<i32>();
    }
    while all.last().is_some_and(|s| s.1 == 0) {
        all.pop();
    }
    (all.into_iter().map(|(millis, level)| (level as f64 / 255.0, millis as u32)).collect(), until)
}

/// feedbackd's haptics.
pub struct FeedbackdHaptics {
    /// To the thread that asks the daemon; none: it has no haptics.
    vibrate: Option<Sender<Steps>>,
}

kompoz_runtime::tls::thread_local! {
    static HAPTICS: OnceCell<Rc<FeedbackdHaptics>> = const { OnceCell::new() };
}

/// The session's.
pub fn haptics() -> Option<Rc<dyn PlatformHaptics>> {
    let make = || Rc::new(FeedbackdHaptics::new(session_bus_address(), kompoz_platform_sys::system::app_id()));
    Some(HAPTICS.with(|h| h.get_or_init(make).clone()))
}

impl FeedbackdHaptics {
    /// Those of the bus at `address`, asked as `app_id`.
    pub fn new(address: Option<String>, app_id: String) -> FeedbackdHaptics {
        let start = || {
            let mut bus = Connection::open(&address?).ok()?;
            let introspect =
                Message::method_call(Some(FEEDBACKD), PATH, Some("org.freedesktop.DBus.Introspectable"), "Introspect");
            let reply = bus.call(introspect, TIMEOUT).ok()?;
            let there = reply.arg(0).and_then(Value::as_str).is_some_and(|xml| xml.contains(HAPTIC));
            if !there {
                return None;
            }
            let (send, receive) = channel::<Steps>();
            let run = move || {
                while let Ok(mut steps) = receive.recv() {
                    // (what came after it replaces it)
                    while let Ok(later) = receive.try_recv() {
                        steps = later;
                    }
                    let pair = Type::Struct(vec![Type::Double, Type::Uint32]);
                    let steps =
                        steps.into_iter().map(|(s, ms)| Value::Struct(vec![Value::Double(s), Value::Uint32(ms)]));
                    let call = Message::method_call(Some(FEEDBACKD), PATH, Some(HAPTIC), "Vibrate")
                        .with_body(vec![Value::str(&app_id), Value::array(pair, steps.collect())]);
                    if let Err(e) = bus.call(call, TIMEOUT) {
                        kompoz_platform_sys::system::log(&format!("kompoz: feedbackd: {e}"));
                    }
                }
            };
            std::thread::Builder::new().name("kompoz-haptics".into()).spawn(run).ok()?;
            Some(send)
        };
        FeedbackdHaptics { vibrate: start() }
    }
}

fn send(to: &Option<Sender<Steps>>, steps: &Steps) -> bool {
    to.as_ref().is_some_and(|s| s.send(steps.clone()).is_ok())
}

impl PlatformHaptics for FeedbackdHaptics {
    fn capabilities(&self) -> HapticCapabilities {
        let there = self.vibrate.is_some();
        HapticCapabilities {
            has_vibrator: there,
            has_amplitude_control: there,
            has_effects: there,
            ..HapticCapabilities::default()
        }
    }

    fn perform(&self, effect: HapticEffect, intensity: f32) -> bool {
        let stretch = HapticStretch::new(effect.pattern(intensity));
        send(&self.vibrate, &vibration(&stretch).0)
    }

    fn prepare(&self, stretch: &HapticStretch) -> PreparedHaptic {
        let (steps, until) = vibration(stretch);
        let to = self.vibrate.clone();
        PreparedHaptic { play: Box::new(move || send(&to, &steps)), until_millis: Some(until) }
    }

    /// An empty vibration in place of the one that plays.
    fn cancel(&self) {
        send(&self.vibrate, &Vec::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::tests::{hum, stretch, tap};

    #[test]
    fn a_pattern_is_steps_of_a_strength() {
        let s = stretch(&[tap(0, 1.0, 0.5), hum(100, 50, 0.2, 0.5)], vec![], Some(500));
        assert_eq!(vibration(&s), (vec![(1.0, 20), (0.0, 80), (0.2, 50)], 500));
        let many: Vec<_> = (0..150).map(|i| hum(i * 20, 10, 1.0, 0.5)).collect();
        let (first, until) = vibration(&stretch(&many, vec![], None));
        assert_eq!((first.len(), until), (199, 2000));
    }
}
