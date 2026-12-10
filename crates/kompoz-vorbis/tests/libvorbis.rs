//! Streams encoded by libvorbis (and by ffmpeg's own Vorbis encoder), decoded by ours and by libvorbis (through
//! ffmpeg, as floats), compared sample by sample after aligning them (ffmpeg trims the stream's ends by the
//! granule positions). The target is libvorbis's float decode to rounding: a largest difference below 1e-5.

mod common;

/// The channel layouts ffmpeg gives Vorbis's 1 to 8 channels.
const LAYOUTS: [&str; 8] = ["mono", "stereo", "3.0", "quad", "5.0", "5.1", "6.1", "7.1"];

/// What a test stream sounds like; each channel differs (so a wrong channel order shows).
#[derive(Clone, Copy)]
enum Signal {
    Tone,
    Noise,
    Silence,
    /// Clicks over a quiet tone: short blocks.
    Transients,
    /// A sweep, noise and clicks.
    Mixed,
}

fn expression(signal: Signal, channel: usize) -> String {
    let f = 220 + 110 * channel;
    let tone = format!("0.5*sin(2*PI*{f}*t)");
    let noise = format!("0.4*(2*random({channel})-1)");
    let clicks =
        format!("if(lt(mod(t+{:.3},0.3),0.008),0.8*sin(2*PI*2500*t),0.03*sin(2*PI*{f}*t))", 0.037 * channel as f64);
    match signal {
        Signal::Tone => tone,
        Signal::Noise => noise,
        Signal::Silence => "0".into(),
        Signal::Transients => clicks,
        Signal::Mixed => format!("0.3*sin(2*PI*({f}+1500*t)*t)+0.5*{noise}*lt(mod(t,0.7),0.2)+{clicks}"),
    }
}

/// The lavfi source of `signal` on `channels` channels at `rate` Hz, `seconds` long.
fn source(signal: Signal, channels: usize, rate: u32, seconds: f32) -> String {
    let exprs: Vec<String> = (0..channels).map(|c| expression(signal, c)).collect();
    format!("aevalsrc=exprs='{}':c={}:s={rate}:d={seconds}", exprs.join("|"), LAYOUTS[channels - 1])
}

/// Makes the stream, decodes it both ways and compares; returns a line of the results.
fn check(name: &str, signal: Signal, channels: usize, rate: u32, encoder: &[&str]) -> Option<(String, bool)> {
    let src = source(signal, channels, rate, 2.0);
    let mut args = vec!["-f", "lavfi", "-i", &src];
    args.extend_from_slice(encoder);
    let path = common::stream(name, &args)?;
    let (decoder, ours) = common::decode_file(&path);
    assert_eq!(decoder.channels(), channels, "{name}");
    assert_eq!(decoder.sample_rate(), rate, "{name}");
    let reference = common::reference(&path, channels);
    let c = common::compare(&ours, &reference, channels);
    // The channel order also checked against ffmpeg's own decoder (another implementation: a looser bound).
    let native = common::compare(&ours, &common::decode_with(&path, "vorbis"), channels);
    let silent = matches!(signal, Signal::Silence);
    let ok = c.max_difference < 1e-5 && native.max_difference < 1e-3 && (silent || c.peak > 0.01);
    let (short, long) = decoder.block_sizes();
    Some((
        format!(
            "{name:<24} {channels} ch {rate:>6} Hz blocks {short}/{long}: {} frames, max difference {:.2e}, SNR {:>5.1} dB, peak {:.3} (ffmpeg's decoder: {:.1e}){}",
            c.frames,
            c.max_difference,
            c.snr,
            c.peak,
            native.max_difference,
            if ok { "" } else { "  <-- FAILS" }
        ),
        ok,
    ))
}

fn run(cases: &[(String, Signal, usize, u32, Vec<&str>)]) {
    let mut failed = Vec::new();
    for (name, signal, channels, rate, encoder) in cases {
        let Some((line, ok)) = check(name, *signal, *channels, *rate, encoder) else { return };
        println!("{line}");
        if !ok {
            failed.push(name.clone());
        }
    }
    assert!(failed.is_empty(), "these streams differ from libvorbis's decode: {failed:?}");
}

#[test]
fn qualities() {
    let qualities = ["-1", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
    let cases: Vec<_> = qualities
        .iter()
        .map(|&q| (format!("quality{q}"), Signal::Mixed, 2, 44100, vec!["-c:a", "libvorbis", "-q:a", q]))
        .collect();
    run(&cases);
}

#[test]
fn bitrates() {
    let mut cases: Vec<_> = ["45k", "64k", "128k", "192k", "320k", "500k"]
        .iter()
        .map(|&b| (format!("bitrate{b}"), Signal::Mixed, 2, 44100, vec!["-c:a", "libvorbis", "-b:a", b]))
        .collect();
    cases.push(("bitrate32k-mono".into(), Signal::Mixed, 1, 44100, vec!["-c:a", "libvorbis", "-b:a", "32k"]));
    cases.push(("bitrate16k-mono".into(), Signal::Mixed, 1, 22050, vec!["-c:a", "libvorbis", "-b:a", "16k"]));
    run(&cases);
}

#[test]
fn channels() {
    let mut cases: Vec<_> = (1..=8)
        .map(|c| (format!("channels{c}"), Signal::Transients, c, 48000, vec!["-c:a", "libvorbis", "-q:a", "3"]))
        .collect();
    cases.extend(
        (1..=8).map(|c| (format!("channels{c}-tone"), Signal::Tone, c, 44100, vec!["-c:a", "libvorbis", "-q:a", "6"])),
    );
    run(&cases);
}

#[test]
fn rates() {
    let cases: Vec<_> = [8000, 11025, 22050, 32000, 44100, 48000, 96000, 192000]
        .iter()
        .enumerate()
        .map(|(i, &r)| (format!("rate{r}"), Signal::Mixed, 1 + i % 2, r, vec!["-c:a", "libvorbis", "-q:a", "4"]))
        .collect();
    run(&cases);
}

#[test]
fn signals() {
    let cases = vec![
        ("noise-q0".to_string(), Signal::Noise, 2, 44100, vec!["-c:a", "libvorbis", "-q:a", "0"]),
        ("noise-q9".to_string(), Signal::Noise, 2, 44100, vec!["-c:a", "libvorbis", "-q:a", "9"]),
        ("silence".to_string(), Signal::Silence, 2, 44100, vec!["-c:a", "libvorbis"]),
        ("transients-q-1".to_string(), Signal::Transients, 1, 44100, vec!["-c:a", "libvorbis", "-q:a", "-1"]),
        ("transients-q10".to_string(), Signal::Transients, 2, 44100, vec!["-c:a", "libvorbis", "-q:a", "10"]),
        ("tone-q2".to_string(), Signal::Tone, 1, 22050, vec!["-c:a", "libvorbis", "-q:a", "2"]),
    ];
    run(&cases);
}

/// ffmpeg's own (experimental) encoder: other floor and residue settings than libvorbis's.
#[test]
fn ffmpeg_encoder() {
    let native = vec!["-c:a", "vorbis", "-strict", "-2"];
    let cases = vec![
        ("native-tone".to_string(), Signal::Tone, 2, 44100, native.clone()),
        ("native-noise".to_string(), Signal::Noise, 2, 48000, native.clone()),
        ("native-transients".to_string(), Signal::Transients, 2, 44100, native.clone()),
        ("native-mixed".to_string(), Signal::Mixed, 2, 22050, native.clone()),
        ("native-mixed-q".to_string(), Signal::Mixed, 2, 44100, [native.as_slice(), &["-q:a", "8"]].concat()),
    ];
    run(&cases);
}
