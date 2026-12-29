use kompoz::http::HttpClientEngine;
use kompoz::http::prelude::*;
use kompoz::prelude::*;
use std::sync::Arc;

// A release as GitHub's API answers it: the fields the app reads, the others ignored.
#[derive(Serializable, Clone, Debug, PartialEq)]
pub struct Release {
    pub tag_name: String,
    #[default_value]
    pub name: String,
    #[default_value]
    pub prerelease: bool,
}

// The app's client of GitHub's API. In the app its engine is the platform's own (`HttpClient::new(|c| …)` makes
// that one); its tests give it a MockEngine.
pub fn github_client(engine: Arc<dyn HttpClientEngine>) -> HttpClient {
    HttpClient::with_shared_engine(engine, |c| {
        c.expect_success = true;
        c.install(HttpTimeout, |t| {
            t.request_timeout_millis = Some(30_000);
            t.connect_timeout_millis = Some(15_000);
        });
        c.install(ContentNegotiation, |n| {
            n.json(Json::new(|j| j.ignore_unknown_keys = true));
        });
        c.install(UserAgent, |u| u.agent = "Notes/1.2.0".into());
        c.default_request(|d| {
            d.url("https://api.github.com/");
            d.header(HttpHeaders::Accept, "application/vnd.github+json");
        });
    })
}

// The newest release of `repository` ("owner/repo"): GitHub's answer read as a Release.
pub async fn latest_release(client: &HttpClient, repository: &str) -> Result<Release, HttpException> {
    client.get(format!("repos/{repository}/releases/latest")).await?.body().await
}

// What the app says of it: the release, or why there is none (a 4xx is Ktor's ClientRequestException).
pub async fn release_text(client: &HttpClient, repository: &str) -> Result<String, HttpException> {
    match latest_release(client, repository).await {
        Ok(release) => Ok(format!("{}: {}", release.tag_name, release.name)),
        Err(e @ HttpException::ClientRequest(_)) => {
            Ok(format!("No release ({})", e.response().map_or(0, |r| r.status.value)))
        }
        Err(e) => Err(e),
    }
}
