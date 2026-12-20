//! Key event tests the components share (Compose's internal KeyboardUtil.kt).

use kompoz_ui::input::{Key, KeyEvent, KeyEventType};

/// A Tab pressed with Shift (Compose's internal `KeyEvent.isShiftTab`).
pub(crate) fn is_shift_tab(event: &KeyEvent) -> bool {
    event.is_shift_pressed() && event.r#type == KeyEventType::KeyDown && event.key == Key::Tab
}

/// A Tab pressed without Shift (Compose's internal `KeyEvent.isTab`).
pub(crate) fn is_tab(event: &KeyEvent) -> bool {
    !event.is_shift_pressed() && event.r#type == KeyEventType::KeyDown && event.key == Key::Tab
}
