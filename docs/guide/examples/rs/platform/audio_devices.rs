use kompoz::prelude::*;

// The USB DAC among the outputs, if one is plugged in.
pub fn usb_dac(manager: &AudioManager) -> Option<AudioDeviceInfo> {
    manager
        .get_devices(AudioManager::GET_DEVICES_OUTPUTS)
        .into_iter()
        .find(|d| d.r#type() == AudioDeviceInfo::TYPE_USB_DEVICE || d.r#type() == AudioDeviceInfo::TYPE_USB_HEADSET)
}

// A track sent to the DAC, bit-perfect at each stream's own rate where the platform can (else mixed): whether it is.
pub fn play_on_dac(manager: &AudioManager, track: &AudioTrack) -> bool {
    let Some(dac) = usb_dac(manager) else { return false };
    track.set_preferred_device(Some(dac.clone()));
    if !manager.supports(AudioOutputFeature::BitPerfect) {
        return false;
    }
    // (no rate set: the stream's own, each file's)
    let format = AudioFormatBuilder().set_encoding(AudioFormat::ENCODING_PCM_24BIT_PACKED).build();
    let mixer = AudioMixerAttributesBuilder(format)
        .set_mixer_behavior(AudioMixerAttributes::MIXER_BEHAVIOR_BIT_PERFECT)
        .build();
    let media = AudioAttributesBuilder().set_usage(AudioAttributes::USAGE_MEDIA).build();
    manager.set_preferred_mixer_attributes(media, dac, mixer)
}
