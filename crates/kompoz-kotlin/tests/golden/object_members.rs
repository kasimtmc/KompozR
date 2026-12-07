#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Counter: ::kompoz::runtime::kt::KtObject {
    fn count(&self) -> i32;
    fn label(&self) -> ::std::string::String;
    fn set_label(&self, value: ::std::string::String);
    fn bump(&self) -> i32;
    #[doc(hidden)]
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        ::core::ptr::addr_eq(self as *const Self as *const (), other as *const dyn ::core::any::Any as *const ())
    }
    #[doc(hidden)]
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        let name = ::std::any::type_name::<Self>();
        let name = name.split('<').next().unwrap_or(name);
        let name = name.rsplit("::").next().unwrap_or(name);
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string(name, self as *const Self as *const ()));
    }
    #[doc(hidden)]
    fn __kz_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self as *const Self as *const ())
    }
    #[doc(hidden)]
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = to;
        ::core::option::Option::None
    }
    #[doc(hidden)]
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        ::kompoz::runtime::kt::KtObject::as_any(self)
    }
    #[doc(hidden)]
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        ::kompoz::runtime::kt::KtClassOf::kt_class_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for dyn Counter {
    fn eq(&self, other: &Self) -> bool {
        Counter::__kz_eq(self, Counter::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Counter {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Counter {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Counter::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Counter {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Counter::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Counter {
    fn kt_hash_code(&self) -> i32 {
        Counter::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Counter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Counter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Counter {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Counter::__kz_object(self), || {
            Counter::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn make_counter(start: i32) -> ::std::rc::Rc<dyn Counter> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let outside = ::kompoz::runtime::kt::Ref::new(0);
        return {
            let count = ::kompoz::runtime::kt::Ref::new(start);
            let label = ::kompoz::runtime::kt::Ref::new(::std::string::String::from("sayaç"));
            let step = 2;
            ::kompoz::runtime::kt::run(|| {
                ::kompoz::runtime::kt::println(::kompoz::runtime::kt::template!(
                    "init ",
                    ::kompoz::runtime::kt::KtDelegate::get_value(&count)
                ))
            });
            {
                #[allow(non_camel_case_types)]
                struct __KzObject<F0, F1, F2, F3> {
                    m0: F0,
                    m1: F1,
                    m2: F2,
                    m3: F3,
                }
                impl<
                    F0: ::core::ops::Fn() -> i32 + 'static,
                    F1: ::core::ops::Fn() -> ::std::string::String + 'static,
                    F2: ::core::ops::Fn(::std::string::String) + 'static,
                    F3: ::core::ops::Fn() -> i32 + 'static,
                > Counter for __KzObject<F0, F1, F2, F3>
                {
                    fn count(&self) -> i32 {
                        (self.m0)()
                    }
                    fn label(&self) -> ::std::string::String {
                        (self.m1)()
                    }
                    fn set_label(&self, value: ::std::string::String) {
                        (self.m2)(value)
                    }
                    fn bump(&self) -> i32 {
                        (self.m3)()
                    }
                }
                impl<F0, F1, F2, F3> ::core::cmp::PartialEq for __KzObject<F0, F1, F2, F3> {
                    fn eq(&self, other: &Self) -> bool {
                        ::core::ptr::eq(self, other)
                    }
                }
                impl<F0, F1, F2, F3> ::core::fmt::Debug for __KzObject<F0, F1, F2, F3> {
                    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        ::core::write!(f, "<object>@{:p}", self)
                    }
                }
                let __kz_object1: ::std::rc::Rc<dyn Counter> = ::std::rc::Rc::new(__KzObject {
                    m0: {
                        let count = ::core::clone::Clone::clone(&count);
                        move || -> i32 {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = ();
                            ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtDelegate::get_value(&count) })
                        }
                    },
                    m1: {
                        let label = ::core::clone::Clone::clone(&label);
                        move || -> ::std::string::String {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = ();
                            ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtDelegate::get_value(&label) })
                        }
                    },
                    m2: {
                        let label = ::core::clone::Clone::clone(&label);
                        move |value: ::std::string::String| {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = (&value,);
                            ::kompoz::runtime::named_args!({
                                ::kompoz::runtime::kt::KtMutableDelegate::set_value(&label, value.clone());
                            })
                        }
                    },
                    m3: {
                        let count = ::core::clone::Clone::clone(&count);
                        let step = ::core::clone::Clone::clone(&step);
                        let outside = ::core::clone::Clone::clone(&outside);
                        move || -> i32 {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = ();
                            ::kompoz::runtime::named_args!({
                                ::kompoz::runtime::kt::KtMutableDelegate::set_value(
                                    &count,
                                    ::kompoz::runtime::kt::KtDelegate::get_value(&count) + step,
                                );
                                ::kompoz::runtime::kt::post_inc(&outside);
                                return ::kompoz::runtime::kt::KtDelegate::get_value(&count);
                            })
                        }
                    },
                });
                __kz_object1
            }
        };
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct PlateBase {
    name: ::kompoz::runtime::kt::KtVal<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl PlateBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        PlateBase { name: ::kompoz::runtime::kt::KtVal::new() }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait PlateOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_plate(&self) -> &PlateBase;
    fn name(&self) -> ::std::string::String {
        self.__kz_plate().name.get()
    }
    #[doc(hidden)]
    fn __kz_plate_init(&self, name: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_plate().name.init(::core::clone::Clone::clone(&name));
        })
    }
    fn area(&self) -> i32;
    #[doc(hidden)]
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        ::core::ptr::addr_eq(self as *const Self as *const (), other as *const dyn ::core::any::Any as *const ())
    }
    #[doc(hidden)]
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        let name = ::std::any::type_name::<Self>();
        let name = name.split('<').next().unwrap_or(name);
        let name = name.rsplit("::").next().unwrap_or(name);
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string(name, self as *const Self as *const ()));
    }
    #[doc(hidden)]
    fn __kz_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self as *const Self as *const ())
    }
    #[doc(hidden)]
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = to;
        ::core::option::Option::None
    }
    #[doc(hidden)]
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        ::kompoz::runtime::kt::KtObject::as_any(self)
    }
    #[doc(hidden)]
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        ::kompoz::runtime::kt::KtClassOf::kt_class_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for dyn PlateOpen {
    fn eq(&self, other: &Self) -> bool {
        PlateOpen::__kz_eq(self, PlateOpen::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn PlateOpen {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn PlateOpen {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(PlateOpen::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn PlateOpen {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        PlateOpen::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn PlateOpen {
    fn kt_hash_code(&self) -> i32 {
        PlateOpen::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn PlateOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn PlateOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn PlateOpen {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(PlateOpen::__kz_object(self), || {
            PlateOpen::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn square(side: i32) -> ::std::rc::Rc<dyn PlateOpen> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        {
            #[allow(non_camel_case_types, clippy::type_complexity)]
            struct __KzObject {
                #[doc(hidden)]
                pub __kz_super: PlateBase,
                m0: ::std::rc::Rc<dyn ::core::ops::Fn(&__KzObject) -> i32>,
            }
            #[allow(non_snake_case, clippy::all)]
            impl PlateOpen for __KzObject {
                fn __kz_plate(&self) -> &PlateBase {
                    &self.__kz_super
                }
                fn area(&self) -> i32 {
                    (self.m0)(self)
                }
            }
            let __kz_o = __KzObject {
                __kz_super: PlateBase::__kz_empty(),
                m0: ::std::rc::Rc::new({
                    let side = ::core::clone::Clone::clone(&side);
                    move |__kz_this: &__KzObject| -> i32 {
                        #[allow(unused_imports)]
                        use ::kompoz::runtime::kt::ext::*;
                        let _ = ();
                        ::kompoz::runtime::named_args!({ side * side })
                    }
                }),
            };
            PlateOpen::__kz_plate_init(&__kz_o, ::std::string::String::from(::std::string::String::from("kare")));
            let __kz_object2: ::std::rc::Rc<dyn PlateOpen> = ::std::rc::Rc::new(__kz_o);
            __kz_object2
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Greeter: ::kompoz::runtime::kt::KtObject {
    fn greet(&self) -> ::std::string::String;
    fn __kz_greeter_bye(&self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::std::string::String::from("hoşça kal") })
    }
    fn bye(&self) -> ::std::string::String {
        self.__kz_greeter_bye()
    }
    #[doc(hidden)]
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        ::core::ptr::addr_eq(self as *const Self as *const (), other as *const dyn ::core::any::Any as *const ())
    }
    #[doc(hidden)]
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        let name = ::std::any::type_name::<Self>();
        let name = name.split('<').next().unwrap_or(name);
        let name = name.rsplit("::").next().unwrap_or(name);
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string(name, self as *const Self as *const ()));
    }
    #[doc(hidden)]
    fn __kz_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self as *const Self as *const ())
    }
    #[doc(hidden)]
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = to;
        ::core::option::Option::None
    }
    #[doc(hidden)]
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        ::kompoz::runtime::kt::KtObject::as_any(self)
    }
    #[doc(hidden)]
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        ::kompoz::runtime::kt::KtClassOf::kt_class_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for dyn Greeter {
    fn eq(&self, other: &Self) -> bool {
        Greeter::__kz_eq(self, Greeter::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Greeter {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Greeter {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Greeter::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Greeter {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Greeter::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Greeter {
    fn kt_hash_code(&self) -> i32 {
        Greeter::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Greeter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Greeter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Greeter {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Greeter::__kz_object(self), || {
            Greeter::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn loud(g: ::std::rc::Rc<dyn Greeter>) -> ::std::rc::Rc<dyn Greeter> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        {
            #[allow(non_camel_case_types, clippy::type_complexity)]
            struct __KzObject {
                __kz_by0: ::std::rc::Rc<dyn Greeter>,
                m0: ::std::rc::Rc<dyn ::core::ops::Fn(&__KzObject) -> ::std::string::String>,
            }
            #[allow(non_snake_case, clippy::all)]
            impl Greeter for __KzObject {
                fn greet(&self) -> ::std::string::String {
                    (self.m0)(self)
                }
                fn bye(&self) -> ::std::string::String {
                    Greeter::bye(&*self.__kz_by0)
                }
            }
            let __kz_o = __KzObject {
                __kz_by0: g.clone(),
                m0: ::std::rc::Rc::new({
                    let g = ::core::clone::Clone::clone(&g);
                    move |__kz_this: &__KzObject| -> ::std::string::String {
                        #[allow(unused_imports)]
                        use ::kompoz::runtime::kt::ext::*;
                        let _ = ();
                        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtStr::uppercase(&g.greet()) })
                    }
                }),
            };
            let __kz_object3: ::std::rc::Rc<dyn Greeter> = ::std::rc::Rc::new(__kz_o);
            __kz_object3
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Loader: ::kompoz::runtime::kt::KtObject {
    fn load(&self, key: ::std::string::String) -> ::kompoz::runtime::kt::KtFuture<'_, ::std::string::String>;
    #[doc(hidden)]
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        ::core::ptr::addr_eq(self as *const Self as *const (), other as *const dyn ::core::any::Any as *const ())
    }
    #[doc(hidden)]
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        let name = ::std::any::type_name::<Self>();
        let name = name.split('<').next().unwrap_or(name);
        let name = name.rsplit("::").next().unwrap_or(name);
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string(name, self as *const Self as *const ()));
    }
    #[doc(hidden)]
    fn __kz_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self as *const Self as *const ())
    }
    #[doc(hidden)]
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = to;
        ::core::option::Option::None
    }
    #[doc(hidden)]
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        ::kompoz::runtime::kt::KtObject::as_any(self)
    }
    #[doc(hidden)]
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        ::kompoz::runtime::kt::KtClassOf::kt_class_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for dyn Loader {
    fn eq(&self, other: &Self) -> bool {
        Loader::__kz_eq(self, Loader::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Loader {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Loader {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Loader::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Loader {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Loader::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Loader {
    fn kt_hash_code(&self) -> i32 {
        Loader::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Loader {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Loader {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Loader {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Loader::__kz_object(self), || {
            Loader::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn loader(prefix: impl ::core::convert::Into<::std::string::String>) -> ::std::rc::Rc<dyn Loader> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let prefix: ::std::string::String = ::core::convert::Into::into(prefix);
    ::kompoz::runtime::named_args!({
        {
            #[allow(non_camel_case_types)]
            struct __KzObject<F0> {
                m0: F0,
            }
            impl<
                F0: ::core::ops::Fn(
                        ::std::string::String,
                    )
                        -> ::kompoz::runtime::kt::KtFuture<'static, ::std::string::String>
                    + 'static,
            > Loader for __KzObject<F0>
            {
                fn load(
                    &self,
                    key: ::std::string::String,
                ) -> ::kompoz::runtime::kt::KtFuture<'_, ::std::string::String> {
                    (self.m0)(key)
                }
            }
            impl<F0> ::core::cmp::PartialEq for __KzObject<F0> {
                fn eq(&self, other: &Self) -> bool {
                    ::core::ptr::eq(self, other)
                }
            }
            impl<F0> ::core::fmt::Debug for __KzObject<F0> {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    ::core::write!(f, "<object>@{:p}", self)
                }
            }
            let __kz_object4: ::std::rc::Rc<dyn Loader> = ::std::rc::Rc::new(__KzObject {
                m0: {
                    let prefix = ::core::clone::Clone::clone(&prefix);
                    move | key : :: std :: string :: String | -> :: kompoz :: runtime :: kt :: KtFuture < 'static , :: std :: string :: String > { let prefix = :: core :: clone :: Clone :: clone (& prefix) ; :: std :: boxed :: Box :: pin (async move { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; let _ = (& key ,) ; :: kompoz :: runtime :: named_args ! ({ :: kompoz :: runtime :: kt :: template ! (prefix , key) }) }) }
                },
            });
            __kz_object4
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct ModeBase {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ModeBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        ModeBase {}
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait ModeOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_mode(&self) -> &ModeBase;
    #[doc(hidden)]
    fn __kz_mode_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({})
    }
    #[doc(hidden)]
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        ::core::ptr::addr_eq(self as *const Self as *const (), other as *const dyn ::core::any::Any as *const ())
    }
    #[doc(hidden)]
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        let name = ::std::any::type_name::<Self>();
        let name = name.split('<').next().unwrap_or(name);
        let name = name.rsplit("::").next().unwrap_or(name);
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string(name, self as *const Self as *const ()));
    }
    #[doc(hidden)]
    fn __kz_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self as *const Self as *const ())
    }
    #[doc(hidden)]
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = to;
        ::core::option::Option::None
    }
    #[doc(hidden)]
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        ::kompoz::runtime::kt::KtObject::as_any(self)
    }
    #[doc(hidden)]
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        ::kompoz::runtime::kt::KtClassOf::kt_class_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub enum Mode {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Mode {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        match *self {
            _ => {}
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Mode {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Mode {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ModeOpen for Mode {
    fn __kz_mode(&self) -> &ModeBase {
        match *self {}
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        other.downcast_ref::<Self>().is_some_and(|o| o == self) || match *self {}
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        ::kompoz::runtime::kt::KtToString::kt_write(self, __kz_out)
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = &to;
        match *self {}
    }
    fn __kz_hash_code(&self) -> i32 {
        match *self {}
    }
    fn __kz_mode_init(&self) {}
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzClosed {
    n: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Closed {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzClosed>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Closed(n: i32) -> Closed {
    Closed::__kz_new(n)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Closed {
    #[doc(hidden)]
    pub fn __kz_new(n: i32) -> Closed {
        ::kompoz::runtime::kt::kt_class_named::<Closed>(
            ::core::option::Option::Some("Closed"),
            ::core::option::Option::Some("Closed"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Closed>(::core::option::Option::None);
        let __kz_this = Closed { __kz_this: ::std::rc::Rc::new(__KzClosed { n: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(n);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, n: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.n.init(n);
        ::kompoz::runtime::named_args!({})
    }
    pub fn n(&self) -> i32 {
        self.__kz_this.n.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Closed {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Closed {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Closed {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Closed {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Closed {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Closed {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Closed",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Closed {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Closed {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Wrapper: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        ::core::ptr::addr_eq(self as *const Self as *const (), other as *const dyn ::core::any::Any as *const ())
    }
    #[doc(hidden)]
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        let name = ::std::any::type_name::<Self>();
        let name = name.split('<').next().unwrap_or(name);
        let name = name.rsplit("::").next().unwrap_or(name);
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string(name, self as *const Self as *const ()));
    }
    #[doc(hidden)]
    fn __kz_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self as *const Self as *const ())
    }
    #[doc(hidden)]
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = to;
        ::core::option::Option::None
    }
    #[doc(hidden)]
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        ::kompoz::runtime::kt::KtObject::as_any(self)
    }
    #[doc(hidden)]
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        ::kompoz::runtime::kt::KtClassOf::kt_class_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait WrapperExt: Wrapper {
    fn wrap<T: ::core::clone::Clone + 'static>(&self, x: T) -> ::std::vec::Vec<T> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<RepeaterObject>()
        {
            return RepeaterObject::wrap::<T>(__kz_o, x);
        }
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::TODO(::core::option::Option::Some(&::std::string::String::from(
                "abstract function wrap called on an object that doesn't override it",
            )))
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzS: Wrapper + ?::core::marker::Sized> WrapperExt for __KzS {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for dyn Wrapper {
    fn eq(&self, other: &Self) -> bool {
        Wrapper::__kz_eq(self, Wrapper::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Wrapper {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Wrapper {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Wrapper::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Wrapper {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Wrapper::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Wrapper {
    fn kt_hash_code(&self) -> i32 {
        Wrapper::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Wrapper {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Wrapper {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Wrapper {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Wrapper::__kz_object(self), || {
            Wrapper::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn repeater(times: i32) -> ::std::rc::Rc<dyn Wrapper> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(RepeaterObject()), {
        {
            let __kz_shared5: ::std::rc::Rc<dyn Wrapper> = ::std::rc::Rc::new({
                let __kz_capturing0 = ::kompoz::runtime::kt::capturing(__KzEnvRepeaterObject { cap_times: times });
                RepeaterObject()
            });
            __kz_shared5
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzRepeaterObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvRepeaterObject,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct RepeaterObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzRepeaterObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn RepeaterObject() -> RepeaterObject {
    RepeaterObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl RepeaterObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> RepeaterObject {
        ::kompoz::runtime::kt::kt_class_named::<RepeaterObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<RepeaterObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<RepeaterObject>(), |__kz_o| {
                Wrapper::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<RepeaterObject>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<RepeaterObject>().is_some_and(|__kz_a| Wrapper::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = RepeaterObject {
            __kz_this: ::std::rc::Rc::new(__KzRepeaterObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvRepeaterObject>(),
            }),
        };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_times = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_times);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl RepeaterObject {
    pub fn wrap<T: ::core::clone::Clone + 'static>(&self, x: T) -> ::std::vec::Vec<T> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_times = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_times);
        let _ = (&x,);
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::KtList::map(&(::kompoz::runtime::kt::range_to(1, __kz_cap_times)), |_| x.clone())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for RepeaterObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for RepeaterObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for RepeaterObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for RepeaterObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for RepeaterObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for RepeaterObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for RepeaterObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Wrapper for RepeaterObject {
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        other.downcast_ref::<Self>().is_some_and(|o| o == self)
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        ::kompoz::runtime::kt::KtToString::kt_write(self, __kz_out)
    }
    fn __kz_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self)
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Wrapper>>() {
            let o: ::std::rc::Rc<dyn Wrapper> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>>() {
            let o: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        ::core::option::Option::None
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<RepeaterObject> for ::std::rc::Rc<dyn Wrapper> {
    fn eq(&self, other: &RepeaterObject) -> bool {
        Wrapper::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Wrapper>> for RepeaterObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Wrapper>) -> bool {
        Wrapper::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Wrapper>> for RepeaterObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Wrapper>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvRepeaterObject {
    pub cap_times: i32,
}
// error 55:38: an object expression can't extend the sealed `Mode` (Kotlin's rule: a sealed type's subclasses are declared, not local or anonymous)
// error 61:36: `Closed` is final: it can't be extended (Kotlin's rule)
// error 65:34: an object expression can't extend the sealed `Mode` (Kotlin's rule: a sealed type's subclasses are declared, not local or anonymous)
