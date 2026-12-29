//! Which of a release's files this copy installs: picked **by its ending**, as Raf picks it, among the files that
//! start with `<pkg>-` (the packager's names: `<pkg>-<v>-linux-<arch>.AppImage`, `<pkg>-bin-<pkgver>-1-<arch>.pkg.tar.zst`,
//! `<pkg>-<v>-android-<abi>.apk` …). Where several end alike, the packager's own name for the release's version wins,
//! else the one with the release's version in its name; two still alike are [`BadRelease`](crate::UpdateError::BadRelease)
//! — never a guess.

use crate::kind::{Detected, InstallKind};
use crate::state::ReleaseAsset;

/// The endings this copy's file may have, the preferred first: for an APK the device's ABIs in their order (each by
/// the names the packager and others give it), then the universal APK.
pub(crate) fn endings(detected: &Detected, arch: &str) -> Vec<String> {
    match &detected.kind {
        InstallKind::Android => {
            let mut out = Vec::new();
            for abi in &detected.abis {
                let names: &[&str] = match abi.as_str() {
                    "arm64-v8a" => &["arm64-v8a", "arm64"],
                    "armeabi-v7a" => &["armeabi-v7a", "armv7", "arm"],
                    "x86_64" => &["x86_64"],
                    "x86" => &["x86"],
                    _ => &[],
                };
                out.extend(names.iter().map(|n| format!("-android-{n}.apk")));
            }
            out.push("-android.apk".into());
            out
        }
        InstallKind::AppImage => vec![format!("-linux-{arch}.AppImage")],
        InstallKind::Flatpak => vec![format!("-linux-{arch}.flatpak")],
        InstallKind::Pacman => vec![format!("-{arch}.pkg.tar.zst")],
        InstallKind::Deb => vec![format!("-linux-{arch}.deb")],
        InstallKind::Rpm => vec![format!("-linux-{arch}.rpm")],
        InstallKind::Tar => vec![format!("-linux-{arch}.tar.gz")],
        InstallKind::WindowsZip => vec![format!("-windows-{arch}.zip")],
        // (the zip first: unpacked here; the disk image, which only hdiutil opens, where a release has no zip)
        InstallKind::MacosApp => vec![format!("-macos-{arch}.zip"), format!("-macos-{arch}.dmg")],
        InstallKind::Store(_) | InstallKind::None => Vec::new(),
    }
}

/// The packager's own name of the file ending in `ending` for `package` at `version`, as a test of a name.
fn packagers_name(kind: &InstallKind, name: &str, package: &str, version: &str, ending: &str) -> bool {
    match kind {
        // (pacman's pkgver can't hold `-`: the packager writes `_`; any pkgrel)
        InstallKind::Pacman => name
            .strip_prefix(&format!("{package}-bin-{}-", version.replace('-', "_")))
            .and_then(|rest| rest.strip_suffix(ending))
            .is_some_and(|rel| !rel.is_empty() && rel.bytes().all(|b| b.is_ascii_digit())),
        _ => name == format!("{package}-{version}{ending}"),
    }
}

/// The file of `assets` this copy installs: the first of its [`endings`] any file has; none where none has one
/// ([`NoAsset`](crate::UpdateError::NoAsset) for the caller). Several of one ending: the packager's name for `version`,
/// else the one with `version` in its name; else an error naming them.
pub(crate) fn select<'a>(
    assets: &'a [ReleaseAsset],
    detected: &Detected,
    arch: &str,
    package: &str,
    version: &str,
) -> Result<Option<&'a ReleaseAsset>, String> {
    let prefix = format!("{package}-");
    for ending in endings(detected, arch) {
        let alike: Vec<&ReleaseAsset> =
            assets.iter().filter(|a| a.name.starts_with(&prefix) && a.name.ends_with(&ending)).collect();
        match alike.as_slice() {
            [] => continue,
            [one] => return Ok(Some(one)),
            _ => {}
        }
        if let Some(own) = alike.iter().find(|a| packagers_name(&detected.kind, &a.name, package, version, &ending)) {
            return Ok(Some(own));
        }
        let with_version: Vec<&&ReleaseAsset> = alike
            .iter()
            .filter(|a| a.name.contains(&format!("-{version}-")) || a.name.contains(&format!("-{version}{ending}")))
            .collect();
        if let [one] = with_version.as_slice() {
            return Ok(Some(one));
        }
        let names: Vec<&str> = alike.iter().map(|a| a.name.as_str()).collect();
        return Err(format!(
            "{} files end in {ending} and none is the release's own: {}",
            names.len(),
            names.join(", ")
        ));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets(names: &[&str]) -> Vec<ReleaseAsset> {
        names
            .iter()
            .map(|n| ReleaseAsset {
                name: n.to_string(),
                url: format!("https://github.com/kasimtmc/Raf/releases/download/v0.2.0/{n}"),
                size: 1,
                content_type: "application/octet-stream".into(),
            })
            .collect()
    }

    fn pick(names: &[&str], detected: &Detected, arch: &str) -> Result<Option<String>, String> {
        let list = assets(names);
        select(&list, detected, arch, "raf", "0.2.0").map(|a| a.map(|a| a.name.clone()))
    }

    /// Raf's release, as its own tests have it, and every arch.
    const RELEASE: [&str; 18] = [
        "raf-0.2.0-android-arm64.apk",
        "raf-0.2.0-android-x86_64.apk",
        "raf-0.2.0-linux-x86_64.AppImage",
        "raf-0.2.0-linux-x86_64.AppImage.zsync",
        "raf-0.2.0-linux-aarch64.AppImage",
        "raf-bin-0.2.0-1-x86_64.pkg.tar.zst",
        "raf-0.2.0-linux-x86_64.deb",
        "raf-0.2.0-linux-x86_64.rpm",
        "raf-0.2.0-linux-x86_64.tar.gz",
        "raf-0.2.0-linux-aarch64.tar.gz",
        "raf-0.2.0-linux-x86_64.flatpak",
        "raf-0.2.0-windows-x86_64.zip",
        "raf-0.2.0-macos-aarch64.zip",
        "raf-0.2.0-macos-x86_64.zip",
        "raf-0.2.0-macos-aarch64.dmg",
        "raf-0.2.0-macos-x86_64.dmg",
        "SHA256SUMS",
        "SHA256SUMS.sig",
    ];

    #[test]
    fn each_kind_and_arch_takes_its_own_file() {
        let of = |kind| Detected::of(kind);
        let cases: [(InstallKind, &str, Option<&str>); 16] = [
            (InstallKind::AppImage, "x86_64", Some("raf-0.2.0-linux-x86_64.AppImage")),
            (InstallKind::AppImage, "aarch64", Some("raf-0.2.0-linux-aarch64.AppImage")),
            (InstallKind::Pacman, "x86_64", Some("raf-bin-0.2.0-1-x86_64.pkg.tar.zst")),
            (InstallKind::Pacman, "aarch64", None),
            (InstallKind::Deb, "x86_64", Some("raf-0.2.0-linux-x86_64.deb")),
            (InstallKind::Deb, "aarch64", None),
            (InstallKind::Rpm, "x86_64", Some("raf-0.2.0-linux-x86_64.rpm")),
            (InstallKind::Tar, "x86_64", Some("raf-0.2.0-linux-x86_64.tar.gz")),
            (InstallKind::Tar, "aarch64", Some("raf-0.2.0-linux-aarch64.tar.gz")),
            (InstallKind::Flatpak, "x86_64", Some("raf-0.2.0-linux-x86_64.flatpak")),
            (InstallKind::WindowsZip, "x86_64", Some("raf-0.2.0-windows-x86_64.zip")),
            (InstallKind::WindowsZip, "aarch64", None),
            (InstallKind::MacosApp, "aarch64", Some("raf-0.2.0-macos-aarch64.zip")),
            (InstallKind::MacosApp, "x86_64", Some("raf-0.2.0-macos-x86_64.zip")),
            (InstallKind::Store("com.android.vending".into()), "aarch64", None),
            (InstallKind::None, "x86_64", None),
        ];
        for (kind, arch, want) in cases {
            assert_eq!(pick(&RELEASE, &of(kind.clone()), arch).unwrap().as_deref(), want, "{kind} {arch}");
        }
    }

    #[test]
    fn a_macos_app_takes_the_disk_image_where_there_is_no_zip() {
        let app = Detected::of(InstallKind::MacosApp);
        let names = ["raf-0.2.0-macos-aarch64.dmg", "raf-0.2.0-windows-x86_64.zip"];
        assert_eq!(pick(&names, &app, "aarch64").unwrap().unwrap(), "raf-0.2.0-macos-aarch64.dmg");
        assert_eq!(pick(&names, &app, "x86_64").unwrap(), None);
    }

    #[test]
    fn apks_by_the_devices_abis() {
        let android = |abis: &[&str]| Detected {
            abis: abis.iter().map(|a| a.to_string()).collect(),
            ..Detected::of(InstallKind::Android)
        };
        // Per-ABI files: the device's first ABI the release has, by any of its names.
        assert_eq!(
            pick(&RELEASE, &android(&["arm64-v8a", "armeabi-v7a"]), "aarch64").unwrap().unwrap(),
            "raf-0.2.0-android-arm64.apk"
        );
        assert_eq!(
            pick(&RELEASE, &android(&["x86_64", "x86"]), "x86_64").unwrap().unwrap(),
            "raf-0.2.0-android-x86_64.apk"
        );
        let per_abi = ["raf-0.2.0-android-arm64-v8a.apk", "raf-0.2.0-android-armv7.apk", "raf-0.2.0-android.apk"];
        assert_eq!(pick(&per_abi, &android(&["armeabi-v7a"]), "arm").unwrap().unwrap(), "raf-0.2.0-android-armv7.apk");
        assert_eq!(
            pick(&per_abi, &android(&["arm64-v8a"]), "aarch64").unwrap().unwrap(),
            "raf-0.2.0-android-arm64-v8a.apk"
        );
        // None of the device's: the universal APK, the packager's every-ABI file.
        assert_eq!(pick(&per_abi, &android(&["x86"]), "x86").unwrap().unwrap(), "raf-0.2.0-android.apk");
        assert_eq!(
            pick(&["raf-0.2.0-android.apk"], &android(&[]), "aarch64").unwrap().unwrap(),
            "raf-0.2.0-android.apk"
        );
        assert_eq!(pick(&["raf-0.2.0-android-x86.apk"], &android(&["arm64-v8a"]), "aarch64").unwrap(), None);
    }

    #[test]
    fn alike_files_never_guessed() {
        let deb = Detected::of(InstallKind::Deb);
        // Another package's file that starts alike: the packager's name for the version wins.
        let names = ["raf-tools-0.2.0-linux-x86_64.deb", "raf-0.2.0-linux-x86_64.deb"];
        assert_eq!(pick(&names, &deb, "x86_64").unwrap().unwrap(), "raf-0.2.0-linux-x86_64.deb");
        // Only the release's version in one name.
        let names = ["raf-0.1.9-linux-x86_64.deb", "raf-nightly-linux-x86_64.deb", "raf-x-0.2.0-linux-x86_64.deb"];
        assert_eq!(pick(&names, &deb, "x86_64").unwrap().unwrap(), "raf-x-0.2.0-linux-x86_64.deb");
        // One file without the version: it.
        assert_eq!(pick(&["raf-linux-x86_64.deb"], &deb, "x86_64").unwrap().unwrap(), "raf-linux-x86_64.deb");
        // Two still alike: BadRelease.
        let names = ["raf-a-0.2.0-linux-x86_64.deb", "raf-b-0.2.0-linux-x86_64.deb"];
        let e = pick(&names, &deb, "x86_64").unwrap_err();
        assert!(e.contains("2 files end in -linux-x86_64.deb") && e.contains("raf-a-0.2.0"), "{e}");
        // Files of another package aren't looked at.
        assert_eq!(pick(&["konrul-0.2.0-linux-x86_64.deb"], &deb, "x86_64").unwrap(), None);
        // pacman's pkgrel and its pkgver's `_`.
        let pacman = Detected::of(InstallKind::Pacman);
        let names = ["raf-bin-0.2.0-2-x86_64.pkg.tar.zst", "raf-bin-debug-0.2.0-2-x86_64.pkg.tar.zst"];
        assert_eq!(pick(&names, &pacman, "x86_64").unwrap().unwrap(), "raf-bin-0.2.0-2-x86_64.pkg.tar.zst");
        let list =
            assets(&["raf-bin-0.3.0_rc.1-1-x86_64.pkg.tar.zst", "raf-bin-debug-0.3.0_rc.1-1-x86_64.pkg.tar.zst"]);
        let picked = select(&list, &pacman, "x86_64", "raf", "0.3.0-rc.1").unwrap().unwrap();
        assert_eq!(picked.name, "raf-bin-0.3.0_rc.1-1-x86_64.pkg.tar.zst");
    }
}
