//! The tasks for phones (stage 15's A5 runs them on the user's phones, with the user): the foreground guard that
//! every task running the app on a phone checks first, SurfaceFlinger's frame latency (the 120 Hz check), the cold
//! start's timing. What they read of `dumpsys` and logcat is parsed by pure functions (tested on the host).

use super::{ACTIVITY, Options, PACKAGE, adb, adb_output, await_end, start_scripted};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The device's shell running `command`, its output.
fn shell(o: &Options, command: &str) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&adb_output(o, &["shell", command], None)?).into_owned())
}

/// The foreground check before a task touches a phone: an emulator is ours (none is checked); a phone whose screen
/// shows another app in use is the user's (refused).
pub(super) fn guard(o: &Options) -> Result<(), String> {
    if emulator(o) { Ok(()) } else { foreground(o) }
}

/// Whether the device is an emulator (else a phone: someone's, whose settings are left as they are).
pub(super) fn emulator(o: &Options) -> bool {
    o.serial.as_deref().is_some_and(|s| s.starts_with("emulator-"))
        || shell(o, "getprop ro.kernel.qemu").is_ok_and(|v| v.trim() == "1")
}

/// `cargo xtask android foreground`: fails if the screen is on with another app's activity resumed (neither ours
/// nor the launcher's), saying which and how long since the user last touched the phone.
pub(super) fn foreground(o: &Options) -> Result<(), String> {
    let power = shell(o, "dumpsys power")?;
    let activities = shell(o, "dumpsys activity activities")?;
    let home =
        shell(o, "cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME")?;
    let uptime = shell(o, "cat /proc/uptime")?;
    let screen = Screen {
        awake: awake(&power),
        top: top_package(&activities),
        home: home_package(&home),
        idle: user_idle(&power, uptime_ms(&uptime)),
    };
    let verdict = screen.verdict();
    match &verdict {
        Ok(why) => println!("foreground: free ({why})"),
        Err(why) => eprintln!("foreground: {why}"),
    }
    verdict.map(|_| ())
}

/// What the foreground check reads of the phone.
#[derive(Debug, Default, PartialEq)]
struct Screen {
    /// The screen on (`mWakefulness=Awake`); unknown: taken as on.
    awake: Option<bool>,
    /// The resumed activity's package.
    top: Option<String>,
    /// The launcher's package.
    home: Option<String>,
    /// Since the user last touched it.
    idle: Option<Duration>,
}

impl Screen {
    /// Free (why), or the user's (why not).
    fn verdict(&self) -> Result<String, String> {
        if self.awake == Some(false) {
            return Ok("the screen is off".into());
        }
        let idle = self.idle.map_or("unknown".to_string(), |d| format!("{} s ago", d.as_secs()));
        match &self.top {
            Some(top) if top == PACKAGE => Ok(format!("KompozR's showcase is shown; last touched {idle}")),
            Some(top) if Some(top) == self.home.as_ref() => Ok(format!("the launcher is shown; last touched {idle}")),
            Some(top) => Err(format!(
                "the screen shows {top} (last touched {idle}): someone is using the phone; not interrupting it"
            )),
            None => Err("no resumed activity found (dumpsys activity): not touching the phone".into()),
        }
    }
}

/// `dumpsys power`'s wakefulness: Awake (on), Asleep, Dozing or Dreaming (off).
fn awake(power: &str) -> Option<bool> {
    let value = power.split_whitespace().find_map(|w| w.strip_prefix("mWakefulness="))?;
    Some(value == "Awake")
}

/// The resumed activity's package in `dumpsys activity activities` ("topResumedActivity=ActivityRecord{1d1b3f2
/// u0 com.android.launcher3/.Launcher t12}"; before Android 10, "mResumedActivity: ActivityRecord{…}").
fn top_package(activities: &str) -> Option<String> {
    let line = activities
        .lines()
        .find(|l| l.contains("topResumedActivity="))
        .or_else(|| activities.lines().find(|l| l.contains("mResumedActivity")))?;
    let record = line.split_once("ActivityRecord{")?.1;
    let component = record.split_whitespace().find(|w| w.contains('/'))?;
    Some(component.split('/').next()?.to_string())
}

/// The launcher's package: `cmd package resolve-activity --brief`'s last line ("com.miui.home/.launcher.Launcher").
fn home_package(resolved: &str) -> Option<String> {
    let component = resolved.lines().map(str::trim).rfind(|l| l.contains('/'))?;
    Some(component.split('/').next()?.to_string())
}

/// `/proc/uptime`'s first number, in ms.
fn uptime_ms(uptime: &str) -> Option<u64> {
    let seconds: f64 = uptime.split_whitespace().next()?.parse().ok()?;
    Some((seconds * 1000.0) as u64)
}

/// Since the user last touched the phone, from `dumpsys power`: its display group's `lastUserActivityTime=17850
/// (11727 ms ago)` (Android 12 on), else `mLastUserActivityTime=<uptime ms>` against the uptime now.
fn user_idle(power: &str, uptime: Option<u64>) -> Option<Duration> {
    let lines = || power.lines().map(str::trim);
    let ago = lines().find_map(|l| {
        let rest = l.strip_prefix("lastUserActivityTime=")?;
        let ms = rest.split_once('(')?.1.strip_suffix("ms ago)")?;
        ms.trim().parse::<u64>().ok()
    });
    if let Some(ms) = ago {
        return Some(Duration::from_millis(ms));
    }
    let at = lines().find_map(|l| {
        let rest = l.strip_prefix("mLastUserActivityTime")?.split_once('=')?.1;
        rest.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok()
    })?;
    Some(Duration::from_millis(uptime?.saturating_sub(at)))
}

/// A TimeUtils duration ("1d2h3m4s567ms", "45s", "0") in ms.
fn duration_ms(text: &str) -> Option<u64> {
    if text == "0" {
        return Some(0);
    }
    let mut total = 0u64;
    let mut number = String::new();
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            number.push(c);
            continue;
        }
        let n: u64 = number.parse().ok()?;
        number.clear();
        let unit = match c {
            'd' => 86_400_000,
            'h' => 3_600_000,
            'm' if chars.peek() == Some(&'s') => {
                chars.next();
                1
            }
            'm' => 60_000,
            's' => 1000,
            _ => return None,
        };
        total += n * unit;
        any = true;
    }
    (any && number.is_empty()).then_some(total)
}

/// The app's SurfaceView layer in `dumpsys SurfaceFlinger --list` (where KompozR's frames are: its BLAST layer,
/// "SurfaceView[dev.kompozr.showcase/dev.kompozr.showcase.MainActivity](BLAST)#1234"), not its background's.
/// Android 16 lists each layer as "RequestedLayerState{<name> parentId=… z=…}": the name inside is what
/// `--latency` takes (with its leading hash, "9f3e5fa SurfaceView[…](BLAST)#1234").
fn app_layer(list: &str) -> Option<String> {
    let name = |l: &str| -> String {
        let l = l.trim();
        match l.strip_prefix("RequestedLayerState{") {
            Some(inner) => {
                let inner = inner.strip_suffix('}').unwrap_or(inner);
                inner.split(" parentId=").next().unwrap_or(inner).trim().to_string()
            }
            None => l.to_string(),
        }
    };
    let ours = |l: &String| l.contains(PACKAGE) && l.contains("SurfaceView") && !l.contains("Background for");
    let mut layers: Vec<String> = list.lines().map(name).filter(ours).collect();
    layers.sort_by_key(|l| !l.contains("(BLAST)"));
    layers.first().map(|l| l.to_string())
}

/// A frame in `dumpsys SurfaceFlinger --latency`: when the app wanted it shown, when it was, when it was ready
/// (ns, CLOCK_MONOTONIC).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    desired: i64,
    actual: i64,
    ready: i64,
}

/// `--latency`'s output: the display's refresh period (its first line, ns), then its last 127 frames (those not
/// yet shown, INT64_MAX, and empty slots, 0, left out).
fn parse_latency(text: &str) -> Option<(i64, Vec<Frame>)> {
    let mut lines = text.lines();
    let period: i64 = lines.next()?.trim().parse().ok()?;
    let frames = lines
        .filter_map(|l| {
            let n: Vec<i64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect();
            match n.as_slice() {
                &[desired, actual, ready] if actual > 0 && actual != i64::MAX && desired > 0 => {
                    Some(Frame { desired, actual, ready })
                }
                _ => None,
            }
        })
        .collect();
    Some((period, frames))
}

/// What the frames say: the display's rate, the frames' rate, their intervals (median, 95th percentile, the
/// longest), how many came later than a period and a half after the one before (a missed refresh).
#[derive(Debug, PartialEq)]
struct Pacing {
    refresh_hz: f64,
    frames: usize,
    fps: f64,
    median_ms: f64,
    p95_ms: f64,
    longest_ms: f64,
    late: usize,
    /// The intervals' shares (%) of one refresh, two, and three or more (a frame shown on each beat, one missed,
    /// more missed).
    shares: [f64; 3],
}

fn pacing(period: i64, frames: &[Frame]) -> Option<Pacing> {
    let mut shown: Vec<i64> = frames.iter().map(|f| f.actual).collect();
    shown.sort_unstable();
    shown.dedup();
    if shown.len() < 2 || period <= 0 {
        return None;
    }
    let mut intervals: Vec<i64> = shown.windows(2).map(|w| w[1] - w[0]).collect();
    let late = intervals.iter().filter(|&&i| 2 * i > 3 * period).count();
    let mut counts = [0usize; 3];
    for &i in &intervals {
        // (refreshes, rounded: a frame shown a little off its beat is on it)
        let refreshes = ((i as f64 / period as f64).round() as usize).clamp(1, 3);
        counts[refreshes - 1] += 1;
    }
    let shares = counts.map(|c| c as f64 * 100.0 / intervals.len() as f64);
    intervals.sort_unstable();
    let ms = |ns: i64| ns as f64 / 1e6;
    let at = |q: f64| intervals[((intervals.len() - 1) as f64 * q).round() as usize];
    let span = shown[shown.len() - 1] - shown[0];
    Some(Pacing {
        refresh_hz: 1e9 / period as f64,
        frames: shown.len(),
        fps: (shown.len() - 1) as f64 * 1e9 / span as f64,
        median_ms: ms(at(0.5)),
        p95_ms: ms(at(0.95)),
        longest_ms: ms(intervals[intervals.len() - 1]),
        late,
        shares,
    })
}

/// The app's layer, once it has one (the app started), at most 20 s.
fn wait_for_layer(o: &Options) -> Result<String, String> {
    let started = Instant::now();
    loop {
        if let Some(layer) = app_layer(&shell(o, "dumpsys SurfaceFlinger --list")?) {
            return Ok(layer);
        }
        if started.elapsed() > Duration::from_secs(20) {
            return Err("SurfaceFlinger has no layer of the app's (is it shown?)".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The layer's frames read every half second for `seconds` (each read has the last 127), merged by when they
/// were shown; the display's period.
fn frames_over(o: &Options, layer: &str, seconds: u64) -> Result<(i64, Vec<Frame>), String> {
    let command = format!("dumpsys SurfaceFlinger --latency {}", super::quoted(layer));
    let mut period = 0;
    let mut frames = BTreeMap::new();
    let started = Instant::now();
    loop {
        if let Some((p, read)) = parse_latency(&shell(o, &command)?) {
            // (the fastest the display ran at while read: a display that idles at a lower rate, as phones' do
            // once nothing moves, reports that at the end)
            period = if period > 0 && p > 0 { period.min(p) } else { p };
            for f in read {
                frames.insert(f.actual, f);
            }
        }
        if started.elapsed() >= Duration::from_secs(seconds) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok((period, frames.into_values().collect()))
}

/// `cargo xtask android latency`: the running app's frames for `--seconds`, or the app run by `--script` in real
/// time (`realtime` first: a script's virtual clock draws its frames as fast as they go, not on the display's beat),
/// its frames until it ends, at most `--seconds`.
pub(super) fn latency(o: &Options) -> Result<(), String> {
    if let Some(script) = &o.script {
        start_scripted(o, &format!("realtime; {script}"))?;
    }
    let layer = wait_for_layer(o)?;
    shell(o, &format!("dumpsys SurfaceFlinger --latency-clear {}", super::quoted(&layer)))?;
    let (period, frames) = frames_over(o, &layer, o.seconds)?;
    if o.script.is_some() {
        await_end(&Options { timeout: Duration::from_secs(o.seconds.max(60)), ..o.clone() })?;
    }
    let pacing = pacing(period, &frames).ok_or(format!("{layer}: fewer than two frames shown"))?;
    println!("{layer}:");
    println!(
        "  display {:.1} Hz; {} frames, {:.1} fps; intervals median {:.2} ms, 95% {:.2} ms, longest {:.2} ms; {} late \
         (a refresh missed); intervals of 1 refresh {:.0}%, 2 {:.0}%, 3 or more {:.0}%",
        pacing.refresh_hz,
        pacing.frames,
        pacing.fps,
        pacing.median_ms,
        pacing.p95_ms,
        pacing.longest_ms,
        pacing.late,
        pacing.shares[0],
        pacing.shares[1],
        pacing.shares[2]
    );
    Ok(())
}

/// When the system started the app's activity and how long it took to be displayed, in logcat (`-v monotonic`:
/// seconds on CLOCK_MONOTONIC, as SurfaceFlinger's times): ActivityTaskManager's "START u0 {… cmp=<ours>}" and
/// "Displayed <ours> for user 0: +523ms" (older: "Displayed <ours>: +523ms").
fn launch(log: &str) -> (Option<f64>, Option<u64>) {
    let component = ACTIVITY;
    let started = log
        .lines()
        .find(|l| l.contains("START u0") && l.contains(&format!("cmp={component}")))
        .and_then(|l| l.split_whitespace().next()?.parse::<f64>().ok());
    let displayed = log.lines().find(|l| l.contains("Displayed") && l.contains(component)).and_then(|l| {
        let shown = l.rsplit_once(": +")?.1;
        duration_ms(shown.split_whitespace().next()?)
    });
    (started, displayed)
}

/// `cargo xtask android cold-start`: the app force-stopped and started `--runs` times; each start's time to the
/// activity displayed (the system's measure: its window's first draw) and to KompozR's first frame on its surface
/// (SurfaceFlinger's first frame of the app's layer, from the start's log line); their medians.
pub(super) fn cold_start(o: &Options) -> Result<(), String> {
    let mut displayed = Vec::new();
    let mut first_frames = Vec::new();
    for run in 1..=o.runs {
        adb(o, &["shell", "am", "force-stop", PACKAGE])?;
        // (Settled: nothing of the last run still going.)
        std::thread::sleep(Duration::from_secs(2));
        adb(o, &["logcat", "-c"])?;
        adb(o, &["shell", "am", "start", "-n", ACTIVITY])?;
        let layer = wait_for_layer(o)?;
        let (_, frames) = frames_over(o, &layer, 3)?;
        let log = String::from_utf8_lossy(&adb_output(o, &["logcat", "-d", "-v", "monotonic"], None)?).into_owned();
        let (started, shown) = launch(&log);
        let first = frames.iter().map(|f| f.actual).min();
        let first_ms = match (started, first) {
            (Some(s), Some(f)) => Some((f as f64 / 1e6 - s * 1000.0).max(0.0) as u64),
            _ => None,
        };
        let shown_text = shown.map_or("?".into(), |ms| format!("{ms} ms"));
        let first_text = first_ms.map_or("?".into(), |ms| format!("{ms} ms"));
        println!("run {run}: displayed {shown_text}, KompozR's first frame {first_text}");
        displayed.extend(shown);
        first_frames.extend(first_ms);
    }
    adb(o, &["shell", "am", "force-stop", PACKAGE])?;
    let median = |v: &mut Vec<u64>| {
        v.sort_unstable();
        v.get(v.len() / 2).copied()
    };
    match (median(&mut displayed), median(&mut first_frames)) {
        (Some(d), first) => {
            let first = first.map_or("?".into(), |ms| format!("{ms} ms"));
            println!("median of {}: displayed {d} ms, KompozR's first frame {first}", o.runs);
            Ok(())
        }
        (None, _) => Err("no start was measured (logcat has no \"Displayed\" line of the app's)".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_foreground_is_read_from_dumpsys() {
        let activities = "  ResumedActivity: …\n  topResumedActivity=ActivityRecord{1d1b3f2 u0 \
                          com.whatsapp/.HomeActivity t12}\n";
        assert_eq!(top_package(activities).as_deref(), Some("com.whatsapp"));
        let old = "    mResumedActivity: ActivityRecord{9a2 u0 com.android.launcher3/.Launcher t1}\n";
        assert_eq!(top_package(old).as_deref(), Some("com.android.launcher3"));
        assert_eq!(top_package("nothing\n"), None);
        let home = "priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=false\n\
                    com.miui.home/.launcher.Launcher\n";
        assert_eq!(home_package(home).as_deref(), Some("com.miui.home"));
        assert_eq!(awake("  mWakefulness=Awake\n  mWakefulnessChanging=false\n"), Some(true));
        assert_eq!(awake("  mWakefulness=Asleep\n"), Some(false));
        assert_eq!(awake("  mWakefulness=Dozing\n"), Some(false));
        assert_eq!(uptime_ms("12345.67 40000.00\n"), Some(12_345_670));
        let power = " mLastUserActivityTime(excludingAttention)=12000000\n";
        assert_eq!(user_idle(power, Some(12_045_000)), Some(Duration::from_secs(45)));
        let newer = " mLastUserActivityTime(excludingAttention)=17850\n  lastUserActivityTime=17850 (11727 ms ago)\n";
        assert_eq!(user_idle(newer, None), Some(Duration::from_millis(11_727)));
        assert_eq!(duration_ms("1d2h3m4s5ms"), Some(93_784_005));
        assert_eq!(duration_ms("523ms"), Some(523));
        assert_eq!(duration_ms("0"), Some(0));
        assert_eq!(duration_ms("12x"), None);
        assert_eq!(duration_ms("12"), None);
    }

    #[test]
    fn the_phone_is_left_alone_while_another_app_is_used() {
        let screen = |awake, top: &str| Screen {
            awake,
            top: Some(top.to_string()),
            home: Some("com.miui.home".into()),
            idle: Some(Duration::from_secs(3)),
        };
        assert!(screen(Some(true), "com.whatsapp").verdict().unwrap_err().contains("com.whatsapp"));
        assert!(screen(None, "com.whatsapp").verdict().is_err());
        assert!(screen(Some(false), "com.whatsapp").verdict().is_ok());
        assert!(screen(Some(true), "com.miui.home").verdict().is_ok());
        assert!(screen(Some(true), PACKAGE).verdict().is_ok());
        assert!(Screen { awake: Some(true), ..Screen::default() }.verdict().is_err());
    }

    #[test]
    fn frame_latency_is_read_and_paced() {
        let list = "Display 0 (HWC display 0): …\nBackground for SurfaceView[dev.kompozr.showcase/dev.kompozr.\
                    showcase.MainActivity]#120\nSurfaceView[dev.kompozr.showcase/dev.kompozr.showcase.MainActivity]\
                    #118\nSurfaceView[dev.kompozr.showcase/dev.kompozr.showcase.MainActivity](BLAST)#119\n\
                    com.android.systemui/StatusBar#40\n";
        assert_eq!(
            app_layer(list).as_deref(),
            Some("SurfaceView[dev.kompozr.showcase/dev.kompozr.showcase.MainActivity](BLAST)#119")
        );
        assert_eq!(app_layer("com.android.systemui/StatusBar#40\n"), None);
        // Android 16's list (a Xiaomi 14 Ultra's).
        let list16 = "RequestedLayerState{Background for 9f3e5fa SurfaceView[dev.kompozr.showcase/dev.kompozr.\
                      showcase.MainActivity]#19139 parentId=19137 relativeParentId=19134 z=-2147483648}\n\
                      RequestedLayerState{9f3e5fa SurfaceView[dev.kompozr.showcase/dev.kompozr.showcase.MainActivity]\
                      #19137 parentId=19136 relativeParentId=19134 z=-2}\n\
                      RequestedLayerState{9f3e5fa SurfaceView[dev.kompozr.showcase/dev.kompozr.showcase.MainActivity]\
                      (BLAST)#19138 parentId=19137}\n";
        assert_eq!(
            app_layer(list16).as_deref(),
            Some("9f3e5fa SurfaceView[dev.kompozr.showcase/dev.kompozr.showcase.MainActivity](BLAST)#19138")
        );
        // 120 Hz: frames each period, one refresh missed (two periods), one pending, empty slots.
        let p = 8_333_333;
        let mut text = format!("{p}\n0 0 0\n");
        for (i, at) in [0, 1, 2, 4, 5].iter().enumerate() {
            let shown = 1_000_000_000 + at * p;
            text += &format!("{} {} {}\n", shown - 100, shown, shown - 2_000_000 + i as i64);
        }
        text += &format!("1300000000 {} 1299000000\n", i64::MAX);
        let (period, frames) = parse_latency(&text).unwrap();
        assert_eq!(period, p);
        assert_eq!(frames.len(), 5);
        assert_eq!(frames[0], Frame { desired: 999_999_900, actual: 1_000_000_000, ready: 998_000_000 });
        let paced = pacing(period, &frames).unwrap();
        assert!((paced.refresh_hz - 120.0).abs() < 0.01, "{paced:?}");
        assert_eq!((paced.frames, paced.late), (5, 1));
        assert!((paced.median_ms - 8.333).abs() < 0.01 && (paced.longest_ms - 16.667).abs() < 0.01, "{paced:?}");
        assert!((paced.fps - 4.0 * 120.0 / 5.0).abs() < 0.01, "{paced:?}");
        assert_eq!(paced.shares, [75.0, 25.0, 0.0]);
        assert!(pacing(p, &frames[..1]).is_none());
    }

    #[test]
    fn a_launch_is_read_from_logcat() {
        let log = "   1234.567  640  700 I ActivityTaskManager: START u0 {act=android.intent.action.MAIN flg=0x10000000 \
                   cmp=dev.kompozr.showcase/.MainActivity} with LAUNCH_SINGLE_TOP from uid 2000\n\
                   1235.100  640  690 I ActivityTaskManager: Displayed dev.kompozr.showcase/.MainActivity for user 0: \
                   +523ms\n";
        assert_eq!(launch(log), (Some(1234.567), Some(523)));
        let older = "1.0 1 1 I ActivityTaskManager: Displayed dev.kompozr.showcase/.MainActivity: +1s20ms\n";
        assert_eq!(launch(older), (None, Some(1020)));
    }
}
