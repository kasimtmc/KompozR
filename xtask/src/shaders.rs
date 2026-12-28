//! `cargo xtask shaders [--check] [crate…]`: the shaders of KompozR's GPU renderer and of the libraries that draw
//! through its plug-in path (each crate's `shaders/*.slang`: kompoz-gpu's, kompoz-video's) compiled for every backend,
//! into files that are committed beside them (`<crate>/src/shaders/generated/`): building KompozR, or an app with any
//! of its libraries, needs none of the tools, only changing a shader does.
//!
//! The crates are those of the workspace (crates/core/*, crates/libs/*) with a `shaders/` directory of `.slang`
//! files, or those named: a package of them, or a crate's directory (a library of one's own outside this repository,
//! whose generated module names `kompoz_gpu::shaders` as every library's does).
//!
//! Each entry point of each shader is compiled by Slang to SPIR-V 1.3 (Vulkan 1.1), checked by spirv-val, to MSL
//! (Metal), to WGSL (WebGPU, rebound as the WebGPU backend binds it), to HLSL (Direct3D 11, rewritten as its
//! backend compiles it: [`rewrite_hlsl`]) and (stage 20) to GLSL ES 3.00 (OpenGL ES 3 and WebGL 2: from a SPIR-V of
//! its own through SPIRV-Cross, bound as kompoz-gpu-gles binds it: [`glsl_es`]; checked by glslang), as
//! `{stem}-{entry}.{spv,metal,wgsl,hlsl,glsl}`; a generated `mod.rs` includes them as kompoz-gpu's `ShaderSource`s
//! (each form only on the targets whose backends read it, and in the crate's tests: [`FORMS`]), with each shader's
//! version (what all its entry points compiled to, in eight bytes) and the crate's. `--check` compiles them elsewhere and fails if what
//! is committed differs (CI).
//!
//! Nothing is downloaded: Slang 2026.20's slangc is `KOMPOZ_SLANGC`, or
//! ~/Projects/kompoz/third_party/.tools/slang-2026.20/bin/slangc where there is one; spirv-val is `KOMPOZ_SPIRV_VAL`,
//! or the one on the PATH (SPIRV-Tools); SPIRV-Cross (built from its vulkan-sdk-1.4.363.0 tag) is
//! `KOMPOZ_SPIRV_CROSS`, or ~/Projects/kompoz/third_party/.tools/SPIRV-Cross-vulkan-sdk-1.4.363.0/build/spirv-cross;
//! glslang's validator is `KOMPOZ_GLSLANG`, or glslangValidator on the PATH.

use kompoz_api_index::sha256::Sha256;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The Slang release the shaders are compiled with (its output is what is committed: another one's differs).
const SLANG_VERSION: &str = "2026.20";
/// SPIRV-Cross' tag the GLSL ES is written with (CI builds it from this tag's source, its checksum checked).
const SPIRV_CROSS_TAG: &str = "vulkan-sdk-1.4.363.0";

/// Where a crate's shaders are (beside its Cargo.toml), and where what they compile to goes.
const SOURCES: &str = "shaders";
const GENERATED: &str = "src/shaders/generated";
/// The workspace's directories of crates.
const CRATE_DIRS: [&str; 2] = ["crates/core", "crates/libs"];
/// The crate whose `shaders` module has `ShaderSource` (its own generated module names it `crate::shaders`).
const GPU_CRATE: &str = "kompoz-gpu";

/// What one entry point compiled to.
struct Compiled {
    stage: String,
    entry: String,
    spirv: Vec<u8>,
    /// What the stripped debug names called the module's interface: (id, name) and (struct id, member, name).
    names: Vec<(u32, String)>,
    member_names: Vec<(u32, u32, String)>,
    msl: Vec<u8>,
    wgsl: Vec<u8>,
    hlsl: Vec<u8>,
    glsl: Vec<u8>,
}

/// The tools a shader is compiled with.
struct Tools {
    slangc: PathBuf,
    spirv_val: PathBuf,
    spirv_cross: PathBuf,
    glslang: PathBuf,
}

/// A crate with shaders: its package's name, its directory, and how it is shown (relative to the workspace when in
/// it).
struct ShaderCrate {
    name: String,
    dir: PathBuf,
    shown: String,
}

pub fn run(root: &Path, check: bool, named: &[&str]) -> Result<(), String> {
    let crates = shader_crates(root, named)?;
    let tools = Tools { slangc: slangc()?, spirv_val: spirv_val()?, spirv_cross: spirv_cross()?, glslang: glslang()? };
    let work = std::env::temp_dir().join(format!("kompoz-xtask-shaders-{}", std::process::id()));
    let mut stale = false;
    for krate in &crates {
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
        let result = generate(krate, &tools, &work, check);
        let _ = fs::remove_dir_all(&work);
        stale |= !result?;
    }
    if stale {
        return Err("run `cargo xtask shaders` and commit what it writes".to_string());
    }
    Ok(())
}

/// The crates whose shaders are compiled: those `named` (a package of the workspace's with shaders, or a crate's
/// directory), else every crate of the workspace with a `shaders/` directory of `.slang` files.
fn shader_crates(root: &Path, named: &[&str]) -> Result<Vec<ShaderCrate>, String> {
    let has_shaders = |dir: &Path| {
        fs::read_dir(dir.join(SOURCES))
            .map(|d| d.flatten().any(|e| e.path().extension().is_some_and(|x| x == "slang")))
            .unwrap_or(false)
    };
    let mut workspace = Vec::new();
    for parent in CRATE_DIRS {
        let Ok(entries) = fs::read_dir(root.join(parent)) else { continue };
        for entry in entries.flatten() {
            let dir = entry.path();
            if dir.join("Cargo.toml").is_file() && has_shaders(&dir) {
                let name = entry.file_name().to_string_lossy().into_owned();
                workspace.push(ShaderCrate { shown: format!("{parent}/{name}"), name, dir });
            }
        }
    }
    workspace.sort_by(|a, b| a.shown.cmp(&b.shown));
    if named.is_empty() {
        return Ok(workspace);
    }
    let mut out = Vec::new();
    for &n in named {
        if let Some(i) = workspace.iter().position(|c| c.name == n) {
            out.push(workspace.remove(i));
            continue;
        }
        let dir = PathBuf::from(n);
        if !dir.join("Cargo.toml").is_file() || !has_shaders(&dir) {
            return Err(format!(
                "{n}: neither a package of the workspace with shaders nor a crate's directory with a {SOURCES}/ \
                 directory of .slang files"
            ));
        }
        let name = package_name(&dir.join("Cargo.toml"))?;
        out.push(ShaderCrate { name, shown: dir.display().to_string(), dir });
    }
    Ok(out)
}

/// The `name` of a manifest's `[package]`.
fn package_name(manifest: &Path) -> Result<String, String> {
    let text = fs::read_to_string(manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let mut in_package = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package
            && let Some(value) = line.strip_prefix("name").and_then(|v| v.trim_start().strip_prefix('='))
        {
            return Ok(value.trim().trim_matches('"').to_string());
        }
    }
    Err(format!("{}: no [package] name", manifest.display()))
}

/// Compiles a crate's shaders into `work`, then writes what changed into its generated directory (or, checking,
/// lists what differs there): whether it was up to date.
fn generate(krate: &ShaderCrate, tools: &Tools, work: &Path, check: bool) -> Result<bool, String> {
    let sources_dir = krate.dir.join(SOURCES);
    let mut sources: Vec<PathBuf> = fs::read_dir(&sources_dir)
        .map_err(|e| format!("{}: {e}", sources_dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "slang"))
        .collect();
    sources.sort();

    // Every file the generated directory should hold, and what it should hold.
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut shaders: Vec<(String, Vec<Compiled>, u64)> = Vec::new();
    for source in &sources {
        let stem = source.file_stem().and_then(|s| s.to_str()).ok_or("a shader's name isn't UTF-8")?.to_string();
        let text = fs::read_to_string(source).map_err(|e| format!("{}: {e}", source.display()))?;
        let entries = entry_points(&text);
        let constants = constants(&text);
        let bindings = bindings(&text);
        if entries.is_empty() {
            continue;
        }
        let mut compiled = Vec::new();
        let mut everything = Sha256::new();
        for (stage, entry) in entries {
            let mut c = compile(tools, source, &stem, &stage, &entry, work)?;
            let hlsl = String::from_utf8(std::mem::take(&mut c.hlsl)).map_err(|_| "HLSL that isn't UTF-8")?;
            c.hlsl = rewrite_hlsl(&hlsl, &stage, &entry, &constants, &bindings)
                .map_err(|e| format!("{stem}.slang ({entry}): {e}"))?
                .into_bytes();
            for data in [&c.spirv, &c.msl, &c.wgsl, &c.hlsl, &c.glsl] {
                everything.update(data);
            }
            files.push((format!("{stem}-{entry}.spv"), c.spirv.clone()));
            files.push((format!("{stem}-{entry}.metal"), c.msl.clone()));
            files.push((format!("{stem}-{entry}.wgsl"), c.wgsl.clone()));
            files.push((format!("{stem}-{entry}.hlsl"), c.hlsl.clone()));
            files.push((format!("{stem}-{entry}.glsl"), c.glsl.clone()));
            compiled.push(c);
        }
        let digest = everything.digest();
        let mut first = [0u8; 8];
        first.copy_from_slice(&digest[..8]);
        shaders.push((stem, compiled, u64::from_le_bytes(first)));
    }
    let source_path = if krate.name == GPU_CRATE { "crate::shaders" } else { "kompoz_gpu::shaders" };
    files.push(("mod.rs".to_string(), module(&krate.shown, source_path, &shaders).into_bytes()));

    let generated = krate.dir.join(GENERATED);
    let expected: BTreeSet<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    let present: Vec<String> = match fs::read_dir(&generated) {
        Ok(dir) => dir.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect(),
        Err(_) => Vec::new(),
    };
    let orphans: Vec<&String> = present.iter().filter(|name| !expected.contains(name.as_str())).collect();
    let shown = |name: &str| format!("{}/{GENERATED}/{name}", krate.shown);
    if check {
        let mut stale: Vec<String> = files
            .iter()
            .filter(|(name, data)| fs::read(generated.join(name)).ok().as_ref() != Some(data))
            .map(|(name, _)| shown(name))
            .collect();
        stale.extend(orphans.iter().map(|name| shown(name)));
        for s in &stale {
            eprintln!("out of date: {s}");
        }
        if stale.is_empty() {
            println!("shaders: {} up to date", krate.name);
        }
        return Ok(stale.is_empty());
    }
    fs::create_dir_all(&generated).map_err(|e| format!("{}: {e}", generated.display()))?;
    for (name, data) in &files {
        let path = generated.join(name);
        if fs::read(&path).ok().as_ref() != Some(data) {
            fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
            println!("wrote {}", shown(name));
        }
    }
    for name in orphans {
        let path = generated.join(name);
        fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("removed {}", shown(name));
    }
    Ok(true)
}

/// Slang's compiler: `KOMPOZ_SLANGC`, else the one under ~/Projects/kompoz/third_party/.tools; the pinned release.
fn slangc() -> Result<PathBuf, String> {
    let home_tool = std::env::var_os("HOME").map(|home| {
        PathBuf::from(home).join(format!("Projects/kompoz/third_party/.tools/slang-{SLANG_VERSION}/bin/slangc"))
    });
    let path = match std::env::var_os("KOMPOZ_SLANGC") {
        Some(path) => Some(PathBuf::from(path)),
        None => home_tool,
    };
    let Some(path) = path.filter(|p| p.is_file()) else {
        return Err(format!(
            "slangc not found: set KOMPOZ_SLANGC to Slang {SLANG_VERSION}'s slangc (its release's bin/slangc, from \
             https://github.com/shader-slang/slang/releases/tag/v{SLANG_VERSION}), or put it at \
             ~/Projects/kompoz/third_party/.tools/slang-{SLANG_VERSION}/bin/slangc. Nothing is downloaded."
        ));
    };
    let output = Command::new(&path).arg("-version").output().map_err(|e| format!("{}: {e}", path.display()))?;
    let version =
        String::from_utf8_lossy(&output.stdout).trim().to_string() + String::from_utf8_lossy(&output.stderr).trim();
    if version != SLANG_VERSION {
        return Err(format!(
            "{} is Slang {version}, not {SLANG_VERSION}: what is committed is {SLANG_VERSION}'s output",
            path.display()
        ));
    }
    Ok(path)
}

/// SPIRV-Tools' validator: `KOMPOZ_SPIRV_VAL`, else the one on the PATH.
fn spirv_val() -> Result<PathBuf, String> {
    let path = std::env::var_os("KOMPOZ_SPIRV_VAL").map_or_else(|| PathBuf::from("spirv-val"), PathBuf::from);
    match Command::new(&path).arg("--version").output() {
        Ok(output) if output.status.success() => Ok(path),
        _ => Err(format!(
            "spirv-val not found ({}): install SPIRV-Tools (spirv-tools) or set KOMPOZ_SPIRV_VAL. Nothing is \
             downloaded.",
            path.display()
        )),
    }
}

/// SPIRV-Cross: `KOMPOZ_SPIRV_CROSS`, else the one built under ~/Projects/kompoz/third_party/.tools (from
/// [`SPIRV_CROSS_TAG`]'s source).
fn spirv_cross() -> Result<PathBuf, String> {
    let home_tool = std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join(format!("Projects/kompoz/third_party/.tools/SPIRV-Cross-{SPIRV_CROSS_TAG}/build/spirv-cross"))
    });
    let path = match std::env::var_os("KOMPOZ_SPIRV_CROSS") {
        Some(path) => Some(PathBuf::from(path)),
        None => home_tool,
    };
    path.filter(|p| p.is_file()).ok_or_else(|| {
        format!(
            "spirv-cross not found: set KOMPOZ_SPIRV_CROSS to SPIRV-Cross built from its {SPIRV_CROSS_TAG} tag \
             (https://github.com/KhronosGroup/SPIRV-Cross/archive/refs/tags/{SPIRV_CROSS_TAG}.tar.gz, built with \
             cmake), or put it at ~/Projects/kompoz/third_party/.tools/SPIRV-Cross-{SPIRV_CROSS_TAG}/build/\
             spirv-cross. Nothing is downloaded."
        )
    })
}

/// glslang's validator: `KOMPOZ_GLSLANG`, else glslangValidator on the PATH.
fn glslang() -> Result<PathBuf, String> {
    let path = std::env::var_os("KOMPOZ_GLSLANG").map_or_else(|| PathBuf::from("glslangValidator"), PathBuf::from);
    match Command::new(&path).arg("--version").output() {
        Ok(output) if output.status.success() => Ok(path),
        _ => Err(format!(
            "glslangValidator not found ({}): install glslang (glslang-tools) or set KOMPOZ_GLSLANG. Nothing is \
             downloaded.",
            path.display()
        )),
    }
}

/// (stage, entry name) for each `[shader("...")]` function of a Slang file, in order (shaders.py's regex:
/// `\[shader\("(\w+)"\)\]\s*(?:\[[^\]]*\]\s*)*[\w<>, ]+?\s+(\w+)\s*\(`).
fn entry_points(text: &str) -> Vec<(String, String)> {
    const MARK: &str = "[shader(\"";
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(MARK) {
        rest = &rest[at + MARK.len()..];
        let stage_len = rest.find(|c: char| !word(c)).unwrap_or(rest.len());
        let stage = &rest[..stage_len];
        let Some(after) = rest[stage_len..].strip_prefix("\")]") else { continue };
        if stage.is_empty() {
            continue;
        }
        // Other attributes, then the return type, the name, and its parameters' parenthesis.
        let mut s = after.trim_start();
        while let Some(attribute) = s.strip_prefix('[') {
            let Some(end) = attribute.find(']') else { break };
            s = attribute[end + 1..].trim_start();
        }
        let Some(paren) = s.find('(') else { continue };
        let head = s[..paren].trim_end();
        let name_start = head.rfind(|c: char| !word(c)).map_or(0, |i| i + 1);
        let (ty, name) = head.split_at(name_start);
        let typed = !ty.trim().is_empty()
            && ty.ends_with(char::is_whitespace)
            && ty.trim_end().chars().all(|c| word(c) || "<>, ".contains(c));
        if !name.is_empty() && typed {
            out.push((stage.to_string(), name.to_string()));
        }
    }
    out
}

/// One entry point compiled for every target (shaders.py's compile_shader).
fn compile(
    tools: &Tools,
    source: &Path,
    stem: &str,
    stage: &str,
    entry: &str,
    work: &Path,
) -> Result<Compiled, String> {
    let (slangc, spirv_val) = (&tools.slangc, &tools.spirv_val);
    let base = work.join(format!("{stem}-{entry}"));
    let run = |command: &mut Command| -> Result<(), String> {
        let output = command.output().map_err(|e| format!("{stem}.slang ({entry}): {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "{stem}.slang ({entry}): {} failed\n{}{}",
                Path::new(command.get_program()).display(),
                String::from_utf8_lossy(&output.stderr),
                String::from_utf8_lossy(&output.stdout)
            ));
        }
        Ok(())
    };
    let slang = |target: &str, suffix: &str, extra: &[&str]| -> Result<Vec<u8>, String> {
        let out = base.with_extension(suffix);
        // (-O2 unless `extra` says otherwise: GLSL ES's SPIR-V is -O0's, see below.)
        let level = if extra.iter().any(|a| a.starts_with("-O")) { None } else { Some("-O2") };
        // No #line directives: they would carry this machine's path into the sources.
        run(Command::new(slangc)
            .arg(source)
            .args(["-entry", entry, "-stage", stage, "-target", target])
            .args(level)
            .arg("-matrix-layout-row-major")
            .args(["-line-directive-mode", "none", "-o"])
            .arg(&out)
            .args(extra))?;
        fs::read(&out).map_err(|e| format!("{}: {e}", out.display()))
    };
    // SPIR-V 1.3: what Vulkan 1.1 takes (every Vulkan Android device); entry points named as on the other targets.
    let spirv = slang("spirv", "spv", &["-DKOMPOZ_SPIRV", "-profile", "spirv_1_3", "-fvk-use-entrypoint-name"])?;
    run(Command::new(spirv_val).args(["--target-env", "vulkan1.1"]).arg(base.with_extension("spv")))?;
    let words = spirv_words(&spirv).map_err(|e| format!("{stem}.slang ({entry}): {e}"))?;
    let (names, member_names) = interface_names(&words);
    let spirv: Vec<u8> = strip_debug(&words).iter().flat_map(|w| w.to_le_bytes()).collect();
    // (What is committed is valid too.)
    let stripped = base.with_extension("stripped.spv");
    fs::write(&stripped, &spirv).map_err(|e| format!("{}: {e}", stripped.display()))?;
    run(Command::new(spirv_val).args(["--target-env", "vulkan1.1"]).arg(&stripped))?;
    let msl = slang("metal", "metal", &[])?;
    let wgsl = rebind_wgsl(&String::from_utf8(slang("wgsl", "wgsl", &[])?).map_err(|_| "WGSL that isn't UTF-8")?)
        .map_err(|e| format!("{stem}.slang ({entry}): {e}"))?;
    let hlsl = slang("hlsl", "hlsl", &[])?;
    // GLSL ES 3.00 from a SPIR-V of its own: KOMPOZ_GLSL_ES says what OpenGL ES 3.0 can't do (textureQueryLevels),
    // and unoptimized — Slang's -O2 inlines every function, which SPIRV-Cross writes out nine times as long (600 KB
    // of primitives.slang's fragment shader); the driver's compiler optimizes what it is given.
    let es = ["-DKOMPOZ_SPIRV", "-DKOMPOZ_GLSL_ES", "-O0", "-profile", "spirv_1_3", "-fvk-use-entrypoint-name"];
    slang("spirv", "es.spv", &es)?;
    let glsl = glsl_es(tools, &base.with_extension("es.spv"), stage, &run)
        .map_err(|e| format!("{stem}.slang ({entry}): {e}"))?;
    Ok(Compiled {
        stage: stage.to_string(),
        entry: entry.to_string(),
        spirv,
        names,
        member_names,
        msl,
        wgsl: wgsl.into_bytes(),
        hlsl,
        glsl: glsl.into_bytes(),
    })
}

/// (stage 20) GLSL ES 3.00 of an entry point's SPIR-V (`spv`, with its debug names) through SPIRV-Cross, bound as the
/// OpenGL ES backend (kompoz-gpu-gles) binds it, then checked by glslang:
/// - the uniforms (Vulkan's push constants) a std140 uniform block (the same layout: WGSL's uniform buffers take
///   them so already), the program's only block: the backend binds it to binding 0;
/// - the stages' varyings named by their location, `kz_v<location>` (GLSL ES 3.00 matches them by name, not location);
/// - each texture named by its slot (its binding less one), `kz_texture<slot>`: the backend sets each to its unit;
/// - the specialization constants SPIRV-Cross' macros (`SPIRV_CROSS_CONSTANT_ID_<id>`, their defaults the source's):
///   a pipeline's values are `#define`d after the `#version` line;
/// - `TEXTURE0_LEVELS` (primitives.slang's, under KOMPOZ_GLSL_ES: texture0's mipmap levels, which OpenGL ES 3.0 can't
///   ask a texture) the uniform `kz_texture0_levels`, set by the backend for each draw, and the constants made from
///   it macros;
/// - min, max and clamp as GLSL has them (`--relax-nan-checks`: SPIRV-Cross' NaN-safe forms are longer, and no other
///   backend's are NaN-safe either).
fn glsl_es(
    tools: &Tools,
    spv: &Path,
    stage: &str,
    run: &dyn Fn(&mut Command) -> Result<(), String>,
) -> Result<String, String> {
    let bytes = fs::read(spv).map_err(|e| format!("{}: {e}", spv.display()))?;
    let interface = es_interface(&spirv_words(&bytes)?);
    let vertex = stage == "vertex";
    let out = spv.with_extension("glsl");
    let mut command = Command::new(&tools.spirv_cross);
    command.arg(spv).args(["--es", "--version", "300", "--glsl-emit-push-constant-as-ubo", "--relax-nan-checks"]);
    // (A vertex shader's outputs and a fragment shader's inputs: its varyings.)
    for &location in if vertex { &interface.outputs } else { &interface.inputs } {
        command.args(["--rename-interface-variable", if vertex { "out" } else { "in" }]);
        command.arg(location.to_string()).arg(format!("kz_v{location}"));
    }
    run(command.arg("--output").arg(&out))?;
    let text = String::from_utf8(fs::read(&out).map_err(|e| format!("{}: {e}", out.display()))?)
        .map_err(|_| "GLSL that isn't UTF-8")?;
    let text = rebind_glsl(&text, &interface.textures)?;
    let checked = spv.with_extension(if vertex { "vert" } else { "frag" });
    fs::write(&checked, &text).map_err(|e| format!("{}: {e}", checked.display()))?;
    run(Command::new(&tools.glslang).arg(&checked))?;
    Ok(text)
}

/// What an entry point's SPIR-V has at locations and bindings: its inputs' and outputs' locations (built-ins have
/// none), and its textures' (combined samplers') names and bindings.
#[derive(Debug, Default, PartialEq)]
struct EsInterface {
    inputs: Vec<u32>,
    outputs: Vec<u32>,
    textures: Vec<(String, u32)>,
}

/// [`EsInterface`] of a module's words (its debug names kept).
fn es_interface(words: &[u32]) -> EsInterface {
    const OP_VARIABLE: u32 = 59;
    const BINDING: u32 = 33;
    // (Storage classes.)
    const UNIFORM_CONSTANT: u32 = 0;
    const INPUT: u32 = 1;
    const OUTPUT: u32 = 3;
    let mut locations = std::collections::BTreeMap::new();
    let mut bindings = std::collections::BTreeMap::new();
    let mut names = std::collections::BTreeMap::new();
    for (op, w) in instructions(words) {
        match op {
            OP_DECORATE if w.len() >= 3 && w[1] == LOCATION => {
                locations.insert(w[0], w[2]);
            }
            OP_DECORATE if w.len() >= 3 && w[1] == BINDING => {
                bindings.insert(w[0], w[2]);
            }
            OP_NAME if !w.is_empty() => {
                names.insert(w[0], literal(&w[1..]));
            }
            _ => {}
        }
    }
    let mut out = EsInterface::default();
    for (op, w) in instructions(words) {
        if op != OP_VARIABLE || w.len() < 3 {
            continue;
        }
        let (id, class) = (w[1], w[2]);
        match (class, locations.get(&id), bindings.get(&id), names.get(&id)) {
            (INPUT, Some(&l), ..) => out.inputs.push(l),
            (OUTPUT, Some(&l), ..) => out.outputs.push(l),
            (UNIFORM_CONSTANT, _, Some(&b), Some(name)) => out.textures.push((name.clone(), b)),
            _ => {}
        }
    }
    out.inputs.sort();
    out.outputs.sort();
    out.textures.sort();
    out
}

/// SPIRV-Cross' GLSL ES made what the backend binds ([`glsl_es`]): each texture renamed by its slot
/// (`kz_texture<slot>`, whole words only; one not found is an error), and `TEXTURE0_LEVELS` a uniform.
fn rebind_glsl(text: &str, textures: &[(String, u32)]) -> Result<String, String> {
    let mut s = text.replace("\r\n", "\n");
    for (name, binding) in textures {
        let slot = binding.checked_sub(1).ok_or_else(|| format!("GLSL: texture `{name}` at binding 0"))?;
        let (renamed, n) = replace_word(&s, name, &format!("kz_texture{slot}"));
        if n == 0 {
            return Err(format!("GLSL: texture `{name}` not found"));
        }
        s = renamed;
    }
    // texture0's levels: the constant, and those made from it, macros of the uniform.
    const LEVELS: &str = "TEXTURE0_LEVELS";
    if s.contains(&format!("const int {LEVELS} = ")) {
        let mut dynamic = vec![LEVELS.to_string()];
        let mut out = String::with_capacity(s.len() + 64);
        for line in s.split_inclusive('\n') {
            let declared = line.strip_prefix("const ").and_then(|rest| {
                let (_, rest) = rest.split_once(' ')?;
                let (name, value) = rest.split_once(" = ")?;
                Some((name.to_string(), value.trim_end().strip_suffix(';')?.to_string()))
            });
            match declared {
                Some((name, _)) if name == LEVELS => {
                    out.push_str("uniform highp int kz_texture0_levels;\n#define TEXTURE0_LEVELS kz_texture0_levels\n");
                }
                Some((name, value)) if dynamic.iter().any(|d| replace_word(&value, d, "").1 > 0) => {
                    out.push_str(&format!("#define {name} ({value})\n"));
                    dynamic.push(name);
                }
                _ => out.push_str(line),
            }
        }
        s = out;
    }
    Ok(s)
}

/// `text` with each whole word `word` (not part of a longer identifier) replaced by `by`, and how many were.
fn replace_word(text: &str, word: &str, by: &str) -> (String, usize) {
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::with_capacity(text.len());
    let mut n = 0;
    let mut at = 0;
    while let Some(found) = text[at..].find(word).map(|i| at + i) {
        let end = found + word.len();
        let whole =
            !text[..found].chars().next_back().is_some_and(ident) && !text[end..].chars().next().is_some_and(ident);
        out.push_str(&text[at..found]);
        if whole {
            out.push_str(by);
            n += 1;
        } else {
            out.push_str(word);
        }
        at = end;
    }
    out.push_str(&text[at..]);
    (out, n)
}

/// The magic number a SPIR-V module starts with.
const SPIRV_MAGIC: u32 = 0x0723_0203;

/// A SPIR-V module's words (Slang writes little-endian): its header and whole instructions, else why not.
fn spirv_words(bytes: &[u8]) -> Result<Vec<u32>, String> {
    let (chunks, rest) = bytes.as_chunks::<4>();
    let words: Vec<u32> = chunks.iter().map(|&b| u32::from_le_bytes(b)).collect();
    if !rest.is_empty() || words.len() < 5 || words[0] != SPIRV_MAGIC {
        return Err("SPIR-V: not a little-endian module".into());
    }
    let mut at = 5;
    while at < words.len() {
        let count = (words[at] >> 16) as usize;
        if count == 0 || at + count > words.len() {
            return Err(format!("SPIR-V: a broken instruction at word {at}"));
        }
        at += count;
    }
    Ok(words)
}

/// Each instruction of a module (its words after the header): (opcode, its operands).
fn instructions(words: &[u32]) -> impl Iterator<Item = (u32, &[u32])> {
    let mut at = 5;
    std::iter::from_fn(move || {
        let first = *words.get(at)?;
        let count = (first >> 16) as usize;
        let operands = &words[at + 1..at + count];
        at += count;
        Some((first & 0xffff, operands))
    })
}

/// A literal string operand (UTF-8, nul-terminated, in little-endian words).
fn literal(words: &[u32]) -> String {
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).take_while(|&b| b != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

// The opcodes read here (SPIR-V's spec, 3.52).
const OP_SOURCE_CONTINUED: u32 = 2;
const OP_SOURCE: u32 = 3;
const OP_SOURCE_EXTENSION: u32 = 4;
const OP_NAME: u32 = 5;
const OP_MEMBER_NAME: u32 = 6;
const OP_STRING: u32 = 7;
const OP_LINE: u32 = 8;
const OP_EXTENSION: u32 = 10;
const OP_EXT_INST_IMPORT: u32 = 11;
const OP_EXT_INST: u32 = 12;
const OP_DECORATE: u32 = 71;
const OP_MEMBER_DECORATE: u32 = 72;
const OP_NO_LINE: u32 = 317;
const OP_MODULE_PROCESSED: u32 = 330;
// Decorations: SpecId, Location, Offset.
const SPEC_ID: u32 = 1;
const LOCATION: u32 = 30;
const OFFSET: u32 = 35;

/// The module without its debug instructions: OpSource and what continues it, its extensions and strings, the
/// names, the lines, OpModuleProcessed; and NonSemantic extended instruction sets (debug info, as
/// NonSemantic.Shader.DebugInfo.100) with their instructions and SPV_KHR_non_semantic_info. Nothing else changes:
/// the ids and their bound stay (spirv-opt's --strip-debug and --strip-nonsemantic, without SPIRV-Tools' optimizer).
fn strip_debug(words: &[u32]) -> Vec<u32> {
    let non_semantic: BTreeSet<u32> = instructions(words)
        .filter(|&(op, w)| op == OP_EXT_INST_IMPORT && literal(&w[1..]).starts_with("NonSemantic."))
        .map(|(_, w)| w[0])
        .collect();
    let mut out = words[..5].to_vec();
    let mut at = 5;
    for (op, w) in instructions(words) {
        let whole = &words[at..at + 1 + w.len()];
        at += whole.len();
        let debug = matches!(
            op,
            OP_SOURCE_CONTINUED
                | OP_SOURCE
                | OP_SOURCE_EXTENSION
                | OP_NAME
                | OP_MEMBER_NAME
                | OP_STRING
                | OP_LINE
                | OP_NO_LINE
                | OP_MODULE_PROCESSED
        ) || (op == OP_EXT_INST_IMPORT && non_semantic.contains(&w[0]))
            || (op == OP_EXT_INST && non_semantic.contains(&w[2]))
            || (op == OP_EXTENSION && literal(w) == "SPV_KHR_non_semantic_info");
        if !debug {
            out.extend_from_slice(whole);
        }
    }
    out
}

/// What the module's names call its interface: the ids decorated with a location or a specialization id, the
/// structs whose members have offsets (and those members), as (id, name) and (struct, member, name), sorted.
fn interface_names(words: &[u32]) -> (Vec<(u32, String)>, Vec<(u32, u32, String)>) {
    let mut decorated = BTreeSet::new();
    let mut structs = BTreeSet::new();
    for (op, w) in instructions(words) {
        match op {
            OP_DECORATE if w.len() >= 2 && (w[1] == LOCATION || w[1] == SPEC_ID) => {
                decorated.insert(w[0]);
            }
            OP_MEMBER_DECORATE if w.len() >= 3 && w[2] == OFFSET => {
                decorated.insert(w[0]);
                structs.insert(w[0]);
            }
            _ => {}
        }
    }
    let mut names = Vec::new();
    let mut member_names = Vec::new();
    for (op, w) in instructions(words) {
        match op {
            OP_NAME if decorated.contains(&w[0]) => names.push((w[0], literal(&w[1..]))),
            OP_MEMBER_NAME if structs.contains(&w[0]) => member_names.push((w[0], w[1], literal(&w[2..]))),
            _ => {}
        }
    }
    names.sort();
    member_names.sort();
    (names, member_names)
}

/// WGSL bound as the WebGPU backend binds it (shaders.py's wgsl()): Slang leaves the uniforms (Vulkan's push
/// constants) without a binding and splits each combined sampler into its texture at the sampler's binding and its
/// sampler at the next, where the next texture is. The uniforms go to binding 0, texture slot i (binding i + 1 in
/// the source) to bindings 2i + 1 (the texture) and 2i + 2 (its sampler). And derivatives are taken in non-uniform
/// control flow, as every other target allows: WGSL's uniformity diagnostic for them is turned off. (`@interpolate`
/// is left out where WGSL refuses it: see below.)
fn rebind_wgsl(text: &str) -> Result<String, String> {
    const BINDING: &str = "@binding(";
    const GROUP: &str = ") @group(0) var ";
    // `@binding(N) @group(0) var IDENTIFIER` at each place it is, with what follows the identifier.
    fn declarations(text: &str) -> Vec<(usize, usize, u32, &str, &str)> {
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(at) = text[from..].find(BINDING).map(|i| from + i) {
            from = at + BINDING.len();
            let digits = text[from..].find(|c: char| !c.is_ascii_digit()).map_or(text.len(), |i| from + i);
            let Ok(binding) = text[from..digits].parse::<u32>() else { continue };
            let Some(rest) = text[digits..].strip_prefix(GROUP) else { continue };
            let start = digits + GROUP.len();
            let len = rest.find(|c: char| !word(c)).unwrap_or(rest.len());
            if len == 0 {
                continue;
            }
            out.push((at, start + len, binding, &rest[..len], &rest[len..]));
        }
        out
    }

    // Uniforms: binding 0. And `@interpolate` only on what is a stage's input or output (`@location`): Slang puts it
    // on the members of a fragment shader's own copy of its varyings too, which WGSL refuses (Chrome's Tint:
    // "'@interpolate' can only be used with '@location'"); there it says nothing.
    let mut s = String::with_capacity(text.len() + 64);
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let line = match trimmed.strip_prefix("@interpolate(").and_then(|rest| rest.split_once(')')) {
            Some((_, member)) if !member.contains("@location(") => {
                format!("{}{}", &line[..line.len() - trimmed.len()], member.trim_start())
            }
            _ => line.to_string(),
        };
        let line = line.as_str();
        match line.strip_prefix("var<uniform> ") {
            Some(rest) => {
                s.push_str("@binding(0) @group(0) var<uniform> ");
                s.push_str(rest);
            }
            None => s.push_str(line),
        }
    }
    // Each texture's slot (its binding less one), by the name before `_texture_<n>`.
    let mut slots: Vec<(String, u32)> = Vec::new();
    for (_, _, binding, ident, after) in declarations(&s) {
        if let Some(cut) = ident.rfind("_texture_")
            && cut > 0
            && ident[cut + "_texture_".len()..].chars().all(|c| c.is_ascii_digit())
            && ident.len() > cut + "_texture_".len()
            && after.starts_with(" : texture_2d<f32>;")
            && binding >= 1
        {
            slots.push((ident[..cut].to_string(), binding - 1));
        }
    }
    // Each texture and sampler rebound by its slot.
    let mut out = String::with_capacity(s.len() + 64);
    let mut copied = 0;
    for (at, end, _, ident, _) in declarations(&s) {
        let cut = ["_texture_", "_sampler_"].iter().filter_map(|k| ident.rfind(k).map(|i| (i, *k))).max();
        let Some((cut, kind)) = cut.filter(|&(i, _)| i > 0) else { continue };
        let name = &ident[..cut];
        let slot = slots
            .iter()
            .find(|(n, _)| n == name)
            .map(|&(_, slot)| slot)
            .ok_or_else(|| format!("WGSL: no texture for `{ident}`"))?;
        let binding = 2 * slot + if kind == "_texture_" { 1 } else { 2 };
        out.push_str(&s[copied..at]);
        out.push_str(&format!("{BINDING}{binding}{GROUP}{ident}"));
        copied = end;
    }
    out.push_str(&s[copied..]);
    Ok(format!("diagnostic(off, derivative_uniformity);\n{out}"))
}

/// A Slang file's specialization constants: (id, name, default) of each `[vk::constant_id(id)] const int NAME = v;`.
fn constants(text: &str) -> Vec<(u32, String, String)> {
    const MARK: &str = "[vk::constant_id(";
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix(MARK) else { continue };
        let Some((id, rest)) = rest.split_once(")]") else { continue };
        let Some(rest) = rest.trim_start().strip_prefix("const int ") else { continue };
        let Some((name, rest)) = rest.split_once('=') else { continue };
        let Some((value, _)) = rest.split_once(';') else { continue };
        if let Ok(id) = id.trim().parse() {
            out.push((id, name.trim().to_string(), value.trim().to_string()));
        }
    }
    out
}

/// A Slang file's textures: (name, binding) of each `[[vk::binding(binding, 0)]] Sampler2D name;`.
fn bindings(text: &str) -> Vec<(String, u32)> {
    const MARK: &str = "[[vk::binding(";
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix(MARK) else { continue };
        let Some((binding, rest)) = rest.split_once(',') else { continue };
        let Some(rest) = rest.split_once(")]]").map(|(_, r)| r.trim_start()) else { continue };
        let Some(rest) = rest.strip_prefix("Sampler2D ") else { continue };
        let Some((name, _)) = rest.split_once(';') else { continue };
        if let Ok(binding) = binding.trim().parse() {
            out.push((name.trim().to_string(), binding));
        }
    }
    out
}

/// The HLSL Slang writes made what the Direct3D 11 backend compiles (with D3DCompile, at run time):
/// - the specialization constants (Slang's `globalParams` constant buffer: HLSL has none) are macros,
///   `KOMPOZ_CONSTANT_<id>`, their defaults the Slang source's: a pipeline's values are given as D3DCompile's macros;
/// - the uniforms (Vulkan's push constants) are constant buffer 0 in every stage;
/// - a combined sampler's `Load` and `GetDimensions` take no sampler (Slang passes it as the first argument, which
///   no HLSL compiler takes);
/// - array sizes and indices `[int(N)]` are `[N]` (what every HLSL compiler takes as a constant);
/// - a vertex shader's inputs' semantics are `KZ<location>` (the input layout binds attribute `location` there);
/// - each texture and its sampler are at register `binding - 1` (the slot), checked.
fn rewrite_hlsl(
    text: &str,
    stage: &str,
    entry: &str,
    constants: &[(u32, String, String)],
    bindings: &[(String, u32)],
) -> Result<String, String> {
    let mut s = text.replace("\r\n", "\n");
    // The constants.
    if let Some(start) = s.find("struct GlobalParams_0\n{") {
        let cbuffer = s[start..].find("cbuffer globalParams_0 : register(b").map(|i| start + i);
        let end = cbuffer.and_then(|c| s[c..].find("}\n").map(|i| c + i + 2));
        let Some(end) = end else { return Err("HLSL: globalParams_0 isn't as Slang writes it".into()) };
        s.replace_range(start..end, "");
    }
    for (id, name, _) in constants {
        s = s.replace(&format!("globalParams_0.{name}_0"), &format!("KOMPOZ_CONSTANT_{id}"));
    }
    if s.contains("globalParams_0") {
        return Err("HLSL: a specialization constant left in globalParams_0".into());
    }
    let mut head = String::new();
    for (id, _, value) in constants.iter().filter(|(id, ..)| s.contains(&format!("KOMPOZ_CONSTANT_{id}"))) {
        head.push_str(&format!("#ifndef KOMPOZ_CONSTANT_{id}\n#define KOMPOZ_CONSTANT_{id} int({value})\n#endif\n"));
    }
    // The uniforms at b0.
    if let Some(at) = s.find("cbuffer uniforms_0 : register(b") {
        let digits = at + "cbuffer uniforms_0 : register(b".len();
        let end = s[digits..].find(')').map(|i| digits + i).ok_or("HLSL: a broken register")?;
        s.replace_range(digits..end, "0");
    }
    // A combined sampler's Load and GetDimensions without the sampler.
    for call in [".Load(", ".GetDimensions("] {
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(at) = rest.find(call) {
            let after = &rest[at + call.len()..];
            out.push_str(&rest[..at + call.len()]);
            let len = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(after.len());
            let ident = &after[..len];
            let sampler = ident
                .rfind("_sampler_")
                .is_some_and(|i| i > 0 && ident.len() > i + 9 && ident[i + 9..].chars().all(|c| c.is_ascii_digit()));
            rest = if sampler && after[len..].starts_with(", ") { &after[len + 2..] } else { after };
        }
        out.push_str(rest);
        s = out;
    }
    // `[int(N)]` as `[N]`.
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(at) = rest.find("[int(") {
        let after = &rest[at + 5..];
        let len = after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len());
        if len > 0 && after[len..].starts_with(")]") {
            out.push_str(&rest[..at]);
            out.push('[');
            out.push_str(&after[..len]);
            out.push(']');
            rest = &after[len + 2..];
        } else {
            out.push_str(&rest[..at + 5]);
            rest = after;
        }
    }
    out.push_str(rest);
    s = out;
    // A vertex shader's inputs at KZ<location> (their declaration order: Slang's locations).
    if stage == "vertex" {
        let signature = format!(" {entry}(");
        let at = s.find(&signature).ok_or("HLSL: no entry point")?;
        let params = &s[at + signature.len()..];
        let ty = params.split_whitespace().next().unwrap_or("").to_string();
        let header = format!("struct {ty}\n{{\n");
        if let Some(start) = s.find(&header) {
            let body = start + header.len();
            let end = s[body..].find("};").map(|i| body + i).ok_or("HLSL: a struct not closed")?;
            let mut location = 0;
            let members: Vec<String> = s[body..end]
                .split_inclusive('\n')
                .map(|line| match line.rsplit_once(" : ") {
                    Some((decl, semantic)) if !semantic.trim_start().starts_with("SV_") => {
                        let made = format!("{decl} : KZ{location};\n");
                        location += 1;
                        made
                    }
                    _ => line.to_string(),
                })
                .collect();
            s.replace_range(body..end, &members.concat());
        }
    }
    // Each texture and its sampler at its slot.
    for (name, binding) in bindings {
        for (kind, register) in [("Texture2D<float4 > ", 't'), ("SamplerState ", 's')] {
            let suffix = if register == 't' { "texture" } else { "sampler" };
            let decl = format!("{kind}{name}_{suffix}_0 : register({register}");
            if let Some(at) = s.find(&decl) {
                let digits = &s[at + decl.len()..];
                let n: String = digits.chars().take_while(char::is_ascii_digit).collect();
                if n.parse::<u32>().ok() != Some(binding - 1) {
                    return Err(format!("HLSL: {name} at {register}{n}, not {}", binding - 1));
                }
            }
        }
    }
    Ok(format!("// Rewritten for Direct3D 11 by `cargo xtask shaders` (see its rewrite_hlsl).\n{head}{s}"))
}

/// Each form of an entry point's code in the generated `mod.rs`: its `ShaderSource` field, how it's included, its
/// file's extension, what it is where it isn't included, and the targets whose backends read it: Vulkan's SPIR-V
/// wherever there is Vulkan, Metal's MSL on Apple's systems, WebGPU's WGSL on the web, Direct3D 11's HLSL on Windows,
/// (stage 20) OpenGL ES 3's GLSL ES on Linux, Android and the web. A form is included only there (and in the crate's
/// own tests, which check them all): elsewhere it is empty, so a crate's build reads and keeps no other form. The
/// fields themselves are under no cfg, so a library's generated module builds a `ShaderSource` as kompoz-gpu's does;
/// `ShaderSource::code()` makes a device's code of the target's forms (GLSL ES only with kompoz-gpu's `gles` feature:
/// kompoz-gpu's own module includes it only then, [`GLES_FEATURE`]).
const FORMS: [(&str, &str, &str, &str, &str); 5] = [
    ("spirv", "include_bytes", "spv", "&[]", "not(any(target_family = \"wasm\", target_vendor = \"apple\"))"),
    ("msl", "include_str", "metal", "\"\"", "target_vendor = \"apple\""),
    ("wgsl", "include_str", "wgsl", "\"\"", "target_family = \"wasm\""),
    ("hlsl", "include_str", "hlsl", "\"\"", "windows"),
    (
        "glsl",
        "include_str",
        "glsl",
        "\"\"",
        "any(target_os = \"linux\", target_os = \"android\", target_family = \"wasm\")",
    ),
];

/// kompoz-gpu's `gles` feature, which its own module's GLSL ES is under too (a library's can't name another crate's
/// feature: its GLSL ES is in its build on those targets, and `code()` leaves it out of a binary without `gles`).
const GLES_FEATURE: &str = "feature = \"gles\"";

/// What a crate's shaders all compiled to in eight bytes: their versions folded (FNV-1a's step, in the shaders'
/// order).
fn crate_version(versions: impl IntoIterator<Item = u64>) -> u64 {
    let mut out = 0xcbf2_9ce4_8422_2325_u64;
    for v in versions {
        out = (out ^ v).wrapping_mul(0x0000_0100_0000_01b3);
    }
    out
}

/// A crate's generated `mod.rs` (`shown`: its directory; `source_path`: the module that has `ShaderSource` and
/// `InterfaceNames`): each entry point's code (a `ShaderSource` of the files: [`FORMS`]) and what its SPIR-V's
/// stripped debug names called its interface (for the crate's tests), each shader's version, every entry point, and
/// the crate's version.
fn module(shown: &str, source_path: &str, shaders: &[(String, Vec<Compiled>, u64)]) -> String {
    let mut s = format!(
        "// Generated by `cargo xtask shaders` from {shown}/shaders/*.slang: don't edit, run it.\n\
         \n\
         use {source_path}::ShaderSource;\n\
         #[cfg(test)]\n\
         use {source_path}::InterfaceNames;\n",
    );
    let mut all = Vec::new();
    for (stem, compiled, version) in shaders {
        for c in compiled {
            let name = format!("{}_{}", stem.to_uppercase(), screaming(&c.entry));
            let file = format!("{stem}-{}", c.entry);
            s.push_str(&format!(
                "\n/// {stem}.slang's {stage} entry point `{entry}`.\n\
                 pub const {name}: ShaderSource = ShaderSource {{\n",
                stage = c.stage,
                entry = c.entry,
            ));
            for (field, include, extension, empty, targets) in FORMS {
                let targets = if field == "glsl" && source_path.starts_with("crate::") {
                    format!("all({GLES_FEATURE}, {targets})")
                } else {
                    targets.to_string()
                };
                let ty = if field == "spirv" { "&[u8]" } else { "&str" };
                s.push_str(&format!(
                    "    {field}: {{\n        #[cfg(any(test, {targets}))]\n        let code: {ty} = \
                     {include}!(\"{file}.{extension}\");\n        #[cfg(not(any(test, {targets})))]\n        let code: \
                     {ty} = {empty};\n        code\n    }},\n"
                ));
            }
            s.push_str(&format!("    entry: \"{}\",\n}};\n", c.entry));
            s.push_str(&format!(
                "\n/// What {stem}.slang's `{entry}` called its interface in the SPIR-V's debug names (stripped from it).\n\
                 #[cfg(test)]\n\
                 pub const {name}_NAMES: InterfaceNames = InterfaceNames {{\n    names: &[\n",
                entry = c.entry,
            ));
            for (id, n) in &c.names {
                s.push_str(&format!("        ({id}, {n:?}),\n"));
            }
            s.push_str("    ],\n    members: &[\n");
            for (id, member, n) in &c.member_names {
                s.push_str(&format!("        ({id}, {member}, {n:?}),\n"));
            }
            s.push_str("    ],\n};\n");
            all.push(name);
        }
        s.push_str(&format!(
            "\n/// What {stem}.slang's entry points all compiled to, in eight bytes (the first of the SHA-256 of their \
             SPIR-V,\n/// MSL, WGSL, HLSL and GLSL ES, little-endian): pipelines made from other code (an older build's, kept in a \
             cache) aren't these.\n\
             pub const {}_VERSION: u64 = 0x{version:016x};\n",
            stem.to_uppercase()
        ));
    }
    s.push_str(&format!(
        "\n/// Every entry point above (what the crate's tests check each form of).\n\
         pub const ENTRY_POINTS: [ShaderSource; {}] = [{}];\n",
        all.len(),
        all.join(", ")
    ));
    s.push_str(&format!(
        "\n/// All the shaders above in eight bytes (their versions folded): pipelines made from other code aren't these.\n\
         pub const VERSION: u64 = 0x{:016x};\n",
        crate_version(shaders.iter().map(|(_, _, v)| *v))
    ));
    s
}

/// `vsMesh` as `VS_MESH`.
fn screaming(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{
        bindings, constants, entry_points, interface_names, rebind_glsl, rebind_wgsl, replace_word, rewrite_hlsl,
        screaming, spirv_words, strip_debug,
    };

    #[test]
    fn glsl_es_is_bound_as_the_gles_backend_binds_it() {
        assert_eq!(
            replace_word("table tables _table table_ (table)", "table", "x"),
            ("x tables _table table_ (x)".into(), 2)
        );
        let text = "#version 300 es\n\
                    const int FLAGS = SPIRV_CROSS_CONSTANT_ID_5;\n\
                    #ifndef SPIRV_CROSS_CONSTANT_ID_15\n#define SPIRV_CROSS_CONSTANT_ID_15 1\n#endif\n\
                    const int TEXTURE0_LEVELS = SPIRV_CROSS_CONSTANT_ID_15;\n\
                    const uint _12 = (uint(TEXTURE0_LEVELS) + 0u);\n\
                    const int _13 = (int(_12) - 1);\n\
                    const bool _14 = (FLAGS != 0);\n\
                    uniform highp sampler2D table;\n\
                    uniform highp sampler2D source;\n\
                    void main() { texture(table, vec2(0)); texture(source, vec2(float(_13))); }\n";
        let out = rebind_glsl(text, &[("source".into(), 2), ("table".into(), 1)]).unwrap();
        assert!(out.contains("uniform highp sampler2D kz_texture0;\nuniform highp sampler2D kz_texture1;\n"), "{out}");
        assert!(out.contains("texture(kz_texture0, vec2(0)); texture(kz_texture1, vec2(float(_13)))"), "{out}");
        assert!(out.contains("uniform highp int kz_texture0_levels;\n#define TEXTURE0_LEVELS kz_texture0_levels\n"));
        assert!(out.contains("#define _12 ((uint(TEXTURE0_LEVELS) + 0u))\n#define _13 ((int(_12) - 1))\n"), "{out}");
        assert!(out.contains("const int FLAGS = SPIRV_CROSS_CONSTANT_ID_5;\n") && out.contains("const bool _14 ="));
        // A texture the GLSL doesn't name, or one at binding 0 (the uniforms'): an error.
        assert!(rebind_glsl(text, &[("missing".into(), 1)]).is_err());
        assert!(rebind_glsl(text, &[("table".into(), 0)]).is_err());
    }

    #[test]
    fn hlsl_is_rewritten_as_the_d3d11_backend_compiles_it() {
        let slang = "[vk::constant_id(0)] const int KINDS = 0x7ff;  // what\n\
                     [vk::constant_id(4)] const int HOW = -1;\n\
                     [[vk::binding(1, 0)]] Sampler2D table;\n";
        let consts = constants(slang);
        assert_eq!(consts, [(0, "KINDS".into(), "0x7ff".into()), (4, "HOW".into(), "-1".into())]);
        assert_eq!(bindings(slang), [("table".to_string(), 1)]);
        let hlsl = "cbuffer uniforms_0 : register(b1)\n{\n    U_0 uniforms_0;\n}\n\
                    Texture2D<float4 > table_texture_0 : register(t0);\n\
                    SamplerState table_sampler_0 : register(s0);\n\
                    struct GlobalParams_0\n{\n    int KINDS_0;\n    int HOW_0;\n};\n\n\
                    cbuffer globalParams_0 : register(b0)\n{\n    GlobalParams_0 globalParams_0;\n}\n\
                    struct Instance_0\n{\n    float4 rect_0 : RECT;\n    float4 color_0 : COLOR;\n};\n\
                    float4 f(int2 at) { float4 a[int(5)]; uint w; uint h;\n\
                    table_texture_0.GetDimensions(table_sampler_0, w, h);\n\
                    return table_texture_0.Load(table_sampler_0, int3(at, int(0))) * globalParams_0.KINDS_0 * a[int(2)]; }\n\
                    V_0 vs(Instance_0 instance_0, uint vertex_0 : SV_VertexID) {}\n";
        let out = rewrite_hlsl(hlsl, "vertex", "vs", &consts, &bindings(slang)).unwrap();
        assert!(out.contains("#ifndef KOMPOZ_CONSTANT_0\n#define KOMPOZ_CONSTANT_0 int(0x7ff)\n#endif\n"));
        assert!(!out.contains("KOMPOZ_CONSTANT_4") && !out.contains("globalParams"), "{out}");
        assert!(out.contains("cbuffer uniforms_0 : register(b0)"));
        assert!(out.contains("table_texture_0.GetDimensions(w, h);"));
        assert!(out.contains("table_texture_0.Load(int3(at, int(0))) * KOMPOZ_CONSTANT_0 * a[2]"));
        assert!(out.contains("float4 a[5];"));
        assert!(out.contains("float4 rect_0 : KZ0;\n    float4 color_0 : KZ1;\n"));
        // A texture at another register than its slot: an error.
        let wrong = hlsl.replace("register(t0)", "register(t3)");
        assert!(rewrite_hlsl(&wrong, "vertex", "vs", &consts, &bindings(slang)).is_err());
    }

    /// A literal string's words (nul-terminated, padded).
    fn string(s: &str) -> Vec<u32> {
        let mut bytes = s.as_bytes().to_vec();
        bytes.resize(bytes.len() / 4 * 4 + 4, 0);
        bytes.as_chunks::<4>().0.iter().map(|&b| u32::from_le_bytes(b)).collect()
    }

    /// An instruction: its opcode and operands.
    fn op(code: u32, operands: &[u32]) -> Vec<u32> {
        let mut words = vec![((operands.len() as u32 + 1) << 16) | code];
        words.extend_from_slice(operands);
        words
    }

    #[test]
    fn debug_instructions_are_stripped_and_the_interface_names_kept() {
        let header = [0x0723_0203, 0x0001_0300, 0, 40, 0];
        let capability = op(17, &[1]); // OpCapability Shader
        let extension = op(10, &string("SPV_KHR_non_semantic_info"));
        let glsl = op(11, &[[30].as_slice(), &string("GLSL.std.450")].concat());
        let debug = op(11, &[[31].as_slice(), &string("NonSemantic.Shader.DebugInfo.100")].concat());
        let source = op(3, &[11, 1]); // OpSource Slang 1
        let file = op(7, &[[32].as_slice(), &string("path.slang")].concat());
        let names = [
            op(5, &[[5].as_slice(), &string("instance.edge")].concat()),
            op(5, &[[6].as_slice(), &string("Uniforms_std430")].concat()),
            op(5, &[[7].as_slice(), &string("local")].concat()),
            op(6, &[[6, 0].as_slice(), &string("toClip")].concat()),
        ];
        let processed = op(330, &string("an optimizer"));
        let location = op(71, &[5, 30, 0]);
        let offset = op(72, &[6, 0, 35, 0]);
        let inst = op(12, &[2, 33, 30, 4, 9]); // a GLSL.std.450 call: kept
        let debug_inst = op(12, &[2, 34, 31, 1]); // a DebugInfo instruction: stripped
        let line = op(8, &[32, 3, 1]);
        let no_line = op(317, &[]);
        let module: Vec<u32> = [
            header.to_vec(),
            capability.clone(),
            extension,
            glsl.clone(),
            debug,
            source,
            file,
            names.concat(),
            processed,
            location.clone(),
            offset.clone(),
            debug_inst,
            line,
            inst.clone(),
            no_line,
        ]
        .concat();
        let bytes: Vec<u8> = module.iter().flat_map(|w| w.to_le_bytes()).collect();
        let words = spirv_words(&bytes).unwrap();
        assert_eq!(words, module);
        // Only what isn't debug information, in its order, the header (and its id bound) as it was.
        assert_eq!(strip_debug(&words), [header.to_vec(), capability, glsl, location, offset, inst].concat());
        // The names of what has a location, of the block with offsets and of its members; `local` isn't one.
        let (names, members) = interface_names(&words);
        assert_eq!(names, [(5, "instance.edge".to_string()), (6, "Uniforms_std430".to_string())]);
        assert_eq!(members, [(6, 0, "toClip".to_string())]);
        // A module that isn't one, or is cut in an instruction: an error.
        assert!(spirv_words(&bytes[..bytes.len() - 8]).is_err() && spirv_words(&bytes[..bytes.len() - 2]).is_err());
        assert!(spirv_words(&[0; 20]).is_err());
    }

    #[test]
    fn every_crate_with_shaders_is_the_shaders_jobs() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let crates = super::shader_crates(root, &[]).unwrap();
        let names: Vec<&str> = crates.iter().map(|c| c.name.as_str()).collect();
        // (CI's shaders job runs when one of them changes: affected.rs' table)
        assert_eq!(names, crate::affected::SHADER_CRATES);
        assert_eq!(crates[1].shown, "crates/libs/kompoz-video");
        // One named, by its package or its directory.
        let named = super::shader_crates(root, &["kompoz-video"]).unwrap();
        assert_eq!(named.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["kompoz-video"]);
        let dir = root.join("crates/libs/kompoz-video");
        let by_dir = super::shader_crates(root, &[dir.to_str().unwrap()]).unwrap();
        assert_eq!(by_dir[0].name, "kompoz-video");
        assert!(super::shader_crates(root, &["kompoz-ui"]).is_err());
    }

    #[test]
    fn entry_points_are_shaders_pys() {
        let text = "[shader(\"vertex\")]\nVaryings vs(Instance instance, uint vertex : VERTEX_ID) {\n}\n\
                    [shader(\"fragment\")]\n[vk::something(1)] float4 fs(Varyings v) : SV_Target {}\n\
                    [shader(\"vertex\")] Varyings vsMesh (Instance i) {}\n\
                    // [shader(\"vertex\")] not one: (\n";
        assert_eq!(
            entry_points(text),
            [("vertex", "vs"), ("fragment", "fs"), ("vertex", "vsMesh")]
                .map(|(s, e)| (s.to_string(), e.to_string()))
                .to_vec()
        );
        assert_eq!(screaming("vsMesh"), "VS_MESH");
        assert_eq!(screaming("fs"), "FS");
    }

    #[test]
    fn wgsl_is_bound_as_webgpu_binds_it() {
        let text = "var<uniform> uniforms_0 : U;\n\
                    @binding(2) @group(0) var table_texture_0 : texture_2d<f32>;\n\
                    @binding(3) @group(0) var table_sampler_0 : sampler;\n\
                    @binding(1) @group(0) var source_texture_0 : texture_2d<f32>;\n\
                    @binding(2) @group(0) var source_sampler_0 : sampler;\n\
                    fn f() { var<uniform> x; }\n";
        assert_eq!(
            rebind_wgsl(text).unwrap(),
            "diagnostic(off, derivative_uniformity);\n\
             @binding(0) @group(0) var<uniform> uniforms_0 : U;\n\
             @binding(3) @group(0) var table_texture_0 : texture_2d<f32>;\n\
             @binding(4) @group(0) var table_sampler_0 : sampler;\n\
             @binding(1) @group(0) var source_texture_0 : texture_2d<f32>;\n\
             @binding(2) @group(0) var source_sampler_0 : sampler;\n\
             fn f() { var<uniform> x; }\n"
        );
        // `@interpolate` kept where it is an output's (or an input's), left out on a struct's own member.
        assert_eq!(
            rebind_wgsl(
                "struct V\n{\n    @interpolate(flat) @location(4) a : f32,\n    @interpolate(flat)  b : f32,\n};\n"
            )
            .unwrap(),
            "diagnostic(off, derivative_uniformity);\n\
             struct V\n{\n    @interpolate(flat) @location(4) a : f32,\n    b : f32,\n};\n"
        );
        // A sampler without its texture: an error (shaders.py's KeyError).
        assert!(rebind_wgsl("@binding(2) @group(0) var lone_sampler_0 : sampler;\n").is_err());
    }
}
