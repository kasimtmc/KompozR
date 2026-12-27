//! The media engine's notifications (`IMFMediaEngineNotify`): its events passed to the session's shared state.

use super::*;

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    /// A Media Foundation worker thread. Reads and reports only: no session lock, no engine command, and nothing that
    /// waits on a thread calling into the engine — the engine may hold its own lock while it notifies, so a lock taken
    /// here that such a thread holds deadlocks both (the tracks are read and reported by the render thread).
    fn EventNotify(&self, event: u32, param1: usize, param2: u32) -> ::windows_core::Result<()> {
        let Some(s) = self.session.upgrade() else { return Ok(()) };
        if s.is_released() {
            return Ok(());
        }
        let Some(engine) = s.engine_ref() else { return Ok(()) };
        let event = event as i32;
        let ready = s.ready.load(Ordering::Acquire);
        media_log(|| format!("event {event} ({param1}, {param2})"));
        match event {
            e if e == MF_MEDIA_ENGINE_EVENT_CANPLAY.0 => {
                // (opened again for a variant: back where it was, by the render thread)
                let at = s.reload_at.swap(-1, Ordering::AcqRel);
                if at >= 0 {
                    s.reload_resume.store(at, Ordering::Release);
                    s.wake();
                }
                s.report_ready(&engine)
            }
            e if e == MF_MEDIA_ENGINE_EVENT_WAITING.0 && ready => s.report(|l| l.on_buffering(true)),
            e if e == MF_MEDIA_ENGINE_EVENT_PLAYING.0 && ready => s.report(|l| l.on_buffering(false)),
            e if e == MF_MEDIA_ENGINE_EVENT_SEEKED.0 => {
                // The engine's own loop wraps by seeking back to 0: a seek none of ours asked for.
                let ours = s.seek_pending.swap(false, Ordering::AcqRel);
                // A newer seek waits for this one: the render thread issues it; only its SEEKED counts.
                if ours && s.queued_seek_ms.load(Ordering::Acquire) >= 0 {
                    return Ok(());
                }
                if ready {
                    // SAFETY: a getter of the notification's own engine reference.
                    let ms = seconds_to_ms(unsafe { engine.GetCurrentTime() }).unwrap_or(0);
                    s.position_ms.store(ms, Ordering::Release);
                    if ours && s.skip_seek.swap(false, Ordering::AcqRel) {
                        // (a silence jumped over: not the app's seek)
                    } else if !ours && s.looping.load(Ordering::Acquire) {
                        s.report(|l| l.on_looped());
                    } else {
                        s.report(|l| l.on_seek_completed(ms));
                    }
                }
                s.wake();
            }
            e if e == MF_MEDIA_ENGINE_EVENT_TRACKSCHANGE.0 && ready => {
                // (read by the render thread: reading them here takes the tracks' lock, which a thread reading the
                // engine's streams under it holds — waiting on the engine's lock, held while it notifies)
                s.tracks_changed.store(true, Ordering::Release);
                s.wake();
            }
            e if e == MF_MEDIA_ENGINE_EVENT_ENDED.0 && ready => {
                if !s.looping.load(Ordering::Acquire) {
                    s.playing.store(false, Ordering::Release);
                    s.report(|l| l.on_ended());
                }
            }
            e if e == MF_MEDIA_ENGINE_EVENT_FORMATCHANGE.0 && ready => s.wake(),
            e if e == MF_MEDIA_ENGINE_EVENT_ERROR.0 => {
                let (mut code, mut hr) = (param1 as i32, param2 as i32);
                // SAFETY: as above.
                if let Ok(error) = unsafe { engine.GetError() } {
                    // SAFETY: getters of the engine's error.
                    unsafe {
                        code = error.GetErrorCode() as i32;
                        hr = match error.GetExtendedErrorCode() {
                            Ok(()) => 0,
                            Err(e) => e.code().0,
                        };
                    }
                }
                let mut kind = classify(code, hr);
                // A source that never became playable, for no reason Media Foundation names: the source is what
                // couldn't be opened (Nucleus's contract: an unrecognised source is a source error).
                if kind == SessionErrorKind::Unknown && !ready {
                    kind = SessionErrorKind::Source;
                }
                let message = if hr == MF_E_NO_AUDIO_PLAYBACK_DEVICE.0 || hr == MF_E_CANNOT_CREATE_SINK.0 {
                    // (a media of sound alone can't play without a device to play it on — the engine can't make its
                    // audio renderer; a video plays silent)
                    format!("no sound device to play the media on (hr 0x{:08X})", hr as u32)
                } else {
                    format!("Media Foundation error {code} (hr 0x{:08X})", hr as u32)
                };
                s.fail(kind, message);
            }
            _ => {}
        }
        Ok(())
    }
}
