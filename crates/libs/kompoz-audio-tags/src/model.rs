//! The tags as the API has them, whatever the format: the common fields by [`TagKey`], pictures, ReplayGain, the
//! raw tags; and what a save writes ([`Edits`]: what differs from what was read).

use std::collections::BTreeMap;

/// A common field of a music file's tags, as each format names it (Vorbis comments' `TITLE`, ID3v2's `TIT2`, MP4's
/// `©nam`, APEv2's `Title`, RIFF INFO's `INAM`).
///
/// Kotlin: `TagKey`
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TagKey {
    Title,
    Artist,
    Album,
    AlbumArtist,
    /// The track's number on its disc (its first number: `3` of `3/12`). A number 0 means none: it is read as
    /// none and never written (the same for the other three numbers).
    TrackNumber,
    /// How many tracks the disc has (`12` of `3/12`).
    TrackTotal,
    DiscNumber,
    DiscTotal,
    /// The release's date as written: a year (`1987`) or an ISO 8601 date (`1987-06-15`).
    Date,
    Genre,
    Comment,
    Composer,
    /// ReplayGain's track gain, in dB as written (`-6.48 dB`).
    ReplayGainTrackGain,
    /// ReplayGain's track peak, a sample's largest amplitude (`0.988547`, 1 full scale).
    ReplayGainTrackPeak,
    ReplayGainAlbumGain,
    ReplayGainAlbumPeak,
}

impl TagKey {
    /// Every key, in order.
    pub const ALL: [TagKey; 16] = [
        TagKey::Title,
        TagKey::Artist,
        TagKey::Album,
        TagKey::AlbumArtist,
        TagKey::TrackNumber,
        TagKey::TrackTotal,
        TagKey::DiscNumber,
        TagKey::DiscTotal,
        TagKey::Date,
        TagKey::Genre,
        TagKey::Comment,
        TagKey::Composer,
        TagKey::ReplayGainTrackGain,
        TagKey::ReplayGainTrackPeak,
        TagKey::ReplayGainAlbumGain,
        TagKey::ReplayGainAlbumPeak,
    ];

    /// Its Vorbis comment's field name (FLAC, Ogg Vorbis and Opus; APEv2's and the freeform MP4 atoms' ReplayGain
    /// names are these too).
    pub fn vorbis_name(self) -> &'static str {
        match self {
            TagKey::Title => "TITLE",
            TagKey::Artist => "ARTIST",
            TagKey::Album => "ALBUM",
            TagKey::AlbumArtist => "ALBUMARTIST",
            TagKey::TrackNumber => "TRACKNUMBER",
            TagKey::TrackTotal => "TRACKTOTAL",
            TagKey::DiscNumber => "DISCNUMBER",
            TagKey::DiscTotal => "DISCTOTAL",
            TagKey::Date => "DATE",
            TagKey::Genre => "GENRE",
            TagKey::Comment => "COMMENT",
            TagKey::Composer => "COMPOSER",
            TagKey::ReplayGainTrackGain => "REPLAYGAIN_TRACK_GAIN",
            TagKey::ReplayGainTrackPeak => "REPLAYGAIN_TRACK_PEAK",
            TagKey::ReplayGainAlbumGain => "REPLAYGAIN_ALBUM_GAIN",
            TagKey::ReplayGainAlbumPeak => "REPLAYGAIN_ALBUM_PEAK",
        }
    }

    /// Whether it is one of the four numbers (track and disc, number and total), whose 0 means none.
    pub(crate) fn is_number(self) -> bool {
        matches!(self, TagKey::TrackNumber | TagKey::TrackTotal | TagKey::DiscNumber | TagKey::DiscTotal)
    }

    pub(crate) fn is_replay_gain(self) -> bool {
        matches!(
            self,
            TagKey::ReplayGainTrackGain
                | TagKey::ReplayGainTrackPeak
                | TagKey::ReplayGainAlbumGain
                | TagKey::ReplayGainAlbumPeak
        )
    }
}

/// What a picture embedded in the tags shows (ID3v2's `APIC` and FLAC's `PICTURE` types, 0–20).
///
/// Kotlin: `PictureType`
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PictureType {
    Other,
    /// A 32×32 PNG file icon.
    FileIcon,
    OtherFileIcon,
    FrontCover,
    BackCover,
    LeafletPage,
    /// The medium itself (the CD's label side).
    Media,
    LeadArtist,
    Artist,
    Conductor,
    Band,
    Composer,
    Lyricist,
    RecordingLocation,
    DuringRecording,
    DuringPerformance,
    MovieScreenCapture,
    BrightColouredFish,
    Illustration,
    BandLogo,
    PublisherLogo,
}

impl PictureType {
    const ALL: [PictureType; 21] = [
        PictureType::Other,
        PictureType::FileIcon,
        PictureType::OtherFileIcon,
        PictureType::FrontCover,
        PictureType::BackCover,
        PictureType::LeafletPage,
        PictureType::Media,
        PictureType::LeadArtist,
        PictureType::Artist,
        PictureType::Conductor,
        PictureType::Band,
        PictureType::Composer,
        PictureType::Lyricist,
        PictureType::RecordingLocation,
        PictureType::DuringRecording,
        PictureType::DuringPerformance,
        PictureType::MovieScreenCapture,
        PictureType::BrightColouredFish,
        PictureType::Illustration,
        PictureType::BandLogo,
        PictureType::PublisherLogo,
    ];

    /// The type of its number in ID3v2 and FLAC (`3`: the front cover); [`Other`](PictureType::Other) for a number
    /// past 20.
    pub fn from_code(code: u32) -> PictureType {
        usize::try_from(code).ok().and_then(|i| PictureType::ALL.get(i)).copied().unwrap_or(PictureType::Other)
    }

    /// Its number in ID3v2 and FLAC.
    pub fn code(self) -> u32 {
        self as u32
    }

    /// Its APEv2 item key (`Cover Art (Front)`).
    pub(crate) fn ape_key(self) -> &'static str {
        match self {
            PictureType::Other => "Cover Art (Other)",
            PictureType::FileIcon => "Cover Art (Png Icon)",
            PictureType::OtherFileIcon => "Cover Art (Icon)",
            PictureType::FrontCover => "Cover Art (Front)",
            PictureType::BackCover => "Cover Art (Back)",
            PictureType::LeafletPage => "Cover Art (Leaflet)",
            PictureType::Media => "Cover Art (Media)",
            PictureType::LeadArtist => "Cover Art (Lead Artist)",
            PictureType::Artist => "Cover Art (Artist)",
            PictureType::Conductor => "Cover Art (Conductor)",
            PictureType::Band => "Cover Art (Band)",
            PictureType::Composer => "Cover Art (Composer)",
            PictureType::Lyricist => "Cover Art (Lyricist)",
            PictureType::RecordingLocation => "Cover Art (Recording Location)",
            PictureType::DuringRecording => "Cover Art (During Recording)",
            PictureType::DuringPerformance => "Cover Art (During Performance)",
            PictureType::MovieScreenCapture => "Cover Art (Video Capture)",
            PictureType::BrightColouredFish => "Cover Art (Fish)",
            PictureType::Illustration => "Cover Art (Illustration)",
            PictureType::BandLogo => "Cover Art (Band Logotype)",
            PictureType::PublisherLogo => "Cover Art (Publisher Logotype)",
        }
    }

    /// The type an APEv2 item key names (`Cover Art (Front)`), whatever its case; none for another key.
    pub(crate) fn from_ape_key(key: &str) -> Option<PictureType> {
        PictureType::ALL.into_iter().find(|t| t.ape_key().eq_ignore_ascii_case(key))
    }
}

/// A picture embedded in the tags: a cover, an artist's photo.
///
/// Kotlin: `Picture`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// What it shows.
    pub picture_type: PictureType,
    /// Its MIME type (`image/jpeg`, `image/png`); empty where the file doesn't say and its bytes aren't a known
    /// picture.
    pub mime_type: String,
    /// Its description (empty for none).
    pub description: String,
    /// Its file's bytes (a JPEG's, a PNG's).
    pub data: Vec<u8>,
}

impl Picture {
    /// A picture of `data`, its MIME type read from its bytes where `mime_type` is empty (JPEG, PNG, GIF, BMP,
    /// WebP, TIFF).
    ///
    /// Kotlin: `Picture(pictureType: PictureType, mimeType: String, description: String, data: ByteArray)`
    pub fn new(picture_type: PictureType, mime_type: &str, description: &str, data: Vec<u8>) -> Picture {
        let mime_type = if mime_type.is_empty() {
            crate::text::picture_mime(&data).unwrap_or_default().to_string()
        } else {
            mime_type.to_string()
        };
        Picture { picture_type, mime_type, description: description.to_string(), data }
    }

    /// A front cover of `data` (its MIME type read from its bytes).
    pub fn front_cover(data: Vec<u8>) -> Picture {
        Picture::new(PictureType::FrontCover, "", "", data)
    }
}

/// ReplayGain's values (track and album gain in dB, their peaks, 1.0 full scale); none for one the file hasn't.
///
/// Kotlin: `ReplayGain`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReplayGain {
    pub track_gain: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain: Option<f32>,
    pub album_peak: Option<f32>,
}

impl ReplayGain {
    /// No values.
    pub fn new() -> ReplayGain {
        ReplayGain::default()
    }
}

/// The audio format of a file whose tags were read.
///
/// Kotlin: `AudioFormat`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioFormat {
    /// FLAC: Vorbis comments and PICTURE blocks.
    Flac,
    /// MPEG audio (MP3, and AAC in ADTS): ID3v2 at its start, APEv2 and ID3v1 at its end.
    Mp3,
    /// MP4 (M4A, M4B: AAC, ALAC): iTunes' `moov/udta/meta/ilst` atoms.
    Mp4,
    /// Ogg Vorbis: its comment header.
    OggVorbis,
    /// Ogg Opus: its `OpusTags` header.
    OggOpus,
    /// WAV (RIFF WAVE): an `id3 ` chunk, a `LIST` `INFO` chunk.
    Wav,
    /// AIFF and AIFF-C: an `ID3 ` chunk, its `NAME`, `AUTH`, `ANNO` and `(c) ` chunks.
    Aiff,
    /// (stage 21) WavPack (`.wv`): APEv2 at its end (an ID3v1 after it).
    WavPack,
    /// (stage 21) Monkey's Audio (`.ape`): APEv2 at its end (an ID3v1 after it; an ID3v2 before it, read).
    MonkeysAudio,
    /// (stage 21) DSF: an ID3v2 tag at its end.
    Dsf,
    /// (stage 21) DSDIFF (`.dff`): an `ID3 ` chunk; its `DIIN` chunk's title and artist, read.
    Dff,
    /// (stage 21) Apple's Core Audio Format (`.caf`): its `info` chunk, read (not written).
    Caf,
}

/// The kind of tag a raw tag is in.
///
/// Kotlin: `TagFormat`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TagFormat {
    /// An ID3v2 frame (its key the frame's id: `TIT2`; a `TXXX` frame's `TXXX:` and its description; a `COMM`
    /// frame's `COMM:` and its description).
    Id3v2,
    /// An ID3v1 field (`title`, `artist`, `album`, `year`, `comment`, `track`, `genre`).
    Id3v1,
    /// An APEv2 item (its key as written).
    Ape,
    /// A Vorbis comment (its field name as written).
    VorbisComment,
    /// An MP4 `ilst` item (its atom's type: `©nam`; a freeform one's `----:` mean `:` name).
    Mp4,
    /// A RIFF `LIST` `INFO` chunk's field (`INAM`).
    RiffInfo,
    /// An AIFF text chunk (`NAME`, `AUTH`, `ANNO`, `(c) `).
    AiffText,
    /// (stage 21) A CAF `info` chunk's string (its key as written: `title`, `track number`).
    CafInfo,
}

/// A tag as the file has it: its kind, key, values as text (none for a binary one) and bytes (a frame's, an
/// atom's or an item's body as stored: kept byte for byte by a save unless its field is changed).
///
/// Kotlin: `RawTag`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawTag {
    pub format: TagFormat,
    pub key: String,
    pub values: Vec<String>,
    pub data: Vec<u8>,
}

/// What a save did to the file.
///
/// Kotlin: `SaveOutcome`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveOutcome {
    /// Nothing differed from what the file has: nothing was written.
    Unchanged,
    /// The tags were written over the old ones within the file's padding (FLAC's PADDING, ID3v2's padding, MP4's
    /// `free` atoms, an Ogg comment header's padding): the file's length and its audio's place unchanged, only
    /// metadata bytes written.
    InPlace,
    /// The tags were written where no audio is (after the audio: APEv2 and ID3v1, a WAV or AIFF chunk after the
    /// audio or moved there, an MP4 `moov` after its media data or a new one appended), the file's length changed,
    /// its audio's bytes not written.
    Resized,
    /// A new file was written beside the old one (its folder's), synced, and renamed over it: a save over a path
    /// that had to move the audio.
    Replaced,
    /// The audio was moved within the file to make room (a save over an open file or a descriptor, where nothing
    /// can be renamed): see [`AudioTags::save_to`](crate::AudioTags::save_to) for what an interruption leaves.
    Shifted,
}

/// What a save changes: the fields whose values differ from what was read, the pictures if they differ, the raw
/// tags set or removed.
#[derive(Clone, Debug, Default)]
pub(crate) struct Edits {
    pub(crate) fields: BTreeMap<TagKey, Vec<String>>,
    pub(crate) pictures: Option<Vec<Picture>>,
    /// (in the order they were made: a key's last one counts)
    pub(crate) raw: Vec<(String, Vec<String>)>,
}

impl Edits {
    pub(crate) fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.pictures.is_none() && self.raw.is_empty()
    }

    /// The new values of the field, if it is changed (empty: removed).
    pub(crate) fn field(&self, key: TagKey) -> Option<&[String]> {
        self.fields.get(&key).map(Vec::as_slice)
    }

    /// The raw keys set or removed, each once with its last values (in the order first set).
    pub(crate) fn raw_last(&self) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for (k, v) in &self.raw {
            if let Some(e) = out.iter_mut().find(|(x, _)| x == k) {
                e.1 = v.clone();
            } else {
                out.push((k.clone(), v.clone()));
            }
        }
        out
    }
}

/// The fields' values a format's reader found: each key's values in order.
pub(crate) type Fields = BTreeMap<TagKey, Vec<String>>;

/// Adds a value to a key's, unless empty (or, for a number, 0: see [`no_number`]).
pub(crate) fn add(fields: &mut Fields, key: TagKey, value: impl Into<String>) {
    let v: String = value.into();
    let v = v.trim_end_matches('\0').to_string();
    if !v.is_empty() && !(key.is_number() && no_number(&v)) {
        fields.entry(key).or_default().push(v);
    }
}

/// Whether a track or disc number's (or total's) value says no number: empty, or a number 0 (`0`, `00`, `0/12`'s
/// `0`: the "unknown number" taggers write beside a total). Read as none, never written.
pub(crate) fn no_number(value: &str) -> bool {
    value.trim().is_empty() || number(value) == Some(0)
}

/// A "3/12" pair's numbers (either may be missing, or not a number: kept as text).
pub(crate) fn split_pair(value: &str) -> (Option<String>, Option<String>) {
    let (a, b) = match value.split_once('/') {
        Some((a, b)) => (a.trim(), Some(b.trim())),
        None => (value.trim(), None),
    };
    let a = (!a.is_empty()).then(|| a.to_string());
    let b = b.filter(|b| !b.is_empty()).map(str::to_string);
    (a, b)
}

/// Adds a "3/12" value as a number and a total (`0/12`, `/12`: a total alone; `3/0`: a number alone).
pub(crate) fn add_pair(fields: &mut Fields, number: TagKey, total: TagKey, value: &str) {
    let (a, b) = split_pair(value);
    if let Some(a) = a {
        add(fields, number, a);
    }
    if let Some(b) = b
        && !fields.contains_key(&total)
    {
        add(fields, total, b);
    }
}

/// The values a pair of number and total keys has after the edits: (number, total), each its edited value or
/// what the format has now (`current`).
pub(crate) fn pair_after(
    edits: &Edits,
    current: &Fields,
    number: TagKey,
    total: TagKey,
) -> (Option<String>, Option<String>) {
    let pick = |k: TagKey| match edits.field(k) {
        Some(v) => v.first().cloned(),
        None => current.get(&k).and_then(|v| v.first().cloned()),
    };
    (pick(number), pick(total))
}

/// A pair as the `number[/total]` text ID3v2's `TRCK`/`TPOS` and APEv2's `Track`/`Disc` hold: `3/12`, `3`; none
/// without a number (a total alone can't be said in it: the caller writes it as its own field).
pub(crate) fn join_pair(number: Option<&str>, total: Option<&str>) -> Option<String> {
    match (number, total) {
        (None, _) => None,
        (Some(n), None) => Some(n.to_string()),
        (Some(n), Some(t)) => Some(format!("{n}/{t}")),
    }
}

/// The names a total has as a field of its own, where the format's `number[/total]` field has no number (ID3v2's
/// `TXXX`, APEv2's items: named as the Vorbis comments, as other taggers name those free-form fields), the one
/// written first.
pub(crate) fn total_names(total: TagKey) -> [&'static str; 2] {
    if total == TagKey::DiscTotal { ["DISCTOTAL", "TOTALDISCS"] } else { ["TRACKTOTAL", "TOTALTRACKS"] }
}

/// A number field's value read leniently: its leading digits (`03`, `3 `); none for no number.
pub(crate) fn number(value: &str) -> Option<u32> {
    let digits: String = value.trim().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// A gain as ReplayGain writes it: `-6.48 dB`.
pub(crate) fn format_gain(db: f32) -> String {
    format!("{db:+.2} dB")
}

/// A peak as ReplayGain writes it: `0.988547`.
pub(crate) fn format_peak(peak: f32) -> String {
    format!("{peak:.6}")
}

/// A gain's dB read leniently (`-6.48 dB`, `+1.2`, `-6,48 dB`).
pub(crate) fn parse_gain(value: &str) -> Option<f32> {
    let v = value.trim();
    let v = v.strip_suffix("dB").or_else(|| v.strip_suffix("db")).or_else(|| v.strip_suffix("DB")).unwrap_or(v);
    v.trim().replace(',', ".").parse::<f32>().ok().filter(|g| g.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_split_and_join() {
        assert_eq!(split_pair("3/12"), (Some("3".into()), Some("12".into())));
        assert_eq!(split_pair("3"), (Some("3".into()), None));
        assert_eq!(split_pair("/12"), (None, Some("12".into())));
        assert_eq!(join_pair(Some("3"), Some("12")).unwrap(), "3/12");
        assert_eq!(join_pair(Some("3"), None).unwrap(), "3");
        assert_eq!(join_pair(None, Some("12")), None, "a total alone isn't written as `0/12`");
        assert_eq!(join_pair(None, None), None);
    }

    #[test]
    fn a_number_0_is_no_number() {
        let mut f = Fields::new();
        add_pair(&mut f, TagKey::DiscNumber, TagKey::DiscTotal, "0/2");
        assert_eq!(f.get(&TagKey::DiscNumber), None);
        assert_eq!(f[&TagKey::DiscTotal], vec!["2"]);
        let mut f = Fields::new();
        add_pair(&mut f, TagKey::TrackNumber, TagKey::TrackTotal, "3/0");
        assert_eq!(f[&TagKey::TrackNumber], vec!["3"]);
        assert_eq!(f.get(&TagKey::TrackTotal), None);
        add(&mut f, TagKey::TrackTotal, "00");
        add(&mut f, TagKey::DiscNumber, " ");
        assert_eq!(f.len(), 1);
        // (a 0 elsewhere is text like any other)
        add(&mut f, TagKey::Title, "0");
        assert_eq!(f[&TagKey::Title], vec!["0"]);
        assert!(no_number("0") && no_number(" 00 ") && no_number(""));
        assert!(!no_number("1") && !no_number("A1"));
    }

    #[test]
    fn gains_read_leniently() {
        assert_eq!(parse_gain("-6.48 dB"), Some(-6.48));
        assert_eq!(parse_gain("+1,5 dB"), Some(1.5));
        assert_eq!(parse_gain("loud"), None);
        assert_eq!(format_gain(-6.481), "-6.48 dB");
        assert_eq!(format_gain(1.2), "+1.20 dB");
        assert_eq!(number(" 03 "), Some(3));
    }

    #[test]
    fn picture_types_have_their_codes() {
        for (i, t) in PictureType::ALL.iter().enumerate() {
            assert_eq!(t.code() as usize, i);
            assert_eq!(PictureType::from_code(i as u32), *t);
            assert_eq!(PictureType::from_ape_key(&t.ape_key().to_uppercase()), Some(*t));
        }
        assert_eq!(PictureType::from_code(99), PictureType::Other);
    }
}
