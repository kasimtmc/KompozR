//! Audio effects and silences: the effects' tap, skipping silence, the playing rate.

use super::super::tap;
use super::*;

impl Shared {
    /// The current item's audio mix (the taps), once: when effects or the skipping were asked for and the item is
    /// a file's (AVFoundation applies an audio mix to file-based assets only: not to an HLS stream's variants).
    pub(super) fn install_effects(&self, core: &mut Core) {
        if !self.effects_wanted.load(Ordering::Acquire) {
            return;
        }
        let Some(item) = core.current.as_mut() else { return };
        if item.effects_installed || !item.reported || item.audio_track.is_none() || !item.variants.is_empty() {
            return;
        }
        item.effects_installed = true;
        // SAFETY: AVAsset's audio tracks (deprecated getter, still answered), and the item's `setAudioMix:`.
        unsafe {
            let audio_type = AVMediaTypeAudio;
            let list: Retained<AnyObject> = msg_send![&*item.asset, tracksWithMediaType: audio_type];
            let tracks = items(Some(&list));
            if let Some(mix) = tap::audio_mix(&tracks, &self.effects, &self.skipper) {
                let _: () = msg_send![&*item.item, setAudioMix: &*mix];
                media_log(|| format!("audio effects on {} audio tracks", tracks.len()));
            }
        }
    }

    /// From the tick: over the silence playback is in, if one worth it is known — a zero-tolerance seek of the
    /// session's own, answered by no one (the position simply moves on).
    pub(super) fn skip_silence(self: &Arc<Self>, core: &mut Core, position_ms: i64) {
        if !core.playing || now() < core.skip_after {
            return;
        }
        // (a silence playing fast goes on fast: a jump would bring the rate back to the one asked for a while)
        if !core.fast
            && let Some(target) = self.skipper.jump_from(position_ms)
        {
            self.set_fast(core, false);
            if core.player.is_none() {
                return;
            }
            // (it supersedes a seek before it; nothing is skipped until it has landed)
            core.seek_token += 1;
            let token = core.seek_token;
            core.skip_after = f64::INFINITY;
            let Some(player) = self.player(core) else { return };
            self.position_ms.store(target, Ordering::Relaxed);
            media_log(|| format!("silence skipped to {target} ms"));
            let shared = self.clone();
            let done = RcBlock::new(move |_finished: Bool| {
                shared.on_queue(move |s, core| s.seek_landed(core, token));
            });
            // SAFETY: AVPlayer's zero-tolerance seek with a completion block of a BOOL, copied by AVFoundation.
            unsafe {
                let at = CMTime::from_ms(target);
                let _: () = msg_send![
                    player,
                    seekToTime: at,
                    toleranceBefore: CMTime::ZERO,
                    toleranceAfter: CMTime::ZERO,
                    completionHandler: &*done
                ];
            }
            return;
        }
        // The tap sees the audio as it is heard (AVFoundation renders it just in time): a silence isn't known ahead,
        // so it plays fast until the sound comes back.
        let fast = self.skipper.silent_now(position_ms, core.fast);
        if fast != core.fast {
            media_log(|| format!("silence at {position_ms} ms: fast {fast}"));
            self.set_fast(core, fast);
        }
    }

    /// The seek of `token` is done (landed, or interrupted by something other than a newer seek: AVFoundation calls
    /// every seek's completion): if it is the latest, skipping resumes once what was seen before it has played.
    pub(super) fn seek_landed(&self, core: &mut Core, token: u64) {
        if token == core.seek_token {
            core.skip_after = now() + SKIP_SETTLE_S;
        }
    }

    /// Plays a silence fast, or back at the rate asked.
    pub(super) fn set_fast(&self, core: &mut Core, fast: bool) {
        if core.fast == fast {
            return;
        }
        core.fast = fast;
        if core.playing
            && let Some(player) = self.player(core)
        {
            let rate = self.playing_rate(core);
            // SAFETY: AVPlayer's `setRate:`.
            let _: () = unsafe { msg_send![player, setRate: rate] };
        }
    }

    /// The rate the player plays at: the one asked, times SKIP_FAST_RATE through a silence (2 at most where the item
    /// can't play fast forward).
    pub(super) fn playing_rate(&self, core: &Core) -> f32 {
        if !core.fast {
            return core.rate;
        }
        let fast_forward = core.current.as_ref().is_some_and(|i| {
            // SAFETY: AVPlayerItem's `canPlayFastForward`.
            let can: bool = unsafe { msg_send![&*i.item, canPlayFastForward] };
            can
        });
        let rate = core.rate * SKIP_FAST_RATE;
        if fast_forward { rate } else { rate.min(2.0) }
    }
}
