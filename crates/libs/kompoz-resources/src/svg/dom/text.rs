//! SVG text (`text`, `tspan`, `textPath`, as Skia's SkSVGText lays it out): a text element's characters gathered
//! with the spans they are in, their blanks collapsed (`xml:space` not `preserve`), each given the x, y, dx, dy and
//! rotate its spans give it, then laid out in runs — a run as long as nothing moves or turns a character and the
//! style stays — through kompoz-text, one after another from where the last ended; each chunk (from a character
//! given an x or a y) moved as its text-anchor says; a `textPath`'s characters placed along its path, each turned
//! to its direction. Filled, then stroked, in a color, a gradient or a pattern.

use super::render::{Dir, Inherited, Lctx, Renderer};
use super::values::{Affine, Length, Unit};
use super::{Kind, TextPos};
use kompoz_graphics::{
    BlendMode, Brush, Color, Constraints, Density, DrawStyle, LayoutDirection, Offset, Path, PathMeasure, Rect,
    ShaderBrush, Size, Stroke, UnitExt,
};
use kompoz_text::{
    DeviceFontFamilyName, Font, FontFamily, FontStyle, FontWeight, GenericFontFamily, TextLayoutResult, TextMeasurer,
    TextOverflow, TextStyle,
};
use kompoz_ui::draw::DrawScope;
use std::rc::Rc;

/// A character of a text element after its blanks are collapsed, with what its spans give it.
#[derive(Clone)]
struct Ch {
    c: char,
    inh: Rc<Inherited>,
    x: Option<f32>,
    y: Option<f32>,
    dx: f32,
    dy: f32,
    rotate: f32,
    /// The textPath it is in (its node).
    path: Option<usize>,
}

/// A run laid out: its text, where its baseline starts, its turn, its style, and its layout.
pub(super) struct Run {
    pub text: String,
    pub at: Offset,
    pub rotate: f32,
    pub inh: Rc<Inherited>,
    pub layout: TextLayoutResult,
    /// Along a path: the transform placing it there instead of `at`.
    pub placed: Option<Affine>,
    /// Along a path, past its ends: not drawn.
    pub off_path: bool,
}

impl Run {
    fn width(&self) -> f32 {
        self.layout.multi_paragraph.max_intrinsic_width()
    }
    /// Its box where it is drawn (before its turn).
    fn bounds(&self) -> Rect {
        let base = self.layout.first_baseline();
        let h = self.layout.size.height as f32;
        Rect::new(self.at.x, self.at.y - base, self.at.x + self.width(), self.at.y - base + h)
    }
}

/// The px of a font size given the parent's.
pub(super) fn font_size_px(size: &super::FontSize, parent: f32) -> f32 {
    match size {
        super::FontSize::Relative(f) => parent * f,
        super::FontSize::Length(l) => match l.unit {
            Unit::Percentage => parent * l.value / 100.0,
            Unit::Em => parent * l.value,
            Unit::Ex => parent * l.value / 2.0,
            _ => super::values::absolute_px(*l).unwrap_or(parent),
        },
    }
}

/// A weight given the parent's (CSS's bolder and lighter).
pub(super) fn font_weight_of(w: &super::FontWeight, parent: i32) -> i32 {
    match w {
        super::FontWeight::Number(n) => *n,
        super::FontWeight::Bolder => match parent {
            ..=300 => 400,
            301..=500 => 700,
            _ => 900,
        },
        super::FontWeight::Lighter => match parent {
            ..=500 => 100,
            501..=700 => 400,
            _ => 700,
        },
    }
}

/// A CSS font-family list as a family: its first generic name's (`serif`, `sans-serif`, `monospace`, `cursive`), or
/// the fonts installed of the names before it, in its weight and style.
fn family_of(list: &str, weight: FontWeight, style: FontStyle) -> FontFamily {
    let mut fonts = Vec::new();
    for name in list.split(',') {
        let name = name.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        if name.is_empty() {
            continue;
        }
        if let Some(g) = GenericFontFamily::from_name(name) {
            if fonts.is_empty() {
                return FontFamily::generic(g);
            }
            break;
        }
        fonts.push(Font::device(DeviceFontFamilyName::new(name)).with_weight_and_style(weight, style));
    }
    if fonts.is_empty() { FontFamily::Default } else { FontFamily::new(fonts) }
}

/// The text style of characters drawn with `inh`.
pub(super) fn style_of(inh: &Inherited) -> TextStyle {
    let weight = FontWeight::new(inh.font_weight.clamp(1, 1000));
    let style = if inh.italic { FontStyle::Italic } else { FontStyle::Normal };
    let letter = match inh.letter_spacing.unit {
        Unit::Em => inh.letter_spacing.value * inh.font_size,
        Unit::Percentage => 0.0,
        _ => super::values::absolute_px(inh.letter_spacing).unwrap_or(0.0),
    };
    TextStyle {
        font_size: inh.font_size.sp(),
        font_weight: Some(weight),
        font_style: Some(style),
        font_family: Some(family_of(&inh.font_family, weight, style)),
        letter_spacing: letter.sp(),
        ..TextStyle::Default
    }
}

impl Renderer<'_, '_, '_> {
    /// `text` laid out on one line in `inh`'s style.
    fn lay_out(&self, measurer: &TextMeasurer, text: &str, inh: &Inherited) -> TextLayoutResult {
        measurer.measure_with(
            text,
            style_of(inh),
            TextOverflow::Visible,
            false,
            1,
            Vec::new(),
            Constraints::default(),
            LayoutDirection::Ltr,
            Density::new(1.0, 1.0),
            self.text_fonts(),
            false,
        )
    }

    /// A text element's characters gathered (`out`) with its spans' attributes, blanks collapsed as they go.
    /// (`inh`: the element's inherited properties, its own over them.)
    fn gather(&self, id: usize, inh: &Inherited, lctx: Lctx, path: Option<usize>, out: &mut Vec<Ch>, depth: usize) {
        let node = self.node(id);
        if node.props.display_none || depth > 32 {
            return;
        }
        let inh = Rc::new(inh.clone());
        let start = out.len();
        let (pos, path) = match &node.kind {
            Kind::Text(p) | Kind::TSpan(p) => (Some(p), path),
            Kind::TextPath { .. } => (None, Some(id)),
            _ => (None, path),
        };
        let preserve = pos.is_some_and(|p| p.preserve);
        for &c in &node.children {
            match &self.node(c).kind {
                Kind::Chars(t) => {
                    let preserve = match &node.kind {
                        Kind::Text(p) | Kind::TSpan(p) => p.preserve,
                        _ => preserve,
                    };
                    for ch in t.chars() {
                        let ch = match ch {
                            '\n' | '\r' if !preserve => continue,
                            '\n' | '\r' | '\t' => ' ',
                            c => c,
                        };
                        if ch == ' ' && !preserve && out.last().is_none_or(|l: &Ch| l.c == ' ') {
                            continue;
                        }
                        out.push(Ch { c: ch, inh: inh.clone(), x: None, y: None, dx: 0.0, dy: 0.0, rotate: 0.0, path });
                    }
                }
                Kind::TSpan(_) | Kind::TextPath { .. } => {
                    self.gather(c, &inh.with(&self.node(c).props), lctx, path, out, depth + 1)
                }
                _ => {}
            }
        }
        // (this element's positions over its characters: an inner span's, given after, win)
        if let Some(p) = pos {
            self.place(p, &mut out[start..], lctx);
        }
        if let Kind::TextPath { .. } = node.kind
            && let Some(first) = out.get_mut(start)
        {
            // (a textPath starts a chunk of its own, along its path)
            first.x = Some(first.x.unwrap_or(0.0));
        }
    }

    /// A span's x, y, dx, dy and rotate given to its characters (rotate's last for those past its list).
    fn place(&self, p: &TextPos, chars: &mut [Ch], lctx: Lctx) {
        let r = |l: &Length, d: Dir| lctx.resolve(*l, d);
        for (i, ch) in chars.iter_mut().enumerate() {
            if let Some(x) = p.x.get(i) {
                ch.x = Some(r(x, Dir::H));
            }
            if let Some(y) = p.y.get(i) {
                ch.y = Some(r(y, Dir::V));
            }
            if let Some(dx) = p.dx.get(i) {
                ch.dx = r(dx, Dir::H);
            }
            if let Some(dy) = p.dy.get(i) {
                ch.dy = r(dy, Dir::V);
            }
            if let Some(&a) = p.rotate.get(i).or(p.rotate.last()) {
                ch.rotate = a;
            }
        }
    }

    /// A text element laid out (`inh` its inherited properties, its own over them): its runs where they are drawn.
    pub(super) fn text_runs(&self, id: usize, inh: &Inherited, lctx: Lctx) -> Vec<Run> {
        let mut chars = Vec::new();
        self.gather(id, inh, lctx, None, &mut chars, 0);
        // (a blank left at the end, not kept, goes)
        while chars.last().is_some_and(|c| c.c == ' ' && !self.preserved(id)) {
            chars.pop();
        }
        let measurer = TextMeasurer::new(self.text_fonts(), Density::new(1.0, 1.0), LayoutDirection::Ltr, 8);
        let mut runs: Vec<Run> = Vec::new();
        // (chunks: [start run, end run), each with its anchor)
        let mut chunks: Vec<(usize, u8)> = Vec::new();
        let mut pen = Offset::Zero;
        let mut i = 0;
        while i < chars.len() {
            let first = &chars[i];
            if first.x.is_some() || first.y.is_some() || i == 0 {
                chunks.push((runs.len(), first.inh.text_anchor));
            }
            pen = Offset::new(first.x.unwrap_or(pen.x) + first.dx, first.y.unwrap_or(pen.y) + first.dy);
            // (a run: up to the next character moved, turned, otherwise styled, or along another path; a character
            // along a path alone)
            let mut j = i + 1;
            if first.path.is_none() && first.rotate == 0.0 {
                while j < chars.len() {
                    let c = &chars[j];
                    if c.x.is_some()
                        || c.y.is_some()
                        || c.dx != 0.0
                        || c.dy != 0.0
                        || c.rotate != 0.0
                        || c.path.is_some()
                        || !Rc::ptr_eq(&c.inh, &first.inh)
                    {
                        break;
                    }
                    j += 1;
                }
            }
            let text: String = chars[i..j].iter().map(|c| c.c).collect();
            let inh = first.inh.clone();
            let layout = self.lay_out(&measurer, &text, &inh);
            let word = match inh.word_spacing.unit {
                Unit::Em => inh.word_spacing.value * inh.font_size,
                Unit::Percentage => 0.0,
                _ => super::values::absolute_px(inh.word_spacing).unwrap_or(0.0),
            };
            let run = Run { text, at: pen, rotate: first.rotate, inh, layout, placed: None, off_path: false };
            let spaces = run.text.chars().filter(|c| *c == ' ').count() as f32;
            pen.x += run.width() + word * spaces;
            runs.push(run);
            i = j;
            if let Some(p) = chars[i - 1].path
                && chars.get(i).is_none_or(|c| c.path != Some(p))
            {
                // (the path's characters placed along it: their chunk's anchor taken along it)
                let from = chunks.last().map_or(0, |c| c.0);
                self.along_path(p, &mut runs[from..], lctx);
                pen = runs.last().map_or(pen, |r| r.at + Offset::new(r.width(), 0.0));
            }
        }
        // (each chunk moved as its anchor says, by its width)
        for (k, &(from, anchor)) in chunks.iter().enumerate() {
            let to = chunks.get(k + 1).map_or(runs.len(), |c| c.0);
            if anchor == 0 || from >= to || runs[from].placed.is_some() {
                continue;
            }
            let left = runs[from..to].iter().map(|r| r.at.x).fold(f32::INFINITY, f32::min);
            let right = runs[from..to].iter().map(|r| r.at.x + r.width()).fold(f32::NEG_INFINITY, f32::max);
            let shift = (right - left) * if anchor == 1 { 0.5 } else { 1.0 };
            for r in &mut runs[from..to] {
                r.at.x -= shift;
            }
        }
        runs
    }

    fn preserved(&self, id: usize) -> bool {
        matches!(&self.node(id).kind, Kind::Text(p) if p.preserve)
    }

    /// Runs (a character each) of a textPath placed along its path: each character's middle where its advance
    /// puts it from the start offset (its chunk's anchor moving them along), turned to the path's direction there;
    /// those past its ends not drawn.
    fn along_path(&self, text_path: usize, runs: &mut [Run], lctx: Lctx) {
        let Kind::TextPath { href, start_offset } = &self.node(text_path).kind else { return };
        let target = href.as_ref().and_then(|h| self.dom.ids.get(h)).map(|&t| self.node(t));
        let Some(Kind::Path(path, _)) = target.map(|t| &t.kind) else {
            runs.iter_mut().for_each(|r| {
                r.placed = Some(Affine::IDENTITY);
                r.off_path = true;
            });
            return;
        };
        let mut path: Path = path.clone();
        path.transform(&target.map_or(Affine::IDENTITY, |t| t.transform).to_matrix());
        let mut measure = PathMeasure::new();
        measure.set_path(&path, false);
        let length = measure.length();
        let start = match start_offset.unit {
            Unit::Percentage => start_offset.value / 100.0 * length,
            _ => lctx.resolve(*start_offset, Dir::H),
        };
        let total: f32 = runs.iter().map(|r| r.width()).sum();
        let anchor = runs.first().map_or(0, |r| r.inh.text_anchor);
        let mut along = start
            - total
                * if anchor == 1 {
                    0.5
                } else if anchor == 2 {
                    1.0
                } else {
                    0.0
                };
        for r in runs.iter_mut() {
            let w = r.width();
            let mid = along + w / 2.0;
            along += w;
            if mid < 0.0 || mid > length {
                r.placed = Some(Affine::IDENTITY);
                r.off_path = true;
                continue;
            }
            let p = measure.get_position(mid);
            let t = measure.get_tangent(mid);
            let angle = t.y.atan2(t.x).to_degrees();
            r.placed = Some(
                Affine::translate(p.x, p.y).pre(Affine::rotate(angle + r.rotate)).pre(Affine::translate(-w / 2.0, 0.0)),
            );
            r.at = Offset::new(0.0, 0.0);
        }
    }

    /// A text element's box (the runs' together), none for no text.
    pub(super) fn text_bounds(&self, id: usize, inh: &Inherited, lctx: Lctx) -> Option<Rect> {
        let runs = self.text_runs(id, inh, lctx);
        let mut acc: Option<Rect> = None;
        for r in runs.iter().filter(|r| !r.off_path) {
            let b = match r.placed {
                Some(m) => m.map_rect(Rect::new(0.0, r.bounds().top - r.at.y, r.width(), r.bounds().bottom - r.at.y)),
                None => r.bounds(),
            };
            acc = Some(acc.map_or(b, |a| a.union(b)));
        }
        acc
    }

    /// A text element drawn: each run filled then stroked.
    pub(super) fn draw_text(&mut self, id: usize, inh: &Inherited, lctx: Lctx) {
        let runs = self.text_runs(id, inh, lctx);
        let bounds = self.text_bounds(id, inh, lctx);
        for run in &runs {
            if run.off_path
                || run.inh.hidden
                || run.text.trim().is_empty() && run.inh.stroke == super::values::SvgPaint::None
            {
                continue;
            }
            let saved = self.save();
            match run.placed {
                Some(m) => self.concat(m),
                None => {
                    self.concat(Affine::translate(run.at.x, run.at.y));
                    if run.rotate != 0.0 {
                        self.concat(Affine::rotate(run.rotate));
                    }
                }
            }
            let top_left = Offset::new(0.0, -run.layout.first_baseline());
            let fill = self.paint(&run.inh.fill, run.inh.fill_opacity, &run.inh, bounds, lctx);
            let width = lctx.resolve(run.inh.stroke_width, Dir::Other);
            let stroke = (width > 0.0)
                .then(|| self.paint(&run.inh.stroke, run.inh.stroke_opacity, &run.inh, bounds, lctx))
                .flatten();
            // (the paint's shaders are in the text's user space: taken back through where the run is)
            let run_transform = match run.placed {
                Some(m) => m,
                None => Affine::translate(run.at.x, run.at.y).pre(Affine::rotate(run.rotate)),
            };
            let back = run_transform.invert().unwrap_or(Affine::IDENTITY);
            for (paint, style) in [
                (fill, DrawStyle::Fill),
                (
                    stroke,
                    DrawStyle::Stroke(Stroke {
                        width,
                        miter: run.inh.miter,
                        cap: run.inh.cap,
                        join: run.inh.join,
                        path_effect: None,
                    }),
                ),
            ] {
                let Some(paint) = paint else { continue };
                let mut layout = run.layout.clone();
                let (color, alpha) = match &paint.shader {
                    Some(shader) => {
                        let mut input = (*layout.layout_input).clone();
                        let brush: Brush = ShaderBrush(shader.transformed(&back.to_matrix()));
                        input.style.brush = Some(brush);
                        layout.layout_input = Rc::new(input);
                        (Color::Unspecified, paint.alpha())
                    }
                    None => (paint.color, f32::NAN),
                };
                let mut scope =
                    DrawScope::over_canvas(self.canvas, Size::Zero, LayoutDirection::Ltr, Density::new(1.0, 1.0));
                scope.draw_text_with(&layout, color, top_left, alpha, None, None, Some(style), BlendMode::SrcOver);
            }
            self.restore(saved);
        }
    }
}
