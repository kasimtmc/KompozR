//! Where a shape's markers go (SVG 2's marker vertices, as Skia's SkSVG markers and the browsers place them): a
//! path's vertices — where each of its subpaths starts, where each of its segments ends — with the direction the
//! path has there: at a subpath's start the way it leaves, at its end the way it comes in, between the two halfway
//! (where a subpath closes, its start and end count both ways round); polylines and polygons as paths of lines.

use kompoz_graphics::vector::PathNode;
use kompoz_graphics::{Offset, PathSegmentType, to_path};

/// A marker vertex: where, the direction coming in and going out (degrees; the same where it has one only), and
/// which marker it takes (0 start, 1 mid, 2 end).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Vertex {
    pub at: Offset,
    pub angle_in: f32,
    pub angle_out: f32,
    pub which: usize,
}

impl Vertex {
    /// The direction an `auto` marker takes: halfway between coming in and going out (the shorter way round).
    pub(crate) fn bisector(&self) -> f32 {
        let mut d = self.angle_out - self.angle_in;
        while d > 180.0 {
            d -= 360.0;
        }
        while d < -180.0 {
            d += 360.0;
        }
        self.angle_in + d / 2.0
    }
}

/// A segment drawn: where it ends, and its direction at each end (none: of no length).
#[derive(Clone, Copy, Debug)]
struct Seg {
    to: Offset,
    dir_start: Option<f32>,
    dir_end: Option<f32>,
}

fn angle(v: Offset) -> Option<f32> {
    (v.x != 0.0 || v.y != 0.0).then(|| v.y.atan2(v.x).to_degrees())
}

/// The directions at the ends of a piece of path given as its points (a line's two, a curve's with its controls):
/// at the start toward the first point not where it starts, at the end from the last point not where it ends.
fn ends_of(points: &[Offset]) -> (Option<f32>, Option<f32>) {
    let first = points[0];
    let last = points[points.len() - 1];
    let start = points[1..].iter().find(|p| **p != first).and_then(|p| angle(*p - first));
    let end = points[..points.len() - 1].iter().rev().find(|p| **p != last).and_then(|p| angle(last - *p));
    (start, end)
}

/// The segment one absolute node draws from `from` (an arc through the curves the path makes of it: its
/// directions at its ends theirs).
fn segment(from: Offset, node: &PathNode) -> Seg {
    let path = to_path(&[PathNode::MoveTo { x: from.x, y: from.y }, *node]);
    let mut points: Vec<Vec<Offset>> = Vec::new();
    for s in path.iterator() {
        match s.r#type {
            PathSegmentType::Line => points.push(s.points[..2].to_vec()),
            PathSegmentType::Quadratic | PathSegmentType::Conic => points.push(s.points[..3].to_vec()),
            PathSegmentType::Cubic => points.push(s.points[..4].to_vec()),
            _ => {}
        }
    }
    let to = points.last().map_or(from, |p| p[p.len() - 1]);
    let dir_start = points.iter().find_map(|p| ends_of(p).0);
    let dir_end = points.iter().rev().find_map(|p| ends_of(p).1);
    Seg { to, dir_start, dir_end }
}

/// A subpath being walked: its segments, whether it was closed.
#[derive(Default)]
struct Subpath {
    start: Offset,
    segs: Vec<Seg>,
    closed: bool,
}

/// The vertices of path data `nodes`.
pub(crate) fn path_vertices(nodes: &[PathNode]) -> Vec<Vertex> {
    let mut subpaths: Vec<Subpath> = Vec::new();
    let (mut cur, mut start) = (Offset::Zero, Offset::Zero);
    // (the last cubic's or quadratic's second control point, for the reflective ones)
    let mut last_ctrl: Option<(Offset, bool)> = None;
    let mut open: Option<Subpath> = None;
    for n in nodes {
        let reflect = |cubic: bool| match last_ctrl {
            Some((c, was_cubic)) if was_cubic == cubic => cur * 2.0 - c,
            _ => cur,
        };
        let (abs, ctrl): (Option<PathNode>, Option<(Offset, bool)>) = match *n {
            PathNode::MoveTo { x, y } | PathNode::RelativeMoveTo { dx: x, dy: y } => {
                let to = if matches!(n, PathNode::MoveTo { .. }) { Offset::new(x, y) } else { cur + Offset::new(x, y) };
                if let Some(s) = open.take() {
                    subpaths.push(s);
                }
                cur = to;
                start = to;
                open = Some(Subpath { start: to, ..Subpath::default() });
                last_ctrl = None;
                continue;
            }
            PathNode::Close => {
                if let Some(s) = open.as_mut() {
                    let seg = segment(cur, &PathNode::LineTo { x: start.x, y: start.y });
                    s.segs.push(seg);
                    s.closed = true;
                    subpaths.push(open.take().unwrap_or_default());
                }
                cur = start;
                open = Some(Subpath { start, ..Subpath::default() });
                last_ctrl = None;
                continue;
            }
            PathNode::LineTo { x, y } => (Some(PathNode::LineTo { x, y }), None),
            PathNode::RelativeLineTo { dx, dy } => (Some(PathNode::LineTo { x: cur.x + dx, y: cur.y + dy }), None),
            PathNode::HorizontalTo { x } => (Some(PathNode::LineTo { x, y: cur.y }), None),
            PathNode::RelativeHorizontalTo { dx } => (Some(PathNode::LineTo { x: cur.x + dx, y: cur.y }), None),
            PathNode::VerticalTo { y } => (Some(PathNode::LineTo { x: cur.x, y }), None),
            PathNode::RelativeVerticalTo { dy } => (Some(PathNode::LineTo { x: cur.x, y: cur.y + dy }), None),
            PathNode::CurveTo { x1, y1, x2, y2, x3, y3 } => {
                (Some(PathNode::CurveTo { x1, y1, x2, y2, x3, y3 }), Some((Offset::new(x2, y2), true)))
            }
            PathNode::RelativeCurveTo { dx1, dy1, dx2, dy2, dx3, dy3 } => {
                let (c1, c2, p) =
                    (cur + Offset::new(dx1, dy1), cur + Offset::new(dx2, dy2), cur + Offset::new(dx3, dy3));
                (Some(PathNode::CurveTo { x1: c1.x, y1: c1.y, x2: c2.x, y2: c2.y, x3: p.x, y3: p.y }), Some((c2, true)))
            }
            PathNode::ReflectiveCurveTo { x1, y1, x2, y2 } => {
                let c1 = reflect(true);
                (
                    Some(PathNode::CurveTo { x1: c1.x, y1: c1.y, x2: x1, y2: y1, x3: x2, y3: y2 }),
                    Some((Offset::new(x1, y1), true)),
                )
            }
            PathNode::RelativeReflectiveCurveTo { dx1, dy1, dx2, dy2 } => {
                let c1 = reflect(true);
                let (c2, p) = (cur + Offset::new(dx1, dy1), cur + Offset::new(dx2, dy2));
                (Some(PathNode::CurveTo { x1: c1.x, y1: c1.y, x2: c2.x, y2: c2.y, x3: p.x, y3: p.y }), Some((c2, true)))
            }
            PathNode::QuadTo { x1, y1, x2, y2 } => {
                (Some(PathNode::QuadTo { x1, y1, x2, y2 }), Some((Offset::new(x1, y1), false)))
            }
            PathNode::RelativeQuadTo { dx1, dy1, dx2, dy2 } => {
                let (c, p) = (cur + Offset::new(dx1, dy1), cur + Offset::new(dx2, dy2));
                (Some(PathNode::QuadTo { x1: c.x, y1: c.y, x2: p.x, y2: p.y }), Some((c, false)))
            }
            PathNode::ReflectiveQuadTo { x, y } => {
                let c = reflect(false);
                (Some(PathNode::QuadTo { x1: c.x, y1: c.y, x2: x, y2: y }), Some((c, false)))
            }
            PathNode::RelativeReflectiveQuadTo { dx, dy } => {
                let c = reflect(false);
                (Some(PathNode::QuadTo { x1: c.x, y1: c.y, x2: cur.x + dx, y2: cur.y + dy }), Some((c, false)))
            }
            PathNode::ArcTo { .. } => (Some(*n), None),
            PathNode::RelativeArcTo {
                horizontal_ellipse_radius,
                vertical_ellipse_radius,
                theta,
                is_more_than_half,
                is_positive_arc,
                arc_start_dx,
                arc_start_dy,
            } => (
                Some(PathNode::ArcTo {
                    horizontal_ellipse_radius,
                    vertical_ellipse_radius,
                    theta,
                    is_more_than_half,
                    is_positive_arc,
                    arc_start_x: cur.x + arc_start_dx,
                    arc_start_y: cur.y + arc_start_dy,
                }),
                None,
            ),
        };
        let Some(abs) = abs else { continue };
        let seg = segment(cur, &abs);
        open.get_or_insert_with(|| Subpath { start: cur, ..Subpath::default() }).segs.push(seg);
        cur = seg.to;
        last_ctrl = ctrl;
    }
    if let Some(s) = open.take() {
        subpaths.push(s);
    }
    vertices_of(&subpaths.into_iter().filter(|s| !s.segs.is_empty()).collect::<Vec<_>>())
}

/// The vertices of a polyline's (or, `closed`, a polygon's) points.
pub(crate) fn points_vertices(points: &[Offset], closed: bool) -> Vec<Vertex> {
    let Some((&first, rest)) = points.split_first() else { return Vec::new() };
    let mut nodes = vec![PathNode::MoveTo { x: first.x, y: first.y }];
    nodes.extend(rest.iter().map(|p| PathNode::LineTo { x: p.x, y: p.y }));
    if closed {
        nodes.push(PathNode::Close);
    }
    let mut v = path_vertices(&nodes);
    if rest.is_empty() {
        // (a single point: a start and an end there)
        v = vec![
            Vertex { at: first, angle_in: 0.0, angle_out: 0.0, which: 0 },
            Vertex { at: first, angle_in: 0.0, angle_out: 0.0, which: 2 },
        ];
    }
    v
}

fn vertices_of(subpaths: &[Subpath]) -> Vec<Vertex> {
    let mut out = Vec::new();
    let count = subpaths.len();
    for (k, sp) in subpaths.iter().enumerate() {
        let segs = &sp.segs;
        // (a direction where a segment has none: the nearest one's before it, else after)
        let dir_in = |i: usize| -> f32 {
            (0..=i).rev().find_map(|j| segs[j].dir_end).or_else(|| segs.iter().find_map(|s| s.dir_start)).unwrap_or(0.0)
        };
        let dir_out = |i: usize| -> f32 {
            (i..segs.len())
                .find_map(|j| segs[j].dir_start)
                .or_else(|| segs.iter().rev().find_map(|s| s.dir_end))
                .unwrap_or(0.0)
        };
        let first = k == 0;
        let last_sub = k + 1 == count;
        // its start
        let (start_in, start_out) =
            if sp.closed { (dir_in(segs.len() - 1), dir_out(0)) } else { (dir_out(0), dir_out(0)) };
        out.push(Vertex { at: sp.start, angle_in: start_in, angle_out: start_out, which: if first { 0 } else { 1 } });
        for i in 0..segs.len() {
            let end = segs[i].to;
            let is_last = i + 1 == segs.len();
            let (a_in, a_out) = if is_last {
                if sp.closed { (dir_in(i), dir_out(0)) } else { (dir_in(i), dir_in(i)) }
            } else {
                (dir_in(i), dir_out(i + 1))
            };
            let which = if is_last && last_sub { 2 } else { 1 };
            out.push(Vertex { at: end, angle_in: a_in, angle_out: a_out, which });
        }
    }
    out
}
