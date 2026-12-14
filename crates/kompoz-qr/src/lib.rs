//! QR codes.

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

mod decode;
mod encode;
mod gf;
mod tables;

pub use decode::{QrScanResult, decode_qr_code, decode_qr_codes, decode_qr_codes_luminance, luminance_of_rgba};
pub use encode::{QrCode, QrEncodeError, QrErrorCorrection, QrMaskPattern, QrMode, QrSegment};
