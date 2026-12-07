use kompoz::graphics::colorspace::ColorSpaces;
use kompoz::graphics::*;
use kompoz::ui::draw::{Canvas, Paint};

// A photo at its full size with a frame round it, written as a JPEG with the photo's EXIF metadata (marked
// upright: its pixels were turned as it said). A bitmap bigger than the GPU's textures is drawn in tiles.
pub fn framed(photo_file: &[u8], border: i32) -> Option<Vec<u8>> {
    let photo = decode_image_oriented(photo_file, ImageRequestSize::original(), ExifOrientationPolicy::RespectAll)?;
    let (width, height) = (photo.width() + 2 * border, photo.height() + 2 * border);
    let framed = ImageBitmap::new(width, height, ImageBitmapConfig::Argb8888, true, &ColorSpaces::Srgb);
    {
        let mut canvas = Canvas::from_image(&framed);
        let all = Rect::new(0.0, 0.0, width as f32, height as f32);
        canvas.draw_rect(all, &Paint { color: Color::White, ..Paint::default() });
        canvas.draw_image(&photo, Offset::new(border as f32, border as f32), &Paint::default());
    }
    let exif = read_exif(photo_file).and_then(|exif| exif_with_orientation(&exif, ExifOrientation::NORMAL));
    framed.encode_jpeg(&JpegOptions::new(92).with_exif(exif))
}
