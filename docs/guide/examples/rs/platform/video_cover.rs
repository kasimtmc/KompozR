use kompoz::graphics::ImageBitmap;
use kompoz::media_player::{SeekMode, load_video_thumbnail};
use kompoz::prelude::*;

// A gallery's cover of a video: the key frame nearest its first second (that frame alone decoded: fast), fitted to
// 256 px with its shape kept, decoded on a background thread; a grey box until it comes, "No video" where none does.
#[kompozable]
pub fn VideoCover(uri: String, #[default(Modifier)] modifier: Modifier) {
    let mut cover = remember_keyed(uri.clone(), mutable_state_of(None::<ImageBitmap>));
    let mut missing = remember_keyed(uri.clone(), mutable_state_of(false));
    LaunchedEffect(uri.clone(), {
        cover =
            kompoz::named_args!(load_video_thumbnail(uri, 1_000, max_size = 256, seek_mode = SeekMode::CLOSEST_SYNC))
                .await;
        missing = cover.is_none();
    });
    match cover.clone() {
        Some(bitmap) => {
            BitmapImage(bitmap, Some("Cover".into()), modifier = modifier, content_scale = ContentScale::Crop)
        }
        None => Box(
            modifier = modifier.background(Color::LightGray),
            content = || {
                if missing {
                    Text("No video");
                }
            },
        ),
    }
}

// A seek bar's preview: exactly the frame at the time (decoded from the key frame before it).
pub async fn seek_preview(uri: String, position_ms: i64) -> Option<ImageBitmap> {
    kompoz::named_args!(load_video_thumbnail(uri, position_ms, max_size = 160)).await
}
