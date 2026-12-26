//! An SVG document drawn (Skia's SkSVGRenderContext and its nodes' onRender): each element through its transform,
//! its presentation attributes inherited (SkSVGPresentationContext), a layer for a group's opacity (a shape's with
//! a fill or a stroke but not both fades its paint instead), its clip-path, its mask, its filter; shapes filled then
//! stroked, in a color, a gradient or a pattern, then their markers; text, images and foreign objects.

use super::filter::{self, CompositeOp, FeKind, Input, Pixels, TransferFn};
use super::markers::{Vertex, path_vertices, points_vertices};
use super::values::{Affine, AspectRatio, Length, SvgColor, SvgPaint, Unit, view_box_transform};
use super::{Gradient, ImageContent, Kind, Node, Orient, Pattern, Props, SvgDom, UseRef, Viewport};
use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::{
    BlendMode, Color, ColorFilter, ColorMatrix, Constraints, CornerRadius, Density, ImageBitmap, ImageBitmapConfig,
    ImageShader, LayoutDirection, LinearGradientShader, Offset, Path, PathCommand, PathDirection, PathEffect,
    PathFillType, PathOperation, RadialGradientShader, Rect, RoundRect, Size, StrokeCap, StrokeJoin, TileMode,
};
use kompoz_text::FontFamilyResolver;
use kompoz_text::{TextMeasurer, TextOverflow, TextStyle};
use kompoz_ui::draw::{Canvas, DrawScope, Paint, PaintingStyle, pending_draws};
use kompoz_ui::graphics_context::ClipOp;
use std::collections::HashMap;
use std::rc::Rc;

/// How deep `use` references (and gradient, pattern, mask, marker and clip references) go before they are taken as
/// a cycle.
const MAX_DEPTH: usize = 32;
/// The most pixels a filter's region or a pattern's tile is drawn at (past it, at a coarser scale).
const MAX_PIXELS: f32 = 4096.0 * 4096.0;
/// The most filtered pictures a document keeps.
const MAX_FILTERED: usize = 64;

/// Which way a percentage length goes (SkSVGLengthContext::LengthType).
#[derive(Clone, Copy)]
pub(super) enum Dir {
    H,
    V,
    Other,
}

/// What percentages are of: the nearest viewport's size (SkSVGLengthContext).
#[derive(Clone, Copy, Debug)]
pub(super) struct Lctx {
    pub(super) w: f32,
    pub(super) h: f32,
}

impl Lctx {
    pub(super) fn resolve(&self, l: Length, dir: Dir) -> f32 {
        if l.unit == Unit::Percentage {
            let size = match dir {
                Dir::H => self.w,
                Dir::V => self.h,
                Dir::Other => ((self.w * self.w + self.h * self.h) / 2.0).sqrt(),
            };
            return l.value * size / 100.0;
        }
        super::values::absolute_px(l).unwrap_or(0.0)
    }
}

/// The inherited properties where an element is drawn (SkSVGPresentationContext's fInherited), the initial ones
/// SVG's.
#[derive(Clone, Debug)]
pub(super) struct Inherited {
    pub(super) fill: SvgPaint,
    pub(super) fill_opacity: f32,
    pub(super) fill_rule: PathFillType,
    pub(super) clip_rule: PathFillType,
    pub(super) stroke: SvgPaint,
    pub(super) stroke_opacity: f32,
    pub(super) stroke_width: Length,
    pub(super) cap: StrokeCap,
    pub(super) join: StrokeJoin,
    pub(super) miter: f32,
    pub(super) dash: Option<Vec<Length>>,
    pub(super) dash_offset: Length,
    pub(super) color: u32,
    pub(super) hidden: bool,
    pub(super) font_family: String,
    pub(super) font_size: f32,
    pub(super) font_weight: i32,
    pub(super) italic: bool,
    pub(super) text_anchor: u8,
    pub(super) letter_spacing: Length,
    pub(super) word_spacing: Length,
    pub(super) cif_linear: bool,
    pub(super) markers: [Option<String>; 3],
}

impl Inherited {
    pub(super) fn initial() -> Inherited {
        Inherited {
            fill: SvgPaint::Color(SvgColor::Argb(0xFF00_0000)),
            fill_opacity: 1.0,
            fill_rule: PathFillType::NonZero,
            clip_rule: PathFillType::NonZero,
            stroke: SvgPaint::None,
            stroke_opacity: 1.0,
            stroke_width: Length::number(1.0),
            cap: StrokeCap::Butt,
            join: StrokeJoin::Miter,
            miter: 4.0,
            dash: None,
            dash_offset: Length::number(0.0),
            color: 0xFF00_0000,
            hidden: false,
            font_family: String::new(),
            font_size: super::values::EM_PX,
            font_weight: 400,
            italic: false,
            text_anchor: 0,
            letter_spacing: Length::number(0.0),
            word_spacing: Length::number(0.0),
            cif_linear: true,
            markers: [None, None, None],
        }
    }

    /// These with an element's presentation attributes over them.
    pub(super) fn with(&self, p: &Props) -> Inherited {
        let mut i = self.clone();
        if let Some(v) = &p.fill {
            i.fill = v.clone();
        }
        if let Some(v) = p.fill_opacity {
            i.fill_opacity = v;
        }
        if let Some(v) = p.fill_rule {
            i.fill_rule = v;
        }
        if let Some(v) = p.clip_rule {
            i.clip_rule = v;
        }
        if let Some(v) = &p.stroke {
            i.stroke = v.clone();
        }
        if let Some(v) = p.stroke_opacity {
            i.stroke_opacity = v;
        }
        if let Some(v) = p.stroke_width {
            i.stroke_width = v;
        }
        if let Some(v) = p.stroke_linecap {
            i.cap = v;
        }
        if let Some(v) = p.stroke_linejoin {
            i.join = v;
        }
        if let Some(v) = p.stroke_miterlimit {
            i.miter = v;
        }
        if let Some(v) = &p.stroke_dasharray {
            i.dash = v.clone();
        }
        if let Some(v) = p.stroke_dashoffset {
            i.dash_offset = v;
        }
        // (`color: currentColor` is the parent's)
        if let Some(SvgColor::Argb(c)) = p.color {
            i.color = c;
        }
        if let Some(v) = p.visibility_hidden {
            i.hidden = v;
        }
        if let Some(v) = &p.font_family {
            i.font_family = v.clone();
        }
        if let Some(v) = &p.font_size {
            i.font_size = super::text::font_size_px(v, self.font_size);
        }
        if let Some(v) = &p.font_weight {
            i.font_weight = super::text::font_weight_of(v, self.font_weight);
        }
        if let Some(v) = p.font_italic {
            i.italic = v;
        }
        if let Some(v) = p.text_anchor {
            i.text_anchor = v;
        }
        if let Some(v) = p.letter_spacing {
            i.letter_spacing = v;
        }
        if let Some(v) = p.word_spacing {
            i.word_spacing = v;
        }
        if let Some(v) = p.cif_linear {
            i.cif_linear = v;
        }
        for (m, given) in i.markers.iter_mut().zip(&p.markers) {
            if let Some(v) = given {
                *m = v.clone();
            }
        }
        i
    }

    pub(super) fn resolve_color(&self, c: SvgColor) -> u32 {
        match c {
            SvgColor::Argb(c) => c,
            SvgColor::Current => self.color,
        }
    }
}

/// `argb` with its alpha times `opacity`.
fn color_of(argb: u32, opacity: f32) -> Color {
    let a = ((argb >> 24) as f32 / 255.0 * opacity).clamp(0.0, 1.0);
    let c = Color::from_argb(argb | 0xFF00_0000);
    Color::new(c.red(), c.green(), c.blue(), a)
}

/// A paint of `argb` faded by `opacity`.
fn solid_paint(argb: u32, opacity: f32) -> Paint {
    Paint { color: color_of(argb, opacity), ..Paint::default() }
}

/// The path's tight bounds (Skia's computeTightBounds: its curves' extremes, not their control points); none for
/// an empty path.
pub(super) fn tight_bounds(path: &Path) -> Option<Rect> {
    let (mut l, mut t, mut r, mut b) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    let mut add = |p: Offset| {
        l = l.min(p.x);
        t = t.min(p.y);
        r = r.max(p.x);
        b = b.max(p.y);
    };
    let (mut current, mut start) = (Offset::Zero, Offset::Zero);
    for c in path.commands() {
        match *c {
            PathCommand::Move(p) => {
                add(p);
                current = p;
                start = p;
            }
            PathCommand::Line(p) => {
                add(p);
                current = p;
            }
            PathCommand::Quadratic(c1, p) => {
                add(p);
                let at = |s: f32| {
                    let u = 1.0 - s;
                    Offset::new(
                        u * u * current.x + 2.0 * u * s * c1.x + s * s * p.x,
                        u * u * current.y + 2.0 * u * s * c1.y + s * s * p.y,
                    )
                };
                for (a, m, z) in [(current.x, c1.x, p.x), (current.y, c1.y, p.y)] {
                    let d = a - 2.0 * m + z;
                    if d != 0.0 {
                        let s = (a - m) / d;
                        if s > 0.0 && s < 1.0 {
                            add(at(s));
                        }
                    }
                }
                current = p;
            }
            PathCommand::Conic(c1, p, w) => {
                add(p);
                for k in 1..32 {
                    let s = k as f32 / 32.0;
                    let u = 1.0 - s;
                    let (k0, k1, k2) = (u * u, 2.0 * w * u * s, s * s);
                    let den = k0 + k1 + k2;
                    add(Offset::new(
                        (k0 * current.x + k1 * c1.x + k2 * p.x) / den,
                        (k0 * current.y + k1 * c1.y + k2 * p.y) / den,
                    ));
                }
                current = p;
            }
            PathCommand::Cubic(c1, c2, p) => {
                add(p);
                let at = |s: f32| {
                    let u = 1.0 - s;
                    let (k0, k1, k2, k3) = (u * u * u, 3.0 * u * u * s, 3.0 * u * s * s, s * s * s);
                    Offset::new(
                        k0 * current.x + k1 * c1.x + k2 * c2.x + k3 * p.x,
                        k0 * current.y + k1 * c1.y + k2 * c2.y + k3 * p.y,
                    )
                };
                for (p0, p1, p2, p3) in [(current.x, c1.x, c2.x, p.x), (current.y, c1.y, c2.y, p.y)] {
                    // B'(s)/3 = a s^2 + b s + c
                    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
                    let bb = 2.0 * (p0 - 2.0 * p1 + p2);
                    let cc = p1 - p0;
                    let mut roots = [f32::NAN; 2];
                    if a.abs() < 1e-12 {
                        if bb != 0.0 {
                            roots[0] = -cc / bb;
                        }
                    } else {
                        let disc = bb * bb - 4.0 * a * cc;
                        if disc >= 0.0 {
                            let q = disc.sqrt();
                            roots = [(-bb + q) / (2.0 * a), (-bb - q) / (2.0 * a)];
                        }
                    }
                    for s in roots {
                        if s > 0.0 && s < 1.0 {
                            add(at(s));
                        }
                    }
                }
                current = p;
            }
            PathCommand::Close => current = start,
        }
    }
    (l <= r && t <= b).then(|| Rect::new(l, t, r, b))
}

/// The document drawn into `scope` at `width` by `height` (see [`SvgDom::render`]).
pub(super) fn render(
    dom: &SvgDom,
    scope: &mut DrawScope<'_>,
    width: f32,
    height: f32,
    fonts: &Rc<dyn FontFamilyResolver>,
) {
    if !(width > 0.0 && height > 0.0) {
        return;
    }
    let mut canvas = scope.canvas();
    let mut r = Renderer {
        dom,
        fonts: fonts.clone(),
        canvas: &mut canvas,
        ctm: Affine::IDENTITY,
        device: Rect::new(0.0, 0.0, width, height),
        active: Vec::new(),
    };
    r.render_node(0, &Inherited::initial(), Lctx { w: width, h: height }, Via::Root(width, height));
}

/// How an element is reached: the root (drawn at a size), by a `use` (a `symbol` or an `svg` given its size), or
/// as a child.
#[derive(Clone, Copy)]
pub(super) enum Via<'a> {
    Root(f32, f32),
    Use(&'a UseRef),
    Child,
}

pub(super) struct Renderer<'d, 'c, 'x> {
    pub(super) dom: &'d SvgDom,
    /// The fonts text is drawn in (see [`text`](super::text)).
    pub(super) fonts: Rc<dyn FontFamilyResolver>,
    pub(super) canvas: &'c mut Canvas<'x>,
    /// The transform from the user space drawn in now to where drawing started.
    pub(super) ctm: Affine,
    /// What is drawn into, where drawing started.
    pub(super) device: Rect,
    /// The elements being drawn through a `use` (and clip paths, masks, patterns, markers being resolved): not
    /// entered again.
    pub(super) active: Vec<usize>,
}

/// A length that is a fraction of the object's bounding box (a number as it is, a percentage of 1).
fn fraction(l: Length) -> f32 {
    if l.unit == Unit::Percentage { l.value / 100.0 } else { super::values::absolute_px(l).unwrap_or(0.0) }
}

/// A rect given as x, y, width and height (each unset the default given), in the object's bounding box `obb`
/// (fractions of it) or in user space (lengths of the viewport).
fn rect_in(rect: &[Option<Length>; 4], defaults: [Length; 4], obb: Option<Rect>, lctx: Lctx) -> Option<Rect> {
    let [x, y, w, h] = [0, 1, 2, 3].map(|k| rect[k].unwrap_or(defaults[k]));
    match obb {
        Some(b) => {
            let (bw, bh) = (b.right - b.left, b.bottom - b.top);
            let (x, y) = (b.left + fraction(x) * bw, b.top + fraction(y) * bh);
            Some(Rect::new(x, y, x + fraction(w) * bw, y + fraction(h) * bh))
        }
        None => {
            let (x, y) = (lctx.resolve(x, Dir::H), lctx.resolve(y, Dir::V));
            Some(Rect::new(x, y, x + lctx.resolve(w, Dir::H), y + lctx.resolve(h, Dir::V)))
        }
    }
}

/// An image placed: its picture, the transform from its pixels to user space, where it is clipped.
struct Placed<'a> {
    content: &'a ImageContent,
    to_user: Affine,
    clip: Rect,
    size: (f32, f32),
}

impl<'d> Renderer<'d, '_, '_> {
    pub(super) fn node(&self, id: usize) -> &'d Node {
        &self.dom.nodes[id]
    }

    pub(super) fn save(&mut self) -> Affine {
        self.canvas.save();
        self.ctm
    }

    pub(super) fn restore(&mut self, ctm: Affine) {
        self.canvas.restore();
        self.ctm = ctm;
    }

    pub(super) fn concat(&mut self, m: Affine) {
        if !m.is_identity() {
            self.canvas.concat(&m.to_matrix());
            self.ctm = self.ctm.pre(m);
        }
    }

    /// What can be drawn into, in user space now (none where nothing can be seen through the transform).
    fn visible(&self) -> Option<Rect> {
        Some(self.ctm.invert()?.map_rect(self.device))
    }

    /// A layer through `paint` over what can be drawn into (SkCanvas::saveLayer with no bounds); false if nothing
    /// can be seen through the transform.
    fn push_layer_with(&mut self, paint: &Paint) -> bool {
        let Some(bounds) = self.visible() else { return false };
        self.canvas.save_layer(bounds, paint);
        true
    }

    /// A layer faded by `opacity`.
    fn push_layer(&mut self, opacity: f32) -> bool {
        let mut paint = Paint::default();
        paint.set_alpha(opacity);
        self.push_layer_with(&paint)
    }

    /// Enters a viewport (SkSVGSVG::onPrepareToRender): clipped to it where `clip` (SVG's overflow: hidden), its
    /// viewBox mapped onto it; the lengths in it then of the viewBox's size (or its own). None: nothing is drawn
    /// in it (an empty size or viewBox).
    fn enter_viewport(&mut self, at: Rect, view_box: Option<Rect>, par: AspectRatio, clip: bool) -> Option<Lctx> {
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        if !(w > 0.0 && h > 0.0) {
            return None;
        }
        if clip {
            self.canvas.clip_rect(at, ClipOp::Intersect);
        }
        let mut content = Affine::translate(at.left, at.top);
        let mut lctx = Lctx { w, h };
        if let Some(vb) = view_box {
            let (vw, vh) = (vb.right - vb.left, vb.bottom - vb.top);
            if !(vw > 0.0 && vh > 0.0) {
                return None;
            }
            content = content.pre(view_box_transform(vb, Rect::new(0.0, 0.0, w, h), par));
            lctx = Lctx { w: vw, h: vh };
        }
        self.concat(content);
        Some(lctx)
    }

    /// A viewport's rect where it is: its x and y (the root's ignored), its size (a `use`'s over its own; none:
    /// 100%).
    fn viewport_rect(vp: &Viewport, lctx: Lctx, size: Option<(Option<Length>, Option<Length>)>) -> Rect {
        let (uw, uh) = size.unwrap_or((None, None));
        let full = Length::percent(100.0);
        let x = lctx.resolve(vp.x, Dir::H);
        let y = lctx.resolve(vp.y, Dir::V);
        let w = lctx.resolve(uw.or(vp.width).unwrap_or(full), Dir::H);
        let h = lctx.resolve(uh.or(vp.height).unwrap_or(full), Dir::V);
        Rect::new(x, y, x + w, y + h)
    }

    /// Element `id` drawn (SkSVGNode::render): not if it is one that isn't drawn where it is, is `display: none`
    /// or (as Skia has it, with all in it) `visibility: hidden`. Through its opacity, its clip-path, its mask, then
    /// its filter (SVG's order: the filter first on what it draws, the clip and mask cutting that, faded last).
    pub(super) fn render_node(&mut self, id: usize, parent: &Inherited, lctx: Lctx, via: Via<'_>) {
        let dom = self.dom;
        let node = &dom.nodes[id];
        let drawn_here = match (&node.kind, via) {
            (Kind::Symbol(_), Via::Use(_)) => true,
            (k, _) => k.is_rendered(),
        };
        if !drawn_here || node.props.display_none {
            return;
        }
        let inh = parent.with(&node.props);
        // (a text's spans may be visible in a hidden text: it is drawn run by run)
        if inh.hidden && !matches!(node.kind, Kind::Text(_)) {
            return;
        }
        if node.props.opacity.is_some_and(|o| o <= 0.0) {
            return;
        }
        let saved = self.save();
        let mut lctx = lctx;
        let entered = match (&node.kind, via) {
            (Kind::Svg(vp), Via::Root(w, h)) => {
                self.enter_viewport(Rect::new(0.0, 0.0, w, h), vp.view_box, AspectRatio::NONE, false)
            }
            (Kind::Svg(vp) | Kind::Symbol(vp), Via::Use(u)) => {
                let at = Self::viewport_rect(vp, lctx, Some((u.width, u.height)));
                self.enter_viewport(at, vp.view_box, vp.par, true)
            }
            (Kind::Svg(vp), _) => self.enter_viewport(Self::viewport_rect(vp, lctx, None), vp.view_box, vp.par, true),
            _ => Some(lctx),
        };
        let Some(inner) = entered else {
            self.restore(saved);
            return;
        };
        lctx = inner;
        self.concat(node.transform);
        let mut deferred = 1.0;
        let mut layers = 0;
        let filtered = node.props.filter.as_ref().and_then(|f| self.filter_of(f));
        if let Some(o) = node.props.opacity
            && o < 1.0
        {
            let (fills, strokes) = (inh.fill != SvgPaint::None, inh.stroke != SvgPaint::None);
            let markers = inh.markers.iter().any(Option::is_some);
            if node.kind.is_shape() && (fills ^ strokes) && !markers && filtered.is_none() {
                deferred = o; // (one draw: its paint faded, as Skia's applyOpacity does)
            } else if self.push_layer(o) {
                layers += 1;
            } else {
                self.restore(saved);
                return;
            }
        }
        let clipped = match &node.props.clip_path {
            Some(cid) => match self.resolve_clip(cid, id, &inh, lctx) {
                None => true,
                Some(p) if p.is_empty() => false,
                Some(p) => {
                    self.canvas.clip_path(&p, ClipOp::Intersect);
                    true
                }
            },
            None => true,
        };
        if clipped {
            let mask = node.props.mask.as_ref().and_then(|m| self.mask_of(m));
            if let Some(m) = mask {
                if self.push_layer(1.0) {
                    layers += 1;
                } else {
                    self.restore(saved);
                    return;
                }
                match filtered {
                    Some(f) => self.draw_filtered(f, id, &inh, lctx, deferred),
                    None => self.draw_content(id, &inh, lctx, deferred),
                }
                self.apply_mask(m, id, &inh, lctx);
            } else {
                match filtered {
                    Some(f) => self.draw_filtered(f, id, &inh, lctx, deferred),
                    None => self.draw_content(id, &inh, lctx, deferred),
                }
            }
        }
        for _ in 0..layers {
            self.canvas.restore();
        }
        self.restore(saved);
    }

    /// What element `id` draws itself (its children, its shape, its text, its picture).
    pub(super) fn draw_content(&mut self, id: usize, inh: &Inherited, lctx: Lctx, deferred: f32) {
        let dom = self.dom;
        let node = &dom.nodes[id];
        match &node.kind {
            Kind::Svg(_) | Kind::G | Kind::Symbol(_) => {
                for &c in &node.children {
                    self.render_node(c, inh, lctx, Via::Child);
                }
            }
            Kind::Switch => {
                let first = node.children.iter().copied().find(|&c| {
                    let n = &dom.nodes[c];
                    n.conditions_hold && n.kind.is_rendered()
                });
                if let Some(c) = first {
                    self.render_node(c, inh, lctx, Via::Child);
                }
            }
            Kind::Use(u) => self.render_use(u, inh, lctx),
            Kind::Text(_) => self.draw_text(id, inh, lctx),
            Kind::Image { .. } => self.draw_image_node(id, lctx),
            Kind::ForeignObject { .. } => self.draw_foreign_object(id, inh, lctx),
            _ => self.draw_shape(id, inh, lctx, deferred),
        }
    }

    /// The element a `use` refers to, moved by its x and y (SkSVGUse::onRender); not one being drawn through a
    /// `use` already.
    fn render_use(&mut self, u: &UseRef, inh: &Inherited, lctx: Lctx) {
        let Some(&target) = u.href.as_ref().and_then(|h| self.dom.ids.get(h)) else { return };
        if self.active.contains(&target) || self.active.len() >= MAX_DEPTH {
            return;
        }
        self.concat(Affine::translate(lctx.resolve(u.x, Dir::H), lctx.resolve(u.y, Dir::V)));
        self.active.push(target);
        self.render_node(target, inh, lctx, Via::Use(u));
        self.active.pop();
    }

    /// A shape's geometry in its user space (SkSVGShape's): none where it draws nothing (a rect or a circle of no
    /// size, a path of no data).
    fn shape_path(&self, id: usize, lctx: Lctx) -> Option<Path> {
        let r = |l: Length, d: Dir| lctx.resolve(l, d);
        let mut p = Path::new();
        match &self.node(id).kind {
            Kind::Path(path, _) => p = path.clone(),
            Kind::Rect { x, y, width, height, rx, ry } => {
                let (x, y, w, h) = (r(*x, Dir::H), r(*y, Dir::V), r(*width, Dir::H), r(*height, Dir::V));
                if !(w > 0.0 && h > 0.0) {
                    return None;
                }
                let rx = rx.map(|v| r(v, Dir::H)).filter(|v| *v >= 0.0);
                let ry = ry.map(|v| r(v, Dir::V)).filter(|v| *v >= 0.0);
                let (rx, ry) = match (rx, ry) {
                    (Some(a), Some(b)) => (a, b),
                    (Some(a), None) => (a, a),
                    (None, Some(b)) => (b, b),
                    (None, None) => (0.0, 0.0),
                };
                let (rx, ry) = (rx.min(w / 2.0), ry.min(h / 2.0));
                let rect = Rect::new(x, y, x + w, y + h);
                if rx > 0.0 && ry > 0.0 {
                    p.add_round_rect(
                        &RoundRect::from_rect_radius(rect, CornerRadius::new(rx, ry)),
                        PathDirection::Clockwise,
                    );
                } else {
                    p.add_rect(rect, PathDirection::Clockwise);
                }
            }
            Kind::Circle { cx, cy, r: radius } => {
                let (cx, cy, rr) = (r(*cx, Dir::H), r(*cy, Dir::V), r(*radius, Dir::Other));
                if rr.is_nan() || rr <= 0.0 {
                    return None;
                }
                p.add_oval(Rect::new(cx - rr, cy - rr, cx + rr, cy + rr), PathDirection::Clockwise);
            }
            Kind::Ellipse { cx, cy, rx, ry } => {
                let (cx, cy) = (r(*cx, Dir::H), r(*cy, Dir::V));
                let rx = rx.map(|v| r(v, Dir::H));
                let ry = ry.map(|v| r(v, Dir::V));
                let (rx, ry) = match (rx, ry) {
                    (Some(a), Some(b)) => (a, b),
                    (Some(a), None) => (a, a),
                    (None, Some(b)) => (b, b),
                    (None, None) => return None,
                };
                if !(rx > 0.0 && ry > 0.0) {
                    return None;
                }
                p.add_oval(Rect::new(cx - rx, cy - ry, cx + rx, cy + ry), PathDirection::Clockwise);
            }
            Kind::Line { x1, y1, x2, y2 } => {
                p.move_to(r(*x1, Dir::H), r(*y1, Dir::V));
                p.line_to(r(*x2, Dir::H), r(*y2, Dir::V));
            }
            Kind::Polyline(pts) | Kind::Polygon(pts) => {
                let (first, rest) = pts.split_first()?;
                p.move_to(first.x, first.y);
                for q in rest {
                    p.line_to(q.x, q.y);
                }
                if matches!(self.node(id).kind, Kind::Polygon(_)) {
                    p.close();
                }
            }
            _ => return None,
        }
        (!p.is_empty()).then_some(p)
    }

    /// A shape filled, then stroked (SkSVGShape::onRender), its paints faded by `deferred` (its opacity, where it
    /// takes it so), then its markers.
    fn draw_shape(&mut self, id: usize, inh: &Inherited, lctx: Lctx, deferred: f32) {
        let Some(mut path) = self.shape_path(id, lctx) else { return };
        path.fill_type = inh.fill_rule;
        let bounds = tight_bounds(&path);
        if !matches!(self.node(id).kind, Kind::Line { .. })
            && let Some(paint) = self.paint(&inh.fill, inh.fill_opacity * deferred, inh, bounds, lctx)
        {
            self.canvas.draw_path(&path, &paint);
        }
        let width = lctx.resolve(inh.stroke_width, Dir::Other);
        if width > 0.0
            && let Some(mut paint) = self.paint(&inh.stroke, inh.stroke_opacity * deferred, inh, bounds, lctx)
        {
            paint.style = PaintingStyle::Stroke;
            paint.stroke_width = width;
            paint.stroke_cap = inh.cap;
            paint.stroke_join = inh.join;
            paint.stroke_miter_limit = inh.miter;
            paint.path_effect = Self::dash(inh, lctx);
            self.canvas.draw_path(&path, &paint);
        }
        self.draw_markers(id, inh, lctx);
    }

    /// The stroke's dashes (SkSVGRenderContext's stroke paint): its lengths, given twice if there is an odd number
    /// of them, from its offset; none for none, a negative one or all 0 (a solid stroke).
    fn dash(inh: &Inherited, lctx: Lctx) -> Option<PathEffect> {
        let dashes = inh.dash.as_ref()?;
        let mut intervals: Vec<f32> = dashes.iter().map(|d| lctx.resolve(*d, Dir::Other)).collect();
        if intervals.is_empty() || intervals.iter().any(|v| *v < 0.0) || intervals.iter().sum::<f32>() <= 0.0 {
            return None;
        }
        if intervals.len() % 2 == 1 {
            intervals.extend_from_within(..);
        }
        Some(PathEffect::dash_path_effect(&intervals, lctx.resolve(inh.dash_offset, Dir::Other)))
    }

    /// The paint for a fill or a stroke (SkSVGRenderContext::commonPaint): none for `none`; a color; a gradient or
    /// a pattern (over `bounds`, the shape's, where its units are the object's bounding box), or the fallback where
    /// the IRI is neither (none given: none); its alpha times `opacity`.
    pub(super) fn paint(
        &self,
        paint: &SvgPaint,
        opacity: f32,
        inh: &Inherited,
        bounds: Option<Rect>,
        lctx: Lctx,
    ) -> Option<Paint> {
        let solid = |argb: u32| solid_paint(argb, opacity);
        match paint {
            SvgPaint::None => None,
            SvgPaint::Color(c) => Some(solid(inh.resolve_color(*c))),
            SvgPaint::Iri(id, fallback) => match self.dom.ids.get(id).map(|&g| (g, &self.node(g).kind)) {
                Some((g, Kind::Gradient(_))) => self.gradient_paint(g, opacity, bounds, lctx),
                Some((p, Kind::Pattern(_))) => self.pattern_paint(p, opacity, bounds, lctx),
                _ => fallback.map(|c| solid(inh.resolve_color(c))),
            },
        }
    }

    /// A gradient's attributes and stops, each taken from the first of it and the gradients its href leads to
    /// that has them (its coordinates only from gradients of its kind), and its stops' colors.
    fn resolve_gradient(&self, id: usize) -> (Gradient, Vec<(f32, u32)>) {
        let Kind::Gradient(first) = &self.node(id).kind else { unreachable!("a gradient") };
        let mut g = Gradient { radial: first.radial, ..Gradient::default() };
        let mut stops: Option<Vec<(f32, u32)>> = None;
        let mut chain = vec![id];
        let mut at = id;
        while let Kind::Gradient(h) = &self.node(at).kind {
            g.units_obb = g.units_obb.or(h.units_obb);
            g.transform = g.transform.or(h.transform);
            g.spread = g.spread.or(h.spread);
            if h.radial == g.radial {
                for (c, v) in g.coords.iter_mut().zip(h.coords) {
                    *c = c.or(v);
                }
            }
            if stops.is_none() {
                let own = self.stops_of(at);
                if !own.is_empty() {
                    stops = Some(own);
                }
            }
            match h.href.as_ref().and_then(|r| self.dom.ids.get(r)) {
                Some(&next) if !chain.contains(&next) && chain.len() < MAX_DEPTH => {
                    chain.push(next);
                    at = next;
                }
                _ => break,
            }
        }
        (g, stops.unwrap_or_default())
    }

    /// A gradient element's stops (SkSVGGradient::collectColorStops): each offset at least the one before, its
    /// color (`currentColor` the stop's `color`) faded by its stop-opacity.
    fn stops_of(&self, id: usize) -> Vec<(f32, u32)> {
        let gradient = self.node(id);
        let mut out: Vec<(f32, u32)> = Vec::new();
        for &c in &gradient.children {
            let n = self.node(c);
            let Kind::Stop { offset } = n.kind else { continue };
            let color = n.props.color.or(gradient.props.color);
            let current = match color {
                Some(SvgColor::Argb(a)) => a,
                _ => 0xFF00_0000,
            };
            let argb = match n.props.stop_color.unwrap_or(SvgColor::Argb(0xFF00_0000)) {
                SvgColor::Argb(a) => a,
                SvgColor::Current => current,
            };
            let alpha = ((argb >> 24) as f32 * n.props.stop_opacity.unwrap_or(1.0)).round() as u32;
            let offset = out.last().map_or(offset, |l| offset.max(l.0));
            out.push((offset, (argb & 0x00FF_FFFF) | alpha.min(255) << 24));
        }
        out
    }

    /// A gradient's paint (SkSVGGradient::onAsPaint): its shader through its gradientTransform, then (its units
    /// the object's bounding box) onto `bounds`; one stop (or ends at one place, or a radius of 0) its last color;
    /// no stops, or a bounding box of no size, nothing. A radial gradient's focal point isn't taken (KR's radial
    /// gradients have none): it goes from its center.
    fn gradient_paint(&self, id: usize, opacity: f32, bounds: Option<Rect>, lctx: Lctx) -> Option<Paint> {
        let (g, stops) = self.resolve_gradient(id);
        let last = stops.last()?.1;
        let solid = |argb: u32| solid_paint(argb, opacity);
        if stops.len() == 1 {
            return Some(solid(last));
        }
        let obb = g.units_obb.unwrap_or(true);
        let mut local = Affine::IDENTITY;
        let lctx = if obb {
            let b = bounds?;
            let (w, h) = (b.right - b.left, b.bottom - b.top);
            if !(w > 0.0 && h > 0.0) {
                return None;
            }
            local = Affine::translate(b.left, b.top).pre(Affine::scale(w, h));
            Lctx { w: 1.0, h: 1.0 }
        } else {
            lctx
        };
        local = local.pre(g.transform.unwrap_or(Affine::IDENTITY));
        local.invert()?;
        let tile = g.spread.unwrap_or(TileMode::Clamp);
        let colors: Vec<Color> = stops.iter().map(|s| Color::from_argb(s.1)).collect();
        let offsets: Vec<f32> = stops.iter().map(|s| s.0).collect();
        let pct = |v: f32| Length::percent(v);
        let shader = if g.radial {
            let [cx, cy, r, _, _] = g.coords;
            let center = Offset::new(
                lctx.resolve(cx.unwrap_or(pct(50.0)), Dir::H),
                lctx.resolve(cy.unwrap_or(pct(50.0)), Dir::V),
            );
            let r = lctx.resolve(r.unwrap_or(pct(50.0)), Dir::Other);
            if r < 0.0 {
                return None;
            }
            if r == 0.0 {
                return Some(solid(last));
            }
            RadialGradientShader(center, r, &colors, Some(&offsets), tile)
        } else {
            let [x1, y1, x2, y2, _] = g.coords;
            let from =
                Offset::new(lctx.resolve(x1.unwrap_or(pct(0.0)), Dir::H), lctx.resolve(y1.unwrap_or(pct(0.0)), Dir::V));
            let to = Offset::new(
                lctx.resolve(x2.unwrap_or(pct(100.0)), Dir::H),
                lctx.resolve(y2.unwrap_or(pct(0.0)), Dir::V),
            );
            if from == to {
                return Some(solid(last));
            }
            LinearGradientShader(from, to, &colors, Some(&offsets), tile)
        };
        let mut paint = Paint { shader: Some(shader.transformed(&local.to_matrix())), ..Paint::default() };
        paint.set_alpha(opacity);
        Some(paint)
    }

    /// A pattern's attributes, each taken from the first of it and the patterns its href leads to that has them,
    /// and the pattern whose children draw it (the first that has any).
    fn resolve_pattern(&self, id: usize) -> (Pattern, usize) {
        let mut p = Pattern::default();
        let mut content = None;
        let mut chain = vec![id];
        let mut at = id;
        while let Kind::Pattern(h) = &self.node(at).kind {
            p.units_obb = p.units_obb.or(h.units_obb);
            p.content_obb = p.content_obb.or(h.content_obb);
            p.transform = p.transform.or(h.transform);
            p.view_box = p.view_box.or(h.view_box);
            p.par = p.par.or(h.par);
            for (c, v) in p.rect.iter_mut().zip(h.rect) {
                *c = c.or(v);
            }
            if content.is_none() && self.node(at).children.iter().any(|&c| self.node(c).kind.is_rendered()) {
                content = Some(at);
            }
            match h.href.as_ref().and_then(|r| self.dom.ids.get(r)) {
                Some(&next) if !chain.contains(&next) && chain.len() < MAX_DEPTH => {
                    chain.push(next);
                    at = next;
                }
                _ => break,
            }
        }
        (p, content.unwrap_or(id))
    }

    /// A pattern's paint (SkSVGPattern::onAsPaint): its tile (x, y, width, height: fractions of `bounds` where its
    /// units are the object's bounding box, the default) drawn once into a bitmap at the pixels it covers where it
    /// is drawn — its content through its viewBox, or (patternContentUnits the bounding box) scaled by it —, then
    /// repeated through its patternTransform. A tile of no size, or a bounding box asked for and none: nothing.
    fn pattern_paint(&self, id: usize, opacity: f32, bounds: Option<Rect>, lctx: Lctx) -> Option<Paint> {
        if self.active.contains(&id) || self.active.len() >= MAX_DEPTH {
            return None;
        }
        let (p, content) = self.resolve_pattern(id);
        let obb = if p.units_obb.unwrap_or(true) { Some(bounds?) } else { None };
        let zero = Length::number(0.0);
        let tile = rect_in(&p.rect, [zero, zero, zero, zero], obb, lctx)?;
        let (w, h) = (tile.right - tile.left, tile.bottom - tile.top);
        if !(w > 0.0 && h > 0.0) {
            return None;
        }
        let mut inner = Affine::IDENTITY;
        let mut inner_lctx = lctx;
        if let Some(vb) = p.view_box {
            if !(vb.right > vb.left && vb.bottom > vb.top) {
                return None;
            }
            inner = view_box_transform(vb, Rect::new(0.0, 0.0, w, h), p.par.unwrap_or(AspectRatio::DEFAULT));
            inner_lctx = Lctx { w: vb.right - vb.left, h: vb.bottom - vb.top };
        } else if p.content_obb.unwrap_or(false) {
            let b = bounds?;
            inner = Affine::scale(b.right - b.left, b.bottom - b.top);
        }
        let pattern_transform = p.transform.unwrap_or(Affine::IDENTITY);
        // (the tile's pixels: as many as it covers where it is drawn)
        let m = self.ctm.pre(pattern_transform);
        let (sx, sy) = ((m.a * m.a + m.b * m.b).sqrt(), (m.c * m.c + m.d * m.d).sqrt());
        let (mut pw, mut ph) = ((w * sx).ceil().max(1.0), (h * sy).ceil().max(1.0));
        if pw * ph > MAX_PIXELS {
            let k = (MAX_PIXELS / (pw * ph)).sqrt();
            (pw, ph) = ((pw * k).ceil().max(1.0), (ph * k).ceil().max(1.0));
        }
        let to_px = Affine::scale(pw / w, ph / h).pre(inner);
        let inh = Inherited::initial().with(&self.node(id).props);
        let mut active = self.active.clone();
        active.push(id);
        let (image, _) = self.offscreen(pw as i32, ph as i32, to_px, active, |r| {
            for &c in &r.node(content).children {
                r.render_node(c, &inh, inner_lctx, Via::Child);
            }
        })?;
        let to_user = pattern_transform.pre(Affine::translate(tile.left, tile.top)).pre(Affine::scale(w / pw, h / ph));
        let shader = ImageShader(image, TileMode::Repeated, TileMode::Repeated).transformed(&to_user.to_matrix());
        let mut paint = Paint { shader: Some(shader), ..Paint::default() };
        paint.set_alpha(opacity);
        Some(paint)
    }

    /// `draw` done by a renderer of its own into a new bitmap of `w` by `h`, through `to_px`: the bitmap, and
    /// whether it holds what was drawn (a renderer drew it; without one it waits, and is clear until then).
    fn offscreen(
        &self,
        w: i32,
        h: i32,
        to_px: Affine,
        active: Vec<usize>,
        draw: impl FnOnce(&mut Renderer<'d, '_, '_>),
    ) -> Option<(ImageBitmap, bool)> {
        let image = ImageBitmap::try_new(w, h, ImageBitmapConfig::Argb8888, true, &ColorSpaces::Srgb)?;
        {
            let mut canvas = Canvas::from_image(&image);
            canvas.concat(&to_px.to_matrix());
            let mut r = Renderer {
                dom: self.dom,
                fonts: self.fonts.clone(),
                canvas: &mut canvas,
                ctm: to_px,
                device: Rect::new(0.0, 0.0, w as f32, h as f32),
                active,
            };
            draw(&mut r);
        }
        let drawn = pending_draws(&image).is_empty();
        Some((image, drawn))
    }

    /// A clip-path's path in the user space of element `id` (SkSVGClipPath::resolveClip): its children's paths
    /// (each by its clip-rule) unioned, through its transform, then (its units the object's bounding box) onto the
    /// element's bounding box, within its own clip-path. None: no clip (the IRI isn't a clipPath, or leads back to
    /// one being resolved); an empty path: all clipped.
    fn resolve_clip(&mut self, clip_id: &str, id: usize, inh: &Inherited, lctx: Lctx) -> Option<Path> {
        let dom = self.dom;
        let &cid = dom.ids.get(clip_id)?;
        let clip = &dom.nodes[cid];
        let Kind::ClipPath { obb } = clip.kind else { return None };
        if self.active.contains(&cid) || self.active.len() >= MAX_DEPTH {
            return None;
        }
        self.active.push(cid);
        let cinh = inh.with(&clip.props);
        let mut path = Path::new();
        for &c in &clip.children {
            let p = self.as_path(c, &cinh, lctx);
            path = union(path, p);
        }
        path.transform(&clip.transform.to_matrix());
        if obb {
            match self.object_bounding_box(id, inh, lctx, 0) {
                Some(b) if b.right > b.left && b.bottom > b.top => {
                    let m = Affine::translate(b.left, b.top).pre(Affine::scale(b.right - b.left, b.bottom - b.top));
                    path.transform(&m.to_matrix());
                }
                _ => path = Path::new(),
            }
        }
        if let Some(own) = &clip.props.clip_path
            && let Some(p) = self.resolve_clip(own, id, inh, lctx)
        {
            path = intersect(path, &p);
        }
        self.active.pop();
        Some(path)
    }

    /// An element's geometry for a clip (SkSVGNode::asPath), in its parent's user space: a shape's by its
    /// clip-rule, a group's children's unioned, a `use`'s target's moved, a text's runs' boxes; within its own
    /// clip-path; nothing where it isn't displayed.
    fn as_path(&mut self, id: usize, parent: &Inherited, lctx: Lctx) -> Path {
        let dom = self.dom;
        let node = &dom.nodes[id];
        if node.props.display_none {
            return Path::new();
        }
        let inh = parent.with(&node.props);
        if inh.hidden {
            return Path::new();
        }
        let mut path = match &node.kind {
            k if k.is_shape() => match self.shape_path(id, lctx) {
                Some(mut p) => {
                    p.fill_type = inh.clip_rule;
                    p
                }
                None => Path::new(),
            },
            Kind::G => {
                let mut acc = Path::new();
                for &c in &node.children {
                    let p = self.as_path(c, &inh, lctx);
                    acc = union(acc, p);
                }
                acc
            }
            Kind::Use(u) => match u.href.as_ref().and_then(|h| dom.ids.get(h)) {
                Some(&t) if !self.active.contains(&t) && self.active.len() < MAX_DEPTH => {
                    self.active.push(t);
                    let mut p = self.as_path(t, &inh, lctx);
                    self.active.pop();
                    p.translate(Offset::new(lctx.resolve(u.x, Dir::H), lctx.resolve(u.y, Dir::V)));
                    p
                }
                _ => Path::new(),
            },
            Kind::Text(_) => {
                let mut p = Path::new();
                if let Some(b) = self.text_bounds(id, &inh, lctx) {
                    p.add_rect(b, PathDirection::Clockwise);
                }
                p
            }
            _ => Path::new(),
        };
        if let Some(c) = &node.props.clip_path
            && let Some(clip) = self.resolve_clip(c, id, &inh, lctx)
        {
            path = intersect(path, &clip);
        }
        path.transform(&node.transform.to_matrix());
        path
    }

    /// An element's bounding box in its user space (SkSVGNode::objectBoundingBox): a shape's geometry's, a
    /// container's children's (through their transforms) together, a `use`'s target's moved, a text's runs', an
    /// image's or a foreign object's rect; none where there is no geometry. (`inh`: its inherited properties, its
    /// own over them, what its text is laid out in.)
    pub(super) fn object_bounding_box(&self, id: usize, inh: &Inherited, lctx: Lctx, depth: usize) -> Option<Rect> {
        if depth > MAX_DEPTH {
            return None;
        }
        let node = self.node(id);
        match &node.kind {
            k if k.is_shape() => self.shape_path(id, lctx).as_ref().and_then(tight_bounds),
            Kind::G | Kind::Svg(_) | Kind::Switch | Kind::Symbol(_) => {
                let mut acc: Option<Rect> = None;
                for &c in &node.children {
                    let n = self.node(c);
                    if !n.kind.is_rendered() {
                        continue;
                    }
                    if let Some(b) = self.object_bounding_box(c, &inh.with(&n.props), lctx, depth + 1) {
                        let b = n.transform.map_rect(b);
                        acc = Some(acc.map_or(b, |a| a.union(b)));
                    }
                }
                acc
            }
            Kind::Use(u) => {
                let &t = u.href.as_ref().and_then(|h| self.dom.ids.get(h))?;
                let b = self.object_bounding_box(t, &inh.with(&self.node(t).props), lctx, depth + 1)?;
                let b = self.node(t).transform.map_rect(b);
                Some(b.translate(Offset::new(lctx.resolve(u.x, Dir::H), lctx.resolve(u.y, Dir::V))))
            }
            Kind::Text(_) => self.text_bounds(id, inh, lctx),
            Kind::Image { .. } => self.place_image(id, lctx).map(|p| p.clip),
            Kind::ForeignObject { x, y, width, height, .. } => {
                let (x, y) = (lctx.resolve(*x, Dir::H), lctx.resolve(*y, Dir::V));
                Some(Rect::new(x, y, x + lctx.resolve(*width, Dir::H), y + lctx.resolve(*height, Dir::V)))
            }
            _ => None,
        }
    }

    // ---- Markers ------------------------------------------------------------------------------------------------

    /// A path's, line's, polyline's or polygon's markers (SkSVG's markers): at each vertex the marker its position
    /// takes (start, mid, end), turned as its orient says.
    fn draw_markers(&mut self, id: usize, inh: &Inherited, lctx: Lctx) {
        if inh.markers.iter().all(Option::is_none) {
            return;
        }
        let r = |l: Length, d: Dir| lctx.resolve(l, d);
        let vertices: Vec<Vertex> = match &self.node(id).kind {
            Kind::Path(_, nodes) => path_vertices(nodes),
            Kind::Line { x1, y1, x2, y2 } => points_vertices(
                &[Offset::new(r(*x1, Dir::H), r(*y1, Dir::V)), Offset::new(r(*x2, Dir::H), r(*y2, Dir::V))],
                false,
            ),
            Kind::Polyline(p) => points_vertices(p, false),
            Kind::Polygon(p) => points_vertices(p, true),
            _ => return,
        };
        let stroke_width = lctx.resolve(inh.stroke_width, Dir::Other);
        for v in &vertices {
            let Some(name) = &inh.markers[v.which] else { continue };
            let Some(&mid) = self.dom.ids.get(name) else { continue };
            self.draw_marker(mid, v, stroke_width, lctx);
        }
    }

    /// One marker at a vertex: its viewport (markerWidth by markerHeight, in stroke widths unless its units are
    /// user space) placed with its ref point there, turned, clipped to it unless its overflow is visible, its
    /// content through its viewBox; its properties its own (not the shape's).
    fn draw_marker(&mut self, mid: usize, v: &Vertex, stroke_width: f32, lctx: Lctx) {
        let dom = self.dom;
        let node = &dom.nodes[mid];
        let Kind::Marker(m) = &node.kind else { return };
        if node.props.display_none || self.active.contains(&mid) || self.active.len() >= MAX_DEPTH {
            return;
        }
        let (mw, mh) = (lctx.resolve(m.width, Dir::H), lctx.resolve(m.height, Dir::V));
        if !(mw > 0.0 && mh > 0.0) {
            return;
        }
        let angle = match m.orient {
            Orient::Angle(a) => a,
            Orient::Auto => v.bisector(),
            Orient::AutoStartReverse if v.which == 0 => v.bisector() + 180.0,
            Orient::AutoStartReverse => v.bisector(),
        };
        let (vbt, inner) = match m.view_box {
            Some(vb) if vb.right > vb.left && vb.bottom > vb.top => (
                view_box_transform(vb, Rect::new(0.0, 0.0, mw, mh), m.par),
                Lctx { w: vb.right - vb.left, h: vb.bottom - vb.top },
            ),
            Some(_) => return,
            None => (Affine::IDENTITY, Lctx { w: mw, h: mh }),
        };
        let reference = vbt.map(Offset::new(inner.resolve(m.ref_x, Dir::H), inner.resolve(m.ref_y, Dir::V)));
        let saved = self.save();
        self.concat(Affine::translate(v.at.x, v.at.y).pre(Affine::rotate(angle)));
        if m.stroke_width_units {
            self.concat(Affine::scale(stroke_width, stroke_width));
        }
        self.concat(Affine::translate(-reference.x, -reference.y));
        if !node.props.overflow_visible.unwrap_or(false) {
            self.canvas.clip_rect(Rect::new(0.0, 0.0, mw, mh), ClipOp::Intersect);
        }
        self.concat(vbt);
        let inh = Inherited::initial().with(&node.props);
        self.active.push(mid);
        for &c in &node.children {
            self.render_node(c, &inh, inner, Via::Child);
        }
        self.active.pop();
        self.restore(saved);
    }

    // ---- Masks --------------------------------------------------------------------------------------------------

    /// The mask an IRI names (none: no mask, the element drawn unmasked).
    fn mask_of(&self, name: &str) -> Option<usize> {
        let &m = self.dom.ids.get(name)?;
        (matches!(self.node(m).kind, Kind::Mask { .. }) && !self.active.contains(&m) && self.active.len() < MAX_DEPTH)
            .then_some(m)
    }

    /// Element `id`'s drawing (in the layer pushed before it) masked by mask `mid` (SkSVGMask): the mask's content —
    /// within its rect (-10%, -10%, 120%, 120% of the object's bounding box unless its units are user space),
    /// through the bounding box where its content units are it — over black, its luminance (or, `mask-type:
    /// alpha`, its alpha) kept of what is drawn (DstIn).
    fn apply_mask(&mut self, mid: usize, id: usize, inh: &Inherited, lctx: Lctx) {
        let dom = self.dom;
        let node = &dom.nodes[mid];
        let Kind::Mask { units_obb, content_obb, rect } = &node.kind else { return };
        let bbox = self.object_bounding_box(id, inh, lctx, 0);
        let obb = if *units_obb {
            match bbox {
                Some(b) => Some(b),
                None => return self.clear_layer(),
            }
        } else {
            None
        };
        let (m10, m120) = (Length::percent(-10.0), Length::percent(120.0));
        let Some(area) = rect_in(rect, [m10, m10, m120, m120], obb, lctx) else { return };
        if !(area.right > area.left && area.bottom > area.top) {
            return self.clear_layer();
        }
        let saved = self.save();
        let keep = Paint { blend_mode: BlendMode::DstIn, ..Paint::default() };
        if !self.push_layer_with(&keep) {
            self.restore(saved);
            return;
        }
        self.canvas.clip_rect(area, ClipOp::Intersect);
        let alpha = node.props.mask_type_alpha.unwrap_or(false);
        if !alpha {
            // (luminance to alpha over black: the color's luminance times its alpha)
            let luma = Paint {
                color_filter: Some(ColorFilter::ColorMatrix(ColorMatrix::from_values([
                    0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.2125, 0.7154, 0.0721,
                    0.0, 0.0,
                ]))),
                ..Paint::default()
            };
            self.push_layer_with(&luma);
            self.canvas.draw_rect(area, &solid_paint(0xFF00_0000, 1.0));
        }
        if *content_obb {
            match bbox {
                Some(b) => {
                    self.concat(Affine::translate(b.left, b.top).pre(Affine::scale(b.right - b.left, b.bottom - b.top)))
                }
                None => {
                    self.restore(saved);
                    return;
                }
            }
        }
        let minh = Inherited::initial().with(&node.props);
        self.active.push(mid);
        for &c in &node.children {
            self.render_node(c, &minh, lctx, Via::Child);
        }
        self.active.pop();
        if !alpha {
            self.canvas.restore();
        }
        self.canvas.restore();
        self.restore(saved);
    }

    /// What the layer pushed before holds cleared (a mask that shows nothing).
    fn clear_layer(&mut self) {
        if let Some(v) = self.visible() {
            let clear = Paint { blend_mode: BlendMode::Clear, ..Paint::default() };
            self.canvas.draw_rect(v, &clear);
        }
    }

    // ---- Images and foreign objects ------------------------------------------------------------------------------

    /// An image's picture placed: its size (its width and height; one missing from its picture's ratio; both, its
    /// picture's), its picture fitted in as its preserveAspectRatio says, clipped to its rect.
    fn place_image(&self, id: usize, lctx: Lctx) -> Option<Placed<'d>> {
        let Kind::Image { x, y, width, height, par, .. } = &self.node(id).kind else { return None };
        let content = &self.dom.pictures[*self.dom.images.get(&id)?];
        let (iw, ih) = match content {
            ImageContent::Bitmap(b) => (b.width() as f32, b.height() as f32),
            ImageContent::Svg(d) => {
                let (w, h) = d.root_size_px();
                let vb = d.root_view_box();
                match (w, h, vb) {
                    (Some(w), Some(h), _) => (w, h),
                    (w, h, Some(vb)) => {
                        let (vw, vh) = (vb.right - vb.left, vb.bottom - vb.top);
                        match (w, h) {
                            (Some(w), None) if vw > 0.0 => (w, w * vh / vw),
                            (None, Some(h)) if vh > 0.0 => (h * vw / vh, h),
                            _ => (vw, vh),
                        }
                    }
                    (w, h, None) => (w.unwrap_or(300.0), h.unwrap_or(150.0)),
                }
            }
        };
        if !(iw > 0.0 && ih > 0.0) {
            return None;
        }
        let w = width.map(|l| lctx.resolve(l, Dir::H));
        let h = height.map(|l| lctx.resolve(l, Dir::V));
        let (w, h) = match (w, h) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, w * ih / iw),
            (None, Some(h)) => (h * iw / ih, h),
            (None, None) => (iw, ih),
        };
        if !(w > 0.0 && h > 0.0) {
            return None;
        }
        let (x, y) = (lctx.resolve(*x, Dir::H), lctx.resolve(*y, Dir::V));
        let clip = Rect::new(x, y, x + w, y + h);
        let to_user = Affine::translate(x, y).pre(view_box_transform(
            Rect::new(0.0, 0.0, iw, ih),
            Rect::new(0.0, 0.0, w, h),
            *par,
        ));
        Some(Placed { content, to_user, clip, size: (iw, ih) })
    }

    /// An image drawn: a picture, or an SVG document drawn as its own (its viewBox onto the size it is given).
    fn draw_image_node(&mut self, id: usize, lctx: Lctx) {
        let Some(placed) = self.place_image(id, lctx) else { return };
        let saved = self.save();
        self.canvas.clip_rect(placed.clip, ClipOp::Intersect);
        self.concat(placed.to_user);
        match placed.content {
            ImageContent::Bitmap(b) => self.canvas.draw_image(b, Offset::Zero, &Paint::default()),
            ImageContent::Svg(d) => {
                let (w, h) = placed.size;
                let mut r = Renderer {
                    dom: d,
                    fonts: self.fonts.clone(),
                    canvas: &mut *self.canvas,
                    ctm: self.ctm,
                    device: self.device,
                    active: Vec::new(),
                };
                r.render_node(0, &Inherited::initial(), Lctx { w, h }, Via::Root(w, h));
            }
        }
        self.restore(saved);
    }

    /// A foreign object (SVG 2's foreignObject; Skia's SVG module draws none): its rect clipped to (its overflow
    /// hidden), the SVG in it drawn, and the text of what isn't (XHTML's) laid out in it as paragraphs, a block
    /// each, wrapped to its width, in its font and its `color`.
    fn draw_foreign_object(&mut self, id: usize, inh: &Inherited, lctx: Lctx) {
        let dom = self.dom;
        let node = &dom.nodes[id];
        let Kind::ForeignObject { x, y, width, height, blocks } = &node.kind else { return };
        let (x, y) = (lctx.resolve(*x, Dir::H), lctx.resolve(*y, Dir::V));
        let (w, h) = (lctx.resolve(*width, Dir::H), lctx.resolve(*height, Dir::V));
        if !(w > 0.0 && h > 0.0) {
            return;
        }
        let saved = self.save();
        if !node.props.overflow_visible.unwrap_or(false) {
            self.canvas.clip_rect(Rect::new(x, y, x + w, y + h), ClipOp::Intersect);
        }
        for &c in &node.children {
            self.render_node(c, inh, lctx, Via::Child);
        }
        if !blocks.is_empty() && !inh.hidden {
            let measurer = TextMeasurer::new(self.text_fonts(), Density::new(1.0, 1.0), LayoutDirection::Ltr, 0);
            let style = TextStyle { color: color_of(inh.color, 1.0), ..super::text::style_of(inh) };
            let mut top = y;
            for block in blocks {
                let layout = measurer.measure_with(
                    block.as_str(),
                    style.clone(),
                    TextOverflow::Clip,
                    true,
                    usize::MAX,
                    Vec::new(),
                    Constraints::new(0, w.floor() as i32, 0, Constraints::Infinity),
                    LayoutDirection::Ltr,
                    Density::new(1.0, 1.0),
                    self.text_fonts(),
                    false,
                );
                let height = layout.multi_paragraph.height();
                let mut scope =
                    DrawScope::over_canvas(self.canvas, Size::new(w, h), LayoutDirection::Ltr, Density::new(1.0, 1.0));
                scope.draw_text_with(
                    &layout,
                    Color::Unspecified,
                    Offset::new(x, top),
                    f32::NAN,
                    None,
                    None,
                    None,
                    BlendMode::SrcOver,
                );
                top += height;
            }
        }
        self.restore(saved);
    }

    // ---- Filters ------------------------------------------------------------------------------------------------

    /// The filter an IRI names (none: no filter, the element drawn unfiltered).
    fn filter_of(&self, name: &str) -> Option<usize> {
        let &f = self.dom.ids.get(name)?;
        matches!(self.node(f).kind, Kind::Filter(_)).then_some(f)
    }

    /// Element `id` drawn through filter `fid` (SkSVGFilter): its region (-10%, -10%, 120%, 120% of the object's
    /// bounding box unless its units are user space), its content drawn into a bitmap of the region's pixels,
    /// its primitives done in turn, the last's result drawn back. A filter of no primitives, a region of no size,
    /// or a bounding box asked for and none: nothing drawn.
    fn draw_filtered(&mut self, fid: usize, id: usize, inh: &Inherited, lctx: Lctx, deferred: f32) {
        let dom = self.dom;
        let fnode = &dom.nodes[fid];
        let Kind::Filter(def) = &fnode.kind else { return };
        let primitives: Vec<usize> = fnode
            .children
            .iter()
            .copied()
            .filter(|&c| matches!(&dom.nodes[c].kind, Kind::Fe(fe) if !matches!(fe.kind, FeKind::MergeNode | FeKind::Func(..))))
            .collect();
        if primitives.is_empty() {
            return;
        }
        let bbox = self.object_bounding_box(id, inh, lctx, 0);
        let obb = if def.units_obb {
            match bbox {
                Some(b) if b.right > b.left && b.bottom > b.top => Some(b),
                _ => return,
            }
        } else {
            None
        };
        let (m10, m120) = (Length::percent(-10.0), Length::percent(120.0));
        let Some(region) = rect_in(&def.rect, [m10, m10, m120, m120], obb, lctx) else { return };
        if !(region.right > region.left && region.bottom > region.top) {
            return;
        }
        // (the filter's pixels: where the region lands, or in a space only scaled where the transform turns)
        let m = self.ctm;
        let mut space = if m.b == 0.0 && m.c == 0.0 {
            m
        } else {
            Affine::scale((m.a * m.a + m.b * m.b).sqrt(), (m.c * m.c + m.d * m.d).sqrt())
        };
        let mut px = space.map_rect(region);
        let area = (px.right - px.left) * (px.bottom - px.top);
        if area > MAX_PIXELS {
            let k = (MAX_PIXELS / area).sqrt();
            space = Affine::scale(k, k).pre(space);
            px = space.map_rect(region);
        }
        let (l, t) = (px.left.floor(), px.top.floor());
        let (w, h) = ((px.right.ceil() - l).max(1.0) as usize, (px.bottom.ceil() - t).max(1.0) as usize);
        let to_px = Affine::translate(-l, -t).pre(space);
        let Some(back) = to_px.invert() else { return };
        let key = (id, self.active.clone(), [m.a, m.b, m.c, m.d, m.e, m.f].map(f32::to_bits));
        let fonts = Rc::as_ptr(&self.fonts) as *const () as usize;
        if dom.filtered_fonts.replace(fonts) != fonts {
            dom.filtered.borrow_mut().clear();
        }
        let cached = dom.filtered.borrow().get(&key).cloned();
        let result = match cached {
            Some(r) => r,
            None => {
                let mut active = self.active.clone();
                active.push(fid);
                let source = self.offscreen(w as i32, h as i32, to_px, active, |r| {
                    r.draw_content(id, inh, lctx, deferred);
                });
                let r = source.and_then(|(image, drawn)| {
                    let pixels = image.pixels();
                    let source = Pixels::from_straight(w, h, &pixels);
                    let ctx = FilterRun { dom, to_px, bbox, primitive_obb: def.primitive_obb, lctx, inh, region };
                    let out = ctx.run(&primitives, fnode, source);
                    let bitmap = ImageBitmap::from_pixels(w as i32, h as i32, out.to_straight())?;
                    Some((bitmap, drawn))
                });
                r.map(|(bitmap, drawn)| {
                    if drawn {
                        let mut cache = dom.filtered.borrow_mut();
                        if cache.len() >= MAX_FILTERED {
                            cache.clear();
                        }
                        cache.insert(key, Some((bitmap.clone(), back)));
                    }
                    (bitmap, back)
                })
            }
        };
        if let Some((bitmap, back)) = result {
            let saved = self.save();
            self.concat(back);
            self.canvas.draw_image(&bitmap, Offset::Zero, &Paint::default());
            self.restore(saved);
        }
    }

    /// The fonts text is drawn in (see [`text`](super::text)).
    pub(super) fn text_fonts(&self) -> Rc<dyn FontFamilyResolver> {
        self.fonts.clone()
    }
}

/// A filter's primitives being done: what lengths and subregions are in.
struct FilterRun<'a> {
    dom: &'a SvgDom,
    /// User space to the filter's pixels (a scale and a move).
    to_px: Affine,
    bbox: Option<Rect>,
    primitive_obb: bool,
    lctx: Lctx,
    inh: &'a Inherited,
    region: Rect,
}

/// A primitive's result: its pixels and its subregion's.
#[derive(Clone)]
struct Res {
    px: Pixels,
    area: [i64; 4],
}

impl FilterRun<'_> {
    fn node(&self, id: usize) -> &Node {
        &self.dom.nodes[id]
    }

    /// A user-space rect in pixels, rounded out.
    fn pixels_of(&self, r: Rect) -> [i64; 4] {
        let p = self.to_px.map_rect(r);
        [p.left.floor() as i64, p.top.floor() as i64, p.right.ceil() as i64, p.bottom.ceil() as i64]
    }

    /// A length of the primitives across (`h`) or down, in pixels.
    fn px_len(&self, v: f32, h: bool) -> f32 {
        let unit = match (self.primitive_obb, self.bbox) {
            (true, Some(b)) => {
                if h {
                    b.right - b.left
                } else {
                    b.bottom - b.top
                }
            }
            _ => 1.0,
        };
        v * unit * if h { self.to_px.a.abs() } else { self.to_px.d.abs() }
    }

    /// The primitives of filter `fnode` done on `source`: the last one's result, within the filter region.
    fn run(&self, primitives: &[usize], fnode: &Node, source: Pixels) -> Pixels {
        let (w, h) = (source.w, source.h);
        let full = self.pixels_of(self.region);
        let source = Res { px: source, area: full };
        let mut named: HashMap<String, Res> = HashMap::new();
        let mut last: Option<Res> = None;
        let finh = self.inh.with(&fnode.props);
        for &p in primitives {
            let node = self.node(p);
            let Kind::Fe(fe) = &node.kind else { continue };
            let pinh = finh.with(&node.props);
            let linear = pinh.cif_linear;
            let input = |i: &Option<Input>| -> Res {
                match i {
                    None => last.clone().unwrap_or_else(|| source.clone()),
                    Some(Input::SourceGraphic) => source.clone(),
                    Some(Input::SourceAlpha) => Res { px: filter::alpha_only(&source.px), area: source.area },
                    Some(Input::Background) => Res { px: Pixels::transparent(w, h, false), area: full },
                    Some(Input::FillPaint) => Res { px: self.paint_flood(&pinh.fill, &pinh, w, h, full), area: full },
                    Some(Input::StrokePaint) => {
                        Res { px: self.paint_flood(&pinh.stroke, &pinh, w, h, full), area: full }
                    }
                    Some(Input::Named(n)) => {
                        named.get(n).cloned().unwrap_or_else(|| last.clone().unwrap_or_else(|| source.clone()))
                    }
                }
            };
            // (its inputs, and the subregion they make by default)
            let inputs: Vec<Res> = match &fe.kind {
                FeKind::Merge => node
                    .children
                    .iter()
                    .filter_map(|&c| match &self.node(c).kind {
                        Kind::Fe(m) if matches!(m.kind, FeKind::MergeNode) => Some(input(&m.input)),
                        _ => None,
                    })
                    .collect(),
                FeKind::Composite(_) | FeKind::Blend(_) => vec![input(&fe.input), input(&fe.input2)],
                FeKind::Flood | FeKind::Turbulence { .. } => Vec::new(),
                _ => vec![input(&fe.input)],
            };
            let refers = |i: &Option<Input>| matches!(i, None | Some(Input::Named(_)));
            let default_area = if inputs.is_empty() || !refers(&fe.input) && !matches!(fe.kind, FeKind::Merge) {
                full
            } else {
                inputs.iter().fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |a, r| {
                    [a[0].min(r.area[0]), a[1].min(r.area[1]), a[2].max(r.area[2]), a[3].max(r.area[3])]
                })
            };
            let area = self.subregion(&fe.rect, default_area, full);
            let ins: Vec<Pixels> = inputs.iter().map(|r| r.px.in_space(linear)).collect();
            let blank = || Pixels::transparent(w, h, linear);
            let mut out = match &fe.kind {
                FeKind::Flood => {
                    let c = pinh.resolve_color(node.props.flood_color.unwrap_or(SvgColor::Argb(0xFF00_0000)));
                    filter::flood(w, h, straight(c, node.props.flood_opacity.unwrap_or(1.0)), area, linear)
                }
                FeKind::GaussianBlur { sx, sy, edge } => {
                    if *sx < 0.0 || *sy < 0.0 {
                        blank()
                    } else {
                        filter::blur(&ins[0], self.px_len(*sx, true), self.px_len(*sy, false), *edge, area)
                    }
                }
                FeKind::Offset { dx, dy } => filter::offset(&ins[0], self.px_len(*dx, true), self.px_len(*dy, false)),
                FeKind::DropShadow { dx, dy, sx, sy } => {
                    let shadow_alpha = filter::alpha_only(&ins[0]);
                    let blurred = if *sx < 0.0 || *sy < 0.0 {
                        blank()
                    } else {
                        filter::blur(
                            &shadow_alpha,
                            self.px_len(*sx, true),
                            self.px_len(*sy, false),
                            filter::Edge::None,
                            area,
                        )
                    };
                    let moved = filter::offset(&blurred, self.px_len(*dx, true), self.px_len(*dy, false));
                    let c = pinh.resolve_color(node.props.flood_color.unwrap_or(SvgColor::Argb(0xFF00_0000)));
                    let color = filter::flood(w, h, straight(c, node.props.flood_opacity.unwrap_or(1.0)), full, linear);
                    let shadow = filter::composite(&color, &moved, CompositeOp::In);
                    filter::composite(&ins[0], &shadow, CompositeOp::Over)
                }
                FeKind::ColorMatrix(m) => filter::apply_matrix(&ins[0], m),
                FeKind::Composite(op) => filter::composite(&ins[0], &ins[1], *op),
                FeKind::Blend(op) => filter::blend(&ins[0], &ins[1], *op),
                FeKind::Merge => ins.iter().fold(blank(), |acc, i| filter::composite(i, &acc, CompositeOp::Over)),
                FeKind::ComponentTransfer => {
                    let mut funcs =
                        [TransferFn::Identity, TransferFn::Identity, TransferFn::Identity, TransferFn::Identity];
                    for &c in &node.children {
                        if let Kind::Fe(f) = &self.node(c).kind
                            && let FeKind::Func(ch, func) = &f.kind
                        {
                            funcs[*ch] = func.clone();
                        }
                    }
                    filter::transfer(&ins[0], &funcs)
                }
                FeKind::Morphology { rx, ry, dilate } => filter::morphology(
                    &ins[0],
                    self.px_len(*rx, true).round() as i64,
                    self.px_len(*ry, false).round() as i64,
                    *dilate,
                ),
                FeKind::Tile => filter::tile(&ins[0], inputs[0].area),
                FeKind::Turbulence { fx, fy, octaves, seed, fractal, stitch } => {
                    let back = self.to_px.invert().unwrap_or(Affine::IDENTITY);
                    let to_user = |x: f32, y: f32| {
                        let p = back.map(Offset::new(x, y));
                        (p.x, p.y)
                    };
                    let a = Rect::new(area[0] as f32, area[1] as f32, area[2] as f32, area[3] as f32);
                    let tile = back.map_rect(a);
                    filter::turbulence(w, h, linear, &to_user, tile, (*fx, *fy), *octaves, *seed, *fractal, *stitch)
                }
                FeKind::MergeNode | FeKind::Func(..) => continue,
            };
            out.cut_to(area);
            let res = Res { px: out, area };
            if let Some(name) = &fe.result {
                named.insert(name.clone(), res.clone());
            }
            last = Some(res);
        }
        let mut out = last.map_or_else(|| Pixels::transparent(w, h, false), |r| r.px);
        out.cut_to(full);
        out
    }

    /// A primitive's subregion in pixels: its x, y, width and height where given (in its units), the rest of
    /// `default`, within the filter region.
    fn subregion(&self, rect: &[Option<Length>; 4], default: [i64; 4], full: [i64; 4]) -> [i64; 4] {
        let back = self.to_px.invert().unwrap_or(Affine::IDENTITY);
        let d = back.map_rect(Rect::new(default[0] as f32, default[1] as f32, default[2] as f32, default[3] as f32));
        let user = |k: usize, l: Length| -> f32 {
            match (self.primitive_obb, self.bbox) {
                (true, Some(b)) => {
                    let (bw, bh) = (b.right - b.left, b.bottom - b.top);
                    match k {
                        0 => b.left + fraction(l) * bw,
                        1 => b.top + fraction(l) * bh,
                        2 => fraction(l) * bw,
                        _ => fraction(l) * bh,
                    }
                }
                _ => self.lctx.resolve(l, if k.is_multiple_of(2) { Dir::H } else { Dir::V }),
            }
        };
        let x = rect[0].map_or(d.left, |l| user(0, l));
        let y = rect[1].map_or(d.top, |l| user(1, l));
        let w = rect[2].map_or(d.right - d.left, |l| user(2, l));
        let h = rect[3].map_or(d.bottom - d.top, |l| user(3, l));
        if !(w > 0.0 && h > 0.0) {
            return [0, 0, 0, 0];
        }
        let p = self.pixels_of(Rect::new(x, y, x + w, y + h));
        [p[0].max(full[0]), p[1].max(full[1]), p[2].min(full[2]), p[3].min(full[3])]
    }

    /// FillPaint or StrokePaint: the paint's color over the region (a gradient's or a pattern's: transparent, as the
    /// browsers have it).
    fn paint_flood(&self, paint: &SvgPaint, inh: &Inherited, w: usize, h: usize, full: [i64; 4]) -> Pixels {
        match paint {
            SvgPaint::Color(c) => filter::flood(w, h, straight(inh.resolve_color(*c), 1.0), full, false),
            _ => Pixels::transparent(w, h, false),
        }
    }
}

/// An ARGB color faded by `opacity` as straight RGBA (0..1).
fn straight(argb: u32, opacity: f32) -> [f32; 4] {
    let ch = |s: u32| ((argb >> s) & 0xFF) as f32 / 255.0;
    [ch(16), ch(8), ch(0), (ch(24) * opacity).clamp(0.0, 1.0)]
}

/// `a` and `b` together (Skia's kUnion_SkPathOp, each by its fill type); one of them where the other is empty.
fn union(a: Path, b: Path) -> Path {
    if a.is_empty() {
        b
    } else if b.is_empty() {
        a
    } else {
        Path::combine(PathOperation::Union, &a, &b)
    }
}

/// What is in both (Skia's kIntersect_SkPathOp).
fn intersect(a: Path, b: &Path) -> Path {
    if a.is_empty() || b.is_empty() { Path::new() } else { Path::combine(PathOperation::Intersect, &a, b) }
}
