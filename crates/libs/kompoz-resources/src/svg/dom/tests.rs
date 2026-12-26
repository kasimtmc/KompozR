//! The SVG document's reading and drawing, drawing checked through a context that records what reaches it (with
//! the transforms in effect).

use super::values::{
    Affine, AspectRatio, SvgColor, SvgPaint, Unit, named_color_count, parse_aspect_ratio, parse_color, parse_length,
    parse_paint, parse_transform,
};
use super::{Kind, SvgDom};
use kompoz_graphics::{
    BlendMode, Brush, BrushKind, Color, ColorFilter, Density, FilterQuality, ImageBitmap, LayoutDirection, Matrix,
    Offset, Path, PathStroke, Rect, ShaderKind, Size, TileMode, Vertices,
};
use kompoz_ui::draw::DrawScope;
use kompoz_ui::graphics_context::{ClipOp, CornerRadii, GraphicsContext, LayerTransform, TextDraw};

// ---- A recording context ----------------------------------------------------------------------------------------

/// A drawn path: where it landed (its bounds through the transforms in effect), the transform, what painted it.
struct DrawnPath {
    bounds: Rect,
    ctm: Affine,
    brush: Brush,
    area: Rect,
    stroke: PathStroke,
}

impl DrawnPath {
    /// The color it paints at `p` where it landed.
    fn color_at(&self, p: Offset) -> Color {
        let local = self.ctm.invert().expect("invertible").map(p);
        self.brush.color_at(local, self.area)
    }
    fn shader_stops(&self) -> Vec<(f32, Color)> {
        match self.brush.kind() {
            BrushKind::Shader(s) => s.fixed_shader().unwrap().stops().iter().map(|s| (s.offset, s.color)).collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Default)]
struct Recorder {
    ctm_stack: Vec<Affine>,
    ctm: Option<Affine>,
    paths: Vec<DrawnPath>,
    /// Layers' bounds (where they land) and alphas.
    layers: Vec<(Rect, f32)>,
    /// Clips' bounds where they land.
    clips: Vec<Rect>,
    /// Texts drawn: their text, where their baseline starts (through the transforms), the transform, their
    /// color (a brush's: none).
    texts: Vec<(String, Offset, Affine, Option<Color>)>,
    /// Images drawn: the picture, where it landed, its alpha.
    images: Vec<(ImageBitmap, Rect, f32)>,
    /// Color filters and blend modes pushed, in order.
    filters: Vec<ColorFilter>,
    blends: Vec<BlendMode>,
    /// Pushes and pops in order: L l (layer), C c (clip), T t (transform), F f (color filter), B b (blend mode),
    /// p (a path drawn), x (a text), i (an image).
    log: String,
}

fn affine_of(m: &Matrix) -> Affine {
    let v = &m.values;
    Affine {
        a: v[Matrix::ScaleX],
        b: v[Matrix::SkewY],
        c: v[Matrix::SkewX],
        d: v[Matrix::ScaleY],
        e: v[Matrix::TranslateX],
        f: v[Matrix::TranslateY],
    }
}

impl Recorder {
    fn ctm(&self) -> Affine {
        self.ctm.unwrap_or(Affine::IDENTITY)
    }
}

impl GraphicsContext for Recorder {
    fn fill_round_rect(&mut self, _: Rect, _: CornerRadii, _: Color) {
        self.log.push('r');
    }
    fn stroke_round_rect(&mut self, _: Rect, _: CornerRadii, _: f32, _: Color) {
        self.log.push('r');
    }
    fn draw_line(&mut self, _: Offset, _: Offset, _: f32, _: Color) {}
    fn draw_text(&mut self, text: &TextDraw, color: Color) {
        self.log.push('x');
        let ctm = self.ctm();
        self.texts.push((text.text.to_string(), ctm.map(text.baseline), ctm, Some(color)));
    }
    fn draw_text_brush(&mut self, text: &TextDraw, _: &Brush, _: Rect) {
        self.log.push('x');
        let ctm = self.ctm();
        self.texts.push((text.text.to_string(), ctm.map(text.baseline), ctm, None));
    }
    fn draw_arc(&mut self, _: Rect, _: f32, _: f32, _: f32, _: Color, _: bool) {}
    fn draw_image(&mut self, image: &ImageBitmap, _: Rect, dst: Rect, alpha: f32, _: FilterQuality) {
        self.log.push('i');
        self.images.push((image.clone(), self.ctm().map_rect(dst), alpha));
    }
    fn push_blend_mode(&mut self, mode: BlendMode) {
        self.log.push('B');
        self.blends.push(mode);
    }
    fn pop_blend_mode(&mut self) {
        self.log.push('b');
    }
    fn push_layer(&mut self, bounds: Rect, _: CornerRadii, alpha: f32, _: LayerTransform) {
        self.log.push('L');
        self.layers.push((self.ctm().map_rect(bounds), alpha));
    }
    fn pop_layer(&mut self) {
        self.log.push('l');
    }
    fn push_clip(&mut self, rect: Rect) {
        self.log.push('C');
        self.clips.push(self.ctm().map_rect(rect));
    }
    fn push_clip_round_rect(&mut self, rect: Rect, _: CornerRadii, _: ClipOp) {
        self.log.push('C');
        self.clips.push(self.ctm().map_rect(rect));
    }
    fn push_clip_path(&mut self, path: &Path, origin: Offset, _: ClipOp) {
        self.log.push('C');
        let mut p = path.clone();
        p.translate(origin);
        p.transform(&self.ctm().to_matrix());
        self.clips.push(p.get_bounds());
    }
    fn pop_clip(&mut self) {
        self.log.push('c');
    }
    fn push_translation(&mut self, by: Offset) {
        self.log.push('T');
        self.ctm_stack.push(self.ctm());
        self.ctm = Some(self.ctm().pre(Affine::translate(by.x, by.y)));
    }
    fn pop_translation(&mut self) {
        self.log.push('t');
        self.ctm = self.ctm_stack.pop();
    }
    fn push_transform(&mut self, matrix: &Matrix) {
        self.log.push('T');
        self.ctm_stack.push(self.ctm());
        self.ctm = Some(self.ctm().pre(affine_of(matrix)));
    }
    fn pop_transform(&mut self) {
        self.log.push('t');
        self.ctm = self.ctm_stack.pop();
    }
    fn push_color_filter(&mut self, filter: &ColorFilter) {
        self.log.push('F');
        self.filters.push(*filter);
    }
    fn pop_color_filter(&mut self) {
        self.log.push('f');
    }
    fn draw_vertices(&mut self, _: &Vertices, _: Offset, _: BlendMode, _: &Brush, _: Rect, _: f32) {}
    fn draw_path(&mut self, path: &Path, origin: Offset, brush: &Brush, brush_area: Rect, stroke: &PathStroke) {
        self.log.push('p');
        let ctm = self.ctm().pre(Affine::translate(origin.x, origin.y));
        let mut p = path.clone();
        p.transform(&ctm.to_matrix());
        self.paths.push(DrawnPath {
            bounds: super::render::tight_bounds(&p).unwrap_or(Rect::Zero),
            ctm,
            brush: brush.clone(),
            area: brush_area,
            stroke: stroke.clone(),
        });
    }
}

/// `svg` drawn at `w` by `h` (its text in the fake fonts: each character half its size wide, its ascent 0.8 of it).
fn draw(svg: &str, w: f32, h: f32) -> Recorder {
    let dom = SvgDom::parse(svg.as_bytes()).expect("an SVG");
    draw_dom(&dom, w, h)
}

kompoz_runtime::tls::thread_local! {
    /// The tests' fonts (one resolver, so filtered pictures stay kept from one drawing to the next).
    static FONTS: std::rc::Rc<dyn kompoz_text::FontFamilyResolver> = kompoz_ui::platform::fake_resolver();
}

fn draw_dom(dom: &SvgDom, w: f32, h: f32) -> Recorder {
    let fonts = FONTS.with(std::rc::Rc::clone);
    let mut rec = Recorder::default();
    {
        let mut scope = DrawScope::new(&mut rec, Size::new(w, h), LayoutDirection::Ltr, Density::new(1.0, 1.0));
        dom.render(&mut scope, w, h, &fonts);
    }
    rec
}

fn svg(body: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="24" height="24" viewBox="0 0 24 24">{body}</svg>"##
    )
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

fn assert_rect(r: Rect, l: f32, t: f32, rr: f32, b: f32) {
    assert!(
        close(r.left, l) && close(r.top, t) && close(r.right, rr) && close(r.bottom, b),
        "{r:?} isn't ({l}, {t}, {rr}, {b})"
    );
}

fn argb(c: Color) -> u32 {
    c.to_argb()
}

/// Channels within 2 of each other.
fn near(c: Color, want: u32) {
    let got = c.to_argb();
    let ok = (0..4).all(|k| ((got >> (k * 8)) & 0xFF).abs_diff((want >> (k * 8)) & 0xFF) <= 2);
    assert!(ok, "{got:08x} isn't {want:08x}");
}

// ---- Reading ----------------------------------------------------------------------------------------------------

#[test]
fn malformed_xml_and_other_roots_are_errors() {
    assert!(SvgDom::parse(b"<svg><g></svg>").is_err());
    assert!(SvgDom::parse(b"not xml").is_err());
    assert!(SvgDom::parse(b"<html xmlns='http://www.w3.org/1999/xhtml'/>").is_err());
    assert!(SvgDom::parse(b"<svg xmlns='http://example.com/other'/>").is_err());
    assert!(SvgDom::parse(b"<svg/>").is_ok());
    assert!(SvgDom::parse(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_ok());
}

#[test]
fn root_size_in_units() {
    let size =
        |w: &str, h: &str| SvgDom::parse(format!("<svg width='{w}' height='{h}'/>").as_bytes()).unwrap().root_size_px();
    let (w, h) = size("100", "24px");
    assert_eq!((w, h), (Some(100.0), Some(24.0)));
    let (w, h) = size("1in", "72.272pt");
    assert!(close(w.unwrap(), 90.0) && close(h.unwrap(), 90.0));
    let (w, h) = size("2.54cm", "25.4mm");
    assert!(close(w.unwrap(), 90.0) && close(h.unwrap(), 90.0));
    let (w, h) = size("1pc", "2em");
    // (Skia: a pica is twelve of its 1/72.272 in points, at 90 dpi)
    assert!(close(w.unwrap(), 90.0 * 12.0 / 72.272) && close(h.unwrap(), 32.0));
    assert_eq!(size("50%", "3ex"), (None, Some(24.0)));
    assert_eq!(SvgDom::parse(b"<svg/>").unwrap().root_size_px(), (None, None));
}

#[test]
fn view_box_read_and_set() {
    let mut dom = SvgDom::parse(b"<svg viewBox='0,0 24 12'/>").unwrap();
    assert!(dom.has_view_box());
    let Kind::Svg(vp) = &dom.nodes[0].kind else { panic!() };
    assert_eq!(vp.view_box, Some(Rect::new(0.0, 0.0, 24.0, 12.0)));
    assert!(!SvgDom::parse(b"<svg viewBox='0 0 -1 1'/>").unwrap().has_view_box());
    let mut plain = SvgDom::parse(b"<svg/>").unwrap();
    assert!(!plain.has_view_box());
    plain.set_view_box(Rect::new(0.0, 0.0, 5.0, 5.0));
    assert!(plain.has_view_box());
    dom.set_view_box(Rect::new(1.0, 1.0, 2.0, 2.0));
    let Kind::Svg(vp) = &dom.nodes[0].kind else { panic!() };
    assert_eq!(vp.view_box, Some(Rect::new(1.0, 1.0, 2.0, 2.0)));
}

#[test]
fn colors() {
    assert_eq!(named_color_count(), (147, true));
    assert_eq!(parse_color("red"), Some(SvgColor::Argb(0xFFFF0000)));
    assert_eq!(parse_color(" CornflowerBlue "), Some(SvgColor::Argb(0xFF6495ED)));
    assert_eq!(parse_color("lightgoldenrodyellow"), Some(SvgColor::Argb(0xFFFAFAD2)));
    assert_eq!(parse_color("#abc"), Some(SvgColor::Argb(0xFFAABBCC)));
    assert_eq!(parse_color("#12aBcD"), Some(SvgColor::Argb(0xFF12ABCD)));
    assert_eq!(parse_color("rgb(255, 0, 10)"), Some(SvgColor::Argb(0xFFFF000A)));
    assert_eq!(parse_color("rgb(100%,50%,0%)"), Some(SvgColor::Argb(0xFFFF8000)));
    assert_eq!(parse_color("rgba(0, 0, 255, 0.5)"), Some(SvgColor::Argb(0x800000FF)));
    assert_eq!(parse_color("rgb(300 -5 0)"), Some(SvgColor::Argb(0xFFFF0000)));
    assert_eq!(parse_color("currentColor"), Some(SvgColor::Current));
    // (Skia takes neither 4- nor 8-digit hex)
    assert_eq!(parse_color("#abcd"), None);
    assert_eq!(parse_color("#11223344"), None);
    assert_eq!(parse_color("notacolor"), None);
    assert_eq!(parse_color("rgb(1,2)"), None);
}

#[test]
fn paints() {
    assert_eq!(parse_paint("none"), Some(SvgPaint::None));
    assert_eq!(parse_paint("blue"), Some(SvgPaint::Color(SvgColor::Argb(0xFF0000FF))));
    assert_eq!(parse_paint("url(#g)"), Some(SvgPaint::Iri("g".into(), Some(SvgColor::Argb(0xFF000000)))));
    assert_eq!(parse_paint("url( '#g' ) red"), Some(SvgPaint::Iri("g".into(), Some(SvgColor::Argb(0xFFFF0000)))));
    assert_eq!(parse_paint("url(#g) none"), Some(SvgPaint::Iri("g".into(), None)));
    assert_eq!(parse_paint("url(g)"), None);
}

#[test]
fn lengths() {
    let l = parse_length(" 1.5e1px ").unwrap();
    assert_eq!((l.value, l.unit), (15.0, Unit::Px));
    let l = parse_length("2em").unwrap();
    assert_eq!((l.value, l.unit), (2.0, Unit::Em));
    let l = parse_length("-.5%").unwrap();
    assert_eq!((l.value, l.unit), (-0.5, Unit::Percentage));
    let l = parse_length("3").unwrap();
    assert_eq!((l.value, l.unit), (3.0, Unit::Number));
    assert!(parse_length("3 px").is_none());
    assert!(parse_length("px").is_none());
}

#[test]
fn transforms() {
    let t = parse_transform("translate(10) scale(2, 3)").unwrap();
    assert_eq!(t.map(Offset::new(1.0, 1.0)), Offset::new(12.0, 3.0));
    let t = parse_transform("rotate(90 5 5)").unwrap();
    let p = t.map(Offset::new(10.0, 5.0));
    assert!(close(p.x, 5.0) && close(p.y, 10.0), "{p:?}");
    let t = parse_transform("matrix(1 0 0 1 3 4),skewX(45)").unwrap();
    let p = t.map(Offset::new(0.0, 2.0));
    assert!(close(p.x, 5.0) && close(p.y, 6.0), "{p:?}");
    let t = parse_transform("skewY(45)").unwrap();
    let p = t.map(Offset::new(2.0, 0.0));
    assert!(close(p.x, 2.0) && close(p.y, 2.0), "{p:?}");
    assert_eq!(parse_transform(""), Some(Affine::IDENTITY));
    assert_eq!(parse_transform("translate(1,2,3)"), None);
    assert_eq!(parse_transform("wobble(1)"), None);
    assert_eq!(parse_transform("scale(2"), None);
}

#[test]
fn aspect_ratios() {
    assert_eq!(parse_aspect_ratio("none"), Some(AspectRatio::NONE));
    assert_eq!(parse_aspect_ratio("xMinYMax slice"), Some(AspectRatio { align: Some((0, 2)), slice: true }));
    assert_eq!(parse_aspect_ratio("defer xMidYMid meet"), Some(AspectRatio::DEFAULT));
    assert_eq!(parse_aspect_ratio("xMidYMid fit"), None);
    assert_eq!(parse_aspect_ratio("xLeftYMid"), None);
}

#[test]
fn style_declarations_win_over_attributes() {
    let dom = SvgDom::parse(
        br##"<svg><rect fill="red" stroke="blue" style="fill: #00ff00 ; stroke-width:3px; /* c */ opacity: 50%"/></svg>"##,
    )
    .unwrap();
    let p = &dom.nodes[1].props;
    assert_eq!(p.fill, Some(SvgPaint::Color(SvgColor::Argb(0xFF00FF00))));
    assert_eq!(p.stroke, Some(SvgPaint::Color(SvgColor::Argb(0xFF0000FF))));
    assert_eq!(p.stroke_width.map(|l| (l.value, l.unit)), Some((3.0, Unit::Px)));
    assert_eq!(p.opacity, Some(0.5));
}

#[test]
fn unknown_elements_are_left_out_with_what_is_in_them() {
    let dom = SvgDom::parse(br##"<svg><foo><rect id="r" width="1" height="1"/></foo><metadata/><g/></svg>"##).unwrap();
    assert_eq!(dom.nodes.len(), 2);
    assert!(!dom.ids.contains_key("r"));
    assert!(matches!(dom.nodes[1].kind, Kind::G));
}

#[test]
fn use_href_and_xlink_href() {
    let dom = SvgDom::parse(
        br##"<svg xmlns:xlink="http://www.w3.org/1999/xlink"><rect id="r"/><use xlink:href="#r"/><use href="#r" x="3"/></svg>"##,
    )
    .unwrap();
    let hrefs: Vec<_> = dom
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Kind::Use(u) => Some(u.href.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(hrefs, [Some("r".to_string()), Some("r".to_string())]);
}

// ---- Drawing ----------------------------------------------------------------------------------------------------

#[test]
fn a_rect_through_the_view_box() {
    let rec = draw(&svg(r##"<rect x="2" y="4" width="10" height="6" fill="#ff0000"/>"##), 48.0, 48.0);
    assert_eq!(rec.paths.len(), 1);
    let p = &rec.paths[0];
    assert_rect(p.bounds, 4.0, 8.0, 24.0, 20.0);
    assert_eq!(argb(p.color_at(Offset::new(10.0, 10.0))), 0xFFFF0000);
    assert_eq!(p.stroke.width, 0.0);
}

#[test]
fn the_view_box_is_stretched_not_kept() {
    // (CMP sets the root's preserveAspectRatio to none)
    let rec = draw(&svg(r##"<rect width="24" height="24"/>"##), 48.0, 24.0);
    assert_rect(rec.paths[0].bounds, 0.0, 0.0, 48.0, 24.0);
    // Without a viewBox: a user unit a px.
    let rec = draw(r##"<svg width="10" height="10"><rect x="1" y="1" width="4" height="4"/></svg>"##, 40.0, 40.0);
    assert_rect(rec.paths[0].bounds, 1.0, 1.0, 5.0, 5.0);
    // An empty one: nothing.
    let rec = draw(r##"<svg viewBox="0 0 0 10"><rect width="4" height="4"/></svg>"##, 40.0, 40.0);
    assert!(rec.paths.is_empty());
}

#[test]
fn inherited_fill_and_stroke() {
    let rec = draw(
        &svg(
            r##"<g fill="green" stroke="blue" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="5"/></g>"##,
        ),
        24.0,
        24.0,
    );
    assert_eq!(rec.paths.len(), 2);
    let (fill, stroke) = (&rec.paths[0], &rec.paths[1]);
    assert_rect(fill.bounds, 7.0, 7.0, 17.0, 17.0);
    assert_eq!(argb(fill.color_at(Offset::new(12.0, 12.0))), 0xFF008000);
    assert_eq!(stroke.stroke.width, 2.0);
    assert_eq!(stroke.stroke.cap, kompoz_graphics::StrokeCap::Round);
    assert_eq!(argb(stroke.color_at(Offset::new(12.0, 7.0))), 0xFF0000FF);
}

#[test]
fn current_color_and_opacities() {
    let rec = draw(
        &svg(r##"<g color="#00ff00"><rect width="4" height="4" fill="currentColor" fill-opacity="0.5"/></g>"##),
        24.0,
        24.0,
    );
    near(rec.paths[0].color_at(Offset::new(2.0, 2.0)), 0x8000FF00);
}

#[test]
fn group_opacity_is_a_layer_and_a_shapes_its_paint() {
    let rec = draw(
        &svg(r##"<g opacity="0.5"><rect width="4" height="4"/><rect y="5" width="4" height="4"/></g>"##),
        24.0,
        24.0,
    );
    assert_eq!(rec.layers.len(), 1);
    assert!(close(rec.layers[0].1, 0.5));
    assert_rect(rec.layers[0].0, 0.0, 0.0, 24.0, 24.0);
    assert!(rec.log.contains("Lpp"), "{}", rec.log);
    near(rec.paths[0].color_at(Offset::new(1.0, 1.0)), 0xFF000000);

    // A shape filled (only): its paint faded, no layer.
    let rec = draw(&svg(r##"<rect width="4" height="4" opacity="0.5" fill="red"/>"##), 24.0, 24.0);
    assert!(rec.layers.is_empty());
    near(rec.paths[0].color_at(Offset::new(1.0, 1.0)), 0x80FF0000);

    // Filled and stroked: a layer.
    let rec = draw(&svg(r##"<rect width="4" height="4" opacity="0.25" fill="red" stroke="blue"/>"##), 24.0, 24.0);
    assert_eq!(rec.layers.len(), 1);
    assert!(close(rec.layers[0].1, 0.25));
}

#[test]
fn hidden_and_undisplayed_draw_nothing() {
    let rec = draw(
        &svg(
            r##"<rect width="4" height="4" display="none"/><g visibility="hidden"><rect width="4" height="4"/></g><rect width="4" height="4" style="fill:none"/><defs><rect width="4" height="4"/></defs>"##,
        ),
        24.0,
        24.0,
    );
    assert!(rec.paths.is_empty());
}

#[test]
fn transforms_go_round_what_is_drawn() {
    let rec = draw(
        &svg(r##"<g transform="translate(5 5)"><rect transform="scale(2)" width="2" height="3"/></g>"##),
        24.0,
        24.0,
    );
    assert_rect(rec.paths[0].bounds, 5.0, 5.0, 9.0, 11.0);
}

#[test]
fn shapes() {
    let rec = draw(
        &svg(
            r##"<rect x="1" y="1" width="10" height="4" rx="1"/><ellipse cx="10" cy="10" rx="4"/><line x1="0" y1="0" x2="5" y2="5" stroke="red"/><polygon points="0,0 4,0 4,4 9"/><polyline points="1 1 2 3" fill="none" stroke="red"/><path d="M1 1 L 3 9 Z"/>"##,
        ),
        24.0,
        24.0,
    );
    let b: Vec<Rect> = rec.paths.iter().map(|p| p.bounds).collect();
    assert_eq!(b.len(), 6, "{b:?}");
    assert_rect(b[0], 1.0, 1.0, 11.0, 5.0);
    assert_rect(b[1], 6.0, 6.0, 14.0, 14.0); // (ry auto: rx)
    assert_rect(b[2], 0.0, 0.0, 5.0, 5.0); // (a line's stroke only)
    assert!(rec.paths[2].stroke.width > 0.0);
    assert_rect(b[3], 0.0, 0.0, 4.0, 4.0);
    assert_rect(b[4], 1.0, 1.0, 2.0, 3.0);
    assert_rect(b[5], 1.0, 1.0, 3.0, 9.0);
}

#[test]
fn percentages_of_the_viewport() {
    let rec = draw(&svg(r##"<rect x="50%" width="25%" height="50%"/>"##), 24.0, 24.0);
    assert_rect(rec.paths[0].bounds, 12.0, 0.0, 18.0, 12.0);
}

#[test]
fn use_moves_its_target_and_inherits_from_itself() {
    let rec = draw(
        &svg(
            r##"<defs><rect id="r" width="2" height="2"/></defs><use xlink:href="#r" x="10" y="5" fill="blue"/><use href="#r" transform="translate(1 1)"/>"##,
        ),
        24.0,
        24.0,
    );
    assert_eq!(rec.paths.len(), 2);
    assert_rect(rec.paths[0].bounds, 10.0, 5.0, 12.0, 7.0);
    assert_eq!(argb(rec.paths[0].color_at(Offset::new(11.0, 6.0))), 0xFF0000FF);
    assert_rect(rec.paths[1].bounds, 1.0, 1.0, 3.0, 3.0);
}

#[test]
fn a_symbol_through_use_gets_a_viewport() {
    let rec = draw(
        &svg(
            r##"<symbol id="s" viewBox="0 0 10 10"><rect width="10" height="5"/></symbol><rect width="1" height="1" fill="url(#s) red"/><use href="#s" x="2" y="2" width="20" height="20"/>"##,
        ),
        24.0,
        24.0,
    );
    // (a symbol isn't drawn where it is; a paint IRI that isn't a gradient takes its fallback)
    assert_eq!(rec.paths.len(), 2);
    assert_eq!(argb(rec.paths[0].color_at(Offset::new(0.5, 0.5))), 0xFFFF0000);
    assert_rect(rec.paths[1].bounds, 2.0, 2.0, 22.0, 12.0);
    assert_rect(*rec.clips.last().unwrap(), 2.0, 2.0, 22.0, 22.0);
}

#[test]
fn use_cycles_end() {
    let rec = draw(&svg(r##"<g id="a"><rect width="1" height="1"/><use href="#a" x="2"/></g>"##), 24.0, 24.0);
    assert!(rec.paths.len() <= 3 && !rec.paths.is_empty());
}

#[test]
fn nested_svg_has_its_viewport() {
    let rec = draw(
        &svg(r##"<svg x="4" y="4" width="8" height="8" viewBox="0 0 2 2"><rect width="1" height="1"/></svg>"##),
        24.0,
        24.0,
    );
    assert_rect(rec.paths[0].bounds, 4.0, 4.0, 8.0, 8.0);
    assert_rect(rec.clips[0], 4.0, 4.0, 12.0, 12.0);
}

#[test]
fn switch_draws_its_first_child_that_holds() {
    let rec = draw(
        &svg(
            r##"<switch><rect requiredExtensions="http://example.com/x" width="1" height="1" fill="red"/><rect width="2" height="2" fill="blue"/><rect width="3" height="3"/></switch>"##,
        ),
        24.0,
        24.0,
    );
    assert_eq!(rec.paths.len(), 1);
    assert_eq!(argb(rec.paths[0].color_at(Offset::new(1.0, 1.0))), 0xFF0000FF);
}

#[test]
fn a_linear_gradient_over_the_bounding_box() {
    let rec = draw(
        &svg(
            r##"<linearGradient id="g"><stop offset="0" stop-color="#ff0000"/><stop offset="100%" style="stop-color:#0000ff; stop-opacity:.5"/></linearGradient><rect x="4" y="4" width="10" height="10" fill="url(#g)"/>"##,
        ),
        24.0,
        24.0,
    );
    let p = &rec.paths[0];
    let stops = p.shader_stops();
    assert_eq!(stops.len(), 2);
    assert_eq!((stops[0].0, argb(stops[0].1)), (0.0, 0xFFFF0000));
    assert_eq!(stops[1].0, 1.0);
    near(stops[1].1, 0x800000FF);
    near(p.color_at(Offset::new(4.0, 9.0)), 0xFFFF0000);
    near(p.color_at(Offset::new(14.0, 9.0)), 0x800000FF);
    // (Clamp past its ends)
    near(p.color_at(Offset::new(20.0, 9.0)), 0x800000FF);
}

#[test]
fn a_gradient_takes_attributes_and_stops_from_its_href() {
    let rec = draw(
        &svg(
            r##"<linearGradient id="base" spreadMethod="repeat"><stop stop-color="white"/><stop offset="1" stop-color="black"/></linearGradient><linearGradient id="g" xlink:href="#base" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="10"/><rect width="20" height="20" fill="url(#g)"/>"##,
        ),
        24.0,
        24.0,
    );
    let p = &rec.paths[0];
    assert_eq!(p.shader_stops().len(), 2);
    let BrushKind::Shader(s) = p.brush.kind() else { panic!("{:?}", p.brush) };
    let shader = s.fixed_shader().unwrap();
    assert_eq!(shader.kind(), ShaderKind::Linear);
    assert_eq!(shader.tile_mode(), TileMode::Repeated);
    near(p.color_at(Offset::new(5.0, 0.0)), 0xFFFFFFFF);
    near(p.color_at(Offset::new(5.0, 5.0)), 0xFF808080);
    near(p.color_at(Offset::new(15.0, 15.0)), 0xFF808080); // (repeated)
}

#[test]
fn a_radial_gradient_and_its_transform() {
    let rec = draw(
        &svg(
            r##"<radialGradient id="g" cx="0" cy="0" r="10" gradientUnits="userSpaceOnUse" gradientTransform="translate(12 12)"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></radialGradient><rect width="24" height="24" fill="url(#g)"/>"##,
        ),
        24.0,
        24.0,
    );
    let p = &rec.paths[0];
    near(p.color_at(Offset::new(12.0, 12.0)), 0xFFFF0000);
    near(p.color_at(Offset::new(22.0, 12.0)), 0xFF0000FF);
}

#[test]
fn gradients_of_one_stop_or_none() {
    let rec = draw(
        &svg(
            r##"<linearGradient id="one"><stop stop-color="lime"/></linearGradient><linearGradient id="none"/><rect width="2" height="2" fill="url(#one)"/><rect width="2" height="2" fill="url(#none)"/><rect width="2" height="2" fill="url(#missing)"/>"##,
        ),
        24.0,
        24.0,
    );
    // (one stop: its color; none: nothing; a missing one: the fallback, black)
    assert_eq!(rec.paths.len(), 2);
    assert_eq!(argb(rec.paths[0].color_at(Offset::new(1.0, 1.0))), 0xFF00FF00);
    assert_eq!(argb(rec.paths[1].color_at(Offset::new(1.0, 1.0))), 0xFF000000);
}

#[test]
fn clip_paths() {
    let rec = draw(
        &svg(
            r##"<clipPath id="c"><rect x="2" y="2" width="5" height="5"/></clipPath><clipPath id="o" clipPathUnits="objectBoundingBox"><rect width="0.5" height="0.5"/></clipPath><rect width="20" height="20" clip-path="url(#c)"/><rect x="10" y="10" width="10" height="10" clip-path="url(#o)"/><rect width="1" height="1" clip-path="url(#nothing)"/>"##,
        ),
        48.0,
        48.0,
    );
    assert_eq!(rec.paths.len(), 3);
    assert_eq!(rec.clips.len(), 2);
    assert_rect(rec.clips[0], 4.0, 4.0, 14.0, 14.0);
    assert_rect(rec.clips[1], 20.0, 20.0, 30.0, 30.0);
    assert!(rec.log.starts_with("TCpcCpcp") || rec.log.contains("Cpc"), "{}", rec.log);
}

#[test]
fn dashes() {
    let rec =
        draw(&svg(r##"<line x2="20" stroke="black" stroke-dasharray="2 1 3" stroke-dashoffset="1"/>"##), 24.0, 24.0);
    assert_eq!(rec.paths.len(), 1);
    assert!(rec.paths[0].stroke.path_effect.is_some());
    let rec = draw(&svg(r##"<line x2="20" stroke="black" stroke-dasharray="0 0"/>"##), 24.0, 24.0);
    assert!(rec.paths[0].stroke.path_effect.is_none());
}

// ---- Text -------------------------------------------------------------------------------------------------------

/// The texts drawn: their text and where their baseline starts.
fn texts(rec: &Recorder) -> Vec<(String, Offset)> {
    rec.texts.iter().map(|t| (t.0.clone(), t.1)).collect()
}

fn near_offset(a: Offset, x: f32, y: f32) {
    assert!(close(a.x, x) && close(a.y, y), "{a:?} isn't ({x}, {y})");
}

#[test]
fn text_is_drawn_from_its_baseline_its_blanks_collapsed() {
    let rec = draw(&svg("<text x='2' y='20' font-size='10'>\n  Hi \t  there\n </text>"), 24.0, 24.0);
    let t = texts(&rec);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(t[0].0, "Hi there");
    near_offset(t[0].1, 2.0, 20.0);
    assert_eq!(rec.texts[0].3, Some(Color::Black));

    // Kept: xml:space="preserve" turns newlines and tabs into spaces and keeps them all.
    let rec = draw(&svg("<text xml:space='preserve' y='10'> a\tb </text>"), 24.0, 24.0);
    assert_eq!(texts(&rec)[0].0, " a b ");
}

#[test]
fn spans_move_their_characters_and_runs_follow_one_another() {
    let rec = draw(
        &svg(
            "<text x='1' y='10' font-size='4'>A<tspan x='5' dy='3' fill='red'>BC</tspan>D<tspan dx='1 2'>EF</tspan></text>",
        ),
        24.0,
        24.0,
    );
    let t = texts(&rec);
    let strings: Vec<&str> = t.iter().map(|t| t.0.as_str()).collect();
    assert_eq!(strings, ["A", "BC", "D", "E", "F"]);
    near_offset(t[0].1, 1.0, 10.0);
    near_offset(t[1].1, 5.0, 13.0);
    // (each character 2 wide: D after BC, E moved 1 more, F 2 more)
    near_offset(t[2].1, 9.0, 13.0);
    near_offset(t[3].1, 12.0, 13.0);
    near_offset(t[4].1, 16.0, 13.0);
    assert_eq!(rec.texts[1].3, Some(Color::Red));
}

#[test]
fn text_anchors_move_each_chunk() {
    let at = |anchor: &str| {
        let rec =
            draw(&svg(&format!("<text x='12' y='10' font-size='4' text-anchor='{anchor}'>ABCD</text>")), 24.0, 24.0);
        texts(&rec)[0].1.x
    };
    assert!(close(at("start"), 12.0));
    assert!(close(at("middle"), 8.0));
    assert!(close(at("end"), 4.0));
    // A chunk a time: from each character given an x.
    let rec = draw(
        &svg("<text y='10' font-size='4' text-anchor='end'><tspan x='10'>AB</tspan><tspan x='20'>C</tspan></text>"),
        24.0,
        24.0,
    );
    let t = texts(&rec);
    near_offset(t[0].1, 6.0, 10.0);
    near_offset(t[1].1, 18.0, 10.0);
}

#[test]
fn text_rotated_a_character_at_a_time() {
    let rec = draw(&svg("<text x='4' y='10' font-size='4' rotate='90 0'>ABC</text>"), 24.0, 24.0);
    let t = texts(&rec);
    let strings: Vec<&str> = t.iter().map(|t| t.0.as_str()).collect();
    assert_eq!(strings, ["A", "BC"]);
    let m = rec.texts[0].2;
    assert!(close(m.a, 0.0) && close(m.b, 1.0), "{m:?}");
}

#[test]
fn text_fonts_sizes_and_paints() {
    let rec = draw(
        &svg(
            "<defs><linearGradient id='g'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient></defs><g font-size='8'><text y='10' font-size='50%' fill='url(#g)' stroke='#00ff00'>AB</text></g>",
        ),
        24.0,
        24.0,
    );
    // (filled by a gradient: a brush; then stroked in green)
    assert_eq!(rec.texts.len(), 2);
    assert_eq!(rec.texts[0].3, None);
    assert_eq!(rec.texts[1].3, Some(Color::Green));
    // (half of 8 is 4: two characters 2 wide each, so the next run starts at 4)
    let rec = draw(
        &svg("<g font-size='8'><text y='10' font-size='50%'>AB<tspan fill='red'>C</tspan></text></g>"),
        24.0,
        24.0,
    );
    near_offset(texts(&rec)[1].1, 4.0, 10.0);
    let rec = draw(&svg("<text y='10' style='font: bold 6px serif'>AB<tspan fill='red'>C</tspan></text>"), 24.0, 24.0);
    near_offset(texts(&rec)[1].1, 6.0, 10.0);
}

#[test]
fn text_along_a_path() {
    let rec = draw(
        &svg(
            "<path id='p' d='M10 2 V22'/><text font-size='4'><textPath href='#p' startOffset='2'>AB</textPath></text>",
        ),
        24.0,
        24.0,
    );
    let t = texts(&rec);
    assert_eq!(t.len(), 2);
    // (down the path: each character turned a quarter, its middle where its advance puts it)
    let m = rec.texts[0].2;
    assert!(close(m.a, 0.0) && close(m.b, 1.0), "{m:?}");
    near_offset(t[0].1, 10.0, 4.0);
    near_offset(t[1].1, 10.0, 6.0);
    // Past its end: not drawn.
    let rec = draw(
        &svg("<path id='p' d='M0 2 H2.5'/><text font-size='4'><textPath href='#p'>ABCD</textPath></text>"),
        24.0,
        24.0,
    );
    assert_eq!(texts(&rec).len(), 1);
}

#[test]
fn hidden_text_and_spans() {
    let rec = draw(&svg("<text y='10' visibility='hidden'>A<tspan visibility='visible'>B</tspan></text>"), 24.0, 24.0);
    assert_eq!(texts(&rec).iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["B"]);
    let rec = draw(&svg("<text y='10' display='none'>A</text>"), 24.0, 24.0);
    assert!(rec.texts.is_empty());
}

// ---- Images and foreign objects ---------------------------------------------------------------------------------

/// A 24-bit BMP of `w` by `h` pixels, each `rgb`.
fn bmp(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut b = Vec::new();
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&size.to_le_bytes());
    b.extend_from_slice(&[0, 0, 0, 0]);
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    b.extend_from_slice(&(h as i32).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&(row * h).to_le_bytes());
    b.extend_from_slice(&[0; 16]);
    for _ in 0..h {
        let mut r: Vec<u8> = (0..w).flat_map(|_| [rgb[2], rgb[1], rgb[0]]).collect();
        r.resize(row as usize, 0);
        b.extend_from_slice(&r);
    }
    b
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                out.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[test]
fn data_urls() {
    use super::decode_data_url;
    assert_eq!(decode_data_url("data:,a%20b").unwrap(), b"a b");
    assert_eq!(decode_data_url("data:text/plain;base64,aGVs bG8=").unwrap(), b"hello");
    assert_eq!(decode_data_url(&format!("data:image/bmp;base64,{}", base64(b"xyz1"))).unwrap(), b"xyz1");
    assert!(decode_data_url("data:;base64,@@").is_none());
    assert!(decode_data_url("file.png").is_none());
}

#[test]
fn an_embedded_picture_fitted_in_its_rect() {
    let url = format!("data:image/bmp;base64,{}", base64(&bmp(4, 2, [255, 0, 0])));
    let rec = draw(&svg(&format!("<image x='2' y='2' width='8' height='8' href='{url}'/>")), 24.0, 24.0);
    assert_eq!(rec.images.len(), 1);
    let (image, at, _) = &rec.images[0];
    assert_eq!((image.width(), image.height()), (4, 2));
    // (meet, mid: 8 by 4, centered down)
    assert_rect(*at, 2.0, 4.0, 10.0, 8.0);
    assert_eq!(&image.pixels()[..4], &[255, 0, 0, 255]);
    // Stretched (preserveAspectRatio none), and its size its own where none is given.
    let rec = draw(&svg(&format!("<image width='8' height='8' preserveAspectRatio='none' href='{url}'/>")), 24.0, 24.0);
    assert_rect(rec.images[0].1, 0.0, 0.0, 8.0, 8.0);
    let rec = draw(&svg(&format!("<image x='1' xlink:href='{url}'/>")), 24.0, 24.0);
    assert_rect(rec.images[0].1, 1.0, 0.0, 5.0, 2.0);
    // What isn't a picture shows nothing.
    let rec = draw(&svg("<image width='8' height='8' href='data:image/png;base64,AAAA'/>"), 24.0, 24.0);
    assert!(rec.images.is_empty());
}

#[test]
fn an_embedded_svg_drawn_in_its_rect() {
    let inner =
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'><rect width='10' height='5' fill='blue'/></svg>";
    let url = format!("data:image/svg+xml;base64,{}", base64(inner.as_bytes()));
    let rec = draw(&svg(&format!("<image x='4' y='4' width='10' height='20' href='{url}'/>")), 24.0, 24.0);
    assert_eq!(rec.paths.len(), 1);
    // (its 10 by 10 fitted in 10 by 20: centered down)
    assert_rect(rec.paths[0].bounds, 4.0, 9.0, 14.0, 14.0);
    near(rec.paths[0].color_at(Offset::new(5.0, 10.0)), 0xFF0000FF);
    let percent = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='2' height='2'%3E%3Crect width='2' height='2'/%3E%3C/svg%3E";
    let rec = draw(&svg(&format!("<image href=\"{percent}\"/>")), 24.0, 24.0);
    assert_eq!(rec.paths.len(), 1);
    assert_rect(rec.paths[0].bounds, 0.0, 0.0, 2.0, 2.0);
}

#[test]
fn image_files_beside_the_svg() {
    let mut dom =
        SvgDom::parse(svg("<image width='4' height='4' href='pics/a.bmp'/><image href='data:,x'/>").as_bytes())
            .unwrap();
    assert_eq!(dom.image_files(), ["pics/a.bmp"]);
    assert!(draw_dom(&dom, 24.0, 24.0).images.is_empty());
    dom.set_image_file("pics/a.bmp", &bmp(2, 2, [0, 255, 0]));
    let rec = draw_dom(&dom, 24.0, 24.0);
    assert_eq!(rec.images.len(), 1);
    assert_rect(rec.images[0].1, 0.0, 0.0, 4.0, 4.0);
    use crate::image::relative_resource_path as rel;
    assert_eq!(rel("drawable/icon.svg", "pics/a.png").as_deref(), Some("drawable/pics/a.png"));
    assert_eq!(rel("drawable/icon.svg", "../files/b%20c.png").as_deref(), Some("files/b c.png"));
    assert_eq!(rel("drawable/icon.svg", "/files/b.png").as_deref(), Some("files/b.png"));
    assert_eq!(rel("icon.svg", "./a.png#frag").as_deref(), Some("a.png"));
    assert_eq!(rel("icon.svg", "../a.png"), None);
    assert_eq!(rel("icon.svg", "https://example.com/a.png"), None);
}

#[test]
fn a_foreign_objects_svg_and_text() {
    let rec = draw(
        &svg(
            r#"<foreignObject x="2" y="2" width="20" height="10" font-size="2" color="red"><div xmlns="http://www.w3.org/1999/xhtml"><p>Hello  <b>world</b></p><p>Two</p></div><svg xmlns="http://www.w3.org/2000/svg"><rect width="1" height="1"/></svg></foreignObject>"#,
        ),
        24.0,
        24.0,
    );
    assert_rect(rec.clips[0], 2.0, 2.0, 22.0, 12.0);
    assert_eq!(rec.paths.len(), 1);
    let t = texts(&rec);
    assert_eq!(t.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["Hello world", "Two"]);
    // (a block below the other: the first's line 1.25 em, 2.5)
    assert!(close(t[1].1.y - t[0].1.y, 2.5), "{t:?}");
    assert_eq!(rec.texts[0].3, Some(Color::Red));
}

// ---- Patterns, masks, markers -----------------------------------------------------------------------------------

/// The picture an image shader repeats, and its tile modes.
fn image_shader(brush: &Brush) -> (ImageBitmap, TileMode, TileMode) {
    let BrushKind::Shader(shader) = brush.kind() else { panic!("{brush:?}") };
    let shader = shader.fixed_shader().expect("a shader");
    assert_eq!(shader.kind(), ShaderKind::Image);
    (shader.image().expect("a picture").clone(), shader.tile_mode(), shader.tile_mode_y())
}

#[test]
fn a_pattern_is_its_tile_repeated() {
    super::raster::install();
    let rec = draw(
        &svg(
            "<pattern id='p' width='4' height='4' patternUnits='userSpaceOnUse'><rect width='2' height='2' fill='red'/></pattern><rect width='20' height='20' fill='url(#p)'/>",
        ),
        48.0,
        48.0,
    );
    assert_eq!(rec.paths.len(), 1);
    let (image, tx, ty) = image_shader(&rec.paths[0].brush);
    assert_eq!((tx, ty), (TileMode::Repeated, TileMode::Repeated));
    // (drawn at twice the size: the tile 8 by 8 px, its top left quarter red)
    assert_eq!((image.width(), image.height()), (8, 8));
    let px = image.pixels();
    assert_eq!(&px[..4], &[255, 0, 0, 255]);
    assert_eq!(&px[(7 * 8 + 7) * 4..(7 * 8 + 7) * 4 + 4], &[0, 0, 0, 0]);
    // Its tile of no size: nothing.
    let rec = draw(
        &svg(
            "<pattern id='p' width='0' height='1'><rect width='2' height='2'/></pattern><rect width='20' height='20' fill='url(#p)'/>",
        ),
        24.0,
        24.0,
    );
    assert!(rec.paths.is_empty());
}

#[test]
fn a_pattern_takes_what_its_href_gives() {
    super::raster::install();
    let rec = draw(
        &svg(
            "<pattern id='a' width='0.5' height='0.5'><rect width='1' height='1' fill='blue'/></pattern><pattern id='b' href='#a' patternContentUnits='objectBoundingBox'/><rect width='10' height='10' fill='url(#b)'/>",
        ),
        24.0,
        24.0,
    );
    let (image, _, _) = image_shader(&rec.paths[0].brush);
    assert_eq!((image.width(), image.height()), (5, 5));
    assert_eq!(&image.pixels()[(4 * 5 + 4) * 4..(4 * 5 + 4) * 4 + 4], &[0, 0, 255, 255]);
}

#[test]
fn a_mask_keeps_its_luminance_of_what_is_drawn() {
    let rec = draw(
        &svg(
            "<mask id='m'><rect width='10' height='10' fill='white'/></mask><rect width='20' height='20' fill='red' mask='url(#m)'/>",
        ),
        24.0,
        24.0,
    );
    // (a layer for the element; the shape; a layer kept DstIn, clipped to the mask's rect; in it a layer through
    // luminance to alpha: black, the mask's content)
    assert!(rec.log.contains("LpBLCFL"), "{}", rec.log);
    assert_eq!(rec.blends, [BlendMode::DstIn], "{}", rec.log);
    let ColorFilter::ColorMatrix(m) = &rec.filters[0] else { panic!() };
    assert_eq!(&m.values[15..18], &[0.2125, 0.7154, 0.0721]);
    // (the mask's rect: -10% .. 120% of the bounding box)
    assert_rect(rec.clips[0], -2.0, -2.0, 22.0, 22.0);
    // (the black a rect, then the mask's content)
    assert!(rec.log.contains("LpBLCFLrp"), "{}", rec.log);
    assert_eq!(rec.paths.len(), 2);
    assert_eq!(argb(rec.paths[1].color_at(Offset::new(1.0, 1.0))), 0xFFFFFFFF);

    // mask-type: alpha: no luminance, no black.
    let rec = draw(
        &svg(
            "<mask id='m' mask-type='alpha' maskUnits='userSpaceOnUse' x='0' y='0' width='5' height='5'><rect width='10' height='10'/></mask><rect width='20' height='20' mask='url(#m)'/>",
        ),
        24.0,
        24.0,
    );
    assert!(rec.filters.is_empty());
    assert_eq!(rec.paths.len(), 2);
    assert_rect(rec.clips[0], 0.0, 0.0, 5.0, 5.0);
    // Content in the bounding box's units.
    let rec = draw(
        &svg(
            "<mask id='m' maskContentUnits='objectBoundingBox'><rect width='0.5' height='0.5' fill='white'/></mask><rect x='4' y='4' width='10' height='10' mask='url(#m)'/>",
        ),
        24.0,
        24.0,
    );
    assert_rect(rec.paths.last().unwrap().bounds, 4.0, 4.0, 9.0, 9.0);
    // A mask that isn't one: drawn unmasked.
    let rec = draw(&svg("<rect width='20' height='20' mask='url(#none)'/>"), 24.0, 24.0);
    assert!(rec.layers.is_empty() && rec.paths.len() == 1);
}

#[test]
fn marker_vertices() {
    use super::markers::{path_vertices, points_vertices};
    use kompoz_graphics::vector::add_path_nodes;
    let v = path_vertices(&add_path_nodes("M0 0 L10 0 L10 10"));
    let got: Vec<(f32, f32, f32, f32, usize)> =
        v.iter().map(|v| (v.at.x, v.at.y, v.angle_in, v.angle_out, v.which)).collect();
    assert_eq!(got, [(0.0, 0.0, 0.0, 0.0, 0), (10.0, 0.0, 0.0, 90.0, 1), (10.0, 10.0, 90.0, 90.0, 2)]);
    assert!(close(v[1].bisector(), 45.0));
    // An arc a vertex at its ends only, its directions its tangents there.
    let v = path_vertices(&add_path_nodes("M0 0 A5 5 0 0 1 10 0"));
    assert_eq!(v.len(), 2);
    assert!(close(v[0].angle_out, -90.0) && close(v[1].angle_in, 90.0), "{v:?}");
    // A closed subpath: its start and end both ways round; a second subpath's start a mid vertex.
    let v = path_vertices(&add_path_nodes("M0 0 H10 V10 Z M20 0 h1"));
    assert_eq!(v.iter().map(|v| v.which).collect::<Vec<_>>(), [0, 1, 1, 1, 1, 2]);
    assert!(close(v[0].angle_in, -135.0) && close(v[0].angle_out, 0.0), "{v:?}");
    assert!(close(v[3].angle_in, -135.0) && close(v[3].angle_out, 0.0), "{v:?}");
    let v = points_vertices(&[Offset::new(1.0, 1.0)], false);
    assert_eq!(v.len(), 2);
}

#[test]
fn markers_at_a_paths_vertices() {
    let rec = draw(
        &svg(
            "<marker id='m' markerWidth='4' markerHeight='4' refX='2' refY='2' orient='auto'><rect width='4' height='2'/></marker><path d='M2 2 L12 2 L12 12' fill='none' stroke='black' marker-start='url(#m)' marker-mid='url(#m)' marker-end='url(#m)'/>",
        ),
        24.0,
        24.0,
    );
    // (the path, then a marker at each of its three vertices, clipped to its viewport)
    assert_eq!(rec.paths.len(), 4);
    assert_rect(rec.paths[1].bounds, 0.0, 0.0, 4.0, 2.0);
    // (the end turned a quarter: the rect's 4 across now down, its 2 down now leftward of the vertex)
    assert_rect(rec.paths[3].bounds, 12.0, 10.0, 14.0, 14.0);
    assert_eq!(rec.clips.len(), 3, "{:?} {}", rec.clips, rec.log);
    // In stroke widths: twice as big with a stroke 2 wide; in user space: not.
    let rec = draw(
        &svg(
            "<marker id='m' markerWidth='4' markerHeight='4'><rect width='4' height='4'/></marker><marker id='u' markerUnits='userSpaceOnUse' markerWidth='4' markerHeight='4'><rect width='4' height='4'/></marker><line x1='5' y1='5' x2='10' y2='5' stroke='black' stroke-width='2' marker-start='url(#m)' marker-end='url(#u)'/>",
        ),
        24.0,
        24.0,
    );
    assert_rect(rec.paths[1].bounds, 5.0, 5.0, 13.0, 13.0);
    assert_rect(rec.paths[2].bounds, 10.0, 5.0, 14.0, 9.0);
    // auto-start-reverse turns the start half round; a viewBox scales the content; the `marker` shorthand.
    let rec = draw(
        &svg(
            "<marker id='m' viewBox='0 0 10 10' markerWidth='2' markerHeight='2' orient='auto-start-reverse' overflow='visible'><rect width='10' height='5'/></marker><polyline points='4 4 8 4' fill='none' stroke='black' stroke-width='1' marker='url(#m)'/>",
        ),
        24.0,
        24.0,
    );
    assert_eq!(rec.paths.len(), 3);
    assert!(rec.clips.is_empty());
    assert_rect(rec.paths[1].bounds, 2.0, 3.0, 4.0, 4.0);
    assert_rect(rec.paths[2].bounds, 8.0, 4.0, 10.0, 5.0);
}

// ---- Filters ----------------------------------------------------------------------------------------------------

/// The filtered picture drawn (through the tests' renderer): its pixels (straight RGBA), its width, where it
/// landed.
fn filtered(body: &str) -> (Vec<u8>, usize, Rect) {
    super::raster::install();
    let rec = draw(&svg(body), 24.0, 24.0);
    assert_eq!(rec.images.len(), 1, "{}", rec.log);
    let (image, at, _) = &rec.images[0];
    (image.pixels().to_vec(), image.width() as usize, *at)
}

fn px(p: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
    let i = (y * w + x) * 4;
    [p[i], p[i + 1], p[i + 2], p[i + 3]]
}

const REGION: &str = "filterUnits='userSpaceOnUse' x='0' y='0' width='24' height='24'";

#[test]
fn a_flood_over_the_filter_region() {
    let (p, w, at) = filtered(
        "<filter id='f' x='0' y='0' width='1' height='1'><feFlood flood-color='#ff0000' flood-opacity='0.5'/></filter><rect x='4' y='4' width='8' height='8' filter='url(#f)'/>",
    );
    assert_rect(at, 4.0, 4.0, 12.0, 12.0);
    assert_eq!(w, 8);
    assert_eq!(px(&p, w, 0, 0), [255, 0, 0, 128]);
    assert_eq!(px(&p, w, 7, 7), [255, 0, 0, 128]);
    // (the region -10% .. 120% of the bounding box by default)
    let (_, w, at) =
        filtered("<filter id='f'><feFlood/></filter><rect x='5' y='5' width='10' height='10' filter='url(#f)'/>");
    assert_rect(at, 4.0, 4.0, 16.0, 16.0);
    assert_eq!(w, 12);
}

#[test]
fn an_offset_and_the_source() {
    let (p, w, _) = filtered(&format!(
        "<filter id='f' {REGION}><feOffset dx='2' dy='1'/></filter><rect x='4' y='4' width='8' height='8' filter='url(#f)'/>"
    ));
    assert_eq!(px(&p, w, 5, 5)[3], 0);
    assert_eq!(px(&p, w, 6, 5), [0, 0, 0, 255]);
    assert_eq!(px(&p, w, 13, 12), [0, 0, 0, 255]);
    assert_eq!(px(&p, w, 14, 12)[3], 0);
}

#[test]
fn a_gaussian_blur_spreads_and_keeps_what_it_blurs() {
    let (p, w, _) = filtered(&format!(
        "<filter id='f' {REGION}><feGaussianBlur stdDeviation='2'/></filter><rect x='8' y='8' width='8' height='8' fill='white' filter='url(#f)'/>"
    ));
    let total: u32 = p.chunks(4).map(|c| c[3] as u32).sum();
    // (64 pixels' worth, spread)
    assert!((total as f32 / 255.0 - 64.0).abs() < 1.5, "{}", total as f32 / 255.0);
    // (a deviation of 2 over 8 px: the middle not quite all there)
    assert!(px(&p, w, 12, 12)[3] > 200);
    let edge = px(&p, w, 7, 12)[3];
    assert!(edge > 40 && edge < 200, "{edge}");
    assert!(px(&p, w, 2, 12)[3] < 3);
    // (symmetric)
    assert_eq!(px(&p, w, 7, 12)[3], px(&p, w, 16, 12)[3]);
    // One way only; small deviations a true Gaussian.
    let (p, w, _) = filtered(&format!(
        "<filter id='f' {REGION}><feGaussianBlur stdDeviation='3 0'/></filter><rect x='8' y='8' width='8' height='8' filter='url(#f)'/>"
    ));
    assert_eq!(px(&p, w, 12, 7)[3], 0);
    assert!(px(&p, w, 6, 12)[3] > 0);
    let (p, w, _) = filtered(&format!(
        "<filter id='f' {REGION}><feGaussianBlur stdDeviation='0.5'/></filter><rect x='8' y='8' width='8' height='8' filter='url(#f)'/>"
    ));
    assert!(px(&p, w, 7, 12)[3] > 0 && px(&p, w, 7, 12)[3] < 128);
}

#[test]
fn color_matrices_in_linear_rgb_or_srgb() {
    let gray = |cif: &str| {
        let (p, w, _) = filtered(&format!(
            "<filter id='f' {REGION} color-interpolation-filters='{cif}'><feColorMatrix type='saturate' values='0'/></filter><rect width='24' height='24' fill='red' filter='url(#f)'/>"
        ));
        px(&p, w, 3, 3)
    };
    // (red's luminance: 0.213 of it)
    assert_eq!(gray("sRGB"), [54, 54, 54, 255]);
    let linear = gray("linearRGB");
    assert!(linear[0] > 120 && linear[0] < 130, "{linear:?}");
    let (p, w, _) = filtered(&format!(
        "<filter id='f' {REGION} color-interpolation-filters='sRGB'><feColorMatrix type='matrix' values='0 0 1 0 0  0 1 0 0 0  1 0 0 0 0  0 0 0 0.5 0'/></filter><rect width='24' height='24' fill='red' filter='url(#f)'/>"
    ));
    assert_eq!(px(&p, w, 1, 1), [0, 0, 255, 128]);
    let (p, w, _) = filtered(&format!(
        "<filter id='f' {REGION}><feColorMatrix type='luminanceToAlpha'/></filter><rect width='24' height='24' fill='white' filter='url(#f)'/>"
    ));
    assert_eq!(px(&p, w, 1, 1)[3], 255);
    let (p, w, _) = filtered(&format!(
        "<filter id='f' {REGION} color-interpolation-filters='sRGB'><feColorMatrix type='hueRotate' values='180'/></filter><rect width='24' height='24' fill='red' filter='url(#f)'/>"
    ));
    let c = px(&p, w, 1, 1);
    assert!(c[0] < 10 && c[1] > 80 && c[2] > 80, "{c:?}");
}

#[test]
fn composites_merges_and_blends() {
    let body = |prims: &str| {
        format!(
            "<filter id='f' {REGION} color-interpolation-filters='sRGB'>{prims}</filter><rect x='4' y='4' width='8' height='8' fill='red' filter='url(#f)'/>"
        )
    };
    // A flood in the source: blue where the rect is.
    let (p, w, _) = filtered(&body(
        "<feFlood flood-color='blue' result='b'/><feComposite in='b' in2='SourceGraphic' operator='in'/>",
    ));
    assert_eq!(px(&p, w, 5, 5), [0, 0, 255, 255]);
    assert_eq!(px(&p, w, 2, 2)[3], 0);
    let (p, w, _) = filtered(&body(
        "<feFlood flood-color='blue' result='b'/><feComposite in='b' in2='SourceGraphic' operator='out'/>",
    ));
    assert_eq!(px(&p, w, 5, 5)[3], 0);
    assert_eq!(px(&p, w, 2, 2), [0, 0, 255, 255]);
    let (p, w, _) = filtered(&body(
        "<feFlood flood-color='#808080' result='g'/><feComposite in='SourceGraphic' in2='g' operator='arithmetic' k2='1' k3='1'/>",
    ));
    assert_eq!(px(&p, w, 5, 5), [255, 128, 128, 255]);
    // Merge: each over the ones before.
    let (p, w, _) = filtered(&body(
        "<feFlood flood-color='blue' result='b'/><feMerge><feMergeNode in='b'/><feMergeNode in='SourceGraphic'/></feMerge>",
    ));
    assert_eq!(px(&p, w, 5, 5), [255, 0, 0, 255]);
    assert_eq!(px(&p, w, 2, 2), [0, 0, 255, 255]);
    // Blend: red multiplied by yellow; screened by blue.
    let (p, w, _) = filtered(&body(
        "<feFlood flood-color='yellow' result='y'/><feBlend in='SourceGraphic' in2='y' mode='multiply'/>",
    ));
    assert_eq!(px(&p, w, 5, 5), [255, 0, 0, 255]);
    assert_eq!(px(&p, w, 2, 2), [255, 255, 0, 255]);
    let (p, w, _) =
        filtered(&body("<feFlood flood-color='blue' result='y'/><feBlend in='SourceGraphic' in2='y' mode='screen'/>"));
    assert_eq!(px(&p, w, 5, 5), [255, 0, 255, 255]);
}

#[test]
fn a_drop_shadow_and_source_alpha() {
    let (p, w, _) = filtered(&format!(
        "<filter id='f' {REGION} color-interpolation-filters='sRGB'><feDropShadow dx='4' dy='4' stdDeviation='0' flood-color='blue' flood-opacity='0.5'/></filter><rect x='4' y='4' width='8' height='8' fill='red' filter='url(#f)'/>"
    ));
    assert_eq!(px(&p, w, 5, 5), [255, 0, 0, 255]);
    assert_eq!(px(&p, w, 14, 14), [0, 0, 255, 128]);
    assert_eq!(px(&p, w, 17, 17)[3], 0);
    let (p, w, _) = filtered(&format!(
        "<filter id='f' {REGION}><feOffset in='SourceAlpha' dx='1'/></filter><rect x='4' y='4' width='8' height='8' fill='red' filter='url(#f)'/>"
    ));
    assert_eq!(px(&p, w, 6, 6), [0, 0, 0, 255]);
}

#[test]
fn transfers_morphology_tiles_and_turbulence() {
    let body = |prims: &str| {
        format!(
            "<filter id='f' {REGION} color-interpolation-filters='sRGB'>{prims}</filter><rect x='4' y='4' width='8' height='8' fill='red' filter='url(#f)'/>"
        )
    };
    let (p, w, _) = filtered(&body(
        "<feComponentTransfer><feFuncR type='linear' slope='0.5'/><feFuncG type='table' tableValues='1 1'/><feFuncA type='discrete' tableValues='0 0.5'/></feComponentTransfer>",
    ));
    assert_eq!(px(&p, w, 5, 5), [128, 255, 0, 128]);
    let (p, w, _) = filtered(&body("<feMorphology operator='dilate' radius='2'/>"));
    assert_eq!(px(&p, w, 2, 2), [255, 0, 0, 255]);
    assert_eq!(px(&p, w, 1, 1)[3], 0);
    let (p, w, _) = filtered(&body("<feMorphology radius='2'/>"));
    assert_eq!(px(&p, w, 5, 5)[3], 0);
    assert_eq!(px(&p, w, 6, 6), [255, 0, 0, 255]);
    // A tile: the input's subregion (a 2 by 2 corner of the rect) over all.
    let (p, w, _) =
        filtered(&body("<feOffset x='4' y='4' width='2' height='2'/><feTile x='0' y='0' width='24' height='24'/>"));
    assert_eq!(px(&p, w, 0, 0), [255, 0, 0, 255]);
    assert_eq!(px(&p, w, 21, 21), [255, 0, 0, 255]);
    let (p, _, _) = filtered(&body("<feTurbulence baseFrequency='0.2' numOctaves='2' seed='3'/>"));
    let alphas: std::collections::HashSet<u8> = p.chunks(4).map(|c| c[3]).collect();
    assert!(alphas.len() > 10);
}

#[test]
fn filters_that_draw_nothing_or_nothing_new() {
    super::raster::install();
    // No primitives: nothing drawn; a filter that isn't one: drawn as it is.
    let rec = draw(&svg("<filter id='f'/><rect width='4' height='4' filter='url(#f)'/>"), 24.0, 24.0);
    assert!(rec.images.is_empty() && rec.paths.is_empty());
    let rec = draw(&svg("<rect width='4' height='4' filter='url(#none)'/>"), 24.0, 24.0);
    assert_eq!(rec.paths.len(), 1);
    // Primitives not read (feImage) are left out.
    let dom = SvgDom::parse(svg("<filter id='f'><feImage href='#x'/><feFlood/></filter>").as_bytes()).unwrap();
    assert_eq!(dom.nodes.iter().filter(|n| matches!(n.kind, Kind::Fe(_))).count(), 1);
    // A filtered picture is kept for where it was drawn.
    let dom = SvgDom::parse(
        svg(&format!(
            "<filter id='f' {REGION}><feOffset dx='1'/></filter><rect width='4' height='4' filter='url(#f)'/>"
        ))
        .as_bytes(),
    )
    .unwrap();
    let first = draw_dom(&dom, 24.0, 24.0);
    let second = draw_dom(&dom, 24.0, 24.0);
    assert!(first.images[0].0 == second.images[0].0);
    let third = draw_dom(&dom, 48.0, 48.0);
    assert!(first.images[0].0 != third.images[0].0);
}

#[test]
fn a_filter_under_a_turn_is_done_in_a_scaled_space() {
    let (_, w, at) = filtered(&format!(
        "<filter id='f' {REGION}><feFlood/></filter><g transform='rotate(45 12 12) scale(0.5)'><rect width='4' height='4' filter='url(#f)'/></g>"
    ));
    // (the region's 24 at half scale: 12 px, drawn back turned)
    assert_eq!(w, 12);
    assert!(at.right - at.left > 16.0);
}

/// The painter stays sendable as it was (its document holds no resolver, its images' SVGs are its own).
#[test]
fn the_painter_stays_sendable() {
    fn sendable<T: Send>() {}
    sendable::<crate::svg::SvgPainter>();
}
