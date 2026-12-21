//! The app's windows, tray icons and notifications on Windows (`KOMPOZ_DISPLAY_TESTS=1`; on Windows, and under wine
//! here; skipped otherwise), each run in a process of its own (this test run again):
//! - one message loop, a Win32 window each, a Vulkan device each: a click opens a `Window` of its own (its state's
//!   size and place, its title on the window), a script reaches it by its title, its close (`window close`) is its
//!   `on_close_request` (it closes, the main window going on), another opened maximized as its state says; no
//!   validation errors;
//! - the windows' states followed both ways, from inside the app (a thread of its own acting on the windows through
//!   Win32, as another app or the user would, and on their states through the app's own thread): two `Window`s
//!   opened where their states say (one at its place and size, one in the middle of its monitor's work area), moved,
//!   resized, maximized, minimized and restored by Windows (their states following) and by their states (the windows
//!   following), one made full screen by its state and back, the focus given by Windows and taken by a state's
//!   `to_front`, a close by Windows its close request;
//! - two tray icons in the notification area (where the shell has one): a double click the first's action, a right
//!   click its menu (Windows' own popup menu, an item picked by the keyboard), a click on its notification its action
//!   again, the second's action taking it away; a notification sent through it as the app starts;
//! - a tray icon's panel (`Window(popup = WindowPopup(…))`): opened at the icon's click, a topmost tool window at the
//!   work area's edge, the foreground as the mouse comes (`focus_on_hover`), staying as the focus goes
//!   (`dismiss_on_focus_loss = false`), closed by an unused Escape.

#![allow(non_snake_case)]

// (stage 20 WP4c) The tray is the KompozR library kompoz-tray's: linked, its start picks the platform's backend.
#[cfg(windows)]
kompoz_platform::link_libraries!(kompoz_tray);

#[cfg(windows)]
mod on_windows {
    use kompoz_coroutines::{LaunchedEffect, delay_ms};
    use kompoz_foundation::prelude::*;
    use kompoz_graphics::*;
    use kompoz_notifications::{Notification, NotificationType};
    use kompoz_runtime::*;
    use kompoz_tray::{Tray, remember_tray_state};
    use kompoz_ui::draw::{ColorPainter, Painter};
    use kompoz_ui::platform::LocalWindowInfo;
    use kompoz_ui::window::{
        FrameWindowScope, MenuScope, Window, WindowPlacement, WindowPopup, WindowPosition, WindowState,
        remember_window_state,
    };
    use kompoz_ui::{Alignment, Modifier};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::rc::Rc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, SendInput};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, GetClientRect, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
        IsIconic, IsWindowVisible, IsZoomed, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SWP_NOACTIVATE,
        SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow, WM_APP, WM_CLOSE, WM_CONTEXTMENU,
        WM_KEYDOWN, WM_LBUTTONDBLCLK,
    };
    use windows_core::{HSTRING, PCWSTR, w};

    /// The child process's app: its value ("windows", "states", "tray").
    pub const CHILD: &str = "KOMPOZ_WIN32_WINDOWS_CHILD";

    /// The main window white; a click shows "İkinci" (160 by 120 dp at 40, 50, red) and "Üçüncü" (maximized, blue);
    /// the second's close request takes it out.
    #[kompozable]
    pub fn TwoWindows() {
        let shown = remember(|| mutable_state_of(false));
        let toggle = shown.clone();
        Box(modifier = Modifier.fill_max_size().background(Color::White).clickable(on_click = move || toggle.set(true)));
        if shown.get() {
            let hide = shown.clone();
            Window(
                on_close_request = move || hide.set(false),
                title = "İkinci".to_string(),
                state = remember_window_state(
                    position = WindowPosition::Absolute { x: 40.dp(), y: 50.dp() },
                    size = DpSize(160.dp(), 120.dp()),
                ),
                content = |_: &FrameWindowScope| Box(modifier = Modifier.fill_max_size().background(Color::Red)),
            );
            Window(
                on_close_request = || {},
                title = "Üçüncü".to_string(),
                state = remember_window_state(placement = WindowPlacement::Maximized, size = DpSize(100.dp(), 80.dp())),
                content = |_: &FrameWindowScope| Box(modifier = Modifier.fill_max_size().background(Color::Blue)),
            );
        }
    }

    /// The child run with `script` in `dir`: what it logged.
    fn run_app(which: &str, dir: &Path, script: &str) -> String {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .current_dir(dir)
            .env(CHILD, which)
            .env("KOMPOZ_SCALE", "1")
            .env("KOMPOZ_SCRIPT", script)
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
        let mut stderr = String::new();
        if let Some(mut e) = child.stderr.take() {
            use std::io::Read;
            let _ = e.read_to_string(&mut stderr);
        }
        assert!(status.success(), "the app failed ({status}):\n{stderr}");
        stderr
    }

    fn dir(name: &str) -> PathBuf {
        let dir: PathBuf = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn shot(dir: &Path, name: &str) -> RgbaImage {
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        decode_png(&bytes).unwrap_or_else(|| panic!("{name} decodes"))
    }

    fn pixel(image: &RgbaImage, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * image.width + x) * 4) as usize;
        [image.rgba[i], image.rgba[i + 1], image.rgba[i + 2], image.rgba[i + 3]]
    }

    fn check_log(log: &str, renderers: usize) {
        for line in ["GPU validation:", "no window", "couldn't be opened", "no window titled", "kompoz: vulkan:"] {
            assert!(!log.lines().any(|l| l.contains(line)), "logged '{line}':\n{log}");
        }
        assert_eq!(log.matches("renderer: KompozR on vulkan").count(), renderers, "a device each:\n{log}");
    }

    pub fn windows_on_windows() {
        let dir = dir("win32-windows");
        let script = "wait 30;click 100 100;wait 60;@İkinci: shot second.png;@Üçüncü: shot third.png;wait 5;\
                      shot main.png;@İkinci: window close;wait 30;shot after.png;quit";
        let log = run_app("windows", &dir, script);
        println!("{log}");
        check_log(&log, 3);
        let second = shot(&dir, "second.png");
        assert_eq!((second.width, second.height), (160, 120), "the second window at its state's size");
        assert_eq!(pixel(&second, 80, 60), [255, 0, 0, 255]);
        let third = shot(&dir, "third.png");
        assert!(third.width > 100 && third.height > 80, "the third maximized: {}x{}", third.width, third.height);
        assert_eq!(pixel(&third, 10, 10), [0, 0, 255, 255]);
        assert_eq!(pixel(&shot(&dir, "main.png"), 300, 400), [255, 255, 255, 255]);
        assert!(dir.join("after.png").exists(), "the main window went on after the second closed");
    }

    // ---- The windows' states, both ways ----

    /// What the reader asks of the windows' states (on the app's thread, at its next turn).
    enum Ask {
        Position(&'static str, f32, f32),
        Size(&'static str, f32, f32),
        Placement(&'static str, WindowPlacement),
        Minimized(&'static str, bool),
        ToFront(&'static str),
    }

    /// A window's state as the app's thread last saw it: where, its size (dp), its placement, minimized.
    #[derive(Clone, Debug, PartialEq)]
    struct Seen {
        position: Option<(f32, f32)>,
        size: (f32, f32),
        placement: WindowPlacement,
        minimized: bool,
    }

    static ASKED: Mutex<Vec<Ask>> = Mutex::new(Vec::new());
    static SEEN: Mutex<Vec<(&'static str, Seen)>> = Mutex::new(Vec::new());
    /// Whether each window's content says it has the focus (LocalWindowInfo).
    static FOCUSED: Mutex<Vec<(&'static str, bool)>> = Mutex::new(Vec::new());
    /// "Bir"'s `on_close_request` ran.
    static CLOSED: AtomicBool = AtomicBool::new(false);

    fn seen_of(state: &WindowState) -> Seen {
        let position = match state.position() {
            WindowPosition::Absolute { x, y } => Some((x.0, y.0)),
            _ => None,
        };
        let size = state.size();
        Seen {
            position,
            size: (size.width.0, size.height.0),
            placement: state.placement(),
            minimized: state.is_minimized(),
        }
    }

    /// The main window white, "Bir" (200 by 150 dp at 100, 120, red; its close request takes it out) and "İki" (220 by
    /// 160 dp, centered, blue); what the reader asks of their states done, and what they are told it, every 20 ms.
    #[kompozable]
    pub fn States() {
        let shown = remember(|| mutable_state_of(true));
        let first = remember_window_state(
            position = WindowPosition::Absolute { x: 100.dp(), y: 120.dp() },
            size = DpSize(200.dp(), 150.dp()),
        );
        let second = remember_window_state(
            position = WindowPosition::Aligned(Alignment::Center),
            size = DpSize(220.dp(), 160.dp()),
        );
        {
            let (first, second) = (first.clone(), second.clone());
            LaunchedEffect((), async move {
                loop {
                    let state = |title: &str| if title == "Bir" { &first } else { &second };
                    let asked: Vec<Ask> = ASKED.lock().unwrap().drain(..).collect();
                    for ask in asked {
                        match ask {
                            Ask::Position(t, x, y) => {
                                state(t).set_position(WindowPosition::Absolute { x: Dp(x), y: Dp(y) })
                            }
                            Ask::Size(t, w, h) => state(t).set_size(DpSize(Dp(w), Dp(h))),
                            Ask::Placement(t, p) => state(t).set_placement(p),
                            Ask::Minimized(t, m) => state(t).set_is_minimized(m),
                            Ask::ToFront(t) => state(t).to_front(),
                        }
                    }
                    *SEEN.lock().unwrap() = vec![("Bir", seen_of(&first)), ("İki", seen_of(&second))];
                    delay_ms(20).await;
                }
            });
        }
        Box(modifier = Modifier.fill_max_size().background(Color::White));
        if shown.get() {
            let hide = shown.clone();
            Window(
                on_close_request = move || {
                    CLOSED.store(true, Ordering::SeqCst);
                    hide.set(false);
                },
                title = "Bir".to_string(),
                state = first,
                content = |_: &FrameWindowScope| Focus("Bir", Color::Red),
            );
        }
        Window(
            on_close_request = || {},
            title = "İki".to_string(),
            state = second,
            content = |_: &FrameWindowScope| Focus("İki", Color::Blue),
        );
    }

    /// A window's content: `color`, and whether the window has the focus told to the reader.
    #[kompozable]
    fn Focus(title: &'static str, color: Color) {
        let focused = LocalWindowInfo.current().is_window_focused();
        SideEffect(move || {
            let mut f = FOCUSED.lock().unwrap();
            f.retain(|(t, _)| *t != title);
            f.push((title, focused));
        });
        Box(modifier = Modifier.fill_max_size().background(color));
    }

    /// The app's window titled `title` (of the process's own: the class KompozR's windows are of).
    fn window(title: &str) -> Option<HWND> {
        // SAFETY: a query by class and title, both strings alive through it.
        unsafe { FindWindowW(w!("KompozWindow"), &HSTRING::from(title)) }.ok().filter(|h| !h.is_invalid())
    }

    /// The app's window titled `title` once it is shown: the platform makes a window hidden, then sizes, places and
    /// shows it (found before, it is still at the size it was made at).
    fn shown(title: &str) -> Option<HWND> {
        // SAFETY: a query of the app's window, by its handle.
        window(title).filter(|&h| unsafe { IsWindowVisible(h) }.as_bool())
    }

    fn rect(h: HWND) -> RECT {
        let mut r = RECT::default();
        // SAFETY: a query, `r` written.
        let _ = unsafe { GetWindowRect(h, &mut r) };
        r
    }

    fn client(h: HWND) -> (i32, i32) {
        let mut r = RECT::default();
        // SAFETY: a query, `r` written.
        let _ = unsafe { GetClientRect(h, &mut r) };
        (r.right - r.left, r.bottom - r.top)
    }

    /// The monitor's rectangle and work area of window `h`.
    fn monitor(h: HWND) -> (RECT, RECT) {
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: queries, `info` written (its cbSize says what it is).
        let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) };
        (info.rcMonitor, info.rcWork)
    }

    fn seen(title: &str) -> Option<Seen> {
        SEEN.lock().unwrap().iter().find(|(t, _)| *t == title).map(|(_, s)| s.clone())
    }

    fn focused(title: &str) -> bool {
        FOCUSED.lock().unwrap().iter().any(|(t, on)| *t == title && *on)
    }

    fn ask(a: Ask) {
        ASKED.lock().unwrap().push(a);
    }

    /// Until `f` says yes (at most ten seconds); what it said.
    fn until<R>(what: &str, f: impl Fn() -> Option<R>) -> R {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(r) = f() {
                return r;
            }
            if Instant::now() >= deadline {
                let windows: Vec<String> = ["Bir", "İki"]
                    .iter()
                    .filter_map(|t| window(t).map(|h| format!("{t}: {:?} client {:?}", rect(h), client(h))))
                    .collect();
                let (states, focus) = (SEEN.lock().unwrap().clone(), FOCUSED.lock().unwrap().clone());
                let foreground = foreground();
                panic!(
                    "timed out waiting for {what} (states {states:?}, focus {focus:?}, windows {windows:?}, the \
                     foreground window {foreground})"
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Window `h` made the foreground window, as a user's click on it would. Windows lets a process take the
    /// foreground (SetForegroundWindow) only on its terms — among them, that it received the last input — and a
    /// test's process has none of the user's: on CI's runner the foreground is another process's (the desktop's,
    /// Progman, once the agent's console is minimized). A mouse input without flags is none (nothing moved or
    /// pressed: Windows drops it), so the process is given real ones, by turns, until the window is in front (five
    /// seconds at most):
    /// - a hot key of this thread's (F22, on no keyboard) pressed (SendInput): Windows gives it to the thread
    ///   (WM_HOTKEY), to no window, and the thread is the last input's — how Chromium's interactive tests take the
    ///   foreground (ui::ForegroundHelper);
    /// - an Alt tap (SendInput): pressing Alt lets SetForegroundWindow through (LockSetForegroundWindow's
    ///   documentation; AutoHotkey's WinActivate does it so). It goes to the foreground window, so it is sent only
    ///   while that is another process's — none of the app's windows sees it (no menu entered) — and given time to
    ///   arrive before the window comes in front.
    ///
    /// The app's own SetForegroundWindow calls (its panel opening, the mouse coming over it) then pass as the
    /// foreground's process's. Called on the window's own thread where it must take the foreground from another
    /// process (see `to_front_on_its_thread`).
    fn to_foreground(h: HWND) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            HOT_KEY_MODIFIERS, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, RegisterHotKey,
            UnregisterHotKey, VIRTUAL_KEY, VK_F22, VK_MENU,
        };
        use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY};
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
        let process = |w: HWND| {
            let mut pid = 0;
            // SAFETY: a query, `pid` written.
            unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
            pid
        };
        // SAFETY: a hot key of the thread's (no window's), taken out below.
        let hot_key = unsafe { RegisterHotKey(None, HOT_KEY, HOT_KEY_MODIFIERS(0), u32::from(VK_F22.0)) }.is_ok();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut way = None;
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
                eprintln!("to_foreground: not in front in 5 s (the hot key registered: {hot_key})");
                break;
            }
            if process(front) != process(h) {
                if hot_key && turn % 2 == 0 {
                    press(VK_F22);
                    let given = Instant::now() + Duration::from_secs(1);
                    let mut msg = MSG::default();
                    // SAFETY: the thread's hot key messages taken, `msg` written.
                    while !unsafe { PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool()
                        && Instant::now() < given
                    {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    way = Some("the hot key");
                } else {
                    press(VK_MENU);
                    std::thread::sleep(Duration::from_millis(50));
                    way = Some("an Alt tap");
                }
            }
            // SAFETY: the app's window, by its handle.
            let _ = unsafe { SetForegroundWindow(h) };
            std::thread::sleep(Duration::from_millis(100));
        }
        if hot_key {
            // SAFETY: the thread's hot key, registered above.
            let _ = unsafe { UnregisterHotKey(None, HOT_KEY) };
        }
    }

    /// The foreground window as a failure tells it: its class, its title and whether it is the process's.
    fn foreground() -> String {
        use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowTextW};
        // SAFETY: queries; the buffers written, their sizes told.
        unsafe {
            let h = GetForegroundWindow();
            if h.is_invalid() {
                return "none".to_string();
            }
            let (mut class, mut title) = ([0u16; 128], [0u16; 128]);
            let c = GetClassNameW(h, &mut class).max(0) as usize;
            let t = GetWindowTextW(h, &mut title).max(0) as usize;
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let whose = if pid == GetCurrentProcessId() { "the app's" } else { "another's" };
            format!("{} \"{}\" ({whose})", String::from_utf16_lossy(&class[..c]), String::from_utf16_lossy(&title[..t]))
        }
    }

    /// (Diagnosis) The desktop as `tag` happens, logged ("desk <tag>: …"): the foreground window (its process's image,
    /// its thread's GUI state: menu mode, capture, move/size), Windows' foreground lock time-out, the time since the
    /// last input, window `main` (styles, visibility, owner, what the screen shows at its middle) and the visible
    /// top-level windows from the top of the z-order.
    fn desk(tag: &str, main: Option<HWND>) {
        use windows::Win32::Foundation::{CloseHandle, LPARAM as LP, POINT};
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        };
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, IsWindowEnabled, LASTINPUTINFO};
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GA_ROOT, GUITHREADINFO, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW,
            GetGUIThreadInfo, GetWindow, GetWindowLongPtrW, GetWindowTextW, SPI_GETFOREGROUNDLOCKTIMEOUT,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, WindowFromPoint,
        };
        use windows_core::{BOOL, PWSTR};
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetTickCount() -> u32;
        }
        // SAFETY (the calls below): queries; buffers and structures written, their sizes told.
        fn name(h: HWND) -> String {
            if h.is_invalid() {
                return "none".to_string();
            }
            let (mut class, mut title) = ([0u16; 128], [0u16; 128]);
            let c = unsafe { GetClassNameW(h, &mut class) }.max(0) as usize;
            let t = unsafe { GetWindowTextW(h, &mut title) }.max(0) as usize;
            format!("{:?} {} \"{}\"", h.0, String::from_utf16_lossy(&class[..c]), String::from_utf16_lossy(&title[..t]))
        }
        fn image(pid: u32) -> String {
            let Ok(p) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
                return format!("pid {pid} (not opened)");
            };
            let mut buf = [0u16; 260];
            let mut n = buf.len() as u32;
            let r = unsafe { QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n) };
            let _ = unsafe { CloseHandle(p) };
            match r {
                Ok(()) => format!("pid {pid} {}", String::from_utf16_lossy(&buf[..n as usize])),
                Err(e) => format!("pid {pid} ({e})"),
            }
        }
        fn whose(h: HWND) -> (u32, u32) {
            let mut pid = 0;
            let thread = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            (thread, pid)
        }
        fn window_of(h: HWND) -> String {
            let style = unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32;
            let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
            let owner = unsafe { GetWindow(h, GW_OWNER) }.unwrap_or_default();
            format!(
                "{} style {style:#x} ex {ex:#x} visible {} iconic {} enabled {} owner {} rect {:?} pid {}",
                name(h),
                unsafe { IsWindowVisible(h) }.as_bool(),
                unsafe { IsIconic(h) }.as_bool(),
                unsafe { IsWindowEnabled(h) }.as_bool(),
                name(owner),
                rect(h),
                whose(h).1
            )
        }
        let front = unsafe { GetForegroundWindow() };
        let (thread, pid) = whose(front);
        let mut gui = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let gui = match unsafe { GetGUIThreadInfo(thread, &mut gui) } {
            Ok(()) => format!(
                "flags {:#x} active {} focus {} capture {} menu owner {} move/size {}",
                gui.flags.0,
                name(gui.hwndActive),
                name(gui.hwndFocus),
                name(gui.hwndCapture),
                name(gui.hwndMenuOwner),
                name(gui.hwndMoveSize)
            ),
            Err(e) => format!("({e})"),
        };
        let mut lock = 0u32;
        let lock = match unsafe {
            SystemParametersInfoW(
                SPI_GETFOREGROUNDLOCKTIMEOUT,
                0,
                Some(&mut lock as *mut u32 as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        } {
            Ok(()) => format!("{lock} ms"),
            Err(e) => format!("({e})"),
        };
        let mut last = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let _ = unsafe { GetLastInputInfo(&mut last) };
        let since = unsafe { GetTickCount() }.wrapping_sub(last.dwTime);
        eprintln!(
            "desk {tag}: the foreground {} ({}, thread {thread}; this process {}); its thread: {gui}; the lock \
             time-out {lock}; the last input {since} ms ago",
            name(front),
            image(pid),
            unsafe { GetCurrentProcessId() }
        );
        if let Some(main) = main {
            let mut middle = {
                let (w, h) = client(main);
                POINT { x: w / 2, y: h / 2 }
            };
            let _ = unsafe { ClientToScreen(main, &mut middle) };
            let there = unsafe { GetAncestor(WindowFromPoint(middle), GA_ROOT) };
            eprintln!(
                "desk {tag}: the main window {}; at its middle {:?}: {}",
                window_of(main),
                (middle.x, middle.y),
                name(there)
            );
        }
        unsafe extern "system" fn each(h: HWND, list: LP) -> BOOL {
            // SAFETY: `list` is the Vec below, for the enumeration's time.
            let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
            if unsafe { IsWindowVisible(h) }.as_bool() && list.len() < 16 {
                list.push(h);
            }
            BOOL(1)
        }
        let mut list: Vec<HWND> = Vec::new();
        let _ = unsafe { EnumWindows(Some(each), LP(&mut list as *mut Vec<HWND> as isize)) };
        for (i, h) in list.into_iter().enumerate() {
            eprintln!("desk {tag}: z {i}: {}", window_of(h));
        }
    }

    /// (Diagnosis, then the fix being tried) Window `main` (the app's) brought in front for the panel test, each way
    /// logged ("front <tag>: …"): `to_front_on_its_thread` (the hot key and the Alt tap on the app's thread), then
    /// SetForegroundWindow from here (its error), then a real click on its client area's middle (SendInput: the
    /// cursor moved there, the left button pressed and released — the user's click, which Windows always lets
    /// activate the window clicked), then minimized and restored.
    fn main_in_front(main: HWND, tag: &str) {
        use windows::Win32::Foundation::{GetLastError, POINT, SetLastError, WIN32_ERROR};
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
            MOUSEEVENTF_MOVE, MOUSEINPUT,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GA_ROOT, GetAncestor, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SetCursorPos, WindowFromPoint,
        };
        // SAFETY (the calls below): the app's window by its handle; queries; inputs of the system's, their size told.
        let front = || unsafe { GetForegroundWindow() } == main;
        let wait = |what: &str| {
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                if front() {
                    eprintln!("front {tag}: in front after {what}");
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            eprintln!("front {tag}: not in front after {what}");
            false
        };
        if front() {
            eprintln!("front {tag}: already in front");
            return;
        }
        desk(&format!("{tag} (before)"), Some(main));
        to_front_on_its_thread(main);
        if wait("to_foreground on the app's thread") {
            return;
        }
        unsafe { SetLastError(WIN32_ERROR(0)) };
        let done = unsafe { SetForegroundWindow(main) }.as_bool();
        let error = unsafe { GetLastError() };
        eprintln!("front {tag}: SetForegroundWindow from the reader: {done}, the last error {}", error.0);
        if wait("SetForegroundWindow from the reader") {
            return;
        }
        desk(&format!("{tag} (after to_foreground)"), Some(main));
        let mut middle = {
            let (w, h) = client(main);
            POINT { x: w / 2, y: h / 2 }
        };
        let _ = unsafe { ClientToScreen(main, &mut middle) };
        let there = unsafe { GetAncestor(WindowFromPoint(middle), GA_ROOT) };
        if there == main {
            let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
            let _ = unsafe { SetCursorPos(middle.x, middle.y) };
            let mouse = |flags: MOUSE_EVENT_FLAGS| INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: middle.x * 65535 / (cx - 1).max(1),
                        dy: middle.y * 65535 / (cy - 1).max(1),
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            };
            let click = [
                mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE),
                mouse(MOUSEEVENTF_LEFTDOWN),
                mouse(MOUSEEVENTF_LEFTUP),
            ];
            let sent = unsafe { SendInput(&click, std::mem::size_of::<INPUT>() as i32) };
            eprintln!("front {tag}: a click at {:?}: {sent} inputs sent", (middle.x, middle.y));
            if wait("a click on it") {
                return;
            }
        } else {
            eprintln!("front {tag}: its middle shows another window: no click");
        }
        let _ = unsafe { ShowWindow(main, SW_MINIMIZE) };
        std::thread::sleep(Duration::from_millis(300));
        let _ = unsafe { ShowWindow(main, SW_RESTORE) };
        if !wait("minimized and restored") {
            desk(&format!("{tag} (after all)"), Some(main));
        }
    }

    fn near(a: (i32, i32), b: (i32, i32)) -> bool {
        (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1
    }

    /// In the app's process, on a thread of its own: its windows moved, resized, maximized, minimized, focused and
    /// closed through Win32 (their states following) and by their states (the windows following), the verdict
    /// logged ("states: passed", or what failed), then the main window closed (the app ends).
    pub fn follow_the_states() {
        let verdict = std::panic::catch_unwind(|| {
            let (bir, iki) = until("both windows", || Some((shown("Bir")?, shown("İki")?)));
            desk("states (at their start)", Some(iki));
            until("their states", || seen("İki"));
            // As they opened: "Bir" where its state put it (its frame's top left), at its size (its client area's:
            // KOMPOZ_SCALE=1, a dp a pixel); "İki" in the middle of its monitor's work area.
            let r = rect(bir);
            assert!(near((r.left, r.top), (100, 120)) && client(bir) == (200, 150), "Bir at {r:?}, {:?}", client(bir));
            let (_, work) = monitor(iki);
            let r = rect(iki);
            let middle =
                (work.left + (work.right - work.left - 220) / 2, work.top + (work.bottom - work.top - 160) / 2);
            assert!(near((r.left, r.top), middle), "İki at {:?}, centered {middle:?}", (r.left, r.top));
            // The window → its state: moved, resized, maximized and back, minimized and back (as another app does).
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            // SAFETY (the calls on windows below): the app's windows, by their handles; a window gone fails the call.
            let _ = unsafe { SetWindowPos(bir, None, 150, 200, 0, 0, flags | SWP_NOSIZE) };
            until("Bir's state at its new place", || (seen("Bir")?.position == Some((150.0, 200.0))).then_some(()));
            let r = rect(bir);
            let _ =
                unsafe { SetWindowPos(bir, None, r.left, r.top, r.right - r.left + 40, r.bottom - r.top + 20, flags) };
            until("Bir's state at its new size", || (seen("Bir")?.size == (240.0, 170.0)).then_some(()));
            let _ = unsafe { ShowWindow(bir, SW_MAXIMIZE) };
            until("Bir's state maximized", || (seen("Bir")?.placement == WindowPlacement::Maximized).then_some(()));
            let _ = unsafe { ShowWindow(bir, SW_RESTORE) };
            until("Bir's state floating", || (seen("Bir")?.placement == WindowPlacement::Floating).then_some(()));
            let _ = unsafe { ShowWindow(bir, SW_MINIMIZE) };
            until("Bir's state minimized", || seen("Bir")?.minimized.then_some(()));
            let _ = unsafe { ShowWindow(bir, SW_RESTORE) };
            until("Bir's state restored", || (!seen("Bir")?.minimized).then_some(()));
            // The state → its window: moved, resized, maximized and back, minimized and back, full screen and back.
            ask(Ask::Position("Bir", 60.0, 90.0));
            until("Bir moved by its state", || near((rect(bir).left, rect(bir).top), (60, 90)).then_some(()));
            ask(Ask::Size("Bir", 180.0, 140.0));
            until("Bir resized by its state", || (client(bir) == (180, 140)).then_some(()));
            // (Under wine the host's window manager gives a window maximized by the app's own thread back floating at
            // once, KWin does: the maximized state is Windows' to keep, CI's runner checks it.)
            if !kompoz_platform::windows::sys::under_wine() {
                ask(Ask::Placement("Bir", WindowPlacement::Maximized));
                until("Bir maximized by its state", || unsafe { IsZoomed(bir) }.as_bool().then_some(()));
                ask(Ask::Placement("Bir", WindowPlacement::Floating));
                until("Bir floating by its state", || (!unsafe { IsZoomed(bir) }.as_bool()).then_some(()));
            }
            ask(Ask::Minimized("Bir", true));
            until("Bir minimized by its state", || unsafe { IsIconic(bir) }.as_bool().then_some(()));
            ask(Ask::Minimized("Bir", false));
            until("Bir restored by its state", || (!unsafe { IsIconic(bir) }.as_bool()).then_some(()));
            ask(Ask::Placement("İki", WindowPlacement::Fullscreen));
            until("İki full screen", || (rect(iki) == monitor(iki).0).then_some(()));
            until("İki's state full screen", || (seen("İki")?.placement == WindowPlacement::Fullscreen).then_some(()));
            ask(Ask::Placement("İki", WindowPlacement::Floating));
            until("İki out of full screen", || (rect(iki) != monitor(iki).0).then_some(()));
            // The focus: "İki" given it by Windows, then "Bir" brought to the front by its state.
            to_foreground(iki);
            until("İki focused", || (focused("İki") && !focused("Bir")).then_some(()));
            ask(Ask::ToFront("Bir"));
            until("Bir to the front with the focus", || {
                (unsafe { GetForegroundWindow() } == bir && focused("Bir") && !focused("İki")).then_some(())
            });
            // Closed by Windows (its close button's WM_CLOSE): its close request, which takes it out; the other stays.
            let _ = unsafe { PostMessageW(Some(bir), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            until("Bir closed by its close request", || {
                (CLOSED.load(Ordering::SeqCst) && window("Bir").is_none()).then_some(())
            });
            assert!(window("İki").is_some(), "İki stays open");
        });
        report("states", verdict);
        close_main("Durumlar");
    }

    /// The verdict of a reader in the app's process, logged for the test ("<what>: passed", or what failed).
    fn report(what: &str, verdict: std::thread::Result<()>) {
        match verdict {
            Ok(()) => eprintln!("{what}: passed"),
            Err(e) => {
                let why =
                    e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                eprintln!("{what}: FAILED: {}", why.unwrap_or_default());
            }
        }
    }

    /// The main window (titled `title`) closed: the app ends.
    fn close_main(title: &str) {
        if let Some(main) = window(title) {
            // SAFETY: the app's main window, by its handle.
            let _ = unsafe { PostMessageW(Some(main), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }

    /// What the app's reader logged: it passed.
    fn check_verdict(log: &str, what: &str) {
        assert!(!log.contains(&format!("{what}: FAILED")), "{log}");
        assert!(log.contains(&format!("{what}: passed")), "{what} wasn't read:\n{log}");
    }

    pub fn the_windows_states_both_ways() {
        let dir = dir("win32-states");
        let log = run_app("states", &dir, "");
        println!("{log}");
        check_log(&log, 3);
        check_verdict(&log, "states");
    }

    // ---- Tray icons and notifications ----

    static TRAY_ACTION: AtomicBool = AtomicBool::new(false);
    static MENU_CLICKED: AtomicBool = AtomicBool::new(false);
    static SECOND_ACTION: AtomicBool = AtomicBool::new(false);

    /// Two tray icons: "Kompoz tepsisi" (blue) with a menu (Aç; a separator; Seçenek, checked; Alt: Bir, disabled),
    /// and "İkinci tepsi" (red) without one, which its action takes away; a notification sent through the first as
    /// the app starts.
    #[kompozable]
    pub fn TrayIcons() {
        let second = remember(|| mutable_state_of(true));
        let tray = remember_tray_state();
        {
            let tray = tray.clone();
            remember(move || tray.send_notification(Notification::new("Kompoz", "Merhaba", NotificationType::Info)));
        }
        Box(modifier = Modifier.fill_max_size().background(Color::White));
        Tray(
            icon = Rc::new(ColorPainter(Color::Blue)) as Rc<dyn Painter>,
            state = tray,
            tooltip = Some("Kompoz tepsisi".to_string()),
            on_action = || TRAY_ACTION.store(true, Ordering::SeqCst),
            menu = |menu: &MenuScope| {
                menu.Item(text = "Aç".to_string(), on_click = || MENU_CLICKED.store(true, Ordering::SeqCst));
                menu.Separator();
                menu.CheckboxItem(text = "Seçenek".to_string(), checked = true, on_checked_change = |_| {});
                menu.Menu(
                    text = "Alt".to_string(),
                    content = |sub: &MenuScope| sub.Item(text = "Bir".to_string(), enabled = false, on_click = || {}),
                );
            },
        );
        if second.get() {
            let s = second.clone();
            Tray(
                icon = Rc::new(ColorPainter(Color::Red)) as Rc<dyn Painter>,
                tooltip = Some("İkinci tepsi".to_string()),
                on_action = move || {
                    SECOND_ACTION.store(true, Ordering::SeqCst);
                    s.set(false);
                },
            );
        }
    }

    /// The platform's own window (hidden, untitled, of KompozR's class, the process's): where the notification
    /// area's callbacks come.
    fn platform_window() -> Option<HWND> {
        let mut after: Option<HWND> = None;
        loop {
            // SAFETY: queries; the strings are static.
            let h =
                unsafe { FindWindowExW(None, after, w!("KompozWindow"), w!("")) }.ok().filter(|h| !h.is_invalid())?;
            let mut pid = 0;
            // SAFETY: a query, `pid` written.
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if pid == unsafe { GetCurrentProcessId() } && !unsafe { IsWindowVisible(h) }.as_bool() {
                return Some(h);
            }
            after = Some(h);
        }
    }

    /// A callback of the notification area to the platform's window, as the shell posts it (NOTIFYICON_VERSION_4):
    /// `event` on icon `icon` at (x, y).
    fn callback(window: HWND, icon: u32, event: u32, (x, y): (i32, i32)) {
        const WM_TRAY: u32 = WM_APP + 0x63;
        let w = ((y as u16 as usize) << 16) | x as u16 as usize;
        // SAFETY: the platform's window, by its handle.
        let _ = unsafe { PostMessageW(Some(window), WM_TRAY, WPARAM(w), LPARAM(((icon << 16) | event) as isize)) };
    }

    fn wait_for(what: &str, flag: &AtomicBool) {
        until(what, || flag.swap(false, Ordering::SeqCst).then_some(()));
    }

    /// In the app's process, on a thread of its own: the tray icons' callbacks as the shell sends them (their ids in
    /// the notification area: 1 and 2, as they were composed) and the menu picked by the keyboard as a user does, the
    /// verdict logged ("tray: passed", or what failed), then the main window closed.
    pub fn use_the_tray() {
        let verdict = std::panic::catch_unwind(|| {
            let main = until("the main window", || shown("Tepsiler"));
            let helper = until("the platform's window", platform_window);
            desk("tray (at its start)", Some(main));
            std::thread::sleep(Duration::from_millis(500)); // (the tray icons synced at the app's first steps)
            let at = {
                let r = rect(main);
                (r.left + 20, r.top + 20)
            };
            callback(helper, 1, WM_LBUTTONDBLCLK, at);
            wait_for("the first's action (a double click)", &TRAY_ACTION);
            // A right click: Windows' popup menu (its own loop); its first item picked by the keyboard.
            callback(helper, 1, WM_CONTEXTMENU, at);
            // SAFETY: a query for the popup menus' class (Windows' "#32768").
            let menu = until("the popup menu", || {
                unsafe { FindWindowW(PCWSTR(w!("#32768").as_ptr()), None) }
                    .ok()
                    .filter(|h| !h.is_invalid() && unsafe { IsWindowVisible(*h) }.as_bool())
            });
            const VK_DOWN: usize = 0x28;
            const VK_RETURN: usize = 0x0D;
            for key in [VK_DOWN, VK_RETURN] {
                // SAFETY: the menu's window, by its handle (its loop reads the thread's keyboard messages).
                let _ = unsafe { PostMessageW(Some(menu), WM_KEYDOWN, WPARAM(key), LPARAM(1)) };
            }
            wait_for("Aç picked from the menu", &MENU_CLICKED);
            // A click on its notification: its action again.
            const NIN_BALLOONUSERCLICK: u32 = 0x0405;
            callback(helper, 1, NIN_BALLOONUSERCLICK, (0, 0));
            wait_for("the first's action (its notification clicked)", &TRAY_ACTION);
            // The second's action takes it away: its callbacks then nothing.
            callback(helper, 2, WM_LBUTTONDBLCLK, at);
            wait_for("the second's action", &SECOND_ACTION);
            std::thread::sleep(Duration::from_millis(300));
            callback(helper, 2, WM_LBUTTONDBLCLK, at);
            std::thread::sleep(Duration::from_millis(300));
            assert!(!SECOND_ACTION.load(Ordering::SeqCst), "the second tray icon is gone");
            desk("tray (at its end)", Some(main));
        });
        report("tray", verdict);
        close_main("Tepsiler");
    }

    // ---- A tray icon's panel ----

    /// The panel's anchor as the reader clicked the icon there (screen pixels), and whether its close request ran.
    static PANEL_AT: Mutex<Option<(i32, i32)>> = Mutex::new(None);
    static PANEL_CLOSED: AtomicBool = AtomicBool::new(false);
    /// The window the reader asks the app's thread to bring in front (its handle's value), and that it was.
    static FRONT_ASKED: Mutex<Option<isize>> = Mutex::new(None);
    static FRONT_DONE: AtomicBool = AtomicBool::new(false);

    /// A tray icon whose click opens a panel at the point: `Window(popup =
    /// WindowPopup(anchor = at, dismiss_on_focus_loss = false, focus_on_hover = true))`, 180 by 120 dp, green; its
    /// close request takes it out. A window the reader asks in front is brought there on the app's thread (see
    /// `to_front_on_its_thread`).
    #[kompozable]
    pub fn TrayPanel() {
        let popup = remember(|| mutable_state_of(None::<WindowPopup>));
        LaunchedEffect((), async move {
            loop {
                let asked = FRONT_ASKED.lock().unwrap().take();
                if let Some(h) = asked {
                    to_foreground(HWND(h as *mut std::ffi::c_void));
                    FRONT_DONE.store(true, Ordering::SeqCst);
                }
                delay_ms(20).await;
            }
        });
        Box(modifier = Modifier.fill_max_size().background(Color::White));
        let open = popup.clone();
        Tray(
            icon = Rc::new(ColorPainter(Color::Green)) as Rc<dyn Painter>,
            tooltip = Some("Panel tepsisi".to_string()),
            on_action = move |at: Option<IntOffset>| {
                *PANEL_AT.lock().unwrap() = at.map(|a| (a.x, a.y));
                open.set(Some(WindowPopup { anchor: at, dismiss_on_focus_loss: false, focus_on_hover: true }));
            },
        );
        if let Some(shown) = popup.get() {
            let close = popup.clone();
            Window(
                on_close_request = move || {
                    PANEL_CLOSED.store(true, Ordering::SeqCst);
                    close.set(None);
                },
                title = "Panel".to_string(),
                popup = Some(shown),
                state = remember_window_state(size = DpSize(180.dp(), 120.dp())),
                content = |_: &FrameWindowScope| Box(modifier = Modifier.fill_max_size().background(Color::Green)),
            );
        }
    }

    /// Window `h` (the app's) brought in front by [`to_foreground`] on the app's own thread, the windows' one, and
    /// awaited: on a reader's thread beside the app's message loop CI's runner refused the hot key's and the Alt
    /// tap's right to SetForegroundWindow (the hot key's messages received, the desktop staying in front), while
    /// the same calls on the window's thread pass (webview_display's).
    fn to_front_on_its_thread(h: HWND) {
        FRONT_DONE.store(false, Ordering::SeqCst);
        *FRONT_ASKED.lock().unwrap() = Some(h.0 as isize);
        until("the app's thread bringing a window in front", || FRONT_DONE.swap(false, Ordering::SeqCst).then_some(()));
    }

    /// In the app's process, on a thread of its own: the tray icon double-clicked (the notification area's callback)
    /// at the main window's corner opens the panel there — a topmost tool window without a frame, at that monitor's
    /// work area's edge nearer the point —; the mouse coming over it makes it the foreground window; another window
    /// given the foreground after its first moments leaves it (it stays); an Escape it leaves unused closes it; the
    /// verdict logged ("panel: passed"), then the main window closed.
    pub fn use_the_panel() {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, WM_MOUSEMOVE, WS_CAPTION, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
            WS_POPUP,
        };
        let verdict = std::panic::catch_unwind(|| {
            let main = until("the main window", || shown("Panelli"));
            let helper = until("the platform's window", platform_window);
            std::thread::sleep(Duration::from_millis(500)); // (the tray icon synced at the app's first steps)
            let (monitor_rect, work) = monitor(main);
            let at = (work.right - 30, work.bottom - 10);
            // (The shell lets the app whose tray icon is clicked take the foreground: the click is the user's input, and
            // the shell, the foreground's then, allows the icon's process it — AllowSetForegroundWindow — before it
            // posts the callback, a right the app uses whenever it opens its panel, on its own thread. The callback
            // posted here isn't an input, and only the foreground's process can give that right (CI's runner: the
            // desktop's): the app's main window brought in front first, as a click on it would (on the app's thread:
            // see `to_front_on_its_thread`), the app's process is the foreground's, whose windows may take it.)
            desk("panel (at its start)", Some(main));
            main_in_front(main, "before the click");
            until("the main window in front before the click", || {
                (unsafe { GetForegroundWindow() } == main).then_some(())
            });
            callback(helper, 1, WM_LBUTTONDBLCLK, at);
            let panel = until("the panel", || shown("Panel"));
            assert_eq!(*PANEL_AT.lock().unwrap(), Some(at), "on_action given the click's point");
            // SAFETY (the calls on windows below): the app's windows, by their handles.
            let style = unsafe { GetWindowLongPtrW(panel, GWL_STYLE) } as u32;
            let ex = unsafe { GetWindowLongPtrW(panel, GWL_EXSTYLE) } as u32;
            assert_eq!(style & (WS_POPUP.0 | WS_CAPTION.0), WS_POPUP.0, "no frame: {style:#x}");
            assert!(ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_TOPMOST.0 != 0, "a topmost tool window: {ex:#x}");
            assert_eq!(client(panel), (180, 120));
            let r = rect(panel);
            let to = kompoz_platform::app::popup_position(
                IntOffset { x: at.0, y: at.1 },
                IntRect::new(monitor_rect.left, monitor_rect.top, monitor_rect.right, monitor_rect.bottom),
                IntRect::new(work.left, work.top, work.right, work.bottom),
                IntSize::new(r.right - r.left, r.bottom - r.top),
            );
            assert_eq!((r.left, r.top), (to.x, to.y), "at the work area's bottom right, along it at the point");
            // In front as it opened (the keyboard's: it is focusable), then the mouse coming over it (the main window
            // in front first): the foreground window again.
            until("the panel in front as it opened", || (unsafe { GetForegroundWindow() } == panel).then_some(()));
            main_in_front(main, "before the mouse");
            until("the main window in front", || (unsafe { GetForegroundWindow() } == main).then_some(()));
            let _ = unsafe { PostMessageW(Some(panel), WM_MOUSEMOVE, WPARAM(0), LPARAM((20 << 16) | 20)) };
            until("the panel in front as the mouse came", || (unsafe { GetForegroundWindow() } == panel).then_some(()));
            // Its focus lost after its first moments: it stays (dismiss_on_focus_loss = false).
            std::thread::sleep(Duration::from_millis(400));
            main_in_front(main, "again");
            until("the main window in front again", || (unsafe { GetForegroundWindow() } == main).then_some(()));
            std::thread::sleep(Duration::from_millis(300));
            assert!(window("Panel").is_some() && !PANEL_CLOSED.load(Ordering::SeqCst), "it stays");
            // An Escape it leaves unused: closed.
            const VK_ESCAPE: usize = 0x1B;
            let _ = unsafe { PostMessageW(Some(panel), WM_KEYDOWN, WPARAM(VK_ESCAPE), LPARAM(1)) };
            until("the panel closed by Escape", || {
                (PANEL_CLOSED.load(Ordering::SeqCst) && window("Panel").is_none()).then_some(())
            });
        });
        report("panel", verdict);
        close_main("Panelli");
    }

    pub fn a_tray_panel_at_its_icon() {
        let dir = dir("win32-panel");
        let log = run_app("panel", &dir, "");
        println!("{log}");
        check_log(&log, 2);
        check_verdict(&log, "panel");
    }

    pub fn tray_icons_in_the_notification_area() {
        let dir = dir("win32-tray");
        let log = run_app("tray", &dir, "");
        println!("{log}");
        check_log(&log, 1);
        check_verdict(&log, "tray");
        // (Shown where the shell has a notification area: Windows', wine's explorer's with the host's tray.)
        for line in ["a tray icon not changed", "a notification not shown"] {
            assert!(!log.lines().any(|l| l.contains(line)), "logged '{line}':\n{log}");
        }
    }
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use kompoz_graphics::UnitExt;
    match std::env::var(on_windows::CHILD).as_deref() {
        Ok("windows") => {
            return kompoz_platform::App::new("Pencereler").size(360.dp(), 480.dp()).run(on_windows::TwoWindows);
        }
        Ok("states") => {
            std::thread::spawn(on_windows::follow_the_states);
            return kompoz_platform::App::new("Durumlar").size(300.dp(), 200.dp()).run(on_windows::States);
        }
        Ok("tray") => {
            std::thread::spawn(on_windows::use_the_tray);
            return kompoz_platform::App::new("Tepsiler").size(300.dp(), 200.dp()).run(on_windows::TrayIcons);
        }
        Ok("panel") => {
            std::thread::spawn(on_windows::use_the_panel);
            return kompoz_platform::App::new("Panelli").size(300.dp(), 200.dp()).run(on_windows::TrayPanel);
        }
        _ => {}
    }
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 runs it");
        return std::process::ExitCode::SUCCESS;
    }
    let tests: &[(&str, fn())] = &[
        // (Diagnosis: the panel's test first, alone, then again after the tray's.)
        ("a_tray_panel_at_its_icon_first", on_windows::a_tray_panel_at_its_icon),
        ("windows_on_windows", on_windows::windows_on_windows),
        ("the_windows_states_both_ways", on_windows::the_windows_states_both_ways),
        ("tray_icons_in_the_notification_area", on_windows::tray_icons_in_the_notification_area),
        ("a_tray_panel_at_its_icon", on_windows::a_tray_panel_at_its_icon),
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
    if failed > 0 { std::process::ExitCode::FAILURE } else { std::process::ExitCode::SUCCESS }
}

#[cfg(not(windows))]
fn main() {
    println!("skipped: the Windows platform's windows run on Windows");
}
