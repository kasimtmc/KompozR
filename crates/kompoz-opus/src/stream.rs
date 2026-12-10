//! One Opus stream (RFC 6716 sections 3 and 4.5): packet parsing, the SILK, hybrid and CELT modes, the redundant
//! CELT frames and transitions between modes, FEC and concealment — libopus's `opus_decode_frame` and
//! `opus_decode_native`.

use crate::celt::{CeltDecoder, WINDOW120};
use crate::range::RangeDecoder;
use crate::silk::{DecControl, LostFlag, SilkDecoder};
use crate::Error;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    SilkOnly,
    Hybrid,
    CeltOnly,
}

/// Bandwidths, narrow to full.
pub(crate) const BW_NB: u8 = 1;
pub(crate) const BW_MB: u8 = 2;
pub(crate) const BW_WB: u8 = 3;
pub(crate) const BW_SWB: u8 = 4;
pub(crate) const BW_FB: u8 = 5;

pub(crate) fn toc_mode(toc: u8) -> Mode {
    if toc & 0x80 != 0 {
        Mode::CeltOnly
    } else if toc & 0x60 == 0x60 {
        Mode::Hybrid
    } else {
        Mode::SilkOnly
    }
}

pub(crate) fn toc_bandwidth(toc: u8) -> u8 {
    if toc & 0x80 != 0 {
        let bw = BW_MB + ((toc >> 5) & 3);
        if bw == BW_MB {
            BW_NB
        } else {
            bw
        }
    } else if toc & 0x60 == 0x60 {
        if toc & 0x10 != 0 {
            BW_FB
        } else {
            BW_SWB
        }
    } else {
        BW_NB + ((toc >> 5) & 3)
    }
}

/// Samples (at 48 kHz) of each frame of a packet with this TOC byte.
pub(crate) fn toc_frame_size(toc: u8) -> usize {
    if toc & 0x80 != 0 {
        (48000usize << ((toc >> 3) & 3)) / 400
    } else if toc & 0x60 == 0x60 {
        if toc & 0x08 != 0 {
            960
        } else {
            480
        }
    } else {
        let s = (toc >> 3) & 3;
        if s == 3 {
            2880
        } else {
            (48000usize << s) / 100
        }
    }
}

fn parse_size(data: &[u8]) -> Option<(usize, usize)> {
    match data {
        [] => None,
        [a, ..] if *a < 252 => Some((*a as usize, 1)),
        [a, b, ..] => Some((4 * *b as usize + *a as usize, 2)),
        _ => None,
    }
}

/// A parsed packet: its TOC and frame byte ranges; `packet_len` is what the packet took (all of it unless
/// self-delimited).
pub(crate) struct Parsed {
    pub(crate) toc: u8,
    pub(crate) frames: [(usize, usize); 48],
    pub(crate) count: usize,
    pub(crate) packet_len: usize,
}

/// `opus_packet_parse_impl`.
pub(crate) fn parse_packet(packet: &[u8], self_delimited: bool) -> Result<Parsed, Error> {
    let bad = Error::Invalid("malformed Opus packet");
    if packet.is_empty() {
        return Err(Error::Truncated);
    }
    let toc = packet[0];
    let framesize = toc_frame_size(toc);
    let mut pos = 1usize;
    let mut len = packet.len() as isize - 1;
    let mut sizes = [0isize; 48];
    let mut last_size = len;
    let mut pad = 0isize;
    let mut cbr = false;
    let count;
    match toc & 3 {
        0 => count = 1,
        1 => {
            count = 2;
            cbr = true;
            if !self_delimited {
                if len & 1 != 0 {
                    return Err(bad);
                }
                last_size = len / 2;
                sizes[0] = last_size;
            }
        }
        2 => {
            count = 2;
            let (s, bytes) = parse_size(&packet[pos..]).ok_or(bad)?;
            len -= bytes as isize;
            if s as isize > len {
                return Err(bad);
            }
            sizes[0] = s as isize;
            pos += bytes;
            last_size = len - sizes[0];
        }
        _ => {
            if len < 1 {
                return Err(bad);
            }
            let ch = packet[pos];
            pos += 1;
            count = (ch & 0x3F) as usize;
            if count == 0 || framesize * count > 5760 {
                return Err(bad);
            }
            len -= 1;
            if ch & 0x40 != 0 {
                loop {
                    if len <= 0 {
                        return Err(bad);
                    }
                    let p = packet[pos] as isize;
                    pos += 1;
                    len -= 1;
                    let tmp = if p == 255 { 254 } else { p };
                    len -= tmp;
                    pad += tmp;
                    if p != 255 {
                        break;
                    }
                }
            }
            if len < 0 {
                return Err(bad);
            }
            cbr = ch & 0x80 == 0;
            if !cbr {
                last_size = len;
                for size in sizes.iter_mut().take(count - 1) {
                    let (s, bytes) = parse_size(packet.get(pos..).unwrap_or(&[])).ok_or(bad)?;
                    len -= bytes as isize;
                    if s as isize > len {
                        return Err(bad);
                    }
                    *size = s as isize;
                    pos += bytes;
                    last_size -= bytes as isize + s as isize;
                }
                if last_size < 0 {
                    return Err(bad);
                }
            } else if !self_delimited {
                last_size = len / count as isize;
                if last_size * count as isize != len {
                    return Err(bad);
                }
                for size in sizes.iter_mut().take(count - 1) {
                    *size = last_size;
                }
            }
        }
    }
    if self_delimited {
        let (s, bytes) = parse_size(packet.get(pos..).unwrap_or(&[])).ok_or(bad)?;
        len -= bytes as isize;
        if s as isize > len {
            return Err(bad);
        }
        pos += bytes;
        sizes[count - 1] = s as isize;
        if cbr {
            if s as isize * count as isize > len {
                return Err(bad);
            }
            for size in sizes.iter_mut().take(count - 1) {
                *size = s as isize;
            }
        } else if bytes as isize + s as isize > last_size {
            return Err(bad);
        }
    } else {
        if last_size > 1275 {
            return Err(bad);
        }
        sizes[count - 1] = last_size;
    }
    let mut frames = [(0usize, 0usize); 48];
    for i in 0..count {
        let s = sizes[i] as usize;
        if pos + s > packet.len() {
            return Err(bad);
        }
        frames[i] = (pos, s);
        pos += s;
    }
    Ok(Parsed { toc, frames, count, packet_len: pos + pad as usize })
}

/// One stream's decoder (`OpusDecoder`) at 48 kHz.
pub(crate) struct StreamDecoder {
    channels: usize,
    stream_channels: usize,
    bandwidth: u8,
    mode: Option<Mode>,
    prev_mode: Option<Mode>,
    frame_size: usize,
    prev_redundancy: bool,
    pub(crate) range_final: u32,
    silk_rate: i32,
    silk: SilkDecoder,
    celt: CeltDecoder,
    pcm_silk: Vec<i16>,
    transition: Vec<f32>,
    redundant: Vec<f32>,
}

const F20: usize = 960;
const F10: usize = 480;
const F5: usize = 240;
const F2_5: usize = 120;

fn smooth_fade(in1: &[f32], in2: &[f32], out: &mut [f32], overlap: usize, channels: usize) {
    for c in 0..channels {
        for i in 0..overlap {
            let w = WINDOW120[i] * WINDOW120[i];
            let k = i * channels + c;
            out[k] = w * in2[k] + (1.0 - w) * in1[k];
        }
    }
}

impl StreamDecoder {
    pub(crate) fn new(channels: usize) -> StreamDecoder {
        StreamDecoder {
            channels,
            stream_channels: channels,
            bandwidth: 0,
            mode: None,
            prev_mode: None,
            frame_size: F2_5,
            prev_redundancy: false,
            range_final: 0,
            silk_rate: 16000,
            silk: SilkDecoder::new(),
            celt: CeltDecoder::new(channels),
            pcm_silk: vec![0; 2 * 2880],
            transition: vec![0.0; 2 * F5],
            redundant: vec![0.0; 2 * F5],
        }
    }

    pub(crate) fn reset(&mut self) {
        self.stream_channels = self.channels;
        self.bandwidth = 0;
        self.mode = None;
        self.prev_mode = None;
        self.frame_size = F2_5;
        self.prev_redundancy = false;
        self.range_final = 0;
        self.silk.reset();
        self.celt.reset();
    }

    /// `opus_decode_frame`: one frame (`data` None conceals) into `pcm`; returns the samples per channel.
    fn decode_frame(
        &mut self,
        data: Option<&[u8]>,
        pcm: &mut [f32],
        mut frame_size: usize,
        decode_fec: bool,
    ) -> Result<usize, Error> {
        let ch = self.channels;
        frame_size = frame_size.min(2880);
        let data = data.filter(|d| d.len() > 1);
        if data.is_none() {
            frame_size = frame_size.min(self.frame_size);
        }
        let (mut audiosize, mode, bandwidth);
        let mut dec = RangeDecoder::new(data.unwrap_or(&[]));
        if data.is_some() {
            audiosize = self.frame_size;
            mode = self.mode.unwrap_or(Mode::CeltOnly);
            bandwidth = self.bandwidth;
        } else {
            audiosize = frame_size;
            let m = if self.prev_redundancy { Some(Mode::CeltOnly) } else { self.prev_mode };
            bandwidth = 0;
            let Some(m) = m else {
                pcm[..audiosize * ch].fill(0.0);
                return Ok(audiosize);
            };
            mode = m;
            if audiosize > F20 {
                let mut done = 0;
                while done < audiosize {
                    let r = self.decode_frame(None, &mut pcm[done * ch..], (audiosize - done).min(F20), false)?;
                    done += r;
                }
                return Ok(frame_size);
            } else if audiosize < F20 {
                if audiosize > F10 {
                    audiosize = F10;
                } else if mode != Mode::SilkOnly && audiosize > F5 && audiosize < F10 {
                    audiosize = F5;
                }
            }
        }
        let mut transition = data.is_some()
            && self.prev_mode.is_some()
            && ((mode == Mode::CeltOnly && self.prev_mode != Some(Mode::CeltOnly) && !self.prev_redundancy)
                || (mode != Mode::CeltOnly && self.prev_mode == Some(Mode::CeltOnly)));
        let mut trans = std::mem::take(&mut self.transition);
        if transition && mode == Mode::CeltOnly {
            self.decode_frame(None, &mut trans, F5.min(audiosize), false)?;
        }
        if audiosize > frame_size {
            self.transition = trans;
            return Err(Error::Invalid("frame longer than the buffer"));
        }
        frame_size = audiosize;
        // SILK.
        let mut pcm_silk = std::mem::take(&mut self.pcm_silk);
        if mode != Mode::CeltOnly {
            if self.prev_mode == Some(Mode::CeltOnly) {
                self.silk.reset();
            }
            // SILK's internal rate is kept from the last packet when concealing (libopus's DecControl persists).
            if data.is_some() {
                self.silk_rate = match (mode, bandwidth) {
                    (Mode::SilkOnly, BW_NB) => 8000,
                    (Mode::SilkOnly, BW_MB) => 12000,
                    _ => 16000,
                };
            }
            let ctl = DecControl {
                n_channels_api: ch,
                n_channels_internal: self.stream_channels,
                api_sample_rate: 48000,
                internal_sample_rate: self.silk_rate,
                payload_size_ms: (1000 * audiosize / 48000).max(10) as i32,
            };
            let lost = if data.is_none() {
                LostFlag::Lost
            } else if decode_fec {
                LostFlag::Lbrr
            } else {
                LostFlag::Normal
            };
            let mut decoded = 0;
            while decoded < frame_size {
                let r = self.silk.decode(&ctl, lost, decoded == 0, &mut dec, &mut pcm_silk[decoded * ch..]);
                let n = match r {
                    Ok(n) if n > 0 => n,
                    _ => {
                        if lost != LostFlag::Normal {
                            pcm_silk[decoded * ch..frame_size * ch].fill(0);
                            frame_size - decoded
                        } else {
                            self.pcm_silk = pcm_silk;
                            self.transition = trans;
                            return Err(Error::Invalid("SILK frame"));
                        }
                    }
                };
                decoded += n;
            }
        }
        let mut redundancy = false;
        let mut celt_to_silk = false;
        let mut redundancy_bytes = 0usize;
        let mut len = data.map_or(0, |d| d.len());
        if data.is_some() && !decode_fec {
            let d = &mut dec;
            let hyb = (mode == Mode::Hybrid) as i32;
            if mode != Mode::CeltOnly && d.tell() + 17 + 20 * hyb <= 8 * len as i32 {
                redundancy = if mode == Mode::Hybrid { d.bit_logp(12) } else { true };
                if redundancy {
                    celt_to_silk = d.bit_logp(1);
                    redundancy_bytes = if mode == Mode::Hybrid {
                        d.uint(256) as usize + 2
                    } else {
                        len.saturating_sub(((d.tell() + 7) >> 3) as usize)
                    };
                    if redundancy_bytes > len || (len - redundancy_bytes) * 8 < d.tell() as usize {
                        len = 0;
                        redundancy_bytes = 0;
                        redundancy = false;
                    } else {
                        len -= redundancy_bytes;
                    }
                    d.shrink(redundancy_bytes as u32);
                }
            }
        }
        let start_band = if mode != Mode::CeltOnly { 17 } else { 0 };
        if redundancy {
            transition = false;
        }
        if transition && mode != Mode::CeltOnly {
            self.decode_frame(None, &mut trans, F5.min(audiosize), false)?;
        }
        if bandwidth != 0 {
            self.celt.end = match bandwidth {
                BW_NB => 13,
                BW_MB | BW_WB => 17,
                BW_SWB => 19,
                _ => 21,
            };
        }
        self.celt.stream_channels = self.stream_channels;
        let mut redundant = std::mem::take(&mut self.redundant);
        let mut redundant_rng = 0u32;
        let red_data = data.map(|d| &d[len..len + redundancy_bytes]);
        if redundancy && celt_to_silk {
            self.celt.start = 0;
            self.celt.decode(red_data, &mut redundant, F5, None)?;
            redundant_rng = self.celt.rng;
        }
        self.celt.start = start_band;
        let mut celt_ret = Ok(frame_size);
        if mode != Mode::SilkOnly {
            let celt_frame_size = F20.min(frame_size);
            if Some(mode) != self.prev_mode && self.prev_mode.is_some() && !self.prev_redundancy {
                self.celt.reset();
            }
            let cdata = if decode_fec { None } else { data.map(|d| &d[..len]) };
            let cdec = if decode_fec || data.is_none() { None } else { Some(&mut dec) };
            celt_ret = self.celt.decode(cdata, pcm, celt_frame_size, cdec);
        } else {
            pcm[..frame_size * ch].fill(0.0);
            if self.prev_mode == Some(Mode::Hybrid) && !(redundancy && celt_to_silk && self.prev_redundancy) {
                self.celt.start = 0;
                let silence = [0xFFu8, 0xFF];
                let mut tmp = [0f32; 2 * F2_5];
                self.celt.decode(Some(&silence), &mut tmp, F2_5, None)?;
                for i in 0..F2_5 * ch {
                    pcm[i] += tmp[i];
                }
            }
        }
        if mode != Mode::CeltOnly {
            for i in 0..frame_size * ch {
                pcm[i] += (1.0 / 32768.0) * pcm_silk[i] as f32;
            }
        }
        if redundancy && !celt_to_silk {
            self.celt.reset();
            self.celt.start = 0;
            self.celt.decode(red_data, &mut redundant, F5, None)?;
            redundant_rng = self.celt.rng;
            let o = ch * (frame_size - F2_5);
            let a: Vec<f32> = pcm[o..o + F2_5 * ch].to_vec();
            smooth_fade(&a, &redundant[ch * F2_5..], &mut pcm[o..], F2_5, ch);
        }
        if redundancy && celt_to_silk && (self.prev_mode != Some(Mode::SilkOnly) || self.prev_redundancy) {
            pcm[..F2_5 * ch].copy_from_slice(&redundant[..F2_5 * ch]);
            let b: Vec<f32> = pcm[ch * F2_5..ch * 2 * F2_5].to_vec();
            smooth_fade(&redundant[ch * F2_5..], &b, &mut pcm[ch * F2_5..], F2_5, ch);
        }
        if transition {
            if audiosize >= F5 {
                pcm[..F2_5 * ch].copy_from_slice(&trans[..F2_5 * ch]);
                let b: Vec<f32> = pcm[ch * F2_5..ch * 2 * F2_5].to_vec();
                smooth_fade(&trans[ch * F2_5..], &b, &mut pcm[ch * F2_5..], F2_5, ch);
            } else {
                let b: Vec<f32> = pcm[..ch * F2_5].to_vec();
                smooth_fade(&trans, &b, pcm, F2_5, ch);
            }
        }
        self.range_final = if data.is_some() && len > 1 { dec.rng ^ redundant_rng } else { 0 };
        self.prev_mode = Some(mode);
        self.prev_redundancy = redundancy && !celt_to_silk;
        self.pcm_silk = pcm_silk;
        self.transition = trans;
        self.redundant = redundant;
        celt_ret.map(|_| audiosize)
    }

    /// `opus_decode_native` (float, no soft clipping): a packet (None conceals `frame_size` samples) into `pcm`.
    /// With `self_delimited`, the packet's own length is returned too.
    pub(crate) fn decode(
        &mut self,
        packet: Option<&[u8]>,
        pcm: &mut [f32],
        frame_size: usize,
        decode_fec: bool,
        self_delimited: bool,
    ) -> Result<(usize, usize), Error> {
        let ch = self.channels;
        let Some(packet) = packet.filter(|p| !p.is_empty()) else {
            if frame_size % 120 != 0 {
                return Err(Error::Invalid("concealment length"));
            }
            let mut count = 0;
            while count < frame_size {
                let r = self.decode_frame(None, &mut pcm[count * ch..], frame_size - count, false)?;
                count += r;
            }
            return Ok((count, 0));
        };
        let parsed = parse_packet(packet, self_delimited)?;
        let toc = parsed.toc;
        let packet_mode = toc_mode(toc);
        let packet_bandwidth = toc_bandwidth(toc);
        let packet_frame_size = toc_frame_size(toc);
        let packet_stream_channels = if toc & 4 != 0 { 2 } else { 1 };
        if decode_fec {
            if frame_size < packet_frame_size || packet_mode == Mode::CeltOnly || self.mode == Some(Mode::CeltOnly) {
                let r = self.decode(None, pcm, frame_size, false, false)?;
                return Ok((r.0, parsed.packet_len));
            }
            if frame_size - packet_frame_size != 0 {
                self.decode(None, pcm, frame_size - packet_frame_size, false, false)?;
            }
            self.mode = Some(packet_mode);
            self.bandwidth = packet_bandwidth;
            self.frame_size = packet_frame_size;
            self.stream_channels = packet_stream_channels;
            let (o, s) = parsed.frames[0];
            self.decode_frame(
                Some(&packet[o..o + s]),
                &mut pcm[ch * (frame_size - packet_frame_size)..],
                packet_frame_size,
                true,
            )?;
            return Ok((frame_size, parsed.packet_len));
        }
        if parsed.count * packet_frame_size > frame_size {
            return Err(Error::Invalid("packet longer than the buffer"));
        }
        self.mode = Some(packet_mode);
        self.bandwidth = packet_bandwidth;
        self.frame_size = packet_frame_size;
        self.stream_channels = packet_stream_channels;
        let mut nb = 0;
        for i in 0..parsed.count {
            let (o, s) = parsed.frames[i];
            let r = self.decode_frame(Some(&packet[o..o + s]), &mut pcm[nb * ch..], frame_size - nb, false)?;
            nb += r;
        }
        Ok((nb, parsed.packet_len))
    }
}
