//! A window's own frame, a KompozR library (stage 20; KompozR's own: Compose for Desktop has none, Jewel's
//! `DecoratedWindow` is the nearest): what a window draws where the desktop asks apps to draw their own frames —
//! `Window(ownFrame = true)` on the Yurt desktop (kompoz-ui's `own_frame`: `XDG_CURRENT_DESKTOP` naming `Yurt`, or
//! `KOMPOZ_OWN_FRAME=1`). [`WindowTitleBar`] is its title bar: KompozR's above the content, or placed by the content
//! itself (in its theme, its own items in the bar); [`WindowTitleBarDefaults`] its shade over the glass and the
//! window's edge, which this library draws too.
//!
//! The umbrella `kompoz` links it (feature `window-frame`); an app on the crates writes
//! `kompoz_platform::link_libraries!(kompoz_window_frame)`. Its installer gives the core its drawing as the platform
//! starts ([`install`]: kompoz-ui's `set_own_frame_drawing`); without the library a window asking for its own frame
//! keeps the frame its other parameters say, and an app carries nothing of it.

#![allow(non_upper_case_globals, non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_foundation::window::{AreaActions, draggable_area_gestures};
use kompoz_graphics::material_color::palettes::{DynamicTonalPalette, palette_tone};
use kompoz_graphics::{
    BlendMode, Color, ColorFilter, Dp, ImageVector, Offset, PathFillType, RoundedCornerShape, SolidColor, StrokeCap,
    StrokeJoin, VectorPath, add_path_nodes, lerp_color,
};
use kompoz_runtime::{DisposableEffect, SideEffect, key, kompozable, on_dispose, remember};
use kompoz_ui::layout::LayoutCoordinates;
use kompoz_ui::platform::{LocalDynamicTonalPalette, LocalPlatform, LocalWindowInfo, is_system_in_dark_theme};
use kompoz_ui::semantics::Role;
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::window::{
    LocalWindowFrame, OWN_TITLE_BAR_HEIGHT, OwnFrameDrawing, WindowAction, WindowButton, WindowFrameInfo,
    set_own_frame_drawing,
};
use kompoz_ui::{Alignment, Modifier};
use std::cell::RefCell;
use std::rc::Rc;

/// The library's names an app takes with `kompoz::prelude::*`.
pub mod prelude {
    pub use crate::{WindowTitleBar, WindowTitleBarDefaults};
}

/// The library's drawing given to the core: KompozR's bar above the content, the window's edge (its installer's, as
/// the platform starts; a test's of its own core). Once is enough; again changes nothing.
pub fn install() {
    set_own_frame_drawing(OwnFrameDrawing { title_bar: own_window_title_bar, edge: own_frame_edge });
}

fn start(_: &kompoz_platform_sys::library::Start) {
    install();
}

kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-window-frame").on_start(start));

/// The window's edge on its framed content: a hairline (the glass's edge) in a light tint of its title bar's content
/// color (the content's bar's, else the app's theme's, else the system theme's), following its corners; none while
/// no bar is shown (no frame of its own, full screen) or maximized.
fn own_frame_edge(modifier: Modifier, corner_radius: Dp) -> Modifier {
    let frame = LocalWindowFrame.current();
    if !frame.is_title_bar_shown() || frame.is_maximized() {
        return modifier;
    }
    let bar = frame.title_bar_content_color();
    let content = window_title_bar_content_color(
        if bar.is_specified() { bar } else { frame.theme_content_color() },
        is_system_in_dark_theme(),
        LocalDynamicTonalPalette.current().as_ref(),
        true,
    );
    modifier.border_with(Dp::Hairline, WindowTitleBarDefaults::edge_color(content), RoundedCornerShape(corner_radius))
}

/// The bar's buttons' size (width, height).
pub const WINDOW_TITLE_BAR_BUTTON: (Dp, Dp) = (Dp(36.0), Dp(28.0));
const BUTTON_GAP: Dp = Dp(4.0);
const END_PADDING: Dp = Dp(6.0);
const GLYPH_SIZE: Dp = Dp(10.0);
/// A soft red: Close's overlay as the pointer is over it.
const CLOSE_RED: Color = Color::from_argb(0xFFE5484D);

/// The defaults of a window's own title bar ([`WindowTitleBar`], KompozR's own): its height, the faint shade it lays
/// over the window's glass and the hairline along the window's edge, each from the bar's content color (the app's
/// theme: a light content color is a dark theme's).
///
/// Kotlin: `WindowTitleBarDefaults`
pub struct WindowTitleBarDefaults;

impl WindowTitleBarDefaults {
    /// How tall the bar is (40 dp).
    pub const Height: Dp = OWN_TITLE_BAR_HEIGHT;
    /// The bar's shade over the glass in a light theme: black at 4%, seen only as one looks closely.
    pub const LightTint: Color = Color::from_argb(0x0A00_0000);
    /// The bar's shade over the glass in a dark theme: black at 10% (as faint a difference over darker glass).
    pub const DarkTint: Color = Color::from_argb(0x1A00_0000);

    /// The bar's shade over the window's glass for its content color: [`DarkTint`](Self::DarkTint) where the content
    /// color is light (a dark theme), else [`LightTint`](Self::LightTint).
    pub fn tint(content_color: Color) -> Color {
        if is_light(content_color) { Self::DarkTint } else { Self::LightTint }
    }

    /// The hairline along the window's edge (the glass's edge, following its corners; none maximized): a light tint
    /// of the content color, mostly white, at 55% in a light theme and 20% in a dark one.
    pub fn edge_color(content_color: Color) -> Color {
        let content = if content_color.is_specified() { content_color } else { Color::Black };
        let light = lerp_color(with_alpha(content, 1.0), Color::White, 0.85);
        with_alpha(light, if is_light(content_color) { 0.2 } else { 0.55 })
    }
}

/// Whether a content color is light (a dark theme's).
fn is_light(color: Color) -> bool {
    color.is_specified() && color.luminance() > 0.5
}

/// Which of the window's buttons a window's own title bar shows, in order (Minimize and Maximize only where the
/// window manager has them: `WindowFrameInfo::can_minimize`, `can_maximize`).
pub fn window_title_bar_buttons(can_minimize: bool, can_maximize: bool) -> Vec<WindowButton> {
    let mut buttons = Vec::with_capacity(3);
    if can_minimize {
        buttons.push(WindowButton::Minimize);
    }
    if can_maximize {
        buttons.push(WindowButton::Maximize);
    }
    buttons.push(WindowButton::Close);
    buttons
}

/// What a title bar's button asks of the window.
pub fn window_button_action(button: WindowButton) -> WindowAction {
    match button {
        WindowButton::Minimize => WindowAction::Minimize,
        WindowButton::Maximize => WindowAction::ToggleMaximize,
        WindowButton::Close => WindowAction::Close,
    }
}

/// The color a window's own title bar draws its buttons' glyphs in: `content_color` where it is given
/// (the app's `LocalContentColor`), else the system theme's text color (Material 3's `onSurface` of the system's
/// palette — the accent's, the wallpaper's — in its dark or light theme, the baseline's without one); dimmed to half
/// while the window isn't focused.
pub fn window_title_bar_content_color(
    content_color: Color,
    dark: bool,
    palette: Option<&DynamicTonalPalette>,
    focused: bool,
) -> Color {
    let color = if content_color.is_specified() {
        content_color
    } else {
        match (palette, dark) {
            (Some(p), false) => palette_tone(&p.neutral1, 10.0),
            (Some(p), true) => palette_tone(&p.neutral1, 90.0),
            (None, false) => Color::from_argb(0xFF1D1B20),
            (None, true) => Color::from_argb(0xFFE6E0E9),
        }
    };
    if focused { color } else { with_alpha(color, color.alpha() * 0.5) }
}

/// What a button of a window's own title bar shows over the bar, and its glyph's color: nothing until the pointer is
/// over it, then an overlay of the content color (12%, 20% pressed) — Close's a soft red, its glyph white.
pub fn window_title_bar_button_colors(
    button: WindowButton,
    content: Color,
    hovered: bool,
    pressed: bool,
) -> (Color, Color) {
    match (button, hovered || pressed) {
        (_, false) => (Color::Transparent, content),
        (WindowButton::Close, true) => (with_alpha(CLOSE_RED, if pressed { 0.75 } else { 0.9 }), Color::White),
        (_, true) => (with_alpha(content, content.alpha() * if pressed { 0.2 } else { 0.12 }), content),
    }
}

fn with_alpha(c: Color, alpha: f32) -> Color {
    Color::new_in(c.red(), c.green(), c.blue(), alpha, c.color_space())
}

/// A thin line glyph in a 10 dp square (its lines a dp wide).
fn glyph(name: &str, path_data: &str) -> ImageVector {
    ImageVector::Builder(name, GLYPH_SIZE, GLYPH_SIZE, 10.0, 10.0, Color::Unspecified, BlendMode::SrcIn, false)
        .add_path_of(VectorPath {
            path_data: add_path_nodes(path_data),
            path_fill_type: PathFillType::NonZero,
            fill: None,
            stroke: Some(SolidColor(Color::Black)),
            stroke_line_width: 1.0,
            stroke_line_cap: StrokeCap::Round,
            stroke_line_join: StrokeJoin::Round,
            stroke_line_miter: 4.0,
            ..VectorPath::default()
        })
        .build()
}

kompoz_runtime::tls::thread_local! {
    static GLYPH_CLOSE: ImageVector = glyph("WindowTitleBar.Close", "M1,1L9,9M9,1L1,9");
    static GLYPH_MINIMIZE: ImageVector = glyph("WindowTitleBar.Minimize", "M0.5,5.5H9.5");
    static GLYPH_MAXIMIZE: ImageVector = glyph("WindowTitleBar.Maximize", "M1,1H9V9H1Z");
    static GLYPH_RESTORE: ImageVector = glyph("WindowTitleBar.Restore", "M1,3H7V9H1ZM3,3V1H9V7H7");
}

/// A button's glyph: Close's, Minimize's, Maximize's or (maximized) Restore's.
pub fn window_title_bar_glyph(button: WindowButton, maximized: bool) -> ImageVector {
    let glyph = match button {
        WindowButton::Close => &GLYPH_CLOSE,
        WindowButton::Minimize => &GLYPH_MINIMIZE,
        WindowButton::Maximize if maximized => &GLYPH_RESTORE,
        WindowButton::Maximize => &GLYPH_MAXIMIZE,
    };
    glyph.with(Clone::clone)
}

/// The test tag of a window's own title bar's button (`windowTitleBar.close`, `.minimize`, `.maximize`).
pub fn window_title_bar_button_tag(button: WindowButton) -> &'static str {
    match button {
        WindowButton::Close => "windowTitleBar.close",
        WindowButton::Minimize => "windowTitleBar.minimize",
        WindowButton::Maximize => "windowTitleBar.maximize",
    }
}

/// A window's own title bar (KompozR's own; kompoz-ui's `own_frame` module): where the window draws its own frame
/// (`Window(ownFrame = true)` on the Yurt desktop, or forced: `WindowFrameInfo::is_title_bar_shown`) the bar, 40 dp
/// tall, across `modifier`'s width: `content` from its start (a tab row, where the app puts it: its own padding says
/// where its items start; the gaps between them still the bar's), Minimize, Maximize (Restore while maximized) and
/// Close at its end, Minimize and Maximize only where the window manager has them; no name or icon. Nothing while the
/// window has no frame of its own (outside Yurt, full screen), so the same content runs everywhere. Part of the
/// window's glass: no ground or divider of its own, only `tint` laid over what is behind it (unspecified:
/// [`WindowTitleBarDefaults::tint`], a shade seen only as one looks closely); its glyphs in `content_color` (the
/// app's `LocalContentColor`; unspecified: the app's theme's — its outermost `MaterialTheme`'s `onSurface`, told the
/// frame through kompoz-ui's `WindowFrameTheme` —, else the system theme's text color), dimmed while the window isn't focused; a
/// button the pointer is over shows an overlay of that color (Close's a soft red). The window's edge is a hairline in
/// a light tint of that color ([`WindowTitleBarDefaults::edge_color`]).
///
/// Its empty parts move the window as they are dragged, maximize or restore it as they are double-clicked (what the
/// desktop says a title bar's double click does), open the window manager's menu on the secondary button (Wayland's
/// `xdg_toplevel.show_window_menu`, X11's `_GTK_SHOW_WINDOW_MENU`, Windows' system menu; nothing where there is
/// none); Close asks for the window's `on_close_request` (it never closes the window itself). Its buttons never take
/// the keyboard's focus; to screen readers they are buttons with their names (in the app's language). Placed in the
/// content (at its top, in the app's theme and on its own ground) it is the window's bar: KompozR draws none of its
/// own above the content then.
///
/// Kotlin: `WindowTitleBar(modifier: Modifier = Modifier, contentColor: Color = Color.Unspecified, tint: Color = Color.Unspecified, content: (@Kompozable () -> Unit)? = null)`
#[kompozable]
pub fn WindowTitleBar(
    #[default(Modifier)] modifier: Modifier,
    #[default(Color::Unspecified)] content_color: Color,
    #[default(Color::Unspecified)] tint: Color,
    #[default(None)] content: Option<Rc<dyn Fn()>>,
) {
    let frame = LocalWindowFrame.current();
    {
        let frame = frame.clone();
        DisposableEffect(frame.clone(), move || {
            frame.title_bar_placed(true);
            let frame = frame.clone();
            on_dispose(move || {
                frame.title_bar_placed(false);
                frame.set_title_bar_content_color(Color::Unspecified);
            })
        });
    }
    {
        // (The window's edge is drawn in a light tint of the bar's content color.)
        let frame = frame.clone();
        SideEffect(move || frame.set_title_bar_content_color(content_color));
    }
    if frame.is_title_bar_shown() {
        OwnTitleBarRow(frame, modifier, content_color, tint, content);
    }
}

/// The bar KompozR draws above the content while the content places none of its own ([`WindowTitleBar`], not
/// counted as the content's): the platform's app core's, through the drawing [`install`] gives it.
#[kompozable]
fn own_window_title_bar(modifier: Modifier) {
    let frame = LocalWindowFrame.current();
    if frame.is_title_bar_shown() {
        OwnTitleBarRow(frame, modifier, Color::Unspecified, Color::Unspecified, None);
    }
}

#[kompozable]
fn OwnTitleBarRow(
    frame: WindowFrameInfo,
    modifier: Modifier,
    content_color: Color,
    tint: Color,
    content: Option<Rc<dyn Fn()>>,
) {
    let focused = LocalWindowInfo.current().is_window_focused();
    let (dark, palette) = (is_system_in_dark_theme(), LocalDynamicTonalPalette.current());
    // (Its colors: the bar's own, else the app's theme's — its outermost theme told the frame —, else the system's.)
    let (given, background) = if content_color.is_specified() {
        (content_color, Color::Unspecified)
    } else {
        (frame.theme_content_color(), frame.theme_background_color())
    };
    let color = window_title_bar_content_color(given, dark, palette.as_ref(), focused);
    let tint = if tint.is_specified() {
        tint
    } else if background.is_specified() {
        if background.luminance() < 0.5 { WindowTitleBarDefaults::DarkTint } else { WindowTitleBarDefaults::LightTint }
    } else {
        WindowTitleBarDefaults::tint(window_title_bar_content_color(given, dark, palette.as_ref(), true))
    };
    let platform = LocalPlatform.current();
    // (Where the bar is in the window, as last placed: a drag's start and the menu's place in the window's px.)
    let placed: Rc<RefCell<Option<LayoutCoordinates>>> = remember(|| Rc::new(RefCell::new(None)));
    let seen = placed.clone();
    let act: AreaActions = Rc::new(move |action: WindowAction, at: Offset| {
        let at = placed.borrow().as_ref().map_or(at, |c| c.local_to_window(at));
        platform.get().window_action(action, at);
    });
    let bar = draggable_area_gestures(
        modifier
            .fill_max_width()
            .height(OWN_TITLE_BAR_HEIGHT)
            .on_globally_positioned(move |c: &LayoutCoordinates| *seen.borrow_mut() = Some(c.clone()))
            .background(tint),
        act.clone(),
    );
    let maximized = frame.is_maximized();
    let buttons = window_title_bar_buttons(frame.can_minimize(), frame.can_maximize());
    Row(
        modifier = bar,
        vertical_alignment = Alignment::CenterVertically,
        content = move || {
            match content.clone() {
                Some(slot) => Box(
                    modifier = Modifier.weight(1.0).fill_max_height(),
                    content_alignment = Alignment::CenterStart,
                    content = move || slot(),
                ),
                None => Spacer(modifier = Modifier.weight(1.0)),
            }
            for &b in &buttons {
                let act = act.clone();
                Spacer(modifier = Modifier.width(BUTTON_GAP));
                key(&(b as i32), move || OwnTitleBarButton(b, maximized, color, act));
            }
            Spacer(modifier = Modifier.width(END_PADDING));
        },
    );
}

/// A button of the bar: its glyph, an overlay as the pointer is over it or presses it, a button to screen readers
/// labelled in the app's language, never focused by the keyboard, Windows told it is the title bar's button.
#[kompozable]
fn OwnTitleBarButton(button: WindowButton, maximized: bool, color: Color, act: AreaActions) {
    let strings = LocalStrings.current();
    let label = match button {
        WindowButton::Close => strings.close.clone(),
        WindowButton::Minimize => strings.minimize.clone(),
        WindowButton::Maximize if maximized => strings.restore.clone(),
        WindowButton::Maximize => strings.maximize.clone(),
    };
    let source = remember(MutableInteractionSource::new);
    let hovered = source.collect_is_hovered_as_state().get();
    let pressed = source.collect_is_pressed_as_state().get();
    let (overlay, glyph_color) = window_title_bar_button_colors(button, color, hovered, pressed);
    let action = window_button_action(button);
    let glyph = window_title_bar_glyph(button, maximized);
    let (w, h) = WINDOW_TITLE_BAR_BUTTON;
    Box(
        modifier = Modifier
            .size_wh(w, h)
            .window_caption_button(button)
            .clip(RoundedCornerShape(Dp(8.0)))
            .background(overlay)
            .focus_properties(|p| p.can_focus = false)
            .clickable_indication(
                Some(source.clone()),
                None,
                role = Some(Role::Button),
                on_click = move || act(action, Offset::Zero),
            )
            .test_tag(window_title_bar_button_tag(button)),
        content_alignment = Alignment::Center,
        content = move || {
            VectorImage(
                glyph.clone(),
                Some(label.clone()),
                modifier = Modifier.size(GLYPH_SIZE),
                color_filter = Some(ColorFilter::tint(glyph_color, BlendMode::SrcIn)),
            );
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_are_the_window_manager_s() {
        use WindowButton::*;
        assert_eq!(window_title_bar_buttons(true, true), [Minimize, Maximize, Close]);
        assert_eq!(window_title_bar_buttons(false, true), [Maximize, Close]);
        assert_eq!(window_title_bar_buttons(true, false), [Minimize, Close]);
        assert_eq!(window_title_bar_buttons(false, false), [Close]);
        assert_eq!(window_button_action(Close), WindowAction::Close);
        assert_eq!(window_button_action(Maximize), WindowAction::ToggleMaximize);
        assert_eq!(window_button_action(Minimize), WindowAction::Minimize);
        assert_ne!(window_title_bar_glyph(Maximize, true), window_title_bar_glyph(Maximize, false));
    }

    #[test]
    fn the_colors_are_the_app_s_or_the_system_s() {
        let red = Color::from_argb(0xFFAA0000);
        assert_eq!(window_title_bar_content_color(red, false, None, true), red);
        let dimmed = window_title_bar_content_color(red, true, None, false).alpha();
        assert!((dimmed - 0.5).abs() < 0.01, "{dimmed}");
        let light = window_title_bar_content_color(Color::Unspecified, false, None, true);
        let dark = window_title_bar_content_color(Color::Unspecified, true, None, true);
        assert!(light.red() < 0.2 && dark.red() > 0.8, "{light:?} {dark:?}");
        // (an overlay only under the pointer; Close's red, its glyph white)
        assert_eq!(
            window_title_bar_button_colors(WindowButton::Minimize, red, false, false),
            (Color::Transparent, red)
        );
        let (hover, glyph) = window_title_bar_button_colors(WindowButton::Minimize, red, true, false);
        assert!((hover.alpha() - 0.12).abs() < 0.01 && glyph == red);
        let (press, _) = window_title_bar_button_colors(WindowButton::Maximize, red, false, true);
        assert!((press.alpha() - 0.2).abs() < 0.01);
        let (close, glyph) = window_title_bar_button_colors(WindowButton::Close, red, true, false);
        assert!(close.red() > 0.8 && close.alpha() > 0.8 && glyph == Color::White);
    }

    #[test]
    fn the_shade_and_the_edge_follow_the_theme() {
        let (dark_text, light_text) = (Color::from_argb(0xFF1D1B20), Color::from_argb(0xFFE6E0E9));
        assert_eq!(WindowTitleBarDefaults::tint(dark_text), WindowTitleBarDefaults::LightTint);
        assert_eq!(WindowTitleBarDefaults::tint(light_text), WindowTitleBarDefaults::DarkTint);
        assert_eq!(WindowTitleBarDefaults::tint(Color::Unspecified), WindowTitleBarDefaults::LightTint);
        let light = WindowTitleBarDefaults::LightTint;
        assert!(light.red() == 0.0 && (0.03..=0.05).contains(&light.alpha()), "{light:?}");
        // (a light line: mostly white, fainter over a dark theme's glass)
        let (on_light, on_dark) =
            (WindowTitleBarDefaults::edge_color(dark_text), WindowTitleBarDefaults::edge_color(light_text));
        assert!(on_light.red() > 0.8 && on_dark.red() > 0.8, "{on_light:?} {on_dark:?}");
        assert!(on_light.alpha() > on_dark.alpha());
    }
}
