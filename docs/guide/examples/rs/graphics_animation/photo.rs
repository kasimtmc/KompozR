use kompoz::prelude::*;

// A camera's photo in a gallery: a JPEG much bigger than its place, scaled down as it is decoded.
#[kompozable]
pub fn GalleryPhoto(uri: String, #[default(Modifier)] modifier: Modifier) {
    AsyncImage(
        ImageRequest::Builder(&LocalPlatformContext.current()).data(uri).allow_jpeg_dct_scaling(true).build(),
        "Photo".to_string(),
        modifier = modifier,
        content_scale = ContentScale::Crop,
    );
}
