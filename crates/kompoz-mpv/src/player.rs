//! The composable showing an mpv player's video ([`MpvPlayer`]): drawn by mpv's render API into frames KompozR
//! composites, or in a native layer of the window's (X11: mpv's own window, its `wid` the layer's; Wayland: a
//! subsurface mpv's render API draws into).

#![allow(non_snake_case)]

use crate::render::{Placement, RenderThread, TargetKind};
use crate::state::MpvPlayerState;
use kompoz_coroutines::LaunchedEffect;
use kompoz_foundation::prelude::*;
use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::{
    BlendMode, Color, ContentScale, FilterQuality, ImageBitmap, ImageBitmapConfig, IntOffset, IntRect, IntSize, Offset,
    Size, UnitExt,
};
use kompoz_runtime::{DisposableEffect, MutableState, kompozable, mutable_state_of, on_dispose, remember};
use kompoz_text::TextStyle;
use kompoz_ui::draw::Fill;
use kompoz_ui::platform::{LocalInspectionMode, LocalPlatform, NativeLayer, NativeLayerHandle};
use kompoz_ui::unit::Constraints;
use kompoz_ui::{Alignment, Modifier};
use kompoz_video::VideoBitmap;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How an [`MpvPlayer`] shows its video (as `VideoPlayerSurface`'s `surfaceType`).
///
/// Kotlin: `MpvSurfaceType`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum MpvSurfaceType {
    /// Drawn by mpv's render API into frames KompozR draws as its content: clipped, transformed, faded, drawn over
    /// as anything (Linux: OpenGL into dmabufs KompozR's renderer imports — no copy —, else read back; elsewhere
    /// mpv's software renderer). Every desktop.
    #[default]
    Texture,
    /// In a native layer of the window's, composited by the system, the composable a transparent hole over it
    /// (what the app draws over it shows over the picture; KompozR's clips, transforms and alpha don't reach it):
    /// on X11 mpv's own window in the layer's (mpv's `wid`: its own output, its own timing), on Wayland a
    /// subsurface mpv's render API draws into (EGL). Elsewhere, or where the layer can't be made, as `Texture`.
    NativeLayer,
}

/// The frames shown, and a count bumped with each (what the drawing reads).
struct Frames {
    bitmap: RefCell<Option<ImageBitmap>>,
    tick: MutableState<u64>,
}

/// What shows the video while the composable is there.
enum Output {
    /// mpv's render API on a thread (frames, or a Wayland layer's surface).
    Thread(RenderThread),
    /// X11: mpv's own window in the layer's (mpv's `wid`), given back to the render API as it goes.
    Window(crate::client::Mpv),
}

impl Drop for Output {
    fn drop(&mut self) {
        if let Output::Window(mpv) = self {
            // (mpv's window gone with the layer's: no output until the next composable)
            let _ = mpv.set_property("vo", "null");
            let _ = mpv.set_property("wid", -1i64);
        }
    }
}

/// Shows `state`'s video (mpv's picture), filling the composable as `content_scale` says (centred; `Fit` by
/// default); nothing while no video plays (the composable's own background shows). `surface_type` says how
/// ([`MpvSurfaceType`]: as KompozR's content, by default, or in a native layer). Where mpv isn't available it says
/// why, in its place; in a preview, a placeholder saying what it is. One composable at a time shows a state's video
/// (mpv has one video output): another shows nothing until the first leaves.
///
/// Kotlin: `MpvPlayer(state: MpvPlayerState, modifier: Modifier = Modifier, contentScale: ContentScale = ContentScale.Fit, surfaceType: MpvSurfaceType = MpvSurfaceType.Texture)`
#[kompozable]
pub fn MpvPlayer(
    state: MpvPlayerState,
    #[default(Modifier)] modifier: Modifier,
    #[default(ContentScale::Fit)] content_scale: ContentScale,
    #[default(MpvSurfaceType::Texture)] surface_type: MpvSurfaceType,
) {
    if LocalInspectionMode.current() {
        Message(modifier, "MpvPlayer (preview)".to_string());
        return;
    }
    let Some(mpv) = state.mpv() else {
        let why = state.error().map(|e| e.message()).unwrap_or_else(|| "mpv isn't available".into());
        Message(modifier, why);
        return;
    };
    // (a native layer that couldn't show it: as content from then on)
    let fell_back: MutableState<bool> = remember(|| mutable_state_of(false));
    let native = surface_type == MpvSurfaceType::NativeLayer && !fell_back.get();
    let layer = native_layer(native);
    let kind: Option<(TargetKind, Option<u64>)> = match layer.as_ref().map(|l| l.handle()) {
        None => Some((TargetKind::Frames, None)),
        Some(NativeLayerHandle::X11 { window }) => Some((TargetKind::Frames, Some(window))),
        Some(NativeLayerHandle::Wayland { display, surface }) => Some((TargetKind::Wayland { display, surface }, None)),
        // (the other desktops' layers: no way for mpv into them — as content)
        Some(_) => None,
    };
    let (target, window) = kind.unwrap_or((TargetKind::Frames, None));
    let layer = if kind.is_some() { layer } else { None };
    let frames: Rc<Frames> = remember(|| Rc::new(Frames { bitmap: RefCell::new(None), tick: mutable_state_of(0) }));
    let output: Rc<RefCell<Option<Output>>> = remember(|| Rc::new(RefCell::new(None)));
    // The output made as the composable enters (or its state or way changes), let go of as it leaves.
    let key = (Rc::as_ptr(&state.inner) as usize, format!("{target:?}{window:?}"));
    {
        let (state, output, frames, mpv) = (state.clone(), output.clone(), frames.clone(), mpv.clone());
        DisposableEffect(key.clone(), move || {
            let owner = !state.inner.shown.replace(true);
            if owner {
                *output.borrow_mut() = Some(match window {
                    Some(xid) => {
                        let _ = mpv.set_property("wid", xid as i64);
                        let _ = mpv.set_property("vo", "gpu");
                        state.inner.video_output.set("mpv's own window (X11)".into());
                        Output::Window(mpv.clone())
                    }
                    None => Output::Thread(RenderThread::start(mpv.clone(), target)),
                });
            }
            let (state, output, frames) = (state.clone(), output.clone(), frames.clone());
            on_dispose(move || {
                if owner {
                    output.borrow_mut().take();
                    state.inner.shown.set(false);
                    state.inner.video_output.set(String::new());
                }
                frames.bitmap.replace(None);
            })
        });
    }
    // The frames taken as they come (and what the thread draws with, once it knows).
    {
        let (output, frames, state, fell_back) = (output.clone(), frames.clone(), state.clone(), fell_back.clone());
        let wayland = matches!(target, TargetKind::Wayland { .. });
        LaunchedEffect(key, async move {
            let mut seen = 0u64;
            let mut told = false;
            loop {
                let got = std::future::poll_fn(|cx| match output.borrow().as_ref() {
                    Some(Output::Thread(t)) => t.poll_frame(seen, cx.waker()).map(Some),
                    _ => std::task::Poll::Ready(None),
                })
                .await;
                let Some((generation, frame)) = got else { return };
                seen = generation;
                if !told && let Some(Output::Thread(t)) = output.borrow().as_ref() {
                    match t.backend() {
                        Some(Ok(name)) => {
                            told = true;
                            state.inner.video_output.set(name);
                        }
                        Some(Err(why)) => {
                            told = true;
                            if wayland {
                                fell_back.set(true);
                            } else {
                                state.inner.error.set(Some(crate::client::MpvError::Unavailable {
                                    message: format!("mpv's video can't be drawn: {why}"),
                                }));
                            }
                        }
                        None => {}
                    }
                }
                if let Some(frame) = frame {
                    show_frame(&frames, frame);
                }
            }
        });
    }
    let has_video = state.video_width() > 0 && state.video_height() > 0 && !state.is_idle();
    let video = (state.video_width(), state.video_height());
    let shown = Rc::new(move || {
        if !has_video {
            return;
        }
        let (output, frames, layer) = (output.clone(), frames.clone(), layer.clone());
        PictureBox(
            video,
            content_scale.clone(),
            Rc::new(move |sized: Modifier| match layer.clone() {
                Some(layer) => LayerHole(output.clone(), layer, sized),
                None => Picture(output.clone(), frames.clone(), sized),
            }),
        );
    });
    Box(modifier = modifier, content_alignment = Alignment::Center, content = move || shown());
}

/// The window's native layer while the composable is (remembered: made once, if `wanted` as it is first composed),
/// none where the platform has none.
#[kompozable]
fn native_layer(wanted: bool) -> Option<Rc<dyn NativeLayer>> {
    let platform = LocalPlatform.current().get();
    let made: Rc<RefCell<Option<(bool, Option<Rc<dyn NativeLayer>>)>>> = remember(|| Rc::new(RefCell::new(None)));
    let mut slot = made.borrow_mut();
    if slot.as_ref().is_none_or(|(w, _)| *w != wanted) {
        *slot = Some((wanted, if wanted { platform.native_layer() } else { None }));
    }
    slot.as_ref().and_then(|(_, l)| l.clone())
}

/// The size (px) of a picture of `video`'s size laid out in `constraints` as `content_scale` says (as
/// `VideoPlayerSurface`'s): an unbounded side the picture's shape of the bounded one.
pub(crate) fn picture_size(content_scale: &ContentScale, video: (i32, i32), c: Constraints) -> IntSize {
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

/// The picture's place: the space filled and clipped, `content` laid out as big as the picture is with
/// `content_scale` (past the space where it goes past it: Crop, FillWidth, FillHeight), centred.
#[kompozable]
fn PictureBox(video: (i32, i32), content_scale: ContentScale, content: Rc<dyn Fn(Modifier)>) {
    let sized = Modifier.layout(move |scope, measurable, constraints| {
        let size = picture_size(&content_scale, video, constraints);
        let placeable = measurable.measure(Constraints::fixed(size.width, size.height));
        scope.layout(size.width, size.height, move |p| p.place(&placeable, 0, 0))
    });
    Box(
        modifier = Modifier.fill_max_size().clip_to_bounds(),
        content_alignment = Alignment::Center,
        content = move || content(sized.clone()),
    );
}

/// The largest side mpv draws a frame at (px): a picture past it (a Crop's) drawn smaller, scaled up.
const MAX_SIDE: i32 = 8192;

/// The frames drawn filling the picture's box, its size told to the render thread (mpv draws at it: its own
/// scalers, no scaling of KompozR's).
#[kompozable]
fn Picture(output: Rc<RefCell<Option<Output>>>, frames: Rc<Frames>, modifier: Modifier) {
    let m = modifier
        .on_size_changed(move |size: IntSize| {
            let (mut w, mut h) = (size.width, size.height);
            let over = w.max(h);
            if over > MAX_SIDE {
                (w, h) = (w * MAX_SIDE / over, h * MAX_SIDE / over);
            }
            if let Some(Output::Thread(t)) = output.borrow().as_ref() {
                t.place(Placement { width: w, height: h, ..Placement::default() });
            }
        })
        .draw_behind(move |d| {
            let _ = frames.tick.get(); // (drawn again with each frame)
            let bitmap = frames.bitmap.borrow();
            let Some(image) = bitmap.as_ref() else { return };
            let size = d.size();
            let dst = IntSize::new(size.width.round() as i32, size.height.round() as i32);
            d.draw_image_rect(
                image,
                IntOffset::Zero,
                IntSize::new(image.width(), image.height()),
                IntOffset::Zero,
                dst,
                filter_quality = FilterQuality::Low,
            );
        });
    Spacer(m);
}

/// A native layer's hole, laid out by `modifier`: the layer placed where it is (cut to the part that shows; on X11
/// cut too where the app draws over it), a Wayland layer's render thread told its place.
#[kompozable]
fn LayerHole(output: Rc<RefCell<Option<Output>>>, layer: Rc<dyn NativeLayer>, modifier: Modifier) {
    let placed: Rc<Cell<Option<(IntRect, Option<IntRect>)>>> = remember(|| Rc::new(Cell::new(None)));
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
            if let Some(Output::Thread(t)) = output.borrow().as_ref() {
                let v = visible.unwrap_or_default();
                t.place(Placement {
                    width: size.width,
                    height: size.height,
                    visible: (v.left, v.top, v.right, v.bottom),
                    layer: layer.size(),
                });
            }
        })
        // (what the app draws over the picture: X11's layer, over the content, cut there)
        .on_drawn_over_changed(move |occlusions: &[IntRect]| covered.set_covered(occlusions))
        .draw_behind(move |d| {
            d.draw_rect_with(Color::Black, Offset::Zero, d.size(), 1.0, Fill, None, BlendMode::Clear);
        });
    Spacer(m);
}

/// Puts a frame into the bitmap (a new one when its size changed) and asks for it to be drawn: converted by the
/// renderer as it draws it (a dmabuf imported, memory uploaded).
fn show_frame(frames: &Frames, frame: std::sync::Arc<kompoz_video::GpuVideoFrame>) {
    let (width, height) = (frame.width, frame.height);
    if width <= 0 || height <= 0 {
        return;
    }
    let mut slot = frames.bitmap.borrow_mut();
    if slot.as_ref().is_none_or(|b| b.width() != width || b.height() != height) {
        *slot = ImageBitmap::try_new(width, height, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
    }
    if let Some(bitmap) = slot.as_ref() {
        bitmap.show_video_frame(frame);
    }
    drop(slot);
    frames.tick.set(frames.tick.peek().wrapping_add(1));
}

/// What shows in the player's place where it can't play (`message`), or in a preview: centred on a faint box.
#[kompozable]
fn Message(modifier: Modifier, message: String) {
    let faint = kompoz_runtime::named_args!(Color::Black.copy(alpha = 0.08));
    Box(
        modifier = modifier.background(faint).padding(8.dp()),
        content_alignment = Alignment::Center,
        content = move || {
            BasicText(message.clone(), style = TextStyle { color: Color::Gray, ..TextStyle::Default });
        },
    );
}
