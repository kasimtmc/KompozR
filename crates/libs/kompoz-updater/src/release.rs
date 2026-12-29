//! The release client: GitHub's REST API over kompoz-http — the latest release (`/releases/latest`), or the newest
//! of the recent ones where the app takes pre-releases (`/releases`, drafts left out) — asked with the last answer's
//! ETag (a `304 Not Modified` doesn't count against GitHub's 60 requests an hour), and a release's small files
//! (SHA256SUMS and its signature).
//!
//! HTTPS only (the client's default, every redirect included); a release's files must be the repository's own
//! downloads (`https://github.com/<owner>/<repo>/releases/download/…`); an answer is at most 4 MiB.

use crate::config::AppUpdateConfig;
use crate::state::{ReleaseAsset, UpdateError};
use crate::version::Version;
use kompoz_http::plugins::timeout::HttpTimeout;
use kompoz_http::plugins::user_agent::UserAgent;
use kompoz_http::{HttpClient, HttpClientEngine, HttpException, HttpHeaders, HttpResponse};
use kompoz_json::{Json, JsonElement};
use std::time::{Duration, SystemTime};

/// The largest answer of GitHub's read (a release list's JSON).
pub(crate) const ANSWER_LIMIT: usize = 4 << 20;
/// How many recent releases are asked for where pre-releases count.
const LIST_LENGTH: u32 = 20;

/// A release as GitHub describes it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Release {
    pub tag: String,
    pub version: Version,
    pub prerelease: bool,
    pub published_at: String,
    pub notes: String,
    pub page: String,
    pub assets: Vec<ReleaseAsset>,
}

/// What GitHub answered.
#[derive(Debug)]
pub(crate) enum Answer {
    /// The release, the answer's ETag and its bytes (kept for the next `304`).
    Fresh { release: Box<Release>, etag: Option<String>, body: Vec<u8> },
    /// Nothing changed since the answer of the ETag sent.
    NotModified,
}

/// The client of one repository's releases.
#[derive(Clone)]
pub(crate) struct ReleaseClient {
    client: HttpClient,
    owner: String,
    repo: String,
    prereleases: bool,
}

impl ReleaseClient {
    /// The client of `config`'s repository, over `engine` (the platform's where none); none where the repository
    /// isn't `owner/repo`.
    pub fn new(
        config: &AppUpdateConfig,
        engine: Option<std::sync::Arc<dyn HttpClientEngine>>,
    ) -> Option<ReleaseClient> {
        let (owner, repo) = config.owner_repo()?;
        let agent = config.user_agent();
        let configure = move |c: &mut kompoz_http::HttpClientConfig| {
            c.install(UserAgent, |u| u.agent = agent.clone());
            c.default_request(|d| {
                d.header(HttpHeaders::Accept, "application/vnd.github+json");
                d.header("X-GitHub-Api-Version", "2022-11-28");
            });
            // (no whole-request limit: a download takes as long as it takes, while bytes come)
            c.install(HttpTimeout, |t| {
                t.connect_timeout_millis = Some(15_000);
                t.socket_timeout_millis = Some(30_000);
            });
        };
        let client = match engine {
            Some(engine) => HttpClient::with_shared_engine(engine, configure),
            None => HttpClient::new(configure),
        };
        Some(ReleaseClient { client, owner: owner.into(), repo: repo.into(), prereleases: config.prereleases })
    }

    /// The HTTP client (the downloads').
    pub fn http(&self) -> &HttpClient {
        &self.client
    }

    /// The URL asked.
    fn url(&self) -> String {
        let base = format!("https://api.github.com/repos/{}/{}/releases", self.owner, self.repo);
        if self.prereleases { format!("{base}?per_page={LIST_LENGTH}") } else { format!("{base}/latest") }
    }

    /// The release to compare with, asked with `etag` (the last answer's, where its body is kept).
    pub async fn latest(&self, etag: Option<&str>) -> Result<Answer, UpdateError> {
        let mut request = self.client.get(self.url());
        if let Some(etag) = etag {
            request.header(HttpHeaders::IfNoneMatch, etag);
        }
        let response = request.expect_success(false).await.map_err(UpdateError::Http)?;
        let status = response.status.value;
        if status == 304 && etag.is_some() {
            return Ok(Answer::NotModified);
        }
        if let Some(limited) = rate_limited(&response) {
            return Err(limited);
        }
        if status == 404 {
            return Err(UpdateError::NoRelease);
        }
        if !(200..300).contains(&status) {
            return Err(status_error(response));
        }
        let body = limited_body(&response, ANSWER_LIMIT).await?;
        let release = parse_answer(&body, self.prereleases, &self.owner, &self.repo)?;
        let etag = response.headers.get(HttpHeaders::ETag).map(String::from);
        Ok(Answer::Fresh { release: Box::new(release), etag, body })
    }

    /// The bytes of a release's small file `asset` (SHA256SUMS, its signature), at most `limit`.
    pub async fn small_file(&self, asset: &ReleaseAsset, limit: usize) -> Result<Vec<u8>, UpdateError> {
        if asset.size > limit as u64 {
            return Err(UpdateError::BadRelease(format!("{} is over {limit} bytes ({})", asset.name, asset.size)));
        }
        let mut request = self.client.get(&asset.url);
        request.header(HttpHeaders::Accept, "application/octet-stream");
        let response = request.expect_success(false).await.map_err(UpdateError::Http)?;
        if !(200..300).contains(&response.status.value) {
            return Err(rate_limited(&response).unwrap_or_else(|| status_error(response)));
        }
        limited_body(&response, limit).await
    }
}

/// The body of `response`, at most `limit` bytes (more: [`UpdateError::BadRelease`]).
async fn limited_body(response: &HttpResponse, limit: usize) -> Result<Vec<u8>, UpdateError> {
    let mut channel = response.body_as_channel();
    let body = channel.read_remaining(limit + 1).await.map_err(UpdateError::Http)?;
    if body.len() > limit {
        return Err(UpdateError::BadRelease(format!("an answer of {} is over {limit} bytes", response.request.url)));
    }
    Ok(body)
}

/// A 403 or 429 of GitHub's rate limit (`x-ratelimit-remaining: 0`, or a 429 at all) as
/// [`UpdateError::RateLimited`], with the time it ends (`x-ratelimit-reset`, seconds since 1970; `retry-after`).
pub(crate) fn rate_limited(response: &HttpResponse) -> Option<UpdateError> {
    let status = response.status.value;
    let header = |name: &str| response.headers.get(name).map(str::trim);
    let exhausted = header("x-ratelimit-remaining") == Some("0");
    if !(status == 429 || (status == 403 && exhausted)) {
        return None;
    }
    let reset = header("x-ratelimit-reset")
        .and_then(|s| s.parse::<u64>().ok())
        .map(|secs| SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
        .or_else(|| {
            header("retry-after")
                .and_then(|s| s.parse::<u64>().ok())
                .map(|secs| response.response_time + Duration::from_secs(secs))
        });
    Some(UpdateError::RateLimited { reset_at: reset })
}

/// A status that isn't a success as Ktor's exceptions have it.
pub(crate) fn status_error(response: HttpResponse) -> UpdateError {
    let status = response.status.value;
    let boxed = Box::new(response);
    UpdateError::Http(match status {
        300..=399 => HttpException::RedirectResponse(boxed),
        400..=499 => HttpException::ClientRequest(boxed),
        _ => HttpException::ServerResponse(boxed),
    })
}

/// The release of GitHub's answer `body`: `/releases/latest`'s object, or (`list`) the newest by SemVer of
/// `/releases`' array, drafts and tags that aren't versions left out (none left: [`UpdateError::NoRelease`]).
pub(crate) fn parse_answer(body: &[u8], list: bool, owner: &str, repo: &str) -> Result<Release, UpdateError> {
    let text = std::str::from_utf8(body).map_err(|_| UpdateError::BadRelease("GitHub's answer isn't UTF-8".into()))?;
    let json = Json::Default
        .try_parse_to_json_element(text)
        .map_err(|e| UpdateError::BadRelease(format!("GitHub's answer isn't JSON: {e}")))?;
    if !list {
        return match parse_release(&json, owner, repo)? {
            Ok(release) => Ok(release),
            Err(why) => Err(UpdateError::BadRelease(why)),
        };
    }
    let Some(array) = json.as_array() else {
        return Err(UpdateError::BadRelease("GitHub's release list isn't an array".into()));
    };
    let mut best: Option<Release> = None;
    for element in array.iter() {
        // (a draft, or a tag that isn't a version: not one to update to)
        let Ok(release) = parse_release(element, owner, repo)? else { continue };
        if best.as_ref().is_none_or(|b| release.version > b.version) {
            best = Some(release);
        }
    }
    best.ok_or(UpdateError::NoRelease)
}

/// One release object: `Ok(Err(why))` for one that isn't to be taken (a draft, a tag that isn't a version), an
/// error for one that is malformed (a field missing, a file not the repository's).
fn parse_release(json: &JsonElement, owner: &str, repo: &str) -> Result<Result<Release, String>, UpdateError> {
    let bad = |why: String| UpdateError::BadRelease(why);
    if json.as_object().is_none() {
        return Err(bad("a release isn't an object".into()));
    }
    let text = |field: &str| json[field].as_str().map(String::from);
    let tag = text("tag_name").ok_or_else(|| bad("a release without its tag_name".into()))?;
    if json["draft"].as_bool() == Some(true) {
        return Ok(Err(format!("{tag} is a draft")));
    }
    let version = match Version::from_tag(&tag) {
        Ok(version) => version,
        Err(why) => return Ok(Err(why)),
    };
    let page = text("html_url").ok_or_else(|| bad(format!("{tag} without its html_url")))?;
    let mut assets = Vec::new();
    for asset in json["assets"].as_array().map(|a| a.iter().collect::<Vec<_>>()).unwrap_or_default() {
        let name = asset["name"].as_str().ok_or_else(|| bad(format!("a file of {tag} without its name")))?;
        let url = asset["browser_download_url"].as_str().ok_or_else(|| bad(format!("{name} without its URL")))?;
        if !is_download_of(url, owner, repo) {
            return Err(bad(format!("{name}'s URL {url:?} isn't a download of {owner}/{repo}'s releases")));
        }
        assets.push(ReleaseAsset {
            name: name.into(),
            url: url.into(),
            size: asset["size"].as_u64().ok_or_else(|| bad(format!("{name} without its size")))?,
            content_type: asset["content_type"].as_str().unwrap_or("application/octet-stream").into(),
        });
    }
    Ok(Ok(Release {
        prerelease: json["prerelease"].as_bool().unwrap_or(version.is_prerelease()),
        published_at: text("published_at").unwrap_or_default(),
        notes: text("body").unwrap_or_default(),
        tag,
        version,
        page,
        assets,
    }))
}

/// Whether `url` is a download of the repository's releases: `https://github.com/<owner>/<repo>/releases/download/…`
/// (GitHub's names compared without case, as GitHub does).
fn is_download_of(url: &str, owner: &str, repo: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://github.com/") else { return false };
    let mut parts = rest.splitn(4, '/');
    let (Some(o), Some(r), Some(releases), Some(after)) = (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    o.eq_ignore_ascii_case(owner)
        && r.eq_ignore_ascii_case(repo)
        && releases == "releases"
        && after.starts_with("download/")
        && !after.contains(['?', '#'])
        && !after.split('/').any(|p| p == ".." || p.is_empty())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A release object as GitHub writes one, of `tag` with `files` (name, size).
    pub(crate) fn release_json(tag: &str, prerelease: bool, draft: bool, files: &[(&str, u64)]) -> String {
        let assets: Vec<String> = files
            .iter()
            .map(|(name, size)| {
                format!(
                    r#"{{"url":"https://api.github.com/repos/kasimtmc/Raf/releases/assets/1","name":"{name}","label":"","content_type":"application/octet-stream","state":"uploaded","size":{size},"download_count":3,"browser_download_url":"https://github.com/kasimtmc/Raf/releases/download/{tag}/{name}"}}"#
                )
            })
            .collect();
        format!(
            r#"{{"url":"https://api.github.com/repos/kasimtmc/Raf/releases/1","html_url":"https://github.com/kasimtmc/Raf/releases/tag/{tag}","id":1,"tag_name":"{tag}","target_commitish":"main","name":"Raf {tag}","draft":{draft},"prerelease":{prerelease},"created_at":"2026-12-01T10:00:00Z","published_at":"2026-12-01T10:05:00Z","assets":[{}],"body":"Notes of {tag}"}}"#,
            assets.join(",")
        )
    }

    #[test]
    fn latest_and_lists_as_github_writes_them() {
        let one = release_json("v0.2.0", false, false, &[("raf-0.2.0-linux-x86_64.deb", 10), ("SHA256SUMS", 90)]);
        let r = parse_answer(one.as_bytes(), false, "kasimtmc", "Raf").unwrap();
        assert_eq!((r.tag.as_str(), r.version.to_string().as_str(), r.prerelease), ("v0.2.0", "0.2.0", false));
        assert_eq!(r.page, "https://github.com/kasimtmc/Raf/releases/tag/v0.2.0");
        assert_eq!(r.notes, "Notes of v0.2.0");
        assert_eq!(r.published_at, "2026-12-01T10:05:00Z");
        assert_eq!(r.assets.len(), 2);
        assert_eq!(r.assets.iter().find(|a| a.name == "SHA256SUMS").unwrap().size, 90);
        assert_eq!(
            r.assets[0].url,
            "https://github.com/kasimtmc/Raf/releases/download/v0.2.0/raf-0.2.0-linux-x86_64.deb"
        );
        // The owner's case GitHub's own.
        assert!(parse_answer(one.as_bytes(), false, "KasimTMC", "raf").is_ok());
        // A list: drafts and non-versions out, the newest by SemVer (not by order), pre-releases in.
        let list = format!(
            "[{},{},{},{},{}]",
            release_json("v0.3.0", false, true, &[]),
            release_json("nightly", true, false, &[]),
            release_json("v0.2.0", false, false, &[]),
            release_json("v0.2.1-beta.2", true, false, &[]),
            release_json("v0.2.1-beta.10", true, false, &[]),
        );
        let r = parse_answer(list.as_bytes(), true, "kasimtmc", "Raf").unwrap();
        assert_eq!((r.tag.as_str(), r.prerelease), ("v0.2.1-beta.10", true));
        assert_eq!(parse_answer(b"[]", true, "kasimtmc", "Raf").unwrap_err(), UpdateError::NoRelease);
        let drafts = format!("[{}]", release_json("v9.0.0", false, true, &[]));
        assert_eq!(parse_answer(drafts.as_bytes(), true, "kasimtmc", "Raf").unwrap_err(), UpdateError::NoRelease);
    }

    #[test]
    fn bad_answers() {
        let bad = |body: &str, list: bool| match parse_answer(body.as_bytes(), list, "kasimtmc", "Raf") {
            Err(UpdateError::BadRelease(why)) => why,
            other => panic!("{body}: {other:?}"),
        };
        assert!(bad("{", false).contains("isn't JSON"));
        assert!(bad("{}", true).contains("isn't an array"));
        assert!(bad("[]", false).contains("isn't an object"));
        assert!(bad(r#"{"name":"x"}"#, false).contains("tag_name"));
        assert!(bad(&release_json("latest", false, false, &[]), false).contains("isn't a version"));
        assert!(bad(&release_json("v1.0.0", false, true, &[]), false).contains("draft"));
        // A file that isn't the repository's download.
        let other = release_json("v0.2.0", false, false, &[("raf.deb", 1)])
            .replace("github.com/kasimtmc/Raf/releases/download", "evil.example/x");
        assert!(bad(&other, false).contains("isn't a download of"));
        let elsewhere = release_json("v0.2.0", false, false, &[("raf.deb", 1)])
            .replace("kasimtmc/Raf/releases/download", "someone/Raf/releases/download");
        assert!(bad(&elsewhere, false).contains("isn't a download of"));
        let plain = release_json("v0.2.0", false, false, &[("raf.deb", 1)])
            .replace("https://github.com/kasimtmc", "http://github.com/kasimtmc");
        assert!(bad(&plain, false).contains("isn't a download of"));
        assert!(!is_download_of("https://github.com/kasimtmc/Raf/releases/download/v1/../../x", "kasimtmc", "Raf"));
        assert!(!is_download_of("https://github.com/kasimtmc/Raf/releases/tag/v1", "kasimtmc", "Raf"));
        assert!(!is_download_of("https://github.com/kasimtmc/Raf/releases/download/v1/x?y", "kasimtmc", "Raf"));
        assert!(bad("\u{0}", false).contains("JSON"));
    }
}
