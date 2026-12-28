//! (stage 20 WP4c) A context menu of the app's shown at a point of the screen on Windows, for a KompozR library's
//! backend (kompoz-tray's: a tray icon's menu, as a right click on it opens it): built as a window's menu bar is
//! ([`menus`](super::menus): mnemonics, shortcuts written after a tab, checks, radio dots, submenus, icons), shown
//! for the platform's helper window (its own loop, modal), the app's frames stepped meanwhile by the helper's
//! [`MENU_TIMER`] as a window's modal timer does; light or dark as the app is (its night mode applied).
//! `kompoz_platform::backend::windows_popup_menu`.

use super::menus::MenuModel;
use super::sys::{self, Hwnd, Menu};
use crate::app::TrayMenuItem;

/// The helper window's timer that steps the app while a popup menu is shown (its own loop).
pub const MENU_TIMER: usize = 2;
const MENU_TIMER_MS: u32 = 10;

/// `items` shown as a popup menu at (`x`, `y`) of the screen (above the point, on the side menus drop on where it
/// fits), until the user picks one or leaves it: the item picked, as its path in `items` (an index at each level);
/// none if none was, or the platform's helper window isn't there (no Windows platform running).
pub fn popup_menu(items: &[TrayMenuItem], x: i32, y: i32) -> Option<Vec<usize>> {
    let hwnd = Hwnd::from_value(kompoz_platform_sys::windows::helper::helper_window()?);
    let model = MenuModel::of(items, &sys::key_of_character);
    let popup = Menu::popup(&model.menus)?;
    // (in the app's theme, as its windows' menus: the hosts' last, the app's night mode applied)
    sys::menus_dark(kompoz_ui::platform::current_system_theme() == kompoz_ui::platform::SystemTheme::Dark);
    hwnd.set_timer(MENU_TIMER, MENU_TIMER_MS);
    let command = hwnd.track_popup(&popup, x, y);
    hwnd.kill_timer(MENU_TIMER);
    let picked = u16::try_from(command).ok().and_then(|id| model.path_of(id));
    picked.map(<[usize]>::to_vec)
}
