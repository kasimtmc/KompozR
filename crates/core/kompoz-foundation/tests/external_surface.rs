//! Android's external surfaces (`AndroidExternalSurface`, `AndroidEmbeddedExternalSurface`) on an engine of the
//! test's: what the engine is told (the parameters, where the composable is, the part that shows), what the app is
//! told as its surface comes, changes and goes (Compose's AndroidExternalSurfaceState's dispatches), the hole left
//! for a surface behind the content, an embedded surface's frames drawn as content; and nothing without an engine
//! (the platforms other than Android).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use common::*;

use kompoz_foundation::external_surface::{
    ExternalSurfaceConfig, ExternalSurfaceEngine, ExternalSurfaceEvents, ExternalSurfaceKind,
    set_external_surface_factory,
};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

/// What the test's engines were told, and the events of the last one made.
#[derive(Default)]
struct Log {
    told: Vec<String>,
    events: Option<ExternalSurfaceEvents>,
}

struct TestEngine {
    log: Rc<RefCell<Log>>,
}

impl ExternalSurfaceEngine for TestEngine {
    fn configure(&mut self, c: &ExternalSurfaceConfig) {
        let size = (c.surface_size.width, c.surface_size.height);
        let told = format!("configure {} {size:?} {:?} {}", c.is_opaque, c.z_order, c.is_secure);
        self.log.borrow_mut().told.push(told);
    }
    fn place(&mut self, bounds: IntRect, visible: Option<IntRect>) {
        let visible = visible.map(|v| (v.left, v.top, v.right, v.bottom));
        let told = format!("place {:?} {visible:?}", (bounds.left, bounds.top, bounds.right, bounds.bottom));
        self.log.borrow_mut().told.push(told);
    }
}

impl Drop for TestEngine {
    fn drop(&mut self) {
        // (as Android's view going: its surface destroyed first)
        let events = self.log.borrow().events.clone();
        if let Some(e) = events {
            e.destroyed();
        }
        self.log.borrow_mut().told.push("dropped".into());
    }
}

/// An engine of the test's set as the platform's; what it is told kept in the log.
fn test_engines() -> Rc<RefCell<Log>> {
    let log = Rc::new(RefCell::new(Log::default()));
    let l = log.clone();
    set_external_surface_factory(Some(Rc::new(move |kind: ExternalSurfaceKind, events: ExternalSurfaceEvents| {
        l.borrow_mut().told.push(format!("made {kind:?}"));
        l.borrow_mut().events = Some(events);
        Some(Box::new(TestEngine { log: l.clone() }) as Box<dyn ExternalSurfaceEngine>)
    })));
    log
}

fn events(log: &Rc<RefCell<Log>>) -> ExternalSurfaceEvents {
    log.borrow().events.clone().expect("an engine")
}

fn told(log: &Rc<RefCell<Log>>) -> Vec<String> {
    std::mem::take(&mut log.borrow_mut().told)
}

fn a_surface_is_told_its_composables_parameters_and_place() {
    let log = test_engines();
    let shown = mutable_state_of(true);
    let secure = mutable_state_of(false);
    let (shown_read, secure_read) = (shown.clone(), secure.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (shown, secure) = (&shown_read, &secure_read);
        if shown.get() {
            Box(
                modifier = Modifier.size(100.dp()).padding(10.dp()),
                content = || {
                    AndroidExternalSurface(
                        modifier = Modifier.size_wh(40.dp(), 30.dp()),
                        is_opaque = false,
                        surface_size = IntSize::new(64, 48),
                        z_order = AndroidExternalSurfaceZOrder::MediaOverlay,
                        is_secure = secure.get(),
                        on_init = |_| {},
                    );
                },
            );
        }
    }));
    rule.wait_for_idle();
    assert_eq!(
        told(&log),
        [
            "made Composited",
            "configure false (64, 48) MediaOverlay false",
            "place (10, 10, 50, 40) Some((0, 0, 40, 30))",
        ]
    );
    // Told again only as they change.
    secure.set(true);
    rule.wait_for_idle();
    assert_eq!(told(&log), ["configure false (64, 48) MediaOverlay true"]);
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(told(&log), ["dropped"]);
    set_external_surface_factory(None);
}

fn the_part_that_shows_follows_the_composable() {
    // Scrolled: the part of it inside the viewport (from its top left), none once it is out of it.
    let log = test_engines();
    let scroll = Rc::new(RefCell::new(None::<ScrollState>));
    let s = scroll.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let state = remember_scroll_state();
        *s.borrow_mut() = Some(state.clone());
        Column(
            modifier = Modifier.size(100.dp()).vertical_scroll(&state),
            content = || {
                Spacer(Modifier.size_wh(100.dp(), 50.dp()));
                AndroidExternalSurface(modifier = Modifier.size_wh(100.dp(), 100.dp()), on_init = |_| {});
                Spacer(Modifier.size_wh(100.dp(), 200.dp()));
            },
        );
    }));
    rule.wait_for_idle();
    let first = told(&log);
    assert_eq!(first.last().map(String::as_str), Some("place (0, 50, 100, 150) Some((0, 0, 100, 50))"));
    let state = scroll.borrow().clone().expect("its scroll state");
    rule.run_on_idle(|| {
        state.dispatch_raw_delta(60.0);
    });
    rule.wait_for_idle();
    assert_eq!(told(&log), ["place (0, -10, 100, 90) Some((0, 10, 100, 100))"]);
    rule.run_on_idle(|| {
        state.dispatch_raw_delta(150.0);
    });
    rule.wait_for_idle();
    assert_eq!(told(&log), ["place (0, -160, 100, -60) None"]);
    drop(rule);
    set_external_surface_factory(None);
}

fn the_app_is_told_as_its_surface_comes_changes_and_goes() {
    // Compose's dispatches: on_surface in place (a coroutine of the composition's scope), on_changed only for
    // another size, on_destroyed before the coroutine is cancelled; a new surface after the background.
    let log = test_engines();
    let heard = Rc::new(RefCell::new(Vec::<String>::new()));
    let h = heard.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let h = h.clone();
        AndroidExternalSurface(
            modifier = Modifier.size(50.dp()),
            on_init = move |scope| {
                let h = h.clone();
                scope.on_surface(move |coroutine, surface, width, height| {
                    let h = h.clone();
                    async move {
                        h.borrow_mut()
                            .push(format!("surface {:#x} {width}x{height}", surface.native_window() as usize));
                        let (c, d) = (h.clone(), h.clone());
                        surface.on_changed(move |s, w, hgt| {
                            c.borrow_mut().push(format!("changed {w}x{hgt} {}", s.is_valid()))
                        });
                        surface.on_destroyed(move |s| d.borrow_mut().push(format!("destroyed {}", s.is_valid())));
                        // (a child of its coroutine: cancelled as the surface goes)
                        let w = h.clone();
                        coroutine.launch(async move {
                            let _done = Finally(w);
                            std::future::pending::<()>().await;
                        });
                        std::future::pending::<()>().await;
                    }
                });
            },
        );
    }));
    rule.wait_for_idle();
    let e = events(&log);
    rule.run_on_idle(|| e.created(AndroidSurface::new(0x10, 0x20, 0x30), 640, 480));
    assert_eq!(*heard.borrow(), ["surface 0x10 640x480"]);
    rule.run_on_idle(|| e.changed(640, 480)); // (the same size: not told)
    rule.run_on_idle(|| e.changed(320, 240));
    rule.run_on_idle(|| e.destroyed());
    rule.wait_for_idle();
    assert_eq!(*heard.borrow(), ["surface 0x10 640x480", "changed 320x240 true", "destroyed true", "child ended"]);
    heard.borrow_mut().clear();
    // Back from the background: another surface, the callbacks the new one's.
    rule.run_on_idle(|| e.created(AndroidSurface::new(0x40, 0x50, 0x30), 320, 240));
    rule.run_on_idle(|| e.changed(320, 240)); // (its first size: not a change)
    assert_eq!(*heard.borrow(), ["surface 0x40 320x240"]);
    drop(rule); // (the composable gone: its engine dropped, the surface destroyed)
    assert_eq!(*heard.borrow(), ["surface 0x40 320x240", "destroyed true", "child ended"]);
    set_external_surface_factory(None);
}

/// Says the coroutine it is in ended.
struct Finally(Rc<RefCell<Vec<String>>>);

impl Drop for Finally {
    fn drop(&mut self) {
        self.0.borrow_mut().push("child ended".into());
    }
}

fn a_surface_behind_the_content_has_a_hole_left_for_it() {
    // Behind (and MediaOverlay): what was drawn under the composable cleared, what is drawn after it over the
    // picture; OnTop: no hole (nothing shows over it anyway).
    let _log = test_engines();
    let order = mutable_state_of(AndroidExternalSurfaceZOrder::Behind);
    let order_read = order.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let order = &order_read;
        Box(
            modifier = Modifier.size(100.dp()).background(Color::Blue),
            content = || {
                AndroidExternalSurface(
                    modifier = Modifier.size_wh(80.dp(), 60.dp()),
                    z_order = order.get(),
                    on_init = |_| {},
                );
                Box(modifier = Modifier.size(20.dp()).background(Color::Red));
            },
        );
    }));
    rule.wait_for_idle();
    let c = rule.draw();
    assert_eq!(c.rect_blends, [BlendMode::SrcOver, BlendMode::Clear, BlendMode::SrcOver]);
    assert_eq!(c.rects[1], Rect::new(0.0, 0.0, 80.0, 60.0));
    assert_eq!(c.rect_colors[2], Color::Red); // (over the hole)
    order.set(AndroidExternalSurfaceZOrder::MediaOverlay);
    rule.wait_for_idle();
    assert_eq!(rule.draw().rect_blends, [BlendMode::SrcOver, BlendMode::Clear, BlendMode::SrcOver]);
    order.set(AndroidExternalSurfaceZOrder::OnTop);
    rule.wait_for_idle();
    assert_eq!(rule.draw().rect_blends, [BlendMode::SrcOver, BlendMode::SrcOver]);
    drop(rule);
    set_external_surface_factory(None);
}

fn without_an_engine_nothing_is_shown_nor_told() {
    // Off Android: laid out as told, no hole, on_surface never called.
    set_external_surface_factory(None);
    let called = Rc::new(RefCell::new(false));
    let c = called.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let c = c.clone();
        Box(
            modifier = Modifier.background(Color::Blue),
            content = || {
                AndroidExternalSurface(
                    modifier = Modifier.size_wh(80.dp(), 60.dp()).test_tag("video"),
                    on_init = move |s| {
                        let c = c.clone();
                        s.on_surface(move |_, _, _, _| {
                            *c.borrow_mut() = true;
                            async {}
                        });
                    },
                );
                AndroidEmbeddedExternalSurface(modifier = Modifier.size(10.dp()), on_init = |_| {});
            },
        );
    }));
    rule.wait_for_idle();
    let bounds = rule.on_node_with_tag("video").get_unclipped_bounds_in_root();
    assert_eq!((bounds.width(), bounds.height()), (80.0, 60.0));
    let c = rule.draw();
    assert_eq!(c.rect_blends, [BlendMode::SrcOver]);
    assert!(c.drawn_images.is_empty());
    assert!(!*called.borrow());
}

fn an_embedded_surface_is_drawn_as_content() {
    // Its frames drawn stretched over the composable, through its transform, clipped to it; the newest one each frame.
    let log = test_engines();
    let transform = mutable_state_of(None::<Matrix>);
    let transform_read = transform.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let transform = &transform_read;
        AndroidEmbeddedExternalSurface(
            modifier = Modifier.size_wh(100.dp(), 50.dp()),
            is_opaque = false,
            transform = transform.get(),
            on_init = |_| {},
        );
    }));
    rule.wait_for_idle();
    assert_eq!(
        told(&log),
        ["made Embedded", "configure false (0, 0) Behind false", "place (0, 0, 100, 50) Some((0, 0, 100, 50))",]
    );
    let e = events(&log);
    assert!(rule.draw().drawn_images.is_empty()); // (no frame yet)
    let red = [255u8, 0, 0, 255].repeat(4 * 2);
    rule.run_on_idle(|| e.frame(4, 2, &red));
    rule.wait_for_idle();
    let c = rule.draw();
    assert_eq!(c.drawn_images.len(), 1);
    assert_eq!((c.drawn_images[0].width(), c.drawn_images[0].height()), (4, 2));
    assert_eq!(c.image_sources[0], Rect::new(0.0, 0.0, 4.0, 2.0));
    assert_eq!(c.image_destinations[0], Rect::new(0.0, 0.0, 100.0, 50.0));
    assert_eq!(c.clips.first().copied(), Some(Rect::new(0.0, 0.0, 100.0, 50.0)));
    assert!(c.transforms.is_empty());
    let mut m = Matrix();
    m.scale(0.5, 1.0, 1.0);
    transform.set(Some(m));
    rule.wait_for_idle();
    let c = rule.draw();
    assert_eq!(c.transforms.len(), 1);
    assert_eq!(c.transforms[0].values[0], 0.5);
    drop(rule);
    set_external_surface_factory(None);
}

tests!(
    a_surface_is_told_its_composables_parameters_and_place,
    the_part_that_shows_follows_the_composable,
    the_app_is_told_as_its_surface_comes_changes_and_goes,
    a_surface_behind_the_content_has_a_hole_left_for_it,
    without_an_engine_nothing_is_shown_nor_told,
    an_embedded_surface_is_drawn_as_content,
);
