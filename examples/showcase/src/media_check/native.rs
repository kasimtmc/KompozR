//! (stage 17 V7) The native layer's check (`KOMPOZ_MEDIA_CHECK=native`): the bars clip in a video surface of the
//! `NativeLayer` type (the window's layer under its content: a Wayland subsurface, a Core Animation layer, a
//! DirectComposition visual, the page's `<video>`; X11's a child window over it), playing, with the app's own controls
//! — a green bar — drawn over its lower part and a translucent white band (half white) across its middle; (stage 18)
//! under it, the same clip in a square surface with `ContentScale.Crop` (its middle shown: the clip's sides cut by the
//! surface, no black bars); logged "kompoz: media check: native layer shown" with where the pictures, the band and the
//! bar are (window px), then held for `KOMPOZ_MEDIA_NATIVE_HOLD` seconds (5) for a tool to look at the screen from
//! outside (the bars under the window's hole, the band blended with them, the green bar over them), then "passed" and
//! the app quits.

use super::say;
use crate::Res;
use kompoz::media_player::VideoSurfaceType;
use kompoz::prelude::*;
use std::rc::Rc;

/// The controls' colour.
pub const CONTROLS: Color = Color::from_argb(0xFF00C000);
/// The translucent band's: half white (over the bars: each bar's colour halfway to white).
pub const BAND: Color = Color::from_argb(0x80FFFFFF);

#[kompozable]
pub fn MediaCheck() {
    let player = remember_video_player_state();
    let cropped = remember_video_player_state();
    LaunchedEffect((), {
        // (the bars clip in the container each platform's engine opens: AVFoundation and Media Foundation no MKV)
        let uri = Res::get_uri(format!("files/video/ornek-1.{}", crate::clip_extension));
        player.open_uri(uri.as_str());
        cropped.open_uri(uri.as_str());
        let start = kompoz::runtime::clock::Instant::now();
        let playing = |p: &Rc<dyn VideoPlayerState>| p.has_media() && p.is_playing();
        let failed = |p: &Rc<dyn VideoPlayerState>| p.error().is_some();
        while !(playing(&player) && playing(&cropped))
            && !failed(&player)
            && !failed(&cropped)
            && start.elapsed().as_secs() < 20
        {
            kompoz::coroutines::delay_ms(50).await;
        }
        if !(playing(&player) && playing(&cropped)) {
            say(&format!("FAILED: the bars don't play ({:?}, {:?})", player.error(), cropped.error()));
            exit_application();
            return;
        }
        player.set_repeat_mode(kompoz::media_engine::RepeatMode::ONE);
        cropped.set_repeat_mode(kompoz::media_engine::RepeatMode::ONE);
        kompoz::coroutines::delay_ms(1500).await;
        say("native layer shown: the picture at 0,0 640x360 (window px), the translucent band at 0,120 640x60, the \
             controls at 0,300 640x60; Crop: the picture's middle (640x360 cut to 360x360) at 0,380 360x360");
        let hold = kompoz::runtime::environment::var("KOMPOZ_MEDIA_NATIVE_HOLD")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(5);
        kompoz::coroutines::delay_ms(hold * 1000).await;
        say("passed");
        exit_application();
    });
    let density = LocalDensity.current();
    let px = move |v: f32| (v / density.density).dp();
    Box(
        modifier = Modifier.size_wh(px(640.0), px(740.0)),
        content = {
            Box(
                modifier = Modifier.size_wh(px(640.0), px(360.0)),
                content = {
                    VideoPlayerSurface(
                        player.clone(),
                        modifier = Modifier.fill_max_size(),
                        content_scale = ContentScale::FillBounds,
                        surface_type = VideoSurfaceType::NativeLayer,
                        overlay = {
                            Box(
                                modifier = Modifier.fill_max_size(),
                                content = {
                                    Box(modifier = Modifier
                                        .align(Alignment::TopStart)
                                        .offset(0.dp(), px(120.0))
                                        .fill_max_width()
                                        .height(px(60.0))
                                        .background(BAND));
                                    Box(modifier = Modifier
                                        .align(Alignment::BottomStart)
                                        .fill_max_width()
                                        .height(px(60.0))
                                        .background(CONTROLS));
                                },
                            );
                        },
                    );
                },
            );
            Box(
                modifier = Modifier.offset(0.dp(), px(380.0)).size_wh(px(360.0), px(360.0)),
                content = {
                    VideoPlayerSurface(
                        cropped.clone(),
                        modifier = Modifier.fill_max_size(),
                        content_scale = ContentScale::Crop,
                        surface_type = VideoSurfaceType::NativeLayer,
                    );
                },
            );
        },
    );
}
