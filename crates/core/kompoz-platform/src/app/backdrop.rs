//! (stage 20) A transparent window's backdrop ([`WindowBackdrop`], KompozR's) as each platform asks its system for it:
//! the region it covers (a rounded rectangle as rectangles, for Wayland's blur regions and KWin's X11 property),
//! KWin's X11 property's words, Windows 11's DWM attributes, macOS's `NSVisualEffectView` material. Worked out here,
//! apart from the platforms' calls, so that each is tested on any host.

use super::Metrics;
use kompoz_graphics::{Dp, IntRect};
use kompoz_ui::window::{WindowBackdrop, WindowBackdropMaterial, WindowPlacement};

/// The corner radius of a backdrop in a window's points (Wayland's logical pixels, X11's pixels, macOS's points;
/// Windows' pixels: its points are its pixels), as the window's `metrics` scale dp: square (0) while the window is
/// maximized or full screen.
pub fn corner_radius_points(backdrop: &WindowBackdrop, metrics: &Metrics, placement: WindowPlacement) -> f32 {
    if placement != WindowPlacement::Floating {
        return 0.0;
    }
    let scale = if metrics.scale > 0.0 { metrics.scale } else { 1.0 };
    (backdrop.corner_radius.0 * scale / metrics.point_to_px.max(1e-3)).max(0.0)
}

/// The region a backdrop covers in a window of `width` by `height` (whole units: a Wayland surface's logical pixels,
/// an X11 window's pixels), its corners rounded by `radius` (at most half the window's shorter side): rectangles from
/// the top down, a row of them at a time — each corner's rows inset where the arc passes through the row's middle,
/// rows inset alike merged into one rectangle (the middle of the window one rectangle). None for an empty window.
pub fn rounded_region(width: i32, height: i32, radius: f32) -> Vec<IntRect> {
    if width <= 0 || height <= 0 {
        return Vec::new();
    }
    let r = radius.max(0.0).min(width as f32 / 2.0).min(height as f32 / 2.0);
    // How far a row is inset at both ends: the arc's x where the row's middle is (none below the corners).
    let inset = |row: i32| -> i32 {
        let from_edge = row.min(height - 1 - row) as f32 + 0.5;
        if from_edge >= r {
            return 0;
        }
        let dy = r - from_edge;
        (r - (r * r - dy * dy).max(0.0).sqrt()).round() as i32
    };
    let mut rects: Vec<IntRect> = Vec::new();
    let mut top = 0;
    while top < height {
        let x = inset(top);
        let mut bottom = top + 1;
        while bottom < height && inset(bottom) == x {
            bottom += 1;
        }
        if width - 2 * x > 0 {
            rects.push(IntRect::new(x, top, width - x, bottom));
        }
        top = bottom;
    }
    rects
}

/// KWin's `_KDE_NET_WM_BLUR_BEHIND_REGION` (X11): each rectangle's x, y, width and height, CARDINALs.
pub fn kde_blur_region_words(rects: &[IntRect]) -> Vec<std::ffi::c_long> {
    rects.iter().flat_map(|r| [r.left, r.top, r.width(), r.height()]).map(|v| v as std::ffi::c_long).collect()
}

/// DWM's system backdrop type for a material (dwmapi.h's `DWM_SYSTEMBACKDROP_TYPE`, Windows 11 22H2): Mica
/// (`DWMSBT_MAINWINDOW`, 2), Acrylic (`DWMSBT_TRANSIENTWINDOW`, 3), Mica Alt (`DWMSBT_TABBEDWINDOW`, 4); none
/// (`DWMSBT_NONE`, 1) for no material.
pub fn dwm_system_backdrop(material: Option<WindowBackdropMaterial>) -> u32 {
    use WindowBackdropMaterial as M;
    match material {
        None => 1,
        Some(
            M::Mica
            | M::Sidebar
            | M::WindowBackground
            | M::ContentBackground
            | M::UnderWindowBackground
            | M::UnderPageBackground,
        ) => 2,
        Some(M::Blur | M::Acrylic | M::Menu | M::Popover | M::HudWindow | M::Sheet | M::ToolTip | M::FullScreenUi) => 3,
        Some(M::MicaAlt | M::Titlebar | M::HeaderView) => 4,
    }
}

/// DWM's corner preference for a backdrop's corner radius (`DWMWA_WINDOW_CORNER_PREFERENCE`: Windows 11 rounds a
/// window's corners by its own radii only): `DWMWCP_DONOTROUND` (1) under 2 dp (and maximized or full screen, where
/// DWM rounds nothing anyway), `DWMWCP_ROUNDSMALL` (3, 4 px at 96 DPI) under 6 dp, else `DWMWCP_ROUND` (2, 8 px).
pub fn dwm_corner_preference(radius: Dp) -> u32 {
    if radius.0 < 2.0 {
        1
    } else if radius.0 < 6.0 {
        3
    } else {
        2
    }
}

/// `NSVisualEffectView.Material`'s raw value for a material (AppKit's `NSVisualEffectMaterial`): the portable ones
/// the nearest of macOS's, macOS's own as they are.
pub fn ns_visual_effect_material(material: WindowBackdropMaterial) -> isize {
    use WindowBackdropMaterial as M;
    match material {
        M::Titlebar => 3,
        M::Menu => 5,
        M::Popover => 6,
        M::Sidebar => 7,
        M::HeaderView => 10,
        M::Sheet => 11,
        M::WindowBackground | M::Mica => 12,
        M::HudWindow | M::Acrylic => 13,
        M::FullScreenUi => 15,
        M::ToolTip => 17,
        M::ContentBackground => 18,
        M::UnderWindowBackground | M::Blur => 21,
        M::UnderPageBackground | M::MicaAlt => 22,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The area a region covers, each pixel once (the rectangles don't overlap: checked by counting).
    fn area(rects: &[IntRect], width: i32, height: i32) -> i32 {
        let mut covered = vec![0u8; (width * height) as usize];
        for r in rects {
            for y in r.top..r.bottom {
                for x in r.left..r.right {
                    covered[(y * width + x) as usize] += 1;
                }
            }
        }
        assert!(covered.iter().all(|&c| c <= 1), "rectangles overlap: {rects:?}");
        covered.iter().map(|&c| c as i32).sum()
    }

    #[test]
    fn a_square_region_is_the_whole_window() {
        assert_eq!(rounded_region(200, 150, 0.0), [IntRect::new(0, 0, 200, 150)]);
        assert!(rounded_region(0, 150, 8.0).is_empty());
        assert!(rounded_region(200, -1, 8.0).is_empty());
    }

    #[test]
    fn rounded_corners_are_stepped_rows_merged_where_alike() {
        let (w, h) = (200, 150);
        let rects = rounded_region(w, h, 12.0);
        // Top down, symmetric: the first row inset most, the middle one rectangle the full width.
        assert!(rects.windows(2).all(|p| p[0].bottom == p[1].top), "{rects:?}");
        assert_eq!(rects.first().unwrap().top, 0);
        assert_eq!(rects.last().unwrap().bottom, h);
        assert!(rects.iter().all(|r| r.left == w - r.right), "{rects:?}");
        // (the arc's last rows inset by less than half a pixel: whole rows from there)
        let middle = rects.iter().find(|r| r.left == 0).expect("the middle");
        assert_eq!((middle.top, middle.bottom), (9, h - 9), "{rects:?}");
        assert_eq!(rects[0], IntRect::new(9, 0, w - 9, 1), "the corner's first row inset by the arc");
        assert_eq!(rects[1].left, 6);
        for (a, b) in rects.iter().zip(rects.iter().rev()) {
            assert_eq!((a.left, a.height()), (b.left, b.height()), "top and bottom mirrored");
        }
        // Few rectangles (rows merged), the area a rounded rectangle's: w·h − (4 − π)·r².
        assert!(rects.len() <= 2 * 12 + 1, "{} rectangles", rects.len());
        let expected = (w * h) as f32 - (4.0 - std::f32::consts::PI) * 144.0;
        let got = area(&rects, w, h) as f32;
        assert!((got - expected).abs() < 40.0, "area {got}, a rounded rectangle's {expected}");
    }

    #[test]
    fn the_radius_is_at_most_half_the_shorter_side() {
        // A pill: rounded across its whole height (a radius of 10), only its middle rows the full width.
        let rects = rounded_region(100, 20, 50.0);
        assert_eq!(rects[0], IntRect::new(7, 0, 93, 1), "{rects:?}");
        let full = rects.iter().find(|r| r.left == 0).expect("its middle");
        assert_eq!((full.top, full.bottom), (7, 13), "{rects:?}");
        assert_eq!(rects.first().unwrap().top, 0);
        assert_eq!(rects.last().unwrap().bottom, 20);
        // A tiny window: nothing inset past its middle.
        let tiny = rounded_region(3, 3, 8.0);
        assert!(tiny.iter().all(|r| r.width() > 0));
        assert_eq!(area(&tiny, 3, 3), area(&rounded_region(3, 3, 1.5), 3, 3));
    }

    #[test]
    fn the_radius_follows_the_scale_and_the_placement() {
        let m = |scale: f32, point_to_px: f32| Metrics { scale, point_to_px, ..Metrics::default() };
        let b = WindowBackdrop { corner_radius: Dp(12.0), ..WindowBackdrop::Blur };
        // X11 (a point a pixel): 12 dp at 1.5 is 18 px; Wayland at a compositor scale of 1.5: 12 logical pixels.
        assert_eq!(corner_radius_points(&b, &m(1.5, 1.0), WindowPlacement::Floating), 18.0);
        assert_eq!(corner_radius_points(&b, &m(1.5, 1.5), WindowPlacement::Floating), 12.0);
        // KOMPOZ_SCALE 2 on a compositor at 1: the content's dp twice the points.
        assert_eq!(corner_radius_points(&b, &m(2.0, 1.0), WindowPlacement::Floating), 24.0);
        assert_eq!(corner_radius_points(&b, &m(1.5, 1.0), WindowPlacement::Maximized), 0.0);
        assert_eq!(corner_radius_points(&b, &m(1.5, 1.0), WindowPlacement::Fullscreen), 0.0);
    }

    #[test]
    fn kwin_s_x11_property_is_each_rectangle_s_x_y_width_height() {
        let words = kde_blur_region_words(&[IntRect::new(2, 0, 98, 1), IntRect::new(0, 1, 100, 50)]);
        assert_eq!(words, [2, 0, 96, 1, 0, 1, 100, 49]);
        assert!(kde_blur_region_words(&[]).is_empty());
    }

    #[test]
    fn windows_backdrops_and_corners() {
        use WindowBackdropMaterial as M;
        assert_eq!(dwm_system_backdrop(None), 1);
        assert_eq!(dwm_system_backdrop(Some(M::Mica)), 2);
        assert_eq!(dwm_system_backdrop(Some(M::Blur)), 3);
        assert_eq!(dwm_system_backdrop(Some(M::Acrylic)), 3);
        assert_eq!(dwm_system_backdrop(Some(M::MicaAlt)), 4);
        assert_eq!(dwm_system_backdrop(Some(M::Sidebar)), 2);
        assert_eq!(dwm_system_backdrop(Some(M::Titlebar)), 4);
        assert_eq!(dwm_system_backdrop(Some(M::Popover)), 3);
        assert_eq!(dwm_corner_preference(Dp(0.0)), 1);
        assert_eq!(dwm_corner_preference(Dp(4.0)), 3);
        assert_eq!(dwm_corner_preference(Dp(12.0)), 2);
    }

    #[test]
    fn macos_materials() {
        use WindowBackdropMaterial as M;
        assert_eq!(ns_visual_effect_material(M::Blur), 21);
        assert_eq!(ns_visual_effect_material(M::Acrylic), 13);
        assert_eq!(ns_visual_effect_material(M::Mica), 12);
        assert_eq!(ns_visual_effect_material(M::MicaAlt), 22);
        assert_eq!(ns_visual_effect_material(M::Sidebar), 7);
        assert_eq!(ns_visual_effect_material(M::FullScreenUi), 15);
    }
}
