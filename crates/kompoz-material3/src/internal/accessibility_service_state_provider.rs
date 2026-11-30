//! Whether an accessibility service is on, as Compose's internal AccessibilityServiceStateProvider.kt: its Android
//! actual's listener over what the platform tells ([`kompoz_ui::platform::accessibility_services`]: Android's
//! AccessibilityManager state, touch exploration and services listeners); the desktop's platforms tell nothing, so
//! there the state stays false, as Compose for desktop's actual.

use kompoz_runtime::{State, derived_state_of, kompozable, remember_keyed};
use kompoz_ui::platform::accessibility_services;

/// Whether one of the services listened to is on (Compose's internal `rememberAccessibilityServiceState`, its
/// Android actual's `Listener.value`): accessibility on, and touch exploration, switch access or voice access as
/// asked; remembered while what is listened to stays the same.
#[kompozable]
pub(crate) fn remember_accessibility_service_state(
    #[default(true)] listen_to_touch_exploration_state: bool,
    #[default(true)] listen_to_switch_access_state: bool,
    #[default(true)] listen_to_voice_access_state: bool,
) -> State<bool> {
    let listened = (listen_to_touch_exploration_state, listen_to_switch_access_state, listen_to_voice_access_state);
    remember_keyed(listened, move || {
        State::from(derived_state_of(move || {
            let services = accessibility_services();
            services.enabled
                && ((listen_to_touch_exploration_state && services.touch_exploration)
                    || (listen_to_switch_access_state && services.switch_access)
                    || (listen_to_voice_access_state && services.voice_access))
        }))
    })
}
