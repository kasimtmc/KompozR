//! The Wayland platform on a real compositor (`KOMPOZ_DISPLAY_TESTS=1`; skipped otherwise): KDE's kwin_wayland
//! with a virtual output and no screen locker (else it starts locked while the desktop is, and the window stays
//! suspended), or as `KOMPOZ_TEST_COMPOSITOR` says: `kwin` (the default), `weston` (Weston's headless backend, as CI
//! runs it: lavapipe's WSI presents through wl_shm, which needs no GPU), (stage 20) `sway` (wlroots' headless backend:
//! wlr-data-control, as CI runs the clipboard's writes on it), or a command taking `--socket NAME`; on a
//! session bus and a configuration of its own (kwin writes its outputs' settings: never into the user's), running
//! the Counter in a
//! process of its own (this test run again) with a script: shots before and after a click on its button and after a
//! resize, the GPU's validation on. On lavapipe, on the Intel GPU where there is one, and with the compositor's
//! cursor-shape, fractional-scale, viewporter and decoration globals ignored (the fallbacks: the theme's cursor,
//! the whole buffer scale, KompozR's decorations). Checks: the app ran and quit as its script says, the click changed
//! what is shown, the resized frame is the new size, no validation errors, the connection never broke. And with
//! KompozR's decorations asked for, its title bar: drawn across the top in the system's colors (the baseline light
//! scheme: no desktop services), double-clicked to maximize the window and again to restore it, its close button
//! ending the app. And an editor's input sessions (what a focused text field opens) on the compositor's text-input-v3, the protocol's traffic logged
//! (`WAYLAND_DEBUG`): enabled with the field's text, kind and caret, its changes (more than the protocol's 4000 bytes:
//! cut around the caret) told and committed, another field enabled afresh, disabled at the end; the tablet seat asked
//! for. (No input method or tablet can be scripted on the compositor: what they send is unit-tested.) And two
//! windows on one connection: a click opening a `Window` of its own (its own toplevel, drawn by a device of its own,
//! at its state's size), a script reaching it by its title, its own title bar's close (KompozR's decorations) its
//! `on_close_request`, the main window going on. And a transparent, undecorated window with an icon and a menu
//! bar (xdg-toplevel-icon, KDE's appmenu where a global menu's registrar is on the session bus): see-through where
//! it draws nothing, its menu bar drawn and driven by the keyboard, or left to the global menu (its shortcut still
//! the app's), no protocol error. (stage 20) And a transparent window's backdrop: ext-background-effect's blur region
//! (its rounded corners as rectangles), or KDE's own blur, asked for where the compositor offers it (`WAYLAND_DEBUG`),
//! the content told whether it is blurred. And an undecorated transparent window with rounded corners (14 dp) and
//! a shadow of KompozR's own over the main window, read back from what kwin shows (spectacle through the test kwin's
//! own session bus: its ScreenShot2): the shadow following the rounded corners (no rectangular corner of it outside
//! them), nothing of the window outside them, its input region the rounded window (more than one rectangle) and its
//! geometry the window without the room for its shadow; with its shadow off, none at all. (stage 20) The backdrop's window
//! framed by a `WindowFrameStyle` (its shadow's room outside the blur region, none of the shadow under the glass); a
//! decorated transparent window's blur (xdg-decoration's server mode, the region its whole surface, its content
//! translucent, kwin's frame round it); the pointer hidden over a window (`PointerIcon::Hidden`: kwin's fake input
//! moving its pointer there, `wl_pointer.set_cursor` without a surface). And a window hidden to the tray and shown
//! again from the tray's menu, three times (support/hide_to_tray.rs: the test the desktop's tray on a D-Bus of its
//! own): its toplevel destroyed, then a new one with a frame of it presented (`WAYLAND_DEBUG`), its state kept.
//! (stage 20) And a desktop portal's dialog over the app that asked for it: the main window's exported handle imported
//! (xdg-foreign's `zxdg_importer_v2`) and made the dialog's parent before it shows, the compositor keeping it; without
//! the importer, or with a handle the compositor doesn't know, the dialog open all the same, unparented; its title bar
//! Close alone, its double click not maximizing it.

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_platform::App;

// (stage 20 U2: the activity's picture-in-picture is the kompoz-pip library's, started with the app)
kompoz_platform::link_libraries!(kompoz_pip);
// (stage 20) The tray is the KompozR library kompoz-tray's: linked, its start picks the platform's backend.
#[cfg(target_os = "linux")]
kompoz_platform::link_libraries!(kompoz_tray);

#[cfg(target_os = "linux")]
#[path = "support/hide_to_tray.rs"]
mod hide_to_tray;
use kompoz_runtime::*;
use kompoz_text::input::{OffsetMapping, TextFieldValue};
use kompoz_text::{TextRange, TextStyle};
use kompoz_ui::platform::{ImeOptions, KeyboardType, PointerIcon, TextEditState};
use kompoz_ui::semantics::Role;
use kompoz_ui::text::remember_text_measurer;
use kompoz_ui::text_input::{EditCommand, LocalTextInputService, TextInputSession};
use kompoz_ui::{Alignment, Modifier};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The Counter (examples/counter's).
#[kompozable]
fn Counter() {
    let count = remember_saveable(|| mutable_state_of(0));
    Column(
        modifier = Modifier.fill_max_size().background(Color::White).padding(24.dp()),
        vertical_arrangement = Arrangement::spaced_by(16.dp()),
        content = move || {
            Box(
                modifier = Modifier
                    .size_wh(120.dp(), 80.dp())
                    .background(Color::from_argb(0xff3f51b5), shape = Arc::new(RoundedCornerShape(16.dp())))
                    .clickable(role = Some(Role::Button), on_click = move || count.set(count.get() + 1)),
                content_alignment = Alignment::Center,
                content = || {
                    BasicText(
                        "+1",
                        style = TextStyle { font_size: 28.sp(), color: Color::White, ..TextStyle::Default },
                    );
                },
            );
            BasicText(
                format!("Sayaç: {}", count.get()),
                style = TextStyle { font_size: 32.sp(), color: Color::from_argb(0xff1c1b1f), ..TextStyle::Default },
            );
        },
    );
}

/// (stage 19) The clipboard followed: each change logged with how the platform tells them and the text the clipboard
/// holds (read as it is told: through data-control while the window has no keyboard, or wl_data_device).
#[kompozable]
fn ClipboardWatcher() {
    let clipboard = kompoz_ui::platform::LocalClipboard.current();
    let c = clipboard.clone();
    kompoz_ui::clipboard_watch::ClipboardChangedEffect(
        on_change = move || {
            let text = c.get_clip_entry_now().and_then(|e| e.read_text()).unwrap_or_default();
            eprintln!("kompoz-test: clipboard changed ({:?}): {text}", c.watch_support());
        },
    );
    Box(modifier = Modifier.fill_max_size().background(Color::White));
}

/// (stage 19) Another app copying (a client of the test's own, not KompozR's: the data-control protocol sets the
/// selection without a window or the keyboard), its text sent as it is asked for, for `seconds`; false where the
/// compositor has no seat or no data-control (Weston's headless backend: nothing to copy with, nor a keyboard to give
/// the watcher's window).
#[cfg(target_os = "linux")]
fn copy_as_another_app(text: &str, seconds: u64) -> bool {
    use kompoz_platform::linux::wayland::ffi::{Connection, Object};
    use kompoz_platform::linux::wayland::generated::{self as wl, Event as E};
    use std::io::Write as _;
    let connection = Connection::connect().expect("the compositor");
    let registry = connection.display().get_registry().expect("the registry");
    connection.roundtrip().unwrap();
    let (mut ext, mut wlr, mut seat) = (None, None, None);
    while let Some(raw) = connection.take_event() {
        if let Some((_, E::WlRegistry(wl::WlRegistryEvent::Global { name, interface, .. }))) = wl::Event::decode(raw) {
            match interface.as_str() {
                "ext_data_control_manager_v1" => ext = registry.bind::<wl::ExtDataControlManagerV1>(name, 1),
                "zwlr_data_control_manager_v1" => wlr = registry.bind::<wl::ZwlrDataControlManagerV1>(name, 1),
                "wl_seat" if seat.is_none() => seat = registry.bind::<wl::WlSeat>(name, 1),
                _ => {}
            }
        }
    }
    let Some(seat) = seat else { return false };
    // (Kept until the end: the selection is the source's while it lives.)
    let mut kept: Vec<Box<dyn std::any::Any>> = Vec::new();
    let source_id = if let Some(m) = &ext {
        let (device, source) = (m.get_data_device(&seat).unwrap(), m.create_data_source().unwrap());
        source.offer("text/plain;charset=utf-8");
        device.set_selection(Some(&source));
        let id = source.id();
        kept.push(Box::new(device));
        kept.push(Box::new(source));
        id
    } else if let Some(m) = &wlr {
        let (device, source) = (m.get_data_device(&seat).unwrap(), m.create_data_source().unwrap());
        source.offer("text/plain;charset=utf-8");
        device.set_selection(Some(&source));
        let id = source.id();
        kept.push(Box::new(device));
        kept.push(Box::new(source));
        id
    } else {
        return false;
    };
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds) {
        connection.roundtrip().unwrap();
        while let Some(raw) = connection.take_event() {
            let fd = match wl::Event::decode(raw) {
                Some((id, E::ExtDataControlSourceV1(wl::ExtDataControlSourceV1Event::Send { fd, .. })))
                | Some((id, E::ZwlrDataControlSourceV1(wl::ZwlrDataControlSourceV1Event::Send { fd, .. })))
                    if id == source_id =>
                {
                    fd
                }
                _ => continue,
            };
            let _ = std::fs::File::from(fd).write_all(text.as_bytes());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(kept);
    true
}

/// (stage 20) The files the windowless writer copies (they needn't exist: their URIs are what is offered).
const CLIP_FILES: [&str; 2] = ["/tmp/kompoz pano/a b.txt", "/tmp/kompoz pano/çay.txt"];

/// (stage 20) An app with no window open (`application { }` kept running as a tray icon keeps it) copying files,
/// sensitive, through its `LocalClipboard`: what a global shortcut of an app in the tray does. (stage 21) Cut, not
/// copied, where `KOMPOZ_TEST_CLIP_CUT` is set: a file manager's "Cut".
fn clip_writer(_: &kompoz_ui::window::ApplicationScope) {
    kompozable_block!({
        let registry = kompoz_ui::window::LocalWindowRegistry.current().expect("the app's registry");
        let clipboard = kompoz_ui::platform::LocalClipboard.current();
        DisposableEffect((), move || {
            registry.hold_keep_alive(1);
            let items = CLIP_FILES.iter().map(|f| kompoz_ui::clipboard::ClipItem::with_file(f)).collect();
            let metadata = kompoz_ui::clipboard::ClipMetadata::new(vec!["text/uri-list".into()]).with_sensitive(true);
            let entry = kompoz_ui::clipboard::ClipEntry::with_metadata(items, metadata)
                .with_cut(std::env::var_os("KOMPOZ_TEST_CLIP_CUT").is_some());
            clipboard.set_clip_entry_now(Some(entry));
            eprintln!("kompoz-test: copied with no window");
            on_dispose(move || registry.release_keep_alive(1))
        });
    });
}

/// (stage 20) The selection read as another app reads it (a data-control client of the test's own: no window):
/// each type it offers and what it holds as it (`type: bytes`, escaped), printed; the first selection offering
/// `wanted` waited for up to 10 s. False where the compositor has no data-control or no seat.
#[cfg(target_os = "linux")]
fn read_as_another_app(wanted: &str) -> bool {
    use kompoz_platform::linux::wayland::ffi::{Connection, Object, ObjectId};
    use kompoz_platform::linux::wayland::generated::{self as wl, Event as E};
    use std::collections::HashMap;
    use std::io::Read as _;
    use std::os::fd::AsFd as _;
    enum Offer {
        Ext(wl::ExtDataControlOfferV1),
        Wlr(wl::ZwlrDataControlOfferV1),
    }
    let connection = Connection::connect().expect("the compositor");
    let registry = connection.display().get_registry().expect("the registry");
    connection.roundtrip().unwrap();
    let (mut ext, mut wlr, mut seat) = (None, None, None);
    while let Some(raw) = connection.take_event() {
        if let Some((_, E::WlRegistry(wl::WlRegistryEvent::Global { name, interface, .. }))) = wl::Event::decode(raw) {
            match interface.as_str() {
                "ext_data_control_manager_v1" => ext = registry.bind::<wl::ExtDataControlManagerV1>(name, 1),
                "zwlr_data_control_manager_v1" => wlr = registry.bind::<wl::ZwlrDataControlManagerV1>(name, 1),
                "wl_seat" if seat.is_none() => seat = registry.bind::<wl::WlSeat>(name, 1),
                _ => {}
            }
        }
    }
    let Some(seat) = seat else { return false };
    let mut kept: Vec<Box<dyn std::any::Any>> = Vec::new();
    match (&ext, &wlr) {
        (Some(m), _) => kept.push(Box::new(m.get_data_device(&seat).unwrap())),
        (None, Some(m)) => kept.push(Box::new(m.get_data_device(&seat).unwrap())),
        _ => return false,
    }
    // (What the compositor has: a run with the staging protocol ignored needs wlr's.)
    println!("reader: ext {}, wlr {}", ext.is_some(), wlr.is_some());
    let mut offers: HashMap<ObjectId, (Offer, Vec<String>)> = HashMap::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        connection.roundtrip().unwrap();
        let mut selection = None;
        while let Some(raw) = connection.take_event() {
            match wl::Event::decode(raw) {
                Some((_, E::ExtDataControlDeviceV1(wl::ExtDataControlDeviceV1Event::DataOffer { id }))) => {
                    offers.insert(id.id(), (Offer::Ext(id), Vec::new()));
                }
                Some((_, E::ZwlrDataControlDeviceV1(wl::ZwlrDataControlDeviceV1Event::DataOffer { id }))) => {
                    offers.insert(id.id(), (Offer::Wlr(id), Vec::new()));
                }
                Some((o, E::ExtDataControlOfferV1(wl::ExtDataControlOfferV1Event::Offer { mime_type })))
                | Some((o, E::ZwlrDataControlOfferV1(wl::ZwlrDataControlOfferV1Event::Offer { mime_type }))) => {
                    if let Some(offer) = offers.get_mut(&o) {
                        offer.1.push(mime_type);
                    }
                }
                Some((_, E::ExtDataControlDeviceV1(wl::ExtDataControlDeviceV1Event::Selection { id })))
                | Some((_, E::ZwlrDataControlDeviceV1(wl::ZwlrDataControlDeviceV1Event::Selection { id }))) => {
                    selection = id;
                }
                _ => {}
            }
        }
        let Some((offer, types)) = selection.and_then(|id| offers.get(&id)) else { continue };
        if !types.iter().any(|t| t == wanted) {
            continue;
        }
        for t in types {
            let (mut read, write) = std::io::pipe().unwrap();
            match offer {
                Offer::Ext(o) => o.receive(t, write.as_fd()),
                Offer::Wlr(o) => o.receive(t, write.as_fd()),
            }
            drop(write);
            connection.flush().unwrap();
            let mut bytes = Vec::new();
            read.read_to_end(&mut bytes).unwrap();
            println!("{t}: {}", bytes.escape_ascii());
        }
        return true;
    }
    println!("reader: no selection offering {wanted}");
    true
}

/// (stage 20) The windowless writer on `compositor` with `env`, the selection read by another app (the test's own
/// data-control client, and wl-paste where it is installed) 3 s after it starts: what the app logged and what the
/// readers read; none for the readers where the compositor has no data-control (exit code 3).
#[cfg(target_os = "linux")]
fn run_with_reader(compositor: &Compositor, work: &Path, env: &[(&str, &str)]) -> (String, Option<String>) {
    let socket = compositor.socket.clone();
    let reader = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3)); // (the writer up, its copy made)
        let out = Command::new(std::env::current_exe().unwrap())
            .env(CHILD, "clipreader")
            .env("WAYLAND_DISPLAY", &socket)
            .stderr(Stdio::inherit())
            .output()
            .unwrap();
        assert!(out.status.success() || out.status.code() == Some(3), "the reader failed ({})", out.status);
        let mut read = String::from_utf8_lossy(&out.stdout).into_owned();
        // (A real clipboard tool too, where the system has one: wl-clipboard's, as CI installs it.)
        let paste = |args: &[&str]| {
            Command::new("wl-paste").args(args).env("WAYLAND_DISPLAY", &socket).stderr(Stdio::null()).output()
        };
        if out.status.success()
            && let Ok(types) = paste(&["--list-types"])
        {
            read += &format!("wl-paste types: {}\n", String::from_utf8_lossy(&types.stdout).trim().replace('\n', " "));
            if let Ok(files) = paste(&["--no-newline", "--type", "x-special/gnome-copied-files"]) {
                read += &format!("wl-paste gnome: {}\n", files.stdout.escape_ascii());
            }
        }
        out.status.success().then_some(read)
    });
    let out = run_app(compositor, work, "clipwrite", "sleep 9000;quit", env);
    (out, reader.join().unwrap())
}

/// (stage 20) Copied with no window open: through data-control, the files offered as a uri-list (RFC 2483: CRLF,
/// percent-encoded), as GNOME's copied files and as their paths, and with the password managers' hint; served while
/// the app lives. Where the compositor has no data-control (Weston), the app says it can't (no window has the
/// keyboard, or no seat to copy on) and goes on. (stage 21) Files cut: GNOME's `cut` and KDE's mark.
#[cfg(target_os = "linux")]
fn check_clip_write(out: &str, read: Option<String>, wlr_only: bool, cut: bool) {
    assert!(out.contains("kompoz-test: copied with no window"), "no copy made:\n{out}");
    if wlr_only && read.as_deref().is_some_and(|r| r.contains("reader: ext true, wlr false")) {
        println!("  (no wlr-data-control on this compositor: skipped)");
        return;
    }
    let Some(read) = read else {
        assert!(out.contains("kompoz: Wayland: the clipboard"), "no word of the copy refused:\n{out}");
        println!("  (no data-control on this compositor: the copy refused, as logged)");
        return;
    };
    println!("{read}");
    assert!(!out.contains("no window of the app has the keyboard"), "data-control unused:\n{out}");
    let (a, b) = ("file:///tmp/kompoz%20pano/a%20b.txt", "file:///tmp/kompoz%20pano/%C3%A7ay.txt");
    let verb = if cut { "cut" } else { "copy" };
    let mut want = vec![
        format!("text/uri-list: {a}\\r\\n{b}\\r\\n"),
        format!("x-special/gnome-copied-files: {verb}\\n{a}\\n{b}"),
        format!("text/plain;charset=utf-8: {}\\n{}", CLIP_FILES[0], "/tmp/kompoz pano/\\xc3\\xa7ay.txt"),
        "x-kde-passwordManagerHint: secret".to_string(),
    ];
    if cut {
        want.push("application/x-kde-cutselection: 1".to_string());
    } else {
        assert!(!read.contains("application/x-kde-cutselection"), "copied files marked cut:\n{read}");
    }
    for line in want {
        assert!(read.lines().any(|l| l == line), "{line:?} not read:\n{read}");
    }
    if let Some(types) = read.lines().find_map(|l| l.strip_prefix("wl-paste types: ")) {
        for t in ["text/uri-list", "x-special/gnome-copied-files", "x-kde-passwordManagerHint"] {
            assert!(types.split(' ').any(|x| x == t), "wl-paste didn't list {t}: {types}");
        }
        let gnome = format!("wl-paste gnome: {verb}\\n{a}\\n{b}");
        assert!(read.lines().any(|l| l == gnome), "{gnome:?} not read by wl-paste:\n{read}");
    }
}

/// Two windows: the main one white, a click on it opening "İkinci" (200 by 150 dp, red), whose close request takes it
/// out.
#[kompozable]
fn TwoWindows() {
    let shown = remember(|| mutable_state_of(false));
    let toggle = shown.clone();
    Box(modifier = Modifier.fill_max_size().background(Color::White).clickable(on_click = move || toggle.set(true)));
    if shown.get() {
        let hide = shown.clone();
        kompoz_ui::window::Window(
            on_close_request = move || hide.set(false),
            title = "İkinci".to_string(),
            state = kompoz_ui::window::remember_window_state(size = DpSize(200.dp(), 150.dp())),
            content = |_: &kompoz_ui::window::FrameWindowScope| {
                Box(modifier = Modifier.fill_max_size().background(Color::Red));
            },
        );
    }
}

/// (stage 20) A desktop portal's dialog over the app that asked for it: the main window white; once xdg-foreign has
/// exported it (its `wayland:<handle>`, as a portal is handed it), "Diyalog" (200 by 150 dp, red) opened as its child
/// (`Window(foreign_parent)`: the handle `KOMPOZ_TEST_PARENT` names instead, where it is set), Close alone in its
/// title bar (`minimizable`, `maximizable` false).
#[kompozable]
fn PortalDialog() {
    let parent = remember(|| mutable_state_of(None::<String>));
    let platform = kompoz_ui::platform::LocalPlatform.current();
    let found = parent.clone();
    kompoz_coroutines::LaunchedEffect((), async move {
        if let Ok(handle) = std::env::var("KOMPOZ_TEST_PARENT") {
            found.set(Some(handle));
            return;
        }
        // (a compositor without xdg-foreign's exporter, Weston's, exports nothing: a handle of no window's then)
        for _ in 0..25 {
            if let Some(handle) = platform.get().portal_parent_window() {
                found.set(Some(handle));
                return;
            }
            kompoz_coroutines::delay_ms(20).await;
        }
        found.set(Some("wayland:kompoz-not-exported".to_string()));
    });
    Box(modifier = Modifier.fill_max_size().background(Color::White));
    if let Some(handle) = parent.get() {
        kompoz_ui::window::Window(
            on_close_request = || {},
            title = "Diyalog".to_string(),
            minimizable = false,
            maximizable = false,
            foreign_parent = kompoz_ui::window::ForeignParent::parse(&handle),
            state = kompoz_ui::window::remember_window_state(size = DpSize(200.dp(), 150.dp())),
            content = |_: &kompoz_ui::window::FrameWindowScope| {
                Box(modifier = Modifier.fill_max_size().background(Color::Red));
            },
        );
    }
}

/// (stage 20) The portal dialog's script: a shot of the dialog; a double click on its title bar (which may not
/// maximize it) and a shot after.
fn portal_script(work: &Path) -> String {
    format!(
        "wait 120;@Diyalog: shot {0}/dialog.png;@Diyalog: click 60 20;wait 4;@Diyalog: click 60 20;wait 60;\
         @Diyalog: shot {0}/clicked.png;quit",
        work.display()
    )
}

/// (stage 20) The portal dialog's run checked (`WAYLAND_DEBUG`'s traffic): the main window's handle imported and
/// made the dialog's parent before it first showed (`parented`); else (no importer, or a handle the compositor
/// doesn't know: `told`, what the log says) opened unparented all the same. Its title bar (KompozR's decorations,
/// 200 dp wide) Close alone: the bar's own color where Maximize and Minimize would be; its double click leaving it its
/// size. Nothing wrong logged.
fn check_portal(work: &Path, out: &str, parented: bool, told: Option<&str>) {
    for line in ["the connection broke", "GPU validation:", "couldn't be opened", "protocol error", "no window titled"]
    {
        assert!(!out.contains(line), "logged '{line}':\n{out}");
    }
    // (xdg-foreign is KWin's, Mutter's, cosmic-comp's, wlroots'; Weston has neither half: the dialog unparented
    // there, its importer missing told)
    let bound = |name: &str| out.lines().any(|l| l.contains(".bind(") && l.contains(&format!("\"{name}\"")));
    let (exporter, importer) = (bound("zxdg_exporter_v2"), bound("zxdg_importer_v2"));
    let told = if importer {
        told
    } else {
        println!("  (no xdg-foreign on this compositor: the dialog opened unparented)");
        Some("the compositor has no zxdg_importer_v2")
    };
    let parented = parented && exporter && importer;
    let imported = out.lines().find(|l| l.contains("import_toplevel(new id zxdg_imported_v2#"));
    if parented {
        let line = imported.unwrap_or_else(|| panic!("the parent imported:\n{out}"));
        let id = line.split("zxdg_imported_v2#").nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next());
        let id = id.expect("the imported object's id");
        assert!(out.contains(&format!("zxdg_imported_v2#{id}.set_parent_of(wl_surface#")), "made its parent:\n{out}");
        assert!(!out.contains(&format!("zxdg_imported_v2#{id}.destroyed()")), "the compositor kept it:\n{out}");
    }
    if let Some(told) = told {
        assert!(out.contains(told), "'{told}' told:\n{out}");
    }
    let dialog = work.join("dialog.png");
    assert_eq!(png_size(&dialog), (200, 150), "the dialog at its state's size");
    assert!(near(pixel(&dialog, 100, 120), 0xffff0000), "its content below its title bar");
    // (Close's circle round its middle 22 dp from the end; Maximize's and Minimize's places 36 and 72 dp left of it)
    assert!(near(pixel(&dialog, 167, 20), 0xFFE6E0E9), "Close: {:?}", pixel(&dialog, 167, 20));
    for x in [131, 95] {
        assert!(near(pixel(&dialog, x, 20), 0xFFF3EDF7), "no button at {x}: {:?}", pixel(&dialog, x, 20));
    }
    assert_eq!(png_size(&work.join("clicked.png")), (200, 150), "its double click didn't maximize it");
}

/// A transparent, undecorated window of its own with an icon and a menu bar (Dosya: Bitti, Ctrl+B), over the
/// main window (white; green once Bitti ran); its content a red square 40 dp down.
#[kompozable]
fn Extras() {
    let done = remember(|| mutable_state_of(false));
    Box(modifier = Modifier.fill_max_size().background(if done.get() { Color::Green } else { Color::White }));
    let d = done.clone();
    kompoz_ui::window::Window(
        on_close_request = || {},
        title = "Üçüncü".to_string(),
        transparent = true,
        undecorated = true,
        icon = Some(Rc::new(kompoz_ui::draw::ColorPainter(Color::Blue)) as Rc<dyn kompoz_ui::draw::Painter>),
        state = kompoz_ui::window::remember_window_state(size = DpSize(200.dp(), 150.dp())),
        content = move |scope: &kompoz_ui::window::FrameWindowScope| {
            let d = d.clone();
            scope.MenuBar(move |bar: &kompoz_ui::window::MenuBarScope| {
                let d = d.clone();
                bar.Menu(
                    text = "Dosya".to_string(),
                    mnemonic = Some('D'),
                    content = move |m: &kompoz_ui::window::MenuScope| {
                        let d = d.clone();
                        m.Item(
                            text = "Bitti".to_string(),
                            shortcut = Some(kompoz_ui::window::KeyShortcut(kompoz_ui::input::Key::B, ctrl = true)),
                            on_click = move || d.set(true),
                        );
                    },
                );
            });
            Box(modifier = Modifier.padding_sides(top = 40.dp()).size(60.dp()).background(Color::Red));
        },
    );
}

/// (stage 20) A transparent, undecorated window with a backdrop (KompozR's `Window(backdrop = …)`: a blur, its
/// corners 12 dp: `cornerRadius`), over the main window (white): what its content reads of it (`LocalWindowBackdrop`) logged as it
/// changes; a translucent white card, inset 20 dp, its content.
#[kompozable]
fn Backdrop() {
    Box(modifier = Modifier.fill_max_size().background(Color::White));
    kompoz_ui::window::Window(
        on_close_request = || {},
        title = "Buzlu".to_string(),
        transparent = true,
        undecorated = true,
        // (stage 20) its frame as one style: 12 dp corners, the default shadow round it, the blur behind it
        frame_style = kompoz_ui::window::WindowFrameStyle(
            corner_radius = 12.dp(),
            backdrop = kompoz_ui::window::WindowBackdrop::Blur,
        ),
        state = kompoz_ui::window::remember_window_state(size = DpSize(200.dp(), 150.dp())),
        content = |_: &kompoz_ui::window::FrameWindowScope| {
            let info = kompoz_ui::window::LocalWindowBackdrop.current();
            let line = format!("kompoz-test: blurred {} {:?}", info.is_blurred(), info.backdrop().material);
            SideEffect(move || eprintln!("{line}"));
            Box(modifier = Modifier
                .padding(20.dp())
                .fill_max_size()
                .background(Color::White.copy(alpha = 0.5), shape = Arc::new(RoundedCornerShape(12.dp()))));
        },
    );
}

/// The backdrop's script: a shot of the window, quit.
fn backdrop_script(work: &Path) -> String {
    format!("wait 40;@Buzlu: shot {0}/glass.png;wait 5;quit", work.display())
}

/// The backdrop's run checked from the protocol's traffic (`WAYLAND_DEBUG`): with ext-background-effect (KWin 6.5
/// on), its surface's effect asked for and its blur region given — a region of rectangles: its rounded corners'
/// rows inset, the middle the whole width (the window's points at scale 1), all of it inside the window's geometry
/// (stage 20: the window's frame style puts a shadow round it, its room outside the geometry, never blurred) —; else, with
/// KDE's own blur (`ext` false: the staging global ignored), KDE's blur made, its region given and committed; where
/// the compositor has neither, nothing asked. What the content read: blurred where the compositor says it blurs (its
/// capability's event, or KDE's manager there); the window's pixels see-through around the card; nothing wrong
/// logged.
fn check_backdrop(work: &Path, out: &str, ext: bool) {
    for line in ["the connection broke", "GPU validation:", "no window", "couldn't be opened", "protocol error"] {
        assert!(!out.lines().any(|l| l.contains(line)), "logged '{line}':\n{out}");
    }
    let requests: Vec<&str> = out.lines().filter(|l| l.contains(" -> ")).collect();
    let sent = |what: &str| requests.iter().any(|l| l.contains(what));
    assert!(
        out.contains("kompoz-test: blurred false Some(Blur)") || out.contains("kompoz-test: blurred true Some(Blur)")
    );
    let blurred = out.lines().rfind(|l| l.contains("kompoz-test: blurred")).unwrap_or_default().to_string();
    // (12 points' corners: the first row inset 9, whole rows from the 9th — the arc's last rows inset by less than
    // half a point; the window's geometry inside the room for its shadow)
    let geometry: Vec<i32> = requests
        .iter()
        .rev()
        .find_map(|l| l.split_once(".set_window_geometry(").map(|(_, r)| r))
        .map(|r| r.trim_end_matches(')').split(',').filter_map(|n| n.trim().parse().ok()).collect())
        .unwrap_or_default();
    let [gx, gy, gw, gh] = geometry[..] else { panic!("the window's geometry told:\n{out}") };
    println!("  (the window's geometry {gx}, {gy}, {gw} × {gh}: the shadow's room round it)");
    assert!(gx > 0 && gy > 0 && (gw, gh) == (200, 150), "the geometry the window without its shadow's room");
    let (first, middle) = (format!("add({}, {gy}, 182, 1)", gx + 9), format!("add({gx}, {}, 200, 132)", gy + 9));
    let (first, middle) = (first.as_str(), middle.as_str());
    if ext {
        let offered = out.contains("\"ext_background_effect_manager_v1\"");
        let blurs =
            out.lines().any(|l| l.contains("ext_background_effect_manager_v1#") && l.contains("capabilities(1)"));
        if !offered || !blurs {
            println!("  (no ext-background-effect blur on this compositor: nothing asked)");
            assert!(!sent("get_background_effect("), "no effect asked for where it doesn't blur");
            assert!(blurred.contains("blurred false"), "{blurred}");
            return;
        }
        assert!(sent("get_background_effect("), "the surface's effect asked for:\n{out}");
        assert!(sent(".set_blur_region(wl_region#"), "its blur region given");
        assert!(sent(middle), "the region's middle the whole width");
        assert!(sent(first), "its top row inset by the corners");
        assert!(blurred.contains("blurred true"), "the content told it is blurred: {blurred}");
    } else {
        if !out.contains("\"org_kde_kwin_blur_manager\"") {
            println!("  (no KDE blur on this compositor: nothing asked)");
            assert!(!sent("org_kde_kwin_blur_manager#"), "no blur made where there is none");
            assert!(blurred.contains("blurred false"), "{blurred}");
            return;
        }
        assert!(sent("org_kde_kwin_blur_manager#") && sent(".create(new id org_kde_kwin_blur#"), "KDE's blur made");
        assert!(sent(".set_region(wl_region#") && sent("org_kde_kwin_blur#") && sent(".commit()"), "its region given");
        assert!(sent(middle), "the region's middle the whole width");
        assert!(blurred.contains("blurred true"), "the content told it is blurred: {blurred}");
    }
    // Every rectangle of every blur region given inside the geometry (the input region reaches into the shadow's
    // room for the resize band): none of the shadow's room blurred.
    let blur_regions: Vec<(usize, String)> = requests
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            l.contains(".set_blur_region(wl_region#")
                || (l.contains("org_kde_kwin_blur#") && l.contains(".set_region(wl_region#"))
        })
        .filter_map(|(i, l)| {
            let id = l.split_once("(wl_region#")?.1.split(|c: char| !c.is_ascii_digit()).next()?;
            Some((i, format!("wl_region#{id}")))
        })
        .collect();
    assert!(!blur_regions.is_empty(), "a blur region given");
    for (at, region) in &blur_regions {
        let made = requests[..*at].iter().rposition(|l| l.contains(&format!("new id {region}"))).unwrap_or(0);
        for l in requests[made..*at].iter().filter(|l| l.contains(&format!("{region}.add("))) {
            let r: Vec<i32> = l
                .split_once(".add(")
                .map(|(_, r)| r.trim_end_matches(')').split(',').filter_map(|n| n.trim().parse().ok()).collect())
                .unwrap_or_default();
            if let [x, y, w, h] = r[..] {
                assert!(x >= gx && y >= gy && x + w <= gx + gw && y + h <= gy + gh, "a blur rectangle outside: {l}");
            }
        }
    }
    // The shot: the window inside the room for its shadow, see-through around the card (the shadow drawn only
    // outside the window: none of it under the glass).
    let glass = work.join("glass.png");
    let (w, h) = png_size(&glass);
    assert!(w as i32 > gx + gw && h as i32 > gy + gh, "the shot the window and its room: {w} × {h}");
    assert_eq!(
        pixel(&glass, gx as usize + 5, gy as usize + 5)[3],
        0,
        "see-through around the card (blurred behind it)"
    );
    assert_eq!(pixel(&glass, (gx + gw / 2) as usize, gy as usize + 3)[3], 0, "no shadow under the glass");
    let card = pixel(&glass, (gx + 100) as usize, (gy + 75) as usize)[3];
    assert!((100..=160).contains(&card), "the card translucent: alpha {card}");
}

/// (stage 20) A window hiding the pointer all over it (KompozR's `PointerIcon.Hidden`: a full-screen video's idle
/// controls).
#[kompozable]
fn HiddenPointer() {
    Box(modifier = Modifier.fill_max_size().background(Color::White).pointer_hover_icon(PointerIcon::Hidden));
}

/// (stage 20) A decorated transparent window with a backdrop (the system's title bar kept: `Window(transparent = true,
/// backdrop = WindowBackdrop.Blur)`), 200 by 150 dp, its content a translucent blue (35%), over the main window's
/// sharp black and white stripes (8 dp each): blurred behind it, the stripes melt into one grey; not blurred, they
/// show through. What its content reads of the backdrop logged.
#[kompozable]
fn DecoratedGlass() {
    Row(
        modifier = Modifier.fill_max_size(),
        content = || {
            for i in 0..120 {
                let color = if i % 2 == 0 { Color::Black } else { Color::White };
                Box(modifier = Modifier.width(8.dp()).fill_max_height().background(color));
            }
        },
    );
    kompoz_ui::window::Window(
        on_close_request = || {},
        title = "Buzlu çerçeveli".to_string(),
        transparent = true,
        backdrop = kompoz_ui::window::WindowBackdrop::Blur,
        state = kompoz_ui::window::remember_window_state(size = DpSize(200.dp(), 150.dp())),
        content = |_: &kompoz_ui::window::FrameWindowScope| {
            let info = kompoz_ui::window::LocalWindowBackdrop.current();
            let line = format!("kompoz-test: blurred {}", info.is_blurred());
            SideEffect(move || eprintln!("{line}"));
            Box(modifier = Modifier.fill_max_size().background(Color::Blue.copy(alpha = 0.35)));
        },
    );
}

/// (stage 20) An undecorated, transparent, resizable window (160 by 100 dp, blue, its corners rounded by 14 dp; a
/// shadow of KompozR's own, 12 dp round it, unless `KOMPOZ_TEST_NO_SHADOW` says none) over the main window (white).
#[kompozable]
fn Rounded() {
    Box(modifier = Modifier.fill_max_size().background(Color::White));
    let shadow = std::env::var("KOMPOZ_TEST_NO_SHADOW")
        .is_err()
        .then(|| ShapeShadow::new(12.dp(), 0.dp(), DpOffset::Zero, Color::Black, None, 0.6, BlendMode::SrcOver));
    kompoz_ui::window::Window(
        on_close_request = || {},
        title = "Köşeli".to_string(),
        transparent = true,
        undecorated = true,
        corner_radius = 14.dp(),
        shadow = shadow,
        state = kompoz_ui::window::remember_window_state(size = DpSize(160.dp(), 100.dp())),
        content = |_: &kompoz_ui::window::FrameWindowScope| {
            Box(modifier = Modifier.fill_max_size().background(Color::Blue));
        },
    );
}

/// A tray icon's panel over the main window (white): `Window(popup = WindowPopup(anchor = …, focus_on_hover = true,
/// dismiss_on_focus_loss = …))` (the last as `KOMPOZ_TEST_PANEL_STAYS` says), 120 by 90 dp, green, closed by its
/// `on_close_request` (its focus lost, an unused Escape).
#[kompozable]
fn Panel() {
    let stays = std::env::var_os("KOMPOZ_TEST_PANEL_STAYS").is_some_and(|v| v == "1");
    let shown = remember(|| mutable_state_of(true));
    Box(modifier = Modifier.fill_max_size().background(Color::White));
    if shown.get() {
        let hide = shown.clone();
        let popup = kompoz_ui::window::WindowPopup {
            anchor: Some(IntOffset { x: 300, y: 5 }),
            dismiss_on_focus_loss: !stays,
            focus_on_hover: true,
        };
        kompoz_ui::window::Window(
            on_close_request = move || hide.set(false),
            title = "Panel".to_string(),
            popup = Some(popup),
            state = kompoz_ui::window::remember_window_state(size = DpSize(120.dp(), 90.dp())),
            content = |_: &kompoz_ui::window::FrameWindowScope| {
                Box(modifier = Modifier.fill_max_size().background(Color::Green));
            },
        );
    }
}

/// (stage 19) The activity's picture-in-picture: its parameters (16:9, entered by itself as the window is
/// minimized) set as it composes; blue, a white square at its top left (what the shot of its window shows).
#[kompozable]
fn PictureInPicture() {
    let activity = kompoz_lifecycle::LocalActivity.current();
    SideEffect(move || {
        if let Some(a) = &activity {
            let params = kompoz_lifecycle::PictureInPictureParamsBuilder()
                .set_aspect_ratio(Some(kompoz_lifecycle::Rational(16, 9)))
                .set_auto_enter_enabled(true)
                .build();
            a.set_picture_in_picture_params(&params);
        }
    });
    Box(
        modifier = Modifier.fill_max_size().background(Color::Blue),
        content = || Box(modifier = Modifier.size(40.dp()).background(Color::White)),
    );
}

/// (stage 19) Picture-in-picture's script: the window minimized for real (its parameters take it into
/// picture-in-picture: a window opened anew), a shot of it, quit.
fn pip_script(work: &Path) -> String {
    format!("wait 30;window minimize;wait 60;shot {0}/pip.png;wait 5;quit", work.display())
}

/// Its run checked: in picture-in-picture at the size it logged (16:9), a layer surface in the overlay layer where
/// the compositor has wlr-layer-shell (`WAYLAND_DEBUG`'s traffic: its namespace), else a toplevel; the shot its
/// content (blue, the white square at its top left); nothing wrong logged.
fn check_pip(work: &Path, out: &str, layer: bool) {
    for line in ["the connection broke", "GPU validation:", "no window"] {
        assert!(!out.contains(line), "{line:?} in:\n{out}");
    }
    let said = out
        .lines()
        .find_map(|l| l.split_once("kompoz: picture-in-picture: ").map(|(_, s)| s.to_string()))
        .unwrap_or_else(|| panic!("not in picture-in-picture:\n{out}"));
    let (w, h) = said.trim_end_matches(" points").split_once(" by ").expect("its size");
    let (w, h): (u32, u32) = (w.trim().parse().unwrap(), h.trim().parse().unwrap());
    assert_eq!(w * 9 / 16, h, "16:9: {said}");
    assert_eq!(png_size(&work.join("pip.png")), (w, h));
    // (where the compositor has wlr-layer-shell: Weston hasn't)
    let layer = layer && out.contains("\"zwlr_layer_shell_v1\"");
    assert_eq!(out.contains("\"kompoz-picture-in-picture\""), layer, "a layer surface: {layer}");
    assert!(near(pixel(&work.join("pip.png"), 10, 10), 0xffffffff), "its content");
    assert!(near(pixel(&work.join("pip.png"), w as usize - 10, h as usize - 10), 0xff0000ff), "its content");
}

/// (stage 19) A minimized window's frames go on (the compositor's frame callbacks stop): the Counter minimized for
/// real, clicked meanwhile, its script's frames running to its end (a window stalled on its callback never quits;
/// nothing is drawn while it is out of sight, a present there waiting on the compositor).
fn minimized_script(work: &Path) -> String {
    format!("wait 30;shot {0}/before.png;window minimize;wait 60;click 70 70;wait 30;quit", work.display())
}

fn check_minimized(work: &Path, out: &str) {
    for line in ["the connection broke", "GPU validation:", "no window"] {
        assert!(!out.contains(line), "{line:?} in:\n{out}");
    }
    assert!(work.join("before.png").exists(), "drawn before it was minimized");
}

/// The panel's script: a shot of it; after its first moments, its focus lost (a shot: there if it stays); an Escape
/// in it; shots of the main window and of the panel (none: it went).
fn panel_script(work: &Path) -> String {
    format!(
        "wait 40;@Panel: shot {0}/panel.png;sleep 400;@Panel: window focuslost;wait 20;@Panel: shot {0}/stays.png;         @Panel: key escape;wait 30;shot {0}/main.png;@Panel: shot {0}/gone.png;wait 5;quit",
        work.display()
    )
}

/// The panel's run checked: its size and content; a layer surface on the compositor's wlr-layer-shell (the
/// keyboard on demand: `WAYLAND_DEBUG`'s traffic), else a plain toplevel without decorations (Weston's: none of
/// KompozR's title bar either); closed as its focus went unless it stays, by the unused Escape if it does; the main
/// window going on; nothing wrong logged.
fn check_panel(work: &Path, out: &str, stays: bool) {
    for line in [
        "the connection broke",
        "GPU validation:",
        "no window
",
        "couldn't be opened",
        "protocol error",
    ] {
        assert!(
            !out.contains(line),
            "logged '{line}':
{out}"
        );
    }
    assert_eq!(png_size(&work.join("panel.png")), (120, 90), "the panel at its size");
    assert!(near(pixel(&work.join("panel.png"), 60, 10), 0xff00ff00), "its content from its top: no title bar");
    if out.contains("zwlr_layer_shell_v1#") {
        assert!(out.contains("get_layer_surface(") && out.contains("\"kompoz-popup\""), "a layer surface");
        assert!(out.contains("set_keyboard_interactivity(2)"), "the keyboard on demand");
        assert!(out.contains(".set_anchor(5)"), "anchored to the output's top left edge (its anchor near the top)");
    } else {
        println!("  (no wlr-layer-shell on this compositor: the panel a plain undecorated window)");
        assert!(out.contains("xdg_toplevel#"), "a toplevel");
    }
    assert_eq!(work.join("stays.png").exists(), stays, "its focus lost closes it unless it stays");
    assert!(!work.join("gone.png").exists(), "gone (its focus lost, or the unused Escape)");
    assert!(near(pixel(&work.join("main.png"), 300, 400), 0xffffffff), "the main window went on");
}

/// The extras' script: a shot of the transparent window; its menu opened by Alt+D and a shot (`menu`: the menu bar
/// drawn), Enter running its item, or its item's shortcut (`menu` false: the desktop's global menu shows it); a shot
/// of the main window.
#[cfg(target_os = "linux")]
fn extras_script(work: &Path, menu: bool) -> String {
    let run = if menu {
        "@Üçüncü: key alt+d;wait 10;@Üçüncü: shot {0}/menu.png;@Üçüncü: key enter"
    } else {
        "@Üçüncü: key ctrl+b"
    };
    format!("wait 40;@Üçüncü: shot {{0}}/third.png;{run};wait 10;shot {{0}}/main.png;quit")
        .replace("{0}", &work.display().to_string())
}

/// The extras' run checked: the transparent window's pixels see-through where it draws nothing, its content and (when
/// drawn) its menu bar opaque; its icon and menu bar given to the compositor without a protocol error (the connection
/// never broke); the menu's item run; with a global menu, the bar not drawn (the desktop shows it).
#[cfg(target_os = "linux")]
fn check_extras(work: &Path, out: &str, drawn: bool, opened: bool) {
    assert!(!(opened && !drawn), "a menu opened in a bar that isn't drawn");
    for line in ["the connection broke", "GPU validation:", "no window", "couldn't be opened"] {
        assert!(!out.lines().any(|l| l.contains(line)), "logged '{line}':\n{out}");
    }
    let third = work.join("third.png");
    assert_eq!(png_size(&third), (200, 150));
    assert_eq!(pixel(&third, 150, 120)[3], 0, "see-through where it draws nothing");
    assert!(near(pixel(&third, 20, 90), 0xffff0000), "its content as drawn");
    if drawn {
        assert!(near(pixel(&third, 150, 10), 0xfff2f2f2), "the menu bar drawn at its top");
        assert_eq!(pixel(&third, 40, 45)[3], 0, "nothing below the bar before");
        if opened {
            assert_eq!(pixel(&work.join("menu.png"), 40, 45)[3], 255, "its menu open below it");
        }
    } else {
        assert_eq!(pixel(&third, 150, 10)[3], 0, "the menu bar the desktop's: not drawn");
    }
    assert!(near(pixel(&work.join("main.png"), 300, 400), 0xff00ff00), "the menu's item ran");
}

/// A `com.canonical.AppMenu.Registrar` on a session bus of the test's own (a dbus-daemon, stopped when dropped):
/// what makes an app's menu bars the desktop's global menu's. (Linux's D-Bus client: the display tests are Linux's.)
#[cfg(target_os = "linux")]
struct GlobalMenu {
    daemon: Child,
    address: String,
    stop: Arc<std::sync::atomic::AtomicBool>,
    registrar: Option<std::thread::JoinHandle<()>>,
}

#[cfg(target_os = "linux")]
impl GlobalMenu {
    fn start(work: &Path) -> GlobalMenu {
        use kompoz_platform::linux::dbus::Connection;
        let address = format!("unix:abstract=kompoz-wayland-test-bus-{}", std::process::id());
        let config = work.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\" \
                 \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
                 <busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth>\
                 <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
                 <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>\n"
            ),
        )
        .unwrap();
        let daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--nopidfile"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon");
        let start = Instant::now();
        let mut bus = loop {
            match Connection::open(&address) {
                Ok(c) => break c,
                Err(e) if start.elapsed() > Duration::from_secs(10) => panic!("the test bus doesn't answer: {e}"),
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        assert_eq!(bus.request_name("com.canonical.AppMenu.Registrar", 4).unwrap(), 1);
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopped = stop.clone();
        let registrar = std::thread::spawn(move || {
            while !stopped.load(std::sync::atomic::Ordering::SeqCst) {
                let Ok(Some(m)) = bus.read(Some(Duration::from_millis(50)), None) else { continue };
                if m.kind == kompoz_platform::linux::dbus::MessageType::MethodCall
                    && !bus.answer_peer(&m).unwrap_or(true)
                {
                    let _ = bus.reply(&m, vec![]);
                }
            }
        });
        GlobalMenu { daemon, address, stop, registrar: Some(registrar) }
    }
}

#[cfg(target_os = "linux")]
impl Drop for GlobalMenu {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(r) = self.registrar.take() {
            let _ = r.join();
        }
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

/// The two windows' script: a click opens the second; shots of both; the second's own title bar's close (KompozR's
/// decorations: Close's middle 22 dp from its end) closes it; a shot of the main one after.
fn windows_script(work: &Path) -> String {
    format!(
        "wait 30;click 100 100;wait 60;@İkinci: shot {0}/second.png;wait 5;shot {0}/main.png;@İkinci: click 178 20;\
         wait 60;shot {0}/after.png;quit",
        work.display()
    )
}

/// The two windows' run checked: the second its size and red (below its title bar), the main one white, closed by
/// its title bar (the app going on), nothing wrong logged.
fn check_windows(work: &Path, out: &str) {
    for line in ["the connection broke", "GPU validation:", "no window", "couldn't be opened", "no window titled"] {
        assert!(!out.lines().any(|l| l.contains(line)), "logged '{line}':\n{out}");
    }
    assert_eq!(png_size(&work.join("second.png")), (200, 150), "the second window at its state's size");
    assert!(near(pixel(&work.join("second.png"), 100, 120), 0xffff0000), "the second window's content");
    assert!(near(pixel(&work.join("main.png"), 300, 400), 0xffffffff), "the main window's own");
    assert!(work.join("after.png").exists(), "the main window went on after the second closed");
    assert_eq!(out.matches("renderer: KompozR on vulkan").count(), 2, "a device each:\n{out}");
}

/// An editor's input sessions, as a focused text field opens them: one for a field holding "merhaba"; at the first
/// typing, its caret's place told and its text replaced by the app (6003 bytes, the caret at the end); then another
/// field's (an e-mail address's) closing it, its text layout told (at 30, 40: the caret's glyph after "a@b" is where
/// the input method's cursor rectangle goes; printed for the check); closed as the editor goes. A stylus's icon
/// over all of it.
#[kompozable]
fn Editor() {
    let service = LocalTextInputService.current();
    let measurer = remember_text_measurer();
    Box(modifier = Modifier.fill_max_size().background(Color::White).stylus_hover_icon(PointerIcon::Crosshair));
    DisposableEffect(0, move || {
        let open: Rc<RefCell<Option<TextInputSession>>> = Rc::default();
        let (o, s, m) = (open.clone(), service.clone(), measurer.clone());
        let first = service.start_input(
            TextEditState::caret_at_end("merhaba"),
            ImeOptions::default(),
            move |_: &[EditCommand]| {
                let Some(first) = o.borrow_mut().take() else { return };
                first.notify_focused_rect(Rect::new(10.0, 20.0, 12.0, 40.0));
                first.update_state(&TextEditState::caret_at_end("ğ".repeat(3000) + "son"));
                let email = ImeOptions { keyboard_type: KeyboardType::Email, ..ImeOptions::default() };
                let next = s.start_input(TextEditState::caret_at_end("a@b"), email, |_: &[EditCommand]| {}, |_| {});
                let layout = named_args!(m.measure("a@b"));
                let caret = Rect::translate(layout.get_cursor_rect(3), Offset::new(30.0, 40.0));
                eprintln!("caret glyph: {} {} 1 {}", caret.left.round(), caret.top.round(), caret.height().round());
                let to_window = |matrix: &mut Matrix| matrix.translate(30.0, 40.0, 0.0);
                let bounds = Rect::new(0.0, 0.0, 200.0, 20.0);
                let value = TextFieldValue::from_text("a@b", TextRange::at(3), None);
                next.update_text_layout_result(&value, &OffsetMapping::Identity, &layout, &to_window, bounds, bounds);
                *o.borrow_mut() = Some(next);
            },
            |_| {},
        );
        *open.borrow_mut() = Some(first);
        on_dispose(move || {
            if let Some(session) = open.borrow_mut().take() {
                session.dispose();
            }
        })
    });
}

/// The child's mark: it runs the app (`editor`: the Editor, else the Counter).
const CHILD: &str = "KOMPOZ_WAYLAND_TEST_CHILD";

/// What the app's protocol traffic (`WAYLAND_DEBUG`) says of the window's toplevels: how many were made, how many
/// destroyed, and whether the last one made had a buffer attached and committed to its surface after it (a frame
/// presented: the GPU's WSI attaches each frame's buffer).
#[cfg(target_os = "linux")]
fn toplevels(log: &str) -> (usize, usize, bool) {
    let (mut made, mut destroyed, mut drawn) = (0, 0, false);
    let (mut surface, mut toplevel) = (String::new(), String::new());
    let mut attached = false;
    // (an object's name as the log has it: `xdg_toplevel#31`)
    let object = |text: &str, interface: &str| -> Option<String> {
        let at = text.find(&format!("{interface}#"))?;
        let rest = &text[at..];
        Some(
            rest[..rest.find(|c: char| c != '#' && c != '_' && !c.is_ascii_alphanumeric()).unwrap_or(rest.len())]
                .into(),
        )
    };
    for line in log.lines().filter(|l| l.contains(" -> ")) {
        let request = &line[line.find(" -> ").unwrap() + 4..];
        if request.contains(".get_xdg_surface(") {
            // (`xdg_wm_base#N.get_xdg_surface(new id xdg_surface#A, wl_surface#S)`: the surface's the window's)
            surface = object(request.split_once(',').map_or("", |(_, s)| s), "wl_surface").unwrap_or_default();
        } else if request.contains(".get_toplevel(") {
            made += 1;
            toplevel = object(request.split_once('(').map_or("", |(_, a)| a), "xdg_toplevel").unwrap_or_default();
            (attached, drawn) = (false, false);
        } else if !toplevel.is_empty() && request.starts_with(&format!("{toplevel}.destroy(")) {
            destroyed += 1;
            toplevel.clear();
        } else if !surface.is_empty() && request.starts_with(&format!("{surface}.attach(wl_buffer#")) {
            attached = true;
        } else if attached && !surface.is_empty() && request.starts_with(&format!("{surface}.commit(")) {
            drawn = true;
        }
    }
    (made, destroyed, drawn && !toplevel.is_empty())
}

/// (stage 20) Hidden to the tray and shown again (support/hide_to_tray.rs) on Wayland: the window's toplevel
/// destroyed as it is hidden, a new one made as it is shown and a frame of it presented (a buffer attached and
/// committed to its surface, read from the app's `WAYLAND_DEBUG` traffic; and `KOMPOZ_FRAME_TIMES`' frames shown),
/// three times; the app ended from the tray.
#[cfg(target_os = "linux")]
fn hide_to_tray_on(compositor: &Compositor, work: &Path, env: &[(&str, &str)]) {
    use hide_to_tray::*;
    let mut tray = TrayHost::start();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .env(CHILD, "tray")
        .env("WAYLAND_DISPLAY", &compositor.socket)
        .env("WAYLAND_DEBUG", "1")
        .env("KOMPOZ_PLATFORM", "wayland")
        .env("KOMPOZ_GPU_VALIDATION", "1")
        .env("KOMPOZ_FRAME_TIMES", "1")
        .env("KOMPOZ_SCALE", "1")
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", tray.address()) // (the desktop's tray: the test's)
        .env("KOMPOZ_ATSPI", "0")
        .env("XDG_CACHE_HOME", work.join("cache"))
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("KOMPOZ_SCRIPT")
        .env_remove("DISPLAY");
    for (k, v) in env {
        command.env(k, v);
    }
    let app = AppRun::start(command, work);
    let back = |round: usize| {
        let (made, destroyed, drawn) = toplevels(&log(work));
        made == round + 1 && destroyed == round && drawn
    };
    let gone = |round: usize| {
        let (made, destroyed, _) = toplevels(&log(work));
        made == round && destroyed == round
    };
    let out = drive(&mut tray, app, work, back, gone);
    for line in ["the connection broke", "protocol error"] {
        assert!(!out.contains(line), "logged '{line}'");
    }
    println!("  hidden and shown {ROUNDS} times; {} frames presented", frames_shown(&out));
}

/// A compositor of the test's own, stopped (its whole process group) when dropped.
struct Compositor {
    child: Child,
    socket: String,
    work: PathBuf,
}

impl Compositor {
    fn start(work: &Path, socket: &str) -> Compositor {
        let config = work.join("config");
        std::fs::create_dir_all(&config).unwrap();
        let chosen = std::env::var("KOMPOZ_TEST_COMPOSITOR").unwrap_or_default();
        // (stage 20) Sway names its socket itself: in a runtime directory of the run's own, the socket's path its
        // WAYLAND_DISPLAY (libwayland takes an absolute one as it is).
        let sway_runtime = work.join("runtime");
        let mut socket = if chosen.trim() == "sway" { String::new() } else { socket.to_string() };
        let command: Vec<String> = match chosen.trim() {
            "sway" => {
                std::fs::create_dir_all(&sway_runtime).unwrap();
                #[cfg(unix)]
                std::fs::set_permissions(&sway_runtime, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
                std::fs::write(config.join("sway.cfg"), "").unwrap();
                vec!["sway".into(), "--config".into(), config.join("sway.cfg").display().to_string()]
            }
            "" | "kwin" => {
                "kwin_wayland --virtual --no-lockscreen --no-global-shortcuts --no-kactivities --width 800 --height 600"
                    .split(' ')
                    .chain(["--socket", &socket])
                    .map(str::to_string)
                    .collect()
            }
            // (Its options take their values after '='; pixman draws what clients show, from wl_shm buffers.)
            "weston" => [
                "weston",
                "--backend=headless",
                "--renderer=pixman",
                "--width=800",
                "--height=600",
                "--idle-time=0",
                "--no-config",
            ]
            .into_iter()
            .map(str::to_string)
            .chain([format!("--socket={socket}")])
            .collect(),
            other => other.split_whitespace().chain(["--socket", &socket]).map(str::to_string).collect(),
        };
        // (stage 20) The compositor's session bus's address written down: what a screenshot of what it shows is
        // asked on (kwin's ScreenShot2).
        let mut c = Command::new("dbus-run-session");
        c.args(["--", "sh", "-c", "echo \"$DBUS_SESSION_BUS_ADDRESS\" > \"$0\"; exec \"$@\""])
            .arg(work.join("bus"))
            .args(&command);
        c.env("XDG_CONFIG_HOME", &config)
            .env("XDG_DATA_HOME", work.join("data"))
            .env("XDG_CACHE_HOME", work.join("cache"));
        c.env_remove("WAYLAND_DISPLAY").env_remove("DISPLAY").env_remove("DBUS_SESSION_BUS_ADDRESS");
        if chosen.trim() == "sway" {
            c.env("XDG_RUNTIME_DIR", &sway_runtime)
                .env("WLR_BACKENDS", "headless")
                .env("WLR_RENDERER", "pixman")
                .env("WLR_LIBINPUT_NO_DEVICES", "1");
        }
        c.stdout(Stdio::null()).stderr(std::fs::File::create(work.join("compositor.log")).unwrap());
        // (its own process group: what is left of it killed with it; the display tests run on Linux)
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        let child = c.spawn().expect("dbus-run-session and the compositor");
        let runtime = PathBuf::from(std::env::var("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR"));
        let start = Instant::now();
        loop {
            if chosen.trim() == "sway" {
                // (the first wayland-N it made, its lock aside)
                let made = std::fs::read_dir(&sway_runtime).into_iter().flatten().flatten().find(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.starts_with("wayland-") && !name.ends_with(".lock")
                });
                if let Some(made) = made {
                    socket = made.path().display().to_string();
                }
            }
            if !socket.is_empty() && runtime.join(&socket).exists() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "the compositor didn't start (see compositor.log)");
            std::thread::sleep(Duration::from_millis(50));
        }
        let compositor = Compositor { child, socket: socket.clone(), work: work.to_path_buf() };
        std::thread::sleep(Duration::from_millis(300)); // (its globals and outputs set up)
        compositor
    }
}

impl Compositor {
    /// (stage 20) What kwin shows, as a PNG at `path` (spectacle through its session bus: kwin's ScreenShot2, which
    /// lets spectacle take shots); false where it can't be had (another compositor, no spectacle).
    fn screenshot(&self, path: &Path) -> bool {
        let chosen = std::env::var("KOMPOZ_TEST_COMPOSITOR").unwrap_or_default();
        if !matches!(chosen.trim(), "" | "kwin") {
            return false;
        }
        let Ok(bus) = std::fs::read_to_string(self.work.join("bus")) else { return false };
        let status = Command::new("timeout")
            .args(["20", "spectacle", "-b", "-n", "-f", "-o"])
            .arg(path)
            .env("DBUS_SESSION_BUS_ADDRESS", bus.trim())
            .env("WAYLAND_DISPLAY", &self.socket)
            .env("QT_QPA_PLATFORM", "wayland")
            .env("XDG_CONFIG_HOME", self.work.join("config"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        status.is_ok_and(|s| s.success()) && path.exists()
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        let group = format!("-{}", self.child.id());
        let _ = Command::new("kill").args(["-TERM", "--", &group]).status();
        // (Until every process of the group is gone: the compositor writes its settings on its way out.)
        let alive = || {
            let quiet = Stdio::null;
            Command::new("kill").args(["-0", "--", &group]).stderr(quiet()).status().is_ok_and(|s| s.success())
        };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            let _ = self.child.try_wait();
            if !alive() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
        let _ = self.child.wait();
    }
}

/// A PNG's size (its IHDR's).
fn png_size(path: &Path) -> (u32, u32) {
    let data = std::fs::read(path).unwrap_or_else(|_| panic!("no {}", path.display()));
    let word = |at: usize| u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    (word(16), word(20))
}

/// What a run does: the Counter's script (shots before and after a click, a resize) or the title bar's.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Drive {
    Counter,
    TitleBar,
    Editor,
    Windows,
    /// A tray icon's panel: staying as its focus goes (`true`), or not.
    Panel(bool),
    /// (stage 19) The clipboard followed while another app copies.
    #[cfg(target_os = "linux")]
    Clipboard,
    /// (stage 20) Copied with no window open, read back by another app.
    #[cfg(target_os = "linux")]
    ClipWrite,
    /// A transparent window with an icon and a menu bar: drawn (`false`), or the global menu's (`true`).
    #[cfg(target_os = "linux")]
    Extras(bool),
    /// (stage 19) The Counter minimized for real, its frames going on.
    Minimized,
    /// (stage 19) Picture-in-picture entered as the window is minimized: a layer surface (`true`) or a toplevel.
    Pip(bool),
    /// (stage 20) A transparent window's backdrop: ext-background-effect (`true`), or KDE's own blur.
    Backdrop(bool),
    /// (stage 20) An undecorated transparent window with rounded corners, its shadow KompozR's (`true`) or none.
    Rounded(bool),
    /// (stage 20) A decorated transparent window's backdrop (the compositor's frame round it): ext-background-effect
    /// (`true`), or KDE's own blur.
    DecoratedBackdrop(bool),
    /// (stage 20) The pointer hidden over a window: by the theme's surface (`false`), or with cursor-shape-v1.
    HiddenPointer(bool),
    /// (stage 20) A window hidden to the tray and shown again from its menu.
    #[cfg(target_os = "linux")]
    HideToTray,
    /// (stage 20) A portal's dialog over the app that asked: parented (`true`), or opened unparented with what the log
    /// tells.
    Portal(bool, Option<&'static str>),
}

/// The Counter's script: shots before and after a click on its button (70, 70 dp: in it with a title bar above it
/// or without), and after a resize.
fn counter_script(work: &Path) -> String {
    format!(
        "wait 30;shot {0}/before.png;click 70 70;wait 30;shot {0}/after.png;resize 500 400;wait 30;shot \
         {0}/resized.png;quit",
        work.display()
    )
}

/// The title bar's script (a 360 dp wide window, the default buttons on the right: Close's middle 22 dp from the
/// end): a shot, a double click on the bar (two taps 4 frames apart) and a shot of the window maximized, another
/// and one restored, a click on Close; a shot after it (and a quit) only if it didn't end the app.
fn title_bar_script(work: &Path) -> String {
    format!(
        "wait 30;shot {0}/bar.png;click 120 20;wait 4;click 120 20;wait 60;shot {0}/maximized.png;click 120 20;wait \
         4;click 120 20;wait 60;shot {0}/restored.png;click 338 20;wait 60;shot {0}/not-closed.png;quit",
        work.display()
    )
}

/// (stage 19) The clipboard watcher on `compositor` with `env`, another app copying while it runs: what it logged;
/// none where the copier can't copy (exit code 3).
#[cfg(target_os = "linux")]
fn run_with_copier(compositor: &Compositor, work: &Path, env: &[(&str, &str)]) -> Option<String> {
    let socket = compositor.socket.clone();
    let copier = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3)); // (the watcher up, its window shown)
        let status = Command::new(std::env::current_exe().unwrap())
            .env(CHILD, "copier")
            .env("WAYLAND_DISPLAY", socket)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success() || status.code() == Some(3), "the copier failed ({status})");
        status.success()
    });
    let out = run_app(compositor, work, "clipboard", "wait 600;quit", env);
    copier.join().unwrap().then_some(out)
}

/// (stage 19) The change told, the other app's text read: in the background with data-control, else as the window
/// has the keyboard.
#[cfg(target_os = "linux")]
fn check_clipboard(out: Option<String>, without_data_control: bool) {
    let Some(out) = out else {
        println!("  (no seat or no data-control on this compositor: skipped)");
        return;
    };
    let support = if without_data_control { "WhileFocused" } else { "InBackground" };
    let line = format!("kompoz-test: clipboard changed ({support}): kompoz-pano");
    assert!(out.lines().any(|l| l.contains(&line)), "{line} not logged:\n{out}");
}

/// (stage 20) The rounded window on `compositor` with `env`, what kwin shows read back 4 s after it starts
/// (`shown.png`): what it logged; none for the shot where it can't be had (another compositor, no spectacle).
fn run_rounded(compositor: &Compositor, work: &Path, env: &[(&str, &str)]) -> (String, bool) {
    let shot = work.join("shown.png");
    std::thread::scope(|threads| {
        let taken = threads.spawn(|| {
            std::thread::sleep(Duration::from_secs(4)); // (both windows shown)
            compositor.screenshot(&shot)
        });
        let out = run_app(compositor, work, "rounded", "wait 600;quit", env);
        (out, taken.join().unwrap())
    })
}

/// (stage 20) What the compositor shows (a PNG decoded once): its pixels' darkness (255 less their channels' mean:
/// the shadow over the white main window), and whether one is the window's blue.
struct Shown {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Shown {
    fn read(path: &Path) -> Shown {
        let bytes = std::fs::read(path).unwrap_or_else(|_| panic!("no {}", path.display()));
        let image = decode_image(&bytes, ImageRequestSize::default()).expect("a PNG");
        Shown { width: image.width() as usize, height: image.height() as usize, pixels: image.pixels().to_vec() }
    }

    fn rgba(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * self.width + x) * 4;
        [self.pixels[at], self.pixels[at + 1], self.pixels[at + 2], self.pixels[at + 3]]
    }

    fn at(&self, x: usize, y: usize) -> (i32, bool) {
        let [r, g, b, _] = self.rgba(x, y);
        (255 - (r as i32 + g as i32 + b as i32) / 3, b > 200 && r < 60 && g < 60)
    }
}

/// (stage 20) The rounded window checked in what kwin shows: found by its blue (160 by 100), over the main window's
/// white; outside its rounded corners nothing of it; its shadow (where it has one) as dark at the middle of its side
/// as it is round it, much lighter off its corner than at its side at the same distance (a rectangular shadow's
/// corner is as dark there: the "ears"), none at all where it has none; its input region the rounded window (several
/// rectangles) and its geometry the window itself (`WAYLAND_DEBUG`).
fn check_rounded(work: &Path, out: &str, shot: bool, shadow: bool) {
    for line in ["the connection broke", "GPU validation:", "no window"] {
        assert!(!out.contains(line), "{line:?} in:\n{out}");
    }
    // (the window's geometry inside its surface: the room for its shadow, 12 dp round it, left out — or none)
    let geometry = out.lines().filter(|l| l.contains("xdg_surface") && l.contains("set_window_geometry(")).count();
    assert!(geometry > 0, "no window geometry set");
    if shadow {
        assert!(out.contains("set_window_geometry(12, 12, 160, 100)"), "the geometry the window's:\n{out}");
    }
    assert!(out.contains("set_input_region(wl_region"), "an input region set");
    let added = out.lines().filter(|l| l.contains("-> wl_region") && l.contains(".add(")).count();
    assert!(added > 3, "the input region's rounded corners: {added} rectangles");
    if !shot {
        println!("  (no shot of what the compositor shows: kwin and spectacle only; the pixels unchecked)");
        return;
    }
    let shown = Shown::read(&work.join("shown.png"));
    let blue: Vec<(usize, usize)> = (0..shown.height)
        .flat_map(|y| (0..shown.width).map(move |x| (x, y)))
        .filter(|&(x, y)| shown.at(x, y).1)
        .collect();
    assert!(!blue.is_empty(), "the window not shown");
    let x0 = blue.iter().map(|p| p.0).min().unwrap();
    let x1 = blue.iter().map(|p| p.0).max().unwrap();
    let y0 = blue.iter().map(|p| p.1).min().unwrap();
    let y1 = blue.iter().map(|p| p.1).max().unwrap();
    assert_eq!((x1 - x0 + 1, y1 - y0 + 1), (160, 100), "the window's size as shown");
    // (over the main window: white farther out)
    for (x, y) in
        [(x0 - 30, (y0 + y1) / 2), (x1 + 30, (y0 + y1) / 2), ((x0 + x1) / 2, y0 - 30), ((x0 + x1) / 2, y1 + 30)]
    {
        assert!(shown.at(x, y).0 < 8, "not over the main window's white at {x},{y}: {:?}", shown.rgba(x, y));
    }
    // Outside the rounded corners: nothing of the window.
    for (x, y) in [(x0, y0), (x0 + 1, y0 + 1), (x1, y0), (x0, y1), (x1 - 1, y1 - 1)] {
        assert!(!shown.at(x, y).1, "the window's blue outside its rounded corner at {x},{y}");
    }
    let side = shown.at(x0 - 3, (y0 + y1) / 2).0;
    let corner = shown.at(x0 - 3, y0 - 3).0;
    let corners = [corner, shown.at(x1 + 3, y0 - 3).0, shown.at(x0 - 3, y1 + 3).0, shown.at(x1 + 3, y1 + 3).0];
    println!("  (darkness beside it {side}, off its corners {corners:?})");
    if shadow {
        assert!(side >= 20, "its shadow beside it: {side}");
        for c in corners {
            assert!(c * 2 < side, "a rectangular shadow's corner off the rounded one: {c} by its side's {side}");
        }
    } else {
        assert!(side < 8 && corners.iter().all(|&c| c < 8), "a shadow where it has none: {side}, {corners:?}");
    }
}

/// (stage 20) A client of kwin's fake input (`org_kde_kwin_fake_input`, which kwin offers any client) moving the
/// compositor's pointer to and fro over the middle of its output for `seconds`: over the window the hidden pointer's
/// run opens there (the virtual output has no pointer of its own to enter it).
#[cfg(target_os = "linux")]
mod pointer_mover {
    use kompoz_platform::linux::wayland::ffi::{Arg, Connection, Interface, Message, Object, Proxy};
    use kompoz_platform::linux::wayland::generated::{self as g, WlRegistryEvent};
    use std::process::ExitCode;
    use std::time::{Duration, Instant};

    // fake-input.xml's requests up to `pointer_motion_absolute` (version 3).
    static NONE_1: [Option<&Interface>; 1] = [None];
    static NONE_2: [Option<&Interface>; 2] = [None, None];
    static NONE_3: [Option<&Interface>; 3] = [None, None, None];
    static REQUESTS: [Message; 10] = [
        Message::new(c"authenticate", c"ss", &NONE_2),
        Message::new(c"pointer_motion", c"ff", &NONE_2),
        Message::new(c"button", c"uu", &NONE_2),
        Message::new(c"axis", c"uf", &NONE_2),
        Message::new(c"touch_down", c"2uff", &NONE_3),
        Message::new(c"touch_motion", c"2uff", &NONE_3),
        Message::new(c"touch_up", c"2u", &NONE_1),
        Message::new(c"touch_cancel", c"2", &[]),
        Message::new(c"touch_frame", c"2", &[]),
        Message::new(c"pointer_motion_absolute", c"3ff", &NONE_2),
    ];
    static EVENTS: [Message; 0] = [];
    static FAKE_INPUT: Interface = Interface::new(c"org_kde_kwin_fake_input", 3, &REQUESTS, &EVENTS, None);

    struct FakeInput(Proxy);

    impl Object for FakeInput {
        const INTERFACE: &'static Interface = &FAKE_INPUT;
        fn from_proxy(proxy: Proxy) -> Self {
            FakeInput(proxy)
        }
        fn proxy(&self) -> &Proxy {
            &self.0
        }
    }

    /// The pointer moved over (400, 300) of the output, 4 px to and fro every 100 ms, for `seconds`.
    pub fn run(seconds: u64) -> ExitCode {
        let Ok(connection) = Connection::connect() else { return ExitCode::from(2) };
        let registry = connection.display().get_registry();
        let mut fake: Option<FakeInput> = None;
        let _ = connection.roundtrip();
        while let Some(raw) = connection.take_event() {
            if let Some((_, g::Event::WlRegistry(WlRegistryEvent::Global { name, interface, version }))) =
                g::Event::decode(raw)
                && interface == "org_kde_kwin_fake_input"
                && let Some(registry) = &registry
            {
                fake = registry.bind(name, version.min(3));
            }
        }
        let Some(fake) = fake else { return ExitCode::from(3) };
        fake.0.send(0, &[Arg::Str(Some(c"KompozR display test")), Arg::Str(Some(c"moves the pointer"))]);
        let end = Instant::now() + Duration::from_secs(seconds);
        let mut step = 0;
        while Instant::now() < end {
            let x = 400.0 + if step % 2 == 0 { 0.0 } else { 4.0 };
            fake.0.send(9, &[Arg::Fixed(x), Arg::Fixed(300.0)]);
            let _ = connection.flush();
            step += 1;
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = connection.roundtrip();
        ExitCode::SUCCESS
    }
}

/// (stage 20) The hidden pointer checked from the protocol's traffic: where the pointer enters the window (the
/// pointer moved over where it opens by kwin's fake input), its cursor taken away last — `wl_pointer.set_cursor` with
/// no surface, after the default shape (cursor-shape-v1's) or the theme's surface set as it entered; where it never
/// enters (a compositor without fake input), nothing.
fn check_hidden_pointer(out: &str, shapes: bool) {
    for line in ["the connection broke", "GPU validation:", "no window", "protocol error"] {
        assert!(!out.lines().any(|l| l.contains(line)), "logged '{line}':\n{out}");
    }
    let entered = out.lines().any(|l| !l.contains(" -> ") && l.contains("wl_pointer#") && l.contains(".enter("));
    if !entered {
        println!("  (the pointer never entered the window on this compositor: its cursor unchecked)");
        return;
    }
    // The cursor's requests in order (the default shape or the theme's surface set as the pointer enters, before
    // the content says what it wants over the node) up to the pointer's last move over the window: the last of them
    // takes it away, and the moves after it (the pointer still over the node) bring none back. (As the app quits its
    // content goes, the default cursor with it.)
    let lines: Vec<&str> = out.lines().collect();
    let moved = lines.iter().rposition(|l| !l.contains(" -> ") && l.contains("wl_pointer#") && l.contains(".motion("));
    let moved = moved.unwrap_or_else(|| panic!("the pointer never moved over the window:\n{out}"));
    let is_cursor = |l: &&str| {
        l.contains(" -> ")
            && ((l.contains("wl_pointer#") && l.contains(".set_cursor("))
                || (l.contains("wp_cursor_shape_device_v1#") && l.contains(".set_shape(")))
    };
    let requests: Vec<(usize, &str)> =
        lines[..moved].iter().enumerate().filter(|(_, l)| is_cursor(l)).map(|(i, l)| (i, *l)).collect();
    let &(at, last) = requests.last().unwrap_or_else(|| panic!("no cursor set at all:\n{out}"));
    assert!(
        last.contains(".set_cursor(") && last.contains("nil"),
        "the cursor taken away last (set_cursor with no surface), not {last}:\n{}",
        requests.iter().map(|r| r.1).collect::<Vec<_>>().join("\n")
    );
    let moves_after = lines[at..moved].iter().filter(|l| l.contains("wl_pointer#") && l.contains(".motion(")).count();
    assert!(moves_after >= 5, "the pointer moved over the hidden node ({moves_after} moves after it was hidden)");
    if shapes {
        assert!(requests.iter().any(|r| r.1.contains(".set_shape(")), "cursor-shape-v1 used as the pointer entered");
    }
    println!("  (hidden as the pointer entered; {moves_after} moves over it after, the cursor kept away)");
}

/// (stage 20) The decorated glass window on `compositor` with `env`: a shot of its content (`glass.png`), what kwin
/// shows read back 5 s after it starts (`shown.png`): what it logged; none for the latter where it can't be had.
fn run_glass(compositor: &Compositor, work: &Path, env: &[(&str, &str)]) -> (String, bool) {
    let shot = work.join("shown.png");
    let script = format!("wait 40;@Buzlu çerçeveli: shot {}/glass.png;wait 600;quit", work.display());
    std::thread::scope(|threads| {
        let taken = threads.spawn(|| {
            std::thread::sleep(Duration::from_secs(5)); // (both windows shown, the blur's region given)
            compositor.screenshot(&shot)
        });
        let out = run_app(compositor, work, "glass", &script, env);
        (out, taken.join().unwrap())
    })
}

/// (stage 20) The decorated glass window checked: the compositor's own decorations asked for and given
/// (xdg-decoration's server-side mode, 2), so KompozR draws no title bar of its own; its blur region all of its
/// surface — one rectangle, the window's 200 by 150 points, no room for a shadow, no rounded corners —, by
/// ext-background-effect or KDE's own blur as the compositor offers; its content presented with its alpha (the
/// shot's middle 35%); in what kwin shows, its content found by its blue: 200 by 150, the compositor's frame
/// above it (its title bar: not the window's blue), and the stripes behind it blurred into one grey where the
/// compositor says it blurs (the content told so), sharp where it doesn't.
fn check_decorated_backdrop(work: &Path, out: &str, shot: bool, ext: bool) {
    for line in ["the connection broke", "GPU validation:", "no window", "couldn't be opened", "protocol error"] {
        assert!(
            !out.lines().any(|l| l.contains(line)),
            "logged '{line}':
{out}"
        );
    }
    let requests: Vec<&str> = out.lines().filter(|l| l.contains(" -> ")).collect();
    let sent = |what: &str| requests.iter().any(|l| l.contains(what));
    // (the compositor's decorations: asked for, and its configure's mode server-side)
    if !out.contains("\"zxdg_decoration_manager_v1\"") {
        println!("  (no xdg-decoration on this compositor: its frame unchecked)");
    } else {
        assert!(sent("zxdg_toplevel_decoration_v1#") && sent(".set_mode(2)"), "server-side decorations asked for");
        let configured = out
            .lines()
            .any(|l| !l.contains(" -> ") && l.contains("zxdg_toplevel_decoration_v1#") && l.contains(".configure(2)"));
        assert!(configured, "the compositor's own decorations given:\n{out}");
    }
    let blurred = out.lines().rfind(|l| l.contains("kompoz-test: blurred")).unwrap_or_default().to_string();
    let offered = if ext {
        out.contains("\"ext_background_effect_manager_v1\"")
            && out.lines().any(|l| l.contains("ext_background_effect_manager_v1#") && l.contains("capabilities(1)"))
    } else {
        out.contains("\"org_kde_kwin_blur_manager\"")
    };
    if offered {
        if ext {
            assert!(sent("get_background_effect(") && sent(".set_blur_region(wl_region#"), "its blur region given");
        } else {
            assert!(sent(".create(new id org_kde_kwin_blur#") && sent(".set_region(wl_region#"), "KDE's blur made");
        }
        // (its region all of the surface: one rectangle, the window's, nothing else added to a region)
        let adds: Vec<&&str> = requests.iter().filter(|l| l.contains("wl_region#") && l.contains(".add(")).collect();
        assert!(!adds.is_empty(), "a region's rectangles");
        assert!(adds.iter().all(|l| l.contains(".add(0, 0, 200, 150)")), "all of the surface, square: {adds:?}");
        assert!(blurred.contains("blurred true"), "the content told it is blurred: {blurred}");
    } else {
        println!("  (no blur of this kind on this compositor: nothing asked)");
        assert!(blurred.contains("blurred false"), "{blurred}");
    }
    let glass = work.join("glass.png");
    assert_eq!(png_size(&glass), (200, 150), "its content alone, the frame the compositor's");
    let alpha = pixel(&glass, 100, 75)[3];
    assert!((70..=110).contains(&alpha), "presented with its alpha (35%): {alpha}");
    if !shot {
        println!("  (no shot of what the compositor shows: kwin and spectacle only; the pixels unchecked)");
        return;
    }
    let shown = Shown::read(&work.join("shown.png"));
    // (its content: bluer than it is red, over black or white)
    let bluish = |x: usize, y: usize| {
        let [r, g, b, _] = shown.rgba(x, y);
        b as i32 - r as i32 > 60 && (r as i32 - g as i32).abs() < 20
    };
    let blue: Vec<(usize, usize)> =
        (0..shown.height).flat_map(|y| (0..shown.width).map(move |x| (x, y))).filter(|&(x, y)| bluish(x, y)).collect();
    assert!(!blue.is_empty(), "the glass window not shown");
    let x0 = blue.iter().map(|p| p.0).min().unwrap();
    let x1 = blue.iter().map(|p| p.0).max().unwrap();
    let y0 = blue.iter().map(|p| p.1).min().unwrap();
    let y1 = blue.iter().map(|p| p.1).max().unwrap();
    assert_eq!((x1 - x0 + 1, y1 - y0 + 1), (200, 150), "its content's size as shown");
    // (the compositor's frame above it: its title bar there, not the window's blue)
    assert!(y0 >= 10, "room above it for the compositor's title bar");
    for x in [x0 + 10, (x0 + x1) / 2, x1 - 10] {
        assert!(!bluish(x, y0 - 4), "the title bar above it the compositor's at {x}: {:?}", shown.rgba(x, y0 - 4));
    }
    // (the stripes behind it: across its middle row, how far its red goes from darkest to lightest)
    let reds: Vec<i32> = (x0 + 20..x1 - 20).map(|x| shown.rgba(x, (y0 + y1) / 2)[0] as i32).collect();
    let spread = reds.iter().max().unwrap() - reds.iter().min().unwrap();
    println!(
        "  (the stripes behind it: its red from {} to {}; {blurred})",
        reds.iter().min().unwrap(),
        reds.iter().max().unwrap()
    );
    if blurred.contains("blurred true") {
        assert!(spread < 80, "blurred behind it: the stripes one grey ({spread})");
    } else {
        assert!(spread > 100, "not blurred: the stripes sharp behind it ({spread})");
    }
}

/// The Counter on `compositor` with `env`, driven by `script`: what it logged.
fn run_counter(compositor: &Compositor, work: &Path, env: &[(&str, &str)], script: String) -> String {
    run_app(compositor, work, "counter", &script, env)
}

/// The app `app` on `compositor` running `script` with `env`: what it logged.
fn run_app(compositor: &Compositor, work: &Path, app: &str, script: &str, env: &[(&str, &str)]) -> String {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.env(CHILD, app)
        .env("WAYLAND_DISPLAY", &compositor.socket)
        .env("KOMPOZ_SCRIPT", script)
        .env("KOMPOZ_GPU_VALIDATION", "1")
        .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent") // (the desktop's services: none, unless env says)
        .env("KOMPOZ_ATSPI", "0")
        .env("XDG_CACHE_HOME", work.join("cache"))
        .env_remove("KOMPOZ_HEADLESS")
        .env_remove("KOMPOZ_PLATFORM");
    for (k, v) in env {
        c.env(k, v);
    }
    let log = work.join("counter.log");
    c.stdout(std::fs::File::create(&log).unwrap()).stderr(std::fs::File::create(work.join("counter.err")).unwrap());
    let mut child = c.spawn().unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the {app} didn't quit");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let out = std::fs::read_to_string(work.join("counter.err")).unwrap_or_default();
    assert!(status.success(), "the {app} failed ({status}):\n{out}");
    out
}

/// The Counter's run checked: shots taken, the click seen, the resize made, nothing wrong logged.
fn check(work: &Path, out: &str) {
    for line in ["screenshot", "the connection broke", "GPU validation:", "no window"] {
        let found = out.lines().any(|l| l.contains(line));
        assert_eq!(found, line == "screenshot", "{line:?} in:\n{out}");
    }
    assert_eq!(png_size(&work.join("before.png")), (360, 480));
    assert_eq!(png_size(&work.join("after.png")), (360, 480));
    assert_eq!(png_size(&work.join("resized.png")), (500, 400));
    let before = std::fs::read(work.join("before.png")).unwrap();
    let after = std::fs::read(work.join("after.png")).unwrap();
    assert_ne!(before, after, "the click changed nothing");
}

/// A PNG's pixel at (x, y): RGBA.
fn pixel(path: &Path, x: usize, y: usize) -> [u8; 4] {
    let bytes = std::fs::read(path).unwrap_or_else(|_| panic!("no {}", path.display()));
    let image = decode_image(&bytes, ImageRequestSize::default()).expect("a PNG");
    let pixels = image.pixels();
    let at = (y * image.width() as usize + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

/// Whether `pixel` is `color` (within 2 a channel: the GPU's rounding).
fn near(pixel: [u8; 4], color: u32) -> bool {
    let want = color.to_be_bytes(); // (ARGB)
    let rgba = [want[1], want[2], want[3], want[0]];
    pixel.iter().zip(rgba).all(|(a, b)| a.abs_diff(b) <= 2)
}

/// The title bar's run checked: the bar across the top in the baseline light scheme's surfaceContainer (F3EDF7),
/// its buttons' circles in surfaceContainerHighest (E6E0E9), the Counter's white below it; maximized by a double
/// click (bigger than the window was), restored by another; Close ended the app (no shot after it).
fn check_title_bar(work: &Path, out: &str) {
    for line in ["the connection broke", "GPU validation:", "no window"] {
        assert!(!out.lines().any(|l| l.contains(line)), "{line:?} in:\n{out}");
    }
    let bar = work.join("bar.png");
    assert_eq!(png_size(&bar), (360, 480));
    for (x, y) in [(5, 5), (120, 20), (180, 34), (355, 39)] {
        assert!(near(pixel(&bar, x, y), 0xFFF3EDF7), "the bar at {x},{y}: {:?}", pixel(&bar, x, y));
    }
    // Close's circle (28 dp round its middle at 338, 20), left of its icon (16 dp); Maximize's and Minimize's.
    for (x, y) in [(327, 20), (291, 20), (255, 20)] {
        assert!(near(pixel(&bar, x, y), 0xFFE6E0E9), "a button at {x},{y}: {:?}", pixel(&bar, x, y));
    }
    assert!(near(pixel(&bar, 180, 45), 0xFFFFFFFF), "the Counter below the bar: {:?}", pixel(&bar, 180, 45));
    let (w, h) = png_size(&work.join("maximized.png"));
    assert!(w > 360 && h > 480, "the double click didn't maximize the window ({w} by {h})");
    assert_eq!(png_size(&work.join("restored.png")), (360, 480));
    assert!(!work.join("not-closed.png").exists(), "Close didn't end the app");
}

/// Mesa's lavapipe's ICD file: `lvp_icd.json`, or `lvp_icd.x86_64.json` as Debian and Ubuntu name it.
fn lavapipe_icd() -> String {
    let dir = Path::new("/usr/share/vulkan/icd.d");
    ["lvp_icd.json".to_string(), format!("lvp_icd.{}.json", std::env::consts::ARCH)]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.exists())
        .map(|path| path.display().to_string())
        .expect("lavapipe (Mesa's lvp_icd.json) for the display tests")
}

/// The editor's run checked from the protocol's traffic (libwayland's `WAYLAND_DEBUG` lines: `->` the requests).
fn check_editor(out: &str) {
    assert!(!out.lines().any(|l| l.contains("the connection broke")), "the connection broke:\n{out}");
    let sent = |what: &str| out.lines().filter(|l| l.contains(" -> ") && l.contains(what)).count();
    // (Asked for where the compositor has tablets: KWin does, Weston's headless backend doesn't.)
    let tablets = out.lines().any(|l| l.contains(".global(") && l.contains("zwp_tablet_manager_v2"));
    assert_eq!(sent(".get_tablet_seat("), usize::from(tablets), "the tablet seat asked for");
    // (Weston has no text-input-v3: there the app runs without an input method and asks for none.)
    if !out.lines().any(|l| l.contains(".global(") && l.contains("zwp_text_input_manager_v3")) {
        assert_eq!(sent("zwp_text_input_v3#"), 0, "a text input asked of a compositor without them");
        return;
    }
    let entered = out.lines().any(|l| !l.contains(" -> ") && l.contains("zwp_text_input_v3") && l.contains(".enter("));
    assert!(entered, "the compositor's text input entered the window");
    // Where the second field's caret glyph is (the child printed it), as its cursor rectangle.
    let caret = out.lines().find_map(|l| l.strip_prefix("caret glyph: ")).expect("the caret glyph printed");
    let caret = format!("set_cursor_rectangle({})", caret.split(' ').collect::<Vec<_>>().join(", "));
    // The text input's requests, in order (a long text's end only).
    let requests: Vec<String> = out
        .lines()
        .filter_map(|l| l.split_once(" -> zwp_text_input_v3#")?.1.split_once('.').map(|(_, r)| r))
        .map(|r| {
            if r.len() > 60 {
                format!("…{}", r.chars().skip(r.chars().count() - 20).collect::<String>())
            } else {
                r.to_string()
            }
        })
        .collect();
    assert_eq!(
        requests,
        [
            // The first field: enabled with its text (the caret at its end) and kind (auto-correction: completion and
            // spell checking); its place not known yet.
            "enable()",
            "set_surrounding_text(\"merhaba\", 7, 7)",
            "set_content_type(3, 0)",
            "commit()",
            // The script's typing (the keyboard's: the app's doing) and the caret's place (px / the scale: points).
            "set_surrounding_text(\"merhabaa\", 8, 8)",
            "set_text_change_cause(1)",
            "set_cursor_rectangle(10, 20, 2, 20)",
            "commit()",
            // The app's text of 6003 bytes: its last 3999 (whole characters), the caret at the end.
            "…ğğğson\", 3999, 3999)",
            "set_text_change_cause(1)",
            "commit()",
            // Another field: the first disabled, it enabled afresh (an e-mail address's kind).
            "disable()",
            "commit()",
            "enable()",
            "set_surrounding_text(\"a@b\", 3, 3)",
            "set_content_type(3, 6)",
            "commit()",
            // Its text layout told: the cursor rectangle at the caret's glyph (after "a@b").
            caret.as_str(),
            "commit()",
            // Disabled as the app quits, the text input destroyed with the platform.
            "disable()",
            "commit()",
            "destroy()",
        ],
        "the text input's requests"
    );
}

/// Mesa's Intel ICD, where there is an Intel GPU to drive (a CI runner has the ICD's file but no GPU).
fn intel_icd() -> Option<&'static str> {
    let path = "/usr/share/vulkan/icd.d/intel_icd.json";
    let intel_gpu = std::fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .any(|card| std::fs::read_to_string(card.path().join("device/vendor")).is_ok_and(|v| v.trim() == "0x8086"));
    (intel_gpu && Path::new(path).exists()).then_some(path)
}

fn main() -> ExitCode {
    if let Some(child) = std::env::var_os(CHILD) {
        if child == "editor" {
            return App::new("Düzenleyici").size(360.dp(), 480.dp()).run(Editor);
        }
        if child == "windows" {
            return App::new("Pencereler").size(360.dp(), 480.dp()).run(TwoWindows);
        }
        if child == "extras" {
            return App::new("Ekstralar").size(360.dp(), 480.dp()).run(Extras);
        }
        if child == "rounded" {
            return App::new("Ana pencere").size(780.dp(), 560.dp()).run(Rounded);
        }
        if child == "panel" {
            return App::new("Panel testi").size(360.dp(), 480.dp()).run(Panel);
        }
        if child == "clipboard" {
            return App::new("Pano").size(360.dp(), 480.dp()).run(ClipboardWatcher);
        }
        if child == "clipwrite" {
            return App::new("Pano yazar").application(clip_writer);
        }
        #[cfg(target_os = "linux")]
        if child == "clipreader" {
            return if read_as_another_app("x-special/gnome-copied-files") {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(3)
            };
        }
        #[cfg(target_os = "linux")]
        if child == "copier" {
            return if copy_as_another_app("kompoz-pano", 4) { ExitCode::SUCCESS } else { ExitCode::from(3) };
        }
        if child == "pip" {
            return App::new("Resim içinde resim").size(360.dp(), 480.dp()).run(PictureInPicture);
        }
        if child == "backdrop" {
            return App::new("Arka plan").size(360.dp(), 480.dp()).run(Backdrop);
        }
        #[cfg(target_os = "linux")]
        if child == "mover" {
            return pointer_mover::run(10);
        }
        if child == "hidden" {
            return App::new("Gizli imleç").size(780.dp(), 560.dp()).run(HiddenPointer);
        }
        #[cfg(target_os = "linux")]
        if child == "tray" {
            let app =
                kompozable_lambda!(|app: &kompoz_ui::window::ApplicationScope| hide_to_tray::HideToTray(app.clone()));
            return App::new("Tepsi testi").application(app);
        }
        if child == "portal" {
            return App::new("Ana").size(360.dp(), 480.dp()).run(PortalDialog);
        }
        if child == "glass" {
            return App::new("Çizgili").size(780.dp(), 560.dp()).run(DecoratedGlass);
        }
        return App::new("Sayaç").size(360.dp(), 480.dp()).run(Counter);
    }
    if std::env::var("KOMPOZ_DISPLAY_TESTS").as_deref() != Ok("1") {
        println!("skipped: the Wayland display tests run with KOMPOZ_DISPLAY_TESTS=1");
        return ExitCode::SUCCESS;
    }
    let lavapipe = lavapipe_icd();
    let lavapipe = lavapipe.as_str();
    let mut runs: Vec<(&str, Drive, Vec<(&str, &str)>)> =
        vec![("lavapipe", Drive::Counter, vec![("VK_DRIVER_FILES", lavapipe)])];
    if let Some(intel) = intel_icd() {
        runs.push(("intel", Drive::Counter, vec![("VK_DRIVER_FILES", intel)]));
    }
    runs.push((
        "fallbacks",
        Drive::Counter,
        vec![
            ("VK_DRIVER_FILES", lavapipe),
            (
                "KOMPOZ_WAYLAND_IGNORE",
                "wp_cursor_shape_manager_v1,wp_fractional_scale_manager_v1,wp_viewporter,zxdg_decoration_manager_v1",
            ),
        ],
    ));
    runs.push((
        "kompoz decorations, scale 1.5",
        Drive::Counter,
        vec![("VK_DRIVER_FILES", lavapipe), ("KOMPOZ_DECORATIONS", "kompoz"), ("KOMPOZ_SCALE", "1.5")],
    ));
    runs.push((
        "kompoz title bar",
        Drive::TitleBar,
        vec![("VK_DRIVER_FILES", lavapipe), ("KOMPOZ_DECORATIONS", "kompoz")],
    ));
    runs.push((
        "windows: lavapipe, KompozR's decorations",
        Drive::Windows,
        vec![("VK_DRIVER_FILES", lavapipe), ("KOMPOZ_DECORATIONS", "kompoz")],
    ));
    for (name, stays) in [("panel: lavapipe, closed as its focus goes", false), ("panel: lavapipe, staying", true)] {
        runs.push((name, Drive::Panel(stays), vec![("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1")]));
    }
    // (GNOME's way, on any compositor: no layer-shell, the panel a plain undecorated toplevel)
    runs.push((
        "panel: lavapipe, staying, no layer-shell",
        Drive::Panel(true),
        vec![("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1"), ("KOMPOZ_WAYLAND_IGNORE", "zwlr_layer_shell_v1")],
    ));
    #[cfg(target_os = "linux")]
    {
        runs.push(("extras: lavapipe, the menu bar drawn", Drive::Extras(false), vec![("VK_DRIVER_FILES", lavapipe)]));
        runs.push(("extras: lavapipe, a global menu", Drive::Extras(true), vec![("VK_DRIVER_FILES", lavapipe)]));
    }
    // (stage 19) The clipboard followed through data-control, and without it (wl_data_device as the window has the
    // keyboard).
    #[cfg(target_os = "linux")]
    {
        runs.push(("clipboard: lavapipe, data-control", Drive::Clipboard, vec![("VK_DRIVER_FILES", lavapipe)]));
        runs.push((
            "clipboard: lavapipe, the window's selection",
            Drive::Clipboard,
            vec![
                ("VK_DRIVER_FILES", lavapipe),
                ("KOMPOZ_WAYLAND_IGNORE", "ext_data_control_manager_v1,zwlr_data_control_manager_v1"),
            ],
        ));
    }
    // (stage 20) Copied with no window open: through data-control (the staging protocol where the compositor has
    // it, else wlr's), and with wlr's alone.
    #[cfg(target_os = "linux")]
    {
        runs.push(("clipwrite: no window, data-control", Drive::ClipWrite, vec![]));
        runs.push((
            "clipwrite: no window, wlr-data-control",
            Drive::ClipWrite,
            vec![("KOMPOZ_WAYLAND_IGNORE", "ext_data_control_manager_v1")],
        ));
        // (stage 21) Files cut, not copied: GNOME's and KDE's marks.
        runs.push(("clipwrite: no window, files cut", Drive::ClipWrite, vec![("KOMPOZ_TEST_CLIP_CUT", "1")]));
    }
    // (stage 20) An undecorated transparent window's rounded corners and shadow, read back from what kwin shows.
    for (name, shadow) in [("rounded: lavapipe, its shadow KompozR's", true), ("rounded: lavapipe, no shadow", false)] {
        runs.push((name, Drive::Rounded(shadow), vec![("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1")]));
    }
    // (stage 19) A minimized window composing; picture-in-picture on a layer surface, and without layer-shell.
    runs.push(("counter: lavapipe, minimized for real", Drive::Minimized, vec![("VK_DRIVER_FILES", lavapipe)]));
    runs.push((
        "pip: lavapipe, a layer surface",
        Drive::Pip(true),
        vec![("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1")],
    ));
    runs.push((
        "pip: lavapipe, no layer-shell",
        Drive::Pip(false),
        vec![("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1"), ("KOMPOZ_WAYLAND_IGNORE", "zwlr_layer_shell_v1")],
    ));
    if let Some(intel) = intel_icd() {
        // (stage 20) On Intel's driver, whose WSI presents with explicit sync where the compositor has
        // linux-drm-syncobj (KWin on a GPU): the window's device rebuilt for picture-in-picture, the platform's commits
        // between the WSI's presents (a downstream app's connection broke on a commit inside one).
        runs.push((
            "pip: intel, a layer surface",
            Drive::Pip(true),
            vec![("VK_DRIVER_FILES", intel), ("WAYLAND_DEBUG", "1")],
        ));
    }
    // (stage 20) A window's backdrop blurred: ext-background-effect, and KDE's own blur with the staging global
    // ignored.
    runs.push((
        "backdrop: lavapipe, ext-background-effect",
        Drive::Backdrop(true),
        vec![("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1")],
    ));
    runs.push((
        "backdrop: lavapipe, KDE's blur",
        Drive::Backdrop(false),
        vec![
            ("VK_DRIVER_FILES", lavapipe),
            ("WAYLAND_DEBUG", "1"),
            ("KOMPOZ_WAYLAND_IGNORE", "ext_background_effect_manager_v1"),
        ],
    ));
    // (stage 20) A decorated transparent window's backdrop: the compositor's frame round it, its whole surface
    // blurred (ext-background-effect, and KDE's own blur).
    runs.push((
        "decorated backdrop: lavapipe, ext-background-effect",
        Drive::DecoratedBackdrop(true),
        vec![("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1")],
    ));
    runs.push((
        "decorated backdrop: lavapipe, KDE's blur",
        Drive::DecoratedBackdrop(false),
        vec![
            ("VK_DRIVER_FILES", lavapipe),
            ("WAYLAND_DEBUG", "1"),
            ("KOMPOZ_WAYLAND_IGNORE", "ext_background_effect_manager_v1"),
        ],
    ));
    // (stage 20) The pointer hidden over a window: with cursor-shape-v1, and by the theme's surface.
    runs.push((
        "hidden pointer: lavapipe, cursor-shape",
        Drive::HiddenPointer(true),
        vec![("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1")],
    ));
    runs.push((
        "hidden pointer: lavapipe, the theme's cursor",
        Drive::HiddenPointer(false),
        vec![
            ("VK_DRIVER_FILES", lavapipe),
            ("WAYLAND_DEBUG", "1"),
            ("KOMPOZ_WAYLAND_IGNORE", "wp_cursor_shape_manager_v1"),
        ],
    ));
    // (stage 20) A window hidden to the tray and shown again from its menu.
    #[cfg(target_os = "linux")]
    runs.push(("hide to tray: lavapipe", Drive::HideToTray, vec![("VK_DRIVER_FILES", lavapipe)]));
    // (stage 20) A desktop portal's dialog made the child of another window (xdg-foreign's importer); without the
    // importer, and with a handle the compositor doesn't know: unparented, open all the same.
    let portal = [("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1"), ("KOMPOZ_DECORATIONS", "kompoz")];
    runs.push(("portal: a dialog over its parent", Drive::Portal(true, None), portal.to_vec()));
    let mut no_importer = portal.to_vec();
    // (neither half, as on Weston: nothing exported, nothing imported)
    no_importer.push(("KOMPOZ_WAYLAND_IGNORE", "zxdg_importer_v2,zxdg_exporter_v2"));
    runs.push((
        "portal: no importer",
        Drive::Portal(false, Some("the compositor has no zxdg_importer_v2")),
        no_importer,
    ));
    let mut unknown = portal.to_vec();
    unknown.push(("KOMPOZ_TEST_PARENT", "wayland:kompoz-no-such-handle"));
    runs.push(("portal: an unknown handle", Drive::Portal(false, Some("foreign parent is gone")), unknown));
    runs.push((
        "editor: lavapipe, the protocol logged",
        Drive::Editor,
        vec![("VK_DRIVER_FILES", lavapipe), ("WAYLAND_DEBUG", "1")],
    ));
    let mut tests = kompoz_test_runner::Runner::new().start();
    for (name, drive, env) in runs {
        if !tests.selects(name) {
            continue;
        }
        let work = std::env::temp_dir().join(format!(
            "kompoz-wayland-test-{}-{}",
            std::process::id(),
            name.replace([' ', ':', ','], "-")
        ));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        let passed = tests.test(name, || {
            let compositor = Compositor::start(&work, &format!("kompoz-test-{}", std::process::id()));
            match drive {
                Drive::Counter => {
                    let out = run_counter(&compositor, &work, &env, counter_script(&work));
                    check(&work, &out);
                }
                Drive::TitleBar => {
                    let out = run_counter(&compositor, &work, &env, title_bar_script(&work));
                    check_title_bar(&work, &out);
                }
                Drive::Editor => {
                    let out = run_app(&compositor, &work, "editor", "wait 30;type a;wait 10;quit", &env);
                    check_editor(&out);
                }
                Drive::Windows => {
                    let out = run_app(&compositor, &work, "windows", &windows_script(&work), &env);
                    check_windows(&work, &out);
                }
                #[cfg(target_os = "linux")]
                Drive::ClipWrite => {
                    let (out, read) = run_with_reader(&compositor, &work, &env);
                    let has = |key: &str| env.iter().any(|(k, _)| *k == key);
                    check_clip_write(&out, read, has("KOMPOZ_WAYLAND_IGNORE"), has("KOMPOZ_TEST_CLIP_CUT"));
                }
                #[cfg(target_os = "linux")]
                Drive::Clipboard => {
                    let out = run_with_copier(&compositor, &work, &env);
                    check_clipboard(out, env.iter().any(|(k, _)| *k == "KOMPOZ_WAYLAND_IGNORE"));
                }
                Drive::Rounded(shadow) => {
                    let mut env = env.clone();
                    if !shadow {
                        env.push(("KOMPOZ_TEST_NO_SHADOW", "1"));
                    }
                    let (out, shot) = run_rounded(&compositor, &work, &env);
                    check_rounded(&work, &out, shot, shadow);
                }
                Drive::Minimized => {
                    let out = run_counter(&compositor, &work, &env, minimized_script(&work));
                    check_minimized(&work, &out);
                }
                Drive::Pip(layer) => {
                    let out = run_app(&compositor, &work, "pip", &pip_script(&work), &env);
                    check_pip(&work, &out, layer);
                }
                Drive::Backdrop(ext) => {
                    let out = run_app(&compositor, &work, "backdrop", &backdrop_script(&work), &env);
                    check_backdrop(&work, &out, ext);
                }
                Drive::HiddenPointer(shapes) => {
                    // (kwin's fake input moving its pointer over the window as it opens)
                    let mut mover = Command::new(std::env::current_exe().unwrap())
                        .env(CHILD, "mover")
                        .env("WAYLAND_DISPLAY", &compositor.socket)
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .unwrap();
                    let out = run_app(&compositor, &work, "hidden", "wait 20;sleep 3000;wait 5;quit", &env);
                    let _ = mover.kill();
                    let _ = mover.wait();
                    check_hidden_pointer(&out, shapes);
                }
                Drive::Portal(parented, told) => {
                    let out = run_app(&compositor, &work, "portal", &portal_script(&work), &env);
                    check_portal(&work, &out, parented, told);
                }
                Drive::DecoratedBackdrop(ext) => {
                    let (out, shot) = run_glass(&compositor, &work, &env);
                    check_decorated_backdrop(&work, &out, shot, ext);
                }
                Drive::Panel(stays) => {
                    let mut env = env.clone();
                    env.push(("KOMPOZ_TEST_PANEL_STAYS", if stays { "1" } else { "0" }));
                    let out = run_app(&compositor, &work, "panel", &panel_script(&work), &env);
                    check_panel(&work, &out, stays);
                }
                #[cfg(target_os = "linux")]
                Drive::HideToTray => hide_to_tray_on(&compositor, &work, &env),
                #[cfg(target_os = "linux")]
                Drive::Extras(global) => {
                    // (A global menu: the app's session bus a test's own, with a registrar on it.)
                    let bus = global.then(|| GlobalMenu::start(&work));
                    let mut env = env.clone();
                    if let Some(bus) = &bus {
                        env.push(("DBUS_SESSION_BUS_ADDRESS", bus.address.as_str()));
                    }
                    let out = run_app(&compositor, &work, "extras", &extras_script(&work, !global), &env);
                    // (The global menu only where the compositor takes the bar's address — KDE's appmenu, which
                    // kwin has and weston hasn't: elsewhere the bar is drawn, its shortcut still the window's.)
                    let exported = out.contains("the menu bar is the desktop's global menu");
                    if global && !exported {
                        println!("  (no appmenu on this compositor: the bar drawn, the registrar's export unseen)");
                    }
                    check_extras(&work, &out, !exported, !global);
                }
            }
        });
        if passed == Some(true) {
            let _ = std::fs::remove_dir_all(&work);
        } else {
            println!("  (kept: {})", work.display());
        }
    }
    if tests.finish().passed() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
