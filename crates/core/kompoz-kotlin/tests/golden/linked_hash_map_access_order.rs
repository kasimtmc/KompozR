#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn lru() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let recent = ::core::convert::identity::<::kompoz::runtime::kt::MutableMap<::std::string::String, i32>>(
            ::kompoz::runtime::kt::LinkedHashMap((16, 0.75_f32, true)),
        );
        recent.set(::std::string::String::from("a"), 1);
        recent.set(::std::string::String::from("b"), 2);
        recent.get(::std::string::String::from("a"));
        let cache = {
            #[allow(non_camel_case_types, clippy::type_complexity)]
            struct __KzObject {
                m0: ::std::rc::Rc<
                    dyn ::core::ops::Fn(
                            &::kompoz::runtime::kt::MutableMap<::std::string::String, i32>,
                            ::core::option::Option<::kompoz::runtime::kt::MutableEntry<::std::string::String, i32>>,
                        ) -> bool,
                >,
            }
            #[allow(non_snake_case, clippy::all)]
            impl ::kompoz::runtime::kt::LinkedHashMapCallbacks<::std::string::String, i32> for __KzObject {
                fn remove_eldest_entry(
                    &self,
                    map: &::kompoz::runtime::kt::MutableMap<::std::string::String, i32>,
                    eldest: ::kompoz::runtime::kt::MutableEntry<::std::string::String, i32>,
                ) -> bool {
                    (self.m0)(map, ::core::option::Option::Some(eldest))
                }
            }
            ::kompoz::runtime::kt::MutableMap::linked(
                16,
                0.75_f32,
                true,
                __KzObject {
                    m0: ::std::rc::Rc::new({
                        move |__kz_this: &::kompoz::runtime::kt::MutableMap<::std::string::String, i32>,
                              eldest: ::core::option::Option<
                            ::kompoz::runtime::kt::MutableEntry<::std::string::String, i32>,
                        >|
                              -> bool {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = (&eldest,);
                            ::kompoz::runtime::named_args!({ __kz_this.size() > 2 })
                        }
                    }),
                },
            )
        };
        cache.set(::std::string::String::from("x"), 1);
        cache.set(::std::string::String::from("y"), 2);
        cache.get(::std::string::String::from("x"));
        cache.set(::std::string::String::from("z"), 3);
        let bounded: ::kompoz::runtime::kt::MutableMap<::std::string::String, i32> = {
            #[allow(non_camel_case_types, clippy::type_complexity)]
            struct __KzObject {
                m0: ::std::rc::Rc<
                    dyn ::core::ops::Fn(
                            &::kompoz::runtime::kt::MutableMap<::std::string::String, i32>,
                            ::core::option::Option<::kompoz::runtime::kt::MutableEntry<::std::string::String, i32>>,
                        ) -> bool,
                >,
            }
            #[allow(non_snake_case, clippy::all)]
            impl ::kompoz::runtime::kt::LinkedHashMapCallbacks<::std::string::String, i32> for __KzObject {
                fn remove_eldest_entry(
                    &self,
                    map: &::kompoz::runtime::kt::MutableMap<::std::string::String, i32>,
                    eldest: ::kompoz::runtime::kt::MutableEntry<::std::string::String, i32>,
                ) -> bool {
                    (self.m0)(map, ::core::option::Option::Some(eldest))
                }
            }
            ::kompoz::runtime::kt::MutableMap::linked_with_capacity(
                4,
                __KzObject {
                    m0: ::std::rc::Rc::new({
                        move |__kz_this: &::kompoz::runtime::kt::MutableMap<::std::string::String, i32>,
                              eldest: ::core::option::Option<
                            ::kompoz::runtime::kt::MutableEntry<::std::string::String, i32>,
                        >|
                              -> bool {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = (&eldest,);
                            ::kompoz::runtime::named_args!({
                                return __kz_this.size() > 1
                                    && ::kompoz::runtime::kt::eq_nullable(
                                        &::kompoz::runtime::kt::safe!(eldest.clone(), |__kz_it1| {
                                            ::std::borrow::ToOwned::to_owned(::core::convert::AsRef::<str>::as_ref(
                                                &__kz_it1.key(),
                                            ))
                                        }),
                                        &"drop",
                                    );
                            })
                        }
                    }),
                },
            )
        };
        bounded.set(::std::string::String::from("drop"), 0);
        bounded.set(::std::string::String::from("keep"), 1);
        return ::kompoz::runtime::kt::template!(recent, " ", cache, " ", bounded);
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzLruCache {
    max: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct LruCache {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzLruCache>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn LruCache(max: i32) -> ::kompoz::runtime::kt::MutableMap<::std::string::String, i32> {
    <::kompoz::runtime::kt::MutableMap<::std::string::String, i32> as ::core::convert::From<LruCache>>::from(
        LruCache::__kz_new(max),
    )
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl LruCache {
    #[doc(hidden)]
    pub fn __kz_new(max: i32) -> LruCache {
        ::kompoz::runtime::kt::kt_class_named::<LruCache>(
            ::core::option::Option::Some("LruCache"),
            ::core::option::Option::Some("LruCache"),
        );
        ::kompoz::runtime::kt::kt_object_class::<LruCache>(::core::option::Option::None);
        let __kz_this =
            LruCache { __kz_this: ::std::rc::Rc::new(__KzLruCache { max: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(max);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, max: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.max.init(max);
        ::kompoz::runtime::named_args!({})
    }
    fn max(&self) -> i32 {
        self.__kz_this.max.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl LruCache {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for LruCache {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for LruCache {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for LruCache {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for LruCache {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for LruCache {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "LruCache",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for LruCache {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for LruCache {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<LruCache> for ::kompoz::runtime::kt::MutableMap<::std::string::String, i32> {
    fn from(o: LruCache) -> ::kompoz::runtime::kt::MutableMap<::std::string::String, i32> {
        ::kompoz::runtime::kt::MutableMap::linked(16, 0.75_f32, true, o)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::LinkedHashMapCallbacks<::std::string::String, i32> for LruCache {
    fn remove_eldest_entry(
        &self,
        map: &::kompoz::runtime::kt::MutableMap<::std::string::String, i32>,
        eldest: ::kompoz::runtime::kt::MutableEntry<::std::string::String, i32>,
    ) -> bool {
        ({
            let __kz_self = self.clone();
            move |__kz_this: &::kompoz::runtime::kt::MutableMap<::std::string::String, i32>,
                  eldest: ::core::option::Option<::kompoz::runtime::kt::MutableEntry<::std::string::String, i32>>|
                  -> bool {
                #[allow(unused_imports)]
                use ::kompoz::runtime::kt::ext::*;
                let _ = (&eldest,);
                ::kompoz::runtime::named_args!({ __kz_this.size() > __kz_self.max() })
            }
        })(map, ::core::option::Option::Some(eldest))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn cached() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(LruCache(r)), {
        let cache: ::kompoz::runtime::kt::MutableMap<::std::string::String, i32> = LruCache(2);
        cache.set(::std::string::String::from("a"), 1);
        cache.set(::std::string::String::from("b"), 2);
        cache.get(::std::string::String::from("a"));
        cache.set(::std::string::String::from("c"), 3);
        return ::kompoz::runtime::kt::template!(cache);
    })
}
