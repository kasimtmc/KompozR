//! Navigation's arguments and saved states: savedstate's [`SavedState`] (kompoz-lifecycle's, a `Bundle` on Android),
//! read through a [`SavedStateReader`] and written through a [`SavedStateWriter`]; [`BundleGetters`] adds Android's
//! `Bundle` getters (Kotlin's `entry.arguments?.getInt("n")`). (stage 20) [`Bundle`] and its getters and setters are
//! kompoz-lifecycle's, beside the saved state (an intent's extras are bundles too).

pub use kompoz_lifecycle::{
    Bundle, BundleGetters, BundleSetters, SavedState, SavedStateReader, SavedStateWriter, saved_state, saved_state_from,
};
use kompoz_runtime::SavedValue;

// ---- What navigation's code reads and writes with ----

pub(crate) fn contains(state: &SavedState, key: &str) -> bool {
    state.read(|r| r.contains(key))
}

pub(crate) fn is_null(state: &SavedState, key: &str) -> bool {
    state.read(|r| r.is_null(key))
}

pub(crate) fn put(state: &SavedState, key: &str, value: SavedValue) {
    state.write(|w| w.put_value(key, value));
}

pub(crate) fn put_all(into: &SavedState, from: &SavedState) {
    into.write(|w| w.put_all(from));
}

pub(crate) fn size(state: &SavedState) -> usize {
    state.read(|r| r.size()) as usize
}

pub(crate) fn keys(state: &SavedState) -> Vec<String> {
    state.read(|r| r.to_map().into_keys().collect())
}

/// A copy of `state` (Kotlin's `savedState { putAll(state) }`).
pub(crate) fn copy(state: &SavedState) -> SavedState {
    saved_state_from(state, |_| {})
}
