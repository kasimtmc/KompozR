//! Android's external surfaces, as Compose's `AndroidExternalSurface` and `AndroidEmbeddedExternalSurface`
//! (androidx.compose.foundation): a surface of the system's own that another renderer draws into directly — a video
//! decoder, a player such as libmpv, a camera, an OpenGL or Vulkan renderer of the app's — laid out where the
//! composable is, given to the app (`on_init { on_surface { surface, width, height -> … } }`) as an
//! [`AndroidSurface`]: its `ANativeWindow *` for the NDK and its `android.view.Surface` for Java (libmpv's `wid`).
//!
//! - [`AndroidExternalSurface`] is an `android.view.SurfaceView` of its own, composited by the system: the cheapest
//!   way to show a video (no copy: the decoder's buffers go to the display). [`AndroidExternalSurfaceZOrder`] says
//!   where it is among the layers: `Behind` the app's content (the default; what the app draws over the
//!   composable — a player's controls — shows over the picture, the composable itself leaving a transparent hole
//!   where the picture shows through), `MediaOverlay` (behind the content, over `Behind` surfaces) or `OnTop` (over
//!   everything the app draws). As Compose's, it is a rectangle following the composable's bounds (cut to the part
//!   that shows); it isn't drawn with the composable's alpha, transforms or shape.
//! - [`AndroidEmbeddedExternalSurface`] is drawn by KompozR as any other content (Compose's TextureView): clipped,
//!   transformed, faded and drawn over as the composable is, each of its frames copied into the app's picture
//!   (dearer than the other: use it where the picture must take part in the UI's effects).
//!
//! What a renderer is told follows Compose's: `on_surface` runs (in a coroutine of the composition's scope, started
//! in place: [`SurfaceCoroutineScope`]) when a surface is made — the composable entering, the app back from the
//! background —, the surface's `on_changed` when its size changes and its `on_destroyed` before it goes (all
//! rendering into it stops before that returns; the coroutine is cancelled after it). All on the UI thread.
//!
//! The surfaces are Android's: KompozR's Android platform sets the engine that makes them as it starts
//! ([`set_external_surface_factory`]). Elsewhere there is none — the composables lay out as they are told and show
//! nothing; `on_surface` is never called — so that one app's code builds on every platform (a desktop shows its video
//! through the media player, or draws its frames itself). A test sets an engine of its own.

use kompoz_coroutines::{CoroutineScope, CoroutineStart, Job, coroutine_scope, remember_coroutine_scope};
use kompoz_graphics::{BlendMode, Color, ImageBitmap, ImageBitmapConfig, IntOffset, IntRect, IntSize, Matrix, Offset};
use kompoz_runtime::{
    DisposableEffect, MutableState, SideEffect, kompozable, mutable_state_of, named_args, on_dispose, remember,
};
use kompoz_ui::Modifier;
use kompoz_ui::draw::{DrawTransform, Fill};
use kompoz_ui::layout::LayoutCoordinates;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::future::Future;
use std::pin::Pin;
use std::rc::{Rc, Weak};

use crate::layout::Spacer;

/// Where an [`AndroidExternalSurface`]'s layer is among the window's (Compose's `AndroidExternalSurfaceZOrder`).
///
/// Kotlin: `AndroidExternalSurfaceZOrder`
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum AndroidExternalSurfaceZOrder {
    /// Behind the app's content: the composable leaves a transparent hole, what is drawn over it shows over the
    /// picture.
    #[default]
    Behind,
    /// Behind the app's content, over the surfaces `Behind` it.
    MediaOverlay,
    /// Over the app's content (nothing the app draws shows over it).
    OnTop,
}

impl AndroidExternalSurfaceZOrder {
    /// The app's content shows over it (a hole is left for it).
    pub fn is_behind_content(self) -> bool {
        !matches!(self, AndroidExternalSurfaceZOrder::OnTop)
    }
}

// ---- The surface ----------------------------------------------------------------------------------------------------

type ChangedCallback = Rc<dyn Fn(&AndroidSurface, i32, i32)>;
type DestroyedCallback = Rc<dyn Fn(&AndroidSurface)>;

struct SurfaceInner {
    native_window: usize,
    java_surface: usize,
    java_vm: usize,
    valid: Cell<bool>,
    on_changed: RefCell<Option<ChangedCallback>>,
    on_destroyed: RefCell<Option<DestroyedCallback>>,
}

/// A surface an external surface gives the app to draw into (Android's `android.view.Surface`): valid from
/// `on_surface` until its `on_destroyed` has returned. Cheap to clone (the same surface).
///
/// Kotlin: `android.view.Surface`
#[derive(Clone)]
pub struct AndroidSurface {
    inner: Rc<SurfaceInner>,
}

impl PartialEq for AndroidSurface {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl std::fmt::Debug for AndroidSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AndroidSurface({:#x}, valid: {})", self.inner.native_window, self.inner.valid.get())
    }
}

impl AndroidSurface {
    /// A surface of these handles (an engine's: the platform's, a test's): `native_window` an `ANativeWindow *`
    /// the engine holds a reference on while the surface is valid, `java_surface` a JNI global reference of its
    /// `android.view.Surface`, `java_vm` the process's `JavaVM *` (each 0 where there is none).
    pub fn new(native_window: usize, java_surface: usize, java_vm: usize) -> AndroidSurface {
        AndroidSurface {
            inner: Rc::new(SurfaceInner {
                native_window,
                java_surface,
                java_vm,
                valid: Cell::new(true),
                on_changed: RefCell::new(None),
                on_destroyed: RefCell::new(None),
            }),
        }
    }

    /// Its `ANativeWindow *` (the NDK's: `ANativeWindow_lock`, EGL's and Vulkan's window surfaces), valid until its
    /// `on_destroyed` returns; take a reference of your own (`ANativeWindow_acquire`) to keep it longer.
    pub fn native_window(&self) -> *mut c_void {
        self.inner.native_window as *mut c_void
    }

    /// Its `android.view.Surface` object (a JNI global reference, `jobject`; what libmpv's `wid` option and
    /// MediaCodec take), valid until its `on_destroyed` returns.
    pub fn java_surface(&self) -> *mut c_void {
        self.inner.java_surface as *mut c_void
    }

    /// The process's `JavaVM *` (what a native library calling Java needs: libmpv's `av_jni_set_java_vm`).
    pub fn java_vm(&self) -> *mut c_void {
        self.inner.java_vm as *mut c_void
    }

    /// Whether it can still be drawn into (Android's `Surface.isValid()`): false once it was destroyed.
    pub fn is_valid(&self) -> bool {
        self.inner.valid.get()
    }

    /// Calls `on_changed` with its new size (px) whenever it changes, on the UI thread (Compose's
    /// `SurfaceScope.onChanged`, a surface's: the last one given is called).
    ///
    /// Kotlin: `onChanged(onChanged: Surface.(width: Int, height: Int) -> Unit)`
    pub fn on_changed(&self, on_changed: impl Fn(&AndroidSurface, i32, i32) + 'static) {
        *self.inner.on_changed.borrow_mut() = Some(Rc::new(on_changed));
    }

    /// Calls `on_destroyed` before it goes, on the UI thread: rendering into it stops before that returns
    /// (Compose's `SurfaceScope.onDestroyed`).
    ///
    /// Kotlin: `onDestroyed(onDestroyed: Surface.() -> Unit)`
    pub fn on_destroyed(&self, on_destroyed: impl Fn(&AndroidSurface) + 'static) {
        *self.inner.on_destroyed.borrow_mut() = Some(Rc::new(on_destroyed));
    }
}

// ---- The scopes -----------------------------------------------------------------------------------------------------

type OnSurface = Rc<dyn Fn(SurfaceCoroutineScope, AndroidSurface, i32, i32) -> Pin<Box<dyn Future<Output = ()>>>>;

/// What an external surface's `on_init` is given (Compose's `AndroidExternalSurfaceScope`): where the app says what
/// to do with each surface made.
#[derive(Clone)]
pub struct AndroidExternalSurfaceScope {
    state: Rc<SurfaceState>,
}

impl AndroidExternalSurfaceScope {
    /// `on_surface` runs whenever a surface is made, with it and its size (px), in a coroutine of the
    /// composition's scope started in place (the one for the surface before is cancelled and joined first); a
    /// surface's [`on_changed`](AndroidSurface::on_changed) and [`on_destroyed`](AndroidSurface::on_destroyed) say
    /// what to do as it changes and goes. On the UI thread.
    ///
    /// Kotlin: `onSurface(onSurface: suspend SurfaceCoroutineScope.(surface: Surface, width: Int, height: Int) -> Unit)`
    pub fn on_surface<F, Fut>(&self, on_surface: F)
    where
        F: Fn(SurfaceCoroutineScope, AndroidSurface, i32, i32) -> Fut + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        *self.state.on_surface.borrow_mut() =
            Some(Rc::new(move |scope, surface, width, height| Box::pin(on_surface(scope, surface, width, height))));
    }
}

/// What `on_surface` runs in (Compose's `SurfaceCoroutineScope`: a `SurfaceScope` and a `CoroutineScope`): the
/// coroutine's own scope — what it launches there is cancelled with it, as the surface goes. The surface's
/// `on_changed` and `on_destroyed` are [`AndroidSurface`]'s.
#[derive(Clone)]
pub struct SurfaceCoroutineScope {
    scope: CoroutineScope,
}

impl std::ops::Deref for SurfaceCoroutineScope {
    type Target = CoroutineScope;
    fn deref(&self) -> &CoroutineScope {
        &self.scope
    }
}

// ---- The engine -----------------------------------------------------------------------------------------------------

/// Which of the two an engine is made for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExternalSurfaceKind {
    /// [`AndroidExternalSurface`]'s: a surface composited by the system (a `SurfaceView`).
    Composited,
    /// [`AndroidEmbeddedExternalSurface`]'s: a surface whose frames the engine hands back
    /// ([`ExternalSurfaceEvents::frame`]) for KompozR to draw.
    Embedded,
}

/// What an engine is told of its composable's parameters, as it is made and as they change.
#[derive(Clone, PartialEq, Debug)]
pub struct ExternalSurfaceConfig {
    /// The surface's content is opaque (its alpha ignored), else blended by its alpha.
    pub is_opaque: bool,
    /// The surface's buffers' size, px (zero: the composable's size).
    pub surface_size: IntSize,
    /// A composited surface's layer.
    pub z_order: AndroidExternalSurfaceZOrder,
    /// Kept out of screenshots and screen recordings (a composited surface's).
    pub is_secure: bool,
}

/// A platform's surface for an external surface composable (kompoz-platform's Android one; a test's): made as the
/// composable enters, dropped as it leaves (its surface destroyed first, told through its
/// [`ExternalSurfaceEvents`]).
pub trait ExternalSurfaceEngine {
    /// The composable's parameters (as it is made, then as they change).
    fn configure(&mut self, config: &ExternalSurfaceConfig);
    /// Where the composable is in the window (px), and the part of it that shows, from its top left (none: none of
    /// it shows); told as either changes.
    fn place(&mut self, bounds: IntRect, visible: Option<IntRect>);
}

/// What an engine tells its composable, on the UI thread, as it happens (Android's surface callbacks: what they
/// call runs before they return). Cheap to clone; told after its composable left, it does nothing.
#[derive(Clone)]
pub struct ExternalSurfaceEvents {
    state: Weak<SurfaceState>,
}

impl ExternalSurfaceEvents {
    /// A surface was made, of this size (px): `on_surface` runs.
    pub fn created(&self, surface: AndroidSurface, width: i32, height: i32) {
        if let Some(state) = self.state.upgrade() {
            state.created(surface, width, height);
        }
    }

    /// The surface's size changed (px): its `on_changed` is called (when it differs from the last told).
    pub fn changed(&self, width: i32, height: i32) {
        if let Some(state) = self.state.upgrade() {
            state.changed(width, height);
        }
    }

    /// The surface is going: its `on_destroyed` is called, then `on_surface`'s coroutine is cancelled.
    pub fn destroyed(&self) {
        if let Some(state) = self.state.upgrade() {
            state.destroyed();
        }
    }

    /// An embedded surface's newest frame: premultiplied RGBA rows of `width * 4` bytes, top row first (drawn at
    /// the composable's next frame).
    pub fn frame(&self, width: i32, height: i32, rgba: &[u8]) {
        if let Some(state) = self.state.upgrade() {
            state.frame(width, height, rgba);
        }
    }
}

/// What makes the engines (the platform's: Android's).
pub type ExternalSurfaceFactory =
    Rc<dyn Fn(ExternalSurfaceKind, ExternalSurfaceEvents) -> Option<Box<dyn ExternalSurfaceEngine>>>;

kompoz_runtime::tls::thread_local! {
    static FACTORY: RefCell<Option<ExternalSurfaceFactory>> = const { RefCell::new(None) };
}

/// Sets what makes the external surfaces' engines on this thread (the UI thread's: the platform's, as it starts; a
/// test's); none: no surfaces (the composables show nothing).
pub fn set_external_surface_factory(factory: Option<ExternalSurfaceFactory>) {
    FACTORY.with(|f| *f.borrow_mut() = factory);
}

/// Whether this thread has a maker of external surfaces (Android's platform has).
pub fn has_external_surface_factory() -> bool {
    FACTORY.with(|f| f.borrow().is_some())
}

// ---- The state ------------------------------------------------------------------------------------------------------

/// A composable's side (Compose's BaseAndroidExternalSurfaceState): the app's callbacks, the surface now, the
/// coroutine running for it, the engine.
struct SurfaceState {
    scope: CoroutineScope,
    on_surface: RefCell<Option<OnSurface>>,
    job: RefCell<Option<Job>>,
    surface: RefCell<Option<AndroidSurface>>,
    size: Cell<(i32, i32)>,
    engine: RefCell<Option<Box<dyn ExternalSurfaceEngine>>>,
    config: RefCell<Option<ExternalSurfaceConfig>>,
    placed: Cell<Option<(IntRect, Option<IntRect>)>>,
    initialized: Cell<bool>,
    /// An embedded surface's newest frame, and a count of them (read by its drawing: drawn again with each).
    frame: RefCell<Option<ImageBitmap>>,
    frame_tick: MutableState<u64>,
}

impl SurfaceState {
    fn new(scope: CoroutineScope) -> SurfaceState {
        SurfaceState {
            scope,
            on_surface: RefCell::new(None),
            job: RefCell::new(None),
            surface: RefCell::new(None),
            size: Cell::new((-1, -1)),
            engine: RefCell::new(None),
            config: RefCell::new(None),
            placed: Cell::new(None),
            initialized: Cell::new(false),
            frame: RefCell::new(None),
            frame_tick: mutable_state_of(0),
        }
    }

    /// Compose's `dispatchSurfaceCreated`: `on_surface` launched in place, after the coroutine of the surface before
    /// is cancelled and joined.
    fn created(&self, surface: AndroidSurface, width: i32, height: i32) {
        self.size.set((width, height));
        *self.surface.borrow_mut() = Some(surface.clone());
        let Some(on_surface) = self.on_surface.borrow().clone() else { return };
        let previous = self.job.borrow_mut().take();
        let job = named_args!(self.scope.launch(start = CoroutineStart::UNDISPATCHED, async move {
            if let Some(previous) = previous {
                previous.cancel();
                previous.join().await;
            }
            coroutine_scope(move |scope| on_surface(SurfaceCoroutineScope { scope }, surface, width, height)).await;
        }));
        *self.job.borrow_mut() = Some(job);
    }

    /// Compose's `dispatchSurfaceChanged` (its SurfaceView's state: only a size other than the last).
    fn changed(&self, width: i32, height: i32) {
        if self.size.get() == (width, height) {
            return;
        }
        self.size.set((width, height));
        let surface = self.surface.borrow().clone();
        if let Some(surface) = surface {
            let callback = surface.inner.on_changed.borrow().clone();
            if let Some(callback) = callback {
                callback(&surface, width, height);
            }
        }
    }

    /// Compose's `dispatchSurfaceDestroyed`: the surface's `on_destroyed`, then its coroutine cancelled.
    fn destroyed(&self) {
        let surface = self.surface.borrow_mut().take();
        if let Some(surface) = surface {
            let callback = surface.inner.on_destroyed.borrow().clone();
            if let Some(callback) = callback {
                callback(&surface);
            }
            surface.inner.valid.set(false);
        }
        self.size.set((-1, -1));
        if let Some(job) = self.job.borrow().as_ref() {
            job.cancel();
        }
    }

    fn frame(&self, width: i32, height: i32, rgba: &[u8]) {
        if width <= 0 || height <= 0 || rgba.len() < width as usize * height as usize * 4 {
            return;
        }
        let mut slot = self.frame.borrow_mut();
        let fits = slot.as_ref().is_some_and(|f| f.width() == width && f.height() == height);
        if !fits {
            let space = &kompoz_graphics::colorspace::ColorSpaces::Srgb;
            *slot = Some(ImageBitmap::new(width, height, ImageBitmapConfig::Argb8888, true, space));
        }
        if let Some(bitmap) = slot.as_ref() {
            bitmap.store(&rgba[..width as usize * height as usize * 4], true);
        }
        drop(slot);
        self.frame_tick.set(self.frame_tick.peek() + 1);
    }

    /// The engine made (as the composable enters), told what it was told before.
    fn attach(self: &Rc<Self>, kind: ExternalSurfaceKind) {
        let made = FACTORY.with(|f| f.borrow().clone());
        let Some(factory) = made else { return };
        let events = ExternalSurfaceEvents { state: Rc::downgrade(self) };
        let Some(mut engine) = factory(kind, events) else { return };
        if let Some(config) = self.config.borrow().as_ref() {
            engine.configure(config);
        }
        if let Some((bounds, visible)) = self.placed.get() {
            engine.place(bounds, visible);
        }
        *self.engine.borrow_mut() = Some(engine);
    }

    /// The engine dropped (as the composable leaves: its surface destroyed first, told through the events).
    fn detach(&self) {
        let engine = self.engine.borrow_mut().take();
        drop(engine);
        // (an engine that didn't say so: the app told all the same, as Compose's view going takes its surface)
        if self.surface.borrow().is_some() {
            self.destroyed();
        }
        if let Some(job) = self.job.borrow_mut().take() {
            job.cancel();
        }
    }

    fn configure(&self, config: ExternalSurfaceConfig) {
        if self.config.borrow().as_ref() == Some(&config) {
            return;
        }
        if let Some(engine) = self.engine.borrow_mut().as_mut() {
            engine.configure(&config);
        }
        *self.config.borrow_mut() = Some(config);
    }

    /// Where it is now (told the engine when that changed).
    fn positioned(&self, coordinates: &LayoutCoordinates) {
        let at = coordinates.position_in_window();
        let size = coordinates.size();
        let left = at.x.round() as i32;
        let top = at.y.round() as i32;
        let bounds = IntRect::new(left, top, left + size.width, top + size.height);
        let shown = coordinates.bounds_in_window();
        let visible = (shown.width() > 0.0 && shown.height() > 0.0).then(|| {
            IntRect::new(
                (shown.left - at.x).round() as i32,
                (shown.top - at.y).round() as i32,
                (shown.right - at.x).round() as i32,
                (shown.bottom - at.y).round() as i32,
            )
        });
        if self.placed.get() == Some((bounds, visible)) {
            return;
        }
        self.placed.set(Some((bounds, visible)));
        if let Some(engine) = self.engine.borrow_mut().as_mut() {
            engine.place(bounds, visible);
        }
    }

    fn has_engine(&self) -> bool {
        self.engine.borrow().is_some()
    }
}

/// The state of a composable, made once; its `on_init` called the first time (Compose's factory calls it once).
#[track_caller]
fn remember_state(on_init: &dyn Fn(&AndroidExternalSurfaceScope)) -> Rc<SurfaceState> {
    let scope = remember_coroutine_scope();
    let state = remember(move || Rc::new(SurfaceState::new(scope)));
    if !state.initialized.replace(true) {
        on_init(&AndroidExternalSurfaceScope { state: state.clone() });
    }
    state
}

// ---- The composables ------------------------------------------------------------------------------------------------

/// A surface of the system's own, composited by it, where the composable is (Compose's `AndroidExternalSurface`, a
/// `SurfaceView` on Android): `on_init` says what to do with each surface made (`on_surface`). `is_opaque`: its
/// content is opaque (its alpha ignored); `surface_size`: its buffers' size (zero: the composable's, as it changes);
/// `z_order`: where its layer is (behind the app's content, the composable leaving a hole for it, by default);
/// `is_secure`: kept out of screenshots and recordings. Shows nothing off Android (see the module).
///
/// Kotlin: `AndroidExternalSurface(modifier: Modifier = Modifier, isOpaque: Boolean = true, surfaceSize: IntSize = IntSize.Zero, zOrder: AndroidExternalSurfaceZOrder = AndroidExternalSurfaceZOrder.Behind, isSecure: Boolean = false, onInit: AndroidExternalSurfaceScope.() -> Unit)`
#[kompozable]
pub fn AndroidExternalSurface(
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] is_opaque: bool,
    #[default(IntSize::Zero)] surface_size: IntSize,
    #[default(AndroidExternalSurfaceZOrder::Behind)] z_order: AndroidExternalSurfaceZOrder,
    #[default(false)] is_secure: bool,
    on_init: impl Fn(&AndroidExternalSurfaceScope) + 'static,
) {
    let state = remember_state(&on_init);
    // (the engine made as the composable enters, dropped as it leaves)
    let s = state.clone();
    DisposableEffect((), move || {
        s.attach(ExternalSurfaceKind::Composited);
        on_dispose(move || s.detach())
    });
    let config = ExternalSurfaceConfig { is_opaque, surface_size, z_order, is_secure };
    let s = state.clone();
    SideEffect(move || s.configure(config));
    let (placed, drawn) = (state.clone(), state);
    let m = modifier.on_globally_positioned(move |c| placed.positioned(c)).draw_behind(move |d| {
        // The hole the picture shows through (SurfaceView's own, punched in its window): what was drawn under
        // the composable cleared, what is drawn over it after kept.
        if z_order.is_behind_content() && drawn.has_engine() {
            d.draw_rect_with(Color::Black, Offset::Zero, d.size(), 1.0, Fill, None, BlendMode::Clear);
        }
    });
    Spacer(m);
}

/// A surface drawn as the app's own content (Compose's `AndroidEmbeddedExternalSurface`, a `TextureView` on
/// Android): its frames copied into KompozR's picture, clipped, transformed and drawn over as any content, its
/// buffers stretched over the composable and `transform` (a matrix of the composable's coordinates; none: none)
/// applied to them. `is_opaque`: its alpha ignored (the engine copies it opaque); `surface_size`: its buffers' size (zero: the composable's).
/// Shows nothing off Android (see the module).
///
/// Kotlin: `AndroidEmbeddedExternalSurface(modifier: Modifier = Modifier, isOpaque: Boolean = true, surfaceSize: IntSize = IntSize.Zero, transform: Matrix? = null, onInit: AndroidExternalSurfaceScope.() -> Unit)`
#[kompozable]
pub fn AndroidEmbeddedExternalSurface(
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] is_opaque: bool,
    #[default(IntSize::Zero)] surface_size: IntSize,
    #[default(None)] transform: Option<Matrix>,
    on_init: impl Fn(&AndroidExternalSurfaceScope) + 'static,
) {
    let state = remember_state(&on_init);
    let s = state.clone();
    DisposableEffect((), move || {
        s.attach(ExternalSurfaceKind::Embedded);
        on_dispose(move || s.detach())
    });
    let config = ExternalSurfaceConfig {
        is_opaque,
        surface_size,
        z_order: AndroidExternalSurfaceZOrder::Behind,
        is_secure: false,
    };
    let s = state.clone();
    SideEffect(move || s.configure(config));
    let (placed, drawn) = (state.clone(), state);
    let m = modifier.on_globally_positioned(move |c| placed.positioned(c)).clip_to_bounds().draw_behind(move |d| {
        let _ = drawn.frame_tick.get(); // (drawn again with each frame)
        let Some(frame) = drawn.frame.borrow().clone() else { return };
        let size = d.size();
        let dst = IntSize::new(size.width.round() as i32, size.height.round() as i32);
        let src = IntSize::new(frame.width(), frame.height());
        // (its alpha ignored where it is opaque: the engine's copies are opaque then, as TextureView's opaque layer)
        let draw = |d: &mut kompoz_ui::draw::DrawScope| {
            d.draw_image_rect(&frame, IntOffset::Zero, src, IntOffset::Zero, dst);
        };
        match transform {
            Some(matrix) => d.with_transform(|t: &mut DrawTransform| t.transform(matrix), draw),
            None => draw(d),
        }
    });
    Spacer(m);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_on_top_shows_over_the_content() {
        assert!(AndroidExternalSurfaceZOrder::Behind.is_behind_content());
        assert!(AndroidExternalSurfaceZOrder::MediaOverlay.is_behind_content());
        assert!(!AndroidExternalSurfaceZOrder::OnTop.is_behind_content());
        assert_eq!(AndroidExternalSurfaceZOrder::default(), AndroidExternalSurfaceZOrder::Behind);
    }

    #[test]
    fn a_surface_keeps_its_handles_until_it_is_destroyed() {
        let s = AndroidSurface::new(0x1000, 0x2000, 0x3000);
        assert_eq!(
            (s.native_window() as usize, s.java_surface() as usize, s.java_vm() as usize),
            (0x1000, 0x2000, 0x3000)
        );
        assert!(s.is_valid());
        assert_eq!(s.clone(), s);
        assert_ne!(AndroidSurface::new(0x1000, 0, 0), s);
    }
}
