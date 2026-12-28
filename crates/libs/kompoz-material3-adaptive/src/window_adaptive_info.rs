//! The window's adaptive info, as Compose's adaptive WindowAdaptiveInfo.kt (material3-adaptive 1.4.0-alpha03, Compose
//! for desktop's actual with its Android posture: a foldable's folds) and its internal WindowSizeClassHelper.kt: the window's size class
//! and posture ([`current_window_adaptive_info_v2`], the deprecated [`current_window_adaptive_info`],
//! [`WindowAdaptiveInfo`]) and its size (the deprecated [`current_window_size`], [`current_window_dp_size`]).

// (the deprecated functions' own composable wrappers call them)
#![allow(deprecated)]

use crate::posture::{HingeInfo, Posture};
use crate::window_core::WindowSizeClass;
use kompoz_graphics::{Dp, DpSize, IntSize, Rect, Size};
use kompoz_runtime::kt::KtToString;
use kompoz_runtime::{State, derived_state_of, kompozable, remember_keyed};
use kompoz_ui::media_query::LocalUiMediaScope;
use kompoz_ui::platform::{LocalDensity, LocalWindowInfo};
use kompoz_ui::window_layout::{
    FoldingFeature, FoldingFeatureOcclusionType, FoldingFeatureOrientation, FoldingFeatureState,
};
use std::fmt;

/// What a layout adapts to (Compose's `WindowAdaptiveInfo`): the window's size class and its posture. Equal by
/// both.
// (WP8 navsuite: KotlinProperties — Kotlin reads `info.windowSizeClass`, `with(info) { windowPosture }`)
#[derive(Clone, PartialEq, Debug, kompoz_runtime::KotlinProperties)]
pub struct WindowAdaptiveInfo {
    pub window_size_class: WindowSizeClass,
    pub window_posture: Posture,
}

/// Kotlin: `WindowAdaptiveInfo(windowSizeClass: WindowSizeClass, windowPosture: Posture)`
pub fn WindowAdaptiveInfo(window_size_class: WindowSizeClass, window_posture: Posture) -> WindowAdaptiveInfo {
    WindowAdaptiveInfo { window_size_class, window_posture }
}

/// Kotlin's `toString`: `WindowAdaptiveInfo(windowSizeClass=…, windowPosture=…)`.
impl fmt::Display for WindowAdaptiveInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "WindowAdaptiveInfo(windowSizeClass={}, windowPosture={})",
            self.window_size_class, self.window_posture
        )
    }
}

impl KtToString for WindowAdaptiveInfo {
    fn kt_write(&self, out: &mut String) {
        out.push_str(&self.to_string());
    }
}

/// The current window's adaptive info with the Large (1200 dp) and Extra Large (1600 dp) width classes (Compose's
/// `currentWindowAdaptiveInfoV2`, the one to use since 1.4: [`current_window_adaptive_info`] with
/// `support_large_and_x_large_width`).
///
/// Kotlin: `currentWindowAdaptiveInfoV2(): WindowAdaptiveInfo`
#[kompozable]
pub fn current_window_adaptive_info_v2() -> WindowAdaptiveInfo {
    current_window_adaptive_info(support_large_and_x_large_width = true)
}

/// The current window's adaptive info (Compose's `currentWindowAdaptiveInfo`, deprecated since 1.4 for
/// [`current_window_adaptive_info_v2`]): its size class from the window's size in dp — with the Large (1200 dp) and
/// Extra Large (1600 dp) width classes only when `support_large_and_x_large_width` — and its posture (on the desktop
/// the default one, as Compose for desktop's: postures and hinges are Android's).
///
/// Kotlin: `currentWindowAdaptiveInfo(supportLargeAndXLargeWidth: Boolean = false): WindowAdaptiveInfo`
#[deprecated(note = "Please use V2 version of this function to support L and XL width size classes.")]
#[kompozable]
pub fn current_window_adaptive_info(#[default(false)] support_large_and_x_large_width: bool) -> WindowAdaptiveInfo {
    // (1.4 reads LocalWindowInfo here itself, no longer through the deprecated currentWindowDpSize)
    let window_size = container_dp_size();
    WindowAdaptiveInfo {
        window_size_class: if support_large_and_x_large_width {
            compute_from_dp_size_v2(window_size)
        } else {
            compute_from_dp_size(window_size, DP_WIDTH_SIZE_CLASSES_DEFAULT, DP_HEIGHT_SIZE_CLASSES_DEFAULT)
        },
        window_posture: calculate_posture(),
    }
}

/// The current window's size in dp (Compose's `currentWindowDpSize`, deprecated since 1.4: "Going to be removed in
/// the next version. Prefer LocalWindowInfo instead").
#[deprecated(note = "Going to be removed in the next version. Prefer LocalWindowInfo instead")]
#[kompozable]
pub fn current_window_dp_size() -> DpSize {
    container_dp_size()
}

/// The current window's size in pixels (Compose's `currentWindowSize`, deprecated since 1.4: "Prefer LocalWindowInfo
/// instead"): `LocalWindowInfo`'s container size.
#[deprecated(note = "Prefer LocalWindowInfo instead")]
#[kompozable]
pub fn current_window_size() -> IntSize {
    LocalWindowInfo.current().container_size()
}

/// `LocalWindowInfo.current.containerDpSize`: KompozR's WindowInfo keeps the container's size in px only, so it is
/// worked out here by the composition's density (what Compose's platforms set `containerDpSize` to).
#[kompozable]
fn container_dp_size() -> DpSize {
    let density = LocalDensity.current();
    let size = LocalWindowInfo.current().container_size();
    density.size_to_dp(Size::new(size.width as f32, size.height as f32))
}

/// The window's posture (Compose's internal `expect fun calculatePosture`, its Android actual): from the window's
/// folding features as the platform tells them (a foldable's Android); without any — every other device, the
/// desktops, the web — the default posture, as Compose for desktop's actual.
#[kompozable]
fn calculate_posture() -> Posture {
    calculate_posture_of(&collect_folding_features_as_state().value())
}

/// The window's folds and hinges as a state (Compose's Android `collectFoldingFeaturesAsState`: androidx.window's
/// `WindowInfoTracker.windowLayoutInfo`'s folding features): the platform's, as the media scope keeps them, the
/// reader told as they change; none where there are none.
///
/// Kotlin: `collectFoldingFeaturesAsState(): State<List<FoldingFeature>>`
#[kompozable]
pub fn collect_folding_features_as_state() -> State<Vec<FoldingFeature>> {
    let media = LocalUiMediaScope.current();
    let key = media.clone();
    remember_keyed(key, move || State::from(derived_state_of(move || media.folding_features().to_vec())))
}

/// A posture from folding features (Compose's internal `calculatePosture(foldingFeatures)`): tabletop with a fold
/// across the window half open, and each one as a hinge of its bounds — flat, vertical, separating, occluding as
/// it is.
pub(crate) fn calculate_posture_of(folding_features: &[FoldingFeature]) -> Posture {
    let mut is_table_top = false;
    let mut hinge_list = Vec::new();
    for it in folding_features {
        if it.orientation() == FoldingFeatureOrientation::Horizontal && it.state() == FoldingFeatureState::HalfOpened {
            is_table_top = true;
        }
        let b = it.bounds();
        hinge_list.push(HingeInfo {
            bounds: Rect::new(b.left as f32, b.top as f32, b.right as f32, b.bottom as f32),
            is_flat: it.state() == FoldingFeatureState::Flat,
            is_vertical: it.orientation() == FoldingFeatureOrientation::Vertical,
            is_separating: it.is_separating(),
            is_occluding: it.occlusion_type() == FoldingFeatureOcclusionType::Full,
        });
    }
    Posture { is_tabletop: is_table_top, hinge_list }
}

// ---- WindowSizeClassHelper.kt (internal) ----

/// The lower bounds of the width size classes (Compose's private `DpWidthSizeClasses`): compact 0, medium 600,
/// expanded 840, large 1200, extra large 1600 dp.
mod dp_width_size_classes {
    use super::Dp;
    use crate::window_core::WindowSizeClass;
    pub const Compact: Dp = Dp(0.0);
    pub const Medium: Dp = Dp(WindowSizeClass::WIDTH_DP_MEDIUM_LOWER_BOUND as f32);
    pub const Expanded: Dp = Dp(WindowSizeClass::WIDTH_DP_EXPANDED_LOWER_BOUND as f32);
    pub const Large: Dp = Dp(WindowSizeClass::WIDTH_DP_LARGE_LOWER_BOUND as f32);
    pub const ExtraLarge: Dp = Dp(WindowSizeClass::WIDTH_DP_EXTRA_LARGE_LOWER_BOUND as f32);
}

/// The lower bounds of the height size classes (Compose's private `DpHeightSizeClasses`): compact 0, medium 480,
/// expanded 900 dp.
mod dp_height_size_classes {
    use super::Dp;
    use crate::window_core::WindowSizeClass;
    pub const Compact: Dp = Dp(0.0);
    pub const Medium: Dp = Dp(WindowSizeClass::HEIGHT_DP_MEDIUM_LOWER_BOUND as f32);
    pub const Expanded: Dp = Dp(WindowSizeClass::HEIGHT_DP_EXPANDED_LOWER_BOUND as f32);
}

/// `DpWidthSizeClasses.Default`: compact, medium, expanded (the classes before 1.2.0's large ones).
const DP_WIDTH_SIZE_CLASSES_DEFAULT: &[Dp] =
    &[dp_width_size_classes::Compact, dp_width_size_classes::Medium, dp_width_size_classes::Expanded];
/// `DpWidthSizeClasses.DefaultV2`: the default ones and large, extra large.
const DP_WIDTH_SIZE_CLASSES_DEFAULT_V2: &[Dp] = &[
    dp_width_size_classes::Compact,
    dp_width_size_classes::Medium,
    dp_width_size_classes::Expanded,
    dp_width_size_classes::Large,
    dp_width_size_classes::ExtraLarge,
];
/// `DpHeightSizeClasses.Default`.
const DP_HEIGHT_SIZE_CLASSES_DEFAULT: &[Dp] =
    &[dp_height_size_classes::Compact, dp_height_size_classes::Medium, dp_height_size_classes::Expanded];

/// The window size class of a size: each bound the largest supported one the size reaches (Compose's internal
/// `WindowSizeClass.Companion.computeFromDpSize`).
fn compute_from_dp_size(window_size: DpSize, supported_width: &[Dp], supported_height: &[Dp]) -> WindowSizeClass {
    let max_of = |classes: &[Dp], size: Dp| {
        classes
            .iter()
            .filter(|c| size >= **c)
            .map(|c| c.0)
            .reduce(f32::max)
            .expect("Collection contains no element matching the predicate.")
    };
    WindowSizeClass::of_float(max_of(supported_width, window_size.width), max_of(supported_height, window_size.height))
}

/// The same with the large widths (Compose's internal `computeFromDpSizeV2`).
fn compute_from_dp_size_v2(window_size: DpSize) -> WindowSizeClass {
    compute_from_dp_size(window_size, DP_WIDTH_SIZE_CLASSES_DEFAULT_V2, DP_HEIGHT_SIZE_CLASSES_DEFAULT)
}
