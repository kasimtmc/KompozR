use kompoz::graphics::*;

// A file's "Resolution" row in its details: the picture's size as shown (a camera's portrait photo, stored on its
// side, turned by its EXIF orientation), read from the file's header alone, nothing decoded. None for what isn't an
// image.
pub fn resolution(path: &str) -> Option<String> {
    let size = image_size(path)?;
    Some(format!("{} × {}", size.width, size.height))
}
