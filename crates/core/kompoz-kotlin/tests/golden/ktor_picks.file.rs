::kompoz::__kompoz_feature_http!("Cookie");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn json_type() -> ::kompoz::http::ContentType {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ ::kompoz::http::ContentTypeApplication::Json })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn with_charset(t: ::kompoz::http::ContentType) -> ::kompoz::http::ContentType {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ t.with_parameter("charset", "UTF-8") })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn parsed_type(
    text: impl ::core::convert::Into<::std::string::String>,
) -> ::core::option::Option<::kompoz::http::ContentType> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let text: ::std::string::String = ::core::convert::Into::into(text);
    ::kompoz::runtime::named_args!({ ::kompoz::http::ContentType::parse(&text.clone()) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn kept(cookie: ::kompoz::http::plugins::cookies::Cookie) -> ::kompoz::http::plugins::cookies::Cookie {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ cookie.clone() })
}
