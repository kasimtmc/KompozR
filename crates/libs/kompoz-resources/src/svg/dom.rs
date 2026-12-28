//! An SVG document (Skia's SVG module, SkSVGDOM, as CMP's desktop SvgPainter renders it): the XML read into its
//! elements — structure (`svg`, `g`, `defs`, `use`, `symbol`, `switch`), shapes (`path`, `rect`, `circle`,
//! `ellipse`, `line`, `polyline`, `polygon`), text (`text`, `tspan`, `textPath`), `image`, `foreignObject`, paint
//! servers (`linearGradient`, `radialGradient`, `stop`, `pattern`), `clipPath`, `mask`, `marker` and `filter` with
//! its primitives — each with its presentation attributes (and its `style` attribute's declarations, which win over
//! them) and its transform; unknown elements left out with what is in them, unknown attributes and values that
//! don't read ignored, as Skia's parser leaves them. Drawn by [`render`].

mod filter;
mod markers;
#[cfg(test)]
mod raster;
mod render;
#[cfg(test)]
mod tests;
mod text;
mod values;

use super::SvgParseError;
use crate::vector::xmldom::{Element, Node as XmlNode, parse_xml_bytes};
use filter::{FeKind, FeNode, FilterDef};
use kompoz_graphics::vector::{PathNode, add_path_nodes};
use kompoz_graphics::{
    ImageBitmap, ImageRequestSize, Offset, Path, PathFillType, Rect, StrokeCap, StrokeJoin, TileMode, decode_image,
    to_path,
};
use kompoz_text::FontFamilyResolver;
use kompoz_ui::draw::DrawScope;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use values::{
    Affine, AspectRatio, Length, SvgColor, SvgPaint, absolute_px, parse_aspect_ratio, parse_color, parse_func_iri,
    parse_iri, parse_length, parse_length_list, parse_number, parse_number_or_percent, parse_numbers, parse_paint,
    parse_points, parse_transform, parse_view_box,
};

/// The SVG namespace.
const SVG_NS: &str = "http://www.w3.org/2000/svg";
/// The XLink namespace (`xlink:href`).
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
/// The XML namespace (`xml:space`).
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// A font size as given: a length (a percentage or em of the parent's), or a keyword's factor of the parent's
/// (`larger`, `smaller`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum FontSize {
    Length(Length),
    Relative(f32),
}

/// A font weight as given: a number (100..900), or `bolder` / `lighter` than the parent's.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum FontWeight {
    Number(i32),
    Bolder,
    Lighter,
}

/// An element's presentation attributes as given (SkSVGPresentationAttributes): each unset where it wasn't given
/// (or didn't read, or is `inherit`); the inherited ones first, then those that aren't (opacity, display,
/// clip-path, mask, filter, stop-color, stop-opacity, flood-color, flood-opacity, mask-type, overflow).
#[derive(Clone, Default, Debug)]
pub(crate) struct Props {
    pub fill: Option<SvgPaint>,
    pub fill_opacity: Option<f32>,
    pub fill_rule: Option<PathFillType>,
    pub clip_rule: Option<PathFillType>,
    pub stroke: Option<SvgPaint>,
    pub stroke_opacity: Option<f32>,
    pub stroke_width: Option<Length>,
    pub stroke_linecap: Option<StrokeCap>,
    pub stroke_linejoin: Option<StrokeJoin>,
    pub stroke_miterlimit: Option<f32>,
    /// `Some(None)`: `none`.
    pub stroke_dasharray: Option<Option<Vec<Length>>>,
    pub stroke_dashoffset: Option<Length>,
    pub color: Option<SvgColor>,
    pub visibility_hidden: Option<bool>,
    pub font_family: Option<String>,
    pub font_size: Option<FontSize>,
    pub font_weight: Option<FontWeight>,
    pub font_italic: Option<bool>,
    /// 0 start, 1 middle, 2 end.
    pub text_anchor: Option<u8>,
    pub letter_spacing: Option<Length>,
    pub word_spacing: Option<Length>,
    /// `color-interpolation-filters`: linearRGB (and auto) true, sRGB false.
    pub cif_linear: Option<bool>,
    /// marker-start, marker-mid, marker-end: `Some(None)` is `none`.
    pub markers: [Option<Option<String>>; 3],
    pub opacity: Option<f32>,
    pub display_none: bool,
    pub clip_path: Option<String>,
    pub mask: Option<String>,
    pub filter: Option<String>,
    pub stop_color: Option<SvgColor>,
    pub stop_opacity: Option<f32>,
    pub flood_color: Option<SvgColor>,
    pub flood_opacity: Option<f32>,
    /// `mask-type: alpha` (true) or `luminance` (false).
    pub mask_type_alpha: Option<bool>,
    /// `overflow: visible` (or `auto`): true; `hidden` (or `scroll`): false.
    pub overflow_visible: Option<bool>,
}

impl Props {
    /// Property `name` set to `value` (an attribute or a style declaration); a value that doesn't read leaves it as
    /// it was.
    fn set(&mut self, name: &str, value: &str) {
        let v = value.trim();
        if v == "inherit" {
            return;
        }
        let fill_rule = |v: &str| match v {
            "nonzero" => Some(PathFillType::NonZero),
            "evenodd" => Some(PathFillType::EvenOdd),
            _ => None,
        };
        let opacity = |v: &str| parse_number_or_percent(v).map(|o| o.clamp(0.0, 1.0));
        let iri_or_none = |v: &str| if v == "none" { Some(None) } else { parse_func_iri(v).map(Some) };
        fn put<T>(slot: &mut Option<T>, v: Option<T>) {
            if v.is_some() {
                *slot = v;
            }
        }
        match name {
            "fill" => put(&mut self.fill, parse_paint(v)),
            "fill-opacity" => put(&mut self.fill_opacity, opacity(v)),
            "fill-rule" => put(&mut self.fill_rule, fill_rule(v)),
            "clip-rule" => put(&mut self.clip_rule, fill_rule(v)),
            "stroke" => put(&mut self.stroke, parse_paint(v)),
            "stroke-opacity" => put(&mut self.stroke_opacity, opacity(v)),
            "stroke-width" => put(&mut self.stroke_width, parse_length(v).filter(|l| l.value >= 0.0)),
            "stroke-linecap" => put(
                &mut self.stroke_linecap,
                match v {
                    "butt" => Some(StrokeCap::Butt),
                    "round" => Some(StrokeCap::Round),
                    "square" => Some(StrokeCap::Square),
                    _ => None,
                },
            ),
            "stroke-linejoin" => put(
                &mut self.stroke_linejoin,
                match v {
                    "miter" => Some(StrokeJoin::Miter),
                    "round" => Some(StrokeJoin::Round),
                    "bevel" => Some(StrokeJoin::Bevel),
                    _ => None,
                },
            ),
            "stroke-miterlimit" => put(&mut self.stroke_miterlimit, parse_number(v).filter(|m| *m >= 1.0)),
            "stroke-dasharray" => {
                put(&mut self.stroke_dasharray, if v == "none" { Some(None) } else { parse_length_list(v).map(Some) })
            }
            "stroke-dashoffset" => put(&mut self.stroke_dashoffset, parse_length(v)),
            "color" => put(&mut self.color, parse_color(v)),
            "visibility" => put(
                &mut self.visibility_hidden,
                match v {
                    "visible" => Some(false),
                    "hidden" | "collapse" => Some(true),
                    _ => None,
                },
            ),
            "font-family" => {
                if !v.is_empty() {
                    self.font_family = Some(v.to_string());
                }
            }
            "font-size" => put(&mut self.font_size, parse_font_size(v)),
            "font-weight" => put(
                &mut self.font_weight,
                match v {
                    "normal" => Some(FontWeight::Number(400)),
                    "bold" => Some(FontWeight::Number(700)),
                    "bolder" => Some(FontWeight::Bolder),
                    "lighter" => Some(FontWeight::Lighter),
                    n => parse_number(n).filter(|w| (1.0..=1000.0).contains(w)).map(|w| FontWeight::Number(w as i32)),
                },
            ),
            "font-style" => put(
                &mut self.font_italic,
                match v {
                    "normal" => Some(false),
                    "italic" | "oblique" => Some(true),
                    _ => None,
                },
            ),
            "font" => self.set_font_shorthand(v),
            "text-anchor" => put(
                &mut self.text_anchor,
                match v {
                    "start" => Some(0),
                    "middle" => Some(1),
                    "end" => Some(2),
                    _ => None,
                },
            ),
            "letter-spacing" => {
                put(&mut self.letter_spacing, if v == "normal" { Some(Length::number(0.0)) } else { parse_length(v) })
            }
            "word-spacing" => {
                put(&mut self.word_spacing, if v == "normal" { Some(Length::number(0.0)) } else { parse_length(v) })
            }
            "color-interpolation-filters" => put(
                &mut self.cif_linear,
                match v {
                    "linearRGB" | "auto" => Some(true),
                    "sRGB" => Some(false),
                    _ => None,
                },
            ),
            "marker-start" => put(&mut self.markers[0], iri_or_none(v)),
            "marker-mid" => put(&mut self.markers[1], iri_or_none(v)),
            "marker-end" => put(&mut self.markers[2], iri_or_none(v)),
            "marker" => {
                if let Some(m) = iri_or_none(v) {
                    self.markers = [Some(m.clone()), Some(m.clone()), Some(m)];
                }
            }
            "opacity" => put(&mut self.opacity, opacity(v)),
            "display" => self.display_none = v == "none",
            "clip-path" => {
                if v == "none" {
                    self.clip_path = None;
                } else {
                    put(&mut self.clip_path, parse_func_iri(v));
                }
            }
            "mask" => {
                if v == "none" {
                    self.mask = None;
                } else {
                    put(&mut self.mask, parse_func_iri(v));
                }
            }
            "filter" => {
                if v == "none" {
                    self.filter = None;
                } else {
                    put(&mut self.filter, parse_func_iri(v));
                }
            }
            "stop-color" => put(&mut self.stop_color, parse_color(v)),
            "stop-opacity" => put(&mut self.stop_opacity, opacity(v)),
            "flood-color" => put(&mut self.flood_color, parse_color(v)),
            "flood-opacity" => put(&mut self.flood_opacity, opacity(v)),
            "mask-type" => put(
                &mut self.mask_type_alpha,
                match v {
                    "alpha" => Some(true),
                    "luminance" => Some(false),
                    _ => None,
                },
            ),
            "overflow" => put(
                &mut self.overflow_visible,
                match v {
                    "visible" | "auto" => Some(true),
                    "hidden" | "scroll" => Some(false),
                    _ => None,
                },
            ),
            _ => {}
        }
    }

    /// CSS's `font` shorthand: `[style] [weight] size[/line-height] family`.
    fn set_font_shorthand(&mut self, v: &str) {
        let mut words = v.split_ascii_whitespace().peekable();
        let mut font = Props::default();
        while let Some(&w) = words.peek() {
            match w {
                "normal" => {}
                "italic" | "oblique" => font.font_italic = Some(true),
                "bold" | "bolder" | "lighter" => font.set("font-weight", w),
                _ if parse_number(w).is_some() && !w.contains('.') && w.len() == 3 => font.set("font-weight", w),
                _ => break,
            }
            words.next();
        }
        let Some(size) = words.next() else { return };
        let size = size.split('/').next().unwrap_or(size);
        let Some(size) = parse_font_size(size) else { return };
        let family: Vec<&str> = words.collect();
        if family.is_empty() {
            return;
        }
        self.font_size = Some(size);
        self.font_family = Some(family.join(" "));
        self.font_italic = Some(font.font_italic.unwrap_or(false));
        self.font_weight = Some(font.font_weight.unwrap_or(FontWeight::Number(400)));
    }

    /// An element's: its attributes, then its `style` attribute's declarations (`name: value; …`) over them.
    fn of(e: &Element) -> Props {
        let mut p = Props::default();
        for a in e.attributes.iter().filter(|a| a.namespace_uri.is_empty() && a.local_name != "style") {
            p.set(&a.local_name, &a.value);
        }
        let style = e.get_attribute("style");
        for decl in strip_css_comments(style).split(';') {
            if let Some((name, value)) = decl.split_once(':') {
                let value = value.trim();
                let value = value.strip_suffix("!important").unwrap_or(value);
                p.set(name.trim(), value);
            }
        }
        p
    }
}

/// A font size: a length, a percentage, or CSS's keywords (`medium` 16 px, a step 1.2 times the one before;
/// `larger` and `smaller` 1.2 times and over 1.2 the parent's).
fn parse_font_size(v: &str) -> Option<FontSize> {
    let px = |p: f32| Some(FontSize::Length(Length::number(p)));
    match v {
        "xx-small" => px(9.0),
        "x-small" => px(10.0),
        "small" => px(13.0),
        "medium" => px(16.0),
        "large" => px(18.0),
        "x-large" => px(24.0),
        "xx-large" => px(32.0),
        "larger" => Some(FontSize::Relative(1.2)),
        "smaller" => Some(FontSize::Relative(1.0 / 1.2)),
        _ => parse_length(v).filter(|l| l.value >= 0.0).map(FontSize::Length),
    }
}

/// CSS text without its `/* … */` comments.
fn strip_css_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        match rest[i + 2..].find("*/") {
            Some(j) => rest = &rest[i + 2 + j + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// A viewport an element establishes (an `svg`'s or a `symbol`'s): where (x, y), its size (none: 100%), its
/// viewBox and how it goes in.
#[derive(Clone, Debug)]
pub(crate) struct Viewport {
    pub x: Length,
    pub y: Length,
    pub width: Option<Length>,
    pub height: Option<Length>,
    pub view_box: Option<Rect>,
    pub par: AspectRatio,
}

/// A `use`: what it refers to, where it puts it, the size it gives a `symbol` or an `svg`.
#[derive(Clone, Debug)]
pub(crate) struct UseRef {
    pub href: Option<String>,
    pub x: Length,
    pub y: Length,
    pub width: Option<Length>,
    pub height: Option<Length>,
}

/// A gradient's attributes as given (each unset is taken from the one its href refers to, then the default).
#[derive(Clone, Debug, Default)]
pub(crate) struct Gradient {
    pub radial: bool,
    pub href: Option<String>,
    pub units_obb: Option<bool>,
    pub transform: Option<Affine>,
    pub spread: Option<TileMode>,
    /// Linear: x1, y1, x2, y2; radial: cx, cy, r, fx, fy.
    pub coords: [Option<Length>; 5],
}

/// A pattern's attributes as given (each unset taken from the one its href refers to, then the default).
#[derive(Clone, Debug, Default)]
pub(crate) struct Pattern {
    pub href: Option<String>,
    pub units_obb: Option<bool>,
    pub content_obb: Option<bool>,
    pub transform: Option<Affine>,
    /// x, y, width, height.
    pub rect: [Option<Length>; 4],
    pub view_box: Option<Rect>,
    pub par: Option<AspectRatio>,
}

/// A marker's attributes.
#[derive(Clone, Debug)]
pub(crate) struct Marker {
    pub ref_x: Length,
    pub ref_y: Length,
    pub width: Length,
    pub height: Length,
    /// markerUnits: strokeWidth (true, the default) or userSpaceOnUse.
    pub stroke_width_units: bool,
    pub orient: Orient,
    pub view_box: Option<Rect>,
    pub par: AspectRatio,
}

/// A marker's orientation: an angle (degrees), along the path, or along it and turned at its start.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Orient {
    Angle(f32),
    Auto,
    AutoStartReverse,
}

/// The positions a `text` or `tspan` gives its characters, one a character from its first (SVG's x, y, dx, dy and
/// rotate lists), and whether it keeps its spaces (`xml:space="preserve"`, from its ancestors).
#[derive(Clone, Debug, Default)]
pub(crate) struct TextPos {
    pub x: Vec<Length>,
    pub y: Vec<Length>,
    pub dx: Vec<Length>,
    pub dy: Vec<Length>,
    pub rotate: Vec<f32>,
    pub preserve: bool,
}

/// What an `image` shows: a picture decoded, or an SVG document of its own.
pub(crate) enum ImageContent {
    Bitmap(ImageBitmap),
    Svg(Box<SvgDom>),
}

/// What an element is.
#[derive(Clone, Debug)]
pub(crate) enum Kind {
    Svg(Viewport),
    G,
    Defs,
    Switch,
    Symbol(Viewport),
    Use(UseRef),
    /// Its path, and the path data it came from (where its markers go).
    Path(Path, Vec<PathNode>),
    Rect {
        x: Length,
        y: Length,
        width: Length,
        height: Length,
        rx: Option<Length>,
        ry: Option<Length>,
    },
    Circle {
        cx: Length,
        cy: Length,
        r: Length,
    },
    Ellipse {
        cx: Length,
        cy: Length,
        rx: Option<Length>,
        ry: Option<Length>,
    },
    Line {
        x1: Length,
        y1: Length,
        x2: Length,
        y2: Length,
    },
    Polyline(Vec<Offset>),
    Polygon(Vec<Offset>),
    Gradient(Gradient),
    Stop {
        offset: f32,
    },
    ClipPath {
        obb: bool,
    },
    /// A mask: its units (the object's bounding box, the default, or user space), its content's, its rect.
    Mask {
        units_obb: bool,
        content_obb: bool,
        rect: [Option<Length>; 4],
    },
    Pattern(Pattern),
    Marker(Marker),
    Filter(FilterDef),
    /// A filter primitive (`fe…`) or a part of one (`feMergeNode`, `feFunc…`).
    Fe(FeNode),
    Text(TextPos),
    TSpan(TextPos),
    /// A `textPath`: the path it follows and where along it the text starts.
    TextPath {
        href: Option<String>,
        start_offset: Length,
    },
    /// Character data in a text element.
    Chars(String),
    Image {
        x: Length,
        y: Length,
        width: Option<Length>,
        height: Option<Length>,
        par: AspectRatio,
        href: String,
    },
    /// A `foreignObject`: its viewport, and the text of what in it isn't SVG (XHTML's), a block a paragraph.
    ForeignObject {
        x: Length,
        y: Length,
        width: Length,
        height: Length,
        blocks: Vec<String>,
    },
}

impl Kind {
    fn is_shape(&self) -> bool {
        matches!(
            self,
            Kind::Path(..)
                | Kind::Rect { .. }
                | Kind::Circle { .. }
                | Kind::Ellipse { .. }
                | Kind::Line { .. }
                | Kind::Polyline(_)
                | Kind::Polygon(_)
        )
    }
    /// A graphics element or container that renders where it is (what a `switch` picks among).
    fn is_rendered(&self) -> bool {
        self.is_shape()
            || matches!(
                self,
                Kind::Svg(_)
                    | Kind::G
                    | Kind::Switch
                    | Kind::Use(_)
                    | Kind::Text(_)
                    | Kind::Image { .. }
                    | Kind::ForeignObject { .. }
            )
    }
}

/// An element: what it is, its presentation attributes, its transform, its children (indices), and whether its
/// conditional attributes hold (`requiredExtensions`: none is supported).
#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub kind: Kind,
    pub props: Props,
    pub transform: Affine,
    pub children: Vec<usize>,
    pub conditions_hold: bool,
}

/// A filter's output kept for where it was drawn (the element, the `use`s it was drawn through, the transform onto
/// the pixels): its picture and the transform from its pixels to the element's user space.
pub(crate) type FilterCache = RefCell<HashMap<(usize, Vec<usize>, [u32; 6]), Option<(ImageBitmap, Affine)>>>;

/// A parsed SVG document: its elements (the root `svg` first) and their ids, its images' pictures, and its filters'
/// outputs kept (with the fonts they were drawn in).
pub(crate) struct SvgDom {
    pub(crate) nodes: Vec<Node>,
    pub(crate) ids: HashMap<String, usize>,
    /// Its `image` elements' pictures: where each is in `pictures` (elements of one file share it).
    pub(crate) images: HashMap<usize, usize>,
    pub(crate) pictures: Vec<ImageContent>,
    pub(crate) filtered: FilterCache,
    /// The fonts `filtered` was drawn in (their resolver's address): other fonts draw the filters again. (An address,
    /// not the resolver, keeps the document, and the painter, sendable as it was; the fonts are the thread's
    /// system resolver, which lives as long as the thread.)
    pub(crate) filtered_fonts: Cell<usize>,
}

/// How deep an SVG document's images may hold SVG documents of their own.
const MAX_NESTED: usize = 4;

impl SvgDom {
    /// The document of `bytes` (SkSVGDOM::MakeFromStream): XML that isn't well formed, or a root that isn't an SVG
    /// `svg` (in the SVG namespace or none), is an error. Its images given as `data:` URLs are decoded.
    pub(crate) fn parse(bytes: &[u8]) -> Result<SvgDom, SvgParseError> {
        Self::parse_nested(bytes, 0)
    }

    fn parse_nested(bytes: &[u8], depth: usize) -> Result<SvgDom, SvgParseError> {
        let root = parse_xml_bytes(bytes).map_err(|e| SvgParseError(format!("malformed SVG: {e}")))?;
        if root.local_name != "svg" || !is_svg_ns(&root) {
            return Err(SvgParseError(format!("the root element is <{}>, not <svg>", root.node_name)));
        }
        let mut dom = SvgDom {
            nodes: Vec::new(),
            ids: HashMap::new(),
            images: HashMap::new(),
            pictures: Vec::new(),
            filtered: RefCell::new(HashMap::new()),
            filtered_fonts: Cell::new(0),
        };
        dom.build(&root, false);
        let data: Vec<(usize, String)> = dom
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| match &n.kind {
                Kind::Image { href, .. } if href.trim_start().starts_with("data:") => Some((i, href.clone())),
                _ => None,
            })
            .collect();
        for (i, href) in data {
            if let Some(bytes) = decode_data_url(&href)
                && let Some(content) = image_content(&bytes, depth)
            {
                dom.images.insert(i, dom.pictures.len());
                dom.pictures.push(content);
            }
        }
        Ok(dom)
    }

    /// The hrefs of its images that aren't `data:` URLs (files beside it, to be read by its reader).
    pub(crate) fn image_files(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Kind::Image { href, .. } if !href.trim_start().starts_with("data:") && !href.is_empty() => {
                    Some(href.clone())
                }
                _ => None,
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Its images whose href is `href` shown from `bytes` (a file beside it, read).
    pub(crate) fn set_image_file(&mut self, href: &str, bytes: &[u8]) {
        let Some(content) = image_content(bytes, 0) else { return };
        let ids: Vec<usize> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| matches!(&n.kind, Kind::Image { href: h, .. } if h == href))
            .map(|(i, _)| i)
            .collect();
        if ids.is_empty() {
            return;
        }
        for i in ids {
            self.images.insert(i, self.pictures.len());
        }
        self.pictures.push(content);
        self.filtered.borrow_mut().clear();
    }

    /// The root `svg`'s viewport.
    fn root_viewport(&self) -> &Viewport {
        match &self.nodes[0].kind {
            Kind::Svg(vp) => vp,
            _ => unreachable!("the root is an svg"),
        }
    }

    /// The root `svg`'s width and height in px (absolute units converted as Skia's SkSVGLengthContext converts
    /// them: 90 px an inch; an em 16 px); a percentage or a missing one: none.
    pub(crate) fn root_size_px(&self) -> (Option<f32>, Option<f32>) {
        let vp = self.root_viewport();
        (vp.width.and_then(absolute_px), vp.height.and_then(absolute_px))
    }

    pub(crate) fn has_view_box(&self) -> bool {
        self.root_viewport().view_box.is_some()
    }

    pub(crate) fn root_view_box(&self) -> Option<Rect> {
        self.root_viewport().view_box
    }

    pub(crate) fn set_view_box(&mut self, view_box: Rect) {
        if let Kind::Svg(vp) = &mut self.nodes[0].kind {
            vp.view_box = Some(view_box);
        }
    }

    /// Draws the document into `scope` as Skia's SVGDOM renders it after CMP set the root's width and height to
    /// `width` and `height` px and its preserveAspectRatio to `none`: its viewBox stretched onto (0, 0, width,
    /// height); without one, a user unit a px from the origin. Its text in `fonts` (Skia's font manager: the
    /// system's, kompoz-ui's `system_resolver`).
    pub(crate) fn render(
        &self,
        scope: &mut DrawScope<'_>,
        width: f32,
        height: f32,
        fonts: &Rc<dyn FontFamilyResolver>,
    ) {
        render::render(self, scope, width, height, fonts);
    }

    /// Element `e` (and what is in it) added; none if it isn't one Skia's SVG module knows (left out with what is in
    /// it). `preserve`: its parent keeps its text's spaces.
    fn build(&mut self, e: &Element, preserve: bool) -> Option<usize> {
        let len = |name: &str| parse_length(attr(e, name));
        let len0 = |name: &str| len(name).unwrap_or(Length::number(0.0));
        let viewport = || Viewport {
            x: len0("x"),
            y: len0("y"),
            width: len("width"),
            height: len("height"),
            view_box: parse_view_box(attr(e, "viewBox")),
            par: parse_aspect_ratio(attr(e, "preserveAspectRatio")).unwrap_or(AspectRatio::DEFAULT),
        };
        let href = || match e.get_attribute_ns(XLINK_NS, "href") {
            "" => attr(e, "href"),
            h => h,
        };
        let rect4 = || [len("x"), len("y"), len("width"), len("height")];
        let preserve = match e.get_attribute_ns(XML_NS, "space") {
            "preserve" => true,
            "default" => false,
            _ => preserve,
        };
        let text_pos = || TextPos {
            x: parse_length_list(attr(e, "x")).unwrap_or_default(),
            y: parse_length_list(attr(e, "y")).unwrap_or_default(),
            dx: parse_length_list(attr(e, "dx")).unwrap_or_default(),
            dy: parse_length_list(attr(e, "dy")).unwrap_or_default(),
            rotate: parse_numbers(attr(e, "rotate")).unwrap_or_default(),
            preserve,
        };
        // (children: none, elements, or elements and text)
        let (kind, children) = match e.local_name.as_str() {
            "svg" => (Kind::Svg(viewport()), Children::Elements),
            "g" | "a" => (Kind::G, Children::Elements),
            "defs" => (Kind::Defs, Children::Elements),
            "switch" => (Kind::Switch, Children::Elements),
            "symbol" => (Kind::Symbol(viewport()), Children::Elements),
            "use" => {
                let u = UseRef {
                    href: parse_iri(href()),
                    x: len0("x"),
                    y: len0("y"),
                    width: len("width"),
                    height: len("height"),
                };
                (Kind::Use(u), Children::None)
            }
            "path" => {
                let nodes = add_path_nodes(attr(e, "d"));
                let mut p = to_path(&nodes);
                p.fill_type = PathFillType::NonZero;
                (Kind::Path(p, nodes), Children::None)
            }
            "rect" => (
                Kind::Rect {
                    x: len0("x"),
                    y: len0("y"),
                    width: len0("width"),
                    height: len0("height"),
                    rx: len("rx"),
                    ry: len("ry"),
                },
                Children::None,
            ),
            "circle" => (Kind::Circle { cx: len0("cx"), cy: len0("cy"), r: len0("r") }, Children::None),
            "ellipse" => {
                (Kind::Ellipse { cx: len0("cx"), cy: len0("cy"), rx: len("rx"), ry: len("ry") }, Children::None)
            }
            "line" => (Kind::Line { x1: len0("x1"), y1: len0("y1"), x2: len0("x2"), y2: len0("y2") }, Children::None),
            "polyline" => (Kind::Polyline(parse_points(attr(e, "points"))), Children::None),
            "polygon" => (Kind::Polygon(parse_points(attr(e, "points"))), Children::None),
            name @ ("linearGradient" | "radialGradient") => {
                let radial = name == "radialGradient";
                let names: &[&str] = if radial { &["cx", "cy", "r", "fx", "fy"] } else { &["x1", "y1", "x2", "y2"] };
                let mut coords = [None; 5];
                for (c, n) in coords.iter_mut().zip(names) {
                    *c = len(n);
                }
                let g = Gradient {
                    radial,
                    href: parse_iri(href()),
                    units_obb: units(attr(e, "gradientUnits")),
                    transform: parse_transform(attr(e, "gradientTransform")),
                    spread: match attr(e, "spreadMethod").trim() {
                        "pad" => Some(TileMode::Clamp),
                        "reflect" => Some(TileMode::Mirror),
                        "repeat" => Some(TileMode::Repeated),
                        _ => None,
                    },
                    coords,
                };
                (Kind::Gradient(g), Children::Elements)
            }
            "stop" => {
                let offset = parse_number_or_percent(attr(e, "offset")).unwrap_or(0.0).clamp(0.0, 1.0);
                (Kind::Stop { offset }, Children::None)
            }
            "clipPath" => {
                (Kind::ClipPath { obb: units(attr(e, "clipPathUnits")).unwrap_or(false) }, Children::Elements)
            }
            "mask" => (
                Kind::Mask {
                    units_obb: units(attr(e, "maskUnits")).unwrap_or(true),
                    content_obb: units(attr(e, "maskContentUnits")).unwrap_or(false),
                    rect: rect4(),
                },
                Children::Elements,
            ),
            "pattern" => {
                let p = Pattern {
                    href: parse_iri(href()),
                    units_obb: units(attr(e, "patternUnits")),
                    content_obb: units(attr(e, "patternContentUnits")),
                    transform: parse_transform(attr(e, "patternTransform")),
                    rect: rect4(),
                    view_box: parse_view_box(attr(e, "viewBox")),
                    par: parse_aspect_ratio(attr(e, "preserveAspectRatio")),
                };
                (Kind::Pattern(p), Children::Elements)
            }
            "marker" => {
                let orient = match attr(e, "orient").trim() {
                    "auto" => Orient::Auto,
                    "auto-start-reverse" => Orient::AutoStartReverse,
                    a => Orient::Angle(values::parse_angle(a).unwrap_or(0.0)),
                };
                let m = Marker {
                    ref_x: len0("refX"),
                    ref_y: len0("refY"),
                    width: len("markerWidth").unwrap_or(Length::number(3.0)),
                    height: len("markerHeight").unwrap_or(Length::number(3.0)),
                    stroke_width_units: attr(e, "markerUnits").trim() != "userSpaceOnUse",
                    orient,
                    view_box: parse_view_box(attr(e, "viewBox")),
                    par: parse_aspect_ratio(attr(e, "preserveAspectRatio")).unwrap_or(AspectRatio::DEFAULT),
                };
                (Kind::Marker(m), Children::Elements)
            }
            "filter" => {
                let f = FilterDef {
                    units_obb: units(attr(e, "filterUnits")).unwrap_or(true),
                    primitive_obb: units(attr(e, "primitiveUnits")).unwrap_or(false),
                    rect: rect4(),
                };
                (Kind::Filter(f), Children::Elements)
            }
            name if name.starts_with("fe") => {
                let kind = FeKind::parse(name, &|n| attr(e, n))?;
                let fe = FeNode {
                    kind,
                    rect: rect4(),
                    result: Some(attr(e, "result").trim()).filter(|r| !r.is_empty()).map(str::to_string),
                    input: filter::parse_input(attr(e, "in")),
                    input2: filter::parse_input(attr(e, "in2")),
                };
                (Kind::Fe(fe), Children::Elements)
            }
            "text" => (Kind::Text(text_pos()), Children::Text),
            "tspan" => (Kind::TSpan(text_pos()), Children::Text),
            "textPath" => (
                Kind::TextPath {
                    href: parse_iri(href()),
                    start_offset: len("startOffset").unwrap_or(Length::number(0.0)),
                },
                Children::Text,
            ),
            "image" => (
                Kind::Image {
                    x: len0("x"),
                    y: len0("y"),
                    width: len("width"),
                    height: len("height"),
                    par: parse_aspect_ratio(attr(e, "preserveAspectRatio")).unwrap_or(AspectRatio::DEFAULT),
                    href: href().trim().to_string(),
                },
                Children::None,
            ),
            "foreignObject" => {
                let mut blocks = Vec::new();
                for c in &e.child_nodes {
                    foreign_blocks(c, &mut blocks, &mut String::new(), true);
                }
                let fo = Kind::ForeignObject {
                    x: len0("x"),
                    y: len0("y"),
                    width: len0("width"),
                    height: len0("height"),
                    blocks: blocks.into_iter().filter(|b| !b.is_empty()).collect(),
                };
                (fo, Children::Elements)
            }
            _ => return None,
        };
        let transform = match kind {
            Kind::Gradient(_) | Kind::Pattern(_) => Affine::IDENTITY,
            _ => parse_transform(attr(e, "transform")).unwrap_or(Affine::IDENTITY),
        };
        let index = self.nodes.len();
        self.nodes.push(Node {
            kind,
            props: Props::of(e),
            transform,
            children: Vec::new(),
            conditions_hold: !e.has_attribute("requiredExtensions"),
        });
        let id = attr(e, "id");
        if !id.is_empty() {
            self.ids.entry(id.to_string()).or_insert(index);
        }
        let children: Vec<usize> = match children {
            Children::None => Vec::new(),
            Children::Elements => {
                e.child_elements().filter(|c| is_svg_ns(c)).filter_map(|c| self.build(c, preserve)).collect()
            }
            Children::Text => {
                let mut out = Vec::new();
                for c in &e.child_nodes {
                    match c {
                        XmlNode::Element(c)
                            if is_svg_ns(c) && matches!(c.local_name.as_str(), "tspan" | "textPath" | "a") =>
                        {
                            // (an `a` in text: its text, as a tspan's)
                            if c.local_name == "a" {
                                let at = self.nodes.len();
                                self.nodes.push(Node {
                                    kind: Kind::TSpan(TextPos { preserve, ..TextPos::default() }),
                                    props: Props::of(c),
                                    transform: Affine::IDENTITY,
                                    children: Vec::new(),
                                    conditions_hold: true,
                                });
                                let inner: Vec<usize> = c
                                    .child_nodes
                                    .iter()
                                    .filter_map(|n| match n {
                                        XmlNode::Text(t) => Some(self.push_chars(t)),
                                        XmlNode::Element(t) if is_svg_ns(t) && t.local_name == "tspan" => {
                                            self.build(t, preserve)
                                        }
                                        _ => None,
                                    })
                                    .collect();
                                self.nodes[at].children = inner;
                                out.push(at);
                            } else if let Some(i) = self.build(c, preserve) {
                                out.push(i);
                            }
                        }
                        XmlNode::Text(t) => out.push(self.push_chars(t)),
                        _ => {}
                    }
                }
                out
            }
        };
        self.nodes[index].children = children;
        Some(index)
    }

    /// A text element's character data as a node.
    fn push_chars(&mut self, text: &str) -> usize {
        self.nodes.push(Node {
            kind: Kind::Chars(text.to_string()),
            props: Props::default(),
            transform: Affine::IDENTITY,
            children: Vec::new(),
            conditions_hold: true,
        });
        self.nodes.len() - 1
    }
}

/// What an element has in it that is read.
enum Children {
    None,
    Elements,
    Text,
}

/// The text of what a `foreignObject` holds that isn't SVG (XHTML's), a block element's a paragraph of its own
/// (`p`, `div`, `li`, headings, …; `br` a line break), blanks collapsed; SVG elements in it are drawn as SVG.
fn foreign_blocks(n: &XmlNode, blocks: &mut Vec<String>, line: &mut String, top: bool) {
    let flush = |blocks: &mut Vec<String>, line: &mut String| {
        let t = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() {
            blocks.push(t);
        }
        line.clear();
    };
    match n {
        XmlNode::Text(t) => line.push_str(t),
        XmlNode::Element(e) => {
            if is_svg_ns(e) && e.namespace_uri == SVG_NS
                || (e.namespace_uri.is_empty() && top && is_svg_name(&e.local_name))
            {
                return; // (drawn as SVG)
            }
            let block = matches!(
                e.local_name.as_str(),
                "p" | "div"
                    | "li"
                    | "ul"
                    | "ol"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "blockquote"
                    | "pre"
                    | "tr"
                    | "table"
                    | "section"
                    | "article"
                    | "header"
                    | "footer"
                    | "body"
                    | "html"
                    | "dd"
                    | "dt"
            );
            if matches!(e.local_name.as_str(), "script" | "style" | "head" | "title") {
                return;
            }
            if e.local_name == "br" {
                flush(blocks, line);
                return;
            }
            if block {
                flush(blocks, line);
            }
            for c in &e.child_nodes {
                foreign_blocks(c, blocks, line, false);
            }
            if block {
                flush(blocks, line);
            }
        }
    }
    if top {
        flush(blocks, line);
    }
}

/// Whether `name` is an SVG element's name the reader draws (a `foreignObject`'s child of no namespace is taken as
/// SVG's then, as the document's other elements are).
fn is_svg_name(name: &str) -> bool {
    matches!(
        name,
        "svg"
            | "g"
            | "use"
            | "path"
            | "rect"
            | "circle"
            | "ellipse"
            | "line"
            | "polyline"
            | "polygon"
            | "text"
            | "image"
            | "switch"
            | "a"
    )
}

/// What `bytes` show as an `image`: an SVG document (no deeper than [`MAX_NESTED`]), or a picture KompozR decodes.
fn image_content(bytes: &[u8], depth: usize) -> Option<ImageContent> {
    let head = std::str::from_utf8(&bytes[..bytes.len().min(512)]).unwrap_or("");
    let looks_svg = head.contains("<svg") || head.trim_start().starts_with("<?xml");
    if looks_svg {
        return (depth < MAX_NESTED)
            .then(|| SvgDom::parse_nested(bytes, depth + 1).ok())
            .flatten()
            .map(|d| ImageContent::Svg(Box::new(d)));
    }
    decode_image(bytes, ImageRequestSize::default()).map(ImageContent::Bitmap)
}

/// A `data:` URL's bytes (RFC 2397): base64 (blanks in it skipped) or percent-encoded.
pub(crate) fn decode_data_url(url: &str) -> Option<Vec<u8>> {
    let rest = url.trim_start().strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    if meta.split(';').any(|p| p.trim().eq_ignore_ascii_case("base64")) {
        base64(data)
    } else {
        Some(percent_decoded(data))
    }
}

/// Base64 (standard or URL-safe alphabet, padding optional, blanks and percent-encoded blanks skipped).
fn base64(s: &str) -> Option<Vec<u8>> {
    let s = s.replace("%20", "").replace("%0A", "").replace("%0D", "");
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// `%XX` escapes replaced by their bytes.
pub(crate) fn percent_decoded(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

/// Whether an element is SVG's (in its namespace, or none).
fn is_svg_ns(e: &Element) -> bool {
    e.namespace_uri.is_empty() || e.namespace_uri == SVG_NS
}

/// Attribute `name` of no namespace (empty where it has none).
fn attr<'e>(e: &'e Element, name: &str) -> &'e str {
    e.get_attribute_ns("", name)
}

/// `objectBoundingBox` (true) or `userSpaceOnUse` (false).
fn units(v: &str) -> Option<bool> {
    match v.trim() {
        "objectBoundingBox" => Some(true),
        "userSpaceOnUse" => Some(false),
        _ => None,
    }
}

impl std::fmt::Debug for ImageContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImageContent::Bitmap(b) => write!(f, "Bitmap({}x{})", b.width(), b.height()),
            ImageContent::Svg(_) => f.write_str("Svg"),
        }
    }
}
