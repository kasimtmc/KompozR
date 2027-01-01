# kompoz-av1

KompozR's AV1 software decoder: the decoder a KompozR player uses where the platform has no AV1 decoder of its own.
It is a port of [rav1d](https://github.com/memorysafety/rav1d), itself a Rust port of
[dav1d](https://code.videolan.org/videolan/dav1d), taken into KompozR and maintained here.

## Source

- Ported from rav1d at commit `2e7216c20ac2a75de204d6c8d7268b75a45959b4` (its main branch, December 2026). No git
  history was kept. Only the decoder's sources were copied: `src/*.rs`, the `include` modules, dav1d's x86 (`.asm`) and
  Arm (`.S`) assembly and `x86inc.asm`. rav1d's C API, tools, tests, benchmarks and Meson files were left out.
- Changed for KompozR:
  - The C API is gone: no `extern "C"` functions and no C mirror types. Pictures live in a Rust buffer pool (C's
    picture allocator is gone too), and logging goes to a Rust closure. Only `Dav1dFilmGrainData` stays, because the
    assembly reads it.
  - A Rust API: `src/api.rs`.
  - Runs on stable Rust everywhere:
    - 32-bit Arm reads the CPU's features from the kernel (`getauxval`).
    - RISC-V's run-time detection is left out: RISC-V uses the Rust code.
  - Crates that aren't available were replaced with code in the crate: `atomig` by `src/atomic.rs`, `to_method` by
    `src/to_method.rs`, `raw-cpuid` by `std::arch`'s `cpuid`, and `assert_matches` by `matches!`. zerocopy 0.7 became
    0.8.
  - The assembly's symbols are `kompoz_av1_*`, not `dav1d_*`, so the crate links beside a dav1d in the same process.
  - The tables the assembly reads that are Rust statics (`src/tables.rs`) are declared hidden where the assembly
    names them (x86inc.asm's `cextern` on ELF, `src/arm/asm.S`), so the crate links into a shared library (Android's
    app library, a cdylib): exported from it they would be preemptible, and the linker refuses the assembly's
    PC-relative relocations against them.
  - The build never fails for want of an assembler. Without nasm (x86), or a C compiler able to assemble (Arm), or
    with `KOMPOZ_AV1_NO_ASM=1` or the `asm` feature off, it builds the Rust code alone. wasm32 always uses the Rust
    code; it decodes on threads where the module has shared memory (the web's threaded decoding module, `kompoz web
    build --threads`), else on the calling thread.

## License

BSD-2-Clause (`LICENSE`): © 2018-2019 VideoLAN and dav1d authors, © 2023-2024 VideoLAN, dav1d authors and Internet
Security Research Group. Each assembly file names its own authors; `src/ext/x86/x86inc.asm` is the x264 project's,
under the ISC license, as its header says.

AV1 is covered by the Alliance for Open Media Patent License 1.0 (`PATENTS`, as KompozR's `NOTICE`). Under that
license, its text must go with the decoder: with the source, and in an app's legal notices. Patent holders outside
AOMedia are not bound by it. See KompozR's documentation on the AV1 decoder (`docs/reference/en/av1-decoder.md`).

## Use

```rust
use kompoz_av1::{Av1Decoder, Av1DecoderSettings};

let mut decoder = Av1Decoder::new(Av1DecoderSettings::default())?;
for (unit, pts) in temporal_units {
    decoder.send_data(unit, pts)?;
    while let Some(frame) = decoder.get_picture()? {
        // frame.data: every plane in the decoder's buffer; frame.planes: each one's offset, stride and size.
    }
}
decoder.drain();
while let Some(frame) = decoder.get_picture()? { /* the last frames */ }
```

## Tests

- `cargo test -p kompoz-av1` runs:
  - seven libaom test vectors (`tests/data/libaom`, listed in `tests/data/vectors.tsv`), including scalable streams at each operating point;
  - 29 streams of KompozR's own (`tests/data/kompoz`, listed in `tests/data/kompoz.tsv`), made by `tests/gen/make-streams.sh` with
    libaom, SVT-AV1 and rav1e. They cover 8, 10 and 12 bits, 4:2:0, 4:2:2, 4:4:4 and monochrome, film grain, tiles,
    odd sizes, frames resized as the stream goes, superres, HDR10's colours and metadata, IVF, OBUs and Annex B.

  Each must match dav1d's MD5 of its frames, with 1 and 4 threads.
- `KOMPOZ_AV1_TEST_DATA=<dav1d-test-data> cargo test --release -p kompoz-av1 --test conformance -- --ignored` runs the
  792 streams dav1d's test suite lists (`tests/data/dav1d-test-data.tsv`), on `KOMPOZ_AV1_THREADS` threads (1 by
  default, as dav1d's tests).
- `KOMPOZ_AV1_BENCH=<stream> cargo test --release -p kompoz-av1 --test speed -- --ignored --nocapture` measures speed
  (`KOMPOZ_AV1_BENCH_THREADS`: the thread counts, comma-separated; 1, 4 and 0, one per CPU, by default).
