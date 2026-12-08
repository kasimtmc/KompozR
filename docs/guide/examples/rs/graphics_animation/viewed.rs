use kompoz::prelude::*;

// One photo, looked at: an Ultra HDR one as bright as the display shows it.
#[kompozable]
pub fn ViewedPhoto(uri: String, #[default(Modifier)] modifier: Modifier) {
    AsyncImage(
        ImageRequest::Builder(&LocalPlatformContext.current()).data(uri).allow_hdr(true).build(),
        "Photo".to_string(),
        modifier = modifier,
        content_scale = ContentScale::Fit,
    );
}
