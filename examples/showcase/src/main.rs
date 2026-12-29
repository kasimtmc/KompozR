//! KompozR's showcase (its screens in Kotlin's syntax: see lib.rs) as a desktop program: one window, 440 × 900 dp, its
//! menu bar the window's (Compose Desktop's `singleWindowApplication`), a single instance; KOMPOZ_HEADLESS=1: without a display. On the
//! web the same in the page's canvas.
//!
//! ```text
//! cargo run -p showcase
//! KOMPOZ_HEADLESS=1 KOMPOZ_SCRIPT="wait 10; shot shot.png; quit" cargo run -p showcase
//! KOMPOZ_MEDIA_CHECK=1 cargo run -p showcase   # the media engine's check (media_check.rs)
//! showcase --gpu-backend d3d11                  # (stage 19) Windows: Direct3D 11 (vulkan, software, auto)
//! ```
//!
//! The graphics API drawing it is named in its about dialog (F1).

use kompoz::platform::app::single_window_content;
use kompoz::prelude::*;
use kompoz::ui::input::KeyEvent;
use kompoz::ui::window::{
    SingleWindowApplicationScope, WindowFrameStyle, WindowPlacement, WindowPosition, WindowState,
};
use showcase::ShowcaseWindow;
use std::process::ExitCode;
use std::rc::Rc;

fn main() -> ExitCode {
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    web_fonts();
    // (On Android the program — the headless run its scripted shots are compared with — is the app as the phone
    // shows it: the screen's, no window or menu bar of its own.)
    if cfg!(target_os = "android") {
        return App::new(showcase::TITLE).run(showcase::ShowcaseOnPhone);
    }
    let state = WindowState::new(
        WindowPlacement::Floating,
        false,
        WindowPosition::PlatformDefault,
        DpSize(showcase::WINDOW_WIDTH.dp(), showcase::WINDOW_HEIGHT.dp()),
    );
    // (The app's title names its caches; its id — Cargo.toml's, its packages' — is what the desktop knows its window
    // by; the window is the app's one, closing it ends the app.) A single instance: started again, the showcase hands
    // its arguments to the one running (its window comes to the front, a kompoz:// address among them opened, the
    // components tab's clipboard section showing the launch) — except a scripted run (KOMPOZ_SCRIPT: a test's), which
    // is always its own.
    let single_instance = std::env::var_os("KOMPOZ_SCRIPT").is_none();
    // (stage 19) `--gpu-backend <name>`: the graphics API asked for (Windows': vulkan, d3d11, software; auto), the
    // platform's order if it can't be had.
    let args: Vec<String> = std::env::args().collect();
    let gpu = args.iter().position(|a| a == "--gpu-backend").and_then(|i| args.get(i + 1));
    let gpu_backend = gpu.and_then(|name| GpuBackend::from_name(name)).unwrap_or_default();
    showcase::set_launch_arguments(&args);
    // (stage 20) Its updates checked by itself (kompoz-updater: KompozR's releases), unless scripted (a test's run).
    showcase::set_automatic_update_checks(single_instance);
    // (stage 20) Its icon — the 256 px one of its manifest's `icons`, embedded: `app_icon!()` — the app's from its
    // start (its notifications', before its window is drawn) and its window's.
    let app = App::new(showcase::TITLE).id(kompoz::app_id!()).icon_bytes(kompoz::app_icon!());
    let app = app.single_instance(single_instance);
    app.gpu_backend(gpu_backend, GpuFallback::Auto).application(single_window_content(
        state,
        true,
        showcase::TITLE.to_string(),
        window_icon(),
        false,
        false,
        true,
        true,
        true,
        false,
        WindowBackdrop::None,
        WindowFrameStyle::None,
        Rc::new(|_: &KeyEvent| false),
        Rc::new(|_: &KeyEvent| false),
        Rc::new(|window: &SingleWindowApplicationScope| {
            let frame = (**window).clone();
            // (KOMPOZ_MEDIA_CHECK=1: the media engine's check on the bundled clips, logged, in the window; see
            // media_check.rs. Asked here, where the environment is the app's: the web's is the page's query, read as
            // the platform starts.)
            kompoz::kompozable_block!({
                let check = showcase::media_check::asked();
                if check {
                    showcase::media_check::MediaCheck();
                }
                if !check {
                    ShowcaseWindow(frame.clone());
                }
            });
        }),
    ))
}

/// The window's icon, KompozR's logo (the 256 px one its packages and its Windows resources carry, `app_icon!()`'s:
/// the platform draws it at the sizes it shows).
fn window_icon() -> Option<Rc<dyn kompoz::ui::draw::Painter>> {
    let bitmap = kompoz::graphics::image::decode_to_image_bitmap(kompoz::app_icon!())?;
    Some(Rc::new(kompoz::ui::draw::BitmapPainter::with_quality(bitmap, kompoz::graphics::FilterQuality::Low)))
}

/// On the web the showcase brings its fonts (fonts/: natively fontconfig's configuration of that directory names
/// them), sans-serif Noto Sans and monospace Noto Sans Mono: the web platform's bundled fonts then aren't added.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
fn web_fonts() {
    use kompoz::text::font::{FontFamilyResolverImpl, GenericFontFamily};
    use std::sync::Arc;
    let collection = FontFamilyResolverImpl::system().collection().clone();
    let fonts: [&'static [u8]; 7] = [
        include_bytes!("../fonts/NotoSans-Regular.ttf"),
        include_bytes!("../fonts/NotoSans-Medium.ttf"),
        include_bytes!("../fonts/NotoSans-Bold.ttf"),
        include_bytes!("../fonts/NotoSansMono-Regular.ttf"),
        include_bytes!("../fonts/NotoSansArabic-Regular.ttf"),
        include_bytes!("../fonts/NotoSansSymbols-Regular.ttf"),
        include_bytes!("../fonts/NotoSansSymbols2-Regular.ttf"),
    ];
    for bytes in fonts {
        collection.register(Arc::new(bytes));
    }
    for generic in [GenericFontFamily::SansSerif, GenericFontFamily::Serif, GenericFontFamily::Cursive] {
        collection.set_generic_families(generic, &["Noto Sans"]);
    }
    collection.set_generic_families(GenericFontFamily::Monospace, &["Noto Sans Mono"]);
}
