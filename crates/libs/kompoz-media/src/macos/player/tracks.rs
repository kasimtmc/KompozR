//! Tracks: preparing them, reporting and selecting them, legible output's cues.

use super::*;

impl Shared {
    pub(super) fn prepare_tracks(&self, core: &mut Core) {
        let Some(observer) = core.observer.clone() else { return };
        let Some(item) = core.current.as_mut() else { return };
        // SAFETY: AVURLAsset's `variants` (asked first: macOS 12), AVAsset's media selection groups, the item's
        // selection and a legible output whose delegate is our observer, called on our queue.
        unsafe {
            if answers(&item.asset, sel!(variants)) {
                let list: Option<Retained<AnyObject>> = msg_send![&*item.asset, variants];
                item.variants = items(list.as_deref())
                    .into_iter()
                    .filter(|v| {
                        let attributes: Option<Retained<AnyObject>> = msg_send![&**v, videoAttributes];
                        attributes.is_some_and(|a| {
                            let size: NSSize = msg_send![&*a, presentationSize];
                            size.width > 0.0
                        })
                    })
                    .collect();
            }
            let offered = |group: &Option<Retained<AnyObject>>| -> Vec<Retained<AnyObject>> {
                let Some(group) = group else { return Vec::new() };
                let options: Option<Retained<AnyObject>> = msg_send![&**group, options];
                // Neither the system's machine-made subtitles nor forced-only options: AVFoundation makes up a
                // "Forced" option beside each subtitle track (the parts shown whatever is chosen, which its own
                // players apply by themselves and never list), so a stream's one subtitle track would be two.
                let hidden = [
                    NSString::from_str("public.machine-generated"),
                    NSString::from_str("public.subtitles.forced-only"),
                ];
                items(options.as_deref())
                    .into_iter()
                    .filter(|o| {
                        hidden.iter().all(|c| {
                            let has: bool = msg_send![&**o, hasMediaCharacteristic: &**c];
                            !has
                        })
                    })
                    .collect()
            };
            item.audio_group =
                msg_send![&*item.asset, mediaSelectionGroupForMediaCharacteristic: AVMediaCharacteristicAudible];
            item.audio_options = offered(&item.audio_group);
            item.text_group =
                msg_send![&*item.asset, mediaSelectionGroupForMediaCharacteristic: AVMediaCharacteristicLegible];
            item.text_options = offered(&item.text_group);
            if let Some(group) = &item.audio_group {
                let default: Option<Retained<AnyObject>> = msg_send![&**group, defaultOption];
                if let Some(default) = default {
                    let _: () = msg_send![&*item.item, selectMediaOption: &*default, inMediaSelectionGroup: &**group];
                }
            }
            if let Some(group) = &item.text_group {
                let _: () = msg_send![
                    &*item.item,
                    selectMediaOption: Option::<&AnyObject>::None,
                    inMediaSelectionGroup: &**group
                ];
                let legible: Retained<AnyObject> = msg_send![class!(AVPlayerItemLegibleOutput), new];
                // Our cues are drawn by the surface; the player draws none.
                let _: () = msg_send![&*legible, setSuppressesPlayerRendering: true];
                let _: () = msg_send![&*legible, setDelegate: &*observer, queue: &*self.queue];
                let _: () = msg_send![&*item.item, addOutput: &*legible];
                item.legible = Some(legible);
            }
        }
    }

    /// The option of `group` the item's current selection holds.
    pub(super) fn chosen(item: &Item, group: &Option<Retained<AnyObject>>) -> Option<Retained<AnyObject>> {
        let group = group.as_ref()?;
        // SAFETY: AVPlayerItem's `currentMediaSelection` and its selected option in the group (nullable).
        unsafe {
            let selection: Option<Retained<AnyObject>> = msg_send![&*item.item, currentMediaSelection];
            msg_send![&*selection?, selectedMediaOptionInMediaSelectionGroup: &**group]
        }
    }

    /// The tracks reported, when they changed since last reported.
    pub(super) fn report_tracks(&self, core: &mut Core) {
        if let Some(tracks) = self.changed_tracks(core)
            && !self.released.load(Ordering::Acquire)
        {
            self.listener.on_tracks(tracks);
        }
    }

    /// The tracks, when they changed since last reported (taken as reported): none before the item is ready or once
    /// it failed.
    pub(super) fn changed_tracks(&self, core: &mut Core) -> Option<Vec<MediaTrack>> {
        if core.errored {
            return None;
        }
        let audio_only = self.audio_only;
        let item = core.current.as_mut()?;
        if !item.reported {
            return None;
        }
        let mut tracks = Vec::new();
        let same = |a: &Option<Retained<AnyObject>>, b: &AnyObject| a.as_deref().is_some_and(|a| std::ptr::eq(a, b));
        // SAFETY: the variants', options' and tracks' getters, each of the type it returns.
        unsafe {
            // Video: the stream's variants (the one on screen selected while adaptive), or the file's track.
            if !audio_only {
                if !item.variants.is_empty() {
                    for (i, v) in item.variants.iter().enumerate() {
                        let attributes: Option<Retained<AnyObject>> = msg_send![&**v, videoAttributes];
                        let size: NSSize = match &attributes {
                            Some(a) => msg_send![&**a, presentationSize],
                            None => NSSize::new(0.0, 0.0),
                        };
                        let (w, h) = (size.width.round() as i32, size.height.round() as i32);
                        let peak: f64 = msg_send![&**v, peakBitRate];
                        // (the one on screen, as the access log says — two of one size apart; a choice only caps
                        // AVPlayer, which may play one below it —, else the chosen one, else by its size)
                        let selected = if let Some(playing) = item.playing_variant {
                            i == playing
                        } else if item.variant >= 0 {
                            i as isize == item.variant
                        } else {
                            (w, h) == item.display
                        };
                        tracks.push(MediaTrack {
                            id: format!("v:{i}"),
                            r#type: TrackType::VIDEO,
                            label: None,
                            language: None,
                            width: w,
                            height: h,
                            bitrate: peak as i32,
                            selected,
                            playable: true,
                            sample_mime_type: variant_mime(v),
                        });
                    }
                } else if let Some(video) = &item.video_track {
                    let language = track_language(video);
                    let rate: f32 = msg_send![&**video, estimatedDataRate];
                    tracks.push(MediaTrack {
                        id: "v:0".into(),
                        r#type: TrackType::VIDEO,
                        label: None,
                        language: Some(language).filter(|l| !l.is_empty()),
                        width: item.display.0,
                        height: item.display.1,
                        bitrate: rate as i32,
                        selected: true,
                        // (stage 18) where the system or KompozR's decoder decodes it
                        playable: item.video_playable,
                        sample_mime_type: track_mime(video),
                    });
                }
            }
            let option_track = |id: String, r#type: TrackType, o: &AnyObject, selected: bool| {
                let label = text(msg_send![o, displayName]);
                let mut language = text(msg_send![o, extendedLanguageTag]);
                if language.is_empty() {
                    // (a track with only its ISO 639-2 code: the option's locale names it in BCP 47)
                    let locale: Option<Retained<AnyObject>> = msg_send![o, locale];
                    if let Some(locale) = locale {
                        language = text(msg_send![&*locale, localeIdentifier]);
                    }
                }
                MediaTrack {
                    id,
                    r#type,
                    label: Some(label).filter(|l| !l.is_empty()),
                    language: Some(language).filter(|l| !l.is_empty()),
                    width: 0,
                    height: 0,
                    bitrate: 0,
                    selected,
                    playable: true,
                    sample_mime_type: option_mime(o),
                }
            };
            if !item.audio_options.is_empty() {
                let chosen = Self::chosen(item, &item.audio_group);
                for (i, o) in item.audio_options.iter().enumerate() {
                    tracks.push(option_track(format!("a:{i}"), TrackType::AUDIO, o, same(&chosen, o)));
                }
            } else if let Some(audio) = &item.audio_track {
                let language = track_language(audio);
                let rate: f32 = msg_send![&**audio, estimatedDataRate];
                tracks.push(MediaTrack {
                    id: "a:0".into(),
                    r#type: TrackType::AUDIO,
                    label: None,
                    language: Some(language).filter(|l| !l.is_empty()),
                    width: 0,
                    height: 0,
                    bitrate: rate as i32,
                    selected: true,
                    // (stage 18) what AudioToolbox decodes (a file of a sound it doesn't is KompozR's engine's when
                    // that engine plays it all)
                    playable: software_choice::sound_playable(track_mime(audio).as_deref(), system_sound),
                    sample_mime_type: track_mime(audio),
                });
            }
            if !item.text_options.is_empty() {
                let chosen = Self::chosen(item, &item.text_group);
                for (i, o) in item.text_options.iter().enumerate() {
                    tracks.push(option_track(format!("t:{i}"), TrackType::TEXT, o, same(&chosen, o)));
                }
            }
        }
        if item.reported_tracks.as_ref() == Some(&tracks) {
            return None;
        }
        item.reported_tracks = Some(tracks.clone());
        Some(tracks)
    }

    pub(super) fn select_track(&self, core: &mut Core, id: &str) {
        let Some((kind, index)) = id.split_once(':') else { return };
        let Ok(index) = index.parse::<usize>() else { return };
        let Some(item) = core.current.as_mut() else { return };
        // SAFETY: the item's selection setters with an option of the group it belongs to; the variant's caps.
        unsafe {
            match kind {
                "v" => {
                    let Some(v) = item.variants.get(index) else { return };
                    item.variant = index as isize;
                    // AVPlayer only lets an app cap its adaptation: at this variant's size and bit rate.
                    let attributes: Option<Retained<AnyObject>> = msg_send![&**v, videoAttributes];
                    if let Some(a) = attributes
                        && answers(&item.item, sel!(setPreferredMaximumResolution:))
                    {
                        let size: NSSize = msg_send![&*a, presentationSize];
                        let _: () = msg_send![&*item.item, setPreferredMaximumResolution: size];
                    }
                    let peak: f64 = msg_send![&**v, peakBitRate];
                    let _: () = msg_send![&*item.item, setPreferredPeakBitRate: peak];
                }
                "a" => {
                    let (Some(o), Some(group)) = (item.audio_options.get(index), &item.audio_group) else { return };
                    let _: () = msg_send![&*item.item, selectMediaOption: &**o, inMediaSelectionGroup: &**group];
                }
                "t" => {
                    let (Some(o), Some(group)) = (item.text_options.get(index), &item.text_group) else { return };
                    let _: () = msg_send![&*item.item, selectMediaOption: &**o, inMediaSelectionGroup: &**group];
                    self.refresh_cues(core);
                }
                _ => return,
            }
        }
        self.report_tracks(core);
    }

    pub(super) fn clear_track_selection(&self, core: &mut Core, r#type: TrackType) {
        let Some(item) = core.current.as_mut() else { return };
        // SAFETY: as in `select_track`.
        unsafe {
            match r#type {
                TrackType::AUDIO => {
                    if let Some(group) = &item.audio_group {
                        let default: Option<Retained<AnyObject>> = msg_send![&**group, defaultOption];
                        if let Some(default) = default {
                            let _: () =
                                msg_send![&*item.item, selectMediaOption: &*default, inMediaSelectionGroup: &**group];
                        }
                    }
                }
                TrackType::VIDEO => {
                    item.variant = -1;
                    if answers(&item.item, sel!(setPreferredMaximumResolution:)) {
                        let _: () = msg_send![&*item.item, setPreferredMaximumResolution: NSSize::new(0.0, 0.0)];
                    }
                    let _: () = msg_send![&*item.item, setPreferredPeakBitRate: 0.0f64];
                }
                TrackType::TEXT => {
                    if let Some(group) = &item.text_group {
                        let _: () = msg_send![
                            &*item.item,
                            selectMediaOption: Option::<&AnyObject>::None,
                            inMediaSelectionGroup: &**group
                        ];
                    }
                    self.report_cues(core, Vec::new());
                }
            }
        }
        self.report_tracks(core);
    }

    /// Whether a subtitle option is selected.
    pub(super) fn text_selected(item: &Item) -> bool {
        Self::chosen(item, &item.text_group).is_some()
    }

    /// A legible output delivers a cue once: after a seek back into one it already delivered, it says nothing. A new
    /// output delivers the cues at the current time again.
    pub(super) fn refresh_cues(&self, core: &mut Core) {
        let Some(observer) = core.observer.clone() else { return };
        let Some(item) = core.current.as_mut() else { return };
        if !Self::text_selected(item) {
            return;
        }
        let Some(old) = item.legible.take() else { return };
        // SAFETY: the old output let go of and removed, a new one added with our observer as its delegate.
        unsafe {
            let _: () = msg_send![&*old, setDelegate: Option::<&AnyObject>::None, queue: Option::<&AnyObject>::None];
            let _: () = msg_send![&*item.item, removeOutput: &*old];
            let legible: Retained<AnyObject> = msg_send![class!(AVPlayerItemLegibleOutput), new];
            let _: () = msg_send![&*legible, setSuppressesPlayerRendering: true];
            let _: () = msg_send![&*legible, setDelegate: &*observer, queue: &*self.queue];
            let _: () = msg_send![&*item.item, addOutput: &*legible];
            item.legible = Some(legible);
        }
    }

    pub(super) fn legible_cues(&self, core: &mut Core, cues: Vec<String>) {
        if core.errored {
            return;
        }
        let Some(item) = core.current.as_ref() else { return };
        let cues = if Self::text_selected(item) { cues } else { Vec::new() };
        self.report_cues(core, cues);
    }

    pub(super) fn report_cues(&self, core: &mut Core, cues: Vec<String>) {
        let Some(item) = core.current.as_mut() else { return };
        if item.reported_cues.as_ref() == Some(&cues) {
            return;
        }
        item.reported_cues = Some(cues.clone());
        if !self.released.load(Ordering::Acquire) {
            self.listener.on_cues(cues);
        }
    }
}
