//! What KompozInputDevices.kt tells of the input devices and the system's gesture thresholds: the most precise pointer
//! there is (a mouse, a touchpad or a
//! stylus is fine, a touchscreen coarse, a D-pad or a game controller blunt), a physical keyboard, a microphone and a
//! camera, how far the screen is (a TV's far, a car's medium) — the host's media info, told again as devices come
//! and go —; and Android's `ViewConfiguration` (touch slop, the long press and double tap timeouts, the fling
//! velocities, the handwriting slop) as the host's. Pure: tested on the host.

use kompoz_graphics::{IntRect, Size};
use kompoz_ui::media_query::{MediaInfo, PointerPrecision, ViewingDistance};
use kompoz_ui::platform::ViewConfiguration;
use kompoz_ui::window_layout::{FoldingFeature, FoldingFeatureState, FoldingFeatureType};
use std::time::Duration;

/// KompozInputDevices' `mediaInfo()` (`[pointer, keyboard, microphone, camera, distance, keyboard and mouse]`: the
/// pointer 0 none, 1 blunt, 2 coarse, 3 fine; the distance 0 near, 1 medium, 2 far; a keyboard and a mouse as
/// Compose's Material counts them, 1) as the host's media info.
pub fn media_info(values: &[i32]) -> MediaInfo {
    let at = |i: usize| values.get(i).copied().unwrap_or(0);
    MediaInfo {
        pointer_precision: match at(0) {
            1 => PointerPrecision::Blunt,
            2 => PointerPrecision::Coarse,
            3 => PointerPrecision::Fine,
            _ => PointerPrecision::None,
        },
        physical_keyboard: at(1) != 0,
        has_microphone: at(2) != 0,
        has_camera: at(3) != 0,
        viewing_distance: match at(4) {
            1 => ViewingDistance::Medium,
            2 => ViewingDistance::Far,
            _ => ViewingDistance::Near,
        },
        keyboard_and_mouse: at(5) != 0,
        ..MediaInfo::default()
    }
}

// The WindowManager extensions' FoldingFeature codes (androidx.window.extensions.layout.FoldingFeature).
const TYPE_FOLD: i32 = 1;
const TYPE_HINGE: i32 = 2;
const STATE_FLAT: i32 = 1;
const STATE_HALF_OPENED: i32 = 2;

/// KompozWindowLayout's window layout (`[window width, window height, then each folding feature's left, top, right,
/// bottom, type, state]`: the WindowManager extensions' features, in the window, px) as the window's folding
/// features, as androidx.window's `ExtensionsWindowLayoutInfoAdapter.translate` makes them: a feature of a type or a
/// state it doesn't know, or of bounds that aren't a fold's across the whole window (none; neither as wide nor as
/// tall as it; the window itself), is left out.
pub fn folding_features(values: &[i32]) -> Vec<FoldingFeature> {
    let [window_width, window_height, features @ ..] = values else { return Vec::new() };
    let valid_bounds = |b: IntRect| {
        let (width, height) = (b.right - b.left, b.bottom - b.top);
        let is_zero = b.left == 0 && b.top == 0 && b.right == 0 && b.bottom == 0;
        !is_zero
            && (width == *window_width || height == *window_height)
            && !(width < *window_width && height < *window_height)
            && !(width == *window_width && height == *window_height)
    };
    features
        .as_chunks::<6>()
        .0
        .iter()
        .filter_map(|&[left, top, right, bottom, r#type, state]| {
            let r#type = match r#type {
                TYPE_FOLD => FoldingFeatureType::Fold,
                TYPE_HINGE => FoldingFeatureType::Hinge,
                _ => return None,
            };
            let state = match state {
                STATE_FLAT => FoldingFeatureState::Flat,
                STATE_HALF_OPENED => FoldingFeatureState::HalfOpened,
                _ => return None,
            };
            let bounds = IntRect::new(left, top, right, bottom);
            if valid_bounds(bounds) { FoldingFeature::new(bounds, r#type, state) } else { None }
        })
        .collect()
}

/// KompozInputDevices' `viewConfiguration()` (`[touchSlop px, longPressTimeout ms, doubleTapTimeout ms,
/// doubleTapMinTime ms, minFlingVelocity px/s, maxFlingVelocity px/s, handwritingSlop px, minimumTouchTarget px]`;
/// what is missing or not positive: the defaults at `density`) as the host's.
pub fn view_configuration(values: &[f32], density: f32) -> ViewConfiguration {
    let base = ViewConfiguration::for_density(kompoz_graphics::Density::new(density.max(0.1), 1.0));
    let at = |i: usize| values.get(i).copied().filter(|v| v.is_finite() && *v > 0.0);
    let millis = |i: usize, d: Duration| at(i).map_or(d, |v| Duration::from_millis(v as u64));
    ViewConfiguration {
        touch_slop: at(0).unwrap_or(base.touch_slop),
        long_press_timeout: millis(1, base.long_press_timeout),
        double_tap_timeout: millis(2, base.double_tap_timeout),
        double_tap_min_time: millis(3, base.double_tap_min_time),
        minimum_fling_velocity: at(4).unwrap_or(base.minimum_fling_velocity),
        maximum_fling_velocity: at(5).unwrap_or(base.maximum_fling_velocity),
        handwriting_slop: at(6).unwrap_or(base.handwriting_slop),
        minimum_touch_target_size: at(7).map_or(base.minimum_touch_target_size, |v| Size::new(v, v)),
        // (the desktop's settings: Android's are Compose's)
        ..base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_media_info() {
        let tv = media_info(&[1, 0, 1, 0, 2]);
        assert_eq!(tv.pointer_precision, PointerPrecision::Blunt);
        assert!(!tv.physical_keyboard && tv.has_microphone && !tv.has_camera);
        assert_eq!(tv.viewing_distance, ViewingDistance::Far);
        let tablet = media_info(&[3, 1, 1, 1, 0, 1]);
        assert_eq!(tablet.pointer_precision, PointerPrecision::Fine);
        assert!(tablet.physical_keyboard && tablet.has_camera && tablet.keyboard_and_mouse && !tv.keyboard_and_mouse);
        assert_eq!(media_info(&[]), MediaInfo::default());
    }

    #[test]
    fn the_window_layout_is_its_folding_features() {
        use kompoz_ui::window_layout::{FoldingFeatureOrientation, resolve_posture};
        // A book-style foldable's 2208 by 1840 window: its fold down the middle, half open (a book); a hinge across.
        let features = folding_features(&[2208, 1840, 1104, 0, 1104, 1840, TYPE_FOLD, STATE_HALF_OPENED]);
        assert_eq!(features.len(), 1);
        assert_eq!(features[0].bounds(), IntRect::new(1104, 0, 1104, 1840));
        assert_eq!(features[0].orientation(), FoldingFeatureOrientation::Vertical);
        assert!(features[0].is_separating());
        assert_eq!(resolve_posture(&features), kompoz_ui::media_query::Posture::Book);
        let hinge = folding_features(&[1800, 2400, 0, 1180, 1800, 1220, TYPE_HINGE, STATE_FLAT]);
        assert_eq!(hinge[0].state(), FoldingFeatureState::Flat);
        assert!(hinge[0].is_separating());
        // Left out: an unknown type or state; bounds not across the whole window, the window itself, none; a fold
        // not from the top or left edge.
        let left_out = folding_features(&[
            2208, 1840, //
            1104, 0, 1104, 1840, 3, STATE_FLAT, //
            1104, 0, 1104, 1840, TYPE_FOLD, 0, //
            1104, 0, 1104, 900, TYPE_FOLD, STATE_FLAT, //
            0, 0, 2208, 1840, TYPE_FOLD, STATE_FLAT, //
            0, 0, 0, 0, TYPE_FOLD, STATE_FLAT, //
            1104, 10, 1104, 1850, TYPE_FOLD, STATE_FLAT,
        ]);
        assert!(left_out.is_empty(), "{left_out:?}");
        assert!(folding_features(&[]).is_empty() && folding_features(&[2208, 1840]).is_empty());
    }

    #[test]
    fn the_systems_thresholds_are_the_hosts() {
        let c = view_configuration(&[22.0, 500.0, 300.0, 40.0, 137.5, 22000.0, 5.5, 132.0], 2.75);
        assert_eq!(c.touch_slop, 22.0);
        assert_eq!(c.long_press_timeout, Duration::from_millis(500));
        assert_eq!(c.double_tap_timeout_millis(), 300);
        assert_eq!(c.double_tap_min_time_millis(), 40);
        assert_eq!((c.minimum_fling_velocity, c.maximum_fling_velocity), (137.5, 22000.0));
        assert_eq!(c.handwriting_slop, 5.5);
        assert_eq!(c.minimum_touch_target_size, Size::new(132.0, 132.0));
        // Nothing told: the defaults at the density.
        let d = view_configuration(&[], 2.0);
        assert_eq!(d.touch_slop, 16.0);
        assert_eq!(d.long_press_timeout_millis(), 400);
        assert_eq!(d.minimum_touch_target_size, Size::new(96.0, 96.0));
    }
}
