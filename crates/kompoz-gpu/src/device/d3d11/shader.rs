//! Shaders: the HLSL `cargo xtask shaders` writes (and the tests' own) compiled at run time by Microsoft's compiler,
//! `D3DCompile` of `d3dcompiler_47.dll` (a part of Windows since 8.1, loaded when the first shader is compiled: a
//! program that never makes a Direct3D 11 device doesn't load it), shader model 5.0. A pipeline's specialization
//! constants are the macros `KOMPOZ_CONSTANT_<id>` (Direct3D 11 has no specialization: each variant is its own
//! bytecode). What was compiled is kept, by its source, entry, profile and constants, in the pipeline cache's file
//! (`KZD3DBC1`, then entries of key and bytecode): a later run compiles nothing it compiled before.
//!
//! Why at run time: fxc, the only compiler of DXBC (Direct3D 11's bytecode), is Windows' own (no build machine of
//! KompozR's need be Windows), DXC makes DXIL (Direct3D 12's) only, and the constants' variants are many (each
//! pipeline's are the renderer's choice as it draws).

use crate::device::{fnv1a, fnv1a_from, log, read_pipeline_cache, write_pipeline_cache};
use std::collections::HashMap;
use std::ffi::{CString, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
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

/// The compiler's library, loaded for good, and its entry point.
struct Compiler {
    _library: libloading::Library,
    compile: D3DCompileFn,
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
                let library = match libloading::Library::new("d3dcompiler_47.dll") {
                    Ok(library) => library,
                    Err(e) => {
                        log(&format!("kompoz: Direct3D 11: no shader compiler (d3dcompiler_47.dll: {e})"));
                        return None;
                    }
                };
                let compile: D3DCompileFn = *library.get::<D3DCompileFn>(b"D3DCompile\0").ok()?;
                Some(Compiler { _library: library, compile })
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
    compiled: Mutex<HashMap<u64, Vec<u8>>>,
    /// Something was compiled since it was last written.
    changed: AtomicBool,
}

/// The cache file's start.
const MAGIC: &[u8; 8] = b"KZD3DBC1";

impl ShaderCache {
    /// The bytecode kept in `file` (none: nothing kept between runs).
    pub fn open(file: Option<PathBuf>) -> ShaderCache {
        let mut compiled = HashMap::new();
        if let Some(file) = &file {
            let data = read_pipeline_cache(file);
            if let Some(mut rest) = data.strip_prefix(MAGIC.as_slice()) {
                while rest.len() >= 12 {
                    let key = u64::from_le_bytes(rest[..8].try_into().expect("8 bytes"));
                    let len = u32::from_le_bytes(rest[8..12].try_into().expect("4 bytes")) as usize;
                    if rest.len() < 12 + len {
                        break;
                    }
                    compiled.insert(key, rest[12..12 + len].to_vec());
                    rest = &rest[12 + len..];
                }
            }
        }
        ShaderCache { file, compiled: Mutex::new(compiled), changed: AtomicBool::new(false) }
    }

    /// `hlsl`'s `entry` compiled for `profile` ("vs_5_0", "ps_5_0") with `constants` (KOMPOZ_CONSTANT_0, 1, …): kept,
    /// or compiled now; none (logged) if it doesn't compile.
    pub fn compile(&self, hlsl: &str, entry: &str, profile: &str, constants: &[i32]) -> Option<Vec<u8>> {
        let mut key = fnv1a(hlsl.as_bytes());
        for part in [entry.as_bytes(), b"\0", profile.as_bytes(), b"\0"] {
            key = fnv1a_from(key, part);
        }
        for c in constants {
            key = fnv1a_from(key, &c.to_le_bytes());
        }
        key = fnv1a_from(key, &compile_flags().to_le_bytes());
        if let Some(code) = self.compiled.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Some(code.clone());
        }
        let code = compile(hlsl, entry, profile, constants)?;
        self.compiled.lock().unwrap_or_else(|e| e.into_inner()).insert(key, code.clone());
        self.changed.store(true, Ordering::Relaxed);
        Some(code)
    }

    /// What was compiled into its file, if anything was since it was last written.
    pub fn keep(&self) {
        let Some(file) = &self.file else { return };
        if !self.changed.swap(false, Ordering::Relaxed) {
            return;
        }
        let compiled = self.compiled.lock().unwrap_or_else(|e| e.into_inner());
        let mut keys: Vec<&u64> = compiled.keys().collect();
        keys.sort();
        let mut data = MAGIC.to_vec();
        for key in keys {
            let code = &compiled[key];
            data.extend_from_slice(&key.to_le_bytes());
            data.extend_from_slice(&(code.len() as u32).to_le_bytes());
            data.extend_from_slice(code);
        }
        drop(compiled);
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
