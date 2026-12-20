//! (stage 20 WP4) The Windows platform's hidden helper window, as the KompozR libraries' Windows backends reach it:
//! the window the platform makes for itself (the clipboard's owner, where the system's broadcasts come —
//! `WM_DEVICECHANGE`, `WM_SETTINGCHANGE`, a restarted Explorer's `TaskbarCreated`), its handle while the platform runs
//! ([`helper_window`]), and the libraries' hooks on its messages ([`on_message`]: a tray icon's callbacks, the storage
//! volumes' device changes). The platform sets the handle and hands each message to the hooks before its own handling
//! ([`set_helper_window`], [`message`]); what a library's backend sends there comes to its hook on the UI thread.
//! (`kompoz_platform::backend::windows` documents it as the core's hook.)

use std::sync::RwLock;
use std::sync::atomic::{AtomicIsize, Ordering};

/// What hears the helper window's messages: its handle, the message, its `WPARAM` and `LPARAM` (as integers). An
/// answer (`Some`) ends the message there (a library's own message, answered); none lets the others and the platform
/// have it (a broadcast several hear).
pub type MessageHook = fn(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> Option<isize>;

static HOOKS: RwLock<Vec<MessageHook>> = RwLock::new(Vec::new());
static HELPER: AtomicIsize = AtomicIsize::new(0);

/// `hook` hears the helper window's messages from now on (a library's start hook; the same hook again: kept once).
pub fn on_message(hook: MessageHook) {
    let mut hooks = HOOKS.write().unwrap_or_else(|e| e.into_inner());
    if !hooks.iter().any(|h| std::ptr::fn_addr_eq(*h, hook)) {
        hooks.push(hook);
    }
}

/// A message of the helper window to the libraries' hooks (the platform's, before its own handling): the first
/// answer, if one gives one.
pub fn message(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    let hooks = HOOKS.read().unwrap_or_else(|e| e.into_inner()).clone();
    hooks.into_iter().find_map(|hook| hook(hwnd, message, wparam, lparam))
}

/// The helper window (an `HWND` as an integer) while the Windows platform runs: where a library's callbacks are sent
/// (a tray icon's). None before the platform started, after it closed and on the headless platform.
pub fn helper_window() -> Option<isize> {
    Some(HELPER.load(Ordering::Acquire)).filter(|&h| h != 0)
}

/// The platform's: its helper window made (`Some`) or destroyed (`None`).
pub fn set_helper_window(hwnd: Option<isize>) {
    HELPER.store(hwnd.unwrap_or(0), Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answers(_: isize, message: u32, _: usize, _: isize) -> Option<isize> {
        (message == 0x8001).then_some(7)
    }

    #[test]
    fn a_hook_answers_its_own_messages_once() {
        on_message(answers);
        on_message(answers);
        assert_eq!(
            HOOKS.read().unwrap().iter().filter(|h| std::ptr::fn_addr_eq(**h, answers as MessageHook)).count(),
            1
        );
        assert_eq!(message(1, 0x8001, 0, 0), Some(7));
        assert_eq!(message(1, 0x0001, 0, 0), None);
        set_helper_window(Some(42));
        assert_eq!(helper_window(), Some(42));
        set_helper_window(None);
        assert_eq!(helper_window(), None);
    }
}
