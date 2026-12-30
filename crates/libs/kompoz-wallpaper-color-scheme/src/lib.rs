//! The wallpaper's color scheme, a KompozR library (stage 20 U2; the core's until then): the palettes Android 12 takes
//! from the wallpaper's own colors, read where the platform has a wallpaper and followed as it changes, given to every host as
//! `LocalWallpaperTonalPalette` — what Material 3's wallpaper color schemes read (kompoz-material3's
//! `wallpaper_light_color_scheme`, `wallpaper_dark_color_scheme`, `is_wallpaper_color_available`: without them the
//! system's accent's schemes, else its baseline).
//!
//! This library's own backends, set by its installer as the platform starts:
//! - Android (`android`, with the Kotlin half in this crate's `android/` Gradle module,
//!   :kompoz-wallpaper-color-scheme): `WallpaperManager`'s colors (primary, secondary, tertiary), the palettes seeded by the first colorful enough,
//!   followed by its colors-changed listener.
//! - Linux ([`linux`]): the wallpaper the desktop says (KDE Plasma's, GNOME's and the desktops' that keep its
//!   settings, Cinnamon's, MATE's, Xfce's; a picture for the dark theme where it has one), decoded small and its
//!   palette picked on a thread of its own, again when the desktop's settings files are written (inotify) and every
//!   30 seconds. On Yurt no picture is decoded: the palette is the one its Kilim (a KompozR app) works out with this
//!   library and writes for every app, in `~/.config/yurt/kilim-palet.toml` ([`linux::yurt_palette_file`],
//!   [`palette::write_palette_file`]), followed as Kilim writes it again.
//! - Windows (`windows`): the wallpaper of the monitor the app's window is on (IDesktopWallpaper), else the
//!   desktop's, else the copy Windows keeps of it; again as Windows says it changed (`WM_SETTINGCHANGE` on the
//!   platform's helper window) and every 30 seconds.
//! - None on macOS, the web and headless (there the palettes are none). See docs/limits.md.
//!
//! Whether the wallpaper's color is the desktop's own setting, for every app alike
//! ([`is_wallpaper_color_system_setting`]: Yurt's, the first such desktop) tells an app to hide its own "use the
//! wallpaper's colors" setting there; kompoz-ui's `is_dark_theme_system_setting` is the dark theme's. Where a
//! palette comes from ([`PaletteSource`]: the wallpaper, KompozR's default, a color the user picked) is
//! [`wallpaper_palette_source`], beside `LocalWallpaperTonalPalette`: the wallpaper's wherever this library takes
//! the palette of a wallpaper itself, what Kilim's file says on Yurt (whose glass is tinted only with a wallpaper's).
//!
//! `KOMPOZ_NO_WALLPAPER_COLORS` leaves the wallpaper unread (screenshots the same on every machine; the variable's
//! name is older than this library's, KompozR 0.4.0's core read it already).
//!
//! (The name: Android's `android.app.WallpaperColors`, the colors a wallpaper picture gives, is kompoz-graphics'
//! `material_color::wallpaper::WallpaperColors`, which a Kotlin file names bare as on Android; this library, what
//! finds and follows the wallpaper and gives its scheme's palettes, is `wallpaper_color_scheme`, its Linux watch
//! [`linux::WallpaperColorScheme`].)
//!
//! (stage 20 U2) A KompozR library: the umbrella `kompoz` links it (feature `wallpaper-color-scheme`,
//! `kompoz::wallpaper_color_scheme`); an app on the crates directly names it once:
//! `kompoz_platform::link_libraries!(kompoz_wallpaper_color_scheme);`. The line with the core: the core keeps `LocalWallpaperTonalPalette` and its setter
//! (`kompoz_ui::platform::set_wallpaper_tonal_palette`), what Material 3 reads, and the system's own palettes
//! (`LocalDynamicTonalPalette`: Android 12's system colors, a desktop's accent); the wallpaper, found, read and
//! followed, is this library's. Its watch runs on a host's dispatcher (started through the core's hook on the hosts'
//! lifecycle, `kompoz_ui::host::on_lifecycle_changed`), and hears the system's theme
//! (`kompoz_ui::platform::on_system_theme_changed`: a wallpaper's dark picture).

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
#[cfg(target_os = "linux")]
pub mod linux;
/// A wallpaper's palette: what Linux's and Windows' backends share (the picture read, decoded and its palette picked
/// on a thread of its own), and the palette file (Yurt's Kilim's, on every platform: its writer and reader).
pub mod palette;
pub use palette::{PaletteSource, WallpaperPalette};
mod toml;
#[cfg(windows)]
mod windows;

use kompoz_coroutines::{CoroutineScope, Dispatcher};
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_lifecycle::LifecycleState;
use kompoz_platform_sys::library::PlatformKind;
use kompoz_runtime::{MutableState, mutable_state_of};
use kompoz_ui::platform::SystemTheme;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// What a platform's backend tells as the palettes may have changed (called on any thread): the UI thread's watch
/// reads them again.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// The wallpaper's colors as a platform reads them: started with what it calls as they may have changed.
pub trait WallpaperSource {
    /// The palettes now (none: no wallpaper found, or it couldn't be read).
    fn palette(&self) -> Option<DynamicTonalPalette>;
    /// The palettes now and where they come from ([`palette`](WallpaperSource::palette)'s, the wallpaper's, unless the
    /// source says otherwise: Yurt's palette file).
    fn wallpaper_palette(&self) -> Option<WallpaperPalette> {
        self.palette().map(|palette| WallpaperPalette { palette, source: PaletteSource::Wallpaper })
    }
    /// The system's theme is dark (or not) now: a wallpaper with a picture for the dark theme reads that one.
    fn set_dark_theme(&self, dark: bool) {
        let _ = dark;
    }
}

/// What makes a platform's source: given its notify, on the UI thread.
type MakeSource = fn(Notify) -> Option<Box<dyn WallpaperSource>>;

kompoz_runtime::tls::thread_local! {
    /// The platform's source maker (its installer's: on the UI thread); none where the platform has no wallpaper.
    static SYSTEM: Cell<Option<MakeSource>> = const { Cell::new(None) };
    /// The watch running on this thread: on a host's dispatcher.
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
    /// Where the palette set on this thread comes from ([`wallpaper_palette_source`]).
    static SOURCE: MutableState<Option<PaletteSource>> = mutable_state_of(None);
}

/// The wallpaper followed: its source, and the coroutine setting the palettes as it tells (on `dispatcher`).
struct Watch {
    dispatcher: Dispatcher,
    scope: CoroutineScope,
    source: Rc<Box<dyn WallpaperSource>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.scope.cancel();
    }
}

/// The library's installer: the platform's source as a platform starts (on its UI thread), the hooks on the hosts'
/// lifecycle and the system's theme. None on macOS, the web and the headless platform.
fn start(start: &kompoz_platform_sys::library::Start) {
    let system: Option<MakeSource> = if kompoz_runtime::environment::var_os("KOMPOZ_NO_WALLPAPER_COLORS").is_some() {
        None
    } else {
        match start.platform {
            #[cfg(target_os = "linux")]
            PlatformKind::Wayland | PlatformKind::X11 => Some(linux::source),
            #[cfg(windows)]
            PlatformKind::Windows => Some(windows::source),
            #[cfg(target_os = "android")]
            PlatformKind::Android => Some(android::source),
            _ => None,
        }
    };
    SYSTEM.with(|s| s.set(system));
    WALLPAPER_COLOR_SETTING.store(wallpaper_color_setting_on(start.platform), Ordering::Relaxed);
    kompoz_ui::host::on_lifecycle_changed(lifecycle_changed);
    kompoz_ui::platform::on_system_theme_changed(theme_changed);
}

/// The platform stopping: the watch ends (its threads told to stop), the palettes none.
fn stop(_: &kompoz_platform_sys::library::Stop) {
    WATCH.with(|w| w.borrow_mut().take());
    SYSTEM.with(|s| s.set(None));
    WALLPAPER_COLOR_SETTING.store(false, Ordering::Relaxed);
    set_palette(None);
}

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-wallpaper-color-scheme")
        .on_jni_load(jni_load)
        .on_start(start)
        .on_stop(stop)
);
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(
    kompoz_platform_sys::library::Library::new("kompoz-wallpaper-color-scheme").on_start(start).on_stop(stop)
);

/// A host's lifecycle moved: the watch started on its dispatcher (the first host's that lives: the app's), or ended
/// with the host whose dispatcher it ran on (the next host's then starts it again).
fn lifecycle_changed(dispatcher: &Dispatcher, state: LifecycleState) {
    if state == LifecycleState::Destroyed {
        WATCH.with(|w| {
            let mut watch = w.borrow_mut();
            if watch.as_ref().is_some_and(|w| w.dispatcher == *dispatcher) {
                *watch = None;
            }
        });
        return;
    }
    if WATCH.with(|w| w.borrow().is_some()) {
        return;
    }
    let Some(make) = SYSTEM.with(Cell::get) else { return };
    let signal = Signal::default();
    let notify: Notify = {
        let signal = signal.clone();
        Arc::new(move || signal.raise())
    };
    let Some(source) = make(notify) else { return };
    let source = Rc::new(source);
    source.set_dark_theme(kompoz_ui::platform::current_system_theme() == SystemTheme::Dark);
    let scope = CoroutineScope::new(dispatcher);
    let theirs = source.clone();
    scope.launch(async move {
        loop {
            set_palette(theirs.wallpaper_palette());
            signal.next().await;
        }
    });
    WATCH.with(|w| *w.borrow_mut() = Some(Watch { dispatcher: dispatcher.clone(), scope, source }));
}

/// The system's theme changed: a wallpaper's picture for it read.
fn theme_changed(theme: SystemTheme) {
    WATCH.with(|w| {
        if let Some(watch) = w.borrow().as_ref() {
            watch.source.set_dark_theme(theme == SystemTheme::Dark);
        }
    });
}

/// The palettes as the platform's source has them now (none: no watch, no wallpaper).
pub fn current_palette() -> Option<DynamicTonalPalette> {
    current_wallpaper_palette().map(|p| p.palette)
}

/// [`current_palette`] and where it comes from (none: no watch, no wallpaper).
pub fn current_wallpaper_palette() -> Option<WallpaperPalette> {
    WATCH.with(|w| w.borrow().as_ref().and_then(|w| w.source.wallpaper_palette()))
}

/// Where the wallpaper's palette every host of this (UI) thread provides as `LocalWallpaperTonalPalette` comes from
/// (KompozR's own): [`PaletteSource::Wallpaper`] wherever this library takes it of a wallpaper (Android's, Windows',
/// the Linux desktops'), what Kilim's palette file says on Yurt (the wallpaper's, KompozR's default or a color the user
/// picked); none where there is no palette. Read in a composition, it is composed again as it changes, with the
/// palette. Kotlin: `wallpaperPaletteSource()`.
pub fn wallpaper_palette_source() -> Option<PaletteSource> {
    SOURCE.with(MutableState::get)
}

/// The palette set for every host of this thread (kompoz-ui's `LocalWallpaperTonalPalette`), its source beside it.
fn set_palette(palette: Option<WallpaperPalette>) {
    kompoz_ui::platform::set_wallpaper_tonal_palette(palette.map(|p| p.palette));
    let source = palette.map(|p| p.source);
    SOURCE.with(|s| {
        if s.peek() != source {
            s.set(source);
        }
    });
}

/// The desktops whose wallpaper's color is a setting of the desktop's own, for every app alike, as
/// `XDG_CURRENT_DESKTOP` names them: Yurt (its Kilim keeps the setting and writes the color the apps' palettes are
/// made from).
pub const WALLPAPER_COLOR_SETTING_DESKTOPS: &[&str] = &["Yurt"];

/// Whether the wallpaper's color is the desktop's setting now ([`is_wallpaper_color_system_setting`]): set as the
/// platform starts.
static WALLPAPER_COLOR_SETTING: AtomicBool = AtomicBool::new(false);

/// Whether the desktops `desktops` names (`XDG_CURRENT_DESKTOP`'s value, a list split by `:`, each name's case aside;
/// none: no desktop) keep the wallpaper's color as a setting of their own ([`WALLPAPER_COLOR_SETTING_DESKTOPS`]).
pub fn desktop_keeps_wallpaper_color(desktops: Option<&str>) -> bool {
    desktops.is_some_and(|d| {
        d.split(':')
            .any(|name| WALLPAPER_COLOR_SETTING_DESKTOPS.iter().any(|ours| name.trim().eq_ignore_ascii_case(ours)))
    })
}

/// Whether using the wallpaper's colors is a system setting on this desktop, the same for every app (KompozR's own):
/// true on Yurt, whose Kilim keeps the setting and gives the color (the palettes are none while it is off); an app
/// hides its own "use the wallpaper's colors" setting then and follows the system's (`LocalWallpaperTonalPalette`,
/// Material 3's `is_wallpaper_color_available`). False on the other Linux desktops, Windows, macOS, Android, the web
/// and the headless platform (the app's own setting kept), and before a platform started this library. Known as the
/// platform starts (Wayland's or X11's `XDG_CURRENT_DESKTOP`: [`desktop_keeps_wallpaper_color`]); never changes while
/// it runs. kompoz-ui's `is_dark_theme_system_setting` is the dark theme's.
pub fn is_wallpaper_color_system_setting() -> bool {
    WALLPAPER_COLOR_SETTING.load(Ordering::Relaxed)
}

/// Whether the wallpaper's color is the desktop's setting on `platform`, as the environment says: Linux's desktop
/// platforms' `XDG_CURRENT_DESKTOP` ([`desktop_keeps_wallpaper_color`]); never elsewhere.
fn wallpaper_color_setting_on(platform: PlatformKind) -> bool {
    let linux_desktop = cfg!(target_os = "linux") && matches!(platform, PlatformKind::Wayland | PlatformKind::X11);
    linux_desktop && desktop_keeps_wallpaper_color(kompoz_runtime::environment::var("XDG_CURRENT_DESKTOP").as_deref())
}

/// Raised from any thread, awaited on the UI thread: the source told.
#[derive(Clone, Default)]
struct Signal(Arc<Mutex<(bool, Option<Waker>)>>);

impl Signal {
    fn raise(&self) {
        let waker = {
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            s.0 = true;
            s.1.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// The next raise (one already raised: at once).
    fn next(&self) -> impl Future<Output = ()> + '_ {
        Next(self)
    }
}

struct Next<'a>(&'a Signal);

impl Future for Next<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut s = self.0.0.lock().unwrap_or_else(|e| e.into_inner());
        if std::mem::take(&mut s.0) {
            Poll::Ready(())
        } else {
            s.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wallpaper's color is the desktop's setting on Yurt alone (anywhere in the list, its case aside).
    #[test]
    fn the_wallpaper_s_color_is_yurt_s_setting() {
        for yes in ["Yurt", "yurt", "YURT", "ubuntu:Yurt", "Yurt:GNOME", " Yurt "] {
            assert!(desktop_keeps_wallpaper_color(Some(yes)), "{yes}");
        }
        for no in ["", "KDE", "GNOME", "ubuntu:GNOME", "Yurtish", "COSMIC", "X-Cinnamon", "Yurt-Test"] {
            assert!(!desktop_keeps_wallpaper_color(Some(no)), "{no}");
        }
        assert!(!desktop_keeps_wallpaper_color(None));
    }

    /// Known as the platform starts, from its environment: Wayland and X11 on Yurt only; the headless platform and
    /// the others never (whatever `XDG_CURRENT_DESKTOP` says).
    #[test]
    fn the_setting_is_the_started_platform_s() {
        assert!(!is_wallpaper_color_system_setting(), "before a platform started");
        // SAFETY: no other test of this crate reads or writes the variable.
        unsafe { std::env::set_var("XDG_CURRENT_DESKTOP", "ubuntu:Yurt") };
        let others = [PlatformKind::Headless, PlatformKind::Windows, PlatformKind::MacOs, PlatformKind::Android];
        for other in others.into_iter().chain([PlatformKind::Web]) {
            assert!(!wallpaper_color_setting_on(other), "{other:?}");
        }
        assert_eq!(wallpaper_color_setting_on(PlatformKind::Wayland), cfg!(target_os = "linux"));
        assert_eq!(wallpaper_color_setting_on(PlatformKind::X11), cfg!(target_os = "linux"));
        // SAFETY: as above.
        unsafe { std::env::set_var("XDG_CURRENT_DESKTOP", "KDE") };
        assert!(!wallpaper_color_setting_on(PlatformKind::Wayland));
        // SAFETY: as above.
        unsafe { std::env::remove_var("XDG_CURRENT_DESKTOP") };
        assert!(!wallpaper_color_setting_on(PlatformKind::X11));
    }

    #[test]
    fn a_raised_signal_is_taken_once() {
        let signal = Signal::default();
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        let mut next = std::pin::pin!(Next(&signal));
        assert_eq!(next.as_mut().poll(&mut cx), Poll::Pending);
        signal.raise();
        assert_eq!(next.as_mut().poll(&mut cx), Poll::Ready(()));
        let mut again = std::pin::pin!(Next(&signal));
        assert_eq!(again.as_mut().poll(&mut cx), Poll::Pending);
    }
}
