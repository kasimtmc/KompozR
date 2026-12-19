//! The system's media controls on Windows (kompoz-media-control's backend; Nucleus's
//! nucleus_media_control_windows.cpp): System Media Transport Controls — the volume flyout's media panel, the lock
//! screen, media keys — through the `windows` crate's WinRT bindings. SMTC belongs to a window: a hidden top-level
//! window of its own on a thread of its own (STA, its messages pumped) is the one it is got for
//! (`ISystemMediaTransportControlsInterop::GetForWindow`), as Nucleus does, so that the controls don't depend on the
//! app's windows (none yet, several, an `application { }` with trays only).
//!
//! The media panel names the app by its AppUserModelID (the app's id, which the platform gives the process as it
//! starts) through a Start Menu shortcut carrying it: a classic installer's shortcut (NSIS's, an MSI's) gets it
//! patched in here, as Nucleus does; a packaged app (MSIX) has its package's identity instead.
//!
//! A local cover (a `file:` URI or a bare path) is opened as a `StorageFile` (`RandomAccessStreamReference`'s
//! `CreateFromUri` only resolves ms-appx, ms-appdata and http(s): a file URI's reference never opens, and the
//! panel's thumbnail stays blank), waited for 2 s at most so that a wedged network share can't hold the caller; a
//! remote one by its URI.

#![allow(unsafe_code)]

use crate::{EventSink, MediaControlBackend, MediaControlEvent, MediaMetadata, MediaPlaybackStatus};
use ::windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use ::windows::Media::{
    MediaPlaybackStatus as SmtcStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
    SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs, SystemMediaTransportControlsTimelineProperties,
};
use ::windows::Storage::StorageFile;
use ::windows::Storage::Streams::RandomAccessStreamReference;
use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use ::windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use ::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoIncrementMTAUsage, CoTaskMemAlloc, IPersistFile, STGM_READWRITE,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::Variant::VT_LPWSTR;
use ::windows::Win32::System::WinRT::{ISystemMediaTransportControlsInterop, RO_INIT_SINGLETHREADED, RoInitialize};
use ::windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use ::windows::Win32::UI::Shell::{CSIDL_COMMON_STARTMENU, CSIDL_STARTMENU, IShellLinkW, SHGetFolderPathW, ShellLink};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassExW, TranslateMessage,
    WINDOW_EX_STYLE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};
use ::windows::core::{BSTR, HSTRING, PCWSTR, PWSTR, w};
use kompoz_platform_sys::system::log;
use kompoz_platform_sys::windows::sys::wide;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// 100 ns ticks (WinRT's TimeSpan) per millisecond.
const TICKS_PER_MS: i64 = 10_000;
/// What fast forward and rewind seek by.
const SEEK_STEP_MS: i64 = 10_000;
/// How long a local cover may take to open.
const COVER_DEADLINE: Duration = Duration::from_secs(2);

/// SMTC of the app's hidden window, and what it was told.
struct Controls {
    smtc: SystemMediaTransportControls,
    timeline: SystemMediaTransportControlsTimelineProperties,
    /// The handlers' registrations while listening.
    tokens: Option<(i64, i64)>,
}

#[derive(Default)]
struct State {
    controls: Option<Controls>,
    /// The process joined the multithreaded apartment for good (its calls from any thread).
    mta: bool,
}

/// The app's System Media Transport Controls (kompoz-media-control's backend on Windows).
pub struct Smtc {
    state: Mutex<State>,
    /// Where the controls' commands go (the handlers read it: any thread).
    sink: Arc<Mutex<Option<EventSink>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The hidden window SMTC is got for: made once, on a thread of its own that pumps its messages for the process's
/// life (SMTC posts to its owner's thread).
fn bridge_window() -> Option<HWND> {
    static WINDOW: OnceLock<Option<isize>> = OnceLock::new();
    let hwnd = *WINDOW.get_or_init(|| {
        let (sent, made) = std::sync::mpsc::channel::<Option<isize>>();
        let spawned = std::thread::Builder::new().name("kompoz-smtc".into()).spawn(move || {
            // SAFETY: this thread's own apartment (single-threaded: its window's messages dispatch SMTC's), a class
            // of a static name and procedure, a window of it; the message loop runs until the process ends.
            unsafe {
                let _ = RoInitialize(RO_INIT_SINGLETHREADED);
                let instance = GetModuleHandleW(None).unwrap_or_default();
                let class = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(bridge_procedure),
                    hInstance: instance.into(),
                    lpszClassName: w!("KompozMediaControlBridge"),
                    ..Default::default()
                };
                RegisterClassExW(&class);
                let hwnd = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("KompozMediaControlBridge"),
                    w!("KompozMediaControlBridge"),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                );
                let _ = sent.send(hwnd.ok().map(|h| h.0 as isize));
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        });
        if spawned.is_err() {
            return None;
        }
        made.recv_timeout(Duration::from_secs(5)).ok().flatten()
    });
    hwnd.map(|h| HWND(h as *mut _))
}

unsafe extern "system" fn bridge_procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the window's own message, passed on as it came.
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

/// Whether this Windows has System Media Transport Controls (wine has the interop's factory but not the classes).
fn smtc_available() -> bool {
    ::windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>().is_ok()
        && SystemMediaTransportControlsTimelineProperties::new().is_ok()
}

impl Smtc {
    pub fn new() -> Smtc {
        Smtc { state: Mutex::new(State::default()), sink: Arc::new(Mutex::new(None)) }
    }

    /// SMTC got for the bridge window and set up (once): every button the player has enabled, its type music.
    fn controls<'a>(&self, state: &'a mut State) -> ::windows::core::Result<&'a mut Controls> {
        if !state.mta {
            // A process-wide MTA kept alive rather than the caller's thread joined to it: the caller may be the
            // UI thread, an STA (OLE's drag and drop) that must stay one.
            // SAFETY: a plain call; its cookie is kept for the process's life (never decremented).
            unsafe { CoIncrementMTAUsage()? };
            state.mta = true;
        }
        if state.controls.is_none() {
            let hwnd = bridge_window().ok_or_else(::windows::core::Error::from_thread)?;
            let interop =
                ::windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
            // SAFETY: a live window of this process's.
            let smtc: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };
            let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
            smtc.SetIsEnabled(true)?;
            smtc.SetIsPlayEnabled(true)?;
            smtc.SetIsPauseEnabled(true)?;
            smtc.SetIsStopEnabled(true)?;
            smtc.SetIsNextEnabled(true)?;
            smtc.SetIsPreviousEnabled(true)?;
            smtc.SetIsFastForwardEnabled(true)?;
            smtc.SetIsRewindEnabled(true)?;
            smtc.DisplayUpdater()?.SetType(MediaPlaybackType::Music)?;
            state.controls = Some(Controls { smtc, timeline, tokens: None });
        }
        Ok(state.controls.as_mut().expect("made above"))
    }

    fn set_metadata_now(&self, metadata: &MediaMetadata) -> ::windows::core::Result<()> {
        let mut state = lock(&self.state);
        let controls = self.controls(&mut state)?;
        let updater = controls.smtc.DisplayUpdater()?;
        let music = updater.MusicProperties()?;
        let text = |s: &Option<String>| s.as_deref().filter(|s| !s.is_empty()).map(HSTRING::from);
        if let Some(title) = text(&metadata.title) {
            music.SetTitle(&title)?;
        }
        if let Some(artist) = text(&metadata.artist) {
            music.SetArtist(&artist)?;
        }
        if let Some(album) = text(&metadata.album) {
            music.SetAlbumTitle(&album)?;
        }
        if let Some(cover) = metadata.cover_url.as_deref().filter(|c| !c.is_empty())
            && let Some(stream) = cover_stream(cover)
        {
            updater.SetThumbnail(&stream)?;
        }
        let zero = TimeSpan { Duration: 0 };
        let end = TimeSpan { Duration: metadata.duration.unwrap_or(0).max(0) * TICKS_PER_MS };
        let timeline = &controls.timeline;
        timeline.SetStartTime(zero)?;
        timeline.SetMinSeekTime(zero)?;
        timeline.SetEndTime(end)?;
        timeline.SetMaxSeekTime(end)?;
        controls.smtc.UpdateTimelineProperties(timeline)?;
        updater.Update()
    }

    fn set_playback_state_now(
        &self,
        status: MediaPlaybackStatus,
        position_ms: Option<i64>,
    ) -> ::windows::core::Result<()> {
        let mut state = lock(&self.state);
        let controls = self.controls(&mut state)?;
        controls.smtc.SetPlaybackStatus(match status {
            MediaPlaybackStatus::PLAYING => SmtcStatus::Playing,
            MediaPlaybackStatus::PAUSED => SmtcStatus::Paused,
            MediaPlaybackStatus::STOPPED => SmtcStatus::Stopped,
        })?;
        controls.timeline.SetPosition(TimeSpan { Duration: position_ms.unwrap_or(0).max(0) * TICKS_PER_MS })?;
        controls.smtc.UpdateTimelineProperties(&controls.timeline)
    }

    fn listen(&self) -> ::windows::core::Result<()> {
        let mut state = lock(&self.state);
        let controls = self.controls(&mut state)?;
        if controls.tokens.is_some() {
            return Ok(());
        }
        let sink = self.sink.clone();
        let tell = move |event: MediaControlEvent| {
            if let Some(sink) = lock(&sink).clone() {
                sink(event);
            }
        };
        let buttons = tell.clone();
        let pressed = TypedEventHandler::<
            SystemMediaTransportControls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(move |_, args| {
            let Some(args) = args.as_ref() else { return Ok(()) };
            let event = match args.Button()? {
                SystemMediaTransportControlsButton::Play => MediaControlEvent::Play,
                SystemMediaTransportControlsButton::Pause => MediaControlEvent::Pause,
                SystemMediaTransportControlsButton::Stop => MediaControlEvent::Stop,
                SystemMediaTransportControlsButton::Next => MediaControlEvent::Next,
                SystemMediaTransportControlsButton::Previous => MediaControlEvent::Previous,
                SystemMediaTransportControlsButton::FastForward => {
                    MediaControlEvent::SeekBy { offset_ms: SEEK_STEP_MS }
                }
                SystemMediaTransportControlsButton::Rewind => MediaControlEvent::SeekBy { offset_ms: -SEEK_STEP_MS },
                _ => return Ok(()),
            };
            buttons(event);
            Ok(())
        });
        let button_token = controls.smtc.ButtonPressed(&pressed)?;
        let position = TypedEventHandler::<SystemMediaTransportControls, PlaybackPositionChangeRequestedEventArgs>::new(
            move |_, args| {
                if let Some(args) = args.as_ref() {
                    let at = args.RequestedPlaybackPosition()?;
                    tell(MediaControlEvent::SetPosition { position_ms: at.Duration / TICKS_PER_MS });
                }
                Ok(())
            },
        );
        let position_token = match controls.smtc.PlaybackPositionChangeRequested(&position) {
            Ok(token) => token,
            Err(e) => {
                let _ = controls.smtc.RemoveButtonPressed(button_token);
                return Err(e);
            }
        };
        controls.tokens = Some((button_token, position_token));
        Ok(())
    }
}

impl Default for Smtc {
    fn default() -> Self {
        Smtc::new()
    }
}

impl MediaControlBackend for Smtc {
    fn configure(&self, _bus_name: &str, display_name: &str) {
        // (the identity is the app's AppUserModelID — its id, which the platform gave the process — or a package's)
        let packaged = is_packaged();
        let aumid = kompoz_platform_sys::system::app_id();
        if !packaged {
            if let Err(e) = kompoz_platform_sys::windows::sys::set_app_user_model_id(&aumid) {
                log(&format!("kompoz: SMTC: the AppUserModelID {aumid}: {e}"));
            }
            if !display_name.is_empty() {
                patch_start_menu_shortcut(display_name, &aumid);
            }
        }
        let mut state = lock(&self.state);
        if let Err(e) = self.controls(&mut state) {
            log(&format!("kompoz: SMTC unavailable: {e}"));
        }
    }

    fn set_metadata(&self, metadata: &MediaMetadata) {
        if let Err(e) = self.set_metadata_now(metadata) {
            log(&format!("kompoz: SMTC metadata: {e}"));
        }
    }

    fn set_playback_state(&self, status: MediaPlaybackStatus, position_ms: Option<i64>) {
        if let Err(e) = self.set_playback_state_now(status, position_ms) {
            log(&format!("kompoz: SMTC playback state: {e}"));
        }
    }

    fn set_volume(&self, _volume: f64) {
        // (SMTC has no app's volume)
    }

    fn start(&self, events: EventSink) -> bool {
        *lock(&self.sink) = Some(events);
        match self.listen() {
            Ok(()) => true,
            Err(e) => {
                log(&format!("kompoz: SMTC: {e}"));
                false
            }
        }
    }

    fn stop(&self) {
        let mut state = lock(&self.state);
        if let Some(controls) = state.controls.as_mut()
            && let Some((button, position)) = controls.tokens.take()
        {
            let _ = controls.smtc.RemoveButtonPressed(button);
            let _ = controls.smtc.RemovePlaybackPositionChangeRequested(position);
        }
        drop(state);
        *lock(&self.sink) = None;
    }
}

/// Whether the app runs from a package (MSIX: its manifest is its identity).
fn is_packaged() -> bool {
    let mut length = 0u32;
    // SAFETY: the length asked for only (no buffer): APPMODEL_ERROR_NO_PACKAGE (15700) when not packaged.
    let error = unsafe { ::windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName(&mut length, None) };
    error.0 != 15700
}

/// The Win32 path of a local cover: a `file:` URI's (percent-escapes decoded as UTF-8, its separators turned; a
/// host's as a UNC path `\\host\share`), or a bare path as it is; none for a remote one. Decoded here rather than by
/// `PathCreateFromUrlW`, which takes the escapes as the ANSI code page's bytes unless told otherwise (Windows 8's
/// `URL_UNESCAPE_AS_UTF8`, which older shlwapis and wine ignore).
pub fn local_cover_path(cover: &str) -> Option<String> {
    if let Some(rest) = cover.strip_prefix("file:") {
        let rest = rest.split(['?', '#']).next().unwrap_or("");
        let bytes = rest.as_bytes();
        let mut decoded = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            match (bytes[i], bytes.get(i + 1).copied().and_then(hex), bytes.get(i + 2).copied().and_then(hex)) {
                (b'%', Some(h), Some(l)) => {
                    decoded.push((h * 16 + l) as u8);
                    i += 3;
                }
                (b, _, _) => {
                    decoded.push(b);
                    i += 1;
                }
            }
        }
        let text = String::from_utf8(decoded).ok()?;
        let path = match text.strip_prefix("//") {
            // (file:///C:/a: no host; file://localhost/C:/a: this machine's)
            Some(after) => match after.split_once('/') {
                Some(("" | "localhost", local)) => local.to_string(),
                Some((host, share)) => format!("//{host}/{share}"),
                None => return None,
            },
            // (file:/C:/a, file:C:/a)
            None => text.trim_start_matches('/').to_string(),
        };
        let path = path.replace('/', "\\");
        return (!path.is_empty()).then_some(path);
    }
    if cover.contains("://") {
        return None;
    }
    Some(cover.to_string())
}

/// The cover's stream reference: a local file's (opened, waited for), else the URI's.
fn cover_stream(cover: &str) -> Option<RandomAccessStreamReference> {
    match local_cover_path(cover) {
        Some(path) => {
            let operation = StorageFile::GetFileFromPathAsync(&HSTRING::from(path)).ok()?;
            let deadline = Instant::now() + COVER_DEADLINE;
            // (Started 0, Completed 1, Canceled 2, Error 3)
            loop {
                match operation.Status().ok()?.0 {
                    0 if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                    1 => break,
                    _ => {
                        let _ = operation.Cancel();
                        return None;
                    }
                }
            }
            // (a cover deleted or being rewritten fails here: the previous thumbnail stays rather than a broken one)
            let file = operation.GetResults().ok()?;
            RandomAccessStreamReference::CreateFromFile(&file).ok()
        }
        None => {
            let uri = Uri::CreateUri(&HSTRING::from(cover)).ok()?;
            RandomAccessStreamReference::CreateFromUri(&uri).ok()
        }
    }
}

/// The app's Start Menu shortcut (`Programs\<name>.lnk`, the user's, else everyone's) given its AppUserModelID, so
/// that SMTC finds the app's icon and name by it; nothing where there is none.
fn patch_start_menu_shortcut(app_name: &str, aumid: &str) {
    if app_name.is_empty() || aumid.is_empty() {
        return;
    }
    for csidl in [CSIDL_STARTMENU, CSIDL_COMMON_STARTMENU] {
        let mut root = [0u16; 260];
        // SAFETY: a MAX_PATH buffer, as the call asks.
        if unsafe { SHGetFolderPathW(None, csidl as i32, None, 0, &mut root) }.is_err() {
            continue;
        }
        let end = root.iter().position(|&c| c == 0).unwrap_or(0);
        let path = format!("{}\\Programs\\{app_name}.lnk", String::from_utf16_lossy(&root[..end]));
        if std::path::Path::new(&path).exists() {
            if let Err(e) = write_aumid(&path, aumid) {
                log(&format!("kompoz: SMTC: the shortcut {path}: {e}"));
            }
            return;
        }
    }
}

/// `aumid` written into the shortcut at `path` (`System.AppUserModel.ID`), unless it has it already.
fn write_aumid(path: &str, aumid: &str) -> ::windows::core::Result<()> {
    let path = wide(path);
    // SAFETY: COM objects of this thread's (the caller's apartment, or the MTA), a NUL-terminated path; the
    // PROPVARIANTs are cleared after use, the string one owning a CoTaskMemAlloc copy its clear frees.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = ::windows::core::Interface::cast(&link)?;
        file.Load(PCWSTR(path.as_ptr()), STGM_READWRITE)?;
        let store: IPropertyStore = ::windows::core::Interface::cast(&link)?;
        let mut existing = store.GetValue(&PKEY_AppUserModel_ID)?;
        let same = BSTR::try_from(&existing).is_ok_and(|b| b == aumid);
        let _ = PropVariantClear(&mut existing);
        if same {
            return Ok(());
        }
        let text: Vec<u16> = aumid.encode_utf16().chain(std::iter::once(0)).collect();
        let copy = CoTaskMemAlloc(text.len() * 2) as *mut u16;
        if copy.is_null() {
            return Err(::windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(text.as_ptr(), copy, text.len());
        let mut value = PROPVARIANT::default();
        (*value.Anonymous.Anonymous).vt = VT_LPWSTR;
        (*value.Anonymous.Anonymous).Anonymous.pwszVal = PWSTR(copy);
        let set = store.SetValue(&PKEY_AppUserModel_ID, &value);
        let _ = PropVariantClear(&mut value);
        set?;
        store.Commit()?;
        file.Save(PCWSTR(path.as_ptr()), true)
    }
}

/// The app's System Media Transport Controls as its media controls (the platform as it starts), where Windows has
/// them.
pub fn install_media_control() {
    static SMTC: OnceLock<Option<Arc<Smtc>>> = OnceLock::new();
    let smtc = SMTC.get_or_init(|| smtc_available().then(|| Arc::new(Smtc::new()))).clone();
    match smtc {
        Some(smtc) => crate::set_media_control_backend(Some(smtc)),
        None => log("kompoz: no System Media Transport Controls here: the system's media controls are off"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_covers_are_paths() {
        assert_eq!(local_cover_path("C:\\Music\\cover.jpg").as_deref(), Some("C:\\Music\\cover.jpg"));
        assert_eq!(local_cover_path("https://example.org/cover.jpg"), None);
        assert_eq!(local_cover_path("file:///C:/M%C3%BCzik/kapak%201.png").as_deref(), Some("C:\\Müzik\\kapak 1.png"));
        assert_eq!(local_cover_path("file://server/share/a.png").as_deref(), Some("\\\\server\\share\\a.png"));
        assert_eq!(local_cover_path("file://localhost/D:/a%20b.png").as_deref(), Some("D:\\a b.png"));
        assert_eq!(local_cover_path("file:/C:/x.png").as_deref(), Some("C:\\x.png"));
    }

    /// SMTC where Windows has it (CI's runner; wine has none: skipped there), told everything as the media
    /// session does (Nucleus's WindowsMediaControlNativeTest).
    #[test]
    fn smtc_accepts_metadata_playback_and_volume() {
        if !smtc_available() {
            assert!(
                kompoz_platform_sys::windows::sys::under_wine() || std::env::var_os("KOMPOZ_SMTC_REQUIRED").is_none()
            );
            return;
        }
        let smtc = Smtc::new();
        smtc.configure("", "KompozR SMTC test");
        smtc.set_metadata(&MediaMetadata {
            title: Some("Song".into()),
            artist: Some("A".into()),
            album: Some("B".into()),
            duration: Some(1_000),
            ..Default::default()
        });
        smtc.set_playback_state(MediaPlaybackStatus::PLAYING, Some(10));
        smtc.set_volume(0.4);
        assert!(smtc.start(Arc::new(|_| {})));
        assert!(lock(&smtc.state).controls.as_ref().is_some_and(|c| c.tokens.is_some()));
        smtc.stop();
        assert!(lock(&smtc.state).controls.as_ref().is_some_and(|c| c.tokens.is_none()));
        // (told again after stopping: still accepted)
        smtc.set_playback_state(MediaPlaybackStatus::STOPPED, None);
    }
}
