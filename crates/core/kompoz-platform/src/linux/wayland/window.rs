//! The window: an
//! xdg-shell toplevel, its size in the compositor's points, its scale (fractional-scale's 120ths shown through a
//! viewport, else the whole scale the surface prefers or its outputs have), its state, and what KompozR's own
//! decorations need of it (the title bar, its buttons as the desktop lays them out; the window's actions; its
//! edges, [`decorations`](super::decorations), kept as it is).

use super::generated::*;
use super::{LayerGone, OutputObject, Press, Role, WaylandPlatform, Window};
use crate::app::{Event, LayerSpec, LayerThickness, PhysicalAnchor, TitleBar, WindowAction, WindowSpec};
use crate::linux::wayland::ffi::{CommitGate, Object, ObjectId};
use kompoz_graphics::{IntOffset, IntRect};
use kompoz_ui::window::{LayerKeyboard, LayerLevel, WindowPlacement};

/// An output's scale and refresh rate, and whether the window is on it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Output {
    pub scale: i32,
    /// mHz (0: not told).
    pub refresh_mhz: i32,
    pub entered: bool,
}

impl Default for Output {
    fn default() -> Self {
        Output { scale: 1, refresh_mhz: 0, entered: false }
    }
}

/// Where an output is in the compositor's space, in logical pixels (a tray icon's panel placed at a point):
/// xdg-output's logical geometry, else wl_output's position and its current mode over its scale.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct OutputPlace {
    /// wl_output's.
    pub x: i32,
    pub y: i32,
    pub mode_width: i32,
    pub mode_height: i32,
    /// xdg-output's (a width of 0: none told).
    pub logical_x: i32,
    pub logical_y: i32,
    pub logical_width: i32,
    pub logical_height: i32,
}

impl OutputPlace {
    /// Its rectangle in the compositor's space, for an output of `scale`.
    pub fn logical(&self, scale: i32) -> IntRect {
        let (x, y, w, h) = if self.logical_width > 0 && self.logical_height > 0 {
            (self.logical_x, self.logical_y, self.logical_width, self.logical_height)
        } else {
            (self.x, self.y, self.mode_width / scale.max(1), self.mode_height / scale.max(1))
        };
        IntRect::new(x, y, x + w, y + h)
    }
}

/// A panel's layer surface `width` points wide for `anchor` on an output at `output`: at the output's top
/// edge (true) or its bottom, whichever the anchor is nearer (the panel's), and its left margin — along the edge at
/// the anchor, kept on the output.
pub(super) fn layer_placement(anchor: IntOffset, output: IntRect, width: i32) -> (bool, i32) {
    let top = anchor.y - output.top < output.height() / 2;
    let left = (anchor.x - output.left - width / 2).clamp(0, (output.width() - width).max(0));
    (top, left)
}

/// (A `Window`'s `layer`) wlr-layer-shell's anchor bits for `anchor` (TOP 1, BOTTOM 2, LEFT 4, RIGHT 8): an edge's
/// with both edges across it (stretched along it), a corner's two, none for `Center`, all four for `Fill`. The anchor
/// is a physical one (a relative one resolved by the content's layout direction in the app core).
pub(super) fn layer_anchor_bits(anchor: PhysicalAnchor) -> u32 {
    let [top, bottom, left, right] = [
        ZwlrLayerSurfaceV1Anchor::TOP.0,
        ZwlrLayerSurfaceV1Anchor::BOTTOM.0,
        ZwlrLayerSurfaceV1Anchor::LEFT.0,
        ZwlrLayerSurfaceV1Anchor::RIGHT.0,
    ];
    match anchor {
        PhysicalAnchor::Top => top | left | right,
        PhysicalAnchor::Bottom => bottom | left | right,
        PhysicalAnchor::Left => top | bottom | left,
        PhysicalAnchor::Right => top | bottom | right,
        PhysicalAnchor::TopLeft => top | left,
        PhysicalAnchor::TopRight => top | right,
        PhysicalAnchor::BottomLeft => bottom | left,
        PhysicalAnchor::BottomRight => bottom | right,
        PhysicalAnchor::Center => 0,
        PhysicalAnchor::Fill => top | bottom | left | right,
    }
}

/// A layer's margin, points (a point a dp).
fn layer_margin(layer: &LayerSpec) -> i32 {
    layer.margin.0.round() as i32
}

/// (stage 21) A layer's room round it for its shadow of `insets` (points: left, top, right, bottom), its margin's
/// rule ([`LayerSpec::shadow_room`]).
pub(super) fn layer_room(layer: &LayerSpec, insets: [i32; 4]) -> [i32; 4] {
    layer.shadow_room(insets, layer_margin(layer))
}

/// (stage 21) A layer's margins to the compositor (top, right, bottom, left: `set_margin`'s order) for its `room`:
/// the window itself its margin from its edges ([`LayerSpec::margins_with_room`]).
pub(super) fn layer_margins(layer: &LayerSpec, room: [i32; 4]) -> (i32, i32, i32, i32) {
    let [left, top, right, bottom] = layer.margins_with_room(room, layer_margin(layer));
    (top, right, bottom, left)
}

/// (stage 21) A layer's window size inside its surface's `surface` (a configure's) with `room` round it.
pub(super) fn layer_window_size(surface: (i32, i32), room: [i32; 4]) -> (i32, i32) {
    let [l, t, r, b] = room;
    ((surface.0 - l - r).max(1), (surface.1 - t - b).max(1))
}

/// A layer's exclusive zone for its size `width` by `height` (points, not the surface's pixels): its thickness alone
/// where it reserves space on an edge, the compositor adding the margin (the protocol's "the exclusive zone includes
/// the margin": wlroots, Smithay and KWin reserve zone + margin, so the room kept is still thickness + margin); 0
/// otherwise (kept off the panels' zones); -1 for `Fill` (over the other panels too). (stage 21) With `room` round it
/// for its shadow ([`layer_room`]), the room on its edge added: the compositor's margin is that much less
/// ([`layer_margins`]), so the room kept is still thickness + margin; the shadow on its other side lies over the
/// windows, which keep out of the panel alone.
pub(super) fn layer_exclusive_zone(layer: &LayerSpec, width: i32, height: i32, room: [i32; 4]) -> i32 {
    if layer.anchor == PhysicalAnchor::Fill {
        return -1;
    }
    let [l, t, r, b] = room;
    // (the room on its edge for its shadow: the compositor's margin is that much less, the window where it was)
    let room = match layer.anchor {
        PhysicalAnchor::Top => t,
        PhysicalAnchor::Bottom => b,
        PhysicalAnchor::Left => l,
        PhysicalAnchor::Right => r,
        _ => 0,
    };
    match layer.thickness().filter(|_| layer.reserve_space) {
        Some(LayerThickness::Height) => height + room,
        Some(LayerThickness::Width) => width + room,
        None => 0,
    }
}

/// A layer's size asked of the compositor (`set_size`) for its size `width` by `height` (points) and `room` round it
/// for its shadow (stage 21): 0 along an edge it stretches on (the compositor's output's length), its own size and
/// the room across it; both for `Fill`.
pub(super) fn layer_size(layer: &LayerSpec, width: i32, height: i32, room: [i32; 4]) -> (u32, u32) {
    let [l, t, r, b] = room;
    let (width, height) = ((width.max(1) + l + r) as u32, (height.max(1) + t + b) as u32);
    match layer.anchor {
        PhysicalAnchor::Top | PhysicalAnchor::Bottom => (0, height),
        PhysicalAnchor::Left | PhysicalAnchor::Right => (width, 0),
        PhysicalAnchor::Fill => (0, 0),
        _ => (width, height),
    }
}

/// The protocol's layer for a layer's level.
pub(super) fn layer_level(level: LayerLevel) -> ZwlrLayerShellV1Layer {
    match level {
        LayerLevel::Background => ZwlrLayerShellV1Layer::BACKGROUND,
        LayerLevel::Bottom => ZwlrLayerShellV1Layer::BOTTOM,
        LayerLevel::Top => ZwlrLayerShellV1Layer::TOP,
        LayerLevel::Overlay => ZwlrLayerShellV1Layer::OVERLAY,
    }
}

/// The keyboard interactivity for a layer's `keyboard` on a layer surface of `version`: on demand from version 4;
/// before it (which knows only all or none) none for `OnDemand` — never all of it, which would take the keyboard from
/// every other window as the layer opens —; never for `None`.
pub(super) fn layer_keyboard(keyboard: LayerKeyboard, version: u32) -> ZwlrLayerSurfaceV1KeyboardInteractivity {
    match keyboard {
        LayerKeyboard::None => ZwlrLayerSurfaceV1KeyboardInteractivity::NONE,
        LayerKeyboard::OnDemand if version >= 4 => ZwlrLayerSurfaceV1KeyboardInteractivity::ON_DEMAND,
        LayerKeyboard::OnDemand => ZwlrLayerSurfaceV1KeyboardInteractivity::NONE,
        LayerKeyboard::Exclusive => ZwlrLayerSurfaceV1KeyboardInteractivity::EXCLUSIVE,
    }
}

/// A tray icon's panel's keyboard interactivity on a layer surface of `version`: on demand from version 4, all of it
/// before (a panel closes as it loses the keyboard: it must have it to be closed by a click elsewhere).
pub(super) fn popup_keyboard(version: u32) -> ZwlrLayerSurfaceV1KeyboardInteractivity {
    if version >= 4 {
        ZwlrLayerSurfaceV1KeyboardInteractivity::ON_DEMAND
    } else {
        ZwlrLayerSurfaceV1KeyboardInteractivity::EXCLUSIVE
    }
}

/// The window's state as a configure tells it; tiled: on which sides (top, bottom, left, right) it meets another
/// window or the screen's edge.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct WindowState {
    pub maximized: bool,
    pub fullscreen: bool,
    pub activated: bool,
    /// Not shown at all (minimized, on another workspace: xdg_toplevel 6's suspended).
    pub suspended: bool,
    pub tiled: [bool; 4],
}

/// The words of a Wayland array of `uint`s.
pub(super) fn words(array: &[u8]) -> impl Iterator<Item = u32> + '_ {
    array.as_chunks::<4>().0.iter().map(|w| u32::from_ne_bytes(*w))
}

impl WindowState {
    /// Whether the window floats: its size its own, neither maximized, fullscreen nor tiled on any side.
    pub fn floating(&self) -> bool {
        !self.maximized && !self.fullscreen && !self.tiled.iter().any(|t| *t)
    }

    /// The states of a toplevel's configure.
    pub fn from_states(states: &[u8]) -> WindowState {
        let mut s = WindowState::default();
        for state in words(states).map(XdgToplevelState) {
            match state {
                XdgToplevelState::MAXIMIZED => s.maximized = true,
                XdgToplevelState::FULLSCREEN => s.fullscreen = true,
                XdgToplevelState::ACTIVATED => s.activated = true,
                XdgToplevelState::SUSPENDED => s.suspended = true,
                XdgToplevelState::TILED_TOP => s.tiled[0] = true,
                XdgToplevelState::TILED_BOTTOM => s.tiled[1] = true,
                XdgToplevelState::TILED_LEFT => s.tiled[2] = true,
                XdgToplevelState::TILED_RIGHT => s.tiled[3] = true,
                _ => {}
            }
        }
        s
    }
}

/// The window's scale: fractional-scale's (shown through a viewport), else the whole buffer scale.
pub(super) fn window_scale(scale120: u32, viewport: bool, buffer_scale: i32) -> f64 {
    if scale120 > 0 && viewport { scale120 as f64 / 120.0 } else { buffer_scale.max(1) as f64 }
}

/// Pixels for `points` at `scale` (at least one).
pub(super) fn pixels(points: i32, scale: f64) -> i32 {
    ((points as f64 * scale).round() as i32).max(1)
}

/// The refresh rate of the outputs the window is on, the fastest (or of the first that says, before it is on any);
/// (stage 19) xdg-shell's resize edge for `edge`.
pub(super) fn xdg_resize_edge(edge: crate::app::ResizeEdge) -> XdgToplevelResizeEdge {
    use crate::app::ResizeEdge as E;
    match edge {
        E::Top => XdgToplevelResizeEdge::TOP,
        E::Bottom => XdgToplevelResizeEdge::BOTTOM,
        E::Left => XdgToplevelResizeEdge::LEFT,
        E::Right => XdgToplevelResizeEdge::RIGHT,
        E::TopLeft => XdgToplevelResizeEdge::TOP_LEFT,
        E::TopRight => XdgToplevelResizeEdge::TOP_RIGHT,
        E::BottomLeft => XdgToplevelResizeEdge::BOTTOM_LEFT,
        E::BottomRight => XdgToplevelResizeEdge::BOTTOM_RIGHT,
    }
}

/// 60 if none says.
pub(super) fn refresh_rate(outputs: &[Output]) -> f32 {
    let mut best = 0;
    for o in outputs {
        if o.entered || best == 0 {
            best = best.max(o.refresh_mhz);
        }
    }
    if best > 0 { best as f32 / 1000.0 } else { 60.0 }
}

/// The largest scale of the outputs the window is on (1 if none).
pub(super) fn output_scale(outputs: &[Output]) -> i32 {
    outputs.iter().filter(|o| o.entered).map(|o| o.scale).max().unwrap_or(1).max(1)
}

impl WaylandPlatform {
    /// The window made and configured: its surface (with a viewport and
    /// fractional scale where the compositor has them), its toplevel titled, its decorations asked for, committed
    /// bare, and the compositor's first configure acknowledged before anything is drawn.
    pub(super) fn make_window(&mut self, app: &WindowSpec) -> Result<(), String> {
        let id = self.win.id;
        self.win.title = app.title.clone();
        self.win.width = (app.width.0.round() as i32).max(1);
        self.win.height = (app.height.0.round() as i32).max(1);
        self.win.popup = app.popup;
        self.win.layer = app.layer_shown(); // (stage 21: no keyboard where it isn't focusable)
        self.win.layer_gone = LayerGone::No; // (a layer taken away by the compositor: this is its opening again)
        self.win.backdrop = app.backdrop;
        self.win.minimizable = app.minimizable;
        self.win.maximizable = app.maximizable;
        self.win.foreign_parent = app.foreign_parent.clone();
        self.win.pip = app.picture_in_picture;
        self.win.layer_drag = None;
        self.win.minimized = false; // (stage 19: a window opened again — picture-in-picture's — as it is asked)
        self.win.out_of_sight = false; // (its new surface's callbacks awaited anew)
        self.win.awaiting_callback = false;
        self.win.undecorated =
            app.undecorated || app.popup.is_some() || app.layer.is_some() || app.picture_in_picture.is_some();
        // (stage 21) A layer's too: its room round it cut to its margin on its edges ([`layer_room`]).
        let shadowed = app.undecorated && app.transparent;
        self.win.shadow_insets = app.shadow.as_ref().filter(|_| shadowed).map(|s| {
            let (l, t, r, b) = kompoz_ui::window::window_shadow_insets(s);
            [l, t, r, b].map(|d| d.0.round() as i32) // (a point a dp)
        });
        self.win.corner_radius = if app.undecorated && app.transparent { app.corner_radius.0.max(0.0) } else { 0.0 };
        // (a layer's size is its layer's: no band reaches into its room)
        self.win.resize_band = app.resizable && app.resize_band && app.layer.is_none();
        self.win.configured = false;
        self.win.state = WindowState::default();
        self.win.pending_state = WindowState::default();
        if let Some(pip) = app.picture_in_picture {
            (self.win.width, self.win.height) = (pip.width.max(1), pip.height.max(1));
            if self.globals.layer_shell.is_some() {
                return self.make_layer_surface(app);
            }
        }
        if app.popup.is_some() && self.globals.layer_shell.is_some() {
            return self.make_layer_surface(app);
        }
        if app.layer.is_some() {
            if self.globals.layer_shell.is_some() {
                return self.make_layer_surface(app);
            }
            static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
                crate::system::log(
                    "kompoz: the compositor has no wlr-layer-shell: a layer window opens as a plain window",
                );
            }
        }
        let g = &self.globals;
        let compositor = g.compositor.as_ref().ok_or("no wl_compositor")?;
        let wm_base = g.wm_base.as_ref().ok_or("no xdg_wm_base")?;
        let surface = compositor.create_surface().ok_or("no surface")?;
        let viewport = g.viewporter.as_ref().and_then(|v| v.get_viewport(&surface));
        let fractional = match (&g.fractional, &viewport) {
            (Some(manager), Some(_)) => manager.get_fractional_scale(&surface),
            _ => None,
        };
        let xdg_surface = wm_base.get_xdg_surface(&surface).ok_or("no xdg_surface")?;
        let toplevel = xdg_surface.get_toplevel().ok_or("no xdg_toplevel")?;
        toplevel.set_title(&self.win.title);
        toplevel.set_app_id(&crate::system::app_id());
        // The compositor's decorations where it has them (unless KOMPOZ_DECORATIONS=kompoz, or the window is
        // undecorated: client side, KompozR drawing none), else KompozR's own: as the decoration's configure says. (A
        // panel where the compositor has no layer-shell: a plain window without any.)
        let decoration = g.decorations.as_ref().and_then(|d| d.get_toplevel_decoration(&toplevel));
        match &decoration {
            Some(d) => {
                let own = self.win.undecorated || std::env::var("KOMPOZ_DECORATIONS").is_ok_and(|v| v == "kompoz");
                d.set_mode(if own {
                    ZxdgToplevelDecorationV1Mode::CLIENT_SIDE
                } else {
                    ZxdgToplevelDecorationV1Mode::SERVER_SIDE
                });
            }
            None => self.win.own_decorations = app.popup.is_none() && app.layer.is_none(),
        }
        // How it is placed, as it opens (its first configure says what the compositor did).
        match app.placement {
            WindowPlacement::Maximized => toplevel.set_maximized(),
            WindowPlacement::Fullscreen => toplevel.set_fullscreen(None),
            WindowPlacement::Floating => {}
        }
        self.win.resizable = app.resizable;
        if !app.resizable {
            toplevel.set_min_size(self.win.width, self.win.height);
            toplevel.set_max_size(self.win.width, self.win.height);
        } else if let Some((w, h)) = self.win.min_size {
            toplevel.set_min_size(w, h); // (stage 19: told before it opened again)
        }
        // Exported (xdg-foreign) for the desktop portal's dialogs to be this window's own: over it, modal.
        let exported = g.exporter.as_ref().and_then(|e| e.export_toplevel(&surface));
        // (stage 20) The child of another app's window (a portal's dialog), before it first shows: placed over it.
        let imported = self.import_foreign_parent(&surface);
        surface.commit();
        self.win.window = Some(Window {
            icon: None,
            appmenu: None,
            edges: Default::default(),
            input_shape: None,
            frame_callback: None,
            inhibitor: None,
            exported,
            imported,
            blur: None,
            blur_applied: None,
            role: Role::Toplevel { decoration, toplevel, xdg_surface },
            viewport,
            _fractional: fractional,
            commits: CommitGate::new(&self.connection, &surface),
            surface: std::rc::Rc::new(surface),
        });
        // (The first configure, acknowledged before anything is drawn.)
        for _ in 0..1000 {
            if self.win.configured {
                break;
            }
            self.roundtrip_for(id).map_err(|why| format!("the compositor didn't configure the window ({why})"))?;
        }
        if !self.win.configured {
            return Err("the compositor didn't configure the window".into());
        }
        self.apply_size();
        self.update_edges();
        self.apply_icon(); // (a window shown again: its icon again)
        if app.minimized
            && let Some(toplevel) = self.win.window.as_ref().and_then(Window::toplevel)
        {
            toplevel.set_minimized();
            self.win.minimized = true;
            self.win.events.push_back(Event::Minimized);
        }
        Ok(())
    }

    /// A tray icon's panel (`WindowSpec::popup`) as a layer surface: above the windows, on
    /// the output its anchor is on, at that output's edge nearer the anchor (the compositor keeps it off the panel's
    /// exclusive zone), along it at the anchor; the keyboard's on demand (the compositor takes it away as the user
    /// clicks elsewhere: FocusLost, which closes it unless it stays), all of it before version 4, which knows only
    /// all or none; configured before anything is drawn.
    ///
    /// (stage 19) Or the activity's picture-in-picture: in the overlay layer (above the windows, full screen ones
    /// too), on the compositor's choice of output, at its bottom right 16 points from its edges (the compositor
    /// keeps it off the panels' exclusive zones), the keyboard never its; moved and resized by the pointer
    /// ([`LayerDrag`](super::LayerDrag)).
    ///
    /// Or a layer of the desktop (`WindowSpec::layer`): on the compositor's choice of output, at its level, its
    /// namespace the app's title, the keyboard as it asks ([`layer_keyboard`]); anchored, sized and reserving as
    /// [`place_layer_surface`](Self::place_layer_surface) says.
    fn make_layer_surface(&mut self, app: &WindowSpec) -> Result<(), String> {
        let id = self.win.id;
        let _ = self.roundtrip_for(id); // (the outputs' places, xdg-output's)
        let anchor = self.win.popup.and_then(|p| p.anchor);
        let on = anchor.and_then(|a| self.outputs.iter().find(|o| o.place.logical(o.info.scale).contains(a)));
        self.win.layer_output = on.map(|o| o.name);
        let pip = self.win.pip.is_some();
        self.win.pip_margins = (16, 16);
        let g = &self.globals;
        let compositor = g.compositor.as_ref().ok_or("no wl_compositor")?;
        let shell = g.layer_shell.as_ref().ok_or("no zwlr_layer_shell_v1")?;
        let surface = compositor.create_surface().ok_or("no surface")?;
        let viewport = g.viewporter.as_ref().and_then(|v| v.get_viewport(&surface));
        let fractional = match (&g.fractional, &viewport) {
            (Some(manager), Some(_)) => manager.get_fractional_scale(&surface),
            _ => None,
        };
        let (level, namespace) = match (self.win.layer, pip) {
            (Some(l), _) => (layer_level(l.level), app.app_title.as_str()),
            (None, true) => (ZwlrLayerShellV1Layer::OVERLAY, "kompoz-picture-in-picture"),
            (None, false) => (ZwlrLayerShellV1Layer::TOP, "kompoz-popup"),
        };
        let layer =
            shell.get_layer_surface(&surface, on.map(|o| &o.output), level, namespace).ok_or("no layer surface")?;
        layer.set_exclusive_zone(0);
        layer.set_keyboard_interactivity(match (self.win.layer, pip) {
            (Some(l), _) => layer_keyboard(l.keyboard, layer.version()),
            (None, true) => ZwlrLayerSurfaceV1KeyboardInteractivity::NONE,
            (None, false) => popup_keyboard(layer.version()),
        });
        self.win.own_decorations = false;
        self.win.window = Some(Window {
            icon: None,
            appmenu: None,
            edges: Default::default(),
            input_shape: None,
            frame_callback: None,
            inhibitor: None,
            exported: None,
            imported: None,
            blur: None,
            blur_applied: None,
            role: Role::Layer(layer),
            viewport,
            _fractional: fractional,
            commits: CommitGate::new(&self.connection, &surface),
            surface: std::rc::Rc::new(surface),
        });
        self.place_layer_surface();
        if let Some(w) = &self.win.window {
            w.commit(self.win.presenting.as_ref());
        }
        for _ in 0..1000 {
            let gone = self.win.layer_gone != LayerGone::No;
            if self.win.configured || gone || self.win.window.as_ref().is_none_or(|w| w.layer().is_none()) {
                break;
            }
            self.roundtrip_for(id).map_err(|why| format!("the compositor didn't configure the panel ({why})"))?;
        }
        if self.win.layer_gone != LayerGone::No {
            // (no output for it: opened again by its core as one comes — `layer_gone` kept through the closing)
            return Err("the compositor has no output for the layer: opened again as one comes".into());
        }
        if !self.win.configured {
            return Err("the compositor didn't configure the panel".into());
        }
        self.apply_size();
        self.update_edges(); // (stage 21: its input the window's shape, a shadow's room let through)
        Ok(())
    }

    /// A panel's layer surface's size and place for the size it has now (anchored to nothing — no anchor, or its
    /// output unknown —: the compositor centers it). A layer of the desktop's: anchored as it says, its margin from
    /// those edges, its size along an edge it stretches on left to the compositor, reserving its thickness or not.
    pub(super) fn place_layer_surface(&self) {
        let Some(layer) = self.win.window.as_ref().and_then(Window::layer) else { return };
        if let Some(l) = &self.win.layer {
            // (stage 21) The surface the window and the room round it for its shadow, the window where its margin
            // says.
            let room = self.shadow_margin();
            let (width, height) = layer_size(l, self.win.width, self.win.height, room);
            layer.set_size(width, height);
            layer.set_anchor(ZwlrLayerSurfaceV1Anchor(layer_anchor_bits(l.anchor)));
            let (top, right, bottom, left) = layer_margins(l, room);
            layer.set_margin(top, right, bottom, left); // (the protocol's: on the edges it is anchored to only)
            layer.set_exclusive_zone(layer_exclusive_zone(l, self.win.width, self.win.height, room));
            return;
        }
        layer.set_size(self.win.width.max(1) as u32, self.win.height.max(1) as u32);
        // (stage 19) Picture-in-picture's: at the bottom right, its margins from those edges.
        if self.win.pip.is_some() {
            let anchor = ZwlrLayerSurfaceV1Anchor::BOTTOM.0 | ZwlrLayerSurfaceV1Anchor::RIGHT.0;
            layer.set_anchor(ZwlrLayerSurfaceV1Anchor(anchor));
            layer.set_margin(0, self.win.pip_margins.0, self.win.pip_margins.1, 0);
            return;
        }
        let anchor = self.win.popup.and_then(|p| p.anchor);
        let output = self.outputs.iter().find(|o| Some(o.name) == self.win.layer_output);
        let (Some(anchor), Some(output)) = (anchor, output) else {
            layer.set_anchor(ZwlrLayerSurfaceV1Anchor(0));
            return;
        };
        let (top, left) = layer_placement(anchor, output.place.logical(output.info.scale), self.win.width);
        let edge = if top { ZwlrLayerSurfaceV1Anchor::TOP } else { ZwlrLayerSurfaceV1Anchor::BOTTOM };
        layer.set_anchor(ZwlrLayerSurfaceV1Anchor(ZwlrLayerSurfaceV1Anchor::LEFT.0 | edge.0));
        layer.set_margin(0, 0, 0, left);
    }

    /// A panel with `focus_on_hover`: the keyboard's while the pointer is on it (exclusive), on demand again as it
    /// leaves (the focus stays till the user turns elsewhere). Before version 4 it has all of it all along.
    pub(super) fn hover_keyboard(&self, on: bool) {
        if !self.win.popup.is_some_and(|p| p.focus_on_hover) {
            return;
        }
        let Some(w) = &self.win.window else { return };
        let Some(layer) = w.layer().filter(|l| l.version() >= 4) else { return };
        layer.set_keyboard_interactivity(if on {
            ZwlrLayerSurfaceV1KeyboardInteractivity::EXCLUSIVE
        } else {
            ZwlrLayerSurfaceV1KeyboardInteractivity::ON_DEMAND
        });
        w.commit(self.win.presenting.as_ref());
    }

    /// A panel's layer surface's events: a configure acknowledged, its size taken (the first one's shows it); closed
    /// (its output gone): a tray icon's panel as the user closing it; (stage 21) a layer of the desktop's opened again
    /// by its core as soon as the compositor has an output for it ([`LayerGone`]: never closed by it, its content
    /// kept — a panel's monitor unplugged, the panel on another).
    pub(super) fn on_layer_surface(&mut self, e: ZwlrLayerSurfaceV1Event) {
        match e {
            ZwlrLayerSurfaceV1Event::Configure { serial, width, height } => {
                let Some(layer) = self.win.window.as_ref().and_then(Window::layer) else { return };
                layer.ack_configure(serial);
                // (stage 21: the surface's size, the window inside the room round it for its shadow)
                let (width, height) = match (width as i32, height as i32) {
                    (w, h) if w > 0 && h > 0 => layer_window_size((w, h), self.shadow_margin()),
                    size => size,
                };
                let resized = width > 0 && height > 0 && (width != self.win.width || height != self.win.height);
                if resized {
                    (self.win.width, self.win.height) = (width, height);
                }
                if !self.win.configured {
                    self.win.configured = true;
                    self.win.events.push_back(Event::Shown);
                    self.win.events.push_back(Event::Resized);
                } else if resized {
                    self.apply_size();
                    self.update_edges(); // (stage 21: its input region at its size)
                    self.win.events.push_back(Event::Resized);
                }
            }
            // (A picture-in-picture's, its output gone: out of it — the window opened again as it was.)
            ZwlrLayerSurfaceV1Event::Closed if self.win.pip.is_some() => {
                self.win.events.push_back(Event::PictureInPictureModeChanged { in_picture_in_picture: false });
            }
            ZwlrLayerSurfaceV1Event::Closed if self.win.layer.is_some() => {
                self.win.layer_gone = LayerGone::closed(self.win.configured);
            }
            ZwlrLayerSurfaceV1Event::Closed => self.win.events.push_back(Event::CloseRequest),
        }
    }

    #[cfg(feature = "picture-in-picture")]
    /// (stage 19) Picture-in-picture's new size while the window is one (`None`: nothing — the window is opened
    /// anew as it was), its bottom right corner kept.
    pub(super) fn resize_pip(&mut self, pip: Option<&crate::app::PipWindow>) {
        let Some(pip) = pip.copied() else { return };
        if self.win.pip.is_none() || self.win.window.is_none() {
            return;
        }
        self.win.pip = Some(pip);
        if self.win.window.as_ref().and_then(Window::layer).is_some() {
            (self.win.width, self.win.height) = (pip.width.max(1), pip.height.max(1));
            self.place_layer_surface();
            if let Some(w) = &self.win.window {
                w.commit(self.win.presenting.as_ref());
            }
            self.apply_size();
            self.win.events.push_back(Event::Resized);
        } else {
            crate::app::Platform::set_window_size(self, pip.width, pip.height);
        }
    }

    /// (stage 19) A picture-in-picture layer surface following the pointer at `at` (its points): its size and
    /// margins as the drag says, committed.
    pub(super) fn follow_layer_drag(&mut self, at: (f64, f64)) {
        let Some(mut drag) = self.win.layer_drag else { return };
        let aspect = self.win.pip.and_then(|p| p.aspect);
        let (size, margins, moved) = super::layer_dragged(&drag, at, aspect);
        drag.moved = moved;
        self.win.layer_drag = Some(drag);
        let resized = size != (self.win.width, self.win.height);
        if !resized && margins == self.win.pip_margins {
            return;
        }
        (self.win.width, self.win.height) = size;
        self.win.pip_margins = margins;
        self.place_layer_surface();
        if let Some(w) = &self.win.window {
            w.commit(self.win.presenting.as_ref());
        }
        if resized {
            self.apply_size();
            self.win.events.push_back(Event::Resized);
        }
    }

    /// An output's place in the compositor's space (xdg-output's logical geometry).
    pub(super) fn on_xdg_output(&mut self, sender: ObjectId, e: ZxdgOutputV1Event) {
        let Some(o) = self.outputs.iter_mut().find(|o| o.xdg_output.as_ref().is_some_and(|x| x.id() == sender)) else {
            return;
        };
        match e {
            ZxdgOutputV1Event::LogicalPosition { x, y } => (o.place.logical_x, o.place.logical_y) = (x, y),
            ZxdgOutputV1Event::LogicalSize { width, height } => {
                (o.place.logical_width, o.place.logical_height) = (width, height);
            }
            _ => {}
        }
    }

    /// (stage 20) The room the window keeps around itself now for its shadow, points (left, top, right, bottom): its
    /// shadow's while it floats, none otherwise (maximized, full screen, tiled; picture-in-picture). (stage 21) A
    /// layer surface's cut to its margin on its edges ([`layer_room`]: the window where its margin says).
    pub(super) fn shadow_margin(&self) -> [i32; 4] {
        match self.win.shadow_insets {
            Some(m) if self.win.state.floating() && self.win.pip.is_none() => match &self.win.layer {
                // (a layer surface's: the window's role once it has one, else whether it will be one — layer-shell
                // there; without it (GNOME) a plain toplevel, its room a floating window's)
                Some(l) if self.is_layer_surface() => layer_room(l, m),
                _ => m,
            },
            _ => [0; 4],
        }
    }

    /// (stage 21) Whether the window is (or, not made yet, will be) a layer surface: its role's, else whether the
    /// compositor has layer-shell (`make_window` makes a layer one where it has).
    fn is_layer_surface(&self) -> bool {
        match &self.win.window {
            Some(w) => w.layer().is_some(),
            None => self.globals.layer_shell.is_some(),
        }
    }

    /// (stage 20) The window's rounded corners' radius now, points: its own while it floats, none otherwise
    /// (maximized, full screen, tiled to a side, picture-in-picture: square).
    pub(super) fn corner_radius(&self) -> f32 {
        if self.win.state.floating() && self.win.pip.is_none() { self.win.corner_radius } else { 0.0 }
    }

    /// (stage 20) The surface's size, points: the window and the room around it for its shadow.
    pub(super) fn surface_size(&self) -> (i32, i32) {
        let [l, t, r, b] = self.shadow_margin();
        (self.win.width + l + r, self.win.height + t + b)
    }

    /// The window's scale, px per point (a window without a surface — the app's composition, a hidden window —
    /// the outputs' largest).
    pub(super) fn scale(&self) -> f64 {
        let Some(w) = &self.win.window else {
            return self.outputs.iter().map(|o| o.info.scale).max().unwrap_or(1).max(1) as f64;
        };
        window_scale(self.win.scale120, w.viewport.is_some(), self.win.buffer_scale)
    }

    /// The outputs as the window is on them.
    fn window_outputs(&self) -> Vec<Output> {
        let on = |o: &OutputObject| self.win.entered.contains(&o.output.id());
        self.outputs.iter().map(|o| Output { entered: on(o), ..o.info }).collect()
    }

    pub(super) fn refresh_rate(&self) -> f32 {
        refresh_rate(&self.window_outputs())
    }

    /// The surface's size for its scale: the drawable's, and the viewport's destination (the
    /// buffer at the scale's pixels; a viewport whenever there is one, so that a buffer of the old size committed
    /// with the new scale is never an error), else the whole buffer scale.
    pub(super) fn apply_size(&mut self) {
        let scale = self.scale();
        self.win.scale_cell.set(scale);
        let (width, height) = self.surface_size();
        self.win.drawable.set((pixels(width, scale), pixels(height, scale)));
        // (The cursors at the scale of the window the pointer is in.)
        if self.pointer_window.is_none_or(|w| w == self.win.id) {
            self.shared.cursor.borrow_mut().set_scale(scale.ceil() as i32);
            self.shared.tablet.borrow_mut().set_scale(scale.ceil() as i32);
        }
        let Some(w) = &self.win.window else { return };
        match &w.viewport {
            Some(viewport) => {
                w.surface.set_buffer_scale(1);
                viewport.set_destination(width, height);
            }
            None => w.surface.set_buffer_scale(self.win.buffer_scale.max(1)),
        }
        self.apply_backdrop(); // (stage 20: its region at its size)
    }

    fn scale_changed(&mut self) {
        self.apply_size();
        self.update_edges(); // (their shadows drawn at the new scale)
        self.win.events.push_back(Event::MetricsChanged);
        self.win.events.push_back(Event::Resized);
    }

    /// Without fractional-scale or the surface's preferred scale: the largest scale of the outputs it is on.
    pub(super) fn output_scale_changed(&mut self) {
        let preferred = self.win.window.as_ref().is_some_and(|w| w.surface.version() >= 6);
        if self.win.scale120 > 0 || preferred || self.win.window.is_none() {
            return;
        }
        let best = output_scale(&self.window_outputs());
        if best != self.win.buffer_scale {
            self.win.buffer_scale = best;
            self.scale_changed();
        }
    }

    fn output(&mut self, id: ObjectId) -> Option<&mut OutputObject> {
        self.outputs.iter_mut().find(|o| o.output.id() == id)
    }

    pub(super) fn on_output(&mut self, sender: ObjectId, e: WlOutputEvent) {
        match e {
            WlOutputEvent::Mode { flags, width, height, refresh } => {
                if flags.contains(WlOutputMode::CURRENT)
                    && let Some(o) = self.output(sender)
                {
                    o.info.refresh_mhz = refresh;
                    (o.place.mode_width, o.place.mode_height) = (width, height);
                }
            }
            WlOutputEvent::Geometry { x, y, .. } => {
                if let Some(o) = self.output(sender) {
                    (o.place.x, o.place.y) = (x, y);
                }
            }
            WlOutputEvent::Scale { factor } => {
                if let Some(o) = self.output(sender) {
                    o.info.scale = factor;
                }
            }
            _ => {}
        }
    }

    pub(super) fn on_surface(&mut self, sender: ObjectId, e: WlSurfaceEvent) {
        if !self.win.window.as_ref().is_some_and(|w| w.surface.id() == sender) {
            return;
        }
        match e {
            WlSurfaceEvent::Enter { output } => {
                if !self.win.entered.contains(&output) {
                    self.win.entered.push(output);
                }
                self.output_scale_changed();
                self.win.events.push_back(Event::MetricsChanged); // (its refresh rate)
            }
            WlSurfaceEvent::Leave { output } => {
                self.win.entered.retain(|&o| o != output);
                self.output_scale_changed();
            }
            WlSurfaceEvent::PreferredBufferScale { factor } => {
                if factor != self.win.buffer_scale {
                    self.win.buffer_scale = factor.max(1);
                    if self.win.scale120 == 0 {
                        self.scale_changed();
                    }
                }
            }
            WlSurfaceEvent::PreferredBufferTransform { .. } => {}
        }
    }

    pub(super) fn on_fractional_scale(&mut self, e: WpFractionalScaleV1Event) {
        let WpFractionalScaleV1Event::PreferredScale { scale } = e;
        if scale != self.win.scale120 {
            self.win.scale120 = scale;
            self.scale_changed();
        }
    }

    /// A configure done: acknowledged, the toplevel's size and state taken.
    pub(super) fn on_xdg_surface(&mut self, e: XdgSurfaceEvent) {
        let XdgSurfaceEvent::Configure { serial } = e;
        let Some(xdg_surface) = self.win.window.as_ref().and_then(Window::xdg_surface) else { return };
        xdg_surface.ack_configure(serial);
        let mut resized = false;
        if self.win.pending_width <= 0
            && self.win.pending_height <= 0
            && self.win.pending_state.floating()
            && !self.win.state.floating()
            && self.win.floating_width > 0
        {
            // Back from maximized, fullscreen or tiled with the size left to the app: the size it floated at.
            self.win.pending_width = self.win.floating_width;
            self.win.pending_height = self.win.floating_height;
        }
        if self.win.pending_width > 0
            && self.win.pending_height > 0
            && (self.win.pending_width != self.win.width || self.win.pending_height != self.win.height)
        {
            self.win.width = self.win.pending_width;
            self.win.height = self.win.pending_height;
            resized = true;
        }
        let was = self.win.state;
        let margin = self.shadow_margin();
        self.win.state = self.win.pending_state;
        let state_changed = was != self.win.state;
        // (stage 20) The room for the shadow gone as the window stops floating, back as it floats again: the surface
        // resized with it.
        resized |= margin != self.shadow_margin();
        if self.win.state.floating() {
            (self.win.floating_width, self.win.floating_height) = (self.win.width, self.win.height);
        }
        if !self.win.configured {
            self.win.configured = true;
            self.win.events.push_back(Event::Shown);
            self.win.events.push_back(Event::Resized);
            if self.win.state.suspended {
                self.win.events.push_back(Event::Hidden); // (mapped where it can't be seen: no frames come until it is)
            }
            return;
        }
        if resized {
            self.apply_size();
            self.win.events.push_back(Event::Resized);
        }
        if resized || state_changed {
            self.update_edges(); // (where they are, whether they are, how active their shadows are)
        }
        if state_changed {
            self.apply_backdrop(); // (stage 20: its corners square while it is maximized, full screen or tiled)
        }
        // Restored after it was minimized: shown again by the compositor (activated, or no longer suspended).
        if self.win.minimized
            && ((self.win.state.activated && !was.activated) || (was.suspended && !self.win.state.suspended))
        {
            self.win.minimized = false;
            self.win.events.push_back(Event::Restored);
        }
        if state_changed {
            self.win.events.push_back(Event::MetricsChanged); // (the title bar's)
            if self.win.state.suspended != was.suspended {
                self.win.events.push_back(if self.win.state.suspended { Event::Hidden } else { Event::Shown });
            }
        }
    }

    pub(super) fn on_toplevel(&mut self, e: XdgToplevelEvent) {
        match e {
            XdgToplevelEvent::Configure { width, height, states } => {
                self.win.pending_width = width; // (0: the app's own size)
                self.win.pending_height = height;
                self.win.pending_state = WindowState::from_states(&states);
            }
            XdgToplevelEvent::Close => self.win.events.push_back(Event::CloseRequest),
            XdgToplevelEvent::ConfigureBounds { .. } => {}
            XdgToplevelEvent::WmCapabilities { capabilities } => {
                let told: Vec<XdgToplevelWmCapabilities> =
                    words(&capabilities).map(XdgToplevelWmCapabilities).collect();
                self.win.can_minimize = told.contains(&XdgToplevelWmCapabilities::MINIMIZE);
                self.win.can_maximize = told.contains(&XdgToplevelWmCapabilities::MAXIMIZE);
                self.win.events.push_back(Event::MetricsChanged);
            }
        }
    }

    /// Whether the compositor decorates the window, or KompozR.
    pub(super) fn on_decoration(&mut self, e: ZxdgToplevelDecorationV1Event) {
        let ZxdgToplevelDecorationV1Event::Configure { mode } = e;
        let own = mode == ZxdgToplevelDecorationV1Mode::CLIENT_SIDE;
        if own == self.win.own_decorations {
            return;
        }
        self.win.own_decorations = own;
        if self.win.configured {
            self.update_edges();
            self.win.events.push_back(Event::MetricsChanged);
        }
    }

    /// The title bar KompozR draws: its buttons as the desktop lays them out, those the window manager does,
    /// maximized or not.
    pub(super) fn title_bar(&self) -> TitleBar {
        let (minimize, maximize) =
            (self.win.can_minimize && self.win.minimizable, self.win.can_maximize && self.win.maximizable);
        self.desktop.title_bar(self.win.state.maximized, minimize, maximize)
    }

    /// (stage 20) The window's foreign parent (`WindowSpec::foreign_parent`) imported and made the parent of its
    /// toplevel's `surface` (xdg-foreign v2): none where it has none, it is an X11 window, or the compositor has no
    /// importer (told once). A handle the compositor doesn't know comes back destroyed
    /// ([`foreign_parent_gone`](Self::foreign_parent_gone)).
    pub(super) fn import_foreign_parent(&self, surface: &WlSurface) -> Option<ZxdgImportedV2> {
        use std::sync::atomic::{AtomicBool, Ordering};
        static NOT_WAYLAND: AtomicBool = AtomicBool::new(false);
        static NO_IMPORTER: AtomicBool = AtomicBool::new(false);
        let parent = self.win.foreign_parent.as_ref()?;
        let kompoz_ui::window::ForeignParent::Wayland(handle) = parent else {
            if !NOT_WAYLAND.swap(true, Ordering::Relaxed) {
                crate::system::log(&format!(
                    "kompoz: Wayland: '{parent}' isn't a Wayland window: the window opens unparented"
                ));
            }
            return None;
        };
        let Some(importer) = &self.globals.importer else {
            if !NO_IMPORTER.swap(true, Ordering::Relaxed) {
                crate::system::log(
                    "kompoz: Wayland: the compositor has no zxdg_importer_v2: the window opens unparented",
                );
            }
            return None;
        };
        let imported = importer.import_toplevel(handle)?;
        imported.set_parent_of(surface);
        Some(imported)
    }

    /// (stage 20) The window's foreign parent went (`zxdg_imported_v2.destroyed`: its app closed or unexported it,
    /// or the compositor didn't know its handle): the imported object destroyed, the window kept, unparented.
    pub(super) fn foreign_parent_gone(&mut self) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static TOLD: AtomicBool = AtomicBool::new(false);
        if let Some(w) = &mut self.win.window {
            w.imported = None;
        }
        if !TOLD.swap(true, Ordering::Relaxed) {
            crate::system::log(
                "kompoz: Wayland: a window's foreign parent is gone (or its handle unknown): the window stays, unparented",
            );
        }
    }

    /// What KompozR's title bar asks of the window: moved by the press it was dragged with,
    /// minimized, maximized or restored, closed, its menu.
    pub(super) fn act(&mut self, action: WindowAction, x: f32, y: f32) {
        // (stage 19) A picture-in-picture layer surface: moved and resized by the pointer here (a mouse's).
        if self.win.pip.is_some()
            && self.win.window.as_ref().and_then(Window::layer).is_some()
            && matches!(action, WindowAction::Move | WindowAction::Resize(_))
            && self.press == Press::Pointer
        {
            let edge = match action {
                WindowAction::Resize(edge) => Some(edge),
                _ => None,
            };
            self.win.layer_drag = Some(super::LayerDrag {
                edge,
                start: (self.pointer_x, self.pointer_y),
                size: (self.win.width, self.win.height),
                margins: self.win.pip_margins,
                moved: (0, 0),
            });
            self.let_go(); // (the press the app's own: its gesture over, the pointer the drag's until released)
            return;
        }
        let Some(toplevel) = self.win.window.as_ref().and_then(Window::toplevel) else { return };
        let seat = self.globals.seat.as_deref();
        match action {
            WindowAction::Move => {
                let Some(seat) = seat else { return };
                toplevel.r#move(seat, self.press_serial);
                self.let_go();
            }
            WindowAction::Resize(edge) => {
                let Some(seat) = seat else { return };
                toplevel.resize(seat, self.press_serial, xdg_resize_edge(edge));
                self.let_go();
            }
            WindowAction::Minimize => {
                toplevel.set_minimized();
                // (Told by no event of the compositor's: the core's state says it, until the window is shown again.)
                self.win.minimized = true;
                self.win.events.push_back(Event::Minimized);
            }
            WindowAction::ToggleMaximize => {
                if self.win.state.maximized {
                    toplevel.unset_maximized();
                } else {
                    toplevel.set_maximized();
                }
            }
            WindowAction::Close => self.win.events.push_back(Event::CloseRequest),
            WindowAction::Menu => {
                // (the menu's place in the window's geometry, which leaves out the room for its shadow)
                let [l, t, ..] = self.shadow_margin();
                if let Some(seat) = seat {
                    toplevel.show_window_menu(seat, self.press_serial, x as i32 - l, y as i32 - t);
                }
            }
            WindowAction::CaptionDoubleClick => {} // (the core's: what the desktop says it does)
        }
    }

    /// The pointer or the finger last pressed let go, as far as the app knows: the window manager takes it to move
    /// the window (no release comes to the window after).
    fn let_go(&mut self) {
        let time = crate::linux::sys::monotonic_now();
        match self.press {
            Press::Pointer => {
                self.held.let_go(); // (the compositor's move takes the pointer: nothing to call off as it leaves)
                let modifiers = self.keyboard.modifiers();
                self.win.events.push_back(Event::MouseUp {
                    x: self.pointer_x as f32,
                    y: self.pointer_y as f32,
                    button: crate::app::MouseButton::Left,
                    modifiers,
                    time,
                });
            }
            Press::Touch(id) => {
                if let Some((x, y)) = self.touches.remove(&id) {
                    self.win.events.push_back(Event::TouchUp { pointer: id as i64, x: x as f32, y: y as f32, time });
                }
            }
            Press::Tool(tool) => {
                let lifted = self.shared.tablet.borrow_mut().lift(tool, self.keyboard.modifiers(), time);
                self.win.events.extend(lifted);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_ui::window::WindowShape;

    #[test]
    fn scales_are_fractional_through_a_viewport() {
        assert_eq!(window_scale(150, true, 2), 1.25);
        assert_eq!(window_scale(150, false, 2), 2.0); // (no viewport: the whole scale)
        assert_eq!(window_scale(0, true, 2), 2.0);
        assert_eq!(window_scale(0, true, 0), 1.0);
        assert_eq!(pixels(801, 1.25), 1001);
        assert_eq!(pixels(800, 1.5), 1200);
        assert_eq!(pixels(0, 2.0), 1);
    }

    #[test]
    fn outputs_give_scale_and_refresh() {
        let o = |scale, refresh_mhz, entered| Output { scale, refresh_mhz, entered };
        assert_eq!(refresh_rate(&[]), 60.0);
        assert_eq!(refresh_rate(&[o(1, 59_951, false), o(2, 144_000, false)]), 59.951);
        assert_eq!(refresh_rate(&[o(1, 59_951, false), o(2, 144_000, true)]), 144.0);
        assert_eq!(output_scale(&[o(1, 0, true), o(3, 0, false), o(2, 0, true)]), 2);
        assert_eq!(output_scale(&[o(3, 0, false)]), 1);
    }

    /// An output's place: xdg-output's where it tells it, else wl_output's position and its mode over its scale;
    /// a panel's layer surface at the edge nearer its anchor, along it at the anchor.
    #[test]
    fn panels_go_to_their_outputs_edge_at_the_anchor() {
        let plain = OutputPlace { x: 1920, y: 0, mode_width: 3840, mode_height: 2160, ..Default::default() };
        assert_eq!(plain.logical(2), IntRect::new(1920, 0, 3840, 1080));
        let told = OutputPlace { logical_x: 1920, logical_width: 2560, logical_height: 1440, ..plain };
        assert_eq!(told.logical(2), IntRect::new(1920, 0, 4480, 1440));
        let output = IntRect::new(1920, 0, 3840, 1080);
        assert_eq!(layer_placement(IntOffset { x: 3800, y: 10 }, output, 380), (true, 1540)); // (kept on it)
        assert_eq!(layer_placement(IntOffset { x: 2880, y: 1070 }, output, 380), (false, 770));
        assert_eq!(layer_placement(IntOffset { x: 1925, y: 600 }, output, 380), (false, 0));
        assert_eq!(layer_placement(IntOffset { x: 2000, y: 10 }, output, 4000), (true, 0)); // (wider than it)
    }

    #[test]
    fn configure_states_are_read() {
        let array = |states: &[u32]| -> Vec<u8> { states.iter().flat_map(|s| s.to_ne_bytes()).collect() };
        let s = WindowState::from_states(&array(&[1, 4, 5, 6]));
        assert!(s.maximized && s.activated && !s.fullscreen && !s.suspended);
        assert_eq!(s.tiled, [false, false, true, true]);
        assert!(WindowState::from_states(&array(&[2, 9])).suspended);
        assert_eq!(WindowState::from_states(&[1, 0]), WindowState::default()); // (not a whole word)
    }

    /// A layer of `anchor`, reserving its thickness or not, `margin` dp from its edges.
    fn layer(anchor: PhysicalAnchor, reserve_space: bool, margin: f32) -> LayerSpec {
        let resolved = LayerSpec::resolved(&kompoz_ui::window::WindowLayer(), kompoz_graphics::LayoutDirection::Ltr);
        LayerSpec { anchor, reserve_space, margin: kompoz_graphics::Dp(margin), ..resolved }
    }

    #[test]
    fn layer_anchors_are_wlr_bits() {
        use PhysicalAnchor::*;
        let bits = [
            (Top, 1 | 4 | 8),
            (Bottom, 2 | 4 | 8),
            (Left, 1 | 2 | 4),
            (Right, 1 | 2 | 8),
            (TopLeft, 1 | 4),
            (TopRight, 1 | 8),
            (BottomLeft, 2 | 4),
            (BottomRight, 2 | 8),
            (Center, 0),
            (Fill, 15),
        ];
        for (anchor, expected) in bits {
            assert_eq!(layer_anchor_bits(anchor), expected, "{anchor:?}");
        }
    }

    /// (A panel at the top keeping the other windows out of its height, the compositor adding its margin, as the
    /// protocol counts it; one that doesn't reserve, or a centered one, none; a full screen one over the other panels.)
    #[test]
    fn a_reserving_top_panel_takes_its_height() {
        assert_eq!(layer_exclusive_zone(&layer(PhysicalAnchor::Top, true, 0.0), 1920, 36, [0; 4]), 36);
        assert_eq!(layer_exclusive_zone(&layer(PhysicalAnchor::Top, true, 4.0), 1920, 36, [0; 4]), 36);
        assert_eq!(layer_exclusive_zone(&layer(PhysicalAnchor::Top, false, 0.0), 1920, 36, [0; 4]), 0);
        assert_eq!(layer_exclusive_zone(&layer(PhysicalAnchor::Center, true, 0.0), 640, 480, [0; 4]), 0);
        assert_eq!(layer_exclusive_zone(&layer(PhysicalAnchor::Fill, true, 0.0), 1920, 1080, [0; 4]), -1);
        assert_eq!(layer_exclusive_zone(&layer(PhysicalAnchor::Left, true, 0.0), 48, 1080, [0; 4]), 48); // (its width)
    }

    #[test]
    fn an_edge_layer_leaves_its_length_to_the_compositor() {
        assert_eq!(layer_size(&layer(PhysicalAnchor::Top, true, 0.0), 1920, 36, [0; 4]), (0, 36));
        assert_eq!(layer_size(&layer(PhysicalAnchor::Left, false, 0.0), 48, 1080, [0; 4]), (48, 0));
        assert_eq!(layer_size(&layer(PhysicalAnchor::Center, false, 0.0), 640, 480, [0; 4]), (640, 480));
        assert_eq!(layer_size(&layer(PhysicalAnchor::Fill, false, 0.0), 640, 480, [0; 4]), (0, 0));
    }

    /// (stage 21) A shaped layer's shadow in room round it: its surface the window and that room (along an edge it
    /// stretches on, the compositor's length), its margin to the compositor less the room on its edges (the window
    /// itself where `margin` says), its exclusive zone its thickness and the room on its edge (the compositor adding
    /// its margin: thickness + margin kept as without a shadow), its blur and its input the window's rounded shape.
    #[test]
    fn a_shaped_layers_shadow_has_room_round_it_the_window_where_it_was() {
        // (a shadow 12 round, 4 down: 12 left and right, 8 above, 16 below)
        let insets = [12, 8, 12, 16];
        // A top panel 36 high, 0 from the edges, reserving: room below it alone.
        let top = layer(PhysicalAnchor::Top, true, 0.0);
        let room = layer_room(&top, insets);
        assert_eq!(room, [0, 0, 0, 16]);
        assert_eq!(layer_size(&top, 1920, 36, room), (0, 52), "the window and the room below it");
        assert_eq!(layer_margins(&top, room), (0, 0, 0, 0));
        assert_eq!(layer_exclusive_zone(&top, 1920, 36, room), 36, "its thickness: the shadow covers windows");
        // The compositor's configure is the surface's: the window inside the room.
        assert_eq!(layer_window_size((1920, 52), room), (1920, 36));
        // Its blur and its input: the window, rounded 12, the room below left out.
        let shape = WindowShape::window(1920, 52, room, 12.0);
        assert_eq!((shape.rect, shape.radius), ([0, 0, 1920, 36], 12.0));
        assert!(!shape.contains(0, 0) && shape.contains(12, 0) && !shape.contains(960, 40), "rounded, the room out");
        assert_eq!(WindowShape::input(1920, 52, room, 0, 12.0), shape, "the input region the same shape");
        // 10 from the edges: room above and beside it (8 and 10: cut to the margin), the margins what is left, the
        // zone counting the room above it (the compositor adds its margin of 2: 36 + 10 kept).
        let top = layer(PhysicalAnchor::Top, true, 10.0);
        let room = layer_room(&top, insets);
        assert_eq!(room, [10, 8, 10, 16]);
        assert_eq!(layer_margins(&top, room), (2, 0, 10, 0), "top, right, bottom, left");
        assert_eq!(layer_exclusive_zone(&top, 1880, 36, room), 44);
        assert_eq!(layer_size(&top, 1880, 36, room), (0, 60));
        assert_eq!(layer_window_size((1920, 60), room), (1900, 36));
        // A left panel 48 wide, 4 from the edges: its zone its width and the room left of it.
        let left = layer(PhysicalAnchor::Left, true, 4.0);
        let room = layer_room(&left, insets);
        assert_eq!(room, [4, 4, 12, 4]);
        assert_eq!(layer_exclusive_zone(&left, 48, 1072, room), 52);
        assert_eq!(layer_size(&left, 48, 1072, room), (64, 0));
        // A centered launcher: the room the same on both sides of each axis, its size the window and the room.
        let center = layer(PhysicalAnchor::Center, false, 0.0);
        let room = layer_room(&center, insets);
        assert_eq!(room, [12, 16, 12, 16]);
        assert_eq!(layer_size(&center, 640, 480, room), (664, 512));
        // (not reserving: no zone, whatever its room)
        let free = layer(PhysicalAnchor::Top, false, 10.0);
        assert_eq!(layer_exclusive_zone(&free, 1880, 36, layer_room(&free, insets)), 0);
        assert_eq!(layer_exclusive_zone(&layer(PhysicalAnchor::Bottom, false, 0.0), 1920, 36, [0, 0, 0, 16]), 0);
        // (no shadow: as before)
        assert_eq!(layer_room(&top, [0; 4]), [0; 4]);
        assert_eq!(layer_margins(&top, [0; 4]), (10, 10, 10, 10));
    }

    #[test]
    fn layer_levels_are_the_protocols() {
        assert_eq!(layer_level(LayerLevel::Background), ZwlrLayerShellV1Layer::BACKGROUND);
        assert_eq!(layer_level(LayerLevel::Bottom), ZwlrLayerShellV1Layer::BOTTOM);
        assert_eq!(layer_level(LayerLevel::Top), ZwlrLayerShellV1Layer::TOP);
        assert_eq!(layer_level(LayerLevel::Overlay), ZwlrLayerShellV1Layer::OVERLAY);
    }

    #[test]
    fn keyboard_none_never_takes_focus() {
        use ZwlrLayerSurfaceV1KeyboardInteractivity as K;
        for version in 1..=5 {
            assert_eq!(layer_keyboard(LayerKeyboard::None, version), K::NONE, "v{version}");
            assert_eq!(layer_keyboard(LayerKeyboard::Exclusive, version), K::EXCLUSIVE, "v{version}");
        }
        assert_eq!(layer_keyboard(LayerKeyboard::OnDemand, 4), K::ON_DEMAND);
        assert_eq!(layer_keyboard(LayerKeyboard::OnDemand, 5), K::ON_DEMAND);
    }

    /// (stage 21) Before layer-shell 4 (no on demand) an `OnDemand` layer takes no keyboard rather than all of it
    /// (which would take it from every other window as the layer opens, until it closes); a tray icon's panel, which
    /// closes as it loses the keyboard, still takes all of it there.
    #[test]
    fn on_demand_before_version_4_takes_no_keyboard() {
        use ZwlrLayerSurfaceV1KeyboardInteractivity as K;
        for version in 1..=3 {
            assert_eq!(layer_keyboard(LayerKeyboard::OnDemand, version), K::NONE, "v{version}");
            assert_eq!(popup_keyboard(version), K::EXCLUSIVE, "a popup, v{version}");
        }
        assert_eq!(popup_keyboard(4), K::ON_DEMAND);
    }

    /// (stage 21) A layer's surface taken away by the compositor waits for an output: one shown before is opened again
    /// as soon as any output is there (the compositor's choice of it); one closed before it was ever shown (no output
    /// for it) only once a new output comes — never at once again, which the compositor would close as well.
    #[test]
    fn a_closed_layer_is_opened_again_once_an_output_is_there() {
        let shown = LayerGone::closed(true);
        assert_eq!(shown, LayerGone::Closed);
        assert!(shown.reopen_now(1), "another output left: at once");
        assert!(!shown.reopen_now(0), "none left: waiting");
        assert_eq!(shown.output_came(), LayerGone::Closed);
        let never = LayerGone::closed(false);
        assert_eq!(never, LayerGone::NoOutput);
        assert!(!never.reopen_now(2), "the outputs there had none for it");
        let came = never.output_came();
        assert!(came.reopen_now(1), "a new output: tried again");
        assert!(!LayerGone::No.reopen_now(1) && LayerGone::No.output_came() == LayerGone::No, "a layer shown");
    }

    #[test]
    fn a_window_floats_unless_maximized_fullscreen_or_tiled() {
        let array = |states: &[u32]| -> Vec<u8> { states.iter().flat_map(|s| s.to_ne_bytes()).collect() };
        assert!(WindowState::default().floating());
        assert!(WindowState::from_states(&array(&[4])).floating()); // (activated only)
        for state in [1, 2, 5, 6, 7, 8] {
            assert!(!WindowState::from_states(&array(&[state])).floating(), "state {state}");
        }
    }
}
