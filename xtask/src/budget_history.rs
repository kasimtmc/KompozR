//! (stage 20) A noisy budget's repeated excess: the release build's time (budgets.rs) and CI's times per kind of
//! change (ci_times.rs) fail only when the measurement before was over its limit too, so one loaded runner never
//! breaks CI, and a real slowdown does on its second run.
//!
//! Each measurement is kept where GitHub keeps a run's results: CI prints it as a notice annotation of its job
//! (`::notice title=kompoz-budget::<key>: <value> over|within <limit>`, [`notice`]), which stays with the job's check
//! run as long as the run does (no cache to be evicted, no artifact to expire, nothing to download). A measurement over
//! its limit then asks for the one before of the same key ([`previous`], through the API with `gh api`, the job's
//! `GH_TOKEN` and `actions: read` and `checks: read`): this run's earlier attempts first (a job re-run after a failure
//! measures again), then the workflow's earlier runs on the same branch, newest first, up to [`RUNS`] of them, each
//! the job of the same name (`GITHUB_JOB`) and its annotations. A run in which the step didn't run (another change's
//! selection) has no notice of the key and is passed over.
//!
//! The decision ([`Verdict`]): over now and over before is a failure; over now and within before, or no measurement
//! before (a new branch's first run), or the history not readable (the API down, no token) is a warning; within is
//! nothing. Off CI (a machine of one's own: no history) an excess is a warning.

use kompoz_api_index::json::{self, Json};
use std::process::Command;

/// The annotations' title, which the history looks for.
pub(crate) const TITLE: &str = "kompoz-budget";

/// The earlier runs looked into for the measurement before.
pub(crate) const RUNS: usize = 15;

/// A measurement of a key against its limit.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Measure {
    /// What was measured, the same text in every run (`build-seconds counter x86_64-unknown-linux-gnu`).
    pub key: String,
    pub value: f64,
    pub limit: f64,
}

impl Measure {
    pub(crate) fn over(&self) -> bool {
        self.value > self.limit
    }
}

/// The notice CI prints for a measurement (the line the history reads back).
pub(crate) fn notice(m: &Measure) -> String {
    format!("::notice title={TITLE}::{}", message(m))
}

/// A notice's message: `<key>: <value> over|within <limit>`.
pub(crate) fn message(m: &Measure) -> String {
    format!("{}: {} {} {}", m.key, number(m.value), if m.over() { "over" } else { "within" }, number(m.limit))
}

fn number(n: f64) -> String {
    if n.fract() == 0.0 { format!("{n:.0}") } else { format!("{n:.1}") }
}

/// A notice's message read: its key and whether it was over.
pub(crate) fn read(message: &str) -> Option<(String, bool)> {
    let (key, rest) = message.trim().rsplit_once(": ")?;
    let words: Vec<&str> = rest.split_whitespace().collect();
    let over = match words[..] {
        [value, word, limit] if value.parse::<f64>().is_ok() && limit.parse::<f64>().is_ok() => word,
        _ => return None,
    };
    match over {
        "over" => Some((key.to_string(), true)),
        "within" => Some((key.to_string(), false)),
        _ => None,
    }
}

/// What is decided of a measurement.
#[derive(Debug, PartialEq)]
pub(crate) enum Verdict {
    Within,
    /// Over now, and not before (or not known): a warning, the reason after.
    Warning(String),
    /// Over now and before: a failure, where the one before was.
    Failure(String),
}

/// A measurement decided from the one before ([`previous`]'s answer).
pub(crate) fn decide(m: &Measure, before: Result<Option<(bool, String)>, String>) -> Verdict {
    if !m.over() {
        return Verdict::Within;
    }
    match before {
        Ok(Some((true, place))) => Verdict::Failure(format!("over before too ({place})")),
        Ok(Some((false, place))) => Verdict::Warning(format!("within before ({place}): a failure if the next is over")),
        Ok(None) => Verdict::Warning("no measurement before on this branch: a failure if the next is over".into()),
        Err(why) => Verdict::Warning(format!("the measurement before not read ({why}): a warning only")),
    }
}

/// A measurement decided on CI from the history (the notice printed first, so that the next run reads it), or off CI
/// a warning when over.
pub(crate) fn judge(m: &Measure) -> Verdict {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return decide(m, Err("not on CI: no history".into()));
    }
    println!("{}", notice(m));
    if !m.over() {
        return Verdict::Within;
    }
    let job = std::env::var("GITHUB_JOB").unwrap_or_default();
    decide(m, previous(&job, &m.key))
}

/// `gh api <path>` read as JSON.
fn api(path: &str) -> Result<Json, String> {
    let out = Command::new("gh").args(["api", path]).output().map_err(|e| format!("gh api: {e}"))?;
    if !out.status.success() {
        return Err(format!("gh api {path}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    json::parse(&String::from_utf8_lossy(&out.stdout))
}

fn env(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("no {name}"))
}

/// The measurement of `key` before this one, in the job named `job`: whether it was over, and where it was (the
/// module's documentation says where it is looked for). None where no earlier run of the branch measured it.
pub(crate) fn previous(job: &str, key: &str) -> Result<Option<(bool, String)>, String> {
    let repo = env("GITHUB_REPOSITORY")?;
    let run: u64 = env("GITHUB_RUN_ID")?.parse().map_err(|_| "GITHUB_RUN_ID isn't a number")?;
    let attempt: u64 = env("GITHUB_RUN_ATTEMPT").unwrap_or_else(|_| "1".into()).parse().unwrap_or(1);
    // (this run's earlier attempts, the latest first)
    for a in (1..attempt).rev() {
        let jobs = api(&format!("repos/{repo}/actions/runs/{run}/attempts/{a}/jobs?per_page=100"))?;
        if let Some(over) = in_jobs(&jobs, job, key)? {
            return Ok(Some((over, format!("run {run}, attempt {a}"))));
        }
    }
    let this = api(&format!("repos/{repo}/actions/runs/{run}"))?;
    let branch = this.get("head_branch").as_str().ok_or("the run has no branch")?.to_string();
    let workflow = this.get("workflow_id").as_f64().ok_or("the run has no workflow")? as u64;
    let runs = api(&format!("repos/{repo}/actions/workflows/{workflow}/runs?branch={}&per_page=50", query(&branch)))?;
    let mut earlier: Vec<u64> = runs
        .get("workflow_runs")
        .as_array()
        .iter()
        .filter_map(|r| r.get("id").as_f64().map(|id| id as u64))
        .filter(|id| *id < run)
        .collect();
    earlier.sort_unstable_by(|a, b| b.cmp(a));
    for id in earlier.into_iter().take(RUNS) {
        let jobs = api(&format!("repos/{repo}/actions/runs/{id}/jobs?per_page=100"))?;
        if let Some(over) = in_jobs(&jobs, job, key)? {
            return Ok(Some((over, format!("run {id}"))));
        }
    }
    Ok(None)
}

/// A branch's name as a query's value (`/` and the like percent-encoded).
fn query(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The key's notice in a run's job named `job` (`…/jobs`' answer): whether it was over.
fn in_jobs(jobs: &Json, job: &str, key: &str) -> Result<Option<bool>, String> {
    let Some(found) = jobs.get("jobs").as_array().iter().find(|j| j.get("name").as_str() == Some(job)) else {
        return Ok(None);
    };
    let Some(url) = found.get("check_run_url").as_str() else { return Ok(None) };
    let path = url.split_once("://").map_or(url, |(_, rest)| rest.split_once('/').map_or(rest, |(_, p)| p));
    let annotations = api(&format!("{path}/annotations?per_page=100"))?;
    Ok(in_annotations(&annotations, key))
}

/// The key's notice among a check run's annotations: whether it was over (the last one, if it has several).
fn in_annotations(annotations: &Json, key: &str) -> Option<bool> {
    annotations
        .as_array()
        .iter()
        .filter(|a| a.get("title").as_str() == Some(TITLE))
        .filter_map(|a| read(a.get("message").as_str()?))
        .filter(|(k, _)| k == key)
        .map(|(_, over)| over)
        .next_back()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(value: f64, limit: f64) -> Measure {
        Measure { key: "build-seconds counter x86_64-unknown-linux-gnu".into(), value, limit }
    }

    #[test]
    fn notices_are_read_back() {
        let over = m(300.0, 265.5);
        assert_eq!(
            notice(&over),
            "::notice title=kompoz-budget::build-seconds counter x86_64-unknown-linux-gnu: 300 over 265.5"
        );
        assert_eq!(read(&message(&over)), Some((over.key.clone(), true)));
        assert_eq!(read(&message(&m(100.0, 265.0))), Some((over.key.clone(), false)));
        // (a key with a colon in it, and what isn't a notice of ours)
        assert_eq!(read("ci-times full: wall: 250 over 240"), Some(("ci-times full: wall".into(), true)));
        assert_eq!(read("something else: entirely"), None);
        assert_eq!(read("k: 1 maybe 2"), None);
    }

    #[test]
    fn repeated_excess_fails_once_does_not() {
        assert_eq!(decide(&m(100.0, 265.0), Ok(Some((true, "run 1".into())))), Verdict::Within);
        assert!(matches!(decide(&m(300.0, 265.0), Ok(Some((true, "run 1".into())))), Verdict::Failure(_)));
        assert!(matches!(decide(&m(300.0, 265.0), Ok(Some((false, "run 1".into())))), Verdict::Warning(_)));
        assert!(matches!(decide(&m(300.0, 265.0), Ok(None)), Verdict::Warning(_)));
        assert!(matches!(decide(&m(300.0, 265.0), Err("no token".into())), Verdict::Warning(_)));
    }

    #[test]
    fn the_keys_notice_is_found_among_annotations() {
        let annotations = json::parse(
            r#"[{"title":"budgets","message":"a warning"},
                {"title":"kompoz-budget","message":"ci-times docs wall: 12 over 10"},
                {"title":"kompoz-budget","message":"build-seconds counter x86_64-unknown-linux-gnu: 200 within 265"}]"#,
        )
        .unwrap();
        assert_eq!(in_annotations(&annotations, "ci-times docs wall"), Some(true));
        assert_eq!(in_annotations(&annotations, "build-seconds counter x86_64-unknown-linux-gnu"), Some(false));
        assert_eq!(in_annotations(&annotations, "ci-times docs runner"), None);
        assert_eq!(query("s20/budgets x"), "s20%2Fbudgets%20x");
    }
}
