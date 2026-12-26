::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Source<T>: ::kompoz::runtime::kt::KtObject {
    fn get(&self) -> T;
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn Source<T> {
    fn eq(&self, other: &Self) -> bool {
        Source::<T>::__kz_eq(self, Source::<T>::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn Source<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn Source<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Source::<T>::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn Source<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Source::<T>::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn Source<T> {
    fn kt_hash_code(&self) -> i32 {
        Source::<T>::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for dyn Source<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for dyn Source<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, __KzT: ::core::any::Any + ::core::clone::Clone>
    ::kompoz::runtime::kt::KtAs<__KzT> for dyn Source<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Source::<T>::__kz_object(self), || {
            Source::<T>::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzHolder<T> {
    value: ::kompoz::runtime::kt::KtVal<T>,
    last: ::kompoz::runtime::kt::KtVar<T>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Holder<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzHolder<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Holder<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString>(value: T) -> Holder<T> {
    Holder::__kz_new(value)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> Holder<T> {
    #[doc(hidden)]
    pub fn __kz_new(value: T) -> Holder<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Holder"),
            ::core::option::Option::Some("Holder"),
        );
        let __kz_this = Holder {
            __kz_this: ::std::rc::Rc::new(__KzHolder {
                value: ::kompoz::runtime::kt::KtVal::new(),
                last: ::kompoz::runtime::kt::KtVar::new(),
            }),
        };
        __kz_this.__kz_init(value);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, value: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.value.init(::core::clone::Clone::clone(&value));
        ::kompoz::runtime::named_args!({
            self.__kz_this.last.set(value.clone());
        })
    }
    pub fn value(&self) -> T {
        self.__kz_this.value.get()
    }
    pub fn source(&self) -> ::std::rc::Rc<dyn Source<T>> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                #[allow(non_camel_case_types)]
                struct __KzObject<T, F0> {
                    m0: F0,
                    __kz_types: ::core::marker::PhantomData<fn() -> (T,)>,
                }
                impl<
                    T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString,
                    F0: ::core::ops::Fn() -> T + 'static,
                > Source<T> for __KzObject<T, F0>
                {
                    fn get(&self) -> T {
                        (self.m0)()
                    }
                }
                impl<T, F0> ::core::cmp::PartialEq for __KzObject<T, F0> {
                    fn eq(&self, other: &Self) -> bool {
                        ::core::ptr::eq(self, other)
                    }
                }
                impl<T, F0> ::core::fmt::Debug for __KzObject<T, F0> {
                    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        ::core::write!(f, "<object>@{:p}", self)
                    }
                }
                let __kz_object1: ::std::rc::Rc<dyn Source<T>> = ::std::rc::Rc::new(__KzObject {
                    m0: {
                        let __kz_weak_self = ::std::rc::Rc::downgrade(&self.__kz_this);
                        move || -> T {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = ();
                            ::kompoz::runtime::named_args!({
                                #[allow(unused_variables)]
                                let __kz_self = Self {
                                    __kz_this: ::core::convert::Into::into(
                                        __kz_weak_self
                                            .upgrade()
                                            .expect("the object whose initializer made this closure"),
                                    ),
                                };
                                __kz_self.value()
                            })
                        }
                    },
                    __kz_types: ::core::marker::PhantomData::<fn() -> (T,)>,
                });
                __kz_object1
            }
        })
    }
    pub fn last(&self) -> T {
        self.__kz_this.last.get()
    }
    pub fn set_last(&self, value: T) {
        self.__kz_this.last.set(value)
    }
    pub fn described(&self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            let s = {
                #[allow(non_camel_case_types)]
                struct __KzObject<T, F0> {
                    m0: F0,
                    __kz_types: ::core::marker::PhantomData<fn() -> (T,)>,
                }
                impl<
                    T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString,
                    F0: ::core::ops::Fn() -> ::std::string::String + 'static,
                > Source<::std::string::String> for __KzObject<T, F0>
                {
                    fn get(&self) -> ::std::string::String {
                        (self.m0)()
                    }
                }
                impl<T, F0> ::core::cmp::PartialEq for __KzObject<T, F0> {
                    fn eq(&self, other: &Self) -> bool {
                        ::core::ptr::eq(self, other)
                    }
                }
                impl<T, F0> ::core::fmt::Debug for __KzObject<T, F0> {
                    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        ::core::write!(f, "<object>@{:p}", self)
                    }
                }
                let __kz_object2: ::std::rc::Rc<dyn Source<::std::string::String>> = ::std::rc::Rc::new(__KzObject {
                    m0: {
                        let __kz_weak_self = ::std::rc::Rc::downgrade(&self.__kz_this);
                        move || -> ::std::string::String {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = ();
                            ::kompoz::runtime::named_args!({
                                #[allow(unused_variables)]
                                let __kz_self = Self {
                                    __kz_this: ::core::convert::Into::into(
                                        __kz_weak_self
                                            .upgrade()
                                            .expect("the object whose initializer made this closure"),
                                    ),
                                };
                                ::kompoz::runtime::kt::template!(
                                    "held ",
                                    __kz_self.value(),
                                    ", last ",
                                    __kz_self.last()
                                )
                            })
                        }
                    },
                    __kz_types: ::core::marker::PhantomData::<fn() -> (T,)>,
                });
                __kz_object2
            };
            return s.get();
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> Holder<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::cmp::PartialEq for Holder<T> {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::cmp::Eq for Holder<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::hash::Hash for Holder<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::kompoz::runtime::kt::KtHashCode
    for Holder<T>
{
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::kompoz::runtime::kt::KtToString
    for Holder<T>
{
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Holder",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::fmt::Display for Holder<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::fmt::Debug for Holder<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn accessor_objects() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Holder(r)), {
        let h = Holder(4);
        h.set_last(7);
        return ::kompoz::runtime::kt::template!(
            h.source().get(),
            " ",
            Holder(::std::string::String::from("pear")).source().get(),
            " ",
            h.described()
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Mapper: ::kompoz::runtime::kt::KtObject {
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
pub trait MapperExt: Mapper {
    fn map<R: ::core::clone::Clone + 'static>(&self, f: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> R>) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<MappedInLambdaObject>()
        {
            return MappedInLambdaObject::map::<R>(__kz_o, {
                let __kz_f = ::core::clone::Clone::clone(&f);
                move |__kz_a0| __kz_f(__kz_a0)
            });
        }
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<TopMapperObject>()
        {
            return TopMapperObject::map::<R>(__kz_o, {
                let __kz_f = ::core::clone::Clone::clone(&f);
                move |__kz_a0| __kz_f(__kz_a0)
            });
        }
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<ExtMapperObject>()
        {
            return ExtMapperObject::map::<R>(__kz_o, {
                let __kz_f = ::core::clone::Clone::clone(&f);
                move |__kz_a0| __kz_f(__kz_a0)
            });
        }
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<InLocalFunObject>()
        {
            return InLocalFunObject::map::<R>(__kz_o, {
                let __kz_f = ::core::clone::Clone::clone(&f);
                move |__kz_a0| __kz_f(__kz_a0)
            });
        }
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<MapperObject>()
        {
            return MapperObject::map::<R>(__kz_o, {
                let __kz_f = ::core::clone::Clone::clone(&f);
                move |__kz_a0| __kz_f(__kz_a0)
            });
        }
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<MObject>()
        {
            return MObject::map::<R>(__kz_o, {
                let __kz_f = ::core::clone::Clone::clone(&f);
                move |__kz_a0| __kz_f(__kz_a0)
            });
        }
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<MakeObject>()
        {
            return MakeObject::map::<R>(__kz_o, {
                let __kz_f = ::core::clone::Clone::clone(&f);
                move |__kz_a0| __kz_f(__kz_a0)
            });
        }
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<Mapper2Object>()
        {
            return Mapper2Object::map::<R>(__kz_o, {
                let __kz_f = ::core::clone::Clone::clone(&f);
                move |__kz_a0| __kz_f(__kz_a0)
            });
        }
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::TODO(::core::option::Option::Some(&::std::string::String::from(
                "abstract function map called on an object that doesn't override it",
            )))
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzS: Mapper + ?::core::marker::Sized> MapperExt for __KzS {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for dyn Mapper {
    fn eq(&self, other: &Self) -> bool {
        Mapper::__kz_eq(self, Mapper::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Mapper {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Mapper {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Mapper::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Mapper {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Mapper::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Mapper {
    fn kt_hash_code(&self) -> i32 {
        Mapper::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Mapper {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Mapper {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Mapper {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Mapper::__kz_object(self), || {
            Mapper::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Shower: ::kompoz::runtime::kt::KtObject {
    fn shown(&self, __kz_ext: &i32) -> ::std::string::String;
    fn __kz_shower_show(&self, x: i32) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ self.shown(&x) })
    }
    fn show(&self, x: i32) -> ::std::string::String {
        self.__kz_shower_show(x)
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
impl ::core::cmp::PartialEq for dyn Shower {
    fn eq(&self, other: &Self) -> bool {
        Shower::__kz_eq(self, Shower::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Shower {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Shower {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Shower::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Shower {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Shower::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Shower {
    fn kt_hash_code(&self) -> i32 {
        Shower::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Shower {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Shower {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Shower {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Shower::__kz_object(self), || {
            Shower::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzMaker {
    base: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Maker {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMaker>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Maker(base: i32) -> Maker {
    Maker::__kz_new(base)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Maker {
    #[doc(hidden)]
    pub fn __kz_new(base: i32) -> Maker {
        ::kompoz::runtime::kt::kt_class_named::<Maker>(
            ::core::option::Option::Some("Maker"),
            ::core::option::Option::Some("Maker"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Maker>(::core::option::Option::None);
        let __kz_this =
            Maker { __kz_this: ::std::rc::Rc::new(__KzMaker { base: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(base);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, base: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.base.init(base);
        ::kompoz::runtime::named_args!({})
    }
    pub fn base(&self) -> i32 {
        self.__kz_this.base.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Maker {
    pub fn mapper(&self) -> ::std::rc::Rc<dyn Mapper> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(MapperObject()), {
            let count = ::kompoz::runtime::kt::Ref::new(1);
            let twice: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> i32> = ::std::rc::Rc::new({
                move |x: i32| -> i32 {
                    #[allow(unused_imports)]
                    use ::kompoz::runtime::kt::ext::*;
                    ::kompoz::runtime::named_args!({ x * 2 })
                }
            });
            let untyped = self.base() + 1;
            let m = {
                let __kz_capturing0 = ::kompoz::runtime::kt::capturing(__KzEnvMapperObject {
                    cap_count: ::core::clone::Clone::clone(&count),
                    cap_twice: ::core::clone::Clone::clone(&twice),
                    cap_untyped: untyped,
                    cap_this0: self.clone(),
                });
                MapperObject()
            };
            ::kompoz::runtime::kt::KtMutableDelegate::set_value(&count, 10);
            return {
                let __kz_shared3: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new(m.clone());
                __kz_shared3
            };
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Maker {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Maker {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Maker {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Maker {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Maker {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Maker",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Maker {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Maker {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzMapperObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvMapperObject,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct MapperObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMapperObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn MapperObject() -> MapperObject {
    MapperObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MapperObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> MapperObject {
        ::kompoz::runtime::kt::kt_class_named::<MapperObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<MapperObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<MapperObject>(), |__kz_o| {
                Mapper::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<MapperObject>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<MapperObject>().is_some_and(|__kz_a| Mapper::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = MapperObject {
            __kz_this: ::std::rc::Rc::new(__KzMapperObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvMapperObject>(),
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
        let __kz_cap_count = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_count);
        #[allow(unused_variables)]
        let __kz_cap_twice = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_twice);
        #[allow(unused_variables)]
        let __kz_cap_untyped = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_untyped);
        #[allow(unused_variables)]
        let __kz_cap_this0 = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_this0);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl MapperObject {
    pub fn map<R: ::core::clone::Clone + 'static>(&self, f: impl ::core::ops::Fn(i32) -> R + 'static) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_count = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_count);
        #[allow(unused_variables)]
        let __kz_cap_twice = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_twice);
        #[allow(unused_variables)]
        let __kz_cap_untyped = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_untyped);
        #[allow(unused_variables)]
        let __kz_cap_this0 = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_this0);
        let _ = (&f,);
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::post_inc(&__kz_cap_count);
            return f(__kz_cap_twice(__kz_cap_untyped)
                + ::kompoz::runtime::kt::KtDelegate::get_value(&__kz_cap_count) * 100
                + __kz_cap_this0.base());
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for MapperObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for MapperObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for MapperObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for MapperObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for MapperObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for MapperObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for MapperObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Mapper for MapperObject {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Mapper>>() {
            let o: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<MapperObject> for ::std::rc::Rc<dyn Mapper> {
    fn eq(&self, other: &MapperObject) -> bool {
        Mapper::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Mapper>> for MapperObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Mapper>) -> bool {
        Mapper::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Mapper>> for MapperObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Mapper>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvMapperObject {
    pub cap_count: ::kompoz::runtime::kt::Ref<i32>,
    pub cap_twice: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> i32>,
    pub cap_untyped: i32,
    pub cap_this0: Maker,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn mapped_in_member() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Maker(r)), {
        let m = Maker(1).mapper();
        return ::kompoz::runtime::kt::template!(
            m.map({
                let __kz_f4: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> _> =
                    ::std::rc::Rc::new(move |it: i32| ::kompoz::runtime::kt::template!("v", it));
                __kz_f4
            }),
            " ",
            m.map({
                let __kz_f5: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> _> = ::std::rc::Rc::new(move |it: i32| it + 1);
                __kz_f5
            })
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn mapped_in_lambda() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(MappedInLambdaObject()), {
        let make = move |k: i32| {
            let __kz_capturing0 = ::kompoz::runtime::kt::capturing(__KzEnvMappedInLambdaObject { cap_k: k });
            MappedInLambdaObject()
        };
        return make(5).map(move |it: i32| ::kompoz::runtime::kt::template!("k", it));
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzMappedInLambdaObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvMappedInLambdaObject,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct MappedInLambdaObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMappedInLambdaObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn MappedInLambdaObject() -> MappedInLambdaObject {
    MappedInLambdaObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MappedInLambdaObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> MappedInLambdaObject {
        ::kompoz::runtime::kt::kt_class_named::<MappedInLambdaObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<MappedInLambdaObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<MappedInLambdaObject>(), |__kz_o| {
                Mapper::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<MappedInLambdaObject>(::core::option::Option::Some(
            |__kz_a, __kz_b| {
                __kz_a.downcast_ref::<MappedInLambdaObject>().is_some_and(|__kz_a| Mapper::__kz_eq(__kz_a, __kz_b))
            },
        ));
        let __kz_this = MappedInLambdaObject {
            __kz_this: ::std::rc::Rc::new(__KzMappedInLambdaObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvMappedInLambdaObject>(),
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
        let __kz_cap_k = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_k);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl MappedInLambdaObject {
    pub fn map<R: ::core::clone::Clone + 'static>(&self, f: impl ::core::ops::Fn(i32) -> R + 'static) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_k = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_k);
        let _ = (&f,);
        ::kompoz::runtime::named_args!({ f(__kz_cap_k) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for MappedInLambdaObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for MappedInLambdaObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for MappedInLambdaObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for MappedInLambdaObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for MappedInLambdaObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for MappedInLambdaObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for MappedInLambdaObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Mapper for MappedInLambdaObject {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Mapper>>() {
            let o: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<MappedInLambdaObject> for ::std::rc::Rc<dyn Mapper> {
    fn eq(&self, other: &MappedInLambdaObject) -> bool {
        Mapper::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Mapper>> for MappedInLambdaObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Mapper>) -> bool {
        Mapper::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Mapper>> for MappedInLambdaObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Mapper>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvMappedInLambdaObject {
    pub cap_k: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn shown_with_var() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(ShownWithVarObject()), {
        let prefix = ::kompoz::runtime::kt::Ref::new(::std::string::String::from("#"));
        let s = {
            let __kz_capturing0 = ::kompoz::runtime::kt::capturing(__KzEnvShownWithVarObject {
                cap_prefix: ::core::clone::Clone::clone(&prefix),
            });
            ShownWithVarObject()
        };
        let first = s.r#show(3);
        ::kompoz::runtime::kt::KtMutableDelegate::set_value(&prefix, ::std::string::String::from("n"));
        return ::kompoz::runtime::kt::template!(first, " ", s.r#show(4));
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzShownWithVarObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvShownWithVarObject,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct ShownWithVarObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzShownWithVarObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn ShownWithVarObject() -> ShownWithVarObject {
    ShownWithVarObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShownWithVarObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> ShownWithVarObject {
        ::kompoz::runtime::kt::kt_class_named::<ShownWithVarObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<ShownWithVarObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<ShownWithVarObject>(), |__kz_o| {
                Shower::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<ShownWithVarObject>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<ShownWithVarObject>().is_some_and(|__kz_a| Shower::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = ShownWithVarObject {
            __kz_this: ::std::rc::Rc::new(__KzShownWithVarObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvShownWithVarObject>(),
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
        let __kz_cap_prefix = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_prefix);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl ShownWithVarObject {
    pub fn shown(&self, __kz_ext: &i32) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_prefix = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_prefix);
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::template!(::kompoz::runtime::kt::KtDelegate::get_value(&__kz_cap_prefix), __kz_ext)
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for ShownWithVarObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for ShownWithVarObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for ShownWithVarObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for ShownWithVarObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for ShownWithVarObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for ShownWithVarObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for ShownWithVarObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shower for ShownWithVarObject {
    fn shown(&self, __kz_ext: &i32) -> ::std::string::String {
        ShownWithVarObject::shown(self, __kz_ext)
    }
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Shower>>() {
            let o: ::std::rc::Rc<dyn Shower> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<ShownWithVarObject> for ::std::rc::Rc<dyn Shower> {
    fn eq(&self, other: &ShownWithVarObject) -> bool {
        Shower::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Shower>> for ShownWithVarObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Shower>) -> bool {
        Shower::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Shower>> for ShownWithVarObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Shower>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvShownWithVarObject {
    pub cap_prefix: ::kompoz::runtime::kt::Ref<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Counter: ::kompoz::runtime::kt::KtObject {
    fn next(&self) -> i32;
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
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzSteps {
    by: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Steps {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzSteps>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Steps(by: i32) -> Steps {
    Steps::__kz_new(by)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Steps {
    #[doc(hidden)]
    pub fn __kz_new(by: i32) -> Steps {
        ::kompoz::runtime::kt::kt_class_named::<Steps>(
            ::core::option::Option::Some("Steps"),
            ::core::option::Option::Some("Steps"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Steps>(::core::option::Option::None);
        let __kz_this = Steps { __kz_this: ::std::rc::Rc::new(__KzSteps { by: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(by);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, by: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.by.init(by);
        ::kompoz::runtime::named_args!({})
    }
    pub fn by(&self) -> i32 {
        self.__kz_this.by.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Steps {
    pub fn counter(&self) -> ::std::rc::Rc<dyn Counter> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(CounterObject()), {
            {
                let __kz_shared6: ::std::rc::Rc<dyn Counter> = ::std::rc::Rc::new({
                    let __kz_capturing0 =
                        ::kompoz::runtime::kt::capturing(__KzEnvCounterObject { cap_this0: self.clone() });
                    CounterObject()
                });
                __kz_shared6
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Steps {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Steps {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Steps {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Steps {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Steps {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Steps",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Steps {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Steps {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzCounterObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvCounterObject,
    n: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct CounterObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzCounterObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn CounterObject() -> CounterObject {
    CounterObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl CounterObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> CounterObject {
        ::kompoz::runtime::kt::kt_class_named::<CounterObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<CounterObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<CounterObject>(), |__kz_o| {
                Counter::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<CounterObject>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<CounterObject>().is_some_and(|__kz_a| Counter::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = CounterObject {
            __kz_this: ::std::rc::Rc::new(__KzCounterObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvCounterObject>(),
                n: ::kompoz::runtime::kt::KtVar::new(),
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
        let __kz_cap_this0 = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_this0);
        ::kompoz::runtime::named_args!({
            self.__kz_this.n.set(0);
        })
    }
    pub fn n(&self) -> i32 {
        self.__kz_this.n.get()
    }
    pub fn set_n(&self, value: i32) {
        self.__kz_this.n.set(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl CounterObject {
    pub fn next(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_this0 = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_this0);
        ::kompoz::runtime::named_args!({
            self.Step(2).go();
            return self.n();
        })
    }
    #[allow(non_snake_case)]
    fn Step(&self, times: i32) -> CounterObjectStep {
        CounterObjectStep::__kz_new(::core::clone::Clone::clone(self), times)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for CounterObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for CounterObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for CounterObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for CounterObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for CounterObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for CounterObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for CounterObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Counter for CounterObject {
    fn next(&self) -> i32 {
        CounterObject::next(self)
    }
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Counter>>() {
            let o: ::std::rc::Rc<dyn Counter> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<CounterObject> for ::std::rc::Rc<dyn Counter> {
    fn eq(&self, other: &CounterObject) -> bool {
        Counter::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Counter>> for CounterObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Counter>) -> bool {
        Counter::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Counter>> for CounterObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Counter>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvCounterObject {
    pub cap_this0: Steps,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzCounterObjectStep {
    #[doc(hidden)]
    pub __kz_outer: CounterObject,
    times: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct CounterObjectStep {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzCounterObjectStep>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl CounterObjectStep {
    #[doc(hidden)]
    pub(crate) fn __kz_new(__kz_outer: CounterObject, times: i32) -> CounterObjectStep {
        ::kompoz::runtime::kt::kt_class_named::<CounterObjectStep>(
            ::core::option::Option::Some("Step"),
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_class::<CounterObjectStep>(::core::option::Option::None);
        let __kz_this = CounterObjectStep {
            __kz_this: ::std::rc::Rc::new(__KzCounterObjectStep {
                __kz_outer,
                times: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(times);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, times: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_outer = self.__kz_outer();
        #[allow(unused_variables)]
        let __kz_cap_this0 = ::core::clone::Clone::clone(&__kz_outer.__kz_this.__kz_env.cap_this0);
        self.__kz_this.times.init(times);
        ::kompoz::runtime::named_args!({})
    }
    #[doc(hidden)]
    pub fn __kz_outer(&self) -> CounterObject {
        ::core::clone::Clone::clone(&self.__kz_this.__kz_outer)
    }
    pub fn times(&self) -> i32 {
        self.__kz_this.times.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl CounterObjectStep {
    pub fn go(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_outer = self.__kz_outer();
        #[allow(unused_variables)]
        let __kz_cap_this0 = ::core::clone::Clone::clone(&__kz_outer.__kz_this.__kz_env.cap_this0);
        ::kompoz::runtime::named_args!({
            __kz_outer.set_n(__kz_outer.n() + __kz_cap_this0.by() * self.times());
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for CounterObjectStep {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for CounterObjectStep {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for CounterObjectStep {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for CounterObjectStep {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for CounterObjectStep {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Step",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for CounterObjectStep {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for CounterObjectStep {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn inner_steps() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Steps(r)), {
        let c = Steps(3).counter();
        c.next();
        return ::kompoz::runtime::kt::template!(c.next());
    })
}
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] pub static top_mapper : :: std :: rc :: Rc < dyn Mapper > = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (types (TopMapperObject ()) , :: std :: rc :: Rc :: new (TopMapperObject ())) } ; }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzTopMapperObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct TopMapperObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzTopMapperObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn TopMapperObject() -> TopMapperObject {
    TopMapperObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl TopMapperObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> TopMapperObject {
        ::kompoz::runtime::kt::kt_class_named::<TopMapperObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<TopMapperObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<TopMapperObject>(), |__kz_o| {
                Mapper::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<TopMapperObject>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<TopMapperObject>().is_some_and(|__kz_a| Mapper::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = TopMapperObject { __kz_this: ::std::rc::Rc::new(__KzTopMapperObject {}) };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl TopMapperObject {
    pub fn map<R: ::core::clone::Clone + 'static>(&self, f: impl ::core::ops::Fn(i32) -> R + 'static) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&f,);
        ::kompoz::runtime::named_args!({ f(1) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for TopMapperObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for TopMapperObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for TopMapperObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for TopMapperObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for TopMapperObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for TopMapperObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for TopMapperObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Mapper for TopMapperObject {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Mapper>>() {
            let o: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<TopMapperObject> for ::std::rc::Rc<dyn Mapper> {
    fn eq(&self, other: &TopMapperObject) -> bool {
        Mapper::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Mapper>> for TopMapperObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Mapper>) -> bool {
        Mapper::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Mapper>> for TopMapperObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Mapper>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzInitialized {
    k: ::kompoz::runtime::kt::KtVal<i32>,
    m: ::kompoz::runtime::kt::KtVal<::std::rc::Rc<dyn Mapper>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Initialized {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzInitialized>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Initialized(k: i32) -> Initialized {
    Initialized::__kz_new(k)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Initialized {
    #[doc(hidden)]
    pub fn __kz_new(k: i32) -> Initialized {
        ::kompoz::runtime::kt::kt_class_named::<Initialized>(
            ::core::option::Option::Some("Initialized"),
            ::core::option::Option::Some("Initialized"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Initialized>(::core::option::Option::None);
        let __kz_this = Initialized {
            __kz_this: ::std::rc::Rc::new(__KzInitialized {
                k: ::kompoz::runtime::kt::KtVal::new(),
                m: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(k);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, k: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_companion = InitializedCompanion {};
        self.__kz_this.k.init(k);
        ::kompoz::runtime::named_args!(types(MObject()), {
            self.__kz_this.m.init({
                let __kz_shared7: ::std::rc::Rc<dyn Mapper> =
                    ::std::rc::Rc::new(::kompoz::runtime::kt::KtScope::run(self.clone(), |this2| {
                        let _ = &this2;
                        let seen = ::kompoz::runtime::kt::Ref::new(0);
                        {
                            let __kz_capturing0 = ::kompoz::runtime::kt::capturing(__KzEnvMObject {
                                cap_seen: ::core::clone::Clone::clone(&seen),
                                cap_k: k,
                            });
                            MObject()
                        }
                    }));
                __kz_shared7
            });
        })
    }
    pub fn k(&self) -> i32 {
        self.__kz_this.k.get()
    }
    pub fn m(&self) -> ::std::rc::Rc<dyn Mapper> {
        self.__kz_this.m.get()
    }
    #[allow(non_upper_case_globals)]
    pub const Companion: InitializedCompanion = InitializedCompanion {};
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Initialized {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Initialized {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Initialized {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Initialized {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Initialized {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Initialized {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Initialized",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Initialized {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Initialized {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzInitializedCompanion {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
)]
pub struct InitializedCompanion {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for InitializedCompanion {
    fn default() -> Self {
        InitializedCompanion::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl InitializedCompanion {
    #[doc(hidden)]
    pub fn __kz_object() -> InitializedCompanion {
        let _ = Self::__kz_state();
        InitializedCompanion {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzInitializedCompanion {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzInitializedCompanion > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzInitializedCompanion {}, |_| InitializedCompanion {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<InitializedCompanion>(
            ::core::option::Option::Some("Companion"),
            ::core::option::Option::Some("Initialized.Companion"),
        );
        ::kompoz::runtime::kt::kt_object_class::<InitializedCompanion>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl InitializedCompanion {
    pub fn make(&self, j: i32) -> ::std::rc::Rc<dyn Mapper> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(MakeObject()), {
            {
                let __kz_shared8: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new({
                    let __kz_capturing0 = ::kompoz::runtime::kt::capturing(__KzEnvMakeObject { cap_j: j });
                    MakeObject()
                });
                __kz_shared8
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for InitializedCompanion {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzInitializedCompanion as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for InitializedCompanion {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Initialized$Companion",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for InitializedCompanion {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for InitializedCompanion {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzMObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvMObject,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct MObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn MObject() -> MObject {
    MObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> MObject {
        ::kompoz::runtime::kt::kt_class_named::<MObject>(::core::option::Option::None, ::core::option::Option::None);
        ::kompoz::runtime::kt::kt_object_casts::<MObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<MObject>(), |__kz_o| {
                Mapper::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<MObject>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<MObject>().is_some_and(|__kz_a| Mapper::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = MObject {
            __kz_this: ::std::rc::Rc::new(__KzMObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvMObject>(),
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
        let __kz_cap_seen = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_seen);
        #[allow(unused_variables)]
        let __kz_cap_k = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_k);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl MObject {
    pub fn map<R: ::core::clone::Clone + 'static>(&self, f: impl ::core::ops::Fn(i32) -> R + 'static) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_seen = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_seen);
        #[allow(unused_variables)]
        let __kz_cap_k = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_k);
        let _ = (&f,);
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::post_inc(&__kz_cap_seen);
            return f(__kz_cap_k * 10 + ::kompoz::runtime::kt::KtDelegate::get_value(&__kz_cap_seen));
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for MObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for MObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for MObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for MObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for MObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for MObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for MObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Mapper for MObject {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Mapper>>() {
            let o: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<MObject> for ::std::rc::Rc<dyn Mapper> {
    fn eq(&self, other: &MObject) -> bool {
        Mapper::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Mapper>> for MObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Mapper>) -> bool {
        Mapper::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Mapper>> for MObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Mapper>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvMObject {
    pub cap_seen: ::kompoz::runtime::kt::Ref<i32>,
    pub cap_k: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzMakeObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvMakeObject,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct MakeObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMakeObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn MakeObject() -> MakeObject {
    MakeObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MakeObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> MakeObject {
        ::kompoz::runtime::kt::kt_class_named::<MakeObject>(::core::option::Option::None, ::core::option::Option::None);
        ::kompoz::runtime::kt::kt_object_casts::<MakeObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<MakeObject>(), |__kz_o| {
                Mapper::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<MakeObject>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<MakeObject>().is_some_and(|__kz_a| Mapper::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = MakeObject {
            __kz_this: ::std::rc::Rc::new(__KzMakeObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvMakeObject>(),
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
        let __kz_cap_j = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_j);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl MakeObject {
    pub fn map<R: ::core::clone::Clone + 'static>(&self, f: impl ::core::ops::Fn(i32) -> R + 'static) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_j = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_j);
        let _ = (&f,);
        ::kompoz::runtime::named_args!({ f(__kz_cap_j) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for MakeObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for MakeObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for MakeObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for MakeObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for MakeObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for MakeObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for MakeObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Mapper for MakeObject {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Mapper>>() {
            let o: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<MakeObject> for ::std::rc::Rc<dyn Mapper> {
    fn eq(&self, other: &MakeObject) -> bool {
        Mapper::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Mapper>> for MakeObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Mapper>) -> bool {
        Mapper::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Mapper>> for MakeObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Mapper>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvMakeObject {
    pub cap_j: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzRegistry {
    base: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
)]
pub struct Registry {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for Registry {
    fn default() -> Self {
        Registry::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Registry {
    #[doc(hidden)]
    pub fn __kz_object() -> Registry {
        let _ = Self::__kz_state();
        Registry {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzRegistry {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzRegistry > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE
            .with(|s| s.get(|| __KzRegistry { base: ::kompoz::runtime::kt::KtVar::new() }, |_| Registry {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Registry>(
            ::core::option::Option::Some("Registry"),
            ::core::option::Option::Some("Registry"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Registry>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({
            Self::__kz_state().base.set(3);
        })
    }
    pub fn base(&self) -> i32 {
        Self::__kz_state().base.get()
    }
    pub fn set_base(&self, value: i32) {
        Self::__kz_state().base.set(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Registry {
    pub fn mapper(&self) -> ::std::rc::Rc<dyn Mapper> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(Mapper2Object()), {
            {
                let __kz_shared9: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new({
                    let __kz_capturing0 =
                        ::kompoz::runtime::kt::capturing(__KzEnvMapper2Object { cap_this0: self.clone() });
                    Mapper2Object()
                });
                __kz_shared9
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Registry {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzRegistry as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Registry {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Registry",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Registry {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Registry {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzMapper2Object {
    #[doc(hidden)]
    pub __kz_env: __KzEnvMapper2Object,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct Mapper2Object {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMapper2Object>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn Mapper2Object() -> Mapper2Object {
    Mapper2Object::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Mapper2Object {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> Mapper2Object {
        ::kompoz::runtime::kt::kt_class_named::<Mapper2Object>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<Mapper2Object>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Mapper2Object>(), |__kz_o| {
                Mapper::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Mapper2Object>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Mapper2Object>().is_some_and(|__kz_a| Mapper::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Mapper2Object {
            __kz_this: ::std::rc::Rc::new(__KzMapper2Object {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvMapper2Object>(),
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
        let __kz_cap_this0 = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_this0);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Mapper2Object {
    pub fn map<R: ::core::clone::Clone + 'static>(&self, f: impl ::core::ops::Fn(i32) -> R + 'static) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_this0 = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_this0);
        let _ = (&f,);
        ::kompoz::runtime::named_args!({ f(__kz_cap_this0.base()) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Mapper2Object {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Mapper2Object {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Mapper2Object {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Mapper2Object {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Mapper2Object {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Mapper2Object {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Mapper2Object {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Mapper for Mapper2Object {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Mapper>>() {
            let o: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Mapper2Object> for ::std::rc::Rc<dyn Mapper> {
    fn eq(&self, other: &Mapper2Object) -> bool {
        Mapper::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Mapper>> for Mapper2Object {
    fn eq(&self, other: &::std::rc::Rc<dyn Mapper>) -> bool {
        Mapper::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Mapper>> for Mapper2Object {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Mapper>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvMapper2Object {
    pub cap_this0: Registry,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: named (pub trait I32ExtMapperExt)]
impl i32 {
    fn ext_mapper(self) -> ::std::rc::Rc<dyn Mapper> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(ExtMapperObject()), {
            {
                let __kz_shared10: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new({
                    let __kz_capturing0 =
                        ::kompoz::runtime::kt::capturing(__KzEnvExtMapperObject { cap_this0: self.clone() });
                    ExtMapperObject()
                });
                __kz_shared10
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzExtMapperObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvExtMapperObject,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct ExtMapperObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzExtMapperObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn ExtMapperObject() -> ExtMapperObject {
    ExtMapperObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ExtMapperObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> ExtMapperObject {
        ::kompoz::runtime::kt::kt_class_named::<ExtMapperObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<ExtMapperObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<ExtMapperObject>(), |__kz_o| {
                Mapper::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<ExtMapperObject>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<ExtMapperObject>().is_some_and(|__kz_a| Mapper::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = ExtMapperObject {
            __kz_this: ::std::rc::Rc::new(__KzExtMapperObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvExtMapperObject>(),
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
        let __kz_cap_this0 = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_this0);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl ExtMapperObject {
    pub fn map<R: ::core::clone::Clone + 'static>(&self, f: impl ::core::ops::Fn(i32) -> R + 'static) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_this0 = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_this0);
        let _ = (&f,);
        ::kompoz::runtime::named_args!({ f(__kz_cap_this0 * 2) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for ExtMapperObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for ExtMapperObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for ExtMapperObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for ExtMapperObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for ExtMapperObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for ExtMapperObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for ExtMapperObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Mapper for ExtMapperObject {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Mapper>>() {
            let o: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<ExtMapperObject> for ::std::rc::Rc<dyn Mapper> {
    fn eq(&self, other: &ExtMapperObject) -> bool {
        Mapper::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Mapper>> for ExtMapperObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Mapper>) -> bool {
        Mapper::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Mapper>> for ExtMapperObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Mapper>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvExtMapperObject {
    pub cap_this0: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn in_local_fun() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(InLocalFunObject()), {
        let make: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> ::std::rc::Rc<dyn Mapper>> = ::std::rc::Rc::new({
            move |n: i32| -> ::std::rc::Rc<dyn Mapper> {
                #[allow(unused_imports)]
                use ::kompoz::runtime::kt::ext::*;
                ::kompoz::runtime::named_args!(types(InLocalFunObject()), {
                    let local = n * 3;
                    return {
                        let __kz_shared11: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new({
                            let __kz_capturing0 =
                                ::kompoz::runtime::kt::capturing(__KzEnvInLocalFunObject { cap_local: local });
                            InLocalFunObject()
                        });
                        __kz_shared11
                    };
                })
            }
        });
        return make(2).map({
            let __kz_f12: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> _> =
                ::std::rc::Rc::new(move |it: i32| ::kompoz::runtime::kt::template!(it));
            __kz_f12
        });
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzInLocalFunObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvInLocalFunObject,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct InLocalFunObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzInLocalFunObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn InLocalFunObject() -> InLocalFunObject {
    InLocalFunObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl InLocalFunObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> InLocalFunObject {
        ::kompoz::runtime::kt::kt_class_named::<InLocalFunObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<InLocalFunObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<InLocalFunObject>(), |__kz_o| {
                Mapper::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<InLocalFunObject>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<InLocalFunObject>().is_some_and(|__kz_a| Mapper::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = InLocalFunObject {
            __kz_this: ::std::rc::Rc::new(__KzInLocalFunObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvInLocalFunObject>(),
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
        let __kz_cap_local = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_local);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl InLocalFunObject {
    pub fn map<R: ::core::clone::Clone + 'static>(&self, f: impl ::core::ops::Fn(i32) -> R + 'static) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_local = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_local);
        let _ = (&f,);
        ::kompoz::runtime::named_args!({ f(__kz_cap_local) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for InLocalFunObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for InLocalFunObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for InLocalFunObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for InLocalFunObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for InLocalFunObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for InLocalFunObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for InLocalFunObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Mapper for InLocalFunObject {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Mapper>>() {
            let o: ::std::rc::Rc<dyn Mapper> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<InLocalFunObject> for ::std::rc::Rc<dyn Mapper> {
    fn eq(&self, other: &InLocalFunObject) -> bool {
        Mapper::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Mapper>> for InLocalFunObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Mapper>) -> bool {
        Mapper::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Mapper>> for InLocalFunObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Mapper>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvInLocalFunObject {
    pub cap_local: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Teller: ::kompoz::runtime::kt::KtObject {
    fn shown(&self, __kz_ext: &i32) -> ::std::string::String;
    fn twice(&self, __kz_ext: &i32) -> i32;
    fn __kz_teller_tell(&self, x: i32) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::template!(self.shown(&x), self.twice(&x)) })
    }
    fn tell(&self, x: i32) -> ::std::string::String {
        self.__kz_teller_tell(x)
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
impl ::core::cmp::PartialEq for dyn Teller {
    fn eq(&self, other: &Self) -> bool {
        Teller::__kz_eq(self, Teller::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Teller {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Teller {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Teller::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Teller {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Teller::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Teller {
    fn kt_hash_code(&self) -> i32 {
        Teller::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Teller {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Teller {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Teller {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Teller::__kz_object(self), || {
            Teller::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn extension_properties() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(ExtensionPropertiesObject()), {
        let p = ::kompoz::runtime::kt::Ref::new(::std::string::String::from("a"));
        let s = {
            let __kz_capturing0 = ::kompoz::runtime::kt::capturing(__KzEnvExtensionPropertiesObject {
                cap_p: ::core::clone::Clone::clone(&p),
            });
            ExtensionPropertiesObject()
        };
        ::kompoz::runtime::kt::KtMutableDelegate::set_value(&p, ::std::string::String::from("b"));
        return s.tell(3);
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzExtensionPropertiesObject {
    #[doc(hidden)]
    pub __kz_env: __KzEnvExtensionPropertiesObject,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct ExtensionPropertiesObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzExtensionPropertiesObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn ExtensionPropertiesObject() -> ExtensionPropertiesObject {
    ExtensionPropertiesObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ExtensionPropertiesObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> ExtensionPropertiesObject {
        ::kompoz::runtime::kt::kt_class_named::<ExtensionPropertiesObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<ExtensionPropertiesObject>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<ExtensionPropertiesObject>(), |__kz_o| {
                Teller::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<ExtensionPropertiesObject>(::core::option::Option::Some(
            |__kz_a, __kz_b| {
                __kz_a.downcast_ref::<ExtensionPropertiesObject>().is_some_and(|__kz_a| Teller::__kz_eq(__kz_a, __kz_b))
            },
        ));
        let __kz_this = ExtensionPropertiesObject {
            __kz_this: ::std::rc::Rc::new(__KzExtensionPropertiesObject {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvExtensionPropertiesObject>(),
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
        let __kz_cap_p = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_p);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl ExtensionPropertiesObject {
    pub fn shown(&self, __kz_ext: &i32) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_p = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_p);
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::template!(::kompoz::runtime::kt::KtDelegate::get_value(&__kz_cap_p), __kz_ext)
        })
    }
    pub fn twice(&self, __kz_ext: &i32) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_p = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_p);
        ::kompoz::runtime::named_args!({ __kz_ext * 2 })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for ExtensionPropertiesObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for ExtensionPropertiesObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for ExtensionPropertiesObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for ExtensionPropertiesObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for ExtensionPropertiesObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for ExtensionPropertiesObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for ExtensionPropertiesObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Teller for ExtensionPropertiesObject {
    fn shown(&self, __kz_ext: &i32) -> ::std::string::String {
        ExtensionPropertiesObject::shown(self, __kz_ext)
    }
    fn twice(&self, __kz_ext: &i32) -> i32 {
        ExtensionPropertiesObject::twice(self, __kz_ext)
    }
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Teller>>() {
            let o: ::std::rc::Rc<dyn Teller> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<ExtensionPropertiesObject> for ::std::rc::Rc<dyn Teller> {
    fn eq(&self, other: &ExtensionPropertiesObject) -> bool {
        Teller::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Teller>> for ExtensionPropertiesObject {
    fn eq(&self, other: &::std::rc::Rc<dyn Teller>) -> bool {
        Teller::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Teller>> for ExtensionPropertiesObject {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Teller>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvExtensionPropertiesObject {
    pub cap_p: ::kompoz::runtime::kt::Ref<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn elsewhere() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Initialized(r)), {
        let i = Initialized(2);
        i.m().map({
            let __kz_f13: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> _> = ::std::rc::Rc::new(move |it: i32| it);
            __kz_f13
        });
        Registry::__kz_object().set_base(4);
        return ::kompoz::runtime::kt::template!(
            ::kompoz::runtime::kt::template!(
                top_mapper.with(::core::clone::Clone::clone).map({
                    let __kz_f14: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> _> = ::std::rc::Rc::new(move |it: i32| it);
                    __kz_f14
                }),
                " ",
                i.m().map({
                    let __kz_f15: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> _> = ::std::rc::Rc::new(move |it: i32| it);
                    __kz_f15
                }),
                " ",
                InitializedCompanion {}.make(5).map({
                    let __kz_f16: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> _> = ::std::rc::Rc::new(move |it: i32| it);
                    __kz_f16
                }),
                " ",
                Registry::__kz_object().mapper().map({
                    let __kz_f17: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> _> = ::std::rc::Rc::new(move |it: i32| it);
                    __kz_f17
                }),
                " "
            ),
            ::kompoz::runtime::kt::template!(
                (4 as i32).ext_mapper().map({
                    let __kz_f18: ::std::rc::Rc<dyn ::core::ops::Fn(i32) -> _> = ::std::rc::Rc::new(move |it: i32| it);
                    __kz_f18
                }),
                " ",
                in_local_fun(),
                " ",
                extension_properties()
            )
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzDeferred {
    k: ::kompoz::runtime::kt::KtVal<i32>,
    doubled: ::kompoz::runtime::kt::KtVal<i32>,
    label: ::kompoz::runtime::kt::KtVar<::std::string::String>,
    parts: ::kompoz::runtime::kt::KtVal<::std::vec::Vec<::std::string::String>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Deferred {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzDeferred>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Deferred(k: i32) -> Deferred {
    Deferred::__kz_new(k)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Deferred {
    #[doc(hidden)]
    pub fn __kz_new(k: i32) -> Deferred {
        ::kompoz::runtime::kt::kt_class_named::<Deferred>(
            ::core::option::Option::Some("Deferred"),
            ::core::option::Option::Some("Deferred"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Deferred>(::core::option::Option::None);
        let __kz_this = Deferred {
            __kz_this: ::std::rc::Rc::new(__KzDeferred {
                k: ::kompoz::runtime::kt::KtVal::new(),
                doubled: ::kompoz::runtime::kt::KtVal::new(),
                label: ::kompoz::runtime::kt::KtVar::new(),
                parts: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(k);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, k: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.k.init(k);
        ::kompoz::runtime::named_args!({
            {
                self.set_doubled(k * 2);
                self.set_label(::kompoz::runtime::kt::template!("k", self.doubled()));
            }
            {
                let all = ::core::convert::identity::<::kompoz::runtime::kt::MutableList<::std::string::String>>(
                    ::kompoz::runtime::kt::mutable_list_of([]),
                );
                for i in ::kompoz::runtime::kt::range_to(1, k) {
                    all.add(::kompoz::runtime::kt::template!("p", i));
                }
                self.set_parts(all.clone().to_vec());
            }
        })
    }
    pub fn k(&self) -> i32 {
        self.__kz_this.k.get()
    }
    pub fn doubled(&self) -> i32 {
        self.__kz_this.doubled.get()
    }
    #[doc(hidden)]
    fn set_doubled(&self, value: i32) {
        self.__kz_this.doubled.init(value)
    }
    pub fn label(&self) -> ::std::string::String {
        self.__kz_this.label.get()
    }
    pub fn set_label(&self, value: ::std::string::String) {
        self.__kz_this.label.set(value)
    }
    pub fn parts(&self) -> ::std::vec::Vec<::std::string::String> {
        self.__kz_this.parts.get()
    }
    #[doc(hidden)]
    fn set_parts(&self, value: ::std::vec::Vec<::std::string::String>) {
        self.__kz_this.parts.init(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Deferred {
    #[doc(hidden)]
    pub fn __kz_ctor5(text: impl ::core::convert::Into<::std::string::String>) -> Deferred {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let text: ::std::string::String = ::core::convert::Into::into(text);
        let __kz_this: Deferred =
            ::kompoz::runtime::named_args!(types(Deferred(r)), Deferred(::kompoz::runtime::kt::KtStr::length(&text)));
        __kz_this.__kz_ctor_body5(text);
        __kz_this
    }
    #[doc(hidden)]
    fn __kz_ctor_body5(&self, text: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.set_label(::kompoz::runtime::kt::template!("from ", text));
        })
    }
    pub fn rename(&self, to: impl ::core::convert::Into<::std::string::String>) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let to: ::std::string::String = ::core::convert::Into::into(to);
        ::kompoz::runtime::named_args!({
            self.set_label(to.clone());
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Deferred {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Deferred {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Deferred {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Deferred {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Deferred {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Deferred",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Deferred {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Deferred {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzSettings {
    start: ::kompoz::runtime::kt::KtVal<i32>,
    steps: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
)]
pub struct Settings {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for Settings {
    fn default() -> Self {
        Settings::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Settings {
    #[doc(hidden)]
    pub fn __kz_object() -> Settings {
        let _ = Self::__kz_state();
        Settings {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzSettings {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzSettings > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| {
            s.get(
                || __KzSettings {
                    start: ::kompoz::runtime::kt::KtVal::new(),
                    steps: ::kompoz::runtime::kt::KtVar::new(),
                },
                |_| Settings {}.__kz_init(),
            )
        })
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Settings>(
            ::core::option::Option::Some("Settings"),
            ::core::option::Option::Some("Settings"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Settings>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({
            {
                self.set_start(5);
                self.set_steps(self.start() * 2);
            }
        })
    }
    pub fn start(&self) -> i32 {
        Self::__kz_state().start.get()
    }
    #[doc(hidden)]
    fn set_start(&self, value: i32) {
        Self::__kz_state().start.init(value)
    }
    pub fn steps(&self) -> i32 {
        Self::__kz_state().steps.get()
    }
    pub fn set_steps(&self, value: i32) {
        Self::__kz_state().steps.set(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Settings {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Settings {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzSettings as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Settings {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Settings",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Settings {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Settings {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Measured {
    pub width: i32,
    pub height: i32,
    pub area: i32,
    #[doc(hidden)]
    pub note: ::std::rc::Rc<::kompoz::runtime::kt::KtVar<::std::string::String>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Measured(width: i32, height: i32) -> Measured {
    Measured::__kz_new(width, height)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Measured {
    #[doc(hidden)]
    pub fn __kz_new(width: i32, height: i32) -> Measured {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Measured>(
            ::core::option::Option::Some("Measured"),
            ::core::option::Option::Some("Measured"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Measured>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Measured(rr)), {
            let area: i32;
            let mut note: ::std::string::String;
            {
                area = width * height;
                note =
                    if area > 10 { ::std::string::String::from("big") } else { ::std::string::String::from("small") };
            }
            Measured {
                width,
                height,
                area,
                note: {
                    let c = ::kompoz::runtime::kt::KtVar::new();
                    c.set(::core::clone::Clone::clone(&note));
                    ::std::rc::Rc::new(c)
                },
            }
        })
    }
    pub fn width(&self) -> i32 {
        self.width
    }
    pub fn height(&self) -> i32 {
        self.height
    }
    pub fn area(&self) -> i32 {
        self.area
    }
    pub fn note(&self) -> ::std::string::String {
        self.note.get()
    }
    pub fn set_note(&self, value: ::std::string::String) {
        self.note.set(value)
    }
    pub fn component1(&self) -> i32 {
        self.width()
    }
    pub fn component2(&self) -> i32 {
        self.height()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Measured {
    pub fn copy(&self, # [default (self . width)] width: i32, # [default (self . height)] height: i32) -> Measured {
        Measured::__kz_new(width, height)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Measured {
    fn eq(&self, other: &Self) -> bool {
        true && self.width == other.width && self.height == other.height
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Measured {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.width, state);
        ::core::hash::Hash::hash(&self.height, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Measured {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Measured {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Measured {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Measured(");
        __kz_out.push_str("width=");
        (&::kompoz::runtime::kt::KtProbe(&self.width)).kt_write_probe(__kz_out);
        __kz_out.push_str(", height=");
        (&::kompoz::runtime::kt::KtProbe(&self.height)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Measured {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Measured {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct ShapeBase {
    sides: ::kompoz::runtime::kt::KtVal<i32>,
    angles: ::kompoz::runtime::kt::KtVal<i32>,
    name: ::kompoz::runtime::kt::KtVar<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        ShapeBase {
            sides: ::kompoz::runtime::kt::KtVal::new(),
            angles: ::kompoz::runtime::kt::KtVal::new(),
            name: ::kompoz::runtime::kt::KtVar::new(),
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait ShapeOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_shape(&self) -> &ShapeBase;
    fn sides(&self) -> i32 {
        self.__kz_shape().sides.get()
    }
    fn angles(&self) -> i32 {
        self.__kz_shape().angles.get()
    }
    #[doc(hidden)]
    fn set_angles(&self, value: i32) {
        self.__kz_shape().angles.init(value)
    }
    fn name(&self) -> ::std::string::String {
        self.__kz_shape().name.get()
    }
    fn set_name(&self, value: ::std::string::String) {
        self.__kz_shape().name.set(value)
    }
    #[doc(hidden)]
    fn __kz_shape_init(&self, sides: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_shape().sides.init(sides);
            {
                self.set_angles(sides);
                self.set_name(::kompoz::runtime::kt::template!("shape of ", sides));
            }
        })
    }
    fn __kz_shape_open_describe(&self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::template!(self.name(), ", ", self.angles(), " angles")
        })
    }
    fn describe(&self) -> ::std::string::String {
        self.__kz_shape_open_describe()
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
impl ::core::cmp::PartialEq for dyn ShapeOpen {
    fn eq(&self, other: &Self) -> bool {
        ShapeOpen::__kz_eq(self, ShapeOpen::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn ShapeOpen {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn ShapeOpen {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(ShapeOpen::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn ShapeOpen {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        ShapeOpen::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn ShapeOpen {
    fn kt_hash_code(&self) -> i32 {
        ShapeOpen::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn ShapeOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn ShapeOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn ShapeOpen {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(ShapeOpen::__kz_object(self), || {
            ShapeOpen::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzShape {
    #[doc(hidden)]
    pub __kz_super: ShapeBase,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Shape {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzShape>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Shape(sides: i32) -> Shape {
    Shape::__kz_new(sides)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shape {
    #[doc(hidden)]
    pub fn __kz_new(sides: i32) -> Shape {
        ::kompoz::runtime::kt::kt_class_named::<Shape>(
            ::core::option::Option::Some("Shape"),
            ::core::option::Option::Some("Shape"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Shape>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Shape>(), |__kz_o| {
                ShapeOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Shape>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Shape>().is_some_and(|__kz_a| ShapeOpen::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Shape { __kz_this: ::std::rc::Rc::new(__KzShape { __kz_super: ShapeBase::__kz_empty() }) };
        __kz_this.__kz_init(sides);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, sides: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ShapeOpen::__kz_shape_init(self, sides);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Shape {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Shape {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Shape {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Shape {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Shape {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Shape",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Shape {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Shape {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeOpen for Shape {
    fn __kz_shape(&self) -> &ShapeBase {
        &self.__kz_this.__kz_super
    }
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn ShapeOpen>>() {
            let o: ::std::rc::Rc<dyn ShapeOpen> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Shape> for ::std::rc::Rc<dyn ShapeOpen> {
    fn eq(&self, other: &Shape) -> bool {
        ShapeOpen::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn ShapeOpen>> for Shape {
    fn eq(&self, other: &::std::rc::Rc<dyn ShapeOpen>) -> bool {
        ShapeOpen::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn ShapeOpen>> for Shape {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn ShapeOpen>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzSquare {
    #[doc(hidden)]
    pub __kz_super: ShapeBase,
    diagonal: ::kompoz::runtime::kt::KtVal<f64>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Square {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzSquare>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Square() -> Square {
    Square::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Square {
    #[doc(hidden)]
    pub fn __kz_new() -> Square {
        ::kompoz::runtime::kt::kt_class_named::<Square>(
            ::core::option::Option::Some("Square"),
            ::core::option::Option::Some("Square"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Square>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Square>(), |__kz_o| {
                ShapeOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Square>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Square>().is_some_and(|__kz_a| ShapeOpen::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Square {
            __kz_this: ::std::rc::Rc::new(__KzSquare {
                __kz_super: ShapeBase::__kz_empty(),
                diagonal: ::kompoz::runtime::kt::KtVal::new(),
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
        ShapeOpen::__kz_shape_init(self, 4);
        ::kompoz::runtime::named_args!({
            {
                self.set_diagonal(1.5);
                self.set_name(::std::string::String::from("square"));
            }
        })
    }
    pub fn diagonal(&self) -> f64 {
        self.__kz_this.diagonal.get()
    }
    #[doc(hidden)]
    fn set_diagonal(&self, value: f64) {
        self.__kz_this.diagonal.init(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Square {
    pub fn describe(&self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::template!(
                ShapeOpen::__kz_shape_open_describe(self,),
                ::kompoz::runtime::kt::template!(", diagonal ", self.diagonal())
            )
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Square {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Square {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Square {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Square {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Square {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Square",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Square {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Square {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeOpen for Square {
    fn __kz_shape(&self) -> &ShapeBase {
        &self.__kz_this.__kz_super
    }
    fn describe(&self) -> ::std::string::String {
        Square::describe(self)
    }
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn ShapeOpen>>() {
            let o: ::std::rc::Rc<dyn ShapeOpen> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Square> for ::std::rc::Rc<dyn ShapeOpen> {
    fn eq(&self, other: &Square) -> bool {
        ShapeOpen::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn ShapeOpen>> for Square {
    fn eq(&self, other: &::std::rc::Rc<dyn ShapeOpen>) -> bool {
        ShapeOpen::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn ShapeOpen>> for Square {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn ShapeOpen>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn deferred_values() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Deferred(r), Measured(rr), Shape(r), Square()), {
        let d = Deferred(3);
        let e = Deferred::__kz_ctor5("abcd");
        e.rename(::kompoz::runtime::kt::template!(e.label(), "!"));
        {
            let __kz_o20 = &Settings::__kz_object();
            __kz_o20.set_steps(__kz_o20.steps() + 1);
        }
        let m = Measured(3, 4);
        {
            let __kz_o21 = &m;
            __kz_o21.set_note(::kompoz::runtime::kt::template!(__kz_o21.note(), "!"));
        }
        let mut shapes: ::std::vec::Vec<::std::rc::Rc<dyn ShapeOpen>> = ::kompoz::runtime::kt::list_of([
            {
                let __kz_shared22: ::std::rc::Rc<dyn ShapeOpen> = ::std::rc::Rc::new(Shape(3));
                __kz_shared22
            },
            {
                let __kz_shared23: ::std::rc::Rc<dyn ShapeOpen> = ::std::rc::Rc::new(Square());
                __kz_shared23
            },
        ]);
        return ::kompoz::runtime::kt::template!(
            ::kompoz::runtime::kt::template!(
                d.doubled(),
                " ",
                d.label(),
                " ",
                d.parts(),
                " ",
                e.doubled(),
                " ",
                e.label(),
                " ",
                Settings::__kz_object().start(),
                " ",
                Settings::__kz_object().steps(),
                " "
            ),
            ::kompoz::runtime::kt::template!(
                m.area(),
                " ",
                m.note(),
                " ",
                m == Measured(3, 4),
                " ",
                ::kompoz::runtime::kt::KtList::map(&shapes, |it| { it.describe() })
            )
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn local_names() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(LocalNamesLocal(r), LocalNamesPair2(rr)), {
        let l = LocalNamesLocal(3);
        let p = LocalNamesPair2(1, 2);
        return ::kompoz::runtime::kt::template!(
            ::core::option::Option::map({ KClass::of_value(&l) }.simple_name(), ::std::string::String::from),
            " ",
            ::core::option::Option::map({ KClass::of_value(&p) }.simple_name(), ::std::string::String::from),
            " ",
            ::core::option::Option::map(
                KClass::of_type::<LocalNamesLocal>()
                    .named(::core::option::Option::Some("Local"), ::core::option::Option::None)
                    .simple_name(),
                ::std::string::String::from
            ),
            " ",
            p
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzLocalNamesLocal {
    x: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct LocalNamesLocal {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzLocalNamesLocal>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn LocalNamesLocal(x: i32) -> LocalNamesLocal {
    LocalNamesLocal::__kz_new(x)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl LocalNamesLocal {
    #[doc(hidden)]
    pub(crate) fn __kz_new(x: i32) -> LocalNamesLocal {
        ::kompoz::runtime::kt::kt_class_named::<LocalNamesLocal>(
            ::core::option::Option::Some("Local"),
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_class::<LocalNamesLocal>(::core::option::Option::None);
        let __kz_this = LocalNamesLocal {
            __kz_this: ::std::rc::Rc::new(__KzLocalNamesLocal { x: ::kompoz::runtime::kt::KtVal::new() }),
        };
        __kz_this.__kz_init(x);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, x: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.x.init(x);
        ::kompoz::runtime::named_args!({})
    }
    pub fn x(&self) -> i32 {
        self.__kz_this.x.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl LocalNamesLocal {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for LocalNamesLocal {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for LocalNamesLocal {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for LocalNamesLocal {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for LocalNamesLocal {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for LocalNamesLocal {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Local",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for LocalNamesLocal {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for LocalNamesLocal {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub(crate) struct LocalNamesPair2 {
    pub a: i32,
    pub b: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn LocalNamesPair2(a: i32, b: i32) -> LocalNamesPair2 {
    LocalNamesPair2::__kz_new(a, b)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl LocalNamesPair2 {
    #[doc(hidden)]
    pub(crate) fn __kz_new(a: i32, b: i32) -> LocalNamesPair2 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<LocalNamesPair2>(
            ::core::option::Option::Some("Pair2"),
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_class::<LocalNamesPair2>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(LocalNamesPair2(rr)), { LocalNamesPair2 { a, b } })
    }
    pub fn a(&self) -> i32 {
        self.a
    }
    pub fn b(&self) -> i32 {
        self.b
    }
    pub fn component1(&self) -> i32 {
        self.a()
    }
    pub fn component2(&self) -> i32 {
        self.b()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl LocalNamesPair2 {
    pub(crate) fn copy(&self, # [default (self . a)] a: i32, # [default (self . b)] b: i32) -> LocalNamesPair2 {
        LocalNamesPair2::__kz_new(a, b)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for LocalNamesPair2 {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.a, state);
        ::core::hash::Hash::hash(&self.b, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for LocalNamesPair2 {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for LocalNamesPair2 {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for LocalNamesPair2 {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Pair2(");
        __kz_out.push_str("a=");
        (&::kompoz::runtime::kt::KtProbe(&self.a)).kt_write_probe(__kz_out);
        __kz_out.push_str(", b=");
        (&::kompoz::runtime::kt::KtProbe(&self.b)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for LocalNamesPair2 {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for LocalNamesPair2 {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn generic_local_name<T: ::core::clone::Clone + 'static>(v: T) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(GenericLocalNameWrap(r)), {
        return ::kompoz::runtime::kt::elvis(
            ::core::option::Option::map(
                {
                    KClass::of_value(&{
                        let __kz_made: GenericLocalNameWrap<T> = GenericLocalNameWrap(v.clone());
                        __kz_made
                    })
                }
                .simple_name(),
                ::std::string::String::from,
            ),
            || ::std::string::String::from("none"),
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzGenericLocalNameWrap<T> {
    value: ::kompoz::runtime::kt::KtVal<T>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct GenericLocalNameWrap<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzGenericLocalNameWrap<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn GenericLocalNameWrap<T: ::core::clone::Clone + 'static>(value: T) -> GenericLocalNameWrap<T> {
    GenericLocalNameWrap::__kz_new(value)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> GenericLocalNameWrap<T> {
    #[doc(hidden)]
    pub(crate) fn __kz_new(value: T) -> GenericLocalNameWrap<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Wrap"),
            ::core::option::Option::None,
        );
        let __kz_this = GenericLocalNameWrap {
            __kz_this: ::std::rc::Rc::new(__KzGenericLocalNameWrap { value: ::kompoz::runtime::kt::KtVal::new() }),
        };
        __kz_this.__kz_init(value);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, value: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.value.init(::core::clone::Clone::clone(&value));
        ::kompoz::runtime::named_args!({})
    }
    pub fn value(&self) -> T {
        self.__kz_this.value.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> GenericLocalNameWrap<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for GenericLocalNameWrap<T> {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for GenericLocalNameWrap<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for GenericLocalNameWrap<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for GenericLocalNameWrap<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for GenericLocalNameWrap<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Wrap",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for GenericLocalNameWrap<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for GenericLocalNameWrap<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn promoted(width: i32, density: f32) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let a = (width as f32) / density;
        let b = density * (width as f32);
        let c = 1.5 + (width as f64);
        return ::kompoz::runtime::kt::template!(a, " ", b, " ", c);
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn longs(limit: i32) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let mut count = 0;
        let mut i = 2;
        while i * i <= limit {
            let mut j = ::kompoz::runtime::kt::KtNumber::to_long(i) * (i as i64);
            while j <= (limit as i64) {
                count += 1;
                j += (i as i64);
            }
            i += 1;
        }
        let mut total = 0_i64;
        total += (limit as i64);
        let bigger = total > (limit as i64);
        return ::kompoz::runtime::kt::template!(
            count,
            " ",
            total,
            " ",
            bigger,
            " ",
            total + (limit as i64),
            " ",
            (limit as i64) - total
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn offsets(o: IntOffset, scale: f32) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::template!((o.x() as f32) / scale, " ", (o.y() as f32) * scale)
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn nullable_plus(x: impl ::core::convert::Into<::core::option::Option<i32>>) -> ::core::option::Option<i32> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let x: ::core::option::Option<i32> = ::core::convert::Into::into(x);
    ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::safe!(x, |__kz_it24| ((__kz_it24) + 1)) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn likes_of(
    all: impl ::core::convert::Into<::kompoz::runtime::kt::MapView<i32, i32>>,
    item: i32,
) -> ::kompoz::runtime::kt::KtMap<i32, i32> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let all: ::kompoz::runtime::kt::MapView<i32, i32> = ::core::convert::Into::into(all);
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::KtMapExt::plus(
            &all,
            (::kompoz::runtime::kt::to(
                item,
                (::kompoz::runtime::kt::elvis(
                    ::kompoz::runtime::kt::safe!(all.get(item), |__kz_it25| ((__kz_it25) + 1)),
                    || 1,
                )),
            )),
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzTables {
    counts: ::kompoz::runtime::kt::KtVal<::kompoz::runtime::kt::KtMap<i32, i32>>,
    names: ::kompoz::runtime::kt::KtVal<::kompoz::runtime::kt::MutableMap<::std::string::String, i32>>,
    events: ::kompoz::runtime::kt::KtVal<MutableSharedFlow<::std::string::String>>,
    likes: ::kompoz::runtime::kt::KtVal<MutableStateFlow<::kompoz::runtime::kt::KtMap<i32, i32>>>,
    seen: ::kompoz::runtime::kt::KtVal<::kompoz::runtime::kt::MutableList<::std::string::String>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Tables {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzTables>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Tables() -> Tables {
    Tables::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Tables {
    #[doc(hidden)]
    pub fn __kz_new() -> Tables {
        ::kompoz::runtime::kt::kt_class_named::<Tables>(
            ::core::option::Option::Some("Tables"),
            ::core::option::Option::Some("Tables"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Tables>(::core::option::Option::None);
        let __kz_this = Tables {
            __kz_this: ::std::rc::Rc::new(__KzTables {
                counts: ::kompoz::runtime::kt::KtVal::new(),
                names: ::kompoz::runtime::kt::KtVal::new(),
                events: ::kompoz::runtime::kt::KtVal::new(),
                likes: ::kompoz::runtime::kt::KtVal::new(),
                seen: ::kompoz::runtime::kt::KtVal::new(),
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
        ::kompoz::runtime::named_args!({
            self.__kz_this.counts.init(::core::convert::identity::<::kompoz::runtime::kt::KtMap<i32, i32>>(
                ::kompoz::runtime::kt::map_of([]),
            ));
            self.__kz_this.names.init(::core::convert::identity::<
                ::kompoz::runtime::kt::MutableMap<::std::string::String, i32>,
            >(::kompoz::runtime::kt::mutable_map_of([])));
            self.__kz_this.events.init(MutableSharedFlow::new(0));
            self.__kz_this.likes.init(MutableStateFlow::new(::core::convert::identity::<
                ::kompoz::runtime::kt::KtMap<i32, i32>,
            >(::kompoz::runtime::kt::map_of([]))));
            self.__kz_this.seen.init(::core::convert::identity::<
                ::kompoz::runtime::kt::MutableList<::std::string::String>,
            >(::kompoz::runtime::kt::mutable_list_of([])));
        })
    }
    pub fn counts(&self) -> ::kompoz::runtime::kt::KtMap<i32, i32> {
        self.__kz_this.counts.get()
    }
    pub fn names(&self) -> ::kompoz::runtime::kt::MutableMap<::std::string::String, i32> {
        self.__kz_this.names.get()
    }
    pub fn events(&self) -> MutableSharedFlow<::std::string::String> {
        self.__kz_this.events.get()
    }
    pub fn likes(&self) -> MutableStateFlow<::kompoz::runtime::kt::KtMap<i32, i32>> {
        self.__kz_this.likes.get()
    }
    pub fn seen(&self) -> ::kompoz::runtime::kt::MutableList<::std::string::String> {
        self.__kz_this.seen.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Tables {
    pub fn like(&self, item: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.likes().update(|all| {
                let all = ::core::clone::Clone::clone(all);
                ::kompoz::runtime::kt::KtMapExt::plus(
                    &all,
                    (::kompoz::runtime::kt::to(
                        item,
                        (::kompoz::runtime::kt::elvis(
                            ::kompoz::runtime::kt::safe!(
                                ::kompoz::runtime::kt::KtMapExt::get(&all, item),
                                |__kz_it26| ((__kz_it26) + 1)
                            ),
                            || 1,
                        )),
                    )),
                )
            });
            self.names().set(
                ::std::string::String::from("x"),
                (::kompoz::runtime::kt::elvis(self.names().get(::std::string::String::from("x")), || 0)) + 1,
            );
            self.seen().add(::kompoz::runtime::kt::template!("liked ", item));
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Tables {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Tables {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Tables {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Tables {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Tables {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Tables",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Tables {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Tables {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn tables() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Tables()), {
        let t = Tables();
        t.like(3);
        t.like(3);
        return ::kompoz::runtime::kt::template!(
            ::kompoz::runtime::kt::KtMapExt::size(&t.counts()),
            " ",
            t.likes().value(),
            " ",
            t.names(),
            " ",
            t.seen()
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Lines(expanded: bool) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::key(&(339u32, 5u32), || {
        Text(
            "one two three",
            max_lines = ::kompoz::runtime::kt::exact::<usize, _>(if expanded { i32::MAX } else { 2 }),
            modifier = Modifier.test_tag("lines"),
        )
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Densities(out: MutableState<::std::string::String>) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let density = LocalDensity.current();
    let inset = ::kompoz::runtime::kt::with(density, |this: &mut _| this.to_px(4.dp()));
    let window = ::kompoz::runtime::kt::with(density, |this: &mut _| this.to_dp(((300 as i32) as f32)));
    let sides = ::kompoz::runtime::kt::with(density, |this: &mut _| this.to_dp((inset * 2.0)));
    ::kompoz::runtime::key(&(348u32, 5u32), || Box(modifier = Modifier.width(window.clone()).padding(sides)));
    let size = IntSize(300, 200);
    out.set_value(::kompoz::runtime::kt::template!(
        inset,
        " ",
        window,
        " ",
        sides,
        " ",
        (size.width() as f32) / density.density()
    ));
}
