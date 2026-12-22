//! (stage 17 V7) Native layers on macOS ([`NativeLayer`]: a video's, media3's SurfaceView way), under the window's
//! content as on Wayland and the web: a layer of the view's put under its Metal layer (the Metal layer composited
//! with its premultiplied alpha while one is there), clipped to the part that shows, a host layer in it as big as
//! the layer whose sublayers (a player's AVPlayerLayer) are kept as big as it. The composable leaves a transparent
//! hole over it, so what the app draws over the picture — translucent controls, anti-aliased subtitles, shadows —
//! blends with it.

#![allow(unsafe_code)]

use super::view::KompozView;
use kompoz_graphics::IntRect;
use kompoz_ui::platform::{NativeLayer, NativeLayerHandle};
use objc2::Message;
use objc2::rc::Retained;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CATransaction};
use std::cell::Cell;

pub(super) struct MacLayer {
    view: Retained<KompozView>,
    /// Clips to the visible part.
    clip: Retained<CALayer>,
    /// As big as the layer, in the clip; what a player's layer goes into.
    host: Retained<CALayer>,
    /// px per point (the window's backing scale).
    scale: f64,
    bounds: Cell<Option<IntRect>>,
    visible: Cell<Option<IntRect>>,
}

impl MacLayer {
    /// A layer under `view`'s Metal layer, hidden until placed.
    pub(super) fn new(view: &KompozView, scale: f64) -> MacLayer {
        let clip = CALayer::new();
        clip.setMasksToBounds(true);
        clip.setHidden(true);
        let host = CALayer::new();
        clip.addSublayer(&host);
        view.add_layer_under(&clip);
        MacLayer {
            view: view.retain(),
            clip,
            host,
            scale: scale.max(0.01),
            bounds: Cell::new(None),
            visible: Cell::new(None),
        }
    }

    /// The clip over the visible part (points of the view's layer), the host at the layer's place in it, the
    /// layers in the host (the player's) as big as it.
    fn lay_out(&self) {
        let s = self.scale;
        let Some(b) = self.bounds.get() else { return self.clip.setHidden(true) };
        let Some(v) = self.visible.get().filter(|v| v.right > v.left && v.bottom > v.top) else {
            return self.clip.setHidden(true);
        };
        let point = |px: i32| f64::from(px) / s;
        let rect = |l: f64, t: f64, w: f64, h: f64| NSRect::new(NSPoint::new(l, t), NSSize::new(w, h));
        // (the view's points — top down — in its layer's coordinates, whichever way they go)
        let shown = rect(point(b.left + v.left), point(b.top + v.top), point(v.width()), point(v.height()));
        let frame = self.view.convertRectToLayer(shown);
        let down = self.view.convertPointToLayer(NSPoint::new(0.0, 1.0)).y
            > self.view.convertPointToLayer(NSPoint::new(0.0, 0.0)).y;
        let (bw, bh) = (point(b.width()), point(b.height()));
        let host_y = if down { -point(v.top) } else { point(v.bottom) - bh };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.clip.setFrame(frame);
        self.host.setFrame(rect(-point(v.left), host_y, bw, bh));
        let inner = self.host.bounds();
        // SAFETY: the host layer's sublayers (the player's), framed to it.
        if let Some(sublayers) = unsafe { self.host.sublayers() } {
            for sublayer in sublayers.iter() {
                sublayer.setFrame(inner);
            }
        }
        self.clip.setHidden(false);
        CATransaction::commit();
    }
}

impl NativeLayer for MacLayer {
    fn handle(&self) -> NativeLayerHandle {
        NativeLayerHandle::AppKit { layer: Retained::as_ptr(&self.host) as usize }
    }

    fn place(&self, bounds: IntRect, visible: Option<IntRect>) {
        self.bounds.set(Some(bounds));
        self.visible.set(visible);
        self.lay_out();
    }

    fn size(&self) -> (i32, i32) {
        match (self.bounds.get(), self.visible.get()) {
            (Some(b), Some(_)) => (b.width(), b.height()),
            _ => (0, 0),
        }
    }
}

impl Drop for MacLayer {
    fn drop(&mut self) {
        self.view.remove_layer_under(&self.clip);
    }
}
