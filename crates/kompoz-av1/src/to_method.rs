// KompozR's own part of kompoz-av1 (not from rav1d), under the crate's license.
// SPDX-License-Identifier: BSD-2-Clause (see LICENSE)

//! `value.to::<T>()`: [`Into`] with the target named at the call (in place of the `to_method` crate rav1d uses).

pub trait To {
    #[inline(always)]
    fn to<T>(self) -> T
    where
        Self: Into<T>,
    {
        self.into()
    }
}

impl<S> To for S {}
