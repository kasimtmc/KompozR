//! colorpicker-compose's pickers: [`HsvColorPicker`] (an HSV wheel) and [`ImageColorPicker`] (a palette image), on
//! its `ColorPicker`.

use crate::controller::{
    ColorChangeSource, ColorEnvelope, ColorPickerController, CoordToColor, angle_to_hue, from_angle, hsv_to_coord,
};
use crate::detail::{hex_code, to_hsv};
use kompoz_coroutines::LaunchedEffect;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Brush, Color, ImageBitmap, IntOffset, IntSize, Offset, Size, TileMode};
use kompoz_runtime::{
    DisposableEffect, SideEffect, kompozable, named_args, on_dispose, remember, remember_updated_state,
};
use kompoz_ui::Modifier;
use kompoz_ui::draw::{DrawScope, Painter};
use kompoz_ui::input::{PointerEventType, PointerInputScope};
use std::cell::Cell;
use std::rc::Rc;

/// How a palette image fills an [`ImageColorPicker`] (colorpicker-compose's `PaletteContentScale`): all of it
/// (`FIT`) or all of the picker (`CROP`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PaletteContentScale {
    #[default]
    FIT,
    CROP,
}

/// colorpicker-compose's `ObserveColorChanges`: the controller's color flow (debounced as it says) to the callback,
/// while composed.
#[kompozable]
pub(crate) fn ObserveColorChanges(
    controller: ColorPickerController,
    on_color_changed: Option<Rc<dyn Fn(&ColorEnvelope)>>,
) {
    let callback = remember_updated_state!(on_color_changed);
    let debounce = controller.debounce_duration();
    let c = controller.clone();
    LaunchedEffect((controller, debounce), async move {
        let callback = callback.clone();
        c.get_color_flow(debounce.unwrap_or(0))
            .collect(move |e: ColorEnvelope| {
                if let Some(f) = callback.get() {
                    f(&e);
                }
            })
            .await
    });
}

/// What a picker is given besides its palette.
#[derive(Clone, Default)]
pub(crate) struct PickerOptions {
    pub wheel_image_bitmap: Option<ImageBitmap>,
    pub draw_on_pos_selected: Option<Rc<dyn Fn(&mut DrawScope)>>,
    pub draw_default_wheel_indicator: Option<bool>,
    pub on_color_changed: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    pub on_color_picking_finished: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    pub on_start: Option<Rc<dyn Fn()>>,
    pub on_finish: Option<Rc<dyn Fn()>>,
}

/// colorpicker-compose's `ColorPicker`: the palette drawn (clipped), the selector over it; a tap picks where it lands,
/// a drag follows the finger (one handler for its two detectors: a drag past the slop isn't a tap).
#[kompozable]
fn ColorPicker(
    modifier: Modifier,
    controller: ColorPickerController,
    o: PickerOptions,
    size_changed: Rc<dyn Fn(Size)>,
    setup: Rc<dyn Fn()>,
    draw: Rc<dyn Fn(&mut DrawScope, Size)>,
) {
    let initialized = remember(|| Rc::new(Cell::new(false)));
    {
        let (c, wheel) = (controller.clone(), o.wheel_image_bitmap.clone());
        SideEffect(move || c.set_wheel_bitmap(wheel));
    }
    ObserveColorChanges(controller.clone(), o.on_color_changed.clone());
    {
        let c = controller.clone();
        DisposableEffect(controller.clone(), move || {
            on_dispose(move || {
                c.set_wheel_bitmap(None);
                c.data.palette_bitmap.set(None);
            })
        });
    }
    let draw_default =
        o.draw_default_wheel_indicator.unwrap_or(o.wheel_image_bitmap.is_none() && o.draw_on_pos_selected.is_none());
    let envelope = {
        let c = controller.clone();
        move |source: ColorChangeSource| {
            let color = c.data.selected_color.peek();
            ColorEnvelope { color, hex_code: hex_code(color), from_user: true, source }
        }
    };
    let on_size = {
        let (c, init) = (controller.clone(), initialized.clone());
        move |s: IntSize| {
            if s.width == 0 || s.height == 0 {
                return;
            }
            let size = Size::new(s.width as f32, s.height as f32);
            size_changed(size);
            c.data.set_canvas_size(size);
            if !init.get() {
                init.set(true);
                setup();
            }
        }
    };
    let gesture = {
        let (c, finished, start, finish) =
            (controller.clone(), o.on_color_picking_finished.clone(), o.on_start.clone(), o.on_finish.clone());
        move |scope: PointerInputScope| {
            let (c, finished, start, finish, envelope) =
                (c.clone(), finished.clone(), start.clone(), finish.clone(), envelope.clone());
            async move {
                let slop = scope.view_configuration().touch_slop;
                scope
                    .await_each_gesture(move |s| {
                        let (c, finished, start, finish, envelope) =
                            (c.clone(), finished.clone(), start.clone(), finish.clone(), envelope.clone());
                        async move {
                            let down = s.await_pointer_event().await;
                            if down.r#type != PointerEventType::Press {
                                return;
                            }
                            let from = down.changes[0].position;
                            let mut dragging = false;
                            loop {
                                let e = s.await_pointer_event().await;
                                let Some(change) = e.changes.first() else { break };
                                match e.r#type {
                                    PointerEventType::Move => {
                                        let p = change.position;
                                        if !dragging && (p - from).get_distance() > slop && !change.is_consumed() {
                                            dragging = true;
                                            if let Some(f) = &start {
                                                f();
                                            }
                                        }
                                        if dragging {
                                            change.consume();
                                            kompoz_runtime::named_args!(c.select_by_coordinate(
                                                p,
                                                true,
                                                source = ColorChangeSource::Drag
                                            ));
                                        }
                                    }
                                    PointerEventType::Release => {
                                        if dragging {
                                            if let Some(f) = &finish {
                                                f();
                                            }
                                            if let Some(f) = &finished {
                                                f(&envelope(ColorChangeSource::Drag));
                                            }
                                        } else if !change.is_consumed() {
                                            kompoz_runtime::named_args!(c.select_by_coordinate(
                                                change.position,
                                                true,
                                                source = ColorChangeSource::Tap
                                            ));
                                            if let Some(f) = &finished {
                                                f(&envelope(ColorChangeSource::Tap));
                                            }
                                        }
                                        break;
                                    }
                                    PointerEventType::Press => {}
                                    _ if !change.pressed => {
                                        // (cancelled)
                                        if dragging {
                                            if let Some(f) = &finish {
                                                f();
                                            }
                                            if let Some(f) = &finished {
                                                f(&envelope(ColorChangeSource::Drag));
                                            }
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
    let m = modifier.on_size_changed(on_size).pointer_input(controller.clone(), gesture);
    let (c, draw_on_pos) = (controller.clone(), o.draw_on_pos_selected.clone());
    Canvas(m, move |d: &mut DrawScope| {
        let data = &c.data;
        data.revise_tick.get();
        let size = d.size();
        named_args!(d.clip_rect(block = |inner| draw(inner, size)));
        let point = data.selected_point.get();
        if let Some(wheel) = data.wheel_bitmap.get() {
            let at = Offset::new(point.x - wheel.width() as f32 / 2.0, point.y - wheel.height() as f32 / 2.0);
            named_args!(d.draw_image(&wheel, top_left = at));
        }
        if draw_default {
            let radius = data.wheel_radius.get().0 * d.density().density;
            named_args!(d.draw_circle(data.wheel_paint.get().color, radius = radius, center = point));
        }
        if let Some(f) = &draw_on_pos {
            f(d);
        }
    });
}

/// The HSV wheel (colorpicker-compose's `HsvColorPicker`): the hue around it (a sweep from red at 3 o'clock,
/// clockwise: magenta, blue, cyan, green, yellow), the saturation out from its middle, at full brightness (a
/// [`BrightnessSlider`](crate::BrightnessSlider) lowers it); `initial_color` picked first. It fills the size it is
/// given.
///
/// Kotlin: `HsvColorPicker(modifier: Modifier, controller: ColorPickerController, wheelImageBitmap: ImageBitmap? = null, drawOnPosSelected: (DrawScope.() -> Unit)? = null, drawDefaultWheelIndicator: Boolean = wheelImageBitmap == null && drawOnPosSelected == null, onColorChanged: ((colorEnvelope: ColorEnvelope) -> Unit)? = null, onColorPickingFinished: ((colorEnvelope: ColorEnvelope) -> Unit)? = null, onStart: (() -> Unit)? = null, onFinish: (() -> Unit)? = null, initialColor: Color? = null)`
#[kompozable]
pub fn HsvColorPicker(
    modifier: Modifier,
    controller: ColorPickerController,
    #[default(None)] wheel_image_bitmap: Option<ImageBitmap>,
    #[default(None)] draw_on_pos_selected: Option<Rc<dyn Fn(&mut DrawScope)>>,
    #[default(None)] draw_default_wheel_indicator: Option<bool>,
    #[default(None)] on_color_changed: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    #[default(None)] on_color_picking_finished: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    #[default(None)] on_start: Option<Rc<dyn Fn()>>,
    #[default(None)] on_finish: Option<Rc<dyn Fn()>>,
    #[default(None)] initial_color: Option<Color>,
) {
    // (the radius and the center)
    let geometry = remember(|| Rc::new(Cell::new((0.0f32, Offset::Zero))));
    let o = PickerOptions {
        wheel_image_bitmap,
        draw_on_pos_selected,
        draw_default_wheel_indicator,
        on_color_changed,
        on_color_picking_finished,
        on_start,
        on_finish,
    };
    let size_changed: Rc<dyn Fn(Size)> = {
        let g = geometry.clone();
        Rc::new(move |size: Size| {
            g.set((size.width.min(size.height) / 2.0, Offset::new(size.width / 2.0, size.height / 2.0)))
        })
    };
    let setup: Rc<dyn Fn()> = {
        let (c, g) = (controller.clone(), geometry.clone());
        Rc::new(move || {
            let center = g.get().1;
            let initial = match initial_color {
                Some(color) => {
                    let [h, s, _] = to_hsv(color);
                    hsv_to_coord(h, s, center)
                }
                None => center,
            };
            let g = g.clone();
            let coord: CoordToColor = Rc::new(move |point: Offset| {
                let (radius, center) = g.get();
                let v = point - center;
                let angle = v.y.atan2(v.x);
                let hue = angle_to_hue(angle);
                let mut sat = (v.x.hypot(v.y) / radius).min(1.0);
                if !sat.is_finite() {
                    sat = 0.0;
                }
                Some((Color::hsv(hue, sat, 1.0, 1.0), from_angle(angle, sat * radius) + center))
            });
            c.setup(initial, coord);
            if let Some(color) = initial_color {
                c.select_by_color(color, false);
            }
        })
    };
    let draw: Rc<dyn Fn(&mut DrawScope, Size)> = Rc::new(|d: &mut DrawScope, size: Size| {
        let center = Offset::new(size.width / 2.0, size.height / 2.0);
        let radius = size.width.min(size.height) / 2.0;
        let sweep = Brush::sweep_gradient_stops(
            &[
                (0.000, Color::Red),
                (0.166, Color::Magenta),
                (0.333, Color::Blue),
                (0.499, Color::Cyan),
                (0.666, Color::Green),
                (0.833, Color::Yellow),
                (0.999, Color::Red),
            ],
            center,
        );
        named_args!(d.draw_circle(sweep, radius = radius, center = center));
        let white = Brush::radial_gradient(
            &[Color::from_argb(0xFFFFFFFF), Color::from_argb(0x00FFFFFF)],
            center,
            radius,
            TileMode::Clamp,
        );
        named_args!(d.draw_circle(white, radius = radius, center = center));
    });
    ColorPicker(modifier.fill_max_size(), controller, o, size_changed, setup, draw);
}

/// A palette image's pixels to pick from (colorpicker-compose's `ImageColorPicker`): the image fit or cropped
/// (`palette_content_scale`), its pixel under the point (transparent ones aren't picked). `preview_image_painter` is
/// what the original shows in previews; kept, unused here.
///
/// Kotlin: `ImageColorPicker(modifier: Modifier, controller: ColorPickerController, paletteImageBitmap: ImageBitmap, wheelImageBitmap: ImageBitmap? = null, drawOnPosSelected: (DrawScope.() -> Unit)? = null, drawDefaultWheelIndicator: Boolean = wheelImageBitmap == null && drawOnPosSelected == null, paletteContentScale: PaletteContentScale = PaletteContentScale.FIT, previewImagePainter: Painter? = null, onColorChanged: ((colorEnvelope: ColorEnvelope) -> Unit)? = null, onColorPickingFinished: ((colorEnvelope: ColorEnvelope) -> Unit)? = null, onStart: (() -> Unit)? = null, onFinish: (() -> Unit)? = null)`
#[kompozable]
pub fn ImageColorPicker(
    modifier: Modifier,
    controller: ColorPickerController,
    palette_image_bitmap: ImageBitmap,
    #[default(None)] wheel_image_bitmap: Option<ImageBitmap>,
    #[default(None)] draw_on_pos_selected: Option<Rc<dyn Fn(&mut DrawScope)>>,
    #[default(None)] draw_default_wheel_indicator: Option<bool>,
    #[default(PaletteContentScale::FIT)] palette_content_scale: PaletteContentScale,
    #[default(None)] preview_image_painter: Option<Rc<dyn Painter>>,
    #[default(None)] on_color_changed: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    #[default(None)] on_color_picking_finished: Option<Rc<dyn Fn(&ColorEnvelope)>>,
    #[default(None)] on_start: Option<Rc<dyn Fn()>>,
    #[default(None)] on_finish: Option<Rc<dyn Fn()>>,
) {
    let _ = preview_image_painter;
    let image = controller.palette_bitmap().unwrap_or(palette_image_bitmap);
    // (the scale and the offset)
    let metrics = remember(|| Rc::new(Cell::new((1.0f32, Offset::Zero))));
    let pixels = Rc::new(named_args!(image.to_pixel_map()));
    let (width, height) = (image.width(), image.height());
    let palette_color_at: CoordToColor = {
        let mt = metrics.clone();
        Rc::new(move |point: Offset| {
            let (scale, offset) = mt.get();
            let orig = Offset::new((point.x - offset.x) / scale, (point.y - offset.y) / scale);
            let (x, y) = (orig.x.floor() as i32, orig.y.floor() as i32);
            if x < 0 || x >= width || y < 0 || y >= height {
                return None;
            }
            let c = pixels.get(x, y);
            if c.alpha() == 0.0 {
                return None;
            }
            Some((c, point))
        })
    };
    let setup: Rc<dyn Fn()> = {
        let (c, at) = (controller.clone(), palette_color_at.clone());
        Rc::new(move || {
            let size = c.data.canvas_size.get();
            c.setup(Offset::new(size.width / 2.0, size.height / 2.0), at.clone());
        })
    };
    {
        let s = setup.clone();
        LaunchedEffect(image.clone(), async move { s() });
    }
    let size_changed: Rc<dyn Fn(Size)> = {
        let mt = metrics.clone();
        Rc::new(move |target: Size| {
            // Fit: all of the image (scaled to the width or the height, centered across); crop: all of the picker.
            let wider = width as f32 * target.height > target.width * height as f32;
            let by_width = if palette_content_scale == PaletteContentScale::FIT { wider } else { !wider };
            if by_width {
                let scale = target.width / width as f32;
                mt.set((scale, Offset::new(0.0, (target.height - height as f32 * scale) / 2.0)));
            } else {
                let scale = target.height / height as f32;
                mt.set((scale, Offset::new((target.width - width as f32 * scale) / 2.0, 0.0)));
            }
        })
    };
    let draw: Rc<dyn Fn(&mut DrawScope, Size)> = {
        let (image, mt) = (image.clone(), metrics.clone());
        Rc::new(move |d: &mut DrawScope, _: Size| {
            let (scale, offset) = mt.get();
            named_args!(d.draw_image_rect(
                &image,
                dst_offset = IntOffset::new(offset.x.round() as i32, offset.y.round() as i32),
                dst_size = IntSize::new(
                    (image.width() as f32 * scale).round() as i32,
                    (image.height() as f32 * scale).round() as i32
                ),
            ));
        })
    };
    let o = PickerOptions {
        wheel_image_bitmap,
        draw_on_pos_selected,
        draw_default_wheel_indicator,
        on_color_changed,
        on_color_picking_finished,
        on_start,
        on_finish,
    };
    ColorPicker(modifier, controller, o, size_changed, setup, draw);
}
