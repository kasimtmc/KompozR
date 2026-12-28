#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn hashes(
    names: impl ::core::convert::Into<::kompoz::runtime::kt::ListView<::std::string::String>>,
    ages: impl ::core::convert::Into<::kompoz::runtime::kt::MapView<::std::string::String, i32>>,
) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let names: ::kompoz::runtime::kt::ListView<::std::string::String> = ::core::convert::Into::into(names);
    let ages: ::kompoz::runtime::kt::MapView<::std::string::String, i32> = ::core::convert::Into::into(ages);
    ::kompoz::runtime::named_args!({
        let empty = ::core::convert::identity::<::kompoz::runtime::kt::MutableSet<::std::string::String>>(
            ::kompoz::runtime::kt::HashSet(()),
        );
        empty.add(::std::string::String::from("a"));
        let typed: ::kompoz::runtime::kt::MutableSet<i32> = ::kompoz::runtime::kt::LinkedHashSet(());
        typed.add(1);
        let sized = ::core::convert::identity::<::kompoz::runtime::kt::MutableSet<::std::string::String>>(
            ::kompoz::runtime::kt::HashSet(8),
        );
        let loaded = ::core::convert::identity::<::kompoz::runtime::kt::MutableSet<::std::string::String>>(
            ::kompoz::runtime::kt::LinkedHashSet((8, 0.5_f32)),
        );
        let copy = ::kompoz::runtime::kt::HashSet(&names.clone());
        let linked = ::kompoz::runtime::kt::LinkedHashSet(&copy.clone());
        let map = ::core::convert::identity::<::kompoz::runtime::kt::MutableMap<::std::string::String, i32>>(
            ::kompoz::runtime::kt::HashMap(()),
        );
        map.set(::std::string::String::from("x"), 1);
        let typed_map: ::kompoz::runtime::kt::MutableMap<::std::string::String, i32> =
            ::kompoz::runtime::kt::LinkedHashMap(4);
        typed_map.set(::std::string::String::from("y"), 2);
        let loaded_map = ::core::convert::identity::<::kompoz::runtime::kt::MutableMap<::std::string::String, i32>>(
            ::kompoz::runtime::kt::HashMap((16, 0.75_f32)),
        );
        let map_copy = ::kompoz::runtime::kt::HashMap(&ages.clone());
        map_copy.set(::std::string::String::from("z"), 3);
        let linked_copy = ::kompoz::runtime::kt::LinkedHashMap(&map_copy.clone());
        return ::kompoz::runtime::kt::template!(
            empty,
            " ",
            typed,
            " ",
            sized,
            " ",
            loaded,
            " ",
            copy,
            " ",
            linked,
            " ",
            map,
            " ",
            typed_map,
            " ",
            loaded_map,
            " ",
            map_copy,
            " ",
            linked_copy
        );
    })
}
