::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct AnimalBase {
    name: ::kompoz::runtime::kt::KtVal<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl AnimalBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        AnimalBase { name: ::kompoz::runtime::kt::KtVal::new() }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait AnimalOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_animal(&self) -> &AnimalBase;
    fn name(&self) -> ::std::string::String {
        self.__kz_animal().name.get()
    }
    #[doc(hidden)]
    fn __kz_animal_init(&self, name: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_animal().name.init(::core::clone::Clone::clone(&name));
        })
    }
    fn __kz_animal_open_sound(&self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::std::string::String::from("...") })
    }
    fn sound(&self) -> ::std::string::String {
        self.__kz_animal_open_sound()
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
impl ::core::cmp::PartialEq for dyn AnimalOpen {
    fn eq(&self, other: &Self) -> bool {
        AnimalOpen::__kz_eq(self, AnimalOpen::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn AnimalOpen {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn AnimalOpen {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(AnimalOpen::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn AnimalOpen {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        AnimalOpen::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn AnimalOpen {
    fn kt_hash_code(&self) -> i32 {
        AnimalOpen::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn AnimalOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn AnimalOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn AnimalOpen {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(AnimalOpen::__kz_object(self), || {
            AnimalOpen::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzAnimal {
    #[doc(hidden)]
    pub __kz_super: AnimalBase,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Animal {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzAnimal>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Animal(name: impl ::core::convert::Into<::std::string::String>) -> Animal {
    let name: ::std::string::String = ::core::convert::Into::into(name);
    Animal::__kz_new(name)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Animal {
    #[doc(hidden)]
    pub fn __kz_new(name: ::std::string::String) -> Animal {
        ::kompoz::runtime::kt::kt_class_named::<Animal>(
            ::core::option::Option::Some("Animal"),
            ::core::option::Option::Some("Animal"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Animal>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Animal>(), |__kz_o| {
                AnimalOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Animal>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Animal>().is_some_and(|__kz_a| AnimalOpen::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Animal { __kz_this: ::std::rc::Rc::new(__KzAnimal { __kz_super: AnimalBase::__kz_empty() }) };
        __kz_this.__kz_init(name);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, name: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        AnimalOpen::__kz_animal_init(self, ::std::string::String::from(name.clone()));
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Animal {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Animal {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Animal {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Animal {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Animal {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Animal {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Animal",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Animal {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Animal {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl AnimalOpen for Animal {
    fn __kz_animal(&self) -> &AnimalBase {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn AnimalOpen>>() {
            let o: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Animal> for ::std::rc::Rc<dyn AnimalOpen> {
    fn eq(&self, other: &Animal) -> bool {
        AnimalOpen::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn AnimalOpen>> for Animal {
    fn eq(&self, other: &::std::rc::Rc<dyn AnimalOpen>) -> bool {
        AnimalOpen::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn AnimalOpen>> for Animal {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn AnimalOpen>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzDog {
    #[doc(hidden)]
    pub __kz_super: AnimalBase,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Dog {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzDog>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Dog(name: impl ::core::convert::Into<::std::string::String>) -> Dog {
    let name: ::std::string::String = ::core::convert::Into::into(name);
    Dog::__kz_new(name)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Dog {
    #[doc(hidden)]
    pub fn __kz_new(name: ::std::string::String) -> Dog {
        ::kompoz::runtime::kt::kt_class_named::<Dog>(
            ::core::option::Option::Some("Dog"),
            ::core::option::Option::Some("Dog"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Dog>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Dog>(), |__kz_o| {
                AnimalOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Dog>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Dog>().is_some_and(|__kz_a| AnimalOpen::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Dog { __kz_this: ::std::rc::Rc::new(__KzDog { __kz_super: AnimalBase::__kz_empty() }) };
        __kz_this.__kz_init(name);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, name: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        AnimalOpen::__kz_animal_init(self, ::std::string::String::from(name.clone()));
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Dog {
    pub fn sound(&self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::std::string::String::from("hav") })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Dog {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Dog {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Dog {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Dog {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Dog {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Dog",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Dog {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Dog {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl AnimalOpen for Dog {
    fn __kz_animal(&self) -> &AnimalBase {
        &self.__kz_this.__kz_super
    }
    fn sound(&self) -> ::std::string::String {
        Dog::sound(self)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn AnimalOpen>>() {
            let o: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Dog> for ::std::rc::Rc<dyn AnimalOpen> {
    fn eq(&self, other: &Dog) -> bool {
        AnimalOpen::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn AnimalOpen>> for Dog {
    fn eq(&self, other: &::std::rc::Rc<dyn AnimalOpen>) -> bool {
        AnimalOpen::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn AnimalOpen>> for Dog {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn AnimalOpen>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Source<T>: ::kompoz::runtime::kt::KtObject {
    fn all(&self) -> ::std::vec::Vec<T>;
    fn each(&self, f: ::std::rc::Rc<dyn ::core::ops::Fn(T)>);
    fn first(&self) -> T;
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
pub struct __KzSourceAs<__KzA0, __KzB0> {
    pub inner: ::std::rc::Rc<dyn Source<__KzA0>>,
    pub __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(__KzA0) -> __KzB0>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzA0: ::core::clone::Clone + 'static, __KzB0: ::core::clone::Clone + 'static> Source<__KzB0>
    for __KzSourceAs<__KzA0, __KzB0>
{
    #[allow(unused_variables)]
    fn all(&self) -> ::std::vec::Vec<__KzB0> {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        ::core::convert::Into::into(::core::iter::Iterator::collect::<::std::vec::Vec<_>>(::core::iter::Iterator::map(
            ::kompoz::runtime::kt::KtIterable::kt_iter(&self.inner.all()),
            |__kz_x| __kz_f0(__kz_x),
        )))
    }
    #[allow(unused_variables)]
    fn each(&self, f: ::std::rc::Rc<dyn ::core::ops::Fn(__KzB0)>) {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        self.inner.each({
            let __kz_g = f;
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::std::rc::Rc::new(move |__kz_a0| __kz_g(__kz_f0(__kz_a0)))
        })
    }
    #[allow(unused_variables)]
    fn first(&self) -> __KzB0 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        __kz_f0(self.inner.first())
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        self.inner.__kz_eq(other)
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        self.inner.__kz_write(__kz_out)
    }
    fn __kz_hash_code(&self) -> i32 {
        self.inner.__kz_hash_code()
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        self.inner.__kz_cast(to)
    }
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        self.inner.__kz_object()
    }
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        self.inner.__kz_class()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Runner: ::kompoz::runtime::kt::KtObject {
    fn run(&self, times: i32, f: ::std::rc::Rc<dyn ::core::ops::Fn(i32)>);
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
impl ::core::cmp::PartialEq for dyn Runner {
    fn eq(&self, other: &Self) -> bool {
        Runner::__kz_eq(self, Runner::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Runner {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Runner {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Runner::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Runner {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Runner::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Runner {
    fn kt_hash_code(&self) -> i32 {
        Runner::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Runner {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Runner {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Runner {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Runner::__kz_object(self), || {
            Runner::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzTwice {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Twice {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzTwice>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Twice() -> Twice {
    Twice::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Twice {
    #[doc(hidden)]
    pub fn __kz_new() -> Twice {
        ::kompoz::runtime::kt::kt_class_named::<Twice>(
            ::core::option::Option::Some("Twice"),
            ::core::option::Option::Some("Twice"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Twice>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Twice>(), |__kz_o| {
                Runner::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Twice>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Twice>().is_some_and(|__kz_a| Runner::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Twice { __kz_this: ::std::rc::Rc::new(__KzTwice {}) };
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
impl Twice {
    pub fn run(&self, times: i32, f: impl ::core::ops::Fn(i32) + 'static) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&times, &f);
        ::kompoz::runtime::named_args!({
            for i in ::kompoz::runtime::kt::until(0, times) {
                f(i);
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Twice {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Twice {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Twice {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Twice {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Twice {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Twice",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Twice {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Twice {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Runner for Twice {
    fn run(&self, times: i32, f: ::std::rc::Rc<dyn ::core::ops::Fn(i32)>) {
        Twice::run(self, times, move |__kz_a0| f(__kz_a0))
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Runner>>() {
            let o: ::std::rc::Rc<dyn Runner> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Twice> for ::std::rc::Rc<dyn Runner> {
    fn eq(&self, other: &Twice) -> bool {
        Runner::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Runner>> for Twice {
    fn eq(&self, other: &::std::rc::Rc<dyn Runner>) -> bool {
        Runner::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Runner>> for Twice {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Runner>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzKennel {
    all: ::kompoz::runtime::kt::KtVal<::std::vec::Vec<Dog>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Kennel {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzKennel>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Kennel() -> Kennel {
    Kennel::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Kennel {
    #[doc(hidden)]
    pub fn __kz_new() -> Kennel {
        ::kompoz::runtime::kt::kt_class_named::<Kennel>(
            ::core::option::Option::Some("Kennel"),
            ::core::option::Option::Some("Kennel"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Kennel>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Kennel>(), |__kz_o| {
                Source::<Dog>::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Kennel>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Kennel>().is_some_and(|__kz_a| Source::<Dog>::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this =
            Kennel { __kz_this: ::std::rc::Rc::new(__KzKennel { all: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(Dog(r)), {
            self.__kz_this.all.init(::kompoz::runtime::kt::list_of([Dog("a"), Dog("b")]));
        })
    }
    pub fn all(&self) -> ::std::vec::Vec<Dog> {
        self.__kz_this.all.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Kennel {
    pub fn each(&self, f: impl ::core::ops::Fn(Dog) + 'static) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&f,);
        ::kompoz::runtime::named_args!({
            for d in ::kompoz::runtime::kt::KtIterable::kt_iter(&self.all()) {
                f(d.clone());
            }
        })
    }
    pub fn first(&self) -> Dog {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtList::get(&self.all(), 0) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Kennel {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Kennel {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Kennel {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Kennel {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Kennel {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Kennel",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Kennel {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Kennel {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Source<Dog> for Kennel {
    fn all(&self) -> ::std::vec::Vec<Dog> {
        Kennel::all(self)
    }
    fn each(&self, f: ::std::rc::Rc<dyn ::core::ops::Fn(Dog)>) {
        Kennel::each(self, move |__kz_a0| f(__kz_a0))
    }
    fn first(&self) -> Dog {
        Kennel::first(self)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Source<Dog>>>() {
            let o: ::std::rc::Rc<dyn Source<Dog>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Kennel> for ::std::rc::Rc<dyn Source<Dog>> {
    fn eq(&self, other: &Kennel) -> bool {
        Source::<Dog>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Source<Dog>>> for Kennel {
    fn eq(&self, other: &::std::rc::Rc<dyn Source<Dog>>) -> bool {
        Source::<Dog>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Source<Dog>>> for Kennel {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Source<Dog>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzHolder<T, U> {
    first: ::kompoz::runtime::kt::KtVal<T>,
    tag: ::kompoz::runtime::kt::KtVal<::std::string::String>,
    count: ::kompoz::runtime::kt::KtVar<i32>,
    #[doc(hidden)]
    pub __kz_types: ::core::marker::PhantomData<fn() -> (U,)>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Holder<T, U> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzHolder<T, U>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Holder<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static>(first: T) -> Holder<T, U> {
    Holder::__kz_new(first)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static> Holder<T, U> {
    #[doc(hidden)]
    pub fn __kz_new(first: T) -> Holder<T, U> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Holder"),
            ::core::option::Option::Some("Holder"),
        );
        let __kz_this = Holder {
            __kz_this: ::std::rc::Rc::new(__KzHolder {
                first: ::kompoz::runtime::kt::KtVal::new(),
                tag: ::kompoz::runtime::kt::KtVal::new(),
                count: ::kompoz::runtime::kt::KtVar::new(),
                __kz_types: ::core::marker::PhantomData,
            }),
        };
        __kz_this.__kz_init(first);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, first: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.first.init(::core::clone::Clone::clone(&first));
        ::kompoz::runtime::named_args!({
            self.__kz_this.tag.init(::std::string::String::from("h"));
            self.__kz_this.count.set(0);
        })
    }
    pub fn first(&self) -> T {
        self.__kz_this.first.get()
    }
    pub fn tag(&self) -> ::std::string::String {
        self.__kz_this.tag.get()
    }
    pub fn count(&self) -> i32 {
        self.__kz_this.count.get()
    }
    pub fn set_count(&self, value: i32) {
        self.__kz_this.count.set(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static> Holder<T, U> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for Holder<T, U> {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static> ::core::cmp::Eq for Holder<T, U> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static> ::core::hash::Hash for Holder<T, U> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode
    for Holder<T, U>
{
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString
    for Holder<T, U>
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
impl<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static> ::core::fmt::Display for Holder<T, U> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, U: ::core::clone::Clone + 'static> ::core::fmt::Debug for Holder<T, U> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn captured() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), Twice(), Kennel()), {
        let sum = ::kompoz::runtime::kt::Ref::new(0);
        let names = ::core::convert::identity::<::kompoz::runtime::kt::MutableList<::std::string::String>>(
            ::kompoz::runtime::kt::mutable_list_of([]),
        );
        let r: ::std::rc::Rc<dyn Runner> = ::std::rc::Rc::new(Twice());
        Runner::run(&*r, 3, {
            let __kz_f1: ::std::rc::Rc<dyn ::core::ops::Fn(i32)> = ::std::rc::Rc::new({
                let sum = ::kompoz::runtime::__private::capture(&sum);
                move |it: i32| {
                    ::kompoz::runtime::kt::KtMutableDelegate::set_value(
                        &sum,
                        ::kompoz::runtime::kt::KtDelegate::get_value(&sum) + it,
                    );
                }
            });
            __kz_f1
        });
        let s: ::std::rc::Rc<dyn Source<::std::rc::Rc<dyn AnimalOpen>>> = {
            let __kz_adapted: ::std::rc::Rc<dyn Source<::std::rc::Rc<dyn AnimalOpen>>> =
                ::std::rc::Rc::new(__KzSourceAs {
                    inner: {
                        let __kz_shared2: ::std::rc::Rc<dyn Source<Dog>> = ::std::rc::Rc::new(Kennel());
                        __kz_shared2
                    },
                    __kz_f0: ::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                        {
                            let __kz_shared3: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                            __kz_shared3
                        }
                    }),
                });
            __kz_adapted
        };
        s.each({
            let __kz_f4: ::std::rc::Rc<dyn ::core::ops::Fn(_)> = ::std::rc::Rc::new({
                let names = ::kompoz::runtime::__private::capture(&names);
                let sum = ::kompoz::runtime::__private::capture(&sum);
                move |it: ::std::rc::Rc<dyn AnimalOpen>| {
                    names.add(::kompoz::runtime::kt::template!(
                        it.name(),
                        ::kompoz::runtime::kt::KtDelegate::get_value(&sum)
                    ));
                }
            });
            __kz_f4
        });
        let k = Kennel();
        k.each({
            let names = ::kompoz::runtime::__private::capture(&names);
            move |a: Dog| {
                names.add(a.sound());
            }
        });
        return ::kompoz::runtime::kt::template!("", ::kompoz::runtime::kt::KtDelegate::get_value(&sum), " ", names);
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn member_types() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), Kennel()), {
        let s: ::std::rc::Rc<dyn Source<::std::rc::Rc<dyn AnimalOpen>>> = {
            let __kz_adapted: ::std::rc::Rc<dyn Source<::std::rc::Rc<dyn AnimalOpen>>> =
                ::std::rc::Rc::new(__KzSourceAs {
                    inner: {
                        let __kz_shared5: ::std::rc::Rc<dyn Source<Dog>> = ::std::rc::Rc::new(Kennel());
                        __kz_shared5
                    },
                    __kz_f0: ::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                        {
                            let __kz_shared6: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                            __kz_shared6
                        }
                    }),
                });
            __kz_adapted
        };
        let mut ns =
            ::kompoz::runtime::kt::KtList::map(&s.all(), |it| ::kompoz::runtime::kt::template!(it.name(), it.sound()));
        let f = s.r#first().sound();
        return ::kompoz::runtime::kt::template!("", ns, " ", f);
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn untyped() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Holder(r)), {
        let h = {
            let __kz_made: Holder<i32, ::std::string::String> = Holder(4);
            __kz_made
        };
        {
            let __kz_o7 = &h;
            __kz_o7.set_count(__kz_o7.count() + 1);
        }
        return ::kompoz::runtime::kt::template!(h.tag(), h.first(), h.count());
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Shelf<T>: ::kompoz::runtime::kt::KtObject {
    fn top(&self) -> T;
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_any_mapped_1(
        &self,
        f: ::std::rc::Rc<dyn ::core::ops::Fn(T) -> ::std::rc::Rc<dyn ::core::any::Any>>,
    ) -> ::core::option::Option<::std::rc::Rc<dyn ::core::any::Any>> {
        ::core::option::Option::None
    }
    fn tagged(&self, __kz_ext: &::std::string::String) -> T;
    fn nth(&self, __kz_ext: &i32) -> T;
    fn __kz_shelf_label(&self) -> ::std::string::String
    where
        T: ::core::clone::Clone + 'static,
    {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::std::string::String::from("raf") })
    }
    fn label(&self) -> ::std::string::String
    where
        T: ::core::clone::Clone + 'static,
    {
        self.__kz_shelf_label()
    }
    #[doc(hidden)]
    #[track_caller]
    fn __kz_shelf_Show(&self)
    where
        T: ::core::clone::Clone + 'static,
    {
        let __kz_receiver = self.__kz_shared_shelf();
        ::kompoz::runtime::kompozable_block!({ __kz_member_Shelf_Show(__kz_receiver,) })
    }
    #[track_caller]
    fn Show(&self)
    where
        T: ::core::clone::Clone + 'static,
    {
        self.__kz_shelf_Show()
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
    #[doc(hidden)]
    fn __kz_shared_shelf(&self) -> ::std::rc::Rc<dyn Shelf<T>>;
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait ShelfExt<T>: Shelf<T> {
    fn mapped<R: ::core::clone::Clone + 'static>(&self, f: ::std::rc::Rc<dyn ::core::ops::Fn(T) -> R>) -> R
    where
        T: ::core::clone::Clone + 'static,
    {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        {
            let __kz_e0 =
                ::std::rc::Rc::new(|__kz_x: R| -> ::std::rc::Rc<dyn ::core::any::Any> { ::std::rc::Rc::new(__kz_x) });
            let __kz_u0 = ::std::rc::Rc::new(|__kz_x: ::std::rc::Rc<dyn ::core::any::Any>| -> R {
                ::core::clone::Clone::clone(
                    &*::std::rc::Rc::downcast::<R>(__kz_x).ok().expect("a value of the type it was given as"),
                )
            });
            if let ::core::option::Option::Some(__kz_r) = Shelf::__kz_any_mapped_1(self, {
                let __kz_g = ::core::clone::Clone::clone(&f);
                let __kz_e0 = ::core::clone::Clone::clone(&__kz_e0);
                let __kz_u0 = ::core::clone::Clone::clone(&__kz_u0);
                ::std::rc::Rc::new(move |__kz_a0| __kz_e0(__kz_g(__kz_a0)))
            }) {
                return __kz_u0(__kz_r);
            }
        }
        if let ::core::option::Option::Some(__kz_o) =
            ::kompoz::runtime::kt::KtObject::as_any(self).downcast_ref::<DogShelf>()
        {
            return DogShelf::mapped::<R>(__kz_o, {
                let __kz_f = ::core::clone::Clone::clone(&f);
                move |__kz_a0| ::kompoz::runtime::kt::kt_same_type(__kz_f(::kompoz::runtime::kt::kt_same_type(__kz_a0)))
            });
        }
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::TODO(::core::option::Option::Some(&::std::string::String::from(
                "abstract function mapped called on an object that doesn't override it",
            )))
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, __KzS: Shelf<T> + ?::core::marker::Sized> ShelfExt<T> for __KzS {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn Shelf<T> {
    fn eq(&self, other: &Self) -> bool {
        Shelf::<T>::__kz_eq(self, Shelf::<T>::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn Shelf<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn Shelf<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Shelf::<T>::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn Shelf<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Shelf::<T>::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn Shelf<T> {
    fn kt_hash_code(&self) -> i32 {
        Shelf::<T>::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for dyn Shelf<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for dyn Shelf<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, __KzT: ::core::any::Any + ::core::clone::Clone>
    ::kompoz::runtime::kt::KtAs<__KzT> for dyn Shelf<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Shelf::<T>::__kz_object(self), || {
            Shelf::<T>::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzShelfAs<__KzA0, __KzB0> {
    pub inner: ::std::rc::Rc<dyn Shelf<__KzA0>>,
    pub __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(__KzA0) -> __KzB0>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzA0: ::core::clone::Clone + 'static, __KzB0: ::core::clone::Clone + 'static> Shelf<__KzB0>
    for __KzShelfAs<__KzA0, __KzB0>
{
    #[allow(unused_variables)]
    fn top(&self) -> __KzB0 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        __kz_f0(self.inner.top())
    }
    #[allow(unused_variables)]
    fn tagged(&self, __kz_ext: &::std::string::String) -> __KzB0 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        __kz_f0(self.inner.tagged(__kz_ext))
    }
    #[allow(unused_variables)]
    fn nth(&self, __kz_ext: &i32) -> __KzB0 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        __kz_f0(self.inner.nth(__kz_ext))
    }
    #[allow(unused_variables)]
    fn label(&self) -> ::std::string::String {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        self.inner.label()
    }
    #[allow(unused_variables)]
    #[track_caller]
    fn Show(&self) {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        self.inner.Show()
    }
    fn __kz_shared_shelf(&self) -> ::std::rc::Rc<dyn Shelf<__KzB0>> {
        ::std::rc::Rc::new(__KzShelfAs {
            inner: ::core::clone::Clone::clone(&self.inner),
            __kz_f0: ::core::clone::Clone::clone(&self.__kz_f0),
        })
    }
    #[allow(unused_variables)]
    fn __kz_any_mapped_1(
        &self,
        f: ::std::rc::Rc<dyn ::core::ops::Fn(__KzB0) -> ::std::rc::Rc<dyn ::core::any::Any>>,
    ) -> ::core::option::Option<::std::rc::Rc<dyn ::core::any::Any>> {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        ::core::option::Option::Some(ShelfExt::mapped::<::std::rc::Rc<dyn ::core::any::Any>>(&*self.inner, {
            let __kz_g = f;
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::std::rc::Rc::new(move |__kz_a0| __kz_g(__kz_f0(__kz_a0)))
        }))
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        self.inner.__kz_eq(other)
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        self.inner.__kz_write(__kz_out)
    }
    fn __kz_hash_code(&self) -> i32 {
        self.inner.__kz_hash_code()
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        self.inner.__kz_cast(to)
    }
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        self.inner.__kz_object()
    }
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        self.inner.__kz_class()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(inline)]
#[doc(hidden)]
pub fn __kz_member_Shelf_Show<T: ::core::clone::Clone + 'static>(__kz_this: ::std::rc::Rc<dyn Shelf<T>>) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Text(::kompoz::runtime::kt::template!("raf ", __kz_this.label()));
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzDogShelf {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct DogShelf {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzDogShelf>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn DogShelf() -> DogShelf {
    DogShelf::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl DogShelf {
    #[doc(hidden)]
    pub fn __kz_new() -> DogShelf {
        ::kompoz::runtime::kt::kt_class_named::<DogShelf>(
            ::core::option::Option::Some("DogShelf"),
            ::core::option::Option::Some("DogShelf"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<DogShelf>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<DogShelf>(), |__kz_o| {
                Shelf::<Dog>::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<DogShelf>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<DogShelf>().is_some_and(|__kz_a| Shelf::<Dog>::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = DogShelf { __kz_this: ::std::rc::Rc::new(__KzDogShelf {}) };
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
impl DogShelf {
    pub fn top(&self) -> Dog {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(Dog(r)), { Dog("üst") })
    }
    pub fn mapped<R: ::core::clone::Clone + 'static>(&self, f: impl ::core::ops::Fn(Dog) -> R + 'static) -> R {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&f,);
        ::kompoz::runtime::named_args!({ f(self.top()) })
    }
    pub fn tagged(&self, __kz_ext: &::std::string::String) -> Dog {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(Dog(r)), { Dog(::kompoz::runtime::kt::template!(__kz_ext, "!")) })
    }
    pub fn nth(&self, __kz_ext: &i32) -> Dog {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(Dog(r)), { Dog(::kompoz::runtime::kt::template!("d", __kz_ext)) })
    }
    #[track_caller]
    pub fn Show(&self) {
        let __kz_receiver = ::core::clone::Clone::clone(self);
        ::kompoz::runtime::kompozable_block!({ __kz_member_DogShelf_Show(__kz_receiver,) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for DogShelf {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for DogShelf {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for DogShelf {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for DogShelf {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for DogShelf {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "DogShelf",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for DogShelf {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for DogShelf {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shelf<Dog> for DogShelf {
    fn top(&self) -> Dog {
        DogShelf::top(self)
    }
    fn tagged(&self, __kz_ext: &::std::string::String) -> Dog {
        DogShelf::tagged(self, __kz_ext)
    }
    fn nth(&self, __kz_ext: &i32) -> Dog {
        DogShelf::nth(self, __kz_ext)
    }
    #[track_caller]
    fn Show(&self) {
        DogShelf::Show(self)
    }
    fn __kz_shared_shelf(&self) -> ::std::rc::Rc<dyn Shelf<Dog>> {
        ::std::rc::Rc::new(::core::clone::Clone::clone(self))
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Shelf<Dog>>>() {
            let o: ::std::rc::Rc<dyn Shelf<Dog>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<DogShelf> for ::std::rc::Rc<dyn Shelf<Dog>> {
    fn eq(&self, other: &DogShelf) -> bool {
        Shelf::<Dog>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Shelf<Dog>>> for DogShelf {
    fn eq(&self, other: &::std::rc::Rc<dyn Shelf<Dog>>) -> bool {
        Shelf::<Dog>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Shelf<Dog>>> for DogShelf {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Shelf<Dog>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(DogShelf()))]
#[doc(hidden)]
pub fn __kz_member_DogShelf_Show(__kz_this: DogShelf) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Text(::kompoz::runtime::kt::template!("köpek rafı ", __kz_this.top().name()));
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn shelf_line(s: ::std::rc::Rc<dyn Shelf<::std::rc::Rc<dyn AnimalOpen>>>) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let tagged = ::kompoz::runtime::kt::with(s.clone(), |this: &mut _| {
            ::kompoz::runtime::kt::template!(
                this.tagged(&::std::string::String::from("x")).name(),
                " ",
                this.nth(&(3 as i32)).name()
            )
        });
        return ::kompoz::runtime::kt::template!(
            s.top().sound(),
            " ",
            s.mapped({
                let __kz_f8: ::std::rc::Rc<dyn ::core::ops::Fn(_) -> _> =
                    ::std::rc::Rc::new(move |it: ::std::rc::Rc<dyn AnimalOpen>| {
                        ::kompoz::runtime::kt::template!(it.name(), it.sound())
                    });
                __kz_f8
            }),
            " ",
            tagged,
            " ",
            s.label()
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn shelves() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), DogShelf()), {
        shelf_line({
            let __kz_adapted: ::std::rc::Rc<dyn Shelf<::std::rc::Rc<dyn AnimalOpen>>> =
                ::std::rc::Rc::new(__KzShelfAs {
                    inner: {
                        let __kz_shared9: ::std::rc::Rc<dyn Shelf<Dog>> = ::std::rc::Rc::new(DogShelf());
                        __kz_shared9
                    },
                    __kz_f0: ::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                        {
                            let __kz_shared10: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                            __kz_shared10
                        }
                    }),
                });
            __kz_adapted
        })
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Glow<T>: Indication + ::kompoz::runtime::kt::KtObject {
    fn tint(&self) -> T;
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn Glow<T> {
    fn eq(&self, other: &Self) -> bool {
        Glow::<T>::__kz_eq(self, Glow::<T>::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn Glow<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn Glow<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Glow::<T>::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn Glow<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Glow::<T>::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn Glow<T> {
    fn kt_hash_code(&self) -> i32 {
        Glow::<T>::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for dyn Glow<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for dyn Glow<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, __KzT: ::core::any::Any + ::core::clone::Clone>
    ::kompoz::runtime::kt::KtAs<__KzT> for dyn Glow<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Glow::<T>::__kz_object(self), || {
            Glow::<T>::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzGlowAs<__KzA0, __KzB0> {
    pub inner: ::std::rc::Rc<dyn Glow<__KzA0>>,
    pub __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(__KzA0) -> __KzB0>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzA0: ::core::clone::Clone + 'static, __KzB0: ::core::clone::Clone + 'static> Glow<__KzB0>
    for __KzGlowAs<__KzA0, __KzB0>
{
    #[allow(unused_variables)]
    fn tint(&self) -> __KzB0 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        __kz_f0(self.inner.tint())
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        self.inner.__kz_eq(other)
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        self.inner.__kz_write(__kz_out)
    }
    fn __kz_hash_code(&self) -> i32 {
        self.inner.__kz_hash_code()
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        self.inner.__kz_cast(to)
    }
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        self.inner.__kz_object()
    }
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        self.inner.__kz_class()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzA0: ::core::clone::Clone + 'static, __KzB0: ::core::clone::Clone + 'static> Indication
    for __KzGlowAs<__KzA0, __KzB0>
{
    fn as_node_factory(&self) -> ::core::option::Option<&dyn IndicationNodeFactory> {
        Indication::as_node_factory(&*self.inner)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzA0: ::core::clone::Clone + 'static, __KzB0: ::core::clone::Clone + 'static> ::core::cmp::PartialEq
    for __KzGlowAs<__KzA0, __KzB0>
{
    fn eq(&self, other: &Self) -> bool {
        self.inner.__kz_eq(other.inner.__kz_object())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzA0: ::core::clone::Clone + 'static, __KzB0: ::core::clone::Clone + 'static> ::core::fmt::Debug
    for __KzGlowAs<__KzA0, __KzB0>
{
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        let mut __kz_out = ::std::string::String::new();
        self.inner.__kz_write(&mut __kz_out);
        f.write_str(&__kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzDogGlow {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct DogGlow {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzDogGlow>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn DogGlow() -> DogGlow {
    DogGlow::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl DogGlow {
    #[doc(hidden)]
    pub fn __kz_new() -> DogGlow {
        ::kompoz::runtime::kt::kt_class_named::<DogGlow>(
            ::core::option::Option::Some("DogGlow"),
            ::core::option::Option::Some("DogGlow"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<DogGlow>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<DogGlow>(), |__kz_o| {
                Glow::<Dog>::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<DogGlow>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<DogGlow>().is_some_and(|__kz_a| Glow::<Dog>::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = DogGlow { __kz_this: ::std::rc::Rc::new(__KzDogGlow {}) };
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
impl DogGlow {
    pub fn tint(&self) -> Dog {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(Dog(r)), { Dog("ışık") })
    }
    pub fn equals_kt(
        &self,
        other: impl ::core::convert::Into<::core::option::Option<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>>>,
    ) -> bool {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let other: ::core::option::Option<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>> =
            ::core::convert::Into::into(other);
        let _ = (&other,);
        ::kompoz::runtime::named_args!(types(DogGlow()), {
            ::core::option::Option::is_some_and(::core::option::Option::as_ref(&other), |__kz_o11| {
                ::kompoz::runtime::kt::kt_is::<DogGlow, _>(&**__kz_o11)
            })
        })
    }
    pub fn hash_code_kt(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ 1 })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for DogGlow {
    fn eq(&self, other: &Self) -> bool {
        self.equals_kt(::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(other))
            as ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for DogGlow {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for DogGlow {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        state.write_i32(self.hash_code_kt())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for DogGlow {
    fn kt_hash_code(&self) -> i32 {
        self.hash_code_kt()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for DogGlow {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "DogGlow",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for DogGlow {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for DogGlow {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Glow<Dog> for DogGlow {
    fn tint(&self) -> Dog {
        DogGlow::tint(self)
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        match ::kompoz::runtime::kt::kt_object_rc(other) {
            ::core::option::Option::Some(__kz_other) => self.equals_kt(::core::option::Option::Some(__kz_other)),
            ::core::option::Option::None => other.downcast_ref::<Self>().is_some_and(|o| o == self),
        }
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        ::kompoz::runtime::kt::KtToString::kt_write(self, __kz_out)
    }
    fn __kz_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self)
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Glow<Dog>>>() {
            let o: ::std::rc::Rc<dyn Glow<Dog>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl Indication for DogGlow {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<DogGlow> for ::std::rc::Rc<dyn Glow<Dog>> {
    fn eq(&self, other: &DogGlow) -> bool {
        Glow::<Dog>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Glow<Dog>>> for DogGlow {
    fn eq(&self, other: &::std::rc::Rc<dyn Glow<Dog>>) -> bool {
        Glow::<Dog>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Glow<Dog>>> for DogGlow {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Glow<Dog>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn glow_line(g: ::std::rc::Rc<dyn Glow<::std::rc::Rc<dyn AnimalOpen>>>) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), DogGlow()), {
        let i: ::std::rc::Rc<dyn Indication> = g.clone();
        let again: ::std::rc::Rc<dyn Glow<::std::rc::Rc<dyn AnimalOpen>>> = {
            let __kz_adapted: ::std::rc::Rc<dyn Glow<::std::rc::Rc<dyn AnimalOpen>>> = ::std::rc::Rc::new(__KzGlowAs {
                inner: {
                    let __kz_shared12: ::std::rc::Rc<dyn Glow<Dog>> = ::std::rc::Rc::new(DogGlow());
                    __kz_shared12
                },
                __kz_f0: ::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                    {
                        let __kz_shared13: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                        __kz_shared13
                    }
                }),
            });
            __kz_adapted
        };
        return ::kompoz::runtime::kt::template!(
            g.tint().name(),
            g.tint().sound(),
            " ",
            (g == again),
            " ",
            (::kompoz::runtime::kt::kt_is::<::std::rc::Rc<dyn Indication>, _>(&i))
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn glows() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), DogGlow()), {
        glow_line({
            let __kz_adapted: ::std::rc::Rc<dyn Glow<::std::rc::Rc<dyn AnimalOpen>>> = ::std::rc::Rc::new(__KzGlowAs {
                inner: {
                    let __kz_shared14: ::std::rc::Rc<dyn Glow<Dog>> = ::std::rc::Rc::new(DogGlow());
                    __kz_shared14
                },
                __kz_f0: ::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                    {
                        let __kz_shared15: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                        __kz_shared15
                    }
                }),
            });
            __kz_adapted
        })
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct BaseBase {
    id: ::kompoz::runtime::kt::KtVal<i32>,
    touched: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl BaseBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        BaseBase { id: ::kompoz::runtime::kt::KtVal::new(), touched: ::kompoz::runtime::kt::KtVar::new() }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait BaseOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_base(&self) -> &BaseBase;
    fn id(&self) -> i32 {
        self.__kz_base().id.get()
    }
    fn touched(&self) -> i32 {
        self.__kz_base().touched.get()
    }
    fn set_touched(&self, value: i32) {
        self.__kz_base().touched.set(value)
    }
    #[doc(hidden)]
    fn __kz_base_init(&self, id: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_base().id.init(id);
            self.__kz_base().touched.set(0);
        })
    }
    fn __kz_base_open_touch(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.set_touched(self.touched() + 1);
            return self.touched();
        })
    }
    fn touch(&self) -> i32 {
        self.__kz_base_open_touch()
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
impl ::core::cmp::PartialEq for dyn BaseOpen {
    fn eq(&self, other: &Self) -> bool {
        BaseOpen::__kz_eq(self, BaseOpen::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn BaseOpen {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn BaseOpen {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(BaseOpen::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn BaseOpen {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        BaseOpen::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn BaseOpen {
    fn kt_hash_code(&self) -> i32 {
        BaseOpen::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn BaseOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn BaseOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn BaseOpen {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(BaseOpen::__kz_object(self), || {
            BaseOpen::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzBase {
    #[doc(hidden)]
    pub __kz_super: BaseBase,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Base {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzBase>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Base(id: i32) -> Base {
    Base::__kz_new(id)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Base {
    #[doc(hidden)]
    pub fn __kz_new(id: i32) -> Base {
        ::kompoz::runtime::kt::kt_class_named::<Base>(
            ::core::option::Option::Some("Base"),
            ::core::option::Option::Some("Base"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Base>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Base>(), |__kz_o| {
                BaseOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Base>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Base>().is_some_and(|__kz_a| BaseOpen::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Base { __kz_this: ::std::rc::Rc::new(__KzBase { __kz_super: BaseBase::__kz_empty() }) };
        __kz_this.__kz_init(id);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, id: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        BaseOpen::__kz_base_init(self, id);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Base {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Base {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Base {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Base {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Base {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Base {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Base",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Base {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Base {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl BaseOpen for Base {
    fn __kz_base(&self) -> &BaseBase {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn BaseOpen>>() {
            let o: ::std::rc::Rc<dyn BaseOpen> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Base> for ::std::rc::Rc<dyn BaseOpen> {
    fn eq(&self, other: &Base) -> bool {
        BaseOpen::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn BaseOpen>> for Base {
    fn eq(&self, other: &::std::rc::Rc<dyn BaseOpen>) -> bool {
        BaseOpen::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn BaseOpen>> for Base {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn BaseOpen>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Feed<T>: ::kompoz::runtime::kt::KtObject {
    fn next(&self) -> T;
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn Feed<T> {
    fn eq(&self, other: &Self) -> bool {
        Feed::<T>::__kz_eq(self, Feed::<T>::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn Feed<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn Feed<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Feed::<T>::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn Feed<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Feed::<T>::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn Feed<T> {
    fn kt_hash_code(&self) -> i32 {
        Feed::<T>::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for dyn Feed<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for dyn Feed<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, __KzT: ::core::any::Any + ::core::clone::Clone>
    ::kompoz::runtime::kt::KtAs<__KzT> for dyn Feed<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Feed::<T>::__kz_object(self), || {
            Feed::<T>::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzFeedAs<__KzA0, __KzB0> {
    pub inner: ::std::rc::Rc<dyn Feed<__KzA0>>,
    pub __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(__KzA0) -> __KzB0>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzA0: ::core::clone::Clone + 'static, __KzB0: ::core::clone::Clone + 'static> Feed<__KzB0>
    for __KzFeedAs<__KzA0, __KzB0>
{
    #[allow(unused_variables)]
    fn next(&self) -> __KzB0 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        __kz_f0(self.inner.next())
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        self.inner.__kz_eq(other)
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        self.inner.__kz_write(__kz_out)
    }
    fn __kz_hash_code(&self) -> i32 {
        self.inner.__kz_hash_code()
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        self.inner.__kz_cast(to)
    }
    fn __kz_object(&self) -> &dyn ::core::any::Any {
        self.inner.__kz_object()
    }
    fn __kz_class(&self) -> ::kompoz::runtime::kt::KtRuntimeClass {
        self.inner.__kz_class()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzDogFeed {
    given: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct DogFeed {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzDogFeed>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn DogFeed() -> DogFeed {
    DogFeed::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl DogFeed {
    #[doc(hidden)]
    pub fn __kz_new() -> DogFeed {
        ::kompoz::runtime::kt::kt_class_named::<DogFeed>(
            ::core::option::Option::Some("DogFeed"),
            ::core::option::Option::Some("DogFeed"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<DogFeed>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<DogFeed>(), |__kz_o| {
                Feed::<Dog>::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<DogFeed>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<DogFeed>().is_some_and(|__kz_a| Feed::<Dog>::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this =
            DogFeed { __kz_this: ::std::rc::Rc::new(__KzDogFeed { given: ::kompoz::runtime::kt::KtVar::new() }) };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_this.given.set(0);
        })
    }
    pub fn given(&self) -> i32 {
        self.__kz_this.given.get()
    }
    pub fn set_given(&self, value: i32) {
        self.__kz_this.given.set(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl DogFeed {
    pub fn next(&self) -> Dog {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(Dog(r)), {
            self.set_given(self.given() + 1);
            return Dog(::kompoz::runtime::kt::template!("f", self.given()));
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for DogFeed {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for DogFeed {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for DogFeed {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for DogFeed {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for DogFeed {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "DogFeed",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for DogFeed {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for DogFeed {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Feed<Dog> for DogFeed {
    fn next(&self) -> Dog {
        DogFeed::next(self)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Feed<Dog>>>() {
            let o: ::std::rc::Rc<dyn Feed<Dog>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<DogFeed> for ::std::rc::Rc<dyn Feed<Dog>> {
    fn eq(&self, other: &DogFeed) -> bool {
        Feed::<Dog>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Feed<Dog>>> for DogFeed {
    fn eq(&self, other: &::std::rc::Rc<dyn Feed<Dog>>) -> bool {
        Feed::<Dog>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Feed<Dog>>> for DogFeed {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Feed<Dog>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzPen<T> {
    #[doc(hidden)]
    pub __kz_super: BaseBase,
    #[doc(hidden)]
    pub __kz_by1: ::std::rc::Rc<dyn Feed<T>>,
    #[doc(hidden)]
    pub __kz_id: ::core::cell::Cell<*const ()>,
    first: ::kompoz::runtime::kt::KtVal<T>,
    lazy_name: ::kompoz::runtime::kt::KtVal<
        ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtDelegate<Value = ::std::string::String>>,
    >,
    counter: ::kompoz::runtime::kt::KtVal<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtMutableDelegate<Value = i32>>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Pen<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzPen<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Pen<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString>(
    first: T,
    feed: ::std::rc::Rc<dyn Feed<T>>,
) -> Pen<T> {
    Pen::__kz_new(first, feed)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> Pen<T> {
    #[doc(hidden)]
    pub fn __kz_new(first: T, feed: ::std::rc::Rc<dyn Feed<T>>) -> Pen<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Pen"),
            ::core::option::Option::Some("Pen"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Self>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Self>(), |__kz_o| {
                BaseOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        let __kz_this = Pen {
            __kz_this: ::std::rc::Rc::new(__KzPen {
                __kz_super: BaseBase::__kz_empty(),
                __kz_by1: feed.clone(),
                __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
                first: ::kompoz::runtime::kt::KtVal::new(),
                lazy_name: ::kompoz::runtime::kt::KtVal::new(),
                counter: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(first, feed);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, first: T, feed: ::std::rc::Rc<dyn Feed<T>>) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        BaseOpen::__kz_base_init(self, 7);
        self.__kz_this.first.init(::core::clone::Clone::clone(&first));
        ::kompoz::runtime::named_args!({
            self.__kz_this.lazy_name.init(::std::rc::Rc::new(::kompoz::runtime::kt::delegate_of::<
                ::std::string::String,
                _,
            >(::kompoz::runtime::kt::lazy(move || {
                ::std::string::String::from("tembel")
            }))));
            self.__kz_this.counter.init(::std::rc::Rc::new(::kompoz::runtime::kt::delegate_of::<i32, _>(
                ::kompoz::runtime::mutable_state_of!(0),
            )));
        })
    }
    pub fn first(&self) -> T {
        self.__kz_this.first.get()
    }
    pub fn lazy_name(&self) -> ::std::string::String {
        self.__kz_this.lazy_name.with(|__kz_d| ::kompoz::runtime::kt::KtDelegate::get_value(__kz_d))
    }
    pub fn counter(&self) -> i32 {
        self.__kz_this.counter.with(|__kz_d| ::kompoz::runtime::kt::KtDelegate::get_value(__kz_d))
    }
    pub fn set_counter(&self, value: i32) {
        self.__kz_this.counter.with(|__kz_d| ::kompoz::runtime::kt::KtMutableDelegate::set_value(__kz_d, value))
    }
    #[doc = r" (stage 16 K4) Who the object is: the object an adapter of its variance is of, else itself."]
    #[doc(hidden)]
    pub fn __kz_id(&self) -> *const () {
        let p = self.__kz_this.__kz_id.get();
        if p.is_null() { ::std::rc::Rc::as_ptr(&self.__kz_this) as *const () } else { p }
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    pub fn __kz_as<__KzB0: ::core::clone::Clone + 'static>(
        &self,
        __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(T) -> __KzB0>,
    ) -> Pen<__KzB0> {
        let __kz_o = ::core::clone::Clone::clone(self);
        #[allow(unused_mut)]
        let mut __kz_s = __KzPen {
            __kz_super: BaseBase::__kz_empty(),
            first: ::kompoz::runtime::kt::KtVal::new(),
            lazy_name: ::kompoz::runtime::kt::KtVal::new(),
            counter: ::kompoz::runtime::kt::KtVal::new(),
            __kz_by1: {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                ::std::rc::Rc::new(__KzFeedAs {
                    inner: ::core::clone::Clone::clone(&__kz_o.__kz_this.__kz_by1),
                    __kz_f0: ::std::rc::Rc::new(move |__kz_x| __kz_f0(__kz_x)),
                })
            },
            __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
        };
        __kz_s.first = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_f0(__kz_o.__kz_this.first.get()))
        };
        __kz_s.lazy_name = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_o.__kz_this.lazy_name.get())
        };
        __kz_s.counter = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_o.__kz_this.counter.get())
        };
        __kz_s.__kz_super.id = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_o.__kz_this.__kz_super.id.get())
        };
        __kz_s.__kz_super.touched = {
            let (__kz_r, __kz_w) = (::core::clone::Clone::clone(&__kz_o), ::core::clone::Clone::clone(&__kz_o));
            let __kz_read = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move || {
                    let __kz_o = &__kz_r;
                    __kz_o.__kz_this.__kz_super.touched.get()
                }
            };
            let __kz_write = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move |__kz_v| {
                    let __kz_o = &__kz_w;
                    __kz_o.__kz_this.__kz_super.touched.set(__kz_v)
                }
            };
            ::kompoz::runtime::kt::KtVar::view(__kz_read, __kz_write)
        };
        __kz_s.__kz_id = ::core::cell::Cell::new(__kz_o.__kz_id());
        Pen { __kz_this: ::core::convert::Into::into(::std::rc::Rc::new(__kz_s)) }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> Pen<T> {
    pub fn first_name(&self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::to_string(&self.first()) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::cmp::PartialEq for Pen<T> {
    fn eq(&self, other: &Self) -> bool {
        self.__kz_id() == other.__kz_id()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::cmp::Eq for Pen<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::hash::Hash for Pen<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(self.__kz_id(), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::kompoz::runtime::kt::KtHashCode
    for Pen<T>
{
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self.__kz_id())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::kompoz::runtime::kt::KtToString
    for Pen<T>
{
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Pen",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::fmt::Display for Pen<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::fmt::Debug for Pen<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> BaseOpen for Pen<T> {
    fn __kz_base(&self) -> &BaseBase {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn BaseOpen>>() {
            let o: ::std::rc::Rc<dyn BaseOpen> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Feed<T>>>() {
            let o: ::std::rc::Rc<dyn Feed<T>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> Feed<T> for Pen<T> {
    fn next(&self) -> T {
        Feed::<T>::next(&*self.__kz_this.__kz_by1)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn BaseOpen>>() {
            let o: ::std::rc::Rc<dyn BaseOpen> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Feed<T>>>() {
            let o: ::std::rc::Rc<dyn Feed<T>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::cmp::PartialEq<Pen<T>>
    for ::std::rc::Rc<dyn BaseOpen>
{
    fn eq(&self, other: &Pen<T>) -> bool {
        BaseOpen::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString>
    ::core::cmp::PartialEq<::std::rc::Rc<dyn BaseOpen>> for Pen<T>
{
    fn eq(&self, other: &::std::rc::Rc<dyn BaseOpen>) -> bool {
        BaseOpen::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString>
    ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn BaseOpen>> for Pen<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn BaseOpen>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::cmp::PartialEq<Pen<T>>
    for ::std::rc::Rc<dyn Feed<T>>
{
    fn eq(&self, other: &Pen<T>) -> bool {
        Feed::<T>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString>
    ::core::cmp::PartialEq<::std::rc::Rc<dyn Feed<T>>> for Pen<T>
{
    fn eq(&self, other: &::std::rc::Rc<dyn Feed<T>>) -> bool {
        Feed::<T>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString>
    ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Feed<T>>> for Pen<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Feed<T>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn pen_line(p: Pen<::std::rc::Rc<dyn AnimalOpen>>) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        {
            let __kz_o16 = &p;
            __kz_o16.set_counter(__kz_o16.counter() + 1);
        }
        return ::kompoz::runtime::kt::template!(
            p.first().name(),
            " ",
            p.next().name(),
            " ",
            p.touch(),
            " ",
            p.id(),
            " ",
            p.lazy_name(),
            " ",
            p.counter()
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn pens() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), DogFeed(), Pen(rr)), {
        let p = Pen(Dog("ilk"), ::std::rc::Rc::new(DogFeed()));
        let line = pen_line({
            let __kz_adapted: Pen<::std::rc::Rc<dyn AnimalOpen>> =
                (p.clone()).__kz_as(::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                    {
                        let __kz_shared17: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                        __kz_shared17
                    }
                }));
            __kz_adapted
        });
        return ::kompoz::runtime::kt::template!(line, " | ", p.touched(), " ", p.counter(), " ", p.next().name());
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct HeldBase<T> {
    held: ::kompoz::runtime::kt::KtVal<T>,
    reads: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T> HeldBase<T> {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        HeldBase { held: ::kompoz::runtime::kt::KtVal::new(), reads: ::kompoz::runtime::kt::KtVar::new() }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait HeldOpen<T>: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_held(&self) -> &HeldBase<T>;
    fn held(&self) -> T
    where
        T: ::core::clone::Clone + 'static,
    {
        self.__kz_held().held.get()
    }
    fn reads(&self) -> i32
    where
        T: ::core::clone::Clone + 'static,
    {
        self.__kz_held().reads.get()
    }
    fn set_reads(&self, value: i32)
    where
        T: ::core::clone::Clone + 'static,
    {
        self.__kz_held().reads.set(value)
    }
    #[doc(hidden)]
    fn __kz_held_init(&self, held: T)
    where
        T: ::core::clone::Clone + 'static,
    {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_held().held.init(::core::clone::Clone::clone(&held));
            self.__kz_held().reads.set(0);
        })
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn HeldOpen<T> {
    fn eq(&self, other: &Self) -> bool {
        HeldOpen::<T>::__kz_eq(self, HeldOpen::<T>::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn HeldOpen<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn HeldOpen<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(HeldOpen::<T>::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn HeldOpen<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        HeldOpen::<T>::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn HeldOpen<T> {
    fn kt_hash_code(&self) -> i32 {
        HeldOpen::<T>::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for dyn HeldOpen<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for dyn HeldOpen<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, __KzT: ::core::any::Any + ::core::clone::Clone>
    ::kompoz::runtime::kt::KtAs<__KzT> for dyn HeldOpen<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(HeldOpen::<T>::__kz_object(self), || {
            HeldOpen::<T>::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzHeld<T> {
    #[doc(hidden)]
    pub __kz_super: HeldBase<T>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Held<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzHeld<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Held<T: ::core::clone::Clone + 'static>(held: T) -> Held<T> {
    Held::__kz_new(held)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Held<T> {
    #[doc(hidden)]
    pub fn __kz_new(held: T) -> Held<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Held"),
            ::core::option::Option::Some("Held"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Self>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Self>(), |__kz_o| {
                HeldOpen::<T>::__kz_cast(__kz_o, __kz_to)
            })
        });
        let __kz_this = Held { __kz_this: ::std::rc::Rc::new(__KzHeld { __kz_super: HeldBase::__kz_empty() }) };
        __kz_this.__kz_init(held);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, held: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        HeldOpen::<T>::__kz_held_init(self, held.clone());
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> Held<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for Held<T> {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for Held<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for Held<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for Held<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for Held<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Held",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for Held<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for Held<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> HeldOpen<T> for Held<T> {
    fn __kz_held(&self) -> &HeldBase<T> {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn HeldOpen<T>>>() {
            let o: ::std::rc::Rc<dyn HeldOpen<T>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq<Held<T>> for ::std::rc::Rc<dyn HeldOpen<T>> {
    fn eq(&self, other: &Held<T>) -> bool {
        HeldOpen::<T>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq<::std::rc::Rc<dyn HeldOpen<T>>> for Held<T> {
    fn eq(&self, other: &::std::rc::Rc<dyn HeldOpen<T>>) -> bool {
        HeldOpen::<T>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn HeldOpen<T>>> for Held<T> {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn HeldOpen<T>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzCrate<T> {
    #[doc(hidden)]
    pub __kz_super: HeldBase<T>,
    #[doc(hidden)]
    pub __kz_id: ::core::cell::Cell<*const ()>,
    lazy_first: ::kompoz::runtime::kt::KtVal<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtDelegate<Value = T>>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Crate<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzCrate<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Crate<T: ::core::clone::Clone + 'static>(x: T) -> Crate<T> {
    Crate::__kz_new(x)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Crate<T> {
    #[doc(hidden)]
    pub fn __kz_new(x: T) -> Crate<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Crate"),
            ::core::option::Option::Some("Crate"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Self>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Self>(), |__kz_o| {
                HeldOpen::<T>::__kz_cast(__kz_o, __kz_to)
            })
        });
        let __kz_this = Crate {
            __kz_this: ::std::rc::Rc::new(__KzCrate {
                __kz_super: HeldBase::__kz_empty(),
                __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
                lazy_first: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(x);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, x: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        HeldOpen::<T>::__kz_held_init(self, x.clone());
        ::kompoz::runtime::named_args!({
            self.__kz_this.lazy_first.init(::std::rc::Rc::new(::kompoz::runtime::kt::delegate_of::<T, _>(
                ::kompoz::runtime::kt::lazy({
                    let __kz_weak_self = ::std::rc::Rc::downgrade(&self.__kz_this);
                    move || {
                        #[allow(unused_variables)]
                        let __kz_self = Self {
                            __kz_this: ::core::convert::Into::into(
                                __kz_weak_self.upgrade().expect("the object whose initializer made this closure"),
                            ),
                        };
                        { __kz_self.held() }
                    }
                }),
            )));
        })
    }
    pub fn lazy_first(&self) -> T {
        self.__kz_this.lazy_first.with(|__kz_d| ::kompoz::runtime::kt::KtDelegate::get_value(__kz_d))
    }
    #[doc = r" (stage 16 K4) Who the object is: the object an adapter of its variance is of, else itself."]
    #[doc(hidden)]
    pub fn __kz_id(&self) -> *const () {
        let p = self.__kz_this.__kz_id.get();
        if p.is_null() { ::std::rc::Rc::as_ptr(&self.__kz_this) as *const () } else { p }
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    pub fn __kz_as<__KzB0: ::core::clone::Clone + 'static>(
        &self,
        __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(T) -> __KzB0>,
    ) -> Crate<__KzB0> {
        let __kz_o = ::core::clone::Clone::clone(self);
        #[allow(unused_mut)]
        let mut __kz_s = __KzCrate {
            __kz_super: HeldBase::__kz_empty(),
            lazy_first: ::kompoz::runtime::kt::KtVal::new(),
            __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
        };
        __kz_s.lazy_first = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || {
                ::kompoz::runtime::kt::mapped_delegate(__kz_o.__kz_this.lazy_first.get(), {
                    let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                    move |__kz_d| __kz_f0(__kz_d)
                })
            })
        };
        __kz_s.__kz_super.held = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_f0(__kz_o.__kz_this.__kz_super.held.get()))
        };
        __kz_s.__kz_super.reads = {
            let (__kz_r, __kz_w) = (::core::clone::Clone::clone(&__kz_o), ::core::clone::Clone::clone(&__kz_o));
            let __kz_read = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move || {
                    let __kz_o = &__kz_r;
                    __kz_o.__kz_this.__kz_super.reads.get()
                }
            };
            let __kz_write = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move |__kz_v| {
                    let __kz_o = &__kz_w;
                    __kz_o.__kz_this.__kz_super.reads.set(__kz_v)
                }
            };
            ::kompoz::runtime::kt::KtVar::view(__kz_read, __kz_write)
        };
        __kz_s.__kz_id = ::core::cell::Cell::new(__kz_o.__kz_id());
        Crate { __kz_this: ::core::convert::Into::into(::std::rc::Rc::new(__kz_s)) }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> Crate<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for Crate<T> {
    fn eq(&self, other: &Self) -> bool {
        self.__kz_id() == other.__kz_id()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for Crate<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for Crate<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(self.__kz_id(), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for Crate<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self.__kz_id())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for Crate<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Crate",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for Crate<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for Crate<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> HeldOpen<T> for Crate<T> {
    fn __kz_held(&self) -> &HeldBase<T> {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn HeldOpen<T>>>() {
            let o: ::std::rc::Rc<dyn HeldOpen<T>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq<Crate<T>> for ::std::rc::Rc<dyn HeldOpen<T>> {
    fn eq(&self, other: &Crate<T>) -> bool {
        HeldOpen::<T>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq<::std::rc::Rc<dyn HeldOpen<T>>> for Crate<T> {
    fn eq(&self, other: &::std::rc::Rc<dyn HeldOpen<T>>) -> bool {
        HeldOpen::<T>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn HeldOpen<T>>> for Crate<T> {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn HeldOpen<T>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn crates() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), Crate(r)), {
        let c = Crate(Dog("k"));
        let wide: Crate<::std::rc::Rc<dyn AnimalOpen>> = {
            let __kz_adapted: Crate<::std::rc::Rc<dyn AnimalOpen>> =
                (c.clone()).__kz_as(::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                    {
                        let __kz_shared18: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                        __kz_shared18
                    }
                }));
            __kz_adapted
        };
        {
            let __kz_o19 = &wide;
            __kz_o19.set_reads(__kz_o19.reads() + 2);
        }
        return ::kompoz::runtime::kt::template!(
            wide.held().name(),
            wide.lazy_first().name(),
            wide.lazy_first().sound(),
            " ",
            c.reads()
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzFramed<T> {
    #[doc(hidden)]
    pub __kz_id: ::core::cell::Cell<*const ()>,
    item: ::kompoz::runtime::kt::KtVal<T>,
    asked: ::kompoz::runtime::kt::KtVar<i32>,
    described: ::kompoz::runtime::kt::KtVal<
        ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtDelegate<Value = ::std::string::String>>,
    >,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Framed<T> {
    #[doc(hidden)]
    pub __kz_this: ::kompoz::runtime::kt::KtThreadBound<::std::rc::Rc<__KzFramed<T>>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Framed<T: ::core::clone::Clone + 'static>(item: T) -> Framed<T> {
    Framed::__kz_new(item)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Framed<T> {
    #[doc(hidden)]
    pub fn __kz_new(item: T) -> Framed<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Framed"),
            ::core::option::Option::Some("Framed"),
        );
        let __kz_this = Framed {
            __kz_this: ::kompoz::runtime::kt::KtThreadBound::new(::std::rc::Rc::new(__KzFramed {
                __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
                item: ::kompoz::runtime::kt::KtVal::new(),
                asked: ::kompoz::runtime::kt::KtVar::new(),
                described: ::kompoz::runtime::kt::KtVal::new(),
            })),
        };
        __kz_this.__kz_init(item);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, item: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.item.init(::core::clone::Clone::clone(&item));
        ::kompoz::runtime::named_args!({
            self.__kz_this.asked.set(0);
            self.__kz_this.described.init(::std::rc::Rc::new(::kompoz::runtime::kt::delegate_of::<
                ::std::string::String,
                _,
            >(::kompoz::runtime::kt::lazy({
                let __kz_weak_self = ::std::rc::Rc::downgrade(&self.__kz_this);
                move || {
                    #[allow(unused_variables)]
                    let __kz_self = Self {
                        __kz_this: ::core::convert::Into::into(
                            __kz_weak_self.upgrade().expect("the object whose initializer made this closure"),
                        ),
                    };
                    { ::kompoz::runtime::kt::template!("çerçeve ", __kz_self.asked()) }
                }
            }))));
        })
    }
    pub fn item(&self) -> T {
        self.__kz_this.item.get()
    }
    pub fn asked(&self) -> i32 {
        self.__kz_this.asked.get()
    }
    pub fn set_asked(&self, value: i32) {
        self.__kz_this.asked.set(value)
    }
    pub fn described(&self) -> ::std::string::String {
        self.__kz_this.described.with(|__kz_d| ::kompoz::runtime::kt::KtDelegate::get_value(__kz_d))
    }
    #[doc = r" (stage 16 K4) Who the object is: the object an adapter of its variance is of, else itself."]
    #[doc(hidden)]
    pub fn __kz_id(&self) -> *const () {
        let p = self.__kz_this.__kz_id.get();
        if p.is_null() { ::std::rc::Rc::as_ptr(&self.__kz_this) as *const () } else { p }
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    pub fn __kz_as<__KzB0: ::core::clone::Clone + 'static>(
        &self,
        __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(T) -> __KzB0>,
    ) -> Framed<__KzB0> {
        let __kz_o = ::core::clone::Clone::clone(self);
        #[allow(unused_mut)]
        let mut __kz_s = __KzFramed {
            item: ::kompoz::runtime::kt::KtVal::new(),
            asked: ::kompoz::runtime::kt::KtVar::new(),
            described: ::kompoz::runtime::kt::KtVal::new(),
            __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
        };
        __kz_s.item = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_f0(__kz_o.__kz_this.item.get()))
        };
        __kz_s.asked = {
            let (__kz_r, __kz_w) = (::core::clone::Clone::clone(&__kz_o), ::core::clone::Clone::clone(&__kz_o));
            let __kz_read = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move || {
                    let __kz_o = &__kz_r;
                    __kz_o.__kz_this.asked.get()
                }
            };
            let __kz_write = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move |__kz_v| {
                    let __kz_o = &__kz_w;
                    __kz_o.__kz_this.asked.set(__kz_v)
                }
            };
            ::kompoz::runtime::kt::KtVar::view(__kz_read, __kz_write)
        };
        __kz_s.described = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_o.__kz_this.described.get())
        };
        __kz_s.__kz_id = ::core::cell::Cell::new(__kz_o.__kz_id());
        Framed { __kz_this: ::core::convert::Into::into(::std::rc::Rc::new(__kz_s)) }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> Framed<T> {
    pub fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: Density) -> Outline {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&size, &layout_direction, &density);
        ::kompoz::runtime::named_args!({
            self.set_asked(self.asked() + 1);
            return Outline::Rectangle(size.to_rect());
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for Framed<T> {
    fn eq(&self, other: &Self) -> bool {
        self.__kz_id() == other.__kz_id()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for Framed<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for Framed<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(self.__kz_id(), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for Framed<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self.__kz_id())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for Framed<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Framed",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for Framed<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for Framed<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Shape for Framed<T> {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
        Framed::create_outline(self, size, layout_direction, ::core::clone::Clone::clone(density))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn framed() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), Framed(r)), {
        let f = Framed(Dog("ç"));
        let wide: Framed<::std::rc::Rc<dyn AnimalOpen>> = {
            let __kz_adapted: Framed<::std::rc::Rc<dyn AnimalOpen>> =
                (f.clone()).__kz_as(::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                    {
                        let __kz_shared20: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                        __kz_shared20
                    }
                }));
            __kz_adapted
        };
        let s: ::std::sync::Arc<dyn Shape> = ::std::sync::Arc::new(wide.clone());
        s.create_outline(Size(1_f32, 1_f32), LayoutDirection::Ltr, &Density(1_f32));
        return ::kompoz::runtime::kt::template!(wide.item().name(), " ", f.asked(), " ", wide.described());
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzNote {
    text: ::kompoz::runtime::kt::KtVal<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Note {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzNote>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Note(text: impl ::core::convert::Into<::std::string::String>) -> Note {
    let text: ::std::string::String = ::core::convert::Into::into(text);
    Note::__kz_new(text)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Note {
    #[doc(hidden)]
    pub fn __kz_new(text: ::std::string::String) -> Note {
        ::kompoz::runtime::kt::kt_class_named::<Note>(
            ::core::option::Option::Some("Note"),
            ::core::option::Option::Some("Note"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Note>(::core::option::Option::None);
        let __kz_this = Note { __kz_this: ::std::rc::Rc::new(__KzNote { text: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(text);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, text: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.text.init(::core::clone::Clone::clone(&text));
        ::kompoz::runtime::named_args!({})
    }
    pub fn text(&self) -> ::std::string::String {
        self.__kz_this.text.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Note {
    pub fn close(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Note {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Note {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Note {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Note {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Note {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Note",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Note {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Note {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl AutoCloseable for Note {
    fn close(&self) {
        Note::close(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzKeeper<T> {
    #[doc(hidden)]
    pub __kz_super: ::kompoz::runtime::kt::KtVal<ViewModelImpl>,
    #[doc(hidden)]
    pub __kz_id: ::core::cell::Cell<*const ()>,
    item: ::kompoz::runtime::kt::KtVal<T>,
    hits: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Keeper<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzKeeper<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Keeper<T: ::core::clone::Clone + 'static>(item: T) -> Keeper<T> {
    Keeper::__kz_new(item)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Keeper<T> {
    #[doc(hidden)]
    pub fn __kz_new(item: T) -> Keeper<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Keeper"),
            ::core::option::Option::Some("Keeper"),
        );
        let __kz_this = Keeper {
            __kz_this: ::std::rc::Rc::new(__KzKeeper {
                __kz_super: ::kompoz::runtime::kt::KtVal::new(),
                __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
                item: ::kompoz::runtime::kt::KtVal::new(),
                hits: ::kompoz::runtime::kt::KtVar::new(),
            }),
        };
        __kz_this.__kz_init(item);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, item: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.__kz_super.init(ViewModelImpl::new());
        self.__kz_this.item.init(::core::clone::Clone::clone(&item));
        ::kompoz::runtime::named_args!({
            self.__kz_this.hits.set(0);
        })
    }
    pub fn item(&self) -> T {
        self.__kz_this.item.get()
    }
    pub fn hits(&self) -> i32 {
        self.__kz_this.hits.get()
    }
    pub fn set_hits(&self, value: i32) {
        self.__kz_this.hits.set(value)
    }
    #[doc = r" (stage 16 K4) Who the object is: the object an adapter of its variance is of, else itself."]
    #[doc(hidden)]
    pub fn __kz_id(&self) -> *const () {
        let p = self.__kz_this.__kz_id.get();
        if p.is_null() { ::std::rc::Rc::as_ptr(&self.__kz_this) as *const () } else { p }
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    pub fn __kz_as<__KzB0: ::core::clone::Clone + 'static>(
        &self,
        __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(T) -> __KzB0>,
    ) -> Keeper<__KzB0> {
        let __kz_o = ::core::clone::Clone::clone(self);
        #[allow(unused_mut)]
        let mut __kz_s = __KzKeeper {
            __kz_super: ::kompoz::runtime::kt::KtVal::new(),
            item: ::kompoz::runtime::kt::KtVal::new(),
            hits: ::kompoz::runtime::kt::KtVar::new(),
            __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
        };
        __kz_s.item = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_f0(__kz_o.__kz_this.item.get()))
        };
        __kz_s.hits = {
            let (__kz_r, __kz_w) = (::core::clone::Clone::clone(&__kz_o), ::core::clone::Clone::clone(&__kz_o));
            let __kz_read = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move || {
                    let __kz_o = &__kz_r;
                    __kz_o.__kz_this.hits.get()
                }
            };
            let __kz_write = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move |__kz_v| {
                    let __kz_o = &__kz_w;
                    __kz_o.__kz_this.hits.set(__kz_v)
                }
            };
            ::kompoz::runtime::kt::KtVar::view(__kz_read, __kz_write)
        };
        __kz_s.__kz_super = ::kompoz::runtime::kt::KtVal::lent(
            ::kompoz::runtime::kt::KtStateRc::kt_state_rc(&__kz_o.__kz_this) as ::std::rc::Rc<dyn ::core::any::Any>,
            |__kz_a: &dyn ::core::any::Any| {
                __kz_a.downcast_ref::<__KzKeeper<T>>().expect("the object's state").__kz_super.get_ref()
            },
        );
        __kz_s.__kz_id = ::core::cell::Cell::new(__kz_o.__kz_id());
        Keeper { __kz_this: ::core::convert::Into::into(::std::rc::Rc::new(__kz_s)) }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> Keeper<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for Keeper<T> {
    fn eq(&self, other: &Self) -> bool {
        self.__kz_id() == other.__kz_id()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for Keeper<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for Keeper<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(self.__kz_id(), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for Keeper<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self.__kz_id())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for Keeper<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Keeper",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for Keeper<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for Keeper<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ViewModel for Keeper<T> {
    fn view_model_impl(&self) -> &ViewModelImpl {
        (&self.__kz_this.__kz_super).get_ref()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ViewModelRef for Keeper<T> {
    type Model = Keeper<T>;
    fn from_rc(model: ::std::rc::Rc<Keeper<T>>) -> Keeper<T> {
        ::core::clone::Clone::clone(&*model)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn keepers() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), Note(r), Keeper(r)), {
        let k = Keeper(Dog("vm"));
        let wide: Keeper<::std::rc::Rc<dyn AnimalOpen>> = {
            let __kz_adapted: Keeper<::std::rc::Rc<dyn AnimalOpen>> =
                (k.clone()).__kz_as(::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                    {
                        let __kz_shared21: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                        __kz_shared21
                    }
                }));
            __kz_adapted
        };
        {
            let __kz_o22 = &wide;
            __kz_o22.set_hits(__kz_o22.hits() + 1);
        }
        wide.add_closeable_with_key("not", ::std::rc::Rc::new(Note("tut")));
        return ::kompoz::runtime::kt::template!(
            wide.item().name(),
            " ",
            k.hits(),
            " ",
            ::kompoz::runtime::kt::safe!(k.get_closeable::<Note>("not"), |__kz_it23| __kz_it23.text())
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzOuter {
    tag: ::kompoz::runtime::kt::KtVal<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Outer {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzOuter>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Outer(tag: impl ::core::convert::Into<::std::string::String>) -> Outer {
    let tag: ::std::string::String = ::core::convert::Into::into(tag);
    Outer::__kz_new(tag)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Outer {
    #[doc(hidden)]
    pub fn __kz_new(tag: ::std::string::String) -> Outer {
        ::kompoz::runtime::kt::kt_class_named::<Outer>(
            ::core::option::Option::Some("Outer"),
            ::core::option::Option::Some("Outer"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Outer>(::core::option::Option::None);
        let __kz_this = Outer { __kz_this: ::std::rc::Rc::new(__KzOuter { tag: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(tag);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, tag: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.tag.init(::core::clone::Clone::clone(&tag));
        ::kompoz::runtime::named_args!({})
    }
    pub fn tag(&self) -> ::std::string::String {
        self.__kz_this.tag.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Outer {
    pub fn make(&self, d: Dog) -> OuterInner<Dog> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ self.Inner(d.clone()) })
    }
    #[allow(non_snake_case)]
    pub fn Inner<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString>(
        &self,
        item: T,
    ) -> OuterInner<T> {
        OuterInner::__kz_new(::core::clone::Clone::clone(self), item)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Outer {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Outer {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Outer {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Outer {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Outer {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Outer",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Outer {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Outer {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzOuterInner<T> {
    #[doc(hidden)]
    pub __kz_outer: Outer,
    #[doc(hidden)]
    pub __kz_id: ::core::cell::Cell<*const ()>,
    item: ::kompoz::runtime::kt::KtVal<T>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct OuterInner<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzOuterInner<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> OuterInner<T> {
    #[doc(hidden)]
    pub fn __kz_new(__kz_outer: Outer, item: T) -> OuterInner<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Inner"),
            ::core::option::Option::Some("Outer.Inner"),
        );
        let __kz_this = OuterInner {
            __kz_this: ::std::rc::Rc::new(__KzOuterInner {
                __kz_outer,
                __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
                item: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(item);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, item: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_outer = self.__kz_outer();
        self.__kz_this.item.init(::core::clone::Clone::clone(&item));
        ::kompoz::runtime::named_args!({})
    }
    #[doc(hidden)]
    pub fn __kz_outer(&self) -> Outer {
        ::core::clone::Clone::clone(&self.__kz_this.__kz_outer)
    }
    pub fn item(&self) -> T {
        self.__kz_this.item.get()
    }
    #[doc = r" (stage 16 K4) Who the object is: the object an adapter of its variance is of, else itself."]
    #[doc(hidden)]
    pub fn __kz_id(&self) -> *const () {
        let p = self.__kz_this.__kz_id.get();
        if p.is_null() { ::std::rc::Rc::as_ptr(&self.__kz_this) as *const () } else { p }
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    pub fn __kz_as<__KzB0: ::core::clone::Clone + 'static>(
        &self,
        __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(T) -> __KzB0>,
    ) -> OuterInner<__KzB0> {
        let __kz_o = ::core::clone::Clone::clone(self);
        #[allow(unused_mut)]
        let mut __kz_s = __KzOuterInner {
            item: ::kompoz::runtime::kt::KtVal::new(),
            __kz_outer: ::core::clone::Clone::clone(&__kz_o.__kz_this.__kz_outer),
            __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
        };
        __kz_s.item = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_f0(__kz_o.__kz_this.item.get()))
        };
        __kz_s.__kz_id = ::core::cell::Cell::new(__kz_o.__kz_id());
        OuterInner { __kz_this: ::core::convert::Into::into(::std::rc::Rc::new(__kz_s)) }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> OuterInner<T> {
    pub fn describe(&self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_outer = self.__kz_outer();
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::template!(__kz_outer.tag(), ":", ::kompoz::runtime::kt::to_string(&self.item()))
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::cmp::PartialEq for OuterInner<T> {
    fn eq(&self, other: &Self) -> bool {
        self.__kz_id() == other.__kz_id()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::cmp::Eq for OuterInner<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::hash::Hash for OuterInner<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(self.__kz_id(), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::kompoz::runtime::kt::KtHashCode
    for OuterInner<T>
{
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self.__kz_id())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::kompoz::runtime::kt::KtToString
    for OuterInner<T>
{
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Inner",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::fmt::Display for OuterInner<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString> ::core::fmt::Debug for OuterInner<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn inners() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), Outer(r)), {
        let o = Outer("dış");
        let wide: OuterInner<::std::rc::Rc<dyn AnimalOpen>> = {
            let __kz_adapted: OuterInner<::std::rc::Rc<dyn AnimalOpen>> =
                (o.make(Dog("iç"))).__kz_as(::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                    {
                        let __kz_shared24: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                        __kz_shared24
                    }
                }));
            __kz_adapted
        };
        return ::kompoz::runtime::kt::template!(
            wide.item().name(),
            " ",
            ::kompoz::runtime::kt::KtStr::starts_with(&wide.describe(), "dış:", false)
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn locals() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(r), LocalsLocal(r)), {
        let seen = ::kompoz::runtime::kt::Ref::new(0);
        let l: LocalsLocal<::std::rc::Rc<dyn AnimalOpen>> = {
            let __kz_adapted: LocalsLocal<::std::rc::Rc<dyn AnimalOpen>> = ({
                let __kz_capturing0 = ::kompoz::runtime::kt::capturing(__KzEnvLocalsLocal {
                    cap_seen: ::core::clone::Clone::clone(&seen),
                });
                LocalsLocal(Dog("yerel"))
            })
            .__kz_as(::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                {
                    let __kz_shared25: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                    __kz_shared25
                }
            }));
            __kz_adapted
        };
        return ::kompoz::runtime::kt::template!(
            l.item().name(),
            " ",
            l.saw(),
            " ",
            ::kompoz::runtime::kt::KtDelegate::get_value(&seen)
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzLocalsLocal<T> {
    #[doc(hidden)]
    pub __kz_env: __KzEnvLocalsLocal,
    #[doc(hidden)]
    pub __kz_id: ::core::cell::Cell<*const ()>,
    item: ::kompoz::runtime::kt::KtVal<T>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct LocalsLocal<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzLocalsLocal<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn LocalsLocal<T: ::core::clone::Clone + 'static>(item: T) -> LocalsLocal<T> {
    LocalsLocal::__kz_new(item)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> LocalsLocal<T> {
    #[doc(hidden)]
    pub(crate) fn __kz_new(item: T) -> LocalsLocal<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Local"),
            ::core::option::Option::None,
        );
        let __kz_this = LocalsLocal {
            __kz_this: ::std::rc::Rc::new(__KzLocalsLocal {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvLocalsLocal>(),
                __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
                item: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(item);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, item: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_seen = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_seen);
        self.__kz_this.item.init(::core::clone::Clone::clone(&item));
        ::kompoz::runtime::named_args!({})
    }
    pub fn item(&self) -> T {
        self.__kz_this.item.get()
    }
    #[doc = r" (stage 16 K4) Who the object is: the object an adapter of its variance is of, else itself."]
    #[doc(hidden)]
    pub fn __kz_id(&self) -> *const () {
        let p = self.__kz_this.__kz_id.get();
        if p.is_null() { ::std::rc::Rc::as_ptr(&self.__kz_this) as *const () } else { p }
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    pub fn __kz_as<__KzB0: ::core::clone::Clone + 'static>(
        &self,
        __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(T) -> __KzB0>,
    ) -> LocalsLocal<__KzB0> {
        let __kz_o = ::core::clone::Clone::clone(self);
        #[allow(unused_mut)]
        let mut __kz_s = __KzLocalsLocal {
            item: ::kompoz::runtime::kt::KtVal::new(),
            __kz_env: ::core::clone::Clone::clone(&__kz_o.__kz_this.__kz_env),
            __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
        };
        __kz_s.item = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_f0(__kz_o.__kz_this.item.get()))
        };
        __kz_s.__kz_id = ::core::cell::Cell::new(__kz_o.__kz_id());
        LocalsLocal { __kz_this: ::core::convert::Into::into(::std::rc::Rc::new(__kz_s)) }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> LocalsLocal<T> {
    pub fn saw(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_seen = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_seen);
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::KtMutableDelegate::set_value(
                &__kz_cap_seen,
                ::kompoz::runtime::kt::KtDelegate::get_value(&__kz_cap_seen) + 1,
            );
            return ::kompoz::runtime::kt::KtDelegate::get_value(&__kz_cap_seen);
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for LocalsLocal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.__kz_id() == other.__kz_id()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for LocalsLocal<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for LocalsLocal<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(self.__kz_id(), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for LocalsLocal<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self.__kz_id())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for LocalsLocal<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Local",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for LocalsLocal<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for LocalsLocal<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvLocalsLocal {
    pub cap_seen: ::kompoz::runtime::kt::Ref<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Dog(r), DogShelf()))]
pub fn Shelves() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let s: ::std::rc::Rc<dyn Shelf<::std::rc::Rc<dyn AnimalOpen>>> = {
        let __kz_adapted: ::std::rc::Rc<dyn Shelf<::std::rc::Rc<dyn AnimalOpen>>> = ::std::rc::Rc::new(__KzShelfAs {
            inner: {
                let __kz_shared26: ::std::rc::Rc<dyn Shelf<Dog>> = ::std::rc::Rc::new(DogShelf());
                __kz_shared26
            },
            __kz_f0: ::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                {
                    let __kz_shared27: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                    __kz_shared27
                }
            }),
        });
        __kz_adapted
    };
    s.Show();
}
