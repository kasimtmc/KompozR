//! Opening a session's item (its asset, outputs and observers) and its readiness reported.

use super::*;

impl Shared {
    /// A player item of `uri`, its outputs made, its time-pitch algorithm set.
    pub(super) fn make_item(&self, core: &Core, uri: &str) -> Result<Item, (SessionErrorKind, String)> {
        let url = url_of(uri).map_err(|why| (SessionErrorKind::Source, why))?;
        let path = file_path(&url);
        // AVFoundation reports a missing file as an unspecific AVErrorUnknown: say what it is.
        if let Some(path) = &path
            && !std::path::Path::new(path).exists()
        {
            return Err((SessionErrorKind::Source, format!("No such file: {path}")));
        }
        let asset = asset_of(&url, &self.headers);
        let observer = core.observer.as_deref().ok_or((SessionErrorKind::Unknown, "released".to_string()))?;
        // SAFETY: AVFoundation's constructors and setters, each with objects of the types they take; the outputs'
        // delegate is our observer, called on our queue.
        unsafe {
            let item: Retained<AnyObject> = msg_send![class!(AVPlayerItem), playerItemWithAsset: &*asset];
            let output = if self.audio_only {
                None
            } else {
                // SAFETY (bridging): CFString is toll-free bridged to NSString.
                // The decoder's own formats (10 and 8-bit 4:2:0, then BGRA), in IOSurfaces Metal samples where they
                // are (stage 17 V7).
                let key = |k: &CFString| &*(k as *const CFString as *const NSString);
                let formats: Vec<Retained<NSNumber>> =
                    [0x7834_3230u32, 0x7866_3230, 0x3432_3076, 0x3432_3066, 0x4247_5241]
                        .iter()
                        .map(|&f| NSNumber::new_u32(f))
                        .collect();
                let formats = objc2_foundation::NSArray::from_retained_slice(&formats);
                let yes = NSNumber::new_bool(true);
                let surface_properties = NSDictionary::<NSString, AnyObject>::new();
                let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
                    &[
                        key(kCVPixelBufferPixelFormatTypeKey),
                        key(kCVPixelBufferMetalCompatibilityKey),
                        key(kCVPixelBufferIOSurfacePropertiesKey),
                    ],
                    &[&**formats, &**yes, &**surface_properties],
                );
                let allocated: Allocated<AnyObject> = msg_send![class!(AVPlayerItemVideoOutput), alloc];
                let output: Retained<AnyObject> = msg_send![allocated, initWithPixelBufferAttributes: &*attributes];
                let _: () = msg_send![&*item, addOutput: &*output];
                Some(output)
            };
            // Timed ID3 of an HLS stream, delivered as playback reaches it.
            let allocated: Allocated<AnyObject> = msg_send![class!(AVPlayerItemMetadataOutput), alloc];
            let metadata: Retained<AnyObject> = msg_send![allocated, initWithIdentifiers: Option::<&AnyObject>::None];
            let _: () = msg_send![&*metadata, setDelegate: observer, queue: &*self.queue];
            let _: () = msg_send![&*item, addOutput: &*metadata];
            let algorithm = if core.preserves_pitch {
                AVAudioTimePitchAlgorithmSpectral
            } else {
                AVAudioTimePitchAlgorithmVarispeed
            };
            let _: () = msg_send![&*item, setAudioTimePitchAlgorithm: algorithm];
            Ok(Item {
                item,
                asset,
                url,
                output,
                metadata,
                legible: None,
                is_file: path.is_some(),
                observed: false,
                loading: false,
                reported: false,
                transition: false,
                live: false,
                duration_ms: 0,
                video_track: None,
                audio_track: None,
                matrix: [1, 0, 0, 1],
                display: (0, 0),
                // (AVFoundation decodes Dolby Vision itself — every profile, its colours on its pixel buffers —: the
                // container read for a camera's log and the HDR10+ its pixel buffers don't carry)
                color: if self.output.is_some() {
                    crate::color::MediaColor::of_uri(uri, true, |_| true)
                } else {
                    crate::color::MediaColor::default()
                },
                variants: Vec::new(),
                audio_group: None,
                audio_options: Vec::new(),
                text_group: None,
                text_options: Vec::new(),
                variant: -1,
                playing_variant: None,
                reported_tracks: None,
                reported_cues: None,
                effects_installed: false,
                video_codec: None,
                video_playable: true,
                software: false,
            })
        }
    }

    pub(super) fn open(self: &Arc<Self>, core: &mut Core, uri: &str) {
        let item = match self.make_item(core, uri) {
            Ok(item) => item,
            Err((kind, why)) => return self.fail(core, kind, why),
        };
        // SAFETY: AVQueuePlayer's constructor with an array of the item; its setters (those newer than the oldest
        // system asked first); KVO registrations removed in `release`.
        unsafe {
            let list = objc2_foundation::NSArray::<AnyObject>::from_slice(&[&*item.item]);
            let player: Retained<AnyObject> = msg_send![class!(AVQueuePlayer), queuePlayerWithItems: &*list];
            // Looping and going on to a next item are the session's (setLooping, queueNext).
            let _: () = msg_send![&*player, setActionAtItemEnd: AT_END_PAUSE];
            if answers(&player, sel!(setPreventsDisplaySleepDuringVideoPlayback:)) {
                // (The app decides: KompozR's keep-screen-on.)
                let _: () = msg_send![&*player, setPreventsDisplaySleepDuringVideoPlayback: false];
            }
            // The stream's default audio and no subtitles, as on every platform: not the system's languages (nor
            // its machine-made subtitles).
            let _: () = msg_send![&*player, setAppliesMediaSelectionCriteriaAutomatically: false];
            let observer = core.observer.clone().expect("an open session has its observer");
            let _: () = msg_send![
                &*player,
                addObserver: &*observer,
                forKeyPath: &*NSString::from_str("timeControlStatus"),
                options: 0usize,
                context: kvo_context(&CONTROL_CONTEXT)
            ];
            let _: () = msg_send![
                &*player,
                addObserver: &*observer,
                forKeyPath: &*NSString::from_str("currentItem"),
                options: 0usize,
                context: kvo_context(&CURRENT_ITEM_CONTEXT)
            ];
            core.player_observed = true;
            core.player = Some(player);
        }
        self.is_file.store(item.is_file, Ordering::Relaxed);
        core.current = Some(item);
        self.observe_current(core);
        if !core.ticking {
            core.ticking = true;
            self.schedule_tick(TICK_NS);
        }
    }

    /// Observes the current item: its status (the initial one too), its end, its failures, its error log, its
    /// media selection.
    pub(super) fn observe_current(&self, core: &mut Core) {
        let Some(observer) = core.observer.clone() else { return };
        let Some(item) = core.current.as_mut() else { return };
        if item.observed {
            return;
        }
        item.observed = true;
        // SAFETY: KVO and the notification center's registrations, each removed in `unobserve` (the item stops
        // being current or the session is released).
        unsafe {
            let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            let add = |selector, name: &NSString| {
                let _: () =
                    msg_send![&*center, addObserver: &*observer, selector: selector, name: name, object: &*item.item];
            };
            add(sel!(itemEnded:), AVPlayerItemDidPlayToEndTimeNotification);
            add(sel!(itemFailed:), AVPlayerItemFailedToPlayToEndTimeNotification);
            // HLS: a segment the server refuses is only an error log entry; AVPlayer would retry it and stall (or
            // skip it) without ever failing the item.
            add(sel!(errorLogged:), AVPlayerItemNewErrorLogEntryNotification);
            add(sel!(selectionChanged:), &NSString::from_str(MEDIA_SELECTION_CHANGED));
            let _: () = msg_send![
                &*item.item,
                addObserver: &*observer,
                forKeyPath: &*NSString::from_str("status"),
                options: KVO_INITIAL,
                context: kvo_context(&STATUS_CONTEXT)
            ];
        }
    }

    pub(super) fn unobserve(observer: &Observer, item: &mut Item) {
        if !item.observed {
            return;
        }
        item.observed = false;
        // SAFETY: the registrations `observe_current` made, removed once; the outputs' delegates let go of.
        unsafe {
            let _: () = msg_send![
                &*item.item,
                removeObserver: observer,
                forKeyPath: &*NSString::from_str("status"),
                context: kvo_context(&STATUS_CONTEXT)
            ];
            let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: () = msg_send![
                &*center,
                removeObserver: observer,
                name: Option::<&NSString>::None,
                object: &*item.item
            ];
        }
    }

    pub(super) fn detach_outputs(item: &mut Item) {
        // SAFETY: the outputs' delegates let go of (nil, nil), and the item's outputs removed.
        unsafe {
            if let Some(legible) = item.legible.take() {
                let _: () =
                    msg_send![&*legible, setDelegate: Option::<&AnyObject>::None, queue: Option::<&AnyObject>::None];
                let _: () = msg_send![&*item.item, removeOutput: &*legible];
            }
            let _: () = msg_send![
                &*item.metadata,
                setDelegate: Option::<&AnyObject>::None,
                queue: Option::<&AnyObject>::None
            ];
            if let Some(output) = &item.output {
                let _: () = msg_send![&*item.item, removeOutput: &**output];
            }
        }
    }

    pub(super) fn status_changed(self: &Arc<Self>, core: &mut Core) {
        if core.errored {
            return;
        }
        let Some(item) = core.current.as_mut() else { return };
        // SAFETY: AVPlayerItem's `status` and `error`.
        let status: isize = unsafe { msg_send![&*item.item, status] };
        if status == ITEM_FAILED {
            // SAFETY: as above.
            let error: Option<Retained<AnyObject>> = unsafe { msg_send![&*item.item, error] };
            return self.fail_with_error(core, error.as_deref());
        }
        if status != ITEM_READY || item.loading {
            return;
        }
        item.loading = true;
        // The tracks' properties are read below: load them first, then report on the queue.
        let shared = self.clone();
        let target = ptr_of(&item.item);
        let done = RcBlock::new(move || shared.on_queue(move |s, core| s.report_ready(core, target)));
        let keys: Vec<Retained<NSString>> =
            ["tracks", "duration", "availableMediaCharacteristicsWithMediaSelectionOptions", "variants"]
                .iter()
                .map(|k| NSString::from_str(k))
                .collect();
        let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
        let keys = objc2_foundation::NSArray::<NSString>::from_slice(&key_refs);
        // SAFETY: AVAsset's `loadValuesAsynchronouslyForKeys:completionHandler:` (a block of no arguments, copied by
        // AVFoundation; an unknown key — `variants` before macOS 12 — only fails that key).
        unsafe {
            let _: () = msg_send![&*item.asset, loadValuesAsynchronouslyForKeys: &*keys, completionHandler: &*done];
        }
    }

    pub(super) fn report_ready(self: &Arc<Self>, core: &mut Core, target: usize) {
        if core.errored {
            return;
        }
        let audio_only = self.audio_only;
        let Some(item) = core.current.as_mut() else { return };
        if ptr_of(&item.item) != target || item.reported {
            return;
        }
        item.reported = true;
        // SAFETY: AVAsset's and AVPlayerItem's getters (tracks by media type — deprecated, still answered —,
        // durations, sizes, transforms, rates and formats), each of the types they return.
        let info = unsafe {
            let video_type = AVMediaTypeVideo;
            let audio_type = AVMediaTypeAudio;
            let videos_list: Retained<AnyObject> = msg_send![&*item.asset, tracksWithMediaType: video_type];
            let audios_list: Retained<AnyObject> = msg_send![&*item.asset, tracksWithMediaType: audio_type];
            let mut videos = items(Some(&videos_list));
            let mut audios = items(Some(&audios_list));
            let mut duration: CMTime = msg_send![&*item.asset, duration];
            // HLS: the asset has no tracks; the item has those of the variant being played, and the duration
            // (indefinite for a live playlist).
            if videos.is_empty() && audios.is_empty() {
                let list: Option<Retained<AnyObject>> = msg_send![&*item.item, tracks];
                for track in items(list.as_deref()) {
                    let asset_track: Option<Retained<AnyObject>> = msg_send![&*track, assetTrack];
                    let Some(t) = asset_track else { continue };
                    let kind = text(msg_send![&*t, mediaType]);
                    if kind == video_type.to_string() {
                        videos.push(t);
                    } else if kind == audio_type.to_string() {
                        audios.push(t);
                    }
                }
                duration = msg_send![&*item.item, duration];
            }
            item.live = duration.indefinite();
            item.duration_ms = if duration.numeric() { duration.ms_down() } else { 0 };
            item.audio_track = audios.first().cloned();
            if audio_only {
                // The picture is never decoded: the item's video tracks are off.
                let list: Option<Retained<AnyObject>> = msg_send![&*item.item, tracks];
                for track in items(list.as_deref()) {
                    let asset_track: Option<Retained<AnyObject>> = msg_send![&*track, assetTrack];
                    let is_video =
                        asset_track.is_some_and(|t| text(msg_send![&*t, mediaType]) == video_type.to_string());
                    if is_video {
                        let _: () = msg_send![&*track, setEnabled: false];
                    }
                }
                videos.clear();
            }
            item.video_track = videos.first().cloned();
            item.video_codec = item.video_track.as_deref().and_then(track_codec);
            item.video_playable =
                software_choice::playable(self.mode, item.video_codec, software_choice::Needs::default(), vt_hardware);
            let (mut width, mut height, mut fps) = (0, 0, None);
            if let Some(video) = &item.video_track {
                // The size it is shown at: the item's presentation size (the pixels' shape and the track's turn
                // applied: an HLS variant's track gives its stored size, an anamorphic one's 4:3 for 16:9), else the
                // track's natural size through its turn (a "rotate 90" landscape track is a portrait video).
                let natural: NSSize = msg_send![&**video, naturalSize];
                let presented: NSSize = msg_send![&*item.item, presentationSize];
                let transform: CGAffineTransform = msg_send![&**video, preferredTransform];
                item.matrix = quarter_turns(&transform);
                (width, height) = if presented.width > 0.0 && presented.height > 0.0 {
                    (presented.width.round() as i32, presented.height.round() as i32)
                } else {
                    turned_size(natural.width.round() as i32, natural.height.round() as i32, item.matrix)
                };
                media_log(|| format!("video track {natural:?}, presented {presented:?}, turns {:?}", item.matrix));
                let rate: f32 = msg_send![&**video, nominalFrameRate];
                if rate > 0.0 {
                    fps = Some(rate);
                }
            }
            item.display = (width, height);
            let (mut channels, mut sample_rate) = (None, None);
            if let Some(audio) = &item.audio_track {
                let formats: Option<Retained<AnyObject>> = msg_send![&**audio, formatDescriptions];
                if let Some(format) = items(formats.as_deref()).first() {
                    let asbd = CMAudioFormatDescriptionGetStreamBasicDescription(
                        &**format as *const AnyObject as *const c_void,
                    );
                    if !asbd.is_null() {
                        channels = Some((*asbd).channels_per_frame as i32).filter(|&c| c > 0);
                        sample_rate = Some((*asbd).sample_rate.round() as i32).filter(|&r| r > 0);
                    }
                }
            }
            let mut bitrate = 0i64;
            for track in item.video_track.iter().chain(item.audio_track.iter()) {
                let rate: f32 = msg_send![&**track, estimatedDataRate];
                if rate > 0.0 {
                    bitrate += rate as i64;
                }
            }
            MediaInfo {
                duration_ms: item.duration_ms,
                width,
                height,
                has_video: item.video_track.is_some(),
                has_audio: item.audio_track.is_some(),
                title: None,
                mime_type: mime_for(&item.url),
                bitrate: Some(bitrate).filter(|&b| b > 0),
                frame_rate: fps,
                audio_channels: channels,
                audio_sample_rate: sample_rate,
                // (the system's engine seeks where the media lets it; one it reads as it arrives has no duration, which the
                // state doesn't seek in)
                seekable: true,
            }
        };
        self.duration_ms.store(item.duration_ms, Ordering::Relaxed);
        media_log(|| format!("ready {info:?}"));
        if item.transition {
            // (ExoPlayer's order for an item played on into: onMediaItemTransition, then onTracksChanged)
            self.listener.on_item_transition(info);
            self.prepare_tracks(core);
            self.report_tracks(core);
        } else {
            // The tracks first, then ready, as ExoPlayer's onTracksChanged comes before STATE_READY: a player ready
            // knows them (queued together: the UI thread never sees it ready without them).
            self.prepare_tracks(core);
            match self.changed_tracks(core) {
                Some(tracks) if !self.released.load(Ordering::Acquire) => {
                    self.listener.on_tracks_and_ready(tracks, info)
                }
                _ => self.listener.on_ready(info),
            }
        }
        self.wake(core);
        // A paused player's video output gets no picture until something moves it: a seek where it is, exact, gives
        // it the frame there (answered by no one).
        if !core.playing
            && let Some(player) = self.player(core)
        {
            let at = CMTime::from_ms(self.position_ms.load(Ordering::Relaxed).max(0));
            // SAFETY: AVPlayer's zero-tolerance seek without completion.
            unsafe {
                let _: () =
                    msg_send![player, seekToTime: at, toleranceBefore: CMTime::ZERO, toleranceAfter: CMTime::ZERO];
            }
        }
        self.install_effects(core);
        self.consider_software(core);
    }
}
