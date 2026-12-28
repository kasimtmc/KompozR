//! (stage 20, KompozR's own) The platform's own context menus: `Modifier.platform_context_menu` opening the
//! platform's menu on a secondary click, a touch's long press, the Menu key and Shift+F10 — its items handed over,
//! the anchor in the window's px, the item picked run — and calling its fallback with the place in the part's
//! coordinates where the platform has none; `PlatformContextMenuRepresentation` showing a `ContextMenuArea`'s menu
//! as the platform's, or its fallback's. A fake platform records the menus. Numbers in px (density 1).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::context_menu::{PlatformContextMenuRequest, PlatformContextMenuStyle};
use kompoz_ui::input::{Key, KeyModifiers, PointerButton, PointerInputScope, PointerType};
use kompoz_ui::platform::PlatformCallbacks;
use kompoz_ui::window::MenuScope;
use kompoz_ui::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn at(x: f32, y: f32) -> Offset {
    Offset::new(x, y)
}

/// A menu as the platform was handed it: its number, anchor, style and items' texts.
type Shown = (u64, Rect, PlatformContextMenuStyle, Vec<String>);

/// A platform with menus of its own (or none: `shows` false), recording them.
struct FakePlatform {
    shows: Cell<bool>,
    shown: RefCell<Vec<Shown>>,
    dismissed: RefCell<Vec<u64>>,
}

impl FakePlatform {
    fn new(shows: bool) -> Rc<FakePlatform> {
        Rc::new(FakePlatform { shows: Cell::new(shows), shown: RefCell::default(), dismissed: RefCell::default() })
    }
    fn count(&self) -> usize {
        self.shown.borrow().len()
    }
    fn last(&self) -> Shown {
        self.shown.borrow().last().cloned().expect("a menu shown")
    }
}

impl PlatformCallbacks for FakePlatform {
    fn show_context_menu(&self, menu: &PlatformContextMenuRequest<'_>) -> bool {
        if !self.shows.get() {
            return false;
        }
        let texts = menu.items.iter().map(|i| i.text.clone()).collect();
        self.shown.borrow_mut().push((menu.id, menu.anchor, menu.style, texts));
        true
    }
    fn dismiss_context_menu(&self, id: u64) {
        self.dismissed.borrow_mut().push(id);
    }
}

fn log() -> Rc<RefCell<Vec<String>>> {
    Rc::new(RefCell::new(Vec::new()))
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).fetch_semantics_node().bounds_in_root()
}

fn secondary_click(rule: &KompozTestRule, p: Offset) {
    rule.host().mouse_button(p, -1, PointerButton::Secondary, true);
    rule.host().mouse_button(p, -1, PointerButton::Secondary, false);
    rule.wait_for_idle();
}

fn primary_click(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Mouse);
    rule.host().pointer_up(p, -1, 0);
    rule.advance_time_by(400);
    rule.wait_for_idle();
}

fn long_press(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
    rule.advance_time_by(600);
    rule.host().pointer_up(p, -1, 0);
    rule.wait_for_idle();
}

fn key(rule: &KompozTestRule, key: Key, modifiers: KeyModifiers) {
    rule.host().key_down(key, modifiers);
    rule.host().key_up(key, modifiers);
    rule.wait_for_idle();
}

/// A card 50 px down the window with a platform menu (open, a separator, a sort submenu) and a click of its own,
/// focusable; what its items, its click and its fallback do recorded in `heard`.
fn card_rule(heard: Rc<RefCell<Vec<String>>>) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let h = heard.clone();
            Column(
                content = move || {
                    Spacer(modifier = Modifier.height(50.dp()));
                    let (items, fallback, clicked) = (h.clone(), h.clone(), h.clone());
                    Box(modifier = Modifier
                        .size_wh(200.dp(), 100.dp())
                        .test_tag("kart")
                        .platform_context_menu(
                            fallback = Some(Rc::new(move |p: Offset| {
                                fallback.borrow_mut().push(format!("fallback {} {}", p.x, p.y))
                            }) as Rc<dyn Fn(Offset)>),
                            items = move |scope: &MenuScope| {
                                let (open, name) = (items.clone(), items.clone());
                                named_args!(scope.Item(
                                    text = "Aç".to_string(),
                                    on_click = move || open.borrow_mut().push("aç".into())
                                ));
                                scope.Separator();
                                named_args!(scope.Menu(
                                    text = "Sırala".to_string(),
                                    content = move |sub: &MenuScope| {
                                        let name = name.clone();
                                        named_args!(sub.Item(
                                            text = "Ada göre".to_string(),
                                            on_click = move || name.borrow_mut().push("ada göre".into())
                                        ));
                                    }
                                ));
                            },
                        )
                        .focusable()
                        .clickable(on_click = move || clicked.borrow_mut().push("tık".into())));
                },
            );
        }),
        IntSize::new(400, 400),
    )
}

fn the_modifier_opens_the_platforms_menu() {
    // A secondary click: the menu handed over at the click (a zero rect in the window), its items as built, the
    // item picked (a submenu's, by its path) run; no click of the card. A primary click: the card's click, no
    // menu. A finger's long press: the menu at the finger, the rest of the gesture not a click. The Menu key and
    // Shift+F10 while the card has the focus: the menu along the card's bounds.
    let heard = log();
    let rule = card_rule(heard.clone());
    let platform = FakePlatform::new(true);
    rule.host().set_callbacks(platform.clone());
    secondary_click(&rule, at(30.0, 70.0));
    let (id, anchor, style, texts) = platform.last();
    assert_eq!((anchor, style), (Rect::from_center(at(30.0, 70.0), 0.0), PlatformContextMenuStyle::Menu));
    assert_eq!(texts, ["Aç", "", "Sırala"]);
    rule.host().platform_context_menu_closed(id, Some(&[2, 0]));
    rule.wait_for_idle();
    assert_eq!(*heard.borrow(), ["ada göre"]);
    primary_click(&rule, at(30.0, 70.0));
    assert_eq!(*heard.borrow(), ["ada göre", "tık"]);
    assert_eq!(platform.count(), 1);
    long_press(&rule, at(100.0, 120.0));
    assert_eq!(platform.count(), 2);
    let (id, anchor, _, _) = platform.last();
    assert_eq!(anchor, Rect::from_center(at(100.0, 120.0), 0.0));
    rule.host().platform_context_menu_closed(id, Some(&[0]));
    rule.wait_for_idle();
    assert_eq!(*heard.borrow(), ["ada göre", "tık", "aç"]);
    rule.on_node_with_tag("kart").request_focus();
    rule.wait_for_idle();
    key(&rule, Key::Menu, KeyModifiers::None);
    assert_eq!(platform.count(), 3);
    assert_eq!(platform.last().1, Rect::from_corners(at(0.0, 50.0), at(200.0, 150.0)));
    rule.host().platform_context_menu_closed(platform.last().0, None);
    key(&rule, Key::F10, KeyModifiers::Shift);
    assert_eq!(platform.count(), 4);
    key(&rule, Key::F10, KeyModifiers::None); // (F10 alone: not the menu's)
    assert_eq!(platform.count(), 4);
    assert_eq!(*heard.borrow(), ["ada göre", "tık", "aç"]);
}

fn the_modifier_calls_its_fallback_where_the_platform_has_no_menu() {
    // No menus of the platform's own: the fallback is called with where the menu was asked for, in the card's
    // coordinates (the click's point; the keyboard's: the card's bottom left).
    let heard = log();
    let rule = card_rule(heard.clone());
    let platform = FakePlatform::new(false);
    rule.host().set_callbacks(platform.clone());
    secondary_click(&rule, at(30.0, 70.0));
    assert_eq!(*heard.borrow(), ["fallback 30 20"]);
    long_press(&rule, at(100.0, 120.0));
    assert_eq!(heard.borrow().last().map(String::as_str), Some("fallback 100 70"));
    rule.on_node_with_tag("kart").request_focus();
    rule.wait_for_idle();
    key(&rule, Key::Menu, KeyModifiers::None);
    assert_eq!(heard.borrow().last().map(String::as_str), Some("fallback 0 100"));
    assert_eq!(platform.count(), 0);
    assert!(!heard.borrow().iter().any(|h| h == "tık"));
}

/// Context menu areas whose menus `PlatformContextMenuRepresentation` shows.
fn areas_rule(heard: Rc<RefCell<Vec<String>>>) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let h = heard.clone();
            let representation: Rc<dyn ContextMenuRepresentation> =
                remember(|| Rc::new(PlatformContextMenuRepresentation::default()) as Rc<dyn ContextMenuRepresentation>);
            KompozitionLocalProvider(&[LocalContextMenuRepresentation.provides_unequal(representation)], move || {
                let h = h.clone();
                Column(
                    content = move || {
                        Spacer(modifier = Modifier.height(20.dp()));
                        let h = h.clone();
                        ContextMenuArea(
                            items = move || {
                                let (a, b) = (h.clone(), h.clone());
                                vec![
                                    ContextMenuItem::new("Yenile", move || a.borrow_mut().push("yenile".into())),
                                    ContextMenuItem::with_enabled("Sil", false, move || {
                                        b.borrow_mut().push("sil".into())
                                    }),
                                ]
                            },
                            content = || Box(modifier = Modifier.size_wh(300.dp(), 200.dp()).test_tag("alan")),
                        );
                    },
                );
            });
        }),
        IntSize::new(400, 400),
    )
}

fn the_representation_shows_an_areas_menu_as_the_platforms() {
    // A right click in the area: its items handed to the platform at the click (the window's coordinates), no
    // drawn menu; the item picked run and the menu closed; opened again at the same place: shown again.
    let heard = log();
    let rule = areas_rule(heard.clone());
    let platform = FakePlatform::new(true);
    rule.host().set_callbacks(platform.clone());
    let p = at(40.0, bounds(&rule, "alan").top + 30.0);
    secondary_click(&rule, p);
    assert_eq!(rule.host().overlay_count(), 0);
    let (id, anchor, _, texts) = platform.last();
    assert_eq!(anchor, Rect::from_center(p, 0.0));
    assert_eq!(texts, ["Yenile", "Sil"]);
    rule.host().platform_context_menu_closed(id, Some(&[0]));
    rule.wait_for_idle();
    assert_eq!(*heard.borrow(), ["yenile"]);
    secondary_click(&rule, p);
    assert_eq!(platform.count(), 2);
    rule.host().platform_context_menu_closed(platform.last().0, None);
    rule.wait_for_idle();
    secondary_click(&rule, at(50.0, p.y + 10.0));
    assert_eq!(platform.count(), 3);
    assert_eq!(*heard.borrow(), ["yenile"]);
}

fn the_representation_falls_back_where_the_platform_has_no_menu() {
    // No menus of the platform's own: the area's menu drawn by the fallback (KompozR's: a popup), its item run.
    let heard = log();
    let rule = areas_rule(heard.clone());
    let platform = FakePlatform::new(false);
    rule.host().set_callbacks(platform.clone());
    let p = at(40.0, bounds(&rule, "alan").top + 30.0);
    secondary_click(&rule, p);
    assert_eq!(rule.host().overlay_count(), 1);
    rule.on_node_with_text("Yenile").perform_click();
    rule.wait_for_idle();
    assert_eq!(*heard.borrow(), ["yenile"]);
    assert_eq!(rule.host().overlay_count(), 0);
    secondary_click(&rule, p);
    assert_eq!(rule.host().overlay_count(), 1);
    assert_eq!(platform.count(), 0);
}

/// What a menu's fallback records: its name and the place.
fn told(heard: &Rc<RefCell<Vec<String>>>, name: &'static str) -> Option<Rc<dyn Fn(Offset)>> {
    let heard = heard.clone();
    Some(Rc::new(move |p: Offset| heard.borrow_mut().push(format!("{name} {} {}", p.x, p.y))))
}

/// A folder's background with a menu of its own, its files with theirs inside it (as a file manager's): a file
/// with a click of its own and the focus (0–50 px down), a file with a long click and no menu (50–100), a file
/// whose long click is inside its menu (100–150: the modifier after the menu's) and one whose menu is inside its
/// long click (150–200: the modifier before it), a selectable text below. Menus with no platform's: fallbacks
/// recorded.
fn folder_rule(heard: Rc<RefCell<Vec<String>>>) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let h = heard.clone();
            Box(
                modifier =
                    Modifier.fill_max_size().platform_context_menu(fallback = told(&h, "klasör"), items = |_| {}),
                content = move || {
                    let h = h.clone();
                    Column(
                        content = move || {
                            let push = |what: &'static str| -> Callback {
                                let h = h.clone();
                                Rc::new(move || h.borrow_mut().push(what.into()))
                            };
                            let (click, long, long_in, long_out) =
                                (push("tık"), push("uzun"), push("içte uzun"), push("dışta uzun"));
                            Box(modifier = Modifier
                                .size_wh(200.dp(), 50.dp())
                                .test_tag("dosya")
                                .platform_context_menu(fallback = told(&h, "dosya"), items = |_| {})
                                .focusable()
                                .clickable(on_click = move || click()));
                            Box(modifier = Modifier
                                .size_wh(200.dp(), 50.dp())
                                .combined_clickable(on_long_click = Some(long), on_click = || {}));
                            Box(modifier = Modifier
                                .size_wh(200.dp(), 50.dp())
                                .platform_context_menu(fallback = told(&h, "içte"), items = |_| {})
                                .combined_clickable(on_long_click = Some(long_in), on_click = || {}));
                            Box(modifier = Modifier
                                .size_wh(200.dp(), 50.dp())
                                .combined_clickable(on_long_click = Some(long_out), on_click = || {})
                                .platform_context_menu(fallback = told(&h, "dışta"), items = |_| {}));
                            SelectionContainer(
                                content = || BasicText("seçilir metin", modifier = Modifier.test_tag("metin")),
                            );
                        },
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    )
}

fn the_innermost_menu_opens() {
    // A right click, a long press and the Menu key on a file: its menu, not the folder's, though the file's click
    // took the finger's press; a primary click its click alone. On the background: the folder's. A long press of a
    // long click with no menu of its own: the long click, not the folder's menu; a long click inside a menu takes
    // the long press, a menu inside a long click (and a right click, which a long click never takes) the menu. A
    // long press of the text: its selection, not the folder's menu.
    let heard = log();
    let rule = folder_rule(heard.clone());
    rule.host().set_callbacks(FakePlatform::new(false));
    let take = || std::mem::take(&mut *heard.borrow_mut());
    secondary_click(&rule, at(30.0, 20.0));
    assert_eq!(take(), ["dosya 30 20"]);
    long_press(&rule, at(40.0, 25.0));
    assert_eq!(take(), ["dosya 40 25"]);
    primary_click(&rule, at(30.0, 20.0));
    assert_eq!(take(), ["tık"]);
    rule.on_node_with_tag("dosya").request_focus();
    rule.wait_for_idle();
    key(&rule, Key::Menu, KeyModifiers::None);
    assert_eq!(take(), ["dosya 0 50"]);
    secondary_click(&rule, at(300.0, 300.0));
    assert_eq!(take(), ["klasör 300 300"]);
    long_press(&rule, at(300.0, 320.0));
    assert_eq!(take(), ["klasör 300 320"]);
    long_press(&rule, at(30.0, 70.0));
    assert_eq!(take(), ["uzun"]);
    secondary_click(&rule, at(30.0, 70.0));
    assert_eq!(take(), ["klasör 30 70"]);
    long_press(&rule, at(30.0, 120.0));
    assert_eq!(take(), ["içte uzun"]);
    secondary_click(&rule, at(30.0, 120.0));
    assert_eq!(take(), ["içte 30 20"]);
    long_press(&rule, at(30.0, 170.0));
    assert_eq!(take(), ["dışta 30 20"]);
    let text = bounds(&rule, "metin");
    long_press(&rule, at(text.left + 4.0, text.center().y));
    assert_eq!(take(), Vec::<String>::new());
    secondary_click(&rule, at(text.left + 4.0, text.center().y));
    assert_eq!(take(), Vec::<String>::new()); // (the text's own menu)
}

fn long_press_handlers_act_together_as_in_compose() {
    // A long click and a drag after a long press on one part (the drag's the inner): both act on the long press, as
    // in Compose; a menu around them opens on neither.
    let heard = log();
    let h = heard.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let h = h.clone();
            Box(
                modifier = Modifier.fill_max_size().platform_context_menu(fallback = told(&h, "menü"), items = |_| {}),
                content = move || {
                    let (long, drag) = (h.clone(), h.clone());
                    let long: Callback = Rc::new(move || long.borrow_mut().push("uzun".into()));
                    Box(modifier = Modifier
                        .size(100.dp())
                        .combined_clickable(on_long_click = Some(long), on_click = || {})
                        .pointer_input(0, move |s: PointerInputScope| {
                            let drag = drag.clone();
                            async move {
                                s.detect_drag_gestures_after_long_press(|_, _| {})
                                    .on_drag_start(move |_| drag.borrow_mut().push("sürükleme".into()))
                                    .await
                            }
                        }));
                },
            );
        }),
        IntSize::new(400, 400),
    );
    rule.host().set_callbacks(FakePlatform::new(false));
    long_press(&rule, at(50.0, 50.0));
    let mut heard = heard.borrow().clone();
    heard.sort();
    assert_eq!(heard, ["sürükleme", "uzun"]);
}

tests!(
    the_innermost_menu_opens,
    long_press_handlers_act_together_as_in_compose,
    the_modifier_opens_the_platforms_menu,
    the_modifier_calls_its_fallback_where_the_platform_has_no_menu,
    the_representation_shows_an_areas_menu_as_the_platforms,
    the_representation_falls_back_where_the_platform_has_no_menu,
);
