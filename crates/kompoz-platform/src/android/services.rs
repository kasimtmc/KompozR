//! The system's services as the app's side calls them and hears from them: the
//! Kotlin objects KompozActivity makes beside its view — KompozInsets (insets, the bars' icons, the
//! keyboard moved by hand), KompozBack (back's callback registered while the app takes back, the system's back when
//! it doesn't), KompozServices (haptics, URIs, the screen kept on, sensitive content, refresh rate votes, gesture
//! exclusion, the system's palettes, the animator scale), KompozClipboard, KompozDragAndDrop and KompozWindow
//! (picture-in-picture, the screen's brightness, the orientation asked for, the system bars hidden) — given to the
//! app by `nativeServices` and called on the UI thread; and their natives, which hand what they tell to the app
//! (`super::app`'s Running): the insets as they change and move, back's steps, deep links, drags over the view, the
//! wallpaper's colours and the animator scale changing, picture-in-picture entered and left and its actions
//! pressed.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::app::{Running, view_event, with_activity, with_view};
use super::clip::{Description, decode_description, encode_entry};
use super::drag::DragEvent;
use super::jni::{
    Env, Global, JNIEnv, JNINativeMethod, JObject, Local, MethodId, Vm, jboolean, jfloat, jint, jlong, jvalue, native,
};
use super::natives::{env, guard};
use super::system::{back_phase, haptic_index};
use super::{insets, log_error};
use crate::app::Event;
use kompoz_graphics::IntRect;
use kompoz_ui::clipboard::{ClipDataReader, ClipEntry, ClipItem};
use kompoz_ui::draganddrop::PlatformDragAndDrop;
use kompoz_ui::platform::HapticFeedbackType;
use std::ffi::{CStr, c_void};
use std::rc::Rc;

/// The Kotlin objects and the methods called on them.
pub(super) struct Services {
    vm: Vm,
    insets: Global,
    back: Global,
    services: Global,
    clipboard: Global,
    drag: Global,
    window: Global,
    system_bars_appearance: MethodId,
    can_control_ime: MethodId,
    ime_control_by: MethodId,
    ime_control_end: MethodId,
    back_enabled: MethodId,
    back_leave: MethodId,
    haptic: MethodId,
    open_uri: MethodId,
    user_directories: MethodId,
    keep_screen_on: MethodId,
    content_sensitive: MethodId,
    frame_rate: MethodId,
    gesture_exclusion: MethodId,
    dynamic_colors: MethodId,
    wallpaper_colors: MethodId,
    animator_scale: MethodId,
    clip_description: MethodId,
    clip_read: MethodId,
    clip_set: MethodId,
    clip_watch: MethodId,
    drag_start: MethodId,
    drag_read: MethodId,
    enter_pip: MethodId,
    set_pip: MethodId,
    max_pip_actions: MethodId,
    requested_orientation: MethodId,
    set_requested_orientation: MethodId,
    set_screen_brightness: MethodId,
    set_system_bars_hidden: MethodId,
    set_secure: MethodId,
    set_recents_screenshot: MethodId,
    set_hdr: MethodId,
    hdr_capabilities: MethodId,
    wide_color_gamut: MethodId,
}

impl Services {
    /// The objects `nativeServices` gave, their methods found (none: one isn't there; logged).
    fn new(env: &Env<'_>, objects: [JObject; 6]) -> Option<Services> {
        let [insets, back, services, clipboard, drag, window] = objects;
        let class = |object: JObject| env.class_of(object);
        let (ci, cb, cs, cc, cd) = (class(insets)?, class(back)?, class(services)?, class(clipboard)?, class(drag)?);
        let cw = class(window)?;
        let m = |class: &Local<'_>, name: &CStr, signature: &CStr| {
            let found = env.method(class, name, signature);
            if found.is_none() {
                log_error(&format!("kompoz: the method {} isn't there", name.to_string_lossy()));
            }
            found
        };
        Some(Services {
            vm: env.vm()?,
            system_bars_appearance: m(&ci, c"setSystemBarsAppearance", c"(ZZ)V")?,
            can_control_ime: m(&ci, c"canControlIme", c"()Z")?,
            ime_control_by: m(&ci, c"imeControlBy", c"(F)V")?,
            ime_control_end: m(&ci, c"imeControlEnd", c"(F)V")?,
            back_enabled: m(&cb, c"setEnabled", c"(Z)V")?,
            back_leave: m(&cb, c"leave", c"()V")?,
            haptic: m(&cs, c"haptic", c"(I)V")?,
            open_uri: m(&cs, c"openUri", c"([B)I")?,
            user_directories: m(&cs, c"userDirectories", c"()[Ljava/lang/String;")?,
            keep_screen_on: m(&cs, c"setKeepScreenOn", c"(Z)V")?,
            content_sensitive: m(&cs, c"setContentSensitive", c"(Z)V")?,
            frame_rate: m(&cs, c"setFrameRate", c"(FI)V")?,
            gesture_exclusion: m(&cs, c"setGestureExclusion", c"([I)V")?,
            dynamic_colors: m(&cs, c"dynamicColors", c"()[I")?,
            wallpaper_colors: m(&cs, c"wallpaperColors", c"()[I")?,
            animator_scale: m(&cs, c"animatorScale", c"()F")?,
            clip_description: m(&cc, c"description", c"()[B")?,
            clip_read: m(&cc, c"read", c"([BJ)[B")?,
            clip_set: m(&cc, c"set", c"([B)V")?,
            clip_watch: m(&cc, c"watch", c"(Z)V")?,
            drag_start: m(&cd, c"start", c"([B[BIIII)Z")?,
            drag_read: m(&cd, c"read", c"([B)[B")?,
            enter_pip: m(&cw, c"enterPictureInPicture", c"([B)Z")?,
            set_pip: m(&cw, c"setPictureInPictureParams", c"([B)V")?,
            max_pip_actions: m(&cw, c"maxPictureInPictureActions", c"()I")?,
            requested_orientation: m(&cw, c"requestedOrientation", c"()I")?,
            set_requested_orientation: m(&cw, c"setRequestedOrientation", c"(I)V")?,
            set_screen_brightness: m(&cw, c"setScreenBrightness", c"(F)V")?,
            set_system_bars_hidden: m(&cw, c"setSystemBarsHidden", c"(II)V")?,
            set_hdr: m(&cw, c"setHdr", c"(ZZZ)V")?,
            wide_color_gamut: m(&cw, c"wideColorGamut", c"()I")?,
            set_secure: m(&cw, c"setSecure", c"(Z)V")?,
            set_recents_screenshot: m(&cw, c"setRecentsScreenshotEnabled", c"(Z)V")?,
            hdr_capabilities: m(&cw, c"hdrCapabilities", c"()[F")?,
            window: env.new_global(window)?,
            insets: env.new_global(insets)?,
            back: env.new_global(back)?,
            services: env.new_global(services)?,
            clipboard: env.new_global(clipboard)?,
            drag: env.new_global(drag)?,
        })
    }

    /// `f` with the UI thread's env (the app calls these there).
    fn with<R>(&self, f: impl FnOnce(&Env<'static>) -> Option<R>) -> Option<R> {
        self.vm.env().and_then(|env| f(&env))
    }

    fn call(&self, object: &Global, method: MethodId, args: &[jvalue]) {
        self.with(|env| env.call_void(object.object(), method, args).then_some(()));
    }

    /// `object.method(args)`'s byte array (none: null).
    fn bytes(&self, object: &Global, method: MethodId, args: &[jvalue]) -> Option<Vec<u8>> {
        self.with(|env| env.bytes(env.call_object(object.object(), method, args)?.object()))
    }

    /// `object.method(args)`'s int array (none: null).
    fn ints(&self, object: &Global, method: MethodId) -> Option<Vec<i32>> {
        self.with(|env| Some(env.ints(env.call_object(object.object(), method, &[])?.object())))
    }

    // ---- KompozInsets ----

    pub fn system_bars_appearance(&self, light_status_bars: bool, light_navigation_bars: bool) {
        let args = [jvalue::from(light_status_bars), jvalue::from(light_navigation_bars)];
        self.call(&self.insets, self.system_bars_appearance, &args);
    }

    pub fn can_control_ime(&self) -> bool {
        self.with(|env| Some(env.call_boolean(self.insets.object(), self.can_control_ime, &[]))).unwrap_or(false)
    }

    pub fn ime_control_by(&self, px: f32) {
        self.call(&self.insets, self.ime_control_by, &[jvalue::from(px)]);
    }

    pub fn ime_control_end(&self, velocity: f32) {
        self.call(&self.insets, self.ime_control_end, &[jvalue::from(velocity)]);
    }

    // ---- KompozBack ----

    /// The app takes back now (its callback registered: Android 13+), or no longer.
    pub fn set_back_enabled(&self, enabled: bool) {
        self.call(&self.back, self.back_enabled, &[jvalue::from(enabled)]);
    }

    /// Back nothing in the app took: the system's own.
    pub fn leave(&self) {
        self.call(&self.back, self.back_leave, &[]);
    }

    // ---- KompozServices ----

    pub fn haptic(&self, kind: HapticFeedbackType) {
        self.call(&self.services, self.haptic, &[jvalue::from(haptic_index(kind))]);
    }

    /// `uri` (or a local file's path) opened by what the system has for it: KompozServices' answer (0 opened, 1
    /// nothing opens it, 2 the file isn't there, 3 failed; none: not called).
    pub fn open_uri(&self, uri: &str) -> Option<i32> {
        let opened = self.with(|env| {
            let bytes = env.new_bytes(uri.as_bytes())?;
            env.call_int(self.services.object(), self.open_uri, &[jvalue::from(bytes.object())])
        });
        if opened != Some(0) {
            super::log_line(&format!("kompoz: {uri} didn't open ({opened:?})"));
        }
        opened
    }

    /// (stage 19) The user's folders in `UserDirectory::ALL`'s order ("": none).
    pub fn user_directories(&self) -> Option<Vec<String>> {
        self.with(|env| env.strings(env.call_object(self.services.object(), self.user_directories, &[])?.object()))
    }

    pub fn keep_screen_on(&self, on: bool) {
        self.call(&self.services, self.keep_screen_on, &[jvalue::from(on)]);
    }

    pub fn content_sensitive(&self, sensitive: bool) {
        self.call(&self.services, self.content_sensitive, &[jvalue::from(sensitive)]);
    }

    /// The view's vote (Android 15): a rate, else a category (`system::category_index`'s).
    pub fn frame_rate(&self, rate: f32, category: i32) {
        self.call(&self.services, self.frame_rate, &[jvalue::from(rate), jvalue::from(category)]);
    }

    pub fn gesture_exclusion(&self, rects: &[IntRect]) {
        let ints: Vec<i32> = rects.iter().flat_map(|r| [r.left, r.top, r.right, r.bottom]).collect();
        self.with(|env| {
            let array = env.new_ints(&ints)?;
            env.call_void(self.services.object(), self.gesture_exclusion, &[jvalue::from(array.object())]).then_some(())
        });
    }

    /// Android 12's 65 system colours (none before 12).
    pub fn dynamic_colors(&self) -> Option<Vec<i32>> {
        self.ints(&self.services, self.dynamic_colors)
    }

    /// The wallpaper's three colours (none: none).
    pub fn wallpaper_colors(&self) -> Option<Vec<i32>> {
        self.ints(&self.services, self.wallpaper_colors)
    }

    /// The animator duration scale now.
    pub fn animator_scale(&self) -> f32 {
        self.with(|env| env.call_float(self.services.object(), self.animator_scale, &[])).unwrap_or(1.0)
    }

    // ---- KompozWindow ----

    /// Picture-in-picture entered with `params`: whether the system did.
    pub fn enter_picture_in_picture(&self, params: &kompoz_lifecycle::PictureInPictureParams) -> bool {
        let bytes = super::window::encode_params(params);
        self.with(|env| {
            let array = env.new_bytes(&bytes)?;
            Some(env.call_boolean(self.window.object(), self.enter_pip, &[jvalue::from(array.object())]))
        })
        .unwrap_or(false)
    }

    /// The activity's picture-in-picture parameters from now on.
    pub fn set_picture_in_picture_params(&self, params: &kompoz_lifecycle::PictureInPictureParams) {
        let bytes = super::window::encode_params(params);
        self.with(|env| {
            let array = env.new_bytes(&bytes)?;
            env.call_void(self.window.object(), self.set_pip, &[jvalue::from(array.object())]).then_some(())
        });
    }

    pub fn max_picture_in_picture_actions(&self) -> i32 {
        self.with(|env| env.call_int(self.window.object(), self.max_pip_actions, &[])).unwrap_or(0)
    }

    pub fn requested_orientation(&self) -> i32 {
        self.with(|env| env.call_int(self.window.object(), self.requested_orientation, &[]))
            .unwrap_or(kompoz_lifecycle::ActivityInfo::SCREEN_ORIENTATION_UNSPECIFIED)
    }

    /// The orientation the activity asks for (`SCREEN_ORIENTATION_UNSET`: its own).
    pub fn set_requested_orientation(&self, orientation: i32) {
        self.call(&self.window, self.set_requested_orientation, &[jvalue::from(orientation)]);
    }

    /// The window's screen brightness (0 to 1; `BRIGHTNESS_OVERRIDE_NONE`: the user's).
    pub fn set_screen_brightness(&self, brightness: f32) {
        self.call(&self.window, self.set_screen_brightness, &[jvalue::from(brightness)]);
    }

    /// (stage 17 V7) The window in HDR (its color mode HDR) or back; `extended`: its surface in extended sRGB;
    /// `wide`: in a wide gamut where not in HDR.
    pub fn set_hdr(&self, on: bool, extended: bool, wide: bool) {
        self.call(&self.window, self.set_hdr, &[jvalue::from(on), jvalue::from(extended), jvalue::from(wide)]);
    }

    /// Whether the window's screen shows a wide gamut (Configuration.isScreenWideColorGamut).
    pub fn wide_color_gamut(&self) -> bool {
        self.with(|env| env.call_int(self.window.object(), self.wide_color_gamut, &[])) == Some(1)
    }

    /// The window kept out of screenshots, recordings and the recents screen (`FLAG_SECURE`), or no longer.
    pub fn set_secure(&self, on: bool) {
        self.call(&self.window, self.set_secure, &[jvalue::from(on)]);
    }

    /// Whether the system may keep a picture of the activity for the recents screen (Android 13).
    pub fn set_recents_screenshot_enabled(&self, enabled: bool) {
        self.call(&self.window, self.set_recents_screenshot, &[jvalue::from(enabled)]);
    }

    /// (stage 17 V7) What HDR the window's display shows (Display.getHdrCapabilities): SDR's where it shows none.
    pub fn hdr_capabilities(&self) -> kompoz_ui::platform::HdrCapabilities {
        use kompoz_ui::platform::{HdrCapabilities, HdrType};
        let v = self
            .with(|env| {
                let array = env.call_object(self.window.object(), self.hdr_capabilities, &[])?;
                Some(env.floats(array.object()))
            })
            .unwrap_or_default();
        if v.len() < 5 || v[0] == 0.0 {
            super::video_layer_plan::set_display(false, 1.0);
            return HdrCapabilities::default();
        }
        // (Display.HdrCapabilities' types: 1 Dolby Vision, 2 HDR10, 3 HLG, 4 HDR10+)
        let types = v[5..]
            .iter()
            .filter_map(|&t| match t as i32 {
                1 => Some(HdrType::DolbyVision),
                2 => Some(HdrType::Hdr10),
                3 => Some(HdrType::Hlg),
                4 => Some(HdrType::Hdr10Plus),
                _ => None,
            })
            .collect::<Vec<_>>();
        let peak = if v[1] > 0.0 { v[1] } else { 1000.0 };
        // (the native video layer's frames follow the display: stage 18)
        super::video_layer_plan::set_display(true, if v[4] > 0.0 { v[4] } else { 1.0 });
        HdrCapabilities {
            supported_hdr_types: if types.is_empty() { vec![HdrType::Hdr10, HdrType::Hlg] } else { types },
            desired_max_luminance: peak,
            desired_max_average_luminance: if v[2] > 0.0 { v[2] } else { peak },
            desired_min_luminance: v[3].max(0.0),
            // (BT.2408's, always: the ratio is to the display's brightness now, not to its peak, so it doesn't tell SDR
            // white's luminance — and, told as it changes, would move the UI's white with it.)
            sdr_white_luminance: 203.0,
            hdr_sdr_ratio: v[4].max(0.0),
        }
    }

    /// The system bars hidden as `codes` say (`super::window::system_bars_codes`).
    pub fn set_system_bars_hidden(&self, (types, behavior): (i32, i32)) {
        self.call(&self.window, self.set_system_bars_hidden, &[jvalue::from(types), jvalue::from(behavior)]);
    }

    // ---- KompozClipboard ----

    /// What the clipboard holds: described now (not read: Android tells the user of a read), its items read as the
    /// app asks for a type, if it still holds the same clip then.
    pub fn clip_entry(self: &Rc<Self>) -> Option<ClipEntry> {
        let description = decode_description(&self.bytes(&self.clipboard, self.clip_description, &[])?)?;
        let reader = Rc::new(ClipboardReader { services: self.clone(), timestamp: description.timestamp });
        Some(entry(description, reader))
    }

    /// (stage 19) The time stamp of the clip the clipboard holds (`ClipDescription.getTimestamp()`; none: empty, or
    /// not readable — Android 10 and later describe it only to the app with the focus).
    pub fn clip_stamp(&self) -> Option<i64> {
        Some(decode_description(&self.bytes(&self.clipboard, self.clip_description, &[])?)?.timestamp)
    }

    /// The app's entry put on the clipboard (none: emptied).
    pub fn set_clip_entry(&self, entry: Option<&ClipEntry>) {
        let bytes = entry.map(encode_entry);
        self.with(|env| {
            let array = match &bytes {
                Some(b) => Some(env.new_bytes(b)?),
                None => None,
            };
            let argument = array.as_ref().map_or(JObject::null(), Local::object);
            env.call_void(self.clipboard.object(), self.clip_set, &[jvalue::from(argument)]).then_some(())
        });
    }

    /// (stage 19) The clipboard's changes followed (KompozClipboard's OnPrimaryClipChangedListener) or no longer.
    pub fn watch_clipboard(&self, watching: bool) {
        self.with(|env| {
            env.call_void(self.clipboard.object(), self.clip_watch, &[jvalue::from(watching)]).then_some(())
        });
    }

    // ---- KompozDragAndDrop ----

    /// A drop's entry: described by its ClipDescription, its items read from its ClipData as the app asks (until
    /// the drop is done).
    pub fn drop_entry(self: &Rc<Self>, description: Description) -> ClipEntry {
        entry(description, Rc::new(DropReader { services: self.clone() }))
    }

    /// The app's drag that left its window started as the system's, shown by its decoration (rendered by the host,
    /// where it draws offscreen) with the pointer where it is in it; whether the system took it.
    pub fn start_drag(&self, drag: &PlatformDragAndDrop) -> bool {
        let entry = encode_entry(&drag.transfer_data.clip_entry);
        let icon = drag.render_icon(1.0);
        let (width, height) = icon.as_ref().map_or((0, 0), |i| (i.width(), i.height()));
        let pixels = icon.map(|i| premultiplied(&i.pixels()));
        let (x, y) = (drag.decoration_offset.x.round() as i32, drag.decoration_offset.y.round() as i32);
        self.with(|env| {
            let entry = env.new_bytes(&entry)?;
            let pixels = match &pixels {
                Some(p) => Some(env.new_bytes(p)?),
                None => None,
            };
            let args = [
                jvalue::from(entry.object()),
                jvalue::from(pixels.as_ref().map_or(JObject::null(), Local::object)),
                jvalue::from(width),
                jvalue::from(height),
                jvalue::from(x),
                jvalue::from(y),
            ];
            Some(env.call_boolean(self.drag.object(), self.drag_start, &args))
        })
        .unwrap_or(false)
    }
}

/// An entry of another app's clip: one item of the types it is described by, read through `reader`.
fn entry(description: Description, reader: Rc<dyn ClipDataReader>) -> ClipEntry {
    let types = description.metadata.mime_types().to_vec();
    ClipEntry::with_metadata(vec![ClipItem::from_reader(types, reader)], description.metadata)
}

/// Straight RGBA premultiplied (what an Android bitmap holds).
fn premultiplied(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let a = p[3] as u32;
            let m = |c: u8| ((c as u32 * a + 127) / 255) as u8;
            [m(p[0]), m(p[1]), m(p[2]), p[3]]
        })
        .collect()
}

/// Reads the clipboard's clip as the app asks for a type, if it is still the one described.
struct ClipboardReader {
    services: Rc<Services>,
    timestamp: i64,
}

impl ClipDataReader for ClipboardReader {
    fn read(&self, mime_type: &str) -> Option<Vec<u8>> {
        let s = &self.services;
        s.with(|env| {
            let mime = env.new_bytes(mime_type.as_bytes())?;
            let args = [jvalue::from(mime.object()), jvalue::from(self.timestamp)];
            env.bytes(env.call_object(s.clipboard.object(), s.clip_read, &args)?.object())
        })
    }
}

/// Reads the drop being taken as the app asks for a type.
struct DropReader {
    services: Rc<Services>,
}

impl ClipDataReader for DropReader {
    fn read(&self, mime_type: &str) -> Option<Vec<u8>> {
        let s = &self.services;
        s.with(|env| {
            let mime = env.new_bytes(mime_type.as_bytes())?;
            env.bytes(env.call_object(s.drag.object(), s.drag_read, &[jvalue::from(mime.object())])?.object())
        })
    }
}

// ---- The natives ----

/// KompozActivity's natives of these services.
pub(super) fn activity_natives() -> Vec<JNINativeMethod> {
    vec![
        native(
            c"nativeServices",
            c"(Ldev/kompozr/KompozInsets;Ldev/kompozr/KompozBack;Ldev/kompozr/KompozServices;Ldev/kompozr/KompozClipboard;Ldev/kompozr/KompozDragAndDrop;Ldev/kompozr/KompozWindow;)V",
            native_services as *mut c_void,
        ),
        native(c"nativeDeepLink", c"([B)V", native_deep_link as *mut c_void),
        native(c"nativeNewIntent", c"([B)V", native_new_intent as *mut c_void),
    ]
}

/// The services' own classes and their natives.
pub(super) fn class_natives() -> Vec<(&'static CStr, Vec<JNINativeMethod>)> {
    vec![
        (
            c"dev/kompozr/KompozInsets",
            vec![native(c"nativeInsets", c"(Ldev/kompozr/KompozView;[I[F)V", native_insets as *mut c_void)],
        ),
        (
            c"dev/kompozr/KompozBack",
            vec![native(c"nativeBack", c"(Ldev/kompozr/KompozView;IFFFIJ)V", native_back as *mut c_void)],
        ),
        (
            c"dev/kompozr/KompozServices",
            vec![
                native(c"nativeAnimatorScale", c"(Ldev/kompozr/KompozView;F)V", native_animator_scale as *mut c_void),
                native(c"nativeWallpaperChanged", c"(Ldev/kompozr/KompozView;)V", native_wallpaper as *mut c_void),
            ],
        ),
        (
            c"dev/kompozr/KompozClipboard",
            vec![native(
                c"nativeClipboardChanged",
                c"(Landroid/content/Context;)V",
                native_clipboard_changed as *mut c_void,
            )],
        ),
        (
            c"dev/kompozr/KompozDragAndDrop",
            vec![native(c"nativeDrag", c"(Ldev/kompozr/KompozView;IFF[BZZ)Z", native_drag as *mut c_void)],
        ),
        (
            c"dev/kompozr/KompozWindow",
            vec![
                native(
                    c"nativePictureInPictureModeChanged",
                    c"(Ldev/kompozr/KompozView;Z)V",
                    native_pip_mode_changed as *mut c_void,
                ),
                native(
                    c"nativeTopResumedActivityChanged",
                    c"(Ldev/kompozr/KompozView;ZZ)V",
                    native_top_resumed as *mut c_void,
                ),
                native(
                    c"nativePictureInPictureAction",
                    c"(Ldev/kompozr/KompozView;J)V",
                    native_pip_action as *mut c_void,
                ),
                native(c"nativeHdrSdrRatio", c"(Ldev/kompozr/KompozView;)V", native_hdr_sdr_ratio as *mut c_void),
            ],
        ),
    ]
}

/// `nativeServices(insets, back, services, clipboard, dragAndDrop, window)`: the activity's service objects, for its
/// app.
#[allow(clippy::too_many_arguments)]
extern "system" fn native_services(
    raw: *mut JNIEnv,
    activity: JObject,
    insets: JObject,
    back: JObject,
    services: JObject,
    clipboard: JObject,
    drag: JObject,
    window: JObject,
) {
    guard("nativeServices", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        let Some(made) = Services::new(&env, [insets, back, services, clipboard, drag, window]) else {
            log_error("kompoz: the system's services aren't there: no insets, back, clipboard or drags");
            return;
        };
        with_activity(&env, activity, |app| app.set_services(Rc::new(made)));
    })
}

/// `nativeDeepLink(link)`: a link the app is opened with (its launch intent's, a new intent's).
extern "system" fn native_deep_link(raw: *mut JNIEnv, activity: JObject, link: JObject) {
    guard("nativeDeepLink", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        let Some(link) = env.utf8(link).filter(|l| !l.is_empty()) else { return };
        with_activity(&env, activity, |app| app.deep_link(link));
    })
}

/// (stage 19) `nativeNewIntent(link)`: a new intent (`link`: a VIEW intent's data, else null).
extern "system" fn native_new_intent(raw: *mut JNIEnv, activity: JObject, link: JObject) {
    guard("nativeNewIntent", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        let link = env.utf8(link).filter(|l| !l.is_empty());
        with_activity(&env, activity, |app| app.new_intent(link));
    })
}

/// (stage 19) `nativeClipboardChanged(activity)`: the clipboard's primary clip changed.
extern "system" fn native_clipboard_changed(raw: *mut JNIEnv, _this: JObject, activity: JObject) {
    guard("nativeClipboardChanged", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        with_activity(&env, activity, |app| app.clipboard_changed());
    })
}

/// `nativeInsets(view, ints, floats)`: the insets as they are now (`super::insets`' layout).
extern "system" fn native_insets(raw: *mut JNIEnv, _this: JObject, view: JObject, ints: JObject, floats: JObject) {
    guard("nativeInsets", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        let told = insets::system_insets(&env.ints(ints), &env.floats(floats));
        with_view(&env, view, |app| app.insets(told));
    })
}

/// `nativeBack(view, phase, x, y, progress, edge, frameTimeMillis)`: a step of back.
#[allow(clippy::too_many_arguments)]
extern "system" fn native_back(
    raw: *mut JNIEnv,
    _this: JObject,
    view: JObject,
    phase: jint,
    x: jfloat,
    y: jfloat,
    progress: jfloat,
    edge: jint,
    frame_time_millis: jlong,
) {
    guard("nativeBack", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        let Some(step) = back_phase(phase, x, y, progress, edge, frame_time_millis) else { return };
        with_view(&env, view, |app| app.back(step));
    })
}

/// `nativeAnimatorScale(view, scale)`: the animator duration scale changed.
extern "system" fn native_animator_scale(raw: *mut JNIEnv, _this: JObject, view: JObject, scale: jfloat) {
    guard("nativeAnimatorScale", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        with_view(&env, view, |app| app.animator_scale(scale));
    })
}

/// `nativeWallpaperChanged(view)`: the wallpaper's colours (and so the system's) changed.
extern "system" fn native_wallpaper(raw: *mut JNIEnv, _this: JObject, view: JObject) {
    guard("nativeWallpaperChanged", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        with_view(&env, view, Running::wallpaper_changed);
    })
}

/// `nativePictureInPictureModeChanged(view, inPictureInPicture)`: the activity entered or left picture-in-picture.
extern "system" fn native_pip_mode_changed(raw: *mut JNIEnv, _this: JObject, view: JObject, in_pip: jboolean) {
    guard("nativePictureInPictureModeChanged", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        view_event(&env, view, Event::PictureInPictureModeChanged { in_picture_in_picture: in_pip != 0 });
    })
}

/// `nativeTopResumedActivityChanged(view, topResumed, multiWindow)`: both as they are now.
extern "system" fn native_top_resumed(
    raw: *mut JNIEnv,
    _this: JObject,
    view: JObject,
    top_resumed: jboolean,
    multi_window: jboolean,
) {
    guard("nativeTopResumedActivityChanged", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        let (is_top_resumed, is_in_multi_window_mode) = (top_resumed != 0, multi_window != 0);
        view_event(&env, view, Event::TopResumedActivityChanged { is_top_resumed, is_in_multi_window_mode });
    })
}

/// `nativePictureInPictureAction(view, action)`: an action of the picture-in-picture window pressed (its id).
extern "system" fn native_pip_action(raw: *mut JNIEnv, _this: JObject, view: JObject, action: jlong) {
    guard("nativePictureInPictureAction", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        view_event(&env, view, Event::PictureInPictureAction { action: action as u64 });
    })
}

/// `nativeHdrSdrRatio(view)`: the display's HDR/SDR ratio changed (read with the metrics).
extern "system" fn native_hdr_sdr_ratio(raw: *mut JNIEnv, _this: JObject, view: JObject) {
    guard("nativeHdrSdrRatio", (), || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        view_event(&env, view, Event::MetricsChanged);
    })
}

/// `nativeDrag(view, action, x, y, description, own, result): Boolean`: a drag event over the view; for a drop,
/// whether a target took it.
#[allow(clippy::too_many_arguments)]
extern "system" fn native_drag(
    raw: *mut JNIEnv,
    _this: JObject,
    view: JObject,
    action: jint,
    x: jfloat,
    y: jfloat,
    description: JObject,
    own: jboolean,
    result: jboolean,
) -> jboolean {
    guard("nativeDrag", 0, || {
        // SAFETY: a native method's env.
        let env = unsafe { env(raw) };
        let description = env.bytes(description).and_then(|b| decode_description(&b));
        let mime_types = description.as_ref().map(|d| d.metadata.mime_types().to_vec()).unwrap_or_default();
        let event = DragEvent { action, x, y, mime_types, own: own != 0, result: result != 0 };
        with_view(&env, view, |app| app.drag(&event, description)).unwrap_or(false) as jboolean
    })
}
