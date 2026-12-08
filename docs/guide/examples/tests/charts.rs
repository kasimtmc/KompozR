//! The charts part: stacked columns with a line over them, the axes' labels from the data's extras; in Kotlin's syntax
//! and in Rust, composed headless and drawn alike.

#![allow(non_snake_case, non_upper_case_globals)]

use kompoz::prelude::*;
use kompoz::test::{KompozTestRule, RecordingCanvas};

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/charts/sales.kt");
}

#[path = "../rs/charts/sales.rs"]
mod sales;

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

guide_examples::checks!(sales_in_both);
