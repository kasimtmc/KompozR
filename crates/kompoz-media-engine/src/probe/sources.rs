//! Where a probed media's bytes come from: a file, an http(s) URL read by ranges through the platform's client, or
//! the parts a page fetched.

use super::input::Budget;
use super::{ProbeOutcome, probe_source};
use crate::http::{MediaHttp, media_http};
use kompoz_graphics::video::container::{ByteSource, Bytes, local_path};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The size of the ranges a URL is read in.
const BLOCK: u64 = 256 * 1024;
/// The most requests a probe makes.
const REQUESTS: u32 = 48;
/// How much of a body is read from a server that gives no ranges.
const HEAD: u64 = 4 << 20;

/// Looks into the file or http(s) URL `uri` (off the UI thread: it blocks); what is neither is
/// [`ProbeOutcome::Unknown`] here.
pub fn probe_uri(uri: &str, headers: &BTreeMap<String, String>) -> ProbeOutcome {
    let lower = uri.get(..8).unwrap_or(uri).to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return match media_http() {
            Some(client) => probe_http(client, uri, headers),
            None => ProbeOutcome::Unknown,
        };
    }
    if ["data:", "blob:"].iter().any(|s| lower.starts_with(s)) {
        return ProbeOutcome::Unknown;
    }
    let Some(path) = local_path(uri) else { return ProbeOutcome::Unknown };
    // (a pipe or a device would block, or never end)
    if !path.is_file() {
        return ProbeOutcome::Unreadable;
    }
    match std::fs::File::open(&path) {
        Ok(mut file) => match probe_source(&mut file, Budget::LOCAL) {
            // (stage 19) What KompozR's own demuxer reads: Ogg, FLAC, MP3, WAV, IVF.
            ProbeOutcome::Unknown => demuxed(file).unwrap_or(ProbeOutcome::Unknown),
            found => found,
        },
        Err(_) => ProbeOutcome::Unreadable,
    }
}

/// (stage 19) A file as KompozR's own demuxer reads it (its players' containers: Ogg, FLAC, MP3, WAV, IVF too).
fn demuxed(file: std::fs::File) -> Option<ProbeOutcome> {
    use crate::software_video::demux::VideoDemuxer;
    let demuxer = VideoDemuxer::open(Box::new(file))?;
    Some(ProbeOutcome::Known(super::of_demuxed(demuxer.info())))
}

/// Looks into the http(s) URL `uri` by `client`'s range requests, `headers` on each (off the UI thread: it blocks).
pub fn probe_http(client: Arc<dyn MediaHttp>, uri: &str, headers: &BTreeMap<String, String>) -> ProbeOutcome {
    let headers: Vec<(String, String)> = headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let Ok(first) = client.get_part(uri, &headers, 0, BLOCK) else { return ProbeOutcome::Unreadable };
    if !first.ok() {
        return ProbeOutcome::Unreadable;
    }
    let got = first.body.len() as u64;
    if first.status != 206 {
        // (a server without ranges: the whole body if it is small, else its start — enough where the headers come
        // first; what isn't found in it is left to the platform)
        if got < BLOCK {
            return probe_source(&mut Bytes(&first.body), Budget::REMOTE);
        }
        let Ok(head) = client.get_part(uri, &headers, 0, HEAD) else { return ProbeOutcome::Unknown };
        let len = head.total_length.unwrap_or(head.body.len() as u64).max(head.body.len() as u64);
        return match probe_source(&mut Fetched::new(len, vec![(0, head.body)]), Budget::REMOTE) {
            ProbeOutcome::Unreadable => ProbeOutcome::Unknown,
            found => found,
        };
    }
    let len = first.total_length.unwrap_or(if got < BLOCK { got } else { u64::MAX / 2 });
    let mut source =
        Ranges { client, url: uri.into(), headers, len, requests: REQUESTS, blocks: vec![(0, first.body)] };
    probe_source(&mut source, Budget::REMOTE)
}

/// A URL read range by range, each once.
struct Ranges {
    client: Arc<dyn MediaHttp>,
    url: String,
    headers: Vec<(String, String)>,
    len: u64,
    /// How many more requests are made.
    requests: u32,
    blocks: Vec<(u64, Vec<u8>)>,
}

impl ByteSource for Ranges {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let mut done = 0;
        while done < buf.len() {
            let at = at.saturating_add(done as u64);
            if at >= self.len {
                break;
            }
            let start = at - at % BLOCK;
            if !self.blocks.iter().any(|b| b.0 == start) {
                if self.requests == 0 {
                    break;
                }
                self.requests -= 1;
                let part = self.client.get_part(&self.url, &self.headers, start, BLOCK);
                // (a failed range is remembered as empty: not asked for again)
                let body = part.ok().filter(|r| r.status == 206).map(|r| r.body).unwrap_or_default();
                self.blocks.push((start, body));
            }
            let block = self.blocks.iter().find(|b| b.0 == start).map_or(&[][..], |b| &b.1);
            let n = copy(block, at - start, &mut buf[done..]);
            if n == 0 {
                break;
            }
            done += n;
        }
        done
    }
}

/// What there is of `part` from `from` on, copied into `buf`.
fn copy(part: &[u8], from: u64, buf: &mut [u8]) -> usize {
    let from = from.min(part.len() as u64) as usize;
    let n = (part.len() - from).min(buf.len());
    buf[..n].copy_from_slice(&part[from..from + n]);
    n
}

/// The parts of a file fetched so far, for where a read can't wait for a request (a web page): a read that finds
/// nothing there is remembered ([`missing`](Fetched::missing)), so that the part is fetched and the file looked into
/// again.
pub struct Fetched {
    len: u64,
    parts: Vec<(u64, Vec<u8>)>,
    missing: Option<u64>,
}

impl Fetched {
    /// A file of `len` bytes, of which `parts` (each from its offset on) are there.
    pub fn new(len: u64, parts: Vec<(u64, Vec<u8>)>) -> Fetched {
        Fetched { len, parts, missing: None }
    }

    /// Another part.
    pub fn add(&mut self, at: u64, part: Vec<u8>) {
        self.parts.push((at, part));
    }

    /// The file ends at `at` (nothing was there).
    pub fn end_at(&mut self, at: u64) {
        self.len = self.len.min(at);
    }

    /// Where the first read that found nothing since this was last asked was.
    pub fn missing(&mut self) -> Option<u64> {
        self.missing.take()
    }
}

impl ByteSource for Fetched {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let mut done = 0;
        while done < buf.len() {
            let at = at.saturating_add(done as u64);
            if at >= self.len {
                break;
            }
            let part = self.parts.iter().find(|(from, p)| at >= *from && at - from < p.len() as u64);
            let Some((from, part)) = part else {
                self.missing = self.missing.or(Some(at));
                break;
            };
            done += copy(part, at - from, &mut buf[done..]);
        }
        done
    }
}
