//! (stage 20) A transparent window's backdrop ([`WindowBackdrop`](kompoz_ui::window::WindowBackdrop), KompozR's) as
//! each platform asks its system for it: KWin's X11 property's words, Windows 11's DWM attributes, macOS's
//! `NSVisualEffectView` material. (The region it covers is the window's shape: [`kompoz_ui::window::WindowShape`],
//! its corners the window's own radius.) Worked out here, apart from the platforms' calls, so that each is tested on
//! any host.

use kompoz_graphics::{Dp, IntRect};
use kompoz_ui::window::WindowBackdropMaterial;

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

/// DWM's corner preference for an undecorated window's corner radius (`Window(cornerRadius)`;
/// `DWMWA_WINDOW_CORNER_PREFERENCE`: Windows 11 rounds a window's corners by its own radii only): `DWMWCP_DONOTROUND` (1) under 2 dp (and maximized or full screen, where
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
