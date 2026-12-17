//! (stage 19) The clipboard's changes followed, as Android's `ClipboardManager.addPrimaryClipChangedListener` has them
//! (Compose's `Clipboard` has none: its `nativeClipboard` is Android's ClipboardManager): a listener added on the
//! [`Clipboard`](crate::platform::Clipboard) runs each time the clipboard's content changes — another app copied, or
//! this one —, on the UI thread; [`ClipboardChangedEffect`] does the same for as long as it is composed. What changed
//! is read as usual (`get_clip_entry`).
//!
//! The listeners are the process's (the clipboard is the system's, not a window's): the platform follows the system's
//! clipboard while there is at least one, and stops when the last is taken back. Each platform as it can
//! ([`ClipboardWatchSupport`]): Wayland through the data-control protocol (ext-data-control-v1, else
//! wlr-data-control) where the compositor has it, else only while a window of the app has the keyboard (the
//! compositor tells a client the selection then); X11 through XFixes; Windows through a clipboard format listener;
//! macOS by the pasteboard's change count, read twice a second while there are listeners; Android through
//! `OnPrimaryClipChangedListener` (Android 10 and later tell only the app with the focus, or the input method: a clip
//! copied elsewhere meanwhile is told as one change as the window gets the focus back, found by its description's
//! time stamp); the
//! web has no event for it: the clipboard is looked at as the page gets the focus back, where the browser lets the
//! page read it. See docs/limits.md.
//!
//! A platform tells a change with [`primary_clip_changed`], from the UI thread, between the host's work (the app core
//! does it for its `ClipboardChanged` event).

use crate::platform::{LocalClipboard, PlatformHandle};
use kompoz_runtime::{DisposableEffect, State, kompozable, on_dispose, remember_updated_state};
use std::cell::RefCell;
use std::rc::Rc;

/// How the platform tells the clipboard's changes ([`Clipboard::watch_support`](crate::platform::Clipboard::watch_support)).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ClipboardWatchSupport {
    /// Every change, whether the app has the focus or not (Wayland with data-control, X11, Windows, macOS, headless).
    InBackground,
    /// Only while the app has the focus (Wayland without data-control: the compositor tells a client the selection
    /// as it gets the keyboard; Android 10 and later, a clip copied elsewhere told as the window gets the focus back;
    /// the web, as the page gets the focus back).
    WhileFocused,
    /// Not told at all.
    #[default]
    Unsupported,
}

/// The process's listeners, and the platform they started the watch on.
#[derive(Default)]
struct Watch {
    listeners: Vec<Rc<dyn Fn()>>,
    /// The handle the watch was started through (its callbacks told `watch_clipboard(true)`), while there are
    /// listeners.
    through: Option<PlatformHandle>,
    /// Changes told so far.
    count: u64,
}

kompoz_runtime::tls::thread_local! {
    static WATCH: RefCell<Watch> = RefCell::new(Watch::default());
}

/// Adds `listener` (Android's `addPrimaryClipChangedListener`); the first one starts the platform's watch through
/// `platform`.
pub(crate) fn add_listener(platform: &PlatformHandle, listener: Rc<dyn Fn()>) {
    let start = WATCH.with(|w| {
        let mut w = w.borrow_mut();
        w.listeners.push(listener);
        if w.through.is_none() {
            w.through = Some(platform.clone());
            true
        } else {
            false
        }
    });
    if start {
        platform.get().watch_clipboard(true);
    }
}

/// Takes `listener` back (the same `Rc` as was added); the last one gone stops the platform's watch.
pub(crate) fn remove_listener(listener: &Rc<dyn Fn()>) {
    let stop = WATCH.with(|w| {
        let mut w = w.borrow_mut();
        w.listeners.retain(|l| !Rc::ptr_eq(l, listener));
        if w.listeners.is_empty() { w.through.take() } else { None }
    });
    if let Some(platform) = stop {
        platform.get().watch_clipboard(false);
    }
}

/// `handle` was given other callbacks: if the watch runs through it, the new ones start it (a host's callbacks set
/// after a listener was added: a test's, a platform attached later).
pub(crate) fn callbacks_changed(handle: &PlatformHandle) {
    let watching = WATCH.with(|w| w.borrow().through.as_ref().is_some_and(|t| t == handle));
    if watching {
        handle.get().watch_clipboard(true);
    }
}

/// The changes told so far ([`Clipboard::change_count`](crate::platform::Clipboard::change_count)).
pub(crate) fn change_count() -> u64 {
    WATCH.with(|w| w.borrow().count)
}

/// How many listeners there are (what a platform's tests look at).
pub fn listener_count() -> usize {
    WATCH.with(|w| w.borrow().listeners.len())
}

/// The clipboard changed: what a platform calls (on the UI thread, not from inside a host's work) as it learns it.
/// Each listener runs, in the order added; one added or taken back meanwhile counts from the next change.
pub fn primary_clip_changed() {
    let listeners = WATCH.with(|w| {
        let mut w = w.borrow_mut();
        w.count += 1;
        w.listeners.clone()
    });
    for l in listeners {
        l();
    }
}

/// Runs `on_change` each time the clipboard's content changes while it is composed (Android's
/// `OnPrimaryClipChangedListener`, as a Compose effect): the latest `on_change` given, on the UI thread. What changed is
/// read with the clipboard's `get_clip_entry`. How much is told depends on the platform:
/// [`Clipboard::watch_support`](crate::platform::Clipboard::watch_support).
///
/// ```no_run
/// # use kompoz_ui::clipboard_watch::ClipboardChangedEffect;
/// # use kompoz_runtime::kompozable;
/// #[kompozable]
/// fn History(seen: impl Fn() + 'static) {
///     ClipboardChangedEffect(on_change = move || seen());
/// }
/// ```
#[kompozable]
pub fn ClipboardChangedEffect(on_change: impl Fn() + 'static) {
    let current: State<Rc<dyn Fn()>> = remember_updated_state!(Rc::new(on_change) as Rc<dyn Fn()>);
    let clipboard = LocalClipboard.current();
    let c = clipboard.clone();
    DisposableEffect(clipboard, move || {
        let listener: Rc<dyn Fn()> = Rc::new(move || (current.get())());
        c.add_primary_clip_changed_listener(listener.clone());
        let c = c.clone();
        on_dispose(move || c.remove_primary_clip_changed_listener(&listener))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Clipboard, PlatformCallbacks};
    use std::cell::Cell;

    /// A platform that records what it was asked to watch.
    #[derive(Default)]
    struct Recorder {
        watching: Cell<Option<bool>>,
        calls: Cell<u32>,
    }

    impl PlatformCallbacks for Recorder {
        fn watch_clipboard(&self, watching: bool) {
            self.watching.set(Some(watching));
            self.calls.set(self.calls.get() + 1);
        }
        fn clipboard_watch_support(&self) -> ClipboardWatchSupport {
            ClipboardWatchSupport::InBackground
        }
    }

    /// The first listener starts the watch, the last one stops it; each change runs them all, in order, and counts;
    /// one taken back no longer runs.
    #[test]
    fn listeners_start_and_stop_the_watch_and_hear_each_change() {
        let recorder = Rc::new(Recorder::default());
        let handle = PlatformHandle::new(recorder.clone());
        let clipboard = Clipboard(handle);
        assert_eq!(clipboard.watch_support(), ClipboardWatchSupport::InBackground);
        let heard = Rc::new(RefCell::new(Vec::new()));
        let (h1, h2) = (heard.clone(), heard.clone());
        let first: Rc<dyn Fn()> = Rc::new(move || h1.borrow_mut().push(1));
        let second: Rc<dyn Fn()> = Rc::new(move || h2.borrow_mut().push(2));
        clipboard.add_primary_clip_changed_listener(first.clone());
        assert_eq!(recorder.watching.get(), Some(true));
        clipboard.add_primary_clip_changed_listener(second.clone());
        assert_eq!(recorder.calls.get(), 1, "started once");
        let before = clipboard.change_count();
        primary_clip_changed();
        assert_eq!(*heard.borrow(), vec![1, 2]);
        assert_eq!(clipboard.change_count(), before + 1);
        clipboard.remove_primary_clip_changed_listener(&first);
        assert_eq!(recorder.watching.get(), Some(true), "still one listening");
        primary_clip_changed();
        assert_eq!(*heard.borrow(), vec![1, 2, 2]);
        clipboard.remove_primary_clip_changed_listener(&second);
        assert_eq!(recorder.watching.get(), Some(false));
        assert_eq!(recorder.calls.get(), 2);
        primary_clip_changed();
        assert_eq!(heard.borrow().len(), 3);
        assert_eq!(listener_count(), 0);
    }

    /// A listener added before the platform's callbacks were given: the watch starts on them as they are.
    #[test]
    fn the_watch_follows_callbacks_given_later() {
        let handle = PlatformHandle::default();
        let clipboard = Clipboard(handle.clone());
        assert_eq!(clipboard.watch_support(), ClipboardWatchSupport::Unsupported);
        let listener: Rc<dyn Fn()> = Rc::new(|| {});
        clipboard.add_primary_clip_changed_listener(listener.clone());
        let recorder = Rc::new(Recorder::default());
        handle.set(recorder.clone());
        assert_eq!(recorder.watching.get(), Some(true));
        clipboard.remove_primary_clip_changed_listener(&listener);
        assert_eq!(recorder.watching.get(), Some(false));
    }
}
