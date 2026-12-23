package guide.platform

import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.*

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
