//! Overlays drawn over the frame (Media3's `OverlayEffect` of `TextureOverlay`s): text ([`TextOverlay`]) and
//! pictures ([`BitmapOverlay`]), placed by [`StaticOverlaySettings`] (anchors in normalized device coordinates, a
//! scale, a turn, an alpha), shown at every frame, or between two times (KompozR's [`with_time_range`]
//! (TextureOverlay::with_time_range)), or what a function of the frame's time gives (Media3's overridden
//! `getText(presentationTimeUs)` / `getBitmap(presentationTimeUs)`).

use crate::geometry::Affine;
use kompoz_graphics::ImageBitmap;
use kompoz_text::{AnnotatedString, TextStyle};
use std::sync::Arc;

/// Media3's `StaticOverlaySettings`: where an overlay goes and how.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct StaticOverlaySettings {
    /// Multiplies the overlay's alpha (0..1).
    pub alpha_scale: f32,
    /// The point of the frame the overlay's anchor goes on (normalized device coordinates: −1..1, y up; 0, 0 its
    /// centre).
    pub background_frame_anchor: (f32, f32),
    /// The overlay's point that goes there (its own normalized device coordinates).
    pub overlay_frame_anchor: (f32, f32),
    /// The overlay's scale (1: its pixels the frame's).
    pub scale: (f32, f32),
    /// Its turn, counter-clockwise, about its anchor.
    pub rotation_degrees: f32,
}

impl Default for StaticOverlaySettings {
    fn default() -> StaticOverlaySettings {
        StaticOverlaySettings {
            alpha_scale: 1.0,
            background_frame_anchor: (0.0, 0.0),
            overlay_frame_anchor: (0.0, 0.0),
            scale: (1.0, 1.0),
            rotation_degrees: 0.0,
        }
    }
}

/// Media3's `StaticOverlaySettings.Builder`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct StaticOverlaySettingsBuilder(StaticOverlaySettings);

impl StaticOverlaySettings {
    /// Kotlin: `StaticOverlaySettings.Builder()`
    #[allow(non_snake_case)]
    pub fn Builder() -> StaticOverlaySettingsBuilder {
        StaticOverlaySettingsBuilder::default()
    }

    /// The transform from an overlay of `size` (px) to the frame's pixels (`frame`: its size).
    pub fn placement(&self, size: (f32, f32), frame: (f32, f32)) -> Affine {
        let (ax, ay) = self.overlay_frame_anchor;
        let (bx, by) = self.background_frame_anchor;
        let anchor = ((ax + 1.0) / 2.0 * size.0, (1.0 - ay) / 2.0 * size.1);
        let at = ((bx + 1.0) / 2.0 * frame.0, (1.0 - by) / 2.0 * frame.1);
        Affine::translate(-anchor.0, -anchor.1)
            .then(Affine::scale(self.scale.0, self.scale.1))
            .then(Affine::rotate(self.rotation_degrees))
            .then(Affine::translate(at.0, at.1))
    }
}

impl StaticOverlaySettingsBuilder {
    /// Kotlin: `setAlphaScale(alphaScale: Float)`
    pub fn set_alpha_scale(mut self, alpha_scale: f32) -> Self {
        self.0.alpha_scale = alpha_scale.clamp(0.0, 1.0);
        self
    }
    /// Kotlin: `setBackgroundFrameAnchor(x: Float, y: Float)`
    pub fn set_background_frame_anchor(mut self, x: f32, y: f32) -> Self {
        self.0.background_frame_anchor = (x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0));
        self
    }
    /// Kotlin: `setOverlayFrameAnchor(x: Float, y: Float)`
    pub fn set_overlay_frame_anchor(mut self, x: f32, y: f32) -> Self {
        self.0.overlay_frame_anchor = (x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0));
        self
    }
    /// Kotlin: `setScale(x: Float, y: Float)`
    pub fn set_scale(mut self, x: f32, y: f32) -> Self {
        self.0.scale = (x, y);
        self
    }
    /// Kotlin: `setRotationDegrees(rotationDegrees: Float)`
    pub fn set_rotation_degrees(mut self, rotation_degrees: f32) -> Self {
        self.0.rotation_degrees = rotation_degrees;
        self
    }
    pub fn build(self) -> StaticOverlaySettings {
        self.0
    }
}

/// Media3's `TextOverlay`: text, laid out in `style` (its font size in pixels of the frame: a `TextUnit` in sp is
/// taken at a density of 1; Media3's 100 px where the style says none), white unless the style says a colour.
#[derive(Clone)]
pub struct TextOverlay {
    pub text: TextSource,
    pub style: TextStyle,
    pub settings: StaticOverlaySettings,
}

/// What a [`TextOverlay`] shows.
#[derive(Clone)]
pub enum TextSource {
    Static(AnnotatedString),
    /// The text at each frame's presentation time (µs); empty: nothing at that time.
    Dynamic(Arc<dyn Fn(i64) -> AnnotatedString + Send + Sync>),
}

/// The default size of overlay text (Media3's `TextOverlay.TEXT_SIZE_PIXELS`).
pub const TEXT_SIZE_PIXELS: f32 = 100.0;

impl TextOverlay {
    /// Kotlin: `TextOverlay.createStaticTextOverlay(overlayText: SpannableString, overlaySettings: OverlaySettings)`
    pub fn create_static_text_overlay(
        overlay_text: impl Into<AnnotatedString>,
        overlay_settings: StaticOverlaySettings,
    ) -> TextOverlay {
        TextOverlay {
            text: TextSource::Static(overlay_text.into()),
            style: TextStyle::default(),
            settings: overlay_settings,
        }
    }

    /// Text that changes with the frame's time (Media3's `TextOverlay` subclass overriding `getText`).
    pub fn create_dynamic_text_overlay(
        text: impl Fn(i64) -> AnnotatedString + Send + Sync + 'static,
        overlay_settings: StaticOverlaySettings,
    ) -> TextOverlay {
        TextOverlay {
            text: TextSource::Dynamic(Arc::new(text)),
            style: TextStyle::default(),
            settings: overlay_settings,
        }
    }

    /// The same in `style` (colour, size, font, weight, shadow, background…).
    pub fn with_style(mut self, style: TextStyle) -> TextOverlay {
        self.style = style;
        self
    }

    /// Kotlin: `getText(presentationTimeUs: Long): SpannableString`
    pub fn get_text(&self, presentation_time_us: i64) -> AnnotatedString {
        match &self.text {
            TextSource::Static(t) => t.clone(),
            TextSource::Dynamic(f) => f(presentation_time_us),
        }
    }
}

/// Media3's `BitmapOverlay`: a picture (its pixels the frame's at scale 1).
#[derive(Clone)]
pub struct BitmapOverlay {
    pub bitmap: BitmapSource,
    pub settings: StaticOverlaySettings,
}

/// What a [`BitmapOverlay`] shows.
#[derive(Clone)]
pub enum BitmapSource {
    Static(ImageBitmap),
    /// The picture at each frame's presentation time (µs); none: nothing at that time.
    Dynamic(Arc<dyn Fn(i64) -> Option<ImageBitmap> + Send + Sync>),
}

impl BitmapOverlay {
    /// Kotlin: `BitmapOverlay.createStaticBitmapOverlay(overlayBitmap: Bitmap, overlaySettings: OverlaySettings)`
    pub fn create_static_bitmap_overlay(
        overlay_bitmap: ImageBitmap,
        overlay_settings: StaticOverlaySettings,
    ) -> BitmapOverlay {
        BitmapOverlay { bitmap: BitmapSource::Static(overlay_bitmap), settings: overlay_settings }
    }

    /// A picture that changes with the frame's time (Media3's `BitmapOverlay` subclass overriding `getBitmap`).
    pub fn create_dynamic_bitmap_overlay(
        bitmap: impl Fn(i64) -> Option<ImageBitmap> + Send + Sync + 'static,
        overlay_settings: StaticOverlaySettings,
    ) -> BitmapOverlay {
        BitmapOverlay { bitmap: BitmapSource::Dynamic(Arc::new(bitmap)), settings: overlay_settings }
    }

    /// Kotlin: `getBitmap(presentationTimeUs: Long): Bitmap`
    pub fn get_bitmap(&self, presentation_time_us: i64) -> Option<ImageBitmap> {
        match &self.bitmap {
            BitmapSource::Static(b) => Some(b.clone()),
            BitmapSource::Dynamic(f) => f(presentation_time_us),
        }
    }
}

/// Media3's `TextureOverlay`: a text or a picture, shown from `start_us` (inclusive) to `end_us` (exclusive) of the
/// output's time where given.
#[derive(Clone)]
pub struct TextureOverlay {
    pub kind: OverlayKind,
    pub time_range_us: Option<(i64, i64)>,
}

/// A [`TextureOverlay`]'s content.
#[derive(Clone)]
pub enum OverlayKind {
    Text(Box<TextOverlay>),
    Bitmap(BitmapOverlay),
}

impl TextureOverlay {
    /// Shown only from `start_us` to `end_us` (µs of the output: KompozR's, for Media3's time-dependent overlays).
    pub fn with_time_range(mut self, start_us: i64, end_us: i64) -> TextureOverlay {
        self.time_range_us = Some((start_us, end_us));
        self
    }

    /// Whether it shows at `presentation_time_us`.
    pub fn shows_at(&self, presentation_time_us: i64) -> bool {
        self.time_range_us.is_none_or(|(s, e)| presentation_time_us >= s && presentation_time_us < e)
    }

    pub fn settings(&self) -> &StaticOverlaySettings {
        match &self.kind {
            OverlayKind::Text(t) => &t.settings,
            OverlayKind::Bitmap(b) => &b.settings,
        }
    }
}

/// Kotlin: `TextOverlay : TextureOverlay`
impl From<TextOverlay> for TextureOverlay {
    fn from(t: TextOverlay) -> TextureOverlay {
        TextureOverlay { kind: OverlayKind::Text(Box::new(t)), time_range_us: None }
    }
}

/// Kotlin: `BitmapOverlay : TextureOverlay`
impl From<BitmapOverlay> for TextureOverlay {
    fn from(b: BitmapOverlay) -> TextureOverlay {
        TextureOverlay { kind: OverlayKind::Bitmap(b), time_range_us: None }
    }
}

/// Media3's `OverlayEffect`: overlays drawn in order over the frame.
#[derive(Clone)]
pub struct OverlayEffect {
    pub overlays: Vec<TextureOverlay>,
}

impl OverlayEffect {
    /// Kotlin: `OverlayEffect(textureOverlays: List<TextureOverlay>)`
    pub fn new(texture_overlays: Vec<TextureOverlay>) -> OverlayEffect {
        OverlayEffect { overlays: texture_overlays }
    }
}

impl std::fmt::Debug for OverlayEffect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OverlayEffect({} overlays)", self.overlays.len())
    }
}
