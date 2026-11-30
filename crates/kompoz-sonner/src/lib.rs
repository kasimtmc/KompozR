//! Toasts: short messages stacked at the window's edge that go by themselves (Sonner's, the web's best known), as
//! dokar3's compose-sonner gives them to Compose — Compose has none (a Snackbar is one at a time, in a Scaffold); the
//! C++ Kompoz's port (stage 16 C1):
//!
//! ```text
//! val toaster = rememberToasterState()
//! Button(onClick = { toaster.show("Kaydedildi", type = ToastType.Success) }) { Text("Kaydet") }
//! Toaster(state = toaster, richColors = true, alignment = Alignment.BottomCenter)
//! ```
//!
//! Each toast stays for its duration (4 s; [`ToasterDefaults`]' short 2 s and long 8 s: Kotlin's `kotlin.time`
//! durations, `6.seconds`), the newest in front, the ones behind it smaller and peeking out (`expanded`: one under
//! another), up to `max_visible_toasts`; it is swiped away (`swipe_directions`), closed by its × (`show_close_button`)
//! or dismissed from code. A toast of the same id updates the one shown. Its type gives it an icon and, with
//! `rich_colors`, colors of its own (Sonner's); an action is a button in it ([`TextToastAction`]).

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

mod state;
mod toaster;

pub use state::{TextToastAction, Toast, ToastId, ToastType, ToasterDefaults, ToasterState, remember_toaster_state};
pub use toaster::{
    LocalToastBackground, LocalToastBorderStroke, LocalToastContentColor, ToastCloseButton, ToastDismissPause,
    ToastSwipeDirections, ToastWidthPolicy, Toaster,
};

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        LocalToastBackground, LocalToastBorderStroke, LocalToastContentColor, TextToastAction, Toast, ToastCloseButton,
        ToastDismissPause, ToastId, ToastSwipeDirections, ToastType, ToastWidthPolicy, Toaster, ToasterDefaults,
        ToasterState, remember_toaster_state,
    };
}
