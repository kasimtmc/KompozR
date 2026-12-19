//! (stage 17 V6a) The web's downloads (Nucleus's `MediaDownloads.web`): each media's files in Cache Storage (cache
//! `kompoz-media-downloads`, keyed `https://kompoz-offline.invalid/<id>/<name>`), the list in `localStorage`. An
//! adaptive stream is stored as the desktop's is (kompoz-media-engine's formats' store plans: every variant,
//! rendition and segment, the manifest rewritten to the stored names) and played by KompozR's stream player from the
//! cache; a file by the element from a blob of it. A resource already in the cache isn't fetched again: a pause stops
//! between two, a resume (or the page opened again) goes on from there.

use kompoz_media_engine::downloads::{DownloadState, MediaDownload};

/// Where a stored media's files are kept: their keys' prefix.
pub(crate) fn key_prefix(uri: &str) -> String {
    format!("https://kompoz-offline.invalid/{}/", kompoz_media_engine::downloads::id_of(uri))
}

/// The list as `localStorage` keeps it: a line each — state, bytes, total, entry, headers (`name=value` joined by
/// U+0001), URI (tabs never appear in the others).
pub(crate) fn write_index(list: &[(MediaDownload, String, Vec<(String, String)>)]) -> String {
    list.iter()
        .map(|(d, entry, headers)| {
            let state = match d.state {
                DownloadState::COMPLETED => "COMPLETED",
                DownloadState::FAILED => "FAILED",
                _ => "PAUSED",
            };
            let headers: Vec<String> = headers.iter().map(|(k, v)| format!("{k}={v}")).collect();
            format!("{state}\t{}\t{}\t{entry}\t{}\t{}", d.bytes_downloaded, d.total_bytes, headers.join("\u{1}"), d.uri)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The list read back: a download the page was closed during is paused.
pub(crate) fn read_index(text: &str) -> Vec<(MediaDownload, String, Vec<(String, String)>)> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.splitn(6, '\t').collect();
            if f.len() < 6 {
                return None;
            }
            let state = match f[0] {
                "COMPLETED" => DownloadState::COMPLETED,
                "FAILED" => DownloadState::FAILED,
                _ => DownloadState::PAUSED,
            };
            let headers = f[4]
                .split('\u{1}')
                .filter_map(|h| h.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
                .collect();
            let d = MediaDownload {
                uri: f[5].to_string(),
                state,
                bytes_downloaded: f[1].parse().unwrap_or(0),
                total_bytes: f[2].parse().unwrap_or(-1),
                error: (state == DownloadState::FAILED).then(|| "interrupted".to_string()),
            };
            Some((d, f[3].to_string(), headers))
        })
        .collect()
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(crate) use page::{install, stored};

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod page {
    use super::*;
    use crate::web::player::page::job;
    use crate::web::stream::parse_fetch;
    use crate::web::sys;
    use kompoz_coroutines::{CoroutineContext, CoroutineScope, Dispatcher, MutableStateFlow, StateFlow};
    use kompoz_media_engine::downloads::{DownloadsBackend, set_downloads_backend};
    use kompoz_media_engine::streaming::{StreamingFormat, extension_of, streaming_format_for};
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, HashMap};
    use std::rc::Rc;
    use std::sync::Arc;

    const INDEX_KEY: &str = "kompoz-media-downloads";
    const RUN: u8 = 0;
    const PAUSE: u8 = 1;
    const REMOVE: u8 = 2;

    /// One download running: what stops it.
    struct Running {
        stop: Rc<Cell<u8>>,
        _scope: CoroutineScope,
    }

    kompoz_runtime::tls::thread_local! {
        static RUNNING: RefCell<HashMap<String, Running>> = RefCell::new(HashMap::new());
        /// Each download's stored entry (its manifest's name or its file's) and headers.
        static EXTRA: RefCell<HashMap<String, (String, Vec<(String, String)>)>> = RefCell::new(HashMap::new());
    }

    /// The web's downloads (the list a flow any thread may read; what runs lives on the page's thread).
    struct WebDownloads {
        state: MutableStateFlow<Vec<MediaDownload>>,
    }

    fn backend() -> Option<Arc<WebDownloads>> {
        kompoz_runtime::tls::thread_local! {
            static ME: RefCell<Option<Arc<WebDownloads>>> = const { RefCell::new(None) };
        }
        ME.with(|m| {
            if m.borrow().is_none() {
                let index =
                    sys::storage_get(INDEX_KEY).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                let mut list = Vec::new();
                for (d, entry, headers) in read_index(&index) {
                    EXTRA.with(|e| e.borrow_mut().insert(d.uri.clone(), (entry, headers)));
                    list.push(d);
                }
                *m.borrow_mut() = Some(Arc::new(WebDownloads { state: MutableStateFlow::new(list) }));
            }
            m.borrow().clone()
        })
    }

    /// The web's downloads, set as the platform starts.
    pub(crate) fn install() {
        if let Some(b) = backend() {
            set_downloads_backend(Some(b));
        }
    }

    /// Where `uri`'s stored copy plays from: its entry's key, and whether it's a stream (played by the stream player
    /// from the cache) rather than a file.
    pub(crate) fn stored(uri: &str) -> Option<(String, bool)> {
        let b = backend()?;
        let done = b.state.value().iter().any(|d| d.uri == uri && d.state == DownloadState::COMPLETED);
        let entry = EXTRA.with(|e| e.borrow().get(uri).map(|x| x.0.clone()))?;
        (done && !entry.is_empty())
            .then(|| (format!("{}{entry}", key_prefix(uri)), streaming_format_for(uri).is_some()))
    }

    impl WebDownloads {
        fn current(&self, uri: &str) -> Option<MediaDownload> {
            self.state.value().into_iter().find(|d| d.uri == uri)
        }

        fn set(&self, d: MediaDownload) {
            self.state.update(|list| {
                let mut list = list.clone();
                match list.iter_mut().find(|x| x.uri == d.uri) {
                    Some(x) => *x = d.clone(),
                    None => list.push(d.clone()),
                }
                list
            });
            if d.state != DownloadState::DOWNLOADING {
                self.save();
            }
        }

        fn save(&self) {
            let list: Vec<(MediaDownload, String, Vec<(String, String)>)> = self
                .state
                .value()
                .into_iter()
                .map(|d| {
                    let (entry, headers) = EXTRA.with(|e| e.borrow().get(&d.uri).cloned()).unwrap_or_default();
                    (d, entry, headers)
                })
                .collect();
            sys::storage_set(INDEX_KEY, write_index(&list).as_bytes());
        }

        fn start(self: &Arc<Self>, uri: &str, headers: Vec<(String, String)>, kept: Option<MediaDownload>) {
            if RUNNING.with(|r| r.borrow().contains_key(uri)) {
                return;
            }
            EXTRA.with(|e| {
                let mut e = e.borrow_mut();
                let entry = e.get(uri).map(|x| x.0.clone()).unwrap_or_default();
                e.insert(uri.to_string(), (entry, headers.clone()));
            });
            let d = MediaDownload {
                state: DownloadState::QUEUED,
                error: None,
                ..kept.unwrap_or_else(|| MediaDownload::new(uri, DownloadState::QUEUED))
            };
            self.set(d);
            let stop = Rc::new(Cell::new(RUN));
            let scope = CoroutineScope::new_supervisor(&Dispatcher::main(), CoroutineContext::new());
            let (me, uri_owned, stop_job) = (self.clone(), uri.to_string(), stop.clone());
            scope.launch(async move {
                me.run(&uri_owned, &headers, &stop_job).await;
                RUNNING.with(|r| r.borrow_mut().remove(&uri_owned));
            });
            RUNNING.with(|r| r.borrow_mut().insert(uri.to_string(), Running { stop, _scope: scope }));
        }

        async fn run(&self, uri: &str, headers: &[(String, String)], stop: &Cell<u8>) {
            let prefix = key_prefix(uri);
            let mut job = Store {
                me: self,
                uri,
                prefix: prefix.clone(),
                headers: headers.iter().map(|(k, v)| format!("{k}\t{v}")).collect::<Vec<_>>().join("\n"),
                stop,
                // (a resume: what was stored before is counted; resources already in the cache are skipped)
                stored: self.current(uri).map_or(0, |d| d.bytes_downloaded.max(0)),
                total: -1,
            };
            self.set(MediaDownload {
                bytes_downloaded: job.stored,
                ..MediaDownload::new(uri, DownloadState::DOWNLOADING)
            });
            let result = match streaming_format_for(uri) {
                Some(format) => job.stream(format.as_ref()).await,
                None => job.file().await,
            };
            match stop.get() {
                REMOVE => {
                    let p = prefix.clone();
                    job_done(move |id| sys::store_delete(id, &p)).await;
                }
                PAUSE => {
                    self.set(MediaDownload {
                        bytes_downloaded: job.stored,
                        ..MediaDownload::new(uri, DownloadState::PAUSED)
                    });
                }
                _ => match result {
                    Ok(entry) => {
                        EXTRA.with(|e| {
                            if let Some(x) = e.borrow_mut().get_mut(uri) {
                                x.0 = entry;
                            }
                        });
                        let bytes = job.stored;
                        self.set(MediaDownload {
                            bytes_downloaded: bytes,
                            total_bytes: bytes,
                            ..MediaDownload::new(uri, DownloadState::COMPLETED)
                        });
                    }
                    Err(e) => {
                        kompoz_platform_sys::system::log(&format!("kompoz: download of {uri} failed: {e}"));
                        self.set(MediaDownload {
                            bytes_downloaded: job.stored,
                            error: Some(e),
                            ..MediaDownload::new(uri, DownloadState::FAILED)
                        });
                    }
                },
            }
        }
    }

    /// Runs `work` on the page's thread, in a scope the downloads keep for such chores (a cache cleared).
    fn chore(work: impl std::future::Future<Output = ()> + 'static) {
        kompoz_runtime::tls::thread_local! {
            static CHORES: CoroutineScope = CoroutineScope::new_supervisor(&Dispatcher::main(), CoroutineContext::new());
        }
        CHORES.with(|c| {
            c.launch(work);
        });
    }

    async fn job_done(start: impl FnOnce(u32)) -> Option<Vec<u8>> {
        job(|id| {
            start(id);
            true
        })
        .await
    }

    /// One download running.
    struct Store<'a> {
        me: &'a WebDownloads,
        uri: &'a str,
        prefix: String,
        headers: String,
        stop: &'a Cell<u8>,
        stored: i64,
        total: i64,
    }

    impl Store<'_> {
        fn stopped(&self) -> Result<(), String> {
            if self.stop.get() == RUN { Ok(()) } else { Err("stopped".into()) }
        }

        async fn get(&self, url: &str) -> Result<(String, Vec<u8>), String> {
            let (url, headers) = (url.to_string(), self.headers.clone());
            let bytes = job_done(|id| sys::stream_fetch(id, &url, &headers, -1.0, -1.0, false))
                .await
                .ok_or_else(|| format!("{url}: the server cannot be reached"))?;
            let (status, _, answered, body) = parse_fetch(&bytes).ok_or("a fetch the page answered wrongly")?;
            if !(200..300).contains(&status) {
                return Err(format!("HTTP {status} for {url}"));
            }
            Ok((answered, body.to_vec()))
        }

        async fn put(&self, name: &str, data: &[u8]) -> Result<(), String> {
            let key = format!("{}{name}", self.prefix);
            let ok = job_done(|id| sys::store_put(id, &key, data)).await;
            if ok.as_deref() == Some(&[1]) { Ok(()) } else { Err(format!("Cache Storage refused {name} (full?)")) }
        }

        async fn has(&self, name: &str) -> bool {
            let key = format!("{}{name}", self.prefix);
            job_done(|id| sys::store_has(id, &key)).await.as_deref() == Some(&[1])
        }

        fn progress(&self) {
            if self.stop.get() == RUN {
                self.me.set(MediaDownload {
                    bytes_downloaded: self.stored,
                    total_bytes: self.total,
                    ..MediaDownload::new(self.uri, DownloadState::DOWNLOADING)
                });
            }
        }

        async fn save(&mut self, url: &str, name: &str) -> Result<(), String> {
            self.stopped()?;
            if self.has(name).await {
                return Ok(());
            }
            let (_, body) = self.get(url).await?;
            self.put(name, &body).await?;
            self.stored += body.len() as i64;
            self.progress();
            Ok(())
        }

        async fn file(&mut self) -> Result<String, String> {
            let name = format!("media{}", extension_of(self.uri));
            let uri = self.uri.to_string();
            self.save(&uri, &name).await?;
            Ok(name)
        }

        async fn stream(&mut self, format: &dyn StreamingFormat) -> Result<String, String> {
            let entry = format.stored_manifest_name().to_string();
            let mut counter = 0u32;
            // (each playlist read, its plan made; what it names stored; playlists it names read the same way)
            let mut manifests: Vec<(String, String)> = vec![(self.uri.to_string(), entry.clone())];
            let mut texts: BTreeMap<String, String> = BTreeMap::new();
            while let Some((url, name)) = manifests.pop() {
                self.stopped()?;
                let (answered, body) = self.get(&url).await?;
                let text = String::from_utf8_lossy(&body).into_owned();
                let mut namer = |absolute: &str, manifest: bool| {
                    counter += 1;
                    if manifest { format!("p{counter}.m3u8") } else { format!("r{counter}{}", extension_of(absolute)) }
                };
                let plan = format.store_plan(&text, &answered, &mut namer)?;
                for r in &plan.resources {
                    if r.manifest {
                        manifests.push((r.url.clone(), r.name.clone()));
                    } else {
                        self.save(&r.url, &r.name).await?;
                    }
                }
                texts.insert(name, plan.text);
            }
            // The manifests last, the entry the very last: a stored copy is whole once its entry is there.
            for (name, text) in texts.iter().filter(|(n, _)| **n != entry) {
                self.put(name, text.as_bytes()).await?;
            }
            if let Some(text) = texts.get(&entry) {
                self.put(&entry, text.as_bytes()).await?;
            }
            Ok(entry)
        }
    }

    impl DownloadsBackend for WebDownloads {
        fn downloads(&self) -> StateFlow<Vec<MediaDownload>> {
            self.state.as_state_flow()
        }

        fn download(&self, uri: &str, headers: &BTreeMap<String, String>) {
            let Some(me) = backend() else { return };
            let existing = me.current(uri);
            match existing.as_ref().map(|d| d.state) {
                Some(DownloadState::QUEUED | DownloadState::DOWNLOADING | DownloadState::COMPLETED) => return,
                Some(DownloadState::FAILED) => {
                    // (a failed download starts over)
                    let prefix = key_prefix(uri);
                    chore(async move {
                        job_done(move |id| sys::store_delete(id, &prefix)).await;
                    });
                }
                _ => {}
            }
            let headers: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            me.start(uri, headers, existing.filter(|d| d.state == DownloadState::PAUSED));
        }

        fn pause(&self, uri: &str) {
            RUNNING.with(|r| {
                if let Some(run) = r.borrow().get(uri) {
                    run.stop.set(PAUSE);
                }
            });
        }

        fn resume(&self, uri: &str) {
            let Some(me) = backend() else { return };
            let Some(existing) = me.current(uri) else { return };
            if !matches!(existing.state, DownloadState::PAUSED | DownloadState::FAILED) {
                return;
            }
            let headers = EXTRA.with(|e| e.borrow().get(uri).map(|x| x.1.clone())).unwrap_or_default();
            me.start(uri, headers, Some(existing));
        }

        fn remove(&self, uri: &str) {
            let running = RUNNING.with(|r| {
                r.borrow().get(uri).map(|run| {
                    run.stop.set(REMOVE);
                })
            });
            if running.is_none() {
                let prefix = key_prefix(uri);
                chore(async move {
                    job_done(move |id| sys::store_delete(id, &prefix)).await;
                });
            }
            EXTRA.with(|e| e.borrow_mut().remove(uri));
            self.state.update(|list| list.iter().filter(|d| d.uri != uri).cloned().collect());
            if let Some(me) = backend() {
                me.save();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_reads_back() {
        let d = MediaDownload {
            uri: "https://h/a.m3u8".into(),
            state: DownloadState::COMPLETED,
            bytes_downloaded: 10,
            total_bytes: 10,
            error: None,
        };
        let running = MediaDownload {
            uri: "https://h/b.mpd".into(),
            state: DownloadState::DOWNLOADING,
            bytes_downloaded: 3,
            total_bytes: -1,
            error: None,
        };
        let text = write_index(&[
            (d.clone(), "index.m3u8".into(), vec![("Authorization".into(), "Bearer x=y".into())]),
            (running, String::new(), Vec::new()),
        ]);
        let back = read_index(&text);
        assert_eq!(back[0], (d, "index.m3u8".into(), vec![("Authorization".into(), "Bearer x=y".into())]));
        assert_eq!(back[1].0.state, DownloadState::PAUSED, "a download the page was closed during is paused");
        assert!(key_prefix("https://h/a.m3u8").starts_with("https://kompoz-offline.invalid/"));
    }
}
