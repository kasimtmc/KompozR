::kompoz::__kompoz_feature_json!("Json");
::kompoz::__kompoz_feature_json!("buildJsonObject");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn device_names(
    answer_line: impl ::core::convert::Into<::std::string::String>,
) -> ::std::vec::Vec<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let answer_line: ::std::string::String = ::core::convert::Into::into(answer_line);
    ::kompoz::runtime::named_args!({
        let answer = Json.parse_to_json_element(&answer_line.clone()).json_object();
        let devices = match ::kompoz::runtime::kt::safe!(answer.get("result"), |__kz_it1| __kz_it1.json_array()) {
            ::core::option::Option::Some(__kz_v2) => __kz_v2,
            ::core::option::Option::None => return ::kompoz::runtime::kt::empty_list(),
        };
        return ::kompoz::runtime::kt::KtList::map(&devices, |it| {
            ::kompoz::runtime::kt::elvis(
                ::kompoz::runtime::kt::safe!(
                    ::kompoz::runtime::kt::safe!(it.json_object().get("name"), |__kz_it3| __kz_it3.json_primitive()),
                    |__kz_it4| ::std::borrow::ToOwned::to_owned(::core::convert::AsRef::<str>::as_ref(
                        &__kz_it4.content()
                    ))
                ),
                || ::std::string::String::from("?"),
            )
        });
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn line_of(id: i32) -> ::core::option::Option<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let line = match with_context_background(Dispatchers::IO, {
            let id = ::kompoz::runtime::__private::capture(&id);
            move || {
                let id = ::kompoz::runtime::__private::capture(&id);
                async move {
                    if id > 0 {
                        ::kompoz::runtime::kt::to_string(&build_json_object(|this: &mut JsonObjectBuilder| {
                            this.put("id", id);
                        }))
                    } else {
                        ::core::option::Option::None
                    }
                }
            }
        })
        .await
        {
            ::core::option::Option::Some(__kz_v5) => __kz_v5,
            ::core::option::Option::None => return ::core::option::Option::None,
        };
        return line.clone();
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn pretty(text: impl ::core::convert::Into<::std::string::String>) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let text: ::std::string::String = ::core::convert::Into::into(text);
    ::kompoz::runtime::named_args!({
        Json::new(|this| {
            this.set_pretty_print(true);
        })
        .encode_to_string_with(JsonElement::serializer(), &Json.parse_to_json_element(&text.clone()))
    })
}
