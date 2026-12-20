//! How many of the machine's cores KompozR's parallel work uses.
//!
//! - [`all_cores`]: every core the process may run on (`std::thread::available_parallelism`: the process's
//!   affinity and CPU quota), 1 where that can't be told (the web, where KompozR's decoders run on one thread).
//! - [`fast_cores`]: the fast ones among them. A phone's CPU (big.LITTLE) and a hybrid desktop CPU mix fast cores
//!   with slow, power-saving ones. Work whose threads wait for each other every frame (a video decoder's threads
//!   decoding one frame's rows together) runs at the pace of its slowest thread, so a thread the system puts on a
//!   slow core holds the others back: on a Snapdragon 8 Gen 3 (two slow cores, six fast ones) VP8 decoded 1080p at
//!   133 frames a second on four threads and at 54 on eight. Such work takes its thread count from here.
//!
//! The fast cores are, where the system tells the cores apart:
//! - Linux and Android: of the cores the process may run on (its affinity, `Cpus_allowed_list`, and the cores
//!   online), those whose capacity (`/sys/devices/system/cpu/cpuN/cpu_capacity`, the scheduler's measure of a
//!   core's speed, 1024 for the fastest) is at least half the highest. The Snapdragon 8 Gen 3 gives 379 for its two
//!   slow cores (a little over a third of the fastest), 867 and 923 for its five middle ones and 1024 for the
//!   fastest: six fast cores. Slow cores sit at a quarter to under half of the fastest on phones' CPUs, middle
//!   and big ones from about 60% up, so half parts them. Without capacities, the cores' highest clock
//!   (`cpufreq/cpuinfo_max_freq`) stands in, and then a core is fast from four fifths of the highest: a clock
//!   leaves out how much a core does per cycle, and the same phone's slow cores run at 69% of the fastest's
//!   clock while doing 37% of its work. A machine whose cores are all alike (every capacity the same) has all of
//!   them fast. Before both, a hybrid Intel CPU's performance cores (`/sys/devices/cpu_core/cpus`, beside
//!   `/sys/devices/cpu_atom/cpus`), which the kernel may give the same capacity as its efficiency cores: an
//!   i7-13620H gives 1024 for all 16, its performance cores' 12 threads listed as `cpu_core`, as Windows counts them.
//! - macOS and iOS: the performance cores (`hw.perflevel0.logicalcpu`); Apple's efficiency cores are left out.
//! - Windows: the cores of every efficiency class but the lowest (`GetSystemCpuSetInformation`), so a hybrid
//!   Intel CPU's performance cores, or a three-tier Arm CPU's two upper tiers as on Linux; all of them where every
//!   core is of one class.
//! - Elsewhere (the web): [`all_cores`].
//!
//! Neither is ever more than [`all_cores`] or less than 1. Both read the system each time (a handful of small
//! files on Linux): the cores a process may use change with it, e.g. an Android app's when it goes to the
//! background, so call them where work is set up (a decoder made), not in a hot loop.

use std::num::NonZero;

/// Every core the process may run on (its affinity and CPU quota), at least 1; 1 where that can't be told (the
/// web). For work whose threads don't wait for each other.
pub fn all_cores() -> usize {
    std::thread::available_parallelism().map_or(1, NonZero::get)
}

/// The fast cores the process may run on (see the crate's documentation), at least 1 and at most [`all_cores`];
/// all of them where the system doesn't tell them apart. For work whose threads wait for each other.
pub fn fast_cores() -> usize {
    let all = all_cores();
    platform_fast().map_or(all, |n| n.clamp(1, all))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn platform_fast() -> Option<usize> {
    sysfs::fast_cores(std::path::Path::new("/"))
}

#[cfg(target_vendor = "apple")]
fn platform_fast() -> Option<usize> {
    apple::performance_cores()
}

#[cfg(windows)]
fn platform_fast() -> Option<usize> {
    windows::fast_cores()
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple", windows)))]
fn platform_fast() -> Option<usize> {
    None
}

/// How many of `measures` (one a core: a capacity or a clock) are at least `num / den` of the highest; all of
/// them when none is above 0.
#[cfg_attr(not(any(target_os = "linux", target_os = "android", test)), allow(dead_code))]
fn count_fast(measures: &[u64], num: u64, den: u64) -> usize {
    let top = measures.iter().copied().max().unwrap_or(0);
    if top == 0 {
        return measures.len();
    }
    measures.iter().filter(|&&m| u128::from(m) * u128::from(den) >= u128::from(top) * u128::from(num)).count()
}

/// How many cores of `classes` (one a core: Windows' efficiency class, higher is faster) are of a class above the
/// lowest; all of them when every core is of one class; `None` for no cores.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn count_above_lowest(classes: &[u8]) -> Option<usize> {
    let lowest = *classes.iter().min()?;
    let above = classes.iter().filter(|&&c| c > lowest).count();
    Some(if above == 0 { classes.len() } else { above })
}

/// Linux's and Android's description of the cores, read from a root directory (`/`, or a test's).
#[cfg_attr(not(any(target_os = "linux", target_os = "android", test)), allow(dead_code))]
mod sysfs {
    use std::path::Path;

    /// The fast cores the process may run on, from the files under `root`: `None` when they don't say.
    pub(crate) fn fast_cores(root: &Path) -> Option<usize> {
        let cpus = cpus(root)?;
        if let Some(n) = hybrid_cores(root, &cpus) {
            return Some(n);
        }
        let measure = |file: &str| -> Option<Vec<u64>> {
            cpus.iter().map(|c| read_number(&root.join(format!("sys/devices/system/cpu/cpu{c}/{file}")))).collect()
        };
        if let Some(capacities) = measure("cpu_capacity") {
            return Some(super::count_fast(&capacities, 1, 2));
        }
        measure("cpufreq/cpuinfo_max_freq").map(|clocks| super::count_fast(&clocks, 4, 5))
    }

    /// On a hybrid Intel CPU, the performance cores among `cpus`: the kernel's performance-monitoring units list
    /// them apart (`/sys/devices/cpu_core/cpus`, the performance cores; `/sys/devices/cpu_atom/cpus`, the efficiency
    /// cores), while it may give every core the same capacity. All of `cpus` when none of them is a performance core
    /// (a process kept on efficiency cores: those are alike). `None` where the two lists aren't both there.
    fn hybrid_cores(root: &Path, cpus: &[usize]) -> Option<usize> {
        let list = |pmu: &str| {
            std::fs::read_to_string(root.join(format!("sys/devices/{pmu}/cpus"))).ok().and_then(|l| parse_cpu_list(&l))
        };
        let (performance, _efficiency) = (list("cpu_core")?, list("cpu_atom")?);
        let fast = cpus.iter().filter(|c| performance.contains(c)).count();
        Some(if fast == 0 { cpus.len() } else { fast })
    }

    /// The cores the process may run on: those of its affinity (the calling thread's, as
    /// `sched_getaffinity(0)` gives) that are online; `None` when neither file says (or they share none).
    fn cpus(root: &Path) -> Option<Vec<usize>> {
        let allowed = ["proc/thread-self/status", "proc/self/status"]
            .iter()
            .find_map(|f| std::fs::read_to_string(root.join(f)).ok())
            .and_then(|status| allowed_list(&status));
        let online = std::fs::read_to_string(root.join("sys/devices/system/cpu/online"))
            .ok()
            .and_then(|list| parse_cpu_list(&list));
        let cpus = match (allowed, online) {
            (Some(allowed), Some(online)) => allowed.into_iter().filter(|c| online.contains(c)).collect(),
            (Some(cpus), None) | (None, Some(cpus)) => cpus,
            (None, None) => return None,
        };
        (!cpus.is_empty()).then_some(cpus)
    }

    /// The `Cpus_allowed_list` of a `/proc/…/status`.
    pub(crate) fn allowed_list(status: &str) -> Option<Vec<usize>> {
        let line = status.lines().find_map(|l| l.strip_prefix("Cpus_allowed_list:"))?;
        parse_cpu_list(line)
    }

    /// A kernel's list of cores, `0-3,5,7-8` (ranges and single cores, commas between): `None` when it isn't one
    /// (or names a core past 65535, no machine's).
    pub(crate) fn parse_cpu_list(list: &str) -> Option<Vec<usize>> {
        const MAX: usize = 1 << 16;
        let mut cpus = Vec::new();
        for part in list.trim().split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (first, last) = match part.split_once('-') {
                Some((a, b)) => (a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?),
                None => {
                    let c = part.parse::<usize>().ok()?;
                    (c, c)
                }
            };
            if first > last || last >= MAX {
                return None;
            }
            cpus.extend(first..=last);
        }
        cpus.sort_unstable();
        cpus.dedup();
        Some(cpus)
    }

    fn read_number(path: &Path) -> Option<u64> {
        std::fs::read_to_string(path).ok()?.trim().parse().ok()
    }
}

/// Windows' CPU sets (`SYSTEM_CPU_SET_INFORMATION`), as `GetSystemCpuSetInformation` writes them.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
mod cpu_sets {
    /// The efficiency class of every CPU set in `bytes`: records of `Size` (u32) and `Type` (u32, 0 for a CPU
    /// set), a CPU set's `EfficiencyClass` the byte at 18. Records past the end, or too short, end the walk.
    pub(crate) fn efficiency_classes(bytes: &[u8]) -> Vec<u8> {
        let mut classes = Vec::new();
        let mut at = 0;
        while let Some(head) = bytes.get(at..at + 8) {
            let size = u32::from_ne_bytes([head[0], head[1], head[2], head[3]]) as usize;
            let kind = u32::from_ne_bytes([head[4], head[5], head[6], head[7]]);
            if size < 8 || at + size > bytes.len() {
                break;
            }
            if kind == 0 && size > 18 {
                classes.push(bytes[at + 18]);
            }
            at += size;
        }
        classes
    }
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemCpuSetInformation(
            information: *mut c_void,
            buffer_length: u32,
            returned_length: *mut u32,
            process: *mut c_void,
            flags: u32,
        ) -> i32;
    }

    /// The cores of every efficiency class but the lowest (all where there is one class).
    pub(crate) fn fast_cores() -> Option<usize> {
        let mut len = 0u32;
        // SAFETY: a null buffer of length 0 asks only for the length needed, written to `len` (a valid, writable
        // u32); no process is named (null: optional). The call fails (insufficient buffer) as expected.
        unsafe { GetSystemCpuSetInformation(null_mut(), 0, &mut len, null_mut(), 0) };
        if len == 0 {
            return None;
        }
        // (u64s: the records' alignment, 8)
        let mut buffer = vec![0u64; (len as usize).div_ceil(8)];
        let capacity = u32::try_from(buffer.len() * 8).ok()?;
        // SAFETY: `buffer` is `capacity` writable bytes, aligned to 8 as the records are; the call writes at most
        // `capacity` bytes into it and the length it wrote into `len`. Nothing else is touched.
        let ok = unsafe { GetSystemCpuSetInformation(buffer.as_mut_ptr().cast(), capacity, &mut len, null_mut(), 0) };
        if ok == 0 {
            return None;
        }
        let bytes: Vec<u8> = buffer.iter().flat_map(|w| w.to_ne_bytes()).collect();
        let written = (len as usize).min(bytes.len());
        super::count_above_lowest(&super::cpu_sets::efficiency_classes(&bytes[..written]))
    }
}

#[cfg(target_vendor = "apple")]
mod apple {
    use std::ffi::{CStr, c_char, c_int, c_void};

    unsafe extern "C" {
        fn sysctlbyname(
            name: *const c_char,
            oldp: *mut c_void,
            oldlenp: *mut usize,
            newp: *mut c_void,
            newlen: usize,
        ) -> c_int;
    }

    /// The performance cores (performance level 0, the fastest), `None` where the system doesn't say (before macOS
    /// 12 and iOS 15).
    pub(crate) fn performance_cores() -> Option<usize> {
        let cores = sysctl_u32(c"hw.perflevel0.logicalcpu")?;
        (cores > 0).then_some(cores as usize)
    }

    fn sysctl_u32(name: &CStr) -> Option<u32> {
        let mut value = 0u32;
        let mut len = size_of::<u32>();
        // SAFETY: `name` is a NUL-terminated string; `value` is `len` (4) writable bytes, and `len` a writable
        // usize the call sets to the bytes it wrote; nothing is set (null new value, length 0).
        let r = unsafe { sysctlbyname(name.as_ptr(), (&raw mut value).cast(), &mut len, std::ptr::null_mut(), 0) };
        (r == 0 && len == size_of::<u32>()).then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::sysfs::{allowed_list, fast_cores, parse_cpu_list};
    use super::{count_above_lowest, count_fast, cpu_sets::efficiency_classes};

    /// A directory of its own for a test's fake root, removed when dropped.
    struct Root(PathBuf);

    impl Root {
        fn new(name: &str) -> Root {
            let dir = std::env::temp_dir().join(format!("kompoz-cpus-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Root(dir)
        }

        fn write(&self, file: &str, text: &str) -> &Root {
            let path = self.0.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
            self
        }

        fn cpu(&self, cpu: usize, file: &str, value: u64) -> &Root {
            self.write(&format!("sys/devices/system/cpu/cpu{cpu}/{file}"), &format!("{value}\n"))
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The Snapdragon 8 Gen 3's cores as its kernel gives them.
    const PHONE: [(u64, u64); 8] = [
        (379, 2265600),
        (379, 2265600),
        (923, 3148800),
        (923, 3148800),
        (923, 3148800),
        (867, 2956800),
        (867, 2956800),
        (1024, 3302400),
    ];

    fn phone(name: &str, capacities: bool, clocks: bool) -> Root {
        let root = Root::new(name);
        for (cpu, (capacity, clock)) in PHONE.into_iter().enumerate() {
            if capacities {
                root.cpu(cpu, "cpu_capacity", capacity);
            }
            if clocks {
                root.cpu(cpu, "cpufreq/cpuinfo_max_freq", clock);
            }
        }
        root.write("sys/devices/system/cpu/online", "0-7\n");
        root.write("proc/self/status", "Name:\tbench\nCpus_allowed:\tff\nCpus_allowed_list:\t0-7\nMems_allowed:\t1\n");
        root
    }

    #[test]
    fn cpu_lists() {
        assert_eq!(parse_cpu_list("0-7\n"), Some((0..8).collect()));
        assert_eq!(parse_cpu_list("0-3,5,7-8"), Some(vec![0, 1, 2, 3, 5, 7, 8]));
        assert_eq!(parse_cpu_list("5, 1-2 ,1"), Some(vec![1, 2, 5]));
        assert_eq!(parse_cpu_list("\n"), Some(vec![]));
        assert_eq!(parse_cpu_list("3-1"), None);
        assert_eq!(parse_cpu_list("0-x"), None);
        assert_eq!(parse_cpu_list("0-99999999999"), None);
        assert_eq!(
            allowed_list("Name:\tx\nCpus_allowed:\tf3\nCpus_allowed_list:\t0-1,4-7\n"),
            Some(vec![0, 1, 4, 5, 6, 7])
        );
        assert_eq!(allowed_list("Name:\tx\n"), None);
    }

    #[test]
    fn counts() {
        let capacities: Vec<u64> = PHONE.iter().map(|p| p.0).collect();
        let clocks: Vec<u64> = PHONE.iter().map(|p| p.1).collect();
        assert_eq!(count_fast(&capacities, 1, 2), 6);
        assert_eq!(count_fast(&clocks, 4, 5), 6);
        // (at half, a clock would keep the slow cores)
        assert_eq!(count_fast(&clocks, 1, 2), 8);
        assert_eq!(count_fast(&[1024; 16], 1, 2), 16);
        assert_eq!(count_fast(&[0, 0, 0], 1, 2), 3);
        assert_eq!(count_fast(&[], 1, 2), 0);
        assert_eq!(count_above_lowest(&[0, 0, 0, 0]), Some(4));
        assert_eq!(count_above_lowest(&[1, 1, 1, 1, 1, 1, 0, 0, 0, 0]), Some(6));
        assert_eq!(count_above_lowest(&[0, 0, 1, 1, 1, 1, 1, 2]), Some(6));
        assert_eq!(count_above_lowest(&[]), None);
    }

    #[test]
    fn phone_capacities_and_clocks() {
        assert_eq!(fast_cores(phone("caps", true, true).path()), Some(6));
        // (clocks alone: the stricter four fifths)
        assert_eq!(fast_cores(phone("clocks", false, true).path()), Some(6));
        assert_eq!(fast_cores(phone("none", false, false).path()), None);
    }

    #[test]
    fn affinity_and_online() {
        // An app on the slow cores and one fast one: the fast one alone.
        let root = phone("affinity", true, false);
        root.write("proc/thread-self/status", "Cpus_allowed_list:\t0-1,7\n");
        assert_eq!(fast_cores(root.path()), Some(1));
        // On the slow cores alone: those are alike, all of them.
        root.write("proc/thread-self/status", "Cpus_allowed_list:\t0-1\n");
        assert_eq!(fast_cores(root.path()), Some(2));
        // The thread's own affinity before the process's; cores offline left out.
        root.write("proc/thread-self/status", "Cpus_allowed_list:\t0-7\n");
        root.write("sys/devices/system/cpu/online", "0-5\n");
        assert_eq!(fast_cores(root.path()), Some(4));
        // A list naming cores that don't exist (the possible ones): those online.
        root.write("proc/thread-self/status", "Cpus_allowed_list:\t0-63\n");
        root.write("sys/devices/system/cpu/online", "0-7\n");
        assert_eq!(fast_cores(root.path()), Some(6));
        // No affinity file: the cores online.
        let root = phone("online-only", true, false);
        std::fs::remove_file(root.path().join("proc/self/status")).unwrap();
        assert_eq!(fast_cores(root.path()), Some(6));
        // A capacity missing: the clocks; neither: nothing said.
        let root = phone("missing", true, true);
        std::fs::remove_file(root.path().join("sys/devices/system/cpu/cpu3/cpu_capacity")).unwrap();
        assert_eq!(fast_cores(root.path()), Some(6));
        std::fs::remove_file(root.path().join("sys/devices/system/cpu/cpu3/cpufreq/cpuinfo_max_freq")).unwrap();
        assert_eq!(fast_cores(root.path()), None);
        // No list of cores at all, or one sharing none with the affinity.
        let root = Root::new("empty");
        assert_eq!(fast_cores(root.path()), None);
        root.write("proc/self/status", "Cpus_allowed_list:\t8-9\n").write("sys/devices/system/cpu/online", "0-7\n");
        assert_eq!(fast_cores(root.path()), None);
    }

    #[test]
    fn uniform_desktop() {
        // A 16-thread desktop whose kernel gives every core the same capacity, though their clocks differ (a hybrid
        // Intel CPU's efficiency cores at 3.6 GHz, its performance cores at 4.7 and 4.9): the capacities decide.
        let root = Root::new("desktop");
        for cpu in 0..16 {
            root.cpu(cpu, "cpu_capacity", 1024);
            root.cpu(cpu, "cpufreq/cpuinfo_max_freq", [4_700_000, 4_900_000, 3_600_000][cpu / 4 % 3]);
        }
        root.write("proc/self/status", "Cpus_allowed_list:\t0-15\n").write("sys/devices/system/cpu/online", "0-15\n");
        assert_eq!(fast_cores(root.path()), Some(16));
    }

    #[test]
    fn hybrid_intel() {
        // The i7-13620H: 6 performance cores with two threads each (0-11), 4 efficiency cores (12-15), every
        // capacity 1024: the performance cores, as Windows' efficiency classes give them.
        let root = Root::new("hybrid");
        for cpu in 0..16 {
            root.cpu(cpu, "cpu_capacity", 1024);
        }
        root.write("proc/self/status", "Cpus_allowed_list:\t0-15\n").write("sys/devices/system/cpu/online", "0-15\n");
        root.write("sys/devices/cpu_core/cpus", "0-11\n").write("sys/devices/cpu_atom/cpus", "12-15\n");
        assert_eq!(fast_cores(root.path()), Some(12));
        // An affinity across both: its performance cores.
        root.write("proc/self/status", "Cpus_allowed_list:\t10-15\n");
        assert_eq!(fast_cores(root.path()), Some(2));
        // Efficiency cores alone: all of them.
        root.write("proc/self/status", "Cpus_allowed_list:\t12-15\n");
        assert_eq!(fast_cores(root.path()), Some(4));
        // One list alone (a CPU of one kind, or an older kernel): the capacities.
        std::fs::remove_file(root.path().join("sys/devices/cpu_atom/cpus")).unwrap();
        root.write("proc/self/status", "Cpus_allowed_list:\t0-15\n");
        assert_eq!(fast_cores(root.path()), Some(16));
    }

    /// A CPU set record as Windows writes it: 32 bytes, `EfficiencyClass` at 18.
    fn cpu_set(class: u8) -> Vec<u8> {
        let mut record = vec![0u8; 32];
        record[..4].copy_from_slice(&32u32.to_ne_bytes());
        record[18] = class;
        record
    }

    #[test]
    fn windows_cpu_sets() {
        let mut bytes: Vec<u8> = [1, 1, 0, 0].into_iter().flat_map(cpu_set).collect();
        assert_eq!(efficiency_classes(&bytes), vec![1, 1, 0, 0]);
        // A record of another type is skipped; a cut one ends the walk.
        let mut other = cpu_set(7);
        other[4] = 1;
        bytes.extend(other);
        bytes.extend(&cpu_set(1)[..20]);
        assert_eq!(efficiency_classes(&bytes), vec![1, 1, 0, 0]);
        // A size too small to step by ends it too.
        let mut zero = cpu_set(1);
        zero[..4].copy_from_slice(&0u32.to_ne_bytes());
        assert_eq!(efficiency_classes(&zero), Vec::<u8>::new());
    }

    #[test]
    fn the_machines_own() {
        let all = super::all_cores();
        let fast = super::fast_cores();
        println!("this machine: {fast} fast cores of {all}");
        assert!(all >= 1 && (1..=all).contains(&fast), "{fast} of {all}");
    }
}
