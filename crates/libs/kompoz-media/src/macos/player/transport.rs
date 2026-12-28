//! Transport: play, pause, seeks (to the closest key frame or exactly), rate and pitch, the end of an item, the
//! queue's next item, controls and the error log.

use super::*;

impl Shared {
    /// Back to the fast poll: a command may bring a new frame (a seek, a play, the first frame).
    pub(super) fn wake(&self, core: &mut Core) {
        core.active_until = now() + ACTIVE_S;
        core.idle = false;
    }

    pub(super) fn play(&self, core: &mut Core) {
        self.wake(core);
        if let Some(v) = self.software() {
            v.wake();
        }
        core.playing = true;
        core.fast = false;
        if let Some(player) = self.player(core) {
            // SAFETY: AVPlayer's `setRate:` (a float).
            let _: () = unsafe { msg_send![player, setRate: core.rate] };
        }
    }

    pub(super) fn pause(&self, core: &mut Core) {
        self.wake(core); // the frame the player stops on
        if let Some(v) = self.software() {
            v.wake();
        }
        core.playing = false;
        if let Some(player) = self.player(core) {
            // SAFETY: AVPlayer's `pause`.
            let _: () = unsafe { msg_send![player, pause] };
        }
    }

    /// The key frame closest to `target` on the video track, or none when the track can't tell (an HLS stream).
    pub(super) fn closest_key_frame(item: &Item, target: CMTime) -> Option<CMTime> {
        closest_key_frame_of(item.video_track.as_ref()?, target)
    }
}

/// The key frame closest to `target` on a video `track` (an `AVAssetTrack`; the one before on a tie), or none when
/// the track can't tell (an HLS stream).
pub(super) fn closest_key_frame_of(track: &AnyObject, target: CMTime) -> Option<CMTime> {
    // SAFETY: AVAssetTrack's sample cursors (macOS 10.10), copied to walk each way; their sync info and
    // presentation times.
    unsafe {
        let can: bool = msg_send![track, canProvideSampleCursors];
        if !can {
            return None;
        }
        let at: Option<Retained<AnyObject>> = msg_send![track, makeSampleCursorWithPresentationTimeStamp: target];
        let at = at?;
        let mut before: Option<CMTime> = None;
        let c: Retained<AnyObject> = msg_send![&*at, copy];
        for _ in 0..KEY_FRAME_SEARCH {
            let sync: SyncInfo = msg_send![&*c, currentSampleSyncInfo];
            if sync.full_sync.as_bool() {
                before = Some(msg_send![&*c, presentationTimeStamp]);
                break;
            }
            let stepped: i64 = msg_send![&*c, stepInDecodeOrderByCount: -1i64];
            if stepped != -1 {
                break;
            }
        }
        let mut after: Option<CMTime> = None;
        let c: Retained<AnyObject> = msg_send![&*at, copy];
        for _ in 0..KEY_FRAME_SEARCH {
            let stepped: i64 = msg_send![&*c, stepInDecodeOrderByCount: 1i64];
            if stepped != 1 {
                break;
            }
            let sync: SyncInfo = msg_send![&*c, currentSampleSyncInfo];
            if sync.full_sync.as_bool() {
                after = Some(msg_send![&*c, presentationTimeStamp]);
                break;
            }
        }
        match (before.filter(|t| t.numeric()), after.filter(|t| t.numeric())) {
            (Some(b), Some(a)) => {
                let t = target.seconds();
                Some(if t - b.seconds() <= a.seconds() - t { b } else { a })
            }
            (b, a) => b.or(a),
        }
    }
}

impl Shared {
    pub(super) fn seek(self: &Arc<Self>, core: &mut Core, mut ms: i64) {
        self.wake(core);
        core.seek_token += 1;
        let token = core.seek_token;
        let Some(item) = core.current.as_ref() else { return };
        if core.closest_sync
            && let Some(key) = Self::closest_key_frame(item, CMTime::from_ms(ms))
        {
            // The key frame's own time, to the millisecond: that is the position once landed.
            ms = (key.seconds() * 1000.0).round() as i64;
        }
        self.position_ms.store(ms, Ordering::Relaxed);
        // (KompozR's decoder to the same frame: the key frame chosen above, or the target)
        if let Some(v) = self.software() {
            v.seek(ms.max(0) * 1000, true);
        }
        let shared = self.clone();
        let done = RcBlock::new(move |finished: Bool| {
            // A newer seek cancels this one (finished = NO): only the latest is answered.
            let finished = finished.as_bool();
            shared.on_queue(move |s, core| {
                s.seek_landed(core, token);
                if finished && token == core.seek_token {
                    s.refresh_cues(core);
                    s.listener.on_seek_completed(ms);
                }
            });
        });
        if core.player.is_none() {
            return;
        }
        // (no silence skipped until it has landed)
        core.skip_after = f64::INFINITY;
        let Some(player) = self.player(core) else { return };
        // SAFETY: AVPlayer's zero-tolerance seek (the frame containing the target, or the key frame chosen above)
        // with a completion block of a BOOL, copied by AVFoundation.
        unsafe {
            let _: () = msg_send![
                player,
                seekToTime: CMTime::from_ms(ms),
                toleranceBefore: CMTime::ZERO,
                toleranceAfter: CMTime::ZERO,
                completionHandler: &*done
            ];
        }
    }

    pub(super) fn set_rate(&self, core: &mut Core, rate: f32) {
        core.rate = rate;
        let rate = self.playing_rate(core);
        // Setting the rate of a paused AVPlayer starts it: only applied now while playing.
        if core.playing
            && let Some(player) = self.player(core)
        {
            // SAFETY: AVPlayer's `setRate:`.
            let _: () = unsafe { msg_send![player, setRate: rate] };
        }
        if let Some(v) = self.software() {
            v.wake();
        }
    }

    pub(super) fn set_preserves_pitch(&self, core: &mut Core, preserves: bool) {
        core.preserves_pitch = preserves;
        // SAFETY: two constants of AVFoundation's.
        let algorithm =
            unsafe { if preserves { AVAudioTimePitchAlgorithmSpectral } else { AVAudioTimePitchAlgorithmVarispeed } };
        for item in core.current.iter().chain(core.next.iter()) {
            // SAFETY: AVPlayerItem's `setAudioTimePitchAlgorithm:`.
            let _: () = unsafe { msg_send![&*item.item, setAudioTimePitchAlgorithm: algorithm] };
        }
    }

    /// What the player does at an item's end: nothing while looping (the session seeks back), go on into the next
    /// item queued, else pause.
    pub(super) fn apply_action_at_end(&self, core: &Core) {
        let action = if core.looping {
            AT_END_NONE
        } else if core.next.is_some() {
            AT_END_ADVANCE
        } else {
            AT_END_PAUSE
        };
        if let Some(player) = self.player(core) {
            // SAFETY: AVPlayer's `setActionAtItemEnd:` (an NSInteger).
            let _: () = unsafe { msg_send![player, setActionAtItemEnd: action] };
        }
    }

    pub(super) fn ended(&self, core: &mut Core, item_ptr: usize) {
        if core.errored {
            return;
        }
        let Some(item) = core.current.as_ref() else { return };
        if ptr_of(&item.item) != item_ptr || !item.reported {
            return;
        }
        self.wake(core); // the last frame, or the first one again
        if core.looping {
            // Gapless as AVFoundation allows: rewound here (the position read back at once: the silences' watch
            // resumes after the settling time).
            core.seek_token += 1;
            core.skip_after = now() + SKIP_SETTLE_S;
            if let Some(player) = self.player(core) {
                // SAFETY: AVPlayer's zero-tolerance seek without completion, and `setRate:`.
                unsafe {
                    let _: () = msg_send![
                        player,
                        seekToTime: CMTime::ZERO,
                        toleranceBefore: CMTime::ZERO,
                        toleranceAfter: CMTime::ZERO
                    ];
                    if core.playing {
                        let _: () = msg_send![player, setRate: core.rate];
                    }
                }
            }
            self.position_ms.store(0, Ordering::Relaxed);
            if let Some(v) = self.software() {
                v.seek(0, true);
            }
            self.listener.on_looped();
        } else if core.next.is_some() {
            // The player goes on into the next item: its transition is reported when it is the current one.
        } else if let Some((kind, why)) = core.next_failure.take() {
            self.fail(core, kind, why);
        } else {
            core.playing = false;
            self.listener.on_ended();
        }
    }

    pub(super) fn current_item_changed(self: &Arc<Self>, core: &mut Core) {
        if core.errored {
            return;
        }
        let Some(player) = core.player.clone() else { return };
        // SAFETY: AVPlayer's `currentItem` (nullable).
        let current: Option<Retained<AnyObject>> = unsafe { msg_send![&*player, currentItem] };
        let current = current.map(|c| ptr_of(&c));
        let is_next = core.next.as_ref().is_some_and(|n| Some(ptr_of(&n.item)) == current);
        if is_next {
            let observer = core.observer.clone();
            if let (Some(mut old), Some(observer)) = (core.current.take(), observer) {
                Self::unobserve(&observer, &mut old);
                Self::detach_outputs(&mut old);
            }
            self.stop_software();
            let mut next = core.next.take().expect("checked above");
            next.transition = true;
            self.is_file.store(next.is_file, Ordering::Relaxed);
            self.seekable_start.store(-1, Ordering::Relaxed);
            self.seekable_end.store(-1, Ordering::Relaxed);
            core.current = Some(next);
            core.buffering = false;
            // (the silences seen are the item before's, at its times)
            self.skipper.clear();
            self.set_fast(core, false);
            core.skip_after = now() + SKIP_SETTLE_S;
            self.apply_action_at_end(core);
            self.observe_current(core);
            self.install_effects(core);
            self.wake(core);
            media_log(|| "went on into the next item".into());
        } else if current.is_none() && core.next.is_some() {
            // The queued item couldn't play: the player dropped it.
            let next = core.next.take().expect("checked above");
            // SAFETY: AVPlayerItem's `error` (nullable).
            let error: Option<Retained<AnyObject>> = unsafe { msg_send![&*next.item, error] };
            self.fail_with_error(core, error.as_deref());
        }
    }

    pub(super) fn queue_next(&self, core: &mut Core, uri: &str) {
        self.clear_next(core);
        match self.make_item(core, uri) {
            Ok(next) => {
                let Some(player) = core.player.clone() else { return };
                // SAFETY: AVQueuePlayer's `canInsertItem:afterItem:` and `insertItem:afterItem:` (nil: at the end).
                let inserted = unsafe {
                    let can: bool =
                        msg_send![&*player, canInsertItem: &*next.item, afterItem: Option::<&AnyObject>::None];
                    if can {
                        let _: () = msg_send![&*player, insertItem: &*next.item, afterItem: Option::<&AnyObject>::None];
                    }
                    can
                };
                if inserted {
                    core.next = Some(next);
                } else {
                    core.next_failure = Some((SessionErrorKind::Unknown, format!("AVFoundation can't queue {uri}")));
                }
            }
            Err(failure) => core.next_failure = Some(failure),
        }
        self.apply_action_at_end(core);
    }

    pub(super) fn clear_next(&self, core: &mut Core) {
        core.next_failure = None;
        if let Some(mut next) = core.next.take() {
            Self::detach_outputs(&mut next);
            if let Some(player) = self.player(core) {
                // SAFETY: AVQueuePlayer's `removeItem:` (an item of its queue).
                let _: () = unsafe { msg_send![player, removeItem: &*next.item] };
            }
        }
        self.apply_action_at_end(core);
    }

    pub(super) fn control_changed(&self, core: &mut Core) {
        if core.errored || !core.current.as_ref().is_some_and(|i| i.reported) {
            return;
        }
        let Some(player) = self.player(core) else { return };
        // SAFETY: AVPlayer's `timeControlStatus` (NSInteger) and `reasonForWaitingToPlay` (nullable NSString).
        let waiting = unsafe {
            let status: isize = msg_send![player, timeControlStatus];
            let reason: Option<Retained<NSString>> = msg_send![player, reasonForWaitingToPlay];
            status == WAITING_TO_PLAY
                && !reason.is_some_and(|r| r.isEqualToString(AVPlayerWaitingWithNoItemToPlayReason))
        };
        if waiting != core.buffering {
            core.buffering = waiting;
            self.listener.on_buffering(waiting);
        }
    }

    pub(super) fn error_logged(&self, core: &mut Core) {
        if core.errored {
            return;
        }
        let Some(item) = core.current.as_ref() else { return };
        // SAFETY: AVPlayerItem's `errorLog` and its last event's status, domain, comment and URI.
        let (status, comment, uri) = unsafe {
            let log: Option<Retained<AnyObject>> = msg_send![&*item.item, errorLog];
            let events: Option<Retained<AnyObject>> = match log {
                Some(log) => msg_send![&*log, events],
                None => None,
            };
            let Some(event) = items(events.as_deref()).pop() else { return };
            let status: isize = msg_send![&*event, errorStatusCode];
            let comment = text(msg_send![&*event, errorComment]);
            let uri = text(msg_send![&*event, URI]);
            (status, comment, uri)
        };
        media_log(|| format!("error log {status} {comment} {uri}"));
        // An HTTP 4xx (as itself, or CoreMedia's -12938 "404" / -12939 / -12940): never retried.
        let refused = (400..500).contains(&status) || (-12940..=-12938).contains(&status);
        if !refused {
            return;
        }
        self.fail(core, SessionErrorKind::Source, format!("HTTP {status}: {comment} ({uri})"));
        if let Some(player) = self.player(core) {
            // SAFETY: AVPlayer's `pause`.
            let _: () = unsafe { msg_send![player, pause] };
        }
    }
}
