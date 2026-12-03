//! The desktop's downloads (Nucleus's `MediaDownloads.jvm` and `OfflineDownloader`): one directory per media under
//! the app's data directory (`<id>/download.meta` and the files), fetched with the platform's HTTP client
//! ([`crate::http`]) on two worker threads. A file is fetched by ranges of 4 MiB — so that a pause stops it within
//! one, a resume (or the app started again) goes on from what is stored, and progress moves; an adaptive stream
//! ([`crate::streaming`]'s formats: HLS, DASH, Smooth Streaming) is stored with everything its manifest references,
//! each resource whole, the manifest rewritten to the stored names (the format's [`StorePlan`]); a resource already
//! stored isn't fetched again on a resume. A stored file plays from its path; a stored stream through the loopback
//! server ([`crate::loopback`]'s `offline` route), which serves its directory.

use crate::downloads::{DownloadState, DownloadsBackend, MediaDownload};
use crate::http::{fetch, local_path};
use crate::loopback::{LoopbackRequest, LoopbackResponse, content_type_of, loopback_url, register_loopback_route};
use crate::streaming::{StreamingFormat, extension_of, streaming_format_for};
use kompoz_coroutines::{MutableStateFlow, StateFlow};
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How much of a file one request fetches.
pub const CHUNK: u64 = 4 * 1024 * 1024;
/// Downloads running at once.
const WORKERS: usize = 2;
/// The meta file of a stored media.
const META: &str = "download.meta";
/// How often progress is told (and written down).
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// What stops a running download.
const RUN: u8 = 0;
const PAUSE: u8 = 1;
const REMOVE: u8 = 2;

struct Control {
    stop: AtomicU8,
}

#[derive(Default)]
struct Jobs {
    running: BTreeMap<String, Arc<Control>>,
    queue: VecDeque<String>,
    headers: BTreeMap<String, BTreeMap<String, String>>,
}

struct Inner {
    root: PathBuf,
    state: MutableStateFlow<Vec<MediaDownload>>,
    jobs: Mutex<Jobs>,
}

/// The desktop's downloads backend.
#[derive(Clone)]
pub struct FileDownloads {
    inner: Arc<Inner>,
}

pub use crate::downloads::id_of;

/// The meta file: `key=value` lines, `\n` and `\\` escaped.
fn escape(v: &str) -> String {
    v.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Meta {
    uri: String,
    state: String,
    bytes: i64,
    total: i64,
    error: Option<String>,
    entry: Option<String>,
    headers: BTreeMap<String, String>,
}

impl Meta {
    fn write(&self, dir: &Path) {
        let mut text =
            format!("uri={}\nstate={}\nbytes={}\ntotal={}\n", escape(&self.uri), self.state, self.bytes, self.total);
        if let Some(e) = &self.error {
            text.push_str(&format!("error={}\n", escape(e)));
        }
        if let Some(e) = &self.entry {
            text.push_str(&format!("entry={}\n", escape(e)));
        }
        for (k, v) in &self.headers {
            text.push_str(&format!("header.{}={}\n", escape(k), escape(v)));
        }
        // (written whole then renamed: a crash leaves the old one or the new one)
        let temp = dir.join(format!("{META}.new"));
        if std::fs::write(&temp, text).is_ok() {
            let _ = std::fs::rename(&temp, dir.join(META));
        }
    }

    fn read(dir: &Path) -> Option<Meta> {
        let text = std::fs::read_to_string(dir.join(META)).ok()?;
        let mut m = Meta { total: -1, ..Meta::default() };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = unescape(v);
            match k {
                "uri" => m.uri = v,
                "state" => m.state = v,
                "bytes" => m.bytes = v.parse().unwrap_or(0),
                "total" => m.total = v.parse().unwrap_or(-1),
                "error" => m.error = Some(v),
                "entry" => m.entry = Some(v),
                other => {
                    if let Some(name) = other.strip_prefix("header.") {
                        m.headers.insert(unescape(name), v);
                    }
                }
            }
        }
        (!m.uri.is_empty()).then_some(m)
    }
}

fn state_name(s: DownloadState) -> &'static str {
    match s {
        DownloadState::QUEUED => "QUEUED",
        DownloadState::DOWNLOADING => "DOWNLOADING",
        DownloadState::PAUSED => "PAUSED",
        DownloadState::COMPLETED => "COMPLETED",
        DownloadState::FAILED => "FAILED",
    }
}

/// Where downloads are kept by default: `KOMPOZ_MEDIA_DOWNLOADS_DIR`, else the platform's data directory of the app
/// (`$XDG_DATA_HOME/<app>` or `~/.local/share/<app>` on Linux, `~/Library/Application Support/<app>` on macOS,
/// `%LOCALAPPDATA%\<app>` on Windows), `media-downloads` in it (Nucleus's place).
pub fn default_downloads_dir(app_id: &str) -> Option<PathBuf> {
    let var = |v: &str| std::env::var_os(v).filter(|s| !s.is_empty()).map(PathBuf::from);
    if let Some(dir) = var("KOMPOZ_MEDIA_DOWNLOADS_DIR") {
        return Some(dir);
    }
    let app: String = app_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') || !c.is_ascii() { c } else { '_' })
        .collect();
    let app = if app.is_empty() || app.starts_with('.') { format!("app{app}") } else { app };
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library").join("Application Support")
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local").join("share")))?
    };
    Some(base.join(app).join("media-downloads"))
}

impl FileDownloads {
    /// Downloads kept under `root` (made when first written), what was stored there before listed: a download the
    /// app quit during is paused.
    pub fn new(root: PathBuf) -> FileDownloads {
        let mut list = Vec::new();
        if let Ok(dirs) = std::fs::read_dir(&root) {
            for dir in dirs.flatten() {
                let Some(meta) = Meta::read(&dir.path()) else { continue };
                let state = match meta.state.as_str() {
                    "COMPLETED" => DownloadState::COMPLETED,
                    "FAILED" => DownloadState::FAILED,
                    _ => DownloadState::PAUSED,
                };
                list.push(MediaDownload {
                    uri: meta.uri.clone(),
                    state,
                    bytes_downloaded: meta.bytes,
                    total_bytes: meta.total,
                    error: if state == DownloadState::FAILED { meta.error.clone() } else { None },
                });
            }
        }
        list.sort_by(|a, b| a.uri.cmp(&b.uri));
        let inner = Arc::new(Inner { root, state: MutableStateFlow::new(list), jobs: Mutex::new(Jobs::default()) });
        let served = Arc::downgrade(&inner);
        register_loopback_route(
            "offline",
            Arc::new(move |r: &LoopbackRequest| match served.upgrade() {
                Some(inner) => serve(&inner.root, r),
                None => LoopbackResponse::status(404, "no downloads"),
            }),
        );
        FileDownloads { inner }
    }

    /// Where `uri` is stored.
    pub fn directory_of(&self, uri: &str) -> PathBuf {
        self.inner.root.join(id_of(uri))
    }
}

/// A stored file of the `offline` route: `<id>/<name>`, nothing outside the downloads' directory.
fn serve(root: &Path, r: &LoopbackRequest) -> LoopbackResponse {
    let Some((id, name)) = r.path.split_once('/').filter(|_| !r.path.contains('\\')) else {
        return LoopbackResponse::status(404, "no such file");
    };
    if id.is_empty() || name.is_empty() || name.split('/').any(|p| p == ".." || p == ".") {
        return LoopbackResponse::status(404, "no such file");
    }
    let path = root.join(id).join(name);
    if !path.is_file() {
        return LoopbackResponse::status(404, "no such file");
    }
    LoopbackResponse::file(content_type_of(name), path)
}

impl Inner {
    fn current(&self, uri: &str) -> Option<MediaDownload> {
        self.state.value().into_iter().find(|d| d.uri == uri)
    }

    /// Sets `download` in the list (its place kept), unless it was removed meanwhile (`only_if_listed`).
    fn update(&self, download: MediaDownload, only_if_listed: bool) {
        self.state.update(|list| {
            let mut list = list.clone();
            match list.iter_mut().find(|d| d.uri == download.uri) {
                Some(d) => *d = download.clone(),
                None if !only_if_listed => list.push(download.clone()),
                None => {}
            }
            list
        });
    }

    fn write_meta(&self, d: &MediaDownload, entry: Option<String>, headers: &BTreeMap<String, String>) {
        let dir = self.root.join(id_of(&d.uri));
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let entry = entry.or_else(|| Meta::read(&dir).and_then(|m| m.entry));
        Meta {
            uri: d.uri.clone(),
            state: state_name(d.state).into(),
            bytes: d.bytes_downloaded,
            total: d.total_bytes,
            error: d.error.clone(),
            entry,
            headers: headers.clone(),
        }
        .write(&dir);
    }

    /// Starts the queued downloads there is room for.
    fn pump(self: &Arc<Self>) {
        loop {
            let (uri, control, headers) = {
                let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
                if jobs.running.len() >= WORKERS {
                    return;
                }
                let Some(uri) = jobs.queue.pop_front() else { return };
                let control = Arc::new(Control { stop: AtomicU8::new(RUN) });
                jobs.running.insert(uri.clone(), control.clone());
                let headers = jobs.headers.get(&uri).cloned().unwrap_or_default();
                (uri, control, headers)
            };
            let inner = self.clone();
            let spawned = std::thread::Builder::new().name("kompoz-media-download".into()).spawn({
                let (uri, control) = (uri.clone(), control.clone());
                move || {
                    inner.run(&uri, &headers, &control);
                    inner.jobs.lock().unwrap_or_else(|e| e.into_inner()).running.remove(&uri);
                    inner.pump();
                }
            });
            if spawned.is_err() {
                self.jobs.lock().unwrap_or_else(|e| e.into_inner()).running.remove(&uri);
                self.update(
                    MediaDownload {
                        error: Some("no thread to download on".into()),
                        ..MediaDownload::new(uri, DownloadState::FAILED)
                    },
                    true,
                );
                return;
            }
        }
    }

    fn run(&self, uri: &str, headers: &BTreeMap<String, String>, control: &Control) {
        let dir = self.root.join(id_of(uri));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.finish_failed(uri, headers, &format!("{}: {e}", dir.display()), 0);
            return;
        }
        let before = self.current(uri).map_or(0, |d| d.bytes_downloaded.max(0));
        let mut d = MediaDownload { bytes_downloaded: before, ..MediaDownload::new(uri, DownloadState::DOWNLOADING) };
        d.total_bytes = self.current(uri).map_or(-1, |c| c.total_bytes);
        self.update(d.clone(), true);
        self.write_meta(&d, None, headers);
        let header_list: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let mut job = Job {
            inner: self,
            uri,
            dir: &dir,
            headers: &header_list,
            control,
            stored: 0,
            total: -1,
            told: Instant::now(),
        };
        let result = match streaming_format_for(uri) {
            Some(format) => job.store_stream(format.as_ref()),
            None => job.store_file(),
        };
        let (stored, total) = (job.stored, job.total);
        match control.stop.load(Ordering::Acquire) {
            REMOVE => {
                let _ = std::fs::remove_dir_all(&dir);
            }
            PAUSE => {
                let d = MediaDownload {
                    bytes_downloaded: stored,
                    total_bytes: total,
                    ..MediaDownload::new(uri, DownloadState::PAUSED)
                };
                self.update(d.clone(), true);
                self.write_meta(&d, None, headers);
            }
            _ => match result {
                Ok(entry) => {
                    let bytes = directory_size(&dir) as i64;
                    let d = MediaDownload {
                        bytes_downloaded: bytes,
                        total_bytes: bytes,
                        ..MediaDownload::new(uri, DownloadState::COMPLETED)
                    };
                    self.write_meta(&d, Some(entry), headers);
                    self.update(d, true);
                }
                Err(e) => self.finish_failed(uri, headers, &e, stored),
            },
        }
    }

    fn finish_failed(&self, uri: &str, headers: &BTreeMap<String, String>, error: &str, stored: i64) {
        crate::TaggedLogger::new("MediaDownloads").w(|| format!("download of {uri} failed: {error}"));
        let d = MediaDownload {
            bytes_downloaded: stored,
            error: Some(error.to_string()),
            ..MediaDownload::new(uri, DownloadState::FAILED)
        };
        self.update(d.clone(), true);
        self.write_meta(&d, None, headers);
    }
}

fn directory_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n != META && !n.to_string_lossy().ends_with(".part")) {
                total += e.metadata().map_or(0, |m| m.len());
            }
        }
    }
    total
}

/// One running download.
struct Job<'a> {
    inner: &'a Inner,
    uri: &'a str,
    dir: &'a Path,
    headers: &'a [(String, String)],
    control: &'a Control,
    /// Bytes stored so far.
    stored: i64,
    total: i64,
    told: Instant,
}

impl Job<'_> {
    fn stopped(&self) -> Result<(), String> {
        match self.control.stop.load(Ordering::Acquire) {
            RUN => Ok(()),
            _ => Err("stopped".into()),
        }
    }

    fn progress(&mut self, force: bool) {
        if !force && self.told.elapsed() < PROGRESS_EVERY {
            return;
        }
        self.told = Instant::now();
        if self.control.stop.load(Ordering::Acquire) == RUN {
            let d = MediaDownload {
                bytes_downloaded: self.stored,
                total_bytes: self.total,
                ..MediaDownload::new(self.uri, DownloadState::DOWNLOADING)
            };
            self.inner.update(d, true);
        }
    }

    /// A safe path in the media's directory for `name` (a stored name: `r3.m4s`, `QualityLevels(1)/Fragments(…)`).
    fn path_of(&self, name: &str) -> Result<PathBuf, String> {
        if name.is_empty() || name.contains('\\') || name.split('/').any(|p| p.is_empty() || p == ".." || p == ".") {
            return Err(format!("a stored name out of its folder: {name}"));
        }
        Ok(self.dir.join(name))
    }

    /// `url` stored as `name`, by ranges, from what a `.part` of it already holds (a resume).
    fn save(&mut self, url: &str, name: &str) -> Result<(), String> {
        let path = self.path_of(name)?;
        if path.is_file() {
            // (stored on an earlier run)
            self.stored += path.metadata().map_or(0, |m| m.len()) as i64;
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let part = PathBuf::from(format!("{}.part", path.display()));
        if let Some(local) = local_path(url) {
            std::fs::copy(&local, &part).map_err(|e| format!("{}: {e}", local.display()))?;
            self.stored += part.metadata().map_or(0, |m| m.len()) as i64;
            return std::fs::rename(&part, &path).map_err(|e| e.to_string());
        }
        let client = crate::http::media_http().ok_or("no HTTP client on this platform")?;
        let mut have = part.metadata().map_or(0, |m| m.len());
        self.stored += have as i64;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&part)
            .map_err(|e| format!("{}: {e}", part.display()))?;
        loop {
            self.stopped()?;
            let r = client.get(url, self.headers, Some((have, Some(have + CHUNK - 1))))?;
            match r.status {
                206 => {
                    file.write_all(&r.body).map_err(|e| e.to_string())?;
                    have += r.body.len() as u64;
                    self.stored += r.body.len() as i64;
                    let total = r.total_length;
                    if self.total < 0 && name.starts_with("media") {
                        self.total = total.map_or(-1, |t| t as i64);
                    }
                    self.progress(false);
                    if r.body.is_empty() || total.is_some_and(|t| have >= t) || (r.body.len() as u64) < CHUNK {
                        break;
                    }
                }
                200 => {
                    // The whole of it at once (a server without ranges): what was there before is replaced.
                    self.stored -= have as i64;
                    drop(file);
                    std::fs::write(&part, &r.body).map_err(|e| e.to_string())?;
                    self.stored += r.body.len() as i64;
                    if name.starts_with("media") {
                        self.total = r.body.len() as i64;
                    }
                    break;
                }
                // (asked past its end: it was whole already)
                416 if have > 0 => break,
                status => return Err(format!("HTTP {status} for {url}")),
            }
        }
        self.progress(true);
        std::fs::rename(&part, &path).map_err(|e| e.to_string())
    }

    /// A plain file: one entry, `media<ext>`.
    fn store_file(&mut self) -> Result<String, String> {
        let name = format!("media{}", extension_of(self.uri));
        let uri = self.uri.to_string();
        self.save(&uri, &name)?;
        Ok(name)
    }

    /// An adaptive stream: its manifest and everything it references (HLS's media playlists read the same way), the
    /// stored names given in order (`p<n>.m3u8` for playlists, `r<n><ext>` for the rest: Nucleus's), so that a resume
    /// names them alike.
    fn store_stream(&mut self, format: &dyn StreamingFormat) -> Result<String, String> {
        let entry = format.stored_manifest_name().to_string();
        let mut counter = 0u32;
        let uri = self.uri.to_string();
        self.store_manifest(format, &uri, &entry, &mut counter)?;
        Ok(entry)
    }

    fn store_manifest(
        &mut self,
        format: &dyn StreamingFormat,
        url: &str,
        name: &str,
        counter: &mut u32,
    ) -> Result<(), String> {
        self.stopped()?;
        let (bytes, final_url) = fetch(url, self.headers, None)?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let mut namer = |absolute: &str, manifest: bool| {
            *counter += 1;
            if manifest { format!("p{counter}.m3u8") } else { format!("r{counter}{}", extension_of(absolute)) }
        };
        let plan = format.store_plan(&text, &final_url, &mut namer)?;
        for resource in &plan.resources {
            self.stopped()?;
            if resource.manifest {
                self.store_manifest(format, &resource.url, &resource.name, counter)?;
            } else {
                self.save(&resource.url, &resource.name)?;
            }
        }
        let path = self.path_of(name)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, plan.text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))
    }
}

impl DownloadsBackend for FileDownloads {
    fn downloads(&self) -> StateFlow<Vec<MediaDownload>> {
        self.inner.state.as_state_flow()
    }

    fn download(&self, uri: &str, headers: &BTreeMap<String, String>) {
        let existing = self.inner.current(uri);
        match existing.as_ref().map(|d| d.state) {
            Some(DownloadState::QUEUED | DownloadState::DOWNLOADING | DownloadState::COMPLETED) => return,
            Some(DownloadState::FAILED) => {
                // (a failed download starts over, as Nucleus's)
                let _ = std::fs::remove_dir_all(self.directory_of(uri));
            }
            _ => {}
        }
        self.enqueue(uri, headers.clone(), existing.filter(|d| d.state == DownloadState::PAUSED));
    }

    fn pause(&self, uri: &str) {
        let mut jobs = self.inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(control) = jobs.running.get(uri) {
            control.stop.store(PAUSE, Ordering::Release);
            return;
        }
        if let Some(at) = jobs.queue.iter().position(|q| q == uri) {
            jobs.queue.remove(at);
            let headers = jobs.headers.get(uri).cloned().unwrap_or_default();
            drop(jobs);
            let d = MediaDownload {
                state: DownloadState::PAUSED,
                ..self.inner.current(uri).unwrap_or_else(|| MediaDownload::new(uri, DownloadState::PAUSED))
            };
            self.inner.update(d.clone(), true);
            self.inner.write_meta(&d, None, &headers);
        }
    }

    fn resume(&self, uri: &str) {
        let Some(existing) = self.inner.current(uri) else { return };
        if !matches!(existing.state, DownloadState::PAUSED | DownloadState::FAILED) {
            return;
        }
        let headers = Meta::read(&self.directory_of(uri)).map(|m| m.headers).unwrap_or_default();
        self.enqueue(uri, headers, Some(existing));
    }

    fn remove(&self, uri: &str) {
        {
            let mut jobs = self.inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(control) = jobs.running.get(uri) {
                control.stop.store(REMOVE, Ordering::Release);
            }
            jobs.queue.retain(|q| q != uri);
            jobs.headers.remove(uri);
        }
        let _ = std::fs::remove_dir_all(self.directory_of(uri));
        self.inner.state.update(|list| list.iter().filter(|d| d.uri != uri).cloned().collect());
    }

    fn stored_uri(&self, uri: &str) -> Option<String> {
        if self.inner.current(uri)?.state != DownloadState::COMPLETED {
            return None;
        }
        let dir = self.directory_of(uri);
        let entry = Meta::read(&dir)?.entry?;
        if !dir.join(&entry).is_file() {
            return None;
        }
        if streaming_format_for(uri).is_some() {
            loopback_url("offline", &format!("{}/{entry}", id_of(uri))).ok()
        } else {
            Some(dir.join(entry).to_string_lossy().into_owned())
        }
    }
}

impl FileDownloads {
    fn enqueue(&self, uri: &str, headers: BTreeMap<String, String>, kept: Option<MediaDownload>) {
        let d = MediaDownload {
            state: DownloadState::QUEUED,
            error: None,
            ..kept.unwrap_or_else(|| MediaDownload::new(uri, DownloadState::QUEUED))
        };
        self.inner.write_meta(&d, None, &headers);
        {
            let mut jobs = self.inner.jobs.lock().unwrap_or_else(|e| e.into_inner());
            if jobs.running.contains_key(uri) || jobs.queue.iter().any(|q| q == uri) {
                return;
            }
            jobs.headers.insert(uri.to_string(), headers);
            jobs.queue.push_back(uri.to_string());
        }
        self.inner.update(d, false);
        self.inner.pump();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_round_trips() {
        let dir = std::env::temp_dir().join(format!("kompoz-meta-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut headers = BTreeMap::new();
        headers.insert("Authorization".to_string(), "Bearer a=b\nc".to_string());
        let m = Meta {
            uri: "https://h/a=b.m3u8".into(),
            state: "PAUSED".into(),
            bytes: 5,
            total: -1,
            error: Some("x\\y".into()),
            entry: Some("index.m3u8".into()),
            headers,
        };
        m.write(&dir);
        assert_eq!(Meta::read(&dir), Some(m));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(id_of("a"), id_of("a"));
        assert_ne!(id_of("a"), id_of("b"));
        assert_eq!(id_of("a").len(), 16);
    }
}
