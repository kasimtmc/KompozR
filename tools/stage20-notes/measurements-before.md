# Stage 20 — "before" measurements (`-p counter`, `-p counter-kotlin`)

Taken 2026-12-19 on branch `s20-baseline` = `origin/stage20` at `a413a18b` (KompozR 0.3.0), before any stage 20
work. No framework code was changed; nothing was downloaded or installed (`cargo --offline` everywhere). These are the
numbers the stage's "after" measurements are compared with.

## Environment

- Machine: 13th Gen Intel Core i7-13620H, `nproc` = 16, 31.8 GiB RAM (+31.8 GiB swap, 11–20 GiB of it in use by
  other work throughout), Linux 7.3.8-1-cachyos. GPUs: Intel Graphics (RPL-P, Mesa), NVIDIA GeForce RTX 4060 Laptop
  (proprietary driver), llvmpipe (Mesa, LLVM 23.1.5).
- Toolchain: rustc 1.99.0 (b940084d7 2026-09-28), cargo 1.99.0. Workspace profiles: `release` is cargo's default
  (opt-level 3, no LTO, no strip, codegen-units 16); `android` inherits release with `debug = "line-tables-only"`.
- Shared machine. Every build ran with `CARGO_BUILD_JOBS=3`, `CARGO_PROFILE_DEV_DEBUG=line-tables-only`,
  `CARGO_INCREMENTAL=0` (except the rows marked `inc1`, which use cargo's dev default `CARGO_INCREMENTAL=1`), each
  package/profile in its own `CARGO_TARGET_DIR` under the worktree's `target/m/`. Each timing's load average and free
  memory before and after are in the tables. Android Studio (and a C++ NDK build of another project at the very start)
  were running beside; during most rows the 1-minute load was 3–6. **One row is disturbed:** the load rose to 20 during
  `counter-kotlin-dev-clean-r2` (380 s) and the two rows after it; a third clean run (`r3`, load 2.9–3.1) was added.
- Timing helper: `target/m/timed.sh` (wall time with `date +%s.%N` around the command, "Compiling" lines counted with
  `grep -c '^ *Compiling '`, `/proc/loadavg` and `free -m` before and after). Driver: `target/m/builds.sh`.
  Both are scratch files in the worktree's `target/` (not committed); their logic is described here. A first
  attempt was discarded (its wall clock unrecorded, and one release build stopped by the orphan clean-up hook because
  it had been started detached); every row below is from the rerun.

## 1. Crates compiled

| | `Compiling` lines, clean build (dev and release identical) | `cargo tree -e normal,build --prefix none \| sort -u \| wc -l` | same, `(*)` suffix stripped before `sort -u` (unique packages) | of them KompozR's own crates | unique, `--target all` |
|---|---|---|---|---|---|
| counter | **137** | 182 | 137 | 30 (+ counter) | 167 |
| counter-kotlin | **177** | 245 | 177 | 70 (+ counter-kotlin) | — |

Commands:

```text
cargo tree --offline -p counter -e normal,build --prefix none | sort -u | wc -l                       # 182
cargo tree --offline -p counter -e normal,build --prefix none | sed 's/ (\*)$//' | sort -u | wc -l   # 137
cargo tree --offline -p counter -e normal,build --target all --prefix none | sed 's/ (\*)$//' | sort -u | wc -l  # 167
```

The literal `sort -u` count double-counts every package that appears both plain and with the ` (*)` "seen before"
suffix; the stripped count equals cargo's "Compiling" lines exactly (the host target, x86_64-unknown-linux-gnu). The
PLAN's "166 today" matches the all-targets count (167 including counter itself).

KompozR crates in counter's graph (30): kompoz-animation, **kompoz-av1**, kompoz-coroutines, kompoz-cpus,
**kompoz-filekit**, **kompoz-flac**, kompoz-foundation, kompoz-gpu, kompoz-graphics, kompoz-lifecycle, kompoz-macros,
**kompoz-media-control, kompoz-media-dash, kompoz-media-engine, kompoz-media-hls, kompoz-media-session,
kompoz-media-smoothstreaming, kompoz-mp3**, kompoz-navigationevent, **kompoz-opus**, kompoz-platform,
**kompoz-preview**, kompoz-runtime, kompoz-text, **kompoz-theora**, kompoz-thread, kompoz-ui, **kompoz-vorbis,
kompoz-vpx, kompoz-webview** (bold: outside the planned core; pulled in by kompoz-platform / kompoz-ui today). Among the
third-party ones: `nasm-rs` (AV1's assembly), the ICU4X data crates, fontique/skrifa/harfrust, ash.

## 2. Build times (seconds, wall)

Summary (both runs given):

| | counter dev | counter release | counter-kotlin dev | counter-kotlin release |
|---|---|---|---|---|
| clean build (`CARGO_INCREMENTAL=0`) | 87.9 / 85.7 | 172.4 / 176.5 | 140.8 / ~~380.1~~ (load 20) / 140.6 (r3) | 276.7 / 276.6 |
| clean build, dev `CARGO_INCREMENTAL=1` | 102.2 | — | 148.4 | — |
| touch example `main.rs` (inc=0) | 0.82 / 0.70 (1 crate) | 1.04 / 0.97 (1) | 1.49 / 1.38 (1) | 1.19 / 0.98 (1) |
| touch example `main.rs` (inc=1) | 1.03 / 0.81 | — | 1.36 / 1.07 | — |
| touch `crates/kompoz-ui/src/host.rs` (inc=0) | 28.2 / 28.9 (14 crates) | 80.7 / 81.7 (14) | 83.1 / 66.7 (50; load 20→10) | 178.7 / 177.8 (50) |
| touch kompoz-ui (inc=1) | 12.1 / 11.7 (14) | — | 29.0 / 29.5 (50) | — |
| touch `crates/kompoz-platform/src/system.rs` (inc=0) | 7.80 / 7.06 (2) | 22.8 / 21.8 (2) | 9.34 / 7.72 (3) | 20.8 / 20.8 (3) |
| touch kompoz-platform (inc=1) | 2.95 / 2.36 (2) | — | 7.66 / 3.51 (3) | — |

Command for every row: `timeout 3600 cargo build --offline -p <pkg> [--release]` with the environment above; a clean
build is `rm -rf $CARGO_TARGET_DIR` first; a touch row is `touch <file>` then the same build (the file's contents
unchanged, so with `CARGO_INCREMENTAL=1` rustc reuses nearly everything of the touched crate: those rows are a lower
bound for a real edit).

What a kompoz-ui touch rebuilds (every crate depending on it): for counter kompoz-ui, kompoz-filekit,
kompoz-animation, kompoz-media-engine, kompoz-foundation, kompoz-media-session, kompoz-media-smoothstreaming,
kompoz-media-hls, kompoz-media-dash, kompoz-gpu, kompoz-preview, kompoz-webview, kompoz-platform, counter (14: 7 of
them media/webview/filekit/preview); for counter-kotlin the umbrella `kompoz` pulls 50 (Material 3, Coil, Vico,
Markdown, mpv, the media player, navigation …).

Raw rows (label | wall s | Compiling lines | load before | load after | MemAvailable MiB before):

| label | wall_s | compiled | load before | load after | avail MiB |
|---|---|---|---|---|---|
| counter-dev-clean-r1 | 87.86 | 137 | 5.43 | 3.71 | 22313 |
| counter-dev-clean-r2 | 85.68 | 137 | 3.71 | 3.96 | 23414 |
| counter-dev-inc0-touch-counter-r1 | 0.82 | 1 | 3.96 | 3.96 | 23304 |
| counter-dev-inc0-touch-counter-r2 | 0.70 | 1 | 3.96 | 3.96 | 23285 |
| counter-dev-inc0-touch-kompoz-ui-r1 | 28.17 | 14 | 3.96 | 3.68 | 23242 |
| counter-dev-inc0-touch-kompoz-ui-r2 | 28.89 | 14 | 3.68 | 3.26 | 23246 |
| counter-dev-inc0-touch-kompoz-platform-r1 | 7.80 | 2 | 3.26 | 3.32 | 23233 |
| counter-dev-inc0-touch-kompoz-platform-r2 | 7.06 | 2 | 3.32 | 3.22 | 23164 |
| counter-release-clean-r1 | 172.40 | 137 | 2.98 | 3.62 | 22492 |
| counter-release-clean-r2 | 176.54 | 137 | 3.62 | 3.89 | 22698 |
| counter-release-inc0-touch-counter-r1 | 1.04 | 1 | 3.89 | 3.89 | 22881 |
| counter-release-inc0-touch-counter-r2 | 0.97 | 1 | 3.89 | 4.54 | 22651 |
| counter-release-inc0-touch-kompoz-ui-r1 | 80.67 | 14 | 4.54 | 3.73 | 22160 |
| counter-release-inc0-touch-kompoz-ui-r2 | 81.73 | 14 | 3.73 | 3.90 | 22818 |
| counter-release-inc0-touch-kompoz-platform-r1 | 22.82 | 2 | 3.90 | 3.39 | 22219 |
| counter-release-inc0-touch-kompoz-platform-r2 | 21.79 | 2 | 3.39 | 3.35 | 22722 |
| counter-dev-inc1-clean | 102.22 | 137 | 3.35 | 3.74 | 22685 |
| counter-dev-inc1-touch-counter-r1 | 1.03 | 1 | 3.74 | 3.60 | 23739 |
| counter-dev-inc1-touch-counter-r2 | 0.81 | 1 | 3.60 | 3.60 | 23518 |
| counter-dev-inc1-touch-kompoz-ui-r1 | 12.08 | 14 | 3.60 | 3.66 | 23585 |
| counter-dev-inc1-touch-kompoz-ui-r2 | 11.67 | 14 | 3.66 | 3.14 | 23885 |
| counter-dev-inc1-touch-kompoz-platform-r1 | 2.95 | 2 | 3.14 | 3.14 | 24057 |
| counter-dev-inc1-touch-kompoz-platform-r2 | 2.36 | 2 | 3.14 | 2.97 | 23972 |
| counter-kotlin-dev-clean-r1 | 140.77 | 177 | 2.97 | 3.46 | 24207 |
| counter-kotlin-dev-clean-r2 | 380.09 | 177 | 3.46 | 20.01 | 23617 |
| counter-kotlin-dev-inc0-touch-counter-kotlin-r1 | 1.49 | 1 | 20.01 | 20.01 | 19983 |
| counter-kotlin-dev-inc0-touch-counter-kotlin-r2 | 1.38 | 1 | 20.01 | 20.01 | 19924 |
| counter-kotlin-dev-inc0-touch-kompoz-ui-r1 | 83.12 | 50 | 20.01 | 10.12 | 20751 |
| counter-kotlin-dev-inc0-touch-kompoz-ui-r2 | 66.70 | 50 | 10.12 | 6.58 | 22738 |
| counter-kotlin-dev-inc0-touch-kompoz-platform-r1 | 9.34 | 3 | 6.58 | 5.88 | 23012 |
| counter-kotlin-dev-inc0-touch-kompoz-platform-r2 | 7.72 | 3 | 5.88 | 5.90 | 23185 |
| counter-kotlin-release-clean-r1 | 276.72 | 177 | 5.90 | 4.49 | 22908 |
| counter-kotlin-release-clean-r2 | 276.62 | 177 | 4.49 | 3.88 | 22971 |
| counter-kotlin-release-inc0-touch-counter-kotlin-r1 | 1.19 | 1 | 3.88 | 3.88 | 23096 |
| counter-kotlin-release-inc0-touch-counter-kotlin-r2 | 0.98 | 1 | 3.88 | 3.88 | 23070 |
| counter-kotlin-release-inc0-touch-kompoz-ui-r1 | 178.73 | 50 | 3.88 | 3.60 | 23058 |
| counter-kotlin-release-inc0-touch-kompoz-ui-r2 | 177.80 | 50 | 3.60 | 3.76 | 22590 |
| counter-kotlin-release-inc0-touch-kompoz-platform-r1 | 20.82 | 3 | 3.76 | 3.64 | 22941 |
| counter-kotlin-release-inc0-touch-kompoz-platform-r2 | 20.77 | 3 | 3.64 | 3.38 | 23264 |
| counter-kotlin-dev-inc1-clean | 148.35 | 177 | 3.38 | 3.13 | 23160 |
| counter-kotlin-dev-inc1-touch-counter-kotlin-r1 | 1.36 | 1 | 3.13 | 4.16 | 23577 |
| counter-kotlin-dev-inc1-touch-counter-kotlin-r2 | 1.07 | 1 | 4.16 | 4.16 | 23644 |
| counter-kotlin-dev-inc1-touch-kompoz-ui-r1 | 29.01 | 50 | 4.16 | 4.24 | 23373 |
| counter-kotlin-dev-inc1-touch-kompoz-ui-r2 | 29.53 | 50 | 4.24 | 3.74 | 23597 |
| counter-kotlin-dev-inc1-touch-kompoz-platform-r1 | 7.66 | 3 | 3.74 | 3.47 | 23855 |
| counter-kotlin-dev-inc1-touch-kompoz-platform-r2 | 3.51 | 3 | 3.47 | 3.27 | 23698 |
| counter-kotlin-dev-clean-r3 | 140.61 | 177 | 2.91 | 3.11 | 23267 |

## 3. Binary size (bytes)

| | unstripped | stripped (`strip`) | stripped, `gzip -9` |
|---|---|---|---|
| counter release | **31 762 320** (30.3 MiB) | **23 746 056** (22.6 MiB) | 10 528 998 |
| counter-kotlin release | 31 769 312 | 23 748 520 | 10 526 705 |
| counter dev | 173 146 480 | 51 117 792 | 15 780 303 |
| counter-kotlin dev | 207 918 248 | 52 741 296 | 16 138 290 |

`size` of counter release: text 23 073 654, data 668 920, bss 2 748. Dynamic dependencies (`ldd`): libgcc_s, libm,
libc only (Vulkan, X11/Wayland, fontconfig … are loaded at run time). Commands: `cp <bin> s.tmp; strip s.tmp;
stat -c%s`; the binaries as the target directories hold them after all rows (the touch rows rebuild the same sources).

## 4. Android APK of counter — not measurable as the code is

`cargo xtask package android --package counter` (and `cargo xtask dev android`) host the crate in the showcase's
Gradle project, whose `cargoNdk` task runs `cargo ndk … rustc -p <crate> --lib --crate-type cdylib`. counter and
counter-kotlin are binary-only crates (`src/main.rs`, no `[lib]`), so the library build fails before compiling
anything:

```text
$ CARGO_TARGET_DIR=target/m/libprobe cargo rustc --offline -p counter --lib --crate-type cdylib --target aarch64-linux-android
error: no library targets found in package `counter`
$ … -p counter-kotlin …
error: no library targets found in package `counter-kotlin`
```

Everything else needed offline is present (SDK platforms 35–37, build-tools 34–37, NDK 29.0.14206865, cargo-ndk
4.1.2, the Rust Android targets, Gradle 9.8.2 in `~/.gradle/wrapper/dists`), so once counter has a `lib` target with an
Android entry (stage 20 work, or a Gradle-free path) the APK can be built and measured. For orientation only (not this
baseline): the showcase's APKs in the main checkout from 2026-11-29 were 45.3 MB (debug) / 44.8 MB (release).

## 5. Startup time to first frame, headless

How: `KOMPOZ_HEADLESS=1` with `KOMPOZ_FRAME_TIMES=1` (each frame's phases on a stderr line, written after the frame
is presented) and `KOMPOZ_PROFILE=1`, `KOMPOZ_SCRIPT="wait 12;quit"`. Harness `target/m/startup.py`: spawns the binary
with its own `HOME`, `XDG_RUNTIME_DIR`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `XDG_DATA_HOME` (under `target/m/home-*`),
`LANG=C.UTF-8`, and timestamps each stderr line against the spawn (`time.monotonic`); **first frame = spawn → first
`frame-times` line**; wall = spawn → exit. 5 runs per configuration, the whole set run twice (batch 1, batch 2).
**cold**: the whole `XDG_CACHE_HOME` removed before each run (KompozR's pipeline cache
`kompoz/Sayaç/pipelines-vulkan-<shaders>` and `pipelines-vulkan.list`, and the drivers' own caches: Mesa's
`mesa_shader_cache`, NVIDIA's `GLCache`); **warm**: kept from the run before. GPU: default (KompozR's choice: the
Intel GPU, NVIDIA's driver left unloaded), `KOMPOZ_GPU_DEVICE=RTX`, `KOMPOZ_GPU_DEVICE=llvmpipe`. Load during these
runs: 1.2–1.5, ~22 GiB available.

Median of 5, first frame (ms), batch 1 / batch 2:

| binary | GPU | cold | warm |
|---|---|---|---|
| counter release | Intel (default) | **117.8 / 122.6** | **48.2 / 50.9** |
| counter release | RTX 4060 | 336.9 / 324.6 | 139.7 / 150.1 |
| counter release | llvmpipe | 177.9 / 174.2 | 160.3 / 152.0 |
| counter-kotlin release | Intel (default) | 121.3 / 119.1 | 57.4 / 48.6 |
| counter-kotlin release | RTX 4060 | 328.0 / 328.7 | 136.9 / 136.8 |
| counter-kotlin release | llvmpipe | 172.2 / 170.9 | 149.7 / 147.4 |
| counter dev | Intel (default) | 164.1 / 158.9 | 85.1 / 86.8 |
| counter-kotlin dev | Intel (default) | 160.3 / 158.6 | 86.1 / 85.8 |

Where the time goes (counter release, Intel, from the log lines' timestamps and the first frame's phases):

- process start → Vulkan device ready (`kompoz: renderer: KompozR on vulkan`): ~19–23 ms on Intel; ~75–100 ms on
  llvmpipe; ~108–170 ms on the RTX (NVIDIA's driver load).
- first frame: **compose+layout 18.3–22.4 ms** in release (28–45 ms in the first run after a build; 29–44 ms in dev) for a 6-node UI with 9 glyphs, cold or
  warm alike; **render (encode + submit, pipelines created) 74–84 ms cold vs 6.1–6.5 ms warm** on Intel; 179–226 ms
  cold vs 5.3–6.7 ms warm on the RTX; 52–58 ms on llvmpipe cold *and* warm (KompozR writes no pipeline cache file on
  llvmpipe, only Mesa's shader cache helps); present ~2–3 ms.
- So warm, the first frame on Intel is ~48–51 ms after spawn (device ~20 + compose ~19 + render ~6 + present ~2) —
  the "40–58 ms" of the PLAN; cold it is ~120 ms, the extra ~70 ms all pipeline creation.

All runs (first frame and wall, ms):

```text
    [batch 1, mode=cold, {}] counter-rel-default: first_frame median=117.8 ms all=[242.8, 117.5, 119.6, 117.8, 117.6] wall median=135.0 ms all=[269.5, 135.0, 137.0, 132.7, 132.9]
    [batch 1, mode=warm, {}] counter-rel-default: first_frame median=48.2 ms all=[48.5, 51.4, 46.6, 48.2, 46.6] wall median=64.3 ms all=[64.3, 67.1, 61.4, 64.7, 63.0]
    [batch 1, mode=cold, {'KOMPOZ_GPU_DEVICE': 'RTX'}] counter-rel-RTX: first_frame median=336.9 ms all=[509.8, 318.1, 323.8, 336.9, 362.6] wall median=375.6 ms all=[548.6, 358.9, 361.4, 375.6, 409.5]
    [batch 1, mode=warm, {'KOMPOZ_GPU_DEVICE': 'RTX'}] counter-rel-RTX: first_frame median=139.7 ms all=[154.2, 143.4, 135.1, 134.4, 139.7] wall median=173.5 ms all=[190.5, 179.5, 172.0, 170.1, 173.5]
    [batch 1, mode=cold, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}] counter-rel-llvmpipe: first_frame median=177.9 ms all=[208.8, 165.9, 202.0, 177.9, 174.1] wall median=292.6 ms all=[324.6, 278.5, 329.1, 292.6, 285.6]
    [batch 1, mode=warm, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}] counter-rel-llvmpipe: first_frame median=160.3 ms all=[147.5, 163.8, 160.3, 159.5, 164.6] wall median=199.5 ms all=[180.4, 207.0, 199.3, 199.5, 201.9]
    [batch 1, mode=cold, {}] counter-kotlin-rel-default: first_frame median=121.3 ms all=[153.4, 120.3, 120.6, 121.3, 125.2] wall median=131.8 ms all=[163.4, 131.2, 131.0, 131.8, 144.1]
    [batch 1, mode=warm, {}] counter-kotlin-rel-default: first_frame median=57.4 ms all=[59.5, 57.4, 52.4, 58.4, 55.3] wall median=68.9 ms all=[80.6, 68.1, 68.9, 70.0, 66.2]
    [batch 1, mode=cold, {'KOMPOZ_GPU_DEVICE': 'RTX'}] counter-kotlin-rel-RTX: first_frame median=328.0 ms all=[403.0, 355.9, 324.2, 328.0, 316.0] wall median=367.7 ms all=[449.4, 394.2, 362.7, 367.7, 356.1]
    [batch 1, mode=warm, {'KOMPOZ_GPU_DEVICE': 'RTX'}] counter-kotlin-rel-RTX: first_frame median=136.9 ms all=[136.8, 137.1, 136.9, 137.7, 132.4] wall median=171.4 ms all=[170.9, 172.1, 173.5, 171.4, 167.2]
    [batch 1, mode=cold, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}] counter-kotlin-rel-llvmpipe: first_frame median=172.2 ms all=[175.8, 173.5, 172.2, 167.6, 165.8] wall median=284.1 ms all=[285.2, 284.1, 286.7, 278.7, 278.2]
    [batch 1, mode=warm, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}] counter-kotlin-rel-llvmpipe: first_frame median=149.7 ms all=[156.1, 148.4, 154.8, 149.7, 148.4] wall median=184.4 ms all=[190.8, 184.4, 190.4, 183.6, 182.6]
    [batch 1, mode=cold, {}] counter-dev-default: first_frame median=164.1 ms all=[237.8, 168.3, 162.5, 158.4, 164.1] wall median=178.9 ms all=[256.1, 182.3, 178.1, 173.9, 178.9]
    [batch 1, mode=warm, {}] counter-dev-default: first_frame median=85.1 ms all=[86.2, 84.5, 85.1, 85.7, 85.1] wall median=99.8 ms all=[99.0, 100.4, 100.7, 97.5, 99.8]
    [batch 1, mode=cold, {}] counter-kotlin-dev-default: first_frame median=160.3 ms all=[231.7, 160.3, 154.0, 157.5, 163.6] wall median=178.5 ms all=[247.3, 176.5, 169.2, 178.5, 179.9]
    [batch 1, mode=warm, {}] counter-kotlin-dev-default: first_frame median=86.1 ms all=[89.9, 85.0, 86.1, 84.3, 87.0] wall median=101.9 ms all=[106.6, 101.9, 99.7, 100.2, 106.2]
    [batch 2, mode=cold, {}] counter-rel-default: first_frame median=122.6 ms all=[118.3, 122.5, 122.7, 122.6, 125.1] wall median=137.6 ms all=[132.2, 136.9, 138.8, 137.6, 140.0]
    [batch 2, mode=warm, {}] counter-rel-default: first_frame median=50.9 ms all=[50.0, 50.9, 48.0, 51.3, 51.8] wall median=63.4 ms all=[62.1, 66.4, 63.8, 63.3, 63.4]
    [batch 2, mode=cold, {'KOMPOZ_GPU_DEVICE': 'RTX'}] counter-rel-RTX: first_frame median=324.6 ms all=[347.9, 324.6, 319.8, 315.6, 330.1] wall median=367.4 ms all=[386.0, 367.4, 357.1, 354.6, 374.1]
    [batch 2, mode=warm, {'KOMPOZ_GPU_DEVICE': 'RTX'}] counter-rel-RTX: first_frame median=150.1 ms all=[161.0, 160.5, 147.9, 141.8, 150.1] wall median=187.7 ms all=[204.0, 201.1, 183.2, 178.7, 187.7]
    [batch 2, mode=cold, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}] counter-rel-llvmpipe: first_frame median=174.2 ms all=[176.3, 176.5, 167.0, 169.5, 174.2] wall median=282.8 ms all=[291.4, 291.9, 278.3, 281.1, 282.8]
    [batch 2, mode=warm, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}] counter-rel-llvmpipe: first_frame median=152.0 ms all=[151.7, 144.4, 158.7, 164.0, 152.0] wall median=186.1 ms all=[185.5, 179.0, 192.6, 201.3, 186.1]
    [batch 2, mode=cold, {}] counter-kotlin-rel-default: first_frame median=119.1 ms all=[119.1, 116.8, 116.9, 119.5, 122.1] wall median=132.6 ms all=[132.6, 131.8, 130.6, 137.1, 134.5]
    [batch 2, mode=warm, {}] counter-kotlin-rel-default: first_frame median=48.6 ms all=[47.6, 51.0, 49.5, 47.8, 48.6] wall median=61.6 ms all=[57.0, 62.8, 61.6, 61.0, 64.9]
    [batch 2, mode=cold, {'KOMPOZ_GPU_DEVICE': 'RTX'}] counter-kotlin-rel-RTX: first_frame median=328.7 ms all=[328.7, 314.2, 326.4, 341.6, 395.5] wall median=366.1 ms all=[366.1, 354.3, 364.0, 383.6, 434.3]
    [batch 2, mode=warm, {'KOMPOZ_GPU_DEVICE': 'RTX'}] counter-kotlin-rel-RTX: first_frame median=136.8 ms all=[144.2, 136.8, 134.5, 138.3, 136.3] wall median=171.7 ms all=[180.8, 171.7, 171.0, 174.5, 171.6]
    [batch 2, mode=cold, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}] counter-kotlin-rel-llvmpipe: first_frame median=170.9 ms all=[171.9, 173.1, 169.8, 167.4, 170.9] wall median=281.6 ms all=[287.8, 281.6, 280.3, 278.5, 282.6]
    [batch 2, mode=warm, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}] counter-kotlin-rel-llvmpipe: first_frame median=147.4 ms all=[147.2, 147.9, 147.4, 145.5, 147.6] wall median=180.8 ms all=[180.8, 181.5, 184.8, 178.9, 180.7]
    [batch 2, mode=cold, {}] counter-dev-default: first_frame median=158.9 ms all=[157.1, 158.9, 155.2, 159.8, 160.7] wall median=174.7 ms all=[173.9, 173.3, 174.7, 178.7, 178.5]
    [batch 2, mode=warm, {}] counter-dev-default: first_frame median=86.8 ms all=[87.0, 89.3, 85.4, 86.8, 84.2] wall median=101.8 ms all=[105.3, 105.4, 101.8, 101.1, 100.6]
    [batch 2, mode=cold, {}] counter-kotlin-dev-default: first_frame median=158.6 ms all=[158.6, 157.2, 160.0, 162.5, 158.5] wall median=173.2 ms all=[172.7, 172.1, 177.8, 176.0, 173.2]
    [batch 2, mode=warm, {}] counter-kotlin-dev-default: first_frame median=85.8 ms all=[85.8, 85.0, 86.5, 84.6, 87.4] wall median=100.6 ms all=[98.7, 100.2, 106.1, 101.6, 100.6]
```

The first run of batch 1 in some cold rows (242.8, 509.8 ms …) is the first start after the build (binary and
libraries not yet in the page cache); the medians leave it out.

## 6. First-frame stalls: hooks and the first 10 frames

Hooks that exist (all in `crates/kompoz-platform/src/app/app_core.rs` and `app/profile.rs`; no code changed):

- `KOMPOZ_FRAME_TIMES=1`: one line per frame — interval since the previous frame, lateness against the vsync (none
  headless), input, idle work, **compose** (composition + measure + layout), told (platform told what changed), **wait**
  (GPU busy with an earlier frame), **record** (display list), **render** (encode + submit, pipeline creation
  included), acquire, **present**, area drawn again.
- `KOMPOZ_PROFILE=1`: each slow frame (work > display period) with counts — nodes drawn/kept, layers, paths, path
  shadows, textures made, **glyphs** — a summary each second, and where the device has timestamp queries the GPU's
  own time per frame and its costliest passes (`kompoz: GPU frame … ms: <pass> <ms>`; logged here only on llvmpipe,
  e.g. 83.5–89.6 ms for the first frame).
- `KOMPOZ_TRACE=1`: what each recomposition ran (no times).

**Not available:** a time split of pipeline compilation vs glyph rasterization vs path tessellation vs the hinter.
There are no spans or timers for these (only the glyph/path *counts* above, and the pipeline cache / warm list on
disk); `perf`, `valgrind`, `strace` are not installed, and installing them was not allowed.
What the existing hooks do show: in the first frame, the ~70 ms (Intel) / ~175 ms (RTX) that the pipeline cache saves
are inside "render", so pipeline creation is the bulk of the cold stall; the ~19 ms "compose" of a 6-node, 9-glyph
UI is the same cold and warm, so it is not pipelines — font discovery/loading, shaping and the first text layout are
the likely candidates (counter draws 0 paths, so tessellation plays no part here). Splitting them needs timers in
kompoz-text / kompoz-gpu (stage 20 work).

Frames 2–10 are under 5 ms of work (headless: the script's virtual clock, frames not paced on a vsync; the second frame's
"interval" is the first frame's own duration). On llvmpipe frame 3 waits for the GPU — ~88–90 ms cold, ~11–12 ms warm — (the first frame’s
rasterization finishing).

Per-frame phases of the first 10 frames (ms), every configuration, the batch-2 copy's run 1 (`target/m/frames.py`
over the startup log):

counter-rel-default (cold, {}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 118.3 | 0.00 | 18.77 | 1.65 | 0.05 | 75.74 | 2.63 |
| 2 | 120.9 | 99.03 | 0.02 | 0.09 | 0.03 | 2.34 | 0.12 |
| 3 | 121.0 | 2.68 | 0.00 | 0.03 | 0.00 | 0.03 | 0.01 |
| 4 | 121.4 | 0.09 | 0.00 | 0.35 | 0.00 | 0.03 | 0.01 |
| 5 | 121.6 | 0.41 | 0.00 | 0.09 | 0.02 | 0.00 | 0.02 |
| 6 | 121.9 | 0.21 | 0.00 | 0.19 | 0.00 | 0.00 | 0.02 |
| 7 | 122.0 | 0.30 | 0.00 | 0.00 | 0.00 | 0.00 | 0.01 |
| 8 | 122.1 | 0.04 | 0.00 | 0.15 | 0.00 | 0.00 | 0.01 |
| 9 | 126.3 | 0.17 | 0.00 | 4.16 | 0.00 | 0.00 | 0.01 |
| 10 | 126.4 | 4.21 | 0.01 | 0.00 | 0.02 | 0.00 | 0.00 |

counter-rel-default (warm, {}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 50.0 | 0.00 | 18.93 | 1.14 | 0.05 | 6.47 | 1.82 |
| 2 | 53.1 | 28.60 | 0.01 | 0.05 | 0.02 | 2.86 | 0.13 |
| 3 | 53.2 | 3.11 | 0.01 | 0.04 | 0.01 | 0.04 | 0.02 |
| 4 | 55.3 | 0.13 | 0.00 | 2.08 | 0.00 | 0.01 | 0.01 |
| 5 | 55.5 | 2.11 | 0.00 | 0.14 | 0.01 | 0.00 | 0.01 |
| 6 | 55.8 | 0.16 | 0.00 | 0.25 | 0.00 | 0.00 | 0.00 |
| 7 | 55.8 | 0.27 | 0.00 | 0.03 | 0.00 | 0.00 | 0.01 |
| 8 | 55.9 | 0.05 | 0.00 | 0.12 | 0.00 | 0.00 | 0.00 |
| 9 | 56.0 | 0.13 | 0.00 | 0.03 | 0.00 | 0.00 | 0.00 |
| 10 | 56.1 | 0.05 | 0.00 | 0.12 | 0.00 | 0.00 | 0.00 |

counter-rel-RTX (cold, {'KOMPOZ_GPU_DEVICE': 'RTX'}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 347.9 | 0.00 | 19.78 | 0.38 | 0.04 | 180.18 | 0.32 |
| 2 | 348.2 | 200.91 | 0.01 | 0.03 | 0.01 | 0.26 | 0.01 |
| 3 | 348.3 | 0.40 | 0.01 | 0.01 | 0.01 | 0.01 | 0.00 |
| 4 | 348.3 | 0.06 | 0.00 | 0.00 | 0.00 | 0.01 | 0.00 |
| 5 | 348.3 | 0.03 | 0.00 | 0.00 | 0.01 | 0.00 | 0.00 |
| 6 | 348.4 | 0.02 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 7 | 348.4 | 0.02 | 0.00 | 0.01 | 0.00 | 0.00 | 0.01 |
| 8 | 348.4 | 0.04 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 9 | 348.4 | 0.02 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 10 | 348.5 | 0.02 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |

counter-rel-RTX (warm, {'KOMPOZ_GPU_DEVICE': 'RTX'}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 161.0 | 0.00 | 22.36 | 0.48 | 0.05 | 6.70 | 0.10 |
| 2 | 161.5 | 29.88 | 0.02 | 0.04 | 0.02 | 0.35 | 0.01 |
| 3 | 161.5 | 0.51 | 0.01 | 0.01 | 0.01 | 0.03 | 0.01 |
| 4 | 161.6 | 0.08 | 0.00 | 0.01 | 0.00 | 0.02 | 0.01 |
| 5 | 161.7 | 0.07 | 0.00 | 0.01 | 0.01 | 0.00 | 0.01 |
| 6 | 161.7 | 0.04 | 0.00 | 0.01 | 0.00 | 0.00 | 0.01 |
| 7 | 161.8 | 0.08 | 0.00 | 0.01 | 0.00 | 0.00 | 0.01 |
| 8 | 161.9 | 0.09 | 0.00 | 0.00 | 0.00 | 0.00 | 0.01 |
| 9 | 161.9 | 0.03 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 10 | 161.9 | 0.02 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |

counter-rel-llvmpipe (cold, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 176.3 | 0.00 | 20.43 | 0.03 | 0.04 | 57.62 | 0.01 |
| 2 | 176.4 | 78.43 | 0.01 | 0.01 | 0.02 | 0.05 | 0.00 |
| 3 | 266.7 | 0.16 | 0.00 | 90.13 | 0.00 | 0.06 | 0.01 |
| 4 | 267.0 | 90.28 | 0.02 | 0.19 | 0.02 | 0.02 | 0.00 |
| 5 | 267.2 | 0.28 | 0.00 | 0.20 | 0.01 | 0.00 | 0.00 |
| 6 | 267.3 | 0.23 | 0.00 | 0.05 | 0.01 | 0.00 | 0.00 |
| 7 | 267.3 | 0.07 | 0.00 | 0.04 | 0.00 | 0.00 | 0.00 |
| 8 | 267.4 | 0.06 | 0.01 | 0.01 | 0.01 | 0.00 | 0.00 |
| 9 | 267.4 | 0.04 | 0.00 | 0.04 | 0.00 | 0.00 | 0.00 |
| 10 | 267.5 | 0.06 | 0.00 | 0.03 | 0.00 | 0.00 | 0.00 |

counter-rel-llvmpipe (warm, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 151.7 | 0.00 | 18.73 | 0.01 | 0.04 | 52.08 | 0.01 |
| 2 | 151.9 | 71.10 | 0.01 | 0.01 | 0.02 | 0.09 | 0.00 |
| 3 | 163.1 | 0.21 | 0.00 | 11.18 | 0.01 | 0.04 | 0.00 |
| 4 | 163.4 | 11.28 | 0.01 | 0.17 | 0.01 | 0.04 | 0.00 |
| 5 | 163.6 | 0.26 | 0.00 | 0.17 | 0.01 | 0.00 | 0.00 |
| 6 | 163.6 | 0.20 | 0.00 | 0.01 | 0.01 | 0.00 | 0.00 |
| 7 | 163.7 | 0.05 | 0.00 | 0.02 | 0.00 | 0.00 | 0.00 |
| 8 | 163.7 | 0.04 | 0.00 | 0.02 | 0.00 | 0.00 | 0.00 |
| 9 | 163.8 | 0.04 | 0.00 | 0.02 | 0.00 | 0.00 | 0.00 |
| 10 | 163.8 | 0.05 | 0.01 | 0.00 | 0.01 | 0.00 | 0.00 |

counter-kotlin-rel-default (cold, {}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 119.1 | 0.00 | 19.34 | 1.70 | 0.05 | 73.75 | 2.79 |
| 2 | 122.1 | 97.90 | 0.04 | 0.13 | 0.04 | 2.71 | 0.11 |
| 3 | 122.2 | 3.12 | 0.01 | 0.03 | 0.03 | 0.04 | 0.02 |
| 4 | 122.5 | 0.15 | 0.00 | 0.18 | 0.00 | 0.01 | 0.01 |
| 5 | 122.7 | 0.21 | 0.00 | 0.22 | 0.01 | 0.00 | 0.00 |
| 6 | 122.9 | 0.24 | 0.00 | 0.17 | 0.00 | 0.00 | 0.00 |
| 7 | 123.1 | 0.18 | 0.00 | 0.16 | 0.00 | 0.00 | 0.01 |
| 8 | 126.7 | 0.18 | 0.00 | 3.60 | 0.01 | 0.00 | 0.01 |
| 9 | 126.7 | 3.67 | 0.00 | 0.00 | 0.01 | 0.00 | 0.00 |
| 10 | 127.0 | 0.02 | 0.00 | 0.19 | 0.00 | 0.00 | 0.00 |

counter-kotlin-rel-default (warm, {}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 47.6 | 0.00 | 19.28 | 0.80 | 0.05 | 6.30 | 2.64 |
| 2 | 50.8 | 29.22 | 0.01 | 0.06 | 0.02 | 2.85 | 0.17 |
| 3 | 51.0 | 3.18 | 0.01 | 0.22 | 0.01 | 0.03 | 0.01 |
| 4 | 51.2 | 0.29 | 0.00 | 0.20 | 0.00 | 0.01 | 0.01 |
| 5 | 51.5 | 0.23 | 0.00 | 0.24 | 0.01 | 0.00 | 0.02 |
| 6 | 51.7 | 0.28 | 0.00 | 0.14 | 0.00 | 0.00 | 0.01 |
| 7 | 51.8 | 0.16 | 0.00 | 0.11 | 0.00 | 0.00 | 0.01 |
| 8 | 51.9 | 0.13 | 0.00 | 0.03 | 0.00 | 0.00 | 0.01 |
| 9 | 52.0 | 0.05 | 0.00 | 0.11 | 0.00 | 0.00 | 0.01 |
| 10 | 52.0 | 0.13 | 0.00 | 0.02 | 0.00 | 0.00 | 0.00 |

counter-kotlin-rel-RTX (cold, {'KOMPOZ_GPU_DEVICE': 'RTX'}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 328.7 | 0.00 | 18.81 | 0.44 | 0.04 | 178.86 | 0.34 |
| 2 | 329.1 | 198.71 | 0.01 | 0.03 | 0.01 | 0.25 | 0.01 |
| 3 | 329.1 | 0.39 | 0.00 | 0.01 | 0.00 | 0.01 | 0.00 |
| 4 | 329.1 | 0.03 | 0.00 | 0.00 | 0.00 | 0.01 | 0.00 |
| 5 | 329.1 | 0.02 | 0.00 | 0.00 | 0.01 | 0.00 | 0.00 |
| 6 | 329.2 | 0.02 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 7 | 329.2 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 8 | 329.2 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 9 | 329.2 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 10 | 329.2 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |

counter-kotlin-rel-RTX (warm, {'KOMPOZ_GPU_DEVICE': 'RTX'}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 144.2 | 0.00 | 19.28 | 0.40 | 0.04 | 5.32 | 0.03 |
| 2 | 144.4 | 25.24 | 0.01 | 0.02 | 0.01 | 0.15 | 0.01 |
| 3 | 144.4 | 0.29 | 0.01 | 0.01 | 0.01 | 0.01 | 0.00 |
| 4 | 144.5 | 0.05 | 0.00 | 0.00 | 0.00 | 0.01 | 0.00 |
| 5 | 144.5 | 0.02 | 0.00 | 0.00 | 0.01 | 0.00 | 0.00 |
| 6 | 144.5 | 0.02 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 7 | 144.5 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 8 | 144.5 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 9 | 144.5 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |
| 10 | 144.6 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 |

counter-kotlin-rel-llvmpipe (cold, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 171.9 | 0.00 | 18.81 | 0.01 | 0.04 | 55.71 | 0.01 |
| 2 | 172.0 | 74.80 | 0.01 | 0.02 | 0.02 | 0.06 | 0.00 |
| 3 | 259.9 | 0.17 | 0.00 | 87.74 | 0.00 | 0.06 | 0.01 |
| 4 | 260.2 | 87.94 | 0.02 | 0.19 | 0.02 | 0.03 | 0.00 |
| 5 | 260.4 | 0.29 | 0.00 | 0.21 | 0.01 | 0.00 | 0.00 |
| 6 | 260.6 | 0.24 | 0.00 | 0.11 | 0.00 | 0.00 | 0.00 |
| 7 | 260.6 | 0.13 | 0.00 | 0.04 | 0.01 | 0.00 | 0.00 |
| 8 | 260.7 | 0.06 | 0.00 | 0.04 | 0.00 | 0.00 | 0.00 |
| 9 | 260.8 | 0.05 | 0.00 | 0.04 | 0.00 | 0.00 | 0.00 |
| 10 | 260.8 | 0.07 | 0.01 | 0.01 | 0.01 | 0.00 | 0.00 |

counter-kotlin-rel-llvmpipe (warm, {'KOMPOZ_GPU_DEVICE': 'llvmpipe'}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 147.2 | 0.00 | 18.69 | 0.01 | 0.06 | 51.49 | 0.01 |
| 2 | 147.2 | 70.37 | 0.01 | 0.00 | 0.01 | 0.04 | 0.00 |
| 3 | 159.0 | 0.09 | 0.00 | 11.69 | 0.00 | 0.04 | 0.00 |
| 4 | 159.3 | 11.79 | 0.01 | 0.20 | 0.01 | 0.01 | 0.00 |
| 5 | 159.5 | 0.27 | 0.00 | 0.19 | 0.01 | 0.00 | 0.00 |
| 6 | 159.6 | 0.22 | 0.00 | 0.04 | 0.01 | 0.00 | 0.00 |
| 7 | 159.6 | 0.06 | 0.00 | 0.05 | 0.00 | 0.00 | 0.00 |
| 8 | 159.7 | 0.06 | 0.00 | 0.04 | 0.00 | 0.00 | 0.00 |
| 9 | 159.7 | 0.06 | 0.00 | 0.04 | 0.00 | 0.00 | 0.00 |
| 10 | 159.8 | 0.05 | 0.00 | 0.04 | 0.00 | 0.00 | 0.00 |

counter-dev-default (cold, {}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 157.1 | 0.00 | 30.68 | 1.36 | 0.20 | 100.09 | 1.79 |
| 2 | 161.2 | 134.81 | 0.16 | 0.08 | 0.05 | 3.00 | 0.29 |
| 3 | 161.9 | 4.05 | 0.10 | 0.06 | 0.04 | 0.18 | 0.03 |
| 4 | 162.2 | 0.64 | 0.02 | 0.16 | 0.02 | 0.09 | 0.02 |
| 5 | 162.4 | 0.35 | 0.04 | 0.02 | 0.02 | 0.00 | 0.02 |
| 6 | 162.6 | 0.18 | 0.01 | 0.05 | 0.01 | 0.00 | 0.02 |
| 7 | 162.8 | 0.21 | 0.01 | 0.08 | 0.01 | 0.00 | 0.01 |
| 8 | 162.9 | 0.21 | 0.02 | 0.00 | 0.02 | 0.00 | 0.01 |
| 9 | 163.0 | 0.08 | 0.01 | 0.01 | 0.01 | 0.00 | 0.01 |
| 10 | 163.0 | 0.05 | 0.01 | 0.05 | 0.01 | 0.00 | 0.01 |

counter-dev-default (warm, {}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 87.0 | 0.00 | 29.84 | 0.86 | 0.18 | 29.01 | 2.98 |
| 2 | 90.5 | 63.33 | 0.07 | 0.12 | 0.05 | 2.62 | 0.19 |
| 3 | 91.1 | 3.43 | 0.14 | 0.06 | 0.07 | 0.14 | 0.03 |
| 4 | 94.1 | 0.54 | 0.02 | 2.83 | 0.02 | 0.09 | 0.02 |
| 5 | 94.2 | 3.07 | 0.02 | 0.01 | 0.03 | 0.00 | 0.01 |
| 6 | 95.9 | 0.10 | 0.01 | 1.59 | 0.01 | 0.00 | 0.01 |
| 7 | 96.0 | 1.69 | 0.02 | 0.00 | 0.02 | 0.00 | 0.01 |
| 8 | 96.1 | 0.08 | 0.01 | 0.06 | 0.01 | 0.00 | 0.01 |
| 9 | 96.1 | 0.10 | 0.01 | 0.00 | 0.01 | 0.00 | 0.01 |
| 10 | 96.3 | 0.04 | 0.01 | 0.09 | 0.01 | 0.00 | 0.01 |

counter-kotlin-dev-default (cold, {}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 158.6 | 0.00 | 29.22 | 1.37 | 0.18 | 99.63 | 2.30 |
| 2 | 161.4 | 133.17 | 0.14 | 0.07 | 0.09 | 2.18 | 0.14 |
| 3 | 162.0 | 2.85 | 0.09 | 0.07 | 0.05 | 0.17 | 0.04 |
| 4 | 165.5 | 0.52 | 0.04 | 3.18 | 0.03 | 0.10 | 0.03 |
| 5 | 165.6 | 3.44 | 0.03 | 0.01 | 0.03 | 0.00 | 0.02 |
| 6 | 165.8 | 0.14 | 0.01 | 0.12 | 0.02 | 0.00 | 0.02 |
| 7 | 165.9 | 0.24 | 0.02 | 0.01 | 0.02 | 0.00 | 0.01 |
| 8 | 166.0 | 0.11 | 0.01 | 0.01 | 0.01 | 0.00 | 0.01 |
| 9 | 166.1 | 0.08 | 0.01 | 0.06 | 0.01 | 0.00 | 0.01 |
| 10 | 166.2 | 0.12 | 0.01 | 0.01 | 0.01 | 0.00 | 0.01 |

counter-kotlin-dev-default (warm, {}), batch 2 run 1 — ms

| frame | at (since spawn) | interval | compose | wait | record | render | present |
|---|---|---|---|---|---|---|---|
| 1 | 85.8 | 0.00 | 29.59 | 0.89 | 0.19 | 30.88 | 1.85 |
| 2 | 89.2 | 63.97 | 0.14 | 0.07 | 0.09 | 2.60 | 0.12 |
| 3 | 89.4 | 3.18 | 0.03 | 0.06 | 0.02 | 0.11 | 0.02 |
| 4 | 92.1 | 0.30 | 0.01 | 2.39 | 0.01 | 0.09 | 0.03 |
| 5 | 92.3 | 2.65 | 0.03 | 0.03 | 0.03 | 0.00 | 0.02 |
| 6 | 92.5 | 0.25 | 0.02 | 0.01 | 0.02 | 0.00 | 0.01 |
| 7 | 92.6 | 0.17 | 0.02 | 0.00 | 0.02 | 0.00 | 0.01 |
| 8 | 92.6 | 0.08 | 0.01 | 0.00 | 0.01 | 0.00 | 0.01 |
| 9 | 92.7 | 0.04 | 0.01 | 0.04 | 0.01 | 0.00 | 0.01 |
| 10 | 92.9 | 0.08 | 0.01 | 0.12 | 0.01 | 0.00 | 0.01 |
