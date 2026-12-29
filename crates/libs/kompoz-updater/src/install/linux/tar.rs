//! The tar install's update (updater.md section 6.3): the packager's `.tar.gz` (`<pkg>-<v>-linux-<arch>/` holding
//! `bin/<prog>` → `../lib/<pkg>/<prog>`, `lib/<pkg>/` with `kompoz-installed-files.txt`, `share/…`, a README.txt)
//! unpacked by kompoz-archive into the updater's own folder (every path kept under it, no link leaving it, no device
//! file), its list checked against what it holds, then swapped into the prefix by the library's fixed script
//! ([`SCRIPT`]): `lib/<pkg>` → `lib/.<pkg>-old`, the new one moved in, the rest of the layout written over the old
//! one file by file (each a rename), the old list's paths that the new one lacks removed — and on any failure
//! before that, what was there put back.
//!
//! A prefix the user can write (`~/.local`) runs the script as the user; one they can't (`/usr/local`) runs it
//! through `pkexec /bin/sh -c '<script>' sh <staged> <prefix> <pkg>`: one prompt, the paths positional arguments,
//! never spliced into the script. `lib/.<pkg>-old` holds the running version's files until the next start removes
//! it (a prefix the user can't write: the next update's script does).

use super::{Tools, arg, text, writable};
use crate::install::{InstallEvents, InstallJob, Installed, Installer};
use crate::kind::Detected;
use crate::restart::Restart;
use crate::state::UpdateError;
use kompoz_archive::tar::TarReader;
use kompoz_http::LocalBoxFuture;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The swap, the library's own text (`sh -c '<SCRIPT>' sh <staged> <prefix> <pkg>`).
pub(crate) const SCRIPT: &str = include_str!("tar-swap.sh");
/// The packager's list of what a tar install holds, in `lib/<pkg>/`.
pub(crate) const INSTALLED_FILES: &str = "kompoz-installed-files.txt";
/// The most a `.tar.gz` unpacks to (its whole tar is read in memory).
const UNPACKED_LIMIT: u64 = 4 << 30;

pub(crate) struct TarInstaller {
    pub(crate) tools: Tools,
    /// Whether the swap runs through `pkexec`: none, as the prefix's permissions say (a test says).
    pub(crate) privileged: Option<bool>,
}

impl Installer for TarInstaller {
    fn install(
        &self,
        job: InstallJob,
        events: InstallEvents,
    ) -> LocalBoxFuture<'static, Result<Installed, UpdateError>> {
        let _ = events;
        let tools = self.tools.clone();
        let privileged = self.privileged;
        Box::pin(async move {
            let file = job.file.clone().ok_or(UpdateError::NoAsset)?;
            let prefix = job.detected.prefix.clone().ok_or(UpdateError::NoAsset)?;
            let running = job.detected.program.clone().ok_or(UpdateError::NoAsset)?;
            let name = running.file_name().map(PathBuf::from).ok_or(UpdateError::NoAsset)?;
            let package = job.config.package.clone();
            let staging = job.staging.join(format!("tar-{}", job.info.available_version));
            let at = prefix.clone();
            let program = name.clone();
            kompoz_coroutines::with_background(move || {
                let result = (|| {
                    let staged = unpack(&file, &staging, &package, &program)?;
                    let privileged = privileged.unwrap_or_else(|| needs_privilege(&at));
                    swap(&tools, &staged, &at, &package, privileged)
                })();
                let _ = std::fs::remove_dir_all(&staging);
                result
            })
            .await?;
            let program = prefix.join("lib").join(&job.config.package).join(name);
            Ok(Installed::Restart(Restart::Program { program, args: job.args }))
        })
    }

    fn clean_up(&self, detected: &Detected) {
        let Some(prefix) = detected.prefix.clone() else { return };
        // (the package's name: the program's folder, `<prefix>/lib/<pkg>/<prog>`)
        let Some(package) = detected.program.as_deref().and_then(Path::parent).and_then(Path::file_name) else {
            return;
        };
        let package = package.to_string_lossy().into_owned();
        // (an old version's files may be many: removed on a worker; a prefix the user can't write keeps them until
        // the next update's script)
        std::thread::spawn(move || {
            let lib = prefix.join("lib");
            for leftover in [format!(".{package}-old"), format!(".{package}-update")] {
                let _ = std::fs::remove_dir_all(lib.join(leftover));
            }
        });
    }
}

/// Whether the swap needs root: the prefix's `lib`, `bin` or `share` (those there), or the prefix where `lib`
/// isn't yet, not the user's to write.
pub(crate) fn needs_privilege(prefix: &Path) -> bool {
    let dirs = ["lib", "bin", "share"].map(|d| prefix.join(d));
    let there: Vec<&PathBuf> = dirs.iter().filter(|d| d.is_dir()).collect();
    if there.is_empty() {
        return !writable(prefix);
    }
    there.iter().any(|d| !writable(d))
}

/// The `.tar.gz` at `file` unpacked into `staging` (emptied first) and checked: one top folder, holding
/// `lib/<package>/<program>` and its list, every listed path a relative one it has. The top folder's path.
pub(crate) fn unpack(file: &Path, staging: &Path, package: &str, program: &Path) -> Result<PathBuf, UpdateError> {
    let bad = |why: String| UpdateError::BadRelease(format!("{}: {why}", file.display()));
    let limit = UNPACKED_LIMIT.min(usize::MAX as u64) as usize;
    let tar = TarReader::open(file, limit).map_err(|e| bad(e.to_string()))?;
    let mut tops = tar.entries().iter().map(|e| e.path.split('/').next().unwrap_or_default()).filter(|t| !t.is_empty());
    let top = tops.next().ok_or_else(|| bad("an empty archive".into()))?.to_string();
    if tops.any(|t| t != top) {
        return Err(bad("more than one top folder".into()));
    }
    let _ = std::fs::remove_dir_all(staging);
    tar.extract(staging).map_err(|e| bad(e.to_string()))?;
    let root = staging.join(&top);
    let own = format!("lib/{package}/{INSTALLED_FILES}");
    let list = std::fs::read_to_string(root.join(&own)).map_err(|e| bad(format!("{own}: {e}")))?;
    let mut has_own = false;
    for line in list.lines() {
        if !listable(line) {
            return Err(bad(format!("{own} lists {line:?}")));
        }
        if std::fs::symlink_metadata(root.join(line)).map(|m| m.is_dir()).unwrap_or(true) {
            return Err(bad(format!("{own} lists {line:?}, which it hasn't as a file or a link")));
        }
        has_own |= line == own;
    }
    if !has_own {
        return Err(bad(format!("{own} doesn't list itself")));
    }
    let main = Path::new("lib").join(package).join(program);
    if !std::fs::metadata(root.join(&main)).is_ok_and(|m| m.is_file()) {
        return Err(bad(format!("no {}", main.display())));
    }
    Ok(root)
}

/// Whether a list's line is a path the swap takes: relative, `/`-separated, no empty, `.` or `..` part.
fn listable(line: &str) -> bool {
    !line.is_empty()
        && !line.starts_with('/')
        && !line.contains('\\')
        && line.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The script's argv after `sh` (`-c <SCRIPT> sh <staged> <prefix> <package>`).
pub(crate) fn script_args(staged: &Path, prefix: &Path, package: &str) -> Vec<OsString> {
    vec![text("-c"), text(SCRIPT), text("sh"), arg(staged), arg(prefix), text(package)]
}

/// The script run on `staged` into `prefix`: as the user, or through `pkexec` (`privileged`).
pub(crate) fn swap(
    tools: &Tools,
    staged: &Path,
    prefix: &Path,
    package: &str,
    privileged: bool,
) -> Result<(), UpdateError> {
    let shell = Path::new("/bin/sh");
    let args = script_args(staged, prefix, package);
    if privileged {
        let mut argv = vec![arg(shell)];
        argv.extend(args);
        return tools.pkexec(&argv);
    }
    let (code, message) = super::run(shell, &args)?;
    match code {
        Some(0) => Ok(()),
        code => Err(UpdateError::InstallFailed { code, message }),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Dir, block_on, events, job, root};
    use super::*;
    use crate::kind::InstallKind;
    use kompoz_archive::write::{Entry, Kind};
    use std::collections::BTreeMap;
    use std::os::unix::fs::PermissionsExt;

    /// Raf's tar.gz at `version`: its program, a data file beside it, `bin/raf` linking to it, and `share` files.
    fn archive(dir: &Dir, version: &str, share: &[&str]) -> PathBuf {
        let top = format!("raf-{version}-linux-x86_64");
        let mut files: Vec<(String, Kind)> = vec![
            ("README.txt".into(), bytes("readme", 0o644)),
            ("lib/raf/raf".into(), bytes(&format!("raf {version}"), 0o755)),
            ("lib/raf/data.txt".into(), bytes(version, 0o644)),
            ("bin/raf".into(), Kind::Symlink("../lib/raf/raf".into())),
        ];
        for s in share {
            files.push((format!("share/{s}"), bytes(&format!("{s} {version}"), 0o644)));
        }
        let mut list: Vec<String> = files.iter().map(|(p, _)| p.clone()).filter(|p| p != "README.txt").collect();
        list.push(format!("lib/raf/{INSTALLED_FILES}"));
        list.sort();
        let text: String = list.iter().map(|p| format!("{p}\n")).collect();
        files.push((format!("lib/raf/{INSTALLED_FILES}"), bytes(&text, 0o644)));
        let mut entries = vec![Entry { path: top.clone(), kind: Kind::Dir }];
        let mut dirs = std::collections::BTreeSet::new();
        for (p, _) in &files {
            let mut at = String::new();
            for part in p.split('/').collect::<Vec<_>>().split_last().unwrap().1 {
                at = if at.is_empty() { part.to_string() } else { format!("{at}/{part}") };
                dirs.insert(at.clone());
            }
        }
        for d in dirs {
            entries.push(Entry { path: format!("{top}/{d}"), kind: Kind::Dir });
        }
        for (p, kind) in files {
            entries.push(Entry { path: format!("{top}/{p}"), kind });
        }
        let out = dir.path(&format!("updates/{top}.tar.gz"));
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(&out, kompoz_archive::write::gzip(&kompoz_archive::write::tar(&entries).unwrap())).unwrap();
        out
    }

    fn bytes(text: &str, mode: u32) -> Kind {
        Kind::Bytes { mode, data: text.as_bytes().to_vec() }
    }

    /// Every path under `dir` and what it is: a file's text and mode, a link's target, a folder.
    fn tree(dir: &Path) -> BTreeMap<String, String> {
        fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, String>) {
            for entry in std::fs::read_dir(at).unwrap().flatten() {
                let path = entry.path();
                let rel = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                let meta = std::fs::symlink_metadata(&path).unwrap();
                if meta.file_type().is_symlink() {
                    out.insert(rel, format!("-> {}", std::fs::read_link(&path).unwrap().display()));
                } else if meta.is_dir() {
                    out.insert(rel, "/".into());
                    walk(root, &path, out);
                } else {
                    let mode = meta.permissions().mode() & 0o777;
                    out.insert(rel, format!("{:o} {}", mode, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(dir, dir, &mut out);
        out
    }

    /// The 0.1.0 tar installed in `<dir>/prefix` as a user would (unpacked, copied in), plus a file of the user's.
    fn installed(dir: &Dir, share: &[&str]) -> PathBuf {
        let file = archive(dir, "0.1.0", share);
        let staged = unpack(&file, &dir.path("first"), "raf", Path::new("raf")).unwrap();
        let prefix = dir.path("prefix");
        std::fs::create_dir_all(&prefix).unwrap();
        let copied = std::process::Command::new("cp")
            .args(["-R", "-P", "--"])
            .arg(staged.join("bin"))
            .arg(staged.join("lib"))
            .arg(staged.join("share"))
            .arg(&prefix)
            .status()
            .unwrap();
        assert!(copied.success());
        dir.write("prefix/share/applications/other.desktop", "not raf's", 0o644);
        prefix
    }

    fn tar_job(dir: &Dir, prefix: &Path, file: PathBuf) -> crate::install::InstallJob {
        let mut detected = Detected::of(InstallKind::Tar);
        detected.prefix = Some(prefix.to_path_buf());
        detected.program = Some(prefix.join("lib/raf/raf"));
        job(detected, Some(file), dir.path("updates"))
    }

    #[test]
    fn the_tar_is_unpacked_swapped_and_pruned() {
        let dir = Dir::new("tar-swap");
        let prefix = installed(&dir, &["applications/raf.desktop", "licenses/raf/crates/old.txt", "man/man1/raf.1"]);
        let file = archive(&dir, "0.2.0", &["applications/raf.desktop", "metainfo/raf.metainfo.xml", "man/man1/raf.1"]);
        let installer = TarInstaller { tools: dir.tools(), privileged: Some(false) };
        let installed = block_on(installer.install(tar_job(&dir, &prefix, file), events().0)).unwrap();
        let after = tree(&prefix);
        assert_eq!(after["lib/raf/raf"], "755 raf 0.2.0");
        assert_eq!(after["lib/raf/data.txt"], "644 0.2.0");
        assert_eq!(after["bin/raf"], "-> ../lib/raf/raf");
        assert_eq!(after["share/applications/raf.desktop"], "644 applications/raf.desktop 0.2.0");
        assert_eq!(after["share/metainfo/raf.metainfo.xml"], "644 metainfo/raf.metainfo.xml 0.2.0");
        assert_eq!(after["share/applications/other.desktop"], "644 not raf's", "the user's own kept");
        // (the old version's path the new one lacks removed, and the folders it leaves empty)
        assert!(!after.keys().any(|k| k.starts_with("share/licenses/raf")), "{after:#?}");
        // (the running version's files aside until the next start; no staging, no temporaries)
        assert_eq!(after["lib/.raf-old/raf"], "755 raf 0.1.0");
        assert!(!after.keys().any(|k| k.contains(".kompoz-") || k.starts_with("lib/.raf-update")), "{after:#?}");
        assert!(!dir.path("updates/tar-0.2.0").exists());
        match installed {
            Installed::Restart(Restart::Program { program, args }) => {
                assert_eq!(program, prefix.join("lib/raf/raf"));
                assert_eq!(args, ["--open", "a b"]);
            }
            _ => panic!("not a restart"),
        }
        // The next start removes the old version.
        let mut detected = Detected::of(InstallKind::Tar);
        detected.prefix = Some(prefix.clone());
        detected.program = Some(prefix.join("lib/raf/raf"));
        installer.clean_up(&detected);
        assert!(kompoz_platform_sys::linux::dbus::testing::wait_for(std::time::Duration::from_secs(5), || {
            !prefix.join("lib/.raf-old").exists()
        }));
    }

    #[test]
    fn a_failing_swap_puts_back_what_was_there() {
        let dir = Dir::new("tar-rollback");
        let prefix = installed(&dir, &["applications/raf.desktop", "man/man1/raf.1"]);
        // A folder where the new version has a file: the swap fails after the package's folder and the desktop
        // entry were replaced.
        std::fs::create_dir_all(prefix.join("share/zz/raf.conf")).unwrap();
        let before = tree(&prefix);
        let file = archive(&dir, "0.2.0", &["applications/raf.desktop", "man/man1/raf.1", "zz/raf.conf"]);
        let installer = TarInstaller { tools: dir.tools(), privileged: Some(false) };
        let result = block_on(installer.install(tar_job(&dir, &prefix, file), events().0));
        assert!(
            matches!(result, Err(UpdateError::InstallFailed { code: Some(1), ref message }) if message.contains("a folder where the new version has a file")),
            "{:?}",
            result.err()
        );
        assert_eq!(tree(&prefix), before, "everything as it was");
    }

    #[test]
    fn a_damaged_or_wrong_archive_is_refused_before_anything_is_touched() {
        let dir = Dir::new("tar-refused");
        let prefix = installed(&dir, &["applications/raf.desktop"]);
        let before = tree(&prefix);
        let installer = TarInstaller { tools: dir.tools(), privileged: Some(false) };
        // Not a tar.
        let junk = dir.write("updates/junk.tar.gz", "junk", 0o644);
        let result = block_on(installer.install(tar_job(&dir, &prefix, junk), events().0));
        assert!(matches!(result, Err(UpdateError::BadRelease(_))), "{:?}", result.err());
        // A path leaving the target.
        let evil = kompoz_archive::write::tar(&[Entry { path: "x/../../evil".into(), kind: bytes("x", 0o644) }]);
        if let Ok(evil) = evil {
            let at = dir.path("updates/evil.tar.gz");
            std::fs::write(&at, kompoz_archive::write::gzip(&evil)).unwrap();
            let result = block_on(installer.install(tar_job(&dir, &prefix, at), events().0));
            assert!(matches!(result, Err(UpdateError::BadRelease(_))), "{:?}", result.err());
        }
        // Another program's archive (no lib/raf/raf).
        let file = archive(&dir, "0.2.0", &[]);
        let staged = unpack(&file, &dir.path("check"), "raf", Path::new("other"));
        assert!(matches!(staged, Err(UpdateError::BadRelease(ref m)) if m.ends_with("no lib/raf/other")));
        assert_eq!(tree(&prefix), before);
        assert!(!dir.path("evil").exists());
        // A list naming what isn't there, or leaving the prefix.
        assert!(!listable("../x") && !listable("/etc/x") && !listable("a//b") && !listable("a/./b") && !listable(""));
        assert!(listable("share/applications/raf.desktop"));
    }

    #[test]
    fn a_prefix_the_user_cant_write_swaps_through_pkexec() {
        let dir = Dir::new("tar-pkexec");
        let prefix = installed(&dir, &["applications/raf.desktop"]);
        // The stub pkexec runs what it is given, as the user here (as root it would).
        dir.stub("pkexec", "exec \"$@\"");
        let file = archive(&dir, "0.2.0", &["applications/raf.desktop"]);
        let installer = TarInstaller { tools: dir.tools(), privileged: Some(true) };
        block_on(installer.install(tar_job(&dir, &prefix, file.clone()), events().0)).unwrap();
        assert_eq!(tree(&prefix)["lib/raf/raf"], "755 raf 0.2.0");
        let argv = dir.argv("pkexec").unwrap().join("\n");
        let staged = dir.path("updates/tar-0.2.0/raf-0.2.0-linux-x86_64");
        let expected = format!("/bin/sh\n-c\n{SCRIPT}\nsh\n{}\n{}\nraf", staged.display(), prefix.display());
        assert_eq!(argv, expected.trim_end_matches('\n'), "a fixed script, the paths its arguments");
        // Dismissed, no agent: nothing changed.
        let before = tree(&prefix);
        for (code, error) in [(126, UpdateError::NotAuthorized), (127, UpdateError::NoPolkit)] {
            dir.stub("pkexec", &format!("exit {code}"));
            let result = block_on(installer.install(tar_job(&dir, &prefix, file.clone()), events().0));
            assert_eq!(result.err(), Some(error));
            assert_eq!(tree(&prefix), before);
        }
        // Which prefix needs it.
        assert!(!needs_privilege(&prefix));
        if !root() {
            std::fs::set_permissions(prefix.join("share"), std::fs::Permissions::from_mode(0o555)).unwrap();
            assert!(needs_privilege(&prefix));
        }
    }
}
