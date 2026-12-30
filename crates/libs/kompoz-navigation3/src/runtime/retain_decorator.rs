//! Retained values per entry: the decorator Navigation 3's documentation gives for `retain { }` (its "Retain"
//! recipe, `RetainedValuesStoreNavEntryDecorator` and `rememberRetainedValuesStoreNavEntryDecorator`), provided here
//! so that an app doesn't write it. Written for KompozR from that documented API and behaviour.

use super::nav_entry::{NavEntry, NavEntryDecorator};
use super::nav_key::NavEntryKey;
use super::saveable_decorator::saveable_key;
use kompoz_runtime::{RetainedValuesStoreRegistry, kompozable, remember_keyed, retain_retained_values_store_registry};
use kompoz_ui::layout::SlotKey;
use std::rc::Rc;

/// What [`RetainedValuesStoreNavEntryDecorator`] makes (the recipe's class of that name, a `NavEntryDecorator`).
pub type RetainedValuesStoreNavEntryDecorator<T> = NavEntryDecorator<T>;

/// The decorator giving each entry a `RetainedValuesStore` of its own: `registry`'s store of the entry's content key
/// installed around its content (`registry.LocalRetainedValuesStoreProvider(contentKey) { entry.Content() }`), so
/// that what the entry [`retain`](kompoz_runtime::retain)s is kept while the entry is on the back stack but not
/// shown (another entry above it) and given back, the same objects, when it is shown again; the store is cleared —
/// its values retired — when the entry's content key is popped, so an entry popped and pushed again starts with new
/// values. A content key is a text or a number, as for the saveable state holder's decorator.
///
/// Kotlin: `RetainedValuesStoreNavEntryDecorator(registry: RetainedValuesStoreRegistry)`
pub fn RetainedValuesStoreNavEntryDecorator<T: NavEntryKey>(
    registry: Rc<RetainedValuesStoreRegistry>,
) -> NavEntryDecorator<T> {
    let popped = registry.clone();
    NavEntryDecorator::new(
        move |content_key: SlotKey| popped.clear_child(&saveable_key(&content_key)),
        move |entry: NavEntry<T>| {
            let key = saveable_key(&entry.content_key());
            registry.LocalRetainedValuesStoreProvider(&key, || entry.Content());
        },
    )
}

/// A [`RetainedValuesStoreNavEntryDecorator`] of `registry` remembered across recompositions: by default of a
/// registry retained here, disposed of (every entry's values retired) when it is retired — when the composition
/// calling this goes for good. A registry of another lifespan can be given instead.
///
/// Kotlin: `rememberRetainedValuesStoreNavEntryDecorator(registry: RetainedValuesStoreRegistry = retainRetainedValuesStoreRegistry()): RetainedValuesStoreNavEntryDecorator<T>`
#[kompozable]
pub fn remember_retained_values_store_nav_entry_decorator<T: NavEntryKey>(
    #[default(retain_retained_values_store_registry())] registry: Rc<RetainedValuesStoreRegistry>,
) -> NavEntryDecorator<T> {
    let r = registry.clone();
    remember_keyed(RegistryIdentity(registry), move || RetainedValuesStoreNavEntryDecorator(r))
}

/// A registry compared by identity (Kotlin's `remember(registry)` of an object without `equals`).
struct RegistryIdentity(Rc<RetainedValuesStoreRegistry>);

impl PartialEq for RegistryIdentity {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
