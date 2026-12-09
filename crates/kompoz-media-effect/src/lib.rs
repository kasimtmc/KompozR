//! Video effects with Media3's API (`androidx.media3.effect`, 1.11): what the media transformer
//! (kompoz-media-transformer, Media3's Transformer) applies as it exports, and what a player shows live
//! (`VideoPlayerState::set_video_effects`, ExoPlayer's `setVideoEffects`) — the same effects drawn the same way, on
//! the GPU, by KompozR's renderer.
//!
//! - Geometry ([`geometry`]): [`ScaleAndRotateTransformation`], [`Presentation`], [`Crop`], a
//!   [`MatrixTransformation`] of an app's own (its matrix at each frame's time). A chain becomes a [`FramePlan`]:
//!   the output's size and each step's transform, the frame drawn once through them.
//! - Colour ([`color`]): [`RgbMatrix`] ([`RgbAdjustment`], [`RgbFilter`], [`Contrast`], [`Brightness`]),
//!   [`HslAdjustment`], [`SingleColorLut`] (a `.cube` file's table: 33³ and others, red fastest). They act on SDR
//!   BT.709 values in their order and are composed into one table (a [`VideoLook`]) the renderer applies as it
//!   converts the decoded frame — HDR video brought into that SDR space and back, so it stays HDR
//!   ([`LookHdr::KeepHdr`]), or tone mapped to SDR ([`LookHdr::ToneMapToSdr`]).
//! - Overlays ([`overlay`]): [`OverlayEffect`] of [`TextOverlay`]s and [`BitmapOverlay`]s placed by
//!   [`StaticOverlaySettings`], at every frame, between two times, or as a function of the frame's time.
//!
//! Colour effects apply to the video wherever they are in the list (not to overlays); overlays are drawn over the
//! transformed frame, in the output's pixels.

pub mod color;
pub mod geometry;
pub mod overlay;

mod kotlin_names;

pub use color::{
    Brightness, ColorStep, Contrast, HslAdjustment, HslAdjustmentBuilder, RgbAdjustment, RgbAdjustmentBuilder,
    RgbFilter, RgbMatrix, SingleColorLut, bake_look,
};
pub use geometry::{
    Affine, Crop, FramePlan, GeometryStep, MatrixTransformation, Presentation, PresentationLayout,
    ScaleAndRotateTransformation, ScaleAndRotateTransformationBuilder,
};
pub use kompoz_graphics::video::{LookHdr, VideoLook};
pub use overlay::{
    BitmapOverlay, BitmapSource, OverlayEffect, OverlayKind, StaticOverlaySettings, StaticOverlaySettingsBuilder,
    TEXT_SIZE_PIXELS, TextOverlay, TextSource, TextureOverlay,
};

/// What an app names (Media3's `androidx.media3.effect` classes), for the umbrella crate's prelude.
pub mod prelude {
    pub use crate::{
        BitmapOverlay, Brightness, Contrast, Crop, Effect, HslAdjustment, MatrixTransformation, OverlayEffect,
        Presentation, RgbAdjustment, RgbFilter, RgbMatrix, ScaleAndRotateTransformation, SingleColorLut,
        StaticOverlaySettings, TextOverlay, TextureOverlay, VideoEffects,
    };
}

use kompoz_graphics::{Color, Density, FilterQuality, ImageBitmap, LayoutDirection, Offset, Rect, Size};
use kompoz_text::TextMeasurer;
use kompoz_ui::graphics_context::GraphicsContext;
use std::sync::{Arc, Mutex};

/// One video effect (Media3's interface `Effect`): `vec![Presentation::create_for_height(720).into(), …]`. Kotlin's
/// syntax converts each effect class to it where an `Effect` is taken (`listOf<Effect>(HslAdjustment…, …)`).
#[derive(Clone)]
pub enum Effect {
    ScaleAndRotate(ScaleAndRotateTransformation),
    Presentation(Presentation),
    Crop(Crop),
    Matrix(MatrixTransformation),
    RgbMatrix(RgbMatrix),
    Hsl(HslAdjustment),
    Lut(SingleColorLut),
    Overlay(OverlayEffect),
}

impl std::fmt::Debug for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Effect::ScaleAndRotate(e) => e.fmt(f),
            Effect::Presentation(e) => e.fmt(f),
            Effect::Crop(e) => e.fmt(f),
            Effect::Matrix(e) => e.fmt(f),
            Effect::RgbMatrix(e) => e.fmt(f),
            Effect::Hsl(e) => e.fmt(f),
            Effect::Lut(l) => write!(f, "SingleColorLut({}³)", l.lut.size),
            Effect::Overlay(e) => e.fmt(f),
        }
    }
}

// (Kotlin's subtypes of the interface `Effect`: each converts to it, so Kotlin's syntax gives one where an `Effect` is
// taken — a list's element, an argument, a variable —, the Kotlin index's `SUBTYPES`)
/// Kotlin: `ScaleAndRotateTransformation : Effect`
impl From<ScaleAndRotateTransformation> for Effect {
    fn from(e: ScaleAndRotateTransformation) -> Effect {
        Effect::ScaleAndRotate(e)
    }
}

/// Kotlin: `Presentation : Effect`
impl From<Presentation> for Effect {
    fn from(e: Presentation) -> Effect {
        Effect::Presentation(e)
    }
}

/// Kotlin: `Crop : Effect`
impl From<Crop> for Effect {
    fn from(e: Crop) -> Effect {
        Effect::Crop(e)
    }
}

/// Kotlin: `MatrixTransformation : Effect`
impl From<MatrixTransformation> for Effect {
    fn from(e: MatrixTransformation) -> Effect {
        Effect::Matrix(e)
    }
}

/// Kotlin: `RgbMatrix : Effect`
impl From<RgbMatrix> for Effect {
    fn from(e: RgbMatrix) -> Effect {
        Effect::RgbMatrix(e)
    }
}

/// Kotlin: `HslAdjustment : Effect`
impl From<HslAdjustment> for Effect {
    fn from(e: HslAdjustment) -> Effect {
        Effect::Hsl(e)
    }
}

/// Kotlin: `SingleColorLut : Effect`
impl From<SingleColorLut> for Effect {
    fn from(e: SingleColorLut) -> Effect {
        Effect::Lut(e)
    }
}

/// Kotlin: `OverlayEffect : Effect`
impl From<OverlayEffect> for Effect {
    fn from(e: OverlayEffect) -> Effect {
        Effect::Overlay(e)
    }
}

impl Effect {
    /// The geometry step it makes of a `w` × `h` frame at `t_us`, if it moves pixels.
    pub fn geometry(&self, w: f32, h: f32, t_us: i64) -> Option<GeometryStep> {
        match self {
            Effect::ScaleAndRotate(e) => Some(e.configure(w, h)),
            Effect::Presentation(e) => Some(e.configure(w, h)),
            Effect::Crop(e) => Some(e.configure(w, h)),
            Effect::Matrix(e) => Some(e.configure(w, h, t_us)),
            _ => None,
        }
    }

    /// The colour step it is, if it changes colours.
    pub fn color(&self) -> Option<ColorStep<'_>> {
        match self {
            Effect::RgbMatrix(m) => Some(ColorStep::Matrix(m)),
            Effect::Hsl(h) => Some(ColorStep::Hsl(h)),
            Effect::Lut(l) => Some(ColorStep::Lut(l)),
            _ => None,
        }
    }
}

/// A chain of video effects ready to draw: its colour effects baked once into a look (for each HDR handling asked).
#[derive(Clone, Default)]
pub struct VideoEffects {
    effects: Arc<Vec<Effect>>,
    looks: Arc<Mutex<Vec<(LookHdr, Option<VideoLook>)>>>,
}

impl std::fmt::Debug for VideoEffects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.effects.iter()).finish()
    }
}

impl PartialEq for VideoEffects {
    /// The same chain (as handed over: clones of one are equal).
    fn eq(&self, other: &VideoEffects) -> bool {
        Arc::ptr_eq(&self.effects, &other.effects)
    }
}

/// What draws overlay text: a measurer over the thread's fonts (made once per thread that draws).
pub struct OverlayText {
    measurer: TextMeasurer,
}

impl OverlayText {
    /// Over the system's fonts.
    pub fn system() -> OverlayText {
        OverlayText::with(kompoz_ui::platform::system_resolver())
    }

    /// Over `resolver`'s fonts.
    pub fn with(resolver: std::rc::Rc<dyn kompoz_text::FontFamilyResolver>) -> OverlayText {
        OverlayText {
            measurer: TextMeasurer::new(resolver, Density { density: 1.0, font_scale: 1.0 }, LayoutDirection::Ltr, 8),
        }
    }
}

impl VideoEffects {
    pub fn new(effects: Vec<Effect>) -> VideoEffects {
        VideoEffects { effects: Arc::new(effects), looks: Arc::default() }
    }

    pub fn effects(&self) -> &[Effect] {
        &self.effects
    }

    pub fn is_empty(&self) -> bool {
        self.effects.is_empty()
    }

    /// The frame's geometry through the chain for an input `w` × `h` (px, as shown) at `t_us`.
    pub fn plan(&self, w: f32, h: f32, t_us: i64) -> FramePlan {
        let mut plan = FramePlan::identity(w.max(1.0), h.max(1.0));
        for e in self.effects.iter() {
            let (cw, ch) = plan.output_size();
            if let Some(step) = e.geometry(cw, ch, t_us) {
                plan.steps.push(step);
            }
        }
        plan
    }

    /// The colour effects as one look (none: none, and HDR kept).
    pub fn look(&self, hdr: LookHdr) -> Option<VideoLook> {
        let mut looks = self.looks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, l)) = looks.iter().find(|(h, _)| *h == hdr) {
            return l.clone();
        }
        let steps: Vec<ColorStep<'_>> = self.effects.iter().filter_map(Effect::color).collect();
        let look = bake_look(&steps, hdr);
        looks.push((hdr, look.clone()));
        look
    }

    /// Whether any overlay shows at `t_us`.
    pub fn has_overlays_at(&self, t_us: i64) -> bool {
        self.overlays().any(|o| o.shows_at(t_us))
    }

    fn overlays(&self) -> impl Iterator<Item = &TextureOverlay> {
        self.effects
            .iter()
            .filter_map(|e| match e {
                Effect::Overlay(o) => Some(o.overlays.iter()),
                _ => None,
            })
            .flatten()
    }

    /// Draws `frame` (the input, shown at `plan.input`'s size) through `plan`'s geometry and the overlays showing at
    /// `t_us` into `ctx`, the output's pixels mapped by `place` (the identity: the output's own pixels from 0, 0).
    /// The output's frame is filled black first where `background` (what the frame doesn't cover: Presentation's
    /// bars).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        ctx: &mut dyn GraphicsContext,
        frame: Option<&ImageBitmap>,
        plan: &FramePlan,
        place: Affine,
        t_us: i64,
        background: bool,
        text: &OverlayText,
    ) {
        let (ow, oh) = plan.output_size();
        let out = Rect::new(0.0, 0.0, ow, oh);
        ctx.push_transform(&place.to_matrix());
        ctx.push_clip(out);
        if background {
            ctx.fill_round_rect(out, Default::default(), Color::Black);
        }
        if let Some(image) = frame {
            // (each step's transform, then its frame's clip, outermost first: what one step cut stays cut)
            let mut pushed = 0;
            for (i, step) in plan.steps.iter().enumerate().rev() {
                ctx.push_transform(&step.transform.to_matrix());
                let (w, h) = if i == 0 { plan.input } else { plan.steps[i - 1].size };
                ctx.push_clip(Rect::new(0.0, 0.0, w, h));
                pushed += 1;
            }
            let src = Rect::new(0.0, 0.0, image.width() as f32, image.height() as f32);
            let dst = Rect::new(0.0, 0.0, plan.input.0, plan.input.1);
            ctx.draw_image(image, src, dst, 1.0, FilterQuality::Low);
            for _ in 0..pushed {
                ctx.pop_clip();
                ctx.pop_transform();
            }
        }
        for overlay in self.overlays().filter(|o| o.shows_at(t_us)) {
            draw_overlay(ctx, overlay, (ow, oh), t_us, text);
        }
        ctx.pop_clip();
        ctx.pop_transform();
    }
}

/// One overlay drawn into the output's pixels.
fn draw_overlay(
    ctx: &mut dyn GraphicsContext,
    overlay: &TextureOverlay,
    frame: (f32, f32),
    t_us: i64,
    text: &OverlayText,
) {
    let settings = *overlay.settings();
    let alpha = settings.alpha_scale.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    match &overlay.kind {
        OverlayKind::Bitmap(b) => {
            let Some(bitmap) = b.get_bitmap(t_us) else { return };
            let size = (bitmap.width() as f32, bitmap.height() as f32);
            ctx.push_transform(&settings.placement(size, frame).to_matrix());
            let r = Rect::new(0.0, 0.0, size.0, size.1);
            ctx.draw_image(&bitmap, r, r, alpha, FilterQuality::Low);
            ctx.pop_transform();
        }
        OverlayKind::Text(t) => {
            let content = t.get_text(t_us);
            if content.text().is_empty() {
                return;
            }
            let mut style = t.style.clone();
            if style.font_size.is_unspecified() {
                style.font_size = kompoz_graphics::TextUnit::new(TEXT_SIZE_PIXELS, kompoz_graphics::TextUnitType::Sp);
            }
            let color = if style.color.is_specified() { style.color } else { Color::White };
            let layout = text.measurer.measure_with(
                content,
                style,
                kompoz_text::TextOverflow::Clip,
                true,
                usize::MAX,
                Vec::new(),
                kompoz_graphics::Constraints::new(0, (frame.0 * 4.0) as i32, 0, (frame.1 * 4.0) as i32),
                LayoutDirection::Ltr,
                Density { density: 1.0, font_scale: 1.0 },
                text.measurer.default_font_family_resolver().clone(),
                false,
            );
            let size = (layout.size.width as f32, layout.size.height as f32);
            ctx.push_transform(&settings.placement(size, frame).to_matrix());
            let mut scope = kompoz_ui::draw::DrawScope::new(
                ctx,
                Size::new(size.0, size.1),
                LayoutDirection::Ltr,
                Density { density: 1.0, font_scale: 1.0 },
            );
            scope.draw_text_with(
                &layout,
                color,
                Offset::Zero,
                alpha,
                None,
                None,
                None,
                kompoz_graphics::BlendMode::SrcOver,
            );
            drop(scope);
            ctx.pop_transform();
        }
    }
}

#[cfg(test)]
mod tests;
