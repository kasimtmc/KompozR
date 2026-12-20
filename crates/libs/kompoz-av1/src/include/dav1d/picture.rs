// Ported from rav1d (https://github.com/memorysafety/rav1d, commit 2e7216c20ac2a75de204d6c8d7268b75a45959b4),
// a Rust port of dav1d (https://code.videolan.org/videolan/dav1d); changed for KompozR (see README.md).
// Copyright © 2018-2019, VideoLAN and dav1d authors
// Copyright © 2023-2024, VideoLAN, dav1d authors, and Internet Security Research Group
// SPDX-License-Identifier: BSD-2-Clause (see LICENSE)

#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::c_int;
use std::hint::assert_unchecked;
use std::ptr::NonNull;
use std::sync::Arc;
use std::{array, mem};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout};

use crate::disjoint_mut::{AsMutPtr, DisjointImmutGuard, DisjointMut, DisjointMutGuard, SliceBounds};
use crate::error::Rav1dResult;
use crate::ffi_safe::FFISafe;
use crate::include::common::bitdepth::BitDepth;
use crate::include::dav1d::common::Rav1dDataProps;
use crate::include::dav1d::headers::{
    Rav1dContentLightLevel, Rav1dFrameHeader, Rav1dITUTT35, Rav1dMasteringDisplay, Rav1dPixelLayout,
    Rav1dSequenceHeader,
};
use crate::pixels::Pixels;
use crate::pool::MemPool;
use crate::strided::Strided;
use crate::with_offset::WithOffset;

// Number of bytes to align AND pad picture memory buffers by, so that SIMD
// implementations can over-read by a few bytes, and use aligned read/write
// instructions.
pub const RAV1D_PICTURE_ALIGNMENT: usize = 64;

// TODO(kkysen) Eventually the [`impl Default`] might not be needed.
#[derive(Clone, Default)]
#[repr(C)]
pub struct Rav1dPictureParameters {
    pub w: c_int,
    pub h: c_int,
    pub layout: Rav1dPixelLayout,
    pub bpc: u8,
}

#[derive(Clone, FromBytes, IntoBytes, Immutable, KnownLayout)]
#[repr(C, align(64))]
pub struct AlignedPixelChunk([u8; RAV1D_PICTURE_ALIGNMENT]);

const _: () = assert!(mem::align_of::<AlignedPixelChunk>() == RAV1D_PICTURE_ALIGNMENT);
const _: () = assert!(mem::size_of::<AlignedPixelChunk>() == RAV1D_PICTURE_ALIGNMENT);

/// The guaranteed length multiple of [`Rav1dPictureDataComponentInner`]s.
/// This is checked and [`assume`]d.
const RAV1D_PICTURE_GUARANTEED_MULTIPLE: usize = 64;

/// Actual [`Rav1dPictureData`]'s components should be multiples of this,
/// as this is guaranteed by [`Rav1dPicAllocator::alloc_picture_callback`],
/// though wrapped buffers may only be [`RAV1D_PICTURE_GUARANTEED_MULTIPLE`].
const RAV1D_PICTURE_MULTIPLE: usize = 64 * 64;

pub struct Rav1dPictureDataComponentInner {
    /// A ptr to the start of this slice of [`BitDepth::Pixel`]s*,
    /// even if [`Self::stride`] is negative.
    ///
    /// It is aligned to [`RAV1D_PICTURE_ALIGNMENT`].
    ptr: NonNull<u8>,

    /// The length of [`Self::ptr`] in [`u8`] bytes.
    ///
    /// It is a multiple of [`RAV1D_PICTURE_GUARANTEED_MULTIPLE`].
    len: usize,

    /// The stride of [`Self::ptr`] in [`u8`] bytes.
    stride: isize,
}

impl Rav1dPictureDataComponentInner {
    /// `len` and `stride` are in terms of [`u8`] bytes.
    ///
    /// # Safety
    ///
    /// `ptr`, `len`, and `stride` must follow the requirements of [`Dav1dPicAllocator::alloc_picture_callback`].
    unsafe fn new(ptr: Option<NonNull<u8>>, len: usize, stride: isize) -> Self {
        let ptr = match ptr {
            None => {
                return Self {
                    // Ensure it is aligned enough.
                    ptr: NonNull::<AlignedPixelChunk>::dangling().cast(),
                    len: 0,
                    stride,
                };
            }
            Some(ptr) => ptr,
        };

        assert!(len != 0); // If `len` was 0, `ptr` should've been `None`.
        assert!(ptr.cast::<AlignedPixelChunk>().is_aligned());

        let ptr = if stride < 0 {
            let ptr = ptr.as_ptr();
            // SAFETY: According to `Dav1dPicAllocator::alloc_picture_callback`,
            // if the `stride` is negative, this is how we get the start of the data.
            // `.offset(-stride)` puts us at one element past the end of the slice,
            // and `.sub(len)` puts us back at the start of the slice.
            let ptr = unsafe { ptr.offset(-stride).sub(len) };
            NonNull::new(ptr).unwrap()
        } else {
            ptr
        };
        // Guaranteed by `Rav1dPicAllocator::alloc_picture_data`.
        assert!(len.is_multiple_of(RAV1D_PICTURE_MULTIPLE));
        Self { ptr, len, stride }
    }

    /// # Safety
    ///
    /// As opposed to [`Self::new`], this is safe because `buf` is a `&mut` and thus unique,
    /// so it is sound to further subdivide it into disjoint `&mut`s.
    pub fn wrap_buf<BD: BitDepth>(buf: &mut [BD::Pixel], stride: usize) -> Self {
        let buf = IntoBytes::as_mut_bytes(buf);
        let ptr = NonNull::new(buf.as_mut_ptr()).unwrap();
        assert!(ptr.cast::<AlignedPixelChunk>().is_aligned());
        let len = buf.len();
        assert!(len % RAV1D_PICTURE_GUARANTEED_MULTIPLE == 0);
        let stride = (stride * mem::size_of::<BD::Pixel>()) as isize;
        Self { ptr, len, stride }
    }
}

// SAFETY: the pointer is to a plane of a buffer the `Rav1dPictureData` holding this component owns (unmoved, as long
// as it lives), and is accessed only through the `DisjointMut` around it, which keeps writes and reads of a range
// apart whatever the thread (rav1d's context, `Send` and `Sync` itself, hands pictures between its threads so).
unsafe impl Send for Rav1dPictureDataComponentInner {}
// SAFETY: as for `Send`.
unsafe impl Sync for Rav1dPictureDataComponentInner {}

// SAFETY: We only store the raw pointer, so we never materialize a `&mut`.
unsafe impl AsMutPtr for Rav1dPictureDataComponentInner {
    type Target = u8;

    #[inline] // Inline so callers can see the assume.
    unsafe fn as_mut_ptr(ptr: *mut Self) -> *mut Self::Target {
        // SAFETY: Safe to dereference by unsafe preconditions.
        // Since we don't store any `&mut`s, just a raw ptr, we can have a `&Self`.
        let this = unsafe { &*ptr };

        // Assume this so that the compiler knows `ptr` is aligned.
        // Normally we'd store this as a slice so the compiler would know,
        // but since it's a ptr due to `DisjointMut`, we explicitly assume it here.
        // SAFETY: We already checked this in `Self::new`.
        unsafe { assert_unchecked(this.ptr.cast::<AlignedPixelChunk>().is_aligned()) };

        this.ptr.as_ptr()
    }

    #[inline] // Inline so callers can see the assume.
    fn len(&self) -> usize {
        // SAFETY: We already checked this in `Self::new`.
        unsafe { assert_unchecked(self.len.is_multiple_of(RAV1D_PICTURE_GUARANTEED_MULTIPLE)) };
        self.len
    }
}

pub struct Rav1dPictureDataComponent(DisjointMut<Rav1dPictureDataComponentInner>);

impl Pixels for Rav1dPictureDataComponent {
    fn byte_len(&self) -> usize {
        self.0.len()
    }

    fn as_byte_mut_ptr(&self) -> *mut u8 {
        self.0.as_mut_ptr()
    }
}

impl Strided for Rav1dPictureDataComponent {
    fn stride(&self) -> isize {
        // SAFETY: We're only accessing the `stride` fields, not `ptr`.
        unsafe { (*self.0.inner()).stride }
    }
}

impl Rav1dPictureDataComponent {
    pub fn wrap_buf<BD: BitDepth>(buf: &mut [BD::Pixel], stride: usize) -> Self {
        Self(DisjointMut::new(Rav1dPictureDataComponentInner::wrap_buf::<BD>(buf, stride)))
    }

    pub fn pixel_offset<BD: BitDepth>(&self) -> usize {
        let stride = self.stride();
        if stride >= 0 {
            return 0;
        }
        BD::pxstride(self.byte_len() - (-stride) as usize)
    }

    pub fn with_offset<BD: BitDepth>(&self) -> Rav1dPictureDataComponentOffset<'_> {
        Rav1dPictureDataComponentOffset { data: self, offset: self.pixel_offset::<BD>() }
    }

    /// Strided ptr to [`u8`] bytes.
    fn as_strided_byte_mut_ptr(&self) -> *mut u8 {
        let ptr = self.0.as_mut_ptr();
        let stride = self.stride();
        if stride < 0 {
            // SAFETY: This puts `ptr` one element past the end of the slice of pixels.
            let ptr = unsafe { ptr.add(self.byte_len()) };
            // SAFETY: `stride` is negative and `-stride < len`, so this should stay in bounds.
            let ptr = unsafe { ptr.offset(stride) };
            ptr
        } else {
            ptr
        }
    }

    /// Strided ptr to [`BitDepth::Pixel`]s.
    pub fn as_strided_mut_ptr<BD: BitDepth>(&self) -> *mut BD::Pixel {
        // SAFETY: Transmutation is safe because we verify this with `zerocopy` in `Self::slice`.
        self.as_strided_byte_mut_ptr().cast()
    }

    /// Strided ptr to [`BitDepth::Pixel`]s.
    pub fn as_strided_ptr<BD: BitDepth>(&self) -> *const BD::Pixel {
        self.as_strided_mut_ptr::<BD>().cast_const()
    }

    pub fn copy_from(&self, src: &Self) {
        let dst = &mut *self.0.index_mut(..);
        let src = &*src.0.index(..);
        dst.clone_from_slice(src);
    }

    #[inline] // Inline to see bounds checks in order to potentially elide them.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn index<'a, BD: BitDepth>(
        &'a self,
        index: usize,
    ) -> DisjointImmutGuard<'a, Rav1dPictureDataComponentInner, BD::Pixel> {
        self.0.element_as(index)
    }

    #[inline] // Inline to see bounds checks in order to potentially elide them.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn index_mut<'a, BD: BitDepth>(
        &'a self,
        index: usize,
    ) -> DisjointMutGuard<'a, Rav1dPictureDataComponentInner, BD::Pixel> {
        self.0.mut_element_as(index)
    }

    #[inline] // Inline to see bounds checks in order to potentially elide them.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn slice<'a, BD, I>(&'a self, index: I) -> DisjointImmutGuard<'a, Rav1dPictureDataComponentInner, [BD::Pixel]>
    where
        BD: BitDepth,
        I: SliceBounds,
    {
        self.0.slice_as(index)
    }

    #[inline] // Inline to see bounds checks in order to potentially elide them.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn slice_mut<'a, BD, I>(&'a self, index: I) -> DisjointMutGuard<'a, Rav1dPictureDataComponentInner, [BD::Pixel]>
    where
        BD: BitDepth,
        I: SliceBounds,
    {
        self.0.mut_slice_as(index)
    }
}

pub type Rav1dPictureDataComponentOffset<'a> = WithOffset<&'a Rav1dPictureDataComponent>;
pub type FFISafeRav1dPictureDataComponentOffset<'a> = WithOffset<*const FFISafe<'a, Rav1dPictureDataComponent>>;

impl<'a> Rav1dPictureDataComponentOffset<'a> {
    #[inline] // Inline to see bounds checks in order to potentially elide them.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn index<BD: BitDepth>(&self) -> DisjointImmutGuard<'a, Rav1dPictureDataComponentInner, BD::Pixel> {
        self.data.index::<BD>(self.offset)
    }

    #[inline] // Inline to see bounds checks in order to potentially elide them.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn index_mut<BD: BitDepth>(&self) -> DisjointMutGuard<'a, Rav1dPictureDataComponentInner, BD::Pixel> {
        self.data.index_mut::<BD>(self.offset)
    }

    #[inline] // Inline to see bounds checks in order to potentially elide them.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn slice<BD: BitDepth>(
        &self,
        len: usize,
    ) -> DisjointImmutGuard<'a, Rav1dPictureDataComponentInner, [BD::Pixel]> {
        self.data.slice::<BD, _>((self.offset.., ..len))
    }

    #[inline] // Inline to see bounds checks in order to potentially elide them.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn slice_mut<BD: BitDepth>(
        &self,
        len: usize,
    ) -> DisjointMutGuard<'a, Rav1dPictureDataComponentInner, [BD::Pixel]> {
        self.data.slice_mut::<BD, _>((self.offset.., ..len))
    }
}

pub struct Rav1dPictureData {
    pub data: [Rav1dPictureDataComponent; 3],
    /// The buffer the planes are in: `len` bytes from `base` (`data`'s pointers are made from it).
    buf: Vec<u8>,
    base: PlanesBase,
    len: usize,
    /// Where each plane starts in those `len` bytes.
    plane_offsets: [usize; 3],
    pool: Arc<MemPool<u8>>,
}

impl Rav1dPictureData {
    /// The planes' bytes, one after the other (where each starts: [`Self::plane_offsets`]).
    ///
    /// Only for a picture the decoder is done with (an output picture: decoded, its film grain applied): while a
    /// frame is being decoded its planes are written through `data`.
    pub(crate) fn bytes(&self) -> &[u8] {
        // SAFETY: `base` points to `len` initialized bytes (`MemPool::pop_init`) of `buf`, which lives (unmoved)
        // as long as `self`; they are only written through `data`'s pointers (made from `base`) while the picture
        // is decoded, which an output picture no longer is.
        unsafe { std::slice::from_raw_parts(self.base.0.as_ptr(), self.len) }
    }

    /// The allocator this picture's buffer came from.
    pub(crate) fn allocator(&self) -> Rav1dPicAllocator {
        Rav1dPicAllocator { pool: Arc::clone(&self.pool) }
    }

    /// Where each plane starts in [`Self::bytes`].
    pub(crate) fn plane_offsets(&self) -> [usize; 3] {
        self.plane_offsets
    }
}

/// [`Rav1dPictureData`]'s planes' start.
struct PlanesBase(NonNull<u8>);

// SAFETY: a pointer into the picture's own buffer, shared as the planes' `DisjointMut`s are (only read through it
// once the picture is decoded).
unsafe impl Send for PlanesBase {}
// SAFETY: as above.
unsafe impl Sync for PlanesBase {}

impl Drop for Rav1dPictureData {
    fn drop(&mut self) {
        self.pool.push(mem::take(&mut self.buf));
    }
}

// TODO(kkysen) Eventually the [`impl Default`] might not be needed.
// It's needed currently for a [`mem::take`] that simulates a move,
// but once everything is Rusty, we may not need to clear the `dst` anymore.
// This also applies to the `#[derive(Default)]`
// on [`Rav1dPictureParameters`] and [`Rav1dPixelLayout`].
#[derive(Clone, Default)]
#[repr(C)]
pub struct Rav1dPicture {
    pub seq_hdr: Option<Arc<Rav1dSequenceHeader>>,
    pub frame_hdr: Option<Arc<Rav1dFrameHeader>>,
    pub data: Option<Arc<Rav1dPictureData>>,
    pub stride: [isize; 2],
    pub p: Rav1dPictureParameters,
    pub m: Rav1dDataProps,
    pub content_light: Option<Arc<Rav1dContentLightLevel>>,
    pub mastering_display: Option<Arc<Rav1dMasteringDisplay>>,
    pub itut_t35: Arc<Box<[Rav1dITUTT35]>>,
}

impl Rav1dPicture {
    pub fn lf_offsets<BD: BitDepth>(&self, y: c_int) -> [Rav1dPictureDataComponentOffset<'_>; 3] {
        // Init loopfilter offsets. Point the chroma offsets in 4:0:0 to the luma
        // plane here to avoid having additional in-loop branches in various places.
        // We never use those values, so it doesn't really matter what they point
        // at, as long as the offsets are valid.
        let layout = self.p.layout;
        let has_chroma = layout != Rav1dPixelLayout::I400;
        let data = &self.data.as_ref().unwrap().data;
        array::from_fn(|i| {
            let data = &data[has_chroma as usize * i];
            let ss_ver = layout == Rav1dPixelLayout::I420 && i != 0;
            data.with_offset::<BD>() + (y as isize * data.pixel_stride::<BD>() >> ss_ver as u8)
        })
    }
}

/// Where pictures' buffers come from: a pool of them, each buffer going back to it when its picture is dropped
/// (rav1d's default allocator, without the C API's custom allocator callbacks).
#[derive(Clone, Default)]
pub struct Rav1dPicAllocator {
    pool: Arc<MemPool<u8>>,
}

impl Rav1dPicAllocator {
    pub fn alloc_picture_data(
        &self,
        w: c_int,
        h: c_int,
        seq_hdr: Arc<Rav1dSequenceHeader>,
        frame_hdr: Option<Arc<Rav1dFrameHeader>>,
    ) -> Rav1dResult<Rav1dPicture> {
        let p = Rav1dPictureParameters { w, h, layout: seq_hdr.layout, bpc: 8 + 2 * seq_hdr.hbd };

        // The planes' strides: the width aligned to 128 pixels, not a multiple of 1024 bytes (cache aliasing).
        let hbd = (p.bpc > 8) as c_int;
        let aligned_w = p.w + 127 & !127;
        let has_chroma = p.layout != Rav1dPixelLayout::I400;
        let ss_hor = (p.layout != Rav1dPixelLayout::I444) as c_int;
        let mut y_stride = (aligned_w << hbd) as isize;
        let mut uv_stride = if has_chroma { y_stride >> ss_hor } else { 0 };
        if y_stride & 1023 == 0 {
            y_stride += RAV1D_PICTURE_ALIGNMENT as isize;
        }
        if uv_stride & 1023 == 0 && has_chroma {
            uv_stride += RAV1D_PICTURE_ALIGNMENT as isize;
        }
        let stride = [y_stride, uv_stride];
        let [y_sz, uv_sz] = p.pic_len(stride);
        let pic_size = y_sz + 2 * uv_sz;

        // The planes one after the other in one buffer, aligned, padded by `RAV1D_PICTURE_ALIGNMENT` bytes (SIMD
        // over-reads), initialized (a new buffer zeroed, a reused one as it was).
        let pic_cap = pic_size + RAV1D_PICTURE_ALIGNMENT;
        // TODO fallible allocation
        let mut buf = self.pool.pop_init(pic_cap, 0);
        let offset = buf.as_ptr().align_offset(RAV1D_PICTURE_ALIGNMENT);
        let base = NonNull::new(buf[offset..][..pic_size].as_mut_ptr()).unwrap();
        let starts = [0, y_sz, y_sz + uv_sz];
        let lens = [y_sz, uv_sz, uv_sz];

        // TODO fallible allocation
        let data = Arc::new(Rav1dPictureData {
            data: array::from_fn(|i| {
                let len = lens[i];
                // SAFETY: `starts[i] + len <= pic_size`, in the buffer's `offset..offset + pic_size`.
                let ptr = (len != 0).then(|| unsafe { base.add(starts[i]) });
                let stride = stride[(i != 0) as usize];
                // SAFETY: `ptr` is `RAV1D_PICTURE_ALIGNMENT`-aligned (the base is, and `y_sz` and `uv_sz` are
                // multiples of the strides, themselves multiples of it), `len` bytes of the buffer, which lives
                // (unmoved: only the `Vec` is moved) as long as the `Rav1dPictureData`.
                let component = unsafe { Rav1dPictureDataComponentInner::new(ptr, len, stride) };
                Rav1dPictureDataComponent(DisjointMut::new(component))
            }),
            buf,
            base: PlanesBase(base),
            len: pic_size,
            plane_offsets: starts,
            pool: Arc::clone(&self.pool),
        });
        Ok(Rav1dPicture { p, stride, data: Some(data), seq_hdr: Some(seq_hdr), frame_hdr, ..Default::default() })
    }
}
