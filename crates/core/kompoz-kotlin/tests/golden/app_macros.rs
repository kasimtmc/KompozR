#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn updates() -> AppUpdateManager {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ AppUpdateManagerFactory::create(::kompoz::app_updates!()) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn config() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let config = ::kompoz::app_updates!();
        let repository: ::std::string::String = ::core::clone::Clone::clone(&(config).repository);
        let id: ::std::string::String = ::std::string::String::from(::kompoz::app_id!());
        let mut icon: ::std::vec::Vec<u8> = <[u8]>::to_vec(::kompoz::app_icon!());
        ::kompoz::runtime::kt::println(::kompoz::runtime::kt::template!(
            repository,
            " ",
            id,
            " ",
            ::kompoz::runtime::kt::KtList::size(&icon)
        ));
    })
}
