//! The updater's UI: the card's state holder ([`remember_app_update_state`]), with the feature `resources` the
//! update's status in words (`app_update_status`) — a card of the app's own uses both — and,
//! with the feature `material3` (the umbrella's `updater` and `material3` together), the ready-made Settings card
//! [`AppUpdateCard`], its texts the library's string resources in English and Turkish.

#[cfg(feature = "material3")]
mod card;
mod state;
#[cfg(feature = "resources")]
mod texts;

#[cfg(all(test, feature = "material3"))]
mod tests;

#[cfg(feature = "material3")]
pub use card::AppUpdateCard;
pub use state::{AppUpdateCardState, remember_app_update_state};
#[cfg(feature = "resources")]
pub use texts::app_update_status;
