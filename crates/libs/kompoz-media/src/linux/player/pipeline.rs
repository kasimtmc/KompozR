//! The pipeline driven through its bus: its state, seeks and adaptive variants, its streams and their selection,
//! the tracks and cues reported, the bus's messages and loop, frames presented, and silence skipped.

use super::*;

impl Shared {
    pub(super) fn f(&self) -> &'static Functions {
        &self.lib.f
    }

    /// Reports through the listener unless released (the callback lock held meanwhile).
    pub(super) fn report(&self, what: impl FnOnce(&SessionListener)) {
        let released = self.released.lock().unwrap_or_else(|e| e.into_inner());
        if !*released {
            what(&self.listener);
        }
    }

    fn is_released(&self) -> bool {
        *self.released.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn post_application(&self, name: &CStr) {
        let f = self.f();
        // SAFETY: a new structure handed to a new message (which takes it), posted on the pipeline's bus (which
        // takes the message); the bus is the pipeline's, unreferenced after.
        unsafe {
            let bus = (f.gst_element_get_bus)(self.pipeline);
            let message =
                (f.gst_message_new_application)(std::ptr::null_mut(), (f.gst_structure_new_empty)(name.as_ptr()));
            (f.gst_bus_post)(bus, message);
            (f.gst_object_unref)(bus);
        }
    }

    pub(super) fn set_state(&self, state: c_uint) {
        // SAFETY: the pipeline lives as long as the session.
        let change = || unsafe { (self.f().gst_element_set_state)(self.pipeline, state) };
        // ((stage 20) a change up — from READY after a video sink's swap too —: its typefinds held while it runs)
        if state > self.current_state() {
            self.typefinds.up(change)
        } else {
            change()
        };
    }

    fn current_state(&self) -> c_uint {
        let mut state = STATE_NULL;
        // SAFETY: as above, the state written into `state` (no wait).
        unsafe { (self.f().gst_element_get_state)(self.pipeline, &mut state, std::ptr::null_mut(), 0) };
        state
    }

    /// Where a variant's change drops what was buffered from: the frame on screen when paused, else the position.
    pub(super) fn variant_seek_position(&self) -> i64 {
        let playing = lock(&self.state).want_playing;
        let presented = self.presented_ms.load(Ordering::Acquire);
        if !playing && presented >= 0 { presented } else { self.query_position() }
    }

    /// The manifest read again for what GStreamer's demuxers don't tell (on a thread of its own): its video variants
    /// (two or more: the `v:` tracks) and its events.
    pub(super) fn read_manifest(self: &Arc<Self>, manifest_uri: String) {
        let Some(format) = kompoz_media_engine::streaming::streaming_format_for(&manifest_uri) else { return };
        let sh = Arc::downgrade(self);
        let headers: Vec<(String, String)> = self.headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let video = !self.audio_only;
        let _ = std::thread::Builder::new().name("kompoz-media-manifest".into()).spawn(move || {
            let read = kompoz_media_engine::http::fetch_text(&manifest_uri, &headers).and_then(|(text, url)| {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as i64);
                format.parse(&text, &url, now)
            });
            let presentation = match read {
                Ok(p) => p,
                Err(why) => {
                    media_log(|| format!("{manifest_uri}: its manifest wasn't read again ({why})"));
                    return;
                }
            };
            let mut variants: Vec<(i32, i32, u64, u64)> = presentation
                .tracks_of(TrackType::VIDEO)
                .filter(|t| t.width > 0 && t.height > 0)
                .map(|t| {
                    // (hlsdemux2 compares its range with a variant's AVERAGE-BANDWIDTH when it has one)
                    let pinned =
                        t.attributes.get("AVERAGE-BANDWIDTH").and_then(|a| a.parse().ok()).unwrap_or(t.bitrate);
                    // (the size it is shown at: what the frames' size is compared with)
                    let (w, h) = t.display_size();
                    (w, h, t.bitrate, pinned)
                })
                .collect();
            variants.dedup();
            let variant_mime = presentation.tracks_of(TrackType::VIDEO).find_map(|t| t.sample_mime_type());
            let Some(sh) = sh.upgrade() else { return };
            {
                let mut s = lock(&sh.state);
                if video && variants.len() > 1 {
                    s.variants = variants;
                }
                s.variant_mime = variant_mime;
                s.events = presentation.events;
            }
            sh.post_application(c"kompoz-tracks");
        });
    }

    /// (stage 20) The position heard now in µs (the sink's: its latency counted), or the last one known.
    pub(super) fn query_position_us(&self) -> i64 {
        let mut position: i64 = 0;
        // SAFETY: as above.
        let ok = unsafe { (self.f().gst_element_query_position)(self.pipeline, FORMAT_TIME, &mut position) };
        if ok != 0 && position >= 0 {
            self.last_position_ms.store(ms_down(position as u64), Ordering::Relaxed);
            return position / 1000;
        }
        self.last_position_ms.load(Ordering::Relaxed) * 1000
    }

    pub(super) fn query_position(&self) -> i64 {
        let mut position: i64 = 0;
        // SAFETY: as above.
        let ok = unsafe { (self.f().gst_element_query_position)(self.pipeline, FORMAT_TIME, &mut position) };
        if ok != 0 && position >= 0 {
            self.last_position_ms.store(ms_down(position as u64), Ordering::Relaxed);
        }
        self.last_position_ms.load(Ordering::Relaxed)
    }

    /// Pins the adaptive demuxer's bitrate range on the variant chosen (or frees it), then drops what it buffered of
    /// another with a seek to `at` (not reported: the player asked for none). Lock held.
    pub(super) fn apply_variant_locked(&self, s: &mut State, at: i64) {
        if s.demux == 0 {
            return;
        }
        let bitrate = usize::try_from(s.variant_choice)
            .ok()
            .and_then(|i| s.variants.get(i))
            .map_or(0, |v| v.3.min(u64::from(c_uint::MAX)) as c_uint);
        let f = self.f();
        let demux = s.demux as Ptr;
        // SAFETY: the demuxer is alive as long as the pipeline (the session's); `min-bitrate`, `max-bitrate` and
        // `start-bitrate` are guint properties.
        unsafe {
            (f.g_object_set)(
                demux,
                c"min-bitrate".as_ptr(),
                bitrate,
                c"max-bitrate".as_ptr(),
                bitrate,
                std::ptr::null::<c_char>(),
            );
            if has_property(f, demux, c"start-bitrate") {
                (f.g_object_set)(demux, c"start-bitrate".as_ptr(), bitrate, std::ptr::null::<c_char>());
            }
            // The demuxers choose by their bandwidth estimate, which a set connection speed replaces — min-bitrate and
            // max-bitrate included (hlsdemux2: "max allowed is <connection-bitrate>"): the speed is the chosen
            // variant's own bitrate, so the highest variant within it is that one (a higher one, even twice as high
            // as the chosen — the next variant of a ladder doubling its rates — is beyond it); 0, automatic again.
            if has_property(f, demux, c"connection-bitrate") {
                (f.g_object_set)(demux, c"connection-bitrate".as_ptr(), bitrate, std::ptr::null::<c_char>());
            }
        }
        media_log(|| format!("variant {} pinned at {bitrate} b/s (seek to {at} ms)", s.variant_choice));
        if s.ready && !s.errored && !s.live && !s.seeking && at >= 0 {
            s.report_seek = false;
            self.issue_seek_locked(s, at);
        }
    }

    /// Delivers the manifest's events playback crossed since it last looked, once each, in time order. Bus thread.
    fn deliver_events(&self) {
        let due: Vec<TimedMetadata> = {
            let mut s = lock(&self.state);
            if s.events.is_empty() || !s.ready || s.errored || s.seeking {
                return;
            }
            let position = self.last_position_ms.load(Ordering::Relaxed);
            let from = s.events_from;
            s.events_from = position;
            if position < from {
                // (back: a loop wrapped)
                return;
            }
            s.events
                .iter()
                .filter(|e| e.presentation_time_ms > from && e.presentation_time_ms <= position)
                .cloned()
                .collect()
        };
        for e in due {
            self.report(|l| l.on_timed_metadata(e));
        }
    }

    // ---- Seeks (lock held) ----

    pub(super) fn issue_seek_locked(&self, s: &mut State, ms: i64) {
        let flags = SEEK_FLUSH | if s.closest_sync { SEEK_KEY_UNIT | SEEK_SNAP_NEAREST } else { SEEK_ACCURATE };
        self.issue_seek_flags_locked(s, ms, flags);
    }

    fn issue_seek_flags_locked(&self, s: &mut State, ms: i64, flags: c_uint) {
        s.seeking = true;
        s.seek_target = ms;
        s.events_from = ms - 1;
        s.seek_started = Some(Instant::now());
        s.ended = false;
        let f = self.f();
        // SAFETY: a new seek event (owned by the outbox until sent).
        let seek = unsafe {
            (f.gst_event_new_seek)(
                s.rate,
                FORMAT_TIME,
                flags,
                SEEK_TYPE_SET,
                ms.max(0) * MSECOND as i64,
                SEEK_TYPE_NONE,
                -1,
            )
        };
        // SAFETY: the event just made.
        s.seek_seqnum = unsafe { (f.gst_event_get_seqnum)(seek) };
        self.seek_flushed.store(false, Ordering::Release);
        if s.selection_seqnum != 0 {
            // (a track switch in flight: sent once it is done, see `State::selection_seqnum`; a seek held before
            // this one is replaced)
            let held = std::mem::replace(&mut s.held_seek, seek as usize);
            if held != 0 {
                // SAFETY: the seek held before, ours.
                unsafe { (f.gst_mini_object_unref)(held as Ptr) };
            }
            media_log(|| format!("a seek to {ms} ms waits for the track switch in flight"));
            return;
        }
        s.outbox.push(seek as usize);
    }

    /// The select-streams event of `seqnum` is done with (its STREAMS_SELECTED came, or it was refused): a seek held
    /// behind it goes.
    fn selection_done_locked(&self, s: &mut State, seqnum: u32) {
        if s.selection_seqnum == 0 || s.selection_seqnum != seqnum {
            return;
        }
        s.selection_seqnum = 0;
        let held = std::mem::take(&mut s.held_seek);
        if held != 0 {
            media_log(|| format!("the track switch done, the seek to {} ms goes", s.seek_target));
            s.seek_started = Some(Instant::now());
            s.outbox.push(held);
        }
    }

    /// Sends the events queued under the lock — never under it (a flushing seek waits for the streaming threads,
    /// which take the lock: a frame drawn, a cue) and never from a streaming thread (a seek from there deadlocks).
    pub(super) fn flush_outbox(&self) {
        let f = self.f();
        loop {
            let event = {
                let mut s = lock(&self.state);
                if s.outbox.is_empty() {
                    return;
                }
                s.outbox.remove(0) as Ptr
            };
            // SAFETY: an event of ours, its type read before it is handed to the pipeline (which takes it).
            let (r#type, seqnum) = unsafe { ((*(event as *const Event)).r#type, (f.gst_event_get_seqnum)(event)) };
            // SAFETY: as above.
            if unsafe { (f.gst_element_send_event)(self.pipeline, event) } != 0 {
                continue;
            }
            if r#type == EVENT_SELECT_STREAMS {
                // A selection refused: no switch to wait for.
                self.selection_done_locked(&mut lock(&self.state), seqnum);
                continue;
            }
            if r#type != EVENT_SEEK {
                continue;
            }
            // A seek refused: nothing will land. Treated as landed where it was asked.
            let report = {
                let mut s = lock(&self.state);
                if s.seeking && s.seek_seqnum == seqnum && s.pending_seek < 0 {
                    s.seeking = false;
                    s.seek_started = None;
                    media_log(|| format!("a seek to {} ms was refused", s.seek_target));
                    std::mem::take(&mut s.report_seek).then_some(s.seek_target)
                } else {
                    None
                }
            };
            if let Some(target) = report {
                self.report(|l| l.on_seek_completed(target));
            }
        }
    }

    // ---- Tracks ----

    /// The streams of `type` of the collection (not referenced), in order.
    pub(super) fn streams_of(&self, s: &State, r#type: c_uint) -> Vec<Ptr> {
        let collection = s.collection as Ptr;
        if collection.is_null() {
            return Vec::new();
        }
        let f = self.f();
        // SAFETY: the collection we hold a reference to; its streams live as long as it does.
        let n = unsafe { (f.gst_stream_collection_get_size)(collection) };
        (0..n)
            // SAFETY: as above.
            .map(|i| unsafe { (f.gst_stream_collection_get_stream)(collection, i) })
            // SAFETY: a stream of it.
            .filter(|&st| unsafe { (f.gst_stream_get_stream_type)(st) } & r#type != 0)
            .collect()
    }

    /// Why the media can't be played for its sound ([`unplayable_sound`]): its streams as the collection lists them,
    /// each told whether a decoder takes it.
    fn unplayable_sound(&self) -> Option<String> {
        let mut s = lock(&self.state);
        let mut tracks = Vec::new();
        for (kind, r#type) in [(STREAM_TYPE_VIDEO, TrackType::VIDEO), (STREAM_TYPE_AUDIO, TrackType::AUDIO)] {
            for stream in self.streams_of(&s, kind) {
                let d = self.describe(&mut s, stream);
                tracks.push(MediaTrack {
                    playable: d.decodable,
                    sample_mime_type: d.mime,
                    ..MediaTrack::new("", r#type)
                });
            }
        }
        unplayable_sound(&tracks, !self.audio_only)
    }

    pub(super) fn stream_id(&self, stream: Ptr) -> String {
        // SAFETY: a live stream; its id a C string it owns.
        unsafe { c_string((self.f().gst_stream_get_stream_id)(stream)) }
    }

    /// The default audio stream: the one the stream flags to select, else the first.
    fn default_audio(&self, s: &State) -> usize {
        let f = self.f();
        self.streams_of(s, STREAM_TYPE_AUDIO)
            .iter()
            // SAFETY: a live stream.
            .position(|&st| unsafe { (f.gst_stream_get_stream_flags)(st) } & STREAM_FLAG_SELECT != 0)
            .unwrap_or(0)
    }

    /// Sends the selection: the video (unless audio only), the audio chosen or the default one, the subtitles
    /// chosen if any — only when it differs from what GStreamer plays.
    pub(super) fn send_selection_locked(&self, s: &mut State) {
        if s.collection == 0 {
            return;
        }
        let mut ids: Vec<String> = Vec::new();
        if !self.audio_only
            && let Some(&video) = self.streams_of(s, STREAM_TYPE_VIDEO).first()
        {
            ids.push(self.stream_id(video));
        }
        let audio_index = if s.audio_choice >= 0 { s.audio_choice as usize } else { self.default_audio(s) };
        if let Some(&audio) = self.streams_of(s, STREAM_TYPE_AUDIO).get(audio_index) {
            ids.push(self.stream_id(audio));
        }
        if s.text_choice >= 0
            && let Some(&text) = self.streams_of(s, STREAM_TYPE_TEXT).get(s.text_choice as usize)
        {
            ids.push(self.stream_id(text));
        }
        // (GStreamer's default selection has the media's subtitles: without any chosen theirs stay selected, their cues not
        // reported. To drop them meant another selection as the preroll went on, which now and then stalled it or
        // failed it with a flow error.)
        let extra: Vec<String> = if s.text_choice < 0 {
            self.streams_of(s, STREAM_TYPE_TEXT).iter().map(|&t| self.stream_id(t)).collect()
        } else {
            Vec::new()
        };
        if let Some(selected) = &s.selected_ids {
            ids.extend(extra.into_iter().filter(|i| selected.contains(i)));
        }
        let same =
            s.selected_ids.as_ref().is_some_and(|sel| sel.len() == ids.len() && ids.iter().all(|i| sel.contains(i)));
        if ids.is_empty() || same {
            s.selection_deferred = false;
            return;
        }
        // Paused once ready, the switch waits for playback: decodebin3 drains the stream it leaves before it removes
        // its decoder, and a paused pipeline, its sinks prerolled, never drains it — the switch, and the next seek
        // behind it, would wait forever. Playing, it goes at once.
        if s.ready && !s.want_playing {
            s.selection_deferred = true;
            return;
        }
        let f = self.f();
        let c_ids: Vec<CString> = ids.iter().filter_map(|i| CString::new(i.as_str()).ok()).collect();
        let mut list: *mut GList = std::ptr::null_mut();
        for id in &c_ids {
            // SAFETY: a GList of borrowed strings, valid while the event is made (it copies them).
            list = unsafe { (f.g_list_append)(list, id.as_ptr() as Ptr) };
        }
        // SAFETY: as above; the list freed after (not its strings, ours).
        let event = unsafe { (f.gst_event_new_select_streams)(list) };
        // SAFETY: as above.
        unsafe { (f.g_list_free)(list) };
        s.selection_deferred = false;
        // SAFETY: the event just made.
        s.selection_seqnum = unsafe { (f.gst_event_get_seqnum)(event) };
        media_log(|| format!("select {ids:?} (seqnum {})", s.selection_seqnum));
        s.outbox.push(event as usize);
    }

    /// A stream's language, title and bitrate (its tags, or those first seen for it) and its codec's MIME type (its
    /// caps: Android's names, [`codec_mime`](kompoz_media_engine::codec_mime)).
    fn describe(&self, s: &mut State, stream: Ptr) -> Described {
        let f = self.f();
        let (mut language, mut title, mut bitrate, mut mime, mut decodable) = (None, None, 0u32, None, true);
        // SAFETY: a live stream; its tags a new reference, read and released.
        unsafe {
            let tags = (f.gst_stream_get_tags)(stream);
            if !tags.is_null() {
                let mut v: *mut c_char = std::ptr::null_mut();
                if (f.gst_tag_list_get_string)(tags, c"language-code".as_ptr(), &mut v) != 0 {
                    language = take_string(f, v);
                }
                let mut v: *mut c_char = std::ptr::null_mut();
                if (f.gst_tag_list_get_string)(tags, c"title".as_ptr(), &mut v) != 0 {
                    title = take_string(f, v);
                }
                if (f.gst_tag_list_get_uint)(tags, c"bitrate".as_ptr(), &mut bitrate) == 0 {
                    (f.gst_tag_list_get_uint)(tags, c"nominal-bitrate".as_ptr(), &mut bitrate);
                }
                (f.gst_mini_object_unref)(tags);
            }
            let caps = (f.gst_stream_get_caps)(stream);
            if !caps.is_null() {
                let text = take_string(f, (f.gst_caps_to_string)(caps)).unwrap_or_default();
                mime = kompoz_media_engine::codec_mime::of_gstreamer_caps(&text).map(str::to_string);
                decodable = self::decodable(f, caps, &text, self.mode);
                (f.gst_mini_object_unref)(caps);
            }
        }
        // A decoder replaces a stream's tags with its own: the language and title the demuxer gave stay.
        let id = self.stream_id(stream);
        match s.stream_labels.get(&id) {
            Some((l, t)) => {
                language = language.or_else(|| l.clone());
                title = title.or_else(|| t.clone());
            }
            None if language.is_some() || title.is_some() => {
                s.stream_labels.insert(id, (language.clone(), title.clone()));
            }
            None => {}
        }
        Described { language, title, bitrate: bitrate.min(i32::MAX as u32) as i32, mime, decodable }
    }

    /// Reports the tracks when they changed. Bus thread.
    fn report_tracks(&self) {
        let tracks = self.changed_tracks();
        self.flush_outbox();
        if let Some(tracks) = tracks {
            self.report(|l| l.on_tracks(tracks));
        }
    }

    /// The tracks, when they changed since last reported (none before the session is ready or once it failed).
    fn changed_tracks(&self) -> Option<Vec<MediaTrack>> {
        {
            let mut s = lock(&self.state);
            if !s.ready || s.errored {
                return None;
            }
            let mut tracks = Vec::new();
            let (w, h) = (self.display_width.load(Ordering::Relaxed), self.display_height.load(Ordering::Relaxed));
            // (the picture's codec: its stream's caps, else an adaptive stream's variants' codecs)
            let picture = self.streams_of(&s, STREAM_TYPE_VIDEO).first().map(|&stream| self.describe(&mut s, stream));
            let video_playable = picture.as_ref().is_none_or(|p| p.decodable);
            let video_mime = picture.and_then(|p| p.mime).or_else(|| s.variant_mime.clone());
            if !self.audio_only && s.variants.len() > 1 {
                // An adaptive stream's variants: the chosen one, else the one on screen (by its size).
                for (i, &(vw, vh, bitrate, _)) in s.variants.iter().enumerate() {
                    // (the one on screen: by its size and its tags' bitrate, two variants of one size apart)
                    let selected =
                        if s.variant_choice >= 0 { i as i32 == s.variant_choice } else { s.playing_variant == Some(i) };
                    tracks.push(MediaTrack {
                        width: vw,
                        height: vh,
                        bitrate: bitrate.min(i32::MAX as u64) as i32,
                        selected,
                        playable: video_playable,
                        sample_mime_type: video_mime.clone(),
                        ..MediaTrack::new(format!("v:{i}"), TrackType::VIDEO)
                    });
                }
            } else if !self.audio_only && w > 0 {
                tracks.push(MediaTrack {
                    width: w,
                    height: h,
                    selected: true,
                    playable: video_playable,
                    sample_mime_type: video_mime,
                    ..MediaTrack::new("v:0", TrackType::VIDEO)
                });
            }
            let selected = s.selected_ids.clone().unwrap_or_default();
            for (i, stream) in self.streams_of(&s, STREAM_TYPE_AUDIO).into_iter().enumerate() {
                let Described { language, title: label, bitrate, mime, decodable } = self.describe(&mut s, stream);
                // A rendition chosen is the one reported (an adaptive demuxer switches to it once what it buffered
                // at the other one has played).
                let is_selected = if s.audio_choice >= 0 {
                    i as i32 == s.audio_choice
                } else {
                    selected.contains(&self.stream_id(stream))
                };
                tracks.push(MediaTrack {
                    label,
                    language,
                    bitrate,
                    selected: is_selected,
                    playable: decodable,
                    sample_mime_type: mime,
                    ..MediaTrack::new(format!("a:{i}"), TrackType::AUDIO)
                });
            }
            for (i, stream) in self.streams_of(&s, STREAM_TYPE_TEXT).into_iter().enumerate() {
                let Described { language, title: label, mime, .. } = self.describe(&mut s, stream);
                let is_selected = s.text_choice == i as i32 && selected.contains(&self.stream_id(stream));
                tracks.push(MediaTrack {
                    label,
                    language,
                    selected: is_selected,
                    sample_mime_type: mime,
                    ..MediaTrack::new(format!("t:{i}"), TrackType::TEXT)
                });
            }
            let changed = s.reported_tracks.as_ref() != Some(&tracks);
            if changed {
                s.reported_tracks = Some(tracks.clone());
            }
            changed.then_some(tracks)
        }
    }

    /// Reports the cues showing at the position when they changed. Bus thread.
    fn report_cues(&self) {
        let at = {
            let s = lock(&self.state);
            if !s.ready || s.errored {
                return;
            }
            s.seeking.then_some(s.seek_target)
        };
        let position = at.unwrap_or_else(|| {
            let presented = self.presented_ms.load(Ordering::Acquire);
            if self.current_state() == STATE_PLAYING || presented < 0 { self.query_position() } else { presented }
        });
        let cues = {
            let mut s = lock(&self.state);
            let showing: Vec<String> = if s.text_choice >= 0 {
                s.cues
                    .iter()
                    .filter(|c| position >= c.start_ms && position < c.end_ms)
                    .map(|c| c.text.clone())
                    .collect()
            } else {
                Vec::new()
            };
            if showing == s.reported_cues {
                return;
            }
            s.reported_cues = showing.clone();
            showing
        };
        self.report(|l| l.on_cues(cues));
    }

    // ---- Readiness ----

    fn report_ready(&self) {
        self.report_media(false);
    }

    /// The media's info, reported as it is ready — or (stage 21) as the next item queued starts (`next`).
    fn report_media(&self, next: bool) {
        let f = self.f();
        let mut duration: i64 = -1;
        // SAFETY: the pipeline.
        let mut has_duration =
            unsafe { (f.gst_element_query_duration)(self.pipeline, FORMAT_TIME, &mut duration) } != 0 && duration > 0;
        // Some parsers (MP3, ADTS) know the duration only once they read a few frames past the preroll: a source
        // isn't live for lacking it at once (1 s waited).
        for _ in 0..50 {
            if has_duration {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
            // SAFETY: as above.
            has_duration = unsafe { (f.gst_element_query_duration)(self.pipeline, FORMAT_TIME, &mut duration) } != 0
                && duration > 0;
        }
        let (mut width, mut height, mut fps) = (0, 0, None);
        let (mut has_video, mut has_audio, mut channels, mut rate) = (false, false, None, None);
        // (stage 18: a native layer's sink, the app sink out of the pipeline while it is in, its caps)
        let native = self.native_sink_ref();
        let video_sink = if native.is_null() { self.video_sink } else { native };
        if !video_sink.is_null() {
            // SAFETY: the app sink's (or the native sink's bin's) pad and its caps (new references, released).
            unsafe {
                let pad = (f.gst_element_get_static_pad)(video_sink, c"sink".as_ptr());
                let caps = (f.gst_pad_get_current_caps)(pad);
                if !caps.is_null() {
                    if (f.gst_caps_get_size)(caps) > 0 {
                        let st = (f.gst_caps_get_structure)(caps, 0);
                        has_video = (f.gst_structure_get_int)(st, c"width".as_ptr(), &mut width) != 0
                            && (f.gst_structure_get_int)(st, c"height".as_ptr(), &mut height) != 0;
                        // (as shown: an anamorphic stream's stored width stretched by its pixels' shape)
                        width = display_width(width, pixel_aspect_ratio(f, st));
                        let (mut n, mut d) = (0, 0);
                        if (f.gst_structure_get_fraction)(st, c"framerate".as_ptr(), &mut n, &mut d) != 0
                            && n > 0
                            && d > 0
                        {
                            fps = Some(n as f32 / d as f32);
                        }
                    }
                    (f.gst_mini_object_unref)(caps);
                }
                (f.gst_object_unref)(pad);
            }
        }
        if !native.is_null() {
            // SAFETY: our reference to the native sink, let go of.
            unsafe { (f.gst_object_unref)(native) };
        }
        // (Shown turned as the stream's orientation tag says: the renderer turns its frames.)
        if orientation_of(&lock(&self.state).orientation).0 & 1 == 1 {
            std::mem::swap(&mut width, &mut height);
        }
        if !self.audio_bin.is_null() {
            // SAFETY: as above, the audio bin's.
            unsafe {
                let pad = (f.gst_element_get_static_pad)(self.audio_bin, c"sink".as_ptr());
                let caps = (f.gst_pad_get_current_caps)(pad);
                if !caps.is_null() {
                    if (f.gst_caps_get_size)(caps) > 0 {
                        let st = (f.gst_caps_get_structure)(caps, 0);
                        let (mut c, mut r) = (0, 0);
                        has_audio = (f.gst_structure_get_int)(st, c"channels".as_ptr(), &mut c) != 0;
                        (f.gst_structure_get_int)(st, c"rate".as_ptr(), &mut r);
                        channels = (c > 0).then_some(c);
                        rate = (r > 0).then_some(r);
                    }
                    (f.gst_mini_object_unref)(caps);
                }
                (f.gst_object_unref)(pad);
            }
        }
        let bitrate = {
            let mut s = lock(&self.state);
            let selected = s.selected_ids.clone().unwrap_or_default();
            let mut total = 0i64;
            for t in [STREAM_TYPE_AUDIO, STREAM_TYPE_VIDEO] {
                for stream in self.streams_of(&s, t) {
                    if selected.contains(&self.stream_id(stream)) {
                        total += self.describe(&mut s, stream).bitrate as i64;
                    }
                }
            }
            s.ready = true;
            s.duration_ms = if has_duration { ms_down(duration as u64) } else { 0 };
            s.live = !has_duration;
            s.reported_width = width;
            s.reported_height = height;
            total
        };
        self.display_width.store(width, Ordering::Relaxed);
        self.display_height.store(height, Ordering::Relaxed);
        let duration_ms = lock(&self.state).duration_ms;
        let info = MediaInfo {
            duration_ms,
            width,
            height,
            has_video,
            has_audio,
            title: None,
            mime_type: mime_for(lock(&self.state).item_uri.as_deref().unwrap_or(&self.uri)).map(str::to_string),
            bitrate: (bitrate > 0).then_some(bitrate),
            frame_rate: fps,
            audio_channels: channels,
            audio_sample_rate: rate,
            // (the system's engine seeks where the media lets it; one it reads as it arrives has no duration, which the
            // state doesn't seek in)
            seekable: true,
        };
        // The tracks first, as ExoPlayer's onTracksChanged comes before STATE_READY: a player ready knows them (the
        // UI thread could take the two apart, ready with no tracks yet); queued together, nothing comes between.
        match (next, self.changed_tracks()) {
            (true, tracks) => {
                self.report(|l| l.on_item_transition(info));
                if let Some(tracks) = tracks {
                    self.report(|l| l.on_tracks(tracks));
                }
            }
            (false, Some(tracks)) => self.report(|l| l.on_tracks_and_ready(tracks, info)),
            (false, None) => self.report(|l| l.on_ready(info)),
        }
        self.flush_outbox();
    }

    // ---- Errors ----

    fn classify(&self, error: *mut GError, debug: &str, from_http: bool) -> SessionErrorKind {
        let f = self.f();
        if lock(&self.state).missing_codec {
            return SessionErrorKind::Codec;
        }
        if error.is_null() {
            return SessionErrorKind::Unknown;
        }
        // SAFETY: the error the message gave, alive until freed by the caller; the quarks are GStreamer's.
        let (domain, code, message) = unsafe { ((*error).domain, (*error).code, c_string((*error).message)) };
        // SAFETY: plain getters.
        let (core, stream, resource) =
            unsafe { ((f.gst_core_error_quark)(), (f.gst_stream_error_quark)(), (f.gst_resource_error_quark)()) };
        // souphttpsrc reports a transport failure (refused, unreachable, reset) as a bare flow error; an HTTP status
        // is a resource error with the status.
        if from_http && domain == stream && code == STREAM_ERROR_FAILED {
            return SessionErrorKind::Network;
        }
        if domain == core && code == CORE_ERROR_MISSING_PLUGIN {
            return SessionErrorKind::Codec;
        }
        if domain == stream {
            return if code == STREAM_ERROR_CODEC_NOT_FOUND || code == STREAM_ERROR_DECODE {
                SessionErrorKind::Codec
            } else {
                SessionErrorKind::Source
            };
        }
        if domain == resource {
            if mentions_http_status(&message) || mentions_http_status(debug) {
                return SessionErrorKind::Source;
            }
            let network = ["connect", "refused", "resolve", "timed out", "network", "Socket I/O"];
            if network.iter().any(|w| mentions(&message, w) || mentions(debug, w)) {
                return SessionErrorKind::Network;
            }
            return SessionErrorKind::Source;
        }
        SessionErrorKind::Unknown
    }

    // ---- The bus thread ----

    /// `seqnum`: the ASYNC_DONE's, or 0 to end the seek in flight whatever it is (the watchdog).
    fn handle_async_done(&self, seqnum: u32) {
        let first = !lock(&self.state).ready;
        if first {
            self.report_ready();
            return;
        }
        // (read before the state's lock: the native sink's is held while it is swapped, which takes the state's)
        let native = self.native_crop.lock().unwrap_or_else(|e| e.into_inner()).sink != 0;
        let (report, target, key_frame, play) = {
            let mut s = lock(&self.state);
            // A state change (pause) completing while a seek is in flight isn't the seek landing: that is the first
            // ASYNC_DONE after the seek's flush reached the sinks (not every element keeps the seek's number on the
            // flush it makes, so the number alone isn't enough). (A native layer's sink isn't the app sink whose
            // probe sees the flush: the first ASYNC_DONE is the seek's there — no pause is asked while one is in
            // flight.)
            let flushed = self.seek_flushed.load(Ordering::Acquire) || native;
            if !s.seeking || (seqnum != 0 && seqnum != s.seek_seqnum && !flushed) {
                return;
            }
            if s.pending_seek >= 0 {
                let next = std::mem::replace(&mut s.pending_seek, -1);
                self.issue_seek_locked(&mut s, next);
                drop(s);
                self.flush_outbox();
                return;
            }
            s.seeking = false;
            s.seek_started = None;
            (std::mem::take(&mut s.report_seek), s.seek_target, s.closest_sync, s.want_playing && !s.buffering_paused)
        };
        if play {
            self.set_state(STATE_PLAYING);
        }
        if report {
            let landed = if key_frame {
                let presented = self.presented_ms.load(Ordering::Acquire);
                if presented >= 0 { presented } else { self.query_position() }
            } else {
                target
            };
            self.report(|l| l.on_seek_completed(landed));
        }
    }

    fn handle_eos(&self) {
        let looped = {
            let mut s = lock(&self.state);
            if s.looping && !s.live {
                // A native loop: back to the start without leaving PLAYING; the wrap is reported now.
                self.issue_seek_locked(&mut s, 0);
                true
            } else {
                s.ended = true;
                false
            }
        };
        self.flush_outbox();
        if looped {
            self.report(SessionListener::on_looped);
        } else {
            self.report(SessionListener::on_ended);
        }
    }

    fn handle_buffering(&self, percent: c_int) {
        let mut s = lock(&self.state);
        if !s.ready || s.live || s.errored {
            return;
        }
        if percent < 100 && !s.buffering {
            s.buffering = true;
            let pause = s.want_playing;
            s.buffering_paused = pause;
            drop(s);
            if pause {
                self.set_state(STATE_PAUSED);
            }
            self.report(|l| l.on_buffering(true));
        } else if percent >= 100 && s.buffering {
            s.buffering = false;
            let resume = s.buffering_paused && s.want_playing && !s.seeking;
            s.buffering_paused = false;
            drop(s);
            if resume {
                self.set_state(STATE_PLAYING);
            }
            self.report(|l| l.on_buffering(false));
        }
    }

    fn fail(&self, kind: SessionErrorKind, message: String) {
        let first = {
            let mut s = lock(&self.state);
            !std::mem::replace(&mut s.errored, true)
        };
        if first {
            self.set_state(STATE_READY);
            self.report(|l| l.on_error(kind, message));
        }
    }

    fn handle_message(&self, message: Ptr) {
        let f = self.f();
        // SAFETY: a message popped from the bus (ours until unreferenced by the caller): its type and source read.
        let (r#type, src) = unsafe { ((*(message as *const Message)).r#type, (*(message as *const Message)).src) };
        match r#type {
            MESSAGE_ERROR => {
                let (mut error, mut debug): (*mut GError, *mut c_char) = (std::ptr::null_mut(), std::ptr::null_mut());
                // SAFETY: an error message, parsed into a new GError and debug string (ours, freed below).
                unsafe { (f.gst_message_parse_error)(message, &mut error, &mut debug) };
                // SAFETY: as above.
                let debug = unsafe { take_string(f, debug) }.unwrap_or_default();
                // SAFETY: the message's source, an element or another object (a factory only if an element).
                let source = if src.is_null() { String::new() } else { unsafe { factory_name(f, src) } };
                let kind = self.classify(error, &debug, source.contains("http"));
                // SAFETY: the GError parsed above, ours.
                let text = unsafe { take_error(f, error) };
                // (sound no decoder takes and no picture: the error the Android engines give, by the common rule)
                let (kind, text) = match self.unplayable_sound() {
                    Some(why) if kind != SessionErrorKind::Network => (SessionErrorKind::Codec, why),
                    _ => (kind, text),
                };
                media_log(|| {
                    // (its details too: an adaptive demuxer's HTTP status and the URI)
                    let mut details: Ptr = std::ptr::null_mut();
                    // SAFETY: the message's details (none, or a structure it owns); their text a new string, freed.
                    let details = unsafe {
                        (f.gst_message_parse_error_details)(message, &mut details);
                        if details.is_null() { None } else { take_string(f, (f.gst_structure_to_string)(details)) }
                    };
                    format!("error from {source}: {text} | {debug} | {}", details.unwrap_or_default())
                });
                self.fail(kind, text);
            }
            MESSAGE_ELEMENT => {
                // SAFETY: a message, asked whether it is a missing plugin's.
                if unsafe { (f.gst_is_missing_plugin_message)(message) } != 0 {
                    lock(&self.state).missing_codec = true;
                }
            }
            MESSAGE_ASYNC_DONE if src == self.pipeline => {
                // SAFETY: the message.
                let seqnum = unsafe { (f.gst_message_get_seqnum)(message) };
                self.handle_async_done(seqnum);
            }
            MESSAGE_EOS => self.handle_eos(),
            // (stage 21) The next item queued has started: the session is its now.
            MESSAGE_STREAM_START if src == self.pipeline => {
                let switched = {
                    let mut s = lock(&self.state);
                    let switched = std::mem::take(&mut s.item_switch);
                    if switched {
                        s.ended = false;
                    }
                    switched
                };
                if switched {
                    self.report_media(true);
                }
            }
            MESSAGE_BUFFERING => {
                let mut percent: c_int = 100;
                // SAFETY: a buffering message, its percentage read.
                unsafe { (f.gst_message_parse_buffering)(message, &mut percent) };
                self.handle_buffering(percent);
            }
            MESSAGE_QOS if src == self.video_sink => {
                let (mut format, mut processed, mut dropped) = (0, 0u64, 0u64);
                // SAFETY: a QoS message, its statistics read.
                unsafe { (f.gst_message_parse_qos_stats)(message, &mut format, &mut processed, &mut dropped) };
                if format == FORMAT_BUFFERS {
                    self.dropped.store(dropped as i64, Ordering::Relaxed);
                }
            }
            MESSAGE_STREAM_COLLECTION => {
                let mut collection: Ptr = std::ptr::null_mut();
                // SAFETY: the collection, a new reference (ours: kept in the state, released when replaced or at
                // the end).
                unsafe { (f.gst_message_parse_stream_collection)(message, &mut collection) };
                let mut s = lock(&self.state);
                if s.collection != 0 {
                    // SAFETY: the collection held before.
                    unsafe { (f.gst_object_unref)(s.collection as Ptr) };
                }
                s.collection = collection as usize;
                for stream in self.streams_of(&s, STREAM_TYPE_AUDIO | STREAM_TYPE_VIDEO | STREAM_TYPE_TEXT) {
                    let _ = self.describe(&mut s, stream);
                }
                // Nothing selected yet: playbin3 makes its default selection (one sent while the streams are being
                // set up stalls the preroll); STREAMS_SELECTED corrects it.
                drop(s);
                self.report_tracks();
            }
            MESSAGE_STREAMS_SELECTED => {
                // SAFETY: a streams-selected message, its streams read (each a new reference, released).
                let ids: Vec<String> = unsafe {
                    let n = (f.gst_message_streams_selected_get_size)(message);
                    (0..n)
                        .map(|i| {
                            let stream = (f.gst_message_streams_selected_get_stream)(message, i);
                            let id = self.stream_id(stream);
                            (f.gst_object_unref)(stream);
                            id
                        })
                        .collect()
                };
                // SAFETY: as above (the seqnum of the select-streams event it answers, when it answers one).
                let seqnum = unsafe { (f.gst_message_get_seqnum)(message) };
                media_log(|| format!("streams selected: {ids:?} (seqnum {seqnum})"));
                {
                    let mut s = lock(&self.state);
                    s.selected_ids = Some(ids);
                    self.selection_done_locked(&mut s, seqnum);
                    self.send_selection_locked(&mut s);
                }
                self.flush_outbox();
                self.report_tracks();
            }
            MESSAGE_APPLICATION => {
                // SAFETY: an application message's structure (ours or the session's own), its name compared.
                let st = unsafe { (f.gst_message_get_structure)(message) };
                // SAFETY: as above.
                let named =
                    |name: &CStr| !st.is_null() && unsafe { (f.gst_structure_has_name)(st, name.as_ptr()) } != 0;
                if named(c"kompoz-tracks") {
                    self.report_tracks();
                }
                if named(c"kompoz-missing") {
                    self.fail(SessionErrorKind::Source, "No such file".into());
                }
                if named(c"kompoz-refused") {
                    self.fail(SessionErrorKind::Codec, self.color.refused.clone().unwrap_or_default());
                }
                if named(c"kompoz-native-turn") {
                    self.remake_native_to_turn();
                }
            }
            _ => {}
        }
    }

    pub(super) fn bus_loop(self: Arc<Self>) {
        let f = self.f();
        // SAFETY: the pipeline's bus (a new reference, released at the end).
        let bus = unsafe { (f.gst_element_get_bus)(self.pipeline) };
        let mut next_tick = Instant::now();
        while self.bus_quit.load(Ordering::Acquire) == 0 {
            // SAFETY: the bus; a message popped is ours, unreferenced after it is handled.
            let message = unsafe { (f.gst_bus_timed_pop)(bus, 40 * MSECOND) };
            if !message.is_null() {
                self.handle_message(message);
                // SAFETY: as above.
                unsafe { (f.gst_mini_object_unref)(message) };
            }
            if self.is_released() {
                break;
            }
            let now = Instant::now();
            if now >= next_tick {
                next_tick = now + Duration::from_millis(40);
                self.report_cues();
                self.deliver_events();
                self.skip_silence();
                // A seek GStreamer never answered (a source that can't seek) is over after 5 s (one held behind a
                // track switch isn't sent yet).
                let stuck = {
                    let s = lock(&self.state);
                    s.seeking
                        && s.held_seek == 0
                        && s.seek_started.is_some_and(|t| now.duration_since(t) > Duration::from_secs(5))
                };
                if stuck {
                    media_log(|| "a seek never landed".into());
                    self.handle_async_done(0);
                }
            }
        }
        // SAFETY: as above.
        unsafe { (f.gst_object_unref)(bus) };
    }

    // ---- Frames (streaming thread) ----

    pub(super) fn present(&self, sample: Ptr) {
        let f = self.f();
        // SAFETY: a sample the app sink gave (ours until the caller unreferences it): its buffer, caps and segment
        // belong to it.
        let (buffer, caps, segment) = unsafe {
            ((f.gst_sample_get_buffer)(sample), (f.gst_sample_get_caps)(sample), (f.gst_sample_get_segment)(sample))
        };
        if buffer.is_null() || caps.is_null() {
            return;
        }
        let (mut w, mut h) = (0, 0);
        // SAFETY: the caps' first structure, its size read.
        unsafe {
            let st = (f.gst_caps_get_structure)(caps, 0);
            (f.gst_structure_get_int)(st, c"width".as_ptr(), &mut w);
            (f.gst_structure_get_int)(st, c"height".as_ptr(), &mut h);
        }
        if w <= 0 || h <= 0 {
            return;
        }
        // (its size as shown from here on — its pixels' aspect ratio applied, turned —: what is reported, and
        // compared with the variants')
        let Some(mut frame) = self.gpu_frame(buffer, caps, w, h) else { return };
        let (w, h) = frame.display_size;
        // The start of this frame in the stream's timeline (a seek's segment starts at its target: the frame
        // containing it starts before).
        // SAFETY: the buffer's presentation time, a plain field of its struct.
        let pts = unsafe { (*buffer).pts };
        let mut stream_ns = None;
        if !segment.is_null() && pts != CLOCK_TIME_NONE {
            let mut stream: u64 = 0;
            // SAFETY: the sample's segment (a time segment: the app sink's caps are video), converted.
            let ok = unsafe { (f.gst_segment_to_stream_time_full)(segment, FORMAT_TIME, pts, &mut stream) };
            stream_ns = (ok > 0).then_some(stream);
        }
        // (stage 17 V9) The container's colours: a camera's log, Dolby Vision's base, each frame's HDR10+.
        self.color.apply(&mut frame, stream_ns.map(|ns| (ns / 1000) as i64));
        if let Some(output) = &self.output {
            output.publish_video(Arc::new(frame));
        }
        if !segment.is_null() && pts != CLOCK_TIME_NONE {
            self.presented_ms.store(stream_ns.map_or(0, ms_up), Ordering::Release);
        }
        self.rendered.fetch_add(1, Ordering::Relaxed);
        self.display_width.store(w, Ordering::Relaxed);
        self.display_height.store(h, Ordering::Relaxed);
        // A new size once the media is ready (an adaptive stream switched variant).
        let tagged = self.tagged_bitrate.load(Ordering::Acquire);
        let (resized, switched) = {
            let mut s = lock(&self.state);
            let resized = s.ready && (w != s.reported_width || h != s.reported_height);
            if resized {
                s.reported_width = w;
                s.reported_height = h;
            }
            let playing = variant_of_bitrate(&s.variants, (w, h), tagged);
            let switched = s.ready && playing != s.playing_variant;
            s.playing_variant = playing;
            (resized, switched)
        };
        if switched && !resized {
            self.post_application(c"kompoz-tracks");
        }
        if resized {
            self.report(|l| l.on_video_size(w, h));
            self.post_application(c"kompoz-tracks");
        }
    }

    pub(super) fn store_cue(&self, pad: Ptr, buffer: *mut Buffer) {
        let f = self.f();
        if buffer.is_null() {
            return;
        }
        // SAFETY: the buffer the probe gave, its fields read.
        let (mut start, duration) = unsafe { ((*buffer).pts, (*buffer).duration) };
        if start == CLOCK_TIME_NONE {
            return;
        }
        // SAFETY: the pad's sticky segment event (a new reference, released), its segment converted.
        unsafe {
            let event = (f.gst_pad_get_sticky_event)(pad, EVENT_SEGMENT, 0);
            if !event.is_null() {
                let mut segment: Ptr = std::ptr::null_mut();
                (f.gst_event_parse_segment)(event, &mut segment);
                let mut stream: u64 = 0;
                if !segment.is_null()
                    && (f.gst_segment_to_stream_time_full)(segment, FORMAT_TIME, start, &mut stream) > 0
                {
                    start = stream;
                }
                (f.gst_mini_object_unref)(event);
            }
        }
        let duration = if duration == CLOCK_TIME_NONE { 2 * SECOND } else { duration };
        let mut map = MapInfo {
            memory: std::ptr::null_mut(),
            flags: 0,
            data: std::ptr::null_mut(),
            size: 0,
            maxsize: 0,
            user_data: [std::ptr::null_mut(); 4],
            reserved: [std::ptr::null_mut(); 4],
        };
        // SAFETY: the buffer mapped for reading, copied, unmapped.
        let text = unsafe {
            if (f.gst_buffer_map)(buffer, &mut map, MAP_READ) == 0 {
                return;
            }
            let bytes = std::slice::from_raw_parts(map.data, map.size).to_vec();
            (f.gst_buffer_unmap)(buffer, &mut map);
            plain_text(&String::from_utf8_lossy(&bytes))
        };
        if text.is_empty() {
            return;
        }
        let cue = Cue { start_ms: ms_down(start), end_ms: ms_down(start + duration), text };
        let mut s = lock(&self.state);
        let known = s.cues.iter().any(|c| c.start_ms == cue.start_ms && c.text == cue.text);
        // (kept with none chosen too: GStreamer's default selection reads them, and once chosen they show at once)
        if !known {
            media_log(|| format!("cue {}..{} {:?}", cue.start_ms, cue.end_ms, cue.text));
            s.cues.push(cue);
        }
    }
}

impl Shared {
    // ---- Silences (the audio streaming thread) ----

    /// A buffer entering the audio filter's queue, given to the skipper at its media time.
    pub(super) fn watch_silence(&self, pad: Ptr, buffer: *mut Buffer) {
        let f = self.f();
        let (channels, rate) = *self.skip_format.lock().unwrap_or_else(|e| e.into_inner());
        if buffer.is_null() || channels == 0 {
            return;
        }
        let Some((start_us, _)) = self.media_time_us(pad, buffer) else { return };
        // SAFETY: the probe's buffer, alive while the probe runs, only read.
        if let Some(mut mapped) = unsafe { MappedFloats::new(f, buffer, MAP_READ) } {
            self.skipper.feed_f32(start_us, rate, channels, mapped.samples());
        }
    }

    /// (stage 20) A buffer's media time on `pad` (µs; none without a timestamp) and the media time it covers where
    /// it says (after the time stretcher: its frames at another speed), through the pad's segment.
    pub(super) fn media_time_us(&self, pad: Ptr, buffer: *mut Buffer) -> Option<(i64, Option<i64>)> {
        let f = self.f();
        if buffer.is_null() {
            return None;
        }
        // SAFETY: the probe's buffer, its timestamps read; the pad's sticky segment (a new reference, released)
        // converting them to the media's time.
        unsafe {
            let (pts, duration) = ((*buffer).pts, (*buffer).duration);
            if pts == CLOCK_TIME_NONE {
                return None;
            }
            let (mut start, mut end) = (pts, (duration != CLOCK_TIME_NONE).then(|| pts + duration));
            let event = (f.gst_pad_get_sticky_event)(pad, EVENT_SEGMENT, 0);
            if !event.is_null() {
                let mut segment: Ptr = std::ptr::null_mut();
                (f.gst_event_parse_segment)(event, &mut segment);
                if !segment.is_null() {
                    let mut stream: u64 = 0;
                    if (f.gst_segment_to_stream_time_full)(segment, FORMAT_TIME, pts, &mut stream) > 0 {
                        start = stream;
                    }
                    if let Some(e) = end {
                        end = ((f.gst_segment_to_stream_time_full)(segment, FORMAT_TIME, e, &mut stream) > 0)
                            .then_some(stream);
                    }
                }
                (f.gst_mini_object_unref)(event);
            }
            let start_us = (start / 1000) as i64;
            Some((start_us, end.map(|e| (e / 1000) as i64 - start_us).filter(|d| *d > 0)))
        }
    }

    /// Jumps over the silence playback is in, if any is worth it (the bus thread's tick): a seek of the engine's own,
    /// exact and not reported (the position simply moves on).
    fn skip_silence(&self) {
        if !self.skipper.is_enabled() {
            return;
        }
        {
            let s = lock(&self.state);
            if !s.ready || s.errored || s.live || s.seeking || !s.want_playing || s.ended {
                return;
            }
        }
        if self.current_state() != STATE_PLAYING {
            return;
        }
        let Some(target) = self.skipper.jump_from(self.query_position()) else { return };
        {
            let mut s = lock(&self.state);
            if s.seeking {
                return;
            }
            media_log(|| format!("silence skipped to {target} ms"));
            self.issue_seek_flags_locked(&mut s, target, SEEK_FLUSH | SEEK_ACCURATE);
        }
        self.flush_outbox();
    }
}
