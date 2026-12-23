//! The layout part: rows, columns and boxes with weights, a lazy list with keys, a layout of one's own, how a mouse
//! scrolls, a page that scales smoothly (at two window widths), an app's shell that scales smoothly (its navigation's
//! form and the window's least size), pixels and dp (a ruler at two pixels a dp, tapped); each in Kotlin's syntax and
//! in Rust, composed headless and measured.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use std::cell::RefCell;
use std::rc::Rc;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kr/layout/profile.kr");
    kompoz_file!("kr/layout/list.kr");
    kompoz_file!("kr/layout/staircase.kr");
    kompoz_file!("kr/layout/mouse_scroll.kr");
    kompoz_file!("kr/layout/article.kr");
    kompoz_file!("kr/layout/smooth_shell.kr");
    kompoz_file!("kr/layout/density.kr");

    // (the test's side, in Kotlin too: a hundred contacts, the opened one's name handed out)
    kompoz! {
        @Kompozable
        fun ContactListCheck(onOpen: (String) -> Unit) {
            ContactList((0 until 100).map { Contact(it, "Contact $it") }) { onOpen(it.name) }
        }
    }
}

#[path = "../rs/layout/article.rs"]
mod article;
#[path = "../rs/layout/density.rs"]
mod density;
#[path = "../rs/layout/list.rs"]
mod list;
#[path = "../rs/layout/mouse_scroll.rs"]
mod mouse_scroll;
#[path = "../rs/layout/profile.rs"]
mod profile;
#[path = "../rs/layout/smooth_shell.rs"]
mod smooth_shell;
#[path = "../rs/layout/staircase.rs"]
mod staircase;

fn profile_row(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("A").assert_exists();
    let name = rule.on_node_with_text("Ada Lovelace").get_unclipped_bounds_in_root();
    let arrow = rule.on_node_with_text("›").get_unclipped_bounds_in_root();
    // (16 dp padding, the 48 dp avatar, 12 dp between: the name starts at 76; the arrow at the end of the row)
    assert_eq!(name.left, 76.0);
    assert_eq!(arrow.right, 400.0 - 16.0);
    assert!(!rule.draw().rect_colors.is_empty(), "the avatar is drawn");
}

fn profile_kotlin() {
    profile_row(kompozable_lambda!(|| MaterialTheme(
        content = || kotlin::ProfileRow("Ada Lovelace".to_string(), "Engineer".to_string())
    )));
}
fn profile_rust() {
    profile_row(kompozable_lambda!(|| MaterialTheme(
        content = || profile::ProfileRow("Ada Lovelace".to_string(), "Engineer".to_string())
    )));
}

fn contact_list(opened: Rc<RefCell<Vec<String>>>, content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("100 contacts").assert_exists();
    rule.on_node_with_text("Contact 3").perform_click();
    assert_eq!(*opened.borrow(), ["Contact 3"]);
    // (lazy: the rows far below the viewport aren't composed)
    rule.on_node_with_text("Contact 99").assert_does_not_exist();
}

fn list_kotlin() {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let o = opened.clone();
    contact_list(
        opened,
        kompozable_lambda!(move || {
            let o = o.clone();
            kotlin::ContactListCheck(move |name: String| o.borrow_mut().push(name));
        }),
    );
}
fn list_rust() {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let o = opened.clone();
    let contacts: Vec<list::Contact> = (0..100).map(|id| list::Contact { id, name: format!("Contact {id}") }).collect();
    contact_list(
        opened,
        kompozable_lambda!(move || {
            let o = o.clone();
            list::ContactList(contacts.clone(), move |c: &list::Contact| o.borrow_mut().push(c.name.clone()));
        }),
    );
}

fn stairs(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let lefts: Vec<f32> =
        ["one", "two", "three"].iter().map(|t| rule.on_node_with_text(t).get_unclipped_bounds_in_root().left).collect();
    assert_eq!(lefts, [0.0, 20.0, 40.0]);
    let tops: Vec<f32> =
        ["one", "two", "three"].iter().map(|t| rule.on_node_with_text(t).get_unclipped_bounds_in_root().top).collect();
    assert!(tops[0] < tops[1] && tops[1] < tops[2]);
}

fn staircase_kotlin() {
    stairs(kompozable_lambda!(|| kotlin::Staircase(20.dp(), Modifier, || {
        Text("one");
        Text("two");
        Text("three");
    })));
}
fn staircase_rust() {
    stairs(kompozable_lambda!(|| staircase::Staircase(
        20.dp(),
        content = || {
            Text("one");
            Text("two");
            Text("three");
        }
    )));
}

/// The mouse pressed at `from`, moved to `to` over 20 frames, held, let go.
fn mouse_drag(rule: &KompozTestRule, from: Offset, to: Offset) {
    let h = rule.host();
    h.pointer_move(from, -1, 0);
    h.pointer_down(from, -1, 0, kompoz::ui::input::PointerType::Mouse);
    for i in 1..=20 {
        rule.advance_frame();
        h.pointer_move(from + (to - from) * (i as f32 / 20.0), -1, 0);
    }
    rule.advance_time_by(200);
    h.pointer_up(to, -1, 0);
    rule.wait_for_idle();
}

/// The strip (40 photos) over a vertical list (50 rows 50 tall), in a 400 × 800 window.
#[kompozable]
fn StripOverList(strip: impl Fn() + 'static) {
    Column(|| {
        strip();
        LazyColumn(
            modifier = Modifier.fill_max_size(),
            content = |list: &mut LazyListScope| {
                list.items(50, |i| Text(format!("row {i}"), modifier = Modifier.height(50.dp())));
            },
        );
    });
}

fn photos() -> Vec<String> {
    (0..40).map(|i| format!("photo {i}")).collect()
}

fn mouse_scroll_checks(rule: KompozTestRule) {
    // (the third photo's: 2 × (120 + 8) from the start)
    let left = |rule: &KompozTestRule| rule.on_node_with_text("photo 2").get_unclipped_bounds_in_root().left;
    // The strip: the wheel leaves it (Shift and the wheel, a horizontal turn), a drag moves it.
    rule.host().scroll(Offset::new(200.0, 40.0), Offset::new(1.0, 0.0));
    rule.wait_for_idle();
    assert_eq!(left(&rule), 256.0);
    mouse_drag(&rule, Offset::new(300.0, 40.0), Offset::new(100.0, 40.0));
    assert!(left(&rule) < 100.0, "{}", left(&rule));
    // The list: a drag too, by the app's configuration.
    mouse_drag(&rule, Offset::new(200.0, 700.0), Offset::new(200.0, 400.0));
    // (the seventh row: from 80 + 6 × 50 up by 300 less the touch slop)
    let top = rule.on_node_with_text("row 6").get_unclipped_bounds_in_root().top;
    assert!(top < 100.0, "{top}");
}

fn mouse_scroll_kotlin() {
    mouse_scroll_checks(KompozTestRule::with_viewport(
        kompozable_lambda!(|| kotlin::KioskScrolling(|| StripOverList(|| kotlin::PhotoStrip(photos())))),
        IntSize::new(400, 800),
    ));
}
fn mouse_scroll_rust() {
    mouse_scroll_checks(KompozTestRule::with_viewport(
        kompozable_lambda!(|| mouse_scroll::KioskScrolling(|| StripOverList(|| mouse_scroll::PhotoStrip(photos())))),
        IntSize::new(400, 800),
    ));
}

const BODY: &str = "Smooth scaling keeps every part of a page within reach at any width: values between a floor and a \
                    ceiling, rows that wrap or hide by priority, lines that stay readable.";

/// Whether the node with `text` is laid out (one hidden by its row isn't placed).
fn placed(rule: &KompozTestRule, text: &str) -> bool {
    rule.on_node_with_text(text).fetch_semantics_node().is_placed()
}

fn article(shared: Rc<RefCell<u32>>, content: impl Content + 'static) {
    let rule = KompozTestRule::with_viewport(content, IntSize::new(1000, 700));
    assert!(placed(&rule, "Share") && placed(&rule, "Print") && placed(&rule, "Export"));
    // (60 characters: far narrower than the wide window)
    let body = rule.on_node_with_text(BODY).get_unclipped_bounds_in_root();
    assert!(body.width() < 700.0, "{body:?}");
    rule.on_node_with_text("Share").perform_click();
    assert_eq!(*shared.borrow(), 1);
    // A narrow window: the lowest priorities hidden first, the first action stays.
    rule.host().set_viewport_size(IntSize::new(160, 700));
    rule.wait_for_idle();
    assert!(placed(&rule, "Share"));
    assert!(!placed(&rule, "Print") && !placed(&rule, "Export"));
}

fn article_kotlin() {
    let shared = Rc::new(RefCell::new(0));
    let s = shared.clone();
    article(
        shared,
        kompozable_lambda!(move || {
            let s = s.clone();
            MaterialTheme(
                content = move || {
                    let s = s.clone();
                    kotlin::ArticlePage(BODY.to_string(), move || *s.borrow_mut() += 1)
                },
            )
        }),
    );
}
fn article_rust() {
    let shared = Rc::new(RefCell::new(0));
    let s = shared.clone();
    article(
        shared,
        kompozable_lambda!(move || {
            let s = s.clone();
            MaterialTheme(
                content = move || {
                    let s = s.clone();
                    article::ArticlePage(BODY.to_string(), move || *s.borrow_mut() += 1)
                },
            )
        }),
    );
}

/// What a `SmoothScaling` asks of its window (px, by owner), on a screen of 1920 × 1080.
#[derive(Default)]
struct MinSizes(RefCell<std::collections::BTreeMap<u64, IntSize>>);

impl kompoz::ui::platform::PlatformCallbacks for MinSizes {
    fn set_content_min_size(&self, owner: u64, size: Option<IntSize>) {
        let mut sizes = self.0.borrow_mut();
        match size {
            Some(size) => sizes.insert(owner, size),
            None => sizes.remove(&owner),
        };
    }
    fn screen_size(&self) -> Option<IntSize> {
        Some(IntSize::new(1920, 1080))
    }
}

fn smooth_shell(shared: Rc<RefCell<u32>>, content: impl Content + 'static) {
    let rule = KompozTestRule::empty_with_viewport(IntSize::new(1000, 700));
    let sizes = Rc::new(MinSizes::default());
    rule.host().set_callbacks(sizes.clone());
    rule.set_content(content);
    rule.wait_for_idle();
    let least = || sizes.0.borrow().values().copied().next().expect("a least size");
    // A wide window: a rail at the start; the least size is the bar's all the same.
    let inbox = rule.on_node_with_text("Inbox").get_unclipped_bounds_in_root();
    assert!(inbox.left < 300.0 && inbox.bottom < 400.0, "a rail: {inbox:?}");
    let wide = least();
    println!("smooth shell least at 1000 x 700: {wide:?}");
    rule.on_node_with_content_description("Add").perform_click();
    assert_eq!(*shared.borrow(), 1);
    // A narrow one: the bar along the bottom, the same least size.
    rule.host().set_viewport_size(IntSize::new(500, 900));
    rule.wait_for_idle();
    let inbox = rule.on_node_with_text("Inbox").get_unclipped_bounds_in_root();
    assert!(inbox.top > 800.0, "a bar: {inbox:?}");
    println!("smooth shell least at 500 x 900: {:?}", least());
    assert_eq!(least(), wide);
}

fn smooth_shell_kotlin() {
    let shared = Rc::new(RefCell::new(0));
    let s = shared.clone();
    smooth_shell(
        shared,
        kompozable_lambda!(move || {
            let s = s.clone();
            MaterialTheme(
                content = move || {
                    let s = s.clone();
                    kotlin::SmoothShell(move || *s.borrow_mut() += 1)
                },
            )
        }),
    );
}
fn smooth_shell_rust() {
    let shared = Rc::new(RefCell::new(0));
    let s = shared.clone();
    smooth_shell(
        shared,
        kompozable_lambda!(move || {
            let s = s.clone();
            MaterialTheme(
                content = move || {
                    let s = s.clone();
                    smooth_shell::SmoothShell(move || *s.borrow_mut() += 1)
                },
            )
        }),
    );
}

// At two pixels a dp: 24 dp are 48 px, and a tap 96 px into the ruler is 48 dp into it.
fn tap_ruler(ruler: impl Fn() + Clone + 'static) {
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let ruler = ruler.clone();
        KompozitionLocalProvider(&[LocalDensity.provides(Density::new(2.0, 1.0))], ruler)
    }));
    let label = rule.on_node_with_text("24 dp = 48 px").get_unclipped_bounds_in_root();
    rule.on_root().perform_touch_input(|t| t.click_with(Offset::new(96.0, label.bottom + 20.0)));
    rule.on_node_with_text("Tapped at 48 dp").assert_exists();
}

fn density_kotlin() {
    tap_ruler(kompozable_lambda!(|| kotlin::TapRuler()));
}
fn density_rust() {
    tap_ruler(kompozable_lambda!(|| density::TapRuler()));
}

guide_examples::checks!(
    density_kotlin,
    density_rust,
    profile_kotlin,
    profile_rust,
    list_kotlin,
    list_rust,
    staircase_kotlin,
    staircase_rust,
    mouse_scroll_kotlin,
    mouse_scroll_rust,
    article_kotlin,
    article_rust,
    smooth_shell_kotlin,
    smooth_shell_rust
);
