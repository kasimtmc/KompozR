//! (stage 19) Which backend draws, where a platform has more than one (Windows: Vulkan and Direct3D 11; (stage 20)
//! Linux, Android and the web OpenGL ES 3 / WebGL 2 beside their own where the app added kompoz-gpu-gles): the app's
//! choice ([`GpuBackend`]), what happens when it can't be had ([`GpuFallback`]), and the platform's automatic order
//! ([`platform_auto_order`]), made into the devices tried in turn ([`gpu_plan`]). A list of backends, not a pair: a
//! backend added later (Direct3D 12, say) is another entry in the order and another choice.
//!
//! Also the drivers KompozR knows draw wrongly ([`blocked`]: a table, and `KOMPOZ_GPU_BLOCK` for trying it), passed
//! over as devices are picked; and "on the CPU" ([`software`]: the app's `GpuBackend::Software`, or
//! `KOMPOZ_GPU_SOFTWARE=1`).

use super::Backend;
use std::sync::atomic::{AtomicBool, Ordering};

/// The graphics API the app asks for, where its platform has several (Windows: Vulkan and Direct3D 11; elsewhere
/// there is one, which every choice but `Software` is). Set as the app starts (`App::gpu_backend`, Kotlin's
/// `application(gpuBackend = …)`); `KOMPOZ_GPU` overrides it, and a package built for one backend (`cargo xtask
/// windows-dist --gpu-backend`) sets it. More may come (Direct3D 12): matches on it have a catch-all arm.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[non_exhaustive]
pub enum GpuBackend {
    /// The platform's order ([`platform_auto_order`]): on Windows Vulkan on a GPU where it has one, else Direct3D 11
    /// (on a GPU, else WARP), then Vulkan on the CPU (lavapipe, where shipped).
    #[default]
    Auto,
    /// Vulkan (on Windows: a GPU's driver, else lavapipe where it is shipped).
    Vulkan,
    /// Direct3D 11 (Windows only): a GPU of feature level 11_0 or later, else WARP.
    Direct3D11,
    /// (stage 20) OpenGL ES 3.0 through EGL on Linux and Android, WebGL 2 on the web: where the app added the `gles`
    /// library (kompoz-gpu-gles), for old and limited hardware (no Vulkan driver, a broken one, a browser without
    /// WebGPU).
    Gles,
    /// On the CPU: WARP (Direct3D 11's) then lavapipe on Windows; elsewhere Vulkan's CPU driver (llvmpipe,
    /// lavapipe) where the system has one.
    Software,
}

impl GpuBackend {
    /// Its name, as `KOMPOZ_GPU` and `--gpu-backend` take it.
    pub fn name(self) -> &'static str {
        match self {
            GpuBackend::Auto => "auto",
            GpuBackend::Vulkan => "vulkan",
            GpuBackend::Direct3D11 => "d3d11",
            GpuBackend::Gles => "gles",
            GpuBackend::Software => "software",
        }
    }

    /// The choice of a name ([`name`](GpuBackend::name)'s; "direct3d11" too).
    pub fn from_name(name: &str) -> Option<GpuBackend> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => GpuBackend::Auto,
            "vulkan" => GpuBackend::Vulkan,
            "d3d11" | "direct3d11" => GpuBackend::Direct3D11,
            "gles" | "gles3" | "opengles" | "webgl" | "webgl2" => GpuBackend::Gles,
            "software" | "cpu" => GpuBackend::Software,
            _ => return None,
        })
    }

    /// The backend it names (none: Auto, Software).
    pub fn backend(self) -> Option<Backend> {
        match self {
            GpuBackend::Vulkan => Some(Backend::Vulkan),
            GpuBackend::Direct3D11 => Some(Backend::D3D11),
            GpuBackend::Gles => Some(Backend::Gles),
            GpuBackend::Auto | GpuBackend::Software => None,
        }
    }
}

/// What happens when the backend the app chose can't be had (not on this platform, no driver, the device can't be
/// made): the platform's automatic order instead ([`Auto`](GpuFallback::Auto), the default: the app runs, the log
/// saying what drew), or the app doesn't start ([`Fail`](GpuFallback::Fail): an error shown, as with no GPU at all).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[non_exhaustive]
pub enum GpuFallback {
    #[default]
    Auto,
    Fail,
}

/// A device to try: its backend, whether on the CPU (WARP for Direct3D 11, lavapipe or llvmpipe for Vulkan), and
/// (stage 20) whether only a GPU's will do (`gpu_only`: the device refuses a renderer on the CPU — OpenGL ES on
/// llvmpipe, softpipe, SwiftShader —, as Linux's automatic order tries OpenGL ES on a GPU ahead of Vulkan on the CPU,
/// lavapipe, the CPU's tested renderer; [`Surface::gpu_only`](super::Surface::gpu_only) tells the device).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GpuAttempt {
    pub backend: Backend,
    pub software: bool,
    pub gpu_only: bool,
}

impl GpuAttempt {
    /// `backend`'s device, on the CPU where `software`, taking what the system has.
    pub fn on(backend: Backend, software: bool) -> GpuAttempt {
        GpuAttempt { backend, software, gpu_only: false }
    }

    /// Whether `self` is tried already by `earlier` (the same device, and `earlier` takes at least what it takes):
    /// a plan tries each once.
    fn covered_by(self, earlier: GpuAttempt) -> bool {
        earlier.backend == self.backend && earlier.software == self.software && (!earlier.gpu_only || self.gpu_only)
    }

    /// How the log names it: its backend's name, then "(on the CPU)" or "(a GPU's only)" where it says so.
    pub fn describe(self) -> String {
        let how = if self.software {
            " (on the CPU)"
        } else if self.gpu_only {
            " (a GPU's only)"
        } else {
            ""
        };
        format!("{}{how}", self.backend.name())
    }
}

/// The platform's automatic order (`auto`) as devices to try: each backend as it is, but (stage 20) OpenGL ES ahead
/// of a backend that draws on the CPU where there is no GPU (Vulkan's lavapipe, Direct3D 11's WARP) takes a GPU's
/// only — the CPU's renderer KompozR tests is lavapipe, not OpenGL ES on llvmpipe —, and is tried again, on whatever
/// the system has, after them all (a system with no Vulkan driver at all still draws).
fn automatic(auto: &[Backend]) -> Vec<GpuAttempt> {
    let mut plan = Vec::with_capacity(auto.len() + 1);
    for (i, &backend) in auto.iter().enumerate() {
        let cpu_after = auto[i + 1..].iter().any(|b| matches!(b, Backend::Vulkan | Backend::D3D11));
        plan.push(GpuAttempt { backend, software: false, gpu_only: backend == Backend::Gles && cpu_after });
    }
    let last_resort: Vec<GpuAttempt> =
        plan.iter().filter(|a| a.gpu_only).map(|a| GpuAttempt { gpu_only: false, ..*a }).collect();
    plan.extend(last_resort);
    plan
}

/// The devices to try, in turn, for `choice` with `fallback`, where the platform's automatic order is `auto` (the
/// backends it has: [`platform_auto_order`]'s). The first that starts draws. A backend chosen by name takes what the
/// system has (OpenGL ES on llvmpipe too); the automatic order's OpenGL ES may take a GPU's only ([`GpuAttempt`]).
pub fn gpu_plan(choice: GpuBackend, fallback: GpuFallback, auto: &[Backend]) -> Vec<GpuAttempt> {
    let automatic = || automatic(auto);
    let mut plan = match choice {
        GpuBackend::Auto => return automatic(),
        GpuBackend::Software => {
            // (On the CPU: Direct3D 11's WARP first where the platform has it — Windows' own, always there —, then
            // Vulkan's CPU driver.)
            let mut order: Vec<Backend> = auto.to_vec();
            order.sort_by_key(|b| if *b == Backend::D3D11 { 0 } else { 1 });
            order
                .into_iter()
                .filter(|b| matches!(b, Backend::D3D11 | Backend::Vulkan))
                .map(|b| GpuAttempt::on(b, true))
                .collect()
        }
        other => match other.backend() {
            Some(backend) if auto.contains(&backend) => vec![GpuAttempt::on(backend, false)],
            _ => Vec::new(),
        },
    };
    if fallback == GpuFallback::Auto {
        for attempt in automatic() {
            if !plan.iter().any(|&earlier| attempt.covered_by(earlier)) {
                plan.push(attempt);
            }
        }
    }
    plan
}

/// Why `choice` can't be had on a platform whose automatic order is `auto` (a backend it hasn't: Direct3D 11 off
/// Windows, Metal off Apple's; on the CPU where it has no CPU driver), for the log; none if it can. Such a choice is
/// never tried: [`gpu_plan`] goes on per the fallback (Auto's order, or nothing).
pub fn not_here(choice: GpuBackend, auto: &[Backend]) -> Option<String> {
    let has = || auto.iter().map(|b| b.name()).collect::<Vec<_>>().join(", ");
    match choice {
        GpuBackend::Auto => None,
        GpuBackend::Software if !auto.iter().any(|b| matches!(b, Backend::D3D11 | Backend::Vulkan)) => {
            Some(format!("this platform has no renderer on the CPU (it has {})", has()))
        }
        GpuBackend::Software => None,
        other => match other.backend() {
            Some(b) if auto.contains(&b) && super::has_backend(b) => None,
            Some(b) => Some(format!("this platform has no {} (it has {})", b.display_name(), has())),
            None => Some(format!("{} isn't known here", other.name())),
        },
    }
}

/// Windows' automatic order: Vulkan first where a GPU has a Vulkan driver (`vulkan_on_a_gpu`), then Direct3D 11 (a
/// GPU's, else WARP); else Direct3D 11 first — WARP draws before lavapipe, faster — then Vulkan (lavapipe).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn windows_order(vulkan_on_a_gpu: bool) -> Vec<Backend> {
    if vulkan_on_a_gpu { vec![Backend::Vulkan, Backend::D3D11] } else { vec![Backend::D3D11, Backend::Vulkan] }
}

/// (stage 20) Where OpenGL ES 3 goes among a platform's own backends (`native`, its own order), when kompoz-gpu-gles
/// is there (`gles`): Linux after Vulkan on a GPU and before Vulkan on the CPU (lavapipe) —
/// `vulkan_on_a_gpu` says whether a GPU has a Vulkan driver, else OpenGL ES first: a GPU's only, OpenGL ES on the
/// CPU after lavapipe ([`gpu_plan`]) —; Android after Vulkan; the web after WebGPU (WebGL 2). Without it, the
/// platform's own.
#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn with_gles(native: Backend, gles: bool, vulkan_on_a_gpu: impl FnOnce() -> bool) -> Vec<Backend> {
    if !gles {
        return vec![native];
    }
    if cfg!(target_os = "linux") && native == Backend::Vulkan && !vulkan_on_a_gpu() {
        return vec![Backend::Gles, native];
    }
    vec![native, Backend::Gles]
}

/// The backends this platform tries, in its own order (the app's `GpuBackend::Auto`): the one place each platform's
/// order is set. Windows: Vulkan on a GPU, Direct3D 11, then the CPU's ([`windows_order`]); (stage 20) Linux:
/// Vulkan on a GPU, OpenGL ES 3 on a GPU, then Vulkan on the CPU (lavapipe), then OpenGL ES on the CPU (the plan's:
/// [`gpu_plan`]); Android: Vulkan, OpenGL ES 3; the web: WebGPU,
/// WebGL 2 — OpenGL ES only where kompoz-gpu-gles registered it ([`with_gles`]); Apple's: Metal. Windows' asked
/// once (it looks for a GPU with a Vulkan driver: a throwaway instance), Linux's each time (the backend may register
/// after a first look).
pub fn platform_auto_order() -> Vec<Backend> {
    #[cfg(windows)]
    {
        static ORDER: std::sync::OnceLock<Vec<Backend>> = std::sync::OnceLock::new();
        ORDER.get_or_init(|| windows_order(super::vulkan::has_hardware_device())).clone()
    }
    #[cfg(not(windows))]
    {
        let gles = cfg!(any(target_os = "linux", target_os = "android", target_family = "wasm"))
            && super::registered(Backend::Gles).is_some();
        with_gles(super::NATIVE_BACKEND, gles, vulkan_on_a_gpu)
    }
}

/// Whether a GPU has a Vulkan driver here (Linux's question, asked once: a throwaway instance).
#[cfg(not(windows))]
fn vulkan_on_a_gpu() -> bool {
    #[cfg(target_os = "linux")]
    {
        static ON_A_GPU: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON_A_GPU.get_or_init(super::vulkan::has_hardware_device)
    }
    #[cfg(not(target_os = "linux"))]
    true
}

static SOFTWARE: AtomicBool = AtomicBool::new(false);

/// Whether the devices made from here on draw on the CPU (the app's `GpuBackend::Software`, as its attempts say).
pub fn set_software(on: bool) {
    SOFTWARE.store(on, Ordering::Relaxed);
}

/// Whether devices are to draw on the CPU: [`set_software`], or `KOMPOZ_GPU_SOFTWARE=1`.
pub fn software() -> bool {
    SOFTWARE.load(Ordering::Relaxed) || super::env_is_one("KOMPOZ_GPU_SOFTWARE")
}

/// A driver KompozR knows draws wrongly on a backend: its PCI vendor, its device (none: all of the vendor's) or a
/// part of its name, and why.
#[derive(Clone, Copy, Debug)]
pub struct DriverBlock {
    pub backend: Backend,
    pub vendor: u32,
    pub device: Option<u32>,
    pub name_part: &'static str,
    pub why: &'static str,
}

/// The drivers passed over (none known yet: an entry names what was seen to draw wrongly, and where it was
/// reported).
const BLOCKLIST: &[DriverBlock] = &[];

/// Why a backend's device (`vendor`, `device`, `name`) is passed over, if it is: [`BLOCKLIST`], or
/// `KOMPOZ_GPU_BLOCK=<part of a name>[,…]` (for trying the fallback; `backend:part` for one backend's only).
pub fn blocked(backend: Backend, vendor: u32, device: u32, name: &str) -> Option<String> {
    blocked_by(
        BLOCKLIST,
        kompoz_runtime::environment::var("KOMPOZ_GPU_BLOCK").as_deref(),
        backend,
        vendor,
        device,
        name,
    )
}

fn blocked_by(
    list: &[DriverBlock],
    env: Option<&str>,
    backend: Backend,
    vendor: u32,
    device: u32,
    name: &str,
) -> Option<String> {
    let lower = name.to_lowercase();
    for b in list {
        let part = b.name_part.is_empty() || lower.contains(&b.name_part.to_lowercase());
        if b.backend == backend && b.vendor == vendor && b.device.is_none_or(|d| d == device) && part {
            return Some(b.why.to_string());
        }
    }
    for entry in env.unwrap_or("").split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let (only, part) = match entry.split_once(':') {
            Some((b, part)) => (Backend::from_name(b), part),
            None => (None, entry),
        };
        if only.is_none_or(|b| b == backend) && !part.is_empty() && lower.contains(&part.to_lowercase()) {
            return Some(format!("KOMPOZ_GPU_BLOCK={entry}"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN_GPU: &[Backend] = &[Backend::Vulkan, Backend::D3D11];
    const WIN_NO_VULKAN: &[Backend] = &[Backend::D3D11, Backend::Vulkan];
    const LINUX: &[Backend] = &[Backend::Vulkan];

    fn backends(plan: &[GpuAttempt]) -> Vec<(Backend, bool)> {
        plan.iter().map(|a| (a.backend, a.software)).collect()
    }

    #[test]
    fn windows_tries_vulkan_on_a_gpu_then_direct3d_11() {
        assert_eq!(windows_order(true), WIN_GPU);
        assert_eq!(windows_order(false), WIN_NO_VULKAN);
        let auto = gpu_plan(GpuBackend::Auto, GpuFallback::Fail, WIN_GPU);
        assert_eq!(backends(&auto), [(Backend::Vulkan, false), (Backend::D3D11, false)]);
    }

    #[test]
    fn a_choice_comes_first_then_auto_unless_it_fails() {
        let d3d = gpu_plan(GpuBackend::Direct3D11, GpuFallback::Auto, WIN_GPU);
        assert_eq!(backends(&d3d), [(Backend::D3D11, false), (Backend::Vulkan, false)]);
        let only = gpu_plan(GpuBackend::Direct3D11, GpuFallback::Fail, WIN_GPU);
        assert_eq!(backends(&only), [(Backend::D3D11, false)]);
        let vulkan = gpu_plan(GpuBackend::Vulkan, GpuFallback::Auto, WIN_NO_VULKAN);
        assert_eq!(backends(&vulkan), [(Backend::Vulkan, false), (Backend::D3D11, false)]);
    }

    #[test]
    fn a_choice_the_platform_hasnt_is_auto_or_nothing() {
        // (Direct3D 11 asked for on Linux.)
        assert_eq!(backends(&gpu_plan(GpuBackend::Direct3D11, GpuFallback::Auto, LINUX)), [(Backend::Vulkan, false)]);
        assert!(gpu_plan(GpuBackend::Direct3D11, GpuFallback::Fail, LINUX).is_empty());
    }

    #[test]
    fn a_choice_the_platform_hasnt_is_said_why_and_never_tried() {
        let why = not_here(GpuBackend::Direct3D11, LINUX).expect("Linux has no Direct3D 11");
        assert!(why.contains("Direct3D 11") && why.contains("vulkan"), "{why}");
        assert!(not_here(GpuBackend::Software, &[Backend::Metal]).is_some());
        assert!(not_here(GpuBackend::Vulkan, &[Backend::Metal]).is_some());
        assert!(not_here(GpuBackend::Auto, LINUX).is_none());
        assert!(not_here(GpuBackend::Software, LINUX).is_none());
        // (Never in a plan, whichever the fallback.)
        for fallback in [GpuFallback::Auto, GpuFallback::Fail] {
            let plan = gpu_plan(GpuBackend::Vulkan, fallback, &[Backend::Metal]);
            assert!(plan.iter().all(|a| a.backend == Backend::Metal), "{plan:?}");
        }
    }

    #[test]
    fn this_platforms_order_is_its_own_backends() {
        let order = platform_auto_order();
        assert!(!order.is_empty());
        assert!(order.iter().all(|&b| super::super::has_backend(b)), "{order:?}");
        if !cfg!(windows) {
            assert!(!order.contains(&Backend::D3D11));
            assert!(gpu_plan(GpuBackend::Direct3D11, GpuFallback::Fail, &order).is_empty());
            assert_eq!(
                gpu_plan(GpuBackend::Direct3D11, GpuFallback::Auto, &order),
                gpu_plan(GpuBackend::Auto, GpuFallback::Auto, &order)
            );
            assert!(not_here(GpuBackend::Direct3D11, &order).is_some());
        }
    }

    #[test]
    fn software_is_warp_then_lavapipe_then_the_gpus() {
        let plan = gpu_plan(GpuBackend::Software, GpuFallback::Auto, WIN_GPU);
        assert_eq!(
            backends(&plan),
            [(Backend::D3D11, true), (Backend::Vulkan, true), (Backend::Vulkan, false), (Backend::D3D11, false)]
        );
        let only = gpu_plan(GpuBackend::Software, GpuFallback::Fail, LINUX);
        assert_eq!(backends(&only), [(Backend::Vulkan, true)]);
    }

    #[test]
    fn gles_goes_between_a_gpus_vulkan_and_the_cpus() {
        // (Without kompoz-gpu-gles, the platform's own.)
        assert_eq!(with_gles(Backend::Vulkan, false, || unreachable!()), [Backend::Vulkan]);
        assert_eq!(with_gles(Backend::WebGpu, true, || true), [Backend::WebGpu, Backend::Gles]);
        assert_eq!(with_gles(Backend::Vulkan, true, || true), [Backend::Vulkan, Backend::Gles]);
        // (Linux without a GPU's Vulkan driver: OpenGL ES first, lavapipe after it; Android's Vulkan always first.)
        let no_gpu = with_gles(Backend::Vulkan, true, || false);
        if cfg!(target_os = "linux") {
            assert_eq!(no_gpu, [Backend::Gles, Backend::Vulkan]);
        } else {
            assert_eq!(no_gpu, [Backend::Vulkan, Backend::Gles]);
        }
        // Chosen, it comes first; the fallback the platform's order; never on the CPU.
        let order = [Backend::Vulkan, Backend::Gles];
        let plan = gpu_plan(GpuBackend::Gles, GpuFallback::Auto, &order);
        assert_eq!(backends(&plan), [(Backend::Gles, false), (Backend::Vulkan, false)]);
        assert_eq!(backends(&gpu_plan(GpuBackend::Software, GpuFallback::Fail, &order)), [(Backend::Vulkan, true)]);
        assert!(gpu_plan(GpuBackend::Gles, GpuFallback::Fail, LINUX).is_empty());
    }

    fn gpu_only(plan: &[GpuAttempt]) -> Vec<(Backend, bool)> {
        plan.iter().map(|a| (a.backend, a.gpu_only)).collect()
    }

    #[test]
    fn automatic_gles_ahead_of_lavapipe_takes_a_gpus_only() {
        // (Linux without a GPU's Vulkan driver: OpenGL ES on a GPU, else lavapipe, else OpenGL ES on what there is —
        // llvmpipe where the system has no Vulkan driver at all.)
        let no_gpu = [Backend::Gles, Backend::Vulkan];
        let plan = gpu_plan(GpuBackend::Auto, GpuFallback::Auto, &no_gpu);
        assert_eq!(gpu_only(&plan), [(Backend::Gles, true), (Backend::Vulkan, false), (Backend::Gles, false)]);
        assert!(plan.iter().all(|a| !a.software));
        // (After a GPU's Vulkan, Android's Vulkan, the web's WebGPU: the last tried, on what there is.)
        for order in [[Backend::Vulkan, Backend::Gles], [Backend::WebGpu, Backend::Gles]] {
            let plan = gpu_plan(GpuBackend::Auto, GpuFallback::Fail, &order);
            assert_eq!(gpu_only(&plan), [(order[0], false), (Backend::Gles, false)]);
        }
    }

    #[test]
    fn chosen_gles_takes_the_cpus_too() {
        // (GpuBackend::Gles, KOMPOZ_GPU=gles: OpenGL ES on llvmpipe as CI's GPU tests run it; then the automatic
        // order without OpenGL ES again, already tried with no less.)
        let no_gpu = [Backend::Gles, Backend::Vulkan];
        let plan = gpu_plan(GpuBackend::Gles, GpuFallback::Auto, &no_gpu);
        assert_eq!(gpu_only(&plan), [(Backend::Gles, false), (Backend::Vulkan, false)]);
        assert_eq!(gpu_only(&gpu_plan(GpuBackend::Gles, GpuFallback::Fail, &no_gpu)), [(Backend::Gles, false)]);
        // (Vulkan chosen: the automatic order's OpenGL ES after it, a GPU's first.)
        let plan = gpu_plan(GpuBackend::Vulkan, GpuFallback::Auto, &no_gpu);
        assert_eq!(gpu_only(&plan), [(Backend::Vulkan, false), (Backend::Gles, true), (Backend::Gles, false)]);
        // (On the CPU: lavapipe, then the automatic order.)
        let plan = gpu_plan(GpuBackend::Software, GpuFallback::Auto, &no_gpu);
        assert_eq!(
            backends(&plan),
            [(Backend::Vulkan, true), (Backend::Gles, false), (Backend::Vulkan, false), (Backend::Gles, false)]
        );
        assert_eq!(plan[1].describe(), "gles (a GPU's only)");
        assert_eq!(plan[0].describe(), "vulkan (on the CPU)");
        assert_eq!(plan[3].describe(), "gles");
    }

    #[test]
    fn names_go_both_ways() {
        assert_eq!(GpuBackend::from_name("WebGL2"), Some(GpuBackend::Gles));
        assert_eq!(GpuBackend::Gles.backend(), Some(Backend::Gles));
        for choice in
            [GpuBackend::Auto, GpuBackend::Vulkan, GpuBackend::Direct3D11, GpuBackend::Gles, GpuBackend::Software]
        {
            assert_eq!(GpuBackend::from_name(choice.name()), Some(choice));
        }
        assert_eq!(GpuBackend::from_name("Direct3D11"), Some(GpuBackend::Direct3D11));
        assert_eq!(GpuBackend::from_name("d3d12"), None);
        assert_eq!(Backend::from_name("d3d11"), Some(Backend::D3D11));
    }

    #[test]
    fn blocked_drivers_are_passed_over() {
        let list = [DriverBlock { backend: Backend::D3D11, vendor: 0x1002, device: None, name_part: "", why: "test" }];
        assert_eq!(
            blocked_by(&list, None, Backend::D3D11, 0x1002, 0x73ff, "AMD Radeon RX 6600").as_deref(),
            Some("test")
        );
        assert!(blocked_by(&list, None, Backend::Vulkan, 0x1002, 0x73ff, "AMD Radeon RX 6600").is_none());
        let env = Some("vulkan:radeon, Intel");
        assert!(blocked_by(&[], env, Backend::Vulkan, 0, 0, "AMD Radeon RX 6600").is_some());
        assert!(blocked_by(&[], env, Backend::D3D11, 0, 0, "AMD Radeon RX 6600").is_none());
        assert!(blocked_by(&[], env, Backend::D3D11, 0, 0, "Intel(R) UHD").is_some());
    }
}
