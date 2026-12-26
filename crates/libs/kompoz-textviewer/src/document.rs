//! A text file read in pieces: never all of it in memory. Its rows are found once ([`TextDocument::index_more`], a
//! piece at a time, off the UI thread), a checkpoint kept every [`ROWS_PER_BLOCK`] rows (its byte offset and line);
//! a row is read with its block (its checkpoint to the next), the blocks read last kept ([`BLOCK_CACHE`]).
//!
//! A row is a line, or a piece of a long one: a line longer than [`MAX_ROW_BYTES`] goes on in the rows after it
//! (each a continuation, cut where a character starts), so that a minified file of one line of megabytes is shown,
//! and searched, a row at a time.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

/// A line's bytes a row holds at most: a longer line goes on in the rows after it.
pub const MAX_ROW_BYTES: usize = 4096;

/// Rows between two checkpoints: what is read at once to show one of them.
pub const ROWS_PER_BLOCK: usize = 64;

/// Blocks kept read (the last ones asked for): `BLOCK_CACHE * ROWS_PER_BLOCK` rows.
pub const BLOCK_CACHE: usize = 64;

/// The columns a tab stop is apart (tabs are shown as spaces to the next stop).
pub const TAB_WIDTH: usize = 4;

/// How much of the file one step of [`TextDocument::index_more`] reads by default.
pub const INDEX_STEP: usize = 4 << 20;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where a text's bytes come from: a file ([`TextDocument::open`]), bytes in memory ([`TextDocument::from_bytes`]), or
/// an app's own (a content URI's descriptor, a network range): read at any offset, from any thread.
///
/// Kotlin: `TextDocumentSource`
pub trait TextDocumentSource: Send + Sync {
    /// How many bytes it has.
    fn len(&self) -> u64;
    /// Whether it has none.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Its bytes from `offset` into `buf`: how many were read (fewer at its end; 0 past it).
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize>;
}

/// A file's bytes (its length as it was opened).
struct FileSource {
    file: Mutex<File>,
    len: u64,
}

impl TextDocumentSource for FileSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        if offset >= self.len {
            return Ok(0);
        }
        let want = buf.len().min((self.len - offset) as usize);
        let mut file = lock(&self.file);
        file.seek(SeekFrom::Start(offset))?;
        let mut read = 0;
        while read < want {
            match file.read(&mut buf[read..want])? {
                0 => break,
                n => read += n,
            }
        }
        Ok(read)
    }
}

/// Bytes in memory.
struct BytesSource(Arc<[u8]>);

impl TextDocumentSource for BytesSource {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        let start = (offset as usize).min(self.0.len());
        let n = buf.len().min(self.0.len() - start);
        buf[..n].copy_from_slice(&self.0[start..start + n]);
        Ok(n)
    }
}

/// A row of the text: a line, or a piece of a long one.
///
/// Kotlin: `TextRow`
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TextRow {
    /// Its text: its line end left out, tabs as spaces to the next stop, bytes that aren't UTF-8 as U+FFFD.
    pub text: String,
    /// Its line's number, from 1.
    pub line_number: u64,
    /// Whether it goes on a line the row before it started (a long line's piece after its first).
    pub is_continuation: bool,
    /// Whether its line ends with it (a long line's last piece; every other line's only one).
    pub ends_line: bool,
}

/// A checkpoint: where a block's first row starts.
#[derive(Clone, Copy, Debug)]
struct Checkpoint {
    offset: u64,
    /// Its row's line, from 0.
    line: u64,
    continuation: bool,
}

/// What indexing has found so far.
#[derive(Debug)]
struct Index {
    checkpoints: Vec<Checkpoint>,
    /// Rows found (each whole).
    rows: u64,
    /// Lines found (each whole: a line's rows all found).
    lines: u64,
    /// Where the next row starts.
    row_start: u64,
    /// Its bytes so far, its columns so far.
    row_bytes: usize,
    row_columns: usize,
    /// Whether it goes on a line.
    row_continuation: bool,
    /// Where reading stopped.
    position: u64,
    done: bool,
    /// The most columns a row has (tabs to their stops).
    max_columns: usize,
}

/// A text read in pieces (see the module's doc): its rows found off the UI thread, a row read with its block when it
/// is shown. Shared between threads (`Arc`).
///
/// Kotlin: `TextDocument`
pub struct TextDocument {
    source: Box<dyn TextDocumentSource>,
    name: String,
    index: Mutex<Index>,
    blocks: Mutex<VecDeque<(u64, Arc<Vec<TextRow>>)>>,
}

impl std::fmt::Debug for TextDocument {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextDocument").field("name", &self.name).field("len", &self.source.len()).finish()
    }
}

impl TextDocument {
    /// The file at `path` (its length as it is now; nothing read yet: [`index_more`](TextDocument::index_more)).
    pub fn open(path: impl AsRef<Path>) -> std::io::Result<TextDocument> {
        let path = path.as_ref();
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        if file.metadata()?.is_dir() {
            return Err(std::io::Error::other(format!("{} is a folder", path.display())));
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(TextDocument::from_source(Box::new(FileSource { file: Mutex::new(file), len }), name))
    }

    /// Bytes in memory, named `name` (what its language is told by).
    pub fn from_bytes(bytes: impl Into<Arc<[u8]>>, name: impl Into<String>) -> TextDocument {
        TextDocument::from_source(Box::new(BytesSource(bytes.into())), name.into())
    }

    /// An app's own source, named `name`.
    pub fn from_source(source: Box<dyn TextDocumentSource>, name: impl Into<String>) -> TextDocument {
        TextDocument {
            source,
            name: name.into(),
            index: Mutex::new(Index {
                checkpoints: vec![Checkpoint { offset: 0, line: 0, continuation: false }],
                rows: 0,
                lines: 0,
                row_start: 0,
                row_bytes: 0,
                row_columns: 0,
                row_continuation: false,
                position: 0,
                done: false,
                max_columns: 0,
            }),
            blocks: Mutex::new(VecDeque::new()),
        }
    }

    /// Its name (its file's).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// How many bytes it has.
    pub fn byte_len(&self) -> u64 {
        self.source.len()
    }

    /// The rows found so far (all of them once [`is_indexed`](TextDocument::is_indexed)).
    pub fn row_count(&self) -> u64 {
        lock(&self.index).rows
    }

    /// The lines found so far.
    pub fn line_count(&self) -> u64 {
        lock(&self.index).lines
    }

    /// The most columns a row found has (tabs to their stops): how wide its text is in a monospace font.
    pub fn max_columns(&self) -> usize {
        lock(&self.index).max_columns
    }

    /// Whether all of it was read for its rows.
    pub fn is_indexed(&self) -> bool {
        lock(&self.index).done
    }

    /// How much of it was read for its rows, 0 to 1.
    pub fn index_progress(&self) -> f32 {
        let len = self.source.len();
        if len == 0 {
            return 1.0;
        }
        (lock(&self.index).position as f64 / len as f64) as f32
    }

    /// Reads up to `budget` more bytes for its rows: whether it has more to read. Blocking (a file's reads): off
    /// the UI thread.
    pub fn index_more(&self, budget: usize) -> std::io::Result<bool> {
        let len = self.source.len();
        let mut buf = vec![0u8; budget.clamp(1, 1 << 20)];
        let mut left = budget.max(1);
        {
            // (the UTF-8 byte order mark at the start isn't the text's: its first row starts after it)
            let mut index = lock(&self.index);
            if index.position == 0 && !index.done {
                let mut head = [0u8; 3];
                if self.source.read_at(0, &mut head)? == 3 && head == *b"\xef\xbb\xbf" {
                    index.position = 3;
                    index.row_start = 3;
                    index.checkpoints[0].offset = 3;
                }
            }
        }
        loop {
            let position = {
                let index = lock(&self.index);
                if index.done {
                    return Ok(false);
                }
                index.position
            };
            if position >= len || left == 0 {
                break;
            }
            let want = buf.len().min(left);
            let n = self.source.read_at(position, &mut buf[..want])?;
            left -= want;
            if n == 0 {
                break;
            }
            let mut index = lock(&self.index);
            scan(&mut index, &buf[..n]);
        }
        let mut index = lock(&self.index);
        if index.position >= len {
            // (the last line, if it doesn't end with a line end)
            if index.row_bytes > 0 {
                let end = index.position;
                end_row(&mut index, end, true);
            }
            index.done = true;
        }
        Ok(!index.done)
    }

    /// Reads all of it for its rows (blocking).
    pub fn index_all(&self) -> std::io::Result<()> {
        while self.index_more(INDEX_STEP)? {}
        Ok(())
    }

    /// Row `row` (from 0) as found so far; none past the rows found or where it can't be read.
    pub fn row(&self, row: u64) -> Option<TextRow> {
        let block = self.block(row / ROWS_PER_BLOCK as u64)?;
        block.get((row % ROWS_PER_BLOCK as u64) as usize).cloned()
    }

    /// The rows `from` to `to` (excluded), as found so far.
    pub fn rows(&self, from: u64, to: u64) -> Vec<TextRow> {
        let mut out = Vec::new();
        let mut row = from;
        while row < to {
            let Some(block) = self.block(row / ROWS_PER_BLOCK as u64) else { break };
            let first = (row % ROWS_PER_BLOCK as u64) as usize;
            let take = (block.len().saturating_sub(first) as u64).min(to - row) as usize;
            if take == 0 {
                break;
            }
            out.extend(block[first..first + take].iter().cloned());
            row += take as u64;
        }
        out
    }

    /// The text of rows `from` to `to` (excluded): a continuation joined to the row before it, lines ended by `\n`
    /// (what a copy of them gives).
    pub fn text(&self, from: u64, to: u64) -> String {
        let mut out = String::new();
        for r in self.rows(from, to) {
            out.push_str(&r.text);
            if r.ends_line {
                out.push('\n');
            }
        }
        out
    }

    /// The row a line (from 1) starts at, as found so far: the last row for a line past them.
    pub fn row_of_line(&self, line_number: u64) -> u64 {
        let line = line_number.max(1) - 1;
        let (block, rows) = {
            let index = lock(&self.index);
            let i = index.checkpoints.partition_point(|c| c.line < line || (c.line == line && !c.continuation));
            (i.saturating_sub(1) as u64, index.rows)
        };
        let mut b = block;
        loop {
            let Some(rows_of) = self.block(b) else { return rows.saturating_sub(1) };
            for (i, r) in rows_of.iter().enumerate() {
                if r.line_number > line && !r.is_continuation {
                    return b * ROWS_PER_BLOCK as u64 + i as u64;
                }
            }
            if rows_of.len() < ROWS_PER_BLOCK {
                return rows.saturating_sub(1);
            }
            b += 1;
        }
    }

    /// Block `block`'s rows (read, or kept from before); none past those found.
    fn block(&self, block: u64) -> Option<Arc<Vec<TextRow>>> {
        {
            let mut blocks = lock(&self.blocks);
            if let Some(i) = blocks.iter().position(|(b, _)| *b == block) {
                let entry = blocks.remove(i)?;
                let rows = entry.1.clone();
                blocks.push_front(entry);
                return Some(rows);
            }
        }
        let (start, end, rows, last_ends_line, complete) = {
            let index = lock(&self.index);
            let start = *index.checkpoints.get(block as usize)?;
            let first_row = block * ROWS_PER_BLOCK as u64;
            if first_row >= index.rows {
                return None;
            }
            match index.checkpoints.get(block as usize + 1) {
                Some(next) => (start, next.offset, ROWS_PER_BLOCK, !next.continuation, true),
                None => {
                    (start, index.row_start, (index.rows - first_row) as usize, !index.row_continuation, index.done)
                }
            }
        };
        let mut bytes = vec![0u8; (end - start.offset) as usize];
        let n = self.source.read_at(start.offset, &mut bytes).ok()?;
        bytes.truncate(n);
        let decoded = Arc::new(split_rows(&bytes, start, rows, last_ends_line));
        // (a block still growing as indexing goes on isn't kept)
        if complete || decoded.len() == ROWS_PER_BLOCK {
            let mut blocks = lock(&self.blocks);
            blocks.push_front((block, decoded.clone()));
            blocks.truncate(BLOCK_CACHE);
        }
        Some(decoded)
    }
}

/// Whether a byte starts a character (isn't a UTF-8 continuation byte).
fn starts_char(b: u8) -> bool {
    b & 0xc0 != 0x80
}

/// Indexing reads `bytes`, the next of the text.
fn scan(index: &mut Index, bytes: &[u8]) {
    let base = index.position;
    for (i, &b) in bytes.iter().enumerate() {
        let at = base + i as u64;
        if b == b'\n' {
            end_row(index, at + 1, true);
            continue;
        }
        if index.row_bytes >= MAX_ROW_BYTES && starts_char(b) {
            end_row(index, at, false);
        }
        index.row_bytes += 1;
        if starts_char(b) && b != b'\r' {
            index.row_columns =
                if b == b'\t' { (index.row_columns / TAB_WIDTH + 1) * TAB_WIDTH } else { index.row_columns + 1 };
        }
    }
    index.position = base + bytes.len() as u64;
}

/// A row ends where the next starts (`next`), ending its line or not.
fn end_row(index: &mut Index, next: u64, ends_line: bool) {
    index.max_columns = index.max_columns.max(index.row_columns);
    index.rows += 1;
    if ends_line {
        index.lines += 1;
    }
    index.row_start = next;
    index.row_bytes = 0;
    index.row_columns = 0;
    index.row_continuation = !ends_line;
    if index.rows.is_multiple_of(ROWS_PER_BLOCK as u64) {
        let (offset, line, continuation) = (next, index.lines, index.row_continuation);
        index.checkpoints.push(Checkpoint { offset, line, continuation });
    }
}

/// A block's bytes as its rows (as indexing cut them): at most `rows` of them, the last one ending its line or not
/// (cut at [`MAX_ROW_BYTES`]) as `last_ends_line` says.
fn split_rows(bytes: &[u8], start: Checkpoint, rows: usize, last_ends_line: bool) -> Vec<TextRow> {
    let mut out = Vec::with_capacity(rows);
    let (mut line, mut continuation) = (start.line, start.continuation);
    let mut add = |piece: &[u8], ends: bool| {
        let piece = if ends { piece.strip_suffix(b"\r").unwrap_or(piece) } else { piece };
        out.push(TextRow {
            text: expand_tabs(&String::from_utf8_lossy(piece)),
            line_number: line + 1,
            is_continuation: continuation,
            ends_line: ends,
        });
        if ends {
            line += 1;
        }
        continuation = !ends;
    };
    let (mut from, mut i, mut count) = (0, 0, 0);
    while i < bytes.len() && count < rows {
        let b = bytes[i];
        if b == b'\n' {
            add(&bytes[from..i], true);
            count += 1;
            i += 1;
            from = i;
            continue;
        }
        if i - from >= MAX_ROW_BYTES && starts_char(b) {
            add(&bytes[from..i], false);
            count += 1;
            from = i;
            if count == rows {
                break;
            }
        }
        i += 1;
    }
    if count < rows && from < bytes.len() {
        add(&bytes[from..], last_ends_line);
    }
    out
}

/// Tabs as spaces to the next stop.
pub(crate) fn expand_tabs(text: &str) -> String {
    if !text.contains('\t') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut column = 0;
    for c in text.chars() {
        if c == '\t' {
            let next = (column / TAB_WIDTH + 1) * TAB_WIDTH;
            out.extend(std::iter::repeat_n(' ', next - column));
            column = next;
        } else {
            out.push(c);
            column += 1;
        }
    }
    out
}

/// A match of a search: its row, its bytes in the row's text.
///
/// Kotlin: `TextMatch`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TextMatch {
    /// Its row, from 0.
    pub row: u64,
    /// Where it starts in the row's text (a byte offset, as an `AnnotatedString`'s).
    pub start: usize,
    /// Where it ends.
    pub end: usize,
}

/// Where `query` is in `text`: each match's byte range, none overlapping; `ignore_case` compares the characters'
/// lowercase forms.
pub fn find_in_row(text: &str, query: &str, ignore_case: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    if !ignore_case {
        let mut from = 0;
        while let Some(i) = text[from..].find(query) {
            out.push((from + i, from + i + query.len()));
            from += i + query.len();
        }
        return out;
    }
    let q: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        // (each character's lowercase form against the query's, in order)
        let mut k = 0;
        let mut j = i;
        while j < chars.len() && k < q.len() {
            let mut ok = true;
            for l in chars[j].1.to_lowercase() {
                if k < q.len() && q[k] == l {
                    k += 1;
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
            j += 1;
        }
        if k == q.len() {
            let end = chars.get(j).map_or(text.len(), |c| c.0);
            out.push((chars[i].0, end));
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// The matches of `query` in rows `from` to `to` (excluded) as found so far, at most `limit` (a search goes a piece
/// at a time: `to` the piece's end).
pub fn search_rows(
    document: &TextDocument,
    query: &str,
    ignore_case: bool,
    from: u64,
    to: u64,
    limit: usize,
) -> Vec<TextMatch> {
    let mut out = Vec::new();
    let mut row = from;
    while row < to && out.len() < limit {
        let end = (row + ROWS_PER_BLOCK as u64).min(to);
        for (k, r) in document.rows(row, end).iter().enumerate() {
            for (start, end) in find_in_row(&r.text, query, ignore_case) {
                out.push(TextMatch { row: row + k as u64, start, end });
                if out.len() >= limit {
                    return out;
                }
            }
        }
        row = end;
    }
    out
}
