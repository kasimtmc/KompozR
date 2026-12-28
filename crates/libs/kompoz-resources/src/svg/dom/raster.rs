//! A small renderer of the tests' own for the bitmaps the SVG renderer draws into offscreen (a filter's source, a
//! pattern's tile; the platforms' renderers are GPUs'): paths filled by scanlines at each pixel's middle (nonzero
//! or even-odd, through the transforms drawn under, in their paint's color), images by their nearest pixel, rects
//! cut to the clip rects. Enough for the shapes the tests filter, so that what comes out can be read.

use kompoz_graphics::{
    BlendMode, Brush, Color, ColorFilter, FilterQuality, ImageBitmap, Matrix, Offset, Path, PathDirection,
    PathFillType, PathSegmentType, PathStroke, Rect, RoundRect, Vertices,
};
use kompoz_ui::draw::{BitmapRenderer, Picture, set_bitmap_renderer};
use kompoz_ui::graphics_context::{ClipOp, CornerRadii, GraphicsContext, LayerTransform, TextDraw};
use std::rc::Rc;

/// Sets the tests' renderer for this thread's bitmaps.
pub(super) fn install() {
    set_bitmap_renderer(Some(Rc::new(Renderer)));
}

struct Renderer;

impl BitmapRenderer for Renderer {
    fn draw(&self, bitmap: &ImageBitmap, draws: &Picture) {
        let (w, h) = (bitmap.width() as usize, bitmap.height() as usize);
        let mut r = Raster { w, h, px: vec![0.0; w * h * 4], transforms: Vec::new(), clips: Vec::new() };
        for (i, b) in bitmap.pixels().iter().enumerate().take(w * h * 4) {
            r.px[i] = *b as f32 / 255.0;
        }
        for p in r.px.chunks_mut(4) {
            let a = p[3];
            p[0] *= a;
            p[1] *= a;
            p[2] *= a;
        }
        draws.replay(&mut r);
        let bytes: Vec<u8> = r.px.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
        bitmap.store(&bytes, true);
    }
}

/// Premultiplied RGBA, 0..1.
struct Raster {
    w: usize,
    h: usize,
    px: Vec<f32>,
    transforms: Vec<Matrix>,
    /// Clip rects where they land.
    clips: Vec<Rect>,
}

fn translation(by: Offset) -> Matrix {
    let mut m = Matrix::new();
    m.translate(by.x, by.y, 0.0);
    m
}

impl Raster {
    fn placed(&self, path: &Path, origin: Offset) -> Path {
        let mut p = path.clone();
        p.translate(origin);
        for m in self.transforms.iter().rev() {
            p.transform(m);
        }
        p
    }

    fn put(&mut self, x: usize, y: usize, c: [f32; 4]) {
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        if self.clips.iter().any(|r| cx < r.left || cx >= r.right || cy < r.top || cy >= r.bottom) {
            return;
        }
        let i = (y * self.w + x) * 4;
        let a = c[3];
        for (k, ck) in c.iter().enumerate().take(3) {
            self.px[i + k] = ck * a + self.px[i + k] * (1.0 - a);
        }
        self.px[i + 3] = a + self.px[i + 3] * (1.0 - a);
    }

    fn fill(&mut self, path: &Path, color: Color) {
        let c = [color.red(), color.green(), color.blue(), color.alpha()];
        let edges = edges_of(path);
        let even_odd = path.fill_type == PathFillType::EvenOdd;
        for y in 0..self.h {
            let sy = y as f32 + 0.5;
            let mut xs: Vec<(f32, i32)> = Vec::new();
            for &(a, b) in &edges {
                if (a.y <= sy) != (b.y <= sy) {
                    let t = (sy - a.y) / (b.y - a.y);
                    xs.push((a.x + t * (b.x - a.x), if b.y > a.y { 1 } else { -1 }));
                }
            }
            xs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            for i in 0..xs.len() {
                winding += xs[i].1;
                let inside = if even_odd { (i + 1) % 2 == 1 } else { winding != 0 };
                if inside && i + 1 < xs.len() {
                    let from = (xs[i].0 - 0.5).ceil().max(0.0) as usize;
                    let to = ((xs[i + 1].0 - 0.5).ceil().max(0.0) as usize).min(self.w);
                    for x in from..to {
                        self.put(x, y, c);
                    }
                }
            }
        }
    }
}

/// A path's contours as line segments (curves in 16 steps each), closed.
fn edges_of(path: &Path) -> Vec<(Offset, Offset)> {
    let mut edges = Vec::new();
    let (mut start, mut at) = (Offset::Zero, Offset::Zero);
    let lerp = |a: Offset, b: Offset, t: f32| Offset::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
    for s in path.iterator() {
        match s.r#type {
            PathSegmentType::Move => {
                if at != start {
                    edges.push((at, start));
                }
                start = s.points[0];
                at = start;
            }
            PathSegmentType::Line => {
                edges.push((at, s.points[1]));
                at = s.points[1];
            }
            PathSegmentType::Quadratic | PathSegmentType::Cubic | PathSegmentType::Conic => {
                let p = &s.points;
                let mut prev = at;
                for k in 1..=16 {
                    let t = k as f32 / 16.0;
                    let q = if p.len() == 3 || s.r#type != PathSegmentType::Cubic {
                        lerp(lerp(p[0], p[1], t), lerp(p[1], p[2], t), t)
                    } else {
                        let a = lerp(lerp(p[0], p[1], t), lerp(p[1], p[2], t), t);
                        let b = lerp(lerp(p[1], p[2], t), lerp(p[2], p[3], t), t);
                        lerp(a, b, t)
                    };
                    edges.push((prev, q));
                    prev = q;
                }
                at = if s.r#type == PathSegmentType::Cubic { p[3] } else { p[2] };
            }
            PathSegmentType::Close => {
                if at != start {
                    edges.push((at, start));
                }
                at = start;
            }
            PathSegmentType::Done => {}
        }
    }
    if at != start {
        edges.push((at, start));
    }
    edges
}

impl GraphicsContext for Raster {
    fn fill_round_rect(&mut self, rect: Rect, radii: CornerRadii, color: Color) {
        let mut p = Path::new();
        let r = |v: f32| kompoz_graphics::CornerRadius::new(v, v);
        let rr = RoundRect::from_rect(
            rect,
            r(radii.top_left),
            r(radii.top_right),
            r(radii.bottom_right),
            r(radii.bottom_left),
        );
        p.add_round_rect(&rr, PathDirection::CounterClockwise);
        let p = self.placed(&p, Offset::Zero);
        self.fill(&p, color);
    }
    fn stroke_round_rect(&mut self, _: Rect, _: CornerRadii, _: f32, _: Color) {}
    fn draw_line(&mut self, _: Offset, _: Offset, _: f32, _: Color) {}
    fn draw_text(&mut self, _: &TextDraw, _: Color) {}
    fn draw_arc(&mut self, _: Rect, _: f32, _: f32, _: f32, _: Color, _: bool) {}
    fn draw_image(&mut self, image: &ImageBitmap, src: Rect, dst: Rect, alpha: f32, _: FilterQuality) {
        let mut corners = Path::new();
        corners.add_rect(dst, PathDirection::CounterClockwise);
        let to = self.placed(&corners, Offset::Zero).get_bounds();
        let pixels = image.pixels();
        let iw = image.width() as usize;
        for y in 0..self.h {
            for x in 0..self.w {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                if cx < to.left || cx >= to.right || cy < to.top || cy >= to.bottom {
                    continue;
                }
                let sx = src.left + (cx - to.left) / to.width() * src.width();
                let sy = src.top + (cy - to.top) / to.height() * src.height();
                let i = (sy as usize * iw + sx as usize) * 4;
                let Some(p) = pixels.get(i..i + 4) else { continue };
                let c = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0 * alpha];
                self.put(x, y, c);
            }
        }
    }
    fn push_layer(&mut self, _: Rect, _: CornerRadii, _: f32, _: LayerTransform) {}
    fn pop_layer(&mut self) {}
    fn push_clip(&mut self, rect: Rect) {
        let mut p = Path::new();
        p.add_rect(rect, PathDirection::CounterClockwise);
        let b = self.placed(&p, Offset::Zero).get_bounds();
        self.clips.push(b);
    }
    fn push_clip_round_rect(&mut self, rect: Rect, _: CornerRadii, _: ClipOp) {
        self.push_clip(rect);
    }
    fn push_clip_path(&mut self, path: &Path, origin: Offset, _: ClipOp) {
        let b = self.placed(path, origin).get_bounds();
        self.clips.push(b);
    }
    fn pop_clip(&mut self) {
        self.clips.pop();
    }
    fn push_translation(&mut self, by: Offset) {
        self.transforms.push(translation(by));
    }
    fn pop_translation(&mut self) {
        self.transforms.pop();
    }
    fn push_transform(&mut self, matrix: &Matrix) {
        self.transforms.push(*matrix);
    }
    fn pop_transform(&mut self) {
        self.transforms.pop();
    }
    fn push_blend_mode(&mut self, _: BlendMode) {}
    fn pop_blend_mode(&mut self) {}
    fn push_color_filter(&mut self, _: &ColorFilter) {}
    fn pop_color_filter(&mut self) {}
    fn draw_vertices(&mut self, _: &Vertices, _: Offset, _: BlendMode, _: &Brush, _: Rect, _: f32) {}
    fn draw_path(&mut self, path: &Path, origin: Offset, brush: &Brush, brush_area: Rect, stroke: &PathStroke) {
        if stroke.strokes() {
            return;
        }
        let color = brush.solid_color().unwrap_or_else(|| brush.color_at(brush_area.center(), brush_area));
        let p = self.placed(path, origin);
        self.fill(&p, color);
    }
}
