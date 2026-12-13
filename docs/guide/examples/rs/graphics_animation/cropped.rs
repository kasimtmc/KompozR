use kompoz::graphics::colorspace::ColorSpaces;
use kompoz::graphics::*;
use kompoz::ui::draw::{Canvas, Paint};

// A part of a photo written as a JPEG: an Ultra HDR one stays one, its gain map (a smaller picture of its own,
// stretched over the photo) cropped the same, and a photo in colors of its own (a phone's, Display P3) is written in
// them, with its profile.
pub fn cropped(photo_file: &[u8], left: f32, top: f32, width: f32, height: f32) -> Option<Vec<u8>> {
    let size = ImageRequestSize::original().with_allow_hdr(true);
    let photo = decode_image_oriented(photo_file, size, ExifOrientationPolicy::RespectAll)?;
    let part = |of: &ImageBitmap| {
        let x = of.width() as f32 / photo.width() as f32;
        let y = of.height() as f32 / photo.height() as f32;
        let (w, h) = ((width * x) as i32, (height * y) as i32);
        let part = ImageBitmap::new(w, h, ImageBitmapConfig::Argb8888, true, &ColorSpaces::Srgb);
        Canvas::from_image(&part).draw_image(of, Offset::new(-left * x, -top * y), &Paint::default());
        part
    };
    let gainmap = photo.gainmap().map(|map| {
        let contents = part(&map.gainmap_contents);
        map.with_gainmap_contents(contents)
    });
    let exif = read_exif(photo_file).and_then(|exif| exif_with_orientation(&exif, ExifOrientation::NORMAL));
    let options = JpegOptions::new(92).with_exif(exif).with_icc_profile(read_icc_profile(photo_file));
    part(&photo).encode_jpeg(&options.with_gainmap(gainmap))
}
