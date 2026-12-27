//! Compose's keys in the orders platforms number them: the letters, the digits, the function keys.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/ui/input/key/Key.kt` (Copyright 2020
//! The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see
//! NOTICE).

use kompoz_ui::input::Key;

/// A to Z.
pub const LETTERS: [Key; 26] = [
    Key::A,
    Key::B,
    Key::C,
    Key::D,
    Key::E,
    Key::F,
    Key::G,
    Key::H,
    Key::I,
    Key::J,
    Key::K,
    Key::L,
    Key::M,
    Key::N,
    Key::O,
    Key::P,
    Key::Q,
    Key::R,
    Key::S,
    Key::T,
    Key::U,
    Key::V,
    Key::W,
    Key::X,
    Key::Y,
    Key::Z,
];

/// 0 to 9.
pub const DIGITS: [Key; 10] =
    [Key::Zero, Key::One, Key::Two, Key::Three, Key::Four, Key::Five, Key::Six, Key::Seven, Key::Eight, Key::Nine];

/// F1 to F24.
pub const FUNCTION_KEYS: [Key; 24] = [
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
    Key::F13,
    Key::F14,
    Key::F15,
    Key::F16,
    Key::F17,
    Key::F18,
    Key::F19,
    Key::F20,
    Key::F21,
    Key::F22,
    Key::F23,
    Key::F24,
];
