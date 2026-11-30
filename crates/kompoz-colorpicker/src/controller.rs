//! colorpicker-compose's `ColorPickerController` and what it tells: [`ColorEnvelope`], [`ColorChangeSource`].

use crate::detail::{hex_code, to_hsv};
use kompoz_coroutines::{AsFlow, Flow, MutableStateFlow};
use kompoz_graphics::{Color, Dp, ImageBitmap, Offset, Size};
use kompoz_runtime::{KotlinProperties, MutableState, kompozable, mutable_confined_state_of, named, remember};
use kompoz_ui::draw::Paint;
use std::cell::{Cell, RefCell};
use std::f32::consts::PI;
use std::rc::Rc;
use std::time::Duration;

/// What changed the color (colorpicker-compose's `ColorChangeSource`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ColorChangeSource {
    Tap,
    Drag,
    #[default]
    Programmatic,
}

/// A picked color (colorpicker-compose's `ColorEnvelope`): the color, its AARRGGBB hex code (lower case), whether
/// the user picked it, and how.
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct ColorEnvelope {
    pub color: Color,
    pub hex_code: String,
    pub from_user: bool,
    pub source: ColorChangeSource,
}

/// How many sliders of a kind use the controller (colorpicker-compose's `SliderAttachment`).
#[derive(Default)]
pub(crate) struct SliderAttachment {
    count: Cell<i32>,
}

impl SliderAttachment {
    pub(crate) fn is_attached(&self) -> bool {
        self.count.get() > 0
    }
    /// Whether this was the first.
    pub(crate) fn attach(&self) -> bool {
        self.count.set(self.count.get() + 1);
        self.count.get() == 1
    }
    /// Whether this was the last.
    pub(crate) fn detach(&self) -> bool {
        if self.count.get() == 0 {
            return false;
        }
        self.count.set(self.count.get() - 1);
        self.count.get() == 0
    }
}

/// A picker's way from a point to a color, and the point it settles on.
pub(crate) type CoordToColor = Rc<dyn Fn(Offset) -> Option<(Color, Offset)>>;

pub(crate) fn angle_to_hue(angle: f32) -> f32 {
    (-angle * 180.0 / PI + 360.0) % 360.0
}
fn hue_to_angle(hue: f32) -> f32 {
    -hue * PI / 180.0
}
pub(crate) fn from_angle(radians: f32, magnitude: f32) -> Offset {
    Offset::new(radians.cos() * magnitude, radians.sin() * magnitude)
}
pub(crate) fn hsv_to_coord(h: f32, s: f32, center: Offset) -> Offset {
    from_angle(hue_to_angle(h), s * center.x.min(center.y)) + center
}

/// What the controller holds; its widgets reach it.
pub(crate) struct Data {
    pub(crate) canvas_size: Cell<Size>,
    pub(crate) selected_point: MutableState<Offset>,
    pub(crate) selected_color: MutableState<Color>,
    pub(crate) pure_selected_color: MutableState<Color>,
    pub(crate) alpha: MutableState<f32>,
    pub(crate) brightness: MutableState<f32>,
    pub(crate) saturation: MutableState<f32>,
    pub(crate) palette_bitmap: MutableState<Option<ImageBitmap>>,
    pub(crate) wheel_bitmap: MutableState<Option<ImageBitmap>>,
    debounce: MutableState<Option<i64>>,
    pub(crate) wheel_radius: MutableState<Dp>,
    pub(crate) wheel_paint: MutableState<Paint>,
    enabled: MutableState<bool>,
    pub(crate) alpha_sliders: SliderAttachment,
    pub(crate) brightness_sliders: SliderAttachment,
    pub(crate) saturation_sliders: SliderAttachment,
    pub(crate) revise_tick: MutableState<i32>,
    color_events: MutableStateFlow<Option<ColorEnvelope>>,
    coord_to_color: RefCell<Option<CoordToColor>>,
    is_set_up: Cell<bool>,
    pending_color: Cell<Option<Color>>,
}

impl Data {
    fn new() -> Data {
        Data {
            canvas_size: Cell::new(Size::Zero),
            selected_point: mutable_confined_state_of(Offset::Zero),
            selected_color: mutable_confined_state_of(Color::Transparent),
            pure_selected_color: mutable_confined_state_of(Color::Transparent),
            alpha: mutable_confined_state_of(1.0),
            brightness: mutable_confined_state_of(1.0),
            saturation: mutable_confined_state_of(1.0),
            palette_bitmap: mutable_confined_state_of(None),
            wheel_bitmap: mutable_confined_state_of(None),
            debounce: mutable_confined_state_of(None),
            wheel_radius: mutable_confined_state_of(Dp(12.0)),
            wheel_paint: mutable_confined_state_of(Paint { color: Color::White, ..Paint::default() }),
            enabled: mutable_confined_state_of(true),
            alpha_sliders: SliderAttachment::default(),
            brightness_sliders: SliderAttachment::default(),
            saturation_sliders: SliderAttachment::default(),
            revise_tick: mutable_confined_state_of(0),
            color_events: MutableStateFlow::new(None),
            coord_to_color: RefCell::new(None),
            is_set_up: Cell::new(false),
            pending_color: Cell::new(None),
        }
    }

    fn is_ready(&self) -> bool {
        let size = self.canvas_size.get();
        self.coord_to_color.borrow().is_some() && size.width != 0.0 && size.height != 0.0
    }

    pub(crate) fn revise(&self) {
        self.revise_tick.set(self.revise_tick.peek() + 1);
    }

    fn coord_to_color(&self, point: Offset) -> Option<(Color, Offset)> {
        let f = self.coord_to_color.borrow().clone();
        f.and_then(|f| f(point))
    }

    /// A new canvas size: the point scaled with it (the center the first time).
    pub(crate) fn set_canvas_size(&self, value: Size) {
        let previous = self.canvas_size.get();
        if value == previous {
            return;
        }
        self.canvas_size.set(value);
        if previous.width == 0.0 || previous.height == 0.0 {
            self.selected_point.set(Offset::new(value.width / 2.0, value.height / 2.0));
            return;
        }
        let current = self.selected_point.peek();
        let scaled = Offset::new(current.x * value.width / previous.width, current.y * value.height / previous.height);
        self.selected_point.set(self.coord_to_color(scaled).map_or(scaled, |p| p.1));
    }

    fn apply_hsv_factors(&self, color: Color) -> Color {
        let [h, s, v] = to_hsv(color);
        let s = if self.saturation_sliders.is_attached() { self.saturation.peek() } else { s };
        let v = if self.brightness_sliders.is_attached() { self.brightness.peek() } else { v };
        Color::hsv(h, s, v, if self.alpha_sliders.is_attached() { self.alpha.peek() } else { 1.0 })
    }

    pub(crate) fn notify_color_changed(&self, from_user: bool, source: ColorChangeSource) {
        let color = self.selected_color.peek();
        self.color_events.set_value(Some(ColorEnvelope { color, hex_code: hex_code(color), from_user, source }));
    }

    pub(crate) fn on_attachment_changed(&self, changed: bool) {
        if !changed || !self.enabled.peek() {
            return;
        }
        let color = self.apply_hsv_factors(self.pure_selected_color.peek());
        if self.selected_color.peek() != color {
            self.selected_color.set(color);
            self.notify_color_changed(false, ColorChangeSource::Programmatic);
        }
    }

    fn select_by_coordinate(&self, point: Offset) -> bool {
        if !self.enabled.peek() {
            return false;
        }
        let Some((color, at)) = self.coord_to_color(point) else { return false };
        self.selected_point.set(at);
        if self.pure_selected_color.peek() == color {
            return false;
        }
        self.selected_color.set(self.apply_hsv_factors(color));
        self.pure_selected_color.set(color);
        true
    }

    fn set_alpha(&self, alpha: f32) -> bool {
        if !self.enabled.peek() || self.alpha.peek() == alpha {
            return false;
        }
        self.alpha.set(alpha);
        self.selected_color.set(kompoz_runtime::named_args!(self.selected_color.peek().copy(alpha = alpha)));
        true
    }

    fn set_hue(&self, hue: f32) -> bool {
        if !self.enabled.peek() {
            return false;
        }
        let color = Color::hsv(hue * 360.0, 1.0, 1.0, 1.0);
        self.selected_color.set(self.apply_hsv_factors(color));
        self.pure_selected_color.set(color);
        true
    }

    fn set_brightness(&self, brightness: f32) -> bool {
        if !self.enabled.peek() || self.brightness.peek() == brightness {
            return false;
        }
        self.brightness.set(brightness);
        let [h, s, _] = to_hsv(self.pure_selected_color.peek());
        let s = if self.saturation_sliders.is_attached() { self.saturation.peek() } else { s };
        self.selected_color.set(Color::hsv(h, s, brightness, self.alpha.peek()));
        true
    }

    fn set_saturation(&self, saturation: f32) -> bool {
        if !self.enabled.peek() || self.saturation.peek() == saturation {
            return false;
        }
        self.saturation.set(saturation);
        let [h, _, v] = to_hsv(self.pure_selected_color.peek());
        let v = if self.brightness_sliders.is_attached() { self.brightness.peek() } else { v };
        self.selected_color.set(Color::hsv(h, saturation, v, self.alpha.peek()));
        true
    }
}

/// What the pickers, sliders and tiles share (colorpicker-compose's `ColorPickerController`): the selected point
/// and color, the wheel (the selector: a circle of `wheel_radius` in `wheel_paint`, or a bitmap), whether it takes
/// input, and the color's flow. Clones share it.
#[derive(Clone)]
pub struct ColorPickerController {
    pub(crate) data: Rc<Data>,
}

/// The same controller.
impl PartialEq for ColorPickerController {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
    }
}

impl Default for ColorPickerController {
    fn default() -> Self {
        ColorPickerController::new()
    }
}

#[named]
impl ColorPickerController {
    /// A controller of its own (colorpicker-compose's constructor).
    pub fn new() -> ColorPickerController {
        ColorPickerController { data: Rc::new(Data::new()) }
    }

    /// The point selected, in the picker (observed).
    pub fn selected_point(&self) -> Offset {
        self.data.selected_point.get()
    }

    /// The color selected (observed).
    pub fn selected_color(&self) -> Color {
        self.data.selected_color.get()
    }

    /// An ImageColorPicker's palette (observed).
    pub fn palette_bitmap(&self) -> Option<ImageBitmap> {
        self.data.palette_bitmap.get()
    }

    /// The wheel's bitmap (observed).
    pub fn wheel_bitmap(&self) -> Option<ImageBitmap> {
        self.data.wheel_bitmap.get()
    }

    /// Sets the wheel's bitmap.
    pub fn set_wheel_bitmap(&self, bitmap: Option<ImageBitmap>) {
        self.data.wheel_bitmap.set(bitmap);
    }

    /// How long the color rests before its flow tells it, ms (none: not debounced).
    pub fn debounce_duration(&self) -> Option<i64> {
        self.data.debounce.get()
    }

    /// Sets it.
    pub fn set_debounce_duration(&self, millis: Option<i64>) {
        self.data.debounce.set(millis);
    }

    /// The default wheel's radius.
    pub fn wheel_radius(&self) -> Dp {
        self.data.wheel_radius.get()
    }

    /// Sets it.
    pub fn set_wheel_radius(&self, radius: Dp) {
        self.data.wheel_radius.set(radius);
        self.data.revise();
    }

    /// What the default wheel is drawn with.
    pub fn wheel_paint(&self) -> Paint {
        self.data.wheel_paint.get()
    }

    /// Sets it.
    pub fn set_wheel_paint(&self, paint: Paint) {
        self.data.wheel_paint.set(paint);
        self.data.revise();
    }

    /// The default wheel's color.
    pub fn wheel_color(&self) -> Color {
        self.data.wheel_paint.get().color
    }

    /// Sets it.
    pub fn set_wheel_color(&self, color: Color) {
        let mut p = self.data.wheel_paint.peek();
        p.color = color;
        self.set_wheel_paint(p);
    }

    /// The default wheel's alpha.
    pub fn wheel_alpha(&self) -> f32 {
        self.data.wheel_paint.get().color.alpha()
    }

    /// Sets it.
    pub fn set_wheel_alpha(&self, alpha: f32) {
        let mut p = self.data.wheel_paint.peek();
        p.color = kompoz_runtime::named_args!(p.color.copy(alpha = alpha));
        self.set_wheel_paint(p);
    }

    /// Whether it takes input (observed): not, nothing changes the color.
    pub fn enabled(&self) -> bool {
        self.data.enabled.get()
    }

    /// Sets it.
    pub fn set_enabled(&self, enabled: bool) {
        self.data.enabled.set(enabled);
    }

    /// Each color as it changes, debounced by `debounce_duration` ms (the controller's own when set).
    pub fn get_color_flow(&self, #[default(0)] debounce_duration: i64) -> Flow<ColorEnvelope> {
        let millis = self.data.debounce.peek().unwrap_or(debounce_duration);
        let events = self.data.color_events.as_flow();
        let flow = kompoz_coroutines::flow(move |emit| {
            let events = events.clone();
            async move {
                events
                    .collect_async(move |e: Option<ColorEnvelope>| {
                        let emit = emit.clone();
                        async move {
                            if let Some(e) = e {
                                emit.emit(e).await;
                            }
                        }
                    })
                    .await
            }
        });
        if millis > 0 { flow.debounce(Duration::from_millis(millis as u64)) } else { flow }
    }

    /// Selects the color at `point` in the picker (where its picker puts it), told as coming from `source`.
    pub fn select_by_coordinate(
        &self,
        point: Offset,
        from_user: bool,
        #[default(ColorChangeSource::Programmatic)] source: ColorChangeSource,
    ) {
        if self.data.select_by_coordinate(point) {
            self.data.notify_color_changed(from_user, source);
        }
    }

    /// Selects the picker's center.
    pub fn select_center(&self, from_user: bool) {
        let size = self.data.canvas_size.get();
        kompoz_runtime::named_args!(self.select_by_coordinate(
            Offset::new(size.width / 2.0, size.height / 2.0),
            from_user,
            source = ColorChangeSource::Programmatic
        ));
    }

    /// Selects `color`'s point (its hue and saturation on the wheel), its alpha and brightness.
    pub fn select_by_color(&self, color: Color, from_user: bool) {
        let [h, s, v] = to_hsv(color);
        self.select_by_hsv(h, s, v, color.alpha(), from_user);
    }

    /// Selects the color of hue `h` (0..360), saturation `s` and value `v`, at `alpha`; asked before the picker is
    /// ready, once it is.
    pub fn select_by_hsv(&self, h: f32, s: f32, v: f32, alpha: f32, from_user: bool) {
        let d = &self.data;
        if !d.is_ready() {
            d.pending_color.set(Some(Color::hsv(h, s, v, alpha)));
            return;
        }
        let size = d.canvas_size.get();
        let mut changed = d.select_by_coordinate(hsv_to_coord(h, s, Offset::new(size.width / 2.0, size.height / 2.0)));
        changed = d.set_alpha(alpha) || changed;
        changed = d.set_brightness(v) || changed;
        if changed {
            d.notify_color_changed(from_user, ColorChangeSource::Programmatic);
        }
    }

    /// Sets the alpha (0..1).
    pub fn set_alpha(
        &self,
        alpha: f32,
        from_user: bool,
        #[default(ColorChangeSource::Programmatic)] source: ColorChangeSource,
    ) {
        if self.data.set_alpha(alpha) {
            self.data.notify_color_changed(from_user, source);
        }
    }

    /// Sets the hue (0..1 of the way round).
    pub fn set_hue(
        &self,
        hue: f32,
        from_user: bool,
        #[default(ColorChangeSource::Programmatic)] source: ColorChangeSource,
    ) {
        if self.data.set_hue(hue) {
            self.data.notify_color_changed(from_user, source);
        }
    }

    /// Sets the brightness (0..1).
    pub fn set_brightness(
        &self,
        brightness: f32,
        from_user: bool,
        #[default(ColorChangeSource::Programmatic)] source: ColorChangeSource,
    ) {
        if self.data.set_brightness(brightness) {
            self.data.notify_color_changed(from_user, source);
        }
    }

    /// Sets the saturation (0..1).
    pub fn set_saturation(
        &self,
        saturation: f32,
        from_user: bool,
        #[default(ColorChangeSource::Programmatic)] source: ColorChangeSource,
    ) {
        if self.data.set_saturation(saturation) {
            self.data.notify_color_changed(from_user, source);
        }
    }

    /// An ImageColorPicker's palette from now on (its size the canvas's; the center picked). Panics for an empty
    /// image, as the original throws.
    pub fn set_palette_image_bitmap(&self, image_bitmap: ImageBitmap) {
        assert!(
            image_bitmap.width() != 0 && image_bitmap.height() != 0,
            "Can't set an ImageBitmap before initializing the canvas"
        );
        self.data.set_canvas_size(Size::new(image_bitmap.width() as f32, image_bitmap.height() as f32));
        self.data.palette_bitmap.set(Some(image_bitmap));
        self.select_center(false);
        self.data.revise();
    }
}

impl ColorPickerController {
    /// A picker's way from a point to a color: the point picked (kept when set up again), and a color asked for
    /// before it was ready.
    pub(crate) fn setup(&self, initial_position: Offset, coordinate_to_color: CoordToColor) {
        let d = &self.data;
        *d.coord_to_color.borrow_mut() = Some(coordinate_to_color);
        let position = if d.is_set_up.get() { d.selected_point.peek() } else { initial_position };
        d.is_set_up.set(true);
        kompoz_runtime::named_args!(self.select_by_coordinate(
            position,
            false,
            source = ColorChangeSource::Programmatic
        ));
        if let Some(color) = d.pending_color.take() {
            self.select_by_color(color, false);
        }
        d.revise();
    }
}

/// A controller remembered (colorpicker-compose's `rememberColorPickerController`).
#[kompozable]
pub fn remember_color_picker_controller() -> ColorPickerController {
    remember(ColorPickerController::new)
}
