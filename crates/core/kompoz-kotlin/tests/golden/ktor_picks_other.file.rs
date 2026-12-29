::kompoz::__kompoz_feature_http!("Cookie");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn form_type() -> ::kompoz::http::ContentType {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ ::kompoz::http::ContentTypeApplication::FormUrlEncoded })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn json_charset() -> ::core::option::Option<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::core::option::Option::map(
            json_type().with_parameter("charset", "UTF-8").charset(),
            ::std::borrow::ToOwned::to_owned,
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn kept_or_null(
    cookie: impl ::core::convert::Into<::core::option::Option<::kompoz::http::plugins::cookies::Cookie>>,
) -> ::core::option::Option<::kompoz::http::plugins::cookies::Cookie> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let cookie: ::core::option::Option<::kompoz::http::plugins::cookies::Cookie> = ::core::convert::Into::into(cookie);
    ::kompoz::runtime::named_args!({ cookie.clone() })
}
