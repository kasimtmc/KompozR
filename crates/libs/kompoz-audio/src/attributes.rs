//! Android's `AudioAttributes` and its builder: what a sound is, which the system plays it by (its role, its
//! category, its usage).

/// What a sound is: its usage, its content and flags (Android's `android.media.AudioAttributes`). The desktop's
/// stream follows them: PulseAudio's and PipeWire's `media.role`, Windows' stream category, AAudio's usage and content
/// type on Android.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AudioAttributes {
    usage: i32,
    content_type: i32,
    flags: i32,
}

impl Default for AudioAttributes {
    fn default() -> Self {
        AudioAttributes {
            usage: AudioAttributes::USAGE_UNKNOWN,
            content_type: AudioAttributes::CONTENT_TYPE_UNKNOWN,
            flags: 0,
        }
    }
}

impl AudioAttributes {
    pub const USAGE_UNKNOWN: i32 = 0;
    /// Music, a film's sound, a stream's.
    pub const USAGE_MEDIA: i32 = 1;
    /// A call's voice.
    pub const USAGE_VOICE_COMMUNICATION: i32 = 2;
    /// A call's tones.
    pub const USAGE_VOICE_COMMUNICATION_SIGNALLING: i32 = 3;
    pub const USAGE_ALARM: i32 = 4;
    pub const USAGE_NOTIFICATION: i32 = 5;
    pub const USAGE_NOTIFICATION_RINGTONE: i32 = 6;
    pub const USAGE_NOTIFICATION_EVENT: i32 = 10;
    pub const USAGE_ASSISTANCE_ACCESSIBILITY: i32 = 11;
    pub const USAGE_ASSISTANCE_NAVIGATION_GUIDANCE: i32 = 12;
    pub const USAGE_ASSISTANCE_SONIFICATION: i32 = 13;
    pub const USAGE_GAME: i32 = 14;
    pub const USAGE_ASSISTANT: i32 = 16;

    pub const CONTENT_TYPE_UNKNOWN: i32 = 0;
    pub const CONTENT_TYPE_SPEECH: i32 = 1;
    pub const CONTENT_TYPE_MUSIC: i32 = 2;
    pub const CONTENT_TYPE_MOVIE: i32 = 3;
    pub const CONTENT_TYPE_SONIFICATION: i32 = 4;

    /// Heard whatever the volume (where the system allows it).
    pub const FLAG_AUDIBILITY_ENFORCED: i32 = 0x1;
    /// Kept in step with a video through the hardware (Android's; nothing elsewhere).
    pub const FLAG_HW_AV_SYNC: i32 = 0x10;
    /// Played with the least delay: as [`AudioTrack`](crate::AudioTrack)'s `PERFORMANCE_MODE_LOW_LATENCY`.
    pub const FLAG_LOW_LATENCY: i32 = 0x100;

    /// What it is for (`USAGE_*`).
    pub fn usage(&self) -> i32 {
        self.usage
    }

    /// What it holds (`CONTENT_TYPE_*`).
    pub fn content_type(&self) -> i32 {
        self.content_type
    }

    /// Its flags (`FLAG_*`).
    pub fn flags(&self) -> i32 {
        self.flags
    }
}

/// Builds [`AudioAttributes`] (Android's `AudioAttributes.Builder`).
///
/// Kotlin: `AudioAttributes.Builder`
#[derive(Clone, Copy, Debug, Default)]
pub struct AudioAttributesBuilder {
    attributes: AudioAttributes,
}

/// A builder of nothing set (Kotlin's `AudioAttributes.Builder()`).
///
/// Kotlin: `AudioAttributes.Builder()`
pub fn AudioAttributesBuilder() -> AudioAttributesBuilder {
    AudioAttributesBuilder::default()
}

impl AudioAttributesBuilder {
    pub fn new() -> AudioAttributesBuilder {
        AudioAttributesBuilder::default()
    }

    /// What it is for (`AudioAttributes.USAGE_*`).
    pub fn set_usage(mut self, usage: i32) -> AudioAttributesBuilder {
        self.attributes.usage = usage;
        self
    }

    /// What it holds (`AudioAttributes.CONTENT_TYPE_*`).
    pub fn set_content_type(mut self, content_type: i32) -> AudioAttributesBuilder {
        self.attributes.content_type = content_type;
        self
    }

    /// Its flags (`AudioAttributes.FLAG_*`), added to those set.
    pub fn set_flags(mut self, flags: i32) -> AudioAttributesBuilder {
        self.attributes.flags |= flags;
        self
    }

    /// The attributes.
    pub fn build(self) -> AudioAttributes {
        self.attributes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_attributes_have_what_was_set() {
        let a = AudioAttributesBuilder()
            .set_usage(AudioAttributes::USAGE_MEDIA)
            .set_content_type(AudioAttributes::CONTENT_TYPE_MOVIE)
            .set_flags(AudioAttributes::FLAG_LOW_LATENCY)
            .set_flags(AudioAttributes::FLAG_AUDIBILITY_ENFORCED)
            .build();
        assert_eq!((a.usage(), a.content_type(), a.flags()), (1, 3, 0x101));
        assert_eq!(AudioAttributes::default().usage(), AudioAttributes::USAGE_UNKNOWN);
    }
}
