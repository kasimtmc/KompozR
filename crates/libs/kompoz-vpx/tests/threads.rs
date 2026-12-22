//! VP9 and VP8 decoded on 1, 2, 3, 4 and 8 threads (VP9's tile columns decoded side by side, and with more
//! threads than tile columns, superblock rows reconstructed at once; VP8's macroblock rows decoded at once with
//! several token partitions; both loop filters a wavefront of rows overlapping the decoding): every thread count
//! gives libvpx's frames. These streams have many superblock (macroblock) rows and columns, one or several tile
//! columns and tile rows, one to eight token partitions, intra-heavy and inter-heavy frames, sizes that are not
//! whole superblocks, every subsampling, and both VP8 filters.

mod common;

use common::conformance;

const VP9: &[&str] = &["-c:v", "libvpx-vp9", "-cpu-used", "4", "-deadline", "good"];

/// A moving, noisy source of `size` (so the frames have intra and inter blocks, and every filter size).
fn moving(size: &str, frames: u32) -> Vec<String> {
    let src = format!("testsrc2=s={size}:r=30,rotate=0.05*t,noise=alls=10:allf=t");
    ["-f", "lavfi", "-i", &src, "-frames:v", &frames.to_string()].iter().map(|s| s.to_string()).collect()
}

fn args<'a>(src: &'a [String], rest: &'a [&'a str]) -> Vec<&'a str> {
    src.iter().map(String::as_str).chain(VP9.iter().copied()).chain(rest.iter().copied()).collect()
}

#[test]
fn many_superblocks_four_tile_columns() {
    // 1288 wide: libvpx's filter waits 4 superblocks at a time; 21 superblock columns in 4 tile columns.
    let src = moving("1288x724", 6);
    conformance("vp9-mt-1288", &args(&src, &["-b:v", "2M", "-tile-columns", "2", "-threads", "4"]));
}

/// Fast scrolling: motion vectors reaching far across superblock rows, so frame-parallel decoding's predictions
/// wait for rows of the frame before far below the row they reconstruct (and read across its rows and tile
/// columns at once).
#[test]
fn fast_motion_across_rows() {
    let src: Vec<String> = ["-f", "lavfi", "-i", "testsrc2=s=704x480:r=30,scroll=v=0.03:h=0.02", "-frames:v", "12"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    conformance("vp9-mt-scroll", &args(&src, &["-b:v", "1M", "-tile-columns", "0"]));
    conformance("vp9-mt-scroll-tiles", &args(&src, &["-b:v", "1M", "-tile-columns", "1"]));
}

#[test]
fn one_tile_column() {
    // One tile column: one thread decodes, the others filter behind it.
    let src = moving("640x360", 8);
    conformance("vp9-mt-640", &args(&src, &["-b:v", "800k", "-tile-columns", "0"]));
}

#[test]
fn one_tile_column_intra_heavy() {
    // Key frames every other frame: most blocks intra, whose prediction reads the superblock row above (passed
    // between the threads reconstructing the rows); 1288 wide: a last superblock column 8 samples wide.
    let src = moving("1288x724", 6);
    conformance("vp9-mt-intra", &args(&src, &["-b:v", "3M", "-tile-columns", "0", "-g", "2"]));
}

#[test]
fn tile_rows_and_columns_odd_size() {
    let src = moving("714x405", 6);
    conformance("vp9-mt-714", &args(&src, &["-b:v", "700k", "-tile-columns", "1", "-tile-rows", "2"]));
}

#[test]
fn strong_filter_low_rate() {
    // A low rate: high filter levels, large blocks and transforms (16-wide filters across superblock edges).
    let src = moving("520x300", 8);
    conformance("vp9-mt-low", &args(&src, &["-b:v", "60k", "-tile-columns", "1"]));
}

#[test]
fn sharpness_and_segments() {
    let src = moving("400x232", 6);
    conformance("vp9-mt-sharp", &args(&src, &["-b:v", "200k", "-sharpness", "5", "-aq-mode", "1"]));
}

#[test]
fn subsampling_440_odd() {
    let src = moving("530x197", 5);
    conformance("vp9-mt-440", &args(&src, &["-b:v", "400k", "-pix_fmt", "yuv440p", "-tile-columns", "1"]));
}

#[test]
fn subsampling_422_10bit_odd() {
    let src = moving("333x251", 5);
    conformance("vp9-mt-422-10", &args(&src, &["-b:v", "400k", "-pix_fmt", "yuv422p10le"]));
}

#[test]
fn subsampling_444_12bit() {
    let src = moving("300x140", 5);
    conformance("vp9-mt-444-12", &args(&src, &["-b:v", "400k", "-pix_fmt", "yuv444p12le"]));
}

#[test]
fn one_superblock_row() {
    let src = moving("520x40", 6);
    conformance("vp9-mt-row", &args(&src, &["-b:v", "200k", "-tile-columns", "1"]));
}

#[test]
fn one_superblock_column() {
    let src = moving("40x300", 6);
    conformance("vp9-mt-col", &args(&src, &["-b:v", "100k"]));
}

#[test]
fn tiny_frames() {
    for size in ["8x8", "2x2", "66x66", "65x130"] {
        let src = moving(size, 4);
        conformance(&format!("vp9-mt-tiny-{size}"), &args(&src, &["-b:v", "20k"]));
    }
}

const VP8: &[&str] = &["-c:v", "libvpx", "-cpu-used", "4", "-deadline", "good"];

fn vp8<'a>(src: &'a [String], rest: &'a [&'a str]) -> Vec<&'a str> {
    src.iter().map(String::as_str).chain(VP8.iter().copied()).chain(rest.iter().copied()).collect()
}

#[test]
fn vp8_many_macroblocks() {
    // 1288 wide: libvpx's filter threads wait 16 macroblocks at a time.
    let src = moving("1288x724", 6);
    conformance("vp8-mt-1288", &vp8(&src, &["-b:v", "2M"]));
}

#[test]
fn vp8_odd_size_partitions() {
    let src = moving("714x405", 8);
    conformance("vp8-mt-714", &vp8(&src, &["-b:v", "500k", "-slices", "4"]));
}

#[test]
fn vp8_eight_partitions_intra_heavy() {
    // Eight token partitions (rows decoded on up to eight threads at once), key frames every other frame (intra
    // prediction reading the row above, passed between the threads).
    let src = moving("1288x724", 6);
    conformance("vp8-mt-p8", &vp8(&src, &["-b:v", "3M", "-slices", "8", "-g", "2"]));
}

#[test]
fn vp8_two_partitions_simple_filter() {
    let src = moving("520x300", 8);
    conformance("vp8-mt-p2-simple", &vp8(&src, &["-b:v", "300k", "-slices", "2", "-profile:v", "1"]));
}

#[test]
fn vp8_more_partitions_than_rows() {
    for size in ["34x18", "50x40"] {
        let src = moving(size, 4);
        conformance(&format!("vp8-mt-p8-{size}"), &vp8(&src, &["-b:v", "40k", "-slices", "8"]));
    }
}

#[test]
fn vp8_low_rate() {
    let src = moving("640x360", 8);
    conformance("vp8-mt-low", &vp8(&src, &["-b:v", "50k", "-sharpness", "3"]));
}

#[test]
fn vp8_simple_filter() {
    let src = moving("520x300", 8);
    conformance("vp8-mt-simple", &vp8(&src, &["-b:v", "150k", "-profile:v", "1"]));
}

#[test]
fn vp8_tiny_frames() {
    for size in ["8x8", "2x2", "18x34", "34x18"] {
        let src = moving(size, 4);
        conformance(&format!("vp8-mt-tiny-{size}"), &vp8(&src, &["-b:v", "20k"]));
    }
}

/// Damaged frames end in an error (or in wrong pictures), never in a hang or a panic: a thread that fails stops
/// the others waiting for its rows.
#[test]
fn damaged_frames_end() {
    let Some(path) = common::stream(
        "vp9-mt-1288",
        &args(&moving("1288x724", 6), &["-b:v", "2M", "-tile-columns", "2", "-threads", "4"]),
    ) else {
        return;
    };
    damage(&std::fs::read(path).unwrap(), true);
    // One tile column: rows reconstructed on threads at once.
    if let Some(path) =
        common::stream("vp9-mt-640", &args(&moving("640x360", 8), &["-b:v", "800k", "-tile-columns", "0"]))
    {
        damage(&std::fs::read(path).unwrap(), true);
    }
    if let Some(path) = common::stream("vp8-mt-1288", &vp8(&moving("1288x724", 6), &["-b:v", "2M"])) {
        damage(&std::fs::read(path).unwrap(), false);
    }
    // Token partitions: rows decoded on threads at once.
    if let Some(path) = common::stream("vp8-mt-714", &vp8(&moving("714x405", 8), &["-b:v", "500k", "-slices", "4"])) {
        damage(&std::fs::read(path).unwrap(), false);
    }
}

/// Decodes `data` (VP9's or VP8's) with damaged packets: any result but a hang or a panic will do.
fn damage(data: &[u8], vp9: bool) {
    let packets: Vec<Vec<u8>> =
        kompoz_vpx::ivf::IvfReader::new(data).unwrap().map(|p| p.unwrap().data.to_vec()).collect();
    for &threads in common::THREADS {
        for (seed, cut) in [(1u32, false), (7, false), (3, true)] {
            let mut d9 = kompoz_vpx::Vp9Decoder::with_threads(threads);
            let mut f9 = kompoz_vpx::Vp9Decoder::with_frame_parallel(threads);
            let mut d8 = kompoz_vpx::Vp8Decoder::with_threads(threads);
            let mut state = seed;
            for (i, p) in packets.iter().enumerate() {
                let mut p = p.clone();
                if i > 0 {
                    if cut {
                        p.truncate(p.len() * 2 / 3);
                    } else {
                        // Scramble bytes past the headers (the tiles' data).
                        for _ in 0..64 {
                            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                            let at = 200 + (state >> 8) as usize % (p.len() - 200);
                            p[at] ^= (state >> 3) as u8 | 1;
                        }
                    }
                }
                if vp9 {
                    let _ = d9.decode(&p);
                    let _ = f9.decode(&p);
                } else {
                    let _ = d8.decode(&p);
                }
            }
            while f9.flush().is_some() {}
        }
    }
}

/// Frame-parallel VP9 holds frames back: flushing gives them (each with its packet's tag), and a reset (a seek,
/// with frames still being decoded or not) then decodes from a key frame as a new decoder does, the same frames
/// as decoding without frame parallelism. A decoder dropped with frames being decoded stops its threads.
#[test]
fn frame_parallel_flush_and_seek() {
    let Some(path) =
        common::stream("vp9-mt-intra", &args(&moving("1288x724", 6), &["-b:v", "3M", "-tile-columns", "0", "-g", "2"]))
    else {
        return;
    };
    let data = std::fs::read(path).unwrap();
    let packets: Vec<Vec<u8>> =
        kompoz_vpx::ivf::IvfReader::new(&data).unwrap().map(|p| p.unwrap().data.to_vec()).collect();
    let md5 = |f: &kompoz_vpx::Frame| common::md5_hex(&f.to_packed_visible());
    // Each packet's frame, decoded plainly.
    let mut plain = kompoz_vpx::Vp9Decoder::with_threads(4);
    let want: Vec<Option<(String, bool)>> =
        packets.iter().map(|p| plain.decode(p).unwrap().map(|f| (md5(&f), f.keyframe))).collect();
    let key = (2..packets.len()).find(|&i| want[i].as_ref().is_some_and(|w| w.1)).expect("a later key frame");
    for threads in [2, 3, 4, 8] {
        let mut d = kompoz_vpx::Vp9Decoder::with_frame_parallel(threads);
        assert!(d.is_frame_parallel());
        let mut got = Vec::new();
        // The first packets, then the end of the stream: every frame comes out, with its packet's tag.
        for (i, p) in packets[..key - 1].iter().enumerate() {
            got.extend(d.decode_tagged(p, i as i64).unwrap().map(|(f, t)| (md5(&f), t)));
        }
        while let Some((f, t)) = d.flush_tagged() {
            got.push((md5(&f), t));
        }
        let expect: Vec<(String, i64)> =
            want[..key - 1].iter().enumerate().filter_map(|(i, w)| Some((w.as_ref()?.0.clone(), i as i64))).collect();
        assert_eq!(got, expect, "{threads} threads: before the seek");
        // A seek to the key frame, once with frames still being decoded.
        for in_flight in [false, true] {
            if in_flight {
                for p in &packets[..key - 1] {
                    d.decode(p).unwrap();
                }
            }
            d.reset();
            got.clear();
            for (i, p) in packets.iter().enumerate().skip(key) {
                got.extend(d.decode_tagged(p, i as i64).unwrap().map(|(f, t)| (md5(&f), t)));
            }
            while let Some((f, t)) = d.flush_tagged() {
                got.push((md5(&f), t));
            }
            let expect: Vec<(String, i64)> = want
                .iter()
                .enumerate()
                .skip(key)
                .filter_map(|(i, w)| Some((w.as_ref()?.0.clone(), i as i64)))
                .collect();
            assert_eq!(got, expect, "{threads} threads: after the seek (frames being decoded: {in_flight})");
        }
        // Dropped while decoding.
        for p in &packets[..key - 1] {
            d.decode(p).unwrap();
        }
        drop(d);
    }
    // The default decoder decodes frame-parallel with two threads or more, the same frames.
    let mut d = kompoz_vpx::Vp9Decoder::with_threads_auto(4);
    assert!(d.is_frame_parallel() && !kompoz_vpx::Vp9Decoder::with_threads_auto(1).is_frame_parallel());
    let mut got = Vec::new();
    for p in &packets {
        got.extend(d.decode(p).unwrap().map(|f| md5(&f)));
    }
    while let Some(f) = d.flush() {
        got.push(md5(&f));
    }
    assert_eq!(got, want.iter().flatten().map(|w| w.0.clone()).collect::<Vec<_>>(), "the default decoder");
}
