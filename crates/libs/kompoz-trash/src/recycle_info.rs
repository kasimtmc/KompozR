//! (stage 21) What the Recycle Bin keeps of an item: beside its file `$R<id>.<ext>` (what was deleted, renamed),
//! `$I<id>.<ext>` says where it was, its size and when it was deleted — the version 1 layout of Windows Vista to 8.1
//! (the path in 260 UTF-16 units) and the version 2 of Windows 10 and later (the path's length, then the path). Plain
//! Rust, tested on every host.

/// What an `$I` file says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RecycleInfo {
    /// Where it was: its whole path, as Windows writes it (`C:\Users\me\a.txt`).
    pub original: String,
    /// Its size in bytes (a folder's, of all it held).
    pub size: u64,
    /// When it was deleted, milliseconds since 1970 (UTC).
    pub deleted_at: i64,
}

impl RecycleInfo {
    /// Its name as it was: its path's last part.
    pub fn name(&self) -> &str {
        self.original.rsplit(['\\', '/']).next().unwrap_or(&self.original)
    }
}

/// A FILETIME (100 ns since 1601) as milliseconds since 1970.
pub fn millis_of_filetime(filetime: u64) -> i64 {
    (filetime / 10_000) as i64 - 11_644_473_600_000
}

/// An `$I` file's bytes read; none where they are neither layout.
pub fn parse(bytes: &[u8]) -> Option<RecycleInfo> {
    let u64_at = |at: usize| bytes.get(at..at + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or_default()));
    let version = u64_at(0)?;
    let size = u64_at(8)?;
    let deleted_at = millis_of_filetime(u64_at(16)?);
    let units: &[u8] = match version {
        1 => bytes.get(24..24 + 520)?,
        2 => {
            let len = u32::from_le_bytes(bytes.get(24..28)?.try_into().ok()?) as usize;
            bytes.get(28..28 + len.checked_mul(2)?)?
        }
        _ => return None,
    };
    let units: Vec<u16> = units.as_chunks::<2>().0.iter().map(|&p| u16::from_le_bytes(p)).collect();
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    let original = String::from_utf16(&units[..end]).ok()?;
    (!original.is_empty()).then_some(RecycleInfo { original, size, deleted_at })
}

/// The `$I` file's name of an item's `$R` file (`$RAB12CD.txt` → `$IAB12CD.txt`); none for another name.
pub fn info_name_of(recycled: &str) -> Option<String> {
    recycled.strip_prefix("$R").map(|rest| format!("$I{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(version: u64, path: &str, size: u64, filetime: u64) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&version.to_le_bytes());
        b.extend_from_slice(&size.to_le_bytes());
        b.extend_from_slice(&filetime.to_le_bytes());
        let mut units: Vec<u16> = path.encode_utf16().collect();
        if version == 2 {
            units.push(0);
            b.extend_from_slice(&(units.len() as u32).to_le_bytes());
        } else {
            units.resize(260, 0);
        }
        b.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        b
    }

    #[test]
    fn the_recycle_bins_info_says_where_what_and_when() {
        // 2026-12-26 14:32:05 UTC as a FILETIME.
        let filetime = (1_798_295_525_000u64 + 11_644_473_600_000) * 10_000;
        for version in [1, 2] {
            let parsed = parse(&info(version, "C:\\Users\\kasım\\Belgeler\\not defteri.txt", 1234, filetime)).unwrap();
            assert_eq!(parsed.original, "C:\\Users\\kasım\\Belgeler\\not defteri.txt");
            assert_eq!((parsed.size, parsed.deleted_at), (1234, 1_798_295_525_000));
            assert_eq!(parsed.name(), "not defteri.txt");
        }
        assert_eq!(parse(&info(3, "C:\\a", 1, filetime)), None);
        assert_eq!(parse(&info(2, "C:\\a", 1, filetime)[..30]), None, "cut short");
        assert_eq!(parse(&[0; 10]), None);
        assert_eq!(info_name_of("$RAB12CD.txt").as_deref(), Some("$IAB12CD.txt"));
        assert_eq!(info_name_of("desktop.ini"), None);
    }
}
