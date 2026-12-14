//! Perspective transforms between quadrilaterals (Heckbert's projective mappings): a code's module coordinates to the
//! image's pixels, however the camera saw it.

/// A point, px or modules.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    pub fn distance(self, other: Point) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

/// A projective mapping: a point (u, v) taken as the row [u v 1] times the matrix, divided by its third value.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Perspective {
    m: [[f64; 3]; 3],
}

impl Perspective {
    /// The unit square's corners (0, 0), (1, 0), (1, 1), (0, 1) to `q`'s, in that order.
    fn square_to_quad(q: [Point; 4]) -> Perspective {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q.map(|p| (p.x as f64, p.y as f64));
        let dx3 = x0 - x1 + x2 - x3;
        let dy3 = y0 - y1 + y2 - y3;
        if dx3.abs() < 1e-9 && dy3.abs() < 1e-9 {
            // A parallelogram: affine.
            return Perspective { m: [[x1 - x0, y1 - y0, 0.0], [x2 - x1, y2 - y1, 0.0], [x0, y0, 1.0]] };
        }
        let (dx1, dx2, dy1, dy2) = (x1 - x2, x3 - x2, y1 - y2, y3 - y2);
        let den = dx1 * dy2 - dx2 * dy1;
        let a13 = (dx3 * dy2 - dx2 * dy3) / den;
        let a23 = (dx1 * dy3 - dx3 * dy1) / den;
        Perspective {
            m: [
                [x1 - x0 + a13 * x1, y1 - y0 + a13 * y1, a13],
                [x3 - x0 + a23 * x3, y3 - y0 + a23 * y3, a23],
                [x0, y0, 1.0],
            ],
        }
    }

    /// The inverse (up to a factor, which the division takes away): the adjugate.
    fn adjugate(&self) -> Perspective {
        let m = &self.m;
        let c = |r0: usize, c0: usize, r1: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
        Perspective {
            m: [
                [c(1, 1, 2, 2), -c(0, 1, 2, 2), c(0, 1, 1, 2)],
                [-c(1, 0, 2, 2), c(0, 0, 2, 2), -c(0, 0, 1, 2)],
                [c(1, 0, 2, 1), -c(0, 0, 2, 1), c(0, 0, 1, 1)],
            ],
        }
    }

    /// This, then `then`.
    fn then(&self, then: &Perspective) -> Perspective {
        let mut m = [[0.0; 3]; 3];
        for (r, row) in m.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = (0..3).map(|k| self.m[r][k] * then.m[k][c]).sum();
            }
        }
        Perspective { m }
    }

    /// The mapping of `from`'s corners to `to`'s (each in the same order around).
    pub fn quad_to_quad(from: [Point; 4], to: [Point; 4]) -> Perspective {
        Perspective::square_to_quad(from).adjugate().then(&Perspective::square_to_quad(to))
    }

    /// Where `p` goes.
    pub fn map(&self, p: Point) -> Point {
        let (u, v) = (p.x as f64, p.y as f64);
        let m = &self.m;
        let w = m[0][2] * u + m[1][2] * v + m[2][2];
        Point::new(
            ((m[0][0] * u + m[1][0] * v + m[2][0]) / w) as f32,
            ((m[0][1] * u + m[1][1] * v + m[2][1]) / w) as f32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_map_to_corners() {
        let from = [Point::new(3.5, 3.5), Point::new(17.5, 3.5), Point::new(14.5, 14.5), Point::new(3.5, 17.5)];
        let to = [Point::new(100.0, 80.0), Point::new(300.0, 95.0), Point::new(270.0, 260.0), Point::new(90.0, 300.0)];
        let p = Perspective::quad_to_quad(from, to);
        for (f, t) in from.iter().zip(&to) {
            let m = p.map(*f);
            assert!(m.distance(*t) < 1e-3, "{m:?} {t:?}");
        }
    }
}
