//! A video window as a KompozR app on Android has one: a renderer drawing straight into an `AndroidExternalSurface`
//! (here the NDK's `ANativeWindow_lock`, as a software renderer would; libmpv's `wid` takes the same surface's
//! `java_surface`) behind the app's own controls, picture-in-picture with an action and the controls hidden there,
//! the screen's brightness, the orientation and the system bars while the player is shown. Elsewhere it lays out the
//! same and shows no picture (the surfaces are Android's).
//!
//! And its check (`cargo xtask android window-check`: a file `kompoz-window-check` in the app's files): each step
//! logged ("kompoz: window check: step <name> …"), the check's tool looking at the screen and the window from outside
//! (the screen's pixels where the app says its parts are, the window's brightness, picture-in-picture entered by
//! itself as the user leaves, its action pressed, the app brought back) and saying it did (a file
//! `kompoz-window-step-<name>`), the app checking what it can see itself (its orientation, its system bars, its
//! picture-in-picture state, the action's press); then "passed" or "FAILED", and the app quits.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod paint;

/// The colours the check finds on the screen: the picture behind the content, the controls over it, the embedded
/// surface's picture, the app's background.
pub const PICTURE: [u8; 4] = [255, 0, 255, 255];
pub const CONTROLS: Color = Color::from_argb(0xFF00C000);
pub const EMBEDDED: [u8; 4] = [0, 255, 255, 255];
pub const BACKGROUND: Color = Color::from_argb(0xFF203040);

/// The app: the player, or its check.
#[kompozable]
pub fn VideoWindowApp() {
    if check_asked() { Check() } else { Player() }
}

/// Whether the check was asked for.
fn check_asked() -> bool {
    kompoz::runtime::environment::var("KOMPOZ_WINDOW_CHECK").is_some_and(|v| v == "1")
        || std::path::Path::new("kompoz-window-check").exists()
}

// ---- The player -----------------------------------------------------------------------------------------------------

/// A player: its picture drawn by a renderer of its own (a colour going round), its controls over it (hidden in
/// picture-in-picture), picture-in-picture entered by a button or by itself as the user leaves, with a play/pause
/// action; brightness, a landscape lock and immersive full screen while it is shown.
#[kompozable]
fn Player() {
    let activity = LocalActivity.current();
    let in_pip = remember_is_in_pip_mode();
    let playing = remember(|| mutable_state_of(true));
    let brightness = remember(|| mutable_state_of(WindowManagerLayoutParams::BRIGHTNESS_OVERRIDE_NONE));
    let landscape = remember(|| mutable_state_of(false));
    let immersive = remember(|| mutable_state_of(false));
    // The window's parameters: a 16:9 window entered by itself as the user leaves, with the play/pause action.
    let (a, p) = (activity.clone(), playing.clone());
    LaunchedEffect(playing.get(), async move {
        let Some(activity) = a else { return };
        let pp = p.clone();
        let icon = if p.get() { "ic_media_pause" } else { "ic_media_play" };
        let toggle =
            RemoteAction(RemoteActionIcon::create_with_resource("android", icon), "Play", "Play or pause", move || {
                pp.set(!pp.get());
            });
        let params = PictureInPictureParamsBuilder()
            .set_aspect_ratio(Some(Rational(16, 9)))
            .set_auto_enter_enabled(true)
            .set_seamless_resize_enabled(false)
            .set_actions(vec![toggle])
            .build();
        activity.set_picture_in_picture_params(&params);
    });
    let mut window = Modifier.fill_max_size().background(Color::Black).screen_brightness(brightness.get());
    if landscape.get() {
        window = window.screen_orientation(ActivityInfo::SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
    }
    if immersive.get() {
        window = window.hide_system_bars();
    }
    let p = playing.clone();
    Column(
        modifier = window,
        content = move || {
            let p = p.clone();
            AndroidExternalSurface(
                modifier = Modifier.fill_max_width().aspect_ratio(16.0 / 9.0).picture_in_picture_source_rect_hint(),
                on_init = move |scope| {
                    let p = p.clone();
                    scope.on_surface(move |_, surface, width, height| {
                        let p = p.clone();
                        async move {
                            let size = Rc::new(Cell::new((width, height)));
                            let s = size.clone();
                            surface.on_changed(move |_, w, h| s.set((w, h)));
                            let mut hue = 0.0_f32;
                            while surface.is_valid() {
                                if p.get() {
                                    hue = (hue + 2.0) % 360.0;
                                }
                                let c = Color::hsv(hue, 0.8, 0.9, 1.0);
                                let rgba =
                                    [(c.red() * 255.0) as u8, (c.green() * 255.0) as u8, (c.blue() * 255.0) as u8, 255];
                                let (w, h) = size.get();
                                paint::fill(&surface, w, h, rgba);
                                delay_ms(33).await;
                            }
                        }
                    });
                },
            );
            if !in_pip {
                let a = activity.clone();
                Row(content = move || {
                    let a = a.clone();
                    Button(
                        on_click = move || {
                            if let Some(activity) = &a {
                                activity.enter_picture_in_picture_mode(&PictureInPictureParamsBuilder().build());
                            }
                        },
                        content = || Text("PiP"),
                    );
                    let b = brightness.clone();
                    Button(
                        on_click = move || b.set(if b.get() < 0.0 { 0.2 } else { (b.get() + 0.4).min(1.0) }),
                        content = || Text("Brighter"),
                    );
                    let l = landscape.clone();
                    Button(on_click = move || l.set(!l.get()), content = || Text("Rotate"));
                    let i = immersive.clone();
                    Button(on_click = move || i.set(!i.get()), content = || Text("Full"));
                });
            }
        },
    );
}

// ---- The check ------------------------------------------------------------------------------------------------------

fn say(what: &str) {
    kompoz::platform::system::log(&format!("kompoz: window check: {what}"));
}

/// Waits (50 ms at a time, `seconds` at most) for `done`.
async fn until(what: &str, seconds: u32, done: impl Fn() -> bool) -> Result<(), String> {
    for _ in 0..seconds * 20 {
        if done() {
            return Ok(());
        }
        delay_ms(50).await;
    }
    Err(format!("timed out waiting for {what}"))
}

/// Says step `name` (with what the tool needs), then waits for the tool to say it looked (its file).
async fn step(name: &str, details: &str) -> Result<(), String> {
    say(&format!("step {name} {details}"));
    let file = format!("kompoz-window-step-{name}");
    until(&format!("the tool's {file}"), 120, || std::path::Path::new(&file).exists()).await
}

/// What the check's composition shows and reads, shared with its steps.
#[derive(Default)]
struct Seen {
    /// The surfaces' callbacks, as they came.
    told: RefCell<Vec<String>>,
    /// Where the parts are in the window (px): the picture, the controls, the embedded surface, the background.
    probes: RefCell<String>,
    landscape: Cell<bool>,
    status_bars: Cell<bool>,
    pressed: Cell<bool>,
}

#[kompozable]
fn Check() {
    let seen: Rc<Seen> = remember(Rc::default);
    let surfaces = remember(|| mutable_state_of(true));
    let window = remember(|| mutable_state_of(false));
    let activity = LocalActivity.current();
    let in_pip = remember_is_in_pip_mode();
    let pip = remember(|| Rc::new(Cell::new(false)));
    pip.set(in_pip);
    seen.landscape.set(LocalConfiguration.current().orientation() == Configuration::ORIENTATION_LANDSCAPE);
    seen.status_bars.set(WindowInsets::are_status_bars_visible());
    let (s, su, w, a, pp) = (seen.clone(), surfaces.clone(), window.clone(), activity.clone(), pip.clone());
    LaunchedEffect((), async move {
        match steps(&s, &su, &w, a, &pp).await {
            Ok(()) => say("passed"),
            Err(why) => say(&format!("FAILED: {why}")),
        }
        exit_application();
    });
    let mut root = Modifier.fill_max_size().background(BACKGROUND).screen_brightness(0.25);
    if window.get() {
        root = root.screen_orientation(ActivityInfo::SCREEN_ORIENTATION_LANDSCAPE).hide_system_bars();
    }
    let shown = surfaces.get();
    let s = seen.clone();
    Column(
        modifier = root,
        content = move || {
            Spacer(Modifier.height(80.dp()));
            if !shown {
                return;
            }
            let (told, probes) = (s.clone(), s.clone());
            Box(
                modifier = Modifier
                    .fill_max_width()
                    .height(240.dp())
                    .picture_in_picture_source_rect_hint()
                    .on_globally_positioned(move |c| {
                        let b = c.bounds_in_window();
                        let (cx, top, bottom) = (b.center().x as i32, b.top as i32, b.bottom as i32);
                        // (the picture's middle, well above the controls; the controls' middle; filled in below)
                        let picture = format!("picture={cx},{}", top + (bottom - top) / 3);
                        let controls = format!("controls={cx},{}", bottom - 12);
                        let mut p = probes.probes.borrow_mut();
                        let rest = p
                            .split(' ')
                            .filter(|x| x.starts_with("embedded=") || x.starts_with("background="))
                            .collect::<Vec<_>>()
                            .join(" ");
                        *p = format!("{picture} {controls} {rest}");
                    }),
                content = move || {
                    let told = told.clone();
                    AndroidExternalSurface(
                        modifier = Modifier.fill_max_size(),
                        on_init = move |scope| {
                            let told = told.clone();
                            scope.on_surface(move |_, surface, width, height| {
                                let told = told.clone();
                                async move {
                                    told.told.borrow_mut().push(format!("created {width}x{height}"));
                                    let painted = paint::fill(&surface, width, height, PICTURE);
                                    told.told.borrow_mut().push(format!("painted {painted}"));
                                    let (c, d) = (told.clone(), told.clone());
                                    let s2 = surface.clone();
                                    surface.on_changed(move |_, w, h| {
                                        c.told.borrow_mut().push(format!("changed {w}x{h}"));
                                        paint::fill(&s2, w, h, PICTURE);
                                    });
                                    surface.on_destroyed(move |_| d.told.borrow_mut().push("destroyed".into()));
                                }
                            });
                        },
                    );
                    // The controls, drawn over the picture.
                    Box(modifier =
                        Modifier.align(Alignment::BottomCenter).fill_max_width().height(24.dp()).background(CONTROLS));
                },
            );
            let (told, probes) = (s.clone(), s.clone());
            AndroidEmbeddedExternalSurface(
                modifier = Modifier.padding(16.dp()).size(96.dp()).on_globally_positioned(move |c| {
                    let b = c.bounds_in_window();
                    let mut p = probes.probes.borrow_mut();
                    let kept = p
                        .split(' ')
                        .filter(|x| x.starts_with("picture=") || x.starts_with("controls="))
                        .collect::<Vec<_>>()
                        .join(" ");
                    *p = format!(
                        "{kept} embedded={},{} background={},{}",
                        b.center().x as i32,
                        b.center().y as i32,
                        b.right as i32 + 40,
                        b.center().y as i32
                    );
                }),
                on_init = move |scope| {
                    let told = told.clone();
                    scope.on_surface(move |_, surface, width, height| {
                        let told = told.clone();
                        async move {
                            told.told.borrow_mut().push(format!("embedded {width}x{height}"));
                            paint::fill(&surface, width, height, EMBEDDED);
                        }
                    });
                },
            );
        },
    );
}

async fn steps(
    seen: &Rc<Seen>,
    surfaces: &MutableState<bool>,
    window: &MutableState<bool>,
    activity: Option<Rc<dyn ComponentActivity>>,
    in_pip: &Rc<Cell<bool>>,
) -> Result<(), String> {
    let told = |what: &str| seen.told.borrow().iter().any(|t| t.starts_with(what));
    // The picture behind the content and the embedded one: on the screen (the tool's pixels), the brightness the
    // window's.
    until("the surfaces", 20, || told("painted true") && told("embedded")).await?;
    delay_ms(1500).await; // (the embedded frame drawn, the view made translucent and drawn again)
    say(&format!("surfaces: {:?}", seen.told.borrow()));
    let probes = seen.probes.borrow().clone();
    step("surface", &probes).await?;
    // The surfaces gone: the app's content alone, opaque again (the tool finds the background where the picture was).
    surfaces.set(false);
    until("the surface destroyed", 10, || told("destroyed")).await?;
    delay_ms(1000).await;
    let probes = seen.probes.borrow().clone();
    step("opaque", &probes).await?;
    // The orientation and the system bars, while the window asks for them, and as they were after.
    window.set(true);
    until("landscape without the status bars", 20, || seen.landscape.get() && !seen.status_bars.get()).await?;
    say("landscape, the status bars hidden");
    window.set(false);
    until("portrait with the status bars", 20, || !seen.landscape.get() && seen.status_bars.get()).await?;
    say("portrait, the status bars shown");
    // Picture-in-picture: entered by itself as the user leaves (its parameters' auto-enter), its action pressed, left
    // as the app is brought back; then entered by the app.
    surfaces.set(true);
    until("the surface again", 20, || seen.told.borrow().iter().filter(|t| t.starts_with("painted true")).count() >= 2)
        .await?;
    let Some(activity) = activity else { return Err("no activity".into()) };
    let s = seen.clone();
    let action = RemoteAction(
        RemoteActionIcon::create_with_resource("android", "ic_media_play"),
        "Play",
        "Play video",
        move || {
            // (said at once: the tool presses it until it hears so)
            if !s.pressed.replace(true) {
                say("its action pressed");
            }
        },
    );
    let params = PictureInPictureParamsBuilder()
        .set_auto_enter_enabled(true)
        .set_seamless_resize_enabled(false)
        .set_actions(vec![action])
        .build();
    activity.set_picture_in_picture_params(&params);
    delay_ms(500).await;
    let shown = activity.max_num_picture_in_picture_actions();
    say(&format!("actions shown: {shown}"));
    if shown < 1 {
        return Err("the window shows no actions (getMaxNumPictureInPictureActions)".into());
    }
    step("leave", "").await?;
    until("picture-in-picture", 20, || in_pip.get()).await?;
    say("in picture-in-picture (by itself)");
    step("action", "Play video").await?;
    until("the action's press", 30, || seen.pressed.get()).await?;
    step("back", "").await?;
    until("picture-in-picture left", 20, || !in_pip.get()).await?;
    say("picture-in-picture left");
    let auto_off = PictureInPictureParamsBuilder().set_auto_enter_enabled(false).build();
    activity.set_picture_in_picture_params(&auto_off);
    // (refused while the window's transition out of it runs: asked again until the system takes it, 10 s at most)
    let asked = PictureInPictureParamsBuilder().set_aspect_ratio(Some(Rational(4, 3))).build();
    let mut entered = false;
    for _ in 0..20 {
        if activity.enter_picture_in_picture_mode(&asked) {
            entered = true;
            break;
        }
        delay_ms(500).await;
    }
    if !entered {
        return Err("enterPictureInPictureMode refused".into());
    }
    until("picture-in-picture (asked)", 20, || in_pip.get()).await?;
    say("in picture-in-picture (asked)");
    step("back2", "").await?;
    until("picture-in-picture left again", 20, || !in_pip.get()).await?;
    Ok(())
}

// On Android: this library built as the app's `libvideowindow.so` (a cdylib, by cargo-ndk from the showcase's Gradle
// project with `-Pkompozr.crate=videowindow`).
kompoz::android_app!(kompoz::platform::App::new("KompozR Video Window"), VideoWindowApp);
