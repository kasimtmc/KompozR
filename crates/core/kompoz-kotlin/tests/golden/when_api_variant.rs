#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn words(update: AppUpdateCardState) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        {
            let __kz_w1 = update.state();
            if ::core::matches!(&__kz_w1, AppUpdateState::Available { .. }) {
                ::std::string::String::from("available")
            } else if ::core::matches!(&__kz_w1, AppUpdateState::Downloading { .. }) {
                ::std::string::String::from("downloading")
            } else if !::core::matches!(&__kz_w1, AppUpdateState::Failed { .. }) {
                ::std::string::String::from("fine")
            } else {
                ::std::string::String::from("failed")
            }
        }
    })
}
