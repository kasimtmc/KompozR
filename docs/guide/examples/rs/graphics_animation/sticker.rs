use kompoz::prelude::*;
use std::rc::Rc;

// An animated sticker (a GIF or a WebP) played twice, then told of; where `still`, its first frame alone.
#[kompozable]
pub fn Sticker(uri: String, still: bool, on_played: Rc<dyn Fn()>, #[default(Modifier)] modifier: Modifier) {
    AsyncImage(
        ImageRequest::Builder(&LocalPlatformContext.current())
            .data(uri)
            .allow_animation(!still)
            .repeat_count(1)
            .on_animation_end(move || on_played())
            .build(),
        "Sticker".to_string(),
        modifier = modifier,
    );
}
