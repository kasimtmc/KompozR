//! Precision pointer sizing, as Compose's PrecisionPointer.kt and its Android actual: whether components take their
//! smaller sizes for a mouse and keyboard (Material's dense desktop sizing), behind [`KompozMaterial3Flags`]'
//! `is_precision_pointer_component_sizing_enabled`. With the flag on, the theme follows the input devices — a keyboard
//! and a mouse both attached — as the platform tells them (the media's
//! [`has_keyboard_and_mouse`](kompoz_ui::media_query::UiMediaScope::has_keyboard_and_mouse), Android's
//! InputManager's devices, as Compose's Android listener counts them); the desktops tell none (Compose for desktop's
//! actual registers nothing), so it stays off there.

use crate::flags::KompozMaterial3Flags;
use kompoz_runtime::{
    KompozitionLocal, KompozitionLocalProvider, MutableState, kompozable, mutable_state_of, static_kompozition_local_of,
};
use kompoz_ui::media_query::media_query;
use std::sync::OnceLock;

/// Whether components should take their precision pointer sizes now (Compose's internal
/// `shouldUsePrecisionPointerComponentSizing`; 1.6 removed its public function): a keyboard and a mouse attached,
/// and the flag on, as the theme's listener sets it.
pub(crate) fn should_use_precision_pointer_component_sizing_state() -> MutableState<bool> {
    static STATE: OnceLock<MutableState<bool>> = OnceLock::new();
    STATE.get_or_init(|| mutable_state_of(false)).clone()
}

/// Whether a theme above already follows the devices (Compose's private `LocalIsPrecisionPointerListenerRegistered`).
static LocalIsPrecisionPointerListenerRegistered: KompozitionLocal<bool> = static_kompozition_local_of(|| false);

/// `content`, the input devices followed once around it when the flag asks for them (Compose's internal
/// `EnsurePrecisionPointerListenersRegistered`, its Android actual): the sizing on while a keyboard and a mouse are
/// both attached.
#[kompozable(inline)]
pub(crate) fn EnsurePrecisionPointerListenersRegistered(content: impl FnOnce()) {
    let should_register_listeners = KompozMaterial3Flags::is_precision_pointer_component_sizing_enabled()
        && !LocalIsPrecisionPointerListenerRegistered.current();
    if should_register_listeners {
        // The devices as the platform tells them (its listener: the media, recomposed as they change).
        let devices = media_query(|m| m.has_keyboard_and_mouse());
        let state = should_use_precision_pointer_component_sizing_state();
        if state.peek() != devices {
            state.set(devices);
        }
        KompozitionLocalProvider(&[LocalIsPrecisionPointerListenerRegistered.provides(true)], content);
    } else {
        // Already followed within this hierarchy, or the app doesn't want precision pointer UI.
        content();
    }
}
