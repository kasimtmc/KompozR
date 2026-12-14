package guide.platform

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// A photo button that needs the camera: asked for on the first press, a word on why after a no, the app's settings
// after a no for good. As the user comes back from the settings, the status is read again.
@Kompozable
fun PhotoButton() {
    val camera = rememberPermissionState(Manifest.permission.CAMERA)
    val permissions = LocalPermissions.current
    Column {
        when {
            camera.status.isGranted -> Text("Camera ready")
            camera.status.shouldShowRationale -> {
                Text("The camera takes the photo")
                Button(onClick = { camera.launchPermissionRequest() }) { Text("Ask again") }
            }
            camera.status.isPermanentlyDenied ->
                Button(onClick = { permissions.openAppSettings() }) { Text("Open settings") }
            else -> Button(onClick = { camera.launchPermissionRequest() }) { Text("Take a photo") }
        }
    }
}
