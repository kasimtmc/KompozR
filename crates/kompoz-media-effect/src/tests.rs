use super::*;

fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
}

// Effects go to an export's thread.
const _: fn() = || {
    fn send<T: Send + Sync>() {}
    send::<Effect>();
    send::<VideoEffects>();
};

#[test]
fn a_quarter_turn_swaps_the_sides_and_turns_counter_clockwise() {
    let step = ScaleAndRotateTransformation::Builder().set_rotation_degrees(90.0).build().configure(1920.0, 1080.0);
    assert_eq!(step.size, (1080.0, 1920.0));
    // The top right corner goes to the top left (counter-clockwise as seen).
    assert!(near(step.transform.map((1920.0, 0.0)), (0.0, 0.0)), "{:?}", step.transform.map((1920.0, 0.0)));
    assert!(near(step.transform.map((0.0, 0.0)), (0.0, 1920.0)));
    // Half the size, no turn.
    let half = ScaleAndRotateTransformation::Builder().set_scale(0.5, 0.5).build().configure(1920.0, 1080.0);
    assert_eq!(half.size, (960.0, 540.0));
    assert!(near(half.transform.map((1920.0, 1080.0)), (960.0, 540.0)));
    // 45°: the bounding box.
    let turned = ScaleAndRotateTransformation::Builder().set_rotation_degrees(45.0).build().configure(100.0, 100.0);
    assert_eq!(turned.size, (141.0, 141.0));
}

#[test]
fn presentations_fit_crop_and_stretch() {
    let h = Presentation::create_for_height(720).configure(1920.0, 1080.0);
    assert_eq!(h.size, (1280.0, 720.0));
    // A square from 16:9, fitted: bars above and below.
    let fit = Presentation::create_for_width_and_height(1000, 1000, Presentation::LAYOUT_SCALE_TO_FIT)
        .configure(1920.0, 1080.0);
    assert_eq!(fit.size, (1000.0, 1000.0));
    let (l, t, r, b) = fit.transform.bounds(1920.0, 1080.0);
    assert!(
        l.abs() < 1e-3 && (r - 1000.0).abs() < 1e-3 && (t - 218.75).abs() < 1e-3 && (b - 781.25).abs() < 1e-3,
        "{l} {t} {r} {b}"
    );
    // Cropped: past the sides.
    let crop = Presentation::create_for_width_and_height(1000, 1000, Presentation::LAYOUT_SCALE_TO_FIT_WITH_CROP)
        .configure(1920.0, 1080.0);
    let (l, t, _, b) = crop.transform.bounds(1920.0, 1080.0);
    assert!(l < -300.0 && t.abs() < 1e-3 && (b - 1000.0).abs() < 1e-3);
    // Stretched: every corner on the output's.
    let stretch = Presentation::create_for_width_and_height(1000, 1000, Presentation::LAYOUT_STRETCH_TO_FIT)
        .configure(1920.0, 1080.0);
    let (l, t, r, b) = stretch.transform.bounds(1920.0, 1080.0);
    assert!(near((l, t), (0.0, 0.0)) && near((r, b), (1000.0, 1000.0)));
    // An aspect ratio: 1:1 of 16:9 grows the height to fit, cuts the width with crop.
    let ar = Presentation::create_for_aspect_ratio(1.0, Presentation::LAYOUT_SCALE_TO_FIT).configure(1920.0, 1080.0);
    assert_eq!(ar.size, (1920.0, 1920.0));
    let ar = Presentation::create_for_aspect_ratio(1.0, Presentation::LAYOUT_SCALE_TO_FIT_WITH_CROP)
        .configure(1920.0, 1080.0);
    assert_eq!(ar.size, (1080.0, 1080.0));
    let short = Presentation::create_for_short_side(480).configure(1080.0, 1920.0);
    assert_eq!(short.size, (480.0, 853.0));
}

#[test]
fn crops_take_their_part_in_ndc() {
    // The right half, top half.
    let step = Crop::new(0.0, 1.0, 0.0, 1.0).configure(1920.0, 1080.0);
    assert_eq!(step.size, (960.0, 540.0));
    assert!(near(step.transform.map((960.0, 0.0)), (0.0, 0.0)));
    assert!(near(step.transform.map((1920.0, 540.0)), (960.0, 540.0)));
}

#[test]
fn matrix_transformations_act_in_ndc() {
    // A mirror left to right in NDC.
    let mirror = MatrixTransformation::new(|_| Affine::scale(-1.0, 1.0));
    let step = mirror.configure(100.0, 50.0, 0);
    assert_eq!(step.size, (100.0, 50.0));
    assert!(near(step.transform.map((0.0, 10.0)), (100.0, 10.0)));
    // Its time is the frame's.
    let moving = MatrixTransformation::new(|t| Affine::translate(t as f32 / 1_000_000.0, 0.0));
    assert!(near(moving.configure(100.0, 100.0, 1_000_000).transform.map((0.0, 0.0)), (50.0, 0.0)));
}

#[test]
fn chains_compose_in_order() {
    let effects = VideoEffects::new(vec![
        Crop::new(-1.0, 0.0, -1.0, 1.0).into(),
        ScaleAndRotateTransformation::Builder().set_rotation_degrees(90.0).build().into(),
        Presentation::create_for_height(480).into(),
    ]);
    let plan = effects.plan(1920.0, 1080.0, 0);
    // The left half (960 × 1080), turned (1080 × 960), 480 high.
    assert_eq!(plan.output_size(), (540.0, 480.0));
    assert!(!plan.is_axis_aligned());
    assert_eq!(VideoEffects::new(vec![]).plan(640.0, 360.0, 0).output_size(), (640.0, 360.0));
}

#[test]
fn overlays_go_where_their_anchors_say() {
    // The overlay's bottom right corner on the frame's bottom right.
    let s = StaticOverlaySettings::Builder()
        .set_background_frame_anchor(1.0, -1.0)
        .set_overlay_frame_anchor(1.0, -1.0)
        .build();
    let p = s.placement((200.0, 100.0), (1920.0, 1080.0));
    assert!(near(p.map((200.0, 100.0)), (1920.0, 1080.0)));
    assert!(near(p.map((0.0, 0.0)), (1720.0, 980.0)));
    // Centred, twice as big.
    let s = StaticOverlaySettings::Builder().set_scale(2.0, 2.0).build();
    let p = s.placement((100.0, 50.0), (1000.0, 500.0));
    assert!(near(p.map((50.0, 25.0)), (500.0, 250.0)));
    assert!(near(p.map((0.0, 0.0)), (400.0, 200.0)));
    // Times: from start to end.
    let o: TextureOverlay = TextOverlay::create_static_text_overlay("Hi", StaticOverlaySettings::default()).into();
    let o = o.with_time_range(1_000_000, 2_000_000);
    assert!(!o.shows_at(999_999) && o.shows_at(1_000_000) && !o.shows_at(2_000_000));
    let dynamic =
        TextOverlay::create_dynamic_text_overlay(|t| format!("{} s", t / 1_000_000).into(), Default::default());
    assert_eq!(dynamic.get_text(3_500_000).text(), "3 s");
}

#[test]
fn colour_effects_bake_into_one_look_once() {
    let effects = VideoEffects::new(vec![
        Presentation::create_for_height(480).into(),
        RgbFilter::create_inverted_filter().into(),
        HslAdjustment::Builder().adjust_saturation(-100.0).build().into(),
    ]);
    let look = effects.look(LookHdr::KeepHdr).unwrap();
    let v = look.lut.as_ref().unwrap().sample([1.0, 0.0, 0.0]);
    // Inverted red is cyan; without saturation, its lightness: 0.5.
    assert!(v.iter().all(|c| (c - 0.5).abs() < 1e-3), "{v:?}");
    assert_eq!(effects.look(LookHdr::KeepHdr), Some(look));
    assert!(VideoEffects::new(vec![Presentation::create_for_height(480).into()]).look(LookHdr::KeepHdr).is_none());
}

#[test]
fn a_frame_is_drawn_through_its_steps_with_its_overlays() {
    let effects = VideoEffects::new(vec![
        ScaleAndRotateTransformation::Builder().set_rotation_degrees(90.0).build().into(),
        OverlayEffect::new(vec![
            BitmapOverlay::create_static_bitmap_overlay(
                ImageBitmap::from_pixels(2, 2, vec![255; 16]).unwrap(),
                StaticOverlaySettings::default(),
            )
            .into(),
        ])
        .into(),
    ]);
    let frame = ImageBitmap::from_pixels(4, 2, vec![128; 32]).unwrap();
    let plan = effects.plan(4.0, 2.0, 0);
    let mut picture = kompoz_ui::draw::Picture::new();
    let text = OverlayText::with(kompoz_ui::platform::fake_resolver());
    effects.draw(&mut picture, Some(&frame), &plan, Affine::IDENTITY, 0, true, &text);
    // The place and the output's clip, black, the step's transform and clip, the frame, popped; the overlay's
    // transform and picture, popped; the place's popped.
    assert_eq!(picture.len(), 2 + 1 + 2 + 1 + 2 + 3 + 2);
}
