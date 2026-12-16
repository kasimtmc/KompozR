package guide.platform

import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// A tool that draws with Direct3D 11 on Windows (elsewhere, and where it can't be had, the platform's own order).
fun toolMain() = application(gpuBackend = GpuBackend.Direct3D11, gpuFallback = GpuFallback.Auto) { Tool() }

// Its window.
@Kompozable
fun ApplicationScope.Tool() {
    Window(onCloseRequest = ::exitApplication, title = "Tool") { DrawnWith() }
}

// What draws it, for its about box.
@Kompozable
fun DrawnWith() {
    Text("Drawn with: " + activeGpuName())
}
