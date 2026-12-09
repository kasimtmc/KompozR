use kompoz::prelude::*;

// Two taps, the second weaker and duller, every 0.9 seconds.
fn heartbeat() -> HapticPattern {
    let first = HapticEvent { time_millis: 0, duration_millis: 0, intensity: 1.0, sharpness: 0.5 };
    let second = HapticEvent { time_millis: 150, intensity: 0.6, sharpness: 0.2, ..first };
    HapticPattern::checked(vec![first, second], vec![], Some(900)).expect("a pattern")
}

// A heart that is felt while it beats, as strongly as the slider says; saving is a ready-made effect.
#[kompozable]
pub fn Heart() {
    let haptics = LocalHapticEngine.current();
    let beat = remember_haptic_player(remember(heartbeat), is_looping = true);
    let strength = remember(|| mutable_state_of(1.0f32));
    Column(
        content = || {
            Button(
                on_click = || {
                    if beat.is_playing() {
                        beat.stop();
                    } else {
                        beat.start();
                    }
                },
                content = || Text(if beat.is_playing() { "Stop" } else { "Beat" }),
            );
            Slider(
                value = strength.get(),
                on_value_change = |value: f32| {
                    strength.set(value);
                    beat.set_intensity(value);
                },
            );
            Button(
                on_click = || {
                    haptics.perform(HapticEffect::Success);
                },
                content = || Text("Save"),
            );
            if !haptics.capabilities().has_vibrator {
                Text("No vibrator here");
            }
        },
    );
}
