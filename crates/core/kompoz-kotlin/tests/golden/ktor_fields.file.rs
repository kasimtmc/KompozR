::kompoz::__kompoz_feature_http!("Cookie");
::kompoz::__kompoz_feature_http!("install");
::kompoz::__kompoz_feature_http!("sendWithoutRequest");
::kompoz::__kompoz_feature_http!("parameters");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn cookie_name(cookie: ::kompoz::http::plugins::cookies::Cookie) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ ::core::clone::Clone::clone(&(cookie).name) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn cookie_value(cookie: ::kompoz::http::plugins::cookies::Cookie) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ ::core::clone::Clone::clone(&(cookie).value) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn names(
    cookies: impl ::core::convert::Into<::kompoz::runtime::kt::ListView<::kompoz::http::plugins::cookies::Cookie>>,
) -> ::std::vec::Vec<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let cookies: ::kompoz::runtime::kt::ListView<::kompoz::http::plugins::cookies::Cookie> =
        ::core::convert::Into::into(cookies);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::KtList::map(&cookies, |it| ::core::clone::Clone::clone(&(it).name))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn any_secure(
    cookies: impl ::core::convert::Into<::kompoz::runtime::kt::ListView<::kompoz::http::plugins::cookies::Cookie>>,
) -> bool {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let cookies: ::kompoz::runtime::kt::ListView<::kompoz::http::plugins::cookies::Cookie> =
        ::core::convert::Into::into(cookies);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::KtList::any_that(&cookies, |c| ::core::clone::Clone::clone(&(c).secure))
    })
}
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] pub static client : :: kompoz :: http :: HttpClient = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (:: kompoz :: http :: HttpClient :: new (| this | { this . install (:: kompoz :: http :: plugins :: retry :: HttpRequestRetry , | this1 | { this1 . max_retries = 3 ; this1 . max_retries = this1 . max_retries + 2 ; }) ; this . install (:: kompoz :: http :: websocket :: WebSockets , | this1 | { this1 . set_max_frame_size (((1_i64 << 20) as u64)) ; }) ; this . install (:: kompoz :: http :: sse :: SSE , | this | { let _ = & this ; }) ; this . default_request (move | this1 | { this1 . url_with (| this2 | { this2 . host = :: std :: string :: String :: from ("example.com") ; this2 . port = :: core :: option :: Option :: Some (8080) ; }) ; }) ; this . install (:: kompoz :: http :: plugins :: auth :: Auth , | this1 | { this1 . bearer (| this2 | { this2 . load_tokens (move | | { async move { :: core :: option :: Option :: Some (:: kompoz :: http :: plugins :: auth :: BearerTokens :: new ("a" , :: core :: option :: Option :: Some (:: std :: string :: String :: from ("b")))) } }) ; this2 . refresh_tokens (move | this3 | { async move { :: core :: option :: Option :: Some (:: kompoz :: http :: plugins :: auth :: BearerTokens :: new (:: kompoz :: runtime :: kt :: elvis (:: kompoz :: runtime :: kt :: safe ! (:: core :: clone :: Clone :: clone (& this3 . old_tokens) , | __kz_it1 | :: core :: clone :: Clone :: clone (& (__kz_it1) . refresh_token)) , || :: std :: string :: String :: from ("")) , :: core :: option :: Option :: Some (:: std :: string :: String :: from ("")))) } }) ; this2 . send_without_request (move | request | { :: core :: clone :: Clone :: clone (& (:: core :: clone :: Clone :: clone (& (request) . url)) . host) == "example.com" }) ; }) ; }) ; })) } ; }
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] pub static form : :: kompoz :: http :: Parameters = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (:: kompoz :: http :: parameters (| this : & mut :: kompoz :: http :: ParametersBuilder | { this . append ("a" , "1") ; })) } ; }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn put(address: impl ::core::convert::Into<::std::string::String>) -> ::kompoz::http::HttpStatusCode {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let address: ::std::string::String = ::core::convert::Into::into(address);
    ::kompoz::runtime::named_args!({
        ::core::clone::Clone::clone(
            &(::kompoz::runtime::kt::or_throw(
                client
                    .with(::core::clone::Clone::clone)
                    .get(address.clone())
                    .apply(|this| {
                        this.method = ::kompoz::http::HttpMethod::Put;
                        this.url.encoded_path = ::std::string::String::from("/a");
                        (*this).url.host = ::std::string::String::from("example.com");
                    })
                    .await,
            ))
            .status,
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn submit() -> ::kompoz::http::HttpStatusCode {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::core::clone::Clone::clone(
            &(::kompoz::runtime::kt::or_throw(
                client
                    .with(::core::clone::Clone::clone)
                    .submit_form(
                        ::std::string::String::from("https://example.com"),
                        form.with(::core::clone::Clone::clone),
                        false,
                    )
                    .await,
            ))
            .status,
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn chat() -> ::kompoz::runtime::kt::ListView<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let texts = ::core::convert::identity::<::kompoz::runtime::kt::MutableList<::std::string::String>>(
            ::kompoz::runtime::kt::mutable_list_of([]),
        );
        ::kompoz::runtime::kt::or_throw(
            client
                .with(::core::clone::Clone::clone)
                .web_socket(::std::string::String::from("wss://example.com"), {
                    let texts = ::kompoz::runtime::__private::capture(&texts);
                    move |this| {
                        let texts = ::kompoz::runtime::__private::capture(&texts);
                        async move {
                            ::core::result::Result::Ok({
                                ::kompoz::runtime::kt::or_throw(
                                    this.send(::kompoz::http::websocket::frame::Frame::Text(
                                        ::std::string::String::from("hi"),
                                    ))
                                    .await,
                                );
                                let __kz_channel3 =
                                    ::core::clone::Clone::clone(&::core::clone::Clone::clone(&this.incoming));
                                while let ::core::option::Option::Some(frame) = __kz_channel3.receive().await {
                                    if let ::core::option::Option::Some(frame) =
                                        match ::core::clone::Clone::clone(&frame) {
                                            __kz_v2 @ ::kompoz::http::websocket::frame::Frame::Text { .. } => {
                                                ::core::option::Option::Some(__kz_v2)
                                            }
                                            _ => ::core::option::Option::None,
                                        }
                                    {
                                        texts.add(frame.read_text());
                                    }
                                }
                            })
                        }
                    }
                })
                .await,
        );
        return ::kompoz::runtime::kt::ListView::from(texts.clone());
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn events() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::or_throw(
            client
                .with(::core::clone::Clone::clone)
                .sse(::std::string::String::from("https://example.com/events"), move |this| async move {
                    ::core::result::Result::Ok({
                        ::kompoz::runtime::kt::or_throw(
                            this.incoming()
                                .collect(|event| {
                                    ::kompoz::runtime::kt::println(event.data());
                                })
                                .await,
                        )
                    })
                })
                .await,
        );
    })
}
