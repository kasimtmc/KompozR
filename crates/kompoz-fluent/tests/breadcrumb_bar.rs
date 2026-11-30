//! compose-fluent-ui's BreadcrumbBar: the C++ Kompoz's test by name (kompoz_tests_more.cpp).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_fluent::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3::{Text, light_color_scheme};
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::{Key, KeyModifiers};
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

tests!(breadcrumb_bar_folds_what_does_not_fit_into_a_menu);

const PATH: [&str; 8] = ["Home", "Documents", "Design", "Northwind", "Images", "Folder1", "Folder2", "Folder3"];

fn breadcrumb_bar_folds_what_does_not_fit_into_a_menu() {
    let width = mutable_state_of(1200.0f32);
    let overflow = mutable_state_of(OverflowPosition::Start);
    let opened = Rc::new(RefCell::new(Vec::<i32>::new()));
    let scheme: Rc<RefCell<Option<VisualStateScheme<Color>>>> = Rc::new(RefCell::new(None));
    let (w, o, op, sc) = (width.clone(), overflow.clone(), opened.clone(), scheme.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            *sc.borrow_mut() = Some(named_args!(BreadcrumbBarDefaults.breadcrumb_item_colors(hovered = Color::Red)));
            let (o, op) = (o.get(), op.clone());
            Box(
                modifier = Modifier.width(Dp(w.get())),
                content = move || {
                    let op = op.clone();
                    BreadcrumbBar(
                        modifier = Modifier.test_tag("yol"),
                        overflow = o,
                        content = move |s: &mut OverflowRowScope| {
                            let op = op.clone();
                            named_args!(s.items(
                                PATH.len() as i32,
                                item_content = move |scope: &OverflowRowItemScope, i: i32| {
                                    let (a, b) = (op.clone(), op.clone());
                                    kompozable_block!({
                                        if scope.is_overflow() {
                                            OverflowBreadcrumbBarItem(
                                                on_click = move || a.borrow_mut().push(i),
                                                content = move || Text(PATH[i as usize]),
                                            );
                                        } else {
                                            BreadcrumbBarItem(
                                                on_click = move || b.borrow_mut().push(i),
                                                content = move || Text(PATH[i as usize]),
                                                chevron_visible = i < PATH.len() as i32 - 1,
                                            );
                                        }
                                    })
                                },
                            ));
                        },
                    );
                },
            );
        }),
        IntSize::new(1200, 800),
    );
    // Room for all: every crumb, no "…".
    for p in PATH {
        assert!(rule.on_node_with_text(p).exists(), "{p}");
    }
    assert!(!rule.on_node_with_content_description("More options").exists());
    rule.on_node_with_text("Design").perform_click();
    assert_eq!(opened.borrow().last(), Some(&2));
    // Narrow: the last ones kept, the first folded behind "…" at the start, which opens them in a menu.
    width.set(260.0);
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("Folder3").exists() && !rule.on_node_with_text("Home").exists());
    assert!(rule.on_node_with_content_description("More options").exists());
    let tag = rule.on_node_with_content_description("More options").get_bounds_in_root();
    let last = rule.on_node_with_text("Folder3").get_bounds_in_root();
    assert!(tag.left < last.left && rule.on_node_with_tag("yol").get_bounds_in_root().width() <= 260.5);
    rule.on_node_with_content_description("More options").perform_click();
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("Home").exists() && rule.on_node_with_text("Documents").exists());
    rule.on_node_with_text("Home").perform_click();
    assert_eq!(opened.borrow().last(), Some(&0));
    // At the end: the first ones kept.
    rule.host().key_down(Key::Escape, KeyModifiers::None);
    rule.host().key_up(Key::Escape, KeyModifiers::None);
    overflow.set(OverflowPosition::End);
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("Home").exists() && !rule.on_node_with_text("Folder3").exists());
    assert!(
        rule.on_node_with_content_description("More options").get_bounds_in_root().left
            > rule.on_node_with_text("Home").get_bounds_in_root().left
    );
    // The defaults' colors: the theme's text, the variant for the tag.
    let s = scheme.borrow().expect("composed");
    assert!(s.hovered == Color::Red && s.scheme_for(VisualState::Hovered) == Color::Red);
    assert!(
        s.scheme_for(VisualState::Focused) == s.default && s.default == named_args!(light_color_scheme()).on_surface
    );
}
