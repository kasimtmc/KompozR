//! A local `var` Kotlin's lambdas and local functions share (stage 14): [`Ref`].
//!
//! Kotlin's lambda captures a local `var` by reference: what it assigns is the local's new value outside, what
//! the code outside assigns it sees. A Rust closure the callee keeps (`onClick`, a coroutine, a local function)
//! can't borrow the local, so the Kotlin syntax holds such a `var` — one a kept lambda or a local function assigns —
//! in a `Ref`, a shared cell: the closure captures a clone of it (the same cell), reads and writes go through it
//! (`KtDelegate::get_value`, `KtMutableDelegate::set_value`, as a delegated local's do).

use super::delegate::{KtDelegate, KtMutableDelegate};
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// A local `var` shared by the lambdas that capture it (see the module's doc); clones are the same variable.
pub struct Ref<T>(Rc<RefCell<T>>);

impl<T> Ref<T> {
    /// The variable, holding `value`.
    pub fn new(value: T) -> Ref<T> {
        Ref(Rc::new(RefCell::new(value)))
    }

    /// Assigns it.
    pub fn set(&self, value: T) {
        *self.0.borrow_mut() = value;
    }

    /// What `f` gives of its value, lent.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.0.borrow())
    }

    /// Changes its value in place (`list.add(x)` on a captured list).
    pub fn with_mut<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }
}

impl<T: Clone> Ref<T> {
    /// Its value (a clone: Kotlin's reference to the object it holds).
    pub fn get(&self) -> T {
        self.0.borrow().clone()
    }
}

impl<T> Clone for Ref<T> {
    fn clone(&self) -> Self {
        Ref(self.0.clone())
    }
}

impl<T: fmt::Debug> fmt::Debug for Ref<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.borrow().fmt(f)
    }
}

impl<T: Clone> KtDelegate for Ref<T> {
    type Value = T;
    fn get_value(&self) -> T {
        self.get()
    }
}

impl<T: Clone> KtMutableDelegate for Ref<T> {
    fn set_value(&self, value: T) {
        self.set(value);
    }
}

/// A property's backing field (Kotlin's `field` in its accessors) read and set as a delegate is.
impl<T: Clone> KtDelegate for super::KtVar<T> {
    type Value = T;
    fn get_value(&self) -> T {
        self.get()
    }
}

impl<T: Clone> KtMutableDelegate for super::KtVar<T> {
    fn set_value(&self, value: T) {
        self.set(value);
    }
}

// ---- What a local class captures (stage 16 K3) ----

crate::tls::thread_local! {
    /// The captures of the local classes being constructed, innermost last (see [`capturing`]).
    static CAPTURING: RefCell<Vec<Rc<dyn std::any::Any>>> = const { RefCell::new(Vec::new()) };
}

/// While alive, the captures a construction of a local class gives it (see [`capturing`]).
#[must_use = "the captures are given while the guard lives"]
pub struct Capturing(());

impl Drop for Capturing {
    fn drop(&mut self) {
        CAPTURING.with(|c| c.borrow_mut().pop());
    }
}

/// Gives `env` — a local class's captures of its function's locals (Kotlin's local class sees them: its `val`s'
/// values, its `var`s shared in a [`Ref`]) — to the constructions of that class until the guard is dropped. The
/// Kotlin syntax writes `{ let _g = capturing(Env { … }); Class(…) }` where a local class that uses its function's
/// locals is constructed (the class's own constructor, a secondary one, a subclass's base part read them with
/// [`captured`]), so neither its constructor's parameters nor its callers' named arguments change.
pub fn capturing<E: 'static>(env: E) -> Capturing {
    CAPTURING.with(|c| c.borrow_mut().push(Rc::new(env)));
    Capturing(())
}

/// The captures of type `E` the innermost construction of a local class was given (see [`capturing`]).
///
/// # Panics
/// Outside such a construction (the Kotlin syntax gives them at each one).
pub fn captured<E: Clone + 'static>() -> E {
    CAPTURING.with(|c| {
        c.borrow()
            .iter()
            .rev()
            .find_map(|e| e.downcast_ref::<E>().cloned())
            .expect("a local class constructed where its captures are given (`kt::capturing`)")
    })
}

/// A data class's captures (see [`capturing`]): not part of its value — equal, hashed and shown as nothing, so
/// `==`, `hashCode()` and `toString()` stay Kotlin's (of the constructor's properties).
#[derive(Clone)]
pub struct Captured<E>(pub E);

impl<E> PartialEq for Captured<E> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<E> Eq for Captured<E> {}

impl<E> std::hash::Hash for Captured<E> {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

impl<E> fmt::Debug for Captured<E> {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Ok(())
    }
}
