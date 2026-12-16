//! QrScanner on a camera of the test's: the permission asked, the rationale and the settings, the camera started
//! while resumed, each code read once while it stays in view, cancel. One after the other on one thread, made the UI
//! thread (`harness = false`), as the UI runs.

use kompoz_graphics::colorspace::ColorSpaces;
use kompoz_graphics::{ImageBitmap, ImageBitmapConfig};
use kompoz_lifecycle::LifecycleState;
use kompoz_qr::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::camera::{
    CameraEvent, CameraFrame, CameraPermission, CameraRequest, CameraSession, CameraSink, PlatformCamera,
};
use kompoz_ui::platform::PlatformCallbacks;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Default)]
struct FakeCamera {
    permission: Cell<CameraPermission>,
    /// What the user answers when asked.
    answer: Cell<CameraPermission>,
    asked: Cell<u32>,
    settings_opened: Cell<u32>,
    sink: RefCell<Option<CameraSink>>,
    started: Cell<u32>,
    running: Rc<Cell<bool>>,
    /// Whether starting is refused (as Windows' privacy setting does, the permission said granted).
    refuse: Cell<bool>,
}

struct Session(Rc<Cell<bool>>);

impl CameraSession for Session {}

impl Drop for Session {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl PlatformCamera for FakeCamera {
    fn permission(&self) -> CameraPermission {
        self.permission.get()
    }
    fn request_permission(&self, done: Box<dyn FnOnce(CameraPermission)>) {
        self.asked.set(self.asked.get() + 1);
        self.permission.set(self.answer.get());
        done(self.answer.get());
    }
    fn open_settings(&self) -> bool {
        self.settings_opened.set(self.settings_opened.get() + 1);
        true
    }
    fn start(
        &self,
        _: &CameraRequest,
        sink: CameraSink,
    ) -> Result<Box<dyn CameraSession>, kompoz_ui::camera::CameraError> {
        if self.refuse.get() {
            return Err(kompoz_ui::camera::CameraError::PermissionDenied);
        }
        *self.sink.borrow_mut() = Some(sink);
        self.started.set(self.started.get() + 1);
        self.running.set(true);
        Ok(Box::new(Session(self.running.clone())))
    }
}

struct Platform(Rc<FakeCamera>);

impl PlatformCallbacks for Platform {
    fn camera(&self) -> Option<Rc<dyn PlatformCamera>> {
        Some(self.0.clone())
    }
}

struct Screen {
    rule: KompozTestRule,
    camera: Rc<FakeCamera>,
    results: Rc<RefCell<Vec<String>>>,
    cancels: Rc<Cell<u32>>,
}

fn screen(permission: CameraPermission, answer: CameraPermission) -> Screen {
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    let camera = Rc::new(FakeCamera::default());
    camera.permission.set(permission);
    camera.answer.set(answer);
    rule.host().set_callbacks(Rc::new(Platform(camera.clone())));
    let (results, cancels) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(0)));
    let (r, c) = (results.clone(), cancels.clone());
    rule.set_content(kompozable_lambda!(move || {
        let (r, c) = (r.clone(), c.clone());
        QrScanner(
            move |result: QrScanResult| r.borrow_mut().push(result.text),
            move || c.set(c.get() + 1),
            strings = QrScannerStrings::english(),
        );
    }));
    Screen { rule, camera, results, cancels }
}

/// A frame of `text`'s code (none: of nothing), 4 px a module on light.
fn frame(text: Option<&str>) -> CameraEvent {
    let side = 200usize;
    let mut luminance = vec![255u8; side * side];
    if let Some(text) = text {
        let code = QrCode::encode_text(text, QrErrorCorrection::M).unwrap();
        let n = code.size();
        let offset = (side - n * 4) / 2;
        for y in 0..n * 4 {
            for x in 0..n * 4 {
                if code.get(x / 4, y / 4) {
                    luminance[(offset + y) * side + offset + x] = 0;
                }
            }
        }
    }
    CameraEvent::Frame(CameraFrame {
        width: side as i32,
        height: side as i32,
        rotation_degrees: 90,
        mirrored: false,
        luminance: Arc::from(luminance),
        // (the preview drawn too)
        image: Some(ImageBitmap::new(side as i32, side as i32, ImageBitmapConfig::Argb8888, true, &ColorSpaces::Srgb)),
        timestamp_nanos: 0,
    })
}

impl Screen {
    fn send(&self, event: CameraEvent) {
        let sink = self.camera.sink.borrow().clone().expect("the camera wasn't started");
        sink(event);
        self.rule.wait_for_idle();
        // (the read comes back as the dispatcher next runs)
        self.rule.wait_for_idle();
    }
}

fn it_asks_and_reads_each_code_once_while_in_view() {
    let s = screen(CameraPermission::NotDetermined, CameraPermission::Granted);
    assert_eq!(s.camera.asked.get(), 1);
    assert!(s.camera.running.get());
    s.rule.on_node_with_text("Point the camera at a QR code").assert_exists();
    s.send(frame(Some("airlink://pair?k=42")));
    assert_eq!(*s.results.borrow(), ["airlink://pair?k=42"]);
    s.send(frame(Some("airlink://pair?k=42")));
    assert_eq!(s.results.borrow().len(), 1, "a code still in view is reported once");
    for _ in 0..12 {
        s.send(frame(None));
    }
    s.send(frame(Some("airlink://pair?k=42")));
    assert_eq!(s.results.borrow().len(), 2, "a code back in view is reported again");
    s.send(frame(Some("second")));
    assert_eq!(*s.results.borrow(), ["airlink://pair?k=42", "airlink://pair?k=42", "second"]);
}

fn the_camera_runs_while_resumed() {
    let s = screen(CameraPermission::Granted, CameraPermission::Granted);
    assert_eq!(s.camera.asked.get(), 0);
    assert!(s.camera.running.get());
    s.rule.set_lifecycle_state(LifecycleState::Started);
    s.rule.wait_for_idle();
    assert!(!s.camera.running.get());
    s.rule.set_lifecycle_state(LifecycleState::Resumed);
    s.rule.wait_for_idle();
    assert!(s.camera.running.get());
    assert_eq!(s.camera.started.get(), 2);
}

fn after_a_no_it_says_why_and_asks_again() {
    let s = screen(CameraPermission::Denied, CameraPermission::Granted);
    assert_eq!(s.camera.asked.get(), 0);
    assert!(!s.camera.running.get());
    named_args!(s.rule.on_node_with_text("The camera is needed", substring = true)).assert_exists();
    s.rule.on_node_with_text("Allow").perform_click();
    s.rule.wait_for_idle();
    assert_eq!(s.camera.asked.get(), 1);
    assert!(s.camera.running.get());
}

fn after_a_no_for_good_it_opens_the_settings_and_looks_again_on_resume() {
    let s = screen(CameraPermission::DeniedPermanently, CameraPermission::DeniedPermanently);
    s.rule.on_node_with_text("Open settings").perform_click();
    assert_eq!(s.camera.settings_opened.get(), 1);
    // (the user allows it there, and comes back)
    s.camera.permission.set(CameraPermission::Granted);
    s.rule.set_lifecycle_state(LifecycleState::Started);
    s.rule.set_lifecycle_state(LifecycleState::Resumed);
    s.rule.wait_for_idle();
    assert!(s.camera.running.get());
}

fn cancel_and_close_call_on_cancel() {
    let s = screen(CameraPermission::Denied, CameraPermission::Denied);
    s.rule.on_node_with_text("Cancel").perform_click();
    s.rule.on_node_with_content_description("Close").perform_click();
    s.rule.wait_for_idle();
    assert_eq!(s.cancels.get(), 2);
}

fn without_a_camera_it_says_so() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        QrScanner(|_: QrScanResult| {}, || {}, strings = QrScannerStrings::english());
    }));
    rule.on_node_with_text("There is no camera to scan with.").assert_exists();
}

fn a_camera_refused_at_its_start_is_a_no_for_good_until_the_app_resumes() {
    let (rule, camera) = {
        let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
        let camera = Rc::new(FakeCamera::default());
        camera.permission.set(CameraPermission::Granted);
        camera.refuse.set(true);
        rule.host().set_callbacks(Rc::new(Platform(camera.clone())));
        rule.set_content(kompozable_lambda!(|| {
            QrScanner(|_: QrScanResult| {}, || {}, strings = QrScannerStrings::english());
        }));
        (rule, camera)
    };
    rule.on_node_with_text("Open settings").perform_click();
    assert_eq!(camera.settings_opened.get(), 1);
    assert!(!camera.running.get());
    // (allowed there; the app comes back)
    camera.refuse.set(false);
    rule.set_lifecycle_state(LifecycleState::Started);
    rule.set_lifecycle_state(LifecycleState::Resumed);
    rule.wait_for_idle();
    assert!(camera.running.get());
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("it_asks_and_reads_each_code_once_while_in_view", it_asks_and_reads_each_code_once_while_in_view),
        ("the_camera_runs_while_resumed", the_camera_runs_while_resumed),
        ("after_a_no_it_says_why_and_asks_again", after_a_no_it_says_why_and_asks_again),
        (
            "after_a_no_for_good_it_opens_the_settings_and_looks_again_on_resume",
            after_a_no_for_good_it_opens_the_settings_and_looks_again_on_resume,
        ),
        ("cancel_and_close_call_on_cancel", cancel_and_close_call_on_cancel),
        ("without_a_camera_it_says_so", without_a_camera_it_says_so),
        (
            "a_camera_refused_at_its_start_is_a_no_for_good_until_the_app_resumes",
            a_camera_refused_at_its_start_is_a_no_for_good_until_the_app_resumes,
        ),
    ];
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = Vec::new();
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        if std::panic::catch_unwind(test).is_err() {
            failed.push(*name);
            println!("FAILED {name}");
        } else {
            println!("ok     {name}");
        }
    }
    println!("\n{} failed", failed.len());
    if !failed.is_empty() {
        std::process::exit(1);
    }
}
