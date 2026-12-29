//! How this copy of the app was installed ([`InstallKind`]): what it updates itself with, or that it can't. Told
//! once, on a worker, the first match winning:
//!
//! | Order | Kind | How |
//! |---|---|---|
//! | 1 | `android` / `store(installer)` | the installer of record: none, the system's package installers, the shell or the app itself → `android`; any other (Play, F-Droid) → `store` |
//! | 2 | `flatpak` | `$FLATPAK_ID` set and `/.flatpak-info` there |
//! | 3 | `appimage` | `$APPIMAGE` set to a file that is there |
//! | 4 | `pacman` | the program under `/usr/lib/<pkg>/` and pacman's record of it: `/var/lib/pacman/local/<pkg>-bin-*/` or `<pkg>-*/` whose `desc`'s `%NAME%` is the package's exactly and whose `files` lists the program |
//! | 5 | `deb` | the program under `/usr/lib/<pkg>/` and `/var/lib/dpkg/info/<pkg>.list` (or `<pkg>:<arch>.list`) listing it |
//! | 6 | `rpm` | the program under `/usr/lib/<pkg>/`, `rpm -q <pkg>` answering, and `rpm -qf` naming the package the program's owner |
//! | 7 | `tar` | the program under `~/.local/lib/<pkg>/` or `/usr/local/lib/<pkg>/`, or another `<prefix>/lib/<pkg>/` with the packager's layout (`<prefix>/bin/<prog>` a link to it, `lib/<pkg>/kompoz-installed-files.txt`); no package manager's record of it |
//! | 8 | `windows-zip` / `store(msix)` | Windows, the program outside cargo's `target\{debug,release}` and no `Cargo.toml` above it; packaged (an MSIX) → `store` |
//! | 9 | `macos-app` | macOS, inside `<Name>.app/Contents/MacOS/`, not translocated |
//! | 10 | `none` | a cargo build, a hand copy under `/usr/lib/<pkg>/` with no record, the web, anything else |
//!
//! `KOMPOZ_UPDATE_KIND` overrides it (`appimage`, `tar`, `store:<installer>`, `none` …). Everything is read through
//! an [`Environment`] — the variables, a root folder, the program's path, a command runner, the platform's own
//! answers — so that the tests tell every row on a folder of their own.

use std::fmt;
use std::path::{Component, Path, PathBuf};

/// How this copy was installed: what it updates itself with.
///
/// Kotlin: `InstallKind`
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum InstallKind {
    /// An APK installed by hand (or by the app itself): PackageInstaller.
    Android,
    /// An AppImage (`$APPIMAGE`): replaced in place, its path kept.
    AppImage,
    /// A Flatpak: through the Flatpak portal.
    Flatpak,
    /// Arch's package (`<pkg>-bin`): `pacman -U`.
    Pacman,
    /// A .deb: apt or dpkg.
    Deb,
    /// An .rpm: dnf, zypper or rpm.
    Rpm,
    /// The packager's .tar.gz unpacked in a prefix (`~/.local`, `/usr/local`).
    Tar,
    /// The Windows zip unpacked in a folder.
    WindowsZip,
    /// A macOS `.app` bundle.
    MacosApp,
    /// Installed by a store (its package name: `com.android.vending`, `org.fdroid.fdroid`; `msix` for a packaged
    /// Windows app): the store updates it.
    Store(String),
    /// Nothing the updater installs: a cargo build, a hand copy, the web. The release page instead.
    None,
}

impl InstallKind {
    /// Its name, as `KOMPOZ_UPDATE_KIND` takes it (`appimage`, `windows-zip`, `store:org.fdroid.fdroid`).
    pub fn name(&self) -> String {
        match self {
            InstallKind::Android => "android".into(),
            InstallKind::AppImage => "appimage".into(),
            InstallKind::Flatpak => "flatpak".into(),
            InstallKind::Pacman => "pacman".into(),
            InstallKind::Deb => "deb".into(),
            InstallKind::Rpm => "rpm".into(),
            InstallKind::Tar => "tar".into(),
            InstallKind::WindowsZip => "windows-zip".into(),
            InstallKind::MacosApp => "macos-app".into(),
            InstallKind::Store(installer) => format!("store:{installer}"),
            InstallKind::None => "none".into(),
        }
    }

    /// The kind a name gives ([`name`](Self::name)'s; `store` alone, `store(<installer>)` too); none for another.
    pub fn from_name(name: &str) -> Option<InstallKind> {
        let name = name.trim();
        Some(match name {
            "android" => InstallKind::Android,
            "appimage" => InstallKind::AppImage,
            "flatpak" => InstallKind::Flatpak,
            "pacman" => InstallKind::Pacman,
            "deb" => InstallKind::Deb,
            "rpm" => InstallKind::Rpm,
            "tar" => InstallKind::Tar,
            "windows-zip" => InstallKind::WindowsZip,
            "macos-app" => InstallKind::MacosApp,
            "none" => InstallKind::None,
            "store" => InstallKind::Store(String::new()),
            _ => {
                let installer = name
                    .strip_prefix("store:")
                    .or_else(|| name.strip_prefix("store(").and_then(|n| n.strip_suffix(')')))?;
                InstallKind::Store(installer.to_string())
            }
        })
    }

    /// Whether the updater checks for this kind by itself: not for a store's copy (its store does).
    pub(crate) fn checks_by_itself(&self) -> bool {
        !matches!(self, InstallKind::Store(_))
    }
}

impl fmt::Display for InstallKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name())
    }
}

/// The platform the copy runs on, as the detection sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Os {
    Linux,
    Windows,
    Macos,
    Android,
    Web,
    Other,
}

impl Os {
    /// The platform this is built for.
    pub fn this() -> Os {
        if cfg!(target_os = "android") {
            Os::Android
        } else if cfg!(target_os = "linux") {
            Os::Linux
        } else if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(target_family = "wasm") {
            Os::Web
        } else {
            Os::Other
        }
    }
}

/// What a command answered: its exit code (none: ended by a signal) and its standard output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CommandOutput {
    pub code: Option<i32>,
    pub stdout: String,
}

/// Everything the detection reads, so that a test can give it a world of its own.
pub(crate) trait Environment: Send + Sync {
    /// The platform.
    fn os(&self) -> Os;
    /// An environment variable; none where it isn't set or is empty.
    fn var(&self, name: &str) -> Option<String>;
    /// Where the absolute path `path` (as the running system names it) is in this environment: `path` itself on
    /// the real system, under the test's folder in a test.
    fn file(&self, path: &Path) -> PathBuf;
    /// The running program's real path (links resolved), as the system names it.
    fn program(&self) -> Option<PathBuf>;
    /// `program` run with `args` (no shell); none where it couldn't be run.
    fn run(&self, program: &str, args: &[&str]) -> Option<CommandOutput>;
    /// Android: the package name of the app's installer of record; none where there is none (installed by `adb`,
    /// by hand on old systems).
    fn android_installer(&self) -> Option<String>;
    /// Android: the app's own package name.
    fn android_package(&self) -> Option<String>;
    /// Android: the device's ABIs in `Build.SUPPORTED_ABIS`' order (the first preferred).
    fn android_abis(&self) -> Vec<String>;
    /// Windows: whether the app runs as a package (an MSIX: `GetCurrentPackageFullName` succeeds).
    fn windows_packaged(&self) -> bool;
    /// macOS: whether the bundle at `bundle` runs translocated (Gatekeeper's copy of a quarantined app).
    fn macos_translocated(&self, bundle: &Path) -> bool;
}

/// What the detection found: the kind, and where its parts are for the installs and the restart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Detected {
    pub kind: InstallKind,
    /// The running program's real path.
    pub program: Option<PathBuf>,
    /// The AppImage's own path (`$APPIMAGE`: what launchers start, kept by the update).
    pub appimage: Option<PathBuf>,
    /// The tar's prefix (`~/.local`, `/usr/local` …: its `bin`, `lib`, `share`).
    pub prefix: Option<PathBuf>,
    /// The macOS bundle (`…/Raf.app`).
    pub bundle: Option<PathBuf>,
    /// Android: the device's ABIs, the asset's choice.
    pub abis: Vec<String>,
}

impl Detected {
    /// A copy of `kind` with nothing else known.
    pub fn of(kind: InstallKind) -> Detected {
        Detected { kind, program: None, appimage: None, prefix: None, bundle: None, abis: Vec::new() }
    }
}

/// The package installers that mean "installed by hand" (an APK the user opened).
const SIDELOAD_INSTALLERS: [&str; 3] =
    ["com.android.packageinstaller", "com.google.android.packageinstaller", "com.android.shell"];

/// How the app of the Cargo package `package` was installed, as `env` says.
pub(crate) fn detect(env: &dyn Environment, package: &str) -> Detected {
    let program = env.program();
    let mut found = detect_kind(env, package, program.as_deref());
    if let Some(forced) = env.var("KOMPOZ_UPDATE_KIND") {
        match InstallKind::from_name(&forced) {
            Some(kind) => {
                found = with_parts(env, package, program.as_deref(), kind);
            }
            None => kompoz_platform_sys::system::log(&format!(
                "kompoz-updater: KOMPOZ_UPDATE_KIND={forced:?} isn't a kind (android, appimage, flatpak, pacman, deb, \
                 rpm, tar, windows-zip, macos-app, store:<installer>, none): the copy's own is used"
            )),
        }
    }
    found.program = program;
    found
}

/// A kind given (`KOMPOZ_UPDATE_KIND`), with the parts the environment has for it.
fn with_parts(env: &dyn Environment, package: &str, program: Option<&Path>, kind: InstallKind) -> Detected {
    let mut found = Detected::of(kind.clone());
    match kind {
        InstallKind::AppImage => found.appimage = env.var("APPIMAGE").map(PathBuf::from),
        InstallKind::Tar => found.prefix = program.and_then(|p| prefix_of(p, package)),
        InstallKind::MacosApp => found.bundle = program.and_then(bundle_of),
        InstallKind::Android => found.abis = env.android_abis(),
        _ => {}
    }
    found
}

fn detect_kind(env: &dyn Environment, package: &str, program: Option<&Path>) -> Detected {
    match env.os() {
        Os::Android => {
            // Row 1: the installer of record.
            let own = env.android_package();
            return match env.android_installer() {
                Some(installer)
                    if !SIDELOAD_INSTALLERS.contains(&installer.as_str()) && Some(&installer) != own.as_ref() =>
                {
                    Detected::of(InstallKind::Store(installer))
                }
                _ => Detected { abis: env.android_abis(), ..Detected::of(InstallKind::Android) },
            };
        }
        Os::Linux => {}
        Os::Windows => return Detected::of(windows_kind(env, program)),
        Os::Macos => {
            // Row 9.
            if let Some(bundle) = program.and_then(bundle_of)
                && !env.macos_translocated(&bundle)
            {
                return Detected { bundle: Some(bundle), ..Detected::of(InstallKind::MacosApp) };
            }
            return Detected::of(InstallKind::None);
        }
        Os::Web | Os::Other => return Detected::of(InstallKind::None),
    }
    // Row 2.
    if env.var("FLATPAK_ID").is_some() && env.file(Path::new("/.flatpak-info")).is_file() {
        return Detected::of(InstallKind::Flatpak);
    }
    // Row 3.
    if let Some(image) = env.var("APPIMAGE") {
        let image = PathBuf::from(image);
        // (a Linux path: `/` first, however the host that tests it reads paths)
        if image.has_root() && env.file(&image).is_file() {
            return Detected { appimage: Some(image), ..Detected::of(InstallKind::AppImage) };
        }
    }
    let Some(program) = program else { return Detected::of(InstallKind::None) };
    let system = Path::new("/usr/lib").join(package);
    if program.parent() == Some(&system) {
        // Rows 4 to 6; none of them: a hand copy (row 10).
        let kind = if pacman_lists(env, package, program) {
            InstallKind::Pacman
        } else if dpkg_lists(env, package, program) {
            InstallKind::Deb
        } else if rpm_owns(env, package, program) {
            InstallKind::Rpm
        } else {
            InstallKind::None
        };
        return Detected::of(kind);
    }
    // Row 7.
    if let Some(prefix) = prefix_of(program, package)
        && prefix != Path::new("/usr")
    {
        let usual = [env.var("HOME").map(|h| Path::new(&h).join(".local")), Some(PathBuf::from("/usr/local"))];
        let usual = usual.iter().flatten().any(|p| *p == prefix);
        if (usual || has_tar_layout(env, &prefix, package, program)) && !recorded(env, package, program) {
            return Detected { prefix: Some(prefix), ..Detected::of(InstallKind::Tar) };
        }
    }
    Detected::of(InstallKind::None)
}

/// The prefix a program of the packager's layout is in: `<prefix>/lib/<package>/<prog>`.
fn prefix_of(program: &Path, package: &str) -> Option<PathBuf> {
    let dir = program.parent()?;
    if dir.file_name()? != package {
        return None;
    }
    let lib = dir.parent()?;
    if lib.file_name()? != "lib" {
        return None;
    }
    lib.parent().map(Path::to_path_buf)
}

/// Whether `<prefix>` has the packager's tar layout around `program`: `bin/<prog>` a link to it and
/// `lib/<package>/kompoz-installed-files.txt`.
fn has_tar_layout(env: &dyn Environment, prefix: &Path, package: &str, program: &Path) -> bool {
    let Some(name) = program.file_name() else { return false };
    let listed = prefix.join("lib").join(package).join("kompoz-installed-files.txt");
    if !env.file(&listed).is_file() {
        return false;
    }
    let bin = prefix.join("bin");
    let Ok(target) = std::fs::read_link(env.file(&bin.join(name))) else { return false };
    let target = if target.has_root() { target } else { bin.join(target) };
    normalized(&target) == normalized(program)
}

/// `path` with its `.` and `..` steps taken (as written: no links resolved).
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The program's path as a package manager's file list writes it, without the root's `/`.
fn relative(program: &Path) -> String {
    program.to_string_lossy().trim_start_matches('/').to_string()
}

/// Whether pacman's record of the package (`<pkg>-bin` or `<pkg>`, its `desc`'s `%NAME%` exactly) lists `program`.
fn pacman_lists(env: &dyn Environment, package: &str, program: &Path) -> bool {
    let local = env.file(Path::new("/var/lib/pacman/local"));
    let Ok(entries) = std::fs::read_dir(&local) else { return false };
    let names = [format!("{package}-bin"), package.to_string()];
    let wanted = relative(program);
    entries.flatten().any(|entry| {
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        if !dir_name.starts_with(&format!("{package}-")) {
            return false;
        }
        let Ok(desc) = std::fs::read_to_string(entry.path().join("desc")) else { return false };
        let mut lines = desc.lines();
        let name = loop {
            match lines.next() {
                Some("%NAME%") => break lines.next(),
                Some(_) => continue,
                None => break None,
            }
        };
        if !name.is_some_and(|n| names.iter().any(|w| w == n)) {
            return false;
        }
        std::fs::read_to_string(entry.path().join("files")).is_ok_and(|files| files.lines().any(|l| l == wanted))
    })
}

/// Whether dpkg's list of the package (`<pkg>.list`, `<pkg>:<arch>.list`) lists `program`.
fn dpkg_lists(env: &dyn Environment, package: &str, program: &Path) -> bool {
    let info = env.file(Path::new("/var/lib/dpkg/info"));
    let Ok(entries) = std::fs::read_dir(&info) else { return false };
    let wanted = program.to_string_lossy().into_owned();
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".list") else { return false };
        let ours = stem == package || stem.split_once(':').is_some_and(|(p, arch)| p == package && !arch.is_empty());
        ours && std::fs::read_to_string(entry.path()).is_ok_and(|list| list.lines().any(|l| l == wanted))
    })
}

/// Whether rpm has the package (`rpm -q <pkg>`) and names it the owner of `program` (`rpm -qf`).
fn rpm_owns(env: &dyn Environment, package: &str, program: &Path) -> bool {
    let answered = env.run("rpm", &["-q", "--quiet", package]).is_some_and(|o| o.code == Some(0));
    answered && rpm_owner(env, program).as_deref() == Some(package)
}

/// The package rpm says owns `program`.
fn rpm_owner(env: &dyn Environment, program: &Path) -> Option<String> {
    let path = program.to_string_lossy();
    let out = env.run("rpm", &["-qf", "--queryformat", "%{NAME}\\n", &path])?;
    (out.code == Some(0)).then(|| out.stdout.lines().next().unwrap_or("").trim().to_string())
}

/// Whether any package manager has a record of `program` (a tar's prefix that a package filled).
fn recorded(env: &dyn Environment, package: &str, program: &Path) -> bool {
    pacman_lists(env, package, program) || dpkg_lists(env, package, program) || rpm_owner(env, program).is_some()
}

/// Rows 8 and 10 on Windows.
fn windows_kind(env: &dyn Environment, program: Option<&Path>) -> InstallKind {
    let Some(dir) = program.and_then(Path::parent) else { return InstallKind::None };
    let profile = dir.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase());
    let in_target = matches!(profile.as_deref(), Some("debug" | "release"))
        && dir.parent().and_then(Path::file_name).is_some_and(|n| n.eq_ignore_ascii_case("target"));
    let in_crate = dir.ancestors().any(|a| env.file(&a.join("Cargo.toml")).is_file());
    if in_target || in_crate {
        return InstallKind::None;
    }
    if env.windows_packaged() { InstallKind::Store("msix".into()) } else { InstallKind::WindowsZip }
}

/// The `.app` bundle a program is the executable of: `<Name>.app/Contents/MacOS/<prog>`.
fn bundle_of(program: &Path) -> Option<PathBuf> {
    let macos = program.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let is_app = bundle.extension().is_some_and(|e| e == "app");
    (macos.file_name()? == "MacOS" && contents.file_name()? == "Contents" && is_app).then(|| bundle.to_path_buf())
}

/// The system as it is: the process's environment and files, its program, its commands, the platform's answers.
pub(crate) struct SystemEnvironment;

impl Environment for SystemEnvironment {
    fn os(&self) -> Os {
        Os::this()
    }

    fn var(&self, name: &str) -> Option<String> {
        kompoz_runtime::environment::var(name).filter(|v| !v.is_empty())
    }

    fn file(&self, path: &Path) -> PathBuf {
        path.to_path_buf()
    }

    fn program(&self) -> Option<PathBuf> {
        if cfg!(target_family = "wasm") {
            return None;
        }
        let exe = std::env::current_exe().ok()?;
        Some(std::fs::canonicalize(&exe).unwrap_or(exe))
    }

    fn run(&self, program: &str, args: &[&str]) -> Option<CommandOutput> {
        if cfg!(any(target_family = "wasm", target_os = "android")) {
            return None;
        }
        let out = std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        Some(CommandOutput { code: out.status.code(), stdout: String::from_utf8_lossy(&out.stdout).into_owned() })
    }

    fn android_installer(&self) -> Option<String> {
        // (PackageManager's installer of record through the library's Android module; without the module none: the
        // copy counts as installed by hand)
        #[cfg(target_os = "android")]
        return crate::install::android::java::installer();
        #[cfg(not(target_os = "android"))]
        None
    }

    fn android_package(&self) -> Option<String> {
        cfg!(target_os = "android").then(kompoz_platform_sys::system::app_id)
    }

    fn android_abis(&self) -> Vec<String> {
        if !cfg!(target_os = "android") {
            return Vec::new();
        }
        // (Build.SUPPORTED_ABIS through the library's Android module; without the module the ABI this library was
        // built for)
        #[cfg(target_os = "android")]
        if let Some(abis) = crate::install::android::java::abis() {
            return abis;
        }
        let abi = match std::env::consts::ARCH {
            "aarch64" => "arm64-v8a",
            "arm" => "armeabi-v7a",
            "x86_64" => "x86_64",
            "x86" => "x86",
            _ => return Vec::new(),
        };
        vec![abi.to_string()]
    }

    fn windows_packaged(&self) -> bool {
        #[cfg(windows)]
        {
            let mut length = 0u32;
            // SAFETY: only the length asked for (no buffer): APPMODEL_ERROR_NO_PACKAGE (15700) when not packaged.
            #[allow(unsafe_code)]
            let error =
                unsafe { ::windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName(&mut length, None) };
            error.0 != 15700
        }
        #[cfg(not(windows))]
        false
    }

    fn macos_translocated(&self, bundle: &Path) -> bool {
        #[cfg(target_os = "macos")]
        {
            macos::translocated(bundle)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = bundle;
            false
        }
    }
}

/// macOS's App Translocation, asked of the Security framework.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos {
    use std::ffi::c_void;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(
            allocator: *const c_void,
            buffer: *const u8,
            length: isize,
            is_directory: u8,
        ) -> *const c_void;
        fn CFRelease(object: *const c_void);
    }

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        // (Security.framework's SecTranslocate.h, macOS 10.12+)
        fn SecTranslocateIsTranslocatedURL(
            path: *const c_void,
            translocated: *mut bool,
            error: *mut *const c_void,
        ) -> u8;
    }

    /// Whether `bundle` runs translocated; false where it can't be told.
    pub(super) fn translocated(bundle: &Path) -> bool {
        let bytes = bundle.as_os_str().as_bytes();
        // SAFETY: the path's bytes and their length; the URL is released below.
        let url = unsafe {
            CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 1)
        };
        if url.is_null() {
            return false;
        }
        let mut translocated = false;
        // SAFETY: a valid URL and an out flag; the error not asked for.
        let ok = unsafe { SecTranslocateIsTranslocatedURL(url, &mut translocated, std::ptr::null_mut()) };
        // SAFETY: the URL made above, released once.
        unsafe { CFRelease(url) };
        ok != 0 && translocated
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// A world of the test's own: a root folder holding the system's files, variables, the program's path, the
    /// commands' answers (and the commands run).
    pub(crate) struct Fake {
        pub os: Os,
        pub root: PathBuf,
        pub vars: HashMap<String, String>,
        pub program: Option<PathBuf>,
        pub commands: HashMap<String, CommandOutput>,
        pub ran: Mutex<Vec<String>>,
        pub installer: Option<String>,
        pub package: Option<String>,
        pub abis: Vec<String>,
        pub packaged: bool,
        pub translocated: bool,
    }

    impl Fake {
        pub(crate) fn new(os: Os, name: &str) -> Fake {
            let root = std::env::temp_dir().join(format!("kompoz-updater-kind-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Fake {
                os,
                root,
                vars: HashMap::new(),
                program: None,
                commands: HashMap::new(),
                ran: Mutex::new(Vec::new()),
                installer: None,
                package: None,
                abis: Vec::new(),
                packaged: false,
                translocated: false,
            }
        }

        /// A file at the system's `path` with `text`.
        pub(crate) fn write(&self, path: &str, text: &str) {
            let at = self.file(Path::new(path));
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }

        /// A symbolic link at the system's `path` to `target` (as written).
        #[cfg(unix)]
        pub(crate) fn link(&self, path: &str, target: &str) {
            let at = self.file(Path::new(path));
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(target, at).unwrap();
        }

        pub(crate) fn program(mut self, path: &str) -> Fake {
            self.write(path, "ELF");
            self.program = Some(PathBuf::from(path));
            self
        }

        pub(crate) fn var(mut self, name: &str, value: &str) -> Fake {
            self.vars.insert(name.into(), value.into());
            self
        }

        pub(crate) fn answers(mut self, command: &str, code: i32, stdout: &str) -> Fake {
            self.commands.insert(command.into(), CommandOutput { code: Some(code), stdout: stdout.into() });
            self
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    impl Environment for Fake {
        fn os(&self) -> Os {
            self.os
        }
        fn var(&self, name: &str) -> Option<String> {
            self.vars.get(name).cloned().filter(|v| !v.is_empty())
        }
        fn file(&self, path: &Path) -> PathBuf {
            let inner: PathBuf = path.components().filter(|c| matches!(c, Component::Normal(_))).collect();
            self.root.join(inner)
        }
        fn program(&self) -> Option<PathBuf> {
            self.program.clone()
        }
        fn run(&self, program: &str, args: &[&str]) -> Option<CommandOutput> {
            let line = std::iter::once(program).chain(args.iter().copied()).collect::<Vec<_>>().join(" ");
            self.ran.lock().unwrap().push(line.clone());
            self.commands.get(&line).cloned()
        }
        fn android_installer(&self) -> Option<String> {
            self.installer.clone()
        }
        fn android_package(&self) -> Option<String> {
            self.package.clone()
        }
        fn android_abis(&self) -> Vec<String> {
            self.abis.clone()
        }
        fn windows_packaged(&self) -> bool {
            self.packaged
        }
        fn macos_translocated(&self, _bundle: &Path) -> bool {
            self.translocated
        }
    }

    fn kind(fake: &Fake) -> InstallKind {
        detect(fake, "raf").kind
    }

    /// pacman's record of `name` (its folder `dir`) listing `files`.
    fn pacman_record(fake: &Fake, dir: &str, name: &str, files: &[&str]) {
        fake.write(&format!("/var/lib/pacman/local/{dir}/desc"), &format!("%NAME%\n{name}\n\n%VERSION%\n0.1.0-1\n"));
        fake.write(&format!("/var/lib/pacman/local/{dir}/files"), &format!("%FILES%\n{}\n", files.join("\n")));
    }

    #[test]
    fn row_1_android_and_its_stores() {
        let mut fake = Fake::new(Os::Android, "android");
        fake.package = Some("com.plyg.raf".into());
        fake.abis = vec!["arm64-v8a".into(), "armeabi-v7a".into()];
        let found = detect(&fake, "raf");
        assert_eq!(found.kind, InstallKind::Android, "no installer of record");
        assert_eq!(found.abis, ["arm64-v8a", "armeabi-v7a"]);
        for sideloaded in
            ["com.android.packageinstaller", "com.google.android.packageinstaller", "com.android.shell", "com.plyg.raf"]
        {
            fake.installer = Some(sideloaded.into());
            assert_eq!(kind(&fake), InstallKind::Android, "{sideloaded}");
        }
        for store in ["com.android.vending", "org.fdroid.fdroid"] {
            fake.installer = Some(store.into());
            assert_eq!(kind(&fake), InstallKind::Store(store.into()), "{store}");
        }
    }

    #[test]
    fn row_2_flatpak() {
        let fake = Fake::new(Os::Linux, "flatpak").program("/app/bin/raf").var("FLATPAK_ID", "com.plyg.raf");
        assert_eq!(kind(&fake), InstallKind::None, "FLATPAK_ID without /.flatpak-info");
        fake.write("/.flatpak-info", "[Application]\nname=com.plyg.raf\n");
        assert_eq!(kind(&fake), InstallKind::Flatpak);
    }

    #[test]
    fn row_3_appimage() {
        let fake = Fake::new(Os::Linux, "appimage")
            .program("/tmp/.mount_rafXYZ/usr/lib/raf/raf")
            .var("APPIMAGE", "/home/k/Apps/Raf.AppImage");
        assert_eq!(kind(&fake), InstallKind::None, "APPIMAGE naming no file");
        fake.write("/home/k/Apps/Raf.AppImage", "AI");
        let found = detect(&fake, "raf");
        assert_eq!(found.kind, InstallKind::AppImage);
        assert_eq!(found.appimage.as_deref(), Some(Path::new("/home/k/Apps/Raf.AppImage")));
        assert_eq!(found.program.as_deref(), Some(Path::new("/tmp/.mount_rafXYZ/usr/lib/raf/raf")));
    }

    #[test]
    fn row_4_pacman() {
        let fake = Fake::new(Os::Linux, "pacman").program("/usr/lib/raf/raf");
        // Another package's record whose folder starts alike (`raf-tools`) doesn't count, nor one not listing the
        // program.
        pacman_record(&fake, "raf-tools-1.0-1", "raf-tools", &["usr/lib/raf/raf"]);
        pacman_record(&fake, "raf-0.1.0-1", "raf", &["usr/bin/raf"]);
        assert_eq!(kind(&fake), InstallKind::None);
        pacman_record(&fake, "raf-bin-0.1.0-1", "raf-bin", &["usr/", "usr/bin/raf", "usr/lib/raf/raf"]);
        assert_eq!(kind(&fake), InstallKind::Pacman);
        // A record of the package itself (built from the PKGBUILD) too.
        let plain = Fake::new(Os::Linux, "pacman-plain").program("/usr/lib/raf/raf");
        pacman_record(&plain, "raf-0.1.0-1", "raf", &["usr/lib/raf/raf"]);
        assert_eq!(kind(&plain), InstallKind::Pacman);
    }

    #[test]
    fn row_5_deb() {
        let fake = Fake::new(Os::Linux, "deb").program("/usr/lib/raf/raf");
        fake.write("/var/lib/dpkg/info/raf.list", "/.\n/usr\n/usr/bin/raf\n");
        assert_eq!(kind(&fake), InstallKind::None, "a list without the program");
        fake.write("/var/lib/dpkg/info/raf-tools.list", "/usr/lib/raf/raf\n");
        assert_eq!(kind(&fake), InstallKind::None, "another package's list");
        // (a multiarch package's `<pkg>:<arch>.list`: a name a Windows host's files can't have — `:` names an NTFS
        // stream there — so the plain `<pkg>.list` there)
        let list = if cfg!(windows) { "raf.list" } else { "raf:amd64.list" };
        fake.write(&format!("/var/lib/dpkg/info/{list}"), "/.\n/usr/lib/raf\n/usr/lib/raf/raf\n");
        assert_eq!(kind(&fake), InstallKind::Deb);
    }

    #[test]
    fn row_6_rpm() {
        let fake = Fake::new(Os::Linux, "rpm").program("/usr/lib/raf/raf").answers("rpm -q --quiet raf", 0, "");
        assert_eq!(kind(&fake), InstallKind::None, "rpm has raf but doesn't name it the program's owner");
        let fake = fake.answers("rpm -qf --queryformat %{NAME}\\n /usr/lib/raf/raf", 0, "raf-tools\n");
        assert_eq!(kind(&fake), InstallKind::None, "owned by another package");
        let fake = fake.answers("rpm -qf --queryformat %{NAME}\\n /usr/lib/raf/raf", 0, "raf\n");
        assert_eq!(kind(&fake), InstallKind::Rpm);
        assert!(fake.ran.lock().unwrap().iter().any(|l| l == "rpm -q --quiet raf"));
        // Without rpm's answer (no rpm), a hand copy.
        let bare = Fake::new(Os::Linux, "rpm-none").program("/usr/lib/raf/raf");
        assert_eq!(kind(&bare), InstallKind::None);
        // pacman's record first, dpkg's next.
        pacman_record(&fake, "raf-bin-0.1.0-1", "raf-bin", &["usr/lib/raf/raf"]);
        fake.write("/var/lib/dpkg/info/raf.list", "/usr/lib/raf/raf\n");
        assert_eq!(kind(&fake), InstallKind::Pacman);
    }

    #[cfg(unix)]
    #[test]
    fn row_7_tar() {
        let local = Fake::new(Os::Linux, "tar-local").program("/home/k/.local/lib/raf/raf").var("HOME", "/home/k");
        let found = detect(&local, "raf");
        assert_eq!(found.kind, InstallKind::Tar);
        assert_eq!(found.prefix.as_deref(), Some(Path::new("/home/k/.local")));
        let usr_local = Fake::new(Os::Linux, "tar-usr-local").program("/usr/local/lib/raf/raf");
        assert_eq!(detect(&usr_local, "raf").prefix.as_deref(), Some(Path::new("/usr/local")));
        // Another prefix: only with the packager's layout.
        let opt = Fake::new(Os::Linux, "tar-opt").program("/opt/raf/lib/raf/raf");
        assert_eq!(kind(&opt), InstallKind::None, "no layout");
        opt.write("/opt/raf/lib/raf/kompoz-installed-files.txt", "bin/raf\nlib/raf/raf\n");
        assert_eq!(kind(&opt), InstallKind::None, "no bin/raf link");
        opt.link("/opt/raf/bin/raf", "../lib/raf/raf");
        let found = detect(&opt, "raf");
        assert_eq!((found.kind, found.prefix.as_deref()), (InstallKind::Tar, Some(Path::new("/opt/raf"))));
        let abs = Fake::new(Os::Linux, "tar-abs").program("/srv/x/lib/raf/raf");
        abs.write("/srv/x/lib/raf/kompoz-installed-files.txt", "lib/raf/raf\n");
        abs.link("/srv/x/bin/raf", "/srv/other/lib/raf/raf");
        assert_eq!(kind(&abs), InstallKind::None, "a link to another program");
        // A package manager's record of it: not a tar.
        let owned = Fake::new(Os::Linux, "tar-owned").program("/usr/local/lib/raf/raf");
        owned.write("/var/lib/dpkg/info/raf.list", "/usr/local/lib/raf/raf\n");
        assert_eq!(kind(&owned), InstallKind::None);
        // /usr's own lib/<pkg> is never a tar's: rows 4 to 6, or a hand copy.
        let usr = Fake::new(Os::Linux, "tar-usr").program("/usr/lib/raf/raf");
        usr.write("/usr/lib/raf/kompoz-installed-files.txt", "lib/raf/raf\n");
        usr.link("/usr/bin/raf", "../lib/raf/raf");
        assert_eq!(kind(&usr), InstallKind::None);
    }

    #[test]
    fn row_8_windows() {
        let zip = Fake::new(Os::Windows, "windows").program("/Users/k/Apps/Raf/raf.exe");
        assert_eq!(kind(&zip), InstallKind::WindowsZip);
        let mut packaged = Fake::new(Os::Windows, "windows-msix").program("/Program Files/WindowsApps/Raf/raf.exe");
        packaged.packaged = true;
        assert_eq!(kind(&packaged), InstallKind::Store("msix".into()));
        let target = Fake::new(Os::Windows, "windows-target").program("/src/raf/target/release/raf.exe");
        assert_eq!(kind(&target), InstallKind::None, "cargo's target folder");
        let in_crate = Fake::new(Os::Windows, "windows-crate").program("/src/raf/dist/raf.exe");
        in_crate.write("/src/raf/Cargo.toml", "[package]\n");
        assert_eq!(kind(&in_crate), InstallKind::None, "a Cargo.toml above it");
    }

    #[test]
    fn row_9_macos() {
        let mut app = Fake::new(Os::Macos, "macos").program("/Applications/Raf.app/Contents/MacOS/raf");
        let found = detect(&app, "raf");
        assert_eq!(found.kind, InstallKind::MacosApp);
        assert_eq!(found.bundle.as_deref(), Some(Path::new("/Applications/Raf.app")));
        app.translocated = true;
        assert_eq!(kind(&app), InstallKind::None, "translocated: the release page");
        let bare = Fake::new(Os::Macos, "macos-bare").program("/Users/k/raf/target/release/raf");
        assert_eq!(kind(&bare), InstallKind::None);
    }

    #[test]
    fn row_10_none_and_the_override() {
        let cargo = Fake::new(Os::Linux, "cargo").program("/home/k/src/Raf/target/debug/raf");
        pacman_record(&cargo, "raf-bin-0.1.0-1", "raf-bin", &["usr/lib/raf/raf"]);
        assert_eq!(kind(&cargo), InstallKind::None, "a cargo build");
        assert_eq!(kind(&Fake::new(Os::Web, "web")), InstallKind::None);
        let forced =
            Fake::new(Os::Linux, "forced").program("/home/k/.local/lib/raf/raf").var("KOMPOZ_UPDATE_KIND", "none");
        assert_eq!(kind(&forced), InstallKind::None);
        let forced = forced.var("KOMPOZ_UPDATE_KIND", "tar");
        let found = detect(&forced, "raf");
        assert_eq!((found.kind, found.prefix.as_deref()), (InstallKind::Tar, Some(Path::new("/home/k/.local"))));
        let image = Fake::new(Os::Linux, "forced-image")
            .program("/x/raf")
            .var("KOMPOZ_UPDATE_KIND", "appimage")
            .var("APPIMAGE", "/x/Raf.AppImage");
        assert_eq!(detect(&image, "raf").appimage.as_deref(), Some(Path::new("/x/Raf.AppImage")));
        let store = Fake::new(Os::Linux, "forced-store").var("KOMPOZ_UPDATE_KIND", "store:org.fdroid.fdroid");
        assert_eq!(kind(&store), InstallKind::Store("org.fdroid.fdroid".into()));
        let unknown = Fake::new(Os::Linux, "forced-bad").program("/home/k/.local/lib/raf/raf").var("HOME", "/home/k");
        let unknown = unknown.var("KOMPOZ_UPDATE_KIND", "snap");
        assert_eq!(kind(&unknown), InstallKind::Tar, "an unknown name: the copy's own");
    }

    #[test]
    fn names_both_ways() {
        for kind in [
            InstallKind::Android,
            InstallKind::AppImage,
            InstallKind::Flatpak,
            InstallKind::Pacman,
            InstallKind::Deb,
            InstallKind::Rpm,
            InstallKind::Tar,
            InstallKind::WindowsZip,
            InstallKind::MacosApp,
            InstallKind::Store("com.android.vending".into()),
            InstallKind::None,
        ] {
            assert_eq!(InstallKind::from_name(&kind.name()), Some(kind.clone()), "{kind}");
        }
        assert_eq!(
            InstallKind::from_name("store(org.fdroid.fdroid)"),
            Some(InstallKind::Store("org.fdroid.fdroid".into()))
        );
        assert_eq!(InstallKind::from_name("snap"), None);
        assert!(!InstallKind::Store("x".into()).checks_by_itself() && InstallKind::None.checks_by_itself());
    }
}
