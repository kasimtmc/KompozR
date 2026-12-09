use kompoz::prelude::*;

// One photo, looked at: an Ultra HDR one as bright as the display shows it, a Display P3 one in all its colors.
#[kompozable]
pub fn ViewedPhoto(uri: String, #[default(Modifier)] modifier: Modifier) {
    AsyncImage(
        ImageRequest::Builder(&LocalPlatformContext.current()).data(uri).allow_hdr(true).build(),
        "Photo".to_string(),
        modifier = modifier.window_color_mode(ActivityInfo::COLOR_MODE_WIDE_COLOR_GAMUT),
        content_scale = ContentScale::Fit,
    );
}
