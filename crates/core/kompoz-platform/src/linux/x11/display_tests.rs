//! The X11 platform against a real X server (`KOMPOZ_DISPLAY_TESTS=1`, `DISPLAY` naming one: Xwayland on a Wayland
//! desktop, Xvfb in CI; else they pass without running): the clipboard between two apps' windows (each with a
//! connection and a thread of its own: the owner answers while the reader waits) as UTF-8, Latin-1, its targets and
//! in INCR parts both ways, all of an entry's types (HTML, an image as PNG — a large one in INCR parts —, a type of
//! the app's own), read only as they are asked for, ownership lost to another; a drop from another client (an XDND 5
//! source written here) with its status, what it offers read as a target asks for it (and no longer once the drop is
//! done) and its finish (once the core says a target took it); the keyboard's keys and text through
//! xkbcommon-x11, and through the input method's context; the input context's preedit style (on the spot where the
//! method can). The windows are never mapped, but a tray panel's and windows' at a place of the app's own. (Drags
//! of the app's own out to others: tests/drag_display.rs.)

use super::ffi::{self, Decoded, Display, InputMethod, KeyEvent, NONE, Window, XEvent};
use super::{X11Platform, sys};
use crate::app::{Event, Platform};
use kompoz_graphics::{ImageBitmap, decode_to_image_bitmap};
use kompoz_ui::clipboard::{ClipEntry, ClipItem, ClipValue, decode_text};
use kompoz_ui::input::{Key, KeyModifiers};
use std::ffi::c_long;
use std::sync::mpsc;
use std::time::Duration;

fn enabled() -> bool {
    std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_some_and(|v| v == "1")
}

/// A platform on the display with a window of its own, not shown.
fn platform() -> X11Platform {
    let mut p = X11Platform::connect().expect("an X display (KOMPOZ_DISPLAY_TESTS=1)");
    let window = p.display().create_window(100, 100, ffi::PROPERTY_CHANGE_MASK).expect("a window");
    p.adopt(window);
    p
}

/// The first event `matches` takes within five seconds.
fn wait(d: &Display, mut matches: impl FnMut(&XEvent) -> bool) -> Option<XEvent> {
    let deadline = sys::monotonic_now() + 5_000_000_000;
    d.flush();
    while sys::monotonic_now() < deadline {
        if let Some(e) = d.check_if_event(&mut matches) {
            return Some(e);
        }
        let _ = sys::poll(&mut [sys::PollFd::readable(d.connection_fd())], Some(Duration::from_millis(20)));
    }
    None
}

/// What the clipboard's owner is told to do (an entry isn't sent across threads: it is made there).
enum Owner {
    Text(String),
    /// Text, its HTML, an image and a type of the app's own.
    Rich,
    /// An image larger than a request carries.
    LargeImage,
    /// Answer requests until told otherwise; then say whether it still owns the clipboard.
    Stop,
}

/// An image of `width` × `height` pixels of noise (what PNG can't make smaller), the same each time.
fn noise(width: i32, height: i32) -> ImageBitmap {
    let mut state = 0x2545_f491_u32;
    let pixels = (0..width * height * 4)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 24) as u8
        })
        .collect();
    ImageBitmap::from_pixels(width, height, pixels).unwrap()
}

fn rich() -> ClipEntry {
    ClipEntry::new(vec![
        ClipItem::with_html_text("kalın yazı", "<b>kalın</b> yazı"),
        ClipItem::with_image(noise(3, 2)),
        ClipItem::of(vec![("application/x-kompoz-test".into(), ClipValue::Bytes(std::rc::Rc::from(&[7u8, 0, 9][..])))]),
    ])
}

#[test]
fn the_clipboard_goes_between_windows() {
    if !enabled() {
        return;
    }
    let (commands, received) = mpsc::channel::<Owner>();
    let (told, replies) = mpsc::channel::<bool>();
    let owner = std::thread::spawn(move || {
        let mut a = platform();
        loop {
            let entry = match received.try_recv() {
                Ok(Owner::Text(text)) => Some(ClipEntry::with_plain_text(text)),
                Ok(Owner::Rich) => Some(rich()),
                Ok(Owner::LargeImage) => Some(ClipEntry::with_image(noise(400, 300))),
                Ok(Owner::Stop) => break,
                Err(_) => None,
            };
            if let Some(entry) = entry {
                a.shared.set_clip_entry(Some(entry));
                told.send(a.shared.clipboard.borrow().owned).unwrap();
            }
            a.pump();
            a.wait(Some(Duration::from_millis(5)));
        }
        a.pump();
        told.send(a.shared.clipboard.borrow().owned).unwrap();
    });
    let b = platform();
    let set = |what: Owner| {
        commands.send(what).unwrap();
        assert!(replies.recv().unwrap(), "the owner owns the clipboard");
    };
    let read = || b.shared.clip_entry().expect("the clipboard holds something");

    // Text with letters beyond Latin-1, as UTF8_STRING.
    set(Owner::Text("Sayaç: ğüşıöç €".into()));
    let entry = read();
    assert_eq!(entry.read_plain_text().as_deref(), Some("Sayaç: ğüşıöç €"));
    assert!(entry.has_text());
    // What it can be had as; as STRING, Latin-1 (what Latin-1 lacks as '?').
    let a = b.shared.atoms;
    let (targets, kind) = b.shared.convert(a.CLIPBOARD, a.TARGETS, ffi::CURRENT_TIME).expect("the targets");
    assert_eq!(kind, ffi::XA_ATOM);
    let (longs, _) = targets.as_chunks::<{ size_of::<c_long>() }>();
    let targets: Vec<u64> = longs.iter().map(|&l| c_long::from_ne_bytes(l) as u64).collect();
    let d = b.display();
    for t in ["TARGETS", "UTF8_STRING", "STRING", "TEXT", "text/plain;charset=utf-8", "text/plain"] {
        assert!(targets.contains(&d.intern_atom(t)), "{t} among the targets");
    }
    let (latin1, kind) = b.shared.convert(a.CLIPBOARD, ffi::XA_STRING, ffi::CURRENT_TIME).expect("as STRING");
    assert_eq!((decode_text(&latin1, "STRING").as_str(), kind), ("Sayaç: ?ü??öç ?", ffi::XA_STRING));
    let (text, kind) = b.shared.convert(a.CLIPBOARD, a.TEXT, ffi::CURRENT_TIME).expect("as TEXT");
    assert_eq!((String::from_utf8(text).unwrap().as_str(), kind), ("Sayaç: ğüşıöç €", a.UTF8_STRING));
    assert!(b.shared.convert(a.CLIPBOARD, a.XdndActionCopy, ffi::CURRENT_TIME).is_none()); // (not a target)

    // A text larger than a request carries: in INCR parts, sent and read.
    let large: String = (0..300_000).map(|i| char::from(b'a' + (i % 26) as u8)).chain("ş".chars()).collect();
    assert!(large.len() > super::part_size(b.display().max_request_bytes()));
    set(Owner::Text(large.clone()));
    assert_eq!(read().read_plain_text().as_deref(), Some(large.as_str()));

    // All of an entry's types: described before anything is read, each read as it is asked for.
    set(Owner::Rich);
    let entry = read();
    let types = entry.clip_metadata().mime_types();
    for t in ["text/html", "image/png", "application/x-kompoz-test", "text/plain;charset=utf-8", "STRING"] {
        assert!(types.iter().any(|m| m == t), "{t} among {types:?}");
    }
    assert!(entry.clip_metadata().has_mime_type("image/*"));
    let item = &entry.items()[0];
    assert!(item.is_read_on_request());
    assert_eq!(item.text().as_deref(), Some("kalın yazı"));
    assert_eq!(item.html_text().as_deref(), Some("<b>kalın</b> yazı"));
    assert_eq!(item.image().expect("the image").pixels(), noise(3, 2).pixels());
    assert_eq!(item.bytes("application/x-kompoz-test").as_deref(), Some(&[7u8, 0, 9][..]));
    assert_eq!(item.bytes("image/jpeg"), None); // (not offered)

    // An image larger than a request carries: PNG in INCR parts.
    set(Owner::LargeImage);
    let entry = read();
    let png = entry.items()[0].bytes("image/png").expect("the image's PNG");
    assert!(png.len() > super::part_size(b.display().max_request_bytes()), "{} bytes", png.len());
    assert_eq!(decode_to_image_bitmap(&png).unwrap().pixels(), noise(400, 300).pixels());

    // The reader puts its own entry there: the owner loses it, and the reader reads its own (as it put it there);
    // what it read of the owner's can no longer be read.
    let before = read();
    b.shared.set_clip_entry(Some(rich()));
    let own = read();
    assert!(!own.items()[0].is_read_on_request());
    assert_eq!(own.items()[1].image().unwrap().pixels(), noise(3, 2).pixels());
    assert_eq!(before.items()[0].bytes("text/html"), None);
    commands.send(Owner::Stop).unwrap();
    assert!(!replies.recv().unwrap(), "the owner was told it lost the clipboard");
    owner.join().unwrap();
    // Let go: the clipboard holds nothing.
    b.shared.set_clip_entry(None);
    assert!(b.shared.clip_entry().is_none());
}

#[test]
fn drops_come_from_another_client() {
    if !enabled() {
        return;
    }
    let mut t = platform();
    let target = t.window();
    // The drag's source: another client, on its own thread, offering two files and HTML.
    let source = std::thread::spawn(move || {
        let d = Display::open().unwrap();
        let names = [
            c"XdndEnter",
            c"XdndPosition",
            c"XdndStatus",
            c"XdndDrop",
            c"XdndFinished",
            c"XdndSelection",
            c"text/uri-list",
            c"XdndActionCopy",
            c"text/html",
        ];
        let [enter, position, status, drop, finished, selection, uri_list, copy, html] =
            d.intern_atoms(&names).try_into().unwrap();
        let src: Window = d.create_window(1, 1, ffi::PROPERTY_CHANGE_MASK).unwrap();
        d.set_selection_owner(selection, src, ffi::CURRENT_TIME);
        let send = |kind, data: [c_long; 5]| d.send_client_message(target, target, kind, data, ffi::NO_EVENT_MASK);
        send(enter, [src as c_long, 5 << 24, uri_list as c_long, html as c_long, 0]);
        send(position, [src as c_long, 0, (50 << 16) | 60, 0, copy as c_long]);
        let message = |kind| {
            let e =
                wait(&d, |e| matches!(e.decode(), Decoded::ClientMessage { message_type, .. } if message_type == kind));
            match e.map(|e| e.decode()) {
                Some(Decoded::ClientMessage { data, .. }) => data,
                _ => panic!("no message {kind} from the target"),
            }
        };
        let status = message(status);
        send(drop, [src as c_long, 0, 1234, 0, 0]);
        let request = wait(&d, |e| matches!(e.decode(), Decoded::SelectionRequest { .. })).expect("the data asked for");
        let Decoded::SelectionRequest { requestor, selection: asked, target: kind, property, time } = request.decode()
        else {
            unreachable!()
        };
        assert_eq!((asked, kind, time), (selection, uri_list, 1234));
        d.set_property_8(
            requestor,
            property,
            uri_list,
            b"file:///tmp/a%20b.png\r\nfile:///home/kasim/G%C3%B6r.txt\r\n",
        );
        d.send_selection_notify(requestor, selection, kind, property, time);
        // (Only what a target asks for is read: the HTML isn't.)
        let finished = message(finished);
        (status, finished, src, copy)
    });
    let mut events = Vec::new();
    let deadline = sys::monotonic_now() + 10_000_000_000;
    while !events.iter().any(|e| matches!(e, Event::DropComplete { .. })) && sys::monotonic_now() < deadline {
        t.pump();
        events.extend(t.take_events().into_iter().map(|(_, e)| e));
        t.wait(Some(Duration::from_millis(5)));
    }
    let mime_types = vec!["text/uri-list".to_string(), "text/html".into()];
    assert_eq!(
        events,
        [
            Event::DropBegin { x: 50.0, y: 60.0, mime_types },
            Event::DropMove { x: 50.0, y: 60.0 },
            Event::DropData { x: 50.0, y: 60.0 },
            Event::DropComplete { x: 50.0, y: 60.0 },
        ]
    );
    // A target reads the files (the source asked for them now), as the core would before it says it is done.
    let entry = t.take_drop_entry().expect("what the drop carries");
    assert!(t.take_drop_entry().is_none());
    assert_eq!(entry.files(), ["/tmp/a b.png", "/home/kasim/Gör.txt"]);
    // The core took it (a target did): the finish goes; what it offered can't be read from then on.
    t.drop_done(true);
    assert_eq!(entry.items()[0].bytes("text/html"), None);
    let (status, finished, src, copy) = source.join().unwrap();
    // Taken, each move to be told, copied; then finished, accepted, copied.
    assert_eq!((status[0] as Window, status[1], status[4] as u64), (target, 3, copy));
    assert_eq!((finished[0] as Window, finished[1], finished[2] as u64), (target, 1, copy));
    assert_ne!(src, NONE);
}

#[test]
fn keys_and_text_are_waylands() {
    if !enabled() {
        return;
    }
    let mut p = platform();
    let window = p.window();
    let d = p.shared.display.clone();
    // Without an input method's context: xkbcommon's keys, its text through the compose table.
    let none = InputMethod::new(d.clone());
    let key = |p: &mut X11Platform, ime: &InputMethod, state: u32, press: bool, typing: bool| {
        p.keyboard.key(&d, ime, &KeyEvent::synthetic(&d, window, 38, state, press), 7, typing) // (AC01: A)
    };
    assert!(p.keyboard.xkb.is_some(), "the keymap through xkbcommon-x11");
    let a = |code_point: char, modifiers| Event::KeyDown {
        key: Key::A,
        code_point: code_point as i32,
        modifiers,
        time: 7,
        from_soft_keyboard: false,
    };
    assert_eq!(key(&mut p, &none, 0, true, true), [a('a', KeyModifiers::None), Event::Text("a".into())]);
    assert_eq!(key(&mut p, &none, 0, true, false), [a('a', KeyModifiers::None)]);
    assert_eq!(key(&mut p, &none, 1, true, true), [a('A', KeyModifiers::Shift), Event::Text("A".into())]);
    // With Ctrl: no text, the control character (xkbcommon's, as on Wayland).
    assert_eq!(key(&mut p, &none, 4, true, true), [a('\u{1}', KeyModifiers::Ctrl)]);
    assert_eq!(key(&mut p, &none, 0x40, true, true)[0], a('a', KeyModifiers::Meta), "Super is Meta");
    assert!(matches!(key(&mut p, &none, 0, false, true)[..], [Event::KeyUp { key: Key::A, .. }]));
    // Through the input method's context (the desktop's, or X's own), focused: its lookup types.
    let mut ime = InputMethod::new(d.clone());
    if ime.open() {
        ime.create_context(window, ffi::XPoint { x: 10, y: 20 });
        assert!(ime.has_context(), "a context for the window");
        ime.focus(true, ffi::XPoint { x: 10, y: 30 });
        assert_eq!(key(&mut p, &ime, 1, true, true), [a('A', KeyModifiers::Shift), Event::Text("A".into())]);
        ime.focus(false, ffi::XPoint::default());
        ime.destroy_context();
    }
}

/// A tray icon's panel (`WindowSpec::popup`): an undecorated utility window kept above,
/// out of the taskbar and the pager, at its anchor's monitor's work area's edge nearer the anchor (the window manager
/// told the place is the user's own); with `focus_on_hover`, the pointer coming over it (XInput 2's enter) gives it
/// the input focus. (A window of its own, mapped; not focusable, so that no window manager gives it the focus.)
#[test]
fn a_tray_panel_is_a_utility_window_at_its_anchor_taking_the_focus_on_hover() {
    if !enabled() {
        return;
    }
    use crate::app::WindowSpec;
    use kompoz_graphics::{Dp, IntOffset, IntRect, IntSize};
    use kompoz_ui::window::WindowPopup;
    let mut p = X11Platform::connect().expect("an X display (KOMPOZ_DISPLAY_TESTS=1)");
    let d = p.shared.display.clone();
    let root = d.geometry(d.root()).expect("the root's size");
    let anchor = IntOffset { x: root.width - 10, y: 5 };
    let popup = WindowPopup { anchor: Some(anchor), dismiss_on_focus_loss: false, focus_on_hover: true };
    let mut spec = WindowSpec::main("Panel", Dp(120.0), Dp(90.0));
    spec.popup = Some(popup);
    spec.focusable = false;
    p.open_window(&spec, kompoz_gpu::device::Backend::Vulkan).expect("the panel opened");
    let window = p.window();
    let a = p.shared.atoms;
    let longs = |property| d.property(window, property, false).map(|v| v.longs()).unwrap_or_default();
    assert_eq!(longs(a._NET_WM_WINDOW_TYPE), [a._NET_WM_WINDOW_TYPE_UTILITY as c_long], "a utility window");
    let states = longs(a._NET_WM_STATE);
    for state in [a._NET_WM_STATE_ABOVE, a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER] {
        assert!(states.contains(&(state as c_long)), "above, out of the taskbar and the pager: {states:?}");
    }
    assert_eq!(longs(a._MOTIF_WM_HINTS), [2, 0, 0, 0, 0], "undecorated");
    // At the top right of the anchor's monitor's work area (its own computing: crate::app::popup_position's tests).
    let monitor = d
        .crtcs()
        .iter()
        .filter(|c| c.mode.is_some())
        .map(|c| IntRect::new(c.x, c.y, c.x + c.width as i32, c.y + c.height as i32))
        .find(|r| r.contains(anchor))
        .unwrap_or(IntRect::new(0, 0, root.width, root.height));
    let area = d.property(d.root(), a._NET_WORKAREA, false).map(|v| v.longs()).unwrap_or_default();
    let work = match area.as_slice() {
        [x, y, w, h, ..] => IntRect::new(*x as i32, *y as i32, (x + w) as i32, (y + h) as i32),
        _ => monitor,
    };
    let at = crate::app::popup_position(anchor, monitor, work, IntSize::new(120, 90));
    assert_eq!(p.win.position, (at.x, at.y));
    assert_eq!(at.x + 120, monitor.right.min(work.right), "at the right end: kept on the monitor");
    let hints = longs(ffi::XA_WM_NORMAL_HINTS);
    assert_eq!((hints[0] & 1, hints[1], hints[2]), (1, at.x as c_long, at.y as c_long), "USPosition, there");
    // Shown; the pointer coming over it: the input focus its, at the entering's time.
    assert!(wait(&d, |e| e.kind() == ffi::EXPOSE && e.window() == window).is_some(), "the panel mapped");
    let enter = ffi::XiEvent::Crossing {
        enter: true,
        source: 2,
        x: 10.0,
        y: 10.0,
        mode: ffi::XI_NOTIFY_NORMAL,
        mods: 0,
        time: 0, // (CurrentTime)
    };
    p.xi_input(enter);
    assert!(
        wait(&d, |e| e.kind() == ffi::FOCUS_IN && e.window() == window).is_some(),
        "focus_on_hover: the focus given as the pointer came"
    );
    assert!(p.win.events.iter().any(|e| matches!(e, Event::MouseMove { .. })), "the pointer's move told too");
    p.close_window();
}

/// A layer window (`WindowSpec::layer`) at the screen's top: a dock window (`_NET_WM_WINDOW_TYPE_DOCK`) above the
/// others, on every desktop, out of the taskbar and the pager, undecorated, taking no keyboard (WM_HINTS' input off),
/// its room reserved (`_NET_WM_STRUT_PARTIAL`, and the older `_NET_WM_STRUT`); one in a corner a utility window
/// below the others, reserving nothing.
#[test]
fn a_layer_window_is_a_dock_with_its_strut() {
    if !enabled() {
        return;
    }
    use crate::app::{LayerSpec, PhysicalAnchor, WindowSpec};
    use kompoz_graphics::{Dp, LayoutDirection};
    use kompoz_ui::window::{LayerAnchor, LayerKeyboard, LayerLevel, WindowLayer};
    let mut p = X11Platform::connect().expect("an X display (KOMPOZ_DISPLAY_TESTS=1)");
    let d = p.shared.display.clone();
    let a = p.shared.atoms;
    let (monitor, ..) = p.layer_monitor();
    let mut layer = WindowLayer::default();
    layer.anchor = LayerAnchor::Top;
    layer.keyboard = LayerKeyboard::None;
    layer.reserve_space = true;
    let mut spec = WindowSpec::main("Bar", Dp(200.0), Dp(36.0));
    spec.layer = Some(LayerSpec::resolved(&layer, LayoutDirection::Ltr));
    spec.resizable = false;
    p.open_window(&spec, kompoz_gpu::device::Backend::Vulkan).expect("the bar opened");
    let window = p.window();
    let longs = |window, property| d.property(window, property, false).map(|v| v.longs()).unwrap_or_default();
    assert_eq!(longs(window, a._NET_WM_WINDOW_TYPE), [a._NET_WM_WINDOW_TYPE_DOCK as c_long], "a dock window");
    let states = longs(window, a._NET_WM_STATE);
    for state in
        [a._NET_WM_STATE_ABOVE, a._NET_WM_STATE_STICKY, a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER]
    {
        assert!(states.contains(&(state as c_long)), "above, sticky, out of the taskbar and the pager: {states:?}");
    }
    assert!(!states.contains(&(a._NET_WM_STATE_BELOW as c_long)));
    assert_eq!(longs(window, a._MOTIF_WM_HINTS), [2, 0, 0, 0, 0], "undecorated");
    let hints = longs(window, ffi::XA_WM_HINTS);
    assert_eq!(hints[..2], [1, 0], "WM_HINTS: an input hint, no input: no keyboard");
    let top = monitor.top as c_long;
    let want = [0, 0, top + 36, 0, 0, 0, 0, 0, monitor.left as c_long, (monitor.right - 1) as c_long, 0, 0];
    assert_eq!(longs(window, a._NET_WM_STRUT_PARTIAL), want, "the strut reserving the top edge");
    assert_eq!(longs(window, a._NET_WM_STRUT), want[..4], "and the older one");
    assert_eq!(p.win.size.get(), (monitor.right - monitor.left, 36), "the monitor's width, 36 high");
    assert_eq!(p.win.position, (monitor.left, monitor.top));
    // (not resizable: held to the size it was placed at, the monitor's width, not the 200 it was asked)
    let normal = longs(window, ffi::XA_WM_NORMAL_HINTS);
    let width = (monitor.right - monitor.left) as c_long;
    assert_eq!(normal[5..9], [width, 36, width, 36], "WM_NORMAL_HINTS: its placed size, least and largest");
    assert!(longs(window, a._NET_WM_USER_TIME).is_empty(), "no keyboard: no user time asked");
    // Placed again (as when the screen changes, a resolution or a primary monitor): what a stale window had is put
    // right (the strut gone, the place moved: back).
    d.delete_property(window, a._NET_WM_STRUT_PARTIAL);
    p.win.position = (7, 7);
    p.place_layer_window();
    assert_eq!(longs(window, a._NET_WM_STRUT_PARTIAL), want, "the strut told again");
    assert_eq!(p.win.position, (monitor.left, monitor.top));
    // (stage 21) Its size asked anew (its state's): placed again, the monitor's width kept along the top, 48 high,
    // its strut and size hints told again.
    p.set_window_size(200, 48);
    let want = [0, 0, top + 48, 0, 0, 0, 0, 0, monitor.left as c_long, (monitor.right - 1) as c_long, 0, 0];
    assert_eq!(longs(window, a._NET_WM_STRUT_PARTIAL), want, "the strut: the new thickness");
    assert_eq!(longs(window, a._NET_WM_STRUT), want[..4]);
    let normal = longs(window, ffi::XA_WM_NORMAL_HINTS);
    assert_eq!(normal[5..9], [width, 48, width, 48], "WM_NORMAL_HINTS: the new placed size");
    assert_eq!(p.win.position, (monitor.left, monitor.top), "where it was");
    let deadline = sys::monotonic_now() + 5_000_000_000;
    while d.geometry(window).is_some_and(|g| (g.width, g.height) != (width as i32, 48)) {
        assert!(sys::monotonic_now() < deadline, "the X window the monitor's width by 48: {:?}", d.geometry(window));
        std::thread::sleep(Duration::from_millis(20));
    }
    p.close_window();

    // A corner: a utility window, below the others, reserving nothing.
    let mut corner = WindowLayer::default();
    corner.anchor = LayerAnchor::BottomEnd;
    corner.level = LayerLevel::Bottom;
    corner.reserve_space = true;
    let mut spec = WindowSpec::main("Widget", Dp(300.0), Dp(200.0));
    spec.layer = Some(LayerSpec::resolved(&corner, LayoutDirection::Ltr));
    p.open_window(&spec, kompoz_gpu::device::Backend::Vulkan).expect("the widget opened");
    let window = p.window();
    assert_eq!(longs(window, a._NET_WM_WINDOW_TYPE), [a._NET_WM_WINDOW_TYPE_UTILITY as c_long]);
    let states = longs(window, a._NET_WM_STATE);
    assert!(
        states.contains(&(a._NET_WM_STATE_BELOW as c_long)) && !states.contains(&(a._NET_WM_STATE_ABOVE as c_long))
    );
    assert!(longs(window, a._NET_WM_STRUT_PARTIAL).is_empty(), "no room reserved at a corner");
    assert_eq!(longs(window, a._NET_WM_USER_TIME), [0], "OnDemand: not focused as it maps (user time 0)");
    assert_eq!(p.win.position, (monitor.right - 300, monitor.bottom - 200));
    // Its content laid out right to left now: its end the bottom left, the window moved there (not made again).
    let rtl = LayerSpec::resolved(&corner, LayoutDirection::Rtl);
    assert_eq!(rtl.anchor, PhysicalAnchor::BottomLeft);
    p.place_layer(&rtl);
    assert_eq!(p.window(), window, "the same window");
    assert_eq!(p.win.position, (monitor.left, monitor.bottom - 200));
    p.close_window();
}

/// (stage 21) A layer window's margin and size are dp: as the desktop's scale changes (Xft.dpi in the root window's
/// resources), the window is placed again in pixels at the new scale — a top panel of 36 dp and an 8 dp margin 72 px
/// high and 16 px in at twice the scale, its strut and size hints with it —, and back again.
#[test]
fn a_layer_window_follows_the_desktops_scale() {
    if !enabled() || std::env::var_os("KOMPOZ_SCALE").is_some() {
        return;
    }
    use crate::app::{LayerSpec, WindowSpec};
    use kompoz_graphics::{Dp, LayoutDirection};
    use kompoz_ui::window::{LayerAnchor, LayerKeyboard, WindowLayer};
    let mut p = X11Platform::connect().expect("an X display (KOMPOZ_DISPLAY_TESTS=1)");
    let d = p.shared.display.clone();
    let a = p.shared.atoms;
    let root = d.root();
    // (the display's resources as they were put back however the test ends)
    struct Restore(std::rc::Rc<Display>, ffi::Atom, Option<Vec<u8>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let (d, resources) = (&self.0, self.1);
            match &self.2 {
                Some(bytes) => d.set_property_8(d.root(), resources, ffi::XA_STRING, bytes),
                None => d.delete_property(d.root(), resources),
            }
            d.flush();
        }
    }
    let before = d.property(root, a.RESOURCE_MANAGER, false).map(|v| v.bytes);
    let _restore = Restore(d.clone(), a.RESOURCE_MANAGER, before);
    let set_dpi = |dpi: u32| {
        d.set_property_8(root, a.RESOURCE_MANAGER, ffi::XA_STRING, format!("Xft.dpi:\t{dpi}\n").as_bytes());
        d.flush();
    };
    set_dpi(96);
    // (until the platform has read it)
    let read = |p: &mut X11Platform, scale: f64| {
        let deadline = sys::monotonic_now() + 5_000_000_000;
        while sys::monotonic_now() < deadline && p.dpi_scale != scale {
            p.wait(Some(Duration::from_millis(20)));
            p.pump();
            p.take_events();
        }
        p.dpi_scale == scale
    };
    assert!(read(&mut p, 1.0), "Xft.dpi 96");
    let (monitor, ..) = p.layer_monitor();
    let mut layer = WindowLayer::default();
    layer.anchor = LayerAnchor::Top;
    layer.keyboard = LayerKeyboard::None;
    layer.reserve_space = true;
    layer.margin = Dp(8.0);
    let mut spec = WindowSpec::main("Bar", Dp(200.0), Dp(36.0));
    spec.layer = Some(LayerSpec::resolved(&layer, LayoutDirection::Ltr));
    spec.resizable = false;
    p.open_window(&spec, kompoz_gpu::device::Backend::Vulkan).expect("the bar opened");
    let window = p.window();
    let longs = |window, property| d.property(window, property, false).map(|v| v.longs()).unwrap_or_default();
    let strut = |thickness: c_long| {
        let (left, right) = (monitor.left as c_long, (monitor.right - 1) as c_long);
        vec![0, 0, monitor.top as c_long + thickness, 0, 0, 0, 0, 0, left, right, 0, 0]
    };
    assert_eq!(longs(window, a._NET_WM_STRUT_PARTIAL), strut(36 + 8), "at 1: 36 and 8 px");
    assert_eq!(p.win.asked_position, Some((monitor.left + 8, monitor.top + 8)));
    set_dpi(192);
    assert!(read(&mut p, 2.0), "Xft.dpi 192: twice the scale");
    assert_eq!(longs(window, a._NET_WM_STRUT_PARTIAL), strut(72 + 16), "at 2: 72 and 16 px");
    assert_eq!(p.win.asked_position, Some((monitor.left + 16, monitor.top + 16)), "16 px in");
    let width = (monitor.right - monitor.left - 32) as c_long;
    let normal = longs(window, ffi::XA_WM_NORMAL_HINTS);
    assert_eq!(normal[5..9], [width, 72, width, 72], "its size hints at the new scale");
    set_dpi(96);
    assert!(read(&mut p, 1.0), "back");
    assert_eq!(longs(window, a._NET_WM_STRUT_PARTIAL), strut(36 + 8), "at 1 again");
    p.close_window();
}

/// (stage 20) A window at a place of the app's own (Compose's `WindowPosition(x, y)`): moved there before it maps and
/// the place told in its size hints as the user's own (ICCCM's USPosition | PPosition, as AWT asks for it), so that a
/// window manager keeps it rather than placing the window itself (KWin centres it otherwise); moved while mapped
/// (`set_position`), there, its hints following. With no window manager (CI's Xvfb), the same. Undecorated: the X
/// window's place is the window's.
#[test]
fn a_window_at_a_place_of_its_own_is_kept_there() {
    placed_window(true);
}

/// (stage 20) The same of a decorated window: its place, asked for and told back, its window manager's frame's top
/// left (Compose's, AWT's), the X window inside it by the frame's extents (`_NET_FRAME_EXTENTS`, KWin's decoration;
/// none with no window manager).
#[test]
fn a_decorated_windows_place_is_its_frames() {
    placed_window(false);
}

fn placed_window(undecorated: bool) {
    if !enabled() {
        return;
    }
    use crate::app::WindowSpec;
    use kompoz_graphics::Dp;
    let mut p = X11Platform::connect().expect("an X display (KOMPOZ_DISPLAY_TESTS=1)");
    let d = p.shared.display.clone();
    let mut spec = WindowSpec::main("Placed", Dp(120.0), Dp(90.0));
    spec.undecorated = undecorated;
    spec.position = Some((Dp(300.0), Dp(200.0)));
    p.open_window(&spec, kompoz_gpu::device::Backend::Vulkan).expect("the window opened");
    let window = p.window();
    let scale = p.scale();
    let px = |v: f32| (v as f64 * scale).round() as i32;
    let hints = || d.property(window, ffi::XA_WM_NORMAL_HINTS, false).map(|v| v.longs()).unwrap_or_default();
    let h = hints();
    assert_eq!((h[0] & (1 | 4), h[1], h[2]), (5, px(300.0) as c_long, px(200.0) as c_long), "USPosition | PPosition");
    // Shown, and (with a window manager) managed: its WM_STATE set.
    let [wm_check, wm_state, frame_extents] =
        d.intern_atoms(&[c"_NET_SUPPORTING_WM_CHECK", c"WM_STATE", c"_NET_FRAME_EXTENTS"]).try_into().unwrap();
    let managed = d.property(d.root(), wm_check, false).is_some();
    let deadline = sys::monotonic_now() + 5_000_000_000;
    let shown = |p: &X11Platform| {
        p.display().geometry(window).is_some_and(|g| g.viewable)
            && (!managed || p.display().property(window, wm_state, false).is_some())
    };
    while !shown(&p) && sys::monotonic_now() < deadline {
        p.pump();
        p.wait(Some(Duration::from_millis(10)));
    }
    assert!(shown(&p), "the window shown (a window manager: {managed})");
    // Where its X window is on the screen, and where the platform tells the window is, once the window manager is
    // done with it (a second's events followed: a window manager may place and decorate a window a moment after it
    // manages it).
    let settled = |p: &mut X11Platform| {
        let deadline = sys::monotonic_now() + 1_000_000_000;
        while sys::monotonic_now() < deadline {
            p.pump();
            p.wait(Some(Duration::from_millis(10)));
        }
        p.pump();
        (p.display().translate_coordinates(window, p.display().root(), 0, 0), p.window_position())
    };
    let placed = settled(&mut p);
    // (the frame round it: left, right, top, bottom)
    let e = d.property(window, frame_extents, false).map(|v| v.longs()).unwrap_or_default();
    let (left, top) = match e[..] {
        [l, _, t, ..] => (l as i32, t as i32),
        _ => (0, 0),
    };
    println!("  (a window manager: {managed}; its frame's extents {e:?})");
    if managed && !undecorated {
        assert!(top > 0, "KWin's frame round the decorated window: {e:?}");
    }
    let want = (px(300.0), px(200.0));
    let inside = |(x, y): (i32, i32)| Some((x + left, y + top));
    assert_eq!(placed, (inside(want), Some(want)), "kept where the app asked, its frame there");
    // Moved while mapped: there, its hints following.
    let want = (px(400.0), px(260.0));
    p.set_position(want.0, want.1);
    assert_eq!(settled(&mut p), (inside(want), Some(want)), "moved, its frame there");
    let h = hints();
    assert_eq!((h[0] & (1 | 4), h[1], h[2]), (5, want.0 as c_long, want.1 as c_long), "the hints following");
}

#[test]
fn input_contexts_compose_on_the_spot_where_the_method_can() {
    if !enabled() {
        return;
    }
    let p = platform();
    let d = p.shared.display.clone();
    let mut ime = InputMethod::new(d);
    assert!(ime.open(), "the desktop's input method, or X's own");
    ime.create_context(p.window(), ffi::XPoint { x: 10, y: 20 });
    assert!(ime.has_context(), "a context for the window");
    // On the spot (XIMPreeditCallbacks) if the method has it, else over the spot (XIMPreeditPosition), else its own
    // way (XIMPreeditNothing); the status always its own (XIMStatusNothing).
    let (style, styles) = ime.preedit_styles();
    let has = |preedit: std::ffi::c_ulong| styles.contains(&(preedit | 0x0400));
    let expected = [0x0002, 0x0004].into_iter().find(|&s| has(s)).unwrap_or(0x0008);
    assert_eq!(style, expected, "styles {styles:x?}");
    // Told where the caret is, focused, given up and unfocused: nothing composed, nothing told.
    ime.focus(true, ffi::XPoint { x: 12, y: 40 });
    ime.reset();
    assert_eq!(ime.take_preedit(), None);
    assert_eq!(ime.preedit_text(), "");
    ime.focus(false, ffi::XPoint::default());
    ime.destroy_context();
    assert!(!ime.has_context());
}

/// (stage 19) A selection's changes followed through XFixes: another client taking it, then letting it go, each told
/// (a selection of the test's own: the desktop's clipboard isn't touched); after the watch ends, nothing more.
#[test]
fn a_selections_changes_are_followed_through_xfixes() {
    if !enabled() {
        return;
    }
    let watcher = Display::open().expect("an X display");
    if !watcher.follows_selections() {
        return; // (a server without XFixes)
    }
    let selection = watcher.intern_atom("KOMPOZ_TEST_FOLLOWED_SELECTION");
    watcher.follow_selection(selection, true);
    let other = Display::open().expect("a second connection");
    let window = other.create_window(10, 10, 0).expect("a window");
    other.set_selection_owner(selection, window, ffi::CURRENT_TIME);
    other.flush();
    let told = wait(&watcher, |e| watcher.selection_changed(e).is_some_and(|(s, _)| s == selection));
    assert!(told.is_some(), "the new owner told");
    other.set_selection_owner(selection, NONE, ffi::CURRENT_TIME);
    other.flush();
    let told = wait(&watcher, |e| watcher.selection_changed(e).is_some_and(|(s, _)| s == selection));
    assert!(told.is_some(), "the owner letting it go told");
    watcher.follow_selection(selection, false);
    other.set_selection_owner(selection, window, ffi::CURRENT_TIME);
    // Barriers, not a sleep: the server has handled the owner change (a round trip on `other`), then whatever it sent
    // `watcher` for it is queued (one on `watcher`); `follow_selection(.., false)` was itself a round trip.
    other.sync();
    watcher.sync();
    assert!(watcher.check_if_event(&mut |e| watcher.selection_changed(e).is_some()).is_none(), "no longer told");
}

/// (stage 19) A startup notification id's time (the spec's `…_TIME<time>`).
/// (stage 20) The window's theme told the window manager as the app is: the app's night mode deciding, the desktop's
/// theme where it follows it.
#[test]
fn the_windows_theme_variant_is_the_apps() {
    if !enabled() {
        return;
    }
    use kompoz_ui::night_mode::{NightMode, set_default_night_mode};
    let mut p = platform();
    let (d, window, a) = (p.shared.display.clone(), p.window(), p.shared.atoms);
    let variant = || d.property(window, a._GTK_THEME_VARIANT, false).map(|v| v.bytes);
    set_default_night_mode(NightMode::Yes);
    p.theme_variant();
    assert_eq!(variant().as_deref(), Some(&b"dark"[..]));
    set_default_night_mode(NightMode::No);
    p.theme_variant();
    assert_eq!(variant().as_deref(), Some(&b"light"[..]));
    set_default_night_mode(NightMode::FollowSystem);
    p.theme_variant();
    let system: &[u8] = if p.desktop.dark_theme() { b"dark" } else { b"light" };
    assert_eq!(variant().as_deref(), Some(system));
}

#[test]
fn a_startup_ids_time_is_read() {
    assert_eq!(super::startup_time("kwin-1234-host-myapp-1_TIME5678"), Some(5678));
    assert_eq!(super::startup_time("no-time-here"), None);
    assert_eq!(super::startup_time("x_TIME0"), None);
}

#[test]
fn a_resize_the_window_manager_paces_waits_for_the_apps_frame() {
    if !enabled() {
        return;
    }
    let mut p = platform();
    let window = p.window();
    let Some(counter) = p.enable_sync_request(window) else {
        return; // (a server without the X Synchronization extension: nothing to pace by)
    };
    // A round trip, not a flush: the server orders requests per connection only, so the window manager's queries on
    // its own connection below could be handled before the counter and its property exist.
    p.display().sync();
    // The window manager: another client, reading the window's counter and asking for a frame.
    let d = Display::open().unwrap();
    let [protocols, sync, counter_property] = d
        .intern_atoms(&[c"WM_PROTOCOLS", c"_NET_WM_SYNC_REQUEST", c"_NET_WM_SYNC_REQUEST_COUNTER"])
        .try_into()
        .unwrap();
    let advertised = d.property(window, counter_property, false).map(|p| p.longs()).unwrap_or_default();
    assert_eq!(advertised, [counter as c_long]);
    assert_eq!(d.query_sync_counter(counter), Some(0));
    // A value past 32 bits: its low half, then its high half.
    let value: i64 = (3 << 32) | 7;
    d.send_client_message(window, window, protocols, [sync as c_long, 0, 7, 3, 0], ffi::NO_EVENT_MASK);
    d.flush();
    let deadline = sys::monotonic_now() + 5_000_000_000;
    while p.win.sync_value.is_none() && sys::monotonic_now() < deadline {
        p.pump();
        p.wait(Some(Duration::from_millis(5)));
    }
    assert_eq!(p.win.sync_value, Some(value));
    assert!(p.wants_frames(), "a frame wanted for it");
    assert_eq!(d.query_sync_counter(counter), Some(0), "not before the frame is done");
    p.frame_done(true);
    // frame_done only flushes (a window manager waits on the counter, so it sees the value whenever it lands); the
    // test reads it at once on another connection, so it makes a round trip first: the counter set before the query.
    p.display().sync();
    assert_eq!(d.query_sync_counter(counter), Some(value));
    assert_eq!(p.win.sync_value, None);
    // Another frame tells nothing more (none asked for).
    p.frame_done(true);
    p.display().sync();
    assert_eq!(d.query_sync_counter(counter), Some(value));
}

/// (stage 20) An XSETTINGS manager's mouse settings: read as it takes its selection (its MANAGER message), followed
/// as it changes them (its property), let go as it goes (its window destroyed); each change a MetricsChanged and the
/// view configuration's double tap timeout. Where the desktop has a manager of its own already (xsettingsd, kwin's
/// Xwayland here) it isn't displaced: its settings are only seen read (CI's Xvfb has none: the test plays it).
#[test]
fn an_xsettings_managers_mouse_settings_are_read_and_followed() {
    use crate::linux::pointer_settings::xsettings;
    if !enabled() {
        return;
    }
    let mut p = platform();
    let manager = Display::open().expect("a second connection");
    let selection = manager.intern_atom(&format!("_XSETTINGS_S{}", manager.screen()));
    let desktops = manager.selection_owner(selection);
    if desktops != NONE {
        assert_eq!(p.xsettings_owner, desktops, "the desktop's manager followed");
        let property = manager.property(desktops, manager.intern_atom("_XSETTINGS_SETTINGS"), false);
        let read = property.and_then(|p| crate::linux::pointer_settings::parse_xsettings(&p.bytes));
        assert!(read.is_some(), "its settings read");
        eprintln!("the desktop's XSETTINGS manager: {read:?}");
        return;
    }
    let settings = manager.intern_atom("_XSETTINGS_SETTINGS");
    let window = manager.create_window(10, 10, 0).expect("a window");
    let set = |ms: i32| {
        let bytes = xsettings(false, &[("Net/ThemeName", Err("Adwaita")), ("Net/DoubleClickTime", Ok(ms))]);
        manager.set_property_8(window, settings, settings, &bytes);
        manager.flush();
    };
    // Until each change is told: the metrics changed, the view configuration's timeout it.
    let told = |p: &mut X11Platform, ms: i64| {
        let deadline = sys::monotonic_now() + 5_000_000_000;
        while sys::monotonic_now() < deadline {
            p.wait(Some(Duration::from_millis(20)));
            p.pump();
            let metrics = p.take_events().iter().any(|(_, e)| *e == Event::MetricsChanged);
            if metrics && p.desktop.view_configuration(1.0).double_tap_timeout_millis() == ms {
                return true;
            }
        }
        false
    };
    set(450);
    manager.set_selection_owner(selection, window, ffi::CURRENT_TIME);
    let root = manager.root();
    manager.send_client_message(
        root,
        root,
        manager.intern_atom("MANAGER"),
        [ffi::CURRENT_TIME as c_long, selection as c_long, window as c_long, 0, 0],
        ffi::STRUCTURE_NOTIFY_MASK,
    );
    manager.flush();
    assert!(told(&mut p, 450), "the manager's coming told");
    set(620);
    assert!(told(&mut p, 620), "its change followed");
    manager.destroy_window(window);
    manager.flush();
    assert!(told(&mut p, 400), "its going: the desktops' 400 ms");
}

/// (stage 20) A window opened as another app's window's child (`WindowSpec::foreign_parent`: a portal's
/// `x11:<id>`): WM_TRANSIENT_FOR that window, before it maps; a dialog's Close alone (`minimizable`, `maximizable`
/// false): Motif's hints taking Minimize and Maximize out of the window manager's functions and buttons. Changed
/// while it is open: the parent gone (the property deleted), the buttons back (the hints deleted). A Wayland
/// parent: none.
#[test]
fn a_portals_dialog_is_its_parents_child_with_close_alone() {
    if !enabled() {
        return;
    }
    use crate::app::WindowSpec;
    use kompoz_graphics::Dp;
    use kompoz_ui::window::ForeignParent;
    let mut p = X11Platform::connect().expect("an X display (KOMPOZ_DISPLAY_TESTS=1)");
    let d = p.shared.display.clone();
    let parent = d.create_window(200, 150, ffi::PROPERTY_CHANGE_MASK).expect("the parent");
    let mut spec = WindowSpec::main("Dialog", Dp(120.0), Dp(90.0));
    spec.foreign_parent = Some(ForeignParent::X11(parent as u32));
    (spec.minimizable, spec.maximizable) = (false, false);
    p.open_window(&spec, kompoz_gpu::device::Backend::Vulkan).expect("the dialog opened");
    let window = p.window();
    let a = p.shared.atoms;
    let longs = |property| d.property(window, property, false).map(|v| v.longs());
    assert_eq!(longs(ffi::XA_WM_TRANSIENT_FOR), Some(vec![parent as c_long]), "its parent's child");
    assert_eq!(longs(a._MOTIF_WM_HINTS), Some(vec![3, 1 | 8 | 16, 1 | 32 | 64, 0, 0]), "Close alone");
    // (Mapped as a window manager's child: KWin's, on Xwayland here. KWin keeps Minimize and Maximize: it reads
    // Motif's move, resize and close functions alone; Mutter, xfwm4 and Openbox read all of them.)
    assert!(wait(&d, |e| e.kind() == ffi::EXPOSE && e.window() == window).is_some(), "the dialog mapped");
    p.set_foreign_parent(None);
    p.set_window_buttons(true, true);
    assert_eq!(longs(ffi::XA_WM_TRANSIENT_FOR), None, "no parent");
    assert_eq!(longs(a._MOTIF_WM_HINTS), None, "all the buttons");
    p.set_foreign_parent(Some(&ForeignParent::Wayland("abc".into())));
    assert_eq!(longs(ffi::XA_WM_TRANSIENT_FOR), None, "a Wayland parent is no X window's");
    p.set_foreign_parent(Some(&ForeignParent::X11(parent as u32)));
    assert_eq!(longs(ffi::XA_WM_TRANSIENT_FOR), Some(vec![parent as c_long]), "its parent's child again");
    p.close_window();
    d.destroy_window(parent);
    d.flush();
}
