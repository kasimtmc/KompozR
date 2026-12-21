//! Fingers, a pen and the mouse in the app's real window (`KOMPOZ_DISPLAY_TESTS=1`; on Windows; skipped otherwise),
//! injected from a thread of the app's process — the fingers and the pen as a synthetic digitizer's
//! (`InjectSyntheticPointerInput`: CI's windows runner has no touch screen and no pen, and Windows makes the same
//! WM_POINTER messages of injected contacts as of a real digitizer's), the mouse as the real one's (`SendInput`): a
//! finger's tap on the Counter's button clicks it once (the mouse messages Windows makes of the tap are left out: no
//! second click); a pen hovering over an area, pressing at half its pressure with its barrel button, moving and
//! lifting reaches the area's pointer handlers as a stylus's; the mouse pressed on the button and the window disabled
//! before its release (`EnableWindow`: Windows sends it WM_CANCELMODE, whose default lets the mouse's capture go —
//! what a modal dialog opening does; the release then goes nowhere) calls the press off: nothing clicked, the mouse
//! moved over the area after hovering it with no button held, a whole click after counting once. Run in a process of
//! its own (this test run again): its client thread injects, the app's loop serves.
//!
//! Wine's user32 has no `InjectSyntheticPointerInput` (nor `InjectTouchInput`): only the mouse's part runs there —
//! the window's own tests send it WM_POINTER messages with reports of theirs instead (`windows::window`'s, through
//! `pointer::Source`).

#![allow(non_snake_case)]

#[cfg(windows)]
mod on_windows {
    use kompoz_foundation::prelude::*;
    use kompoz_graphics::*;
    use kompoz_runtime::*;
    use kompoz_ui::Modifier;
    use kompoz_ui::input::{AwaitPointerEventScope, PointerEvent, PointerEventType};
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::Controls::{
        CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE, POINTER_FEEDBACK_NONE,
        POINTER_TYPE_INFO, POINTER_TYPE_INFO_0,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        EnableWindow, INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
    };
    use windows::Win32::UI::Input::Pointer::{
        InjectSyntheticPointerInput, POINTER_FLAG_DOWN, POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE,
        POINTER_FLAG_PRIMARY, POINTER_FLAG_UP, POINTER_FLAG_UPDATE, POINTER_FLAGS, POINTER_INFO, POINTER_PEN_INFO,
        POINTER_TOUCH_INFO,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, FindWindowW, GA_ROOT, GetAncestor, GetForegroundWindow, GetSystemMetrics, PEN_FLAG_BARREL,
        PEN_MASK_PRESSURE, POINTER_INPUT_TYPE, PT_PEN, PT_TOUCH, PostMessageW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetForegroundWindow, WM_CLOSE, WindowFromPoint,
    };
    use windows_core::w;

    pub const CHILD: &str = "KOMPOZ_POINTER_WINDOWS_CHILD";
    const TITLE: &str = "Kalem ve parmak";

    /// What the app saw, in order (its handlers' lines: the client thread reads them).
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn seen(line: String) {
        SEEN.lock().unwrap().push(line);
    }

    /// The Counter's button (a click a line), an area whose presses, moves and releases are lines with their
    /// pointer's type, pressure and buttons. At scale 1: the button at (16, 16), 120 × 48; the area at (16, 80),
    /// 240 × 120.
    #[kompozable]
    pub fn Screen() {
        let count = remember(|| mutable_state_of(0));
        // (Composed: the client may inject.)
        SideEffect(|| {
            if !has("ready") {
                seen("ready".into());
            }
        });
        let record = |label: &'static str| {
            move |_: &AwaitPointerEventScope, e: &PointerEvent| {
                let c = &e.changes[0];
                seen(format!("{label} {:?} p{:.2} b{}", c.r#type, c.pressure, e.buttons.0));
            }
        };
        Column(
            modifier = Modifier.fill_max_size().background(Color::White).padding(16.dp()),
            vertical_arrangement = Arrangement::spaced_by(16.dp()),
            content = move || {
                let add = count.clone();
                Box(
                    modifier = Modifier
                        .size_wh(120.dp(), 48.dp())
                        .background(Color::from_argb(0xff3f51b5))
                        .on_pointer_event(PointerEventType::Press, on_event = record("button press"))
                        .clickable(
                            on_click = move || {
                                add.set(add.get() + 1);
                                seen(format!("click {}", add.get()));
                            },
                        ),
                    content = || BasicText("Ekle"),
                );
                Box(modifier = Modifier
                    .size_wh(240.dp(), 120.dp())
                    .background(Color::from_argb(0xffe0e0e0))
                    .on_pointer_event(PointerEventType::Press, on_event = record("press"))
                    .on_pointer_event(PointerEventType::Move, on_event = record("move"))
                    .on_pointer_event(PointerEventType::Release, on_event = record("release")));
            },
        );
    }

    fn wait_for<T>(seconds: u64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
        let until = Instant::now() + Duration::from_secs(seconds);
        loop {
            if let Some(v) = f() {
                return Some(v);
            }
            if Instant::now() > until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn has(line: &str) -> bool {
        SEEN.lock().unwrap().iter().any(|l| l == line)
    }

    /// The app's window and where its client area is on the screen.
    fn window() -> Option<(HWND, (i32, i32))> {
        let title: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
        // SAFETY: a lookup by class and title; a point the window's client area's origin is written into.
        unsafe {
            let hwnd = FindWindowW(w!("KompozWindow"), windows_core::PCWSTR(title.as_ptr())).ok()?;
            let mut p = POINT::default();
            ClientToScreen(hwnd, &mut p).ok().ok()?;
            Some((hwnd, (p.x, p.y)))
        }
    }

    /// Window `h` made the foreground window, as a user's click on it would. Windows lets a process take the
    /// foreground (SetForegroundWindow) only on its terms — among them, that it received the last input — and a
    /// test's process has none of the user's: on CI's runner the foreground is another process's (the desktop's,
    /// Progman, once the agent's console is minimized). A mouse input without flags is none (nothing moved or
    /// pressed: Windows drops it), so the window is brought in front in three ways, by turns, until it is (five
    /// seconds at most):
    /// - a hot key of this thread's (F22, on no keyboard) pressed (SendInput): Windows gives it to the thread
    ///   (WM_HOTKEY), to no window, and the thread is the last input's — how Chromium's interactive tests take the
    ///   foreground (ui::ForegroundHelper). Enough on the window's own thread; on another thread of the process (a
    ///   reader beside the app's message loop) CI's runner has refused it;
    /// - an Alt tap (SendInput): pressing Alt lets SetForegroundWindow through (LockSetForegroundWindow's
    ///   documentation; AutoHotkey's WinActivate does it so). It goes to the foreground window, so it is sent only
    ///   while that is another process's — none of the app's windows sees it (no menu entered) — and given time to
    ///   arrive before the window comes in front;
    /// - this thread's input joined to the foreground window's thread's for the moment (AttachThreadInput): a thread
    ///   sharing the foreground's input queue may set the foreground window, whatever the last input was.
    ///
    /// What brought it is logged ("to_foreground: in front after …"), or, if nothing did, what was tried.
    fn to_foreground(h: HWND) {
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            HOT_KEY_MODIFIERS, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, RegisterHotKey,
            UnregisterHotKey, VIRTUAL_KEY, VK_F22, VK_MENU,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowThreadProcessId, MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY,
        };
        /// The hot key's id (the thread's own).
        const HOT_KEY: i32 = 0x4B46;
        fn press(vk: VIRTUAL_KEY) {
            let key = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } },
            };
            let keys = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
            // SAFETY: inputs of the system's, their size told.
            let _ = unsafe { SendInput(&keys, std::mem::size_of::<INPUT>() as i32) };
        }
        // Window `w`'s thread and process.
        let owner = |w: HWND| {
            let mut pid = 0;
            // SAFETY: a query, `pid` written.
            let thread = unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
            (thread, pid)
        };
        // SAFETY: a hot key of the thread's (no window's), taken out below.
        let hot_key = unsafe { RegisterHotKey(None, HOT_KEY, HOT_KEY_MODIFIERS(0), u32::from(VK_F22.0)) }.is_ok();
        // SAFETY: a query.
        let me = unsafe { GetCurrentThreadId() };
        let deadline = Instant::now() + Duration::from_secs(5);
        let (mut way, mut hot_keys, mut joined) = (None, 0, 0);
        for turn in 0.. {
            // SAFETY: a query.
            let front = unsafe { GetForegroundWindow() };
            if front == h {
                if let Some(way) = way {
                    eprintln!("to_foreground: in front after {way}");
                }
                break;
            }
            if Instant::now() >= deadline {
                eprintln!(
                    "to_foreground: not in front in 5 s (the hot key registered: {hot_key}, its messages received: \
                     {hot_keys}; the foreground's input joined: {joined} times)"
                );
                break;
            }
            let (front_thread, front_process) = owner(front);
            let mut set = true;
            if front_process != owner(h).1 {
                match turn % 3 {
                    0 if hot_key => {
                        press(VK_F22);
                        let given = Instant::now() + Duration::from_secs(1);
                        let mut msg = MSG::default();
                        // SAFETY: the thread's hot key messages taken, `msg` written.
                        while !unsafe { PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool() {
                            if Instant::now() >= given {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        hot_keys += usize::from(msg.message == WM_HOTKEY);
                        way = Some("the hot key");
                    }
                    2 if front_thread != 0 && front_thread != me => {
                        // SAFETY: this thread's input joined to the foreground's thread's, parted below.
                        if unsafe { AttachThreadInput(me, front_thread, true) }.as_bool() {
                            joined += 1;
                            // SAFETY: the app's window, by its handle; the input parted as it was joined.
                            unsafe {
                                let _ = windows::Win32::UI::WindowsAndMessaging::BringWindowToTop(h);
                                let _ = SetForegroundWindow(h);
                                let _ = AttachThreadInput(me, front_thread, false);
                            }
                            set = false;
                            way = Some("joining the foreground's input");
                        }
                    }
                    _ => {
                        press(VK_MENU);
                        std::thread::sleep(Duration::from_millis(50));
                        way = Some("an Alt tap");
                    }
                }
            }
            if set {
                // SAFETY: the app's window, by its handle.
                let _ = unsafe { SetForegroundWindow(h) };
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if hot_key {
            // SAFETY: the thread's hot key, registered above.
            let _ = unsafe { UnregisterHotKey(None, HOT_KEY) };
        }
    }

    /// The app's window brought in front, as a user's click on it would, until the screen shows it where the
    /// fingers, the pen and the mouse go (`points`, its client area's): what Windows injects there goes to the
    /// window the screen shows, and on CI's runner another one may be over the desktop (the agent's console): see
    /// [`to_foreground`].
    fn in_front(hwnd: HWND, (ox, oy): (i32, i32), points: &[(i32, i32)]) -> Result<(), String> {
        let shown = |&(x, y): &(i32, i32)| {
            // SAFETY: a query of the window the screen shows at a point.
            unsafe { GetAncestor(WindowFromPoint(POINT { x: ox + x, y: oy + y }), GA_ROOT) == hwnd }
        };
        wait_for(20, || {
            if points.iter().all(shown) {
                return Some(());
            }
            to_foreground(hwnd);
            // SAFETY: the app's window brought forward.
            let _ = unsafe { BringWindowToTop(hwnd) };
            std::thread::sleep(Duration::from_millis(100));
            None
        })
        .ok_or_else(|| {
            let at: Vec<String> = points
                .iter()
                .map(|&(x, y)| {
                    // SAFETY: as above.
                    let top = unsafe { GetAncestor(WindowFromPoint(POINT { x: ox + x, y: oy + y }), GA_ROOT) };
                    format!("({x}, {y}): {top:?}")
                })
                .collect();
            // SAFETY: a query of the system's.
            let foreground = unsafe { GetForegroundWindow() };
            format!("the app's window ({hwnd:?}) not in front in 20 s: at {at:?}, the foreground {foreground:?}")
        })
    }

    fn info(kind: POINTER_INPUT_TYPE, flags: POINTER_FLAGS, x: i32, y: i32) -> POINTER_INFO {
        POINTER_INFO {
            pointerType: kind,
            pointerId: 0,
            pointerFlags: flags | POINTER_FLAG_PRIMARY,
            ptPixelLocation: POINT { x, y },
            ..Default::default()
        }
    }

    fn inject(device: HSYNTHETICPOINTERDEVICE, report: POINTER_TYPE_INFO) -> Result<(), String> {
        // SAFETY: a device made here, one report of its type.
        unsafe { InjectSyntheticPointerInput(device, &[report]) }.map_err(|e| format!("injected: {e}"))?;
        std::thread::sleep(Duration::from_millis(30));
        Ok(())
    }

    fn touch(flags: POINTER_FLAGS, x: i32, y: i32) -> POINTER_TYPE_INFO {
        POINTER_TYPE_INFO {
            r#type: PT_TOUCH,
            Anonymous: POINTER_TYPE_INFO_0 {
                touchInfo: POINTER_TOUCH_INFO { pointerInfo: info(PT_TOUCH, flags, x, y), ..Default::default() },
            },
        }
    }

    fn pen(flags: POINTER_FLAGS, x: i32, y: i32, pressure: u32) -> POINTER_TYPE_INFO {
        POINTER_TYPE_INFO {
            r#type: PT_PEN,
            Anonymous: POINTER_TYPE_INFO_0 {
                penInfo: POINTER_PEN_INFO {
                    pointerInfo: info(PT_PEN, flags, x, y),
                    penFlags: PEN_FLAG_BARREL,
                    penMask: PEN_MASK_PRESSURE,
                    pressure,
                    ..Default::default()
                },
            },
        }
    }

    /// The real mouse's input (SendInput): `flags`, moved first to `to` (screen px) if given — absolute, on the
    /// virtual desktop, whose 0..65535 span its width and height.
    fn mouse_input(flags: MOUSE_EVENT_FLAGS, to: Option<(i32, i32)>) -> Result<(), String> {
        let (mut dx, mut dy, mut flags) = (0, 0, flags);
        if let Some((x, y)) = to {
            // SAFETY: queries of the screens' metrics.
            let (vx, vy, vw, vh) = unsafe {
                (
                    GetSystemMetrics(SM_XVIRTUALSCREEN),
                    GetSystemMetrics(SM_YVIRTUALSCREEN),
                    GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
                    GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
                )
            };
            // (Rounded up: the system maps it back down to the pixel.)
            let scale =
                |v: i32, origin: i32, span: i32| (((v - origin) as i64 * 65536 + span as i64 - 1) / span as i64) as i32;
            (dx, dy) = (scale(x, vx, vw), scale(y, vy, vh));
            flags |= MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        }
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, dwFlags: flags, ..Default::default() } },
        };
        // SAFETY: an input of the system's, its size told.
        if unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) } != 1 {
            return Err(format!("SendInput took none ({:?})", windows::core::Error::from_thread()));
        }
        std::thread::sleep(Duration::from_millis(60));
        Ok(())
    }

    /// The mouse pressed on the button, the window disabled before its release and enabled again after it (what a
    /// modal dialog does to its owner): the press called off — nothing clicked, the mouse over the area then
    /// hovering it with no button held —; a whole click after counting once (`clicks` before it).
    fn mouse_press_called_off(hwnd: HWND, (ox, oy): (i32, i32), clicks: usize) -> Result<(), String> {
        let (bx, by) = (ox + 76, oy + 40);
        let pressed = || SEEN.lock().unwrap().iter().filter(|l| l.starts_with("button press Mouse")).count();
        mouse_input(MOUSE_EVENT_FLAGS(0), Some((bx, by)))?;
        mouse_input(MOUSEEVENTF_LEFTDOWN, None)?;
        wait_for(10, || (pressed() == 1).then_some(())).ok_or("the mouse's press didn't come")?;
        // SAFETY: the app's window, disabled and enabled again.
        let _ = unsafe { EnableWindow(hwnd, false) };
        mouse_input(MOUSEEVENTF_LEFTUP, None)?;
        // SAFETY: as above.
        let _ = unsafe { EnableWindow(hwnd, true) };
        std::thread::sleep(Duration::from_millis(500));
        let next = format!("click {}", clicks + 1);
        if has(&next) {
            return Err("the press whose release went nowhere clicked".into());
        }
        // Over the area: hovered, no button held (the press didn't stay down).
        mouse_input(MOUSE_EVENT_FLAGS(0), Some((ox + 136, oy + 140)))?;
        mouse_input(MOUSE_EVENT_FLAGS(0), Some((ox + 140, oy + 142)))?;
        wait_for(10, || has("move Mouse p0.00 b0").then_some(()))
            .ok_or_else(|| format!("the mouse didn't hover the area unpressed: {:?}", SEEN.lock().unwrap()))?;
        // A whole click: once.
        mouse_input(MOUSE_EVENT_FLAGS(0), Some((bx, by)))?;
        mouse_input(MOUSEEVENTF_LEFTDOWN, None)?;
        mouse_input(MOUSEEVENTF_LEFTUP, None)?;
        wait_for(10, || has(&next).then_some(())).ok_or("the click after it didn't count")?;
        std::thread::sleep(Duration::from_millis(300));
        if has(&format!("click {}", clicks + 2)) {
            return Err("the click after it counted twice".into());
        }
        Ok(())
    }

    /// The injecting client: (where Windows injects pointers) a tap on the button and the pen over the area, then
    /// the mouse's press called off; what the app saw.
    fn client() -> Result<Vec<String>, String> {
        let (hwnd, (ox, oy)) = wait_for(60, window).ok_or("the app's window didn't come")?;
        // (Its first frames drawn, its layout there.)
        wait_for(30, || SEEN.lock().unwrap().iter().any(|l| l == "ready").then_some(()))
            .ok_or("the app didn't compose")?;
        // (the button, the area and where the pen moves in it)
        in_front(hwnd, (ox, oy), &[(76, 40), (136, 140), (140, 142), (146, 140)])?;
        let clicks = if injects() {
            fingers_and_a_pen((ox, oy))?;
            1
        } else {
            0
        };
        mouse_press_called_off(hwnd, (ox, oy), clicks)?;
        Ok(SEEN.lock().unwrap().clone())
    }

    /// A finger's tap on the button, then the pen over the area.
    fn fingers_and_a_pen((ox, oy): (i32, i32)) -> Result<(), String> {
        let up = POINTER_FLAG_UP | POINTER_FLAG_INRANGE;
        let touching = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
        // A finger's tap on the button.
        // SAFETY: a synthetic digitizer of one contact, destroyed below.
        let fingers = unsafe { CreateSyntheticPointerDevice(PT_TOUCH, 1, POINTER_FEEDBACK_NONE) }
            .map_err(|e| format!("no synthetic touch screen: {e}"))?;
        let (bx, by) = (ox + 76, oy + 40);
        inject(fingers, touch(POINTER_FLAG_DOWN | touching, bx, by))?;
        inject(fingers, touch(POINTER_FLAG_UPDATE | touching, bx, by))?;
        inject(fingers, touch(up, bx, by))?;
        wait_for(10, || has("click 1").then_some(())).ok_or("the tap didn't click")?;
        std::thread::sleep(Duration::from_millis(500));
        if has("click 2") {
            return Err("the tap clicked twice (the mouse messages made of it weren't left out)".into());
        }
        // SAFETY: the device made above.
        unsafe { DestroySyntheticPointerDevice(fingers) };
        // A pen over the area: hovering, pressing at half its pressure with its barrel button, moving, lifting,
        // going.
        // SAFETY: a synthetic pen, destroyed below.
        let stylus = unsafe { CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_NONE) }
            .map_err(|e| format!("no synthetic pen: {e}"))?;
        let (px, py) = (ox + 136, oy + 140);
        inject(stylus, pen(POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE, px, py, 0))?;
        inject(stylus, pen(POINTER_FLAG_DOWN | touching, px, py, 512))?;
        inject(stylus, pen(POINTER_FLAG_UPDATE | touching, px + 10, py, 512))?;
        inject(stylus, pen(up, px + 10, py, 0))?;
        inject(stylus, pen(POINTER_FLAG_UPDATE, px + 10, py, 0))?;
        let pressed = wait_for(10, || has("press Stylus p0.50 b1").then_some(()));
        let released =
            wait_for(5, || SEEN.lock().unwrap().iter().any(|l| l.starts_with("release Stylus")).then_some(()));
        // SAFETY: the device made above.
        unsafe { DestroySyntheticPointerDevice(stylus) };
        if pressed.is_none() || released.is_none() {
            return Err(format!("the pen didn't press and release as a stylus: {:?}", SEEN.lock().unwrap()));
        }
        Ok(())
    }

    pub fn run_child() -> std::process::ExitCode {
        let report = Arc::new(Mutex::new(None));
        let r = report.clone();
        let client = std::thread::spawn(move || {
            let outcome = client();
            // (The app closed whatever happened.)
            if let Some((hwnd, _)) = window() {
                // SAFETY: a posted message to the app's window.
                let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            *r.lock().unwrap() = Some(outcome);
        });
        let code = kompoz_platform::App::new(TITLE).size(320.dp(), 260.dp()).run(Screen);
        let _ = client.join();
        match report.lock().unwrap().take() {
            Some(Ok(lines)) => {
                for l in lines {
                    eprintln!("pointer: {l}");
                }
                eprintln!("pointer: done");
                code
            }
            Some(Err(why)) => {
                eprintln!("pointer: FAILED {why}");
                std::process::ExitCode::FAILURE
            }
            None => {
                eprintln!("pointer: FAILED the client didn't report");
                std::process::ExitCode::FAILURE
            }
        }
    }

    pub fn fingers_a_pen_and_the_mouse_reach_the_app() {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .env(CHILD, "1")
            .env("KOMPOZ_SCALE", "1")
            .env("KOMPOZ_NO_WALLPAPER_COLORS", "1")
            .env_remove("KOMPOZ_HEADLESS")
            .env_remove("KOMPOZ_PLATFORM")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the app starts");
        let deadline = Instant::now() + Duration::from_secs(180);
        let status = loop {
            if let Some(status) = child.try_wait().expect("the app's status") {
                break status;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the app didn't quit within three minutes");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut log = String::new();
        if let Some(mut e) = child.stderr.take() {
            use std::io::Read;
            let _ = e.read_to_string(&mut log);
        }
        println!("{log}");
        assert!(status.success() && log.contains("pointer: done"), "the client failed ({status}):\n{log}");
    }

    /// Whether this system's user32 injects pointers (wine's hasn't the function: its import would end the
    /// process).
    pub fn injects() -> bool {
        kompoz_platform::windows::sys::user32_function(windows_core::s!("InjectSyntheticPointerInput")).is_some()
    }
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    if std::env::var_os(on_windows::CHILD).is_some() {
        return on_windows::run_child();
    }
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 runs it");
        return std::process::ExitCode::SUCCESS;
    }
    if !on_windows::injects() {
        println!("(this system's user32 injects no pointers (wine's): the mouse's part only)");
    }
    let ok = std::panic::catch_unwind(on_windows::fingers_a_pen_and_the_mouse_reach_the_app).is_ok();
    println!("{} fingers_a_pen_and_the_mouse_reach_the_app", if ok { "ok    " } else { "FAILED" });
    if ok { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

#[cfg(not(windows))]
fn main() {
    println!("skipped: pens, fingers and the mouse are injected on Windows");
}
