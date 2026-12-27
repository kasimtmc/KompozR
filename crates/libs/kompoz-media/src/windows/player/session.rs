//! The session the player holds (`PlaybackSession`): play, pause, seek, volume, rate, tracks, its position and
//! stats; and opening one.

use super::*;

impl MfSession {
    /// (stage 17 V6a) Plays the variant `index` alone (-1: the engine's own choice again): the source opened again,
    /// its manifest served by the proxy with that variant its only one, and played on from where it was — once an
    /// audio switch in flight has landed; the app's audio choice switched to again there.
    fn choose_variant(&self, index: i64) {
        let sh = &self.shared;
        let url = {
            let facts = lock(&sh.stream);
            let Some(f) = facts.as_ref().filter(|f| f.videos.len() > 1) else { return };
            if index == sh.variant_choice.load(Ordering::Acquire) || index >= f.videos.len() as i64 {
                return;
            }
            match usize::try_from(index).ok().and_then(|i| f.videos.get(i)) {
                Some(keep) => {
                    let (format, base, keep) = (f.format.clone(), f.url.clone(), keep.clone());
                    let filter: proxy::ManifestFilter = std::sync::Arc::new(move |text: &str| {
                        format.keep_variant(text, &base, &keep).unwrap_or_else(|| text.to_string())
                    });
                    proxy::uri_filtered(&sh.source, &sh.source_headers, filter)
                }
                None => proxy::uri_for(&sh.source, &sh.source_headers),
            }
        };
        sh.variant_choice.store(index, Ordering::Release);
        self.with_engine(|sh, inner, engine| {
            if inner.switch_since.is_some() {
                // (an audio switch in flight: the source opened again once it has landed — the engine opening
                // another source while its pipeline is being reconfigured gets stuck, its release with it)
                media_log(|| format!("variant {index}: waits for the audio switch in flight"));
                inner.reload_queued = Some((index, url));
                sh.reload_waiting.store(true, Ordering::Release);
            } else {
                sh.reload(inner, engine, index, url);
            }
        });
        sh.report_tracks();
    }

    fn with_engine(&self, f: impl FnOnce(&Shared, &mut Inner, &IMFMediaEngine)) {
        let sh = &self.shared;
        let mut inner = lock(&sh.inner);
        if let Some(engine) = inner.engine.clone()
            && !sh.is_released()
        {
            f(sh, &mut inner, &engine);
        }
        drop(inner);
        sh.wake();
    }

    fn select_audio(&self, stream: Option<u32>) {
        self.with_engine(|sh, inner, _| {
            // (the app's choice as it is told apart: kept through a source opened again)
            *lock(&sh.audio_choice) = stream.and_then(|s| sh.audio_choice_of(s));
            let default = Some(sh.default_audio.load(Ordering::Acquire)).filter(|&a| a != u32::MAX);
            let Some(chosen) = stream.or(default) else { return };
            sh.audio_wanted.store(chosen, Ordering::Release);
            inner.audio_asked_at = Instant::now();
        });
        self.shared.report_tracks();
    }
}

impl PlaybackSession for MfSession {
    /// (stage 17 V7) A native layer's DirectComposition visual: the engine's frames presented into a composition
    /// swapchain of the engine's device, its content (made here, resized as the layer is); none: frames to the
    /// output again.
    fn set_native_surface(&self, surface: Option<kompoz_media_engine::NativeVideoSurface>) -> bool {
        let want = match surface {
            Some(kompoz_media_engine::NativeVideoSurface::DirectComposition { device, visual, width, height }) => {
                Some((device, visual, (width.max(1) as u32, height.max(1) as u32)))
            }
            None => None,
            Some(_) => return false,
        };
        let sh = &self.shared;
        if sh.audio_only {
            return false;
        }
        let mut inner = lock(&sh.inner);
        let ok = match (want, inner.native.as_mut()) {
            (Some((_, visual, size)), Some(native)) if native.visual == visual => {
                native.resize(size);
                true
            }
            (Some((composition, visual, size)), _) => {
                inner.native = None;
                let made = inner.device.clone().and_then(|d| NativeTarget::new(&d, composition, visual, size));
                let ok = made.is_some();
                inner.native = made;
                ok
            }
            (None, _) => {
                inner.native = None;
                true
            }
        };
        drop(inner);
        sh.wake();
        ok
    }

    fn play(&self) {
        self.with_engine(|sh, inner, engine| {
            // (a source being opened again has its streams selected once it can play, a switch asked during another
            // in flight once that has landed: by the render thread then)
            let chosen = if sh.reloading() || inner.switch_since.is_some() {
                u32::MAX
            } else {
                sh.audio_wanted.swap(u32::MAX, Ordering::AcqRel)
            };
            if chosen != u32::MAX {
                sh.select_audio_stream(inner, chosen);
            }
            // SAFETY: the session's engine, under its lock.
            let _ = unsafe { engine.Play() };
            // (Play() puts the default rate back: no silence plays fast from here)
            sh.fast.store(false, Ordering::Release);
            sh.playing.store(true, Ordering::Release);
        });
    }

    fn pause(&self) {
        self.with_engine(|sh, _, engine| {
            // SAFETY: as above.
            let _ = unsafe { engine.Pause() };
            sh.playing.store(false, Ordering::Release);
        });
    }

    fn seek_to(&self, position_ms: i64) {
        self.with_engine(|sh, inner, _| {
            // (the app's seek is reported, even if it lands where a jump over a silence was going)
            sh.skip_seek.store(false, Ordering::Release);
            // (a source opened again plays on from here now)
            if sh.reload_landing.load(Ordering::Acquire) >= 0 {
                sh.reload_landing.store(position_ms, Ordering::Release);
            }
            if inner.closest_sync && !sh.audio_only {
                // The render thread finds the key frame (`with_engine` wakes it).
                sh.position_ms.store(position_ms, Ordering::Release);
                sh.key_seek_ms.store(position_ms, Ordering::Release);
            } else {
                // (an exact seek replaces a key-frame one not issued yet)
                sh.key_seek_ms.store(-1, Ordering::Release);
                sh.seek_or_queue(inner, position_ms, false);
            }
        });
    }

    fn set_seek_mode(&self, mode: SeekMode) {
        lock(&self.shared.inner).closest_sync = mode == SeekMode::CLOSEST_SYNC;
    }

    fn seeks_to_key_frames(&self) -> bool {
        true
    }

    fn set_volume(&self, volume: f32) {
        // SAFETY: as above.
        self.with_engine(|_, _, engine| drop(unsafe { engine.SetVolume(volume as f64) }));
    }

    fn set_rate(&self, rate: f32) {
        self.with_engine(|sh, _, engine| {
            sh.rate_bits.store(rate.to_bits(), Ordering::Release);
            let playing = if sh.fast.load(Ordering::Acquire) { rate * SKIP_FAST_RATE } else { rate };
            // SAFETY: as above. (Play() puts the rate back to the default one: both are set.)
            unsafe {
                let _ = engine.SetDefaultPlaybackRate(rate as f64);
                let _ = engine.SetPlaybackRate(playing as f64);
            }
        });
    }

    fn set_skip_silence(&self, skip: bool) {
        self.shared.skipper.set_enabled(skip);
    }

    fn skips_silence(&self) -> bool {
        self.shared.effect_in.load(Ordering::Acquire)
    }

    fn set_audio_effects(&self, loudness_gain_db: f32, bands: &[EqualizerBand]) {
        self.shared.effects.set(loudness_gain_db, bands);
    }

    fn output_level_db(&self) -> Option<f32> {
        self.shared.effect_in.load(Ordering::Acquire).then(|| self.shared.effects.level_db()).flatten()
    }

    fn set_audio_tap(&self, tap: Arc<AudioTap>) -> bool {
        self.shared.effects.set_tap(tap);
        self.shared.effect_in.load(Ordering::Acquire)
    }

    fn loops_natively(&self) -> bool {
        true
    }

    fn set_looping(&self, looping: bool) {
        self.with_engine(|sh, _, engine| {
            sh.looping.store(looping, Ordering::Release);
            // SAFETY: as above (the engine wraps gaplessly).
            let _ = unsafe { engine.SetLoop(looping) };
        });
    }

    fn select_track(&self, id: &str) {
        let Some((kind, index)) = id.split_once(':') else { return };
        let Ok(index) = index.parse::<u32>() else { return };
        match kind {
            "a" => self.select_audio(Some(index)),
            "t" => {
                let sh = &self.shared;
                {
                    let mut text = lock(&sh.text);
                    if index as usize >= text.tracks.len() {
                        return;
                    }
                    text.choice = index as i32;
                    text.read_asked = true;
                }
                sh.reader_wake.notify_all();
                sh.report_tracks();
                sh.report_cues(sh.position_ms.load(Ordering::Acquire));
            }
            "v" => self.choose_variant(index as i64),
            _ => {}
        }
    }

    fn clear_track_selection(&self, r#type: TrackType) {
        match r#type {
            TrackType::AUDIO => self.select_audio(None),
            TrackType::TEXT => {
                let sh = &self.shared;
                lock(&sh.text).choice = -1;
                sh.report_tracks();
                sh.report_cues(0);
            }
            TrackType::VIDEO => self.choose_variant(-1),
        }
    }

    fn position_ms(&self) -> i64 {
        // The render thread's cached value: a getter never waits on the engine.
        self.shared.position_ms.load(Ordering::Acquire)
    }

    fn seekable_ms(&self) -> Option<RangeInclusive<i64>> {
        let (start, end) =
            (self.shared.seekable_start.load(Ordering::Acquire), self.shared.seekable_end.load(Ordering::Acquire));
        (start >= 0 && end > start).then_some(start..=end)
    }

    fn displayed_frame_ms(&self) -> Option<i64> {
        let shown = self.shared.presented_ms.load(Ordering::Acquire);
        (shown >= 0).then_some(shown)
    }

    fn stats(&self) -> PlaybackStats {
        let sh = &self.shared;
        let mut stats = PlaybackStats {
            rendered_frames: sh.frames_shown.load(Ordering::Acquire),
            dropped_frames: 0,
            buffered_ahead_ms: 0,
        };
        let inner = lock(&sh.inner);
        if let Some(engine) = &inner.engine
            && sh.ready.load(Ordering::Acquire)
        {
            if let Some(ex) = &inner.engine_ex {
                stats.dropped_frames =
                    // SAFETY: a getter of the session's engine, under its lock.
                    with_variant(unsafe { ex.GetStatistics(MF_MEDIA_ENGINE_STATISTIC_FRAMES_DROPPED) }, variant_u64)
                        .unwrap_or(0) as i64;
            }
            // The buffered range holding the position: how far it reaches past it.
            // SAFETY: as above.
            let now = unsafe { engine.GetCurrentTime() };
            if now.is_finite()
                // SAFETY: as above.
                && let Ok(ranges) = unsafe { engine.GetBuffered() }
            {
                // SAFETY: as above.
                unsafe {
                    for i in 0..ranges.GetLength() {
                        if let (Ok(a), Ok(b)) = (ranges.GetStart(i), ranges.GetEnd(i))
                            && a <= now + 0.001
                            && now <= b
                        {
                            stats.buffered_ahead_ms = ((b - now) * 1000.0) as i64;
                        }
                    }
                }
            }
        }
        drop(inner);
        // A local file is all there: what remains of it is ahead.
        let (position, duration) = (sh.position_ms.load(Ordering::Acquire), sh.duration_ms.load(Ordering::Acquire));
        if stats.buffered_ahead_ms <= 0 && sh.is_file && duration > position {
            stats.buffered_ahead_ms = duration - position;
        }
        stats
    }

    fn video_output(&self) -> Option<VideoOutput> {
        self.shared.output.clone()
    }

    fn release(&self) {
        let sh = &self.shared;
        {
            let mut released = lock(&sh.released);
            if *released {
                return;
            }
            // From here on nothing is reported: a report in flight finishes first (the lock), the next see this.
            *released = true;
        }
        sh.running.store(false, Ordering::Release);
        sh.wake();
        {
            let _text = lock(&sh.text);
            sh.reader_wake.notify_all();
        }
        // (a render thread stuck in a call of a stuck engine isn't waited for past RELEASE_WAIT: let go of, it ends
        // when the call does and finds the session released)
        let render = lock(&self.render).take();
        let render_ended = match render {
            Some(t) if sh.render_ended.wait(RELEASE_WAIT) => {
                let _ = t.join();
                true
            }
            Some(_) => {
                media_log(|| format!("{}: the render thread didn't end in time: let go of", sh.uri));
                false
            }
            None => true,
        };
        // The engine shut down on a thread of its own, waited for at most RELEASE_WAIT: IMFMediaEngine::Shutdown
        // closes and shuts down its media session and source and waits for them, and a session stuck on its source
        // never closes. Then the session's media sources are shut down (Media Foundation's way out: the source's
        // operations in flight end, the session closes) and it is waited for once more; if the engine still hasn't
        // shut down, it is left to its thread and the release goes on.
        let shut = Arc::new(Ended::default());
        let spawned = std::thread::Builder::new().name("kompoz-media-shutdown".into()).spawn({
            let (sh, shut) = (sh.clone(), shut.clone());
            move || {
                // SAFETY: the thread in COM's multithreaded apartment (Media Foundation's objects are free-threaded).
                let _ = unsafe {
                    ::windows::Win32::System::Com::CoInitializeEx(
                        None,
                        ::windows::Win32::System::Com::COINIT_MULTITHREADED,
                    )
                };
                sh.shut_down_engine();
                shut.set();
            }
        });
        let shut_down = match spawned {
            Ok(_) => {
                shut.wait(RELEASE_WAIT) || {
                    let sources = sh.link.as_ref().map_or(0, |l| l.shut_down_sources());
                    media_log(|| {
                        format!("{}: the engine didn't shut down in time: {sources} sources shut down", sh.uri)
                    });
                    shut.wait(RELEASE_WAIT)
                }
            }
            Err(_) => {
                sh.shut_down_engine();
                true
            }
        };
        if !shut_down {
            media_log(|| format!("{}: the engine didn't shut down: left to its thread", sh.uri));
        }
        // (the render thread, its only user, has ended: the file let go of now — else it is when the thread ends, the
        // reader dropped with the session; the engine shut down, the proxy's port closed — or closed now anyway: what
        // a stuck source still waits on fails)
        if render_ended {
            *lock(&sh.key_reader) = None;
        }
        *lock(&sh.proxied) = None;
        if let Some(output) = &sh.output {
            output.clear();
        }
        media_log(|| format!("released {}", sh.uri));
    }
}

impl Drop for MfSession {
    fn drop(&mut self) {
        self.release();
    }
}

/// Whether a Dolby Vision decoder is installed (Dolby's extension registers a Media Foundation decoder of `dvh1` /
/// `dvhe`).
fn has_dolby_vision_decoder() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        [*b"dvh1", *b"dvhe"].iter().any(|fourcc| {
            let subtype =
                GUID::from_values(u32::from_le_bytes(*fourcc), 0, 0x10, [0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
            let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: subtype };
            let mut activates: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count = 0u32;
            // SAFETY: an enumeration whose array (and its activation objects) we free.
            unsafe {
                let ok = MFTEnumEx(
                    MFT_CATEGORY_VIDEO_DECODER,
                    MFT_ENUM_FLAG_ALL,
                    Some(&input),
                    None,
                    &mut activates,
                    &mut count,
                )
                .is_ok();
                if !activates.is_null() {
                    for i in 0..count as usize {
                        drop(std::ptr::read(activates.add(i)));
                    }
                    ::windows::Win32::System::Com::CoTaskMemFree(Some(activates as *const std::ffi::c_void));
                }
                ok && count > 0
            }
        })
    })
}

/// Opens `uri` in a new media engine: its session, the outcome reported to `listener`.
pub(super) fn open_session(
    uri: &str,
    listener: SessionListener,
    headers: &BTreeMap<String, String>,
    audio_only: bool,
    mode: ExtensionRendererMode,
) -> Result<MfSession, (SessionListener, SessionErrorKind, String)> {
    // (stage 17 V6a) A stored download plays from the device.
    let source = kompoz_media_engine::downloads::playable_uri(uri);
    let (url, is_file, missing) = engine_url(&source);
    if missing {
        return Err((listener, SessionErrorKind::Source, "No such file".into()));
    }
    // (stage 17 V9) Dolby Vision: played by the Dolby Vision decoder Windows has with Dolby's extension, else as its
    // compatible base layer (the HEVC decoder reads its colours from the stream: nothing forced, the engine hands
    // its frames converted to RGB), profile 5 refused.
    let mut color = if audio_only {
        crate::color::MediaColor::default()
    } else {
        crate::color::MediaColor::of_uri(&source, has_dolby_vision_decoder(), |_| true)
    };
    if let Some(why) = color.refused.take() {
        return Err((listener, SessionErrorKind::Codec, why));
    }
    color.forced = None;
    // (kept by the session: its proxy's port served until it is released)
    let proxied = proxy::uri_for(&url, &header_list(headers));
    let url = proxied.url.clone();
    let device = if audio_only {
        None
    } else {
        match acquire_device() {
            Ok(d) => Some(d),
            Err(why) => return Err((listener, SessionErrorKind::Unknown, why)),
        }
    };
    let shared = Arc::new(Shared {
        listener,
        released: Mutex::new(false),
        inner: Mutex::new(Inner {
            engine: None,
            engine_ex: None,
            device: device.clone(),
            targets: Vec::new(),
            seek_issued_at: Instant::now(),
            frame_wanted_ms: -1,
            frame_wanted_since: None,
            frame_retries: 0,
            audio_asked_at: Instant::now(),
            switch_since: None,
            reload_queued: None,
            landing_since: Instant::now(),
            closest_sync: false,
            native: None,
            own_shown: None,
            wait: LinkWait::default(),
        }),
        engine_ref: Mutex::new(None),
        output: (!audio_only).then(VideoOutput::new),
        color: color.clone(),
        uri: uri.to_string(),
        url: url.clone(),
        is_file,
        audio_only,
        mode,
        // (an audio-only session's too: KompozR's sound decoders follow its mode)
        link: Some({
            let link = SessionLink::new(mode);
            link.set_color(color.clone());
            // (stage 18) What a file's video stream is as its headers say: the video effect takes Windows' decoders'
            // frames so; ON: one Windows' decoders take but don't decode right (4:4:4, 12 bits...) decoded by ours.
            if !audio_only && let Some(path) = kompoz_media_engine::http::local_path(&source) {
                let (decodes, facts) = file_stream(&path);
                link.set_stream_facts(facts);
                if mode == ExtensionRendererMode::ON && !decodes {
                    media_log(|| {
                        format!("{}: Windows' decoders don't decode its video right: KompozR's", path.display())
                    });
                    link.set_windows_decodes(false);
                }
            }
            link
        }),
        stream_turn: AtomicU32::new(0),
        running: AtomicBool::new(true),
        ready: AtomicBool::new(false),
        errored: AtomicBool::new(false),
        playing: AtomicBool::new(false),
        looping: AtomicBool::new(false),
        seek_pending: AtomicBool::new(false),
        queued_seek_ms: AtomicI64::new(-1),
        queued_approximate: AtomicBool::new(false),
        key_seek_ms: AtomicI64::new(-1),
        key_reader: Mutex::new(None),
        position_ms: AtomicI64::new(0),
        presented_ms: AtomicI64::new(-1),
        frames_shown: AtomicI64::new(0),
        seekable_start: AtomicI64::new(-1),
        seekable_end: AtomicI64::new(-1),
        duration_ms: AtomicI64::new(0),
        turn: AtomicU32::new(0),
        hdr: Mutex::new(None),
        default_audio: AtomicU32::new(u32::MAX),
        reported_size: Mutex::new((0, 0)),
        text: Mutex::new(Text { choice: -1, ..Text::default() }),
        audio_pending: AtomicBool::new(false),
        audio_wanted: AtomicU32::new(u32::MAX),
        audio_choice: Mutex::new(None),
        reported_audio: Mutex::new(Vec::new()),
        report_tracks_lock: Mutex::new(()),
        tracks_changed: AtomicBool::new(false),
        effects: AudioEffects::new(),
        skipper: SilenceSkipper::new(),
        effect_in: AtomicBool::new(false),
        skip_seek: AtomicBool::new(false),
        rate_bits: AtomicU32::new(1f32.to_bits()),
        fast: AtomicBool::new(false),
        wake: (Mutex::new(Instant::now() + ACTIVE), Condvar::new()),
        reader_wake: Condvar::new(),
        render_ended: Ended::default(),
        stream: Mutex::new(None),
        variant_choice: AtomicI64::new(-1),
        reload_at: AtomicI64::new(-1),
        reload_waiting: AtomicBool::new(false),
        reload_resume: AtomicI64::new(-1),
        reload_landing: AtomicI64::new(-1),
        events_from: AtomicI64::new(-1),
        source: source.clone(),
        source_headers: header_list(headers),
        proxied: Mutex::new(Some(proxied)),
    });
    // (stage 17 V6a) An adaptive stream's manifest read once more, for its variants and events (a thread of its own).
    if let Some(format) = kompoz_media_engine::streaming::streaming_format_for(&source) {
        let weak = Arc::downgrade(&shared);
        let (source, request_headers) = (source.clone(), header_list(headers));
        let _ = std::thread::Builder::new().name("kompoz-media-manifest".into()).spawn(move || {
            let now =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            let read = kompoz_media_engine::http::fetch_text(&source, &request_headers)
                .and_then(|(text, url)| format.parse(&text, &url, now).map(|p| (p, url)));
            let Ok((p, url)) = read else { return };
            let Some(sh) = weak.upgrade() else { return };
            let videos: Vec<_> =
                p.tracks_of(TrackType::VIDEO).filter(|t| t.width > 0 && t.height > 0).cloned().collect();
            *lock(&sh.stream) = Some(StreamFacts { format, url, videos, events: p.events });
            sh.report_tracks();
        });
    }
    let notify: IMFMediaEngineNotify = Notify { session: Arc::downgrade(&shared) }.into();
    let made = (|| -> ::windows_core::Result<IMFMediaEngine> {
        // SAFETY: the engine's factory and attributes made and set before the engine is (each a plain call; the
        // attributes reference the manager and the callback).
        unsafe {
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 4)?;
            let attributes = attributes.ok_or_else(|| ::windows_core::Error::from(HRESULT(-1)))?;
            attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            // (stage 18) the session's media sources made by our extension: their types name the session, whose
            // mode KompozR's decoders follow
            if let Some(link) = &shared.link {
                attributes.SetUnknown(&MF_MEDIA_ENGINE_EXTENSION, &SessionExtension::of(link))?;
            }
            if let Some(d) = &device {
                attributes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &d.manager)?;
                attributes.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32)?;
            }
            // An audio player: the engine renders the audio streams only, a video stream is never decoded.
            let flags = if audio_only { MF_MEDIA_ENGINE_AUDIOONLY.0 as u32 } else { 0 };
            factory.CreateInstance(flags, &attributes)
        }
    })();
    let engine = match made {
        Ok(e) => e,
        Err(e) => {
            let listener = shared.listener.clone();
            return Err((listener, SessionErrorKind::Unknown, format!("no Media Foundation media engine ({e})")));
        }
    };
    // SAFETY: setters of the new engine (no source yet: nothing runs).
    unsafe {
        let _ = engine.SetAutoPlay(false);
        let _ = engine.SetLoop(false);
        let _ = engine.SetPreload(MF_MEDIA_ENGINE_PRELOAD_AUTOMATIC);
    }
    {
        let mut inner = lock(&shared.inner);
        inner.engine_ex = engine.cast::<IMFMediaEngineEx>().ok();
        // Our audio effect (loudness, equalizer, level, silences), before the source; optional: a source whose audio
        // can't go through it plays without it.
        if let Some(ex) = &inner.engine_ex {
            let effect = AudioEffect::transform(&shared.effects, shared.skipper.clone());
            // SAFETY: the new engine (no source yet), given a transform of ours it keeps a reference to.
            let inserted = unsafe { ex.InsertAudioEffect(&effect, true) };
            shared.effect_in.store(inserted.is_ok(), Ordering::Release);
            // (stage 18) Our video effect: HDR frames go to the session as Windows' decoder gave them (only KompozR
            // tone maps them; see `media_video_tap`); optional: a source whose picture can't go through it plays
            // without it (its HDR frames then as the engine converts them).
            if !audio_only && let Some(link) = &shared.link {
                let tap = VideoTap::transform(link.clone());
                // SAFETY: as above.
                let inserted = unsafe { ex.InsertVideoEffect(&tap, true) };
                media_log(|| format!("video effect inserted: {inserted:?}"));
            }
        }
        inner.engine = Some(engine.clone());
    }
    *lock(&shared.engine_ref) = Some(engine.clone());
    let render = std::thread::Builder::new().name("kompoz-media-render".into()).spawn({
        let shared = shared.clone();
        move || shared.render_loop()
    });
    let session = MfSession { shared: shared.clone(), render: Mutex::new(render.ok()) };
    let _ = std::thread::Builder::new().name("kompoz-media-subtitles".into()).spawn({
        let shared = shared.clone();
        move || shared.reader_loop()
    });
    let source = BSTR::from(url.as_str());
    // SAFETY: the engine under its lock; the BSTR lives through the call.
    let set = unsafe {
        let _inner = lock(&shared.inner);
        engine.SetSource(&source)
    };
    if let Err(e) = set {
        let hr = e.code().0;
        shared.fail(
            classify(MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED.0, hr),
            format!("can't open the source (hr 0x{:08X})", hr as u32),
        );
    }
    media_log(|| format!("open {uri} audio_only={audio_only}"));
    Ok(session)
}
