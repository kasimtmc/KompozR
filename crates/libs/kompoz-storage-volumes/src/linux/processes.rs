//! (stage 21) Who keeps a mount busy: the processes whose open files, working folder, root, program or mapped
//! files are under its mount point, read from `/proc` as GIO does for its "the volume is busy" dialog (UDisks2 says
//! only that it is busy). Only the user's own processes can be read (and the others' need no answer from the user).

use crate::StorageVolumeProcess;
use std::path::Path;

/// Whether `path` is `dir` or under it.
fn is_under(path: &Path, dir: &Path) -> bool {
    path.starts_with(dir)
}

/// Whether the process whose `/proc` folder is `proc` uses something under `dir`.
fn uses(proc: &Path, dir: &Path) -> bool {
    let link_under = |name: &str| std::fs::read_link(proc.join(name)).is_ok_and(|p| is_under(&p, dir));
    if link_under("cwd") || link_under("exe") || (dir != Path::new("/") && link_under("root")) {
        return true;
    }
    if let Ok(fds) = std::fs::read_dir(proc.join("fd"))
        && fds.flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|p| is_under(&p, dir)))
    {
        return true;
    }
    // (a mapped file: a library, a database; the path is the line's sixth field)
    std::fs::read_to_string(proc.join("maps")).is_ok_and(|maps| {
        maps.lines()
            .filter_map(|l| l.split_whitespace().nth(5))
            .any(|p| p.starts_with('/') && is_under(Path::new(p), dir))
    })
}

/// A process's name and command line (from its `comm` and `cmdline`).
fn process(proc: &Path, pid: u32) -> StorageVolumeProcess {
    let name = std::fs::read_to_string(proc.join("comm")).map(|n| n.trim_end().to_string()).unwrap_or_default();
    let command_line = std::fs::read(proc.join("cmdline"))
        .map(|c| {
            let args: Vec<String> = c
                .split(|&b| b == 0)
                .filter(|a| !a.is_empty())
                .map(|a| String::from_utf8_lossy(a).into_owned())
                .collect();
            args.join(" ")
        })
        .unwrap_or_default();
    StorageVolumeProcess { pid, name, command_line }
}

/// The processes using what is under `mount_point`, by pid (those that can be read: the user's own).
pub(crate) fn processes_using(mount_point: &str) -> Vec<StorageVolumeProcess> {
    let dir = Path::new(mount_point);
    let Ok(procs) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut found: Vec<StorageVolumeProcess> = procs
        .flatten()
        .filter_map(|e| {
            let pid: u32 = e.file_name().to_str()?.parse().ok()?;
            let proc = e.path();
            uses(&proc, dir).then(|| process(&proc, pid))
        })
        .collect();
    found.sort_by_key(|p| p.pid);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_working_in_a_folder_is_found() {
        let dir = std::env::temp_dir().join(format!("kompoz-busy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut child = std::process::Command::new("sleep").arg("30").current_dir(&dir).spawn().unwrap();
        let pid = child.id();
        let found = processes_using(dir.to_str().unwrap());
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&dir);
        let p = found.iter().find(|p| p.pid == pid).unwrap_or_else(|| panic!("{found:?}"));
        assert_eq!((p.name.as_str(), p.command_line.as_str()), ("sleep", "sleep 30"));
        // (a folder nothing uses)
        assert!(processes_using("/nonexistent/kompoz").is_empty());
    }
}
