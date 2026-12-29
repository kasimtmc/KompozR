//! (stage 20, KompozR's own) A window's own title bar: [`WindowTitleBar`], what a window drawing its own frame shows
//! at its top (kompoz-ui's `own_frame` module: `Window(ownFrame = true)` on the Yurt desktop, or forced).

use super::{AreaActions, draggable_area_gestures};
use crate::prelude::*;
use kompoz_graphics::material_color::palettes::{DynamicTonalPalette, palette_tone};
use kompoz_graphics::{
    BlendMode, Color, ColorFilter, Dp, ImageVector, Offset, PathFillType, RoundedCornerShape, Size, SolidColor,
    StrokeCap, StrokeJoin, UnitExt as _, VectorPath, add_path_nodes,
};
use kompoz_runtime::{DisposableEffect, key, kompozable, on_dispose, remember};
use kompoz_text::style::line_height_style::{Alignment as LineAlignment, Mode, Trim};
use kompoz_text::{FontWeight, LineHeightStyle, TextOverflow, TextStyle};
use kompoz_ui::layout::LayoutCoordinates;
use kompoz_ui::platform::{LocalDynamicTonalPalette, LocalPlatform, LocalWindowInfo, is_system_in_dark_theme};
use kompoz_ui::semantics::Role;
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::window::{LocalWindowFrame, OWN_TITLE_BAR_HEIGHT, WindowAction, WindowButton, WindowFrameInfo};
use kompoz_ui::{Alignment, Modifier};
use std::cell::RefCell;
use std::rc::Rc;

/// The bar's buttons' size (width, height).
pub const WINDOW_TITLE_BAR_BUTTON: (Dp, Dp) = (Dp(36.0), Dp(28.0));
const BUTTON_GAP: Dp = Dp(4.0);
const END_PADDING: Dp = Dp(6.0);
const START_PADDING: Dp = Dp(12.0);
const ICON_SIZE: Dp = Dp(18.0);
const ICON_GAP: Dp = Dp(8.0);
const GLYPH_SIZE: Dp = Dp(10.0);
/// A soft red: Close's overlay as the pointer is over it.
const CLOSE_RED: Color = Color::from_argb(0xFFE5484D);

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

/// The color a window's own title bar draws its name and its buttons' glyphs in: `content_color` where it is given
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
/// tall, across `modifier`'s width: the app's icon (18 dp) and the window's title at its start — `content` in the
/// title's place where it is given (a tab row; the gaps between its items still the bar's) —, Minimize, Maximize
/// (Restore while maximized) and Close at its end, Minimize and Maximize only where the window manager has them;
/// nothing while the window has no frame of its own (outside Yurt, full screen), so the same content runs
/// everywhere. Drawn on what is behind it (the window's glass: no ground of its own), a thin divider along its
/// bottom; its name and glyphs in `content_color` (the app's `LocalContentColor`; unspecified: the system theme's
/// text color), dimmed while the window isn't focused; a button the pointer is over shows an overlay of that color
/// (Close's a soft red).
///
/// Its empty parts move the window as they are dragged, maximize or restore it as they are double-clicked (what the
/// desktop says a title bar's double click does), open the window manager's menu on the secondary button (Wayland's
/// `xdg_toplevel.show_window_menu`, X11's `_GTK_SHOW_WINDOW_MENU`, Windows' system menu; nothing where there is
/// none); Close asks for the window's `on_close_request` (it never closes the window itself). Its buttons never take
/// the keyboard's focus; to screen readers they are buttons with their names (in the app's language). Placed in the
/// content (at its top, in the app's theme and on its own ground) it is the window's bar: KompozR draws none of its
/// own above the content then.
///
/// Kotlin: `WindowTitleBar(modifier: Modifier = Modifier, contentColor: Color = Color.Unspecified, content: (@Kompozable () -> Unit)? = null)`
#[kompozable]
pub fn WindowTitleBar(
    #[default(Modifier)] modifier: Modifier,
    #[default(Color::Unspecified)] content_color: Color,
    #[default(None)] content: Option<Rc<dyn Fn()>>,
) {
    let frame = LocalWindowFrame.current();
    {
        let frame = frame.clone();
        DisposableEffect(frame.clone(), move || {
            frame.title_bar_placed(true);
            let frame = frame.clone();
            on_dispose(move || frame.title_bar_placed(false))
        });
    }
    if frame.is_title_bar_shown() {
        OwnTitleBarRow(frame, modifier, content_color, content);
    }
}

/// The bar KompozR draws above the content while the content places none of its own ([`WindowTitleBar`], not
/// counted as the content's): the platform's app core's.
#[doc(hidden)]
#[kompozable]
pub fn OwnWindowTitleBar(modifier: Modifier) {
    let frame = LocalWindowFrame.current();
    if frame.is_title_bar_shown() {
        OwnTitleBarRow(frame, modifier, Color::Unspecified, None);
    }
}

#[kompozable]
fn OwnTitleBarRow(frame: WindowFrameInfo, modifier: Modifier, content_color: Color, content: Option<Rc<dyn Fn()>>) {
    let focused = LocalWindowInfo.current().is_window_focused();
    let color = window_title_bar_content_color(
        content_color,
        is_system_in_dark_theme(),
        LocalDynamicTonalPalette.current().as_ref(),
        focused,
    );
    let platform = LocalPlatform.current();
    // (Where the bar is in the window, as last placed: a drag's start and the menu's place in the window's px.)
    let placed: Rc<RefCell<Option<LayoutCoordinates>>> = remember(|| Rc::new(RefCell::new(None)));
    let seen = placed.clone();
    let act: AreaActions = Rc::new(move |action: WindowAction, at: Offset| {
        let at = placed.borrow().as_ref().map_or(at, |c| c.local_to_window(at));
        platform.get().window_action(action, at);
    });
    let divider = with_alpha(color, color.alpha() * 0.12);
    let bar = draggable_area_gestures(
        modifier
            .fill_max_width()
            .height(OWN_TITLE_BAR_HEIGHT)
            .on_globally_positioned(move |c: &LayoutCoordinates| *seen.borrow_mut() = Some(c.clone()))
            .draw_behind(move |scope| {
                let size = scope.size();
                let line = scope.density().to_px(Dp(1.0)).max(1.0).floor();
                kompoz_runtime::named_args!(scope.draw_rect(
                    divider,
                    top_left = Offset::new(0.0, size.height - line),
                    size = Size::new(size.width, line)
                ));
            }),
        act.clone(),
    );
    let (title, icon) = (frame.title(), frame.icon());
    let maximized = frame.is_maximized();
    let buttons = window_title_bar_buttons(frame.can_minimize(), frame.can_maximize());
    Row(
        modifier = bar,
        vertical_alignment = Alignment::CenterVertically,
        content = move || {
            Spacer(modifier = Modifier.width(START_PADDING));
            if let Some(icon) = icon.clone() {
                Image(icon, None, modifier = Modifier.size(ICON_SIZE));
                Spacer(modifier = Modifier.width(ICON_GAP));
            }
            match content.clone() {
                Some(slot) => Box(
                    modifier = Modifier.weight(1.0).fill_max_height(),
                    content_alignment = Alignment::CenterStart,
                    content = move || slot(),
                ),
                None => BasicText(
                    title.clone(),
                    modifier = Modifier.weight(1.0),
                    style = title_style(color),
                    overflow = TextOverflow::Ellipsis,
                    max_lines = 1,
                ),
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

/// The bar's name: 13 sp, medium, a line of 20, centered untrimmed.
fn title_style(color: Color) -> TextStyle {
    TextStyle {
        color,
        font_size: 13.sp(),
        line_height: 20.sp(),
        font_weight: Some(FontWeight::Medium),
        line_height_style: Some(LineHeightStyle::new(LineAlignment::Center, Trim::None, Mode::Fixed)),
        ..TextStyle::Default
    }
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
        assert_eq!(window_title_bar_content_color(red, true, None, false).alpha(), 0.5);
        let light = window_title_bar_content_color(Color::Unspecified, false, None, true);
        let dark = window_title_bar_content_color(Color::Unspecified, true, None, true);
        assert!(light.red() < 0.2 && dark.red() > 0.8, "{light:?} {dark:?}");
        // (an overlay only under the pointer; Close's red, its glyph white)
        assert_eq!(
            window_title_bar_button_colors(WindowButton::Minimize, red, false, false),
            (Color::Transparent, red)
        );
        let (hover, glyph) = window_title_bar_button_colors(WindowButton::Minimize, red, true, false);
        assert!((hover.alpha() - 0.12).abs() < 1e-3 && glyph == red);
        let (press, _) = window_title_bar_button_colors(WindowButton::Maximize, red, false, true);
        assert!((press.alpha() - 0.2).abs() < 1e-3);
        let (close, glyph) = window_title_bar_button_colors(WindowButton::Close, red, true, false);
        assert!(close.red() > 0.8 && close.alpha() > 0.8 && glyph == Color::White);
    }
}
