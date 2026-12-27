use kompoz::audio_tags::Picture;
use kompoz::prelude::*;

// A music player's line of a track: its title and artist from the file's tags, and its length.
pub fn track_line(path: &str) -> String {
    let tags = match AudioTags::read(path) {
        Ok(tags) => tags,
        Err(e) => return format!("Can't read it: {e}"),
    };
    let title = tags.title().unwrap_or_else(|| "Untitled".into());
    let artist = tags.artist().unwrap_or_else(|| "Unknown artist".into());
    format!("{title} — {artist} ({} ms)", tags.duration_ms().unwrap_or(0))
}

// What a player shows of the audio, read from its headers (nothing decoded): "Wav · 44.1 kHz · 16-bit · 1411 kbps".
pub fn quality_line(path: &str) -> String {
    let Ok(tags) = AudioTags::read(path) else { return String::new() };
    let mut line = format!("{:?}", tags.format());
    if let Some(rate) = tags.sample_rate() {
        line += &format!(" · {}.{} kHz", rate / 1000, rate % 1000 / 100);
    }
    if let Some(bits) = tags.bits_per_sample() {
        line += &format!(" · {bits}-bit");
    }
    if let Some(bitrate) = tags.bitrate() {
        line += &format!(" · {} kbps", (bitrate + 500) / 1000);
    }
    line
}

// Its title changed and a front cover set: only those written, every other tag and the audio as they were.
pub fn retag(path: &str, title: &str, cover: Vec<u8>) -> Result<SaveOutcome, TagError> {
    let mut tags = AudioTags::read(path)?;
    tags.set_title(Some(title.to_string()));
    tags.set_picture(Picture::front_cover(cover));
    tags.save(path)
}

#[kompozable]
pub fn TrackRow(path: String, cover: Vec<u8>) {
    let mut line = remember_keyed(path.clone(), mutable_state_of(track_line(&path)));
    let quality = remember_keyed(path.clone(), quality_line(&path));
    Column(
        content = {
            Text(line.clone());
            Text(quality.clone());
            Button(
                on_click = {
                    retag(&path, "Yeni başlık", cover.clone()).expect("saved");
                    line = track_line(&path);
                },
                content = { Text("Retitle") },
            );
        },
    );
}
