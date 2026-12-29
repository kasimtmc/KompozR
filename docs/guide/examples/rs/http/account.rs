use kompoz::http::HttpClientEngine;
use kompoz::http::prelude::*;
use std::sync::Arc;

// A client of an account's API: its cookies kept as a browser keeps them (in memory), its requests signed with a
// bearer token, a fresh one asked for when the server answers 401.
pub fn account_client(engine: Arc<dyn HttpClientEngine>) -> HttpClient {
    HttpClient::with_shared_engine(engine, |c| {
        c.install(HttpCookies, |k| k.set_storage(AcceptAllCookiesStorage::new()));
        c.install(Auth, |a| {
            a.bearer(|b| {
                // (the tokens the app saved, kompoz-secrets' store in a real app)
                b.load_tokens(|| async { Some(BearerTokens::new("saved-access", Some("saved-refresh".into()))) });
                // (once for every request waiting on the same 401; the refresh's own request is never refreshed)
                b.refresh_tokens(|params: RefreshTokensParams| async move {
                    let refresh_token = params.old_tokens.as_ref()?.refresh_token.clone().unwrap_or_default();
                    let mut request = params.client.post("https://auth.example.com/token");
                    request.mark_as_refresh_token_request();
                    let fresh = request
                        .content_type(ContentTypeApplication::FormUrlEncoded)
                        .set_body(format!("grant_type=refresh_token&refresh_token={refresh_token}"))
                        .await
                        .ok()?
                        .body_as_text()
                        .await
                        .ok()?;
                    Some(BearerTokens::new(fresh, Some(refresh_token)))
                });
            });
        });
    })
}

// The account's name, and how many cookies the server set on the way.
pub async fn account_name(client: &HttpClient) -> Result<String, HttpException> {
    let name = client.get("https://api.example.com/me").await?.body_as_text().await?;
    let cookies = client.cookies("https://api.example.com/").await;
    Ok(format!("{name}, cookies: {}", cookies.len()))
}
