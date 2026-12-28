@Kompozable
fun C(code: String) {
    val p = rememberQrCodePainter(code) {
        shapes { darkPixel = QrPixelShape.circle(); ball = QrBallShape.roundCorners(0.25f) }
        colors { dark = QrBrush.solid(Color(0xFF1B5E20)) }
        logo { size = 0.2f; padding = QrLogoPadding.Natural(0.1f) }
        errorCorrectionLevel = QrErrorCorrectionLevel.High
    }
    val o = QrOptions { shapes(centralSymmetry = false) { darkPixel = QrPixelShape.circle(size = 0.9f) } }
}
