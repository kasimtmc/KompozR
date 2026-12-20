//! (stage 20 WP4c) An icon's picture fitted to a size of the system's: a window's icon (Windows' small and big ones), a
//! tray icon's (kompoz-tray's, through `kompoz_platform::backend::fit_image`).

use super::TrayImage;

/// The picture of `images` for an icon of `size` by `size` pixels: one of that size as it is, else the smallest
/// larger one (else the largest) scaled to it — each pixel the average of what it covers, by its alpha (no dark
/// fringes) —; none without pictures.
pub fn fit_image(images: &[TrayImage], size: i32) -> Option<TrayImage> {
    let usable = |i: &&TrayImage| i.width > 0 && i.height > 0 && i.rgba.len() >= (i.width * i.height * 4) as usize;
    let images: Vec<&TrayImage> = images.iter().filter(usable).collect();
    if size <= 0 || images.is_empty() {
        return None;
    }
    if let Some(exact) = images.iter().find(|i| i.width == size && i.height == size) {
        return Some((*exact).clone());
    }
    let source = images
        .iter()
        .filter(|i| i.width >= size && i.height >= size)
        .min_by_key(|i| i.width * i.height)
        .or_else(|| images.iter().max_by_key(|i| i.width * i.height))?;
    Some(scaled(source, size, size))
}

/// `image` scaled to `width` by `height` by area: each pixel the average of the source's it covers (their parts),
/// colors weighted by their alpha.
pub fn scaled(image: &TrayImage, width: i32, height: i32) -> TrayImage {
    let (sw, sh) = (image.width as f64, image.height as f64);
    let (kx, ky) = (sw / width as f64, sh / height as f64);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for dy in 0..height {
        let (y0, y1) = (dy as f64 * ky, (dy + 1) as f64 * ky);
        for dx in 0..width {
            let (x0, x1) = (dx as f64 * kx, (dx + 1) as f64 * kx);
            let (mut weight, mut alpha, mut color) = (0.0, 0.0, [0.0f64; 3]);
            let mut sy = y0.floor() as i32;
            while (sy as f64) < y1 && sy < image.height {
                let wy = (y1.min(sy as f64 + 1.0) - y0.max(sy as f64)).max(0.0);
                let mut sx = x0.floor() as i32;
                while (sx as f64) < x1 && sx < image.width {
                    let wx = (x1.min(sx as f64 + 1.0) - x0.max(sx as f64)).max(0.0);
                    let w = wx * wy;
                    let p = &image.rgba[((sy * image.width + sx) * 4) as usize..][..4];
                    let a = p[3] as f64 * w;
                    weight += w;
                    alpha += a;
                    for (c, v) in color.iter_mut().zip(p) {
                        *c += *v as f64 * a;
                    }
                    sx += 1;
                }
                sy += 1;
            }
            let channel = |v: f64| v.round().clamp(0.0, 255.0) as u8;
            if alpha > 0.0 {
                rgba.extend(color.iter().map(|c| channel(c / alpha)));
            } else {
                rgba.extend([0, 0, 0]);
            }
            rgba.push(channel(if weight > 0.0 { alpha / weight } else { 0.0 }));
        }
    }
    TrayImage { width, height, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_fit_the_taskbars_size() {
        let solid = |size: i32, rgba: [u8; 4]| TrayImage {
            width: size,
            height: size,
            rgba: rgba.repeat((size * size) as usize),
        };
        let images = [solid(16, [255, 0, 0, 255]), solid(24, [0, 255, 0, 255]), solid(32, [0, 0, 255, 255])];
        assert_eq!(fit_image(&images, 24).unwrap(), images[1], "the size there as it is");
        let twenty = fit_image(&images, 20).unwrap();
        assert_eq!((twenty.width, &twenty.rgba[..4]), (20, &[0, 255, 0, 255][..]), "the next larger, scaled");
        let large = fit_image(&images, 40).unwrap();
        assert_eq!((large.width, &large.rgba[..4]), (40, &[0, 0, 255, 255][..]), "the largest, scaled up");
        assert_eq!(fit_image(&[], 16), None);
        // Averages weighted by alpha: a transparent pixel's color doesn't darken its opaque neighbour.
        let half = TrayImage { width: 2, height: 1, rgba: vec![255, 255, 255, 255, 0, 0, 0, 0] };
        assert_eq!(scaled(&half, 1, 1).rgba, [255, 255, 255, 128]);
    }
}
