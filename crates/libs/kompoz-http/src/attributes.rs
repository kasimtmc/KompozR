//! Typed values a request carries for the plugins (Ktor's `Attributes` and `AttributeKey`): a request's per-request
//! timeouts, its progress listeners, what a plugin marks it with (Auth's refresh request, a retry's count).

use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

/// The key of a value of type `T` (Ktor's `AttributeKey<T>(name)`): its name is unique among the keys of a request.
///
/// Kotlin: `AttributeKey<T>(name: String)`
pub struct AttributeKey<T> {
    pub name: &'static str,
    _t: PhantomData<fn() -> T>,
}

impl<T> AttributeKey<T> {
    pub const fn new(name: &'static str) -> AttributeKey<T> {
        AttributeKey { name, _t: PhantomData }
    }
}

impl<T> Clone for AttributeKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for AttributeKey<T> {}

impl<T> fmt::Debug for AttributeKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AttributeKey: {}", self.name)
    }
}

/// Values by their [`AttributeKey`]s (Ktor's `Attributes`): a request builder's, copied with it.
///
/// Kotlin: `Attributes`
#[derive(Clone, Default)]
pub struct Attributes {
    values: HashMap<&'static str, Arc<dyn Any + Send + Sync>>,
}

impl Attributes {
    pub fn new() -> Attributes {
        Attributes::default()
    }

    /// `value` under `key` (another under it replaced).
    pub fn put<T: Send + Sync + 'static>(&mut self, key: AttributeKey<T>, value: T) {
        self.values.insert(key.name, Arc::new(value));
    }

    /// The value under `key` (Ktor's `getOrNull`).
    pub fn get<T: Send + Sync + 'static>(&self, key: AttributeKey<T>) -> Option<&T> {
        self.values.get(key.name).and_then(|v| v.downcast_ref::<T>())
    }

    /// Whether there is a value under `key`.
    pub fn contains<T>(&self, key: AttributeKey<T>) -> bool {
        self.values.contains_key(key.name)
    }

    /// The value under `key` taken away.
    pub fn remove<T>(&mut self, key: AttributeKey<T>) {
        self.values.remove(key.name);
    }

    /// The value under `key`, put there by `make` first where there is none (Ktor's `computeIfAbsent`).
    pub fn compute_if_absent<T: Send + Sync + 'static>(
        &mut self,
        key: AttributeKey<T>,
        make: impl FnOnce() -> T,
    ) -> &T {
        let entry = self.values.entry(key.name).or_insert_with(|| Arc::new(make()));
        entry.downcast_ref::<T>().expect("an attribute of another type under the key")
    }

    /// The keys' names.
    pub fn names(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = self.values.keys().copied().collect();
        names.sort_unstable();
        names
    }

    /// `other`'s values under the keys this has none under (Ktor's `putAll` of the missing ones).
    pub fn put_missing(&mut self, other: &Attributes) {
        for (name, value) in &other.values {
            self.values.entry(name).or_insert_with(|| value.clone());
        }
    }
}

impl fmt::Debug for Attributes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.names()).finish()
    }
}
