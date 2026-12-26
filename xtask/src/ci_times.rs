//! (stage 20) CI's times per kind of change, held to the targets of `xtask/ci-times.txt` (the change-based selection's
//! budget: `cargo xtask affected`).
//!
//! The file's lines:
//! - `before <job> <median> <max> <runs>`: a job's minutes on full runs before the selection (CI's jobs as GitHub
//!   names them: `features (1)`, `packages / android`), the runs named in its comments;
//! - `before-run <wall> <runner>`: those runs' median wall-clock and runner minutes;
//! - `assume <job> <minutes>`: a job without a `before` (new with the selection): its median on later runs (a
//!   matrix's each, as GitHub names them: `windows-tests (core)`);
//! - `target <kind> <wall> <runner>`: a kind of change's budget, the kinds of [`crate::affected::Selection::kind`]
//!   (`full`, `platform`, `packages`, `docs`, `other`).
//!
//! `cargo xtask affected` estimates a selection's time from the `before` medians (the wall: the longest chain of jobs,
//! the changes job first; the runner: the sum), against its kind's target. `cargo xtask affected --times <jobs.json>
//! --kind <kind>` measures a run (`gh run view <id> --json jobs`: the first job's start to the last one's end; the jobs'
//! minutes summed) against the target. A runner's queue and load are noise, so an excess fails only when it is repeated,
//! as the budgets' build time does (budget_history.rs): over the target is a warning (`::warning::`), and a failure
//! when the run of the same kind before it on the branch (or this run's earlier attempt) was over too — the wall and
//! the runner minutes each on their own (`ci-times <kind> wall`, `ci-times <kind> runner`). CI's ci-times job runs it
//! last, prints each measurement as the notice the next run reads, and puts the numbers in the run's summary.

use crate::budget_history::{Measure, Verdict};
use kompoz_api_index::json::Json;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

pub(crate) const FILE: &str = "xtask/ci-times.txt";

/// Jobs that start only after another (besides the changes job): their wall time adds to its.
pub(crate) const CHAINS: &[(&str, &str)] = &[("android-emulator", "android")];

#[derive(Debug, Clone, Default)]
pub(crate) struct Times {
    /// A job's runs (a matrix's each) and their median minutes.
    pub before: BTreeMap<String, f64>,
    pub before_run: Option<(f64, f64)>,
    pub assume: BTreeMap<String, f64>,
    /// A kind's wall and runner minutes.
    pub targets: BTreeMap<String, (f64, f64)>,
}

/// The job of a run's name: `features (1)` → `features`, `packages / android` → `packages`.
pub(crate) fn job_of(run_name: &str) -> &str {
    run_name.split(" (").next().unwrap_or(run_name).split(" / ").next().unwrap_or(run_name)
}

impl Times {
    pub(crate) fn read(root: &Path) -> Result<Times, String> {
        Times::parse(&std::fs::read_to_string(root.join(FILE)).map_err(|e| format!("{FILE}: {e}"))?)
    }

    pub(crate) fn parse(text: &str) -> Result<Times, String> {
        let mut times = Times::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let bad = || format!("{FILE}:{}: {line:?}", n + 1);
            let number = |s: &str| s.parse::<f64>().map_err(|_| bad());
            // (a job's name may have spaces: `features (1)`; the numbers are the line's last words)
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["before-run", wall, runner] => times.before_run = Some((number(wall)?, number(runner)?)),
                ["before", .., median, _max, _runs] if words.len() >= 5 => {
                    times.before.insert(words[1..words.len() - 3].join(" "), number(median)?);
                }
                ["assume", .., minutes] if words.len() >= 3 => {
                    times.assume.insert(words[1..words.len() - 1].join(" "), number(minutes)?);
                }
                ["target", kind, wall, runner] => {
                    times.targets.insert(kind.to_string(), (number(wall)?, number(runner)?));
                }
                _ => return Err(bad()),
            }
        }
        Ok(times)
    }

    /// A job's minutes: its wall (its longest run) and runner (its runs summed) time.
    pub(crate) fn job(&self, job: &str) -> (f64, f64) {
        let runs_of = |times: &BTreeMap<String, f64>| -> Vec<f64> {
            times.iter().filter(|(name, _)| job_of(name) == job).map(|(_, m)| *m).collect()
        };
        let mut runs = runs_of(&self.before);
        if runs.is_empty() {
            runs = runs_of(&self.assume);
        }
        (runs.iter().copied().fold(0.0, f64::max), runs.iter().sum())
    }

    /// The selection's estimate: the wall (the longest chain: the changes job, a job's predecessor, the job) and the
    /// runner minutes.
    pub(crate) fn estimate(&self, jobs: &[&str]) -> (f64, f64) {
        let start = self.job("changes").0;
        let mut wall: f64 = 0.0;
        let mut runner = 0.0;
        for job in jobs {
            let (w, r) = self.job(job);
            runner += r;
            if *job == "changes" {
                continue;
            }
            let before: f64 = CHAINS.iter().filter(|(j, _)| j == job).map(|(_, b)| self.job(b).0).sum();
            // (ci-ok and ci-times wait for every other job)
            let w = if matches!(*job, "ci-ok" | "ci-times") { 0.0 } else { w };
            wall = wall.max(before + w);
        }
        (start + wall + self.job("ci-ok").0 + self.job("ci-times").0, runner)
    }
}

/// Seconds since 1970 of `YYYY-MM-DDTHH:MM:SSZ`.
pub(crate) fn seconds(iso: &str) -> Option<i64> {
    let (date, time) = iso.trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|s| s.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|s| s.split('.').next().and_then(|s| s.parse::<i64>().ok()));
    let (h, min, s) = (t.next()??, t.next()??, t.next()??);
    // (days from the civil date: Howard Hinnant's algorithm)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + min * 60 + s)
}

/// A run's wall and runner minutes from `gh run view --json jobs` (the jobs that ran: started and completed).
pub(crate) fn measure(run: &Json) -> Option<(f64, f64)> {
    let mut first = i64::MAX;
    let mut last = i64::MIN;
    let mut runner = 0;
    for job in run.get("jobs").as_array() {
        let (Some(start), Some(end)) =
            (job.get("startedAt").as_str().and_then(seconds), job.get("completedAt").as_str().and_then(seconds))
        else {
            continue;
        };
        // (a job not run: GitHub's zero time, or no time)
        if start <= 0 || end < start {
            continue;
        }
        first = first.min(start);
        last = last.max(end);
        runner += end - start;
    }
    (first <= last).then(|| ((last - first) as f64 / 60.0, runner as f64 / 60.0))
}

/// A run's times against its kind's target, each decided by `judge` (on CI [`crate::budget_history::judge`]): the
/// report (for the summary, with `::warning::` lines where over once), and the repeated excesses (failures).
pub(crate) fn check_run(
    times: &Times,
    run: &Json,
    kind: &str,
    judge: impl Fn(&Measure) -> Verdict,
) -> Result<(String, Vec<String>), String> {
    let (wall, runner) = measure(run).ok_or("ci-times: no job of the run has its times")?;
    let (target_wall, target_runner) =
        *times.targets.get(kind).ok_or_else(|| format!("{FILE}: no target for the kind {kind:?}"))?;
    let mut out = String::new();
    let mut failures = Vec::new();
    let _ = writeln!(
        out,
        "CI's time ({kind}): wall {wall:.0} min (target {target_wall:.0}), runner {runner:.0} min (target {target_runner:.0})"
    );
    for (what, minutes, target) in [("wall", wall, target_wall), ("runner", runner, target_runner)] {
        // (whole minutes, as the summary says them)
        let m = Measure { key: format!("ci-times {kind} {what}"), value: minutes.round(), limit: target };
        let over = format!("CI's {what} time {minutes:.0} min is over the {kind} target {target:.0} ({FILE})");
        match judge(&m) {
            Verdict::Within => {}
            Verdict::Warning(why) => {
                let _ = writeln!(out, "::warning::{over}: {why}");
            }
            Verdict::Failure(why) => {
                let _ = writeln!(out, "{over}, {why}: a repeated excess");
                failures.push(format!("{over}, {why}: a repeated excess"));
            }
        }
    }
    Ok((out, failures))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_has_every_kind_and_real_jobs() {
        let times = Times::read(&crate::workspace()).unwrap();
        for kind in ["full", "platform", "packages", "docs", "other"] {
            assert!(times.targets.contains_key(kind), "{FILE}: no target for {kind}");
        }
        for name in times.before.keys().chain(times.assume.keys()) {
            let job = job_of(name);
            assert!(crate::affected::JOBS.iter().any(|j| j.name == job), "{FILE}: no job {job} ({name})");
        }
        // Every job has a time, measured or assumed.
        for job in crate::affected::JOBS {
            let runs = times.before.keys().chain(times.assume.keys()).any(|n| job_of(n) == job.name);
            assert!(runs, "{FILE}: no time for {}", job.name);
        }
    }

    #[test]
    fn times_are_read() {
        assert_eq!(seconds("1970-01-02T00:00:10Z"), Some(86410));
        assert_eq!(seconds("2026-12-20T04:36:37Z").unwrap() - seconds("2026-12-20T04:30:00Z").unwrap(), 397);
        assert_eq!(job_of("features (1)"), "features");
        assert_eq!(job_of("packages / android"), "packages");
        let run = kompoz_api_index::json::parse(
            r#"{"jobs":[{"name":"a","startedAt":"2026-12-20T04:00:00Z","completedAt":"2026-12-20T04:10:00Z"},
                {"name":"b","startedAt":"2026-12-20T04:05:00Z","completedAt":"2026-12-20T04:35:00Z"},
                {"name":"c","startedAt":"0001-01-01T00:00:00Z","completedAt":"0001-01-01T00:00:00Z"}]}"#,
        )
        .unwrap();
        assert_eq!(measure(&run), Some((35.0, 40.0)));
        // (the history as each case has it: none before, within before, over before)
        let none: fn(&Measure) -> Verdict = |m| crate::budget_history::decide(m, Ok(None));
        let within: fn(&Measure) -> Verdict = |m| crate::budget_history::decide(m, Ok(Some((false, "run 1".into()))));
        let over: fn(&Measure) -> Verdict = |m| crate::budget_history::decide(m, Ok(Some((true, "run 1".into()))));
        let times = Times::parse("target docs 40 50\n").unwrap();
        let (report, failures) = check_run(&times, &run, "docs", over).unwrap();
        assert!(!report.contains("::warning::") && failures.is_empty());
        let times = Times::parse("target docs 10 10\n").unwrap();
        for once in [none, within] {
            let (report, failures) = check_run(&times, &run, "docs", once).unwrap();
            assert_eq!(report.matches("::warning::").count(), 2);
            assert!(failures.is_empty());
        }
        let (_, failures) = check_run(&times, &run, "docs", over).unwrap();
        assert_eq!(failures.len(), 2);
        assert!(failures[0].contains("wall") && failures[1].contains("runner"));
        // (only the runner minutes over)
        let times = Times::parse("target docs 40 10\n").unwrap();
        assert_eq!(check_run(&times, &run, "docs", over).unwrap().1.len(), 1);
    }

    #[test]
    fn estimates_follow_chains() {
        let times = Times::parse(
            "before android 60 60 1\nbefore android-emulator 30 30 1\nbefore features (1) 2 2 1\n\
             before features (2) 3 3 1\nassume changes 3\nassume ci-ok 0\nassume ci-times 0\n\
             assume shards (1) 20\nassume shards (2) 25\n",
        )
        .unwrap();
        assert_eq!(times.estimate(&["changes", "android", "android-emulator", "features", "ci-ok"]), (93.0, 98.0));
        // (a matrix's runs assumed each: the longest its wall, their sum its runner minutes)
        assert_eq!(times.job("shards"), (25.0, 45.0));
    }
}
