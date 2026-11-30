//! KotStep: the C++ Kompoz's test by name (kompoz_tests.cpp).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_graphics::*;
use kompoz_kotstep::*;
use kompoz_material_icons_core::Icons;
use kompoz_material3::Text;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::semantics::SemanticsProperties;
use std::cell::RefCell;
use std::rc::Rc;

tests!(kotstep_shows_states_progress_and_labels);

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

fn kotstep_shows_states_progress_and_labels() {
    // Where a step is, and how far its line has filled (KotStep's step items').
    assert!(
        step_state_of(1.5, 0, false) == StepState::Done
            && step_state_of(1.5, 1, false) == StepState::Current
            && step_state_of(1.5, 2, false) == StepState::Todo
            && step_state_of(-1.0, 0, false) == StepState::Todo
    );
    assert!(step_state_of(1.0, 1, true) == StepState::Done && step_state_of(1.0, 2, true) == StepState::Todo); // (a timeline)
    assert!(
        step_progress_of(1.5, 0) == 1.0
            && step_progress_of(1.5, 1) == 0.5
            && step_progress_of(1.5, 2) == 0.0
            && step_progress_of(-1.0, 0) == 0.0
    );
    // Its styles' defaults.
    assert!(StepStyle::default_current().step_color == Color::Blue && StepStyle::default_done().step_size == Dp(24.0));
    assert!(
        StepStyles::default(Some(named_args!(StepStyle(step_color = Color::Red))), None, None).on_todo.step_color
            == Color::Red
    );
    assert!(StepStyles::default(None, None, None).on_done == StepStyle::default_done());
    assert!(LineStyle::default_current().progress_color == Color::Blue);
    assert!(named_args!(LineStyle()).line_type == LineType::Solid);
    assert!(named_args!(LineType.Dashed(dash_length = Dp(4.0), gap_length = Dp(4.0))) != LineType::Solid);

    let current = mutable_state_of(1.5f32);
    let clicked = Rc::new(RefCell::new(Vec::<i32>::new()));
    let layout = mutable_state_of(StepLayoutStyle::Vertical);
    let (c, k, l) = (current.clone(), clicked.clone(), layout.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let style = named_args!(KotStepStyle(step_layout_style = l.get()));
            let (c, k) = (c.clone(), k.clone());
            KotStep(
                current_step = move || c.get(),
                style = style,
                content = move |s: &mut KotStepScope| {
                    let (k0, k1) = (k.clone(), k.clone());
                    let label = |t: &'static str| -> Rc<dyn Fn()> { Rc::new(move || Text(t)) };
                    let (short, sepet, long, kargo) =
                        (label("kısa"), label("Sepet"), label("çok daha uzun"), label("Kargo"));
                    named_args!(s.step(
                        title = Some("1".to_string()),
                        leading_label = Some(short.clone()),
                        on_click = Some(Rc::new(move || k0.borrow_mut().push(0)) as Rc<dyn Fn()>),
                        trailing_label = Some(sepet.clone()),
                    ));
                    named_args!(s.step(
                        icon = Some(Icons::Filled::Home()),
                        leading_label = Some(long.clone()),
                        on_click = Some(Rc::new(move || k1.borrow_mut().push(1)) as Rc<dyn Fn()>),
                        trailing_label = Some(kargo.clone()),
                        is_collapsible = true,
                    ));
                    named_args!(s.step());
                },
            );
        }),
        IntSize::new(400, 800),
    );
    let state_of = |i: i32| {
        let config = rule.on_node_with_tag_unmerged(&format!("kotstep_indicator_{i}")).fetch_semantics_node().config();
        format!(
            "{} / {}",
            config.get(SemanticsProperties::StateDescription).unwrap_or_default(),
            config.get(SemanticsProperties::ContentDescription).map(|d| d.join(",")).unwrap_or_default()
        )
    };
    assert_eq!(state_of(0), "Completed / Step: 1");
    assert_eq!(state_of(1), "Current step / Step");
    assert_eq!(state_of(2), "Not completed / Step");
    // The leading labels lined up: the indicators one under another, past the longest label.
    let bounds = |tag: &str| rule.on_node_with_tag_unmerged(tag).get_bounds_in_root();
    let (a, b) = (bounds("kotstep_indicator_0"), bounds("kotstep_indicator_1"));
    let longest = rule.on_node_with_text("çok daha uzun").get_bounds_in_root();
    assert!(near(a.left, b.left) && a.left >= longest.right - 0.5 && b.top > a.bottom, "{a:?} {b:?} {longest:?}");
    assert!(near(a.width(), 24.0) && rule.on_node_with_text("Sepet").exists());
    // A click is the step's; a collapsible one's labels close (and open again).
    rule.on_node_with_tag("kotstep_step_0").perform_click();
    rule.on_node_with_tag("kotstep_step_1").perform_click();
    rule.advance_time_by(400);
    assert_eq!(*clicked.borrow(), [0, 1]);
    assert!(!rule.on_node_with_text("Kargo").exists() && rule.on_node_with_text("Sepet").exists());
    rule.on_node_with_tag("kotstep_step_1").perform_click();
    rule.advance_time_by(400);
    assert!(rule.on_node_with_text("Kargo").exists());
    // Moving on: the states follow.
    current.set(2.0);
    rule.advance_time_by(400);
    assert_eq!(state_of(1), "Completed / Step");
    assert_eq!(state_of(2), "Current step / Step");
    // Horizontal: one after another, the trailing labels under them.
    layout.set(StepLayoutStyle::Horizontal);
    rule.advance_time_by(400);
    let (a, b) = (bounds("kotstep_indicator_0"), bounds("kotstep_indicator_1"));
    let label = rule.on_node_with_text("Sepet").get_bounds_in_root();
    assert!(near(a.top, b.top) && b.left > a.right && label.top >= a.bottom - 0.5, "{a:?} {b:?} {label:?}");
}
