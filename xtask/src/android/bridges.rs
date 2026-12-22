//! `cargo xtask android bridges [--out <dir>] [--online]`: KompozR's prebuilt Android bridges, what the `kompoz`
//! tool builds an app's APK and bundle with when Gradle isn't used (its android/bridges.rs says the format and how
//! it finds them). Each Android module of KompozR's (kompoz-platform's, each library's) and each library they use
//! (AndroidX, Media3, Kotlin's standard library, Guava, …) is a bridge of its own:
//!
//! 1. Gradle builds every module's release AAR on the showcase's project (every module included) and lists, through
//!    xtask/android-bridges.init.gradle.kts, the libraries each module runs with and the one version of each the
//!    app's build chose.
//! 2. Each AAR or JAR is unpacked: its classes (classes.jar, libs/*.jar) dexed by the SDK's d8 (release, minSdk 29,
//!    against the platform's android.jar, the other bridges' classes as the classpath) — an AAR never has R classes,
//!    and none is put in: the app's build writes them once aapt2 gave the ids —, its manifest, R.txt, res/,
//!    assets/ and jni/ kept, a JAR's other files (META-INF/services, …) as resources/.
//! 3. No class may be in two bridges (an app ships any set of them side by side): checked on the dex files.
//! 4. The index written (`kompozr-android-bridges.txt`, format 1), each module with its sources' hash: the tool
//!    refuses bridges older than the module's sources it builds against.
//!
//! Default folder: `target/android-bridges`. Gradle runs offline unless --online, as the other Android tasks.
//! The folder is what `kompoz packages archive <dir> --name kompozr-android-bridges --version <KompozR's>
//! --license Apache-2.0 --target android` makes the prebuilt package repository's archive of.

use super::{MIN_SDK, newest_build_tools, project, sdk};
use crate::jar::Jar;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const INDEX: &str = "kompozr-android-bridges.txt";

struct Listed {
    /// Gradle path → AAR.
    modules: Vec<(String, PathBuf)>,
    /// Gradle path → libraries (group:artifact).
    uses: BTreeMap<String, BTreeSet<String>>,
    /// group:artifact → (version, file).
    artifacts: BTreeMap<String, (String, PathBuf)>,
}

fn parse_list(text: &str) -> Result<Listed, String> {
    let mut l = Listed { modules: Vec::new(), uses: BTreeMap::new(), artifacts: BTreeMap::new() };
    for line in text.lines().filter(|l| !l.is_empty()) {
        match line.split('\t').collect::<Vec<_>>().as_slice() {
            ["module", path, aar] => l.modules.push((path.to_string(), PathBuf::from(aar))),
            ["uses", path, id] => {
                l.uses.entry(path.to_string()).or_default().insert(id.to_string());
            }
            ["artifact", id, file] => {
                let (ga, version) = id.rsplit_once(':').ok_or(format!("bridges' list: `{line}`"))?;
                l.artifacts.insert(ga.to_string(), (version.to_string(), PathBuf::from(file)));
            }
            _ => return Err(format!("bridges' list: `{line}`")),
        }
    }
    Ok(l)
}

/// The crate a module's AAR is of (`…/<crate>/android/build/outputs/aar/…`).
fn crate_of(aar: &Path) -> Option<String> {
    let android = aar.ancestors().find(|a| a.file_name().is_some_and(|n| n == "android"))?;
    Some(android.parent()?.file_name()?.to_str()?.to_string())
}

/// A module's sources' hash, as the tool computes it (its android/bridges.rs `sources_hash`).
pub fn sources_hash(dir: &Path) -> Result<String, String> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, PathBuf>) -> Result<(), String> {
        for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            if path.is_dir() {
                if dir == base && matches!(name, "build" | ".gradle" | ".cxx") {
                    continue;
                }
                walk(&path, base, out)?;
            } else {
                let relative = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                out.insert(relative, path);
            }
        }
        Ok(())
    }
    let mut files = BTreeMap::new();
    walk(dir, dir, &mut files)?;
    let mut h = crate::sha256::Sha256::new();
    for (relative, path) in files {
        let mut bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        // (without carriage returns: a Git checkout on Windows may have CRLF where the bridges' had LF)
        bytes.retain(|&b| b != b'\r');
        h.update(relative.as_bytes());
        h.update(b"\n");
        h.update(&(bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    Ok(h.digest().iter().map(|b| format!("{b:02x}")).collect())
}

/// What a JAR has besides classes that an app ships (Android's packaging's default exclusions left out).
fn is_java_resource(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    !(name.ends_with('/')
        || name.ends_with(".class")
        || upper == "META-INF/MANIFEST.MF"
        || upper.starts_with("META-INF/MAVEN/")
        || upper.starts_with("META-INF/PROGUARD/")
        || upper.starts_with("META-INF/COM.ANDROID.TOOLS/")
        || upper.starts_with("META-INF/VERSIONS/")
        || (upper.starts_with("META-INF/")
            && [".SF", ".RSA", ".DSA", ".EC", ".KOTLIN_MODULE", ".VERSION"].iter().any(|s| upper.ends_with(s)))
        || upper.ends_with(".KOTLIN_METADATA")
        || upper == "MODULE-INFO.CLASS"
        || upper.starts_with("LICENSE")
        || upper.starts_with("META-INF/LICENSE")
        || upper.starts_with("META-INF/NOTICE"))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// An AAR or a JAR unpacked into a bridge's folder; its class JARs (for d8) written to `jars`.
fn unpack(file: &Path, into: &Path, jars: &Path) -> Result<(Vec<PathBuf>, Option<String>), String> {
    let zip = Jar::open(file)?;
    let mut class_jars = Vec::new();
    let resources = |jar_path: &Path, into: &Path| -> Result<(), String> {
        let jar = Jar::open(jar_path)?;
        for name in jar.all_names().into_iter().filter(|n| is_java_resource(n)) {
            let target = into.join("resources").join(&name);
            if !target.exists() {
                write(&target, &jar.bytes(&name)?)?;
            }
        }
        Ok(())
    };
    if file.extension().is_some_and(|e| e == "jar") {
        class_jars.push(file.to_path_buf());
        resources(file, into)?;
        return Ok((class_jars, None));
    }
    let mut package = None;
    for name in zip.all_names() {
        if name.ends_with('/') {
            continue;
        }
        let keep = name == "AndroidManifest.xml"
            || name == "R.txt"
            || ["res/", "assets/", "jni/"].iter().any(|p| name.starts_with(p));
        if keep {
            write(&into.join(&name), &zip.bytes(&name)?)?;
        }
        if name == "classes.jar" || (name.starts_with("libs/") && name.ends_with(".jar")) {
            let jar = jars.join(format!("{}-{}", class_jars.len(), name.replace('/', "_")));
            write(&jar, &zip.bytes(&name)?)?;
            resources(&jar, into)?;
            class_jars.push(jar);
        }
        if name == "AndroidManifest.xml" {
            let manifest = crate::xml::parse(&zip.text(&name)?).map_err(|e| format!("{}: {e}", file.display()))?;
            package = manifest.attribute("package").map(String::from);
        }
    }
    // (an empty R.txt is no R.txt)
    let r = into.join("R.txt");
    if r.is_file() && std::fs::metadata(&r).map(|m| m.len()).unwrap_or(0) == 0 {
        let _ = std::fs::remove_file(&r);
    }
    Ok((class_jars, package))
}

/// The classes a dex file defines (descriptors).
fn dex_classes(dex: &[u8]) -> Result<Vec<String>, String> {
    let u32_at = |at: usize| -> Result<usize, String> {
        Ok(u32::from_le_bytes(dex.get(at..at + 4).ok_or("a dex file cut short")?.try_into().unwrap()) as usize)
    };
    let (string_ids, type_ids, classes, classes_off) = (u32_at(60)?, u32_at(68)?, u32_at(96)?, u32_at(100)?);
    let mut out = Vec::new();
    for i in 0..classes {
        let string = u32_at(type_ids + 4 * u32_at(classes_off + 32 * i)?)?;
        let mut at = u32_at(string_ids + 4 * string)?;
        while dex.get(at).ok_or("a dex file cut short")? & 0x80 != 0 {
            at += 1;
        }
        at += 1;
        let end = dex[at..].iter().position(|&b| b == 0).ok_or("a dex string without its end")? + at;
        out.push(String::from_utf8_lossy(&dex[at..end]).into_owned());
    }
    Ok(out)
}

pub fn run(workspace: &Path, args: &[&str]) -> Result<(), String> {
    let mut out = workspace.join("target/android-bridges");
    let mut online = false;
    let mut list_given = None;
    let mut it = args.iter();
    while let Some(&arg) = it.next() {
        match arg {
            "--out" => out = PathBuf::from(it.next().ok_or("--out: a value is missing")?),
            "--online" => online = true,
            // (a list Gradle wrote before: the bridges laid out again without running it)
            "--list" => list_given = Some(PathBuf::from(it.next().ok_or("--list: a value is missing")?)),
            other => return Err(format!("{other}?\nusage: cargo xtask android bridges [--out <dir>] [--online]")),
        }
    }
    let out = if out.is_absolute() { out } else { workspace.join(out) };
    let work = workspace.join("target/android-bridges-work");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let list = match list_given {
        Some(l) => l,
        None => {
            let list = work.join("list.txt");
            let project = project(workspace);
            let gradlew = project.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
            let mut gradle = Command::new(&gradlew);
            gradle.current_dir(&project).args(["--no-daemon", "--no-configuration-cache"]);
            if !online {
                gradle.arg("--offline");
            }
            gradle
                .arg("--init-script")
                .arg(workspace.join("xtask/android-bridges.init.gradle.kts"))
                .arg(format!("-Pkompozr.bridgesList={}", list.display()))
                .arg("-Pkompozr.crate=showcase")
                .arg("kompozrBridges");
            println!("bridges: Gradle builds the modules' AARs…");
            let status = gradle.status().map_err(|e| format!("{}: {e}", gradlew.display()))?;
            if !status.success() {
                return Err(format!("gradle: {status}"));
            }
            list
        }
    };
    let listed = parse_list(&std::fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?)?;
    let tools = newest_build_tools(&sdk().join("build-tools")).ok_or("no Android build tools with d8")?;
    let d8 = tools.join(if cfg!(windows) { "d8.bat" } else { "d8" });
    let platform = android_jar()?;
    let _ = std::fs::remove_dir_all(&out);

    // every bridge unpacked: (its name in the index, its folder, its package, its class JARs)
    struct Unpacked {
        folder: String,
        package: Option<String>,
        jars: Vec<PathBuf>,
    }
    let mut unpacked: BTreeMap<String, Unpacked> = BTreeMap::new();
    let mut modules = Vec::new();
    for (path, aar) in &listed.modules {
        let krate = crate_of(aar).ok_or(format!("{}: not a crate's android/ module", aar.display()))?;
        let folder = format!("modules/{krate}");
        let (jars, package) = unpack(aar, &out.join(&folder), &work.join("jars").join(&krate))?;
        let package = package.ok_or(format!("{}: its manifest has no package", aar.display()))?;
        let android = aar.ancestors().find(|a| a.file_name().is_some_and(|n| n == "android")).unwrap();
        modules.push((krate.clone(), package.clone(), sources_hash(android)?, folder.clone(), path.clone()));
        unpacked.insert(krate, Unpacked { folder, package: Some(package), jars });
    }
    for (id, (_, file)) in &listed.artifacts {
        let folder = format!("artifacts/{}", id.replace(':', "/"));
        let (jars, package) = unpack(file, &out.join(&folder), &work.join("jars").join(id.replace(':', "_")))?;
        unpacked.insert(id.clone(), Unpacked { folder, package, jars });
    }
    // dexed, each against the others' classes
    let all_jars: Vec<PathBuf> = unpacked.values().flat_map(|u| u.jars.clone()).collect();
    let mut owner: BTreeMap<String, String> = BTreeMap::new();
    for (name, u) in &unpacked {
        if u.jars.is_empty() {
            continue;
        }
        println!("bridges: d8 {name}");
        let into = out.join(&u.folder);
        std::fs::create_dir_all(&into).map_err(|e| format!("{}: {e}", into.display()))?;
        let mut command = Command::new(&d8);
        command.args(["--release", "--min-api", MIN_SDK, "--lib"]).arg(&platform).arg("--output").arg(&into);
        for jar in all_jars.iter().filter(|j| !u.jars.contains(j)) {
            command.arg("--classpath").arg(jar);
        }
        command.args(&u.jars);
        let output = command.output().map_err(|e| format!("{}: {e}", d8.display()))?;
        if !output.status.success() {
            return Err(format!("d8 {name}: {}\n{}", output.status, String::from_utf8_lossy(&output.stderr)));
        }
        let mut dex_files: Vec<PathBuf> = std::fs::read_dir(&into)
            .map_err(|e| format!("{}: {e}", into.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "dex"))
            .collect();
        dex_files.sort();
        for dex in dex_files {
            let bytes = std::fs::read(&dex).map_err(|e| format!("{}: {e}", dex.display()))?;
            for class in dex_classes(&bytes)? {
                if class.contains("/R$") || class.ends_with("/R;") {
                    return Err(format!("{name}: an R class in its dex ({class}): the app's build writes them"));
                }
                if let Some(other) = owner.insert(class.clone(), name.clone()) {
                    return Err(format!("the class {class} is in two bridges: {other} and {name}"));
                }
            }
        }
    }
    // the index
    let pkgs = crate::versions::packages(workspace)?;
    let version_of = |krate: &str| -> Result<String, String> {
        pkgs.iter().find(|p| p.name == krate).map(|p| p.version.clone()).ok_or(format!("no package {krate}"))
    };
    let version = version_of("kompoz-runtime")?;
    let mut index = format!(
        "# KompozR's prebuilt Android bridges (`cargo xtask android bridges`; the kompoz tool's android/bridges.rs)\n\
         format\t1\nkompozr\t{version}\nmin-sdk\t{MIN_SDK}\n"
    );
    for (krate, package, hash, folder, path) in &modules {
        index += &format!("module\t{krate}\t{}\t{package}\t{hash}\t{folder}\n", version_of(krate)?);
        for id in listed.uses.get(path).into_iter().flatten() {
            if !listed.artifacts.contains_key(id) {
                return Err(format!("{path} uses {id}, which the app's build doesn't have"));
            }
            index += &format!("uses\t{krate}\t{id}\n");
        }
    }
    for (id, (version, _)) in &listed.artifacts {
        let u = &unpacked[id];
        index += &format!("artifact\t{id}\t{version}\t{}\t{}\n", u.package.as_deref().unwrap_or("-"), u.folder);
    }
    write(&out.join(INDEX), index.as_bytes())?;
    let _ = std::fs::remove_dir_all(&work);
    println!(
        "bridges: {} modules and {} libraries in {} ({} classes)",
        modules.len(),
        listed.artifacts.len(),
        out.display(),
        owner.len()
    );
    Ok(())
}

/// The android.jar the modules compile against (compileSdk 36's), else the newest platform's.
fn android_jar() -> Result<PathBuf, String> {
    let platforms = sdk().join("platforms");
    let exact = platforms.join("android-36/android.jar");
    if exact.is_file() {
        return Ok(exact);
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir(&platforms)
        .map_err(|e| format!("{}: {e}", platforms.display()))?
        .filter_map(|e| e.ok().map(|e| e.path().join("android.jar")))
        .filter(|p| p.is_file())
        .collect();
    found.sort();
    found.pop().ok_or(format!("no Android platform in {}", platforms.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gradle_list_reads() {
        let l = parse_list(
            "module\t:kompoz\t/k/crates/core/kompoz-platform/android/build/outputs/aar/kompoz-release.aar\n\
             uses\t:kompoz\torg.jetbrains.kotlin:kotlin-stdlib\n\
             artifact\torg.jetbrains.kotlin:kotlin-stdlib:2.4.21\t/g/kotlin-stdlib-2.4.21.jar\n",
        )
        .unwrap();
        assert_eq!(crate_of(&l.modules[0].1).as_deref(), Some("kompoz-platform"));
        assert_eq!(l.artifacts["org.jetbrains.kotlin:kotlin-stdlib"].0, "2.4.21");
        assert!(l.uses[":kompoz"].contains("org.jetbrains.kotlin:kotlin-stdlib"));
    }

    #[test]
    fn java_resources_are_what_android_ships() {
        assert!(is_java_resource("META-INF/services/kotlinx.coroutines.internal.MainDispatcherFactory"));
        assert!(is_java_resource("kotlin/kotlin.kotlin_builtins"));
        assert!(!is_java_resource("META-INF/MANIFEST.MF"));
        assert!(!is_java_resource("META-INF/kotlin-stdlib.kotlin_module"));
        assert!(!is_java_resource("a/B.class"));
        assert!(!is_java_resource("META-INF/versions/9/module-info.class"));
    }
}
