//! The queue's tick: frames delivered, bridged events, stats; and the session's teardown.

use super::*;

impl Shared {
    pub(super) fn schedule_tick(self: &Arc<Self>, delay_ns: i64) {
        let shared = self.clone();
        let when = DispatchTime::NOW.time(delay_ns);
        let _ = self.queue.after(when, move || {
            let mut next = None;
            shared.on_queue_now(|s, core| {
                if core.errored {
                    core.ticking = false;
                    return;
                }
                s.tick(core);
                next = Some(if core.idle { IDLE_TICK_NS } else { TICK_NS });
            });
            match next {
                Some(delay) if !shared.released.load(Ordering::Acquire) => shared.schedule_tick(delay),
                _ => {}
            }
        });
    }

    /// A bridged DASH manifest's events playback crossed since the last tick, once each (a seek back starts over).
    pub(super) fn deliver_bridged_events(&self, position: i64) {
        let Some(bridge) = self.bridge else { return };
        let from = self.events_from.swap(position, Ordering::Relaxed);
        if position < from {
            return;
        }
        for e in kompoz_media_engine::bridge::bridge_events(bridge) {
            if e.presentation_time_ms > from && e.presentation_time_ms <= position {
                self.listener.on_timed_metadata(e);
            }
        }
    }

    pub(super) fn tick(self: &Arc<Self>, core: &mut Core) {
        let Some(player) = core.player.clone() else { return };
        if !core.current.as_ref().is_some_and(|i| i.reported) {
            return;
        }
        if !core.playing && !core.idle && now() > core.active_until {
            core.idle = true;
        }
        // SAFETY: AVPlayer's `currentTime`.
        let position: CMTime = unsafe { msg_send![&*player, currentTime] };
        if position.numeric() {
            self.position_ms.store(position.ms_down(), Ordering::Relaxed);
            self.skip_silence(core, position.ms_down());
            self.deliver_bridged_events(position.ms_down());
        }
        // (stage 20) Someone observing the sound heard (a spectrum): the taps go in, as for the effects (the media's
        // audio mix: not before, nobody paying for what isn't asked)
        if !self.effects_wanted.load(Ordering::Acquire) && self.effects.tap().is_some() {
            self.effects_wanted.store(true, Ordering::Release);
            self.install_effects(core);
        }
        self.update_stats(core, position);
        let Some(item) = core.current.as_mut() else { return };
        let Some(output) = item.output.clone() else { return };
        let Some(sink) = &self.output else { return };
        // SAFETY: AVPlayerItemVideoOutput's item time for now and its new pixel buffer (a +1 CVPixelBuffer, released
        // by the CFRetained), read locked.
        unsafe {
            let at: CMTime = msg_send![&*output, itemTimeForHostTime: now()];
            let fresh: bool = msg_send![&*output, hasNewPixelBufferForItemTime: at];
            if !fresh {
                return;
            }
            let mut at_display = CMTime::INVALID;
            let buffer: *mut CVPixelBuffer =
                msg_send![&*output, copyPixelBufferForItemTime: at, itemTimeForDisplay: &mut at_display];
            let Some(buffer) = NonNull::new(buffer) else { return };
            let buffer = CFRetained::from_raw(buffer);
            let Some(mut frame) = gpu_frame(buffer, item.matrix) else { return };
            // (stage 17 V9) The container's colours: a camera's log named in its metadata, each frame's HDR10+.
            item.color.apply(&mut frame, at_display.numeric().then(|| at_display.ms_up() * 1000));
            let shown = frame.display_size;
            if shown != item.display {
                // An adaptive stream switched to a variant of another size or shape.
                media_log(|| format!("frames shown {}x{} (was {:?})", shown.0, shown.1, item.display));
                item.display = shown;
                self.listener.on_video_size(shown.0, shown.1);
            }
            if at_display.numeric() {
                self.presented_ms.store(at_display.ms_up().max(0), Ordering::Release);
            }
            self.rendered.fetch_add(1, Ordering::Relaxed);
            sink.publish_video(Arc::new(frame));
        }
    }

    pub(super) fn update_stats(&self, core: &mut Core, position: CMTime) {
        let t = now();
        if t < core.next_stats_at || !position.numeric() {
            return;
        }
        core.next_stats_at = t + STATS_INTERVAL_S;
        // The variant playing: tracks reported again when it changes.
        let playing = core.current.as_ref().and_then(playing_variant);
        let switched = match core.current.as_mut() {
            Some(item) if playing.is_some() && playing != item.playing_variant => {
                item.playing_variant = playing;
                true
            }
            _ => false,
        };
        if switched {
            self.report_tracks(core);
        }
        let Some(item) = core.current.as_ref() else { return };
        let at = position.seconds();
        // SAFETY: AVPlayerItem's time ranges (NSValues of CMTimeRanges) and access log (events' dropped frames).
        unsafe {
            let loaded: Option<Retained<AnyObject>> = msg_send![&*item.item, loadedTimeRanges];
            let loaded: Vec<CMTimeRange> =
                items(loaded.as_deref()).iter().map(|v| msg_send![&**v, CMTimeRangeValue]).collect();
            // Buffered ahead: the loaded range holding the position.
            let mut ahead = 0i64;
            for r in &loaded {
                if r.start.seconds() <= at + 0.001 && at <= r.end_seconds() {
                    ahead = ((r.end_seconds() - at) * 1000.0) as i64;
                }
            }
            // A local file is all there: what remains of it is ahead.
            let duration = self.duration_ms.load(Ordering::Relaxed);
            let position_ms = position.ms_down();
            if ahead <= 0 && item.is_file && duration > position_ms {
                ahead = duration - position_ms;
            }
            self.buffered_ahead.store(ahead, Ordering::Relaxed);
            let log: Option<Retained<AnyObject>> = msg_send![&*item.item, accessLog];
            let events: Option<Retained<AnyObject>> = match log {
                Some(log) => msg_send![&*log, events],
                None => None,
            };
            let mut dropped = 0i64;
            for event in items(events.as_deref()) {
                let n: isize = msg_send![&*event, numberOfDroppedVideoFrames];
                if n > 0 {
                    dropped += n as i64;
                }
            }
            self.dropped.store(dropped, Ordering::Relaxed);
            if item.live {
                // The DVR window: from the first seekable range's start to the last one's end. AVPlayer's seekable
                // ranges stop three target durations before the live edge, yet it seeks exactly into what it has
                // loaded past them: the window reaches the end of that too.
                let seekable: Option<Retained<AnyObject>> = msg_send![&*item.item, seekableTimeRanges];
                let seekable: Vec<CMTimeRange> =
                    items(seekable.as_deref()).iter().map(|v| msg_send![&**v, CMTimeRangeValue]).collect();
                if let (Some(first), Some(last)) = (seekable.first(), seekable.last()) {
                    let mut end = (last.end_seconds() * 1000.0) as i64;
                    for r in &loaded {
                        end = end.max((r.end_seconds() * 1000.0) as i64);
                    }
                    self.seekable_start.store(first.start.ms_up(), Ordering::Relaxed);
                    self.seekable_end.store(end, Ordering::Relaxed);
                }
            }
        }
    }

    pub(super) fn teardown(&self, core: &mut Core) {
        self.stop_software();
        let Some(observer) = core.observer.take() else { return };
        // SAFETY: the player's KVO registrations removed (made in `open`), the items' (`unobserve`), the outputs'
        // delegates let go of; the player paused, its seeks and loads cancelled and its queue emptied.
        unsafe {
            if let Some(player) = core.player.take() {
                if core.player_observed {
                    for (key, ctx) in [("timeControlStatus", &CONTROL_CONTEXT), ("currentItem", &CURRENT_ITEM_CONTEXT)]
                    {
                        let _: () = msg_send![
                            &*player,
                            removeObserver: &*observer,
                            forKeyPath: &*NSString::from_str(key),
                            context: kvo_context(ctx)
                        ];
                    }
                    core.player_observed = false;
                }
                let _: () = msg_send![&*player, pause];
                for item in core.current.iter().chain(core.next.iter()) {
                    let _: () = msg_send![&*item.item, cancelPendingSeeks];
                    let _: () = msg_send![&*item.asset, cancelLoading];
                }
                let _: () = msg_send![&*player, removeAllItems];
            }
            for mut item in core.current.take().into_iter().chain(core.next.take()) {
                Self::unobserve(&observer, &mut item);
                Self::detach_outputs(&mut item);
            }
            let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: () = msg_send![&*center, removeObserver: &*observer];
        }
    }
}
