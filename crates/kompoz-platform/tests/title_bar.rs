//! KompozR's title bar in a test rule: the window's frame (the bar 40 dp across the top, the
//! content in what it leaves; none without a bar, the content kept as the bar comes and goes), the buttons where the
//! desktop's layout puts them (mirrored right to left), what the bar asks of the window (its buttons; a drag moves
//! it, a double click maximizes it, the secondary button opens the menu; a click alone nothing), the buttons'
//! labels and roles in the app's language, and its colors from the system's theme and palette. Windows' style (KompozR's
//! own frame on Windows): the 32 dp caption, its 46 by 32 dp buttons against the right edge whatever the layout
//! direction, where the platform's hit test (`caption_part`) says they are, their fills under the pointer. (stage 19)
//! The picture-in-picture window's frame: without actions of the app's, its media session's play/pause, previous and
//! next (as it has them), following and driving the playback; the app's actions winning over them.

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::material_color::palettes::{DynamicTonalPalette, palette_tone};
use kompoz_graphics::*;
use kompoz_media_engine::MediaPlaybackState;
use kompoz_platform::{
    CaptionPart, PipOverlay, PipRequest, PipWindowFrame, TitleBar, TitleBarColors, TitleBarStyle, WindowAction,
    WindowActions, WindowButton, WindowFrame, button_action, button_icon, caption_button_colors, caption_button_icon,
    caption_part,
};
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::Modifier;
use kompoz_ui::input::PointerButton;
use kompoz_ui::semantics::Role;
use kompoz_ui::strings::Strings;
use std::cell::RefCell;
use std::rc::Rc;

type Acts = Rc<RefCell<Vec<(WindowAction, Offset)>>>;

/// GNOME's layout (Close alone, on the right) and KDE's (Minimize, Maximize, Close on the right; here Close on the
/// left too, to see both sides).
fn both_sides(maximized: bool) -> TitleBar {
    TitleBar {
        start: vec![WindowButton::Close],
        end: vec![WindowButton::Minimize, WindowButton::Maximize, WindowButton::Close],
        maximized,
        ..TitleBar::default()
    }
}

/// A window's frame around a content of a tag of its own (with a count its clicks add to), the bar as `bar` says;
/// what the bar asks, logged.
fn framed(bar: MutableState<Option<TitleBar>>, acts: &Acts) -> KompozTestRule {
    let log = acts.clone();
    let act: WindowActions = Rc::new(move |action, at| log.borrow_mut().push((action, at)));
    let content: Rc<dyn Content> = Rc::new(kompozable_lambda!(|| {
        let count = remember(|| mutable_state_of(0));
        let shown = count.clone();
        Box(
            modifier =
                Modifier.fill_max_size().test_tag("content").clickable(on_click = move || count.set(count.get() + 1)),
            content = move || BasicText(format!("count {}", shown.get())),
        );
    }));
    KompozTestRule::new(kompozable_lambda!(move || {
        WindowFrame(bar.get(), "Sayaç".to_string(), act.clone(), None, content.clone());
    }))
}

fn taken(acts: &Acts) -> Vec<(WindowAction, Offset)> {
    std::mem::take(&mut *acts.borrow_mut())
}

fn bounds(node: SemanticsNodeInteraction<'_>) -> Rect {
    node.get_bounds_in_root()
}

fn button<'a>(rule: &'a KompozTestRule, label: &str) -> SemanticsNodeInteraction<'a> {
    rule.on_node_with(has_content_description(label, false, false).and(has_role(Role::Button)), false)
}

fn rect(left: f32, top: f32, width: f32, height: f32) -> Rect {
    Rect::new(left, top, left + width, top + height)
}

// ---------------------------------------------------------------------------------------------------------------

fn the_bar_is_above_the_content() {
    let acts = Acts::default();
    let bar = mutable_state_of(Some(both_sides(false)));
    let rule = framed(bar.clone(), &acts);
    // 40 dp across the top; the content in the rest, from below it.
    assert_eq!(bounds(rule.on_node_with_tag("content")), rect(0.0, 40.0, 400.0, 760.0));
    // The title in the middle, in the bar.
    let title = bounds(rule.on_node_with_text("Sayaç"));
    assert!(title.top >= 0.0 && title.bottom <= 40.0, "{title:?}");
    assert!((title.center().x - 200.0).abs() <= 0.5, "{title:?}");
    // The content's count, kept as the bar goes (the whole window then) and comes back.
    rule.on_node_with_tag("content").perform_click();
    rule.on_node_with_text("count 1").assert_exists();
    bar.set(None);
    rule.wait_for_idle();
    assert_eq!(bounds(rule.on_node_with_tag("content")), rect(0.0, 0.0, 400.0, 800.0));
    rule.on_node_with_text("Sayaç").assert_does_not_exist();
    rule.on_node_with_text("count 1").assert_exists();
    bar.set(Some(both_sides(false)));
    rule.wait_for_idle();
    rule.on_node_with_text("count 1").assert_exists();
    assert_eq!(bounds(rule.on_node_with_tag("content")), rect(0.0, 40.0, 400.0, 760.0));
    // At 2 px a dp: 80 px.
    rule.host().set_density(Density::new(2.0, 1.0));
    rule.wait_for_idle();
    assert_eq!(bounds(rule.on_node_with_tag("content")), rect(0.0, 80.0, 400.0, 720.0));
    assert_eq!(bounds(button(&rule, "Minimize")), rect(400.0 - 3.0 * 72.0, 12.0, 56.0, 56.0));
    assert!(taken(&acts).is_empty());
}

fn the_buttons_are_where_the_desktop_puts_them() {
    let acts = Acts::default();
    let rule = framed(mutable_state_of(Some(both_sides(false))), &acts);
    // 28 dp circles 8 dp apart, 8 dp from the sides, in the middle of the bar's height.
    assert_eq!(bounds(button(&rule, "Minimize")), rect(292.0, 6.0, 28.0, 28.0));
    assert_eq!(bounds(button(&rule, "Maximize")), rect(328.0, 6.0, 28.0, 28.0));
    let closes = rule.on_all_nodes_with(has_content_description("Close", false, false), false).fetch_semantics_nodes();
    let mut lefts: Vec<f32> = closes.iter().map(|n| n.bounds_in_root().left).collect();
    lefts.sort_by(f32::total_cmp);
    assert_eq!(lefts, [8.0, 364.0]);
    // GNOME's: Close alone on the right; the title clear of it on both sides.
    let rule =
        framed(mutable_state_of(Some(TitleBar { end: vec![WindowButton::Close], ..TitleBar::default() })), &acts);
    assert_eq!(bounds(button(&rule, "Close")), rect(364.0, 6.0, 28.0, 28.0));
    button(&rule, "Minimize").assert_does_not_exist();
    button(&rule, "Maximize").assert_does_not_exist();
    // Maximized: Maximize is Restore.
    let rule = framed(mutable_state_of(Some(both_sides(true))), &acts);
    button(&rule, "Maximize").assert_does_not_exist();
    assert_eq!(bounds(button(&rule, "Restore")), rect(328.0, 6.0, 28.0, 28.0));
    assert_eq!(button_icon(WindowButton::Maximize, true).name(), "Filled.FilterNone");
    assert_eq!(button_icon(WindowButton::Maximize, false).name(), "Filled.CropSquare");
    assert_eq!(button_icon(WindowButton::Minimize, false).name(), "Filled.Minimize");
    assert_eq!(button_icon(WindowButton::Close, true).name(), "Filled.Close");
    assert!(taken(&acts).is_empty());
}

fn right_to_left_the_sides_are_mirrored() {
    let acts = Acts::default();
    let rule = framed(mutable_state_of(Some(both_sides(false))), &acts);
    rule.host().set_layout_direction(LayoutDirection::Rtl);
    rule.wait_for_idle();
    // The end on the left, in order from the right; the start on the right.
    assert_eq!(bounds(button(&rule, "Minimize")), rect(80.0, 6.0, 28.0, 28.0));
    assert_eq!(bounds(button(&rule, "Maximize")), rect(44.0, 6.0, 28.0, 28.0));
    let closes = rule.on_all_nodes_with(has_content_description("Close", false, false), false).fetch_semantics_nodes();
    let mut lefts: Vec<f32> = closes.iter().map(|n| n.bounds_in_root().left).collect();
    lefts.sort_by(f32::total_cmp);
    assert_eq!(lefts, [8.0, 364.0]);
    let title = bounds(rule.on_node_with_text("Sayaç"));
    assert!((title.center().x - 200.0).abs() <= 0.5, "{title:?}");
    assert_eq!(bounds(rule.on_node_with_tag("content")), rect(0.0, 40.0, 400.0, 760.0));
}

fn the_buttons_and_gestures_ask_the_window() {
    let acts = Acts::default();
    let rule = framed(mutable_state_of(Some(both_sides(false))), &acts);
    // The buttons: each its action, nothing else.
    button(&rule, "Minimize").perform_click();
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::Minimize, Offset::Zero)]);
    button(&rule, "Maximize").perform_click();
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::ToggleMaximize, Offset::Zero)]);
    rule.on_root().perform_mouse_input(|m| m.click_with(Offset::new(378.0, 20.0), PointerButton::Primary));
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::Close, Offset::Zero)]);
    for b in [WindowButton::Minimize, WindowButton::Maximize, WindowButton::Close] {
        assert_eq!(
            button_action(b),
            [WindowAction::Minimize, WindowAction::ToggleMaximize, WindowAction::Close][b as usize]
        );
    }
    // A click on the bar alone: nothing (once the double click's time is over).
    rule.on_root().perform_mouse_input(|m| m.click_with(Offset::new(150.0, 20.0), PointerButton::Primary));
    rule.main_clock().advance_time_by(500);
    rule.wait_for_idle();
    assert!(taken(&acts).is_empty());
    // A double click (the mouse's, a finger's): maximized, or restored.
    rule.on_root().perform_mouse_input(|m| m.double_click_with(Offset::new(150.0, 20.0), PointerButton::Primary));
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::ToggleMaximize, Offset::Zero)]);
    rule.main_clock().advance_time_by(500);
    rule.on_root().perform_touch_input(|t| t.double_click_with(Offset::new(120.0, 30.0), 100));
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::ToggleMaximize, Offset::Zero)]);
    rule.main_clock().advance_time_by(500);
    // A drag (the mouse's, a finger's): moved, from where it passed the slop.
    rule.on_root().perform_mouse_input(|m| {
        m.move_to(Offset::new(150.0, 20.0));
        m.press_button(PointerButton::Primary);
        m.move_to(Offset::new(190.0, 25.0));
        m.move_to(Offset::new(230.0, 25.0));
        m.release_button(PointerButton::Primary);
    });
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::Move, Offset::new(190.0, 25.0))]);
    rule.main_clock().advance_time_by(500);
    rule.on_root().perform_touch_input(|t| {
        t.down(Offset::new(100.0, 10.0));
        t.move_to(Offset::new(100.0, 35.0));
        t.up();
    });
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::Move, Offset::new(100.0, 35.0))]);
    rule.main_clock().advance_time_by(500);
    // The secondary button: the menu where it was pressed (and no double click of it).
    rule.on_root().perform_mouse_input(|m| m.click_with(Offset::new(140.0, 30.0), PointerButton::Secondary));
    rule.on_root().perform_mouse_input(|m| m.click_with(Offset::new(140.0, 30.0), PointerButton::Secondary));
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::Menu, Offset::new(140.0, 30.0)); 2]);
    rule.main_clock().advance_time_by(500);
    // Below the bar: the content's, not the window's.
    rule.on_root().perform_mouse_input(|m| m.double_click_with(Offset::new(150.0, 200.0), PointerButton::Primary));
    rule.on_root().perform_mouse_input(|m| m.click_with(Offset::new(150.0, 200.0), PointerButton::Secondary));
    rule.main_clock().advance_time_by(500);
    rule.wait_for_idle();
    assert!(taken(&acts).is_empty());
}

fn the_buttons_are_labelled_in_the_apps_language() {
    let acts = Acts::default();
    let rule = framed(mutable_state_of(Some(both_sides(false))), &acts);
    for label in ["Minimize", "Maximize"] {
        button(&rule, label).assert_has_click_action();
    }
    rule.on_all_nodes_with(has_content_description("Close", false, false).and(has_role(Role::Button)), false)
        .assert_count_equals(2);
    rule.host().set_strings(Strings::turkish());
    rule.wait_for_idle();
    button(&rule, "Simge durumuna küçült").assert_exists();
    button(&rule, "Ekranı kapla").assert_exists();
    rule.on_all_nodes_with(has_content_description("Kapat", false, false).and(has_role(Role::Button)), false)
        .assert_count_equals(2);
    button(&rule, "Minimize").assert_does_not_exist();
    let rule = framed(mutable_state_of(Some(both_sides(true))), &acts);
    rule.host().set_strings(Strings::turkish());
    rule.wait_for_idle();
    button(&rule, "Önceki boyutuna getir").assert_exists();
    assert!(taken(&acts).is_empty());
}

/// The colors drawn: the bar's (the rect across it), the buttons' (their circles), the icons', the title's.
fn drawn_colors(rule: &KompozTestRule) -> (Color, Vec<Color>, Vec<Color>, Color) {
    let d = rule.draw();
    let bar = d.rects.iter().zip(&d.rect_colors).find(|(r, _)| **r == rect(0.0, 0.0, 400.0, 40.0)).map(|(_, c)| *c);
    let circles: Vec<Color> = d
        .rects
        .iter()
        .zip(&d.rect_colors)
        .filter(|(r, _)| r.width() == 28.0 && r.height() == 28.0)
        .map(|(_, c)| *c)
        .collect();
    let title = d.texts.iter().zip(&d.colors).find(|(t, _)| t.as_str() == "Sayaç").map(|(_, c)| *c);
    (bar.expect("the bar's rect"), circles, d.vector_colors.clone(), title.expect("the title"))
}

/// Windows' layout: Minimize, Maximize, Close at the right.
fn windows_bar(maximized: bool) -> TitleBar {
    TitleBar {
        start: vec![],
        end: vec![WindowButton::Minimize, WindowButton::Maximize, WindowButton::Close],
        maximized,
        style: TitleBarStyle::Windows,
    }
}

fn windows_style_is_windows_caption() {
    let acts = Acts::default();
    let bar = mutable_state_of(Some(windows_bar(false)));
    let rule = framed(bar.clone(), &acts);
    // 32 dp across the top, the content below; the buttons 46 by 32 dp against the right edge, in Windows' order.
    assert_eq!(bounds(rule.on_node_with_tag("content")), rect(0.0, 32.0, 400.0, 768.0));
    assert_eq!(bounds(button(&rule, "Minimize")), rect(400.0 - 3.0 * 46.0, 0.0, 46.0, 32.0));
    assert_eq!(bounds(button(&rule, "Maximize")), rect(400.0 - 2.0 * 46.0, 0.0, 46.0, 32.0));
    assert_eq!(bounds(button(&rule, "Close")), rect(400.0 - 46.0, 0.0, 46.0, 32.0));
    // The title at the start, in the bar, clear of the buttons.
    let title = bounds(rule.on_node_with_text("Sayaç"));
    assert_eq!(title.left, 12.0);
    assert!(title.top >= 0.0 && title.bottom <= 32.0 && title.right <= 400.0 - 3.0 * 46.0, "{title:?}");
    // Where the platform tells Windows they are: each button's middle and edges, the caption between, the content.
    let w = windows_bar(false);
    for (label, b) in
        [("Minimize", WindowButton::Minimize), ("Maximize", WindowButton::Maximize), ("Close", WindowButton::Close)]
    {
        let r = bounds(button(&rule, label));
        for (x, y) in [(r.center().x, r.center().y), (r.left, r.top), (r.right - 0.5, r.bottom - 0.5)] {
            assert_eq!(caption_part(&w, 400, 1.0, x, y), Some(CaptionPart::Button(b)), "{label} at {x},{y}");
        }
    }
    assert_eq!(caption_part(&w, 400, 1.0, 100.0, 10.0), Some(CaptionPart::Caption));
    assert_eq!(caption_part(&w, 400, 1.0, 100.0, 32.0), None);
    // At 1.25 px a dp (Windows' 120 DPI): each rounded to px as laid out.
    rule.host().set_density(Density::new(1.25, 1.0));
    rule.wait_for_idle();
    let close = bounds(button(&rule, "Close"));
    assert_eq!(close, rect(400.0 - 58.0, 0.0, 58.0, 40.0));
    assert_eq!(caption_part(&w, 400, 1.25, close.left, 39.0), Some(CaptionPart::Button(WindowButton::Close)));
    assert_eq!(caption_part(&w, 400, 1.25, close.left - 1.0, 39.0), Some(CaptionPart::Button(WindowButton::Maximize)));
    rule.host().set_density(Density::new(1.0, 1.0));
    // Right to left: the same (Windows' caption isn't mirrored for an app that isn't).
    rule.host().set_layout_direction(LayoutDirection::Rtl);
    rule.wait_for_idle();
    assert_eq!(bounds(button(&rule, "Close")), rect(400.0 - 46.0, 0.0, 46.0, 32.0));
    // Maximized: Restore's glyph; the buttons ask the window.
    bar.set(Some(windows_bar(true)));
    rule.wait_for_idle();
    button(&rule, "Restore").perform_click();
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::ToggleMaximize, Offset::Zero)]);
    button(&rule, "Close").perform_click();
    rule.wait_for_idle();
    assert_eq!(taken(&acts), [(WindowAction::Close, Offset::Zero)]);
    assert_eq!(caption_button_icon(WindowButton::Maximize, true).name(), "Chrome.Restore");
    assert_eq!(caption_button_icon(WindowButton::Maximize, false).name(), "Chrome.Maximize");
    assert_eq!(caption_button_icon(WindowButton::Close, false).name(), "Chrome.Close");
    // A round bar is its caption all over (its buttons aren't the platform's to tell).
    assert_eq!(caption_part(&both_sides(false), 400, 1.0, 380.0, 20.0), Some(CaptionPart::Caption));
}

fn windows_buttons_fill_under_the_pointer() {
    let c = TitleBarColors::of(false, None);
    // Nothing until hovered; then a faint fill of the text's color, fainter pressed; Close red with a white glyph.
    assert_eq!(
        caption_button_colors(WindowButton::Minimize, c, true, false, false),
        (Color::Transparent, c.on_surface)
    );
    let (fill, glyph) = caption_button_colors(WindowButton::Maximize, c, true, true, false);
    assert!((fill.alpha() - 0.06).abs() < 0.005 && glyph == c.on_surface, "{fill:?}"); // (alpha kept in 8 bits)
    assert!((caption_button_colors(WindowButton::Maximize, c, true, true, true).0.alpha() - 0.04).abs() < 0.005);
    assert_eq!(
        caption_button_colors(WindowButton::Close, c, true, true, false),
        (Color::from_argb(0xFFC42B1C), Color::White)
    );
    assert_eq!(caption_button_colors(WindowButton::Close, c, false, false, false).1, c.on_surface_variant);
    // Drawn so: the pointer over Close fills it red.
    let acts = Acts::default();
    let rule = framed(mutable_state_of(Some(windows_bar(false))), &acts);
    let reds = |rule: &KompozTestRule| {
        let d = rule.draw();
        d.rect_colors.iter().filter(|c| **c == Color::from_argb(0xFFC42B1C)).count()
    };
    assert_eq!(reds(&rule), 0);
    rule.on_root().perform_mouse_input(|m| m.move_to(Offset::new(380.0, 16.0)));
    rule.wait_for_idle();
    assert_eq!(reds(&rule), 1);
    rule.on_root().perform_mouse_input(|m| m.move_to(Offset::new(380.0, 300.0)));
    rule.wait_for_idle();
    assert_eq!(reds(&rule), 0);
    assert!(taken(&acts).is_empty());
}

fn the_colors_are_the_systems() {
    // Material 3's baseline schemes without a palette.
    let light = TitleBarColors::of(false, None);
    assert_eq!(light.surface_container, Color::from_argb(0xFFF3EDF7));
    assert_eq!(light.surface_container_highest, Color::from_argb(0xFFE6E0E9));
    assert_eq!(light.on_surface, Color::from_argb(0xFF1D1B20));
    assert_eq!(light.on_surface_variant, Color::from_argb(0xFF49454F));
    let dark = TitleBarColors::of(true, None);
    assert_eq!(dark.surface_container, Color::from_argb(0xFF211F26));
    assert_eq!(dark.surface_container_highest, Color::from_argb(0xFF36343B));
    assert_eq!(dark.on_surface, Color::from_argb(0xFFE6E0E9));
    assert_eq!(dark.on_surface_variant, Color::from_argb(0xFFCAC4D0));
    // From a seed (the desktop's accent): the tones Compose's dynamic schemes give the roles.
    let palette = DynamicTonalPalette::from_seed(Color::from_argb(0xff3f51b5));
    let tone = |key: &[Color; 13], t: f32| palette_tone(key, t);
    let seeded_light = TitleBarColors::of(false, Some(&palette));
    assert_eq!(seeded_light.surface_container, tone(&palette.neutral1, 94.0));
    assert_eq!(seeded_light.surface_container_highest, tone(&palette.neutral1, 90.0));
    assert_eq!(seeded_light.surface_container_highest, palette.neutral1[3]); // (a tone the system gives)
    assert_eq!(seeded_light.on_surface, palette.neutral1[11]);
    assert_eq!(seeded_light.on_surface_variant, palette.neutral2[9]);
    let seeded_dark = TitleBarColors::of(true, Some(&palette));
    assert_eq!(seeded_dark.surface_container, tone(&palette.neutral1, 12.0));
    assert_eq!(seeded_dark.surface_container_highest, tone(&palette.neutral1, 22.0));
    assert_eq!(seeded_dark.on_surface, palette.neutral1[3]);
    assert_eq!(seeded_dark.on_surface_variant, palette.neutral2[4]);
    assert_ne!(seeded_light.surface_container, light.surface_container);
    assert!(seeded_dark.surface_container.luminance() < 0.05 && seeded_light.surface_container.luminance() > 0.8);
    // Drawn as the system's theme and palette say, the title dimmed while the window isn't focused.
    let acts = Acts::default();
    let rule = framed(mutable_state_of(Some(both_sides(false))), &acts);
    let check = |c: TitleBarColors, title: Color| {
        let (bar, circles, icons, drawn_title) = drawn_colors(&rule);
        assert_eq!(bar, c.surface_container);
        assert_eq!(circles, [c.surface_container_highest; 4]);
        assert_eq!(icons, [c.on_surface; 4]);
        assert_eq!(drawn_title, title);
    };
    check(light, light.on_surface);
    rule.host().set_system_dark_theme(true);
    rule.wait_for_idle();
    check(dark, dark.on_surface);
    rule.host().set_dynamic_tonal_palette(Some(palette));
    rule.wait_for_idle();
    check(seeded_dark, seeded_dark.on_surface);
    rule.host().set_system_dark_theme(false);
    rule.host().set_window_focused(false);
    rule.wait_for_idle();
    check(seeded_light, seeded_light.on_surface_variant);
}

/// (stage 19) A session that shows nothing: the system's controls aren't the test's.
struct QuietSession;

impl kompoz_media_session::PlatformMediaSession for QuietSession {
    fn update(&self, _: &kompoz_media_session::SessionState) {}
    fn start(&self, _: Rc<dyn Fn(kompoz_media_session::SessionCommand)>) {}
    fn release(&self) {}
}

/// (stage 19) The picture-in-picture window's frame over a content playing a playlist of the test engine's (bound to
/// a media session while `bound`), its parameters' actions `actions`, its controls shown by the mouse over it where
/// `hover`; what its controls ask, logged.
fn pip_framed(
    actions: Vec<kompoz_lifecycle::RemoteAction>,
    bound: MutableState<bool>,
    hover: bool,
    requests: &Rc<RefCell<Vec<PipRequest>>>,
) -> (KompozTestRule, Rc<kompoz_media_engine::test_engine::TestEngine>, MediaPlaybackState) {
    use kompoz_media_engine::{InitialPlayerState, MediaItem, create_media_playback_state};
    let engine = kompoz_media_engine::test_engine::TestEngine::new();
    engine.install();
    kompoz_media_session::set_platform_media_session_factory(Some(Rc::new(|| {
        Rc::new(QuietSession) as Rc<dyn kompoz_media_session::PlatformMediaSession>
    })));
    let made: Rc<RefCell<Option<MediaPlaybackState>>> = Rc::default();
    let log = requests.clone();
    let act: Rc<dyn Fn(PipRequest)> = Rc::new(move |r| log.borrow_mut().push(r));
    let params = kompoz_lifecycle::PictureInPictureParamsBuilder().set_actions(actions).build();
    let overlay = PipOverlay::of(&params);
    let window: WindowActions = Rc::new(|_, _| {});
    let content: Rc<dyn Content> = Rc::new(kompozable_lambda!(|| {
        Box(modifier = Modifier.fill_max_size().test_tag("content"));
    }));
    let m = made.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let playback = remember(create_media_playback_state);
        *m.borrow_mut() = Some(playback.clone());
        if bound.get() {
            kompoz_media_session::MediaSessionEffect(playback);
        }
        PipWindowFrame(
            None,
            "Video".to_string(),
            window.clone(),
            None,
            Some((overlay.clone(), act.clone())),
            content.clone(),
        );
    }));
    rule.wait_for_idle();
    let playback = made.borrow().clone().expect("composed");
    let items = vec![MediaItem::new("https://example.org/a.mp4"), MediaItem::new("https://example.org/b.mp4")];
    kompoz_runtime::named_args!(playback.set_playlist(
        items,
        start_index = 0,
        initializeplayer_state = InitialPlayerState::PAUSE
    ));
    rule.wait_for_idle();
    engine.last().ready(10_000, 0, 0);
    rule.wait_for_idle();
    // (the pointer over the window: its controls shown)
    if hover {
        rule.on_root().perform_mouse_input(|m| m.move_to(Offset::new(60.0, 60.0)));
    }
    rule.wait_for_idle();
    (rule, engine, playback)
}

/// The button labelled `label` clicked by the mouse (the pointer kept over the window: its controls stay shown).
fn pressed(rule: &KompozTestRule, label: &str) {
    button(rule, label).perform_mouse_input(|m| {
        let at = m.center();
        m.click_with(at, PointerButton::Primary);
    });
}

fn pip_finish(rule: KompozTestRule, playback: MediaPlaybackState) {
    playback.dispose();
    drop(rule);
    kompoz_media_session::set_platform_media_session_factory(None);
    kompoz_media_engine::set_playback_engine_factory(None);
}

fn pip_without_actions_shows_the_media_sessions_controls() {
    let requests: Rc<RefCell<Vec<PipRequest>>> = Rc::default();
    let bound = mutable_state_of(true);
    let (rule, _engine, playback) = pip_framed(Vec::new(), bound.clone(), true, &requests);
    button(&rule, "Expand").assert_exists();
    // Paused at the first of two items: play and next, no previous.
    button(&rule, "Play").assert_exists();
    button(&rule, "Pause").assert_does_not_exist();
    button(&rule, "Next").assert_exists();
    button(&rule, "Previous").assert_does_not_exist();
    // Play drives the session: it plays, the button pause now.
    pressed(&rule, "Play");
    rule.wait_for_idle();
    assert!(playback.is_playing());
    button(&rule, "Pause").assert_exists();
    button(&rule, "Play").assert_does_not_exist();
    // The playback paused elsewhere (the app's own button): play again.
    playback.pause();
    rule.wait_for_idle();
    button(&rule, "Play").assert_exists();
    // Next: the second item, previous now there and next gone.
    pressed(&rule, "Next");
    rule.wait_for_idle();
    assert_eq!(playback.current_index(), 1);
    button(&rule, "Previous").assert_exists();
    button(&rule, "Next").assert_does_not_exist();
    pressed(&rule, "Previous");
    rule.wait_for_idle();
    assert_eq!(playback.current_index(), 0);
    // In the app's language.
    rule.host().set_strings(Strings::turkish());
    rule.wait_for_idle();
    button(&rule, "Oynat").assert_exists();
    button(&rule, "Sonraki").assert_exists();
    rule.host().set_strings(Strings::english());
    // The session closed (its effect gone): no media controls.
    bound.set(false);
    rule.wait_for_idle();
    button(&rule, "Play").assert_does_not_exist();
    button(&rule, "Next").assert_does_not_exist();
    button(&rule, "Expand").assert_exists();
    assert!(requests.borrow().is_empty(), "the session's buttons ask nothing of the window");
    pip_finish(rule, playback);
}

fn pip_controls_answer_a_finger() {
    let requests: Rc<RefCell<Vec<PipRequest>>> = Rc::default();
    let (rule, _engine, playback) = pip_framed(Vec::new(), mutable_state_of(true), false, &requests);
    // (no pointer over it: hidden until a tap)
    button(&rule, "Play").assert_does_not_exist();
    rule.on_root().perform_touch_input(|t| t.click_with(Offset::new(60.0, 60.0)));
    rule.main_clock().advance_time_by(500);
    rule.wait_for_idle();
    button(&rule, "Play").perform_touch_input(|t| {
        let at = t.center();
        t.click_with(at);
    });
    rule.wait_for_idle();
    assert!(playback.is_playing());
    button(&rule, "Pause").assert_exists();
    pip_finish(rule, playback);
}

fn pip_actions_of_the_app_win_over_the_session() {
    let requests: Rc<RefCell<Vec<PipRequest>>> = Rc::default();
    let icon = kompoz_lifecycle::RemoteActionIcon::create_with_resource("android", "ic_media_ff");
    let action = kompoz_lifecycle::RemoteAction(icon, "İleri", "Forward", || {});
    let id = action.id();
    let (rule, _engine, playback) = pip_framed(vec![action], mutable_state_of(true), true, &requests);
    button(&rule, "Forward").assert_exists();
    button(&rule, "Play").assert_does_not_exist();
    button(&rule, "Next").assert_does_not_exist();
    pressed(&rule, "Forward");
    rule.wait_for_idle();
    assert_eq!(*requests.borrow(), [PipRequest::Action(id)]);
    assert!(!playback.is_playing());
    pip_finish(rule, playback);
}

fn main() {
    kompoz_runtime::set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("the_bar_is_above_the_content", the_bar_is_above_the_content),
        ("the_buttons_are_where_the_desktop_puts_them", the_buttons_are_where_the_desktop_puts_them),
        ("right_to_left_the_sides_are_mirrored", right_to_left_the_sides_are_mirrored),
        ("the_buttons_and_gestures_ask_the_window", the_buttons_and_gestures_ask_the_window),
        ("the_buttons_are_labelled_in_the_apps_language", the_buttons_are_labelled_in_the_apps_language),
        ("the_colors_are_the_systems", the_colors_are_the_systems),
        ("windows_style_is_windows_caption", windows_style_is_windows_caption),
        ("windows_buttons_fill_under_the_pointer", windows_buttons_fill_under_the_pointer),
        (
            "pip_without_actions_shows_the_media_sessions_controls",
            pip_without_actions_shows_the_media_sessions_controls,
        ),
        ("pip_actions_of_the_app_win_over_the_session", pip_actions_of_the_app_win_over_the_session),
        ("pip_controls_answer_a_finger", pip_controls_answer_a_finger),
    ];
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = 0;
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        let ok = std::panic::catch_unwind(test).is_ok();
        failed += usize::from(!ok);
        println!("{} {name}", if ok { "ok    " } else { "FAILED" });
    }
    if failed > 0 {
        std::process::exit(1);
    }
}
