//! [`QrScanner`]: the camera's preview, each frame read for a QR code as it comes (off the UI thread), and the
//! camera's permission asked inside — what a pairing screen shows. Compose has no scanner of its own (apps use ML
//! Kit's, or ZXing's views); this one is KompozR's, its decoder the crate's own in pure Rust, its camera kompoz-ui's
//! [`Camera`](kompoz_ui::camera::Camera) (Camera2, AVFoundation, Media Foundation, V4L2).

use crate::decode::{QrScanResult, decode_qr_codes_luminance};
use kompoz_coroutines::{Channel, LaunchedEffect, remember_coroutine_scope, run_in_background};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{
    BlendMode, Color, CornerRadius, Dp, DrawStyle, Offset, Path, PathDirection, PathFillType, Rect, RoundRect, Stroke,
    StrokeCap, StrokeJoin,
};
use kompoz_lifecycle::{LifecycleEvent, LifecycleEventEffect, LifecycleResumeEffect};
use kompoz_material_icons_core::Icons;
use kompoz_material3::{Button, IconButton, Text, TextButton, VectorIcon};
use kompoz_runtime::{
    MutableState, kompozable, mutable_state_of, mutable_state_of_with_policy, never_equal_policy, remember,
    remember_updated_state,
};
use kompoz_ui::back::BackHandler;
use kompoz_ui::camera::{
    CameraError, CameraEvent, CameraFacing, CameraFrame, CameraPermission, CameraRequest, CameraSink, LocalCamera,
};
use kompoz_ui::draw::DrawScope;
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Modifier};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a [`QrScanner`] says, in the app's language.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct QrScannerStrings {
    /// Under the viewfinder: what to do.
    pub hint: String,
    /// Its close button (a screen reader's).
    pub close: String,
    /// While the system asks for the camera.
    pub asking: String,
    /// Why it wants the camera, after the user said no once (Android's rationale).
    pub rationale: String,
    /// Asks again.
    pub allow: String,
    pub cancel: String,
    /// After the user said no for good: only the system's settings can allow it.
    pub denied: String,
    /// Opens them.
    pub open_settings: String,
    /// There is no camera.
    pub unavailable: String,
    /// The camera couldn't start or stopped (the reason follows).
    pub failed: String,
    /// Starts it again.
    pub retry: String,
}

impl QrScannerStrings {
    pub fn english() -> QrScannerStrings {
        QrScannerStrings {
            hint: "Point the camera at a QR code".into(),
            close: "Close".into(),
            asking: "Allow the camera to scan a QR code".into(),
            rationale: "The camera is needed to scan the QR code. Nothing it sees leaves the device.".into(),
            allow: "Allow".into(),
            cancel: "Cancel".into(),
            denied: "The camera isn't allowed. Allow it in the settings to scan the QR code.".into(),
            open_settings: "Open settings".into(),
            unavailable: "There is no camera to scan with.".into(),
            failed: "The camera couldn't start".into(),
            retry: "Try again".into(),
        }
    }

    pub fn turkish() -> QrScannerStrings {
        QrScannerStrings {
            hint: "Kamerayı bir QR koda tutun".into(),
            close: "Kapat".into(),
            asking: "QR kodu taramak için kameraya izin verin".into(),
            rationale: "QR kodu taramak için kamera gerekiyor. Kameranın gördüğü hiçbir şey cihazdan çıkmaz.".into(),
            allow: "İzin ver".into(),
            cancel: "İptal".into(),
            denied: "Kameraya izin verilmedi. QR kodu taramak için ayarlardan izin verin.".into(),
            open_settings: "Ayarları aç".into(),
            unavailable: "Tarayacak bir kamera yok.".into(),
            failed: "Kamera başlatılamadı".into(),
            retry: "Yeniden dene".into(),
        }
    }

    /// The texts in the app's language ([`LocalStrings`]', read in a composition): Turkish or English.
    pub fn current() -> QrScannerStrings {
        if LocalStrings.current().language == "tr" { QrScannerStrings::turkish() } else { QrScannerStrings::english() }
    }
}

/// What the camera's thread gives the UI: the newest frame, the newest read (none: a frame without a code), errors.
#[derive(Clone, PartialEq)]
struct Feeds {
    frames: Channel<CameraFrame>,
    reads: Channel<Option<QrScanResult>>,
    errors: Channel<CameraError>,
}

/// Frames in a row without a code after which the code last read counts as gone (and is reported again when it
/// comes back).
const GONE_AFTER: u32 = 12;

/// A camera's preview that reads QR codes (KompozR's; Compose has none): the camera's frames fill it (cropped to
/// fill, turned and mirrored as the screen shows them) under a viewfinder, each read as it comes off the UI thread,
/// and `on_result` given each code read (once while it stays in view: again after it left and came back). It asks
/// for the camera's permission itself — at once if the user wasn't asked; after a no, why it wants it and a button
/// to ask again (`Cancel` beside it); after a no for good, a button to the system's settings (looked at again as the
/// app comes back) — and says when there is no camera. Its close button and the system's back call `on_cancel`.
/// The camera runs while the app is resumed and stops as it pauses or the scanner leaves.
///
/// Android: the app's manifest declares `android.permission.CAMERA` (and `android.hardware.camera` not required);
/// macOS: the app's Info.plist has `NSCameraUsageDescription`. No camera on the web and headless.
///
/// Kotlin: `QrScanner(onResult: (QrScanResult) -> Unit, onCancel: () -> Unit, modifier: Modifier = Modifier, facing: CameraFacing = CameraFacing.Back, strings: QrScannerStrings = QrScannerStrings.current())`
#[kompozable]
pub fn QrScanner(
    on_result: impl Fn(QrScanResult) + 'static,
    on_cancel: impl Fn() + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(CameraFacing::Back)] facing: CameraFacing,
    #[default(QrScannerStrings::current())] strings: QrScannerStrings,
) {
    let camera = LocalCamera.current();
    let on_result = remember_updated_state!(Rc::new(on_result) as Rc<dyn Fn(QrScanResult)>);
    let on_cancel = remember_updated_state!(Rc::new(on_cancel) as Rc<dyn Fn()>);
    let c = camera.clone();
    let permission: MutableState<CameraPermission> = remember(move || mutable_state_of(c.permission()));
    let asking: MutableState<bool> = remember(|| mutable_state_of(false));
    let error: MutableState<Option<CameraError>> = remember(|| mutable_state_of(None));
    // (a start again after an error)
    let attempt: MutableState<u32> = remember(|| mutable_state_of(0));
    let frame: MutableState<Option<CameraFrame>> =
        remember(|| mutable_state_of_with_policy(None, never_equal_policy()));
    let feeds =
        remember(|| Feeds { frames: Channel::conflated(), reads: Channel::conflated(), errors: Channel::conflated() });
    let scope = remember_coroutine_scope();

    // Asks the system (its dialog) for the camera.
    let ask: Rc<dyn Fn()> = {
        let (camera, permission, asking) = (camera.clone(), permission.clone(), asking.clone());
        Rc::new(move || {
            if asking.get() {
                return;
            }
            asking.set(true);
            let (camera, permission, asking) = (camera.clone(), permission.clone(), asking.clone());
            scope.launch(async move {
                let answer = camera.request_permission().await;
                asking.set(false);
                permission.set(answer);
            });
        })
    };
    {
        let (ask, permission) = (ask.clone(), permission.clone());
        LaunchedEffect((), async move {
            if permission.get() == CameraPermission::NotDetermined {
                ask();
            }
        });
    }

    // Whether the camera refused to start for want of permission where the platform said yes beforehand (Windows'
    // privacy setting, a device file's): as a no for good until the app resumes (back from the settings, maybe).
    let refused: MutableState<bool> = remember(|| mutable_state_of(false));
    {
        let refused = refused.clone();
        LifecycleEventEffect(LifecycleEvent::OnResume, on_event = move || refused.set(false));
    }

    // The camera, while the app is resumed and it may be used; the permission looked at again each time the app
    // resumes (it may have been changed in the settings meanwhile).
    {
        let (camera, permission, error, feeds, refused) =
            (camera.clone(), permission.clone(), error.clone(), feeds.clone(), refused.clone());
        let granted = permission.get().is_granted() && !refused.get();
        LifecycleResumeEffect(
            (granted, facing, attempt.get()),
            effects = move |scope| {
                let now = camera.permission();
                if now != permission.get()
                    && !(now == CameraPermission::NotDetermined && !permission.get().is_granted())
                {
                    permission.set(now);
                }
                let session = if granted && now.is_granted() {
                    error.set(None);
                    match camera.start(&CameraRequest { facing, ..CameraRequest::default() }, sink(&feeds)) {
                        Ok(session) => Some(Rc::<dyn kompoz_ui::camera::CameraSession>::from(session)),
                        Err(CameraError::PermissionDenied) => {
                            refused.set(true);
                            None
                        }
                        Err(e) => {
                            error.set(Some(e));
                            None
                        }
                    }
                } else {
                    None
                };
                scope.on_pause_or_dispose(move |_| drop(session))
            },
        );
    }

    // What the camera's thread gives.
    {
        let (feeds, frame) = (feeds.clone(), frame.clone());
        LaunchedEffect(feeds.frames.clone(), async move {
            while let Some(f) = feeds.frames.receive().await {
                frame.set(Some(f));
            }
        });
    }
    {
        let feeds = feeds.clone();
        LaunchedEffect(feeds.reads.clone(), async move {
            let (mut last, mut misses) = (None::<String>, 0u32);
            while let Some(read) = feeds.reads.receive().await {
                match read {
                    Some(r) => {
                        misses = 0;
                        if last.as_deref() != Some(r.text.as_str()) {
                            last = Some(r.text.clone());
                            (on_result.get())(r);
                        }
                    }
                    None => {
                        misses += 1;
                        if misses >= GONE_AFTER {
                            last = None;
                        }
                    }
                }
            }
        });
    }
    {
        let (feeds, error, permission, camera, refused) =
            (feeds.clone(), error.clone(), permission.clone(), camera.clone(), refused.clone());
        LaunchedEffect(feeds.errors.clone(), async move {
            while let Some(e) = feeds.errors.receive().await {
                if e == CameraError::PermissionDenied {
                    let now = camera.permission();
                    if now.is_granted() {
                        refused.set(true);
                    } else {
                        permission.set(now);
                    }
                } else {
                    error.set(Some(e));
                }
            }
        });
    }

    let cancel = {
        let on_cancel = on_cancel.clone();
        move || (on_cancel.get())()
    };
    BackHandler(on_back = cancel.clone());

    let p = if refused.get() { CameraPermission::DeniedPermanently } else { permission.get() };
    let failed = error.get();
    Box(
        modifier = modifier.background(Color::Black).clip_to_bounds(),
        content = move || {
            if p.is_granted() {
                let frame = frame.clone();
                Canvas(
                    Modifier.fill_max_size(),
                    on_draw = move |s| {
                        if let Some(f) = frame.get() {
                            draw_frame(s, &f);
                        }
                        draw_viewfinder(s);
                    },
                );
            }
            let white = Color::White;
            let message = |text: String| {
                Text(text, color = white, text_align = Some(kompoz_text::TextAlign::Center));
            };
            Column(
                modifier = Modifier.fill_max_size().safe_drawing_padding().padding(Dp(24.0)),
                vertical_arrangement = Arrangement::Center,
                horizontal_alignment = Alignment::CenterHorizontally,
                content = || match (p, failed.clone()) {
                    (CameraPermission::Granted, None) => {}
                    (CameraPermission::Granted, Some(e)) => {
                        message(format!("{}: {e}", strings.failed));
                        Spacer(Modifier.height(Dp(16.0)));
                        let attempt = attempt.clone();
                        Button(move || attempt.set(attempt.get() + 1), content = || Text(strings.retry.clone()));
                    }
                    (CameraPermission::NotDetermined, _) => message(strings.asking.clone()),
                    (CameraPermission::Denied, _) => {
                        message(strings.rationale.clone());
                        Spacer(Modifier.height(Dp(16.0)));
                        Row(
                            horizontal_arrangement = Arrangement::spaced_by(Dp(8.0)),
                            content = || {
                                let cancel = cancel.clone();
                                TextButton(cancel, content = || Text(strings.cancel.clone(), color = white));
                                let ask = ask.clone();
                                Button(move || ask(), content = || Text(strings.allow.clone()));
                            },
                        );
                    }
                    (CameraPermission::DeniedPermanently, _) => {
                        message(strings.denied.clone());
                        Spacer(Modifier.height(Dp(16.0)));
                        Row(
                            horizontal_arrangement = Arrangement::spaced_by(Dp(8.0)),
                            content = || {
                                let cancel = cancel.clone();
                                TextButton(cancel, content = || Text(strings.cancel.clone(), color = white));
                                let camera = camera.clone();
                                Button(
                                    move || {
                                        camera.open_settings();
                                    },
                                    content = || Text(strings.open_settings.clone()),
                                );
                            },
                        );
                    }
                    (CameraPermission::Unavailable, _) => message(strings.unavailable.clone()),
                },
            );
            if p.is_granted() && failed.is_none() {
                Box(
                    modifier = Modifier.align(Alignment::BottomCenter).safe_drawing_padding().padding(Dp(32.0)),
                    content = || message(strings.hint.clone()),
                );
            }
            let close = strings.close.clone();
            IconButton(
                cancel.clone(),
                modifier = Modifier.align(Alignment::TopStart).safe_drawing_padding().padding(Dp(8.0)),
                content = move || VectorIcon(Icons::Filled::Close(), Some(close.clone()), tint = white),
            );
        },
    );
}

/// Where the camera's events go (its thread): each frame to the preview, and read off the UI thread unless the
/// frame before still is (frames come faster than they read: the newest is read next).
fn sink(feeds: &Feeds) -> CameraSink {
    let feeds = feeds.clone();
    let reading = Arc::new(AtomicBool::new(false));
    Arc::new(move |event| match event {
        CameraEvent::Frame(f) => {
            if !reading.swap(true, Ordering::AcqRel) {
                let (reads, reading) = (feeds.reads.clone(), reading.clone());
                let (w, h, luminance) = (f.width.max(0) as usize, f.height.max(0) as usize, f.luminance.clone());
                run_in_background(move || {
                    let read = decode_qr_codes_luminance(w, h, w, &luminance).into_iter().next();
                    let _ = reads.try_send(read);
                    reading.store(false, Ordering::Release);
                });
            }
            let _ = feeds.frames.try_send(f);
        }
        CameraEvent::Error(e) => {
            let _ = feeds.errors.try_send(e);
        }
    })
}

/// The frame filling the scope (cropped), turned and mirrored as the screen shows it.
fn draw_frame(s: &mut DrawScope, f: &CameraFrame) {
    let Some(image) = &f.image else { return };
    let size = s.size();
    let (w, h) = (image.width() as f32, image.height() as f32);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let turned = f.rotation_degrees.rem_euclid(180) == 90;
    let (shown_w, shown_h) = if turned { (h, w) } else { (w, h) };
    let scale = (size.width / shown_w).max(size.height / shown_h);
    let mirror = if f.mirrored { -1.0 } else { 1.0 };
    let rotation = f.rotation_degrees as f32;
    s.translate_with(size.width / 2.0, size.height / 2.0, |s| {
        s.scale_with(mirror * scale, scale, Offset::Zero, |s| {
            s.rotate_with(rotation, Offset::Zero, |s| {
                s.draw_image_with(
                    image,
                    Offset::new(-w / 2.0, -h / 2.0),
                    1.0,
                    DrawStyle::Fill,
                    None,
                    BlendMode::SrcOver,
                );
            });
        });
    });
}

/// A square in the middle with rounded corners marked, the rest dimmed.
fn draw_viewfinder(s: &mut DrawScope) {
    let size = s.size();
    let side = size.width.min(size.height) * 0.65;
    let density = s.density().density;
    let (left, top) = ((size.width - side) / 2.0, (size.height - side) / 2.0);
    let window = Rect::new(left, top, left + side, top + side);
    let radius = 16.0 * density;
    let mut dim = Path::new();
    dim.fill_type = PathFillType::EvenOdd;
    dim.add_rect(Rect::new(0.0, 0.0, size.width, size.height), PathDirection::CounterClockwise);
    dim.add_round_rect(
        &RoundRect::from_rect_radius(window, CornerRadius::new(radius, radius)),
        PathDirection::CounterClockwise,
    );
    s.draw_path_with(&dim, Color::from_argb(0x8000_0000), 1.0, DrawStyle::Fill, None, BlendMode::SrcOver);
    let arm = side * 0.16;
    let mut corners = Path::new();
    for (x, y, dx, dy) in [
        (window.left, window.top, 1.0, 1.0),
        (window.right, window.top, -1.0, 1.0),
        (window.right, window.bottom, -1.0, -1.0),
        (window.left, window.bottom, 1.0, -1.0),
    ] {
        corners.move_to(x, y + dy * arm);
        corners.line_to(x, y + dy * radius);
        corners.quadratic_to(x, y, x + dx * radius, y);
        corners.line_to(x + dx * arm, y);
    }
    let stroke = Stroke::new(4.0 * density, 4.0, StrokeCap::Round, StrokeJoin::Round, None);
    s.draw_path_with(&corners, Color::White, 1.0, DrawStyle::Stroke(stroke), None, BlendMode::SrcOver);
}
