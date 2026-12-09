// Ported from rav1d (https://github.com/memorysafety/rav1d, commit 2e7216c20ac2a75de204d6c8d7268b75a45959b4),
// a Rust port of dav1d (https://code.videolan.org/videolan/dav1d); changed for KompozR (see README.md).
// Copyright © 2018-2019, VideoLAN and dav1d authors
// Copyright © 2023-2024, VideoLAN, dav1d authors, and Internet Security Research Group
// SPDX-License-Identifier: BSD-2-Clause (see LICENSE)

use crate::disjoint_mut::{AsMutPtr, DisjointMut};
use crate::include::dav1d::picture::Rav1dPictureDataComponent;
use crate::pixels::Pixels;
use crate::strided::{Strided, WithStride};
use crate::with_offset::WithOffset;

pub enum PicOrBuf<'a, T: AsMutPtr<Target = u8>> {
    Pic(&'a Rav1dPictureDataComponent),
    Buf(WithStride<&'a DisjointMut<T>>),
}

/// Manual `impl` since `T: Clone` is not required.
impl<'a, T: AsMutPtr<Target = u8>> Clone for PicOrBuf<'a, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, T: AsMutPtr<Target = u8>> Copy for PicOrBuf<'a, T> {}

impl<'a, T: AsMutPtr<Target = u8>> Pixels for PicOrBuf<'a, T> {
    fn byte_len(&self) -> usize {
        match self {
            Self::Pic(pic) => pic.byte_len(),
            Self::Buf(buf) => buf.byte_len(),
        }
    }

    fn as_byte_mut_ptr(&self) -> *mut u8 {
        match self {
            Self::Pic(pic) => pic.as_byte_mut_ptr(),
            Self::Buf(buf) => buf.as_byte_mut_ptr(),
        }
    }
}

impl<'a, T: AsMutPtr<Target = u8>> Strided for PicOrBuf<'a, T> {
    fn stride(&self) -> isize {
        match self {
            Self::Pic(pic) => pic.stride(),
            Self::Buf(buf) => buf.stride(),
        }
    }
}

impl<'a, T: AsMutPtr<Target = u8>> WithOffset<PicOrBuf<'a, T>> {
    pub fn pic(pic: WithOffset<&'a Rav1dPictureDataComponent>) -> Self {
        Self { data: PicOrBuf::Pic(pic.data), offset: pic.offset }
    }

    pub fn buf(buf: WithOffset<WithStride<&'a DisjointMut<T>>>) -> Self {
        Self { data: PicOrBuf::Buf(buf.data), offset: buf.offset }
    }
}
