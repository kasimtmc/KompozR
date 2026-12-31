//! (stage 20) A video edit of several tracks in Kotlin's syntax (kr/media_multitrack.kr): two video sequences placed
//! by a `TrackLayout` (the first on top), a gap and a crossfade, music looping under them faded out at the end, a
//! `GainProcessor`'s fade in, a timeline's starts, a LUT from its values — what the composition built holds.

#![allow(non_snake_case, non_upper_case_globals, dead_code, unused_variables)]

mod common;

use kompoz::media_transformer::TransitionKind;
use kompoz::prelude::*;

kompoz_file!("tests/kr/media_multitrack.kr");

fn the_edit_is_built_as_written() {
    let c = edit();
    assert_eq!(c.sequences.len(), 3);
    assert_eq!(c.frame_rate, Some(30.0));
    // The layout: 1280 × 720, input 0 (the picture in picture) in its corner, input 1 full screen.
    let s = &c.video_compositor_settings;
    assert_eq!(s.output_size(&[(640, 360), (1920, 1080)]), (1280, 720));
    let pip = s.placement(0, 0, (640.0, 360.0), (640.0, 360.0), (1280.0, 720.0));
    let clip = pip.clip.expect("its corner");
    assert!((clip.left - 896.0).abs() < 0.5 && (clip.top - 36.0).abs() < 0.5, "{clip:?}");
    let main = &c.sequences[1].edited_media_items;
    assert_eq!(main.len(), 3);
    assert!(main[1].is_gap() && main[1].duration_us == 250_000);
    let t = main[2].transition_in.expect("a transition");
    assert_eq!((t.kind, t.duration_us), (TransitionKind::Crossfade, 500_000));
    assert_eq!(main[0].effects.audio_processors.len(), 1);
    let music = &c.sequences[2];
    assert!(music.is_looping);
    assert_eq!(music.audio_fade_out_at_end.as_ref().map(|f| f.duration_us), Some(2_000_000));
    let timed = timeline();
    assert_eq!(
        timed.edited_media_items.iter().map(|i| i.timeline_start_us).collect::<Vec<_>>(),
        [Some(0), Some(3_000_000)]
    );
    let _ = inverted();
}

tests!(the_edit_is_built_as_written);
