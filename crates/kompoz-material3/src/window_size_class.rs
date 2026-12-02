//! material3-window-size-class 1.6.0-alpha01 (`androidx.compose.material3.windowsizeclass`; nothing but its
//! explicit API changed since 1.3.2): a window's size class — its width's bucket (compact < 600 dp, medium
//! < 840 dp, expanded) and its height's (compact < 480 dp, medium < 900 dp, expanded) — worked out from its size
//! ([`Material3WindowSizeClass::calculate_from_size`]), from an
//! activity's window ([`calculate_window_size_class`], the Android form, which ListDetailNavDisplaySample calls with
//! `LocalActivity.current!!`) or from the composition's window ([`calculate_window_size_class_of_window`], Compose
//! for desktop's `calculateWindowSizeClass()`).
//!
//! The Rust names are prefixed (`Material3WindowSizeClass`, …): androidx.window's window-core has classes of the same
//! names (kompoz-material3-adaptive's `WindowSizeClass`),
//! both in the prelude. A Kotlin file importing `androidx.compose.material3.windowsizeclass.WindowSizeClass` (or its
//! width and height classes) has these by their Kotlin names, as in Kotlin.

use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

use kompoz_graphics::{Dp, DpSize};
use kompoz_lifecycle::ComponentActivity;
use kompoz_runtime::kompozable;
use kompoz_runtime::kt::KtSet;
use kompoz_ui::configuration::LocalConfiguration;
use kompoz_ui::platform::{LocalDensity, LocalWindowInfo};

/// A window's size class (material3's `WindowSizeClass`): its width's and its height's buckets. Equal by both.
///
/// Kotlin: `androidx.compose.material3.windowsizeclass.WindowSizeClass`
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Material3WindowSizeClass {
    width_size_class: Material3WindowWidthSizeClass,
    height_size_class: Material3WindowHeightSizeClass,
}

impl Material3WindowSizeClass {
    /// The width's bucket.
    pub fn width_size_class(&self) -> Material3WindowWidthSizeClass {
        self.width_size_class
    }

    /// The height's bucket.
    pub fn height_size_class(&self) -> Material3WindowHeightSizeClass {
        self.height_size_class
    }

    /// The size class of a window of `size`: of each side, the largest of the supported buckets whose breakpoint it
    /// reaches, else the smallest supported (Compose's `calculateFromSize`). Panics on a negative side or an empty set
    /// (Kotlin's `require`).
    ///
    /// Kotlin: `Material3WindowSizeClass.calculateFromSize(size: DpSize, supportedWidthSizeClasses: Set<Material3WindowWidthSizeClass> = Material3WindowWidthSizeClass.DefaultSizeClasses, supportedHeightSizeClasses: Set<Material3WindowHeightSizeClass> = Material3WindowHeightSizeClass.DefaultSizeClasses)`
    pub fn calculate_from_size(
        size: DpSize,
        supported_width_size_classes: KtSet<Material3WindowWidthSizeClass>,
        supported_height_size_classes: KtSet<Material3WindowHeightSizeClass>,
    ) -> Material3WindowSizeClass {
        Material3WindowSizeClass {
            width_size_class: Material3WindowWidthSizeClass::from_width(size.width, &supported_width_size_classes),
            height_size_class: Material3WindowHeightSizeClass::from_height(size.height, &supported_height_size_classes),
        }
    }

    /// [`calculate_from_size`](Self::calculate_from_size) with the default buckets.
    pub fn of_size(size: DpSize) -> Material3WindowSizeClass {
        Material3WindowSizeClass::calculate_from_size(
            size,
            Material3WindowWidthSizeClass::DefaultSizeClasses(),
            Material3WindowHeightSizeClass::DefaultSizeClasses(),
        )
    }
}

/// Kotlin's `toString`: `WindowSizeClass(WindowWidthSizeClass.Compact, WindowHeightSizeClass.Medium)`.
impl fmt::Display for Material3WindowSizeClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WindowSizeClass({}, {})", self.width_size_class, self.height_size_class)
    }
}

impl fmt::Debug for Material3WindowSizeClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// A window's width bucket (material3's `WindowWidthSizeClass`): Compact (most phones in portrait), Medium (most
/// tablets in portrait, large unfolded inner displays in portrait) from 600 dp, Expanded (most tablets in landscape)
/// from 840 dp.
///
/// Kotlin: `androidx.compose.material3.windowsizeclass.WindowWidthSizeClass`
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Material3WindowWidthSizeClass(i32);

#[allow(non_upper_case_globals, non_snake_case)]
impl Material3WindowWidthSizeClass {
    pub const Compact: Material3WindowWidthSizeClass = Material3WindowWidthSizeClass(0);
    pub const Medium: Material3WindowWidthSizeClass = Material3WindowWidthSizeClass(1);
    pub const Expanded: Material3WindowWidthSizeClass = Material3WindowWidthSizeClass(2);

    /// Compact, Medium and Expanded: what [`Material3WindowSizeClass::calculate_from_size`] picks from by default (it
    /// never grows, so a calculation keeps its result).
    pub fn DefaultSizeClasses() -> KtSet<Material3WindowWidthSizeClass> {
        [
            Material3WindowWidthSizeClass::Compact,
            Material3WindowWidthSizeClass::Medium,
            Material3WindowWidthSizeClass::Expanded,
        ]
        .into_iter()
        .collect()
    }

    /// Every bucket (grown as buckets are defined).
    pub fn AllSizeClasses() -> KtSet<Material3WindowWidthSizeClass> {
        [
            Material3WindowWidthSizeClass::Expanded,
            Material3WindowWidthSizeClass::Medium,
            Material3WindowWidthSizeClass::Compact,
        ]
        .into_iter()
        .collect()
    }

    fn breakpoint(self) -> Dp {
        match self.0 {
            2 => Dp(840.0),
            1 => Dp(600.0),
            _ => Dp(0.0),
        }
    }

    fn from_width(side: Dp, supported: &KtSet<Material3WindowWidthSizeClass>) -> Material3WindowWidthSizeClass {
        assert!(side.0 >= 0.0, "Width must not be negative");
        assert!(supported.size() > 0, "Must support at least one size class");
        let mut smallest = Material3WindowWidthSizeClass::Compact;
        for c in [
            Material3WindowWidthSizeClass::Expanded,
            Material3WindowWidthSizeClass::Medium,
            Material3WindowWidthSizeClass::Compact,
        ] {
            if supported.contains(c) {
                if side.0 >= c.breakpoint().0 {
                    return c;
                }
                smallest = c;
            }
        }
        smallest
    }
}

/// Ordered by their breakpoints (Kotlin's `Comparable`).
impl PartialOrd for Material3WindowWidthSizeClass {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Material3WindowWidthSizeClass {
    fn cmp(&self, other: &Self) -> Ordering {
        self.breakpoint().0.total_cmp(&other.breakpoint().0)
    }
}

/// Kotlin's `toString`: `WindowWidthSizeClass.Compact`.
impl fmt::Display for Material3WindowWidthSizeClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.0 {
            0 => "Compact",
            1 => "Medium",
            2 => "Expanded",
            _ => "",
        };
        write!(f, "WindowWidthSizeClass.{name}")
    }
}

impl fmt::Debug for Material3WindowWidthSizeClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// A window's height bucket (material3's `WindowHeightSizeClass`): Compact (most phones in landscape), Medium (most
/// tablets in landscape, most phones in portrait) from 480 dp, Expanded (most tablets in portrait) from 900 dp. (Its
/// negative height's message says "Width", as Compose's does.)
///
/// Kotlin: `androidx.compose.material3.windowsizeclass.WindowHeightSizeClass`
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Material3WindowHeightSizeClass(i32);

#[allow(non_upper_case_globals, non_snake_case)]
impl Material3WindowHeightSizeClass {
    pub const Compact: Material3WindowHeightSizeClass = Material3WindowHeightSizeClass(0);
    pub const Medium: Material3WindowHeightSizeClass = Material3WindowHeightSizeClass(1);
    pub const Expanded: Material3WindowHeightSizeClass = Material3WindowHeightSizeClass(2);

    /// Compact, Medium and Expanded: what [`Material3WindowSizeClass::calculate_from_size`] picks from by default (it
    /// never grows, so a calculation keeps its result).
    pub fn DefaultSizeClasses() -> KtSet<Material3WindowHeightSizeClass> {
        [
            Material3WindowHeightSizeClass::Compact,
            Material3WindowHeightSizeClass::Medium,
            Material3WindowHeightSizeClass::Expanded,
        ]
        .into_iter()
        .collect()
    }

    /// Every bucket (grown as buckets are defined).
    pub fn AllSizeClasses() -> KtSet<Material3WindowHeightSizeClass> {
        [
            Material3WindowHeightSizeClass::Expanded,
            Material3WindowHeightSizeClass::Medium,
            Material3WindowHeightSizeClass::Compact,
        ]
        .into_iter()
        .collect()
    }

    fn breakpoint(self) -> Dp {
        match self.0 {
            2 => Dp(900.0),
            1 => Dp(480.0),
            _ => Dp(0.0),
        }
    }

    fn from_height(side: Dp, supported: &KtSet<Material3WindowHeightSizeClass>) -> Material3WindowHeightSizeClass {
        assert!(side.0 >= 0.0, "Width must not be negative");
        assert!(supported.size() > 0, "Must support at least one size class");
        let mut smallest = Material3WindowHeightSizeClass::Expanded;
        for c in [
            Material3WindowHeightSizeClass::Expanded,
            Material3WindowHeightSizeClass::Medium,
            Material3WindowHeightSizeClass::Compact,
        ] {
            if supported.contains(c) {
                if side.0 >= c.breakpoint().0 {
                    return c;
                }
                smallest = c;
            }
        }
        smallest
    }
}

/// Ordered by their breakpoints (Kotlin's `Comparable`).
impl PartialOrd for Material3WindowHeightSizeClass {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Material3WindowHeightSizeClass {
    fn cmp(&self, other: &Self) -> Ordering {
        self.breakpoint().0.total_cmp(&other.breakpoint().0)
    }
}

/// Kotlin's `toString`: `WindowHeightSizeClass.Compact`.
impl fmt::Display for Material3WindowHeightSizeClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.0 {
            0 => "Compact",
            1 => "Medium",
            2 => "Expanded",
            _ => "",
        };
        write!(f, "WindowHeightSizeClass.{name}")
    }
}

impl fmt::Debug for Material3WindowHeightSizeClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// The size class of `activity`'s window (material3's Android `calculateWindowSizeClass(activity)`: its window's
/// bounds — androidx.window's `computeCurrentWindowMetrics(activity)` — in dp by [`LocalDensity`]), a new one as the
/// configuration changes (it reads [`LocalConfiguration`] for that, as Compose's does). The host's activity's window
/// is the host's ([`LocalActivity`](kompoz_lifecycle::LocalActivity)); an activity of no window is 0 by 0 dp.
///
/// Kotlin: `calculateWindowSizeClass(activity: Activity): Material3WindowSizeClass`
#[kompozable]
pub fn calculate_window_size_class(activity: Rc<dyn ComponentActivity>) -> Material3WindowSizeClass {
    let _ = LocalConfiguration.current();
    let density = LocalDensity.current();
    let (width, height) = activity.component_activity_impl().window_size();
    let size = DpSize { width: Dp(width as f32 / density.density), height: Dp(height as f32 / density.density) };
    Material3WindowSizeClass::of_size(size)
}

/// The size class of the composition's window (material3's desktop `calculateWindowSizeClass()`: its container's
/// size, [`LocalWindowInfo`], in dp).
///
/// Kotlin: `calculateWindowSizeClass(): Material3WindowSizeClass`
#[kompozable]
pub fn calculate_window_size_class_of_window() -> Material3WindowSizeClass {
    let density = LocalDensity.current();
    let size = LocalWindowInfo.current().container_size();
    let size =
        DpSize { width: Dp(size.width as f32 / density.density), height: Dp(size.height as f32 / density.density) };
    Material3WindowSizeClass::of_size(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(w: f32, h: f32) -> Material3WindowSizeClass {
        Material3WindowSizeClass::of_size(DpSize { width: Dp(w), height: Dp(h) })
    }

    #[test]
    fn sizes_fall_in_their_buckets() {
        let c = class(411.0, 914.0);
        assert_eq!(c.width_size_class(), Material3WindowWidthSizeClass::Compact);
        assert_eq!(c.height_size_class(), Material3WindowHeightSizeClass::Expanded);
        assert_eq!(class(600.0, 479.0).width_size_class(), Material3WindowWidthSizeClass::Medium);
        assert_eq!(class(840.0, 480.0).height_size_class(), Material3WindowHeightSizeClass::Medium);
        assert_eq!(class(840.0, 0.0).width_size_class(), Material3WindowWidthSizeClass::Expanded);
        assert_eq!(c.to_string(), "WindowSizeClass(WindowWidthSizeClass.Compact, WindowHeightSizeClass.Expanded)");
        assert!(Material3WindowWidthSizeClass::Compact < Material3WindowWidthSizeClass::Expanded);
        // (only some supported: the largest reached, else the smallest of them)
        let only: KtSet<_> = [Material3WindowWidthSizeClass::Medium].into_iter().collect();
        let c = Material3WindowSizeClass::calculate_from_size(
            DpSize { width: Dp(100.0), height: Dp(100.0) },
            only,
            Material3WindowHeightSizeClass::AllSizeClasses(),
        );
        assert_eq!(c.width_size_class(), Material3WindowWidthSizeClass::Medium);
    }
}
