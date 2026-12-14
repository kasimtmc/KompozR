//! (stage 19) kompoz-qr in Kotlin's syntax, as qrose's README writes its painter: `rememberQrCodePainter(data) {
//! shapes { … }; colors { … } }`, the companions' shapes and brushes, `QrOptions { … }`, and QrScanner beside it
//! (a host without a camera: it says so).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

kompoz! {
    @Kompozable
    fun Pairing(code: String) {
        var scanning by remember { mutableStateOf(false) }
        var read by remember { mutableStateOf("") }
        val painter = rememberQrCodePainter(code) {
            shapes {
                darkPixel = QrPixelShape.roundCorners()
                ball = QrBallShape.circle()
                frame = QrFrameShape.roundCorners(0.25f)
            }
            colors {
                dark = QrBrush.solid(Color(0xFF1B5E20))
            }
            errorCorrectionLevel = QrErrorCorrectionLevel.High
        }
        val options = QrOptions {
            shapes(centralSymmetry = false) {
                darkPixel = QrPixelShape.circle(size = 0.9f)
            }
        }
        val plain = rememberQrCodePainter(code, options = options)
        Column {
            Image(painter, contentDescription = "QR", modifier = Modifier.size(200.dp))
            Image(plain, contentDescription = "QR 2", modifier = Modifier.size(100.dp))
            Text("okunan: $read")
            Text("boyut: ${painter.intrinsicSize.width.toInt()}")
            if (scanning) {
                QrScanner(onResult = { read = it.text; scanning = false }, onCancel = { scanning = false }, modifier = Modifier.size(300.dp))
            } else {
                Button(onClick = { scanning = true }) { Text("Tara") }
            }
        }
    }
}

#[test]
fn qrose_and_the_scanner_in_kotlin() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| Pairing("airlink://pair?k=42".to_string())));
    rule.on_node_with_content_description("QR").assert_exists();
    rule.on_node_with_text("okunan: ").assert_exists();
    rule.on_node_with_text("Tara").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("There is no camera to scan with.").assert_exists();
    rule.on_node_with_content_description("Close").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("Tara").assert_exists();
}
