// KompozR's own part of kompoz-av1 (not from rav1d), under the crate's license.
// SPDX-License-Identifier: BSD-2-Clause (see LICENSE)

//! A small typed atomic over the standard library's atomics (in place of the `atomig` crate rav1d uses): a value
//! of type `T` kept as its packed representation (`T::Repr`, a primitive with a std atomic). Only the loads and
//! stores the decoder needs.

use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::sync::atomic::{
    AtomicBool, AtomicI16, AtomicI32, AtomicI8, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering,
};

/// A primitive with a std atomic.
pub trait AtomicRepr: Copy {
    type Impl: Send + Sync;
    fn new_impl(value: Self) -> Self::Impl;
    fn load(atomic: &Self::Impl, order: Ordering) -> Self;
    fn store(atomic: &Self::Impl, value: Self, order: Ordering);
    fn compare_exchange(
        atomic: &Self::Impl,
        current: Self,
        new: Self,
        success: Ordering,
        failure: Ordering,
    ) -> Result<Self, Self>;
}

/// A type that can be kept in an [`Atomic`]: packed to and unpacked from a primitive.
pub trait Atom: Copy {
    type Repr: AtomicRepr;
    fn pack(self) -> Self::Repr;
    fn unpack(src: Self::Repr) -> Self;
}

macro_rules! primitive {
    ($($t:ty => $a:ty),* $(,)?) => {$(
        impl AtomicRepr for $t {
            type Impl = $a;
            #[inline(always)]
            fn new_impl(value: Self) -> $a {
                <$a>::new(value)
            }
            #[inline(always)]
            fn load(atomic: &$a, order: Ordering) -> Self {
                atomic.load(order)
            }
            #[inline(always)]
            fn store(atomic: &$a, value: Self, order: Ordering) {
                atomic.store(value, order)
            }
            #[inline(always)]
            fn compare_exchange(
                atomic: &$a,
                current: Self,
                new: Self,
                success: Ordering,
                failure: Ordering,
            ) -> Result<Self, Self> {
                atomic.compare_exchange(current, new, success, failure)
            }
        }
        impl Atom for $t {
            type Repr = $t;
            #[inline(always)]
            fn pack(self) -> $t {
                self
            }
            #[inline(always)]
            fn unpack(src: $t) -> Self {
                src
            }
        }
    )*};
}

primitive!(
    bool => AtomicBool,
    u8 => AtomicU8,
    i8 => AtomicI8,
    u16 => AtomicU16,
    i16 => AtomicI16,
    u32 => AtomicU32,
    i32 => AtomicI32,
    u64 => AtomicU64,
);

impl Atom for [i8; 4] {
    type Repr = u32;
    #[inline(always)]
    fn pack(self) -> u32 {
        u32::from_ne_bytes(self.map(|v| v as u8))
    }
    #[inline(always)]
    fn unpack(src: u32) -> Self {
        src.to_ne_bytes().map(|v| v as i8)
    }
}

impl Atom for [i16; 4] {
    type Repr = u64;
    #[inline(always)]
    fn pack(self) -> u64 {
        let [a, b, c, d] = self.map(|v| v as u16 as u64);
        a | b << 16 | c << 32 | d << 48
    }
    #[inline(always)]
    fn unpack(src: u64) -> Self {
        [0, 16, 32, 48].map(|shift| (src >> shift) as u16 as i16)
    }
}

impl Atom for Option<NonZeroU32> {
    type Repr = u32;
    #[inline(always)]
    fn pack(self) -> u32 {
        self.map_or(0, NonZeroU32::get)
    }
    #[inline(always)]
    fn unpack(src: u32) -> Self {
        NonZeroU32::new(src)
    }
}

/// An atomic `T`.
pub struct Atomic<T: Atom> {
    inner: <T::Repr as AtomicRepr>::Impl,
    _marker: PhantomData<T>,
}

impl<T: Atom> Atomic<T> {
    #[inline(always)]
    pub fn new(value: T) -> Self {
        Self { inner: T::Repr::new_impl(value.pack()), _marker: PhantomData }
    }

    #[inline(always)]
    pub fn load(&self, order: Ordering) -> T {
        T::unpack(T::Repr::load(&self.inner, order))
    }

    #[inline(always)]
    pub fn store(&self, value: T, order: Ordering) {
        T::Repr::store(&self.inner, value.pack(), order)
    }
}

impl<T: Atom> Atomic<T> {
    #[inline(always)]
    pub fn compare_exchange(&self, current: T, new: T, success: Ordering, failure: Ordering) -> Result<T, T> {
        T::Repr::compare_exchange(&self.inner, current.pack(), new.pack(), success, failure)
            .map(T::unpack)
            .map_err(T::unpack)
    }
}

impl<T: Atom + Default> Default for Atomic<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_round_trip() {
        let a = Atomic::new([-1i16, 2, -3, 32767]);
        assert_eq!(a.load(Ordering::Relaxed), [-1, 2, -3, 32767]);
        a.store([i16::MIN, 0, 1, -2], Ordering::Relaxed);
        assert_eq!(a.load(Ordering::Relaxed), [i16::MIN, 0, 1, -2]);
        let b = Atomic::new([-128i8, 127, 0, -1]);
        assert_eq!(b.load(Ordering::Relaxed), [-128, 127, 0, -1]);
        let c = Atomic::new(NonZeroU32::new(7));
        assert_eq!(c.load(Ordering::Relaxed), NonZeroU32::new(7));
        c.store(None, Ordering::Relaxed);
        assert_eq!(c.load(Ordering::Relaxed), None);
    }
}
