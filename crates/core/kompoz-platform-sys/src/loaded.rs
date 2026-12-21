//! (stage 20) The dynamic libraries the process has loaded now (what `KOMPOZ_INFO=1`'s block lists): KompozR loads
//! the system's at run time (Vulkan, the window system's, fontconfig, GStreamer …), so what a machine gave an app is
//! seen only here. Linux and Android read `/proc/self/maps`; Windows asks for the process's modules; macOS dyld's
//! images; the web has none.

/// The file names of the loaded dynamic libraries, each once, sorted; empty where the system can't say.
pub fn loaded_libraries() -> Vec<String> {
    let mut names: Vec<String> = paths().iter().filter_map(|p| file_name(p)).collect();
    names.sort();
    names.dedup();
    names
}

/// A path's last component (`/usr/lib/libvulkan.so.1` → `libvulkan.so.1`, `C:\Windows\System32\d3d11.dll` →
/// `d3d11.dll`).
fn file_name(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The libraries' paths in `/proc/self/maps`' text: the mapped files that are shared objects.
#[cfg_attr(not(any(target_os = "linux", target_os = "android")), allow(dead_code))]
fn shared_objects_of_maps(maps: &str) -> Vec<String> {
    maps.lines()
        .filter_map(|line| {
            // (address perms offset dev inode path: the path is what follows the fifth field)
            let mut rest = line;
            for _ in 0..5 {
                rest = rest.trim_start();
                rest = &rest[rest.find(char::is_whitespace)?..];
            }
            let path = rest.trim();
            let name = path.rsplit('/').next()?;
            // (`libvulkan.so`, `libvulkan.so.1.4.321`; not `ld.so.cache`, which the loader maps too)
            let versioned = name.split_once(".so.").is_some_and(|(_, v)| v.starts_with(|c: char| c.is_ascii_digit()));
            (path.starts_with('/') && (name.ends_with(".so") || versioned)).then(|| path.to_string())
        })
        .collect()
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn paths() -> Vec<String> {
    shared_objects_of_maps(&std::fs::read_to_string("/proc/self/maps").unwrap_or_default())
}

#[cfg(windows)]
fn paths() -> Vec<String> {
    crate::windows::sys::loaded_modules()
}

#[cfg(target_os = "macos")]
fn paths() -> Vec<String> {
    crate::macos::sys::loaded_images()
}

#[cfg(not(any(target_os = "linux", target_os = "android", windows, target_os = "macos")))]
fn paths() -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_objects_mapped_are_listed_by_name() {
        let maps = "\
5581a000-5581b000 r--p 00000000 103:02 1234 /home/u/app/target/release/counter
7f00a000-7f00b000 r--p 00000000 103:02 77 /usr/lib/libvulkan.so.1.4.321
7f00b000-7f00c000 r-xp 00001000 103:02 77 /usr/lib/libvulkan.so.1.4.321
7f00c000-7f00d000 rw-p 00000000 00:00 0
7f00d000-7f00e000 r--p 00000000 103:02 88 /usr/lib/my libs/libspaced.so
7f00e000-7f00f000 r--p 00000000 103:02 99 /etc/ld.so.cache
7ffd0000-7ffd1000 r-xp 00000000 00:00 0 [vdso]
";
        let paths = shared_objects_of_maps(maps);
        assert_eq!(
            paths,
            ["/usr/lib/libvulkan.so.1.4.321", "/usr/lib/libvulkan.so.1.4.321", "/usr/lib/my libs/libspaced.so"]
        );
        let mut names: Vec<String> = paths.iter().filter_map(|p| file_name(p)).collect();
        names.dedup();
        assert_eq!(names, ["libvulkan.so.1.4.321", "libspaced.so"]);
        assert_eq!(file_name(r"C:\Windows\System32\d3d11.dll").as_deref(), Some("d3d11.dll"));
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn this_process_has_libc_loaded() {
        assert!(
            loaded_libraries().iter().any(|n| n.starts_with("libc.so") || n.starts_with("libc-")),
            "{:?}",
            loaded_libraries()
        );
    }
}
