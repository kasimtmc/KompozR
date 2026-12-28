use kompoz::prelude::*;

// A video played by mpv in the window: libmpv loaded as the app runs, the picture drawn as the app's content, the
// position and the pause followed as states, a property and a command of mpv's own at hand. Where libmpv can't be
// loaded the player says why in its place.
#[kompozable]
pub fn MpvScreen(url: String) {
    let options = [("hwdec", "auto-safe"), ("sub-auto", "fuzzy")].map(|(k, v)| (k.to_string(), v.to_string()));
    let mpv = remember_mpv_player_state(options.into_iter().collect());
    LaunchedEffect(url.clone(), {
        let (mpv, url) = (mpv.clone(), url.clone());
        async move { mpv.load(url) }
    });
    Column(
        modifier = Modifier.fill_max_size(),
        content = || {
            MpvPlayer(
                mpv.clone(),
                modifier = Modifier.fill_max_width().weight(1.0),
                surface_type = MpvSurfaceType::Texture,
            );
            // The slider shows the position as mpv tells it; a drag seeks.
            let position = remember_slider_state();
            position.set_value(mpv.progress());
            let m = mpv.clone();
            StateSlider(position, move |p: f32| m.seek_to_percent(f64::from(p) * 100.0), enabled = mpv.is_seekable());
            Row(content = || {
                let m = mpv.clone();
                Button(
                    on_click = move || m.toggle_pause(),
                    content = || {
                        Text(if mpv.is_paused() { "Play" } else { "Pause" });
                    },
                );
                let m = mpv.clone();
                Button(
                    on_click = move || {
                        m.command(vec!["cycle", "sub"]);
                    },
                    content = || Text("Subtitles"),
                );
                let codec = mpv.property("video-codec");
                Text(format!(
                    "{} / {} s · {}",
                    mpv.time_pos() as i32,
                    mpv.duration() as i32,
                    codec.as_str().unwrap_or_default()
                ));
            });
        },
    );
}
