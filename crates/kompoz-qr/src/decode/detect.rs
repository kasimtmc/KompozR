//! Finding codes in a dark and light image: the finder patterns (a dark square in a light ring in a dark ring, 1:1:3:1:1
//! across every way), three of them that stand as a code's corners do, the code's side in modules, the bottom right
//! alignment pattern where the version has one, and the mapping of the code's modules to the image's pixels.

use super::binarize::BitImage;
use super::transform::{Perspective, Point};

/// A finder pattern's center and module size (px), and how many rows confirmed it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Finder {
    pub center: Point,
    pub module: f32,
    pub count: u32,
}

/// Whether five runs read dark, light, dark, light, dark as 1:1:3:1:1.
fn finder_ratio(c: &[u32; 5]) -> bool {
    if c.contains(&0) {
        return false;
    }
    let total: u32 = c.iter().sum();
    if total < 7 {
        return false;
    }
    let module = total as f32 / 7.0;
    let tolerance = module / 1.6;
    (module - c[0] as f32).abs() < tolerance
        && (module - c[1] as f32).abs() < tolerance
        && (3.0 * module - c[2] as f32).abs() < 3.0 * tolerance
        && (module - c[3] as f32).abs() < tolerance
        && (module - c[4] as f32).abs() < tolerance
}

/// The middle of the five runs ending before `end`.
fn center_from_end(c: &[u32; 5], end: i32) -> f32 {
    end as f32 - c[4] as f32 - c[3] as f32 - c[2] as f32 / 2.0
}

/// Counts the five runs through (x, y) along (dx, dy) both ways from its middle (dark at the start), none if they
/// don't read as a finder's or run much longer than `max`: the middle's offset from the start along the line, and the
/// runs.
fn cross_runs(img: &BitImage, x: i32, y: i32, dx: i32, dy: i32, max: u32) -> Option<(f32, [u32; 5])> {
    if !img.get(x, y) {
        return None;
    }
    let mut c = [0u32; 5];
    let dark = |k: i32| img.get(x + k * dx, y + k * dy);
    let within = |k: i32| inside(img, x + k * dx, y + k * dy);
    // Each run's pixels from `k` on in `step`'s direction while they are `shade`, at most `limit`.
    let run = |k: &mut i32, step: i32, shade: bool, limit: u32| -> Option<u32> {
        let mut n = 0;
        while within(*k) && dark(*k) == shade {
            n += 1;
            *k += step;
            if n > limit {
                return None;
            }
        }
        (n > 0).then_some(n)
    };
    // Back from the middle: its dark (2), the light ring (1), the dark ring (0); then on from the middle.
    let mut k = 0i32;
    c[2] = run(&mut k, -1, true, max * 3)?;
    c[1] = run(&mut k, -1, false, max)?;
    c[0] = run(&mut k, -1, true, max)?;
    let mut k = 1i32;
    c[2] += run(&mut k, 1, true, max * 3).unwrap_or(0);
    c[3] = run(&mut k, 1, false, max)?;
    c[4] = run(&mut k, 1, true, max)?;
    if !finder_ratio(&c) {
        return None;
    }
    // (`k` is one past the last dark pixel, relative to (x, y))
    Some((center_from_end(&c, k), c))
}

fn inside(img: &BitImage, x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && (x as usize) < img.width && (y as usize) < img.height
}

/// Every finder pattern in the image.
pub(crate) fn find_finders(img: &BitImage) -> Vec<Finder> {
    let (w, h) = (img.width as i32, img.height as i32);
    let step = if h > 600 { 2 } else { 1 };
    let mut finders: Vec<Finder> = Vec::new();
    let mut y = 0;
    while y < h {
        let mut c = [0u32; 5];
        let mut state = 0usize;
        for x in 0..=w {
            let dark = x < w && img.get(x, y);
            if dark {
                if state % 2 == 1 {
                    state += 1;
                }
                c[state] += 1;
                continue;
            }
            if state == 0 && c[0] == 0 {
                continue; // (light before anything dark)
            }
            if state % 2 == 1 {
                c[state] += 1;
                continue;
            }
            if state < 4 {
                state += 1;
                c[state] += 1;
                continue;
            }
            // Five runs ended: a finder's?
            if finder_ratio(&c) {
                let cx = center_from_end(&c, x);
                if let Some(f) = confirm(img, cx, y, &c) {
                    add(&mut finders, f);
                }
            }
            c = [c[2], c[3], c[4], 1, 0];
            state = 3;
        }
        y += step;
    }
    finders
}

/// A finder seen across row `y` around `cx`, confirmed down its column and across again from the column's middle.
fn confirm(img: &BitImage, cx: f32, y: i32, row: &[u32; 5]) -> Option<Finder> {
    let total: u32 = row.iter().sum();
    let (vy, vc) = cross_runs(img, cx as i32, y, 0, 1, row[2])?;
    let vtotal: u32 = vc.iter().sum();
    if 5 * vtotal.abs_diff(total) >= 2 * total {
        return None;
    }
    let cy = y as f32 + vy;
    let (hx, hc) = cross_runs(img, cx as i32, cy as i32, 1, 0, row[2])?;
    let htotal: u32 = hc.iter().sum();
    if 5 * htotal.abs_diff(total) >= 2 * total {
        return None;
    }
    let cx = cx.floor() + hx;
    // And diagonally (what text and pictures rarely pass).
    let (_, dc) = cross_runs(img, cx as i32, cy as i32, 1, 1, row[2].max(vc[2]))?;
    let dtotal: u32 = dc.iter().sum();
    if dtotal as f32 > 2.2 * (htotal.max(vtotal)) as f32 {
        return None;
    }
    Some(Finder { center: Point::new(cx, cy), module: (htotal + vtotal) as f32 / 14.0, count: 1 })
}

/// A finder added, or counted again where one is already there.
fn add(finders: &mut Vec<Finder>, f: Finder) {
    for e in finders.iter_mut() {
        let close = (e.center.x - f.center.x).abs() <= e.module.max(f.module) * 1.5
            && (e.center.y - f.center.y).abs() <= e.module.max(f.module) * 1.5;
        let similar = (e.module - f.module).abs() <= e.module.max(f.module) * 0.6;
        if close && similar {
            let n = e.count as f32;
            e.center = Point::new((e.center.x * n + f.center.x) / (n + 1.0), (e.center.y * n + f.center.y) / (n + 1.0));
            e.module = (e.module * n + f.module) / (n + 1.0);
            e.count += 1;
            return;
        }
    }
    finders.push(f);
}

/// Three finders as a code's top left, top right and bottom left.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Corners {
    pub top_left: Finder,
    pub top_right: Finder,
    pub bottom_left: Finder,
    /// (indices into the finders, for leaving them out once their code is read)
    pub used: [usize; 3],
}

/// The triples of finders that could be a code's, the likeliest first.
pub(crate) fn triples(finders: &[Finder]) -> Vec<Corners> {
    let mut idx: Vec<usize> = (0..finders.len()).collect();
    idx.sort_by(|&a, &b| finders[b].count.cmp(&finders[a].count));
    idx.truncate(16);
    let mut out: Vec<(f32, Corners)> = Vec::new();
    for (ai, &a) in idx.iter().enumerate() {
        for (bi, &b) in idx.iter().enumerate().skip(ai + 1) {
            for &c in idx.iter().skip(bi + 1) {
                let (fa, fb, fc) = (finders[a], finders[b], finders[c]);
                let modules = [fa.module, fb.module, fc.module];
                let (min_m, max_m) =
                    (modules.iter().copied().fold(f32::MAX, f32::min), modules.iter().copied().fold(0.0, f32::max));
                if max_m > min_m * 2.0 {
                    continue;
                }
                // The corner opposite the longest side is the top left.
                let (dab, dbc, dac) =
                    (fa.center.distance(fb.center), fb.center.distance(fc.center), fa.center.distance(fc.center));
                let (tl, p, q, hyp, l1, l2) = if dbc >= dab && dbc >= dac {
                    (a, b, c, dbc, dab, dac)
                } else if dac >= dab && dac >= dbc {
                    (b, a, c, dac, dab, dbc)
                } else {
                    (c, a, b, dab, dac, dbc)
                };
                let module = (min_m + max_m) / 2.0;
                if l1.min(l2) < 10.0 * module || l1.max(l2) > 200.0 * module {
                    continue;
                }
                let legs = l1 / l2;
                let right_angle = (hyp * hyp / (l1 * l1 + l2 * l2) - 1.0).abs();
                if !(0.5..=2.0).contains(&legs) || right_angle > 0.4 {
                    continue;
                }
                // Top right and bottom left by the turn from one to the other (y down: clockwise).
                let t = finders[tl].center;
                let (pp, qp) = (finders[p].center, finders[q].center);
                let cross = (pp.x - t.x) * (qp.y - t.y) - (pp.y - t.y) * (qp.x - t.x);
                let (tr, bl) = if cross > 0.0 { (p, q) } else { (q, p) };
                let score = right_angle + (legs.ln()).abs() + (max_m / min_m - 1.0)
                    - 0.02 * (finders[a].count + finders[b].count + finders[c].count).min(30) as f32;
                out.push((
                    score,
                    Corners {
                        top_left: finders[tl],
                        top_right: finders[tr],
                        bottom_left: finders[bl],
                        used: [tl, tr, bl],
                    },
                ));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, c)| c).collect()
}

/// The length from `from` along the line to `to` until the third change of shade (a finder's dark middle, its light
/// ring, its dark ring: 3.5 modules), each way, together (7 modules); none if the line leaves the image first.
fn finder_width_along(img: &BitImage, from: Point, to: Point) -> Option<f32> {
    let one = |dir: f32| -> Option<f32> {
        let (dx, dy) = ((to.x - from.x) * dir, (to.y - from.y) * dir);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            return None;
        }
        let (sx, sy) = (dx / len, dy / len);
        let mut changes = 0;
        let mut dark = true;
        let mut t = 0.0f32;
        while t < len {
            let (x, y) = (from.x + sx * t, from.y + sy * t);
            if !inside(img, x as i32, y as i32) {
                return None;
            }
            let d = img.get(x as i32, y as i32);
            if d != dark {
                changes += 1;
                dark = d;
                if changes == 3 {
                    return Some(t);
                }
            }
            t += 0.5;
        }
        None
    };
    Some(one(1.0)? + one(-1.0)?)
}

/// The module size between two finders, measured along the line joining them; the finders' own where the line won't
/// tell.
fn module_between(img: &BitImage, a: &Finder, b: &Finder) -> f32 {
    let ab = finder_width_along(img, a.center, b.center);
    let ba = finder_width_along(img, b.center, a.center);
    match (ab, ba) {
        (Some(x), Some(y)) => (x + y) / 14.0,
        (Some(x), None) | (None, Some(x)) => x / 7.0,
        (None, None) => (a.module + b.module) / 2.0,
    }
}

/// The sides (in modules) a code at these corners could have, the likeliest first.
pub(crate) fn dimensions(img: &BitImage, c: &Corners) -> (f32, Vec<usize>) {
    let m1 = module_between(img, &c.top_left, &c.top_right);
    let m2 = module_between(img, &c.top_left, &c.bottom_left);
    let module = (m1 + m2) / 2.0;
    let across = c.top_left.center.distance(c.top_right.center) / m1;
    let down = c.top_left.center.distance(c.bottom_left.center) / m2;
    let estimate = ((across + down) / 2.0).round() as i32 + 7;
    // The nearest sides of a version (4v + 17: 1 more than a multiple of 4), the nearest first.
    let mut sides: Vec<i32> = (21..=177).step_by(4).collect();
    sides.sort_by_key(|&s| (s - estimate).abs());
    let sides = sides.into_iter().take(3).filter(|&s| (s - estimate).abs() <= 6).map(|s| s as usize).collect();
    (module, sides)
}

/// Looks for an alignment pattern (light, dark, light at one module each, both ways) within `radius` px of `around`;
/// its center.
fn find_alignment(img: &BitImage, around: Point, module: f32, radius: f32) -> Option<Point> {
    let (x0, x1) = ((around.x - radius).max(0.0) as i32, (around.x + radius).min(img.width as f32 - 1.0) as i32);
    let (y0, y1) = ((around.y - radius).max(0.0) as i32, (around.y + radius).min(img.height as f32 - 1.0) as i32);
    if x1 - x0 < (module * 3.0) as i32 || y1 - y0 < (module * 3.0) as i32 {
        return None;
    }
    let ok = |c: &[u32; 3]| {
        let tol = module / 1.6;
        c.iter().all(|&n| (n as f32 - module).abs() < tol)
    };
    let mut best: Option<(f32, Point)> = None;
    // From the middle row outwards.
    let mid = (y0 + y1) / 2;
    for k in 0..=(y1 - y0) {
        let y = if k % 2 == 0 { mid + k / 2 } else { mid - (k + 1) / 2 };
        if y < y0 || y > y1 {
            continue;
        }
        let mut c = [0u32; 3];
        let mut state = 0usize;
        // (light before dark: start once something light is seen)
        let mut x = x0;
        while x <= x1 && img.get(x, y) {
            x += 1;
        }
        while x <= x1 + 1 {
            let dark = x <= x1 && img.get(x, y);
            match (state, dark) {
                (0, false) | (1, true) | (2, false) => c[state] += 1,
                (0, true) | (1, false) => {
                    state += 1;
                    c[state] += 1;
                }
                (2, true) => {
                    if ok(&c) {
                        let cx = x as f32 - c[2] as f32 - c[1] as f32 / 2.0;
                        if let Some(cy) = alignment_vertical(img, cx as i32, y, module) {
                            let p = Point::new(cx, cy);
                            let d = p.distance(around);
                            if best.is_none_or(|(bd, _)| d < bd) {
                                best = Some((d, p));
                            }
                        }
                    }
                    c = [c[2], 1, 0];
                    state = 1;
                }
                _ => {}
            }
            x += 1;
        }
        if let Some((d, p)) = best
            && d < module * 2.0
        {
            return Some(p);
        }
    }
    best.map(|(_, p)| p)
}

/// An alignment pattern's middle down column `x` from row `y`: its center row.
fn alignment_vertical(img: &BitImage, x: i32, y: i32, module: f32) -> Option<f32> {
    if !img.get(x, y) {
        return None;
    }
    let max = (module * 2.0) as i32 + 1;
    let mut up = 0;
    while img.get(x, y - up - 1) && up < max {
        up += 1;
    }
    let mut up_light = 0;
    while !img.get(x, y - up - up_light - 1) && up_light < max && y - up - up_light > 0 {
        up_light += 1;
    }
    let mut down = 0;
    while img.get(x, y + down + 1) && down < max {
        down += 1;
    }
    let mut down_light = 0;
    while !img.get(x, y + down + down_light + 1)
        && down_light < max
        && ((y + down + down_light + 1) as usize) < img.height
    {
        down_light += 1;
    }
    let dark = (up + down + 1) as f32;
    let tol = module / 1.6;
    if (dark - module).abs() < tol && (up_light as f32 - module).abs() < tol && (down_light as f32 - module).abs() < tol
    {
        Some(y as f32 + (down - up) as f32 / 2.0)
    } else {
        None
    }
}

/// The mapping of a code of `dimension` modules at these corners (module coordinates to px), with its bottom right
/// alignment pattern where it has one, it is `aligned` and it is found.
pub(crate) fn mapping(img: &BitImage, c: &Corners, dimension: usize, module: f32, aligned: bool) -> Perspective {
    let (tl, tr, bl) = (c.top_left.center, c.top_right.center, c.bottom_left.center);
    let d = dimension as f32;
    let br = Point::new(tr.x - tl.x + bl.x, tr.y - tl.y + bl.y);
    let mut fourth = (Point::new(d - 3.5, d - 3.5), br);
    if aligned && dimension > 21 {
        let between = d - 7.0;
        let correction = 1.0 - 3.0 / between;
        let estimate = Point::new(tl.x + correction * (br.x - tl.x), tl.y + correction * (br.y - tl.y));
        for allowance in [4.0, 8.0, 16.0] {
            if let Some(p) = find_alignment(img, estimate, module, allowance * module) {
                fourth = (Point::new(d - 6.5, d - 6.5), p);
                break;
            }
        }
    }
    Perspective::quad_to_quad(
        [Point::new(3.5, 3.5), Point::new(d - 3.5, 3.5), fourth.0, Point::new(3.5, d - 3.5)],
        [tl, tr, fourth.1, bl],
    )
}

/// The code's modules as the image has them through `mapping` (each module's middle; outside the image: light), row by
/// row.
pub(crate) fn sample(img: &BitImage, mapping: &Perspective, dimension: usize) -> Vec<bool> {
    let mut out = Vec::with_capacity(dimension * dimension);
    for y in 0..dimension {
        for x in 0..dimension {
            let p = mapping.map(Point::new(x as f32 + 0.5, y as f32 + 0.5));
            out.push(p.x.is_finite() && p.y.is_finite() && img.get(p.x.floor() as i32, p.y.floor() as i32));
        }
    }
    out
}
