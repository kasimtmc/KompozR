//! The charts part: stacked columns with a line over them, the axes' labels from the data's extras; a month of visits
//! scrolled to its end with markers, a line and a legend; a donut; in Kotlin's syntax and in Rust, composed headless
//! and drawn alike.

#![allow(non_snake_case, non_upper_case_globals)]

use kompoz::prelude::*;
use kompoz::test::{KompozTestRule, RecordingCanvas};

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kr/charts/sales.kr");
    kompoz_file!("kr/charts/visits.kr");
    kompoz_file!("kr/charts/budget.kr");
}

#[path = "../rs/charts/budget.rs"]
mod budget;
#[path = "../rs/charts/sales.rs"]
mod sales;
#[path = "../rs/charts/visits.rs"]
mod visits;

fn sales_chart(content: impl Content + 'static) -> RecordingCanvas {
    let rule = KompozTestRule::new(content);
    rule.wait_for_idle();
    let c = rule.draw();
    for text in ["Jan", "Feb", "Mar", "Apr", "0k"] {
        assert!(c.texts.iter().any(|t| t == text), "{text}: {:?}", c.texts);
    }
    let of = |color| c.rects.iter().zip(&c.rect_colors).filter(move |(_, c)| **c == color).map(|(r, _)| *r);
    let (lower, upper): (Vec<Rect>, Vec<Rect>) =
        (of(Color(0xFF6750A4u32)).collect(), of(Color(0xFFB69DF8u32)).collect());
    assert_eq!((lower.len(), upper.len()), (4, 4));
    // (on one another)
    assert!(lower.iter().zip(&upper).all(|(l, u)| l.left == u.left && (l.top - u.bottom).abs() < 0.5));
    assert!(c.path_colors.contains(&Color(0xFFEF6C00u32)), "the plan's line is drawn");
    c
}

fn sales_in_both() {
    let kotlin = sales_chart(kompozable_lambda!(|| kotlin::SalesChart()));
    let rust = sales_chart(kompozable_lambda!(|| sales::SalesChart()));
    assert_eq!((kotlin.rects, kotlin.texts), (rust.rects, rust.texts));
}

fn visits_chart(content: impl Content + 'static) -> RecordingCanvas {
    let rule = KompozTestRule::new(content);
    rule.wait_for_idle();
    let c = rule.draw();
    let teal = Color(0xFF00897Bu32);
    let columns: Vec<Rect> = c.rects.iter().zip(&c.rect_colors).filter(|(_, c)| **c == teal).map(|(r, _)| *r).collect();
    // (scrolled to the end: the last day's column at the right, ten or so in view of the thirty)
    let width = c.rects.iter().map(|r| r.right).fold(0.0, f32::max);
    assert!(columns.len() < 20 && columns.iter().any(|r| r.right > width - 40.0), "{columns:?}");
    // (the best day's marker, the goal's line and label, the legend)
    for text in ["48 visits", "30", "Visits", "30"] {
        assert!(c.texts.iter().any(|t| t == text), "{text}: {:?}", c.texts);
    }
    assert!(c.rect_colors.contains(&Color::Red) && c.path_colors.contains(&teal));
    c
}

fn visits_in_both() {
    let kotlin = visits_chart(kompozable_lambda!(|| kotlin::VisitsChart()));
    let rust = visits_chart(kompozable_lambda!(|| visits::VisitsChart()));
    assert_eq!((kotlin.rects, kotlin.texts), (rust.rects, rust.texts));
}

fn budget_chart(content: impl Content + 'static) -> RecordingCanvas {
    let rule = KompozTestRule::new(content);
    rule.wait_for_idle();
    let c = rule.draw();
    assert_eq!(c.texts, ["50%", "30%", "20%"]);
    for color in [Color(0xFF3949ABu32), Color(0xFF00897Bu32), Color(0xFFF4511Eu32)] {
        assert!(c.path_colors.contains(&color), "{color:?}: {:?}", c.path_colors);
    }
    c
}

fn budget_in_both() {
    let kotlin = budget_chart(kompozable_lambda!(|| kotlin::BudgetChart()));
    let rust = budget_chart(kompozable_lambda!(|| budget::BudgetChart()));
    assert_eq!((kotlin.paths, kotlin.texts), (rust.paths, rust.texts));
}

guide_examples::checks!(sales_in_both, visits_in_both, budget_in_both);
