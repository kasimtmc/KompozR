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
pub fn Dog() -> Dog {
    Dog::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Dog {
    #[doc(hidden)]
    pub fn __kz_new() -> Dog {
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
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        AnimalOpen::__kz_animal_init(self, ::std::string::String::from(::std::string::String::from("dog")));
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
pub trait Named: ::kompoz::runtime::kt::KtObject {
    fn label(&self) -> ::std::string::String;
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
impl ::core::cmp::PartialEq for dyn Named {
    fn eq(&self, other: &Self) -> bool {
        Named::__kz_eq(self, Named::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Named {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Named {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Named::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Named {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Named::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Named {
    fn kt_hash_code(&self) -> i32 {
        Named::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Named {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Named {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Named {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Named::__kz_object(self), || {
            Named::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Source<T>: Named {
    fn next(&self) -> T;
    fn all(&self) -> ::std::vec::Vec<T>;
    fn maybe(&self) -> ::core::option::Option<T>;
    fn count(&self) -> i32;
    fn set_count(&self, value: i32);
    fn each(&self, f: ::std::rc::Rc<dyn ::core::ops::Fn(T)>);
    fn __kz_source_pick(&self, n: i32) -> T
    where
        T: ::core::clone::Clone + 'static,
    {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ self.next() })
    }
    fn pick(&self, n: i32) -> T
    where
        T: ::core::clone::Clone + 'static,
    {
        self.__kz_source_pick(n)
    }
    fn later(&self) -> ::kompoz::runtime::kt::KtFuture<'_, T>;
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn Source<T> {
    fn eq(&self, other: &Self) -> bool {
        Named::__kz_eq(self, Named::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn Source<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn Source<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Named::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn Source<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Named::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn Source<T> {
    fn kt_hash_code(&self) -> i32 {
        Named::__kz_hash_code(self)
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
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Named::__kz_object(self), || {
            Named::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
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
    fn next(&self) -> __KzB0 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        __kz_f0(self.inner.next())
    }
    #[allow(unused_variables)]
    fn all(&self) -> ::std::vec::Vec<__KzB0> {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        ::core::convert::Into::into(::core::iter::Iterator::collect::<::std::vec::Vec<_>>(::core::iter::Iterator::map(
            ::kompoz::runtime::kt::KtIterable::kt_iter(&self.inner.all()),
            |__kz_x| __kz_f0(__kz_x),
        )))
    }
    #[allow(unused_variables)]
    fn maybe(&self) -> ::core::option::Option<__KzB0> {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        ::core::option::Option::map(self.inner.maybe(), |__kz_x| __kz_f0(__kz_x))
    }
    #[allow(unused_variables)]
    fn count(&self) -> i32 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        self.inner.count()
    }
    #[allow(unused_variables)]
    fn set_count(&self, value: i32) {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        self.inner.set_count(value)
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
    fn pick(&self, n: i32) -> __KzB0 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        __kz_f0(self.inner.pick(n))
    }
    #[allow(unused_variables)]
    fn later(&self) -> ::kompoz::runtime::kt::KtFuture<'_, __KzB0> {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        let __kz_fut = self.inner.later();
        ::std::boxed::Box::pin(async move {
            let __kz_r = __kz_fut.await;
            __kz_f0(__kz_r)
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzA0: ::core::clone::Clone + 'static, __KzB0: ::core::clone::Clone + 'static> Named
    for __KzSourceAs<__KzA0, __KzB0>
{
    #[allow(unused_variables)]
    fn label(&self) -> ::std::string::String {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        self.inner.label()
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
pub trait Sink<T>: ::kompoz::runtime::kt::KtObject {
    fn put(&self, x: T) -> ::std::string::String;
    fn put_all(&self, xs: ::kompoz::runtime::kt::ListView<T>) -> i32;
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn Sink<T> {
    fn eq(&self, other: &Self) -> bool {
        Sink::<T>::__kz_eq(self, Sink::<T>::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn Sink<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn Sink<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Sink::<T>::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn Sink<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Sink::<T>::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn Sink<T> {
    fn kt_hash_code(&self) -> i32 {
        Sink::<T>::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for dyn Sink<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for dyn Sink<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, __KzT: ::core::any::Any + ::core::clone::Clone>
    ::kompoz::runtime::kt::KtAs<__KzT> for dyn Sink<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Sink::<T>::__kz_object(self), || {
            Sink::<T>::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzSinkAs<__KzA0, __KzB0> {
    pub inner: ::std::rc::Rc<dyn Sink<__KzA0>>,
    pub __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(__KzB0) -> __KzA0>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzA0: ::core::clone::Clone + 'static, __KzB0: ::core::clone::Clone + 'static> Sink<__KzB0>
    for __KzSinkAs<__KzA0, __KzB0>
{
    #[allow(unused_variables)]
    fn put(&self, x: __KzB0) -> ::std::string::String {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        self.inner.put(__kz_f0(x))
    }
    #[allow(unused_variables)]
    fn put_all(&self, xs: ::kompoz::runtime::kt::ListView<__KzB0>) -> i32 {
        let __kz_f0 = ::core::clone::Clone::clone(&self.__kz_f0);
        self.inner.put_all(::core::convert::Into::into(::core::iter::Iterator::collect::<::std::vec::Vec<_>>(
            ::core::iter::Iterator::map(::kompoz::runtime::kt::KtIterable::kt_iter(&xs), |__kz_x| __kz_f0(__kz_x)),
        )))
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
pub struct __KzDogSource {
    label: ::kompoz::runtime::kt::KtVal<::std::string::String>,
    all: ::kompoz::runtime::kt::KtVal<::std::vec::Vec<Dog>>,
    maybe: ::kompoz::runtime::kt::KtVal<::core::option::Option<Dog>>,
    count: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct DogSource {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzDogSource>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn DogSource() -> DogSource {
    DogSource::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl DogSource {
    #[doc(hidden)]
    pub fn __kz_new() -> DogSource {
        ::kompoz::runtime::kt::kt_class_named::<DogSource>(
            ::core::option::Option::Some("DogSource"),
            ::core::option::Option::Some("DogSource"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<DogSource>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<DogSource>(), |__kz_o| {
                Named::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<DogSource>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<DogSource>().is_some_and(|__kz_a| Named::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = DogSource {
            __kz_this: ::std::rc::Rc::new(__KzDogSource {
                label: ::kompoz::runtime::kt::KtVal::new(),
                all: ::kompoz::runtime::kt::KtVal::new(),
                maybe: ::kompoz::runtime::kt::KtVal::new(),
                count: ::kompoz::runtime::kt::KtVar::new(),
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
        ::kompoz::runtime::named_args!(types(Dog()), {
            self.__kz_this.label.init(::std::string::String::from("dogs"));
            self.__kz_this.all.init(::kompoz::runtime::kt::list_of([Dog()]));
            self.__kz_this.maybe.init(::core::option::Option::None);
            self.__kz_this.count.set(0);
        })
    }
    pub fn label(&self) -> ::std::string::String {
        self.__kz_this.label.get()
    }
    pub fn all(&self) -> ::std::vec::Vec<Dog> {
        self.__kz_this.all.get()
    }
    pub fn maybe(&self) -> ::core::option::Option<Dog> {
        self.__kz_this.maybe.get()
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
impl DogSource {
    pub fn next(&self) -> Dog {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(Dog()), { Dog() })
    }
    pub fn each(&self, f: impl ::core::ops::Fn(Dog) + 'static) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&f,);
        ::kompoz::runtime::named_args!(types(Dog()), {
            f(Dog());
        })
    }
    pub async fn later(&self) -> Dog {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(Dog()), { Dog() })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for DogSource {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for DogSource {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for DogSource {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for DogSource {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for DogSource {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "DogSource",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for DogSource {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for DogSource {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Source<Dog> for DogSource {
    fn next(&self) -> Dog {
        DogSource::next(self)
    }
    fn all(&self) -> ::std::vec::Vec<Dog> {
        DogSource::all(self)
    }
    fn maybe(&self) -> ::core::option::Option<Dog> {
        DogSource::maybe(self)
    }
    fn count(&self) -> i32 {
        DogSource::count(self)
    }
    fn set_count(&self, value: i32) {
        DogSource::set_count(self, value)
    }
    fn each(&self, f: ::std::rc::Rc<dyn ::core::ops::Fn(Dog)>) {
        DogSource::each(self, move |__kz_a0| f(__kz_a0))
    }
    fn later(&self) -> ::kompoz::runtime::kt::KtFuture<'_, Dog> {
        ::std::boxed::Box::pin(DogSource::later(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Named for DogSource {
    fn label(&self) -> ::std::string::String {
        DogSource::label(self)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Named>>() {
            let o: ::std::rc::Rc<dyn Named> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<DogSource> for ::std::rc::Rc<dyn Source<Dog>> {
    fn eq(&self, other: &DogSource) -> bool {
        Named::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Source<Dog>>> for DogSource {
    fn eq(&self, other: &::std::rc::Rc<dyn Source<Dog>>) -> bool {
        Named::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Source<Dog>>> for DogSource {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Source<Dog>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<DogSource> for ::std::rc::Rc<dyn Named> {
    fn eq(&self, other: &DogSource) -> bool {
        Named::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn Named>> for DogSource {
    fn eq(&self, other: &::std::rc::Rc<dyn Named>) -> bool {
        Named::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Named>> for DogSource {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Named>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzCrate<T> {
    #[doc(hidden)]
    pub __kz_id: ::core::cell::Cell<*const ()>,
    item: ::kompoz::runtime::kt::KtVal<T>,
    note: ::kompoz::runtime::kt::KtVar<::std::string::String>,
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
pub fn Crate<T: ::core::clone::Clone + 'static>(
    item: T,
    note: impl ::core::convert::Into<::std::string::String>,
) -> Crate<T> {
    let note: ::std::string::String = ::core::convert::Into::into(note);
    Crate::__kz_new(item, note)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Crate<T> {
    #[doc(hidden)]
    pub fn __kz_new(item: T, note: ::std::string::String) -> Crate<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Crate"),
            ::core::option::Option::Some("Crate"),
        );
        let __kz_this = Crate {
            __kz_this: ::std::rc::Rc::new(__KzCrate {
                __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
                item: ::kompoz::runtime::kt::KtVal::new(),
                note: ::kompoz::runtime::kt::KtVar::new(),
            }),
        };
        __kz_this.__kz_init(item, note);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, item: T, note: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.item.init(::core::clone::Clone::clone(&item));
        self.__kz_this.note.set(::core::clone::Clone::clone(&note));
        ::kompoz::runtime::named_args!({})
    }
    pub fn item(&self) -> T {
        self.__kz_this.item.get()
    }
    pub fn note(&self) -> ::std::string::String {
        self.__kz_this.note.get()
    }
    pub fn set_note(&self, value: ::std::string::String) {
        self.__kz_this.note.set(value)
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
            item: ::kompoz::runtime::kt::KtVal::new(),
            note: ::kompoz::runtime::kt::KtVar::new(),
            __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
        };
        __kz_s.item = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_f0(__kz_o.__kz_this.item.get()))
        };
        __kz_s.note = {
            let (__kz_r, __kz_w) = (::core::clone::Clone::clone(&__kz_o), ::core::clone::Clone::clone(&__kz_o));
            let __kz_read = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move || {
                    let __kz_o = &__kz_r;
                    __kz_o.__kz_this.note.get()
                }
            };
            let __kz_write = {
                let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
                move |__kz_v| {
                    let __kz_o = &__kz_w;
                    __kz_o.__kz_this.note.set(__kz_v)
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
impl<T: ::core::clone::Clone + 'static> Crate<T> {
    pub fn get(&self) -> T {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ self.item() })
    }
    pub fn count(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ 1 })
    }
    pub fn items(&self) -> ::std::vec::Vec<T> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::list_of([self.item()]) })
    }
}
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
#[doc(hidden)]
pub struct __KzJudge<T> {
    #[doc(hidden)]
    pub __kz_id: ::core::cell::Cell<*const ()>,
    limit: ::kompoz::runtime::kt::KtVal<i32>,
    asked: ::kompoz::runtime::kt::KtVar<i32>,
    #[doc(hidden)]
    pub __kz_types: ::core::marker::PhantomData<fn() -> (T,)>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Judge<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzJudge<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Judge<T: ::core::clone::Clone + 'static>(limit: i32) -> Judge<T> {
    Judge::__kz_new(limit)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Judge<T> {
    #[doc(hidden)]
    pub fn __kz_new(limit: i32) -> Judge<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Judge"),
            ::core::option::Option::Some("Judge"),
        );
        let __kz_this = Judge {
            __kz_this: ::std::rc::Rc::new(__KzJudge {
                __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
                limit: ::kompoz::runtime::kt::KtVal::new(),
                asked: ::kompoz::runtime::kt::KtVar::new(),
                __kz_types: ::core::marker::PhantomData,
            }),
        };
        __kz_this.__kz_init(limit);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, limit: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.limit.init(limit);
        ::kompoz::runtime::named_args!({
            self.__kz_this.asked.set(0);
        })
    }
    pub fn limit(&self) -> i32 {
        self.__kz_this.limit.get()
    }
    pub fn asked(&self) -> i32 {
        self.__kz_this.asked.get()
    }
    pub fn set_asked(&self, value: i32) {
        self.__kz_this.asked.set(value)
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
        __kz_f0: ::std::rc::Rc<dyn ::core::ops::Fn(__KzB0) -> T>,
    ) -> Judge<__KzB0> {
        let __kz_o = ::core::clone::Clone::clone(self);
        #[allow(unused_mut)]
        let mut __kz_s = __KzJudge {
            limit: ::kompoz::runtime::kt::KtVal::new(),
            asked: ::kompoz::runtime::kt::KtVar::new(),
            __kz_types: ::core::marker::PhantomData,
            __kz_id: ::core::cell::Cell::new(::core::ptr::null()),
        };
        __kz_s.limit = {
            let __kz_o = ::core::clone::Clone::clone(&__kz_o);
            let __kz_f0 = ::core::clone::Clone::clone(&__kz_f0);
            ::kompoz::runtime::kt::KtVal::view(move || __kz_o.__kz_this.limit.get())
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
        __kz_s.__kz_id = ::core::cell::Cell::new(__kz_o.__kz_id());
        Judge { __kz_this: ::core::convert::Into::into(::std::rc::Rc::new(__kz_s)) }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> Judge<T> {
    pub fn accepts(&self, x: T) -> bool {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.set_asked(self.asked() + 1);
            return self.asked() > self.limit();
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for Judge<T> {
    fn eq(&self, other: &Self) -> bool {
        self.__kz_id() == other.__kz_id()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for Judge<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for Judge<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(self.__kz_id(), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for Judge<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(self.__kz_id())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for Judge<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Judge",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for Judge<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for Judge<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn uses(k: DogSource) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Dog(), Crate(rr), Judge(r)), {
        let wide: ::std::rc::Rc<dyn Source<::std::rc::Rc<dyn AnimalOpen>>> = {
            let __kz_adapted: ::std::rc::Rc<dyn Source<::std::rc::Rc<dyn AnimalOpen>>> =
                ::std::rc::Rc::new(__KzSourceAs {
                    inner: {
                        let __kz_shared1: ::std::rc::Rc<dyn Source<Dog>> = ::std::rc::Rc::new(k.clone());
                        __kz_shared1
                    },
                    __kz_f0: ::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                        {
                            let __kz_shared2: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                            __kz_shared2
                        }
                    }),
                });
            __kz_adapted
        };
        let c: Crate<::std::rc::Rc<dyn AnimalOpen>> = {
            let __kz_adapted: Crate<::std::rc::Rc<dyn AnimalOpen>> =
                (Crate(Dog(), "a")).__kz_as(::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                    {
                        let __kz_shared3: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                        __kz_shared3
                    }
                }));
            __kz_adapted
        };
        let j: Judge<Dog> = {
            let __kz_adapted: Judge<Dog> = ({
                let __kz_made: Judge<::std::rc::Rc<dyn AnimalOpen>> = Judge(1);
                __kz_made
            })
            .__kz_as(::std::rc::Rc::new(|__kz_x: Dog| -> ::std::rc::Rc<dyn AnimalOpen> {
                {
                    let __kz_shared4: ::std::rc::Rc<dyn AnimalOpen> = ::std::rc::Rc::new(__kz_x);
                    __kz_shared4
                }
            }));
            __kz_adapted
        };
        let m = ::kompoz::runtime::kt::mutable_map_of([::kompoz::runtime::kt::to(::std::string::String::from("a"), 1)]);
        for e in (m).entry_list() {
            e.set_value(e.value() + 1);
        }
        return ::kompoz::runtime::kt::template!(
            wide.next().name(),
            c.get().name(),
            j.accepts(Dog()),
            (wide == k),
            (c == c),
            m
        );
    })
}
