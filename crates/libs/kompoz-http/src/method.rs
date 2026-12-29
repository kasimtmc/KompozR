//! A request's method: Ktor's `HttpMethod`.

use std::fmt;

/// A request's method (Ktor's `io.ktor.http.HttpMethod`: `HttpMethod.Get` …, `HttpMethod.parse(name)`, its `value`).
///
/// Kotlin: `HttpMethod`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
    /// Any other token (`PROPFIND`, `QUERY` …), sent as it is (Ktor's `HttpMethod(value)`).
    Other(String),
}

impl HttpMethod {
    /// The methods Ktor names (its `DefaultMethods`).
    pub const DEFAULT_METHODS: [HttpMethod; 7] = [
        HttpMethod::Get,
        HttpMethod::Post,
        HttpMethod::Put,
        HttpMethod::Patch,
        HttpMethod::Delete,
        HttpMethod::Head,
        HttpMethod::Options,
    ];

    /// The method named `method` (Ktor's `HttpMethod.parse`: a standard one by its exact name, anything else as
    /// [`Other`](Self::Other)).
    pub fn parse(method: &str) -> HttpMethod {
        match method {
            "GET" => HttpMethod::Get,
            "POST" => HttpMethod::Post,
            "PUT" => HttpMethod::Put,
            "PATCH" => HttpMethod::Patch,
            "DELETE" => HttpMethod::Delete,
            "HEAD" => HttpMethod::Head,
            "OPTIONS" => HttpMethod::Options,
            _ => HttpMethod::Other(method.to_string()),
        }
    }

    /// Its name on the wire (Ktor's `value`).
    pub fn value(&self) -> &str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
            HttpMethod::Head => "HEAD",
            HttpMethod::Options => "OPTIONS",
            HttpMethod::Other(name) => name,
        }
    }

    /// Whether a request of it carries no body by its meaning (GET, HEAD, OPTIONS and DELETE send none unless one
    /// is set).
    pub(crate) fn is_safe(&self) -> bool {
        matches!(self, HttpMethod::Get | HttpMethod::Head)
    }

    /// The core layer's method of the same name.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub(crate) fn to_core(&self) -> kompoz_platform_sys::http::HttpMethod {
        kompoz_platform_sys::http::HttpMethod::parse(self.value())
    }
}

impl fmt::Display for HttpMethod {
    /// As Ktor's `toString()`: `HttpMethod(value=GET)`'s value, the name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.value())
    }
}
