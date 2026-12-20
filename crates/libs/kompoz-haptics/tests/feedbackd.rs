//! The haptics engine's Linux backend (feedbackd, through KompozR's own D-Bus client) on a D-Bus of the test's own,
//! where the test plays feedbackd.
//!
//! Without dbus-daemon it is skipped, unless `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_platform_sys::linux::dbus::Value;
    use kompoz_platform_sys::linux::dbus::testing::{TIMEOUT, TestBus};
    use std::sync::mpsc;

    /// feedbackd's part: a pattern's steps and its end asked of it as the app; a bus without it has no haptics.
    pub fn feedbackd_vibrates() {
        use kompoz_haptics::linux::FeedbackdHaptics;
        use kompoz_haptics::{HapticEffect, HapticStretch, PlatformHaptics};
        let Some(bus) = TestBus::start() else { return };
        let mut daemon = bus.connect();
        let haptics = || FeedbackdHaptics::new(Some(bus.address.clone()), "dev.kompozr.test".into());
        assert!(!haptics().capabilities().has_vibrator);
        assert!(!haptics().perform(HapticEffect::Selection, 1.0));
        daemon.request_name("org.sigxcpu.Feedback", 0).unwrap();
        let (heard, hear) = mpsc::channel();
        let side = std::thread::spawn(move || {
            while let Ok(Some(m)) = daemon.read(Some(TIMEOUT), None) {
                match m.member.as_deref() {
                    Some("Introspect") => {
                        let xml = "<node><interface name=\"org.sigxcpu.Feedback.Haptic\"/></node>";
                        daemon.reply(&m, vec![Value::str(xml)]).unwrap();
                    }
                    Some("Vibrate") => {
                        daemon.reply(&m, vec![Value::Boolean(true)]).unwrap();
                        assert_eq!(
                            (m.path.as_deref(), m.signature().as_str()),
                            (Some("/org/sigxcpu/Feedback"), "sa(du)")
                        );
                        let steps = m.arg(1).and_then(Value::items).unwrap().iter().filter_map(Value::fields);
                        let steps: Vec<_> = steps.map(|s| (s[0].as_f64().unwrap(), s[1].as_u32().unwrap())).collect();
                        let last = steps.is_empty();
                        heard.send((m.arg(0).and_then(Value::as_str).unwrap().to_string(), steps)).unwrap();
                        if last {
                            return;
                        }
                    }
                    _ => {}
                }
            }
        });
        let haptics = haptics();
        assert!(haptics.capabilities().has_vibrator && haptics.capabilities().has_amplitude_control);
        let success = haptics.prepare(&HapticStretch::new(HapticEffect::Success.pattern(1.0)));
        assert!((success.play)());
        let app = "dev.kompozr.test".to_string();
        assert_eq!(hear.recv_timeout(TIMEOUT).unwrap(), (app.clone(), vec![(0.6, 18), (0.0, 112), (1.0, 16)]));
        haptics.cancel();
        assert_eq!(hear.recv_timeout(TIMEOUT).unwrap(), (app, vec![]));
        side.join().unwrap();
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    kompoz_platform_sys::linux::dbus::testing::run_tests(&[("feedbackd_vibrates", linux::feedbackd_vibrates)]);
}
