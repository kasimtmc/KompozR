//! KompozR's own decoders (stage 18): when a session's video is decoded by them, attaching and stopping them.

use super::*;

impl Shared {
    /// Looks into the current item's video with KompozR's demuxer, off the queue, when it is a codec KompozR decodes:
    /// whether the system decodes it (its profile told from the stream), and if KompozR's decoder is to show it,
    /// starts it and hands it to the queue ([`Self::attach_software`]).
    pub(super) fn consider_software(self: &Arc<Self>, core: &mut Core) {
        let Some(item) = core.current.as_ref() else { return };
        let (Some(codec), Some(output)) = (item.video_codec, self.output.clone()) else { return };
        if self.audio_only || !codec.decodes() || self.mode == ExtensionRendererMode::OFF || !item.variants.is_empty() {
            return;
        }
        // SAFETY: NSURL's `absoluteString`.
        let uri = text(unsafe { msg_send![&*item.url, absoluteString] });
        let uri = file_path(&item.url).unwrap_or(uri);
        let Some(clock) = ItemClock::of(&item.item) else { return };
        let target = ptr_of(&item.item);
        let epoch = self.software_epoch.fetch_add(1, Ordering::AcqRel) + 1;
        let (headers, mode, shared) = (self.headers.clone(), self.mode, Arc::downgrade(self));
        let started = std::thread::Builder::new().name("kompoz-video-open".into()).spawn(move || {
            let Some(mut demuxer) = software_choice::byte_source(&uri, &headers).and_then(VideoDemuxer::open) else {
                return;
            };
            let Some(stream) = demuxer.info().video.clone().filter(|v| v.codec == Some(codec)) else { return };
            // (the first frame says VP9's profile; then back to the start)
            let first = match demuxer.next() {
                kompoz_media_engine::software_video::SourceNext::Frame(f) => f.data,
                _ => Vec::new(),
            };
            demuxer.seek(0);
            let needs = software_choice::needs_of(codec, &stream.config, &first);
            let playable = software_choice::playable(mode, Some(codec), needs, vt_hardware);
            let video = if software_choice::ours(mode, Some(codec), needs, vt_hardware) {
                SoftwareVideoDecoder::new(codec, &stream.config, stream.hints, 0).ok().map(|decoder| {
                    let events = {
                        let shared = shared.clone();
                        move |event: PresenterEvent| {
                            let Some(s) = shared.upgrade() else { return };
                            if s.released.load(Ordering::Acquire) {
                                return;
                            }
                            match event {
                                PresenterEvent::Size(w, h) => s.listener.on_video_size(w, h),
                                PresenterEvent::Error(e) => media_log(|| format!("KompozR's decoder: {e}")),
                                // (AVPlayer reports the seeks and the end)
                                PresenterEvent::Shown { .. } | PresenterEvent::Ended => {}
                            }
                        }
                    };
                    Arc::new(SoftwareVideo::start(
                        Box::new(demuxer),
                        decoder,
                        output,
                        Arc::new(clock),
                        Box::new(events),
                    ))
                })
            } else {
                None
            };
            let Some(shared) = shared.upgrade() else {
                if let Some(v) = video {
                    v.release();
                }
                return;
            };
            let handed = HandedVideo(video);
            shared.on_queue(move |s, core| {
                let handed = handed;
                s.attach_software(core, target, epoch, handed.0, playable);
            });
        });
        if started.is_err() {
            media_log(|| "no thread for KompozR's decoder".into());
        }
    }

    /// Takes KompozR's decoder of the current item (when it still is the one it was made for): AVFoundation's video
    /// track turned off and its output taken away; the track's `playable` as the stream says.
    pub(super) fn attach_software(
        &self,
        core: &mut Core,
        target: usize,
        epoch: u64,
        video: Option<Arc<SoftwareVideo>>,
        playable: bool,
    ) {
        let current = core.current.as_mut().filter(|i| ptr_of(&i.item) == target);
        let (Some(item), true) = (current, self.software_epoch.load(Ordering::Acquire) == epoch) else {
            if let Some(v) = video {
                v.release();
            }
            return;
        };
        let changed = item.video_playable != playable;
        item.video_playable = playable;
        if let Some(video) = video {
            media_log(|| format!("{:?}: KompozR's decoder shows the picture", item.video_codec));
            // SAFETY: the item's tracks (AVPlayerItemTracks) and their `assetTrack`, the video ones disabled; the
            // video output removed from the item.
            unsafe {
                let list: Option<Retained<AnyObject>> = msg_send![&*item.item, tracks];
                for track in items(list.as_deref()) {
                    let asset_track: Option<Retained<AnyObject>> = msg_send![&*track, assetTrack];
                    let is_video =
                        asset_track.is_some_and(|t| text(msg_send![&*t, mediaType]) == AVMediaTypeVideo.to_string());
                    if is_video {
                        let _: () = msg_send![&*track, setEnabled: false];
                    }
                }
                if let Some(output) = item.output.take() {
                    let _: () = msg_send![&*item.item, removeOutput: &*output];
                }
            }
            item.software = true;
            // (where AVPlayer is: a paused player's picture there at once)
            let at = self.position_ms.load(Ordering::Relaxed).max(0);
            if at > 0 {
                video.seek(at * 1000, true);
            }
            if let Some(old) = lock_software(&self.software).replace(video) {
                old.release();
            }
        }
        if changed {
            self.report_tracks(core);
        }
    }

    /// KompozR's decoder of the current item, if it shows its picture.
    pub(super) fn software(&self) -> Option<Arc<SoftwareVideo>> {
        lock_software(&self.software).clone()
    }

    /// Lets KompozR's decoder go (the item changed, the session is released).
    pub(super) fn stop_software(&self) {
        self.software_epoch.fetch_add(1, Ordering::AcqRel);
        let video = lock_software(&self.software).take();
        if let Some(v) = video {
            v.release();
        }
    }
}
