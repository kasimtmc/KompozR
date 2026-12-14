use kompoz::prelude::*;
use std::rc::Rc;

// An upload: KompozR's own striped bar while it is under way, a sun for the slider's thumb, and marks at its
// quarters without holding the value to them.
#[kompozable]
pub fn UploadScreen(sent: f32) {
    let volume = remember_slider_state(40.0, 0, 0.0..=100.0);
    let source = remember(MutableInteractionSource::new);
    Column(
        vertical_arrangement = Arrangement::spaced_by(12.dp()),
        content = {
            Text("Uploading");
            StripedLinearProgressIndicator(move || sent, modifier = Modifier.fill_max_width());
            IndeterminateDotsProgressIndicator();
            let thumb_source = source.clone();
            StateSlider(
                volume.clone(),
                {
                    let volume = volume.clone();
                    move |v| volume.set_value(v)
                },
                interaction_source = Some(source.clone()),
                thumb = Some(Rc::new(move |_| {
                    SunThumb(thumb_source.clone(), ray_count = 10, ray_motion = SunRayMotion::Rotate)
                })),
                track = Some(Rc::new(|s| SliderDefaults.MarkedTrack(s, SliderMarks.evenly(3)))),
            );
        },
    );
}
