//! The encoder's codes drawn into pictures as a camera would see them — turned, tilted in perspective, shaded unevenly,
//! noisy, blurred, light on dark, several at once — and read back by the decoder.

use kompoz_qr::{QrCode, QrErrorCorrection, decode_qr_codes_luminance};

/// A projective mapping of the unit square's corners to `q`'s (Heckbert's), and its use.
struct Homography([[f64; 3]; 3]);

impl Homography {
    fn square_to_quad(q: [(f64, f64); 4]) -> Homography {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q;
        let (dx3, dy3) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
        let (dx1, dx2, dy1, dy2) = (x1 - x2, x3 - x2, y1 - y2, y3 - y2);
        let den = dx1 * dy2 - dx2 * dy1;
        let a13 = (dx3 * dy2 - dx2 * dy3) / den;
        let a23 = (dx1 * dy3 - dx3 * dy1) / den;
        Homography([
            [x1 - x0 + a13 * x1, y1 - y0 + a13 * y1, a13],
            [x3 - x0 + a23 * x3, y3 - y0 + a23 * y3, a23],
            [x0, y0, 1.0],
        ])
    }

    fn inverse(&self) -> Homography {
        let m = &self.0;
        let c = |r0: usize, c0: usize, r1: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
        Homography([
            [c(1, 1, 2, 2), -c(0, 1, 2, 2), c(0, 1, 1, 2)],
            [-c(1, 0, 2, 2), c(0, 0, 2, 2), -c(0, 0, 1, 2)],
            [c(1, 0, 2, 1), -c(0, 0, 2, 1), c(0, 0, 1, 1)],
        ])
    }

    fn map(&self, u: f64, v: f64) -> (f64, f64) {
        let m = &self.0;
        let w = m[0][2] * u + m[1][2] * v + m[2][2];
        ((m[0][0] * u + m[1][0] * v + m[2][0]) / w, (m[0][1] * u + m[1][1] * v + m[2][1]) / w)
    }
}

/// A small deterministic noise source.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// A picture `w` × `h` (luminance) of a light page with each code drawn where its quad says (its corners with a quiet
/// zone of 4 modules: top left, top right, bottom right, bottom left), 3×3 supersampled, then shaded, noised.
struct Scene {
    w: usize,
    h: usize,
    codes: Vec<(QrCode, [(f64, f64); 4])>,
    shade: f64,
    noise: f64,
    inverted: bool,
}

impl Scene {
    fn render(&self) -> Vec<u8> {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let maps: Vec<(Homography, usize)> = self
            .codes
            .iter()
            .map(|(code, quad)| (Homography::square_to_quad(*quad).inverse(), code.size() + 8))
            .collect();
        let mut out = vec![0u8; self.w * self.h];
        for y in 0..self.h {
            for x in 0..self.w {
                let mut dark = 0;
                for sy in 0..3 {
                    for sx in 0..3 {
                        let (px, py) = (x as f64 + (sx as f64 + 0.5) / 3.0, y as f64 + (sy as f64 + 0.5) / 3.0);
                        let hit = self.codes.iter().zip(&maps).any(|((code, _), (inv, side))| {
                            let (u, v) = inv.map(px, py);
                            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                                return false;
                            }
                            let (mx, my) = ((u * *side as f64) as i64 - 4, (v * *side as f64) as i64 - 4);
                            mx >= 0 && my >= 0 && code.get(mx as usize, my as usize)
                        });
                        dark += hit as u32;
                    }
                }
                let coverage = dark as f64 / 9.0;
                let coverage = if self.inverted { 1.0 - coverage } else { coverage };
                // Light 220 to dark 40, a shadow across the picture, noise.
                let shadow = 1.0 - self.shade * x as f64 / self.w as f64;
                let l = (220.0 - 180.0 * coverage) * shadow + (rng.next() - 0.5) * 2.0 * self.noise;
                out[y * self.w + x] = l.clamp(0.0, 255.0) as u8;
            }
        }
        out
    }
}

fn read(scene: &Scene) -> Vec<String> {
    let lum = scene.render();
    decode_qr_codes_luminance(scene.w, scene.h, scene.w, &lum).into_iter().map(|r| r.text).collect()
}

fn square(x: f64, y: f64, side: f64, degrees: f64) -> [(f64, f64); 4] {
    let (s, c) = degrees.to_radians().sin_cos();
    let h = side / 2.0;
    let (cx, cy) = (x + h, y + h);
    [(-h, -h), (h, -h), (h, h), (-h, h)].map(|(dx, dy)| (cx + dx * c - dy * s, cy + dx * s + dy * c))
}

#[test]
fn straight_codes_of_many_versions() {
    for (text, ecl) in [
        ("01234567", QrErrorCorrection::M),
        ("HELLO WORLD", QrErrorCorrection::Q),
        ("https://kompozr.dev/airlink/pair?id=7f3e9a&key=Zm9vYmFyYmF6", QrErrorCorrection::M),
        ("Çok güzel bir gün — 日本語 🙂", QrErrorCorrection::L),
    ] {
        let code = QrCode::encode_text(text, ecl).unwrap();
        let side = (code.size() + 8) as f64 * 4.0;
        let scene = Scene {
            w: side as usize + 40,
            h: side as usize + 40,
            codes: vec![(code, square(20.0, 20.0, side, 0.0))],
            shade: 0.0,
            noise: 0.0,
            inverted: false,
        };
        assert_eq!(read(&scene), [text]);
    }
}

#[test]
fn a_large_version_with_alignment_patterns() {
    let text: String = (0..900).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
    let code = QrCode::encode_text(&text, QrErrorCorrection::L).unwrap();
    assert!(code.version() >= 20, "{}", code.version());
    let side = (code.size() + 8) as f64 * 3.0;
    let scene = Scene {
        w: side as usize + 20,
        h: side as usize + 20,
        codes: vec![(code, square(10.0, 10.0, side, 3.0))],
        shade: 0.2,
        noise: 10.0,
        inverted: false,
    };
    assert_eq!(read(&scene), [text]);
}

#[test]
fn turned_codes() {
    let code = QrCode::encode_text("kompozr turns", QrErrorCorrection::M).unwrap();
    let side = (code.size() + 8) as f64 * 5.0;
    for degrees in [0.0, 17.0, 45.0, 90.0, 133.0, 180.0, 241.0, 300.0] {
        let scene = Scene {
            w: 260,
            h: 260,
            codes: vec![(code.clone(), square(130.0 - side / 2.0, 130.0 - side / 2.0, side, degrees))],
            shade: 0.0,
            noise: 0.0,
            inverted: false,
        };
        assert_eq!(read(&scene), ["kompozr turns"], "{degrees}°");
    }
}

#[test]
fn perspective_shadow_and_noise() {
    let code = QrCode::encode_text("https://example.com/a/b/c?d=e", QrErrorCorrection::Q).unwrap();
    let quad = [(60.0, 50.0), (330.0, 80.0), (310.0, 330.0), (80.0, 300.0)];
    let scene = Scene { w: 400, h: 380, codes: vec![(code, quad)], shade: 0.45, noise: 25.0, inverted: false };
    assert_eq!(read(&scene), ["https://example.com/a/b/c?d=e"]);
}

#[test]
fn light_on_dark() {
    let code = QrCode::encode_text("inverted", QrErrorCorrection::M).unwrap();
    let side = (code.size() + 8) as f64 * 4.0;
    let scene = Scene {
        w: side as usize + 40,
        h: side as usize + 40,
        codes: vec![(code, square(20.0, 20.0, side, 0.0))],
        shade: 0.0,
        noise: 5.0,
        inverted: true,
    };
    assert_eq!(read(&scene), ["inverted"]);
}

#[test]
fn several_codes_in_one_picture() {
    let a = QrCode::encode_text("first", QrErrorCorrection::M).unwrap();
    let b = QrCode::encode_text("second code", QrErrorCorrection::H).unwrap();
    let scene = Scene {
        w: 520,
        h: 260,
        codes: vec![(a, square(20.0, 30.0, 200.0, 0.0)), (b, square(280.0, 20.0, 220.0, 10.0))],
        shade: 0.0,
        noise: 5.0,
        inverted: false,
    };
    let mut found = read(&scene);
    found.sort();
    assert_eq!(found, ["first", "second code"]);
}

#[test]
fn nothing_in_a_picture_without_codes() {
    let mut rng = Rng(7);
    let lum: Vec<u8> = (0..320 * 240).map(|_| (rng.next() * 255.0) as u8).collect();
    assert!(decode_qr_codes_luminance(320, 240, 320, &lum).is_empty());
    assert!(decode_qr_codes_luminance(0, 0, 0, &[]).is_empty());
}
