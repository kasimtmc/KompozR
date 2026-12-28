::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn describe(
    text: impl ::core::convert::Into<::std::string::String>,
    values: ::std::vec::Vec<::core::option::Option<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>>>,
) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let text: ::std::string::String = ::core::convert::Into::into(text);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::template!(text, ::kompoz::runtime::kt::KtList::size(&values))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Panel() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let system = LocalClipboard.current();
    let copied_files = {
        let system = ::kompoz::runtime::__private::capture(&system);
        move || {
            ::kompoz::runtime::kt::elvis(
                ::kompoz::runtime::kt::safe!(system.get_clip_entry_now(), |__kz_it1| __kz_it1.files()),
                || ::kompoz::runtime::kt::list_of([]),
            )
        }
    };
    let copied = remember(|| ::kompoz::runtime::mutable_state_of!(copied_files()));
    LaunchedEffect((), async {
        ::kompoz::runtime::kt::KtMutableDelegate::set_value(&copied, copied_files());
    });
    Column(
        modifier = Modifier.on_key_event({
            let copied_files = ::kompoz::runtime::__private::capture(&copied_files);
            move |e| {
                if e.r#type() != KeyEventType::KeyDown {
                    false
                } else {
                    let mut files = copied_files();
                    if ::kompoz::runtime::kt::KtList::is_not_empty(&files) {
                        describe(
                            "{} files",
                            ::std::vec![::core::option::Option::Some({
                                let __kz_any2: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                                    ::std::rc::Rc::new(::kompoz::runtime::kt::KtList::size(&files));
                                __kz_any2
                            })],
                        );
                    }
                    true
                }
            }
        }),
        content = || {
            Text(::kompoz::runtime::kt::template!(::kompoz::runtime::kt::KtList::size(
                &::kompoz::runtime::kt::KtDelegate::get_value(&copied)
            )));
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn expression_lambdas(clipboard: ::kompoz::ui::platform::Clipboard) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let files = {
            let clipboard = ::kompoz::runtime::__private::capture(&clipboard);
            move || {
                ::kompoz::runtime::kt::elvis(
                    ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it3| __kz_it3.files()),
                    || ::kompoz::runtime::kt::empty_list(),
                )
            }
        };
        let mutable = {
            let clipboard = ::kompoz::runtime::__private::capture(&clipboard);
            move || {
                ::kompoz::runtime::kt::elvis(
                    ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it4| __kz_it4.files()),
                    || ::kompoz::runtime::kt::mutable_list_of([]).to_vec(),
                )
            }
        };
        let text = {
            let clipboard = ::kompoz::runtime::__private::capture(&clipboard);
            move || {
                ::kompoz::runtime::kt::elvis(
                    ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it5| __kz_it5.read_plain_text()),
                    || ::std::string::String::from(""),
                )
            }
        };
        let count = {
            let clipboard = ::kompoz::runtime::__private::capture(&clipboard);
            move || {
                ::kompoz::runtime::kt::elvis(
                    ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it6| __kz_it6.item_count()),
                    || 0,
                )
            }
        };
        let types = {
            let clipboard = ::kompoz::runtime::__private::capture(&clipboard);
            move || {
                ::kompoz::runtime::kt::elvis(
                    ::core::option::Option::map(
                        ::kompoz::runtime::kt::safe!(
                            ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it7| {
                                ::std::borrow::ToOwned::to_owned(__kz_it7.clip_metadata())
                            }),
                            |__kz_it8| __kz_it8.mime_type_count()
                        ),
                        |__kz_v9| ::kompoz::runtime::kt::exact::<i32, _>(__kz_v9),
                    ),
                    || -1,
                )
            }
        };
        let first = {
            let clipboard = ::kompoz::runtime::__private::capture(&clipboard);
            move || {
                ::kompoz::runtime::kt::elvis(
                    ::kompoz::runtime::kt::safe!(
                        ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it10| {
                            ::core::option::Option::map(__kz_it10.get_item_at(0), ::std::borrow::ToOwned::to_owned)
                        }),
                        |__kz_it11| __kz_it11.text()
                    ),
                    || ::std::string::String::from(""),
                )
            }
        };
        let either = {
            let clipboard = ::kompoz::runtime::__private::capture(&clipboard);
            move || {
                ::kompoz::runtime::kt::elvis(
                    ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it12| __kz_it12
                        .read_plain_text()),
                    || {
                        ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it13| __kz_it13
                            .first_uri_or_null())
                    },
                )
            }
        };
        let sum = {
            let files = ::kompoz::runtime::__private::capture(&files);
            let count = ::kompoz::runtime::__private::capture(&count);
            move || {
                ::kompoz::runtime::kt::KtList::sum(&::kompoz::runtime::kt::KtList::map(
                    &::kompoz::runtime::kt::list_of([1, 2]),
                    |it| {
                        it + ::kompoz::runtime::kt::KtList::size(&files())
                            + ::kompoz::runtime::kt::exact::<i32, _>(count())
                    },
                ))
            }
        };
        let inner = {
            let files = ::kompoz::runtime::__private::capture(&files);
            let mutable = ::kompoz::runtime::__private::capture(&mutable);
            move || {
                ({
                    let files = ::kompoz::runtime::__private::capture(&files);
                    let mutable = ::kompoz::runtime::__private::capture(&mutable);
                    move || {
                        ::kompoz::runtime::kt::KtList::size(&files()) + ::kompoz::runtime::kt::KtList::size(&mutable())
                    }
                })()
            }
        };
        return describe(
            "{}",
            ::std::vec![
                ::core::option::Option::Some({
                    let __kz_any14: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                        ::std::rc::Rc::new(::kompoz::runtime::kt::KtList::size(&files()));
                    __kz_any14
                }),
                ::core::option::Option::Some({
                    let __kz_any15: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                        ::std::rc::Rc::new(::kompoz::runtime::kt::KtList::size(&mutable()));
                    __kz_any15
                }),
                ::core::option::Option::Some({
                    let __kz_any16: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> = ::std::rc::Rc::new(text());
                    __kz_any16
                }),
                ::core::option::Option::Some({
                    let __kz_any17: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> = ::std::rc::Rc::new(count());
                    __kz_any17
                }),
                ::core::option::Option::Some({
                    let __kz_any18: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> = ::std::rc::Rc::new(types());
                    __kz_any18
                }),
                ::core::option::Option::Some({
                    let __kz_any19: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> = ::std::rc::Rc::new(first());
                    __kz_any19
                }),
                ::core::option::Option::map(either(), |__kz_x21| {
                    let __kz_any20: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> = ::std::rc::Rc::new(__kz_x21);
                    __kz_any20
                }),
                ::core::option::Option::Some({
                    let __kz_any22: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> = ::std::rc::Rc::new(sum());
                    __kz_any22
                }),
                ::core::option::Option::Some({
                    let __kz_any23: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> = ::std::rc::Rc::new(inner());
                    __kz_any23
                })
            ],
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn block_lambdas(clipboard: ::kompoz::ui::platform::Clipboard) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let files = {
            let clipboard = ::kompoz::runtime::__private::capture(&clipboard);
            move || {
                let entry = clipboard.get_clip_entry_now();
                ::kompoz::runtime::kt::elvis(
                    ::kompoz::runtime::kt::safe!(entry.clone(), |__kz_it24| __kz_it24.files()),
                    || ::kompoz::runtime::kt::list_of([]),
                )
            }
        };
        let picked = {
            let clipboard = ::kompoz::runtime::__private::capture(&clipboard);
            move || {
                let mut now = ::kompoz::runtime::kt::elvis(
                    ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it25| __kz_it25.files()),
                    || ::kompoz::runtime::kt::list_of([]),
                );
                if ::kompoz::runtime::kt::KtList::is_not_empty(&now) {
                    now.clone()
                } else {
                    ::kompoz::runtime::kt::list_of([::std::string::String::from("nothing")])
                }
            }
        };
        return describe(
            "{}",
            ::std::vec![
                ::core::option::Option::Some({
                    let __kz_any26: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                        ::std::rc::Rc::new(::kompoz::runtime::kt::KtList::size(&files()));
                    __kz_any26
                }),
                ::core::option::Option::Some({
                    let __kz_any27: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                        ::std::rc::Rc::new(::kompoz::runtime::kt::KtList::size(&picked()));
                    __kz_any27
                })
            ],
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn files_or(clipboard: ::kompoz::ui::platform::Clipboard) -> ::std::vec::Vec<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::elvis(
            ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it28| __kz_it28.files()),
            || ::kompoz::runtime::kt::list_of([]),
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn files_inferred(clipboard: ::kompoz::ui::platform::Clipboard) -> ::std::vec::Vec<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::elvis(
            ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it29| __kz_it29.files()),
            || ::kompoz::runtime::kt::empty_list(),
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn text_or_other(
    clipboard: ::kompoz::ui::platform::Clipboard,
    other: impl ::core::convert::Into<::core::option::Option<::std::string::String>>,
) -> ::core::option::Option<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let other: ::core::option::Option<::std::string::String> = ::core::convert::Into::into(other);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::elvis(
            ::kompoz::runtime::kt::safe!(clipboard.get_clip_entry_now(), |__kz_it30| __kz_it30.read_plain_text()),
            || other.clone(),
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn read_only(
    edited: impl ::core::convert::Into<::core::option::Option<::kompoz::runtime::kt::MutableList<::std::string::String>>>,
) -> ::std::vec::Vec<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let edited: ::core::option::Option<::kompoz::runtime::kt::MutableList<::std::string::String>> =
        ::core::convert::Into::into(edited);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::elvis(::core::option::Option::map(edited.clone(), |__kz_v31| __kz_v31.to_vec()), || {
            ::kompoz::runtime::kt::list_of([])
        })
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn read_only_of_mutable(
    names: impl ::core::convert::Into<::core::option::Option<::kompoz::runtime::kt::ListView<::std::string::String>>>,
) -> ::kompoz::runtime::kt::ListView<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let names: ::core::option::Option<::kompoz::runtime::kt::ListView<::std::string::String>> =
        ::core::convert::Into::into(names);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::elvis(names.clone(), || {
            ::kompoz::runtime::kt::ListView::from(::kompoz::runtime::kt::mutable_list_of([]))
        })
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn sizes(
    known: impl ::core::convert::Into<::core::option::Option<::kompoz::runtime::kt::MapView<::std::string::String, i32>>>,
) -> ::kompoz::runtime::kt::MapView<::std::string::String, i32> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let known: ::core::option::Option<::kompoz::runtime::kt::MapView<::std::string::String, i32>> =
        ::core::convert::Into::into(known);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::elvis(known.clone(), || ::core::convert::Into::into(::kompoz::runtime::kt::map_of([])))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn kinds(
    known: impl ::core::convert::Into<::core::option::Option<::kompoz::runtime::kt::SetView<::std::string::String>>>,
) -> ::kompoz::runtime::kt::SetView<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let known: ::core::option::Option<::kompoz::runtime::kt::SetView<::std::string::String>> =
        ::core::convert::Into::into(known);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::elvis(known.clone(), || ::core::convert::Into::into(::kompoz::runtime::kt::set_of([])))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn given(
    known: impl ::core::convert::Into<::core::option::Option<::kompoz::runtime::kt::MapView<::std::string::String, i32>>>,
    kinds: impl ::core::convert::Into<::core::option::Option<::kompoz::runtime::kt::SetView<::std::string::String>>>,
) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let known: ::core::option::Option<::kompoz::runtime::kt::MapView<::std::string::String, i32>> =
        ::core::convert::Into::into(known);
    let kinds: ::core::option::Option<::kompoz::runtime::kt::SetView<::std::string::String>> =
        ::core::convert::Into::into(kinds);
    ::kompoz::runtime::named_args!({
        describe(
            "{} {}",
            ::std::vec![
                ::core::option::Option::Some({
                    let __kz_any32: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> = ::std::rc::Rc::new(
                        (::kompoz::runtime::kt::elvis(known.clone(), || {
                            ::core::convert::Into::into(::kompoz::runtime::kt::empty_map())
                        }))
                        .size(),
                    );
                    __kz_any32
                }),
                ::core::option::Option::Some({
                    let __kz_any33: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> = ::std::rc::Rc::new(
                        (::kompoz::runtime::kt::elvis(kinds.clone(), || {
                            ::core::convert::Into::into(::kompoz::runtime::kt::empty_set())
                        }))
                        .size(),
                    );
                    __kz_any33
                })
            ],
        )
    })
}
