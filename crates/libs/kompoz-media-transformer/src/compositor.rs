//! (stage 20) Several video sequences drawn into one picture (Media3's `VideoCompositorSettings`, which
//! `DefaultVideoCompositor` reads): the output's size from the inputs' sizes, and where each input goes — a
//! [`StaticOverlaySettings`] (anchors, scale, rotation, alpha) at each time — or KompozR's ready [`TrackLayout`]: a
//! fixed output size and a rectangle per track, the track's frame fitted into it.
//!
//! Every sequence with video is a layer (an input); sequences of sound alone (their items `set_remove_video(true)`,
//! or media without video) are not. Inputs are numbered from 0 in the composition's order counting the video
//! sequences only (Media3 numbers them by the sequence's index among all sequences: the same where the video
//! sequences come first, as they usually do). The layers are stacked as Media3's `DefaultVideoCompositor` stacks
//! them: **input 0 on top**, each later one under the one before it, the last at the bottom (on black). The
//! composition's own effects are drawn once, over the composited picture.

use kompoz_graphics::Rect;
use kompoz_graphics::Size;
use kompoz_graphics::image::ContentScale;
use kompoz_media_effect::{Affine, StaticOverlaySettings};

/// Where a layer's frame goes in the composited picture: a transform from the frame's pixels (its effects' output,
/// from 0, 0) to the picture's, what it is clipped to there (none: the picture), and its alpha (0..1).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LayerPlacement {
    pub transform: Affine,
    /// Left, top, right, bottom in the picture's pixels.
    pub clip: Option<Rect>,
    pub alpha: f32,
}

/// Media3's `VideoCompositorSettings`: the composited picture's size, and how each input is placed at each time.
pub trait VideoCompositorSettings: Send + Sync + std::fmt::Debug {
    /// The composited picture's size from the inputs' sizes (each video sequence's first video item's size after
    /// its effects, by input id; (0, 0) for an input [`shows_input`](Self::shows_input) leaves out).
    ///
    /// Kotlin: `getOutputSize(inputSizes: List<Size>): Size`
    fn output_size(&self, input_sizes: &[(i32, i32)]) -> (i32, i32);

    /// How input `input_id` is placed at `presentation_time_us` of the output: an overlay's settings, its frame
    /// at its own pixels' size before `scale` (as `DefaultVideoCompositor` draws it), anchored and turned.
    ///
    /// Kotlin: `getOverlaySettings(inputId: Int, presentationTimeUs: Long): OverlaySettings`
    fn overlay_settings(&self, input_id: usize, presentation_time_us: i64) -> StaticOverlaySettings;

    /// Whether input `input_id` is drawn at all: one that isn't opens no video decoder (its sound still plays).
    /// KompozR's (all of them by default).
    fn shows_input(&self, _input_id: usize) -> bool {
        true
    }

    /// Where a frame of `frame_size` (an item's, after its effects) of input `input_id` goes at
    /// `presentation_time_us`, in a picture of `output_size`. By default (Media3's): the frame fitted, centred, into
    /// the input's size (its first item's: an item of another size than the sequence's first is letterboxed, as a
    /// single sequence's are), then placed by [`overlay_settings`](Self::overlay_settings). KompozR's.
    fn placement(
        &self,
        input_id: usize,
        presentation_time_us: i64,
        frame_size: (f32, f32),
        input_size: (f32, f32),
        output_size: (f32, f32),
    ) -> LayerPlacement {
        let settings = self.overlay_settings(input_id, presentation_time_us);
        let input = if input_size.0 >= 1.0 && input_size.1 >= 1.0 { input_size } else { frame_size };
        let transform = fit_centred(frame_size, input).then(settings.placement(input, output_size));
        LayerPlacement { transform, clip: None, alpha: settings.alpha_scale.clamp(0.0, 1.0) }
    }
}

/// `frame` scaled to fit `into` (all of it inside, as big as fits) and centred there; the identity where it is that
/// size.
pub fn fit_centred(frame: (f32, f32), into: (f32, f32)) -> Affine {
    let (fw, fh) = (frame.0.max(1.0), frame.1.max(1.0));
    if (fw - into.0).abs() < 0.5 && (fh - into.1).abs() < 0.5 {
        return Affine::IDENTITY;
    }
    let s = (into.0 / fw).min(into.1 / fh);
    Affine::scale(s, s).then(Affine::translate((into.0 - fw * s) / 2.0, (into.1 - fh * s) / 2.0))
}

/// Media3's `VideoCompositorSettings.DEFAULT`: the first input's size; every input centred at its own size, opaque.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DefaultVideoCompositorSettings;

impl VideoCompositorSettings for DefaultVideoCompositorSettings {
    fn output_size(&self, input_sizes: &[(i32, i32)]) -> (i32, i32) {
        // (an input left out has no size: the first that has one)
        input_sizes.iter().copied().find(|s| s.0 > 0 && s.1 > 0).unwrap_or((0, 0))
    }
    fn overlay_settings(&self, _input_id: usize, _presentation_time_us: i64) -> StaticOverlaySettings {
        StaticOverlaySettings::default()
    }
}

impl dyn VideoCompositorSettings {
    /// Kotlin: `VideoCompositorSettings.DEFAULT`
    pub const DEFAULT: DefaultVideoCompositorSettings = DefaultVideoCompositorSettings;
}

/// One track's place in a [`TrackLayout`]: a rectangle of the picture in fractions of its size (0..1; the whole
/// picture: 0, 0, 1, 1), how the track's frame fills it (`ContentScale::Fit`, all of it inside, or
/// `ContentScale::Crop`, covering it, cut at its sides; Compose's other scales too), its alpha, and whether it shows.
/// A frame is always clipped to its rectangle (a slide moves inside it).
#[derive(Clone, PartialEq, Debug)]
pub struct TrackPlacement {
    pub rect: Rect,
    pub fit: ContentScale,
    pub alpha: f32,
    /// False (or an alpha of 0): the track isn't drawn and opens no video decoder (its sound still plays).
    pub visible: bool,
}

impl TrackPlacement {
    /// In `rect` (fractions of the picture), fitted, opaque, shown.
    pub fn new(rect: Rect) -> TrackPlacement {
        TrackPlacement { rect, fit: ContentScale::Fit, alpha: 1.0, visible: true }
    }

    /// All of the picture, fitted.
    pub fn full_screen() -> TrackPlacement {
        TrackPlacement::new(Rect::new(0.0, 0.0, 1.0, 1.0))
    }

    /// Not drawn (no decoder opened for it).
    pub fn hidden() -> TrackPlacement {
        TrackPlacement { visible: false, ..TrackPlacement::full_screen() }
    }

    /// The same, the frame filling its rectangle as `fit` says.
    pub fn with_fit(self, fit: ContentScale) -> TrackPlacement {
        TrackPlacement { fit, ..self }
    }

    /// The same at `alpha` (0..1).
    pub fn with_alpha(self, alpha: f32) -> TrackPlacement {
        TrackPlacement { alpha: alpha.clamp(0.0, 1.0), ..self }
    }

    /// Whether it is drawn.
    pub fn shows(&self) -> bool {
        self.visible && self.alpha > 0.0
    }

    /// Its rectangle in a picture of `output` (px).
    pub fn rect_in(&self, output: (f32, f32)) -> Rect {
        Rect::new(
            self.rect.left * output.0,
            self.rect.top * output.1,
            self.rect.right * output.0,
            self.rect.bottom * output.1,
        )
    }
}

/// KompozR's ready [`VideoCompositorSettings`]: a fixed picture size and a [`TrackPlacement`] per video sequence
/// (`tracks[i]` is input `i`: the i-th sequence with video). A track without a placement (fewer of them than video
/// sequences) is full screen, fitted; placements past the last video sequence are not used.
///
/// ```ignore
/// // 1080 × 1920: track 0 a picture-in-picture at the bottom right, on top of track 1, full screen; track 2 hidden.
/// let pip = TrackPlacement::new(Rect::new(0.6, 0.7, 0.95, 0.95)).with_fit(ContentScale::Crop);
/// let layout = TrackLayout::new((1080, 1920), vec![pip, TrackPlacement::full_screen(), TrackPlacement::hidden()]);
/// Composition::Builder(vec![track0, track1, track2, music]).set_video_compositor_settings(layout).build();
/// ```
#[derive(Clone, PartialEq, Debug)]
pub struct TrackLayout {
    /// The picture's size (px; even); (0, 0): the first shown input's.
    pub output_size: (i32, i32),
    pub tracks: Vec<TrackPlacement>,
}

impl TrackLayout {
    pub fn new(output_size: (i32, i32), tracks: Vec<TrackPlacement>) -> TrackLayout {
        TrackLayout { output_size, tracks }
    }

    /// Input `input_id`'s placement.
    pub fn track(&self, input_id: usize) -> TrackPlacement {
        self.tracks.get(input_id).cloned().unwrap_or_else(TrackPlacement::full_screen)
    }
}

impl VideoCompositorSettings for TrackLayout {
    fn output_size(&self, input_sizes: &[(i32, i32)]) -> (i32, i32) {
        if self.output_size.0 > 0 && self.output_size.1 > 0 {
            return self.output_size;
        }
        DefaultVideoCompositorSettings.output_size(input_sizes)
    }

    /// The rectangle as an overlay's settings for a frame of the picture's size (its centre the rectangle's, its
    /// scale the rectangle's share of the picture: what `Fit` and `Crop` are for a frame of the picture's shape).
    /// The export places a track by [`placement`](VideoCompositorSettings::placement), which knows the frame's size.
    fn overlay_settings(&self, input_id: usize, _presentation_time_us: i64) -> StaticOverlaySettings {
        let t = self.track(input_id);
        let r = t.rect;
        let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        StaticOverlaySettings::Builder()
            .set_background_frame_anchor(cx * 2.0 - 1.0, 1.0 - cy * 2.0)
            .set_scale(r.right - r.left, r.bottom - r.top)
            .set_alpha_scale(if t.visible { t.alpha } else { 0.0 })
            .build()
    }

    fn shows_input(&self, input_id: usize) -> bool {
        self.track(input_id).shows()
    }

    fn placement(
        &self,
        input_id: usize,
        _presentation_time_us: i64,
        frame_size: (f32, f32),
        _input_size: (f32, f32),
        output_size: (f32, f32),
    ) -> LayerPlacement {
        let t = self.track(input_id);
        let rect = t.rect_in(output_size);
        let (fw, fh) = (frame_size.0.max(1.0), frame_size.1.max(1.0));
        let (rw, rh) = (rect.right - rect.left, rect.bottom - rect.top);
        let s = t.fit.compute_scale_factor(Size::new(fw, fh), Size::new(rw.max(0.0), rh.max(0.0)));
        let (sw, sh) = (fw * s.scale_x, fh * s.scale_y);
        let transform = Affine::scale(s.scale_x, s.scale_y)
            .then(Affine::translate(rect.left + (rw - sw) / 2.0, rect.top + (rh - sh) / 2.0));
        LayerPlacement { transform, clip: Some(rect), alpha: if t.visible { t.alpha } else { 0.0 } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_media3_s_and_a_track_layout_fits_each_track_into_its_rect() {
        let d = <dyn VideoCompositorSettings>::DEFAULT;
        assert_eq!(d.output_size(&[(0, 0), (640, 360), (320, 240)]), (640, 360));
        // (an item of another size than its sequence's first: fitted into it, centred, and that placed at its own
        // size, centred in the picture)
        let p = d.placement(1, 0, (320.0, 320.0), (640.0, 360.0), (1280.0, 720.0));
        assert_eq!(p.transform.map((0.0, 0.0)), (320.0 + 140.0, 180.0));
        assert_eq!(p.transform.map((320.0, 320.0)), (320.0 + 500.0, 540.0));
        assert_eq!(p.alpha, 1.0);

        let pip = TrackPlacement::new(Rect::new(0.5, 0.5, 1.0, 1.0)).with_fit(ContentScale::Crop).with_alpha(0.5);
        let layout = TrackLayout::new((1080, 1920), vec![pip, TrackPlacement::full_screen(), TrackPlacement::hidden()]);
        assert_eq!(layout.output_size(&[(1920, 1080)]), (1080, 1920));
        assert!(layout.shows_input(0) && layout.shows_input(1) && !layout.shows_input(2) && layout.shows_input(7));
        // A 1920 × 1080 frame cropped into the bottom right quarter (540 × 960): scaled to its height, centred.
        let p = layout.placement(0, 0, (1920.0, 1080.0), (1920.0, 1080.0), (1080.0, 1920.0));
        let s = 960.0 / 1080.0;
        let (x0, y0) = p.transform.map((0.0, 0.0));
        assert!((y0 - 960.0).abs() < 1e-3 && (x0 - (540.0 + (540.0 - 1920.0 * s) / 2.0)).abs() < 1e-3);
        assert_eq!(p.clip, Some(Rect::new(540.0, 960.0, 1080.0, 1920.0)));
        assert_eq!(p.alpha, 0.5);
        // Full screen, fitted: letterboxed at the picture's width.
        let p = layout.placement(1, 0, (1920.0, 1080.0), (1920.0, 1080.0), (1080.0, 1920.0));
        let (x0, y0) = p.transform.map((0.0, 0.0));
        let (x1, y1) = p.transform.map((1920.0, 1080.0));
        assert!(
            (x0, x1) == (0.0, 1080.0) && (y0 - (1920.0 - 607.5) / 2.0).abs() < 1e-3 && (y1 - y0 - 607.5).abs() < 1e-3
        );
        // Its overlay settings: anchored at the rectangle's centre, scaled by its share.
        let o = layout.overlay_settings(0, 0);
        assert_eq!((o.background_frame_anchor, o.scale, o.alpha_scale), ((0.5, -0.5), (0.5, 0.5), 0.5));
        assert_eq!(layout.overlay_settings(2, 0).alpha_scale, 0.0);
    }
}
