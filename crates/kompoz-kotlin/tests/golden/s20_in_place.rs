::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Console() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let line = remember(|| ::kompoz::runtime::mutable_state_of!(::std::string::String::from("")));
    let input = LocalTextInputService.current();
    DisposableEffect((), || {
        let processor = ::kompoz::runtime::kt::Ref::new(EditProcessor::new());
        let session = input.start_input(
            TextEditState::new(),
            ImeOptions::new(),
            {
                let line = ::kompoz::runtime::__private::capture(&line);
                let processor = ::kompoz::runtime::__private::capture(&processor);
                move |commands| {
                    ::kompoz::runtime::kt::KtMutableDelegate::set_value(
                        &line,
                        ::std::string::String::from(
                            processor.with_mut(|__kz_v| EditProcessor::apply(__kz_v, &(commands)[..])).text(),
                        ),
                    );
                }
            },
            move |action| {
                let _ = &action;
            },
        );
        on_dispose({
            let session = ::kompoz::runtime::__private::capture(&session);
            move || {
                session.dispose();
            }
        })
    });
    Text(::kompoz::runtime::kt::template!("> ", ::kompoz::runtime::kt::KtDelegate::get_value(&line)));
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn typed(code: i32) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let mut s = ::std::string::String::from("");
        s = ::kompoz::runtime::kt::template!(s, ::kompoz::runtime::kt::KtNumber::to_char(code));
        return s.clone();
    })
}
