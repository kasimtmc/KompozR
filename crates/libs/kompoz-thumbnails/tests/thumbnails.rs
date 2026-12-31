//! The shared thumbnail cache over folders of the test's own (a cache folder and the files it is of; nothing of the
//! user's cache touched): thumbnails written and found again, another app's found, one no longer of its file left
//! out, failures, a file moved and deleted, a removable disk's shared thumbnails, the files' and folders' modes; the
//! URIs checked against GLib's own where Python's GLib binding is on the machine.

use kompoz_thumbnails::freedesktop::{ThumbnailCache, file_uri, md5_hex};
use kompoz_thumbnails::{ThumbnailDetails, ThumbnailError, ThumbnailImage, ThumbnailSize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kompoz-thumbnails-it-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn file(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn cache(&self) -> ThumbnailCache {
        ThumbnailCache::at(self.0.join("cache/thumbnails"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn red(width: u32, height: u32) -> ThumbnailImage {
    ThumbnailImage { width, height, rgba: [200, 10, 10, 255].repeat((width * height) as usize) }
}

/// A PNG as another app writes one (GdkPixbuf's keys as tEXt), of `uri` and `mtime`.
fn others_png(texts: &[(&str, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, 2, 1);
    e.set_color(png::ColorType::Rgb);
    for (k, t) in texts {
        e.add_text_chunk(k.to_string(), t.clone()).unwrap();
    }
    let mut w = e.write_header().unwrap();
    w.write_image_data(&[1, 2, 3, 4, 5, 6]).unwrap();
    w.finish().unwrap();
    out
}

fn mtime(path: &Path) -> i64 {
    std::fs::metadata(path).unwrap().modified().unwrap().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()
        as i64
}

/// The texts of a PNG file, as the png crate reads them.
fn texts_of(path: &Path) -> Vec<(String, String)> {
    let reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap())).read_info().unwrap();
    reader.info().uncompressed_latin1_text.iter().map(|t| (t.keyword.clone(), t.text.clone())).collect()
}

#[test]
fn a_thumbnail_written_is_found_again_and_says_what_the_standard_asks() {
    let s = Scratch::new("save");
    let cache = s.cache();
    let photo = s.file("Pictures/beach day.jpg", b"jpeg bytes");
    assert_eq!(cache.find(&photo, ThumbnailSize::Normal), None);
    let details = ThumbnailDetails {
        mime_type: Some("image/jpeg".into()),
        image_width: Some(4000),
        image_height: Some(3000),
        ..ThumbnailDetails::default()
    };
    let saved = cache.save(&photo, ThumbnailSize::Normal, &red(400, 300), &details).unwrap();
    let uri = file_uri(&photo);
    assert!(uri.ends_with("/Pictures/beach%20day.jpg"), "{uri}");
    let expected = s.0.join("cache/thumbnails/normal").join(format!("{}.png", md5_hex(uri.as_bytes())));
    assert_eq!(saved.path, expected);
    let texts = texts_of(&saved.path);
    let get = |k: &str| texts.iter().find(|(key, _)| key == k).map(|(_, t)| t.clone());
    assert_eq!(get("Thumb::URI"), Some(uri.clone()));
    assert_eq!(get("Thumb::MTime"), Some(mtime(&photo).to_string()));
    assert_eq!(get("Thumb::Size").as_deref(), Some("10"));
    assert_eq!(get("Thumb::Mimetype").as_deref(), Some("image/jpeg"));
    assert_eq!(get("Thumb::Image::Width").as_deref(), Some("4000"));
    assert_eq!(get("Software").as_deref(), Some("KompozR"));
    // Made to fit 128 pixels, its aspect kept.
    let image = saved.image().unwrap();
    assert_eq!((image.width, image.height), (128, 96));
    assert_eq!(&image.rgba[..4], &[200, 10, 10, 255]);
    let found = cache.find(&photo, ThumbnailSize::Normal).unwrap();
    assert_eq!(
        (found.path.clone(), found.uri.clone(), found.mime_type.as_deref()),
        (expected, uri, Some("image/jpeg"))
    );
    assert_eq!((found.image_width, found.image_height), (Some(4000), Some(3000)));
    // Private, written whole (nothing else left beside it).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&found.path), 0o600);
        assert_eq!(mode(&s.0.join("cache/thumbnails/normal")), 0o700);
    }
    let names: Vec<_> =
        std::fs::read_dir(s.0.join("cache/thumbnails/normal")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(names.len(), 1, "{names:?}");
    // Asked for a bigger size: none; a smaller one finds this bigger one.
    assert_eq!(cache.find(&photo, ThumbnailSize::Large), None);
    cache.save(&photo, ThumbnailSize::Large, &red(10, 20), &ThumbnailDetails::default()).unwrap();
    std::fs::remove_file(cache.path_for(&photo, ThumbnailSize::Normal)).unwrap();
    assert_eq!(cache.find(&photo, ThumbnailSize::Normal).unwrap().size, ThumbnailSize::Large);
    assert_eq!(
        cache.save(&photo, ThumbnailSize::Normal, &ThumbnailImage { width: 2, height: 2, rgba: vec![0; 3] }, &details),
        Err(ThumbnailError::InvalidImage)
    );
    assert!(matches!(
        cache.save(&s.0.join("gone.png"), ThumbnailSize::Normal, &red(1, 1), &details),
        Err(ThumbnailError::NotFound(_))
    ));
}

#[test]
fn a_thumbnail_no_longer_of_its_file_is_left_out() {
    let s = Scratch::new("stale");
    let cache = s.cache();
    let doc = s.file("doc.pdf", b"%PDF-1.7");
    cache.save(&doc, ThumbnailSize::Normal, &red(4, 4), &ThumbnailDetails::default()).unwrap();
    assert!(cache.find(&doc, ThumbnailSize::Normal).is_some());
    // Changed: another time.
    let later = SystemTime::now() + Duration::from_secs(120);
    std::fs::File::options().write(true).open(&doc).unwrap().set_modified(later).unwrap();
    assert_eq!(cache.find(&doc, ThumbnailSize::Normal), None);
    // Its time put back but its size changed.
    cache.save(&doc, ThumbnailSize::Normal, &red(4, 4), &ThumbnailDetails::default()).unwrap();
    std::fs::write(&doc, b"%PDF-1.7 and more").unwrap();
    std::fs::File::options().write(true).open(&doc).unwrap().set_modified(later).unwrap();
    assert_eq!(cache.find(&doc, ThumbnailSize::Normal), None, "another size");
    // Another app's thumbnail for another file of the same name's MD5 (its URI not this one's): left out.
    let other =
        others_png(&[("Thumb::URI", "file:///elsewhere.pdf".into()), ("Thumb::MTime", mtime(&doc).to_string())]);
    std::fs::write(cache.path_for(&doc, ThumbnailSize::Normal), other).unwrap();
    assert_eq!(cache.find(&doc, ThumbnailSize::Normal), None);
}

#[test]
fn another_apps_thumbnail_is_read() {
    let s = Scratch::new("others");
    let cache = s.cache();
    let song = s.file("Müzik/şarkı.flac", b"fLaC");
    // As GNOME's thumbnailers write it: no Thumb::Size, a time with a fraction some write.
    let png = others_png(&[
        ("Thumb::URI", file_uri(&song)),
        ("Thumb::MTime", format!("{}.5", mtime(&song))),
        ("Software", "GNOME::ThumbnailFactory".into()),
    ]);
    let at = cache.path_for(&song, ThumbnailSize::Large);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(&at, png).unwrap();
    let found = cache.find(&song, ThumbnailSize::Normal).expect("the bigger one another app made");
    assert_eq!(found.size, ThumbnailSize::Large);
    let image = found.image().unwrap();
    assert_eq!((image.width, image.height, image.rgba), (2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255]));
}

#[test]
fn failures_are_noted_until_the_file_changes() {
    let s = Scratch::new("fail");
    let cache = s.cache();
    let broken = s.file("broken.png", b"not a png");
    assert!(!cache.has_failed(&broken, "raf-0.2"));
    cache.record_failure(&broken, "raf-0.2").unwrap();
    assert!(cache.has_failed(&broken, "raf-0.2"));
    assert!(!cache.has_failed(&broken, "other-1.0"), "another program's own");
    assert!(cache.root().join("fail/raf-0.2").join(format!("{}.png", md5_hex(file_uri(&broken).as_bytes()))).is_file());
    std::fs::File::options()
        .write(true)
        .open(&broken)
        .unwrap()
        .set_modified(SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    assert!(!cache.has_failed(&broken, "raf-0.2"), "changed: tried again");
    assert!(cache.record_failure(&broken, "../x").is_err());
}

#[test]
fn a_file_moved_or_deleted_keeps_its_thumbnails_in_step() {
    let s = Scratch::new("move");
    let cache = s.cache();
    let from = s.file("a/old name.png", b"x");
    cache.save(&from, ThumbnailSize::Normal, &red(2, 2), &ThumbnailDetails::default()).unwrap();
    cache.save(&from, ThumbnailSize::XLarge, &red(2, 2), &ThumbnailDetails::default()).unwrap();
    cache.record_failure(&from, "raf-0.2").unwrap();
    let to = s.0.join("b/new name.png");
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::rename(&from, &to).unwrap();
    cache.moved(&from, &to).unwrap();
    assert!(!cache.path_for(&from, ThumbnailSize::Normal).exists());
    let found = cache.find(&to, ThumbnailSize::Normal).expect("renamed, its URI written anew");
    assert_eq!(found.uri, file_uri(&to));
    assert_eq!(found.image().unwrap().width, 2, "its picture kept");
    assert!(cache.find(&to, ThumbnailSize::XLarge).is_some());
    assert!(!cache.has_failed(&from, "raf-0.2"));
    cache.delete(&to);
    for size in ThumbnailSize::ALL {
        assert!(!cache.path_for(&to, size).exists(), "{size:?}");
    }
}

#[test]
fn a_removable_disks_shared_thumbnails_are_read_first() {
    let s = Scratch::new("shared");
    let cache = s.cache();
    let photo = s.file("usb/DCIM/IMG_0001.JPG", b"jpeg");
    let shared = s.0.join("usb/DCIM/.sh_thumbnails/normal").join(format!("{}.png", md5_hex(b"IMG_0001.JPG")));
    std::fs::create_dir_all(shared.parent().unwrap()).unwrap();
    std::fs::write(
        &shared,
        others_png(&[("Thumb::URI", "IMG_0001.JPG".into()), ("Thumb::MTime", mtime(&photo).to_string())]),
    )
    .unwrap();
    cache.save(&photo, ThumbnailSize::Normal, &red(1, 1), &ThumbnailDetails::default()).unwrap();
    assert_eq!(cache.find(&photo, ThumbnailSize::Normal).unwrap().path, shared);
}

#[test]
fn sizes() {
    assert_eq!(ThumbnailSize::ALL.map(ThumbnailSize::pixels), [128, 256, 512, 1024]);
    assert_eq!(ThumbnailSize::for_pixels(100), ThumbnailSize::Normal);
    assert_eq!(ThumbnailSize::for_pixels(129), ThumbnailSize::Large);
    assert_eq!(ThumbnailSize::for_pixels(4000), ThumbnailSize::XxLarge);
}

/// The URIs are GLib's, as GNOME's apps name a thumbnail (Python's GLib binding asked, where it is installed).
#[test]
fn uris_are_glibs_own() {
    let paths = ["/tmp/a b/ç#%?;[].png", "/home/me/Müzik/İstanbul (1).flac", "/x/!$&'()*+,-.:=@_~\"<>\\^`{|}"];
    for p in paths {
        let asked = std::process::Command::new("python3")
            .args([
                "-c",
                "import sys; from gi.repository import GLib; print(GLib.filename_to_uri(sys.argv[1], None))",
                p,
            ])
            .output();
        let Some(out) = asked.ok().filter(|o| o.status.success()) else {
            println!("  (no Python GLib binding: skipped)");
            return;
        };
        assert_eq!(file_uri(Path::new(p)), String::from_utf8(out.stdout).unwrap().trim(), "{p}");
    }
}

/// The calls' cache set to the test's (the only test here that sets it): written, found, failed, moved, deleted.
#[test]
fn the_calls_use_the_cache_set() {
    let s = Scratch::new("set");
    let photo = s.file("Pictures/dune.jpg", b"photo");
    kompoz_thumbnails::set_thumbnail_cache(Some(s.cache()));
    assert!(kompoz_thumbnails::is_thumbnail_cache_available());
    assert!(kompoz_thumbnails::find_thumbnail(&photo, ThumbnailSize::Normal).is_none());
    let saved =
        kompoz_thumbnails::save_thumbnail(&photo, ThumbnailSize::Normal, &red(4, 4), &ThumbnailDetails::default())
            .unwrap();
    assert!(saved.path.starts_with(s.cache().root()));
    assert_eq!(kompoz_thumbnails::find_thumbnail(&photo, ThumbnailSize::Normal).unwrap().path, saved.path);
    kompoz_thumbnails::record_thumbnail_failure(&photo, "test-1").unwrap();
    assert!(kompoz_thumbnails::has_thumbnail_failed(&photo, "test-1"));
    let moved = s.0.join("Pictures/dune-2.jpg");
    std::fs::rename(&photo, &moved).unwrap();
    kompoz_thumbnails::move_thumbnails(&photo, &moved).unwrap();
    assert!(kompoz_thumbnails::find_thumbnail(&moved, ThumbnailSize::Normal).is_some());
    kompoz_thumbnails::delete_thumbnails(&moved);
    assert!(kompoz_thumbnails::find_thumbnail(&moved, ThumbnailSize::Normal).is_none());
    kompoz_thumbnails::set_thumbnail_cache(None);
}
