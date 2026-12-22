//! The app's window as VoiceOver reads it (`KOMPOZ_DISPLAY_TESTS=1`; CI's macos runner): from another process,
//! through the macOS Accessibility API (ApplicationServices' AXUIElement, what VoiceOver and every other assistive
//! technology use; AppKit's accessibility server answers it with the elements accessibility.rs makes), then through
//! VoiceOver itself.
//!
//! - From another process (this test's, the app being this test run again): the application's element, its window
//!   by its title, the window's elements (a heading, the Counter's button and count, a field, a switch, a slider)
//!   with their roles, subroles, role descriptions, labels, titles, values and ranges, frames on the screen, parents
//!   up to the window, actions; the element at the button's middle; the button pressed (the count read again), the
//!   switch pressed, the slider stepped and set, the field focused (the application's focused element), its text,
//!   its selection set and read back, its value set; Tab pressed (the focus moving on); AppKit's notifications heard
//!   through an AXObserver (focus, values). It needs the Accessibility permission (TCC) for this process's
//!   responsible process: without it, skipped (`KOMPOZ_AX_REQUIRED=1` fails instead). CI's runner image grants it to
//!   the runner's agent (the image's TCC.db).
//! - VoiceOver (`KOMPOZ_VOICEOVER_TESTS=1`): started, driven through its AppleScript (the VoiceOver cursor moved
//!   over the window's items, its action performed on the button) and what it said read back (`content of last
//!   phrase`, `text under cursor`): the heading, the button, the count after the press, the field, the switch, the
//!   slider. It needs VoiceOver's AppleScript control allowed (scripts/macos-voiceover-setup.sh on CI's runner);
//!   without it, skipped (`KOMPOZ_VOICEOVER_REQUIRED=1` fails instead).
//!
//! What was read is printed and kept (target/tmp/macos-assistive/).

#![allow(non_snake_case)]

#[cfg(target_os = "macos")]
mod on_macos {
    use kompoz_foundation::prelude::*;
    use kompoz_graphics::*;
    use kompoz_runtime::*;
    use kompoz_text::TextStyle;
    use kompoz_ui::semantics::{ProgressBarRangeInfo, Role};
    use kompoz_ui::{Alignment, Modifier};
    use std::fmt::Write as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    /// Set in the app's process (this test run again).
    pub const CHILD: &str = "KOMPOZ_MACOS_ASSISTIVE_CHILD";
    pub const TITLE: &str = "Erişilebilirlik";

    /// A heading ("Ayarlar"), the Counter's button ("+1") and count ("Sayaç: n"), a field ("Ad": "merhaba"), a
    /// switch ("Bildirimler") and a slider ("Ses", 0 to 10, at 5).
    #[kompozable]
    pub fn Screen() {
        let count = remember(|| mutable_state_of(0));
        let on = remember(|| mutable_state_of(false));
        let level = remember(|| mutable_state_of(5.0f32));
        let field = remember_text_field_state(initial_text = "merhaba".to_string());
        let style = TextStyle { font_size: 20.sp(), color: Color::Black, ..TextStyle::Default };
        Column(
            modifier = Modifier.fill_max_size().background(Color::White).padding(16.dp()),
            vertical_arrangement = Arrangement::spaced_by(12.dp()),
            content = move || {
                let (count, on, level, field, style) =
                    (count.clone(), on.clone(), level.clone(), field.clone(), style.clone());
                BasicText("Ayarlar", modifier = Modifier.semantics(|c| c.heading()), style = style.clone());
                let add = count.clone();
                Box(
                    modifier = Modifier
                        .size_wh(120.dp(), 48.dp())
                        .background(Color::from_argb(0xff3f51b5))
                        .clickable(role = Some(Role::Button), on_click = move || add.set(add.get() + 1)),
                    content_alignment = Alignment::Center,
                    content = || BasicText("+1"),
                );
                BasicText(format!("Sayaç: {}", count.get()), style = style.clone());
                BasicTextField(
                    field,
                    modifier = Modifier.width(240.dp()).semantics(|c| c.set_content_description("Ad")),
                    text_style = style.clone(),
                    line_limits = TextFieldLineLimits::SingleLine,
                );
                let toggle = on.clone();
                Row(
                    modifier = Modifier.toggleable(
                        on.get(),
                        role = Some(Role::Switch),
                        on_value_change = move |v| toggle.set(v),
                    ),
                    content = move || BasicText("Bildirimler", style = style.clone()),
                );
                let current = level.get();
                Box(modifier =
                    Modifier.size_wh(200.dp(), 24.dp()).background(Color::from_argb(0xffcccccc)).semantics(move |c| {
                        c.set_content_description("Ses");
                        c.set_progress_bar_range_info(ProgressBarRangeInfo::new(current, 0.0..=10.0, 0));
                        let set = level.clone();
                        c.set_progress(move |v| {
                            set.set(v);
                            true
                        });
                    }));
            },
        );
    }

    /// The Accessibility API (ApplicationServices) and the few CoreFoundation calls its values need.
    pub mod ax {
        use objc2::rc::Retained;
        use objc2_foundation::NSString;
        use std::cell::RefCell;
        use std::ffi::c_void;

        pub type Ref = *const c_void;
        type Callback = unsafe extern "C" fn(Ref, Ref, Ref, *mut c_void);

        #[repr(C)]
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct Point {
            pub x: f64,
            pub y: f64,
        }

        #[repr(C)]
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct Size {
            pub width: f64,
            pub height: f64,
        }

        #[repr(C)]
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct Range {
            pub location: isize,
            pub length: isize,
        }

        // AXValueType's.
        const POINT: u32 = 1;
        const SIZE: u32 = 2;
        const RANGE: u32 = 4;
        // CFNumberType's kCFNumberDoubleType.
        const DOUBLE: isize = 13;

        #[link(name = "ApplicationServices", kind = "framework")]
        unsafe extern "C" {
            fn AXIsProcessTrusted() -> u8;
            fn AXUIElementCreateApplication(pid: i32) -> Ref;
            fn AXUIElementCreateSystemWide() -> Ref;
            fn AXUIElementCopyAttributeValue(e: Ref, attribute: Ref, value: *mut Ref) -> i32;
            fn AXUIElementCopyAttributeNames(e: Ref, names: *mut Ref) -> i32;
            fn AXUIElementCopyActionNames(e: Ref, names: *mut Ref) -> i32;
            fn AXUIElementIsAttributeSettable(e: Ref, attribute: Ref, settable: *mut u8) -> i32;
            fn AXUIElementSetAttributeValue(e: Ref, attribute: Ref, value: Ref) -> i32;
            fn AXUIElementPerformAction(e: Ref, action: Ref) -> i32;
            fn AXUIElementCopyElementAtPosition(app: Ref, x: f32, y: f32, e: *mut Ref) -> i32;
            fn AXUIElementSetMessagingTimeout(e: Ref, seconds: f32) -> i32;
            fn AXUIElementGetTypeID() -> usize;
            fn AXValueGetTypeID() -> usize;
            fn AXValueGetType(v: Ref) -> u32;
            fn AXValueGetValue(v: Ref, kind: u32, out: *mut c_void) -> u8;
            fn AXValueCreate(kind: u32, value: *const c_void) -> Ref;
            fn AXObserverCreate(pid: i32, callback: Callback, observer: *mut Ref) -> i32;
            fn AXObserverAddNotification(observer: Ref, e: Ref, name: Ref, refcon: *mut c_void) -> i32;
            fn AXObserverGetRunLoopSource(observer: Ref) -> Ref;
            fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
            fn CGEventPostToPid(pid: i32, event: Ref);
        }

        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFRetain(r: Ref) -> Ref;
            fn CFRelease(r: Ref);
            fn CFEqual(a: Ref, b: Ref) -> u8;
            fn CFGetTypeID(r: Ref) -> usize;
            fn CFStringGetTypeID() -> usize;
            fn CFNumberGetTypeID() -> usize;
            fn CFBooleanGetTypeID() -> usize;
            fn CFArrayGetTypeID() -> usize;
            fn CFBooleanGetValue(b: Ref) -> u8;
            fn CFNumberGetValue(n: Ref, kind: isize, out: *mut c_void) -> u8;
            fn CFNumberCreate(allocator: Ref, kind: isize, value: *const c_void) -> Ref;
            fn CFArrayGetCount(a: Ref) -> isize;
            fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
            fn CFRunLoopGetCurrent() -> Ref;
            fn CFRunLoopAddSource(run_loop: Ref, source: Ref, mode: Ref);
            fn CFRunLoopSourceInvalidate(source: Ref);
            fn CFRunLoopRunInMode(mode: Ref, seconds: f64, return_after_source_handled: u8) -> i32;
            static kCFRunLoopDefaultMode: Ref;
            static kCFBooleanTrue: Ref;
        }

        /// The process may use the Accessibility API (its responsible process is trusted).
        pub fn trusted() -> bool {
            // SAFETY: a query without arguments.
            unsafe { AXIsProcessTrusted() != 0 }
        }

        /// A CoreFoundation object owned (released as it is dropped).
        pub struct Cf(Ref);

        impl Cf {
            /// SAFETY: `r` is a CoreFoundation object this owns (a Create or Copy's), or null.
            unsafe fn owned(r: Ref) -> Option<Cf> {
                (!r.is_null()).then_some(Cf(r))
            }

            /// SAFETY: `r` is a CoreFoundation object (borrowed), or null.
            unsafe fn borrowed(r: Ref) -> Option<Cf> {
                // SAFETY: a valid object retained.
                (!r.is_null()).then(|| Cf(unsafe { CFRetain(r) }))
            }

            pub fn as_ref(&self) -> Ref {
                self.0
            }
        }

        impl Clone for Cf {
            fn clone(&self) -> Cf {
                // SAFETY: a valid object retained.
                Cf(unsafe { CFRetain(self.0) })
            }
        }

        impl Drop for Cf {
            fn drop(&mut self) {
                // SAFETY: an owned reference given back once.
                unsafe { CFRelease(self.0) }
            }
        }

        impl PartialEq for Cf {
            fn eq(&self, other: &Cf) -> bool {
                // SAFETY: two valid objects compared.
                unsafe { CFEqual(self.0, other.0) != 0 }
            }
        }

        impl std::fmt::Debug for Cf {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("<element>")
            }
        }

        fn cf_string(s: &str) -> Retained<NSString> {
            NSString::from_str(s)
        }

        fn ptr(s: &Retained<NSString>) -> Ref {
            Retained::as_ptr(s).cast()
        }

        /// SAFETY: `r` is a CFString.
        unsafe fn string_of(r: Ref) -> String {
            // SAFETY: CFString is toll-free bridged with NSString.
            unsafe { &*(r as *const NSString) }.to_string()
        }

        /// An attribute's value, as plain data.
        #[derive(Clone, Debug, PartialEq)]
        pub enum V {
            Text(String),
            Number(f64),
            Bool(bool),
            Point(Point),
            Size(Size),
            Range(Range),
            Element(Element),
            List(Vec<V>),
            Other,
        }

        impl V {
            /// What it says, as text (a whole number without its fraction).
            pub fn say(&self) -> String {
                match self {
                    V::Text(s) => s.clone(),
                    V::Number(n) if n.fract() == 0.0 => format!("{}", *n as i64),
                    V::Number(n) => format!("{n}"),
                    V::Bool(b) => b.to_string(),
                    other => format!("{other:?}"),
                }
            }
        }

        fn value_of(cf: Cf) -> V {
            let r = cf.as_ref();
            // SAFETY: the object's type asked, then read as that type.
            unsafe {
                let t = CFGetTypeID(r);
                if t == CFStringGetTypeID() {
                    V::Text(string_of(r))
                } else if t == CFBooleanGetTypeID() {
                    V::Bool(CFBooleanGetValue(r) != 0)
                } else if t == CFNumberGetTypeID() {
                    let mut n = 0f64;
                    CFNumberGetValue(r, DOUBLE, (&mut n as *mut f64).cast());
                    V::Number(n)
                } else if t == AXUIElementGetTypeID() {
                    V::Element(Element(cf))
                } else if t == CFArrayGetTypeID() {
                    V::List(
                        (0..CFArrayGetCount(r))
                            .filter_map(|i| Cf::borrowed(CFArrayGetValueAtIndex(r, i)))
                            .map(value_of)
                            .collect(),
                    )
                } else if t == AXValueGetTypeID() {
                    match AXValueGetType(r) {
                        POINT => {
                            let mut p = Point::default();
                            AXValueGetValue(r, POINT, (&mut p as *mut Point).cast());
                            V::Point(p)
                        }
                        SIZE => {
                            let mut s = Size::default();
                            AXValueGetValue(r, SIZE, (&mut s as *mut Size).cast());
                            V::Size(s)
                        }
                        RANGE => {
                            let mut g = Range::default();
                            AXValueGetValue(r, RANGE, (&mut g as *mut Range).cast());
                            V::Range(g)
                        }
                        _ => V::Other,
                    }
                } else {
                    V::Other
                }
            }
        }

        /// A value to set.
        pub enum Set<'a> {
            Bool(bool),
            Text(&'a str),
            Number(f64),
            Range(Range),
        }

        /// An element of the Accessibility API (AXUIElement).
        #[derive(Clone, PartialEq, Debug)]
        pub struct Element(Cf);

        impl Element {
            pub fn application(pid: i32) -> Element {
                // SAFETY: an element made (owned) for a process id.
                Element(unsafe { Cf::owned(AXUIElementCreateApplication(pid)) }.expect("an application's element"))
            }

            pub fn system_wide() -> Element {
                // SAFETY: the system-wide element made (owned).
                Element(unsafe { Cf::owned(AXUIElementCreateSystemWide()) }.expect("the system-wide element"))
            }

            /// How long a call waits for the app (all of the app's elements when set on the application's).
            pub fn set_timeout(&self, seconds: f32) {
                // SAFETY: a valid element.
                unsafe { AXUIElementSetMessagingTimeout(self.0.as_ref(), seconds) };
            }

            /// An attribute's value, or the AXError.
            pub fn get(&self, name: &str) -> Result<V, i32> {
                let name = cf_string(name);
                let mut out: Ref = std::ptr::null();
                // SAFETY: a valid element and name; the value, if any, owned.
                let error = unsafe { AXUIElementCopyAttributeValue(self.0.as_ref(), ptr(&name), &mut out) };
                if error != 0 {
                    return Err(error);
                }
                // SAFETY: a Copy's result.
                Ok(unsafe { Cf::owned(out) }.map(value_of).unwrap_or(V::Other))
            }

            /// An attribute's text ("" if none).
            pub fn text(&self, name: &str) -> String {
                self.get(name).map(|v| v.say()).unwrap_or_default()
            }

            pub fn element(&self, name: &str) -> Option<Element> {
                match self.get(name) {
                    Ok(V::Element(e)) => Some(e),
                    _ => None,
                }
            }

            pub fn elements(&self, name: &str) -> Vec<Element> {
                match self.get(name) {
                    Ok(V::List(l)) => l
                        .into_iter()
                        .filter_map(|v| match v {
                            V::Element(e) => Some(e),
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                }
            }

            fn names(&self, f: unsafe extern "C" fn(Ref, *mut Ref) -> i32) -> Vec<String> {
                let mut out: Ref = std::ptr::null();
                // SAFETY: a valid element; the array, if any, owned.
                let error = unsafe { f(self.0.as_ref(), &mut out) };
                // SAFETY: a Copy's result.
                match (error, unsafe { Cf::owned(out) }.map(value_of)) {
                    (0, Some(V::List(l))) => l.iter().map(V::say).collect(),
                    _ => Vec::new(),
                }
            }

            pub fn attribute_names(&self) -> Vec<String> {
                self.names(AXUIElementCopyAttributeNames)
            }

            pub fn action_names(&self) -> Vec<String> {
                self.names(AXUIElementCopyActionNames)
            }

            pub fn settable(&self, name: &str) -> bool {
                let name = cf_string(name);
                let mut out = 0u8;
                // SAFETY: a valid element and name.
                let error = unsafe { AXUIElementIsAttributeSettable(self.0.as_ref(), ptr(&name), &mut out) };
                error == 0 && out != 0
            }

            /// An attribute set: 0, or the AXError.
            pub fn set(&self, name: &str, value: Set<'_>) -> i32 {
                let name = cf_string(name);
                // SAFETY: values made (owned) for the call; a valid element and name.
                unsafe {
                    let value: Cf = match value {
                        Set::Bool(true) => Cf::borrowed(kCFBooleanTrue).expect("kCFBooleanTrue"),
                        Set::Bool(false) => {
                            let zero = 0f64;
                            Cf::owned(CFNumberCreate(std::ptr::null(), DOUBLE, (&zero as *const f64).cast()))
                                .expect("a number")
                        }
                        Set::Text(t) => {
                            let s = cf_string(t);
                            Cf::borrowed(ptr(&s)).expect("a string")
                        }
                        Set::Number(n) => {
                            Cf::owned(CFNumberCreate(std::ptr::null(), DOUBLE, (&n as *const f64).cast()))
                                .expect("a number")
                        }
                        Set::Range(r) => Cf::owned(AXValueCreate(RANGE, (&r as *const Range).cast())).expect("a range"),
                    };
                    AXUIElementSetAttributeValue(self.0.as_ref(), ptr(&name), value.as_ref())
                }
            }

            /// An action performed: 0, or the AXError.
            pub fn perform(&self, action: &str) -> i32 {
                let action = cf_string(action);
                // SAFETY: a valid element and action name.
                unsafe { AXUIElementPerformAction(self.0.as_ref(), ptr(&action)) }
            }

            /// The element at a point of the screen (the Accessibility API's: from the top left), as the
            /// application's element finds it.
            pub fn at(&self, x: f64, y: f64) -> Result<Element, i32> {
                let mut out: Ref = std::ptr::null();
                // SAFETY: a valid element; the element found, if any, owned.
                let error = unsafe { AXUIElementCopyElementAtPosition(self.0.as_ref(), x as f32, y as f32, &mut out) };
                if error != 0 {
                    return Err(error);
                }
                // SAFETY: a Copy's result.
                unsafe { Cf::owned(out) }.map(Element).ok_or(-1)
            }

            /// Its frame on the screen (from the top left): AXPosition and AXSize.
            pub fn frame(&self) -> Option<(f64, f64, f64, f64)> {
                match (self.get("AXPosition"), self.get("AXSize")) {
                    (Ok(V::Point(p)), Ok(V::Size(s))) => Some((p.x, p.y, s.width, s.height)),
                    _ => None,
                }
            }
        }

        /// A key pressed and let go, sent to process `pid` (a virtual key code: Tab's 48).
        pub fn key(pid: i32, code: u16) {
            for down in [true, false] {
                // SAFETY: a keyboard event made (owned), posted, released.
                unsafe {
                    if let Some(e) = Cf::owned(CGEventCreateKeyboardEvent(std::ptr::null(), code, down)) {
                        CGEventPostToPid(pid, e.as_ref());
                    }
                }
            }
        }

        unsafe extern "C" fn heard(_observer: Ref, _element: Ref, name: Ref, refcon: *mut c_void) {
            // SAFETY: the observer's refcon, the names' cell (alive while the observer is); a notification's name.
            unsafe { (*(refcon as *const RefCell<Vec<String>>)).borrow_mut().push(string_of(name)) };
        }

        /// An AXObserver on an application's notifications, on this thread's run loop (heard as it runs:
        /// [`Observer::pump`]).
        pub struct Observer {
            _observer: Cf,
            source: Cf,
            heard: Box<RefCell<Vec<String>>>,
        }

        impl Observer {
            pub fn new(pid: i32, app: &Element, names: &[&str]) -> Result<Observer, String> {
                let mut observer: Ref = std::ptr::null();
                // SAFETY: an observer made (owned) with a callback of the right signature.
                let error = unsafe { AXObserverCreate(pid, heard, &mut observer) };
                // SAFETY: a Create's result.
                let observer = unsafe { Cf::owned(observer) }.ok_or(format!("AXObserverCreate: {error}"))?;
                let cell = Box::new(RefCell::new(Vec::new()));
                let refcon = (&*cell as *const RefCell<Vec<String>>).cast_mut().cast();
                let mut errors = Vec::new();
                for &name in names {
                    let n = cf_string(name);
                    // SAFETY: a valid observer, element and name; the refcon outlives the observer.
                    let error =
                        unsafe { AXObserverAddNotification(observer.as_ref(), app.0.as_ref(), ptr(&n), refcon) };
                    if error != 0 {
                        errors.push(format!("{name}: {error}"));
                    }
                }
                // SAFETY: the observer's source (borrowed, retained), added to this thread's run loop.
                let source = unsafe {
                    let source = Cf::borrowed(AXObserverGetRunLoopSource(observer.as_ref())).ok_or("no source")?;
                    CFRunLoopAddSource(CFRunLoopGetCurrent(), source.as_ref(), kCFRunLoopDefaultMode);
                    source
                };
                if !errors.is_empty() {
                    eprintln!("AXObserverAddNotification: {errors:?}");
                }
                Ok(Observer { _observer: observer, source, heard: cell })
            }

            /// This thread's run loop run for `seconds` (the notifications heard).
            pub fn pump(seconds: f64) {
                // SAFETY: the current thread's run loop in its default mode.
                unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, 0) };
            }

            pub fn heard(&self) -> Vec<String> {
                self.heard.borrow().clone()
            }
        }

        impl Drop for Observer {
            fn drop(&mut self) {
                // SAFETY: the source taken off every run loop before the refcon goes.
                unsafe { CFRunLoopSourceInvalidate(self.source.as_ref()) };
            }
        }
    }

    use ax::{Element, Observer, Set, V};

    fn dir(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("macos-assistive").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a directory for what is read");
        dir
    }

    fn flag(name: &str) -> bool {
        std::env::var_os(name).is_some_and(|v| v == "1")
    }

    /// The app (this test's program run again), killed as it is dropped; its log in `dir`.
    struct Running {
        child: Child,
        log: PathBuf,
    }

    impl Running {
        fn start(dir: &Path) -> Running {
            let log = dir.join("app.log");
            let child = Command::new(std::env::current_exe().expect("the test's program"))
                .current_dir(dir)
                .env(CHILD, "1")
                .env("KOMPOZ_NO_DESKTOP_ACCENT", "1")
                .env_remove("KOMPOZ_HEADLESS")
                .env_remove("KOMPOZ_PLATFORM")
                .env_remove("KOMPOZ_STATE_FILE")
                .env_remove("KOMPOZ_NSACCESSIBILITY")
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(&log).expect("the app's log"))
                .spawn()
                .expect("the app starts");
            Running { child, log }
        }

        fn pid(&self) -> i32 {
            self.child.id() as i32
        }

        /// How it ended, if it did (a crash's signal).
        fn ended(&mut self) -> Option<std::process::ExitStatus> {
            self.child.try_wait().ok().flatten()
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            if let Ok(log) = std::fs::read_to_string(&self.log) {
                println!("the app's log:\n{log}");
            }
        }
    }

    /// Until `f` says something (this thread's run loop run between tries: the observer's notifications), or
    /// `seconds` pass.
    fn wait_for<T>(seconds: u64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            if let Some(v) = f() {
                return Some(v);
            }
            if Instant::now() > end {
                return None;
            }
            Observer::pump(0.05);
        }
    }

    /// What is read of an element.
    #[derive(Clone, Debug, Default)]
    struct Seen {
        depth: usize,
        role: String,
        subrole: String,
        role_description: String,
        description: String,
        title: String,
        value: String,
        frame: Option<(f64, f64, f64, f64)>,
        actions: Vec<String>,
    }

    fn seen(e: &Element, depth: usize) -> Seen {
        Seen {
            depth,
            role: e.text("AXRole"),
            subrole: e.text("AXSubrole"),
            role_description: e.text("AXRoleDescription"),
            description: e.text("AXDescription"),
            title: e.text("AXTitle"),
            value: e.text("AXValue"),
            frame: e.frame(),
            actions: e.action_names(),
        }
    }

    /// `e` and the elements under it (its AXChildren), depth first.
    fn walk(e: &Element, depth: usize, out: &mut Vec<(Element, Seen)>) {
        out.push((e.clone(), seen(e, depth)));
        if depth < 12 {
            for kid in e.elements("AXChildren") {
                walk(&kid, depth + 1, out);
            }
        }
    }

    fn tree_of(window: &Element) -> Vec<(Element, Seen)> {
        let mut out = Vec::new();
        walk(window, 0, &mut out);
        out
    }

    fn dump(tree: &[(Element, Seen)]) -> String {
        let mut s = String::new();
        for (_, n) in tree {
            let _ = writeln!(
                s,
                "{}{} {} [{}] desc={:?} title={:?} value={:?} frame={:?} actions={:?}",
                "  ".repeat(n.depth),
                n.role,
                n.subrole,
                n.role_description,
                n.description,
                n.title,
                n.value,
                n.frame,
                n.actions
            );
        }
        s
    }

    fn find(tree: &[(Element, Seen)], f: impl Fn(&Seen) -> bool) -> Option<(Element, Seen)> {
        tree.iter().find(|(_, s)| f(s)).cloned()
    }

    /// What failed, kept to be told together (each check runs whatever those before it said).
    struct Checks(Vec<String>);

    impl Checks {
        fn check(&mut self, ok: bool, what: impl FnOnce() -> String) {
            if !ok {
                let what = what();
                println!("FAILED: {what}");
                self.0.push(what);
            }
        }

        fn end(self, what: &str) {
            assert!(self.0.is_empty(), "{what}: {} checks failed:\n{}", self.0.len(), self.0.join("\n"));
        }
    }

    pub fn the_app_from_another_process() {
        if !ax::trusted() {
            assert!(
                !flag("KOMPOZ_AX_REQUIRED"),
                "this process may not use the Accessibility API (KOMPOZ_AX_REQUIRED=1)"
            );
            println!(
                "skipped: this process may not use the Accessibility API (its responsible app isn't in System \
                 Settings > Privacy & Security > Accessibility); KOMPOZ_AX_REQUIRED=1 fails instead"
            );
            return;
        }
        let dir = dir("ax");
        let mut app = Running::start(&dir);
        let pid = app.pid();
        let application = Element::application(pid);
        application.set_timeout(5.0);
        let mut c = Checks(Vec::new());

        // The application's window by its title (as the app opens it), its elements (published as the first
        // assistive technology asks).
        let window =
            wait_for(60, || application.elements("AXWindows").into_iter().find(|w| w.text("AXTitle") == TITLE))
                .unwrap_or_else(|| {
                    let titles: Vec<String> =
                        application.elements("AXWindows").iter().map(|w| w.text("AXTitle")).collect();
                    panic!(
                        "no window titled {TITLE} within 60 s (the application's windows: {titles:?}, AXWindows: {:?}; \
                         the app ended: {:?})",
                        application.get("AXWindows"),
                        app.ended()
                    )
                });
        let observer = Observer::new(
            pid,
            &application,
            &["AXFocusedUIElementChanged", "AXValueChanged", "AXSelectedTextChanged", "AXLayoutChanged"],
        );
        c.check(observer.is_ok(), || format!("an AXObserver on the app: {:?}", observer.as_ref().err()));
        let is_button = |s: &Seen| s.role == "AXButton" && s.description == "+1";
        let tree = wait_for(30, || {
            let tree = tree_of(&window);
            (tree.iter().any(|(_, s)| is_button(s)) && tree.iter().any(|(_, s)| s.role == "AXSlider")).then_some(tree)
        });
        let tree = tree.unwrap_or_else(|| panic!("the window's elements within 30 s:\n{}", dump(&tree_of(&window))));
        let text = dump(&tree);
        println!("the window's elements, from another process:\n{text}");
        let _ = std::fs::write(dir.join("tree.txt"), &text);

        c.check(application.text("AXRole") == "AXApplication", || {
            format!("the application's role: {:?}", application.get("AXRole"))
        });
        c.check(window.text("AXRole") == "AXWindow", || format!("the window's role: {:?}", window.get("AXRole")));
        let window_frame = window.frame().unwrap_or_default();

        // What each is.
        let heading = find(&tree, |s| s.role == "AXHeading");
        c.check(
            heading.as_ref().is_some_and(|(_, s)| s.description == "Ayarlar" && s.role_description == "heading"),
            || format!("the heading: {:?}", heading.as_ref().map(|h| &h.1)),
        );
        let count = find(&tree, |s| s.role == "AXStaticText" && s.value.starts_with("Sayaç"));
        c.check(count.as_ref().is_some_and(|(_, s)| s.value == "Sayaç: 0"), || {
            format!("the count: {:?}", count.as_ref().map(|h| &h.1))
        });
        let (button, b) = find(&tree, is_button).expect("the button");
        c.check(b.role_description == "button", || format!("the button's role description: {:?}", b.role_description));
        c.check(b.actions.iter().any(|a| a == "AXPress"), || format!("the button's actions: {:?}", b.actions));
        c.check(button.get("AXEnabled") == Ok(V::Bool(true)), || {
            format!("the button's AXEnabled: {:?}", button.get("AXEnabled"))
        });
        c.check(button.attribute_names().iter().any(|n| n == "AXFocused"), || {
            format!("the button's attributes: {:?}", button.attribute_names())
        });
        let (bx, by, bw, bh) = b.frame.unwrap_or_default();
        c.check((bw - 120.0).abs() < 2.0 && (bh - 48.0).abs() < 2.0, || format!("the button's size: {:?}", b.frame));
        let (wx, wy, ww, wh) = window_frame;
        c.check(bx >= wx && by >= wy && bx + bw <= wx + ww && by + bh <= wy + wh, || {
            format!("the button {:?} in the window {window_frame:?}", b.frame)
        });
        // Its parents up to the window, each something (an ignored one would have no role); its window.
        let mut up = Vec::new();
        let mut at = button.clone();
        while let Some(parent) = at.element("AXParent") {
            up.push(parent.text("AXRole"));
            if parent == window || up.len() > 8 {
                break;
            }
            at = parent;
        }
        c.check(up.last().map(String::as_str) == Some("AXWindow") && up.iter().all(|r| !r.is_empty()), || {
            format!("the button's parents' roles: {up:?}")
        });
        c.check(button.element("AXWindow").as_ref() == Some(&window), || {
            format!("the button's AXWindow: {:?}", button.get("AXWindow"))
        });
        c.check(button.element("AXTopLevelUIElement").as_ref() == Some(&window), || {
            format!("the button's AXTopLevelUIElement: {:?}", button.get("AXTopLevelUIElement"))
        });
        let field = find(&tree, |s| s.role == "AXTextField");
        // (Its label its title alone: VoiceOver says a description too.)
        c.check(
            field.as_ref().is_some_and(|(_, s)| s.value == "merhaba" && s.title == "Ad" && s.description.is_empty()),
            || format!("the field: {:?}", field.as_ref().map(|h| &h.1)),
        );
        let switch = find(&tree, |s| s.role == "AXCheckBox");
        c.check(
            switch
                .as_ref()
                .is_some_and(|(_, s)| s.subrole == "AXSwitch" && s.description == "Bildirimler" && s.value == "0"),
            || format!("the switch: {:?}", switch.as_ref().map(|h| &h.1)),
        );
        let slider = find(&tree, |s| s.role == "AXSlider");
        c.check(
            slider.as_ref().is_some_and(|(e, s)| {
                s.description == "Ses"
                    && s.value == "5"
                    && e.text("AXMinValue") == "0"
                    && e.text("AXMaxValue") == "10"
                    && s.actions.iter().any(|a| a == "AXIncrement")
            }),
            || {
                format!(
                    "the slider: {:?} (min {:?}, max {:?})",
                    slider.as_ref().map(|h| &h.1),
                    slider.as_ref().map(|h| h.0.get("AXMinValue")),
                    slider.as_ref().map(|h| h.0.get("AXMaxValue"))
                )
            },
        );

        // Only the actions and attributes that apply (AppKit lists those of every method an element implements
        // unless it says otherwise): a button's press and menu, a slider's steps, none of a heading's or a text's;
        // none of ours expandable ("collapsed", VoiceOver says of an AXExpanded that is false).
        let actions = |s: &Seen| {
            let mut a = s.actions.clone();
            a.sort();
            a
        };
        c.check(actions(&b) == ["AXPress", "AXShowMenu"], || format!("the button's actions: {:?}", b.actions));
        if let Some((_, s)) = &slider {
            c.check(actions(s) == ["AXDecrement", "AXIncrement"], || format!("the slider's actions: {:?}", s.actions));
        }
        // (Ours: the root's group, the window's content, and what is in it.)
        let root = tree.iter().position(|(_, s)| s.depth == 1 && s.role == "AXGroup").expect("the root's group");
        let ours: Vec<&(Element, Seen)> =
            std::iter::once(&tree[root]).chain(tree[root + 1..].iter().take_while(|(_, s)| s.depth >= 2)).collect();
        for (_, s) in [&heading, &count, &Some(tree[root].clone())].into_iter().flatten() {
            c.check(s.actions.is_empty(), || format!("the actions of {} {:?}: {:?}", s.role, s.value, s.actions));
        }
        for (e, s) in &ours {
            let names = e.attribute_names();
            c.check(!names.iter().any(|n| n == "AXExpanded"), || {
                format!("{} {:?} {:?} says it can be expanded: {names:?}", s.role, s.description, s.value)
            });
        }

        // The element at the button's middle.
        let hit = application.at(bx + bw / 2.0, by + bh / 2.0);
        c.check(hit.as_ref().is_ok_and(|e| e == &button), || {
            format!("the element at the button's middle: {:?}", hit.as_ref().map(|e| seen(e, 0)))
        });

        // Pressed: the count goes up.
        let error = button.perform("AXPress");
        c.check(error == 0, || format!("AXPress on the button: {error}"));
        let counted =
            wait_for(10, || find(&tree_of(&window), |s| s.role == "AXStaticText" && s.value == "Sayaç: 1").map(|_| ()));
        c.check(counted.is_some(), || "the count after AXPress isn't 'Sayaç: 1'".into());

        // The switch pressed: on.
        if let Some((e, _)) = &switch {
            let error = e.perform("AXPress");
            c.check(error == 0, || format!("AXPress on the switch: {error}"));
            let on = wait_for(10, || (e.text("AXValue") == "1").then_some(()));
            c.check(on.is_some(), || format!("the switch's value after AXPress: {:?}", e.get("AXValue")));
        }
        // The slider stepped up (a twentieth of its range), then set.
        if let Some((e, _)) = &slider {
            let error = e.perform("AXIncrement");
            c.check(error == 0, || format!("AXIncrement on the slider: {error}"));
            let stepped = wait_for(10, || (e.text("AXValue") == "5.5").then_some(()));
            c.check(stepped.is_some(), || format!("the slider's value after AXIncrement: {:?}", e.get("AXValue")));
            c.check(e.settable("AXValue"), || "the slider's AXValue isn't settable".into());
            let error = e.set("AXValue", Set::Number(8.0));
            c.check(error == 0, || format!("the slider's AXValue set: {error}"));
            let set = wait_for(10, || (e.text("AXValue") == "8").then_some(()));
            c.check(set.is_some(), || format!("the slider's value after it was set: {:?}", e.get("AXValue")));
        }

        // The field focused: the application's focused element; its text, its selection set and read back, its
        // value set.
        if let Some((e, _)) = &field {
            c.check(e.settable("AXFocused"), || "the field's AXFocused isn't settable".into());
            let error = e.set("AXFocused", Set::Bool(true));
            c.check(error == 0, || format!("the field's AXFocused set: {error}"));
            let focused = wait_for(10, || {
                application.element("AXFocusedUIElement").filter(|f| f.text("AXRole") == "AXTextField")
            });
            c.check(focused.is_some(), || {
                format!(
                    "the application's focused element after the field's focus: {:?}",
                    application.element("AXFocusedUIElement").map(|f| seen(&f, 0))
                )
            });
            c.check(e.get("AXFocused") == Ok(V::Bool(true)), || {
                format!("the field's AXFocused: {:?}", e.get("AXFocused"))
            });
            c.check(e.get("AXNumberOfCharacters") == Ok(V::Number(7.0)), || {
                format!("the field's AXNumberOfCharacters: {:?}", e.get("AXNumberOfCharacters"))
            });
            let error = e.set("AXSelectedTextRange", Set::Range(ax::Range { location: 1, length: 3 }));
            c.check(error == 0, || format!("the field's AXSelectedTextRange set: {error}"));
            let selected = wait_for(10, || (e.text("AXSelectedText") == "erh").then_some(()));
            c.check(selected.is_some(), || {
                format!("the field's selection: {:?}, {:?}", e.get("AXSelectedTextRange"), e.get("AXSelectedText"))
            });
            let error = e.set("AXValue", Set::Text("dünya"));
            c.check(error == 0, || format!("the field's AXValue set: {error}"));
            let set = wait_for(10, || (e.text("AXValue") == "dünya").then_some(()));
            c.check(set.is_some(), || format!("the field's value after it was set: {:?}", e.get("AXValue")));

            // Tab: the focus moves on, to the switch (the next focusable).
            ax::key(pid, 48);
            let moved =
                wait_for(10, || application.element("AXFocusedUIElement").filter(|f| f.text("AXRole") == "AXCheckBox"));
            c.check(moved.is_some(), || {
                format!(
                    "the focused element after Tab: {:?}",
                    application.element("AXFocusedUIElement").map(|f| seen(&f, 0))
                )
            });
        }

        // AppKit's notifications, heard through the observer.
        if let Ok(observer) = &observer {
            Observer::pump(0.5);
            let heard = observer.heard();
            println!("notifications heard: {heard:?}");
            for name in ["AXFocusedUIElementChanged", "AXValueChanged"] {
                c.check(heard.iter().any(|h| h == name), || format!("{name} not heard (heard: {heard:?})"));
            }
        }

        // (What VoiceOver starts from: the system's focused application. Told, not checked: the runner's front
        // app may be another.)
        let front = Element::system_wide().element("AXFocusedApplication").map(|a| a.text("AXTitle"));
        println!("the system's focused application: {front:?}");
        drop(app);
        c.end("the app from another process");
    }

    // ---- VoiceOver ----------------------------------------------------------------------------------------------

    /// An AppleScript run (osascript, at most 20 s): its result, or its error.
    fn osascript(lines: &[&str]) -> Result<String, String> {
        osascript_in(&[], lines)
    }

    fn osascript_in(language: &[&str], lines: &[&str]) -> Result<String, String> {
        let mut command = Command::new("/usr/bin/osascript");
        command.args(language);
        for l in lines {
            command.args(["-e", l]);
        }
        let mut child =
            command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("osascript: {e}"))?;
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            if child.try_wait().map_err(|e| e.to_string())?.is_some() {
                break;
            }
            if Instant::now() > end {
                let _ = child.kill();
                let _ = child.wait();
                return Err("osascript: no answer within 20 s".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
        if out.status.success() { Ok(text(&out.stdout)) } else { Err(text(&out.stderr)) }
    }

    fn voiceover(command: &str) -> Result<String, String> {
        osascript(&["tell application \"VoiceOver\"", command, "end tell"])
    }

    fn voiceover_running() -> bool {
        Command::new("pgrep").args(["-x", "VoiceOver"]).stdout(Stdio::null()).status().is_ok_and(|s| s.success())
    }

    /// VoiceOver, on while this is (quit as it is dropped).
    struct VoiceOver;

    impl VoiceOver {
        /// VoiceOver started (as Command-F5 starts it: libScreenReader's `_ScreenReaderStart`, else its starter)
        /// and answering AppleScript; or why not.
        fn start() -> Result<VoiceOver, String> {
            let started = osascript_in(
                &["-l", "JavaScript"],
                &[
                    "ObjC.bindFunction('dlopen', ['void *', ['char *', 'int']]);",
                    "$.dlopen('/usr/lib/libScreenReader.dylib', 1);",
                    "ObjC.bindFunction('_ScreenReaderStart', ['void', ['int']]);",
                    "$._ScreenReaderStart(0);",
                ],
            );
            println!("VoiceOver asked to start: {started:?}");
            if wait_for(20, || voiceover_running().then_some(())).is_none() {
                let _ =
                    Command::new("/System/Library/CoreServices/VoiceOver.app/Contents/MacOS/VoiceOverStarter").status();
            }
            if wait_for(30, || voiceover_running().then_some(())).is_none() {
                return Err("VoiceOver didn't start within 50 s".into());
            }
            let on = VoiceOver;
            // (It answers AppleEvents some seconds after it starts.)
            let mut last = Err(String::new());
            let ready = wait_for(60, || {
                last = voiceover("return content of last phrase");
                match &last {
                    Ok(_) => Some(true),
                    // Not allowed (-1743), or its AppleScript control off: no use waiting.
                    Err(e) if e.contains("-1743") || e.contains("-1708") || e.contains("not allowed") => Some(false),
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(500));
                        None
                    }
                }
            });
            match ready {
                Some(true) => Ok(on),
                _ => Err(format!("VoiceOver doesn't answer AppleScript: {last:?}")),
            }
        }
    }

    impl Drop for VoiceOver {
        fn drop(&mut self) {
            let _ = voiceover("quit");
            if wait_for(10, || (!voiceover_running()).then_some(())).is_none() {
                let _ = Command::new("pkill").args(["-x", "VoiceOver"]).status();
            }
        }
    }

    /// What VoiceOver said at one step: the command, the item under its cursor, its last phrase.
    #[derive(Debug)]
    struct Said {
        command: String,
        under: String,
        phrase: String,
    }

    pub fn the_app_through_voiceover() {
        if !flag("KOMPOZ_VOICEOVER_TESTS") {
            println!("skipped: KOMPOZ_VOICEOVER_TESTS=1 runs it (VoiceOver on, driven through its AppleScript)");
            return;
        }
        let required = flag("KOMPOZ_VOICEOVER_REQUIRED");
        let dir = dir("voiceover");
        let mut app = Running::start(&dir);
        let pid = app.pid();
        // The window up (read through the Accessibility API where this process may; else a while).
        if ax::trusted() {
            let application = Element::application(pid);
            application.set_timeout(5.0);
            let up = wait_for(60, || {
                application.elements("AXWindows").into_iter().find(|w| w.text("AXTitle") == TITLE).map(|_| ())
            });
            assert!(up.is_some(), "no window titled {TITLE} within 60 s (the app ended: {:?})", app.ended());
        } else {
            std::thread::sleep(Duration::from_secs(10));
        }
        let front = format!(
            "tell application \"System Events\" to set frontmost of (first process whose unix id is {pid}) to true"
        );
        println!("the app to the front: {:?}", osascript(&[&front]));

        let vo = match VoiceOver::start() {
            Ok(vo) => vo,
            Err(why) => {
                assert!(!required, "VoiceOver: {why} (KOMPOZ_VOICEOVER_REQUIRED=1)");
                println!("skipped: VoiceOver: {why}; KOMPOZ_VOICEOVER_REQUIRED=1 fails instead");
                return;
            }
        };
        println!("the app to the front again: {:?}", osascript(&[&front]));
        std::thread::sleep(Duration::from_secs(2));

        // Its cursor over the window's items: right while it moves, into an item where it doesn't (a group: the
        // window's content), until the slider (the last) or nowhere more to go. The button's action performed as
        // the cursor is on it.
        let mut said: Vec<Said> = Vec::new();
        let under = || voiceover("return text under cursor of vo cursor").unwrap_or_else(|e| format!("<{e}>"));
        let phrase = || voiceover("return content of last phrase").unwrap_or_else(|e| format!("<{e}>"));
        said.push(Said { command: "(started)".into(), under: under(), phrase: phrase() });
        let (mut pressed, mut switched) = (false, false);
        let mut stuck = 0;
        for _ in 0..60 {
            let command = if stuck == 1 { "move into item" } else { "move right" };
            let moved = voiceover(&format!("tell vo cursor to {command}"));
            std::thread::sleep(Duration::from_millis(600));
            let now = Said {
                command: format!("{command}{}", moved.err().map(|e| format!(" <{e}>")).unwrap_or_default()),
                under: under(),
                phrase: phrase(),
            };
            println!("VoiceOver: {now:?}");
            let same = said.last().is_some_and(|l| l.under == now.under);
            stuck = if same { stuck + 1 } else { 0 };
            let on_button = now.under.contains("+1") || now.phrase.contains("+1");
            let on_switch = now.under.contains("Bildirimler") || now.phrase.contains("Bildirimler");
            let last = now.under.contains("Ses") || now.phrase.contains("Ses");
            said.push(now);
            if (on_button && !pressed) || (on_switch && !switched) {
                pressed |= on_button;
                switched |= on_switch;
                let acted = voiceover("tell vo cursor to perform action");
                std::thread::sleep(Duration::from_millis(800));
                said.push(Said { command: format!("perform action {acted:?}"), under: under(), phrase: phrase() });
            }
            if last || stuck > 1 {
                break;
            }
        }
        let _ = Command::new("screencapture").args(["-x"]).arg(dir.join("screen.png")).status();
        drop(vo);
        drop(app);

        let all: String = said.iter().map(|s| format!("{}: {:?} | {:?}\n", s.command, s.under, s.phrase)).collect();
        let _ = std::fs::write(dir.join("said.txt"), &all);
        println!("what VoiceOver said:\n{all}");
        let heard = |f: &dyn Fn(&str) -> bool| said.iter().any(|s| f(&s.under) || f(&s.phrase));
        let lower = |s: &str| s.to_lowercase();
        let mut c = Checks(Vec::new());
        c.check(heard(&|s| s.contains("Ayarlar") && lower(s).contains("heading")), || "the heading".into());
        c.check(heard(&|s| s.contains("+1") && lower(s).contains("button")), || "the button".into());
        c.check(pressed, || "the cursor never on the button".into());
        c.check(heard(&|s| s.contains("Sayaç: 1")), || "the count after the button's action ('Sayaç: 1')".into());
        c.check(heard(&|s| s.contains("merhaba")), || "the field's text".into());
        c.check(
            heard(&|s| s.contains("Bildirimler") && (lower(s).contains("switch") || lower(s).contains("off"))),
            || "the switch".into(),
        );
        c.check(switched, || "the cursor never on the switch".into());
        let word = |s: &str, w: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
        c.check(heard(&|s| s.contains("Bildirimler") && word(s, "on")), || "the switch on after its action".into());
        c.check(heard(&|s| s.contains("Ses") && lower(s).contains("slider")), || "the slider".into());
        // Nothing of ours said to be collapsed (not expandable), a field's label once.
        c.check(!heard(&|s| lower(s).contains("collapsed")), || "something said to be collapsed".into());
        c.check(!heard(&|s| s.contains("Ad Ad")), || "the field's label said twice".into());
        c.end("the app through VoiceOver");
    }
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    use kompoz_graphics::UnitExt;
    use kompoz_platform::App;
    if std::env::var_os(on_macos::CHILD).is_some() {
        return App::new(on_macos::TITLE).size(360.dp(), 520.dp()).run(on_macos::Screen);
    }
    if std::env::var_os("KOMPOZ_DISPLAY_TESTS").is_none_or(|v| v != "1") {
        println!("skipped: KOMPOZ_DISPLAY_TESTS=1 runs it");
        return std::process::ExitCode::SUCCESS;
    }
    let tests: [(&str, fn()); 2] = [
        ("the_app_from_another_process", on_macos::the_app_from_another_process),
        ("the_app_through_voiceover", on_macos::the_app_through_voiceover),
    ];
    let mut failed = 0;
    for (name, test) in tests {
        let ok = std::panic::catch_unwind(test).is_ok();
        println!("{} {name}", if ok { "ok    " } else { "FAILED" });
        failed += usize::from(!ok);
    }
    if failed == 0 { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("skipped: the macOS platform's assistive technology tests run on macOS");
}
