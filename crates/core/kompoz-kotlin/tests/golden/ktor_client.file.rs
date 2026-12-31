::kompoz::__kompoz_feature_http!("install");
::kompoz::__kompoz_feature_json!("Json");
::kompoz::__kompoz_feature_json!("buildJsonObject");
::kompoz::__kompoz_feature_http!("formData");
::kompoz::__kompoz_feature_http!("headers");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: __KotlinRoute, :: kompoz :: runtime :: Saveable,
)]
pub struct Release {
    pub tag_name: ::std::string::String,
    # [route (default = :: std :: string :: String :: from (""))]
    # [saveable (default = :: std :: string :: String :: from (""))]
    pub body: ::std::string::String,
    #[route(default = false)]
    #[saveable(default = false)]
    pub draft: bool,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Release {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Release(
    tag_name: impl ::core::convert::Into<::std::string::String>,
    #[default(::std::string::String::from(""))] body: ::std::string::String,
    #[default(false)] draft: bool,
) -> Release {
    let tag_name: ::std::string::String = ::core::convert::Into::into(tag_name);
    Release::__kz_new(tag_name, body, draft)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Release {
    #[doc(hidden)]
    pub fn __kz_new(tag_name: ::std::string::String, body: ::std::string::String, draft: bool) -> Release {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Release>(
            ::core::option::Option::Some("Release"),
            ::core::option::Option::Some("golden.Release"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Release>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Release(rdd)), { Release { tag_name, body, draft } })
    }
    pub fn tag_name(&self) -> ::std::string::String {
        ::core::clone::Clone::clone(&self.tag_name)
    }
    pub fn body(&self) -> ::std::string::String {
        ::core::clone::Clone::clone(&self.body)
    }
    pub fn draft(&self) -> bool {
        self.draft
    }
    pub fn component1(&self) -> ::std::string::String {
        self.tag_name()
    }
    pub fn component2(&self) -> ::std::string::String {
        self.body()
    }
    pub fn component3(&self) -> bool {
        self.draft()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Release {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . tag_name))] tag_name: ::std::string::String,
        # [default (:: core :: clone :: Clone :: clone (& self . body))] body: ::std::string::String,
        # [default (self . draft)] draft: bool,
    ) -> Release {
        Release::__kz_new(tag_name, body, draft)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Release {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.tag_name, state);
        ::core::hash::Hash::hash(&self.body, state);
        ::core::hash::Hash::hash(&self.draft, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Release {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Release {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Release {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Release(");
        __kz_out.push_str("tag_name=");
        (&::kompoz::runtime::kt::KtProbe(&self.tag_name)).kt_write_probe(__kz_out);
        __kz_out.push_str(", body=");
        (&::kompoz::runtime::kt::KtProbe(&self.body)).kt_write_probe(__kz_out);
        __kz_out.push_str(", draft=");
        (&::kompoz::runtime::kt::KtProbe(&self.draft)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Release {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Release {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("golden.Release")] # [kotlin_floats] struct __KzReleaseJson { # [serial_name ("tag_name")] __kz_0 : :: std :: string :: String , # [serial_name ("body")] # [default_value (:: std :: string :: String :: from (""))] __kz_1 : :: std :: string :: String , # [serial_name ("draft")] # [default_value (false)] __kz_2 : bool } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Release { const IS_NULLABLE : bool = < __KzReleaseJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzReleaseJson { __kz_0 : self . tag_name () , __kz_1 : self . body () , __kz_2 : self . draft () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzReleaseJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Release :: __kz_new (__kz_v . __kz_0 , __kz_v . __kz_1 , __kz_v . __kz_2)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzReleaseJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] pub static progress : :: kompoz :: runtime :: kt :: Ref < f32 > = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (:: kompoz :: runtime :: kt :: Ref :: new (0_f32)) } ; }
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] pub static client : :: kompoz :: http :: HttpClient = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (:: kompoz :: http :: HttpClient :: new (| this | { this . set_expect_success (true) ; this . install (:: kompoz :: http :: plugins :: timeout :: HttpTimeout , | this1 | { this1 . set_request_timeout_millis (:: core :: option :: Option :: Some (30000)) ; this1 . set_connect_timeout_millis (:: core :: option :: Option :: Some (15000)) ; this1 . set_socket_timeout_millis (:: core :: option :: Option :: Some (20000)) ; }) ; this . install (:: kompoz :: http :: plugins :: content_negotiation :: ContentNegotiation , | this1 | { this1 . json (Json :: new (| this2 | { this2 . set_ignore_unknown_keys (true) ; })) ; }) ; this . install (:: kompoz :: http :: plugins :: user_agent :: UserAgent , | this1 | { this1 . set_agent (:: std :: string :: String :: from ("Raf/0.1.0")) ; }) ; this . default_request (move | this1 | { this1 . url ("https://api.github.com/") ; this1 . header (:: kompoz :: http :: HttpHeaders :: Accept , :: std :: string :: String :: from ("application/vnd.github+json")) ; }) ; })) } ; }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn latest() -> Release {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::or_throw(
            ::kompoz::runtime::kt::or_throw(
                client
                    .with(::core::clone::Clone::clone)
                    .get(::std::string::String::from("repos/kasimtmc/Raf/releases/latest"))
                    .await,
            )
            .body()
            .await,
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn send(text: impl ::core::convert::Into<::std::string::String>) -> ::kompoz::http::HttpStatusCode {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let text: ::std::string::String = ::core::convert::Into::into(text);
    ::kompoz::runtime::named_args!({
        ::core::clone::Clone::clone(
            &(::kompoz::runtime::kt::or_throw(
                client
                    .with(::core::clone::Clone::clone)
                    .post(::std::string::String::from("https://example.com/notes"))
                    .apply(|this| {
                        this.content_type(::core::convert::Into::into(::kompoz::http::ContentTypeApplication::Json));
                        this.set_body(build_json_object(|this1: &mut JsonObjectBuilder| {
                            this1.put("text", text.clone());
                        }));
                        this.timeout(|this1| {
                            this1.set_request_timeout_millis(::core::option::Option::Some(5000));
                        });
                    })
                    .await,
            ))
            .status,
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn download(url: impl ::core::convert::Into<::std::string::String>) -> ::std::vec::Vec<u8> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let url: ::std::string::String = ::core::convert::Into::into(url);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::or_throw(
            client
                .with(::core::clone::Clone::clone)
                .prepare_get(url.clone())
                .apply(|this| {
                    this.on_download(move |bytes_sent_total, content_length| {
                        progress.with(|__kz_d| {
                            let __kz_v = ::kompoz::runtime::kt::KtNumber::to_float(bytes_sent_total)
                                / ((::kompoz::runtime::kt::elvis(content_length, || 1)) as f32);
                            ::kompoz::runtime::kt::KtMutableDelegate::set_value(__kz_d, __kz_v)
                        });
                    });
                })
                .execute(move |response| async move {
                    ::core::result::Result::Ok({ ::kompoz::runtime::kt::or_throw(response.body_as_bytes().await) })
                })
                .await,
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn upload(file: JavaFile) -> HttpResponse {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::or_throw(
            client
                .with(::core::clone::Clone::clone)
                .submit_form_with_binary_data(
                    ::std::string::String::from("https://example.com/upload"),
                    ::kompoz::http::form_data(|this: &mut ::kompoz::http::FormBuilder| {
                        this.append("description", ::std::string::String::from("a picture"));
                        this.append_with_headers(
                            "file",
                            file.read_bytes(),
                            ::kompoz::http::headers(|this1: &mut ::kompoz::http::HeadersBuilder| {
                                this1.append(::kompoz::http::HttpHeaders::ContentDisposition, "filename=\"pic.png\"");
                            }),
                        );
                    }),
                )
                .apply(|this| {
                    this.on_upload(move |sent, total| {
                        progress.with(|__kz_d| {
                            let __kz_v = ::kompoz::runtime::kt::KtNumber::to_float(sent)
                                / ((::kompoz::runtime::kt::elvis(total, || 1)) as f32);
                            ::kompoz::runtime::kt::KtMutableDelegate::set_value(__kz_d, __kz_v)
                        });
                    });
                })
                .await,
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn status(
    url: impl ::core::convert::Into<::std::string::String>,
) -> ::core::option::Option<::kompoz::http::HttpStatusCode> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let url: ::std::string::String = ::core::convert::Into::into(url);
    ::kompoz::runtime::named_args!({
        match ::kompoz::runtime::kt::catching_async(async {
            {
                ::core::option::Option::Some(::core::clone::Clone::clone(
                    &(::kompoz::runtime::kt::or_throw(client.with(::core::clone::Clone::clone).get(url.clone()).await))
                        .status,
                ))
            }
        })
        .await
        {
            ::core::result::Result::Ok(__kz_v) => __kz_v,
            ::core::result::Result::Err(__kz_e) => {
                if __kz_e.is_a("ClientRequestException") {
                    #[allow(unused_variables)]
                    let e = ::core::option::Option::unwrap(__kz_e.downcast::<::kompoz::http::HttpException>());
                    ::kompoz::runtime::kt::safe!(e.response(), |__kz_it1| ::core::clone::Clone::clone(
                        &(__kz_it1).status
                    ))
                } else {
                    ::kompoz::runtime::kt::rethrow(__kz_e)
                }
            }
        }
    })
}
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] pub static lan : :: kompoz :: http :: HttpClient = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (:: kompoz :: http :: HttpClient :: new (| this | { this . set_allow_insecure_http (true) ; })) } ; }
