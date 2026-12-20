//! Where the Vulkan loader and its driver come from.
//!
//! Elsewhere the system's loader ([`ash::Entry::load`]) and the drivers it finds. On Windows an app may ship its own
//! (decision U9, `cargo xtask windows-dist`): mesa-dist-win's lavapipe (`vulkan_lvp.dll` and its driver file
//! `lvp_icd.x86_64.json`) and Khronos' loader (`vulkan-1.dll`) beside the program, for the computers that have no
//! Vulkan driver (a virtual machine, a remote session, an old GPU) or no loader at all. The system's come first:
//!
//! - the loader: System32's `vulkan-1.dll` (loaded by its full path: a plain `LoadLibrary("vulkan-1.dll")` would
//!   take the program's directory's first, an older loader over the system's newer one), else the one beside the
//!   program;
//! - the driver: the system's, where they have a Vulkan 1.1 device that does what is asked (the window's surface
//!   extensions); else lavapipe beside the program, for this process alone and never the system's: through
//!   `VK_DRIVER_FILES` (and `VK_ICD_FILENAMES`, its name before loader 1.3.207) set in the process's environment;
//!   where the process is elevated (a high integrity level, whose loader ignores those variables), through
//!   `VK_LUNARG_direct_driver_loading`, the driver's entry point handed to the instance (loader 1.3.238 and later).
//!
//! The user's choice comes before both: `VK_DRIVER_FILES`, `VK_ICD_FILENAMES`, `VK_ADD_DRIVER_FILES` or
//! `KOMPOZ_GPU_DEVICE` set leaves the drivers to the loader; `KOMPOZ_GPU_SOFTWARE=1` takes the shipped lavapipe even
//! where the system has a device (a driver that draws wrong; CI's check of a packaged app).

use ash::vk;
#[cfg(windows)]
use std::ffi::CStr;
use std::path::{Path, PathBuf};

/// The loader's library on Windows.
#[cfg_attr(not(windows), allow(dead_code))]
const LOADER: &str = "vulkan-1.dll";
/// Lavapipe's library in mesa-dist-win.
const LAVAPIPE: &str = "vulkan_lvp.dll";
/// The instance extension handing a driver to the loader directly.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) const DIRECT_DRIVER_LOADING: &std::ffi::CStr = c"VK_LUNARG_direct_driver_loading";

/// The loader: the system's (on Windows System32's, else the one beside the program).
pub(super) fn entry() -> Result<ash::Entry, String> {
    #[cfg(windows)]
    {
        let system = system_directory();
        let candidates = loader_candidates(system.as_deref(), program_directory().as_deref());
        let mut failures = Vec::new();
        for path in &candidates {
            // SAFETY: loads a Vulkan loader by its full path, whose initialisation is the system's own (Khronos'
            // loader, the system's or the one shipped with the program).
            match unsafe { ash::Entry::load_from(path) } {
                Ok(entry) => {
                    static SAID: std::sync::Once = std::sync::Once::new();
                    if path.parent() != system.as_deref() {
                        SAID.call_once(|| {
                            crate::device::log(&format!(
                                "kompoz: GPU: no Vulkan loader of the system's ({}): the one beside the program",
                                if failures.is_empty() { format!("no {LOADER} there") } else { failures.join("; ") }
                            ))
                        });
                    }
                    return Ok(entry);
                }
                Err(e) => failures.push(format!("{}: {e}", path.display())),
            }
        }
        if failures.is_empty() {
            return Err(format!("no Vulkan loader (no {LOADER} in the system's directory nor beside the program)"));
        }
        Err(format!("no Vulkan loader ({})", failures.join("; ")))
    }
    #[cfg(not(windows))]
    {
        // SAFETY: loads the system's Vulkan loader, whose initialisation is the platform's own.
        unsafe { ash::Entry::load() }.map_err(|e| format!("no Vulkan loader ({e})"))
    }
}

/// The loaders to try, in order: the system directory's, then the program directory's (those that are there).
#[cfg_attr(not(windows), allow(dead_code))]
fn loader_candidates(system: Option<&Path>, program: Option<&Path>) -> Vec<PathBuf> {
    [system, program].into_iter().flatten().map(|dir| dir.join(LOADER)).filter(|path| path.is_file()).collect()
}

/// Lavapipe's driver file in `dir` (mesa-dist-win names it `lvp_icd.x86_64.json`, `cargo xtask windows-dist` too;
/// or `lvp_icd.json`), with the library it names (`vulkan_lvp.dll`) there too.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn lavapipe_beside(dir: &Path) -> Option<PathBuf> {
    if !dir.join(LAVAPIPE).is_file() {
        return None;
    }
    [format!("lvp_icd.{}.json", std::env::consts::ARCH), "lvp_icd.json".to_string()]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

/// Where the process's drivers come from.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) enum DriverChoice {
    /// The loader's own choice: the system's drivers, or those the user named.
    System,
    /// The shipped lavapipe (its driver file) through the process's environment.
    Environment(PathBuf),
    /// The shipped lavapipe (its library) handed to the instance directly (an elevated process).
    Direct(PathBuf),
    /// The shipped lavapipe wanted but it can't be had (an elevated process with a loader without
    /// `VK_LUNARG_direct_driver_loading`): the system's drivers, with why.
    Unavailable(String),
}

/// What decides the process's drivers (see the module).
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) struct DriverFacts<'a> {
    /// The user named the drivers or the device (`VK_DRIVER_FILES`, `VK_ICD_FILENAMES`, `VK_ADD_DRIVER_FILES`,
    /// `KOMPOZ_GPU_DEVICE`).
    pub user_chose: bool,
    /// `KOMPOZ_GPU_SOFTWARE=1`.
    pub forced: bool,
    /// Lavapipe's driver file beside the program.
    pub shipped: Option<PathBuf>,
    /// Whether the system's drivers have a device that does what is asked (asked only where it matters).
    pub system_has_device: &'a dyn Fn() -> bool,
    /// The process is elevated (its loader ignores the drivers' environment variables).
    pub elevated: bool,
    /// The loader has `VK_LUNARG_direct_driver_loading` (asked only where it matters).
    pub loader_loads_directly: &'a dyn Fn() -> bool,
}

/// The process's drivers from `facts` (see the module).
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn choose_driver(facts: &DriverFacts) -> DriverChoice {
    if facts.user_chose {
        return DriverChoice::System;
    }
    let Some(icd) = facts.shipped.clone() else { return DriverChoice::System };
    if !facts.forced && (facts.system_has_device)() {
        return DriverChoice::System;
    }
    if !facts.elevated {
        return DriverChoice::Environment(icd);
    }
    if (facts.loader_loads_directly)() {
        let library = icd.with_file_name(LAVAPIPE);
        return DriverChoice::Direct(library);
    }
    DriverChoice::Unavailable(
        "the process is elevated (its Vulkan loader ignores VK_DRIVER_FILES) and the loader hasn't \
         VK_LUNARG_direct_driver_loading (Khronos' has it since 1.3.238): update the system's Vulkan runtime or run \
         the program unelevated"
            .to_string(),
    )
}

/// The shipped driver handed to instances directly, once chosen (see [`software_driver`]).
#[cfg(windows)]
static DIRECT: std::sync::OnceLock<Option<DirectDriver>> = std::sync::OnceLock::new();

/// Lavapipe's library, loaded for good, and its entry point.
#[cfg(windows)]
struct DirectDriver {
    _library: libloading::Library,
    get_instance_proc_addr: vk::PFN_vkGetInstanceProcAddrLUNARG,
}

/// The driver's entry point to hand to the instance through `VK_LUNARG_direct_driver_loading`, where the process's
/// drivers are the shipped lavapipe's that way.
pub(super) fn direct_driver() -> Option<vk::PFN_vkGetInstanceProcAddrLUNARG> {
    #[cfg(windows)]
    {
        DIRECT.get().and_then(Option::as_ref).map(|d| d.get_instance_proc_addr)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Before the process's first instance, once: its drivers chosen (see the module) for a window with the instance
/// `extensions` (none: headless) and put in place — `VK_DRIVER_FILES` set, or lavapipe's library loaded for
/// [`direct_driver`].
#[cfg(windows)]
pub(super) fn software_driver(extensions: &[&'static CStr]) {
    use crate::device::log;
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        let users = ["VK_DRIVER_FILES", "VK_ICD_FILENAMES", "VK_ADD_DRIVER_FILES", "KOMPOZ_GPU_DEVICE"];
        let facts = DriverFacts {
            user_chose: users.iter().any(|n| set(n)),
            forced: crate::device::software(),
            shipped: program_directory().and_then(|dir| lavapipe_beside(&dir)),
            system_has_device: &|| system_has_device(extensions),
            elevated: elevated(),
            loader_loads_directly: &loader_loads_directly,
        };
        let why = if facts.forced { "software asked for" } else { "no Vulkan device here" };
        match choose_driver(&facts) {
            DriverChoice::System => {}
            DriverChoice::Environment(icd) => {
                // SAFETY: set once, on the thread making the process's first Vulkan instance, before the loader
                // that reads them makes it; KompozR's other threads don't read or write the environment meanwhile
                // (they read their settings as the app starts); on Windows the environment block is behind the
                // system's own lock. The process's own environment: nothing of the system's changes.
                unsafe {
                    std::env::set_var("VK_DRIVER_FILES", &icd);
                    std::env::set_var("VK_ICD_FILENAMES", &icd);
                }
                log(&format!("kompoz: GPU: {why}: lavapipe (Mesa's, on the CPU) from {}", icd.display()));
            }
            DriverChoice::Direct(library) => match load_direct(&library) {
                Ok(driver) => {
                    let _ = DIRECT.set(Some(driver));
                    log(&format!(
                        "kompoz: GPU: {why}: lavapipe (Mesa's, on the CPU) from {}, handed to the loader directly \
                         (the process is elevated)",
                        library.display()
                    ));
                }
                Err(e) => log(&format!("kompoz: GPU: {why}, and lavapipe couldn't be loaded: {e}")),
            },
            DriverChoice::Unavailable(reason) => {
                log(&format!("kompoz: GPU: {why}, and lavapipe can't be used: {reason}"))
            }
        }
    });
}

/// Lavapipe's library loaded and its `vk_icdGetInstanceProcAddr`.
#[cfg(windows)]
fn load_direct(library: &Path) -> Result<DirectDriver, String> {
    // SAFETY: loads Mesa's Vulkan driver, a library made to be loaded by a Vulkan loader (its initialisation does
    // nothing the process's state depends on); the symbol is the driver interface's `vk_icdGetInstanceProcAddr`, of
    // the type `PFN_vkGetInstanceProcAddrLUNARG` names, and the library stays loaded while it can be called (for
    // good, in DIRECT).
    unsafe {
        let loaded = libloading::Library::new(library).map_err(|e| format!("{}: {e}", library.display()))?;
        let symbol: libloading::Symbol<
            '_,
            unsafe extern "system" fn(vk::Instance, *const std::ffi::c_char) -> vk::PFN_vkVoidFunction,
        > = loaded.get(b"vk_icdGetInstanceProcAddr\0").map_err(|e| format!("vk_icdGetInstanceProcAddr: {e}"))?;
        let get_instance_proc_addr = Some(*symbol);
        Ok(DirectDriver { _library: loaded, get_instance_proc_addr })
    }
}

/// Whether the system's drivers have a Vulkan 1.1 device, and the instance `extensions` (a window's surface's), as
/// the loader finds them now: a throwaway instance's.
#[cfg(windows)]
fn system_has_device(extensions: &[&'static CStr]) -> bool {
    use std::ffi::c_char;
    let Ok(entry) = entry() else { return false };
    // SAFETY: queries of the loader just loaded (let go here: a later entry() loads it afresh), and an instance
    // made with the extensions it said it has, destroyed before the loader goes.
    unsafe {
        let available = entry.enumerate_instance_extension_properties(None).unwrap_or_default();
        let has = |e: &CStr| available.iter().any(|a| a.extension_name_as_c_str() == Ok(e));
        if !extensions.iter().all(|e| has(e)) {
            return false;
        }
        let names: Vec<*const c_char> = extensions.iter().map(|e| e.as_ptr()).collect();
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
        let info = vk::InstanceCreateInfo::default().application_info(&app).enabled_extension_names(&names);
        let Ok(instance) = entry.create_instance(&info, None) else { return false };
        let devices = instance.enumerate_physical_devices().unwrap_or_default();
        let found =
            devices.iter().any(|&d| instance.get_physical_device_properties(d).api_version >= vk::API_VERSION_1_1);
        instance.destroy_instance(None);
        found
    }
}

/// (stage 19) Whether the system's drivers have a Vulkan 1.1 device on a GPU (not the CPU's, nor a
/// [`blocked`](crate::device::blocked) one): the backends' automatic order's question (Vulkan first if so, else
/// Direct3D 11). A throwaway instance's answer.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn has_hardware_device() -> bool {
    let Ok(entry) = entry() else { return false };
    // SAFETY: an instance made without extensions on the loader just loaded, queried, destroyed before it goes.
    unsafe {
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
        let info = vk::InstanceCreateInfo::default().application_info(&app);
        let Ok(instance) = entry.create_instance(&info, None) else { return false };
        let devices = instance.enumerate_physical_devices().unwrap_or_default();
        let found = devices.iter().any(|&d| {
            let p = instance.get_physical_device_properties(d);
            let name = p.device_name_as_c_str().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            p.api_version >= vk::API_VERSION_1_1
                && p.device_type != vk::PhysicalDeviceType::CPU
                && crate::device::blocked(crate::device::Backend::Vulkan, p.vendor_id, p.device_id, &name).is_none()
        });
        instance.destroy_instance(None);
        found
    }
}

/// Whether the loader has `VK_LUNARG_direct_driver_loading`.
#[cfg(windows)]
fn loader_loads_directly() -> bool {
    let Ok(entry) = entry() else { return false };
    // SAFETY: a query of the loader just loaded.
    let available = unsafe { entry.enumerate_instance_extension_properties(None) }.unwrap_or_default();
    available.iter().any(|a| a.extension_name_as_c_str() == Ok(DIRECT_DRIVER_LOADING))
}

/// The directory the program is in.
#[cfg_attr(not(windows), allow(dead_code))]
fn program_directory() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// The system's directory (System32), as Windows tells it.
#[cfg(windows)]
fn system_directory() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut buffer = [0u16; 520];
    // SAFETY: the buffer and its length in characters.
    let n = unsafe { windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(buffer.as_mut_ptr(), 520) };
    (n > 0 && (n as usize) < buffer.len()).then(|| PathBuf::from(std::ffi::OsString::from_wide(&buffer[..n as usize])))
}

/// Whether the process runs at a high integrity level or above (elevated), as the loader tells it (its
/// `windows_is_high_integrity`): where it ignores `VK_DRIVER_FILES` and the other paths in the environment.
#[cfg(windows)]
fn elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
        TokenIntegrityLevel,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    const SECURITY_MANDATORY_HIGH_RID: u32 = 0x3000;
    // SAFETY: the process's own token, opened for queries and closed here; its integrity label read into a buffer
    // of the size the first call said (u64s: aligned for the label's pointer), the SID it points to inside it.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut size = 0u32;
        GetTokenInformation(token, TokenIntegrityLevel, std::ptr::null_mut(), 0, &mut size);
        let mut buffer = vec![0u64; (size as usize).div_ceil(8).max(1)];
        let read = GetTokenInformation(token, TokenIntegrityLevel, buffer.as_mut_ptr().cast(), size, &mut size);
        CloseHandle(token);
        if read == 0 {
            return false;
        }
        let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let sid = label.Label.Sid;
        let count = *GetSidSubAuthorityCount(sid);
        if count == 0 {
            return false;
        }
        *GetSidSubAuthority(sid, u32::from(count) - 1) >= SECURITY_MANDATORY_HIGH_RID
    }
}

// (not under Miri: every test here makes files in a temporary folder, and Miri's isolation has no file system)
#[cfg(all(test, not(miri)))]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kompoz-loader-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lavapipe_is_found_beside_the_program_with_its_library() {
        let dir = scratch("lavapipe");
        let json = dir.join(format!("lvp_icd.{}.json", std::env::consts::ARCH));
        std::fs::write(&json, "{}").unwrap();
        assert_eq!(lavapipe_beside(&dir), None); // (no library)
        std::fs::write(dir.join("vulkan_lvp.dll"), "").unwrap();
        assert_eq!(lavapipe_beside(&dir), Some(json.clone()));
        std::fs::remove_file(&json).unwrap();
        std::fs::write(dir.join("lvp_icd.json"), "{}").unwrap();
        assert_eq!(lavapipe_beside(&dir), Some(dir.join("lvp_icd.json")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_systems_loader_comes_before_the_shipped_one() {
        let (system, program) = (scratch("system"), scratch("program"));
        assert!(loader_candidates(Some(&system), Some(&program)).is_empty());
        std::fs::write(program.join(LOADER), "").unwrap();
        assert_eq!(loader_candidates(Some(&system), Some(&program)), vec![program.join(LOADER)]);
        std::fs::write(system.join(LOADER), "").unwrap();
        assert_eq!(loader_candidates(Some(&system), Some(&program)), vec![system.join(LOADER), program.join(LOADER)]);
        assert_eq!(loader_candidates(None, Some(&program)), vec![program.join(LOADER)]);
        let _ = std::fs::remove_dir_all(&system);
        let _ = std::fs::remove_dir_all(&program);
    }

    #[test]
    fn the_systems_driver_comes_before_the_shipped_lavapipe() {
        let icd = PathBuf::from("app").join("lvp_icd.x86_64.json");
        let library = PathBuf::from("app").join("vulkan_lvp.dll");
        let never = || -> bool { panic!("not asked here") };
        let facts = |user_chose, forced, shipped: bool, elevated| DriverFacts {
            user_chose,
            forced,
            shipped: shipped.then(|| icd.clone()),
            system_has_device: &never,
            elevated,
            loader_loads_directly: &never,
        };
        // The user's choice, or nothing shipped: the loader's own, nothing asked.
        assert_eq!(choose_driver(&facts(true, true, true, false)), DriverChoice::System);
        assert_eq!(choose_driver(&facts(false, true, false, true)), DriverChoice::System);
        // The system has a device: its driver.
        let yes = || true;
        let no = || false;
        let with = |has: &dyn Fn() -> bool, forced, elevated, direct: &dyn Fn() -> bool| {
            choose_driver(&DriverFacts {
                user_chose: false,
                forced,
                shipped: Some(icd.clone()),
                system_has_device: has,
                elevated,
                loader_loads_directly: direct,
            })
        };
        assert_eq!(with(&yes, false, false, &never), DriverChoice::System);
        // None: lavapipe through the environment, or handed directly where elevated.
        assert_eq!(with(&no, false, false, &never), DriverChoice::Environment(icd.clone()));
        assert_eq!(with(&no, false, true, &yes), DriverChoice::Direct(library.clone()));
        assert!(matches!(with(&no, false, true, &no), DriverChoice::Unavailable(_)));
        // Forced: lavapipe though the system has a device (the system not even asked).
        assert_eq!(with(&never, true, false, &never), DriverChoice::Environment(icd.clone()));
        assert_eq!(with(&never, true, true, &yes), DriverChoice::Direct(library));
    }
}
