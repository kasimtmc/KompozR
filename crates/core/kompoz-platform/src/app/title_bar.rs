//! The title bar KompozR draws at the top of a window the platform leaves undecorated ([`Metrics::title_bar`]): the
//! app's title in the middle, the window's buttons on the sides the desktop puts them, dragged to
//! move the window, double-clicked to maximize it, the window manager's menu on the secondary button. In the
//! system's colors (its dark theme, its accent: Material 3's roles as Compose's dynamic color schemes work them out
//! of the system's palette), not the app's: it stands in for the system's. Foundation's pieces only (material is a
//! later stage); its icons are Material icons' paths (Apache-2.0, as Compose's material-icons).
//!
//! [`Metrics::title_bar`]: super::Metrics::title_bar

use super::menu_bar::{MENU_BAR_ID, MenuBarFrame, MenuBarView};
use super::pip::{PipOverlay, PipRequest, pip_backend};
use super::{TitleBar, TitleBarStyle, WindowAction, WindowButton};
use kompoz_foundation::prelude::*;
use kompoz_foundation::window::{OwnWindowTitleBar, WindowTitleBarDefaults, window_title_bar_content_color};
use kompoz_graphics::material_color::palettes::{DynamicTonalPalette, palette_tone};
use kompoz_graphics::{
    BlendMode, CircleShape, Color, ColorFilter, Dp, ImageVector, LayoutDirection, PathFillType, RoundedCornerShape,
    ShapeShadow, SolidColor, StrokeCap, StrokeJoin, UnitExt, VectorPath, add_path_nodes,
};
use kompoz_runtime::{
    Content, KompozitionLocalProvider, State, key, kompozable, remember, remember_keyed, remember_updated_state,
};
use kompoz_text::style::line_height_style::{Alignment as LineAlignment, Mode, Trim};
use kompoz_text::{FontWeight, LineHeightStyle, TextOverflow, TextStyle};
use kompoz_ui::input::{AwaitPointerEventScope, PointerButton, PointerEvent, PointerEventType, PointerInputScope};
use kompoz_ui::layout::layout_into;
use kompoz_ui::platform::{LocalDynamicTonalPalette, LocalLayoutDirection, LocalWindowInfo, is_system_in_dark_theme};
use kompoz_ui::semantics::Role;
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::window::{LocalWindowFrame, RESIZER_THICKNESS, ResizeEdge};
use kompoz_ui::{Alignment, Constraints, Measurable, MeasurePolicy, MeasureResult, MeasureScope, Modifier, Placeable};
use std::rc::Rc;

/// What the title bar asks of the window: an action, where (px in the window; the menu's place, a move's start).
pub type WindowActions = Rc<dyn Fn(WindowAction, kompoz_graphics::Offset)>;

/// The bar's height, its buttons' size and the gaps around them (dp).
pub const TITLE_BAR_HEIGHT: Dp = Dp(40.0);
pub const TITLE_BAR_BUTTON: Dp = Dp(28.0);
pub const TITLE_BAR_GAP: Dp = Dp(8.0);

/// The bar's `layout_id`: the window's frame puts it above the content.
pub const TITLE_BAR_ID: &str = "titleBar";

/// The few roles of Material 3's color scheme the bar is drawn in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TitleBarColors {
    /// The bar.
    pub surface_container: Color,
    /// Its buttons.
    pub surface_container_highest: Color,
    /// Their icons, and the title while the window is focused.
    pub on_surface: Color,
    /// The title while it isn't.
    pub on_surface_variant: Color,
}

impl TitleBarColors {
    /// The bar's colors in the system's theme: from the system's palette (the accent's) with the
    /// tones Compose's `dynamicLightColorScheme` and `dynamicDarkColorScheme` give these roles, else Material 3's
    /// baseline `lightColorScheme` and `darkColorScheme` ones.
    pub fn of(dark: bool, palette: Option<&DynamicTonalPalette>) -> TitleBarColors {
        match (palette, dark) {
            (Some(p), false) => TitleBarColors {
                surface_container: palette_tone(&p.neutral1, 94.0),
                surface_container_highest: palette_tone(&p.neutral1, 90.0),
                on_surface: palette_tone(&p.neutral1, 10.0),
                on_surface_variant: palette_tone(&p.neutral2, 30.0),
            },
            (Some(p), true) => TitleBarColors {
                surface_container: palette_tone(&p.neutral1, 12.0),
                surface_container_highest: palette_tone(&p.neutral1, 22.0),
                on_surface: palette_tone(&p.neutral1, 90.0),
                on_surface_variant: palette_tone(&p.neutral2, 80.0),
            },
            (None, false) => TitleBarColors {
                surface_container: Color::from_argb(0xFFF3EDF7),
                surface_container_highest: Color::from_argb(0xFFE6E0E9),
                on_surface: Color::from_argb(0xFF1D1B20),
                on_surface_variant: Color::from_argb(0xFF49454F),
            },
            (None, true) => TitleBarColors {
                surface_container: Color::from_argb(0xFF211F26),
                surface_container_highest: Color::from_argb(0xFF36343B),
                on_surface: Color::from_argb(0xFFE6E0E9),
                on_surface_variant: Color::from_argb(0xFFCAC4D0),
            },
        }
    }
}

/// A Material icon as Compose's `materialIcon` and `materialPath` make one: 24 by 24, one path filled black.
fn material_icon(name: &str, path_data: &str) -> ImageVector {
    ImageVector::Builder(name, Dp(24.0), Dp(24.0), 24.0, 24.0, Color::Unspecified, BlendMode::SrcIn, false)
        .add_path_of(VectorPath {
            path_data: add_path_nodes(path_data),
            path_fill_type: PathFillType::NonZero,
            fill: Some(SolidColor(Color::Black)),
            stroke_line_width: 1.0,
            stroke_line_cap: StrokeCap::Butt,
            stroke_line_join: StrokeJoin::Bevel,
            stroke_line_miter: 1.0,
            ..VectorPath::default()
        })
        .build()
}

kompoz_runtime::tls::thread_local! {
    // Material icons' Filled.Close, Filled.Minimize, Filled.CropSquare (maximize) and Filled.FilterNone (restore).
    static CLOSE: ImageVector = material_icon(
        "Filled.Close",
        "M19,6.41L17.59,5 12,10.59 6.41,5 5,6.41 10.59,12 5,17.59 6.41,19 12,13.41 17.59,19 19,17.59 13.41,12z",
    );
    static MINIMIZE: ImageVector = material_icon("Filled.Minimize", "M6,19h12v2H6z");
    static MAXIMIZE: ImageVector = material_icon(
        "Filled.CropSquare",
        "M18,4H6C4.9,4 4,4.9 4,6v12c0,1.1 0.9,2 2,2h12c1.1,0 2,-0.9 2,-2V6C20,4.9 19.1,4 18,4zM18,18H6V6h12V18z",
    );
    static RESTORE: ImageVector = material_icon(
        "Filled.FilterNone",
        "M3,5H1v16c0,1.1 0.9,2 2,2h16v-2H3V5zM21,1H7C5.9,1 5,1.9 5,3v14c0,1.1 0.9,2 2,2h14c1.1,0 2,-0.9 2,-2V3C23,1.9 \
         22.1,1 21,1zM21,17H7V3h14V17z",
    );
}

/// A button's icon: Close's, Minimize's, Maximize's or (maximized) Restore's.
pub fn button_icon(button: WindowButton, maximized: bool) -> ImageVector {
    let icon = match button {
        WindowButton::Close => &CLOSE,
        WindowButton::Minimize => &MINIMIZE,
        WindowButton::Maximize if maximized => &RESTORE,
        WindowButton::Maximize => &MAXIMIZE,
    };
    icon.with(Clone::clone)
}

/// What a button asks of the window.
pub fn button_action(button: WindowButton) -> WindowAction {
    match button {
        WindowButton::Close => WindowAction::Close,
        WindowButton::Minimize => WindowAction::Minimize,
        WindowButton::Maximize => WindowAction::ToggleMaximize,
    }
}

/// Material 3's `titleSmall` (14 sp on 20, 0.1 sp apart, medium, lines centered untrimmed).
fn title_small(color: Color) -> TextStyle {
    TextStyle {
        color,
        font_size: 14.sp(),
        line_height: 20.sp(),
        letter_spacing: 0.1.sp(),
        font_weight: Some(FontWeight::Medium),
        line_height_style: Some(LineHeightStyle::new(LineAlignment::Center, Trim::None, Mode::Fixed)),
        ..TextStyle::Default
    }
}

/// The bar's gestures: a drag moves the window (from where it passed the slop), a double click (the primary
/// button's, or a finger's) maximizes or restores it, the secondary button's press opens the window manager's menu
/// there. `act` is read as it is when each comes.
fn bar_gestures(modifier: Modifier, act: State<WindowActions>) -> Modifier {
    let (drag, tap, menu) = (act.clone(), act.clone(), act);
    modifier
        .pointer_input(0, move |s: PointerInputScope| {
            let act = drag.clone();
            async move {
                s.detect_drag_gestures(|_, _| {}).on_drag_start(move |at| (act.get())(WindowAction::Move, at)).await;
            }
        })
        .pointer_input(1, move |s: PointerInputScope| {
            let act = tap.clone();
            async move {
                s.detect_tap_gestures()
                    .on_double_tap(move |_| (act.get())(WindowAction::CaptionDoubleClick, Default::default()))
                    .await;
            }
        })
        .on_pointer_event(PointerEventType::Press, move |_: &AwaitPointerEventScope, e: &PointerEvent| {
            if e.button == Some(PointerButton::Secondary)
                && let Some(change) = e.changes.first()
            {
                (menu.get())(WindowAction::Menu, change.position);
            }
        })
}

/// A window button: a circle with its icon, labelled for screen readers in the app's language.
#[kompozable]
fn WindowButtonView(button: WindowButton, maximized: bool, colors: TitleBarColors, act: WindowActions) {
    let strings = LocalStrings.current();
    let label = match button {
        WindowButton::Close => strings.close.clone(),
        WindowButton::Minimize => strings.minimize.clone(),
        WindowButton::Maximize if maximized => strings.restore.clone(),
        WindowButton::Maximize => strings.maximize.clone(),
    };
    let action = button_action(button);
    let icon = button_icon(button, maximized);
    Box(
        modifier = Modifier
            .size(TITLE_BAR_BUTTON)
            .clip(CircleShape)
            .background(colors.surface_container_highest)
            .clickable(role = Some(Role::Button), on_click = move || act(action, Default::default())),
        content_alignment = Alignment::Center,
        content = move || {
            VectorImage(
                icon,
                Some(label),
                modifier = Modifier.size(16.dp()),
                color_filter = Some(ColorFilter::tint(colors.on_surface, BlendMode::SrcIn)),
            );
        },
    );
}

/// The buttons of one side, in order, `side` of the bar.
#[kompozable]
fn WindowButtons(
    buttons: Vec<WindowButton>,
    maximized: bool,
    colors: TitleBarColors,
    act: WindowActions,
    side: Alignment,
) {
    Row(
        modifier = Modifier.align(side).padding_hv(horizontal = TITLE_BAR_GAP),
        horizontal_arrangement = Arrangement::spaced_by(TITLE_BAR_GAP),
        vertical_alignment = Alignment::CenterVertically,
        content = move || {
            for &b in &buttons {
                let act = act.clone();
                key(&(b as i32), move || WindowButtonView(b, maximized, colors, act));
            }
        },
    );
}

/// The bar: the title in the middle of the window (clear of the buttons on either side; dimmed while the window
/// isn't focused), the buttons on their sides.
#[kompozable]
fn Bar(bar: TitleBar, title: String, act: WindowActions) {
    let colors = TitleBarColors::of(is_system_in_dark_theme(), LocalDynamicTonalPalette.current().as_ref());
    let focused = LocalWindowInfo.current().is_window_focused();
    let most = bar.start.len().max(bar.end.len());
    let side = Dp(TITLE_BAR_GAP.0 + most as f32 * (TITLE_BAR_BUTTON.0 + TITLE_BAR_GAP.0));
    let gestures = bar_gestures(
        Modifier.layout_id(TITLE_BAR_ID).fill_max_width().height(TITLE_BAR_HEIGHT).background(colors.surface_container),
        remember_updated_state!(act.clone()),
    );
    let color = if focused { colors.on_surface } else { colors.on_surface_variant };
    Box(
        modifier = gestures,
        content = move || {
            BasicText(
                title.clone(),
                modifier = Modifier.align(Alignment::Center).padding_hv(horizontal = side),
                style = title_small(color),
                overflow = TextOverflow::Ellipsis,
                max_lines = 1,
            );
            WindowButtons(bar.start.clone(), bar.maximized, colors, act.clone(), Alignment::CenterStart);
            WindowButtons(bar.end.clone(), bar.maximized, colors, act.clone(), Alignment::CenterEnd);
        },
    );
}

/// Windows 11's caption as KompozR draws it ([`TitleBarStyle::Windows`]): its height and its buttons' width, dp
/// (Windows' 32 and 46 px at 96 DPI, scaled with the window's DPI as Windows' own).
pub const WINDOWS_CAPTION_HEIGHT: Dp = Dp(32.0);
pub const WINDOWS_CAPTION_BUTTON: Dp = Dp(46.0);

/// What a point of the title bar is, as the window system is told (Windows' hit test: HTCAPTION, HTMAXBUTTON …).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CaptionPart {
    /// The bar where it isn't a button: what moves the window, maximizes it on a double click, shows its menu.
    Caption,
    Button(WindowButton),
}

/// Where (x, y), px in a window `width` px wide at `scale` px per dp, is on `bar`: a button, the caption, or none
/// (below the bar). A Windows-style bar is laid out as [`WindowFrame`] lays it out (each dp rounded to px, as
/// Compose's `roundToPx`; left to right whatever the layout direction): `start`'s buttons from the left edge, `end`'s
/// against the right one, in order. (A round bar's buttons aren't told apart: all of its 40 dp is the caption.)
pub fn caption_part(bar: &TitleBar, width: i32, scale: f32, x: f32, y: f32) -> Option<CaptionPart> {
    let height = match bar.style {
        TitleBarStyle::Windows => WINDOWS_CAPTION_HEIGHT,
        TitleBarStyle::Round => TITLE_BAR_HEIGHT,
    };
    let height = (height.0 * scale).round();
    if y < 0.0 || y >= height || x < 0.0 || x >= width as f32 {
        return None;
    }
    if bar.style == TitleBarStyle::Round {
        return Some(CaptionPart::Caption);
    }
    let button = (WINDOWS_CAPTION_BUTTON.0 * scale).round();
    let end_left = width as f32 - bar.end.len() as f32 * button;
    let found = bar
        .start
        .iter()
        .enumerate()
        .map(|(i, &b)| (i as f32 * button, b))
        .chain(bar.end.iter().enumerate().map(|(i, &b)| (end_left + i as f32 * button, b)))
        .find(|&(left, _)| x >= left && x < left + button);
    Some(found.map_or(CaptionPart::Caption, |(_, b)| CaptionPart::Button(b)))
}

/// A Windows caption button's glyph as Segoe Fluent Icons draws it (ChromeMinimize, ChromeMaximize, ChromeRestore,
/// ChromeClose): lines a dp wide in a 10 dp square.
fn caption_icon(name: &str, path_data: &str) -> ImageVector {
    ImageVector::Builder(name, Dp(10.0), Dp(10.0), 10.0, 10.0, Color::Unspecified, BlendMode::SrcIn, false)
        .add_path_of(VectorPath {
            path_data: add_path_nodes(path_data),
            path_fill_type: PathFillType::NonZero,
            fill: None,
            stroke: Some(SolidColor(Color::Black)),
            stroke_line_width: 1.0,
            stroke_line_cap: StrokeCap::Butt,
            stroke_line_join: StrokeJoin::Miter,
            stroke_line_miter: 4.0,
            ..VectorPath::default()
        })
        .build()
}

kompoz_runtime::tls::thread_local! {
    static CHROME_CLOSE: ImageVector = caption_icon("Chrome.Close", "M0.5,0.5L9.5,9.5M9.5,0.5L0.5,9.5");
    static CHROME_MINIMIZE: ImageVector = caption_icon("Chrome.Minimize", "M0,5.5H10");
    static CHROME_MAXIMIZE: ImageVector = caption_icon("Chrome.Maximize", "M0.5,0.5H9.5V9.5H0.5Z");
    static CHROME_RESTORE: ImageVector =
        caption_icon("Chrome.Restore", "M0.5,2.5H7.5V9.5H0.5ZM2.5,2.5V0.5H9.5V7.5H7.5");
}

/// A Windows-style button's glyph: Close's, Minimize's, Maximize's or (maximized) Restore's.
pub fn caption_button_icon(button: WindowButton, maximized: bool) -> ImageVector {
    let icon = match button {
        WindowButton::Close => &CHROME_CLOSE,
        WindowButton::Minimize => &CHROME_MINIMIZE,
        WindowButton::Maximize if maximized => &CHROME_RESTORE,
        WindowButton::Maximize => &CHROME_MAXIMIZE,
    };
    icon.with(Clone::clone)
}

/// Windows 11's close button's red, under the pointer and pressed (its caption's CloseButtonBackground…).
const CLOSE_HOVERED: Color = Color::from_argb(0xFFC42B1C);
const CLOSE_PRESSED: Color = Color::from_argb(0xE6C42B1C);

/// `c` with alpha `alpha`.
fn with_alpha(c: Color, alpha: f32) -> Color {
    Color::new_in(c.red(), c.green(), c.blue(), alpha, c.color_space())
}

/// What a Windows-style button shows: its fill and its glyph's color, as Windows 11's caption buttons (nothing until
/// the pointer is over them: then a faint fill of the text's color, fainter pressed — its subtle fills —, Close's
/// red with a white glyph; the glyph dimmed while the window isn't focused).
pub fn caption_button_colors(
    button: WindowButton,
    colors: TitleBarColors,
    focused: bool,
    hovered: bool,
    pressed: bool,
) -> (Color, Color) {
    let glyph = if focused { colors.on_surface } else { colors.on_surface_variant };
    match (button, hovered || pressed) {
        (_, false) => (Color::Transparent, glyph),
        (WindowButton::Close, true) if pressed => (CLOSE_PRESSED, with_alpha(Color::White, 0.7)),
        (WindowButton::Close, true) => (CLOSE_HOVERED, Color::White),
        (_, true) => (with_alpha(colors.on_surface, if pressed { 0.04 } else { 0.06 }), glyph),
    }
}

/// Windows' caption text (Segoe UI's 12 px at 96 DPI: 12 sp, regular, a line of 16).
fn caption_text(color: Color) -> TextStyle {
    TextStyle {
        color,
        font_size: 12.sp(),
        line_height: 16.sp(),
        font_weight: Some(FontWeight::Normal),
        line_height_style: Some(LineHeightStyle::new(LineAlignment::Center, Trim::None, Mode::Fixed)),
        ..TextStyle::Default
    }
}

/// A Windows-style button: a 46 by 32 dp rectangle with its glyph, filled as the pointer is over it or presses it.
#[kompozable]
fn CaptionButtonView(button: WindowButton, maximized: bool, colors: TitleBarColors, focused: bool, act: WindowActions) {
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
    let (fill, glyph) = caption_button_colors(button, colors, focused, hovered, pressed);
    let action = button_action(button);
    let icon = caption_button_icon(button, maximized);
    Box(
        modifier =
            Modifier.size_wh(WINDOWS_CAPTION_BUTTON, WINDOWS_CAPTION_HEIGHT).background(fill).clickable_indication(
                Some(source.clone()),
                None,
                role = Some(Role::Button),
                on_click = move || act(action, Default::default()),
            ),
        content_alignment = Alignment::Center,
        content = move || {
            VectorImage(
                icon,
                Some(label),
                modifier = Modifier.size(10.dp()),
                color_filter = Some(ColorFilter::tint(glyph, BlendMode::SrcIn)),
            );
        },
    );
}

/// A Windows-style bar's buttons of one side, side by side against it.
#[kompozable]
fn CaptionButtons(
    buttons: Vec<WindowButton>,
    maximized: bool,
    colors: TitleBarColors,
    focused: bool,
    act: WindowActions,
    side: Alignment,
) {
    Row(
        modifier = Modifier.align(side),
        content = move || {
            for &b in &buttons {
                let act = act.clone();
                key(&(b as i32), move || CaptionButtonView(b, maximized, colors, focused, act));
            }
        },
    );
}

/// Windows 11's caption: the title at the start (dimmed while the window isn't focused), the buttons against the
/// end, left to right as Windows lays its own out (where the platform tells Windows they are: [`caption_part`]).
#[kompozable]
fn CaptionBar(bar: TitleBar, title: String, act: WindowActions) {
    let colors = TitleBarColors::of(is_system_in_dark_theme(), LocalDynamicTonalPalette.current().as_ref());
    let focused = LocalWindowInfo.current().is_window_focused();
    let start = Dp(12.0 + bar.start.len() as f32 * WINDOWS_CAPTION_BUTTON.0);
    let end = Dp(bar.end.len() as f32 * WINDOWS_CAPTION_BUTTON.0);
    let gestures = bar_gestures(
        Modifier
            .layout_id(TITLE_BAR_ID)
            .fill_max_width()
            .height(WINDOWS_CAPTION_HEIGHT)
            .background(colors.surface_container),
        remember_updated_state!(act.clone()),
    );
    let color = if focused { colors.on_surface } else { colors.on_surface_variant };
    KompozitionLocalProvider(&[LocalLayoutDirection.provides(LayoutDirection::Ltr)], move || {
        Box(
            modifier = gestures,
            content = move || {
                BasicText(
                    title.clone(),
                    modifier = Modifier.align(Alignment::CenterStart).padding_sides(start = start, end = end),
                    style = caption_text(color),
                    overflow = TextOverflow::Ellipsis,
                    max_lines = 1,
                );
                CaptionButtons(bar.start.clone(), bar.maximized, colors, focused, act.clone(), Alignment::CenterStart);
                CaptionButtons(bar.end.clone(), bar.maximized, colors, focused, act.clone(), Alignment::CenterEnd);
            },
        );
    });
}

/// The window's content: `title_bar` above `content` (none: `content` alone, the whole window,
/// as it would be without it), a `Window`'s menu bar between them while KompozR draws it ([`MenuBarView`]), the
/// content's nodes each in what the bars leave of the window. `act` does what the title bar's buttons and gestures
/// ask.
#[kompozable]
pub fn WindowFrame(
    title_bar: Option<TitleBar>,
    title: String,
    act: WindowActions,
    menu_bar: Option<MenuBarFrame>,
    content: Rc<dyn Content>,
) {
    PipWindowFrame(title_bar, title, act, menu_bar, None, content);
}

/// What a picture-in-picture window shows over the app's content: its controls, and what they ask.
pub type PipFrame = (PipOverlay, Rc<dyn Fn(PipRequest)>);

/// (stage 19) [`WindowFrame`] in picture-in-picture too: with `pip`, no bars — the content the whole window, the
/// picture-in-picture window's controls over it (kompoz-pip's `PipControlsView`); the content the same composition either way
/// (its state kept as the window goes into picture-in-picture and back, as Android's activity's).
#[kompozable]
pub fn PipWindowFrame(
    title_bar: Option<TitleBar>,
    title: String,
    act: WindowActions,
    menu_bar: Option<MenuBarFrame>,
    pip: Option<PipFrame>,
    content: Rc<dyn Content>,
) {
    ShapedWindowFrame(WindowChrome::default(), title_bar, title, act, menu_bar, pip, content);
}

/// (stage 20) An undecorated window's own frame as KompozR keeps it: the band inside its edges that resizes it, the
/// room around it for its shadow, its rounded corners and its shadow.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct WindowChrome {
    /// The band [`RESIZER_THICKNESS`] inside the window's edges that resizes it (Compose Desktop's
    /// `UndecoratedWindowResizer`: an undecorated resizable window, while it floats), reaching as far out into the
    /// shadow's room where there is one.
    pub resizer: bool,
    /// The room kept around the window for its shadow, px of the drawable: left, top, right, bottom
    /// ([`Metrics::shadow_margin`](super::Metrics::shadow_margin)).
    pub margin: [i32; 4],
    /// Its corners (the content clipped to them, the shadow following them; 0: square).
    pub corner_radius: Dp,
    /// The shadow drawn in the room around it (none: none, or no room — the system's own, or none at all).
    pub shadow: Option<ShapeShadow>,
}

/// (stage 20) [`PipWindowFrame`] in an undecorated window's own frame ([`WindowChrome`]): the frame inset by the room
/// for the window's shadow, its shadow drawn there around it (following its rounded corners), its content clipped
/// to them, the band that resizes the window over it all (KompozR's own `Modifier.window_resize_handle`s: the
/// desktop's resize cursors, the window manager's resizing, Windows told they are its edges).
#[kompozable]
pub fn ShapedWindowFrame(
    chrome: WindowChrome,
    title_bar: Option<TitleBar>,
    title: String,
    act: WindowActions,
    menu_bar: Option<MenuBarFrame>,
    pip: Option<PipFrame>,
    content: Rc<dyn Content>,
) {
    let margin = chrome.margin;
    let shape = RoundedCornerShape(chrome.corner_radius);
    let mut framed = Modifier;
    if let Some(shadow) = chrome.shadow.clone().filter(|_| margin != [0; 4]) {
        framed = framed.drop_shadow_outside(shape.clone(), shadow);
    }
    if chrome.corner_radius.0 > 0.0 {
        framed = framed.clip(shape.clone());
    }
    // (stage 20) A window's own frame: a hairline along its edge (the glass's), in a light tint of its title bar's
    // content color (the content's bar's, else the app's theme's, else the system theme's), following its corners;
    // none maximized or full screen.
    let frame = LocalWindowFrame.current();
    if frame.is_title_bar_shown() && !frame.is_maximized() {
        let bar = frame.title_bar_content_color();
        let content = window_title_bar_content_color(
            if bar.is_specified() { bar } else { frame.theme_content_color() },
            is_system_in_dark_theme(),
            LocalDynamicTonalPalette.current().as_ref(),
            true,
        );
        framed = framed.border_with(Dp::Hairline, WindowTitleBarDefaults::edge_color(content), shape);
    }
    let policy = remember_keyed(margin, || -> Rc<dyn MeasurePolicy> { Rc::new(ChromeMeasurePolicy { margin }) });
    let resizer = chrome.resizer;
    layout_into(Modifier, policy, false, move || {
        key(&0, || {
            let (bar, title, act) = (title_bar.clone(), title.clone(), act.clone());
            FramedContent(framed.clone(), bar, title, act, menu_bar.clone(), pip.clone(), content.clone());
        });
        key(&1, || {
            if resizer {
                UndecoratedWindowResizer(margin);
            }
        });
    });
}

/// The window's frame: its bars and content (as [`FrameMeasurePolicy`] holds them), picture-in-picture's controls
/// over them.
#[kompozable]
fn FramedContent(
    modifier: Modifier,
    title_bar: Option<TitleBar>,
    title: String,
    act: WindowActions,
    menu_bar: Option<MenuBarFrame>,
    pip: Option<PipFrame>,
    content: Rc<dyn Content>,
) {
    let policy = FRAME_POLICY.with(Rc::clone);
    let in_pip = pip.is_some();
    layout_into(modifier, policy, false, move || {
        // (Each in a group of its own: the content stays what it was as the bars come and go.)
        key(&0, || match title_bar.clone().filter(|_| !in_pip) {
            Some(bar) if bar.style == TitleBarStyle::Windows => CaptionBar(bar, title.clone(), act.clone()),
            Some(bar) => Bar(bar, title.clone(), act.clone()),
            // (stage 20) The window's own frame's bar above the content, unless the content places its own.
            None if !in_pip => {
                let frame = LocalWindowFrame.current();
                if frame.is_title_bar_shown() && !frame.is_title_bar_placed_by_content() {
                    OwnWindowTitleBar(Modifier.layout_id(TITLE_BAR_ID));
                }
            }
            None => {}
        });
        key(&2, || {
            if let Some(menu_bar) = menu_bar.clone().filter(|_| !in_pip) {
                MenuBarView(menu_bar);
            }
        });
        key(&1, || content.compose());
        key(&3, || {
            // (stage 20 U2: the controls kompoz-pip's, given the core as it starts)
            if let Some(((overlay, act), backend)) = pip.clone().zip(pip_backend()) {
                (backend.controls)(overlay, act);
            }
        });
    });
}

/// The frame inside the room for the shadow (`margin`, px: left, top, right, bottom), the resizing band over the
/// whole drawable.
struct ChromeMeasurePolicy {
    margin: [i32; 4],
}

impl MeasurePolicy for ChromeMeasurePolicy {
    fn measure(&self, scope: &MeasureScope, children: &[&dyn Measurable], c: Constraints) -> MeasureResult {
        let [l, t, r, b] = self.margin;
        let (w, h) = ((c.max_width - l - r).max(0), (c.max_height - t - b).max(0));
        let placeables: Vec<Placeable> = children
            .iter()
            .enumerate()
            .map(|(i, m)| match i {
                0 => m.measure(Constraints::new(w, w, h, h)),
                _ => m.measure(Constraints::new(c.max_width, c.max_width, c.max_height, c.max_height)),
            })
            .collect();
        scope.layout(c.max_width, c.max_height, move |p| {
            for (i, placeable) in placeables.iter().enumerate() {
                let (x, y) = if i == 0 { (l, t) } else { (0, 0) };
                p.place(placeable, x, y);
            }
        })
    }
}

/// Where each of the resizing band's handles is, `[x, y, width, height]` px in a `width` by `height` drawable, the
/// window inside it by `margin` (left, top, right, bottom), the band `thickness` px inside the window's edges and
/// as far outside them as the margin goes (up to `thickness` too): the sides between the corners, the corners
/// rectangles where two sides meet (Compose Desktop's `UndecoratedWindowResizer`'s layout), in [`ResizeEdge::ALL`]'s
/// order.
pub fn resizer_handles(width: i32, height: i32, margin: [i32; 4], thickness: i32) -> [[i32; 4]; 8] {
    let [ml, mt, mr, mb] = margin;
    let (ol, ot, or, ob) = (ml.min(thickness), mt.min(thickness), mr.min(thickness), mb.min(thickness));
    // (The band's outer rectangle, and how wide each side's part is.)
    let (x0, y0, x1, y1) = (ml - ol, mt - ot, width - mr + or, height - mb + ob);
    let (left, top, right, bottom) = (ol + thickness, ot + thickness, or + thickness, ob + thickness);
    let across = (x1 - x0 - left - right).max(0);
    let along = (y1 - y0 - top - bottom).max(0);
    [
        [x0 + left, y0, across, top],
        [x0 + left, y1 - bottom, across, bottom],
        [x0, y0 + top, left, along],
        [x1 - right, y0 + top, right, along],
        [x0, y0, left, top],
        [x1 - right, y0, right, top],
        [x0, y1 - bottom, left, bottom],
        [x1 - right, y1 - bottom, right, bottom],
    ]
}

/// The band that resizes an undecorated resizable window (Compose Desktop's `UndecoratedWindowResizer`):
/// [`RESIZER_THICKNESS`] inside the window's edges (inside the room for its shadow, `margin` px) and as far out into
/// that room, a `Modifier.window_resize_handle` for each side and corner, over the window's content (it takes the
/// pointer there first).
#[kompozable]
fn UndecoratedWindowResizer(margin: [i32; 4]) {
    let policy = remember_keyed(margin, || -> Rc<dyn MeasurePolicy> { Rc::new(ResizerMeasurePolicy { margin }) });
    layout_into(Modifier, policy, false, || {
        for edge in ResizeEdge::ALL {
            Box(modifier = Modifier.window_resize_handle(edge));
        }
    });
}

struct ResizerMeasurePolicy {
    margin: [i32; 4],
}

impl MeasurePolicy for ResizerMeasurePolicy {
    fn measure(&self, scope: &MeasureScope, children: &[&dyn Measurable], c: Constraints) -> MeasureResult {
        let thickness = scope.density().round_to_px(RESIZER_THICKNESS);
        let places = resizer_handles(c.max_width, c.max_height, self.margin, thickness);
        let placeables: Vec<(Placeable, [i32; 2])> = children
            .iter()
            .zip(places)
            .map(|(m, [x, y, w, h])| (m.measure(Constraints::new(w, w, h, h)), [x, y]))
            .collect();
        scope.layout(c.max_width, c.max_height, move |p| {
            for (placeable, [x, y]) in &placeables {
                p.place(placeable, *x, *y);
            }
        })
    }
}

kompoz_runtime::tls::thread_local! {
    /// The frame's policy, one for every frame: kept, so that a frame composed again isn't measured again for it.
    static FRAME_POLICY: Rc<dyn MeasurePolicy> = Rc::new(FrameMeasurePolicy);
}

/// The title bar across the top, the menu bar below it, the content's nodes each in what is left, as the window
/// holds them.
struct FrameMeasurePolicy;

/// Whether a child is the one of layout id `id`.
fn has_id(m: &dyn Measurable, id: &'static str) -> bool {
    m.layout_id().is_some_and(|i| i.is(&id))
}

impl MeasurePolicy for FrameMeasurePolicy {
    fn measure(&self, scope: &MeasureScope, children: &[&dyn Measurable], c: Constraints) -> MeasureResult {
        let across = |m: &dyn Measurable, max_height: i32| {
            m.measure(Constraints::new(c.max_width, c.max_width, 0, max_height.max(0)))
        };
        let bar: Option<Placeable> =
            children.iter().find(|m| has_id(**m, TITLE_BAR_ID)).map(|m| across(*m, c.max_height));
        let top = bar.as_ref().map_or(0, Placeable::height);
        let menu: Option<Placeable> =
            children.iter().find(|m| has_id(**m, MENU_BAR_ID)).map(|m| across(*m, c.max_height - top));
        let below = top + menu.as_ref().map_or(0, Placeable::height);
        let rest = Constraints::new(0, c.max_width, 0, (c.max_height - below).max(0));
        let content: Vec<Placeable> = children
            .iter()
            .filter(|m| !has_id(**m, TITLE_BAR_ID) && !has_id(**m, MENU_BAR_ID))
            .map(|m| m.measure(rest))
            .collect();
        scope.layout(c.max_width, c.max_height, move |p| {
            if let Some(bar) = &bar {
                p.place_relative(bar, 0, 0);
            }
            if let Some(menu) = &menu {
                p.place_relative(menu, 0, top);
            }
            for placeable in &content {
                p.place_relative(placeable, 0, below);
            }
        })
    }
}
