package guide.platform

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.qr.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// A pairing screen: this device's link as a QR code (qrose's rounded pixels and round eyes, in green), and a button
// that scans the other device's code instead; the scanner asks for the camera itself.
@Kompozable
fun Pairing(link: String) {
    var scanning by remember { mutableStateOf(false) }
    var paired by remember { mutableStateOf("") }
    val code = rememberQrCodePainter(link) {
        shapes {
            darkPixel = QrPixelShape.roundCorners()
            ball = QrBallShape.circle()
        }
        colors {
            dark = QrBrush.solid(Color(0xFF1B5E20))
        }
    }
    Column {
        if (scanning) {
            QrScanner(onResult = { paired = it.text; scanning = false }, onCancel = { scanning = false },
                      modifier = Modifier.size(300.dp))
        } else {
            Image(code, contentDescription = "Pairing code", modifier = Modifier.size(200.dp))
            Button(onClick = { scanning = true }) { Text("Scan") }
        }
        if (paired.isNotEmpty()) Text("Paired with $paired")
    }
}
