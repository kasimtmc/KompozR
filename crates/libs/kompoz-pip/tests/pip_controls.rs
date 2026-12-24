//! (stage 19; stage 20 U2: here, the controls kompoz-pip's) The picture-in-picture window's frame
//! (kompoz-platform's PipWindowFrame, the library's controls in it) in a test rule: without actions of the app's, the
//! app's media session's play/pause, previous and next (as it has them) — the controls over
//! kompoz_platform::backend's active media, which kompoz-media-session provides as it is linked —, following and
//! driving the playback, by the mouse and by a finger; the app's actions winning over them.

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_media_engine::MediaPlaybackState;
use kompoz_platform::{PipOverlay, PipRequest, PipWindowFrame, WindowActions};
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::Modifier;
use kompoz_ui::input::PointerButton;
use kompoz_ui::semantics::Role;
use kompoz_ui::strings::Strings;
use std::cell::RefCell;
use std::rc::Rc;

fn button<'a>(rule: &'a KompozTestRule, label: &str) -> SemanticsNodeInteraction<'a> {
    rule.on_node_with(has_content_description(label, false, false).and(has_role(Role::Button)), false)
}

/// (stage 19) A session that shows nothing: the system's controls aren't the test's.
struct QuietSession;

impl kompoz_media_session::PlatformMediaSession for QuietSession {
    fn update(&self, _: &kompoz_media_session::SessionState) {}
    fn start(&self, _: Rc<dyn Fn(kompoz_media_session::SessionCommand)>) {}
    fn release(&self) {}
}

/// (stage 19) The picture-in-picture window's frame over a content playing a playlist of the test engine's (bound to
/// a media session while `bound`), its parameters' actions `actions`, its controls shown by the mouse over it where
/// `hover`; what its controls ask, logged.
fn pip_framed(
    actions: Vec<kompoz_lifecycle::RemoteAction>,
    bound: MutableState<bool>,
    hover: bool,
    requests: &Rc<RefCell<Vec<PipRequest>>>,
) -> (KompozTestRule, Rc<kompoz_media_engine::test_engine::TestEngine>, MediaPlaybackState) {
    use kompoz_media_engine::{InitialPlayerState, MediaItem, create_media_playback_state};
    // (the library's backend, as it gives it as an app starts)
    kompoz_platform::set_pip_backend(Some(kompoz_pip::backend()));
    let engine = kompoz_media_engine::test_engine::TestEngine::new();
    engine.install();
    kompoz_media_session::set_platform_media_session_factory(Some(Rc::new(|| {
        Rc::new(QuietSession) as Rc<dyn kompoz_media_session::PlatformMediaSession>
    })));
    let made: Rc<RefCell<Option<MediaPlaybackState>>> = Rc::default();
    let log = requests.clone();
    let act: Rc<dyn Fn(PipRequest)> = Rc::new(move |r| log.borrow_mut().push(r));
    let params = kompoz_lifecycle::PictureInPictureParamsBuilder().set_actions(actions).build();
    let overlay = PipOverlay::of(&params);
    let window: WindowActions = Rc::new(|_, _| {});
    let content: Rc<dyn Content> = Rc::new(kompozable_lambda!(|| {
        Box(modifier = Modifier.fill_max_size().test_tag("content"));
    }));
    let m = made.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let playback = remember(create_media_playback_state);
        *m.borrow_mut() = Some(playback.clone());
        if bound.get() {
            kompoz_media_session::MediaSessionEffect(playback);
        }
        PipWindowFrame(
            None,
            "Video".to_string(),
            window.clone(),
            None,
            Some((overlay.clone(), act.clone())),
            content.clone(),
        );
    }));
    rule.wait_for_idle();
    let playback = made.borrow().clone().expect("composed");
    let items = vec![MediaItem::new("https://example.org/a.mp4"), MediaItem::new("https://example.org/b.mp4")];
    kompoz_runtime::named_args!(playback.set_playlist(
        items,
        start_index = 0,
        initializeplayer_state = InitialPlayerState::PAUSE
    ));
    rule.wait_for_idle();
    engine.last().ready(10_000, 0, 0);
    rule.wait_for_idle();
    // (the pointer over the window: its controls shown)
    if hover {
        rule.on_root().perform_mouse_input(|m| m.move_to(Offset::new(60.0, 60.0)));
    }
    rule.wait_for_idle();
    (rule, engine, playback)
}

/// The button labelled `label` clicked by the mouse (the pointer kept over the window: its controls stay shown).
fn pressed(rule: &KompozTestRule, label: &str) {
    button(rule, label).perform_mouse_input(|m| {
        let at = m.center();
        m.click_with(at, PointerButton::Primary);
    });
}

fn pip_finish(rule: KompozTestRule, playback: MediaPlaybackState) {
    playback.dispose();
    drop(rule);
    kompoz_media_session::set_platform_media_session_factory(None);
    kompoz_media_engine::set_playback_engine_factory(None);
}

fn pip_without_actions_shows_the_media_sessions_controls() {
    let requests: Rc<RefCell<Vec<PipRequest>>> = Rc::default();
    let bound = mutable_state_of(true);
    let (rule, _engine, playback) = pip_framed(Vec::new(), bound.clone(), true, &requests);
    button(&rule, "Expand").assert_exists();
    // Paused at the first of two items: play and next, no previous.
    button(&rule, "Play").assert_exists();
    button(&rule, "Pause").assert_does_not_exist();
    button(&rule, "Next").assert_exists();
    button(&rule, "Previous").assert_does_not_exist();
    // Play drives the session: it plays, the button pause now.
    pressed(&rule, "Play");
    rule.wait_for_idle();
    assert!(playback.is_playing());
    button(&rule, "Pause").assert_exists();
    button(&rule, "Play").assert_does_not_exist();
    // The playback paused elsewhere (the app's own button): play again.
    playback.pause();
    rule.wait_for_idle();
    button(&rule, "Play").assert_exists();
    // Next: the second item, previous now there and next gone.
    pressed(&rule, "Next");
    rule.wait_for_idle();
    assert_eq!(playback.current_index(), 1);
    button(&rule, "Previous").assert_exists();
    button(&rule, "Next").assert_does_not_exist();
    pressed(&rule, "Previous");
    rule.wait_for_idle();
    assert_eq!(playback.current_index(), 0);
    // In the app's language.
    rule.host().set_strings(Strings::turkish());
    rule.wait_for_idle();
    button(&rule, "Oynat").assert_exists();
    button(&rule, "Sonraki").assert_exists();
    rule.host().set_strings(Strings::english());
    // The session closed (its effect gone): no media controls.
    bound.set(false);
    rule.wait_for_idle();
    button(&rule, "Play").assert_does_not_exist();
    button(&rule, "Next").assert_does_not_exist();
    button(&rule, "Expand").assert_exists();
    assert!(requests.borrow().is_empty(), "the session's buttons ask nothing of the window");
    pip_finish(rule, playback);
}

fn pip_controls_answer_a_finger() {
    let requests: Rc<RefCell<Vec<PipRequest>>> = Rc::default();
    let (rule, _engine, playback) = pip_framed(Vec::new(), mutable_state_of(true), false, &requests);
    // (no pointer over it: hidden until a tap)
    button(&rule, "Play").assert_does_not_exist();
    rule.on_root().perform_touch_input(|t| t.click_with(Offset::new(60.0, 60.0)));
    rule.main_clock().advance_time_by(500);
    rule.wait_for_idle();
    button(&rule, "Play").perform_touch_input(|t| {
        let at = t.center();
        t.click_with(at);
    });
    rule.wait_for_idle();
    assert!(playback.is_playing());
    button(&rule, "Pause").assert_exists();
    pip_finish(rule, playback);
}

fn pip_actions_of_the_app_win_over_the_session() {
    let requests: Rc<RefCell<Vec<PipRequest>>> = Rc::default();
    let icon = kompoz_lifecycle::RemoteActionIcon::create_with_resource("android", "ic_media_ff");
    let action = kompoz_lifecycle::RemoteAction(icon, "İleri", "Forward", || {});
    let id = action.id();
    let (rule, _engine, playback) = pip_framed(vec![action], mutable_state_of(true), true, &requests);
    button(&rule, "Forward").assert_exists();
    button(&rule, "Play").assert_does_not_exist();
    button(&rule, "Next").assert_does_not_exist();
    pressed(&rule, "Forward");
    rule.wait_for_idle();
    assert_eq!(*requests.borrow(), [PipRequest::Action(id)]);
    assert!(!playback.is_playing());
    pip_finish(rule, playback);
}

fn main() {
    kompoz_runtime::set_ui_thread();
    let tests: &[(&str, fn())] = &[
        (
            "pip_without_actions_shows_the_media_sessions_controls",
            pip_without_actions_shows_the_media_sessions_controls,
        ),
        ("pip_actions_of_the_app_win_over_the_session", pip_actions_of_the_app_win_over_the_session),
        ("pip_controls_answer_a_finger", pip_controls_answer_a_finger),
    ];
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = 0;
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        let ok = std::panic::catch_unwind(test).is_ok();
        failed += usize::from(!ok);
        println!("{} {name}", if ok { "ok    " } else { "FAILED" });
    }
    if failed > 0 {
        std::process::exit(1);
    }
}
