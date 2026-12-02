//! A media's metadata (Nucleus's `VideoMetadata`): each field a state, so what reads one from a composition is told
//! when the player updates it in place (the size of an adaptive stream's new variant).

#![allow(non_snake_case)]

use kompoz_runtime::{MutableState, mutable_state_of};
use std::fmt;
use std::rc::Rc;

struct Fields {
    title: MutableState<Option<String>>,
    duration: MutableState<Option<i64>>,
    width: MutableState<Option<i32>>,
    height: MutableState<Option<i32>>,
    bitrate: MutableState<Option<i64>>,
    frame_rate: MutableState<Option<f32>>,
    mime_type: MutableState<Option<String>>,
    audio_channels: MutableState<Option<i32>>,
    audio_sample_rate: MutableState<Option<i32>>,
}

/// What is known of a media (Nucleus's `VideoMetadata`): its title, its duration in milliseconds, its picture's
/// size in pixels, its average bitrate in bits per second, its frame rate, its MIME type, its audio's channels and
/// sample rate in Hz — each none while unknown. A class, not a value: clones are the same metadata, and a player
/// updates its own in place (its fields are states). Two are equal when their fields are.
///
/// Kotlin: `VideoMetadata(title: String? = null, duration: Long? = null, width: Int? = null, height: Int? = null, bitrate: Long? = null, frameRate: Float? = null, mimeType: String? = null, audioChannels: Int? = null, audioSampleRate: Int? = null)`
#[derive(Clone)]
pub struct VideoMetadata {
    fields: Rc<Fields>,
}

macro_rules! fields {
    ($($name:ident, $set:ident: $ty:ty, $doc:literal;)*) => {
        impl VideoMetadata {
            $(
                #[doc = $doc]
                pub fn $name(&self) -> Option<$ty> {
                    self.fields.$name.get()
                }
                #[doc = concat!("Sets ", $doc)]
                pub fn $set(&self, value: Option<$ty>) {
                    self.fields.$name.set(value);
                }
            )*
        }
    };
}

fields! {
    title, set_title: String, "The title of the media.";
    duration, set_duration: i64, "Its length in milliseconds.";
    width, set_width: i32, "Its picture's width in pixels.";
    height, set_height: i32, "Its picture's height in pixels.";
    bitrate, set_bitrate: i64, "Its average data rate in bits per second.";
    frame_rate, set_frame_rate: f32, "Its frame rate in frames per second.";
    mime_type, set_mime_type: String, "Its MIME type.";
    audio_channels, set_audio_channels: i32, "Its audio's channels.";
    audio_sample_rate, set_audio_sample_rate: i32, "Its audio's sample rate in Hz.";
}

impl Default for VideoMetadata {
    fn default() -> Self {
        VideoMetadata {
            fields: Rc::new(Fields {
                title: mutable_state_of(None),
                duration: mutable_state_of(None),
                width: mutable_state_of(None),
                height: mutable_state_of(None),
                bitrate: mutable_state_of(None),
                frame_rate: mutable_state_of(None),
                mime_type: mutable_state_of(None),
                audio_channels: mutable_state_of(None),
                audio_sample_rate: mutable_state_of(None),
            }),
        }
    }
}

/// Metadata of these fields (Kotlin's constructor, every field defaulting to null).
#[kompoz_runtime::named(type)]
#[allow(clippy::too_many_arguments)]
pub fn VideoMetadata(
    #[default(None)] title: Option<String>,
    #[default(None)] duration: Option<i64>,
    #[default(None)] width: Option<i32>,
    #[default(None)] height: Option<i32>,
    #[default(None)] bitrate: Option<i64>,
    #[default(None)] frame_rate: Option<f32>,
    #[default(None)] mime_type: Option<String>,
    #[default(None)] audio_channels: Option<i32>,
    #[default(None)] audio_sample_rate: Option<i32>,
) -> VideoMetadata {
    let m = VideoMetadata::default();
    m.set_title(title);
    m.set_duration(duration);
    m.set_width(width);
    m.set_height(height);
    m.set_bitrate(bitrate);
    m.set_frame_rate(frame_rate);
    m.set_mime_type(mime_type);
    m.set_audio_channels(audio_channels);
    m.set_audio_sample_rate(audio_sample_rate);
    m
}

#[kompoz_runtime::named]
impl VideoMetadata {
    /// Whether nothing is known (every field none).
    pub fn is_all_null(&self) -> bool {
        self.title().is_none()
            && self.duration().is_none()
            && self.width().is_none()
            && self.height().is_none()
            && self.bitrate().is_none()
            && self.frame_rate().is_none()
            && self.mime_type().is_none()
            && self.audio_channels().is_none()
            && self.audio_sample_rate().is_none()
    }

    /// New metadata of these fields, the ones not given this one's (Kotlin's data class `copy(title = …)`).
    #[allow(clippy::too_many_arguments)]
    pub fn copy(
        &self,
        #[default(self.title())] title: Option<String>,
        #[default(self.duration())] duration: Option<i64>,
        #[default(self.width())] width: Option<i32>,
        #[default(self.height())] height: Option<i32>,
        #[default(self.bitrate())] bitrate: Option<i64>,
        #[default(self.frame_rate())] frame_rate: Option<f32>,
        #[default(self.mime_type())] mime_type: Option<String>,
        #[default(self.audio_channels())] audio_channels: Option<i32>,
        #[default(self.audio_sample_rate())] audio_sample_rate: Option<i32>,
    ) -> VideoMetadata {
        let m = VideoMetadata::default();
        m.set_title(title);
        m.set_duration(duration);
        m.set_width(width);
        m.set_height(height);
        m.set_bitrate(bitrate);
        m.set_frame_rate(frame_rate);
        m.set_mime_type(mime_type);
        m.set_audio_channels(audio_channels);
        m.set_audio_sample_rate(audio_sample_rate);
        m
    }
}

impl VideoMetadata {
    /// Forgets everything (a new media opening).
    pub(crate) fn clear(&self) {
        self.set_title(None);
        self.set_duration(None);
        self.set_width(None);
        self.set_height(None);
        self.set_bitrate(None);
        self.set_frame_rate(None);
        self.set_mime_type(None);
        self.set_audio_channels(None);
        self.set_audio_sample_rate(None);
    }

    fn values(&self) -> MetadataValues {
        (
            self.title(),
            self.duration(),
            self.width(),
            self.height(),
            self.bitrate(),
            self.frame_rate().map(f32::to_bits),
            self.mime_type(),
            self.audio_channels(),
            self.audio_sample_rate(),
        )
    }
}

type MetadataValues = (
    Option<String>,
    Option<i64>,
    Option<i32>,
    Option<i32>,
    Option<i64>,
    Option<u32>,
    Option<String>,
    Option<i32>,
    Option<i32>,
);

impl PartialEq for VideoMetadata {
    /// Kotlin's `equals`: the same fields.
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.fields, &other.fields) || self.values() == other.values()
    }
}

impl fmt::Display for VideoMetadata {
    /// Kotlin's `toString`: `VideoMetadata(title=…, duration=…, …)`, `null` for what is unknown.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn or_null<T: fmt::Display>(v: Option<T>) -> String {
            v.map_or_else(|| "null".to_string(), |v| v.to_string())
        }
        write!(
            f,
            "VideoMetadata(title={}, duration={}, width={}, height={}, bitrate={}, frameRate={}, mimeType={}, \
             audioChannels={}, audioSampleRate={})",
            or_null(self.title()),
            or_null(self.duration()),
            or_null(self.width()),
            or_null(self.height()),
            or_null(self.bitrate()),
            or_null(self.frame_rate()),
            or_null(self.mime_type()),
            or_null(self.audio_channels()),
            or_null(self.audio_sample_rate()),
        )
    }
}

impl fmt::Debug for VideoMetadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
