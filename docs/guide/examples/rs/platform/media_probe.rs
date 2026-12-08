use kompoz::media_engine::{DynamicRange, probe_media};
use kompoz::prelude::*;
use kompoz::runtime::kt::KtMap;

// What a gallery says of a video: its size as shown, its length, its HDR. Nothing is played or decoded for it.
pub async fn describe_video(uri: String) -> String {
    let Some(media) = probe_media(uri).await else { return "Not a media file".into() };
    let Some(video) = media.video else { return "Sound only".into() };
    let seconds = media.duration_ms.unwrap_or(0) / 1000;
    let light = match video.dynamic_range {
        DynamicRange::DolbyVision { profile, .. } => format!("Dolby Vision {profile}"),
        DynamicRange::Hdr10Plus => "HDR10+".into(),
        DynamicRange::Hdr10 => "HDR10".into(),
        DynamicRange::Hlg => "HLG".into(),
        DynamicRange::Sdr => "SDR".into(),
    };
    format!("{} × {}, {seconds} s, {light}", video.width, video.height)
}

#[kompozable]
pub fn VideoCaption(uri: String) {
    let caption = remember_keyed(uri.clone(), || mutable_state_of("…".to_string()));
    let (c, u) = (caption.clone(), uri.clone());
    LaunchedEffect(uri, async move { c.set(describe_video(u).await) });
    Text(caption.get());
}

// The same of a URL that wants a header.
pub async fn is_hdr_online(url: String, token: String) -> bool {
    let headers: KtMap<String, String> =
        [("Authorization".to_string(), format!("Bearer {token}"))].into_iter().collect();
    let media = kompoz::named_args!(probe_media(url, headers = headers)).await;
    media.and_then(|m| m.video).is_some_and(|v| v.dynamic_range.is_hdr())
}
