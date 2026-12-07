//! (stage 17 V7) Native layers under a window ([`NativeLayer`]: a video's, media3's SurfaceView way): a subsurface
//! of the window's surface placed below it, desynchronized, as big as the layer (a black pixel scaled by a viewport,
//! else a black buffer of its size) — what a player's sink attaches its own subsurfaces to (GStreamer's
//! waylandsink: the compositor shows the decoder's buffers, no copy). The window's frames are composited with their
//! alpha while it has a layer (the swapchain's premultiplied alpha), so the hole its composable leaves shows the
//! picture and what the app draws over it shows over the picture.

use super::decorations::shm_buffer;
use super::ffi::{Connection, Object};
use super::generated::*;
use kompoz_graphics::IntRect;
use kompoz_ui::platform::{NativeLayer, NativeLayerHandle};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What a window's layers are made with: the globals, the window's surface, its count of layers (read by the
/// render thread: composited with alpha while it isn't 0) and its scale.
pub(super) struct LayerHost {
    pub(super) connection: Connection,
    pub(super) compositor: Rc<WlCompositor>,
    pub(super) subcompositor: Rc<WlSubcompositor>,
    pub(super) viewporter: Option<Rc<WpViewporter>>,
    pub(super) shm: Rc<WlShm>,
    pub(super) parent: Weak<WlSurface>,
    pub(super) layers: Arc<AtomicUsize>,
    pub(super) scale: Rc<Cell<f64>>,
}

impl LayerHost {
    /// A layer under the window's surface (none: the window gone, or the compositor refused).
    pub(super) fn make(&self) -> Option<Rc<dyn NativeLayer>> {
        let parent = self.parent.upgrade()?;
        let surface = self.compositor.create_surface()?;
        let subsurface = self.subcompositor.get_subsurface(&surface, &parent)?;
        subsurface.place_below(&parent);
        subsurface.set_desync();
        let viewport = self.viewporter.as_ref().and_then(|v| v.get_viewport(&surface));
        self.layers.fetch_add(1, Ordering::AcqRel);
        Some(Rc::new(WaylandLayer {
            connection: self.connection.clone(),
            shm: self.shm.clone(),
            scale: self.scale.clone(),
            layers: self.layers.clone(),
            placed: Cell::new(None),
            buffer: RefCell::new(None),
            viewport,
            subsurface,
            surface,
        }))
    }
}

/// A layer: its subsurface under the window's (dropped in this order: the viewport and the role before the surface).
struct WaylandLayer {
    connection: Connection,
    shm: Rc<WlShm>,
    scale: Rc<Cell<f64>>,
    layers: Arc<AtomicUsize>,
    /// Where it is (points of the window's surface: x, y, width, height), none while hidden.
    placed: Cell<Option<[i32; 4]>>,
    /// The size of the buffer attached (points), kept: a black pixel scaled, or a black buffer of the layer's size.
    buffer: RefCell<Option<(WlBuffer, (i32, i32))>>,
    viewport: Option<WpViewport>,
    subsurface: WlSubsurface,
    surface: WlSurface,
}

impl NativeLayer for WaylandLayer {
    fn handle(&self) -> NativeLayerHandle {
        NativeLayerHandle::Wayland {
            display: self.connection.as_ptr() as usize,
            surface: self.surface.proxy().as_ptr() as usize,
        }
    }

    fn size(&self) -> (i32, i32) {
        self.placed_size()
    }

    /// Placed in points of the window's surface (its scale), cut to the part that shows (a subsurface isn't cut by
    /// its parent): what the sink draws scaled to it.
    fn place(&self, bounds: IntRect, visible: Option<IntRect>) {
        let k = 1.0 / self.scale.get().max(1e-3);
        let shown = visible.and_then(|v| {
            let (l, t) = (bounds.left + v.left, bounds.top + v.top);
            let (r, b) = (bounds.left + v.right, bounds.top + v.bottom);
            let p = |v: i32| (v as f64 * k).round() as i32;
            let (x, y, w, h) = (p(l), p(t), p(r) - p(l), p(b) - p(t));
            (w > 0 && h > 0).then_some([x, y, w, h])
        });
        if shown == self.placed.get() {
            return;
        }
        self.placed.set(shown);
        let Some([x, y, w, h]) = shown else {
            self.surface.attach(None, 0, 0);
            self.surface.commit();
            let _ = self.connection.flush();
            return;
        };
        self.subsurface.set_position(x, y);
        let size = if self.viewport.is_some() { (1, 1) } else { (w, h) };
        if let Some(viewport) = &self.viewport {
            viewport.set_destination(w, h);
        }
        let mut kept = self.buffer.borrow_mut();
        if kept.as_ref().map(|(_, s)| *s) != Some(size) {
            let pixels = vec![0xff00_0000u32; (size.0 * size.1) as usize];
            *kept = shm_buffer(&self.shm, "kompoz-layer", &pixels, size.0, size.1).map(|b| (b, size));
        }
        // (attached again after a hide; the buffer kept while the layer lives)
        if let Some((buffer, _)) = kept.as_ref() {
            self.surface.attach(Some(buffer), 0, 0);
            self.surface.damage(0, 0, i32::MAX, i32::MAX);
        }
        drop(kept);
        self.surface.commit();
        let _ = self.connection.flush();
    }
}

impl WaylandLayer {
    fn placed_size(&self) -> (i32, i32) {
        self.placed.get().map_or((0, 0), |[_, _, w, h]| (w, h))
    }
}

impl Drop for WaylandLayer {
    fn drop(&mut self) {
        self.layers.fetch_sub(1, Ordering::AcqRel);
        let _ = self.connection.flush();
    }
}
