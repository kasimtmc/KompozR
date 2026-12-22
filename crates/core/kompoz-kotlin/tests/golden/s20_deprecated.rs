::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[deprecated(note = "Use Greeting (replace with `Greeting(name)`)")]
#[::kompoz::runtime::kompozable]
pub fn Hello(#[default(::std::string::String::from("you"))] name: ::std::string::String) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Text(::kompoz::runtime::kt::template!("Hello ", name));
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[deprecated(note = "Too loud")]
pub fn shout(text: impl ::core::convert::Into<::std::string::String>) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let text: ::std::string::String = ::core::convert::Into::into(text);
    ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtStr::uppercase(&text) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Greeting(name: impl ::core::convert::Into<::std::string::String>) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Text(::kompoz::runtime::kt::template!("Hi ", name));
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(deprecated)]
#[::kompoz::runtime::kompozable]
pub fn Caller() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Hello();
    Text(shout("hey"));
}
