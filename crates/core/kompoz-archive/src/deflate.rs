//! Deflate (RFC 1951) streamed, miniz_oxide's underneath: [`Inflate`] reads a raw deflate stream from a reader as
//! its output is asked for (a zip entry's, a gzip member's), the input after the stream's end kept for what follows
//! it (a gzip trailer); (feature `write`) [`Deflate`] writes one to a writer.

use std::io::{self, Read};

use miniz_oxide::inflate::stream::InflateState;
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

use crate::{Error, to_io};

/// How much compressed input is read at a time.
const INPUT: usize = 64 << 10;

/// A raw deflate stream read from `R`, and the bytes of `R` after it.
pub(crate) struct Inflate<R: Read> {
    src: R,
    state: Box<InflateState>,
    buf: Vec<u8>,
    at: usize,
    end: usize,
    eof: bool,
    /// The stream's end was reached.
    done: bool,
    what: &'static str,
}

impl<R: Read> Inflate<R> {
    /// The stream `src` holds (`what` names it in errors: "zip", "gzip").
    pub(crate) fn new(src: R, what: &'static str) -> Inflate<R> {
        Inflate {
            src,
            state: InflateState::new_boxed(DataFormat::Raw),
            buf: vec![0; INPUT],
            at: 0,
            end: 0,
            eof: false,
            done: false,
            what,
        }
    }

    fn damaged(&self, why: &str) -> io::Error {
        to_io(Error::Malformed(format!("{}: {why}", self.what)))
    }

    /// More input read where none is left; `false` at `R`'s end.
    fn fill(&mut self) -> io::Result<bool> {
        if self.at < self.end {
            return Ok(true);
        }
        if self.eof {
            return Ok(false);
        }
        loop {
            match self.src.read(&mut self.buf) {
                Ok(0) => {
                    self.eof = true;
                    return Ok(false);
                }
                Ok(n) => {
                    (self.at, self.end) = (0, n);
                    return Ok(true);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    #[cfg(feature = "gz")]
    /// The next byte of `R` (after the stream, or before a new one); `None` at its end.
    pub(crate) fn byte(&mut self) -> io::Result<Option<u8>> {
        if !self.fill()? {
            return Ok(None);
        }
        self.at += 1;
        Ok(Some(self.buf[self.at - 1]))
    }

    #[cfg(feature = "gz")]
    /// The next `N` bytes of `R`, which must have them.
    pub(crate) fn array<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut out = [0u8; N];
        for b in &mut out {
            *b = self.byte()?.ok_or_else(|| self.damaged("cut short"))?;
        }
        Ok(out)
    }

    #[cfg(feature = "gz")]
    /// Starts reading a new stream where the last one ended (gzip's next member).
    pub(crate) fn restart(&mut self) {
        self.state.reset(DataFormat::Raw);
        self.done = false;
    }

    #[cfg(feature = "gz")]
    pub(crate) fn into_inner(self) -> R {
        self.src
    }
}

impl<R: Read> Read for Inflate<R> {
    /// The stream's next bytes; 0 at its end (the bytes after it left for [`Inflate::byte`]).
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.done || out.is_empty() {
            return Ok(0);
        }
        loop {
            let more = self.fill()?;
            let input = &self.buf[self.at..self.end];
            let flush = if more { MZFlush::None } else { MZFlush::Finish };
            let r = miniz_oxide::inflate::stream::inflate(&mut self.state, input, out, flush);
            self.at += r.bytes_consumed;
            match r.status {
                Ok(MZStatus::StreamEnd) => {
                    self.done = true;
                    return Ok(r.bytes_written);
                }
                Ok(_) if r.bytes_written > 0 => return Ok(r.bytes_written),
                Ok(_) => {}
                Err(MZError::Buf) if more => {}
                Err(MZError::Buf) => return Err(self.damaged("its deflated data is cut short")),
                Err(e) => return Err(self.damaged(&format!("its deflated data is damaged ({e:?})"))),
            }
            if !more {
                return Err(self.damaged("its deflated data is cut short"));
            }
        }
    }
}

/// A raw deflate stream written to `W` as its input comes, finished by [`Deflate::finish`].
#[cfg(feature = "write")]
pub(crate) struct Deflate<W: io::Write> {
    out: W,
    compressor: Box<miniz_oxide::deflate::core::CompressorOxide>,
    buf: Vec<u8>,
    /// The compressed bytes written.
    pub(crate) written: u64,
}

#[cfg(feature = "write")]
impl<W: io::Write> Deflate<W> {
    /// The stream at `level` (0, stored, to 9; 6 zlib's default).
    pub(crate) fn new(out: W, level: u8) -> Deflate<W> {
        let mut compressor = Box::<miniz_oxide::deflate::core::CompressorOxide>::default();
        compressor.set_format_and_level(DataFormat::Raw, level.min(10));
        Deflate { out, compressor, buf: vec![0; INPUT], written: 0 }
    }

    fn run(&mut self, mut input: &[u8], flush: MZFlush) -> io::Result<()> {
        loop {
            let r = miniz_oxide::deflate::stream::deflate(&mut self.compressor, input, &mut self.buf, flush);
            input = &input[r.bytes_consumed..];
            self.out.write_all(&self.buf[..r.bytes_written])?;
            self.written += r.bytes_written as u64;
            match r.status {
                Ok(MZStatus::StreamEnd) => return Ok(()),
                Ok(_) if input.is_empty() && flush == MZFlush::None => return Ok(()),
                Ok(_) => {}
                Err(MZError::Buf) if input.is_empty() && flush == MZFlush::None => return Ok(()),
                Err(e) => return Err(io::Error::other(format!("deflate: {e:?}"))),
            }
        }
    }

    /// The stream ended and `W` given back.
    pub(crate) fn finish(mut self) -> io::Result<(W, u64)> {
        self.run(&[], MZFlush::Finish)?;
        Ok((self.out, self.written))
    }
}

#[cfg(feature = "write")]
impl<W: io::Write> io::Write for Deflate<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.run(data, MZFlush::None)?;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_and_what_follows_it_are_read() {
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8 ^ (i / 1000) as u8).collect();
        let mut stream = miniz_oxide::deflate::compress_to_vec(&data, 6);
        stream.extend_from_slice(b"after");
        // (read a byte at a time from the source, so every boundary is crossed)
        struct Slow<'a>(&'a [u8]);
        impl Read for Slow<'_> {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                let n = out.len().min(self.0.len()).min(7);
                out[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        let mut inflate = Inflate::new(Slow(&stream), "test");
        let mut out = Vec::new();
        inflate.read_to_end(&mut out).unwrap();
        assert_eq!(out, data);
        assert_eq!(inflate.array::<5>().unwrap(), *b"after");
        assert_eq!(inflate.byte().unwrap(), None);
        let cut = &stream[..stream.len() / 2];
        assert!(Inflate::new(cut, "test").read_to_end(&mut Vec::new()).is_err());
    }

    #[cfg(feature = "write")]
    #[test]
    fn what_is_deflated_inflates() {
        use std::io::Write;
        let data: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 13) as u8).collect();
        let mut d = Deflate::new(Vec::new(), 6);
        for piece in data.chunks(10_000) {
            d.write_all(piece).unwrap();
        }
        let (bytes, written) = d.finish().unwrap();
        assert_eq!(written, bytes.len() as u64);
        assert!(bytes.len() < data.len() / 20);
        let mut out = Vec::new();
        Inflate::new(&bytes[..], "test").read_to_end(&mut out).unwrap();
        assert_eq!(out, data);
    }
}
