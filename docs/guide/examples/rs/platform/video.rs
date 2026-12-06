use kompoz::prelude::*;
use std::rc::Rc;

// What draws the video: a player of the app's own (libmpv, MediaCodec, a renderer), given the surface itself.
pub trait VideoRenderer {
    fn attach(&self, surface: &AndroidSurface, width: i32, height: i32);
    fn resize(&self, width: i32, height: i32);
    fn detach(&self);
}

// A video's screen on Android: the picture drawn straight into a surface behind the controls, the controls hidden in
// picture-in-picture (entered by a button, or by itself as the user leaves), the screen brighter, landscape and
// immersive while it is shown.
#[kompozable]
pub fn VideoScreen(player: Rc<dyn VideoRenderer>) {
    let activity = LocalActivity.current();
    let in_pip = remember_is_in_pip_mode();
    let a = activity.clone();
    LaunchedEffect((), async move {
        let params = PictureInPictureParamsBuilder()
            .set_aspect_ratio(Some(Rational(16, 9)))
            .set_auto_enter_enabled(true)
            .build();
        if let Some(activity) = a {
            activity.set_picture_in_picture_params(&params);
        }
    });
    Box(
        modifier = Modifier
            .fill_max_size()
            .screen_brightness(0.8)
            .screen_orientation(ActivityInfo::SCREEN_ORIENTATION_SENSOR_LANDSCAPE)
            .hide_system_bars(),
        content = move || {
            let player = player.clone();
            AndroidExternalSurface(
                modifier = Modifier.fill_max_size().picture_in_picture_source_rect_hint(),
                on_init = move |scope| {
                    let player = player.clone();
                    scope.on_surface(move |_, surface, width, height| {
                        let player = player.clone();
                        async move {
                            player.attach(&surface, width, height);
                            let (p, q) = (player.clone(), player.clone());
                            surface.on_changed(move |_, w, h| p.resize(w, h));
                            surface.on_destroyed(move |_| q.detach());
                        }
                    });
                },
            );
            if !in_pip {
                let a = activity.clone();
                Button(
                    on_click = move || {
                        if let Some(activity) = &a {
                            activity.enter_picture_in_picture_mode(&PictureInPictureParamsBuilder().build());
                        }
                    },
                    modifier = Modifier.align(Alignment::BottomCenter),
                    content = || Text("Picture in picture"),
                );
            }
        },
    );
}
