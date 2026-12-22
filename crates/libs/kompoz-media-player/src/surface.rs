//! The video player's surface (Nucleus's `VideoPlayerSurface`, its common `VideoSurfaceLayout` and fullscreen
//! layout): the session's frames drawn as ordinary content — clipped, turned, drawn over as anything else — scaled as
//! asked, with the subtitles (external ones and the media's own cues) and the app's overlay over them; fullscreen,
//! the same in a dialog covering the window.

#![allow(non_snake_case)]

use crate::state::VideoPlayerState;
use crate::subtitle::ComposeSubtitleLayer;
use kompoz_coroutines::LaunchedEffect;
use kompoz_foundation::prelude::*;
use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::{
    Color, ContentScale, FilterQuality, ImageBitmap, ImageBitmapConfig, IntOffset, IntSize, Size, UnitExt,
};
use kompoz_media_engine::{GpuVideoFrame, OutputChange, VideoFrame, VideoOutput};
use kompoz_runtime::{MutableState, kompozable, mutable_state_of, remember};
use kompoz_text::{TextAlign, TextStyle};
use kompoz_ui::platform::LocalInspectionMode;
use kompoz_ui::window::{Dialog, DialogProperties};
use kompoz_ui::{Alignment, Modifier};
use kompoz_video::VideoBitmap;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The frames of an output as a bitmap, how wide its pixels are shown, and a state bumped with each (what the
/// drawing reads: drawn again then).
struct Frames {
    bitmap: RefCell<Option<ImageBitmap>>,
    /// The latest frame's pixels' aspect ratio (anamorphic video's are wider than high; 1: square).
    pixel_aspect_ratio: Cell<f32>,
    tick: MutableState<u64>,
    seen: Cell<u64>,
    /// (stage 18) What the video effects' text overlays are laid out with (made when first drawn).
    overlay_text: std::cell::OnceCell<kompoz_media_effect::OverlayText>,
    /// (stage 20) The frame in memory showing now (none: a decoder's frame, or none), drawn again as what it is
    /// drawn through changes.
    memory: RefCell<Option<MemoryFrame>>,
}

/// (stage 20) A frame in memory a surface shows: its size, its pixels' aspect ratio, and its pixels where the
/// surface keeps them (shown through a colour transform or a look: a decoder's frame of them is; none: the bitmap
/// holds them as they are).
#[derive(Clone)]
struct MemoryFrame {
    width: i32,
    height: i32,
    pixel_aspect_ratio: f32,
    rgba: Option<Arc<Vec<u8>>>,
}

/// A frame in memory's pixels shared as a decoder's frame's plane.
struct SharedPixels(Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedPixels {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Shows `player_state`'s video (Nucleus's `VideoPlayerSurface`): its frames scaled into the surface as
/// `content_scale` says (centred; `Fit` by default), the subtitles over them, and `overlay` (the app's controls, its
/// information) over all of it, filling the surface. While the state is
/// [fullscreen](VideoPlayerState::is_fullscreen) the video, its subtitles and the overlay move into a dialog covering
/// the window (Esc or Back leaves it). In a preview, a placeholder saying what it is.
///
/// `surface_type` (stage 17 V7; media3's PlayerSurface `surfaceType`): [`VideoSurfaceType::Texture`] (the default)
/// draws the frames as content, as above — the decoder's buffers imported by the renderer, clipped, transformed,
/// blended and under effects as anything drawn; [`VideoSurfaceType::NativeLayer`] shows the video in a surface of the
/// system's own under the window (Android's SurfaceView), composited by the system — the least power, the system's
/// HDR —, the surface leaving a hole for it: KompozR's clips, transforms, alpha and effects don't reach the picture
/// (the subtitles and the overlay are still drawn over it); (stage 18) it is scaled as `content_scale` says, as the
/// frames drawn as content are (the surface as big as the picture, cut by the surface's box where it goes past).
/// Where the platform has no such surface the frames are drawn as content.
///
/// Kotlin: `VideoPlayerSurface(playerState: VideoPlayerState, modifier: Modifier = Modifier, contentScale: ContentScale = ContentScale.Fit, surfaceType: VideoSurfaceType = VideoSurfaceType.Texture, overlay: @Composable () -> Unit = {})`
#[kompozable]
pub fn VideoPlayerSurface(
    player_state: Rc<dyn VideoPlayerState>,
    #[default(Modifier)] modifier: Modifier,
    #[default(ContentScale::Fit)] content_scale: ContentScale,
    #[default(VideoSurfaceType::Texture)] surface_type: VideoSurfaceType,
    #[default(|| {})] overlay: impl Fn() + 'static,
) {
    let overlay: Rc<dyn Fn()> = Rc::new(overlay);
    if LocalInspectionMode.current() {
        VideoPlayerSurfacePreview(modifier, "VideoPlayerSurface (preview)".to_string(), overlay);
        return;
    }
    // (stage 19) The activity it is shown in: the player's picture-in-picture where the video has none of its own,
    // for a player made outside a composition too (a ViewModel's).
    if let Some(activity) = kompoz_lifecycle::LocalActivity.current() {
        player_state.set_activity(Some(activity));
    }
    // The frames are taken here, where the surface stays while it goes fullscreen and back: the picture drawn in the
    // dialog is the one shown in the page (a paused video's frame too, which no new frame would bring).
    let frames = rememberFrames(player_state.playback().video_output());
    let fullscreen = player_state.is_fullscreen();
    VideoSurfaceLayout(
        player_state.clone(),
        frames.clone(),
        modifier,
        overlay.clone(),
        content_scale.clone(),
        surface_type,
        !fullscreen,
    );
    if fullscreen {
        let state = player_state.clone();
        FullScreenLayout(
            Modifier,
            Rc::new(move || state.set_is_fullscreen(false)),
            Rc::new(move || {
                VideoSurfaceLayout(
                    player_state.clone(),
                    frames.clone(),
                    Modifier.fill_max_size(),
                    overlay.clone(),
                    content_scale.clone(),
                    surface_type,
                    true,
                );
            }),
        );
    }
}

/// How a video surface shows its picture (media3's PlayerSurface `surfaceType`): drawn as KompozR's content, its
/// frames imported by the renderer (`TextureView`'s way), or in a surface of the system's own under the window
/// (`SurfaceView`'s way). See [`VideoPlayerSurface`].
///
/// Kotlin: `VideoSurfaceType`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum VideoSurfaceType {
    #[default]
    Texture,
    NativeLayer,
}

/// media3's names of the two (`SURFACE_TYPE_SURFACE_VIEW`).
pub const SURFACE_TYPE_SURFACE_VIEW: VideoSurfaceType = VideoSurfaceType::NativeLayer;
/// media3's names of the two (`SURFACE_TYPE_TEXTURE_VIEW`).
pub const SURFACE_TYPE_TEXTURE_VIEW: VideoSurfaceType = VideoSurfaceType::Texture;

/// (stage 18) The size (px) of the picture of a `video` (its shown size, px; none: not known yet) laid out in a space
/// of `constraints` as `content_scale` says — what [`VideoFrames`] draws it at (FillBounds, or no size yet: the
/// space). An unbounded side is the picture's shape of the bounded one (both unbounded: its own size).
fn picture_size(content_scale: &ContentScale, video: (i32, i32), constraints: kompoz_ui::unit::Constraints) -> IntSize {
    let c = constraints;
    let side = |bounded: bool, max: i32, min: i32| if bounded { max } else { min };
    let (vw, vh) = video;
    if vw <= 0 || vh <= 0 {
        return IntSize::new(side(c.has_bounded_width(), c.max_width, c.min_width), {
            side(c.has_bounded_height(), c.max_height, c.min_height)
        });
    }
    let (vw, vh) = (vw as f32, vh as f32);
    let dst = match (c.has_bounded_width(), c.has_bounded_height()) {
        (true, true) => Size::new(c.max_width as f32, c.max_height as f32),
        (true, false) => Size::new(c.max_width as f32, c.max_width as f32 * vh / vw),
        (false, true) => Size::new(c.max_height as f32 * vw / vh, c.max_height as f32),
        (false, false) => Size::new(vw, vh),
    };
    if dst.width <= 0.0 || dst.height <= 0.0 {
        return IntSize::new(0, 0);
    }
    let scale = content_scale.compute_scale_factor(Size::new(vw, vh), dst);
    IntSize::new((vw * scale.scale_x).round() as i32, (vh * scale.scale_y).round() as i32)
}

/// (stage 18) A native layer's place: the space filled and clipped (`content` in it, centred), `content` laid out
/// as big as the picture of `playback`'s video is with `content_scale` — past the space where the picture goes past
/// it (Crop, FillWidth, FillHeight: the space cuts it), as [`VideoFrames`] draws it. The layer goes where `content`
/// is, its part that shows what the space leaves of it; the system's surface fills it with the video, stretched.
#[kompozable]
fn PictureBox(
    playback: kompoz_media_engine::MediaPlaybackState,
    content_scale: ContentScale,
    content: Rc<dyn Fn(Modifier)>,
) {
    let video = (playback.video_width(), playback.video_height());
    let sized = Modifier.layout(move |scope, measurable, constraints| {
        let size = picture_size(&content_scale, video, constraints);
        let placeable = measurable.measure(kompoz_ui::unit::Constraints::fixed(size.width, size.height));
        // (larger than the space: centred over it by the parent, as a required size is)
        scope.layout(size.width, size.height, move |p| p.place(&placeable, 0, 0))
    });
    Box(
        modifier = Modifier.fill_max_size().clip_to_bounds(),
        content_alignment = Alignment::Center,
        content = move || content(sized.clone()),
    );
}

/// The video in a surface of the system's own (an AndroidExternalSurface: Android's SurfaceView behind the window,
/// the composable's place a hole), the session told to decode into it while it lives; as big as the picture is with
/// `content_scale` ([`PictureBox`]: the SurfaceView cut to the part that shows), the video filling it.
#[kompozable]
fn NativeVideoLayer(playback: kompoz_media_engine::MediaPlaybackState, content_scale: ContentScale) {
    use kompoz_foundation::external_surface::AndroidExternalSurface;
    use kompoz_media_engine::NativeVideoSurface;
    let p = playback.clone();
    kompoz_runtime::DisposableEffect((), move || {
        let p = p.clone();
        kompoz_runtime::on_dispose(move || {
            p.set_native_video_surface(None);
        })
    });
    let p = playback.clone();
    PictureBox(
        playback,
        content_scale,
        Rc::new(move |modifier| {
            let p = p.clone();
            AndroidExternalSurface(
                modifier = modifier,
                on_init = move |scope| {
                    let p = p.clone();
                    scope.on_surface(move |_, surface, _, _| {
                        let p = p.clone();
                        async move {
                            p.set_native_video_surface(Some(NativeVideoSurface::Android {
                                surface: surface.java_surface() as usize,
                            }));
                            let q = p.clone();
                            surface.on_destroyed(move |_| {
                                q.set_native_video_surface(None);
                            });
                        }
                    });
                },
            );
        }),
    );
}

/// The window's native layer for this surface while it is there (remembered: made once, if `wanted` as it is first
/// composed, dropped as it leaves), none where the platform has none.
#[kompozable]
fn desktop_layer(wanted: bool) -> Option<Rc<dyn kompoz_ui::platform::NativeLayer>> {
    let platform = kompoz_ui::platform::LocalPlatform.current().get();
    remember(move || if wanted { platform.native_layer() } else { None })
}

/// The video in a native layer of the window's under its content (a Wayland subsurface, a Core Animation layer, a
/// DirectComposition visual, a page's element): the composable a transparent hole over it (what is drawn under it
/// cleared, what is drawn over it after kept), the layer placed where the composable is and the session told to
/// show its video there, as big as the picture is with `content_scale` ([`PictureBox`]: the layer cut to the part
/// that shows, the hole only where the picture is), the video filling it.
#[kompozable]
fn DesktopVideoLayer(
    playback: kompoz_media_engine::MediaPlaybackState,
    content_scale: ContentScale,
    layer: Rc<dyn kompoz_ui::platform::NativeLayer>,
) {
    let p = playback.clone();
    PictureBox(playback, content_scale, Rc::new(move |modifier| DesktopLayerHole(p.clone(), layer.clone(), modifier)));
}

/// [`DesktopVideoLayer`]'s hole, laid out by `modifier`: the layer placed where it is, the session told of it.
#[kompozable]
fn DesktopLayerHole(
    playback: kompoz_media_engine::MediaPlaybackState,
    layer: Rc<dyn kompoz_ui::platform::NativeLayer>,
    modifier: Modifier,
) {
    use kompoz_graphics::{BlendMode, Color, IntRect, Offset};
    use kompoz_media_engine::{NativeVideoSurface, PicturePart};
    use kompoz_ui::draw::Fill;
    use kompoz_ui::platform::NativeLayerHandle;
    let told: Rc<Cell<Option<NativeVideoSurface>>> = remember(|| Rc::new(Cell::new(None)));
    let placed = Rc::new(Cell::new(None));
    let covered = layer.clone();
    let m = modifier
        .on_globally_positioned(move |c| {
            let at = c.position_in_window();
            let size = c.size();
            let (left, top) = (at.x.round() as i32, at.y.round() as i32);
            let bounds = IntRect::new(left, top, left + size.width, top + size.height);
            let shown = c.bounds_in_window();
            let visible = (shown.width() > 0.0 && shown.height() > 0.0).then(|| {
                IntRect::new(
                    (shown.left - at.x).round() as i32,
                    (shown.top - at.y).round() as i32,
                    (shown.right - at.x).round() as i32,
                    (shown.bottom - at.y).round() as i32,
                )
            });
            if placed.get() == Some((bounds, visible)) {
                return;
            }
            placed.set(Some((bounds, visible)));
            layer.place(bounds, visible);
            let (lw, lh) = layer.size();
            let surface = match layer.handle() {
                // (the surface cut to the part that shows: the rest of the picture cut away by the session)
                NativeLayerHandle::Wayland { display, surface } => {
                    let v = visible.unwrap_or_default();
                    let part = PicturePart {
                        width: size.width,
                        height: size.height,
                        left: v.left,
                        top: v.top,
                        right: v.right,
                        bottom: v.bottom,
                    };
                    NativeVideoSurface::Wayland { display, surface, width: lw, height: lh, part }
                }
                NativeLayerHandle::AppKit { layer } => NativeVideoSurface::AppKit { layer },
                NativeLayerHandle::DirectComposition { device, visual } => {
                    NativeVideoSurface::DirectComposition { device, visual, width: lw, height: lh }
                }
                NativeLayerHandle::Web { element } => NativeVideoSurface::Web { element },
                NativeLayerHandle::X11 { window } => NativeVideoSurface::X11 { window, width: lw, height: lh },
            };
            if lw > 0 && lh > 0 && told.get() != Some(surface) {
                told.set(Some(surface));
                playback.set_native_video_surface(Some(surface));
            }
        })
        // (what the app draws over the picture — not the overlay's box, its drawing: X11's layer over the content
        // cut there)
        .on_drawn_over_changed(move |occlusions: &[IntRect]| covered.set_covered(occlusions))
        .draw_behind(move |d| {
            d.draw_rect_with(Color::Black, Offset::Zero, d.size(), 1.0, Fill, None, BlendMode::Clear);
        });
    Spacer(m);
}

/// The frames of `output`, taken as they come: the latest in a bitmap of their size (a new output's first frame
/// replaces the last one's), what a surface draws.
#[kompozable]
fn rememberFrames(output: Option<VideoOutput>) -> Rc<Frames> {
    let frames: Rc<Frames> = remember(|| {
        Rc::new(Frames {
            bitmap: RefCell::new(None),
            pixel_aspect_ratio: Cell::new(1.0),
            tick: mutable_state_of(0),
            seen: Cell::new(0),
            overlay_text: std::cell::OnceCell::new(),
            memory: RefCell::new(None),
        })
    });
    let taken = frames.clone();
    LaunchedEffect(output.clone(), async move {
        let frames = taken;
        // (no session: no picture — the next media's first frame isn't preceded by the last one's)
        let Some(output) = output else {
            frames.memory.replace(None);
            if frames.bitmap.replace(None).is_some() {
                frames.tick.set(frames.tick.peek().wrapping_add(1));
            }
            return;
        };
        // (another output's generations start over)
        frames.seen.set(0);
        // (stage 19) A surface new to the output starts with the picture showing now, taken by a surface before it
        // or not: the page's surface again after picture-in-picture, a paused video's — no new frame would bring it.
        if let Some((generation, frame)) = output.current_video() {
            frames.seen.set(generation);
            show_video(&frames, frame);
        }
        loop {
            let seen = frames.seen.get();
            let generation = std::future::poll_fn(|cx| output.poll_change(seen, cx.waker())).await;
            frames.seen.set(generation);
            match output.take_change() {
                Some(OutputChange::Frame(frame)) => show_memory_frame(&frames, &output, frame),
                Some(OutputChange::Video(frame)) => {
                    frames.memory.replace(None);
                    show_video(&frames, frame);
                }
                // (the session released: its picture gone — a page's element no longer there to copy from)
                Some(OutputChange::Cleared) => {
                    frames.memory.replace(None);
                    frames.bitmap.replace(None);
                    frames.tick.set(frames.tick.peek().wrapping_add(1));
                }
                // (stage 20) what the frame in memory showing is drawn through changed: drawn again
                None => show_memory_again(&frames, &output),
            }
        }
    });
    frames
}

/// What every platform's surface draws (Nucleus's `VideoSurfaceLayout`): the video (when `show_video`: not where
/// it went fullscreen from), the external subtitles, the media's own cues in the same style, and the overlay, stacked
/// in a box.
#[kompozable]
fn VideoSurfaceLayout(
    player_state: Rc<dyn VideoPlayerState>,
    frames: Rc<Frames>,
    modifier: Modifier,
    overlay: Rc<dyn Fn()>,
    content_scale: ContentScale,
    surface_type: VideoSurfaceType,
    show_video: bool,
) {
    let s = player_state;
    // (the window's native layer kept while the surface is: not made again as the media is opened, reopened or its
    // sink changed)
    let native = surface_type == VideoSurfaceType::NativeLayer;
    let external = kompoz_foundation::external_surface::has_external_surface_factory();
    let layer = desktop_layer(native && show_video && !external);
    // (the session told no surface only as the layer goes, not as its composable leaves while the media is opened
    // again: the same surface told again then changes nothing)
    if layer.is_some() {
        let p = s.playback();
        kompoz_runtime::DisposableEffect((), move || {
            let p = p.clone();
            kompoz_runtime::on_dispose(move || {
                p.set_native_video_surface(None);
            })
        });
    }
    Box(
        modifier = modifier,
        content_alignment = Alignment::Center,
        content = move || {
            if show_video && s.has_media() {
                if native && external {
                    NativeVideoLayer(s.playback(), content_scale.clone());
                } else if let Some(layer) = layer.clone() {
                    DesktopVideoLayer(s.playback(), content_scale.clone(), layer);
                } else {
                    VideoFrames(frames.clone(), content_scale.clone(), s.clone());
                }
            }
            let track = s.current_subtitle_track();
            if s.has_media() && s.subtitles_enabled() && track.is_some() {
                ComposeSubtitleLayer(
                    current_time_ms = (s.current_time() * 1000.0) as i64,
                    duration_ms = (s.duration() * 1000.0) as i64,
                    is_playing = s.is_playing(),
                    subtitle_track = track,
                    subtitles_enabled = s.subtitles_enabled(),
                    text_style = s.subtitle_text_style(),
                    background_color = s.subtitle_background_color(),
                );
            }
            // Subtitles carried by the media itself (a selected text track): the same style.
            let cues = s.cues();
            if s.has_media() && !cues.is_empty() {
                let style = TextStyle { text_align: TextAlign::Center, ..s.subtitle_text_style() };
                let background = s.subtitle_background_color();
                Box(
                    modifier = Modifier.fill_max_size().padding_sides(bottom = 24.dp()),
                    content_alignment = Alignment::BottomCenter,
                    content = move || {
                        BasicText(
                            cues.join("\n"),
                            style = style.clone(),
                            modifier = Modifier.background(background).padding(6.dp()),
                        );
                    },
                );
            }
            let overlay = overlay.clone();
            Box(modifier = Modifier.fill_max_size(), content = move || overlay());
        },
    );
}

/// The frames drawn filling the space, scaled by `content_scale` and centred (cut where they go past):
/// the picture's size is the one it is shown at — its pixels' aspect ratio applied, so an anamorphic picture is
/// scaled as wide as it is meant to be, never as it is stored.
///
/// (stage 18) With video effects set ([`VideoPlayerState::set_video_effects`]) the frames are drawn through them —
/// their geometry, their overlays at the position playing (their colours are the output's look) — and what they give
/// is scaled so.
#[kompozable]
fn VideoFrames(frames: Rc<Frames>, content_scale: ContentScale, state: Rc<dyn VideoPlayerState>) {
    let drawn = frames.clone();
    Box(modifier = Modifier.fill_max_size().clip_to_bounds().draw_behind(move |d| {
        let _ = drawn.tick.get(); // (drawn again with each frame)
        let bitmap = drawn.bitmap.borrow();
        let Some(image) = bitmap.as_ref() else { return };
        let par = drawn.pixel_aspect_ratio.get();
        let par = if par.is_finite() && par > 0.0 { par } else { 1.0 };
        let src = Size::new(image.width() as f32 * par, image.height() as f32);
        let dst = d.size();
        if src.width <= 0.0 || src.height <= 0.0 || dst.width <= 0.0 || dst.height <= 0.0 {
            return;
        }
        let effects = state.video_effects();
        if !effects.is_empty() {
            use kompoz_media_effect::Affine;
            let t_us = (state.current_time() * 1_000_000.0) as i64;
            let plan = effects.plan(src.width, src.height, t_us);
            let (pw, ph) = plan.output_size();
            if pw <= 0.0 || ph <= 0.0 {
                return;
            }
            let scale = content_scale.compute_scale_factor(Size::new(pw, ph), dst);
            let (w, h) = (pw * scale.scale_x, ph * scale.scale_y);
            let origin = d.origin();
            let place = Affine::scale(scale.scale_x, scale.scale_y)
                .then(Affine::translate(origin.x + (dst.width - w) / 2.0, origin.y + (dst.height - h) / 2.0));
            let text = drawn.overlay_text.get_or_init(kompoz_media_effect::OverlayText::system);
            effects.draw(d.context(), Some(image), &plan, place, t_us, false, text);
            return;
        }
        let scale = content_scale.compute_scale_factor(src, dst);
        let (w, h) = (src.width * scale.scale_x, src.height * scale.scale_y);
        let at = IntOffset::new(((dst.width - w) / 2.0).round() as i32, ((dst.height - h) / 2.0).round() as i32);
        let size = IntSize::new(image.width(), image.height());
        d.draw_image_rect(
            image,
            IntOffset::Zero,
            size,
            at,
            IntSize::new(w.round() as i32, h.round() as i32),
            filter_quality = FilterQuality::Low,
        );
    }));
}

/// (stage 20) A frame in memory shown: through the output's colour transform and look where it has them (the video
/// effects' colours: HSL, colour matrices, LUTs), as a decoder's frame of its pixels the renderer converts through
/// their LUT — as every decoder's frame is, the picture the same whichever way the frames come (Android's players
/// give frames in memory where the renderer is OpenGL ES) —; else its pixels into the bitmap as they are.
fn show_memory_frame(frames: &Frames, output: &VideoOutput, frame: VideoFrame) {
    let VideoFrame { width, height, rgba, pixel_aspect_ratio } = frame;
    if output.has_transform() {
        let memory = MemoryFrame { width, height, pixel_aspect_ratio, rgba: Some(Arc::new(rgba)) };
        show_memory_graded(frames, output, &memory);
        frames.memory.replace(Some(memory));
    } else {
        frames.memory.replace(Some(MemoryFrame { width, height, pixel_aspect_ratio, rgba: None }));
        show_frame(frames, VideoFrame { width, height, rgba, pixel_aspect_ratio });
    }
}

/// (stage 20) The frame in memory showing drawn again through the output's colour transform and look as they are
/// now (its pixels the bitmap's where it was shown as it is; a decoder's frame of them stays one, without a LUT
/// when there is none now: the same picture, nothing copied).
fn show_memory_again(frames: &Frames, output: &VideoOutput) {
    let Some(mut memory) = frames.memory.borrow().clone() else { return };
    if memory.rgba.is_none() {
        if !output.has_transform() {
            return;
        }
        let Some(pixels) = frames.bitmap.borrow().as_ref().map(ImageBitmap::pixels) else { return };
        if pixels.len() != memory.width as usize * memory.height as usize * 4 {
            return;
        }
        memory.rgba = Some(pixels);
    }
    show_memory_graded(frames, output, &memory);
    frames.memory.replace(Some(memory));
}

/// (stage 20) A frame in memory's pixels shown as a decoder's frame (RGBA, SDR: shown as they are without a LUT)
/// given the output's LUT.
fn show_memory_graded(frames: &Frames, output: &VideoOutput, memory: &MemoryFrame) {
    use kompoz_video::{PlaneLayout, VideoBuffer, VideoColor, VideoPixelFormat};
    let Some(rgba) = memory.rgba.clone() else { return };
    let (width, height) = (memory.width, memory.height);
    let planes = vec![PlaneLayout { offset: 0, stride: width.max(0) as usize * 4 }];
    let buffer = VideoBuffer::Planes { data: Box::new(SharedPixels(rgba)), planes };
    let mut frame = GpuVideoFrame::new(width, height, VideoPixelFormat::Rgba8, VideoColor::BT709, buffer, None);
    frame.display_size = (kompoz_media_engine::engine::display_width(width, memory.pixel_aspect_ratio), height);
    output.apply_transform(&frame);
    show_video(frames, Arc::new(frame));
}

/// Puts a frame into the bitmap (a new one when its size changed) and asks for it to be drawn.
fn show_frame(frames: &Frames, frame: VideoFrame) {
    let VideoFrame { width, height, rgba, pixel_aspect_ratio } = frame;
    frames.pixel_aspect_ratio.set(pixel_aspect_ratio);
    let mut slot = frames.bitmap.borrow_mut();
    let fits = slot.as_ref().is_some_and(|b| b.width() == width && b.height() == height);
    if !fits {
        *slot = ImageBitmap::try_new(width, height, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
    }
    if let Some(bitmap) = slot.as_ref() {
        bitmap.replace_pixels(rgba);
    }
    drop(slot);
    frames.tick.set(frames.tick.peek().wrapping_add(1));
}

/// Puts a decoder's frame into the bitmap (a new one when the size it is shown at changed: the renderer converts it
/// at the bitmap's size, its pixels' aspect ratio applied there) and asks for it to be drawn: the decoder's picture
/// never comes into the app's memory, it is converted on the GPU when the bitmap is drawn.
fn show_video(frames: &Frames, frame: std::sync::Arc<GpuVideoFrame>) {
    let (width, height) = frame.display_size;
    if width <= 0 || height <= 0 {
        return;
    }
    // (the bitmap is the size it is shown at: its pixels square)
    frames.pixel_aspect_ratio.set(1.0);
    let mut slot = frames.bitmap.borrow_mut();
    let fits = slot.as_ref().is_some_and(|b| b.width() == width && b.height() == height);
    if !fits {
        *slot = ImageBitmap::try_new(width, height, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
    }
    if let Some(bitmap) = slot.as_ref() {
        bitmap.show_video_frame(frame);
    }
    drop(slot);
    frames.tick.set(frames.tick.peek().wrapping_add(1));
}

/// What a preview shows in a surface's place (Nucleus's `VideoPlayerSurfacePreview`): `message` on a faint box, the
/// overlay over it.
#[kompozable]
fn VideoPlayerSurfacePreview(modifier: Modifier, message: String, overlay: Rc<dyn Fn()>) {
    let faint = kompoz_runtime::named_args!(Color::Black.copy(alpha = 0.08));
    Box(
        modifier = modifier.background(faint),
        content_alignment = Alignment::Center,
        content = move || {
            BasicText(message.clone(), style = TextStyle { color: Color::Gray, ..TextStyle::Default });
            let overlay = overlay.clone();
            Box(modifier = Modifier.fill_max_size(), content = move || overlay());
        },
    );
}

/// A dialog covering the window, black, with `content` (Nucleus's `FullScreenLayout`): Esc and Back leave it
/// (`on_dismiss_request`), a press outside can't (there is no outside).
#[kompozable]
fn FullScreenLayout(modifier: Modifier, on_dismiss_request: Rc<dyn Fn()>, content: Rc<dyn Fn()>) {
    Dialog(
        on_dismiss_request = move || on_dismiss_request(),
        properties = DialogProperties(
            use_platform_default_width = false,
            dismiss_on_back_press = true,
            dismiss_on_click_outside = false,
        ),
        content = move || {
            let content = content.clone();
            Box(modifier = modifier.clone().fill_max_size().background(Color::Black), content = move || content());
        },
    );
}
