//! The app as the distributions' own packages, from the Linux layout (linux.rs) installed under /usr:
//!
//! - `<package>-<version>-linux-<arch>.deb` (Debian, Ubuntu): built by `dpkg-deb --root-owner-group` from a folder
//!   of the layout and its DEBIAN/control.
//! - `<package>-<version>-linux-<arch>.rpm` (Fedora, openSUSE, …): built by `rpmbuild -bb` from a spec whose
//!   `%install` copies the layout (no build of its own, nothing stripped: the program is the one built here).
//! - `<package>-<version>-linux-<arch>-aur/`: an AUR package of the prebuilt app, `<package>-bin` (PKGBUILD,
//!   .SRCINFO, and the .tar.gz it installs: put that where its `source` says before publishing), built by
//!   `makepkg` into `<package>-bin-<pkgver>-1-<arch>.pkg.tar.zst` where makepkg is (Arch; never as root).
//!
//! Each says what it needs of the system, which the layout's program loads (the Vulkan loader, the display's client
//! libraries, libxkbcommon; libcurl for images from the network and a Vulkan driver recommended), libmpv where the
//! app plays with kompoz-mpv (libraries.rs), polkit where it has an authentication prompt; the program's own
//! libraries (glibc's, its version from the program's symbols) as each distribution's tools find them. Its
//! description's first line is the app's name (what package managers list) with its summary.

use super::app::App;
use super::{run_checked, write_file};
use std::path::{Path, PathBuf};
use std::process::Command;

/// What a package needs of the system beyond the program's own linked libraries, by kind.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Needs {
    pub mpv: bool,
    pub polkit: bool,
    /// The newest glibc the program asks for (2, x).
    pub glibc: Option<(u32, u32)>,
}

/// The deb's architecture for a Linux one.
fn deb_arch(arch: &str) -> &str {
    match arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    }
}

/// A package name as Debian's and RPM's are written (lowercase; `-` for `_`).
pub(crate) fn package_name(package: &str) -> String {
    package.to_ascii_lowercase().replace('_', "-")
}

/// A crate's version as Debian's and RPM's order them: a pre-release (`-alpha.1`) before its release (`~`).
pub(crate) fn deb_version(version: &str) -> String {
    version.replacen('-', "~", 1)
}

/// A crate's version as pacman takes it (no `-`; a pre-release as letters after the numbers, which pacman orders
/// before the release).
pub(crate) fn arch_version(version: &str) -> String {
    version.replacen('-', "", 1).replace('-', ".").replace('+', "_")
}

/// The description's lines: the first the app's name and summary, then its longer description.
fn synopsis(app: &App) -> String {
    format!("{} - {}", app.name, app.summary)
}

fn license_of(app: &App) -> &str {
    if app.license.is_empty() { "LicenseRef-proprietary" } else { &app.license }
}

/// Debian's section for the app's first main category.
fn deb_section(app: &App) -> &'static str {
    let first = app.categories.first().map(String::as_str).unwrap_or("Utility");
    match first {
        "Development" => "devel",
        "Game" => "games",
        "Graphics" => "graphics",
        "AudioVideo" | "Audio" | "Video" => "video",
        "Network" => "net",
        "Office" => "editors",
        "Education" | "Science" => "science",
        "System" | "Settings" => "admin",
        _ => "misc",
    }
}

/// DEBIAN/control.
pub(crate) fn deb_control(app: &App, arch: &str, installed_kib: u64, needs: &Needs) -> String {
    let mut depends = Vec::new();
    if let Some((major, minor)) = needs.glibc {
        depends.push(format!("libc6 (>= {major}.{minor})"));
    } else {
        depends.push("libc6".to_string());
    }
    depends.extend(
        [
            "libgcc-s1",
            "libvulkan1",
            "libxkbcommon0",
            "libwayland-client0",
            "libwayland-cursor0",
            "libx11-6",
            "libx11-xcb1",
            "libxcursor1",
            "libxi6",
            "libxrandr2",
            "libxfixes3",
            "libxext6",
            "libxkbcommon-x11-0",
        ]
        .map(String::from),
    );
    if needs.mpv {
        depends.extend(["libmpv2", "libegl1", "libwayland-egl1"].map(String::from));
    }
    let mut recommends = vec!["mesa-vulkan-drivers | vulkan-icd", "libcurl4t64 | libcurl4"];
    if needs.polkit {
        recommends.push("polkitd | policykit-1");
    }
    let description = if app.description.is_empty() { &app.summary } else { &app.description };
    let body: String =
        description.lines().map(|l| if l.trim().is_empty() { " .\n".to_string() } else { format!(" {l}\n") }).collect();
    let homepage = if app.homepage.is_empty() { String::new() } else { format!("Homepage: {}\n", app.homepage) };
    format!(
        "Package: {name}\nVersion: {version}\nArchitecture: {arch}\nMaintainer: {maintainer}\nInstalled-Size: \
         {installed_kib}\nDepends: {depends}\nRecommends: {recommends}\nSection: {section}\nPriority: optional\n\
         {homepage}Description: {synopsis}\n{body}",
        name = package_name(&app.package),
        version = deb_version(&app.version),
        arch = deb_arch(arch),
        maintainer = app.maintainer.as_deref().unwrap_or(&app.developer),
        depends = depends.join(", "),
        recommends = recommends.join(", "),
        section = deb_section(app),
        synopsis = synopsis(app),
    )
}

/// The size of a folder's files in KiB (Installed-Size), links as their own small size.
fn size_kib(dir: &Path) -> u64 {
    fn walk(p: &Path) -> u64 {
        let Ok(meta) = std::fs::symlink_metadata(p) else { return 0 };
        if meta.is_dir() {
            std::fs::read_dir(p).map(|r| r.flatten().map(|e| walk(&e.path())).sum()).unwrap_or(0)
        } else {
            meta.len()
        }
    }
    walk(dir).div_ceil(1024)
}

/// The .deb of the layout at `tree` (its /usr).
pub(crate) fn make_deb(
    app: &App,
    tree: &Path,
    dir: &Path,
    arch: &str,
    needs: &Needs,
    out: &Path,
) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    super::linux::copy_tree_links(tree, &dir.join("usr"))?;
    // (Debian's place for the copyright: the licenses beside it)
    let doc = dir.join("usr/share/doc").join(package_name(&app.package));
    let copyright = format!(
        "{name} {version} ({id}): {license}.\nThe licenses of what is in it: /usr/share/licenses/{package}/.\n",
        name = app.name,
        version = app.version,
        id = app.id,
        license = license_of(app),
        package = app.package,
    );
    write_file(&doc.join("copyright"), copyright.as_bytes(), 0o644)?;
    let control = deb_control(app, arch, size_kib(&dir.join("usr")), needs);
    write_file(&dir.join("DEBIAN/control"), control.as_bytes(), 0o644)?;
    let _ = std::fs::remove_file(out);
    run_checked(Command::new("dpkg-deb").args(["--root-owner-group", "-Zxz", "--build"]).arg(dir).arg(out))
}

/// The files a package of the layout installs (under /usr), as the spec's %files lists them.
fn installed(tree: &Path, app: &App) -> Vec<String> {
    let mut files = vec![format!("/usr/bin/{}", app.bin), format!("/usr/lib/{}", app.package)];
    for entry in walk_files(&tree.join("share")) {
        if let Ok(rel) = entry.strip_prefix(tree) {
            files.push(format!("/usr/{}", rel.to_string_lossy()));
        }
    }
    files.sort();
    files
}

/// The files (not folders) under `dir`.
fn walk_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() && !p.is_symlink() {
                out.extend(walk_files(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// The RPM's spec: the layout at `tree` copied into the build root.
pub(crate) fn rpm_spec(app: &App, tree: &Path, files: &[String], needs: &Needs) -> String {
    let soname = |s: &str| format!("{s}()(64bit)");
    let mut requires: Vec<String> = [
        "libvulkan.so.1",
        "libxkbcommon.so.0",
        "libxkbcommon-x11.so.0",
        "libwayland-client.so.0",
        "libwayland-cursor.so.0",
        "libX11.so.6",
        "libX11-xcb.so.1",
        "libXcursor.so.1",
        "libXi.so.6",
        "libXrandr.so.2",
        "libXfixes.so.3",
        "libXext.so.6",
    ]
    .iter()
    .map(|s| soname(s))
    .collect();
    if needs.mpv {
        requires.extend(["libmpv.so.2", "libEGL.so.1", "libwayland-egl.so.1"].iter().map(|s| soname(s)));
    }
    let mut recommends = vec![soname("libcurl.so.4"), "mesa-vulkan-drivers".to_string()];
    if needs.polkit {
        recommends.push("polkit".to_string());
    }
    let description = if app.description.is_empty() { &app.summary } else { &app.description };
    let url = if app.homepage.is_empty() { String::new() } else { format!("URL: {}\n", app.homepage) };
    let lines = |key: &str, items: &[String]| items.iter().map(|i| format!("{key}: {i}\n")).collect::<String>();
    format!(
        "# {name}: the prebuilt app (cargo xtask package linux): nothing built, stripped or compressed here.\n\
         %global debug_package %{{nil}}\n%global __os_install_post %{{nil}}\n%global _build_id_links none\n\
         Name: {package}\nVersion: {version}\nRelease: 1\nSummary: {synopsis}\nLicense: {license}\n{url}\
         Packager: {packager}\n{requires}{recommends}\n%description\n{description}\n\n\
         %install\nmkdir -p %{{buildroot}}/usr\ncp -a '{tree}/.' %{{buildroot}}/usr/\n\n%files\n{files}\n",
        name = app.name,
        package = package_name(&app.package),
        version = deb_version(&app.version),
        synopsis = synopsis(app),
        license = license_of(app),
        packager = app.maintainer.as_deref().unwrap_or(&app.developer),
        requires = lines("Requires", &requires),
        recommends = lines("Recommends", &recommends),
        tree = tree.display(),
        files = files.join("\n"),
    )
}

/// The .rpm of the layout at `tree`.
pub(crate) fn make_rpm(
    app: &App,
    tree: &Path,
    dir: &Path,
    arch: &str,
    needs: &Needs,
    out: &Path,
) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    let spec = dir.join(format!("{}.spec", package_name(&app.package)));
    write_file(&spec, rpm_spec(app, tree, &installed(tree, app), needs).as_bytes(), 0o644)?;
    let rpms = dir.join("rpms");
    run_checked(
        Command::new("rpmbuild")
            .arg("-bb")
            .arg(format!("--target={arch}"))
            .arg("--define")
            .arg(format!("_topdir {}", dir.join("top").display()))
            .arg("--define")
            .arg(format!("_rpmdir {}", rpms.display()))
            .arg("--define")
            .arg("_build_name_fmt %%{NAME}.rpm")
            .arg(&spec),
    )?;
    let built = rpms.join(format!("{}.rpm", package_name(&app.package)));
    std::fs::rename(&built, out).map_err(|e| format!("{} → {}: {e}", built.display(), out.display()))
}

/// The AUR package's name: the prebuilt app's (`-bin`, as the AUR names packages of prebuilt programs).
pub(crate) fn aur_name(app: &App) -> String {
    format!("{}-bin", package_name(&app.package))
}

/// What the AUR package says of itself (PKGBUILD's variables; .SRCINFO's lines).
struct Aur {
    pkgver: String,
    pkgdesc: String,
    arch: String,
    url: String,
    license: String,
    depends: Vec<String>,
    optdepends: Vec<String>,
    source: String,
    sha256: String,
}

fn aur(app: &App, arch: &str, tarball: &str, sha256: &str, needs: &Needs) -> Aur {
    let mut depends: Vec<String> = [
        "glibc",
        "gcc-libs",
        "vulkan-icd-loader",
        "libxkbcommon",
        "libxkbcommon-x11",
        "wayland",
        "libx11",
        "libxcursor",
        "libxi",
        "libxrandr",
        "libxfixes",
        "libxext",
    ]
    .map(String::from)
    .to_vec();
    if needs.mpv {
        depends.extend(["mpv", "libglvnd"].map(String::from));
    }
    let mut optdepends = vec![
        "curl: images from the network".to_string(),
        "vulkan-driver: drawing on the GPU (Mesa's lavapipe draws on the CPU)".to_string(),
    ];
    if needs.polkit {
        optdepends.push("polkit: the authentication prompt".to_string());
    }
    Aur {
        pkgver: arch_version(&app.version),
        pkgdesc: synopsis(app),
        arch: arch.to_string(),
        url: app.homepage.clone(),
        license: license_of(app).to_string(),
        depends,
        optdepends,
        source: tarball.to_string(),
        sha256: sha256.to_string(),
    }
}

/// A value in a PKGBUILD's single quotes.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn pkgbuild(app: &App, a: &Aur, top: &str) -> String {
    let list = |items: &[String]| items.iter().map(|i| quoted(i)).collect::<Vec<_>>().join(" ");
    format!(
        "# Maintainer: {maintainer}\n# {name}, prebuilt (cargo xtask package linux): its .tar.gz installed under /usr.\n\
         pkgname={pkgname}\npkgver={pkgver}\npkgrel=1\npkgdesc={pkgdesc}\narch=({arch})\nurl={url}\nlicense=({license})\n\
         depends=({depends})\noptdepends=({optdepends})\nprovides=({package})\nconflicts=({package})\n\
         options=('!strip' '!debug')\nsource=({source})\nsha256sums=({sha256})\n\n\
         package() {{\n  cd {top}\n  install -d \"$pkgdir/usr\"\n  cp -a bin lib share \"$pkgdir/usr/\"\n  \
         mv \"$pkgdir/usr/share/licenses/{crate}\" \"$pkgdir/usr/share/licenses/$pkgname\"\n}}\n",
        maintainer = app.maintainer.as_deref().unwrap_or(&app.developer),
        name = app.name,
        pkgname = aur_name(app),
        pkgver = a.pkgver,
        pkgdesc = quoted(&a.pkgdesc),
        arch = quoted(&a.arch),
        url = quoted(&a.url),
        license = quoted(&a.license),
        depends = list(&a.depends),
        optdepends = list(&a.optdepends),
        package = quoted(&package_name(&app.package)),
        source = quoted(&a.source),
        sha256 = quoted(&a.sha256),
        top = quoted(top),
        crate = app.package,
    )
}

/// .SRCINFO, as `makepkg --printsrcinfo` writes it of the PKGBUILD.
fn srcinfo(app: &App, a: &Aur) -> String {
    let mut s = format!("pkgbase = {}\n", aur_name(app));
    let mut line = |key: &str, value: &str| s.push_str(&format!("\t{key} = {value}\n"));
    line("pkgdesc", &a.pkgdesc);
    line("pkgver", &a.pkgver);
    line("pkgrel", "1");
    line("url", &a.url);
    line("arch", &a.arch);
    line("license", &a.license);
    for d in &a.depends {
        line("depends", d);
    }
    for d in &a.optdepends {
        line("optdepends", d);
    }
    line("provides", &package_name(&app.package));
    line("conflicts", &package_name(&app.package));
    line("options", "!strip");
    line("options", "!debug");
    line("source", &a.source);
    line("sha256sums", &a.sha256);
    s.push_str(&format!("\npkgname = {}\n", aur_name(app)));
    s
}

/// The AUR package's folder (PKGBUILD, .SRCINFO, the .tar.gz beside them); its built package where makepkg is.
pub(crate) fn make_aur(
    app: &App,
    tar_gz: &Path,
    top: &str,
    arch: &str,
    needs: &Needs,
    dir: &Path,
    build: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tarball = tar_gz.file_name().ok_or("no .tar.gz")?.to_string_lossy().into_owned();
    let bytes = std::fs::read(tar_gz).map_err(|e| format!("{}: {e}", tar_gz.display()))?;
    let a = aur(app, arch, &tarball, &super::sha256_hex(&bytes), needs);
    write_file(&dir.join("PKGBUILD"), pkgbuild(app, &a, top).as_bytes(), 0o644)?;
    write_file(&dir.join(".SRCINFO"), srcinfo(app, &a).as_bytes(), 0o644)?;
    super::copy(tar_gz, &dir.join(&tarball))?;
    let Some(build) = build else { return Ok(None) };
    // (makepkg's own check of what was written: its .SRCINFO of the PKGBUILD is ours)
    let printed =
        Command::new("makepkg").arg("--printsrcinfo").current_dir(dir).output().map_err(|e| format!("makepkg: {e}"))?;
    let ours = srcinfo(app, &a);
    if String::from_utf8_lossy(&printed.stdout) != ours {
        return Err(format!(
            "makepkg --printsrcinfo differs from the .SRCINFO written:\n{}\n---\n{ours}",
            String::from_utf8_lossy(&printed.stdout)
        ));
    }
    let _ = std::fs::remove_dir_all(build);
    std::fs::create_dir_all(build).map_err(|e| format!("{}: {e}", build.display()))?;
    // (its dependencies not asked for here (-d): they're the user's to install; its own folders under `build`)
    run_checked(
        Command::new("makepkg")
            .args(["-f", "-d", "--noconfirm", "--noprogressbar"])
            .current_dir(dir)
            .env("PKGDEST", build)
            .env("BUILDDIR", build.join("work"))
            .env("SRCDEST", dir)
            .env("PKGEXT", ".pkg.tar.zst"),
    )?;
    let name = format!("{}-{}-1-{arch}.pkg.tar.zst", aur_name(app), a.pkgver);
    let built = build.join(&name);
    if built.is_file() { Ok(Some(built)) } else { Err(format!("makepkg left no {}", built.display())) }
}

/// Whether makepkg can build here (it is, and this isn't root: makepkg refuses root).
pub(crate) fn makepkg_here() -> bool {
    let root = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("Uid:")).map(|l| l.split_whitespace().nth(1) == Some("0")))
        .unwrap_or(false);
    super::on_path("makepkg").is_some() && !root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::desktop::tests::sample_app;

    fn needs() -> Needs {
        Needs { mpv: true, polkit: false, glibc: Some((2, 34)) }
    }

    #[test]
    fn versions_and_names_as_the_distributions_take_them() {
        assert_eq!(deb_version("0.2.0-alpha.1"), "0.2.0~alpha.1");
        assert_eq!(deb_version("1.0.0+build"), "1.0.0+build");
        assert_eq!(arch_version("0.2.0-alpha.1"), "0.2.0alpha.1");
        assert_eq!(arch_version("1.0.0+b-2"), "1.0.0_b2");
        assert_eq!(package_name("My_App"), "my-app");
    }

    #[test]
    fn the_deb_says_what_it_needs() {
        let control = deb_control(&sample_app(), "x86_64", 1234, &needs());
        assert!(control.starts_with("Package: showcase\nVersion: 0.1.0\nArchitecture: amd64\n"));
        assert!(control.contains("\nDepends: libc6 (>= 2.34), libgcc-s1, libvulkan1,"));
        assert!(control.contains(", libmpv2, libegl1, libwayland-egl1\n"));
        assert!(control.contains("\nInstalled-Size: 1234\n"));
        assert!(control.contains("\nSection: devel\n"));
        assert!(control.contains("\nDescription: KompozR Showcase - Every KompozR component\n KompozR's showcase"));
        assert!(!control.contains("polkit"));
    }

    #[test]
    fn the_rpm_spec_copies_the_layout() {
        let spec = rpm_spec(&sample_app(), Path::new("/w/tree"), &["/usr/bin/showcase".into()], &needs());
        assert!(spec.contains("\nName: showcase\nVersion: 0.1.0\nRelease: 1\n"));
        assert!(spec.contains("\nRequires: libvulkan.so.1()(64bit)\n"));
        assert!(spec.contains("\nRequires: libmpv.so.2()(64bit)\n"));
        assert!(spec.contains("\ncp -a '/w/tree/.' %{buildroot}/usr/\n"));
        assert!(spec.contains("\n%files\n/usr/bin/showcase\n"));
    }

    #[test]
    fn the_aur_package_installs_the_archive() {
        let app = sample_app();
        let a = aur(&app, "x86_64", "showcase-0.1.0-linux-x86_64.tar.gz", "abc", &needs());
        let text = pkgbuild(&app, &a, "showcase-0.1.0-linux-x86_64");
        assert!(text.contains("\npkgname=showcase-bin\npkgver=0.1.0\npkgrel=1\n"));
        assert!(text.contains("\npkgdesc='KompozR Showcase - Every KompozR component'\n"));
        assert!(text.contains(" 'mpv' 'libglvnd')\n"));
        assert!(text.contains("\nsha256sums=('abc')\n"));
        assert!(text.contains("\n  cd 'showcase-0.1.0-linux-x86_64'\n"));
        let info = srcinfo(&app, &a);
        assert!(info.starts_with("pkgbase = showcase-bin\n\tpkgdesc = KompozR Showcase - Every KompozR component\n"));
        assert!(info.ends_with("\tsha256sums = abc\n\npkgname = showcase-bin\n"));
        assert_eq!(quoted("it's"), "'it'\\''s'");
    }
}
