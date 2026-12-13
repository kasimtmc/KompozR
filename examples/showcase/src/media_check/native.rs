//! (stage 17 V7) The native layer's check (`KOMPOZ_MEDIA_CHECK=native`): the bars clip in a video surface of the
//! `NativeLayer` type (the window's layer under its content: a Wayland subsurface, a Core Animation layer, a
//! DirectComposition visual, the page's `<video>`; X11's a child window over it), playing, with the app's own controls
//! — a green bar — drawn over its lower part and a translucent white band (half white) across its middle; (stage 18)
//! the surface as wide as the window and 4:3 with `ContentScale.FillBounds` (the 16:9 clip stretched to it, not
//! letterboxed), and under it the same clip in a square surface with `ContentScale.Crop` (its middle shown: the
//! clip's sides cut by the surface, no black bars). Logged "kompoz: media check: native layer shown" with where the
//! surfaces, the pictures in them, the band and the bar were laid out (window px), and "native layout: …" with the
//! same for a tool (`scripts/check-native-layer.py --layout`: the screen's pixels checked against them, each bar where
//! the picture puts it); then held for `KOMPOZ_MEDIA_NATIVE_HOLD` seconds (5) for a tool to look at the screen from
//! outside (the bars under the window's hole, the band blended with them, the green bar over them), then "passed" and
//! the app quits. (stage 18) `KOMPOZ_MEDIA_NATIVE_CLIP`: another clip (a file's path) in both surfaces instead of the
//! bars — an HDR fixture of kompoz-platform's tests/media, its quadrants checked on the screen by the tool's
//! `--quadrants`.

use super::say;
use crate::Res;
use kompoz::graphics::Size;
use kompoz::media_player::VideoSurfaceType;
use kompoz::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// The controls' colour.
pub const CONTROLS: Color = Color::from_argb(0xFF00C000);
/// The translucent band's: half white (over the bars: each bar's colour halfway to white).
pub const BAND: Color = Color::from_argb(0x80FFFFFF);

/// A rect as laid out (window px: left, top, width, height), none before it is.
type Placed = Rc<Cell<Option<[f32; 4]>>>;

/// `modifier` telling `placed` where it is in the window.
fn placed_by(modifier: Modifier, placed: &Placed) -> Modifier {
    let placed = placed.clone();
    modifier.on_globally_positioned(move |c| {
        let b = c.bounds_in_window();
        placed.set(Some([b.left, b.top, b.right - b.left, b.bottom - b.top]));
    })
}

/// The picture of a `video` (its size as shown) in `surface` with `scale`, centred as the surface lays it out (past
/// the surface where it goes past it).
fn picture_in(surface: [f32; 4], video: (i32, i32), scale: ContentScale) -> [f32; 4] {
    let (vw, vh) = (video.0.max(1) as f32, video.1.max(1) as f32);
    let factor = scale.compute_scale_factor(Size::new(vw, vh), Size::new(surface[2], surface[3]));
    let (w, h) = ((vw * factor.scale_x).round(), (vh * factor.scale_y).round());
    [surface[0] + ((surface[2] - w) / 2.0).round(), surface[1] + ((surface[3] - h) / 2.0).round(), w, h]
}

/// A rect as the logs write it: `x,y,w,h`.
fn written(r: [f32; 4]) -> String {
    format!("{},{},{},{}", r[0].round(), r[1].round(), r[2].round(), r[3].round())
}

#[kompozable]
pub fn MediaCheck() {
    let player = remember_video_player_state();
    let cropped = remember_video_player_state();
    let fill: Placed = remember(|| Rc::new(Cell::new(None)));
    let crop: Placed = remember(|| Rc::new(Cell::new(None)));
    let band: Placed = remember(|| Rc::new(Cell::new(None)));
    let controls: Placed = remember(|| Rc::new(Cell::new(None)));
    LaunchedEffect((), {
        // (the bars clip in the container each platform's engine opens: AVFoundation and Media Foundation no MKV)
        let uri = kompoz::runtime::environment::var("KOMPOZ_MEDIA_NATIVE_CLIP")
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| Res::get_uri(format!("files/video/ornek-1.{}", crate::clip_extension())));
        say(&format!("native layer: the clip {uri}"));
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
        let video = (player.playback().video_width(), player.playback().video_height());
        let (Some(fill), Some(crop), Some(band), Some(controls)) = (fill.get(), crop.get(), band.get(), controls.get())
        else {
            say("FAILED: the surfaces weren't laid out");
            exit_application();
            return;
        };
        if fill[2] < 1.0 || crop[2] < 1.0 || video.0 <= 0 || video.1 <= 0 {
            say(&format!("FAILED: nothing to show (the surfaces {fill:?} and {crop:?}, the video {video:?})"));
            exit_application();
            return;
        }
        let fill_picture = picture_in(fill, video, ContentScale::FillBounds);
        let crop_picture = picture_in(crop, video, ContentScale::Crop);
        say(&format!(
            "native layer shown: the {}x{} video; FillBounds: the surface at {} (window px) and the picture stretched \
             to it at {}, the translucent band at {}, the controls at {}; Crop: the surface at {}, the picture's \
             middle (the picture at {}, cut by the surface)",
            video.0,
            video.1,
            written(fill),
            written(fill_picture),
            written(band),
            written(controls),
            written(crop),
            written(crop_picture),
        ));
        say(&format!(
            "native layout: fill {} fill-picture {} band {} controls {} crop {} crop-picture {}",
            written(fill),
            written(fill_picture),
            written(band),
            written(controls),
            written(crop),
            written(crop_picture),
        ));
        let hold = kompoz::runtime::environment::var("KOMPOZ_MEDIA_NATIVE_HOLD")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(5);
        kompoz::coroutines::delay_ms(hold * 1000).await;
        say("passed");
        exit_application();
    });
    let density = LocalDensity.current();
    let px = move |v: f32| (v / density.density).dp();
    // (laid out in the window: the FillBounds surface as wide as it is and 4:3 — never the clip's 16:9 —, the Crop
    // one a square under it: 590 px in all in a window 440 px wide, on a small screen too)
    Column(
        modifier = Modifier.fill_max_size(),
        content = {
            Box(
                modifier = placed_by(Modifier.fill_max_width().aspect_ratio(4.0 / 3.0), &fill),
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
                                    Box(modifier = placed_by(
                                        Modifier
                                            .align(Alignment::TopStart)
                                            .offset(0.dp(), px(120.0))
                                            .fill_max_width()
                                            .height(px(60.0))
                                            .background(BAND),
                                        &band,
                                    ));
                                    Box(modifier = placed_by(
                                        Modifier
                                            .align(Alignment::BottomStart)
                                            .fill_max_width()
                                            .height(px(60.0))
                                            .background(CONTROLS),
                                        &controls,
                                    ));
                                },
                            );
                        },
                    );
                },
            );
            Spacer(modifier = Modifier.height(px(20.0)));
            Box(
                modifier = placed_by(Modifier.size_wh(px(240.0), px(240.0)), &crop),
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
