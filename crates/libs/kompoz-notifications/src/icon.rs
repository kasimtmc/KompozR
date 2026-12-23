//! (stage 20) A notification's pictures as the platforms take them: its own (`Notification::large_icon`) and the
//! app's icon (its own, else its window's, else its tray icon's: `kompoz_platform_sys::system::app_icon`), as straight RGBA pixels made no
//! bigger than a notification shows them, as a PNG file's bytes (Windows' toasts, macOS's attachments, the portal's
//! `bytes` icon) and as a `data:` URL (the web's). Plain Rust, tested on every host.

// (each platform takes what it needs of it: Linux the pixels and the PNG, Windows and macOS the files, Android the
// ARGB, the web the data URL)
#![allow(dead_code)]

use kompoz_graphics::ImageBitmap;

/// How big a notification's picture is sent at most, each way (the servers draw it at 48 to 128 pixels).
pub const MAX_SIZE: i32 = 256;

/// A picture's pixels: straight RGBA, 8 bits a channel, the top row first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pixels {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

impl Pixels {
    /// `width` x `height` of `rgba` (none: no pixels, or too few).
    pub fn new(width: i32, height: i32, rgba: &[u8]) -> Option<Pixels> {
        let n = (width.max(0) as usize).checked_mul(height.max(0) as usize)?.checked_mul(4)?;
        (width > 0 && height > 0 && rgba.len() >= n).then(|| Pixels { width, height, rgba: rgba[..n].to_vec() })
    }

    /// A bitmap's (its pixels read: on the thread that shows the notification), at most [`MAX_SIZE`] each way.
    pub fn of_bitmap(bitmap: &ImageBitmap) -> Option<Pixels> {
        Pixels::new(bitmap.width(), bitmap.height(), &bitmap.pixels()).map(|p| p.fit(MAX_SIZE))
    }

    /// The app's icon (its own, else its window's, else its tray icon's), if it has one.
    pub fn app_icon() -> Option<Pixels> {
        let icon = kompoz_platform_sys::system::app_icon()?;
        Pixels::new(icon.width, icon.height, &icon.rgba).map(|p| p.fit(MAX_SIZE))
    }

    /// Made no bigger than `max` each way (its aspect kept): each pixel the average of those it covers, weighed by
    /// their alpha (a clear pixel's color doesn't bleed into its neighbours).
    pub fn fit(self, max: i32) -> Pixels {
        let max = max.max(1);
        if self.width <= max && self.height <= max {
            return self;
        }
        let scale = max as f64 / self.width.max(self.height) as f64;
        let w = ((self.width as f64 * scale).round() as i32).clamp(1, max);
        let h = ((self.height as f64 * scale).round() as i32).clamp(1, max);
        let (sw, sh) = (self.width as usize, self.height as usize);
        let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h as usize {
            let (y0, y1) = (y * sh / h as usize, ((y + 1) * sh).div_ceil(h as usize).min(sh));
            for x in 0..w as usize {
                let (x0, x1) = (x * sw / w as usize, ((x + 1) * sw).div_ceil(w as usize).min(sw));
                let mut sum = [0u64; 4];
                for sy in y0..y1.max(y0 + 1) {
                    for sx in x0..x1.max(x0 + 1) {
                        let p = &self.rgba[(sy * sw + sx) * 4..][..4];
                        let a = p[3] as u64;
                        sum[0] += p[0] as u64 * a;
                        sum[1] += p[1] as u64 * a;
                        sum[2] += p[2] as u64 * a;
                        sum[3] += a;
                    }
                }
                let count = ((y1.max(y0 + 1) - y0) * (x1.max(x0 + 1) - x0)) as u64;
                if sum[3] == 0 {
                    rgba.extend([0, 0, 0, 0]);
                } else {
                    let c = |s: u64| ((s + sum[3] / 2) / sum[3]) as u8;
                    rgba.extend([c(sum[0]), c(sum[1]), c(sum[2]), ((sum[3] + count / 2) / count) as u8]);
                }
            }
        }
        Pixels { width: w, height: h, rgba }
    }

    /// As Android's `Bitmap.createBitmap(colors, …)` takes them: an ARGB `int` a pixel.
    pub fn argb(&self) -> Vec<i32> {
        self.rgba.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| i32::from_be_bytes([a, r, g, b])).collect()
    }

    /// A PNG file of it (8-bit RGBA, its image data in stored deflate blocks: no compression, read by every decoder).
    pub fn png(&self) -> Vec<u8> {
        let row = self.width as usize * 4;
        let mut raw = Vec::with_capacity((row + 1) * self.height as usize);
        for line in self.rgba.chunks_exact(row) {
            raw.push(0); // (filter: none)
            raw.extend_from_slice(line);
        }
        let mut zlib = vec![0x78, 0x01];
        let mut blocks = raw.chunks(0xFFFF).peekable();
        if blocks.peek().is_none() {
            zlib.extend([1, 0, 0, 0xFF, 0xFF]);
        }
        while let Some(block) = blocks.next() {
            let len = block.len() as u16;
            zlib.push(blocks.peek().is_none() as u8);
            zlib.extend(len.to_le_bytes());
            zlib.extend((!len).to_le_bytes());
            zlib.extend_from_slice(block);
        }
        zlib.extend(adler32(&raw).to_be_bytes());
        let mut header = Vec::with_capacity(13);
        header.extend((self.width as u32).to_be_bytes());
        header.extend((self.height as u32).to_be_bytes());
        header.extend([8, 6, 0, 0, 0]); // (8 bits, RGBA, deflate, adaptive filters, not interlaced)
        let mut png = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
        for (kind, data) in [(b"IHDR", &header[..]), (b"IDAT", &zlib[..]), (b"IEND", &[][..])] {
            png.extend((data.len() as u32).to_be_bytes());
            let start = png.len();
            png.extend_from_slice(kind);
            png.extend_from_slice(data);
            let crc = crc32(&png[start..]);
            png.extend(crc.to_be_bytes());
        }
        png
    }

    /// A `data:image/png;base64,…` URL of it.
    pub fn data_url(&self) -> String {
        format!("data:image/png;base64,{}", base64(&self.png()))
    }
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += byte as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n =
            (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A file of the app's cache directory holding `png` (`notifications/<name>.png`), written where it isn't yet (or
/// changed): its path (none where there is no cache directory or it can't be written). Windows' toasts and macOS's
/// attachments take a picture by its file.
#[cfg(any(windows, target_os = "macos"))]
pub fn cached_file(name: &str, png: &[u8]) -> Option<std::path::PathBuf> {
    let app = kompoz_platform_sys::system::app_name();
    let directory = kompoz_platform_sys::system::app_cache_directory(&app)?.join("notifications");
    std::fs::create_dir_all(&directory).ok()?;
    let path = directory.join(format!("{name}.png"));
    if std::fs::read(&path).ok().as_deref() != Some(png) {
        std::fs::write(&path, png).ok()?;
    }
    Some(path)
}

/// A name for a picture's file that changes with its pixels (FNV-1a of them, in hexadecimal).
pub fn content_name(pixels: &Pixels) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in pixels.width.to_le_bytes().iter().chain(&pixels.height.to_le_bytes()).chain(&pixels.rgba) {
        hash = (hash ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_made_small_its_clear_pixels_not_bleeding() {
        // 4 x 2: a red and a clear green half of each 2 x 2.
        let mut rgba = Vec::new();
        for _ in 0..2 {
            rgba.extend([255, 0, 0, 255, 0, 255, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255]);
        }
        let p = Pixels::new(4, 2, &rgba).unwrap().fit(2);
        assert_eq!((p.width, p.height), (2, 1));
        // (the clear green pixels give alpha, not color)
        assert_eq!(p.rgba, [255, 0, 0, 128, 0, 0, 255, 255]);
        assert_eq!(Pixels::new(2, 2, &[0; 15]), None);
        assert_eq!(Pixels::new(1, 1, &[1, 2, 3, 4]).unwrap().argb(), [0x04010203]);
        let tall = Pixels::new(1, 600, &[9; 2400]).unwrap().fit(MAX_SIZE);
        assert_eq!((tall.width, tall.height), (1, 256));
    }

    #[test]
    fn a_png_of_the_pixels() {
        let p = Pixels::new(2, 1, &[255, 0, 0, 255, 0, 0, 255, 128]).unwrap();
        let png = p.png();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        // (the IHDR chunk's CRC, as any PNG writer's: 2 x 1, 8 bits, RGBA)
        assert_eq!(&png[29..33], &crc32(&png[12..29]).to_be_bytes());
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert!(png.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]));
        // The image data: zlib, one stored block of the filtered rows, its Adler-32.
        let idat = &png[33 + 8..];
        assert_eq!(&idat[..7], &[0x78, 0x01, 1, 9, 0, 0xF6, 0xFF]);
        assert_eq!(&idat[7..16], &[0, 255, 0, 0, 255, 0, 0, 255, 128]);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert!(p.data_url().starts_with("data:image/png;base64,iVBORw0KGgo"));
        assert_ne!(content_name(&p), content_name(&Pixels::new(1, 2, &p.rgba).unwrap()));
    }
}
