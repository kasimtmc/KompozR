::kompoz::__kompoz_feature_material3!("BottomAppBarState");
::kompoz::__kompoz_feature_material3!("TooltipState");
::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Greeter: ::kompoz::runtime::kt::KtObject {
    fn greet(&self) -> ::std::string::String;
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
#[::kompoz::runtime::named(dyn)]
pub fn Greeter(
    #[default(::std::string::String::from("Bo"))] name: ::std::string::String,
    #[default(::std::string::String::from("!"))] punct: ::std::string::String,
) -> ::std::rc::Rc<dyn Greeter> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(dyn Greeter(dd)), {
        {
            #[allow(non_camel_case_types)]
            struct __KzObject<F0> {
                m0: F0,
            }
            impl<F0: ::core::ops::Fn() -> ::std::string::String + 'static> Greeter for __KzObject<F0> {
                fn greet(&self) -> ::std::string::String {
                    (self.m0)()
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
            let __kz_object1: ::std::rc::Rc<dyn Greeter> = ::std::rc::Rc::new(__KzObject {
                m0: {
                    let name = ::core::clone::Clone::clone(&name);
                    let punct = ::core::clone::Clone::clone(&punct);
                    move || -> ::std::string::String {
                        #[allow(unused_imports)]
                        use ::kompoz::runtime::kt::ext::*;
                        let _ = ();
                        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::template!("Hi ", name, punct) })
                    }
                },
            });
            __kz_object1
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Repeated<T>: ::kompoz::runtime::kt::KtObject {
    fn all(&self) -> ::std::vec::Vec<T>;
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn Repeated<T> {
    fn eq(&self, other: &Self) -> bool {
        Repeated::<T>::__kz_eq(self, Repeated::<T>::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn Repeated<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn Repeated<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Repeated::<T>::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn Repeated<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Repeated::<T>::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn Repeated<T> {
    fn kt_hash_code(&self) -> i32 {
        Repeated::<T>::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for dyn Repeated<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for dyn Repeated<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, __KzT: ::core::any::Any + ::core::clone::Clone>
    ::kompoz::runtime::kt::KtAs<__KzT> for dyn Repeated<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Repeated::<T>::__kz_object(self), || {
            Repeated::<T>::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzTimes<T> {
    value: ::kompoz::runtime::kt::KtVal<T>,
    times: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Times<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzTimes<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Times<T: ::core::clone::Clone + 'static>(value: T, times: i32) -> Times<T> {
    Times::__kz_new(value, times)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Times<T> {
    #[doc(hidden)]
    pub fn __kz_new(value: T, times: i32) -> Times<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Times"),
            ::core::option::Option::Some("Times"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Self>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Self>(), |__kz_o| {
                Repeated::<T>::__kz_cast(__kz_o, __kz_to)
            })
        });
        let __kz_this = Times {
            __kz_this: ::std::rc::Rc::new(__KzTimes {
                value: ::kompoz::runtime::kt::KtVal::new(),
                times: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(value, times);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, value: T, times: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.value.init(::core::clone::Clone::clone(&value));
        self.__kz_this.times.init(times);
        ::kompoz::runtime::named_args!({})
    }
    pub fn value(&self) -> T {
        self.__kz_this.value.get()
    }
    pub fn times(&self) -> i32 {
        self.__kz_this.times.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> Times<T> {
    pub fn all(&self) -> ::std::vec::Vec<T> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::KtList::map(&(::kompoz::runtime::kt::range_to(1, self.times())), |_| self.value())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for Times<T> {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for Times<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for Times<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for Times<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for Times<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Times",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for Times<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for Times<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Repeated<T> for Times<T> {
    fn all(&self) -> ::std::vec::Vec<T> {
        Times::all(self)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Repeated<T>>>() {
            let o: ::std::rc::Rc<dyn Repeated<T>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq<Times<T>> for ::std::rc::Rc<dyn Repeated<T>> {
    fn eq(&self, other: &Times<T>) -> bool {
        Repeated::<T>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq<::std::rc::Rc<dyn Repeated<T>>> for Times<T> {
    fn eq(&self, other: &::std::rc::Rc<dyn Repeated<T>>) -> bool {
        Repeated::<T>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Repeated<T>>> for Times<T> {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Repeated<T>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::named(dyn)]
pub fn Repeated<T: ::core::clone::Clone + 'static>(
    value: T,
    #[default(1)] times: i32,
) -> ::std::rc::Rc<dyn Repeated<T>> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    :: kompoz :: runtime :: named_args ! (types (Times (rr) , dyn Repeated < _ > (rd)) , { { let __kz_shared2 : :: std :: rc :: Rc < dyn Repeated < T > > = :: std :: rc :: Rc :: new (Times (value . clone () , times)) ; __kz_shared2 } })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::named]
pub fn Tag(
    text: impl ::core::convert::Into<::std::string::String>,
    #[default(::std::string::String::from("#"))] prefix: ::std::string::String,
) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let text: ::std::string::String = ::core::convert::Into::into(text);
    ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::template!(prefix, text) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn made() -> ::std::vec::Vec<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    :: kompoz :: runtime :: named_args ! (types (dyn Greeter (dd) , dyn Repeated < _ > (rd) , Tag (rd)) , { :: kompoz :: runtime :: kt :: list_of ([Greeter () . greet () , Greeter (punct = :: std :: string :: String :: from ("?")) . greet () , :: kompoz :: runtime :: kt :: KtList :: join_to_string (& Repeated (:: std :: string :: String :: from ("x") , times = 2) . all () , "" , "" , "" , - 1 , "..." , :: core :: option :: Option :: None) , Tag ("a") , Tag ("b" , prefix = :: std :: string :: String :: from ("@"))]) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: kompozable (types (dyn Greeter (dd) , Tag (rd)))]
pub fn Factories() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let greeter = remember(|| Greeter(name = ::std::string::String::from("Kompoz")));
    let bar = remember(|| BottomAppBarState(initial_content_offset = 2_f32));
    let tooltip = remember(|| TooltipState());
    Text(::kompoz::runtime::kt::template!(
        greeter.greet(),
        " ",
        bar.content_offset(),
        " ",
        tooltip.is_persistent(),
        " ",
        Tag("c", prefix = ::std::string::String::from("%"))
    ));
}
