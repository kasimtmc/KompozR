//! The wallpaper's colors on Linux: KDE Plasma's config read, and the wallpaper followed as it changes, from a KDE
//! config of the tests' own in a scratch config directory, changed as KConfig does; Yurt's, as the palette file
//! Kilim writes (kilim-palet.toml) changes, a WebP decoded as Kilim would; the watch stopped at once while a
//! big wallpaper's palette is still being worked out. One thread, in sequence. (Stage 20 U2: kompoz-platform's
//! until then.)

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_graphics::Color;
    use kompoz_graphics::material_color::hct::Hct;
    use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
    use kompoz_wallpaper_color_scheme::linux::{
        WallpaperColorScheme, WallpaperOptions, kde_wallpaper_from_config, palette_of,
    };
    use kompoz_wallpaper_color_scheme::palette::{PaletteSource, WallpaperPalette, write_palette_file};
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// A 24-bit BMP of one color.
    fn write_bmp(path: &Path, rgb: u32) {
        write_bmp_sized(path, rgb, 64, 48);
    }

    /// A 24-bit BMP of one color, `w` × `h`.
    fn write_bmp_sized(path: &Path, rgb: u32, w: u32, h: u32) {
        let row = (w * 3).div_ceil(4) * 4;
        let size = 54 + row * h;
        let mut b = vec![0u8; size as usize];
        let mut put = |at: usize, v: u32, n: usize| {
            for i in 0..n {
                b[at + i] = (v >> (8 * i)) as u8;
            }
        };
        put(0, u32::from(b'B') | u32::from(b'M') << 8, 2);
        put(2, size, 4);
        put(10, 54, 4);
        put(14, 40, 4);
        put(18, w, 4);
        put(22, h, 4);
        put(26, 1, 2);
        put(28, 24, 2);
        for y in 0..h {
            for x in 0..w {
                put((54 + y * row + x * 3) as usize, rgb, 3); // little endian: B, G, R
            }
        }
        std::fs::write(path, b).unwrap();
    }

    /// A lossless WebP of one color, 64 × 48: VP8L with no transforms, its five prefix codes of one symbol each (the
    /// color's green, red, blue, alpha; distance 0), so every pixel takes no bits — what libwebp writes for one color.
    fn write_webp(path: &Path, rgb: u32) {
        let (w, h) = (64u32, 48u32);
        let mut bits: Vec<(u32, u32)> = vec![(0x2f, 8), (w - 1, 14), (h - 1, 14), (0, 1), (0, 3)];
        bits.extend([(0, 1), (0, 1), (0, 1)]); // (no transform, no color cache, no meta prefix codes)
        for channel in [(rgb >> 8) & 0xff, (rgb >> 16) & 0xff, rgb & 0xff, 0xff] {
            bits.extend([(1, 1), (0, 1), (1, 1), (channel, 8)]); // (simple, one symbol, 8 bits of it)
        }
        bits.extend([(1, 1), (0, 1), (0, 1), (0, 1)]); // (distance: simple, one symbol, 1 bit of it: 0)
        let mut data = Vec::new();
        let (mut acc, mut n) = (0u64, 0);
        for (value, count) in bits {
            acc |= u64::from(value) << n;
            n += count;
            while n >= 8 {
                data.push(acc as u8);
                acc >>= 8;
                n -= 8;
            }
        }
        if n > 0 {
            data.push(acc as u8);
        }
        let size = data.len() as u32;
        if size % 2 == 1 {
            data.push(0); // (RIFF's padding, not the chunk's)
        }
        let mut file = b"RIFF".to_vec();
        file.extend((4 + 8 + data.len() as u32).to_le_bytes());
        file.extend(b"WEBPVP8L");
        file.extend(size.to_le_bytes());
        file.extend(data);
        std::fs::write(path, file).unwrap();
    }

    fn dirs(d: &str) -> Vec<String> {
        let names: &[&str] = match d {
            "/usr/share/wallpapers/Next/contents/images" => {
                &["1920x1080.png", "5120x2880.png", "800x600.jpg", "screenshot.png"]
            }
            "/usr/share/wallpapers/Next/contents/images_dark" => &["3840x2160.png"],
            _ => &[],
        };
        names.iter().map(|s| s.to_string()).collect()
    }

    pub fn kde_config_is_read() {
        let config = "
[Containments][1]
activityId=
formfactor=2
lastScreen=0
location=4
plugin=org.kde.panel
wallpaperplugin=org.kde.image

[Containments][1][Wallpaper][org.kde.image][General]
Image=/panel.png

[Containments][2]
activityId=other
lastScreen=0
location=0
plugin=org.kde.plasma.folder
wallpaperplugin=org.kde.image

[Containments][2][Wallpaper][org.kde.image][General]
Image=file:///home/me/Other%20Pics/a.jpg

[Containments][3]
activityId=current
lastScreen=1
location=0
wallpaperplugin=org.kde.image

[Containments][3][Wallpaper][org.kde.image][General]
Image=/second-screen.jpg

[Containments][4]
activityId=current
lastScreen=0
location=0
wallpaperplugin=org.kde.image

[Containments][4][Wallpaper][org.kde.image][General]
Image=file:///usr/share/wallpapers/Next/
PreviewImage=/ignored.png
";
        // Every picture is there but those under /missing (a moved or deleted file); /usr/share/wallpapers/* are
        // packages (directories), their pictures listed by `dirs`.
        let is_file = |path: &str| !path.starts_with("/missing") && !path.starts_with("/usr/share/wallpapers/");
        let read = |config: &str, activity: &str, dark: bool| {
            kde_wallpaper_from_config(config, activity, dark, &dirs, &is_file)
        };
        // The first screen's desktop in the current activity; a package: its biggest picture, images_dark when dark.
        assert_eq!(
            read(config, "current", false).as_deref(),
            Some("/usr/share/wallpapers/Next/contents/images/5120x2880.png")
        );
        assert_eq!(
            read(config, "current", true).as_deref(),
            Some("/usr/share/wallpapers/Next/contents/images_dark/3840x2160.png")
        );
        // Another activity's own (a file:// URI, %20 decoded); panels never.
        assert_eq!(read(config, "other", false).as_deref(), Some("/home/me/Other Pics/a.jpg"));
        let no_folder = &config[..config.find("[Containments][4]").unwrap()];
        assert_eq!(read(no_folder, "current", false).as_deref(), Some("/home/me/Other Pics/a.jpg")); // screen 0 beats activity
        let either_order = "[Containments][6]\nactivityId=current\nlastScreen=1\nwallpaperplugin=org.kde.image\n\
                            [Containments][6][Wallpaper][org.kde.image][General]\nImage=/one.jpg\n\
                            [Containments][7]\nactivityId=other\nlastScreen=0\nwallpaperplugin=org.kde.image\n\
                            [Containments][7][Wallpaper][org.kde.image][General]\nImage=/zero.jpg\n";
        assert_eq!(read(either_order, "current", false).as_deref(), Some("/zero.jpg")); // whatever the order they come in
        let panel = "[Containments][1]\nlocation=4\nwallpaperplugin=org.kde.image\n\
                     [Containments][1][Wallpaper][org.kde.image][General]\nImage=/p.png\n";
        assert_eq!(read(panel, "", false), None);
        assert_eq!(read("", "", false), None);
        // A slideshow (another plugin) isn't read.
        let slideshow = "[Containments][5]\nlastScreen=0\nwallpaperplugin=org.kde.slideshow\n\
                         [Containments][5][Wallpaper][org.kde.image][General]\nImage=/x.png\n";
        assert_eq!(read(slideshow, "", false), None);
        // The best desktop's picture isn't there (moved or deleted): the next best desktop's that is.
        let moved = "[Containments][43]\nactivityId=current\nlastScreen=0\nlocation=0\nwallpaperplugin=org.kde.image\n\
                     [Containments][43][Wallpaper][org.kde.image][General]\nImage=file:///missing/moved.jpg\n\
                     [Containments][44]\nactivityId=other\nlastScreen=0\nlocation=0\nwallpaperplugin=org.kde.image\n\
                     [Containments][44][Wallpaper][org.kde.image][General]\nImage=/there.jpg\n";
        assert_eq!(read(moved, "current", false).as_deref(), Some("/there.jpg"));
        // A package without pictures is passed over the same way.
        let empty_package = moved.replace("file:///missing/moved.jpg", "/usr/share/wallpapers/Empty/");
        assert_eq!(read(&empty_package, "current", false).as_deref(), Some("/there.jpg"));
        // No desktop's picture is there (a panel's that is never counts: Plasma doesn't show it): none, for the
        // caller's fallback (Plasma's default).
        let all_moved = "[Containments][23]\nlastScreen=0\nlocation=4\nplugin=org.kde.panel\nwallpaperplugin=org.kde.image\n\
                         [Containments][23][Wallpaper][org.kde.image][General]\nImage=/usr/share/wallpapers/Next/\n\
                         [Containments][43]\nlastScreen=0\nlocation=0\nwallpaperplugin=org.kde.image\n\
                         [Containments][43][Wallpaper][org.kde.image][General]\nImage=file:///missing/moved.jpg\n\
                         [Containments][88]\nlastScreen=1\nlocation=0\nwallpaperplugin=org.kde.image\n\
                         [Containments][88][Wallpaper][org.kde.image][General]\nImage=file:///missing/moved.jpg\n";
        assert_eq!(read(all_moved, "", false), None);
    }

    /// A KDE config showing `image` on the first screen's desktop, written into `home` as KConfig writes one
    /// (another file renamed over it).
    fn write_kde_config(home: &Path, image: &str) {
        write_kde_config_text(
            home,
            &format!(
                "[Containments][9]\nlastScreen=0\nlocation=0\nwallpaperplugin=org.kde.image\n\n\
                 [Containments][9][Wallpaper][org.kde.image][General]\nImage={image}\n"
            ),
        );
    }

    /// A KDE config of this text, written into `home` as KConfig writes one.
    fn write_kde_config_text(home: &Path, text: &str) {
        let tmp = home.join("tmp-appletsrc");
        std::fs::write(&tmp, text).unwrap();
        std::fs::rename(&tmp, home.join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap();
    }

    /// The wallpaper changed while the app runs: told by inotify, once the change settled.
    pub fn wallpaper_changes_are_followed() {
        let home = std::env::temp_dir().join(format!("kompoz-wallpaper-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let (red, blue, blue2) = (home.join("red.bmp"), home.join("blue.bmp"), home.join("blue2.bmp"));
        write_bmp(&red, 0xD32F2F);
        write_bmp(&blue, 0x1976D2);
        write_bmp(&blue2, 0x1976D2);
        let write_config = |image: &str| write_kde_config(&home, image);
        write_config(red.to_str().unwrap());
        let notified = Arc::new(AtomicUsize::new(0));
        let n = notified.clone();
        let options = WallpaperOptions { config_home: home.clone(), desktop: "KDE".into(), enabled: true };
        let colors = WallpaperColorScheme::new(
            false,
            Arc::new(move || {
                n.fetch_add(1, Ordering::SeqCst);
            }),
            options,
        );
        assert!(colors.listening());
        let wait_for = |done: &dyn Fn() -> bool| {
            for _ in 0..100 {
                if done() {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        };
        let hue_near = |rgb: u32| {
            let hue = Hct::from_color(DynamicTonalPalette::from_seed(Color::hex(rgb)).accent1[8]).hue();
            let colors = &colors;
            move || colors.palette().is_some_and(|p| (Hct::from_color(p.accent1[8]).hue() - hue).abs() < 8.0)
        };
        assert!(wait_for(&hue_near(0xD32F2F)));
        assert_eq!(colors.wallpaper_palette().map(|p| p.source), Some(PaletteSource::Wallpaper), "a picture's");
        let t0 = Instant::now();
        write_config(&format!("file://{}", blue.display()));
        assert!(wait_for(&hue_near(0x1976D2)));
        let seen = t0.elapsed();
        // By inotify, after the change settled (not by looking again a while later).
        assert!(seen >= Duration::from_millis(250) && seen < Duration::from_secs(3), "{seen:?}");
        // Another file with the same colors: not notified, the palette being the same.
        notified.store(0, Ordering::SeqCst);
        write_config(blue2.to_str().unwrap());
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(notified.load(Ordering::SeqCst), 0);
        // The first screen's desktop's picture isn't there (moved or deleted): the other desktop's, which is.
        write_kde_config_text(
            &home,
            &format!(
                "[Containments][43]\nlastScreen=0\nlocation=0\nwallpaperplugin=org.kde.image\n\
                 [Containments][43][Wallpaper][org.kde.image][General]\nImage={}\n\
                 [Containments][88]\nlastScreen=1\nlocation=0\nwallpaperplugin=org.kde.image\n\
                 [Containments][88][Wallpaper][org.kde.image][General]\nImage={}\n",
                home.join("no-such-picture.jpg").display(),
                red.display()
            ),
        );
        assert!(wait_for(&hue_near(0xD32F2F)));
        // The config deleted: none, told by inotify as a write is (not by looking again a while later); written
        // again: its picture's.
        let t0 = Instant::now();
        std::fs::remove_file(home.join("plasma-org.kde.plasma.desktop-appletsrc")).unwrap();
        assert!(wait_for(&|| colors.palette().is_none()), "the config deleted");
        let seen = t0.elapsed();
        assert!(seen >= Duration::from_millis(250) && seen < Duration::from_secs(3), "{seen:?}");
        write_config(blue.to_str().unwrap());
        assert!(wait_for(&hue_near(0x1976D2)));
        // A file that isn't a picture: none.
        let not_a_picture = home.join("not-a-picture.png");
        std::fs::write(&not_a_picture, "not a picture").unwrap();
        write_config(not_a_picture.to_str().unwrap());
        assert!(wait_for(&|| colors.palette().is_none()));
        // Off: nothing.
        let off = WallpaperOptions { config_home: home.clone(), desktop: "KDE".into(), enabled: false };
        let none = WallpaperColorScheme::new(false, Arc::new(|| {}), off);
        assert!(!none.listening() && none.palette().is_none());
        drop(colors);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Yurt's palette (`XDG_CURRENT_DESKTOP` naming Yurt) followed as Kilim writes its palette file, from a scratch
    /// config directory: its yurt/ directory made after the watch started, the file written there (whole, renamed
    /// over: `write_palette_file`) as Kilim writes it — a WebP wallpaper's palette, a chosen color's, KompozR's default,
    /// none — then broken, deleted, moved away, its directory deleted and made again, moved away and another made
    /// (each told by inotify, in the time a write is); and no picture is ever decoded on Yurt (a `gorsel` in kilim.toml
    /// beside it changes nothing). Another desktop with the same directory reads none of it.
    pub fn yurt_palette_file_is_followed() {
        let home = std::env::temp_dir().join(format!("kompoz-wallpaper-yurt-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let red = home.join("kırmızı.webp");
        write_webp(&red, 0xD32F2F);
        // (The WebP decodes, its color the one written: the palette Kilim takes of it.)
        let red_palette = palette_of(red.to_str().unwrap()).expect("the WebP's palette");
        let red_seed = Hct::from_color(DynamicTonalPalette::from_seed(Color::hex(0xD32F2F)).accent1[8]).hue();
        assert!((Hct::from_color(red_palette.accent1[8]).hue() - red_seed).abs() < 8.0);

        let options = WallpaperOptions { config_home: home.clone(), desktop: "Yurt".into(), enabled: true };
        let notified = Arc::new(AtomicUsize::new(0));
        let n = notified.clone();
        let colors = WallpaperColorScheme::new(
            false,
            Arc::new(move || {
                n.fetch_add(1, Ordering::SeqCst);
            }),
            options,
        );
        assert!(colors.listening());
        let wait_for = |done: &dyn Fn() -> bool| {
            for _ in 0..60 {
                if done() {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        };
        // No file yet: no palette.
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(colors.wallpaper_palette(), None);
        // Its settings directory made after the watch started, then the file written in it: told by inotify (in 3
        // seconds, not the 30 of looking again).
        std::fs::create_dir(home.join("yurt")).unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let file = home.join("yurt/kilim-palet.toml");
        let path = file.to_str().unwrap();
        // (A picture Kilim draws, named in its own settings: never read here.)
        std::fs::write(home.join("yurt/kilim.toml"), format!("gorsel = \"{}\"\n", red.display())).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(colors.wallpaper_palette(), None, "kilim.toml's picture isn't decoded");
        let wallpaper = WallpaperPalette { palette: red_palette, source: PaletteSource::Wallpaper };
        let t0 = Instant::now();
        write_palette_file(path, Some(&wallpaper)).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette() == Some(wallpaper)), "the wallpaper's palette");
        assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());
        assert_eq!(colors.palette(), Some(red_palette));
        // The user's color, the default, then none.
        let green = Color::hex(0x2E7D32);
        let chosen =
            WallpaperPalette { palette: DynamicTonalPalette::from_seed(green), source: PaletteSource::Chosen(green) };
        write_palette_file(path, Some(&chosen)).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette() == Some(chosen)), "the chosen color's");
        let google_blue = Color::from_argb(kompoz_graphics::material_color::wallpaper::GOOGLE_BLUE);
        let default =
            WallpaperPalette { palette: DynamicTonalPalette::from_seed(google_blue), source: PaletteSource::Default };
        write_palette_file(path, Some(&default)).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette() == Some(default)), "the default");
        // (The same palette again: not told again.)
        notified.store(0, Ordering::SeqCst);
        write_palette_file(path, Some(&default)).unwrap();
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(notified.load(Ordering::SeqCst), 0);
        // (The same palette from another source: told, the source being another.)
        let same_as_wallpaper = WallpaperPalette { source: PaletteSource::Wallpaper, ..default };
        write_palette_file(path, Some(&same_as_wallpaper)).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette() == Some(same_as_wallpaper)), "the source changed");
        write_palette_file(path, None).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette().is_none()), "none written");
        // Back to one, then broken (another version, then not the format), then gone: none each time.
        for broken in ["version = 2\nsource = \"default\"\n", "not a palette"] {
            write_palette_file(path, Some(&wallpaper)).unwrap();
            assert!(wait_for(&|| colors.wallpaper_palette() == Some(wallpaper)));
            let tmp = home.join("yurt/tmp");
            std::fs::write(&tmp, broken).unwrap();
            std::fs::rename(&tmp, &file).unwrap();
            assert!(wait_for(&|| colors.wallpaper_palette().is_none()), "{broken}");
        }
        write_palette_file(path, Some(&wallpaper)).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette() == Some(wallpaper)));
        // Deleted (Kilim gone, or the setting reset): none, told by inotify as a write is (in 3 seconds, not the 30 of
        // looking again).
        let t0 = Instant::now();
        std::fs::remove_file(&file).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette().is_none()), "deleted");
        assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());
        // Moved away (renamed to another name): none the same way.
        write_palette_file(path, Some(&wallpaper)).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette() == Some(wallpaper)));
        let t0 = Instant::now();
        std::fs::rename(&file, home.join("yurt/kilim-palet.toml.old")).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette().is_none()), "moved away");
        assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());
        // Its settings directory deleted whole, then made again and the file written in it: none, then the palette,
        // each in 3 seconds (the directory watched again once made again).
        write_palette_file(path, Some(&wallpaper)).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette() == Some(wallpaper)));
        let t0 = Instant::now();
        std::fs::remove_dir_all(home.join("yurt")).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette().is_none()), "its directory deleted");
        assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());
        std::fs::create_dir(home.join("yurt")).unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let t0 = Instant::now();
        write_palette_file(path, Some(&chosen)).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette() == Some(chosen)), "its directory made again");
        assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());
        // Its settings directory moved away, another made where it was: the one moved away no longer read, the new
        // one's file followed.
        let moved = home.join("yurt-moved");
        std::fs::rename(home.join("yurt"), &moved).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette().is_none()), "its directory moved away");
        std::fs::create_dir(home.join("yurt")).unwrap();
        std::thread::sleep(Duration::from_millis(700));
        write_palette_file(path, Some(&default)).unwrap();
        assert!(wait_for(&|| colors.wallpaper_palette() == Some(default)), "a new directory where it was");
        notified.store(0, Ordering::SeqCst);
        let moved_file = moved.join("kilim-palet.toml");
        write_palette_file(moved_file.to_str().unwrap(), Some(&wallpaper)).unwrap();
        std::thread::sleep(Duration::from_millis(1000));
        assert_eq!(colors.wallpaper_palette(), Some(default), "the moved directory's file isn't read");
        assert_eq!(notified.load(Ordering::SeqCst), 0);
        drop(colors);

        // Another desktop: Yurt's palette file isn't read (no wallpaper of its own there: none).
        write_palette_file(path, Some(&wallpaper)).unwrap();
        let other = WallpaperOptions { config_home: home.clone(), desktop: "Sway".into(), enabled: true };
        let colors = WallpaperColorScheme::new(false, Arc::new(|| {}), other);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(colors.wallpaper_palette(), None);
        drop(colors);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The app quits while a big wallpaper's palette is being worked out (decoding it takes seconds in a debug build,
    /// most of it in one call): the desktop's services stop at once all the same, the palette never told. And the
    /// wallpaper changed meanwhile: the new one's palette comes without waiting for the big one's.
    pub fn stopping_never_waits_for_a_palette() {
        let home = std::env::temp_dir().join(format!("kompoz-wallpaper-stop-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let big = home.join("big.bmp");
        write_bmp_sized(&big, 0x1976D2, 4000, 3000);
        write_kde_config(&home, big.to_str().unwrap());
        // How long its palette takes here (else the stop below would prove nothing).
        let t0 = Instant::now();
        assert!(palette_of(big.to_str().unwrap()).is_some());
        let alone = t0.elapsed();
        println!("  the big wallpaper's palette alone: {alone:?}");
        if alone < Duration::from_millis(300) {
            println!("  (too quick to stop while it is being worked out: an optimized build)");
            let _ = std::fs::remove_dir_all(&home);
            return;
        }

        let notified = Arc::new(AtomicUsize::new(0));
        let n = notified.clone();
        let options = WallpaperOptions { config_home: home.clone(), desktop: "KDE".into(), enabled: true };
        let watch = WallpaperColorScheme::new(
            false,
            Arc::new(move || {
                n.fetch_add(1, Ordering::SeqCst);
            }),
            options,
        );
        std::thread::sleep(Duration::from_millis(100)); // (its palette being worked out)
        let t0 = Instant::now();
        drop(watch);
        let stopping = t0.elapsed();
        println!("  stopped in {stopping:?}");
        assert!(stopping < Duration::from_millis(100), "stopping took {stopping:?}");
        assert_eq!(notified.load(Ordering::SeqCst), 0, "the palette came before the stop: nothing was proved");
        // Never told afterwards either (its result goes nowhere).
        std::thread::sleep(alone + Duration::from_millis(300));
        assert_eq!(notified.load(Ordering::SeqCst), 0);

        // Changed while the big one's is being worked out: that one stops, the new one's is told.
        let red = home.join("red.bmp");
        write_bmp(&red, 0xD32F2F);
        let options = WallpaperOptions { config_home: home.clone(), desktop: "KDE".into(), enabled: true };
        let colors = WallpaperColorScheme::new(false, Arc::new(|| {}), options);
        std::thread::sleep(Duration::from_millis(100));
        let start = Instant::now();
        write_kde_config(&home, red.to_str().unwrap());
        let mut hue = None;
        while start.elapsed() < Duration::from_secs(5) && hue.is_none() {
            hue = colors.palette().map(|p| Hct::from_color(p.accent1[8]).hue());
            std::thread::sleep(Duration::from_millis(20));
        }
        let took = start.elapsed();
        let red_hue = Hct::from_color(DynamicTonalPalette::from_seed(Color::hex(0xD32F2F)).accent1[8]).hue();
        let hue = hue.expect("the new wallpaper's palette");
        assert!((hue - red_hue).abs() < 8.0, "the red one's palette, not the big blue one's: hue {hue}");
        assert!(took < alone, "the red one waited for the big one: {took:?} (the big one's alone: {alone:?})");
        let t0 = Instant::now();
        drop(colors);
        assert!(t0.elapsed() < Duration::from_millis(100), "stopping took {:?}", t0.elapsed());
        let _ = std::fs::remove_dir_all(&home);
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        let tests: &[(&str, fn())] = &[
            ("kde_config_is_read", linux::kde_config_is_read),
            ("wallpaper_changes_are_followed", linux::wallpaper_changes_are_followed),
            ("yurt_palette_file_is_followed", linux::yurt_palette_file_is_followed),
            ("stopping_never_waits_for_a_palette", linux::stopping_never_waits_for_a_palette),
        ];
        kompoz_test_runner::run(tests);
    }
}
