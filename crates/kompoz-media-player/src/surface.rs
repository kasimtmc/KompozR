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
use kompoz_media_engine::{ExternalFrame, OutputChange, VideoOutput};
use kompoz_runtime::{MutableState, kompozable, mutable_state_of, remember};
use kompoz_text::{TextAlign, TextStyle};
use kompoz_ui::platform::LocalInspectionMode;
use kompoz_ui::window::{Dialog, DialogProperties};
use kompoz_ui::{Alignment, Modifier};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The frames of an output as a bitmap, and a state bumped with each (what the drawing reads: drawn again then).
struct Frames {
    bitmap: RefCell<Option<ImageBitmap>>,
    tick: MutableState<u64>,
    seen: Cell<u64>,
}

/// Shows `player_state`'s video (Nucleus's `VideoPlayerSurface`): its frames scaled into the surface as
/// `content_scale` says (centred; `Fit` by default), the subtitles over them, and `overlay` (the app's controls, its
/// information) over all of it, filling the surface. While the state is
/// [fullscreen](VideoPlayerState::is_fullscreen) the video, its subtitles and the overlay move into a dialog covering
/// the window (Esc or Back leaves it). In a preview, a placeholder saying what it is.
///
/// Kotlin: `VideoPlayerSurface(playerState: VideoPlayerState, modifier: Modifier = Modifier, contentScale: ContentScale = ContentScale.Fit, overlay: @Composable () -> Unit = {})`
#[kompozable]
pub fn VideoPlayerSurface(
    player_state: Rc<dyn VideoPlayerState>,
    #[default(Modifier)] modifier: Modifier,
    #[default(ContentScale::Fit)] content_scale: ContentScale,
    #[default(|| {})] overlay: impl Fn() + 'static,
) {
    let overlay: Rc<dyn Fn()> = Rc::new(overlay);
    if LocalInspectionMode.current() {
        VideoPlayerSurfacePreview(modifier, "VideoPlayerSurface (preview)".to_string(), overlay);
        return;
    }
    let fullscreen = player_state.is_fullscreen();
    VideoSurfaceLayout(player_state.clone(), modifier, overlay.clone(), content_scale.clone(), !fullscreen);
    if fullscreen {
        let state = player_state.clone();
        FullScreenLayout(
            Modifier,
            Rc::new(move || state.set_is_fullscreen(false)),
            Rc::new(move || {
                VideoSurfaceLayout(
                    player_state.clone(),
                    Modifier.fill_max_size(),
                    overlay.clone(),
                    content_scale.clone(),
                    true,
                );
            }),
        );
    }
}

/// What every platform's surface draws (Nucleus's `VideoSurfaceLayout`): the video (when `show_video`: not where
/// it went fullscreen from), the external subtitles, the media's own cues in the same style, and the overlay, stacked
/// in a box.
#[kompozable]
fn VideoSurfaceLayout(
    player_state: Rc<dyn VideoPlayerState>,
    modifier: Modifier,
    overlay: Rc<dyn Fn()>,
    content_scale: ContentScale,
    show_video: bool,
) {
    let s = player_state;
    Box(
        modifier = modifier,
        content_alignment = Alignment::Center,
        content = move || {
            let output = s.playback().video_output();
            if show_video && s.has_media() {
                VideoFrames(output, content_scale.clone());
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

/// The frames of `output` drawn filling the space, scaled by `content_scale` and centred (cut where they go past).
#[kompozable]
fn VideoFrames(output: Option<VideoOutput>, content_scale: ContentScale) {
    let frames: Rc<Frames> =
        remember(|| Rc::new(Frames { bitmap: RefCell::new(None), tick: mutable_state_of(0), seen: Cell::new(0) }));
    {
        let frames = frames.clone();
        let output = output.clone();
        LaunchedEffect(output.clone(), async move {
            let Some(output) = output else { return };
            loop {
                let seen = frames.seen.get();
                let generation = std::future::poll_fn(|cx| output.poll_change(seen, cx.waker())).await;
                frames.seen.set(generation);
                match output.take_change() {
                    Some(OutputChange::Frame(frame)) => show_frame(&frames, frame.width, frame.height, frame.rgba),
                    Some(OutputChange::External(frame)) => show_external(&frames, frame),
                    // (the session released: its picture gone — a page's element no longer there to copy from)
                    Some(OutputChange::Cleared) => {
                        frames.bitmap.replace(None);
                        frames.tick.set(frames.tick.peek().wrapping_add(1));
                    }
                    None => {}
                }
            }
        });
    }
    let drawn = frames.clone();
    Box(modifier = Modifier.fill_max_size().clip_to_bounds().draw_behind(move |d| {
        let _ = drawn.tick.get(); // (drawn again with each frame)
        let bitmap = drawn.bitmap.borrow();
        let Some(image) = bitmap.as_ref() else { return };
        let src = Size::new(image.width() as f32, image.height() as f32);
        let dst = d.size();
        if src.width <= 0.0 || src.height <= 0.0 || dst.width <= 0.0 || dst.height <= 0.0 {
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

/// Puts a frame into the bitmap (a new one when its size changed) and asks for it to be drawn.
fn show_frame(frames: &Frames, width: i32, height: i32, rgba: Vec<u8>) {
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

/// Puts a frame the renderer copies from the page into the bitmap (a new one when its size changed: the copy is of
/// the bitmap's size) and asks for it to be drawn: the decoder's picture never comes into the app's memory.
fn show_external(frames: &Frames, frame: ExternalFrame) {
    let mut slot = frames.bitmap.borrow_mut();
    let fits = slot.as_ref().is_some_and(|b| b.width() == frame.width && b.height() == frame.height);
    if !fits {
        *slot = ImageBitmap::try_new(frame.width, frame.height, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
    }
    if let Some(bitmap) = slot.as_ref() {
        bitmap.show_external(frame.source);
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
