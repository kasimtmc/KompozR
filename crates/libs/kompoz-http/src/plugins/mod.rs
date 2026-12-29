//! The client's plugins (Ktor's `io.ktor.client.plugins.*`): `HttpTimeout`, `ContentNegotiation`, `UserAgent`,
//! `DefaultRequest`, `HttpRequestRetry`, `HttpRedirect`, `Logging`, `HttpCallValidator` (`HttpResponseValidator`),
//! `HttpCookies` and `Auth`.
//! Each is a value naming it, installed with its config: `install(HttpTimeout, |t| t.request_timeout_millis =
//! Some(10_000))`. A plugin of the app's own implements [`HttpClientPlugin`](crate::HttpClientPlugin).

pub mod auth;
pub mod content_negotiation;
pub mod cookies;
pub mod default_request;
pub mod logging;
pub mod redirect;
pub mod retry;
pub mod timeout;
pub mod user_agent;
pub mod validator;
