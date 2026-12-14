//! QR codes (stage 19): drawn as alexzhirkevich's qrose draws them (the QR code painter Compose apps use; Compose
//! has none), and read from a camera or a picture.
//!
//! ```text
//! val painter = rememberQrCodePainter("https://kompozr.dev") {
//!     shapes { darkPixel = QrPixelShape.roundCorners(); ball = QrBallShape.circle() }
//!     colors { dark = QrBrush.solid(Color(0xFF1B5E20)) }
//! }
//! Image(painter, contentDescription = "QR code", modifier = Modifier.size(200.dp))
//!
//! QrScanner(onResult = { pair(it.text) }, onCancel = { navigateUp() })
//! ```
//!
//! Its encoder and decoder are its own, in pure Rust (ISO/IEC 18004): versions 1 to 40, levels L, M, Q and H,
//! numeric, alphanumeric, byte and ECI segments, the mask of least penalty; finder patterns found in a picture under
//! perspective, alignment patterns, the format's and version's codes, Reed–Solomon's correction, UTF-8 or Latin-1
//! text. [`QrScanner`] shows the camera (kompoz-ui's [`Camera`](kompoz_ui::camera::Camera)) and reads each frame as
//! it comes, asking for the camera's permission itself.

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

mod decode;
mod encode;
mod gf;
// (Kotlin's toString() of its enums: `cargo xtask kotlin-index` writes it)
mod kotlin_names;
mod options;
mod painter;
mod scanner;
mod tables;

pub use decode::{QrScanResult, decode_qr_code, decode_qr_codes, decode_qr_codes_luminance, luminance_of_rgba};
pub use encode::{QrCode, QrEncodeError, QrErrorCorrection, QrMaskPattern, QrMode, QrSegment};
pub use options::*;
pub use painter::{
    QrCodePainter, remember_qr_code_painter, remember_qr_code_painter_flat, remember_qr_code_painter_options,
    remember_qr_code_painter_parts,
};
pub use scanner::{QrScanner, QrScannerStrings};

pub mod prelude {
    pub use crate::{
        Neighbors, QrBackground, QrBackgroundBuilderScope, QrBallShape, QrBrush, QrBrushMode, QrCodePainter,
        QrCodeShape, QrColors, QrColorsBuilderScope, QrErrorCorrectionLevel, QrFrameShape, QrLogo, QrLogoBuilderScope,
        QrLogoPadding, QrLogoShape, QrOptions, QrOptionsBuilderScope, QrPixelShape, QrScanResult, QrScanner,
        QrScannerStrings, QrShapes, QrShapesBuilderScope, decode_qr_code, decode_qr_codes, qr_options,
        remember_qr_code_painter, remember_qr_code_painter_flat, remember_qr_code_painter_options,
        remember_qr_code_painter_parts,
    };
    // (QrScanner's camera: whether there is one, which one)
    pub use kompoz_ui::camera::{CameraFacing, LocalCamera};
}
