//! Conformance with libwavpack: streams the installed `wavpack` (and ffmpeg) encode with many settings, decoded
//! bit-exactly as `wvunpack` decodes them (and, lossless, as the source was).

mod common;

use common::{Kind, check, ffmpeg_stream, path, signal, signal_f64, wavpack_stream, write_wav};

/// The default masks of 1 to 8 channels (WAVE's).
const MASKS: [u32; 8] = [0x4, 0x3, 0x7, 0x33, 0x37, 0x3F, 0x13F, 0x63F];

/// `kind` as `bits`-bit integers encoded with `wavpack <args>`, checked (against the source unless `lossy`).
#[allow(clippy::too_many_arguments)]
fn int(name: &str, kind: Kind, channels: usize, bits: u32, rate: u32, n: usize, args: &[&str], lossy: bool) {
    let src = signal(kind, channels, bits, n, name.len() as u64);
    // (a narrower sample in a wider container: its low bits zero)
    let stored = bits.div_ceil(8) * 8;
    let src: Vec<i32> = src.iter().map(|&s| s << (stored - bits)).collect();
    let wav = path(name, "wav");
    let mask = (channels > 2 || bits != stored).then(|| MASKS[channels - 1]);
    write_wav(&wav, &src, channels, bits, rate, false, mask);
    let Some(wv) = wavpack_stream(name, &wav, args) else { return };
    check(&wv, (!lossy).then_some(&src[..]), channels);
}

#[test]
fn modes_16_bit_stereo() {
    for (i, args) in [
        &["-f"][..],
        &[][..],
        &["-h"][..],
        &["-hh"][..],
        &["-x1"][..],
        &["-x3"][..],
        &["-x4"][..],
        &["-x6"][..],
        &["-hhx6"][..],
        &["-fx2"][..],
        &["-j0"][..],
        &["-j1"][..],
        &["-hh", "-j0", "-x5"][..],
    ]
    .into_iter()
    .enumerate()
    {
        int(&format!("mode{i}"), Kind::Mixed, 2, 16, 44100, 60000, args, false);
    }
}

#[test]
fn signals() {
    for (name, kind) in [("music", Kind::Music), ("noise", Kind::Noise), ("silence", Kind::Silence)] {
        for args in [&["-f"][..], &["-hh"][..]] {
            int(&format!("{name}{}", args[0]), kind, 2, 16, 44100, 50000, args, false);
        }
    }
}

#[test]
fn widths() {
    for bits in [8, 12, 16, 20, 24, 32] {
        for args in [&[][..], &["-hhx4"][..], &["-f"][..]] {
            int(&format!("bits{bits}{}", args.first().unwrap_or(&"")), Kind::Mixed, 2, bits, 48000, 40000, args, false);
            int(
                &format!("bits{bits}-mono{}", args.first().unwrap_or(&"")),
                Kind::Music,
                1,
                bits,
                22050,
                30000,
                args,
                false,
            );
        }
    }
}

#[test]
fn channels_and_rates() {
    for channels in 1..=8 {
        int(&format!("ch{channels}"), Kind::Mixed, channels, 16, 48000, 30000, &["-h"], false);
        int(&format!("ch{channels}-24"), Kind::Music, channels, 24, 96000, 20000, &["-x2"], false);
    }
    for rate in [6000, 11025, 44100, 192000, 7, 12345, 352800, 705600] {
        int(&format!("rate{rate}"), Kind::Music, 2, 16, rate, 20000, &[], false);
    }
}

#[test]
fn block_sizes() {
    for (i, args) in [
        &["--blocksize=128"][..],
        &["--blocksize=1000"][..],
        &["--blocksize=131072"][..],
        &["--blocksize=500", "--merge-blocks"][..],
    ]
    .into_iter()
    .enumerate()
    {
        int(&format!("block{i}"), Kind::Mixed, 2, 16, 44100, 150000, args, false);
    }
}

/// 32-bit integers whose low bits are zeros, ones, or copies of the bit above them (WavPack's 32-bit extension
/// sends them as such), and at full width.
#[test]
fn int32_extension() {
    let n = 30000;
    let base = signal(Kind::Mixed, 2, 24, n, 5);
    for (name, f) in [
        ("zeros", (|x: i32| x << 8) as fn(i32) -> i32),
        ("ones", |x: i32| (x << 8) | 0xff),
        ("dups", |x: i32| (x << 8) | if x & 1 != 0 { 0xff } else { 0 }),
        ("full", |x: i32| (x << 8) ^ ((x.wrapping_mul(0x9E37) >> 3) & 0xff)),
    ] {
        let src: Vec<i32> = base.iter().map(|&x| f(x)).collect();
        for args in [&[][..], &["-hh"][..]] {
            let name = format!("int32-{name}{}", args.first().unwrap_or(&""));
            let wav = path(&name, "wav");
            write_wav(&wav, &src, 2, 32, 44100, false, None);
            let Some(wv) = wavpack_stream(&name, &wav, args) else { return };
            check(&wv, Some(&src), 2);
        }
    }
}

/// 32-bit floats: music, quiet passages (denormals), values past 1, zeros of both signs, infinities and NaNs.
#[test]
fn floats() {
    let n = 30000;
    for (name, scale) in [("float", 1.0f64), ("float-quiet", 1e-30), ("float-loud", 100.0)] {
        let mut v: Vec<f32> = signal_f64(Kind::Mixed, 2, n, 9).iter().map(|&x| (x * scale) as f32).collect();
        if name == "float" {
            v[100] = -0.0;
            v[101] = f32::INFINITY;
            v[102] = f32::NEG_INFINITY;
            v[103] = f32::NAN;
            v[104] = f32::MIN_POSITIVE / 3.0;
            v[105] = 3.0e38;
        }
        let src: Vec<i32> = v.iter().map(|x| x.to_bits() as i32).collect();
        for args in [&[][..], &["-hhx3"][..], &["-f"][..]] {
            let name = format!("{name}{}", args.first().unwrap_or(&""));
            let wav = path(&name, "wav");
            write_wav(&wav, &src, 2, 32, 48000, true, None);
            let Some(wv) = wavpack_stream(&name, &wav, args) else { return };
            check(&wv, Some(&src), 2);
        }
    }
    // (floats that are 16-bit integers' values: no extended bitstream)
    let src: Vec<i32> =
        signal(Kind::Music, 2, 16, n, 3).iter().map(|&x| (x as f32 / 32768.0).to_bits() as i32).collect();
    let wav = path("float16", "wav");
    write_wav(&wav, &src, 2, 32, 44100, true, None);
    let Some(wv) = wavpack_stream("float16", &wav, &[]) else { return };
    check(&wv, Some(&src), 2);
}

/// Hybrid streams (lossy without their correction file): decoded as `wvunpack` decodes the `.wv` alone.
#[test]
fn hybrid() {
    for (i, args) in [
        &["-b2.5"][..],
        &["-b3", "-c"][..],
        &["-b4", "-x3"][..],
        &["-b8", "-h"][..],
        &["-b24"][..],
        &["-b128"][..],
        &["-b320", "-c", "-hh"][..],
        &["-b3", "-s0.5"][..],
        &["-b3", "-s-0.5"][..],
        &["-b4", "--use-dns"][..],
        &["-b2.5", "-j0"][..],
        &["-b3", "-f"][..],
    ]
    .into_iter()
    .enumerate()
    {
        // (music: a stretch of full-scale square waves makes libwavpack mute some hybrid blocks of `-c` streams
        // decoded alone — `hybrid_where_libwavpack_mutes`)
        int(&format!("hybrid{i}"), Kind::Music, 2, 16, 44100, 60000, args, true);
        int(&format!("hybrid{i}-mono"), Kind::Music, 1, 16, 44100, 30000, args, true);
    }
    for bits in [8, 24, 32] {
        int(&format!("hybrid-bits{bits}"), Kind::Mixed, 2, bits, 48000, 30000, &["-b4"], true);
    }
    int("hybrid-6ch", Kind::Mixed, 6, 16, 48000, 30000, &["-b3"], true);
    // (floats, hybrid)
    let src: Vec<i32> = signal_f64(Kind::Music, 2, 30000, 4).iter().map(|&x| (x as f32).to_bits() as i32).collect();
    let wav = path("hybrid-float", "wav");
    write_wav(&wav, &src, 2, 32, 44100, true, None);
    let Some(wv) = wavpack_stream("hybrid-float", &wav, &["-b4"]) else { return };
    check(&wv, None, 2);
}

/// A hybrid stream made with `-c` of music, silence, noise and full-scale square waves, its `.wv` decoded alone:
/// libwavpack's decode of one of its blocks differs from what the encoder reconstructed (it reports a checksum
/// error there: a few dozen samples into a silence, zeros where the encoder's reconstruction has its quantization
/// noise), where ours is the encoder's (every checksum matches). Everywhere else they are the same.
#[test]
fn hybrid_where_libwavpack_reports_an_error() {
    let src = signal(Kind::Mixed, 2, 16, 60000, 11);
    let wav = path("hybrid-mutes", "wav");
    write_wav(&wav, &src, 2, 16, 44100, false, None);
    let Some(wv) = wavpack_stream("hybrid-mutes", &wav, &["-b3", "-c"]) else { return };
    let (_, ours) = common::decode_file(&wv);
    let (_, _, (_, _, reference)) = common::wvunpack_reporting(&wv);
    assert_eq!((ours.len(), reference.len()), (src.len(), src.len()));
    let differ: Vec<usize> = (0..src.len()).filter(|&i| ours[i] != reference[i]).collect();
    assert!(differ.len() < src.len() / 1000, "{} samples differ", differ.len());
    for i in differ {
        assert!((ours[i] - src[i]).abs() < 512, "sample {i}: ours {}, the source's {}", ours[i], src[i]);
    }
}

/// Hybrid streams' `.wv` decoded alone match the source to within the noise the bitrate allows (a sanity check
/// beside the bit-exact one).
#[test]
fn hybrid_is_close_to_the_source() {
    let src = signal(Kind::Music, 2, 16, 40000, 77);
    let wav = path("hybrid-close", "wav");
    write_wav(&wav, &src, 2, 16, 44100, false, None);
    let Some(wv) = wavpack_stream("hybrid-close", &wav, &["-b4"]) else { return };
    let (_, ours) = common::decode_file(&wv);
    let err: f64 = ours.iter().zip(&src).map(|(&a, &b)| f64::from(a - b).powi(2)).sum::<f64>() / src.len() as f64;
    let sig: f64 = src.iter().map(|&a| f64::from(a).powi(2)).sum::<f64>() / src.len() as f64;
    let snr = 10.0 * (sig / err.max(1e-9)).log10();
    assert!(snr > 20.0, "SNR {snr:.1} dB");
}

#[test]
fn ffmpeg_encoder() {
    for level in [0, 1, 3, 5, 8] {
        let src = signal(Kind::Mixed, 2, 16, 40000, u64::from(level));
        let name = format!("ffmpeg{level}");
        let wav = path(&name, "wav");
        write_wav(&wav, &src, 2, 16, 44100, false, None);
        let Some(wv) = ffmpeg_stream(&name, &wav, level) else { return };
        if !common::wavpack() {
            return;
        }
        check(&wv, Some(&src), 2);
    }
    let src = signal(Kind::Music, 1, 24, 30000, 2).iter().map(|&s| s << 8).collect::<Vec<_>>();
    let wav = path("ffmpeg-s32", "wav");
    write_wav(&wav, &src, 1, 32, 48000, false, None);
    let Some(wv) = ffmpeg_stream("ffmpeg-s32", &wav, 3) else { return };
    if common::wavpack() {
        check(&wv, Some(&src), 1);
    }
}
