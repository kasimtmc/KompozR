::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn C(first: i32, scrolling: bool, status: impl ::core::convert::Into<::std::string::String>) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    SmoothText(|| {
        Text(::kompoz::runtime::kt::template!(
            "Shown: ",
            first,
            if scrolling { ::std::string::String::from(" · scrolling") } else { ::std::string::String::from("") }
        ));
        SmoothText(
            transition = TextTransitionDefaults::crossfade(),
            content = || {
                Text(status.clone(), modifier = Modifier.animate_content_height(alignment = Alignment::Bottom));
            },
        );
        SmoothText(TextTransitionDefaults::none(), || {
            Text("At once");
        });
    });
    let transition = TextTransition(
        size_animation_spec = ::core::option::Option::Some({
            let __kz_f1: ::std::sync::Arc<dyn FiniteAnimationSpec<IntSize>> =
                TextTransitionDefaults::size_animation_spec();
            __kz_f1
        }),
        fade_animation_spec = ::core::option::Option::None,
    );
}
