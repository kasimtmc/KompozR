//! (stage 20) The app's icon, independent of its windows: what the system services that show the app where the
//! system knows no icon of its own for it take (its notifications, Linux's of an app run from its build folder,
//! Windows' of an unpackaged one). It comes from three places, the first that has one winning:
//!
//! 1. the app's own ([`AppIconSource::Explicit`]: `application(icon = …)`, `App::icon`, the platform's `App`
//!    given the icon its manifest declares, `app_icon!()`);
//! 2. a `Window`'s `icon` ([`AppIconSource::Window`]: the first window composed that has one), as the window is
//!    composed (hidden too), not as it is drawn;
//! 3. a `Tray`'s `icon` ([`AppIconSource::Tray`], the KompozR library kompoz-tray's: the first composed), for an app
//!    of no window (one started in the background, its tray icon only).
//!
//! The painters are kept here, by who gave them (an id of the holder's own, [`next_app_icon_holder`]), on the UI
//! thread; the platform is told as the one of a source changes ([`set_app_icon_listener`]) and paints it into the
//! pixels the services read (`kompoz_platform_sys::system::app_icon`).

use crate::draw::Painter;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Where an icon of the app's comes from, the most important last (its order is the priority).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum AppIconSource {
    /// A `Tray`'s icon: the app's where nothing else gives one.
    Tray,
    /// A `Window`'s icon: the app's where the app gives none of its own.
    Window,
    /// The app's own (`application(icon = …)`, `App::icon`).
    Explicit,
}

impl AppIconSource {
    /// Every source, the most important first.
    pub const ALL: [AppIconSource; 3] = [AppIconSource::Explicit, AppIconSource::Window, AppIconSource::Tray];
}

/// What the platform is told: `source`'s painter changed.
pub type AppIconListener = Rc<dyn Fn(AppIconSource)>;

#[derive(Default)]
struct Icons {
    /// The painters given, in the order they came: their source, their holder's id.
    given: Vec<(AppIconSource, u64, Rc<dyn Painter>)>,
    listener: Option<AppIconListener>,
}

kompoz_runtime::tls::thread_local! {
    static ICONS: RefCell<Icons> = RefCell::new(Icons::default());
}

/// A new holder's id (a `Window`'s, a `Tray`'s, the app's).
pub fn next_app_icon_holder() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn same(a: Option<&Rc<dyn Painter>>, b: Option<&Rc<dyn Painter>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Rc::ptr_eq(a, b) || a.painter_eq(&**b),
        _ => false,
    }
}

fn first_of(icons: &Icons, source: AppIconSource) -> Option<Rc<dyn Painter>> {
    icons.given.iter().find(|(s, _, _)| *s == source).map(|(_, _, p)| p.clone())
}

/// `holder`'s icon of `source` from now on (none: it gives none any more, or went), in its place among those given
/// before (a holder giving another keeps its place). The platform is told where the one `source` shows changed.
pub fn set_app_icon_painter(source: AppIconSource, holder: u64, icon: Option<Rc<dyn Painter>>) {
    let listener = ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        let before = first_of(&icons, source);
        let at = icons.given.iter().position(|(s, h, _)| *s == source && *h == holder);
        match (at, icon) {
            (Some(i), Some(icon)) => icons.given[i].2 = icon,
            (None, Some(icon)) => icons.given.push((source, holder, icon)),
            (Some(i), None) => {
                icons.given.remove(i);
            }
            (None, None) => {}
        }
        let after = first_of(&icons, source);
        (!same(before.as_ref(), after.as_ref())).then(|| icons.listener.clone()).flatten()
    });
    if let Some(listener) = listener {
        listener(source);
    }
}

/// The icon `source` gives the app now: the first given of it (none: none).
pub fn app_icon_painter(source: AppIconSource) -> Option<Rc<dyn Painter>> {
    ICONS.with(|icons| first_of(&icons.borrow(), source))
}

/// The app's icon now: the explicit one, else a window's, else a tray's (none: nothing gave one).
pub fn current_app_icon_painter() -> Option<Rc<dyn Painter>> {
    AppIconSource::ALL.iter().find_map(|&s| app_icon_painter(s))
}

/// What is told as a source's icon changes from now on (the platform's: it paints it for the system services).
pub fn set_app_icon_listener(listener: Option<AppIconListener>) {
    ICONS.with(|icons| icons.borrow_mut().listener = listener);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::ColorPainter;
    use kompoz_graphics::Color;
    use std::cell::Cell;

    #[test]
    fn the_app_gives_its_icon_first_then_a_window_then_a_tray() {
        let told = Rc::new(Cell::new(0));
        let t = told.clone();
        set_app_icon_listener(Some(Rc::new(move |_| t.set(t.get() + 1))));
        let red: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Red));
        let blue: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Blue));
        let green: Rc<dyn Painter> = Rc::new(ColorPainter(Color::Green));
        let (tray, window, other, app) =
            (next_app_icon_holder(), next_app_icon_holder(), next_app_icon_holder(), next_app_icon_holder());
        set_app_icon_painter(AppIconSource::Tray, tray, Some(red.clone()));
        assert!(same(current_app_icon_painter().as_ref(), Some(&red)));
        set_app_icon_painter(AppIconSource::Window, window, Some(blue.clone()));
        set_app_icon_painter(AppIconSource::Window, other, Some(red.clone()));
        assert!(same(current_app_icon_painter().as_ref(), Some(&blue)), "the first window's");
        set_app_icon_painter(AppIconSource::Window, window, Some(Rc::new(ColorPainter(Color::Blue))));
        assert_eq!(told.get(), 2, "the same picture again tells nothing; a second window's isn't shown");
        set_app_icon_painter(AppIconSource::Explicit, app, Some(green.clone()));
        assert!(same(current_app_icon_painter().as_ref(), Some(&green)), "the app's own wins");
        set_app_icon_painter(AppIconSource::Explicit, app, None);
        set_app_icon_painter(AppIconSource::Window, window, None);
        assert!(same(current_app_icon_painter().as_ref(), Some(&red)), "the other window's now");
        set_app_icon_painter(AppIconSource::Window, other, None);
        set_app_icon_painter(AppIconSource::Tray, tray, None);
        assert!(current_app_icon_painter().is_none());
        set_app_icon_listener(None);
    }
}
