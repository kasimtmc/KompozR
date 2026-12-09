// Ported from rav1d (https://github.com/memorysafety/rav1d, commit 2e7216c20ac2a75de204d6c8d7268b75a45959b4),
// a Rust port of dav1d (https://code.videolan.org/videolan/dav1d); changed for KompozR (see README.md).
// Copyright © 2018-2019, VideoLAN and dav1d authors
// Copyright © 2023-2024, VideoLAN, dav1d authors, and Internet Security Research Group
// SPDX-License-Identifier: BSD-2-Clause (see LICENSE)

/// Iterate through `iter` starting at index `start`
/// and then wrapping around to `start` again.
pub fn wrapping_iter<I, T>(iter: I, start: usize) -> impl Iterator<Item = T>
where
    I: Iterator<Item = T> + Clone,
{
    iter.clone().skip(start).chain(iter.take(start))
}
