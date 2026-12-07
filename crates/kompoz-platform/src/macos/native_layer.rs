//! (stage 17 V7) Native layers on macOS ([`NativeLayer`]: a video's, media3's SurfaceView way): a layer-backed view
//! laid over the app's content view where the layer is (the WKWebView's clip: cut to the part that shows and to the
//! parts the app doesn't draw over — a shape layer's mask —, never hit: the app's view takes the mouse), a host view
//! in it as big as the layer whose Core Animation layer a player's AVPlayerLayer goes into (kept as big as it). What
//! the app draws over the video (its controls, its subtitles) shows there instead of the picture: Core Animation
//! composites the picture over the app's Metal layer, so the app's drawing over it is cut out of it (a translucent
//! part of the app's over the picture shows what the app drew, not the picture).

#![allow(unsafe_code)]

use super::webview::WebClip;
use crate::webview_overlay::shown_parts;
use kompoz_graphics::IntRect;
use kompoz_ui::platform::{NativeLayer, NativeLayerHandle};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};

pub(super) struct MacLayer {
    clip: Retained<WebClip>,
    host: Retained<NSView>,
    /// px per point (the window's backing scale).
    scale: f64,
    bounds: Cell<Option<IntRect>>,
    visible: Cell<Option<IntRect>>,
    covered: RefCell<Vec<IntRect>>,
}

impl MacLayer {
    /// A layer over `parent` (the app's content view), hidden until placed.
    pub(super) fn new(parent: &NSView, scale: f64) -> Option<MacLayer> {
        let mtm = MainThreadMarker::new()?;
        let clip = WebClip::new(mtm);
        clip.set_passive();
        let host = NSView::new(mtm);
        host.setWantsLayer(true);
        clip.addSubview(&host);
        parent.addSubview(&clip);
        Some(MacLayer {
            clip,
            host,
            scale: scale.max(0.01),
            bounds: Cell::new(None),
            visible: Cell::new(None),
            covered: RefCell::new(Vec::new()),
        })
    }

    /// The clip over the visible part less what is covered (points: px over the scale), the host at the layer's
    /// place in it, the layers in the host (the player's) as big as it.
    fn lay_out(&self) {
        let s = self.scale;
        let Some(b) = self.bounds.get() else { return self.clip.setHidden(true) };
        let visible = self.visible.get().filter(|v| v.right > v.left && v.bottom > v.top);
        // (the covered parts from the window's px to the layer's)
        let covered: Vec<IntRect> = self
            .covered
            .borrow()
            .iter()
            .map(|r| IntRect::new(r.left - b.left, r.top - b.top, r.right - b.left, r.bottom - b.top))
            .collect();
        let parts = visible.map(|v| shown_parts(v, &covered));
        match visible.zip(parts).filter(|(_, parts)| parts.as_ref().is_none_or(|p| !p.is_empty())) {
            None => self.clip.setHidden(true),
            Some((v, parts)) => {
                let point = |px: i32| f64::from(px) / s;
                let parts = parts.map(|parts| {
                    parts
                        .iter()
                        .map(|p| {
                            let (l, t, r, bo) = (
                                point(p.left - v.left),
                                point(p.top - v.top),
                                point(p.right - v.left),
                                point(p.bottom - v.top),
                            );
                            NSRect::new(NSPoint::new(l, t), NSSize::new(r - l, bo - t))
                        })
                        .collect()
                });
                let at = NSPoint::new(point(b.left + v.left), point(b.top + v.top));
                let size = NSSize::new(point(v.right - v.left), point(v.bottom - v.top));
                self.clip.setFrame(NSRect::new(at, size));
                let whole = NSRect::new(
                    NSPoint::new(-point(v.left), -point(v.top)),
                    NSSize::new(point(b.right - b.left), point(b.bottom - b.top)),
                );
                self.host.setFrame(whole);
                if let Some(layer) = self.host.layer() {
                    let frame = layer.bounds();
                    // SAFETY: the host layer's sublayers (the player's), framed to it.
                    if let Some(sublayers) = unsafe { layer.sublayers() } {
                        for sublayer in sublayers.iter() {
                            sublayer.setFrame(frame);
                        }
                    }
                }
                self.clip.show_only(parts);
                self.clip.setHidden(false);
            }
        }
    }
}

impl NativeLayer for MacLayer {
    fn handle(&self) -> NativeLayerHandle {
        let layer = self.host.layer().map_or(0, |l| Retained::as_ptr(&l) as usize);
        NativeLayerHandle::AppKit { layer }
    }

    fn place(&self, bounds: IntRect, visible: Option<IntRect>) {
        self.bounds.set(Some(bounds));
        self.visible.set(visible);
        self.lay_out();
    }

    fn set_covered(&self, covered: &[IntRect]) {
        *self.covered.borrow_mut() = covered.to_vec();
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
        self.clip.removeFromSuperview();
    }
}
