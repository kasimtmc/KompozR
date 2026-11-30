//! Compose Unstyled's components (com.composables.core), the C++ Kompoz's port of them (stage 16 C1): components
//! that do what they do and leave the look to the app. Compose has none of them.
//!
//! [`Disclosure`]: a part of the screen that opens and closes (an accordion's section, "show details"):
//!
//! ```text
//! var expanded by remember { mutableStateOf(false) }
//! Disclosure(expanded = expanded, onExpandedChange = { expanded = it }) {
//!     DisclosureButton { Text(if (expanded) "Ayrıntıları gizle" else "Ayrıntıları göster") }
//!     DisclosedContent { Text("…") }
//! }
//! ```
//!
//! [`DisclosureButton`] opens and closes it (a click, Enter, Space; to accessibility services a button, expanded or
//! collapsed, with an action that expands or collapses it); [`DisclosedContent`] is composed while it is open, coming
//! in with `enter` and going with `exit` (by default fading as it grows and shrinks). An accordion is disclosures one
//! under another, which one is open the app's state (one at a time, or several). [`UnstyledDisclosure`],
//! [`UnstyledDisclosureButton`] and [`UnstyledDisclosedContent`] are the same (Compose Unstyled 2's names).

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

mod disclosure;

pub use disclosure::{
    DisclosedContent, Disclosure, DisclosureButton, UnstyledDisclosedContent, UnstyledDisclosure,
    UnstyledDisclosureButton,
};

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        DisclosedContent, Disclosure, DisclosureButton, UnstyledDisclosedContent, UnstyledDisclosure,
        UnstyledDisclosureButton,
    };
}
