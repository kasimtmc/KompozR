//! (stage 20) An undecorated window's own frame as one value (KompozR's own: Compose for Desktop has none): its
//! rounded corners, the shadow around it, the system's backdrop behind it and the band inside its edges that resizes
//! it — what a window of an app's own look (its own title bar, a glass panel) takes together.
//!
//! ```text
//! Window(
//!     onCloseRequest = ::exitApplication,
//!     undecorated = true,
//!     transparent = true,
//!     frameStyle = WindowFrameStyle(cornerRadius = 14.dp, backdrop = WindowBackdrop.Blur),
//! ) { … }
//! ```
//!
//! Each of its parts is also a parameter of `Window` of its own (`cornerRadius`, `shadow`, `backdrop`): a part the
//! frame gives is the frame's, one it leaves out the parameter's. [`WindowFrameStyle::None`], the default, gives none: a
//! window stays as its parameters say.

use super::backdrop::WindowBackdrop;
use kompoz_graphics::{BlendMode, Color, Dp, DpOffset, ShapeShadow};

/// An undecorated transparent window's own frame (KompozR's own; module docs: [`super::frame_style`]): its corners rounded
/// by `corner_radius` (0: the window's `cornerRadius`), `shadow` around it outside its bounds (none: the window's
/// `shadow`), `backdrop` behind it (none: the window's `backdrop`), and, with `resize_band`, KompozR's band inside its
/// edges resizing it while it is `resizable` (without: only the app's own `Modifier.windowResizeHandle`s). One radius
/// shapes all of it — the content's clip, the shadow, the pointer's input, the backdrop's region (and DWM's corners
/// on Windows) —, square while the window is maximized or full screen.
///
/// Kotlin: `WindowFrameStyle`
#[derive(Clone, PartialEq, Debug)]
pub struct WindowFrameStyle {
    pub corner_radius: Dp,
    pub shadow: Option<ShapeShadow>,
    pub backdrop: WindowBackdrop,
    pub resize_band: bool,
}

#[allow(non_upper_case_globals)]
impl WindowFrameStyle {
    /// No frame of its own (the default): the window as its own parameters say.
    pub const None: WindowFrameStyle =
        WindowFrameStyle { corner_radius: Dp(0.0), shadow: None, backdrop: WindowBackdrop::None, resize_band: true };

    /// Whether it gives nothing of its own.
    pub fn is_none(&self) -> bool {
        *self == WindowFrameStyle::None
    }

    /// The shadow a rounded frame has unless told otherwise: soft, 16 dp, a little below the window (4 dp), black
    /// at 30%.
    pub fn default_shadow() -> ShapeShadow {
        ShapeShadow::new(
            Dp(16.0),
            Dp(0.0),
            DpOffset { x: Dp(0.0), y: Dp(4.0) },
            Color::Black,
            None,
            0.3,
            BlendMode::SrcOver,
        )
    }

    /// The window's parts with this frame's over them: its corner radius, its shadow, its backdrop and whether
    /// KompozR's band resizes it — each the frame's where it gives one, else the window's own parameter's.
    pub fn applied_to(
        &self,
        corner_radius: Dp,
        shadow: Option<ShapeShadow>,
        backdrop: WindowBackdrop,
    ) -> (Dp, Option<ShapeShadow>, WindowBackdrop, bool) {
        (
            if self.corner_radius.0 > 0.0 { self.corner_radius } else { corner_radius },
            self.shadow.clone().or(shadow),
            if self.backdrop.is_none() { backdrop } else { self.backdrop },
            self.resize_band,
        )
    }
}

/// An undecorated window's own frame (Kotlin: `WindowFrameStyle(cornerRadius = 12.dp, shadow = WindowFrameStyle.defaultShadow(),
/// backdrop = WindowBackdrop.None, resizeBand = true)`): its corners rounded by `corner_radius`, `shadow` around it
/// (none: no shadow of the frame's), `backdrop` behind it, KompozR's band resizing it with `resize_band`.
#[kompoz_runtime::named(type)]
pub fn WindowFrameStyle(
    #[default(Dp(12.0))] corner_radius: Dp,
    #[default(Some(WindowFrameStyle::default_shadow()))] shadow: Option<ShapeShadow>,
    #[default(WindowBackdrop::None)] backdrop: WindowBackdrop,
    #[default(true)] resize_band: bool,
) -> WindowFrameStyle {
    WindowFrameStyle { corner_radius, shadow, backdrop, resize_band }
}

#[kompoz_runtime::named]
impl WindowFrameStyle {
    /// Its parts changed, each its own unless given (Kotlin's data class `copy`).
    pub fn copy(
        &self,
        #[default(self.corner_radius)] corner_radius: Dp,
        #[default(self.shadow.clone())] shadow: Option<ShapeShadow>,
        #[default(self.backdrop)] backdrop: WindowBackdrop,
        #[default(self.resize_band)] resize_band: bool,
    ) -> WindowFrameStyle {
        WindowFrameStyle { corner_radius, shadow, backdrop, resize_band }
    }
}

impl Default for WindowFrameStyle {
    fn default() -> WindowFrameStyle {
        WindowFrameStyle::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::WindowBackdropMaterial;

    #[test]
    fn a_rounded_frame_is_built_as_kotlin_writes_it() {
        let frame = kompoz_runtime::named_args!(WindowFrameStyle());
        assert_eq!(frame.corner_radius, Dp(12.0));
        assert_eq!(frame.shadow, Some(WindowFrameStyle::default_shadow()));
        assert!(frame.backdrop.is_none() && frame.resize_band);
        let glass = kompoz_runtime::named_args!(WindowFrameStyle(
            corner_radius = Dp(14.0),
            shadow = None,
            backdrop = WindowBackdrop::Blur,
            resize_band = false
        ));
        assert_eq!(
            glass,
            WindowFrameStyle {
                corner_radius: Dp(14.0),
                shadow: None,
                backdrop: WindowBackdrop::Blur,
                resize_band: false
            }
        );
        let mica = kompoz_runtime::named_args!(glass.copy(backdrop = WindowBackdrop::Mica));
        assert_eq!(mica.backdrop.material, Some(WindowBackdropMaterial::Mica));
        assert_eq!(mica.corner_radius, Dp(14.0));
        assert!(WindowFrameStyle::None.is_none() && WindowFrameStyle::default().is_none() && !frame.is_none());
    }

    #[test]
    fn a_frame_s_parts_go_over_the_window_s_own() {
        let own = ShapeShadow::new(Dp(4.0), Dp(0.0), DpOffset::Zero, Color::Black, None, 1.0, BlendMode::SrcOver);
        // No frame: the window's own parameters.
        let none = WindowFrameStyle::None.applied_to(Dp(8.0), Some(own.clone()), WindowBackdrop::Acrylic);
        assert_eq!(none, (Dp(8.0), Some(own.clone()), WindowBackdrop::Acrylic, true));
        // A rounded one: its radius, shadow and backdrop; what it leaves out the window's.
        let frame = kompoz_runtime::named_args!(WindowFrameStyle(corner_radius = Dp(14.0), shadow = None));
        let applied = frame.applied_to(Dp(8.0), Some(own.clone()), WindowBackdrop::Acrylic);
        assert_eq!(applied, (Dp(14.0), Some(own), WindowBackdrop::Acrylic, true));
        let banded = kompoz_runtime::named_args!(frame.copy(backdrop = WindowBackdrop::Blur, resize_band = false));
        assert_eq!(
            banded.applied_to(Dp(0.0), None, WindowBackdrop::None),
            (Dp(14.0), None, WindowBackdrop::Blur, false)
        );
    }
}
