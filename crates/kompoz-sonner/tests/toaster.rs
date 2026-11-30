//! compose-sonner's Toaster: the C++ Kompoz's test by name (kompoz_tests_more.cpp).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::kt::KtNumber;
use kompoz_runtime::*;
use kompoz_sonner::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::PointerType;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

tests!(toaster_shows_updates_and_dismisses_toasts);

// compose-sonner's: a toast shown goes by itself after its duration (told to onToastDismissed); one of the same id
// updates it; its action and its × work; swiped down far enough it goes; up to three shown, the newest in front.
fn toaster_shows_updates_and_dismisses_toasts() {
    let toaster: Rc<RefCell<Option<ToasterState>>> = Rc::new(RefCell::new(None));
    let gone = Rc::new(RefCell::new(Vec::<String>::new()));
    let undone = Rc::new(RefCell::new(0));
    let (t, g) = (toaster.clone(), gone.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let g = g.clone();
            let state = remember_toaster_state(
                on_toast_dismissed =
                    Some(Rc::new(move |x: &Toast| g.borrow_mut().push(x.message.clone())) as Rc<dyn Fn(&Toast)>),
            );
            *t.borrow_mut() = Some(state.clone());
            Box(modifier = Modifier.fill_max_size());
            Toaster(state, show_close_button = true, rich_colors = true);
        }),
        IntSize::new(400, 800),
    );
    let toaster = || toaster.borrow().clone().expect("composed");
    toaster().show("Bir");
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("Bir").exists());
    rule.advance_time_by(4000 + 400); // its 4 s, then its way out
    assert!(!rule.on_node_with_text("Bir").exists() && *gone.borrow() == ["Bir"], "{:?}", gone.borrow());
    // The same id: updated in place.
    named_args!(toaster().show("Yükleniyor", id = "yükleme".into()));
    rule.wait_for_idle();
    named_args!(toaster().show("Yüklendi", id = "yükleme".into(), r#type = ToastType::Success));
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("Yüklendi").exists() && !rule.on_node_with_text("Yükleniyor").exists());
    assert!(rule.on_node_with_content_description("Success").exists());
    // Its ×.
    rule.on_node_with_content_description("Close").perform_click();
    rule.advance_time_by(400);
    assert!(
        !rule.on_node_with_text("Yüklendi").exists() && gone.borrow().last().map(|s| s.as_str()) == Some("Yüklendi")
    );
    // An action.
    let u = undone.clone();
    named_args!(toaster().show(
        "Silindi",
        action = Some(TextToastAction("Geri al", move |_: Toast| *u.borrow_mut() += 1)),
        duration = 8.seconds(),
    ));
    rule.wait_for_idle();
    rule.on_node_with_text("Geri al").perform_click();
    assert_eq!(*undone.borrow(), 1);
    // Swiped down: gone.
    let at = rule.on_node_with_text("Silindi").get_bounds_in_root().center();
    rule.host().pointer_down(at, -1, 0, PointerType::Touch);
    for i in 1..=10 {
        rule.advance_time_by(16);
        rule.host().pointer_move(Offset::new(at.x, at.y + i as f32 * 12.0), -1, 0);
    }
    rule.host().pointer_up(Offset::new(at.x, at.y + 120.0), -1, 0);
    rule.advance_time_by(500);
    assert!(!rule.on_node_with_text("Silindi").exists() && gone.borrow().last().map(|s| s.as_str()) == Some("Silindi"));
    // Four at once: the newest three shown, the first one gone on in time.
    for m in ["1", "2", "3", "4"] {
        toaster().show(m);
    }
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("4").exists() && rule.on_node_with_text("2").exists());
    toaster().dismiss_all();
    rule.advance_time_by(600);
    assert!(!rule.on_node_with_text("4").exists() && !rule.on_node_with_text("1").exists());
}
