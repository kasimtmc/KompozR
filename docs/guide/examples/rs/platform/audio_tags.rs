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
    Column(
        content = {
            Text(line.clone());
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
