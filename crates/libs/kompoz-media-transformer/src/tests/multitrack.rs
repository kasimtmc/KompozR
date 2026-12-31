//! (stage 20) Several video sequences, gaps, timelines, transitions, the frame clock, composition effects and fades,
//! through the test's platform and a renderer that keeps what it is given (each picture's layers: their frames'
//! sizes, alphas, black, placements).

use super::*;
use kompoz_graphics::Rect;
use kompoz_graphics::image::ContentScale;

/// A layer as the renderer was given it: its frame's size, alpha, black, where its frame's origin went, its
/// horizontal scale, its clip, its item's effects.
#[derive(Clone, Debug)]
pub(super) struct Drawn {
    size: (i32, i32),
    pub(super) alpha: f32,
    pub(super) black: f32,
    origin: (f32, f32),
    pub(super) scale: f32,
    clip: Option<Rect>,
    item_effects: usize,
}

/// A picture as the renderer was given it.
#[derive(Clone, Debug)]
pub(super) struct Pic {
    pub(super) t: i64,
    pub(super) size: (i32, i32),
    pub(super) effects: usize,
    pub(super) layers: Vec<Drawn>,
}

/// A renderer drawing nothing, keeping what it was given (its pictures' size: its output's).
pub(super) struct Keeping(pub(super) Arc<Mutex<Vec<Pic>>>, pub(super) (i32, i32));

impl Keeping {
    fn keep(&mut self, picture: &Picture<'_>) {
        let layers = picture
            .layers
            .iter()
            .map(|l| Drawn {
                size: l.frame.display_size,
                alpha: l.placement.alpha,
                black: l.black,
                origin: l.placement.transform.map((0.0, 0.0)),
                scale: l.placement.transform.0[0],
                clip: l.placement.clip,
                item_effects: l.effects.effects().len(),
            })
            .collect();
        let effects = picture.effects.effects().len();
        self.0.lock().unwrap().push(Pic { t: picture.t_us, size: picture.size, effects, layers });
    }
}

impl FrameRenderer for Keeping {
    fn imports_hardware_buffers(&self) -> bool {
        false
    }
    fn render(&mut self, picture: &Picture<'_>, layout: &YuvLayout) -> Result<Vec<u8>, String> {
        self.keep(picture);
        Ok(vec![0; layout.len()])
    }
    fn render_rgba(&mut self, picture: &Picture<'_>) -> Result<Vec<u8>, String> {
        self.keep(picture);
        Ok(vec![0; (self.1.0 * self.1.1 * 4) as usize])
    }
}

/// An export of `composition`, the pictures the renderer was given kept.
fn export_kept(composition: Composition) -> (Arc<Mutex<Recorded>>, Rc<RefCell<Heard>>, Vec<Pic>) {
    let pics: Arc<Mutex<Vec<Pic>>> = Arc::default();
    let kept = pics.clone();
    let renderer: RendererFactory =
        Arc::new(move |w, h, _| Ok(Box::new(Keeping(kept.clone(), (w, h))) as Box<dyn FrameRenderer>));
    let (rec, heard) = export_on(composition, false, false, renderer);
    let pics = pics.lock().unwrap().clone();
    (rec, heard, pics)
}

pub(super) fn clipped(uri: &str, start_ms: i64, end_ms: i64) -> EditedMediaItemBuilder {
    let clip = ClippingConfiguration::Builder().set_start_position_ms(start_ms).set_end_position_ms(end_ms).build();
    EditedMediaItem::Builder(MediaItem::Builder().set_uri(uri).set_clipping_configuration(clip).build())
}

fn transition(kind: TransitionKind, duration_us: i64) -> Transition {
    Transition::new(kind, duration_us).unwrap()
}

/// The sound's first channel at `t_us` (one sample at 48 kHz).
fn sound_at(rec: &Recorded, t_us: i64) -> f32 {
    rec.audio[(t_us * 48_000 / 1_000_000) as usize]
}

fn completed(heard: &Rc<RefCell<Heard>>) -> ExportResult {
    let heard = heard.borrow();
    heard.completed.clone().unwrap_or_else(|| panic!("{:?}", heard.error))
}

/// The layers of the first picture at or after `t`.
fn at(pics: &[Pic], t: i64) -> Vec<Drawn> {
    pics.iter().find(|p| p.t >= t).unwrap().layers.clone()
}

#[test]
fn video_sequences_are_layers_sequence_0_on_top_placed_by_the_track_layout() {
    let pip = TrackPlacement::new(Rect::new(0.5, 0.5, 1.0, 1.0)).with_fit(ContentScale::Crop);
    let layout = TrackLayout::new((128, 72), vec![pip, TrackPlacement::full_screen()]);
    let top = EditedMediaItemSequence::new(vec![item("b.mp4").build()], false);
    let bottom = EditedMediaItemSequence::new(vec![item("a.mp4").build()], false);
    let music = EditedMediaItemSequence::Builder(vec![item("music.m4a").set_remove_video(true).build()])
        .set_is_looping(true)
        .build();
    let composition = Composition::Builder(vec![top, bottom, music]).set_video_compositor_settings(layout).build();
    let (rec, heard, pics) = export_kept(composition);
    let result = completed(&heard);
    assert_eq!((result.width, result.height, result.duration_ms), (128, 72, 2_000));
    // On the composition's clock (30 fps, the first video's): 60 pictures at k / 30 s.
    assert_eq!(pics.len(), 60);
    assert!(pics.iter().enumerate().all(|(k, p)| p.t == (k as f64 * 1e6 / 30.0).round() as i64 && p.size == (128, 72)));
    // Under 1 s: a at the bottom (full screen, scaled twice), b over it in the bottom right quarter (cropped: 64
    // wide in a 64 × 36 place, its top and bottom cut), clipped to it; then a alone.
    let first = &pics[0].layers;
    assert_eq!(first.iter().map(|l| l.size).collect::<Vec<_>>(), [(64, 36), (32, 32)]);
    assert_eq!(
        (first[0].origin, first[0].scale, first[0].clip),
        ((0.0, 0.0), 2.0, Some(Rect::new(0.0, 0.0, 128.0, 72.0)))
    );
    assert_eq!(first[1].clip, Some(Rect::new(64.0, 36.0, 128.0, 72.0)));
    assert!((first[1].scale - 2.0).abs() < 1e-6 && first[1].origin == (64.0, 36.0 - 14.0), "{:?}", first[1]);
    assert!(pics.iter().filter(|p| p.t >= 1_000_000).all(|p| p.layers.len() == 1 && p.layers[0].size == (64, 36)));
    // Each item's decoder opened once to probe it (in order), once while it is on screen (bottom first); never more
    // than both at once.
    let r = rec.lock().unwrap();
    assert_eq!(r.video_opens, ["b.mp4", "a.mp4", "a.mp4", "b.mp4"]);
    assert!(r.max_live_video <= 2 && r.live_video == 0);
    assert!(r.audio_frames > 0);
}

#[test]
fn a_hidden_track_opens_no_video_decoder_and_one_plain_sequence_keeps_its_source_frames() {
    let layout = TrackLayout::new((0, 0), vec![TrackPlacement::hidden(), TrackPlacement::full_screen()]);
    let hidden = EditedMediaItemSequence::new(vec![clipped("b.mp4", 0, 1_000).build()], false);
    let shown = EditedMediaItemSequence::new(vec![item("a.mp4").build()], false);
    let composition =
        Composition::Builder(vec![hidden, shown]).set_video_compositor_settings(layout).set_frame_rate(10.0).build();
    let (rec, heard, pics) = export_kept(composition);
    let result = completed(&heard);
    // (the picture's size: the first shown input's)
    assert_eq!((result.width, result.height), (64, 36));
    let r = rec.lock().unwrap();
    assert!(!r.video_opens.iter().any(|u| u == "b.mp4"), "{:?}", r.video_opens);
    // One video sequence drawn, without gaps or transitions: the source's 61 frames at their times, whatever the
    // frame rate says.
    assert_eq!(pics.len(), 61);
    assert_eq!(r.video_times, (0..61).map(|k| k * 33_333).collect::<Vec<_>>());
    assert!(pics.iter().all(|p| p.layers.len() == 1));
    drop(r);
    // Two drawn: the frame rate's clock (10 a second), the encoder told so.
    let composition = Composition::Builder(vec![
        EditedMediaItemSequence::new(vec![clipped("b.mp4", 0, 1_000).build()], false),
        EditedMediaItemSequence::new(vec![item("a.mp4").build()], false),
    ])
    .set_frame_rate(10.0)
    .build();
    let (rec, heard, pics) = export_kept(composition);
    completed(&heard);
    assert_eq!(pics.iter().map(|p| p.t).collect::<Vec<_>>(), (0..20).map(|k| k * 100_000).collect::<Vec<_>>());
    assert_eq!(rec.lock().unwrap().settings.as_ref().unwrap().video.as_ref().unwrap().frame_rate, 10.0);
}

#[test]
fn a_gap_leaves_its_layer_empty_and_its_sound_silent() {
    let seq = EditedMediaItemSequence::Builder(vec![clipped("a.mp4", 0, 1_000).build()])
        .add_gap(500_000)
        .add_item(clipped("a.mp4", 1_000, 2_000).build())
        .build();
    let (rec, heard, pics) = export_kept(Composition::Builder(vec![seq]).build());
    assert_eq!(completed(&heard).duration_ms, 2_500);
    // (a gap: on the clock) 75 pictures; none of a in the gap, black there.
    assert_eq!(pics.len(), 75);
    for p in &pics {
        let in_gap = (1_000_000..1_500_000).contains(&p.t);
        assert_eq!(p.layers.is_empty(), in_gap, "{}", p.t);
    }
    let r = rec.lock().unwrap();
    assert_eq!(r.audio.len(), 120_000);
    assert!(r.audio[48_000 + 10..72_000 - 10].iter().all(|v| *v == 0.0));
    assert!(r.audio[..48_000].iter().any(|v| *v != 0.0) && r.audio[72_000..].iter().any(|v| *v != 0.0));
    // The item after it from its own clip's start; one decoder at a time.
    assert_eq!(r.video_seeks, [0, 1_000_000]);
    assert_eq!(r.max_live_video, 1);
}

#[test]
fn a_timeline_s_overlap_without_a_transition_fails_the_export_and_with_one_crossfades() {
    // (the lengths unknown until the media are opened: from_timeline takes it, the export refuses it)
    let seq =
        EditedMediaItemSequence::from_timeline(vec![(0, item("x.mp4").build()), (1_500_000, item("y.mp4").build())])
            .unwrap();
    let (_, heard, _) = export_kept(Composition::Builder(vec![seq]).build());
    let e = heard.borrow().error.clone().expect("an error");
    assert_eq!(e.error_code, ExportException::ERROR_CODE_FAILED_RUNTIME_CHECK, "{e}");
    assert!(e.message.contains("y.mp4") && e.message.contains("before the item before it ends"), "{e}");
    // y coming in over x's last second: 3 s, both drawn through it, y fading in over x; their sound crossfaded
    // with equal power.
    let y = item("y.mp4").set_transition_in(transition(TransitionKind::Crossfade, 1_000_000)).build();
    let seq = EditedMediaItemSequence::from_timeline(vec![(0, item("x.mp4").build()), (1_000_000, y)]).unwrap();
    let (rec, heard, pics) = export_kept(Composition::Builder(vec![seq]).build());
    assert_eq!(completed(&heard).duration_ms, 3_000);
    assert_eq!(pics.len(), 90);
    let mid = at(&pics, 1_500_000);
    assert_eq!(mid.iter().map(|l| l.size).collect::<Vec<_>>(), [(64, 36), (32, 32)]);
    assert!(mid[0].alpha == 1.0 && (mid[1].alpha - 0.5).abs() < 0.02, "{mid:?}");
    assert_eq!(at(&pics, 500_000).len(), 1);
    assert_eq!(at(&pics, 2_500_000).iter().map(|l| l.size).collect::<Vec<_>>(), [(32, 32)]);
    let r = rec.lock().unwrap();
    assert!((sound_at(&r, 500_000) - 0.5).abs() < 1e-6);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    assert!((sound_at(&r, 1_500_000) - (0.5 * half + 0.25 * half)).abs() < 1e-3, "{}", sound_at(&r, 1_500_000));
    assert!((sound_at(&r, 2_500_000) - 0.25).abs() < 1e-6);
    assert_eq!(r.max_live_video, 2);
}

#[test]
fn fades_through_black_and_slides_and_transitions_over_the_layers_below() {
    let through = |kind| {
        let y = item("y.mp4").set_transition_in(transition(kind, 1_000_000)).build();
        let seq = EditedMediaItemSequence::new(vec![item("x.mp4").build(), y], false);
        let (rec, heard, pics) = export_kept(Composition::Builder(vec![seq]).build());
        completed(&heard);
        (rec, pics)
    };
    // Through black: x to black over the first half, y from black over the second; the sound out, then in.
    let (rec, pics) = through(TransitionKind::FadeToBlack);
    let quarter = at(&pics, 1_250_000);
    assert!(quarter.len() == 1 && quarter[0].size == (64, 36) && (quarter[0].black - 0.5).abs() < 0.05, "{quarter:?}");
    let three = at(&pics, 1_750_000);
    assert!(three.len() == 1 && three[0].size == (32, 32) && (three[0].black - 0.5).abs() < 0.05, "{three:?}");
    let r = rec.lock().unwrap();
    assert!((sound_at(&r, 1_250_000) - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
    assert!((sound_at(&r, 1_750_000) - 0.25 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
    drop(r);
    // A push to the left: x part p of the picture's width out to the left, y (letterboxed, 14 px in) 1 − p of it
    // in from the right, both clipped to the picture.
    let (_, pics) = through(TransitionKind::SlideLeft);
    let pic = pics.iter().find(|p| p.t >= 1_250_000).unwrap();
    let p = (pic.t - 1_000_000) as f32 / 1e6;
    let layers = &pic.layers;
    assert!((layers[0].origin.0 + p * 64.0).abs() < 0.1, "{layers:?}");
    assert!((layers[1].origin.0 - (14.0 + (1.0 - p) * 64.0)).abs() < 0.1, "{layers:?}");
    assert!(layers.iter().all(|l| l.clip == Some(Rect::new(0.0, 0.0, 64.0, 36.0))), "{layers:?}");
    // Over the layers below: b fading in over a after a gap on its own layer, then going out through black.
    let b = item("b.mp4")
        .set_transition_in(transition(TransitionKind::Crossfade, 400_000))
        .set_transition_out(transition(TransitionKind::FadeToBlack, 200_000))
        .build();
    let top = EditedMediaItemSequence::Builder(vec![]).add_gap(500_000).add_item(b).build();
    let bottom = EditedMediaItemSequence::new(vec![item("a.mp4").build()], false);
    let (_, heard, pics) = export_kept(Composition::Builder(vec![top, bottom]).build());
    completed(&heard);
    assert_eq!(at(&pics, 400_000).len(), 1);
    let fading = at(&pics, 700_000);
    assert!(fading.len() == 2 && (fading[1].alpha - 0.5).abs() < 0.1 && fading[1].black == 0.0, "{fading:?}");
    let out = at(&pics, 1_400_000);
    assert!(out.len() == 2 && (out[1].black - 0.5).abs() < 0.2 && out[1].alpha == 1.0, "{out:?}");
}

#[test]
fn composition_effects_are_drawn_once_over_the_composited_picture() {
    let effects = Effects::new(vec![], vec![Presentation::create_for_height(72).into()]);
    let two = Composition::Builder(vec![
        EditedMediaItemSequence::new(vec![item("b.mp4").build()], false),
        EditedMediaItemSequence::new(vec![item("a.mp4").build()], false),
    ])
    .set_effects(effects.clone())
    .build();
    let (_, heard, pics) = export_kept(two);
    let result = completed(&heard);
    // The layers composited at the first input's size (Media3's default: b's 32 × 32), then the composition's
    // Presentation over the picture: 72 high.
    assert_eq!((result.width, result.height), (72, 72));
    assert!(pics.iter().all(|p| p.size == (32, 32) && p.effects == 1 && p.layers.iter().all(|l| l.item_effects == 0)));
    // One item: the same (its effects its own, the composition's over the picture), sized as before.
    let one = Composition::Builder(vec![EditedMediaItemSequence::new(vec![item("a.mp4").build()], false)])
        .set_effects(effects)
        .build();
    let (_, heard, pics) = export_kept(one);
    let result = completed(&heard);
    assert_eq!((result.width, result.height), (128, 72));
    assert!(pics.iter().all(|p| p.size == (64, 36) && p.effects == 1 && p.layers[0].item_effects == 0));
}

#[test]
fn a_gain_processor_fades_an_item_and_looping_music_fades_out_at_the_composition_s_end() {
    let gain = DefaultGainProvider::Builder(1.0).add_fade_at(0, 1_000_000, DefaultGainProvider::FADE_IN_LINEAR).build();
    let x = item("x.mp4").set_effects(Effects::new(vec![Effects::processor(GainProcessor::new(gain))], vec![])).build();
    let music = EditedMediaItemSequence::Builder(vec![item("dc-music.m4a").set_remove_video(true).build()])
        .set_is_looping(true)
        .set_audio_fade_out_at_end(1_000_000, DefaultGainProvider::FADE_OUT_LINEAR)
        .build();
    let composition = Composition::Builder(vec![EditedMediaItemSequence::new(vec![x], false), music]).build();
    let (rec, heard) = export(composition, false);
    assert_eq!(completed(&heard).duration_ms, 2_000);
    let r = rec.lock().unwrap();
    // x faded in over its first second (0.25 at 0.5 s), the music at 0.2 until its fade over the last second (half
    // of it at 1.5 s, looping all along).
    assert!((sound_at(&r, 500_000) - (0.25 + 0.2)).abs() < 1e-3, "{}", sound_at(&r, 500_000));
    assert!((sound_at(&r, 900_000) - (0.45 + 0.2)).abs() < 1e-3);
    assert!((sound_at(&r, 1_500_000) - (0.5 + 0.1)).abs() < 1e-3, "{}", sound_at(&r, 1_500_000));
    assert!(sound_at(&r, 1_999_000) < 0.5 + 0.01);
}
