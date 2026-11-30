//! colorpicker-compose's sliders ([`AlphaSlider`], [`BrightnessSlider`], [`SaturationSlider`], [`HueSlider`]) and
//! its [`AlphaTile`].

use crate::controller::{ColorChangeSource, ColorEnvelope, ColorPickerController, Data, SliderAttachment};
use crate::detail::to_hsv;
use crate::picker::ObserveColorChanges;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{
    Brush, Color, CornerRadius, Dp, DrawStyle, ImageBitmap, IntSize, Offset, Path, RoundRect, RoundedCornerShape, Size,
    Stroke, TileMode,
};
use kompoz_runtime::{DisposableEffect, kompozable, named_args, on_dispose, remember};
use kompoz_ui::Modifier;
use kompoz_ui::draw::{DrawScope, Paint};
use kompoz_ui::input::{PointerEventType, PointerInputScope};
use std::cell::Cell;
use std::rc::Rc;

/// Which way a slider goes (colorpicker-compose's `SliderOrientation`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SliderOrientation {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Alpha,
    Brightness,
    Saturation,
    Hue,
}

fn attachment(d: &Data, kind: Kind) -> Option<&SliderAttachment> {
    match kind {
        Kind::Alpha => Some(&d.alpha_sliders),
        Kind::Brightness => Some(&d.brightness_sliders),
        Kind::Saturation => Some(&d.saturation_sliders),
        Kind::Hue => None,
    }
}

/// A checkerboard of `tile` squares: odd ones (the top left one) and even ones.
fn draw_tiles(d: &mut DrawScope, size: Size, tile: f32, odd: Color, even: Color) {
    if tile <= 0.0 {
        return;
    }
    let mut y = 0;
    while y as f32 * tile < size.height {
        let mut x = 0;
        while x as f32 * tile < size.width {
            let at = Offset::new(x as f32 * tile, y as f32 * tile);
            let s = Size::new(tile.min(size.width - at.x), tile.min(size.height - at.y));
            named_args!(d.draw_rect(if (x + y) % 2 == 0 { odd } else { even }, top_left = at, size = s));
            x += 1;
        }
        y += 1;
    }
}

/// What a slider is given.
#[derive(Clone)]
struct SliderOptions {
    border_radius: Dp,
    border_size: Dp,
    border_color: Color,
    wheel_image_bitmap: Option<ImageBitmap>,
    wheel_radius: Dp,
    wheel_color: Color,
    wheel_alpha: f32,
    wheel_paint: Option<Paint>,
    tile_odd_color: Color,
    tile_even_color: Color,
    tile_size: Dp,
    initial_color: Option<Color>,
    orientation: SliderOrientation,
    on_color_changed: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    on_hue_changed: Option<Rc<dyn Fn(ColorChangeSource, f32)>>,
    on_start: Option<Rc<dyn Fn()>>,
    on_finish: Option<Rc<dyn Fn()>>,
}

/// colorpicker-compose's sliders, as one: the background (the alpha slider's tiles) and its border, the gradient of
/// what it sets over them, the thumb inset by the wheel's radius; a tap sets where it lands, a drag past the slop
/// follows the finger. The sliders that set a factor of the color hold it while they are there.
#[kompozable]
fn ColorSlider(kind: Kind, modifier: Modifier, controller: ColorPickerController, o: SliderOptions) {
    let vertical = o.orientation == SliderOrientation::Vertical;
    {
        let c = controller.clone();
        DisposableEffect(controller.clone(), move || {
            if let Some(a) = attachment(&c.data, kind) {
                c.data.on_attachment_changed(a.attach());
            }
            on_dispose(move || {
                let d = &c.data;
                let Some(a) = attachment(d, kind) else { return };
                if !a.detach() {
                    return;
                }
                match kind {
                    Kind::Alpha => d.alpha.set(1.0),
                    Kind::Brightness => d.brightness.set(to_hsv(d.pure_selected_color.peek())[2]),
                    Kind::Saturation => d.saturation.set(to_hsv(d.pure_selected_color.peek())[1]),
                    Kind::Hue => {}
                }
                d.on_attachment_changed(true);
            })
        });
    }
    if kind != Kind::Hue {
        ObserveColorChanges(controller.clone(), o.on_color_changed.clone());
    }
    let initialized = remember(|| Rc::new(Cell::new(false)));
    let density = kompoz_ui::platform::LocalDensity.current().density;
    let wheel_paint = o.wheel_paint.clone().unwrap_or_else(|| Paint {
        color: named_args!(o.wheel_color.copy(alpha = o.wheel_alpha * o.wheel_color.alpha())),
        ..Paint::default()
    });
    let thumb_inset = match &o.wheel_image_bitmap {
        Some(b) => (if vertical { b.height() } else { b.width() }) as f32 * 0.5,
        None => o.wheel_radius.0 * density,
    };
    let get_value = move |d: &Data| match kind {
        Kind::Alpha => d.alpha.get(),
        Kind::Brightness => d.brightness.get(),
        Kind::Saturation => d.saturation.get(),
        Kind::Hue => to_hsv(d.pure_selected_color.get())[0] / 360.0,
    };
    let set_value = move |c: &ColorPickerController, v: f32, from_user: bool, source: ColorChangeSource| match kind {
        Kind::Alpha => kompoz_runtime::named_args!(c.set_alpha(v, from_user, source = source)),
        Kind::Brightness => kompoz_runtime::named_args!(c.set_brightness(v, from_user, source = source)),
        Kind::Saturation => kompoz_runtime::named_args!(c.set_saturation(v, from_user, source = source)),
        Kind::Hue => kompoz_runtime::named_args!(c.set_hue(v, from_user, source = source)),
    };
    let compute_initial = move |c: Color| match kind {
        Kind::Alpha => c.alpha(),
        Kind::Brightness => c.red().max(c.green()).max(c.blue()),
        Kind::Saturation => to_hsv(c)[1],
        Kind::Hue => to_hsv(c)[0] / 360.0,
    };
    let gradient = move |d: &Data| -> Vec<Color> {
        let pure = d.pure_selected_color.get();
        let [h, s, _] = to_hsv(pure);
        match kind {
            Kind::Alpha => vec![named_args!(pure.copy(alpha = 0.0)), named_args!(pure.copy(alpha = 1.0))],
            Kind::Brightness => vec![
                Color::Black,
                Color::hsv(h, if d.saturation_sliders.is_attached() { d.saturation.get() } else { s }, 1.0, 1.0),
            ],
            Kind::Saturation => {
                let value = if d.brightness_sliders.is_attached() { d.brightness.get() } else { 1.0 };
                vec![Color::hsv(h, 0.0, value, 1.0), Color::hsv(h, 1.0, value, 1.0)]
            }
            Kind::Hue => {
                vec![Color::Red, Color::Yellow, Color::Green, Color::Cyan, Color::Blue, Color::Magenta, Color::Red]
            }
        }
    };
    let travel_of = move |size: Size| ((if vertical { size.height } else { size.width }) - 2.0 * thumb_inset).max(1.0);
    let set_at = {
        let (c, on_hue) = (controller.clone(), o.on_hue_changed.clone());
        Rc::new(move |point: f32, size: IntSize, source: ColorChangeSource| {
            if size.width == 0 || size.height == 0 {
                return;
            }
            let size = Size::new(size.width as f32, size.height as f32);
            let fraction = (point - thumb_inset) / travel_of(size);
            let position = (if vertical { 1.0 - fraction } else { fraction }).clamp(0.0, 1.0);
            set_value(&c, position, true, source);
            if let Some(f) = &on_hue {
                f(source, position);
            }
        })
    };
    let on_size = {
        let (c, init, initial_color) = (controller.clone(), initialized.clone(), o.initial_color);
        move |size: IntSize| {
            let Some(color) = initial_color else { return };
            if size.width == 0 || size.height == 0 || init.get() {
                return;
            }
            init.set(true);
            set_value(&c, compute_initial(color), false, ColorChangeSource::Programmatic);
        }
    };
    let gesture = {
        let (set_at, start, finish) = (set_at.clone(), o.on_start.clone(), o.on_finish.clone());
        move |scope: PointerInputScope| {
            let (set_at, start, finish) = (set_at.clone(), start.clone(), finish.clone());
            async move {
                let slop = scope.view_configuration().touch_slop;
                scope
                    .await_each_gesture(move |s| {
                        let (set_at, start, finish) = (set_at.clone(), start.clone(), finish.clone());
                        async move {
                            let along = |p: Offset| if vertical { p.y } else { p.x };
                            let down = s.await_pointer_event().await;
                            if down.r#type != PointerEventType::Press {
                                return;
                            }
                            let from = along(down.changes[0].position);
                            let mut dragging = false;
                            loop {
                                let e = s.await_pointer_event().await;
                                let Some(change) = e.changes.first() else { break };
                                let at = along(change.position);
                                match e.r#type {
                                    PointerEventType::Move => {
                                        if !dragging && (at - from).abs() > slop && !change.is_consumed() {
                                            dragging = true;
                                            if let Some(f) = &start {
                                                f();
                                            }
                                        }
                                        if dragging {
                                            change.consume();
                                            set_at(at, s.size(), ColorChangeSource::Drag);
                                        }
                                    }
                                    PointerEventType::Release => {
                                        if dragging {
                                            if let Some(f) = &finish {
                                                f();
                                            }
                                        } else if !change.is_consumed() {
                                            set_at(at, s.size(), ColorChangeSource::Tap);
                                        }
                                        break;
                                    }
                                    PointerEventType::Press => {}
                                    _ if !change.pressed => {
                                        if dragging && let Some(f) = &finish {
                                            f();
                                        }
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    })
                    .await
            }
        }
    };
    let m = modifier
        .then(if vertical { Modifier.fill_max_height() } else { Modifier.fill_max_width() })
        .clip(RoundedCornerShape(o.border_radius))
        .on_size_changed(on_size)
        .pointer_input((controller.clone(), o.orientation), gesture);
    let c = controller.clone();
    Canvas(m, move |d: &mut DrawScope| {
        let data = &c.data;
        let size = d.size();
        if size.width == 0.0 || size.height == 0.0 {
            return;
        }
        let px = d.density().density;
        let radius = o.border_radius.0 * px;
        if kind == Kind::Alpha {
            let mut rounded = Path::new();
            rounded.add_round_rect(
                &RoundRect::from_rect_radius(
                    kompoz_graphics::Rect::new(0.0, 0.0, size.width, size.height),
                    CornerRadius::new(radius, radius),
                ),
                kompoz_graphics::PathDirection::CounterClockwise,
            );
            named_args!(d.clip_path(
                &rounded,
                block = |inner| draw_tiles(inner, size, o.tile_size.0 * px, o.tile_odd_color, o.tile_even_color)
            ));
        }
        named_args!(d.draw_round_rect(
            o.border_color,
            corner_radius = CornerRadius::new(radius, radius),
            style = DrawStyle::Stroke(Stroke(width = o.border_size.0 * px)),
        ));
        let (from, to) = if vertical {
            (Offset::new(size.width / 2.0, size.height), Offset::new(size.width / 2.0, 0.0))
        } else {
            (Offset::new(0.0, size.height / 2.0), Offset::new(size.width, size.height / 2.0))
        };
        named_args!(d.draw_round_rect(
            Brush::linear_gradient(&gradient(data), from, to, TileMode::Clamp),
            corner_radius = CornerRadius::new(radius, radius),
        ));
        let fraction = get_value(data).clamp(0.0, 1.0);
        let along = thumb_inset + (if vertical { 1.0 - fraction } else { fraction }) * travel_of(size);
        let thumb = if vertical { Offset::new(size.width / 2.0, along) } else { Offset::new(along, size.height / 2.0) };
        match &o.wheel_image_bitmap {
            Some(wheel) => {
                let at = Offset::new(thumb.x - wheel.width() as f32 / 2.0, thumb.y - wheel.height() as f32 / 2.0);
                named_args!(d.draw_image(wheel, top_left = at));
            }
            None => named_args!(d.draw_circle(wheel_paint.color, radius = o.wheel_radius.0 * px, center = thumb)),
        }
    });
}

/// The brightness of the controller's color, from black (colorpicker-compose's `BrightnessSlider`).
///
/// Kotlin: `BrightnessSlider(modifier: Modifier = Modifier, controller: ColorPickerController, borderRadius: Dp = 6.dp, borderSize: Dp = 5.dp, borderColor: Color = Color.LightGray, wheelImageBitmap: ImageBitmap? = null, wheelRadius: Dp = 12.dp, wheelColor: Color = Color.White, wheelAlpha: Float = 1.0f, wheelPaint: Paint? = null, initialColor: Color? = null, orientation: SliderOrientation = SliderOrientation.Horizontal, onColorChanged: ((colorEnvelope: ColorEnvelope) -> Unit)? = null, onStart: (() -> Unit)? = null, onFinish: (() -> Unit)? = null)`
#[kompozable]
pub fn BrightnessSlider(
    #[default(Modifier)] modifier: Modifier,
    controller: ColorPickerController,
    #[default(Dp(6.0))] border_radius: Dp,
    #[default(Dp(5.0))] border_size: Dp,
    #[default(Color::LightGray)] border_color: Color,
    #[default(None)] wheel_image_bitmap: Option<ImageBitmap>,
    #[default(Dp(12.0))] wheel_radius: Dp,
    #[default(Color::White)] wheel_color: Color,
    #[default(1.0)] wheel_alpha: f32,
    #[default(None)] wheel_paint: Option<Paint>,
    #[default(None)] initial_color: Option<Color>,
    #[default(SliderOrientation::Horizontal)] orientation: SliderOrientation,
    #[default(None)] on_color_changed: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    #[default(None)] on_start: Option<Rc<dyn Fn()>>,
    #[default(None)] on_finish: Option<Rc<dyn Fn()>>,
) {
    let o = SliderOptions {
        border_radius,
        border_size,
        border_color,
        wheel_image_bitmap,
        wheel_radius,
        wheel_color,
        wheel_alpha,
        wheel_paint,
        tile_odd_color: Color::from_argb(0xFFFFFFFF),
        tile_even_color: Color::from_argb(0xFFCBCBCB),
        tile_size: Dp(12.0),
        initial_color,
        orientation,
        on_color_changed,
        on_hue_changed: None,
        on_start,
        on_finish,
    };
    ColorSlider(Kind::Brightness, modifier, controller, o);
}

/// The saturation of the controller's color, from gray (colorpicker-compose's `SaturationSlider`).
///
/// Kotlin: `SaturationSlider(modifier: Modifier = Modifier, controller: ColorPickerController, borderRadius: Dp = 6.dp, borderSize: Dp = 5.dp, borderColor: Color = Color.LightGray, wheelImageBitmap: ImageBitmap? = null, wheelRadius: Dp = 12.dp, wheelColor: Color = Color.White, wheelAlpha: Float = 1.0f, wheelPaint: Paint? = null, initialColor: Color? = null, orientation: SliderOrientation = SliderOrientation.Horizontal, onColorChanged: ((colorEnvelope: ColorEnvelope) -> Unit)? = null, onStart: (() -> Unit)? = null, onFinish: (() -> Unit)? = null)`
#[kompozable]
pub fn SaturationSlider(
    #[default(Modifier)] modifier: Modifier,
    controller: ColorPickerController,
    #[default(Dp(6.0))] border_radius: Dp,
    #[default(Dp(5.0))] border_size: Dp,
    #[default(Color::LightGray)] border_color: Color,
    #[default(None)] wheel_image_bitmap: Option<ImageBitmap>,
    #[default(Dp(12.0))] wheel_radius: Dp,
    #[default(Color::White)] wheel_color: Color,
    #[default(1.0)] wheel_alpha: f32,
    #[default(None)] wheel_paint: Option<Paint>,
    #[default(None)] initial_color: Option<Color>,
    #[default(SliderOrientation::Horizontal)] orientation: SliderOrientation,
    #[default(None)] on_color_changed: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    #[default(None)] on_start: Option<Rc<dyn Fn()>>,
    #[default(None)] on_finish: Option<Rc<dyn Fn()>>,
) {
    let o = SliderOptions {
        border_radius,
        border_size,
        border_color,
        wheel_image_bitmap,
        wheel_radius,
        wheel_color,
        wheel_alpha,
        wheel_paint,
        tile_odd_color: Color::from_argb(0xFFFFFFFF),
        tile_even_color: Color::from_argb(0xFFCBCBCB),
        tile_size: Dp(12.0),
        initial_color,
        orientation,
        on_color_changed,
        on_hue_changed: None,
        on_start,
        on_finish,
    };
    ColorSlider(Kind::Saturation, modifier, controller, o);
}

/// The alpha of the controller's color, over a checkerboard of `tile_size` squares (colorpicker-compose's
/// `AlphaSlider`).
///
/// Kotlin: `AlphaSlider(modifier: Modifier = Modifier, controller: ColorPickerController, borderRadius: Dp = 6.dp, borderSize: Dp = 5.dp, borderColor: Color = Color.LightGray, wheelImageBitmap: ImageBitmap? = null, wheelRadius: Dp = 12.dp, wheelColor: Color = Color.White, wheelAlpha: Float = 1.0f, wheelPaint: Paint? = null, tileOddColor: Color = Color(0xFFFFFFFF), tileEvenColor: Color = Color(0xFFCBCBCB), tileSize: Dp = 12.dp, initialColor: Color? = null, orientation: SliderOrientation = SliderOrientation.Horizontal, onColorChanged: ((colorEnvelope: ColorEnvelope) -> Unit)? = null, onStart: (() -> Unit)? = null, onFinish: (() -> Unit)? = null)`
#[kompozable]
pub fn AlphaSlider(
    #[default(Modifier)] modifier: Modifier,
    controller: ColorPickerController,
    #[default(Dp(6.0))] border_radius: Dp,
    #[default(Dp(5.0))] border_size: Dp,
    #[default(Color::LightGray)] border_color: Color,
    #[default(None)] wheel_image_bitmap: Option<ImageBitmap>,
    #[default(Dp(12.0))] wheel_radius: Dp,
    #[default(Color::White)] wheel_color: Color,
    #[default(1.0)] wheel_alpha: f32,
    #[default(None)] wheel_paint: Option<Paint>,
    #[default(Color::from_argb(0xFFFFFFFF))] tile_odd_color: Color,
    #[default(Color::from_argb(0xFFCBCBCB))] tile_even_color: Color,
    #[default(Dp(12.0))] tile_size: Dp,
    #[default(None)] initial_color: Option<Color>,
    #[default(SliderOrientation::Horizontal)] orientation: SliderOrientation,
    #[default(None)] on_color_changed: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    #[default(None)] on_start: Option<Rc<dyn Fn()>>,
    #[default(None)] on_finish: Option<Rc<dyn Fn()>>,
) {
    let o = SliderOptions {
        border_radius,
        border_size,
        border_color,
        wheel_image_bitmap,
        wheel_radius,
        wheel_color,
        wheel_alpha,
        wheel_paint,
        tile_odd_color,
        tile_even_color,
        tile_size,
        initial_color,
        orientation,
        on_color_changed,
        on_hue_changed: None,
        on_start,
        on_finish,
    };
    ColorSlider(Kind::Alpha, modifier, controller, o);
}

/// The hue, red round to red (colorpicker-compose's `HueSlider`): its `on_color_changed` is told where it was set
/// (0..1) and how.
///
/// Kotlin: `HueSlider(modifier: Modifier = Modifier, controller: ColorPickerController, borderRadius: Dp = 6.dp, borderSize: Dp = 5.dp, borderColor: Color = Color.LightGray, wheelImageBitmap: ImageBitmap? = null, wheelRadius: Dp = 12.dp, wheelColor: Color = Color.White, wheelAlpha: Float = 1.0f, wheelPaint: Paint? = null, initialColor: Color? = null, orientation: SliderOrientation = SliderOrientation.Horizontal, onColorChanged: ((source: ColorChangeSource, hue: Float) -> Unit)? = null, onStart: (() -> Unit)? = null, onFinish: (() -> Unit)? = null)`
#[kompozable]
pub fn HueSlider(
    #[default(Modifier)] modifier: Modifier,
    controller: ColorPickerController,
    #[default(Dp(6.0))] border_radius: Dp,
    #[default(Dp(5.0))] border_size: Dp,
    #[default(Color::LightGray)] border_color: Color,
    #[default(None)] wheel_image_bitmap: Option<ImageBitmap>,
    #[default(Dp(12.0))] wheel_radius: Dp,
    #[default(Color::White)] wheel_color: Color,
    #[default(1.0)] wheel_alpha: f32,
    #[default(None)] wheel_paint: Option<Paint>,
    #[default(None)] initial_color: Option<Color>,
    #[default(SliderOrientation::Horizontal)] orientation: SliderOrientation,
    #[default(None)] on_color_changed: Option<Rc<dyn Fn(ColorChangeSource, f32)>>,
    #[default(None)] on_start: Option<Rc<dyn Fn()>>,
    #[default(None)] on_finish: Option<Rc<dyn Fn()>>,
) {
    let o = SliderOptions {
        border_radius,
        border_size,
        border_color,
        wheel_image_bitmap,
        wheel_radius,
        wheel_color,
        wheel_alpha,
        wheel_paint,
        tile_odd_color: Color::from_argb(0xFFFFFFFF),
        tile_even_color: Color::from_argb(0xFFCBCBCB),
        tile_size: Dp(12.0),
        initial_color,
        orientation,
        on_color_changed: None,
        on_hue_changed: on_color_changed,
        on_start,
        on_finish,
    };
    ColorSlider(Kind::Hue, modifier, controller, o);
}

/// The controller's color (or `selected_color`) over a checkerboard, its alpha showing (colorpicker-compose's
/// `AlphaTile`). It fills the size it is given.
///
/// Kotlin: `AlphaTile(modifier: Modifier, controller: ColorPickerController? = null, selectedColor: Color = Color.Transparent, tileOddColor: Color = Color(0xFFFFFFFF), tileEvenColor: Color = Color(0xFFCBCBCB), tileSize: Dp = 12.dp)`
#[kompozable]
pub fn AlphaTile(
    modifier: Modifier,
    #[default(None)] controller: Option<ColorPickerController>,
    #[default(Color::Transparent)] selected_color: Color,
    #[default(Color::from_argb(0xFFFFFFFF))] tile_odd_color: Color,
    #[default(Color::from_argb(0xFFCBCBCB))] tile_even_color: Color,
    #[default(Dp(12.0))] tile_size: Dp,
) {
    Canvas(modifier.fill_max_size(), move |d: &mut DrawScope| {
        let size = d.size();
        let tile = tile_size.0 * d.density().density;
        draw_tiles(d, size, tile, tile_odd_color, tile_even_color);
        let color = controller.as_ref().map_or(selected_color, |c| c.data.selected_color.get());
        named_args!(d.draw_rect(color, size = size));
    });
}
