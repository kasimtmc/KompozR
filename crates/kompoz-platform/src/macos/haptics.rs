//! (stage 18 H) Haptics on macOS: a Force Touch trackpad's feedback, AppKit's NSHapticFeedbackManager. It performs one of
//! three patterns of the system's own, while a finger rests on the trackpad and where the user's trackpad settings let
//! it; it plays no pattern of the app's and doesn't tell whether there is such a trackpad.

use crate::haptics::trackpad_feedback;
use kompoz_ui::haptics::{HapticCapabilities, HapticEffect, HapticStretch, PlatformHaptics, PreparedHaptic};
use objc2_app_kit::{
    NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime, NSHapticFeedbackPerformer,
};
use std::rc::Rc;

struct TrackpadHaptics;

kompoz_runtime::tls::thread_local! {
    static HAPTICS: Rc<TrackpadHaptics> = Rc::new(TrackpadHaptics);
}

/// The trackpad's.
pub fn haptics() -> Option<Rc<dyn PlatformHaptics>> {
    Some(HAPTICS.with(Rc::clone))
}

impl PlatformHaptics for TrackpadHaptics {
    fn capabilities(&self) -> HapticCapabilities {
        HapticCapabilities { has_effects: true, ..HapticCapabilities::default() }
    }

    /// (The trackpad's own strength: an intensity isn't followed.)
    fn perform(&self, effect: HapticEffect, _: f32) -> bool {
        NSHapticFeedbackManager::defaultPerformer().performFeedbackPattern_performanceTime(
            NSHapticFeedbackPattern(trackpad_feedback(effect)),
            NSHapticFeedbackPerformanceTime::Now,
        );
        true
    }

    /// (Not asked: there is no vibrator.)
    fn prepare(&self, stretch: &HapticStretch) -> PreparedHaptic {
        PreparedHaptic { play: Box::new(|| false), until_millis: Some(stretch.pattern.duration_millis()) }
    }

    fn cancel(&self) {}
}
