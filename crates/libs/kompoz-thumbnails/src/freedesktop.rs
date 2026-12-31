//! The freedesktop.org Thumbnail Managing Standard (0.9), as GNOME's and KDE's file managers keep it: a folder of
//! thumbnails (`$XDG_CACHE_HOME/thumbnails`, `~/.cache/thumbnails` where it is unset) with a folder for each size
//! (`normal` 128, `large` 256, `x-large` 512, `xx-large` 1024 pixels), each thumbnail a PNG named by the MD5 of its
//! file's URI (lower-case hex), its `tEXt` keys saying of what (`Thumb::URI`, `Thumb::MTime`; `Thumb::Size`,
//! `Thumb::Mimetype`, `Software`, `Thumb::Image::Width` …): valid only while the file's modification time (and size,
//! where it says one) are still those. Failures go under `fail/<program>/` (a thumbnail of the keys alone), so that
//! a program doesn't try again a file it couldn't make one of until the file changes.
//!
//! Written as the standard asks: into a file of its own beside the thumbnail, then renamed (another program never
//! reads half a thumbnail), the folders `0700` and the files `0600` (another user never sees what the user's files
//! look like). A removable disk's shared thumbnails (`.sh_thumbnails/<size>/` beside the file, named by the MD5 of its
//! name alone) are read first; nothing is written there.
//!
//! A file's URI is GLib's (`g_filename_to_uri`): `file://` and its absolute path, every byte that isn't a letter, a
//! digit or one of `!$&'()*+,-./:=@_~` percent-encoded (upper-case hex) — so GNOME's, KDE's and KompozR's apps name
//! a file's thumbnail alike. On Windows it is GLib's there: the backslashes slashes, a slash before the drive letter
//! (`C:\a b.png` is `file:///C:/a%20b.png`).

use crate::{Thumbnail, ThumbnailDetails, ThumbnailError, ThumbnailImage, ThumbnailSize, png_text};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

/// The keys the standard names.
const URI: &str = "Thumb::URI";
const MTIME: &str = "Thumb::MTime";
const SIZE: &str = "Thumb::Size";
const MIME: &str = "Thumb::Mimetype";
const SOFTWARE: &str = "Software";
const IMAGE_WIDTH: &str = "Thumb::Image::Width";
const IMAGE_HEIGHT: &str = "Thumb::Image::Height";
const PAGES: &str = "Thumb::Document::Pages";
const MOVIE_LENGTH: &str = "Thumb::Movie::Length";

/// The characters a file's URI keeps as they are (GLib's for a path; besides letters and digits).
const KEPT: &[u8] = b"!$&'()*+,-./:=@_~";

/// `path`'s `file://` URI, as GLib makes it (the path made absolute, its links not followed; on Windows its
/// backslashes slashes and a slash before its drive letter).
pub fn file_uri(path: &Path) -> String {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    // (GLib's g_escape_file_uri: Windows' separators made slashes, then a slash first where the path has none)
    let slashed = |&b: &u8| if cfg!(windows) && b == b'\\' { b'/' } else { b };
    let bytes: Vec<u8> = full.as_os_str().as_encoded_bytes().iter().map(slashed).collect();
    let mut uri = String::from(if bytes.first() == Some(&b'/') { "file://" } else { "file:///" });
    for b in bytes {
        if b.is_ascii_alphanumeric() || KEPT.contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

/// The lower-case hex of `bytes`' MD5: a thumbnail's file name without `.png`.
pub fn md5_hex(bytes: &[u8]) -> String {
    kompoz_crypto::md5::md5(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A file's modification time (whole seconds since 1970) and size.
fn stamp(path: &Path) -> Result<(i64, u64), ThumbnailError> {
    let meta = std::fs::metadata(path).map_err(|_| ThumbnailError::NotFound(path.to_path_buf()))?;
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    Ok((mtime, meta.len()))
}

/// A thumbnail's `Thumb::MTime` (a whole number of seconds; a fraction some write left out).
fn mtime_of(text: &str) -> Option<i64> {
    let whole = text.split('.').next()?;
    whole.trim().parse().ok()
}

/// A folder made (and its parents), `0700` where it is new.
fn private_dir(dir: &Path) -> Result<(), ThumbnailError> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir).map_err(|e| ThumbnailError::Failed(format!("{}: {e}", dir.display())))
}

/// `bytes` written to `to` as the standard asks: a file of its own beside it (`0600`), synced, renamed over it.
fn write_atomically(to: &Path, bytes: &[u8]) -> Result<(), ThumbnailError> {
    use std::io::Write;
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = to.parent().ok_or_else(|| ThumbnailError::Failed("no folder".into()))?;
    private_dir(dir)?;
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let part = dir.join(format!(".{name}.{}-{}.part", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let failed = |e: std::io::Error| ThumbnailError::Failed(format!("{}: {e}", to.display()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&part).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(e) = written.and_then(|_| std::fs::rename(&part, to)) {
        let _ = std::fs::remove_file(&part);
        return Err(failed(e));
    }
    Ok(())
}

/// Pixels fit in `max` pixels square, the aspect kept (each one the mean of those it covers, weighed by their alpha);
/// as they are where they fit.
fn fitted(image: &ThumbnailImage, max: u32) -> ThumbnailImage {
    let (w, h) = (image.width, image.height);
    if w <= max && h <= max {
        return image.clone();
    }
    let scale = max as f64 / w.max(h) as f64;
    let (nw, nh) = (((w as f64 * scale).round() as u32).max(1), ((h as f64 * scale).round() as u32).max(1));
    let mut rgba = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        let (y0, y1) = ((y * h / nh) as usize, (((y + 1) * h).div_ceil(nh)) as usize);
        for x in 0..nw {
            let (x0, x1) = ((x * w / nw) as usize, (((x + 1) * w).div_ceil(nw)) as usize);
            let mut sum = [0u64; 4];
            for sy in y0..y1.min(h as usize) {
                for sx in x0..x1.min(w as usize) {
                    let p = &image.rgba[(sy * w as usize + sx) * 4..][..4];
                    let a = p[3] as u64;
                    sum[0] += p[0] as u64 * a;
                    sum[1] += p[1] as u64 * a;
                    sum[2] += p[2] as u64 * a;
                    sum[3] += a;
                }
            }
            let count = ((y1.min(h as usize) - y0) * (x1.min(w as usize) - x0)).max(1) as u64;
            if sum[3] == 0 {
                rgba.extend([0, 0, 0, 0]);
            } else {
                let c = |s: u64| ((s + sum[3] / 2) / sum[3]) as u8;
                rgba.extend([c(sum[0]), c(sum[1]), c(sum[2]), ((sum[3] + count / 2) / count) as u8]);
            }
        }
    }
    ThumbnailImage { width: nw, height: nh, rgba }
}

/// A PNG of `image` with `texts` (8-bit RGBA, default compression).
fn encode(image: &ThumbnailImage, texts: &[(&str, String)]) -> Result<Vec<u8>, ThumbnailError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let failed = |e: png::EncodingError| ThumbnailError::Failed(format!("PNG: {e}"));
    for (k, t) in texts {
        if t.chars().all(|c| (c as u32) < 0x100) {
            encoder.add_text_chunk(k.to_string(), t.clone()).map_err(failed)?;
        } else {
            encoder.add_itxt_chunk(k.to_string(), t.clone()).map_err(failed)?;
        }
    }
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&image.rgba).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

/// The thumbnails of a folder of them (the user's: [`ThumbnailCache::session`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThumbnailCache {
    root: PathBuf,
}

impl ThumbnailCache {
    /// The thumbnails under `root` (its `normal/`, `large/` … `fail/`).
    pub fn at(root: impl Into<PathBuf>) -> ThumbnailCache {
        ThumbnailCache { root: root.into() }
    }

    /// The user's: `$XDG_CACHE_HOME/thumbnails`, else `~/.cache/thumbnails`; none without either.
    pub fn session() -> Option<ThumbnailCache> {
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".cache")))?;
        Some(ThumbnailCache::at(cache.join("thumbnails")))
    }

    /// Its folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where the thumbnail of `size` of the file at `path` is (or would be).
    pub fn path_for(&self, path: &Path, size: ThumbnailSize) -> PathBuf {
        self.root.join(size.folder()).join(format!("{}.png", md5_hex(file_uri(path).as_bytes())))
    }

    /// Where `program`'s failure for the file at `path` is noted.
    fn failure_path(&self, path: &Path, program: &str) -> PathBuf {
        self.root.join("fail").join(program).join(format!("{}.png", md5_hex(file_uri(path).as_bytes())))
    }

    /// The thumbnail at `file` (of the size `size`), where it is of the file of `uri` as it is now (`mtime`,
    /// `length`): its keys say so.
    fn valid(file: &Path, size: ThumbnailSize, uri: Option<&str>, mtime: i64, length: u64) -> Option<Thumbnail> {
        let bytes = std::fs::read(file).ok()?;
        let texts = png_text::texts(&bytes)?;
        let get = |key: &str| texts.iter().find(|(k, _)| k == key).map(|(_, t)| t.as_str());
        let their_uri = get(URI);
        if let Some(uri) = uri
            && their_uri != Some(uri)
        {
            return None;
        }
        if mtime_of(get(MTIME)?)? != mtime {
            return None;
        }
        if let Some(size) = get(SIZE)
            && size.trim().parse::<u64>().ok() != Some(length)
        {
            return None;
        }
        let number = |key: &str| get(key).and_then(|v| v.trim().parse::<u32>().ok());
        Some(Thumbnail {
            path: file.to_path_buf(),
            size,
            uri: their_uri.unwrap_or_default().to_string(),
            mime_type: get(MIME).map(String::from),
            image_width: number(IMAGE_WIDTH),
            image_height: number(IMAGE_HEIGHT),
        })
    }

    /// The thumbnail of `size` of the file at `path` that is still its own (made of it as it is now), or a bigger
    /// one's (the next size up first) where there is none of that size; a removable disk's shared thumbnails first.
    /// None where there is none (or the file isn't there).
    pub fn find(&self, path: &Path, size: ThumbnailSize) -> Option<Thumbnail> {
        let (mtime, length) = stamp(path).ok()?;
        let uri = file_uri(path);
        let name = md5_hex(uri.as_bytes());
        let shared = |s: ThumbnailSize| -> Option<Thumbnail> {
            let file_name = path.file_name()?;
            let dir = std::path::absolute(path).ok()?.parent()?.join(".sh_thumbnails").join(s.folder());
            let file = dir.join(format!("{}.png", md5_hex(file_name.as_encoded_bytes())));
            // (a shared thumbnail's URI is its file's name, or none: its place is the file's folder)
            let found = Self::valid(&file, s, None, mtime, length)?;
            let names_it =
                found.uri.is_empty() || found.uri.as_bytes() == file_name.as_encoded_bytes() || found.uri == uri;
            names_it.then_some(found)
        };
        ThumbnailSize::ALL.iter().filter(|s| **s >= size).find_map(|&s| {
            shared(s).or_else(|| {
                Self::valid(&self.root.join(s.folder()).join(format!("{name}.png")), s, Some(&uri), mtime, length)
            })
        })
    }

    /// `image` written as the thumbnail of `size` of the file at `path` (made smaller to fit where it is bigger, its
    /// aspect kept), with the keys of the file as it is now and `details`; what is there replaced.
    pub fn save(
        &self,
        path: &Path,
        size: ThumbnailSize,
        image: &ThumbnailImage,
        details: &ThumbnailDetails,
    ) -> Result<Thumbnail, ThumbnailError> {
        image.check()?;
        let (mtime, length) = stamp(path)?;
        let uri = file_uri(path);
        let fitted = fitted(image, size.pixels());
        let mut texts = vec![(URI, uri.clone()), (MTIME, mtime.to_string()), (SIZE, length.to_string())];
        if let Some(m) = &details.mime_type {
            texts.push((MIME, m.clone()));
        }
        texts.push((SOFTWARE, details.software.clone().unwrap_or_else(|| "KompozR".to_string())));
        if let Some(w) = details.image_width {
            texts.push((IMAGE_WIDTH, w.to_string()));
        }
        if let Some(h) = details.image_height {
            texts.push((IMAGE_HEIGHT, h.to_string()));
        }
        if let Some(p) = details.pages {
            texts.push((PAGES, p.to_string()));
        }
        if let Some(l) = details.movie_length {
            texts.push((MOVIE_LENGTH, l.to_string()));
        }
        let to = self.path_for(path, size);
        write_atomically(&to, &encode(&fitted, &texts)?)?;
        Ok(Thumbnail {
            path: to,
            size,
            uri,
            mime_type: details.mime_type.clone(),
            image_width: details.image_width,
            image_height: details.image_height,
        })
    }

    /// `program` (its name and version, as the standard asks: `kompozr-raf-0.2`) couldn't make a thumbnail of the
    /// file at `path`: noted, so that it doesn't try again until the file changes.
    pub fn record_failure(&self, path: &Path, program: &str) -> Result<(), ThumbnailError> {
        if program.is_empty() || program.contains('/') || program.starts_with('.') {
            return Err(ThumbnailError::Failed(format!("{program:?} isn't a program's name")));
        }
        let (mtime, _) = stamp(path)?;
        let empty = ThumbnailImage { width: 1, height: 1, rgba: vec![0, 0, 0, 0] };
        let texts = [(URI, file_uri(path)), (MTIME, mtime.to_string()), (SOFTWARE, program.to_string())];
        write_atomically(&self.failure_path(path, program), &encode(&empty, &texts)?)
    }

    /// Whether `program` noted that it couldn't make a thumbnail of the file at `path` as it is now.
    pub fn has_failed(&self, path: &Path, program: &str) -> bool {
        let Ok((mtime, length)) = stamp(path) else { return false };
        let file = self.failure_path(path, program);
        // (a failure has no size: only its URI and time)
        Self::valid(&file, ThumbnailSize::Normal, Some(&file_uri(path)), mtime, length).is_some()
    }

    /// Every thumbnail of the file `path` was (of every size, every program's failures) deleted: the file is gone.
    pub fn delete(&self, path: &Path) {
        let name = format!("{}.png", md5_hex(file_uri(path).as_bytes()));
        for s in ThumbnailSize::ALL {
            let _ = std::fs::remove_file(self.root.join(s.folder()).join(&name));
        }
        if let Ok(programs) = std::fs::read_dir(self.root.join("fail")) {
            for p in programs.flatten() {
                let _ = std::fs::remove_file(p.path().join(&name));
            }
        }
    }

    /// The thumbnails of the file at `from` made those of the file at `to` (it was moved or renamed there, its
    /// time kept): each renamed with its `Thumb::URI` written anew; those of `to` there before replaced, a failure
    /// noted of `from` forgotten.
    pub fn moved(&self, from: &Path, to: &Path) -> Result<(), ThumbnailError> {
        let old = format!("{}.png", md5_hex(file_uri(from).as_bytes()));
        let uri = file_uri(to);
        let new = format!("{}.png", md5_hex(uri.as_bytes()));
        for s in ThumbnailSize::ALL {
            let dir = self.root.join(s.folder());
            let Ok(bytes) = std::fs::read(dir.join(&old)) else { continue };
            match png_text::with_texts(&bytes, &[(URI, &uri)]) {
                Some(changed) => write_atomically(&dir.join(&new), &changed)?,
                None => {
                    let _ = std::fs::remove_file(dir.join(&new));
                }
            }
            let _ = std::fs::remove_file(dir.join(&old));
        }
        if let Ok(programs) = std::fs::read_dir(self.root.join("fail")) {
            for p in programs.flatten() {
                let _ = std::fs::remove_file(p.path().join(&old));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_are_glibs() {
        #[cfg(not(windows))]
        {
            assert_eq!(file_uri(Path::new("/home/me/a b/ç#%?.png")), "file:///home/me/a%20b/%C3%A7%23%25%3F.png");
            assert_eq!(file_uri(Path::new("/x/!$&'()*+,-.:=@_~;[]")), "file:///x/!$&'()*+,-.:=@_~%3B%5B%5D");
        }
        // GLib's on Windows: the backslashes slashes, a slash before the drive letter (a share's path after four).
        #[cfg(windows)]
        {
            assert_eq!(file_uri(Path::new(r"C:\home\me\a b\ç#%?.png")), "file:///C:/home/me/a%20b/%C3%A7%23%25%3F.png");
            assert_eq!(file_uri(Path::new(r"D:\x\!$&'()*+,-.=@_~;[]")), "file:///D:/x/!$&'()*+,-.=@_~%3B%5B%5D");
            assert_eq!(file_uri(Path::new(r"\\server\share\a.png")), "file:////server/share/a.png");
        }
        // The standard's own example: file:///home/jens/photos/me.png's MD5.
        assert_eq!(md5_hex(b"file:///home/jens/photos/me.png"), "c6ee772d9e49320e97ec29a7eb5b1697");
    }

    #[test]
    fn a_big_picture_is_fitted() {
        let image = ThumbnailImage { width: 4, height: 2, rgba: [255, 0, 0, 255].repeat(8) };
        let f = fitted(&image, 2);
        assert_eq!((f.width, f.height), (2, 1));
        assert_eq!(f.rgba, [255, 0, 0, 255, 255, 0, 0, 255]);
        let small = ThumbnailImage { width: 1, height: 1, rgba: vec![1, 2, 3, 4] };
        assert_eq!(fitted(&small, 128), small);
    }

    #[test]
    fn a_times_fraction_is_left_out() {
        assert_eq!(mtime_of("1700000000"), Some(1700000000));
        assert_eq!(mtime_of("1700000000.25"), Some(1700000000));
        assert_eq!(mtime_of("x"), None);
    }
}
