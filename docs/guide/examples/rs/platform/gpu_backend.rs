use kompoz::prelude::*;

// A tool that draws with Direct3D 11 on Windows (elsewhere, and where it can't be had, the platform's own order).
#[allow(dead_code)]
pub fn tool_main() -> ExitCode {
    App::new("Tool").id(kompoz::app_id!()).gpu_backend(GpuBackend::Direct3D11, GpuFallback::Auto).run(DrawnWith)
}

// What draws it, for its about box.
#[kompozable]
pub fn DrawnWith() {
    Text(format!("Drawn with: {}", active_gpu_name()));
}
