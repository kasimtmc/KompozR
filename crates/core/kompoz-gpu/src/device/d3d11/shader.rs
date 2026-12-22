//! Shaders: the HLSL `cargo xtask shaders` writes (and the tests' own) compiled at run time by Microsoft's compiler,
//! `D3DCompile` of `d3dcompiler_47.dll` (a part of Windows since 8.1, loaded when the first shader is compiled: a
//! program that never makes a Direct3D 11 device doesn't load it), shader model 5.0. A pipeline's specialization
//! constants are the macros `KOMPOZ_CONSTANT_<id>` (Direct3D 11 has no specialization: each variant is its own
//! bytecode). What was compiled is kept, by its source, entry, profile and constants, in the pipeline cache's file,
//! for KompozR's version, the compiler's build and the flags it was compiled with (the device's
//! `shader_cache` module: its data, keys and what makes it stale): a later run compiles nothing it compiled before.
//!
//! `KOMPOZ_GPU_TRACE=1` logs what the cache held when the device was made, each entry point taken from it (a hit) or
//! compiled (a miss, with the time it took), and what was compiled each time the cache is written: a Windows cold
//! start's compiling, measured (its first run's misses against its second run's hits).
//!
//! Why at run time: fxc, the only compiler of DXBC (Direct3D 11's bytecode), is Windows' own (no build machine of
//! KompozR's need be Windows), DXC makes DXIL (Direct3D 12's) only, and the constants' variants are many (each
//! pipeline's are the renderer's choice as it draws).

use crate::device::shader_cache::{self, Kept};
use crate::device::{log, read_pipeline_cache, write_pipeline_cache};
use std::collections::HashMap;
use std::ffi::{CString, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use windows::Win32::Graphics::Direct3D::{D3D_SHADER_MACRO, ID3DBlob};
use windows::core::{HRESULT, PCSTR};

/// `D3DCompile`'s signature.
type D3DCompileFn = unsafe extern "system" fn(
    *const c_void,
    usize,
    PCSTR,
    *const D3D_SHADER_MACRO,
    *mut c_void,
    PCSTR,
    PCSTR,
    u32,
    u32,
    *mut Option<ID3DBlob>,
    *mut Option<ID3DBlob>,
) -> HRESULT;

/// The compiler's library, loaded for good, its entry point and its build (none if its headers couldn't be read:
/// nothing it compiles is kept then).
struct Compiler {
    _library: libloading::os::windows::Library,
    compile: D3DCompileFn,
    identity: Option<u64>,
}

/// The compiler, loaded once (none if the system has none: no Direct3D 11 device then).
fn compiler() -> Option<&'static Compiler> {
    static COMPILER: OnceLock<Option<Compiler>> = OnceLock::new();
    COMPILER
        .get_or_init(|| {
            // SAFETY: loads the system's shader compiler (System32's: a plain name is looked up there after the
            // program's directory, as Windows' own components load it), a library made to be loaded by programs;
            // the symbol is its documented D3DCompile, of the type above; the library stays loaded for good.
            unsafe {
                let library = match libloading::os::windows::Library::new("d3dcompiler_47.dll") {
                    Ok(library) => library,
                    Err(e) => {
                        log(&format!("kompoz: Direct3D 11: no shader compiler (d3dcompiler_47.dll: {e})"));
                        return None;
                    }
                };
                let compile: D3DCompileFn = *library.get::<D3DCompileFn>(b"D3DCompile\0").ok()?;
                // A loaded library's handle is its image's address, its headers in its first page (mapped, read-only):
                // the bytes its build is told by.
                let base = library.into_raw();
                let library = libloading::os::windows::Library::from_raw(base);
                let identity = shader_cache::image_identity(std::slice::from_raw_parts(base as *const u8, 4096));
                Some(Compiler { _library: library, compile, identity })
            }
        })
        .as_ref()
}

/// Whether the system has the shader compiler (else no Direct3D 11 device can draw).
pub(super) fn has_compiler() -> bool {
    compiler().is_some()
}

/// D3DCompile's D3DCOMPILE_SKIP_OPTIMIZATION.
const D3DCOMPILE_SKIP_OPTIMIZATION: u32 = 1 << 2;

/// The flags shaders are compiled with: the bytecode unoptimized (the driver optimizes it as it makes its own code).
/// Optimized at any level, its branches drew wrongly on AMD's driver (an RX 6600: the whole shader's rects, a skewed
/// rounded rect's edge, a kept frame redrawn by part of a pixel, off by up to 255), as they don't on Vulkan there or
/// on WARP and wined3d; unoptimized, or with its branches flattened, the goldens pass as on Vulkan. Flattening would
/// run every kind's code for every pixel; this keeps the branches (and compiles faster).
const fn compile_flags() -> u32 {
    D3DCOMPILE_SKIP_OPTIMIZATION
}

/// The bytecode compiled, by key, and the file it is kept in.
pub(super) struct ShaderCache {
    file: Option<PathBuf>,
    /// What else made the bytecode (KompozR's version, the compiler's build, the flags): [`shader_cache::context`].
    context: u64,
    compiled: Mutex<HashMap<u64, Vec<u8>>>,
    /// Something was compiled since it was last written (or what was read was stale or not whole).
    changed: AtomicBool,
    /// `KOMPOZ_GPU_TRACE`: hits and misses logged.
    trace: bool,
    /// Since it was last written: entry points taken from it, compiled, and the microseconds compiling took.
    hits: AtomicU64,
    misses: AtomicU64,
    compiling: AtomicU64,
}

impl ShaderCache {
    /// The bytecode kept in `file` for this KompozR, compiler and flags (none: nothing kept between runs; nor where
    /// the compiler's build is unknown).
    pub fn open(file: Option<PathBuf>) -> ShaderCache {
        let trace = kompoz_runtime::environment::var("KOMPOZ_GPU_TRACE").is_some_and(|v| !v.is_empty() && v != "0");
        let identity = compiler().and_then(|c| c.identity);
        let file = file.filter(|_| identity.is_some());
        let context = shader_cache::context(env!("CARGO_PKG_VERSION"), identity.unwrap_or(0), compile_flags());
        let (compiled, kept) = match &file {
            Some(file) => shader_cache::decode(&read_pipeline_cache(file), context),
            None => (HashMap::new(), Kept::Nothing),
        };
        if trace {
            let held = match kept {
                _ if file.is_none() => "no file (none given, or the compiler's build unknown)".to_string(),
                Kept::Nothing => "nothing".to_string(),
                Kept::Stale => "another KompozR's or compiler's bytecode (dropped)".to_string(),
                Kept::Entries { taken, dropped } => format!("{taken} entry points' bytecode ({dropped} not whole)"),
            };
            log(&format!("kompoz: Direct3D 11: the shader cache holds {held}"));
        }
        // (A file stale or not whole is written again, with this run's alone.)
        let changed = matches!(kept, Kept::Stale | Kept::Entries { dropped: 1.., .. });
        ShaderCache {
            file,
            context,
            compiled: Mutex::new(compiled),
            changed: AtomicBool::new(changed),
            trace,
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            compiling: AtomicU64::new(0),
        }
    }

    /// `hlsl`'s `entry` compiled for `profile` ("vs_5_0", "ps_5_0") with `constants` (KOMPOZ_CONSTANT_0, 1, …): kept,
    /// or compiled now; none (logged) if it doesn't compile.
    pub fn compile(&self, hlsl: &str, entry: &str, profile: &str, constants: &[i32]) -> Option<Vec<u8>> {
        let key = shader_cache::key(hlsl, entry, profile, constants);
        if let Some(code) = self.compiled.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            self.hits.fetch_add(1, Ordering::Relaxed);
            if self.trace {
                log(&format!("kompoz: Direct3D 11: {entry} ({profile}, {constants:?}) from the shader cache"));
            }
            return Some(code.clone());
        }
        let start = Instant::now();
        let code = compile(hlsl, entry, profile, constants)?;
        let took = start.elapsed();
        self.misses.fetch_add(1, Ordering::Relaxed);
        self.compiling.fetch_add(took.as_micros() as u64, Ordering::Relaxed);
        if self.trace {
            let what = format!("{entry} ({profile}, {constants:?})");
            log(&format!("kompoz: Direct3D 11: {what} compiled in {took:.1?} (not in the shader cache)"));
        }
        self.compiled.lock().unwrap_or_else(|e| e.into_inner()).insert(key, code.clone());
        self.changed.store(true, Ordering::Relaxed);
        Some(code)
    }

    /// What was compiled into its file, if anything was since it was last written.
    /// (Called at each frame's end: traced, what was taken and compiled for it.)
    pub fn keep(&self) {
        if self.trace {
            let (hits, misses) = (self.hits.swap(0, Ordering::Relaxed), self.misses.swap(0, Ordering::Relaxed));
            let ms = self.compiling.swap(0, Ordering::Relaxed) as f64 / 1000.0;
            if hits + misses > 0 {
                log(&format!(
                    "kompoz: Direct3D 11: the shader cache: {hits} hits, {misses} misses compiled in {ms:.1} ms"
                ));
            }
        }
        if !self.changed.swap(false, Ordering::Relaxed) {
            return;
        }
        let Some(file) = &self.file else { return };
        let data = shader_cache::encode(self.context, &self.compiled.lock().unwrap_or_else(|e| e.into_inner()));
        write_pipeline_cache(file, &data);
    }
}

/// The bytes of a blob.
fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: a blob's buffer is its size's bytes, alive as long as the blob is.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()) }
}

/// `hlsl`'s `entry` compiled by D3DCompile.
fn compile(hlsl: &str, entry: &str, profile: &str, constants: &[i32]) -> Option<Vec<u8>> {
    let compiler = compiler()?;
    let names: Vec<CString> =
        (0..constants.len()).map(|i| CString::new(format!("KOMPOZ_CONSTANT_{i}")).expect("no nul")).collect();
    let values: Vec<CString> = constants.iter().map(|c| CString::new(format!("int({c})")).expect("no nul")).collect();
    let mut macros: Vec<D3D_SHADER_MACRO> = names
        .iter()
        .zip(&values)
        .map(|(n, v)| D3D_SHADER_MACRO { Name: PCSTR(n.as_ptr().cast()), Definition: PCSTR(v.as_ptr().cast()) })
        .collect();
    macros.push(D3D_SHADER_MACRO { Name: PCSTR::null(), Definition: PCSTR::null() });
    let entry_c = CString::new(entry).ok()?;
    let profile_c = CString::new(profile).ok()?;
    let name = CString::new(format!("kompoz-{entry}.hlsl")).ok()?;
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: the source is `hlsl.len()` bytes; the macros end with a null pair, their strings alive for the call; no
    // include handler (the shaders include nothing); the entry and profile nul-terminated; the blobs written are
    // ours to release.
    let result = unsafe {
        (compiler.compile)(
            hlsl.as_ptr().cast(),
            hlsl.len(),
            PCSTR(name.as_ptr().cast()),
            macros.as_ptr(),
            std::ptr::null_mut(),
            PCSTR(entry_c.as_ptr().cast()),
            PCSTR(profile_c.as_ptr().cast()),
            compile_flags(),
            0,
            &mut code,
            &mut errors,
        )
    };
    match code.filter(|_| result.is_ok()) {
        Some(code) => Some(blob_bytes(&code).to_vec()),
        None => {
            let why = errors.as_ref().map(|e| String::from_utf8_lossy(blob_bytes(e)).into_owned()).unwrap_or_default();
            log(&format!("kompoz: Direct3D 11: {entry} ({profile}) didn't compile ({:#x}): {why}", result.0));
            None
        }
    }
}
