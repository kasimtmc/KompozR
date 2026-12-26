#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn copies(
    names: impl ::core::convert::Into<::kompoz::runtime::kt::ListView<::std::string::String>>,
    set: impl ::core::convert::Into<::kompoz::runtime::kt::SetView<i32>>,
) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let names: ::kompoz::runtime::kt::ListView<::std::string::String> = ::core::convert::Into::into(names);
    let set: ::kompoz::runtime::kt::SetView<i32> = ::core::convert::Into::into(set);
    ::kompoz::runtime::named_args!({
        let empty = ::core::convert::identity::<::kompoz::runtime::kt::MutableList<::std::string::String>>(
            ::kompoz::runtime::kt::ArrayList(()),
        );
        empty.add(::std::string::String::from("a"));
        let typed: ::kompoz::runtime::kt::MutableList<i32> = ::kompoz::runtime::kt::ArrayList(());
        typed.add(1);
        let sized = ::core::convert::identity::<::kompoz::runtime::kt::MutableList<::std::string::String>>(
            ::kompoz::runtime::kt::ArrayList(16),
        );
        sized.add(::std::string::String::from("b"));
        let copy = ::kompoz::runtime::kt::ArrayList(&names.clone());
        copy.add(::std::string::String::from("c"));
        let again = ::kompoz::runtime::kt::ArrayList(&copy.clone());
        again.remove_at(0);
        let of_set = ::kompoz::runtime::kt::ArrayList(&set.clone());
        let made = ::kompoz::runtime::kt::array_list_of([1, 2]);
        made.add_all(of_set.clone());
        return ::kompoz::runtime::kt::template!(
            empty,
            " ",
            typed,
            " ",
            sized,
            " ",
            copy,
            " ",
            again,
            " ",
            of_set,
            " ",
            made,
            " ",
            names.size()
        );
    })
}
