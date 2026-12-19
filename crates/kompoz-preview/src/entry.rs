//! (stage 16 T1) A program's previews (its `#[preview]`s) run by the app's entry instead of the app — this library's
//! entry hook (kompoz-platform's `backend::set_entry_hook`, set as the library registers; stage 20: out of the core):
//!
//! - `KOMPOZ_PREVIEW=<name>`: the preview `name` names (its id, its function's path or name, its display name,
//!   its `name`: kompoz-preview's `Preview::matches`; the first of several) shown instead of the app, in a
//!   window of its size (its `width_dp`/`height_dp`, else its device's screen) titled by it — on the display, or
//!   headless with `KOMPOZ_HEADLESS=1` (a script's shots of it), as the app would be.
//! - `KOMPOZ_PREVIEW_LIST=1`: the previews listed on the standard output, a line each (kompoz-preview's
//!   `listing`: id, display name, group, file, line, width, height, tab-separated), and the program ends.
//! - `KOMPOZ_PREVIEW_RENDER=<dir>`: previews drawn headless into PNGs in `dir` — those of the source file
//!   `KOMPOZ_PREVIEW_FILE` (as an editor names it), else the one `KOMPOZ_PREVIEW` names, else all —, each
//!   `<id as a file name>.png` (kompoz-preview's `Preview::file_stem`), its content's size (or the one it
//!   asks), at its device's density (`KOMPOZ_PREVIEW_SCALE` instead), its pixels transparent where it draws nothing
//!   without `show_background`; `dir/previews.tsv` says which were drawn (id, display name, file, line, PNG's name,
//!   its width and height in px, `ok` or why not). What kompoz-lsp shows in the editor; the program ends.
//!
//! A preview's frames are a script's (`wait 30`: virtual time, half a second, so what animates as it appears is
//! drawn the same each time).

use crate::{Preview, PreviewContent, PreviewEntry};
use kompoz_graphics::{Dp, IntSize, encode_png};
use kompoz_platform::app::{AppConfig, AppContent, AppCore, Event};
use kompoz_platform::headless::{HeadlessPlatform, headless_requested};
use kompoz_platform_sys::system::log;
use kompoz_runtime::kompozable_lambda;
use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;

/// What the app's entry does instead of the app (none: the app, as usual): the core's entry hook.
pub(crate) fn intercept(config: &AppConfig) -> Option<Result<(AppConfig, AppContent), ExitCode>> {
    let var = |name: &str| kompoz_runtime::environment::var(name).filter(|v| !v.trim().is_empty());
    if kompoz_runtime::environment::flag("KOMPOZ_PREVIEW_LIST") {
        print!("{}", crate::listing());
        return Some(Err(ExitCode::SUCCESS));
    }
    if let Some(dir) = var("KOMPOZ_PREVIEW_RENDER") {
        let scale = var("KOMPOZ_PREVIEW_SCALE").and_then(|s| s.trim().parse::<f32>().ok()).filter(|s| *s > 0.0);
        let entries = match (var("KOMPOZ_PREVIEW_FILE"), var("KOMPOZ_PREVIEW")) {
            (Some(file), _) => crate::in_file(&file),
            (None, Some(query)) => crate::find(&query).into_iter().take(1).collect(),
            (None, None) => crate::previews(),
        };
        return Some(Err(render_all(&entries, std::path::Path::new(&dir), scale)));
    }
    let query = var("KOMPOZ_PREVIEW")?;
    let found = crate::find(&query);
    let Some(&entry) = found.first() else {
        let names: Vec<String> = crate::previews().iter().map(|p| p.id()).collect();
        log(&format!(
            "kompoz: KOMPOZ_PREVIEW={query}: no such preview (the program's: {})",
            if names.is_empty() { "none".to_string() } else { names.join(", ") }
        ));
        return Some(Err(ExitCode::FAILURE));
    };
    if found.len() > 1 {
        let others: Vec<String> = found[1..].iter().map(|p| p.id()).collect();
        log(&format!("kompoz: KOMPOZ_PREVIEW={query}: {} shown; also {}", entry.id(), others.join(", ")));
    }
    if !entry.device_known() {
        log(&format!("kompoz: preview {}: device \"{}\" unknown, a phone's screen instead", entry.id(), entry.device));
    }
    let mut config = config.clone();
    config.title = format!("Preview: {}", entry.display_name());
    let (w, h) = window_size(&entry);
    // (headless, a window's size is its pixels: the density applied here)
    let k = if headless_requested() {
        kompoz_runtime::environment::var("KOMPOZ_SCALE").and_then(|s| s.trim().parse::<f32>().ok()).unwrap_or(1.0)
    } else {
        1.0
    };
    (config.width, config.height) = (Dp((w * k).round()), Dp((h * k).round()));
    let content = kompozable_lambda!(move || PreviewContent(entry, None));
    Some(Ok((config, AppContent::Window(Rc::new(content)))))
}

/// A preview's window (dp): the size it asks, else its device's screen.
fn window_size(entry: &PreviewEntry) -> (f32, f32) {
    let device = entry.device();
    let w = if entry.width_dp > 0 { entry.width_dp as f32 } else { device.width_dp };
    let h = if entry.height_dp > 0 { entry.height_dp as f32 } else { device.height_dp };
    (w, h)
}

/// `entries` drawn into `dir`, with its index: the program's end.
fn render_all(entries: &[Preview], dir: &std::path::Path, scale: Option<f32>) -> ExitCode {
    if let Err(why) = std::fs::create_dir_all(dir) {
        log(&format!("kompoz: previews: can't make {}: {why}", dir.display()));
        return ExitCode::FAILURE;
    }
    let mut index = String::new();
    let mut failed = false;
    for entry in entries {
        let png = format!("{}.png", entry.file_stem());
        let line = match render(*entry, scale) {
            Ok((w, h, bytes)) => match std::fs::write(dir.join(&png), bytes) {
                Ok(()) => format!("{w}\t{h}\tok"),
                Err(why) => {
                    failed = true;
                    format!("0\t0\tcan't write it: {why}")
                }
            },
            Err(why) => {
                failed = true;
                let _ = std::fs::remove_file(dir.join(&png));
                format!("0\t0\t{why}")
            }
        };
        index.push_str(&format!(
            "{}\t{}\t{}\t{}\t{png}\t{line}\n",
            entry.id(),
            entry.display_name(),
            entry.file,
            entry.line
        ));
    }
    if let Err(why) = std::fs::write(dir.join("previews.tsv"), index) {
        log(&format!("kompoz: previews: can't write {}: {why}", dir.join("previews.tsv").display()));
        return ExitCode::FAILURE;
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

/// `entry` drawn headless: the PNG's size (px) and bytes.
pub fn render(entry: Preview, scale: Option<f32>) -> Result<(i32, i32, Vec<u8>), String> {
    let density = scale.unwrap_or_else(|| entry.device().density());
    let (w, h) = window_size(&entry);
    let (pw, ph) = ((w * density).round() as i32, (h * density).round() as i32);
    let mut platform = HeadlessPlatform::new();
    platform.set_option("KOMPOZ_SCALE", &density.to_string());
    platform.set_option("KOMPOZ_SCRIPT", "wait 30");
    // (the preview's own run: none of the app's state, nor a hot restart's)
    for unset in ["KOMPOZ_STATE_FILE", "KOMPOZ_WINDOW_FILE", "KOMPOZ_DEV_CONTROL"] {
        platform.set_option(unset, "");
    }
    let queue = platform.queue();
    let size = Rc::new(Cell::new(None::<IntSize>));
    let told = size.clone();
    let on_size: Rc<dyn Fn(IntSize)> = Rc::new(move |s| told.set(Some(s)));
    let content = kompozable_lambda!(move || PreviewContent(entry, Some(on_size.clone())));
    let mut config = AppConfig::new(format!("Preview: {}", entry.display_name()));
    (config.width, config.height) = (Dp(pw as f32), Dp(ph as f32));
    config.args = Vec::new();
    config.image_disk_cache_bytes = 0;
    let mut core = AppCore::new(platform, config, Rc::new(content));
    core.set_transparent(!entry.show_background);
    if !core.start() {
        return Err("no GPU renderer to draw it with".into());
    }
    // (the script's frames, then the writes they started)
    for _ in 0..600 {
        for (_, e) in queue.take() {
            if e != Event::Wake {
                core.handle(&e);
            }
        }
        let next = core.frame(None);
        if next.quit || (!core.scripted() && !core.writing()) {
            break;
        }
    }
    let size = size.get().ok_or("its content wasn't laid out")?;
    let (cw, ch) = (size.width.clamp(1, pw), size.height.clamp(1, ph));
    let (rw, rh, mut pixels) = core.read_frame(0, 0, cw, ch).ok_or("its pixels weren't read back")?;
    core.quit();
    // (read back premultiplied; a PNG's colors are straight)
    for p in pixels.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = (*c as u32 * 255 / a).min(255) as u8;
            }
        }
    }
    let png = encode_png(rw, rh, &pixels).ok_or("not encoded")?;
    Ok((rw, rh, png))
}
