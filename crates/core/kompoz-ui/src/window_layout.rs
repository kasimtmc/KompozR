//! A foldable's folds and hinges across the window, as androidx.window's layout package has them
//! (`FoldingFeature`, its hardware implementation `HardwareFoldingFeature`): what Compose's adaptive layouts read
//! through `WindowInfoTracker.windowLayoutInfo` (`collectFoldingFeaturesAsState`, the window's `Posture`) and Compose's
//! media scope its posture from ([`resolve_posture`]). The platform tells them ([`UiMediaScope::folding_features`],
//! set by the host's [`set_folding_features`](crate::host::KompozHost::set_folding_features)): Android from its
//! WindowManager extensions; the desktops and the web have none.
//!
//! [`UiMediaScope::folding_features`]: crate::media_query::UiMediaScope::folding_features

use crate::media_query::Posture;
use kompoz_graphics::IntRect;
use std::fmt;

/// Whether a fold is flat or half open (androidx.window's `FoldingFeature.State`).
///
/// Kotlin: `FoldingFeature.State`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FoldingFeatureState {
    /// Fully open: the screen presented to the user is flat (`FLAT`).
    Flat,
    /// Partly open, between flat and closed (`HALF_OPENED`): a laptop's or a book's posture.
    HalfOpened,
}

/// Which way a fold runs (androidx.window's `FoldingFeature.Orientation`): along the window's height (vertical: it
/// parts left from right) or across it.
///
/// Kotlin: `FoldingFeature.Orientation`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FoldingFeatureOrientation {
    Vertical,
    Horizontal,
}

/// Whether a fold hides part of the screen (androidx.window's `FoldingFeature.OcclusionType`): none (a fold of a
/// continuous screen) or fully (a hinge between two screens).
///
/// Kotlin: `FoldingFeature.OcclusionType`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FoldingFeatureOcclusionType {
    None,
    Full,
}

/// What a folding feature is (androidx.window's internal `HardwareFoldingFeature.Type`): a fold of a flexible
/// screen or a hinge between two.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FoldingFeatureType {
    Fold,
    Hinge,
}

/// A fold or a hinge across the window (androidx.window's `FoldingFeature`, as its `HardwareFoldingFeature`
/// implements it): its bounds in the window (px; a fold of no width or no height), whether it is flat or half open,
/// and what follows from them — which way it runs, whether it hides part of the screen, whether it parts the window
/// in two. Equal by its bounds, type and state.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FoldingFeature {
    bounds: IntRect,
    r#type: FoldingFeatureType,
    state: FoldingFeatureState,
}

impl FoldingFeature {
    /// A feature of these bounds (in the window, px), type and state; none where androidx.window's
    /// `validateFeatureBounds` refuses them: no size at all, or not starting at the window's top or left edge.
    pub fn new(bounds: IntRect, r#type: FoldingFeatureType, state: FoldingFeatureState) -> Option<FoldingFeature> {
        let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        if (width == 0 && height == 0) || (bounds.left != 0 && bounds.top != 0) {
            return None;
        }
        Some(FoldingFeature { bounds, r#type, state })
    }

    /// Its bounds in the window, px (androidx.window's `bounds`).
    pub fn bounds(&self) -> IntRect {
        self.bounds
    }

    /// Whether it is flat or half open.
    pub fn state(&self) -> FoldingFeatureState {
        self.state
    }

    /// Whether it parts the window in two (androidx.window's `isSeparating`): a hinge always, a fold while half open.
    pub fn is_separating(&self) -> bool {
        match self.r#type {
            FoldingFeatureType::Hinge => true,
            FoldingFeatureType::Fold => self.state == FoldingFeatureState::HalfOpened,
        }
    }

    /// Whether it hides part of the screen (androidx.window's `occlusionType`): fully where it has a width and a
    /// height.
    pub fn occlusion_type(&self) -> FoldingFeatureOcclusionType {
        let (width, height) = (self.bounds.right - self.bounds.left, self.bounds.bottom - self.bounds.top);
        if width == 0 || height == 0 { FoldingFeatureOcclusionType::None } else { FoldingFeatureOcclusionType::Full }
    }

    /// Which way it runs (androidx.window's `orientation`): across the window where it is wider than tall.
    pub fn orientation(&self) -> FoldingFeatureOrientation {
        let (width, height) = (self.bounds.right - self.bounds.left, self.bounds.bottom - self.bounds.top);
        if width > height { FoldingFeatureOrientation::Horizontal } else { FoldingFeatureOrientation::Vertical }
    }
}

/// androidx.window's `toString`: `HardwareFoldingFeature { Bounds { [0,1200,1800,1200] }, type=FOLD, state=FLAT }`.
impl fmt::Debug for FoldingFeature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = self.bounds;
        let r#type = match self.r#type {
            FoldingFeatureType::Fold => "FOLD",
            FoldingFeatureType::Hinge => "HINGE",
        };
        let state = match self.state {
            FoldingFeatureState::Flat => "FLAT",
            FoldingFeatureState::HalfOpened => "HALF_OPENED",
        };
        write!(
            f,
            "HardwareFoldingFeature {{ Bounds {{ [{},{},{},{}] }}, type={type}, state={state} }}",
            b.left, b.top, b.right, b.bottom
        )
    }
}

/// The window's posture from its folds (Compose's media scope's private `resolvePosture`): the first half-open fold
/// makes it tabletop where it runs across the window, a book where it runs down it; flat without one.
pub fn resolve_posture(features: &[FoldingFeature]) -> Posture {
    match features.iter().find(|f| f.state == FoldingFeatureState::HalfOpened) {
        None => Posture::Flat,
        Some(fold) if fold.orientation() == FoldingFeatureOrientation::Horizontal => Posture::Tabletop,
        Some(_) => Posture::Book,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fold_is_told_by_its_bounds_and_state() {
        // A book-style foldable's fold down the middle of a 2208 by 1840 window, flat.
        let fold =
            FoldingFeature::new(IntRect::new(1104, 0, 1104, 1840), FoldingFeatureType::Fold, FoldingFeatureState::Flat)
                .unwrap();
        assert_eq!(fold.orientation(), FoldingFeatureOrientation::Vertical);
        assert_eq!(fold.occlusion_type(), FoldingFeatureOcclusionType::None);
        assert!(!fold.is_separating());
        assert_eq!(
            format!("{fold:?}"),
            "HardwareFoldingFeature { Bounds { [1104,0,1104,1840] }, type=FOLD, state=FLAT }"
        );
        // Half open, it parts the window; a hinge always does, and hides what it covers.
        let half = FoldingFeature::new(fold.bounds(), FoldingFeatureType::Fold, FoldingFeatureState::HalfOpened);
        assert!(half.unwrap().is_separating());
        let hinge =
            FoldingFeature::new(IntRect::new(0, 900, 1800, 940), FoldingFeatureType::Hinge, FoldingFeatureState::Flat)
                .unwrap();
        assert!(hinge.is_separating());
        assert_eq!(hinge.occlusion_type(), FoldingFeatureOcclusionType::Full);
        assert_eq!(hinge.orientation(), FoldingFeatureOrientation::Horizontal);
        // androidx.window's validateFeatureBounds: no size, or not from the top or left edge.
        let flat = FoldingFeatureState::Flat;
        assert!(FoldingFeature::new(IntRect::new(0, 0, 0, 0), FoldingFeatureType::Fold, flat).is_none());
        assert!(FoldingFeature::new(IntRect::new(10, 10, 10, 900), FoldingFeatureType::Fold, flat).is_none());
    }

    #[test]
    fn the_posture_is_the_first_half_open_folds() {
        let at = |bounds: IntRect, state| FoldingFeature::new(bounds, FoldingFeatureType::Fold, state).unwrap();
        let across = IntRect::new(0, 1200, 1800, 1200);
        let down = IntRect::new(1104, 0, 1104, 1840);
        assert_eq!(resolve_posture(&[]), Posture::Flat);
        assert_eq!(resolve_posture(&[at(across, FoldingFeatureState::Flat)]), Posture::Flat);
        assert_eq!(resolve_posture(&[at(across, FoldingFeatureState::HalfOpened)]), Posture::Tabletop);
        assert_eq!(resolve_posture(&[at(down, FoldingFeatureState::HalfOpened)]), Posture::Book);
        assert_eq!(
            resolve_posture(&[at(across, FoldingFeatureState::Flat), at(down, FoldingFeatureState::HalfOpened)]),
            Posture::Book
        );
    }
}
