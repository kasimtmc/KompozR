// Ported from rav1d (https://github.com/memorysafety/rav1d, commit 2e7216c20ac2a75de204d6c8d7268b75a45959b4),
// a Rust port of dav1d (https://code.videolan.org/videolan/dav1d); changed for KompozR (see README.md).
// Copyright © 2018-2019, VideoLAN and dav1d authors
// Copyright © 2023-2024, VideoLAN, dav1d authors, and Internet Security Research Group
// SPDX-License-Identifier: BSD-2-Clause (see LICENSE)

#![deny(unsafe_op_in_unsafe_fn)]

use crate::c_arc::CArc;
use crate::include::dav1d::common::Rav1dDataProps;
use crate::include::dav1d::data::Rav1dData;

impl From<CArc<[u8]>> for Rav1dData {
    fn from(data: CArc<[u8]>) -> Self {
        let size = data.len();
        Self { data: Some(data), m: Rav1dDataProps { size, ..Default::default() } }
    }
}

impl AsRef<[u8]> for Rav1dData {
    fn as_ref(&self) -> &[u8] {
        match &self.data {
            Some(data) => data.as_ref(),
            None => &[],
        }
    }
}
