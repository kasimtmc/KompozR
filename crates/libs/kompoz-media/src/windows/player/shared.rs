//! One session's engine and what its threads share: the media engine driven, its tracks, subtitles and
//! variants, its events reported, frames transferred.

use super::*;

// SAFETY: Media Foundation's media engine and its extensions are free-threaded (every method callable from any
// thread, as its documentation says), as are the device and the textures (see `Device`); what changes in `Shared`
// itself is behind its mutexes and atomics.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn seconds_to_ms(t: f64) -> Option<i64> {
    t.is_finite().then(|| (t * 1000.0).round() as i64)
}

impl Shared {
    /// Reports through the listener unless released (the report lock held meanwhile).
    pub(super) fn report(&self, what: impl FnOnce(&SessionListener)) {
        let released = lock(&self.released);
        if !*released {
            what(&self.listener);
        }
    }

    pub(super) fn is_released(&self) -> bool {
        *lock(&self.released)
    }

    pub(super) fn fail(&self, kind: SessionErrorKind, message: String) {
        if self.errored.swap(true, Ordering::AcqRel) {
            return;
        }
        media_log(|| format!("error {kind:?}: {message} ({})", self.uri));
        self.report(|l| l.on_error(kind, message));
    }

    /// Wakes the render thread at once, and keeps it polling fast for a while.
    pub(super) fn wake(&self) {
        *lock(&self.wake.0) = Instant::now() + ACTIVE;
        self.wake.1.notify_all();
    }

    pub(super) fn engine_ref(&self) -> Option<IMFMediaEngine> {
        lock(&self.engine_ref).clone()
    }

    /// The source is to be opened again (a variant chosen, waiting for an audio switch in flight to land), is being
    /// opened again and can't play yet, or can and the render thread hasn't taken it back where it was yet, or has
    /// and it isn't playing on from there yet. The session stays ready meanwhile, but the engine is loading a new
    /// source: its streams aren't selected until it plays on (a selection applied while the engine resolved the new
    /// source's streams left it stuck, never reaching CANPLAY, on CI's Windows).
    pub(super) fn reloading(&self) -> bool {
        self.reload_waiting.load(Ordering::Acquire)
            || self.reload_at.load(Ordering::Acquire) >= 0
            || self.reload_resume.load(Ordering::Acquire) >= 0
            || self.reload_landing.load(Ordering::Acquire) >= 0
    }

    /// Under the lock, no audio switch in flight: the source opened again as `url` (the variant `index` alone, or the
    /// engine's own choice), to be played on from where it is once it can play (the render thread then: see
    /// `render_loop`).
    pub(super) fn reload(&self, inner: &mut Inner, engine: &IMFMediaEngine, index: i64, url: proxy::Proxied) {
        inner.reload_queued = None;
        self.reload_at.store(self.position_ms.load(Ordering::Acquire), Ordering::Release);
        self.reload_waiting.store(false, Ordering::Release);
        media_log(|| format!("variant {index}: opened again as {}", url.url));
        let source = BSTR::from(url.url.as_str());
        // SAFETY: the session's engine under its lock; the BSTR lives through the call.
        let _ = unsafe { engine.SetSource(&source) };
        // (the source opened before served until the engine is told the new one: its requests in flight end)
        *lock(&self.proxied) = Some(url);
    }

    /// The engine shut down and let go of, with what it drew into (a release's, on a thread of its own: see
    /// `MfSession::release`).
    pub(super) fn shut_down_engine(&self) {
        let mut inner = lock(&self.inner);
        if let Some(engine) = inner.engine.take() {
            // SAFETY: the session's engine, shut down once, under its lock; no thread of ours uses it after.
            let _ = unsafe { engine.Shutdown() };
        }
        inner.engine_ex = None;
        inner.reload_queued = None;
        inner.targets.clear();
        inner.device = None;
        *lock(&self.engine_ref) = None;
    }

    /// The audio streams with their languages (the stream's own, else the container's where it lists as many), in
    /// order.
    fn audio_languages(&self, ex: &IMFMediaEngineEx) -> Vec<(u32, Option<String>)> {
        let container = lock(&self.text).audio.clone();
        let audio = audio_streams(ex);
        let described = container.len() == audio.len();
        audio
            .iter()
            .enumerate()
            .map(|(n, &i)| {
                let own = stream_string(ex, i, &MF_SD_LANGUAGE);
                (i, own.or_else(|| described.then(|| container[n].language.clone()).flatten()))
            })
            .collect()
    }

    /// The audio track `a:{stream}` as the app's choice: its language and place among the audio tracks last
    /// reported (what the app chose from, even while the source is being opened again), what finds it again in a
    /// source opened again.
    pub(super) fn audio_choice_of(&self, stream: u32) -> Option<AudioChoice> {
        let reported = lock(&self.reported_audio);
        let ordinal = reported.iter().position(|&(i, _)| i == stream)?;
        Some(AudioChoice { language: reported[ordinal].1.clone(), ordinal })
    }

    /// Under the lock. An exact seek lands on the frame containing the target (a key-frame seek is an exact one to
    /// the key frame found); an approximate one wherever the engine finds it quickest (where no key frame could be
    /// found).
    fn issue_seek(&self, inner: &mut Inner, ms: i64, approximate: bool) {
        self.seek_pending.store(true, Ordering::Release);
        inner.seek_issued_at = Instant::now();
        if !self.playing.load(Ordering::Acquire) && !self.audio_only && !approximate {
            if inner.frame_wanted_ms != ms {
                inner.frame_retries = 0;
            }
            inner.frame_wanted_ms = ms;
            inner.frame_wanted_since = None;
        }
        let mode = if approximate { MF_MEDIA_ENGINE_SEEK_MODE_APPROXIMATE } else { MF_MEDIA_ENGINE_SEEK_MODE_NORMAL };
        let t = ms.max(0) as f64 / 1000.0;
        // SAFETY: the session's engine, under its lock.
        unsafe {
            if let Some(ex) = &inner.engine_ex {
                let _ = ex.SetCurrentTimeEx(t, mode);
            } else if let Some(e) = &inner.engine {
                let _ = e.SetCurrentTime(t);
            }
        }
        self.position_ms.store(ms, Ordering::Release);
    }

    /// Under the lock: `ms` issued now, or queued behind the seek in flight (the engine drops one issued mid-seek).
    pub(super) fn seek_or_queue(&self, inner: &mut Inner, ms: i64, approximate: bool) {
        if self.seek_pending.load(Ordering::Acquire) {
            // The render thread issues it once the current one landed.
            self.queued_approximate.store(approximate, Ordering::Release);
            self.queued_seek_ms.store(ms, Ordering::Release);
            self.position_ms.store(ms, Ordering::Release);
        } else {
            self.issue_seek(inner, ms, approximate);
        }
    }

    /// The key frame of the video stream closest to `ms` (its start, in ms), read by the session's key-frame reader:
    /// the reader is moved to the target — a source starts reading at the key frame at or before it — and its
    /// compressed samples are read on to the first key frame after it. None where the source can't be read so (no
    /// video stream, a source a reader can't open).
    ///
    /// Media Foundation's own approximate seek mode can't stand in for this: the position it lands on is the target
    /// itself, wherever decoding started.
    fn closest_key_frame(&self, ms: i64) -> Option<i64> {
        let mut slot = lock(&self.key_reader);
        if slot.is_none() {
            // SAFETY: a source reader of the session's URL, kept by the session (used under this lock only); only
            // its first video stream read, in its native (compressed) type.
            *slot = unsafe {
                let reader = MFCreateSourceReaderFromURL(&::windows_core::HSTRING::from(self.url.as_str()), None).ok();
                reader.filter(|r| {
                    let _ = r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
                    r.SetStreamSelection(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, true).is_ok()
                })
            };
        }
        let key = nearest_key_frame(slot.as_ref()?, ms.max(0) * 10_000)?;
        Some((key + 5_000) / 10_000)
    }

    // ---- Ready ----

    pub(super) fn report_ready(&self, engine: &IMFMediaEngine) {
        if self.ready.load(Ordering::Acquire) || self.is_released() {
            return;
        }
        let ex = engine.cast::<IMFMediaEngineEx>().ok();
        // SAFETY: getters of a live engine (the notification's own reference).
        let (duration, has_video, has_audio) = unsafe {
            (engine.GetDuration(), !self.audio_only && engine.HasVideo().as_bool(), engine.HasAudio().as_bool())
        };
        let duration_ms = if duration.is_finite() && duration > 0.0 { (duration * 1000.0) as i64 } else { 0 };
        let (mut w, mut h) = (0u32, 0u32);
        if has_video {
            // SAFETY: as above, the sizes written.
            let _ = unsafe { engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)) };
        }
        let mut mime = None;
        let mut bitrate = 0i64;
        let mut fps = 0f32;
        let (mut channels, mut rate) = (0i32, 0i32);
        let mut turn = 0u32;
        let mut default_audio = None;
        // (the engine's stream attributes, else — where it doesn't give them — a local file's own types as a source
        // reader reads them)
        let read_once = std::cell::OnceCell::new();
        let read = || read_once.get_or_init(|| if self.is_file { source_facts(&self.url) } else { None }).clone();
        let mut stored = None;
        if let Some(ex) = &ex {
            // SAFETY: as above.
            mime = with_variant(unsafe { ex.GetPresentationAttribute(&MF_PD_MIME_TYPE) }, variant_string);
            for key in [&MF_PD_AUDIO_ENCODING_BITRATE, &MF_PD_VIDEO_ENCODING_BITRATE] {
                // SAFETY: as above.
                bitrate += with_variant(unsafe { ex.GetPresentationAttribute(key) }, variant_u64).unwrap_or(0) as i64;
            }
            for i in 0..stream_count(ex) {
                if is_major(ex, i, &MFMediaType_Video) {
                    if let Some(r) = stream_u64(ex, i, &MF_MT_FRAME_RATE) {
                        fps = ratio(r);
                    }
                    if let Some(r) = stream_u64(ex, i, &MF_MT_VIDEO_ROTATION) {
                        turn = r as u32 % 360;
                    }
                    stored = stream_u64(ex, i, &MF_MT_FRAME_SIZE).map(|s| ((s >> 32) as u32, s as u32));
                    // (stage 17 V7) HDR (PQ: MFVideoTransFunc_2084 = 15, HLG = 16): its frames in scRGB half floats.
                    let transfer = stream_u64(ex, i, &MF_MT_TRANSFER_FUNCTION).unwrap_or(0);
                    if let Some(link) = &self.link {
                        link.set_stream_transfer(transfer as u32);
                    }
                    if transfer == 15 || transfer == 16 {
                        let level = |key| stream_u64(ex, i, key).map_or(0.0, |v| v as f32);
                        let hdr = HdrMetadata {
                            max_mastering_luminance: level(&MF_MT_MAX_MASTERING_LUMINANCE),
                            min_mastering_luminance: level(&MF_MT_MIN_MASTERING_LUMINANCE) * 0.0001,
                            max_content_light_level: level(&MF_MT_MAX_LUMINANCE_LEVEL),
                            max_frame_average_light_level: level(&MF_MT_MAX_FRAME_AVERAGE_LUMINANCE_LEVEL),
                            ..HdrMetadata::default()
                        };
                        *lock(&self.hdr) = Some(hdr);
                    }
                } else if is_major(ex, i, &MFMediaType_Audio) {
                    // SAFETY: as above.
                    let selected = unsafe { ex.GetStreamSelection(i) }.is_ok_and(|b| b.as_bool());
                    if selected && default_audio.is_none() {
                        default_audio = Some(i);
                        channels = stream_u64(ex, i, &MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0) as i32;
                        rate = stream_u64(ex, i, &MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0) as i32;
                    }
                }
            }
        }
        if has_video
            && (stored.is_none() || fps == 0.0)
            && let Some(f) = read()
        {
            stored = stored.or(f.stored);
            if turn == 0 {
                turn = f.rotation % 360;
            }
            if fps == 0.0 {
                fps = f.fps;
            }
        }
        if has_audio
            && channels == 0
            && let Some(f) = read()
        {
            (channels, rate) = (f.channels, f.sample_rate);
        }
        // (decoders' own frames are as stored, whoever decoded them: turned by the renderer)
        let stream_turn = turn;
        // The engine may turn the frames itself: its native size is then the turned one.
        if turn % 180 == 90 && stored.is_some_and(|(sw, sh)| sw != sh && (w, h) == (sh, sw)) {
            turn = 0;
        }
        self.default_audio.store(default_audio.unwrap_or(u32::MAX), Ordering::Release);
        self.stream_turn.store(stream_turn, Ordering::Release);
        self.turn.store(turn, Ordering::Release);
        let (dw, dh) = if turn % 180 == 90 { (h as i32, w as i32) } else { (w as i32, h as i32) };
        *lock(&self.reported_size) = (dw, dh);
        self.duration_ms.store(duration_ms, Ordering::Release);
        let info = MediaInfo {
            duration_ms,
            width: dw,
            height: dh,
            has_video,
            has_audio,
            title: None,
            mime_type: mime.or_else(|| mime_for(&self.uri).map(str::to_string)),
            bitrate: (bitrate > 0).then_some(bitrate),
            frame_rate: (fps > 0.0).then_some(fps),
            audio_channels: (channels > 0).then_some(channels),
            audio_sample_rate: (rate > 0).then_some(rate),
            // (the system's engine seeks where the media lets it; one it reads as it arrives has no duration, which the
            // state doesn't seek in)
            seekable: true,
        };
        media_log(|| format!("ready {}: {info:?} turn {turn}", self.uri));
        {
            // The tracks first, then ready, as ExoPlayer's onTracksChanged comes before STATE_READY: a player ready
            // knows them (reported apart, the UI thread could see it ready with none). Under the tracks' lock, so a
            // change meanwhile (the subtitles' reader listing the container) is either in these or reported after.
            let _order = lock(&self.report_tracks_lock);
            // (the container's default audio track, where the reader listed it already: chosen now rather than by
            // the render thread after ready — the tracks reported say which one plays)
            if let Some(ex) = &ex
                && self.audio_pending.load(Ordering::Acquire)
            {
                self.choose_default_audio(ex);
                self.audio_pending.store(false, Ordering::Release);
            }
            let tracks = self.current_tracks();
            let released = lock(&self.released);
            if *released || self.ready.swap(true, Ordering::AcqRel) {
                return;
            }
            match tracks {
                Some(tracks) => self.listener.on_tracks_and_ready(tracks, info),
                None => self.listener.on_ready(info),
            }
        }
        self.wake();
    }

    /// Once the engine is ready (or as it gets ready) and the container's audio tracks are known: the file's
    /// default audio track chosen (the first one where none is marked), as every engine starts — asked of the render
    /// thread, which selects it. Reads the engine's stream selection only, so it needs no session lock.
    fn choose_default_audio(&self, ex: &IMFMediaEngineEx) {
        let container = lock(&self.text).audio.clone();
        let audio = audio_streams(ex);
        if container.len() != audio.len() || audio.is_empty() {
            return;
        }
        let chosen = audio[container.iter().position(|a| a.default).unwrap_or(0)];
        self.default_audio.store(chosen, Ordering::Release);
        // SAFETY: a getter of the session's engine (free-threaded).
        let selected: Vec<u32> =
            audio.iter().copied().filter(|&i| unsafe { ex.GetStreamSelection(i) }.is_ok_and(|b| b.as_bool())).collect();
        if selected != [chosen] {
            media_log(|| format!("audio stream {chosen} is the default (the engine had {selected:?})"));
            self.audio_wanted.store(chosen, Ordering::Release);
        }
    }

    /// Under the lock: `chosen` the one audio stream playing, unless it already is; the switch in flight from then
    /// (no source opened again until it has landed: [`SWITCH_SETTLE`]).
    pub(super) fn select_audio_stream(&self, inner: &mut Inner, chosen: u32) {
        let Some(ex) = inner.engine_ex.clone() else { return };
        let audio = audio_streams(&ex);
        // SAFETY: the session's engine, under its lock.
        let selected: Vec<u32> =
            audio.iter().copied().filter(|&i| unsafe { ex.GetStreamSelection(i) }.is_ok_and(|b| b.as_bool())).collect();
        if selected == [chosen] {
            return;
        }
        media_log(|| format!("audio stream {chosen} selected (the engine had {selected:?})"));
        // SAFETY: as above.
        unsafe {
            for &i in &audio {
                let _ = ex.SetStreamSelection(i, i == chosen);
            }
            let _ = ex.ApplyStreamSelections();
        }
        inner.switch_since = Some((Instant::now(), self.position_ms.load(Ordering::Acquire)));
    }

    /// The manifest's events playback crossed since it was last looked at, once each (a seek back starts over).
    fn deliver_events(&self) {
        let position = self.position_ms.load(Ordering::Acquire);
        let from = self.events_from.swap(position, Ordering::AcqRel);
        if position < from || !self.ready.load(Ordering::Acquire) {
            return;
        }
        let due: Vec<kompoz_media_engine::TimedMetadata> = lock(&self.stream)
            .as_ref()
            .map(|f| {
                f.events
                    .iter()
                    .filter(|e| e.presentation_time_ms > from && e.presentation_time_ms <= position)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        for e in due {
            self.report(|l| l.on_timed_metadata(e));
        }
    }

    /// The tracks (the picture's, the audio streams, the subtitles), reported once the session is ready (as it gets
    /// ready, [`Shared::report_ready`] reports them, ahead of ready).
    pub(super) fn report_tracks(&self) {
        let _order = lock(&self.report_tracks_lock);
        // (checked under the tracks' lock: a session getting ready meanwhile reports what this would have)
        if !self.ready.load(Ordering::Acquire) {
            return;
        }
        if let Some(tracks) = self.current_tracks() {
            self.report(|l| l.on_tracks(tracks));
        }
    }

    /// The tracks as they are now (the tracks' lock held): none once released, nor while the default audio track
    /// is still to be chosen (the render thread reports them once it is).
    fn current_tracks(&self) -> Option<Vec<MediaTrack>> {
        if self.is_released() || self.audio_pending.load(Ordering::Acquire) {
            return None;
        }
        let container = lock(&self.text).audio.clone();
        let mut tracks = Vec::new();
        {
            // (the engine's own reference, not under the session's lock: this runs inside notifications too, while
            // the render thread may hold the lock waiting on the engine)
            let engine = self.engine_ref()?;
            let engine_ex = engine.cast::<IMFMediaEngineEx>().ok();
            // (each at the size it is shown: what the frames' size is compared with; and as stored)
            let variants: Vec<kompoz_media_engine::streaming::StreamTrack> =
                lock(&self.stream).as_ref().map(|f| f.videos.clone()).unwrap_or_default();
            // (the picture's codec, as the engine's video stream's type says)
            let video_mime = engine_ex.as_ref().and_then(|ex| {
                let stream = (0..stream_count(ex)).find(|&i| is_major(ex, i, &MFMediaType_Video))?;
                stream_mime(ex, stream)
            });
            if !self.audio_only && variants.len() > 1 {
                // An adaptive stream's variants: the chosen one, else the one on screen.
                let shown = *lock(&self.reported_size);
                let choice = self.variant_choice.load(Ordering::Acquire);
                let playing = if choice >= 0 {
                    usize::try_from(choice).ok()
                } else {
                    playing_variant(&variants, shown, engine_ex.as_ref())
                };
                for (i, t) in variants.iter().enumerate() {
                    let (vw, vh) = t.display_size();
                    let mut v = MediaTrack::new(format!("v:{i}"), TrackType::VIDEO);
                    (v.width, v.height, v.bitrate) = (vw, vh, t.bitrate.min(i32::MAX as u64) as i32);
                    v.selected = playing == Some(i);
                    v.sample_mime_type = t.sample_mime_type().or_else(|| video_mime.clone());
                    v.playable = v.sample_mime_type.as_deref().is_none_or(|m| decoder::plays_video(self.mode, m));
                    tracks.push(v);
                }
            } else if !self.audio_only
                // SAFETY: a getter of the session's engine (free-threaded).
                && unsafe { engine.HasVideo() }.as_bool()
            {
                let (w, h) = *lock(&self.reported_size);
                let mut v = MediaTrack::new("v:0", TrackType::VIDEO);
                v.width = w;
                v.height = h;
                v.selected = true;
                v.playable = video_mime.as_deref().is_none_or(|m| decoder::plays_video(self.mode, m));
                v.sample_mime_type = video_mime;
                tracks.push(v);
            }
            if let Some(ex) = &engine_ex {
                let mut reported = Vec::new();
                let audio = audio_streams(ex);
                // The container's description of each, where it lists as many (the engine's streams are its tracks
                // in order).
                let described = container.len() == audio.len();
                for (n, &i) in audio.iter().enumerate() {
                    let mut a = MediaTrack::new(format!("a:{i}"), TrackType::AUDIO);
                    a.sample_mime_type = stream_mime(ex, i);
                    // (stage 18) Windows' decoder or KompozR's, as the mode says
                    a.playable = a.sample_mime_type.as_deref().is_none_or(|m| sound_decoder::plays_sound(self.mode, m));
                    a.label = stream_string(ex, i, &MF_SD_STREAM_NAME);
                    a.language = stream_string(ex, i, &MF_SD_LANGUAGE);
                    if described {
                        a.label = container[n].label.clone();
                        a.language = a.language.or_else(|| container[n].language.clone());
                    }
                    reported.push((i, a.language.clone()));
                    a.selected = match self.audio_wanted.load(Ordering::Acquire) {
                        // SAFETY: as above.
                        u32::MAX => unsafe { ex.GetStreamSelection(i) }.is_ok_and(|b| b.as_bool()),
                        // (the default, switched to as it plays)
                        chosen => i == chosen,
                    };
                    tracks.push(a);
                }
                // (what the app chooses from; none listed for a moment — a source being opened again — keeps the
                // last)
                if !reported.is_empty() {
                    *lock(&self.reported_audio) = reported;
                }
            }
        }
        {
            let text = lock(&self.text);
            for (n, t) in text.tracks.iter().enumerate() {
                let mut track = MediaTrack::new(format!("t:{n}"), TrackType::TEXT);
                track.label = t.label.clone();
                track.language = t.language.clone();
                track.selected = text.choice == n as i32;
                track.sample_mime_type = Some(t.mime.to_string());
                tracks.push(track);
            }
        }
        Some(tracks)
    }

    /// The cues of the chosen track containing the position, reported when they changed.
    pub(super) fn report_cues(&self, position_ms: i64) {
        let cues = {
            let mut text = lock(&self.text);
            let choice = text.choice;
            let now: Vec<String> = if choice < 0 {
                Vec::new()
            } else {
                text.cues
                    .iter()
                    .filter(|c| c.track as i32 == choice && c.start_ms <= position_ms && position_ms < c.end_ms)
                    .map(|c| c.text.clone())
                    .collect()
            };
            if now == text.reported {
                return;
            }
            text.reported = now.clone();
            now
        };
        self.report(|l| l.on_cues(cues));
    }

    // ---- The render thread ----

    pub(super) fn render_loop(self: Arc<Self>) {
        // (told however the thread ends: a release waits for it)
        struct Told<'a>(&'a Ended);
        impl Drop for Told<'_> {
            fn drop(&mut self) {
                self.0.set();
            }
        }
        let _told = Told(&self.render_ended);
        while self.running.load(Ordering::Acquire) {
            // An audio switch in flight landed: a variant chosen meanwhile is opened now.
            let mut reloaded = false;
            {
                let mut inner = lock(&self.inner);
                if let (Some((since, from)), Some(engine)) = (inner.switch_since, inner.engine.clone())
                    && !self.is_released()
                {
                    let elapsed = since.elapsed();
                    // SAFETY: getters of the session's engine, under its lock.
                    let (seeking, now) = unsafe { (engine.IsSeeking().as_bool(), engine.GetCurrentTime()) };
                    let moved =
                        !self.playing.load(Ordering::Acquire) || seconds_to_ms(now).is_some_and(|ms| ms != from);
                    if elapsed >= SWITCH_LIMIT || (elapsed >= SWITCH_SETTLE && !seeking && moved) {
                        inner.switch_since = None;
                        if let Some((index, url)) = inner.reload_queued.take() {
                            self.reload(&mut inner, &engine, index, url);
                            reloaded = true;
                        }
                    }
                }
            }
            if reloaded {
                self.report_tracks();
            }
            // A source opened again (a variant chosen) can play: back to where it was (not the app's seek), playing
            // again if the session plays; the app's audio choice found among its streams (numbered as the new
            // source has them), switched to once it plays on.
            let resume = self.reload_resume.swap(-1, Ordering::AcqRel);
            if resume >= 0 {
                let mut inner = lock(&self.inner);
                if let Some(engine) = inner.engine.clone().filter(|_| !self.is_released()) {
                    let choice = lock(&self.audio_choice).clone();
                    let wanted = match (choice, inner.engine_ex.as_ref()) {
                        (Some(choice), Some(ex)) => choice.among(&self.audio_languages(ex)).unwrap_or(u32::MAX),
                        _ => u32::MAX,
                    };
                    self.audio_wanted.store(wanted, Ordering::Release);
                    self.reload_landing.store(resume, Ordering::Release);
                    inner.landing_since = Instant::now();
                    self.skip_seek.store(true, Ordering::Release);
                    self.seek_or_queue(&mut inner, resume, false);
                    if self.playing.load(Ordering::Acquire) {
                        // SAFETY: the session's engine, under its lock.
                        let _ = unsafe { engine.Play() };
                    }
                }
                drop(inner);
                self.report_tracks();
            }
            self.deliver_events();
            // A key-frame seek: its key frame found here (reading the source outside the session's lock: the UI
            // thread's commands never wait on it), then sought to exactly.
            let key_seek = self.key_seek_ms.swap(-1, Ordering::AcqRel);
            if key_seek >= 0 {
                let key = self.closest_key_frame(key_seek);
                let mut inner = lock(&self.inner);
                // (a seek asked meanwhile owns the position)
                if self.key_seek_ms.load(Ordering::Acquire) < 0 && !self.is_released() {
                    match key {
                        Some(key) => self.seek_or_queue(&mut inner, key, false),
                        None => self.seek_or_queue(&mut inner, key_seek, true),
                    }
                }
            }
            let mut frame: Option<Arc<GpuVideoFrame>> = None;
            let mut seek_landed = false;
            let mut tracks_changed = false;
            let mut idle;
            {
                let mut inner = lock(&self.inner);
                if !self.running.load(Ordering::Acquire) {
                    break;
                }
                idle = !self.playing.load(Ordering::Acquire);
                if let Some(engine) = inner.engine.clone().filter(|_| self.ready.load(Ordering::Acquire)) {
                    // SAFETY: the session's engine (and device), under its lock; the textures are the session's.
                    unsafe {
                        // Some sources (ASF) don't always answer a seek with SEEKED: once the engine is no longer
                        // seeking, the seek is over whatever it said.
                        if self.seek_pending.load(Ordering::Acquire)
                            && !engine.IsSeeking().as_bool()
                            && inner.seek_issued_at.elapsed() > SEEK_SETTLE
                        {
                            self.seek_pending.store(false, Ordering::Release);
                            if self.queued_seek_ms.load(Ordering::Acquire) < 0 {
                                seek_landed = true;
                            }
                        }
                        let queued = self.queued_seek_ms.load(Ordering::Acquire);
                        if queued >= 0 && !self.seek_pending.load(Ordering::Acquire) {
                            self.queued_seek_ms.store(-1, Ordering::Release);
                            let approximate = self.queued_approximate.load(Ordering::Acquire);
                            self.issue_seek(&mut inner, queued, approximate);
                        }
                        // A live stream (no finite duration): its seekable window.
                        if !engine.GetDuration().is_finite()
                            && let Ok(range) = engine.GetSeekable()
                            && range.GetLength() > 0
                            && let (Ok(a), Ok(b)) = (range.GetStart(0), range.GetEnd(range.GetLength() - 1))
                        {
                            self.seekable_start.store((a * 1000.0) as i64, Ordering::Release);
                            self.seekable_end.store((b * 1000.0) as i64, Ordering::Release);
                        }
                        let seeking = self.seek_pending.load(Ordering::Acquire)
                            || self.queued_seek_ms.load(Ordering::Acquire) >= 0;
                        if !seeking && let Some(ms) = seconds_to_ms(engine.GetCurrentTime()) {
                            self.position_ms.store(ms, Ordering::Release);
                            // Over the silence playback is in, if one worth it is known (the effect sees the audio
                            // as the engine decodes it, ahead of what is heard).
                            let playing = self.playing.load(Ordering::Acquire);
                            let fast_now = self.fast.load(Ordering::Acquire);
                            if playing
                                && !fast_now
                                && let Some(target) = self.skipper.jump_from(ms)
                            {
                                media_log(|| format!("silence skipped to {target} ms"));
                                self.skip_seek.store(true, Ordering::Release);
                                self.issue_seek(&mut inner, target, false);
                            } else {
                                // None known ahead: the silence going on plays fast until the sound is back.
                                let fast = playing && self.skipper.silent_now(ms, fast_now);
                                if fast != self.fast.swap(fast, Ordering::AcqRel) {
                                    let rate = f32::from_bits(self.rate_bits.load(Ordering::Acquire));
                                    let rate = if fast { rate * SKIP_FAST_RATE } else { rate };
                                    media_log(|| format!("silence at {ms} ms: fast {fast}"));
                                    let _ = engine.SetPlaybackRate(rate as f64);
                                }
                            }
                        }
                        idle &= !seeking;
                        // The source opened again plays on from where it was taken back (paused: its seek landed):
                        // its reload is over.
                        let landing = self.reload_landing.load(Ordering::Acquire);
                        if landing >= 0 {
                            let position = self.position_ms.load(Ordering::Acquire);
                            let on = !seeking
                                && (!self.playing.load(Ordering::Acquire) || position >= landing + RELOAD_PLAYED_ON_MS);
                            if on || inner.landing_since.elapsed() >= SWITCH_LIMIT {
                                self.reload_landing.store(-1, Ordering::Release);
                            } else {
                                idle = false;
                            }
                        }
                        // The audio stream asked for while playing, once the asks have settled, no seek nor other
                        // switch is in flight and the source isn't being opened again (switched to once it can play,
                        // after its resume).
                        let wanted = self.audio_wanted.load(Ordering::Acquire);
                        if wanted != u32::MAX
                            && self.playing.load(Ordering::Acquire)
                            && !seeking
                            && inner.switch_since.is_none()
                            && !self.reloading()
                        {
                            if inner.audio_asked_at.elapsed() >= AUDIO_SETTLE {
                                self.audio_wanted.store(u32::MAX, Ordering::Release);
                                self.select_audio_stream(&mut inner, wanted);
                                tracks_changed = true;
                            } else {
                                idle = false;
                            }
                        }
                        if self.audio_pending.load(Ordering::Acquire) {
                            if let Some(ex) = inner.engine_ex.clone() {
                                self.choose_default_audio(&ex);
                            }
                            self.audio_pending.store(false, Ordering::Release);
                            tracks_changed = true;
                        }
                        if !self.audio_only && engine.HasVideo().as_bool() {
                            frame = self.transfer(&mut inner, &engine);
                        }
                        // A paused exact seek is over when the frame at its target is transferred; if none comes
                        // once it landed, it is issued again.
                        let wanted = inner.frame_wanted_ms;
                        let presented = self.presented_ms.load(Ordering::Acquire);
                        if wanted >= 0
                            && (self.playing.load(Ordering::Acquire)
                                || (frame.is_some() && (presented - wanted).abs() <= SEEK_FRAME_TOLERANCE_MS))
                        {
                            inner.frame_wanted_ms = -1;
                        } else if wanted >= 0 && !seeking {
                            idle = false;
                            match inner.frame_wanted_since {
                                None => inner.frame_wanted_since = Some(Instant::now()),
                                Some(since) if since.elapsed() > SEEK_FRAME_RETRY => {
                                    inner.frame_retries += 1;
                                    if inner.frame_retries <= SEEK_FRAME_RETRIES {
                                        // Seeking to the same time again does nothing: through another position first
                                        // (its SEEKED a superseded one's, not reported), then back.
                                        media_log(|| format!("seek to {wanted} again: no frame"));
                                        let detour = if wanted >= SEEK_DETOUR_MS { 0 } else { wanted + SEEK_DETOUR_MS };
                                        self.seek_pending.store(true, Ordering::Release);
                                        inner.seek_issued_at = Instant::now();
                                        self.queued_approximate.store(false, Ordering::Release);
                                        self.queued_seek_ms.store(wanted, Ordering::Release);
                                        inner.frame_wanted_since = None;
                                        let t = detour as f64 / 1000.0;
                                        if let Some(ex) = &inner.engine_ex {
                                            let _ = ex.SetCurrentTimeEx(t, MF_MEDIA_ENGINE_SEEK_MODE_NORMAL);
                                        } else {
                                            let _ = engine.SetCurrentTime(t);
                                        }
                                    } else {
                                        inner.frame_wanted_ms = -1;
                                    }
                                }
                                Some(_) => {}
                            }
                        }
                    }
                }
            }
            // Reports outside the lock (the engine's own change told by its notification too).
            if self.tracks_changed.swap(false, Ordering::AcqRel) | tracks_changed {
                self.report_tracks();
            }
            if let Some(frame) = frame {
                self.frames_shown.fetch_add(1, Ordering::AcqRel);
                if let Some(output) = &self.output
                    && !self.is_released()
                {
                    let size = frame.display_size;
                    output.publish_video(frame);
                    let changed = {
                        let mut reported = lock(&self.reported_size);
                        std::mem::replace(&mut *reported, size) != size
                    };
                    if changed {
                        // An adaptive stream switched its resolution.
                        self.report(|l| l.on_video_size(size.0, size.1));
                        self.report_tracks();
                    }
                }
            }
            if seek_landed && !self.skip_seek.swap(false, Ordering::AcqRel) {
                let at = self.position_ms.load(Ordering::Acquire);
                self.report(|l| l.on_seek_completed(at));
            }
            if self.ready.load(Ordering::Acquire) {
                self.report_cues(self.position_ms.load(Ordering::Acquire));
            }
            let guard = lock(&self.wake.0);
            let active = Instant::now() < *guard;
            let tick = if idle && !active { IDLE_TICK } else { TICK };
            let _ = self.wake.1.wait_timeout(guard, tick);
        }
    }

    /// The engine's new frame, if it has one, for the GPU: a shared texture the renderer imports, or (where it
    /// can't) read back into memory. Under the lock.
    ///
    /// # Safety
    /// `engine` is the session's, `inner` its locked state.
    unsafe fn transfer(&self, inner: &mut Inner, engine: &IMFMediaEngine) -> Option<Arc<GpuVideoFrame>> {
        let mut pts = 0i64;
        // SAFETY: the raw call (S_FALSE, no new frame, is a success the binding wouldn't tell apart).
        let hr = unsafe { (Interface::vtable(engine).OnVideoStreamTick)(Interface::as_raw(engine), &mut pts) };
        // (stage 17 V7) A native layer's window: the frame presented there, nothing handed to the output. (stage 18)
        // KompozR's decoders' frames, and every frame while a colour transform or a look applies, drawn by its
        // renderer; the engine's own presented by the engine otherwise — but for a stream stored turned the engine
        // doesn't turn (TransferVideoFrame gives the stored picture: a phone's portrait clip shown on its side),
        // drawn by the renderer turned upright.
        // (stage 18) Where the session's frames come from the link (KompozR's decoders', the video effect's copies of
        // Windows' decoders'), a time it has none for holds the frame shown: the engine's conversion of it (Windows'
        // video processor's: HDR tone mapped to SDR, chroma filled from padding...) is never shown in its place.
        // (stage 18) Never no picture: a link that has had no frame for STARVED while the engine had one falls back to
        // the engine's (its frame then shown, whether the engine tells it new or not).
        let link = self.link.as_ref();
        let (supplied, ran_out) =
            inner.wait.tick(link.is_some_and(|l| l.supplies_frames()), |t| link.is_some_and(|l| l.pushed_since(t)));
        let mut hr = hr;
        if let Some(at) = ran_out {
            media_log(|| format!("{}: no frame of the decoder's for {STARVED:?}: the media engine's shown", self.uri));
            if hr != HRESULT(0) {
                (hr, pts) = (HRESULT(0), at);
            }
        }
        if inner.native.as_ref().is_some_and(|n| hr == HRESULT(0) || n.dirty) {
            let mut fresh = hr == HRESULT(0);
            let mut frame = None;
            if fresh && pts >= 0 {
                frame = self.link.as_ref().and_then(|l| l.frame_at(pts)).map(|own| self.own_frame(own, pts));
                // (the same frame told again: KompozR's, already presented, stays)
                fresh = frame.is_some() || (inner.own_shown != Some(pts) && !supplied);
                self.waited(inner, pts, frame.is_some(), supplied);
                inner.own_shown = if frame.is_some() { Some(pts) } else { inner.own_shown.filter(|_| !fresh) };
                let turned = !self.turn.load(Ordering::Acquire).is_multiple_of(360);
                if fresh && frame.is_none() && (turned || self.output.as_ref().is_some_and(|o| o.has_transform())) {
                    // SAFETY: as this function's.
                    frame = unsafe { self.server_frame(inner, engine, pts) };
                }
            }
            if let (Some(f), Some(output)) = (frame.as_ref(), self.output.as_ref()) {
                output.apply_transform(f);
            }
            let device = inner.device.clone();
            let native = inner.native.as_mut()?;
            let again = if fresh { None } else { native.last_own.clone() };
            let shown = frame.or(again);
            let had = shown.is_some();
            if let (Some(f), Some(device)) = (shown, device)
                && native.present_own(&device, &f)
            {
                if fresh && pts >= 0 {
                    self.presented_ms.store((pts + 9_999) / 10_000, Ordering::Release);
                }
                return None;
            }
            // (none of the link's to show yet: the layer waits for the first)
            if supplied && !had {
                return None;
            }
            native.last_own = None;
            if native.hdr {
                native.own = None;
            }
            let (mut w, mut h) = (0u32, 0u32);
            // SAFETY: a getter, the sizes written; the engine's frame presented under the lock.
            unsafe {
                if engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)).is_ok() && w > 0 && h > 0 {
                    let _ = native.present(engine, (w, h));
                    if hr == HRESULT(0) && pts >= 0 {
                        self.presented_ms.store((pts + 9_999) / 10_000, Ordering::Release);
                    }
                }
            }
            return None;
        }
        if hr != HRESULT(0) || inner.native.is_some() {
            return None;
        }
        // (stage 18) A frame of KompozR's decoders: shown as decoded (its own colours, layout and dynamic HDR
        // metadata; the engine's conversion has only Media Foundation's colours, and 10-bit RGB or averaged chroma
        // for some layouts).
        if pts >= 0
            && let Some(own) = self.link.as_ref().and_then(|l| l.frame_at(pts))
        {
            self.presented_ms.store((pts + 9_999) / 10_000, Ordering::Release);
            self.waited(inner, pts, true, supplied);
            inner.own_shown = Some(pts);
            return Some(self.own_frame(own, pts));
        }
        if pts >= 0 {
            self.waited(inner, pts, false, supplied);
        }
        // (the frame of KompozR's at this time told again: it is on screen already; none for it: the last stays)
        if inner.own_shown == Some(pts) || supplied {
            return None;
        }
        inner.own_shown = None;
        // SAFETY: as this function's.
        let frame = unsafe { self.server_frame(inner, engine, pts) };
        if frame.is_some() && pts >= 0 {
            self.presented_ms.store((pts + 9_999) / 10_000, Ordering::Release);
        }
        frame
    }

    /// (stage 18) The wait for the link's frames kept ([`LinkWait::shown`]): `linked`, a frame of the link's shown at
    /// `pts`; held, else, where the link's frames are shown and the one shown isn't `pts`'s.
    fn waited(&self, inner: &mut Inner, pts: i64, linked: bool, supplied: bool) {
        let held = supplied && inner.own_shown != Some(pts);
        if inner.wait.shown(pts, linked, held) {
            media_log(|| format!("{}: the decoder's frames again", self.uri));
        }
    }

    /// The engine's frame at `pts` transferred into a texture of ours (shared with the renderer where it can be, else
    /// read back), as a frame the renderer converts.
    ///
    /// # Safety
    /// As [`transfer`](Shared::transfer)'s.
    unsafe fn server_frame(&self, inner: &mut Inner, engine: &IMFMediaEngine, pts: i64) -> Option<Arc<GpuVideoFrame>> {
        let (mut w, mut h) = (0u32, 0u32);
        // SAFETY: a getter, the sizes written.
        unsafe { engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)) }.ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let device = inner.device.clone()?;
        let hdr = *lock(&self.hdr);
        let imports = kompoz_video::video_imports();
        let shared = device.luid.is_some() && imports.d3d11_adapter_luid == device.luid;
        let shape = (w, h, hdr.is_some(), shared);
        if inner.targets.first().is_none_or(|t| t.shape != shape) {
            // (GetNativeVideoSize is the shown size: its pixels' aspect ratio applied — CI's facts, V6d.)
            media_log(|| {
                let (mut ax, mut ay) = (0u32, 0u32);
                // SAFETY: a getter, the ratio written.
                let _ = unsafe { engine.GetVideoAspectRatio(Some(&mut ax), Some(&mut ay)) };
                let streams = inner.engine_ex.as_ref().map(|ex| {
                    (0..stream_count(ex))
                        .filter(|&i| is_major(ex, i, &MFMediaType_Video))
                        .map(|i| {
                            let size = stream_u64(ex, i, &MF_MT_FRAME_SIZE).map(|s| (s >> 32, s & 0xffff_ffff));
                            let par = stream_u64(ex, i, &MF_MT_PIXEL_ASPECT_RATIO).map(|s| (s >> 32, s & 0xffff_ffff));
                            format!("stream {i}: size {size:?} pixels {par:?}")
                        })
                        .collect::<Vec<_>>()
                });
                format!("frames of {}: native {w}x{h}, aspect {ax}:{ay}, {streams:?}", self.uri)
            });
        }
        inner.targets.retain(|t| t.shape == shape);
        // A texture the renderer is done with (or a new one: at most four in flight).
        let index = match inner.targets.iter().position(|t| !t.busy.load(Ordering::Acquire)) {
            Some(i) => i,
            None if inner.targets.len() < 4 => {
                inner.targets.push(Target::new(&device, shape)?);
                inner.targets.len() - 1
            }
            None => return None,
        };
        let target = &mut inner.targets[index];
        let src = MFVideoNormalizedRect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
        let dst = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        // SAFETY: the engine writes its frame into our texture (a render target of its device's).
        unsafe { engine.TransferVideoFrame(&target.texture, Some(&src), &dst, Some(&black)) }.ok()?;
        let format = if hdr.is_some() { VideoPixelFormat::Rgba16f } else { VideoPixelFormat::Rgba8 };
        let color = match hdr {
            // (scRGB: linear BT.709, 1.0 = 80 cd/m², past 1 the HDR range.)
            Some(metadata) => VideoColor {
                transfer: ColorTransfer::Linear,
                primaries: ColorPrimaries::Bt709,
                range: ColorRange::Full,
                hdr: Some(metadata),
                ..VideoColor::BT709
            },
            None => VideoColor { range: ColorRange::Full, ..VideoColor::BT709 },
        };
        let mut frame = if shared {
            // The writes waited for (the renderer reads the texture on another API's queue), then handed over.
            // SAFETY: the shared device's immediate context (multithread-protected); the query its own.
            unsafe {
                device.context.End(&target.done);
                device.context.Flush();
                let deadline = Instant::now() + Duration::from_millis(250);
                let context = &device.context;
                // (The raw call: S_FALSE, not done yet, is a success the binding wouldn't tell apart.)
                let pending = || {
                    (Interface::vtable(context).GetData)(
                        Interface::as_raw(context),
                        Interface::as_raw(&target.done),
                        std::ptr::null_mut(),
                        0,
                        0,
                    ) != HRESULT(0)
                };
                while pending() && Instant::now() < deadline {
                    std::thread::yield_now();
                }
            }
            target.busy.store(true, Ordering::Release);
            let busy = target.busy.clone();
            let mut frame = GpuVideoFrame::new(
                w as i32,
                h as i32,
                format,
                color,
                VideoBuffer::D3D11Texture { handle: kompoz_media_engine::NativeHandle(target.handle.0 as usize) },
                Some(Box::new(move || busy.store(false, Ordering::Release))),
            );
            frame.buffer_id = Some(target.id);
            frame
        } else {
            let staging = target.staging.as_ref()?;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: the shared device's immediate context (multithread-protected): the copy, then the staging
            // texture mapped to read (its rows `RowPitch` apart), unmapped after.
            unsafe {
                device.context.CopyResource(staging, &target.texture);
                device.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?;
            }
            let texel = if hdr.is_some() { 8 } else { 4 };
            let (wu, hu, pitch) = (w as usize, h as usize, mapped.RowPitch as usize);
            // SAFETY: the mapped rows, read while mapped.
            let data = unsafe { std::slice::from_raw_parts(mapped.pData as *const u8, pitch * (hu - 1) + wu * texel) }
                .to_vec();
            // SAFETY: as above.
            unsafe { device.context.Unmap(staging, 0) };
            let mut data = data;
            if hdr.is_none() {
                // (The engine leaves the alpha as it was: opaque.)
                for y in 0..hu {
                    for px in data[y * pitch..y * pitch + wu * 4].as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                }
            }
            GpuVideoFrame::from_planes(
                w as i32,
                h as i32,
                format,
                color,
                data,
                vec![PlaneLayout { offset: 0, stride: pitch }],
            )
        };
        // (stage 17 V9) The container's colours: a camera's log (an SDR frame's values are its code values), each
        // frame's HDR10+ (the scRGB frame's tone mapping aims at its scene's peak).
        self.color.apply(&mut frame, (pts >= 0).then_some(pts / 10));
        let turn = self.turn.load(Ordering::Acquire);
        frame.quarter_turns = (turn / 90) as i32 % 4;
        frame.display_size = if turn % 180 == 90 { (h as i32, w as i32) } else { (w as i32, h as i32) };
        Some(Arc::new(frame))
    }

    /// A frame of KompozR's decoders as the session shows it: the container's colours applied, turned as the
    /// stream says.
    fn own_frame(&self, frame: Arc<GpuVideoFrame>, pts: i64) -> Arc<GpuVideoFrame> {
        // (the link hands each frame over once: the only reference)
        let mut frame = match Arc::try_unwrap(frame) {
            Ok(f) => f,
            Err(shared) => return shared,
        };
        self.color.apply(&mut frame, Some(pts / 10));
        // (stage 18) HDR10's static metadata the decoder's type didn't carry: the stream's
        if frame.is_hdr()
            && let Some(stream) = *lock(&self.hdr)
        {
            let mut hdr = frame.color.hdr.unwrap_or_default();
            let fill = |v: &mut f32, from: f32| {
                if *v <= 0.0 {
                    *v = from;
                }
            };
            fill(&mut hdr.max_mastering_luminance, stream.max_mastering_luminance);
            fill(&mut hdr.min_mastering_luminance, stream.min_mastering_luminance);
            fill(&mut hdr.max_content_light_level, stream.max_content_light_level);
            fill(&mut hdr.max_frame_average_light_level, stream.max_frame_average_light_level);
            frame.color.hdr = Some(hdr);
        }
        let turn = self.stream_turn.load(Ordering::Acquire);
        frame.quarter_turns = (turn / 90) as i32 % 4;
        if turn % 180 == 90 {
            frame.display_size = (frame.display_size.1, frame.display_size.0);
        }
        Arc::new(frame)
    }

    // ---- The subtitles' reader ----

    /// The media's subtitle tracks listed (reported with the tracks), then, once a text track is chosen, their cues
    /// read — from the container itself, on a thread of the session's own, until the session is released.
    pub(super) fn reader_loop(self: Arc<Self>) {
        let listed = match MediaBytes::open(&self).map(|bytes| text::read(bytes, false)) {
            Some(Ok(listed)) => listed,
            Some(Err(e)) => return media_log(|| format!("subtitles of {}: {e}", self.uri)),
            None => return,
        };
        if !self.running.load(Ordering::Acquire) {
            return;
        }
        media_log(|| format!("tracks of {}: {:?} {:?}", self.uri, listed.audio, listed.streams));
        let has_text = !listed.streams.is_empty();
        {
            let mut text = lock(&self.text);
            text.tracks = listed
                .streams
                .into_iter()
                .map(|s| TextTrack { language: s.language, label: s.label, mime: s.codec.mime() })
                .collect();
            text.audio = listed.audio;
            if !text.audio.is_empty() {
                self.audio_pending.store(true, Ordering::Release);
            }
        }
        if self.audio_pending.load(Ordering::Acquire) {
            self.wake();
        } else {
            self.report_tracks();
        }
        if !has_text {
            return;
        }
        // Waits for a text track to be chosen.
        {
            let mut text = lock(&self.text);
            while !text.read_asked && self.running.load(Ordering::Acquire) {
                text = self.reader_wake.wait(text).unwrap_or_else(|e| e.into_inner());
            }
        }
        let read = match MediaBytes::open(&self).map(|bytes| text::read(bytes, true)) {
            Some(Ok(read)) => read,
            Some(Err(e)) => return media_log(|| format!("subtitles of {}: {e}", self.uri)),
            None => return,
        };
        let cues = read.cues.len();
        lock(&self.text).cues = read
            .cues
            .into_iter()
            .map(|c| Cue { track: c.stream, start_ms: c.start_ms, end_ms: c.end_ms, text: c.text })
            .collect();
        media_log(|| format!("{cues} cues read from {}", self.uri));
        self.wake();
    }
}
