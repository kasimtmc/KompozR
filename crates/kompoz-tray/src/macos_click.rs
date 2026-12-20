//! What the macOS backend's tray icons decide without AppKit (tested on every host): what a status item's click does.

/// How a status item's button was pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Press {
    /// The left button.
    Primary,
    /// The right button, or the left with Control held (macOS's secondary click).
    Secondary,
    /// Not by the mouse (VoiceOver's press, Full Keyboard Access): as a left click.
    Other,
}

/// What a press on a tray icon does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TrayClick {
    /// Its menu opens.
    Menu,
    /// Its `on_action`.
    Action,
}

/// What `press` does on a tray icon with a menu or without one: Compose Desktop's Tray on macOS opens the menu on a
/// left click and calls `on_action` on a right click; without a menu, `on_action` is the left click's too (it would
/// do nothing else).
pub(crate) fn tray_click(press: Press, has_menu: bool) -> TrayClick {
    match press {
        Press::Secondary => TrayClick::Action,
        Press::Primary | Press::Other if has_menu => TrayClick::Menu,
        Press::Primary | Press::Other => TrayClick::Action,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_left_click_opens_the_menu_a_right_click_is_the_action() {
        assert_eq!(tray_click(Press::Primary, true), TrayClick::Menu);
        assert_eq!(tray_click(Press::Secondary, true), TrayClick::Action);
        assert_eq!(tray_click(Press::Other, true), TrayClick::Menu);
        // Without a menu, every press is the action.
        assert_eq!(tray_click(Press::Primary, false), TrayClick::Action);
        assert_eq!(tray_click(Press::Secondary, false), TrayClick::Action);
        assert_eq!(tray_click(Press::Other, false), TrayClick::Action);
    }
}
