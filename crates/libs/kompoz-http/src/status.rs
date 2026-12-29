//! A response's status: Ktor's `HttpStatusCode`.

use std::borrow::Cow;
use std::fmt;
use std::hash::{Hash, Hasher};

/// A response's status (Ktor's `io.ktor.http.HttpStatusCode`): its code and its description; two are equal by their
/// codes, as Ktor's are. `HttpStatusCode::OK` … are Ktor's companion's.
///
/// Kotlin: `HttpStatusCode(value: Int, description: String)`
#[derive(Clone, Debug, Eq)]
pub struct HttpStatusCode {
    /// The code (`200`).
    pub value: u16,
    /// What it says (`OK`; the status line's reason where a server gives one that isn't the standard one).
    pub description: Cow<'static, str>,
}

macro_rules! codes {
    ($($name:ident $value:literal $description:literal,)*) => {
        #[allow(non_upper_case_globals)]
        impl HttpStatusCode {
            $(
                #[doc = concat!("`", stringify!($value), " ", $description, "` (Ktor's `HttpStatusCode.", stringify!($name), "`).")]
                pub const $name: HttpStatusCode =
                    HttpStatusCode { value: $value, description: Cow::Borrowed($description) };
            )*

            /// Every status Ktor names, by code (its `allStatusCodes`).
            pub const ALL_STATUS_CODES: &'static [HttpStatusCode] = &[$(HttpStatusCode::$name,)*];
        }
    };
}

codes! {
    Continue 100 "Continue",
    SwitchingProtocols 101 "Switching Protocols",
    Processing 102 "Processing",
    OK 200 "OK",
    Created 201 "Created",
    Accepted 202 "Accepted",
    NonAuthoritativeInformation 203 "Non-Authoritative Information",
    NoContent 204 "No Content",
    ResetContent 205 "Reset Content",
    PartialContent 206 "Partial Content",
    MultiStatus 207 "Multi-Status",
    MultipleChoices 300 "Multiple Choices",
    MovedPermanently 301 "Moved Permanently",
    Found 302 "Found",
    SeeOther 303 "See Other",
    NotModified 304 "Not Modified",
    UseProxy 305 "Use Proxy",
    SwitchProxy 306 "Switch Proxy",
    TemporaryRedirect 307 "Temporary Redirect",
    PermanentRedirect 308 "Permanent Redirect",
    BadRequest 400 "Bad Request",
    Unauthorized 401 "Unauthorized",
    PaymentRequired 402 "Payment Required",
    Forbidden 403 "Forbidden",
    NotFound 404 "Not Found",
    MethodNotAllowed 405 "Method Not Allowed",
    NotAcceptable 406 "Not Acceptable",
    ProxyAuthenticationRequired 407 "Proxy Authentication Required",
    RequestTimeout 408 "Request Timeout",
    Conflict 409 "Conflict",
    Gone 410 "Gone",
    LengthRequired 411 "Length Required",
    PreconditionFailed 412 "Precondition Failed",
    PayloadTooLarge 413 "Payload Too Large",
    RequestURITooLong 414 "Request-URI Too Long",
    UnsupportedMediaType 415 "Unsupported Media Type",
    RequestedRangeNotSatisfiable 416 "Requested Range Not Satisfiable",
    ExpectationFailed 417 "Expectation Failed",
    UnprocessableEntity 422 "Unprocessable Entity",
    Locked 423 "Locked",
    FailedDependency 424 "Failed Dependency",
    TooEarly 425 "Too Early",
    UpgradeRequired 426 "Upgrade Required",
    TooManyRequests 429 "Too Many Requests",
    RequestHeaderFieldTooLarge 431 "Request Header Fields Too Large",
    InternalServerError 500 "Internal Server Error",
    NotImplemented 501 "Not Implemented",
    BadGateway 502 "Bad Gateway",
    ServiceUnavailable 503 "Service Unavailable",
    GatewayTimeout 504 "Gateway Timeout",
    VersionNotSupported 505 "HTTP Version Not Supported",
    VariantAlsoNegotiates 506 "Variant Also Negotiates",
    InsufficientStorage 507 "Insufficient Storage",
}

impl HttpStatusCode {
    /// A status of `value` saying `description`.
    pub fn new(value: u16, description: impl Into<Cow<'static, str>>) -> HttpStatusCode {
        HttpStatusCode { value, description: description.into() }
    }

    /// The status of `value` (Ktor's `HttpStatusCode.fromValue`): the one Ktor names, else one saying
    /// `Unknown Status Code`.
    pub fn from_value(value: u16) -> HttpStatusCode {
        match HttpStatusCode::ALL_STATUS_CODES.binary_search_by_key(&value, |s| s.value) {
            Ok(i) => HttpStatusCode::ALL_STATUS_CODES[i].clone(),
            Err(_) => HttpStatusCode::new(value, "Unknown Status Code"),
        }
    }

    /// The status of a response's code and reason: the standard description where the reason is none or the
    /// standard one, else the reason the server gave.
    pub(crate) fn of_response(value: u16, reason: &str) -> HttpStatusCode {
        let known = HttpStatusCode::from_value(value);
        if reason.is_empty() || reason.eq_ignore_ascii_case(&known.description) {
            known
        } else {
            HttpStatusCode::new(value, reason.to_string())
        }
    }

    /// The same code saying `value` (Ktor's `description(value)`).
    pub fn description(&self, value: impl Into<Cow<'static, str>>) -> HttpStatusCode {
        HttpStatusCode { value: self.value, description: value.into() }
    }

    /// A 2xx status (Ktor's `isSuccess()`).
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.value)
    }
}

impl PartialEq for HttpStatusCode {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl Hash for HttpStatusCode {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl PartialOrd for HttpStatusCode {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HttpStatusCode {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl fmt::Display for HttpStatusCode {
    /// As Ktor's `toString()`: `404 Not Found`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.value, self.description)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_sorted_and_read_back() {
        assert!(HttpStatusCode::ALL_STATUS_CODES.windows(2).all(|w| w[0].value < w[1].value));
        assert_eq!(HttpStatusCode::from_value(404).to_string(), "404 Not Found");
        assert_eq!(HttpStatusCode::from_value(299).to_string(), "299 Unknown Status Code");
        assert_eq!(HttpStatusCode::OK, HttpStatusCode::new(200, "Fine"));
        assert!(HttpStatusCode::NoContent.is_success() && !HttpStatusCode::Found.is_success());
        assert_eq!(HttpStatusCode::of_response(200, "Okey").description, "Okey");
        assert_eq!(HttpStatusCode::of_response(200, "ok").description, "OK");
    }
}
