::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn gcd(a: i32, b: i32) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let mut a: i32 = a;
        let mut b: i32 = b;
        '__kz_tailrec: while true {
            if b == 0 {
                return a;
            } else {
                let __kz_tr0: i32 = b;
                let __kz_tr1: i32 = a % b;
                a = __kz_tr0;
                b = __kz_tr1;
                continue '__kz_tailrec;
            }
        }
        ::kompoz::runtime::kt::throw(::kompoz::runtime::kt::exception(
            "IllegalStateException",
            ::core::option::Option::None,
            ::core::option::Option::None,
        ));
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: named (pub trait NullableStringOrDashExt)]
impl ::core::option::Option<::std::string::String> {
    fn or_dash(self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let this = self;
        ::kompoz::runtime::named_args!({
            if let ::core::option::Option::Some(this) = this.clone() {
                this.clone()
            } else {
                ::std::string::String::from("-")
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: named (pub trait FunctionTwiceExt)]
impl<__KzF: ?::core::marker::Sized + ::core::ops::Fn() -> i32> __KzF {
    fn twice(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ (self)() + (self)() })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct MeterBase {
    stride: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MeterBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        MeterBase { stride: ::kompoz::runtime::kt::KtVar::new() }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait MeterOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_meter(&self) -> &MeterBase;
    fn stride(&self) -> i32 {
        self.__kz_meter().stride.get()
    }
    fn set_stride(&self, value: i32) {
        self.__kz_meter().stride.set(value)
    }
    #[doc(hidden)]
    fn __kz_meter_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_meter().stride.set(2);
        })
    }
    fn __kz_meter_open_walk(&self, n: i32) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ n + self.stride() })
    }
    fn walk(&self, n: i32) -> i32 {
        self.__kz_meter_open_walk(n)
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
impl ::core::cmp::PartialEq for dyn MeterOpen {
    fn eq(&self, other: &Self) -> bool {
        MeterOpen::__kz_eq(self, MeterOpen::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn MeterOpen {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn MeterOpen {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(MeterOpen::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn MeterOpen {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        MeterOpen::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn MeterOpen {
    fn kt_hash_code(&self) -> i32 {
        MeterOpen::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn MeterOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn MeterOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn MeterOpen {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(MeterOpen::__kz_object(self), || {
            MeterOpen::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzMeter {
    #[doc(hidden)]
    pub __kz_super: MeterBase,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Meter {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMeter>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Meter() -> Meter {
    Meter::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Meter {
    #[doc(hidden)]
    pub fn __kz_new() -> Meter {
        ::kompoz::runtime::kt::kt_class_named::<Meter>(
            ::core::option::Option::Some("Meter"),
            ::core::option::Option::Some("Meter"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Meter>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Meter>(), |__kz_o| {
                MeterOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Meter>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Meter>().is_some_and(|__kz_a| MeterOpen::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Meter { __kz_this: ::std::rc::Rc::new(__KzMeter { __kz_super: MeterBase::__kz_empty() }) };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        MeterOpen::__kz_meter_init(self);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Meter {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Meter {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Meter {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Meter {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Meter {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Meter {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Meter",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Meter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Meter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MeterOpen for Meter {
    fn __kz_meter(&self) -> &MeterBase {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn MeterOpen>>() {
            let o: ::std::rc::Rc<dyn MeterOpen> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Meter> for ::std::rc::Rc<dyn MeterOpen> {
    fn eq(&self, other: &Meter) -> bool {
        MeterOpen::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn MeterOpen>> for Meter {
    fn eq(&self, other: &::std::rc::Rc<dyn MeterOpen>) -> bool {
        MeterOpen::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn MeterOpen>> for Meter {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn MeterOpen>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn peek(m: ::std::rc::Rc<dyn MeterOpen>) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ m.stride() })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn platform_name_0() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ ::std::string::String::from("kompoz") })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Formatter: ::kompoz::runtime::kt::KtObject {
    fn doubled(&self, __kz_ext: &i32) -> i32;
    fn __kz_formatter_formatted(&self, __kz_ext: &i32) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::template!(__kz_ext, "/", self.doubled(&__kz_ext)) })
    }
    fn formatted(&self, __kz_ext: &i32) -> ::std::string::String {
        self.__kz_formatter_formatted(__kz_ext)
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
impl ::core::cmp::PartialEq for dyn Formatter {
    fn eq(&self, other: &Self) -> bool {
        Formatter::__kz_eq(self, Formatter::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Formatter {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Formatter {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Formatter::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Formatter {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Formatter::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Formatter {
    fn kt_hash_code(&self) -> i32 {
        Formatter::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Formatter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Formatter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Formatter {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Formatter::__kz_object(self), || {
            Formatter::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Screen: ::kompoz::runtime::kt::KtObject {
    fn title(&self) -> ::std::string::String;
    #[doc(hidden)]
    #[track_caller]
    fn __kz_screen_Header(&self) {
        let __kz_receiver = self.__kz_shared_screen();
        ::kompoz::runtime::kompozable_block!({ __kz_member_Screen_Header(__kz_receiver,) })
    }
    #[track_caller]
    fn Header(&self) {
        self.__kz_screen_Header()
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
    fn __kz_shared_screen(&self) -> ::std::rc::Rc<dyn Screen>;
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for dyn Screen {
    fn eq(&self, other: &Self) -> bool {
        Screen::__kz_eq(self, Screen::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn Screen {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn Screen {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Screen::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn Screen {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Screen::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn Screen {
    fn kt_hash_code(&self) -> i32 {
        Screen::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn Screen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn Screen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn Screen {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Screen::__kz_object(self), || {
            Screen::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(inline)]
#[doc(hidden)]
pub fn __kz_member_Screen_Header(__kz_this: ::std::rc::Rc<dyn Screen>) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Text(__kz_this.title());
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct ShapeBase {
    tag: ::kompoz::runtime::kt::KtVal<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        ShapeBase { tag: ::kompoz::runtime::kt::KtVal::new() }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait ShapeOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_shape(&self) -> &ShapeBase;
    fn tag(&self) -> ::std::string::String {
        self.__kz_shape().tag.get()
    }
    #[doc(hidden)]
    fn __kz_shape_init(&self, tag: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_shape().tag.init(::core::clone::Clone::clone(&tag));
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
pub fn Shape(tag: impl ::core::convert::Into<::std::string::String>) -> Shape {
    let tag: ::std::string::String = ::core::convert::Into::into(tag);
    Shape::__kz_new(tag)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shape {
    #[doc(hidden)]
    pub fn __kz_new(tag: ::std::string::String) -> Shape {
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
        __kz_this.__kz_init(tag);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, tag: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ShapeOpen::__kz_shape_init(self, ::std::string::String::from(tag.clone()));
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
pub struct __KzCircle {
    #[doc(hidden)]
    pub __kz_super: ShapeBase,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Circle {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzCircle>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Circle {
    #[doc(hidden)]
    pub fn __kz_new() -> Circle {
        ::kompoz::runtime::kt::kt_class_named::<Circle>(
            ::core::option::Option::Some("Circle"),
            ::core::option::Option::Some("Circle"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Circle>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Circle>(), |__kz_o| {
                ShapeOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Circle>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Circle>().is_some_and(|__kz_a| ShapeOpen::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Circle { __kz_this: ::std::rc::Rc::new(__KzCircle { __kz_super: ShapeBase::__kz_empty() }) };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    pub fn __kz_new_with(made: impl ::core::ops::FnOnce(&Circle)) -> Circle {
        ::kompoz::runtime::kt::kt_class_named::<Circle>(
            ::core::option::Option::Some("Circle"),
            ::core::option::Option::Some("Circle"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Circle>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Circle>(), |__kz_o| {
                ShapeOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Circle>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Circle>().is_some_and(|__kz_a| ShapeOpen::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Circle { __kz_this: ::std::rc::Rc::new(__KzCircle { __kz_super: ShapeBase::__kz_empty() }) };
        made(&__kz_this);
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
impl Circle {
    #[doc(hidden)]
    pub fn __kz_ctor0(n: i32) -> Circle {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let __kz_this: Circle = ::kompoz::runtime::named_args!(
            types(Circle()),
            Circle::__kz_new_with(|__kz_o: &Circle| __kz_o.__kz_super0(::core::clone::Clone::clone(&n)))
        );
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_super0(&self, n: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            ShapeOpen::__kz_shape_init(self, ::std::string::String::from(::kompoz::runtime::kt::template!("n", n)));
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Circle {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Circle {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Circle {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Circle {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Circle {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Circle",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Circle {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Circle {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeOpen for Circle {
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
impl ::core::cmp::PartialEq<Circle> for ::std::rc::Rc<dyn ShapeOpen> {
    fn eq(&self, other: &Circle) -> bool {
        ShapeOpen::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn ShapeOpen>> for Circle {
    fn eq(&self, other: &::std::rc::Rc<dyn ShapeOpen>) -> bool {
        ShapeOpen::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn ShapeOpen>> for Circle {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn ShapeOpen>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct OutcomeBase {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl OutcomeBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        OutcomeBase {}
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait OutcomeOpen<T>: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_outcome(&self) -> &OutcomeBase;
    #[doc(hidden)]
    fn __kz_outcome_init(&self)
    where
        T: ::core::clone::Clone + 'static,
    {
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn OutcomeOpen<T> {
    fn eq(&self, other: &Self) -> bool {
        OutcomeOpen::<T>::__kz_eq(self, OutcomeOpen::<T>::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn OutcomeOpen<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn OutcomeOpen<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(OutcomeOpen::<T>::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn OutcomeOpen<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        OutcomeOpen::<T>::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn OutcomeOpen<T> {
    fn kt_hash_code(&self) -> i32 {
        OutcomeOpen::<T>::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for dyn OutcomeOpen<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for dyn OutcomeOpen<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static, __KzT: ::core::any::Any + ::core::clone::Clone>
    ::kompoz::runtime::kt::KtAs<__KzT> for dyn OutcomeOpen<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(OutcomeOpen::<T>::__kz_object(self), || {
            OutcomeOpen::<T>::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub enum Outcome<T> {
    Many(::std::rc::Rc<dyn OutcomeOpen<T>>),
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for Outcome<T> {
    fn eq(&self, other: &Self) -> bool {
        #[allow(unreachable_patterns)]
        match (self, other) {
            (Outcome::Many(a), Outcome::Many(b)) => a == b,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>
    ::core::convert::From<OutcomeMany<T>> for Outcome<::std::vec::Vec<T>>
{
    fn from(value: OutcomeMany<T>) -> Outcome<::std::vec::Vec<T>> {
        Outcome::Many(::std::rc::Rc::new(value))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>
    ::kompoz::runtime::kt::KtAs<OutcomeMany<T>> for Outcome<::std::vec::Vec<T>>
{
    fn kt_as_safe(&self) -> ::core::option::Option<OutcomeMany<T>> {
        match self {
            Outcome::Many(v) => ::kompoz::runtime::kt::KtObject::as_any(&**v).downcast_ref::<OutcomeMany<T>>().cloned(),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>
    ::core::cmp::PartialEq<OutcomeMany<T>> for Outcome<::std::vec::Vec<T>>
{
    fn eq(&self, other: &OutcomeMany<T>) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Outcome::Many(v) => ::kompoz::runtime::kt::KtObject::as_any(&**v)
                .downcast_ref::<OutcomeMany<T>>()
                .is_some_and(|c| c == other),
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>
    ::core::cmp::PartialEq<Outcome<::std::vec::Vec<T>>> for OutcomeMany<T>
{
    fn eq(&self, other: &Outcome<::std::vec::Vec<T>>) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for Outcome<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        match *self {
            Outcome::Many(v) => ::kompoz::runtime::kt::KtToString::kt_write(&**v, __kz_out),
            _ => {}
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for Outcome<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for Outcome<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> OutcomeOpen<T> for Outcome<T> {
    fn __kz_outcome(&self) -> &OutcomeBase {
        match *self {
            Outcome::Many(v) => OutcomeOpen::<T>::__kz_outcome(&**v),
        }
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        other.downcast_ref::<Self>().is_some_and(|o| o == self)
            || match *self {
                Outcome::Many(v) => OutcomeOpen::<T>::__kz_eq(&**v, other),
            }
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        ::kompoz::runtime::kt::KtToString::kt_write(self, __kz_out)
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = &to;
        match *self {
            Outcome::Many(v) => OutcomeOpen::<T>::__kz_cast(&**v, to),
        }
    }
    fn __kz_hash_code(&self) -> i32 {
        match *self {
            Outcome::Many(v) => OutcomeOpen::<T>::__kz_hash_code(&**v),
        }
    }
    fn __kz_outcome_init(&self) {}
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct OutcomeMany<T> {
    pub items: ::std::vec::Vec<T>,
    #[doc(hidden)]
    pub __kz_super: ::std::rc::Rc<OutcomeBase>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq> OutcomeMany<T> {
    #[doc(hidden)]
    pub fn __kz_out<
        __KzU0: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq,
    >(
        self,
        __kz_f0: &dyn ::core::ops::Fn(T) -> __KzU0,
    ) -> OutcomeMany<__KzU0> {
        OutcomeMany {
            items: ::core::iter::Iterator::collect::<::std::vec::Vec<_>>(::core::iter::Iterator::map(
                ::core::iter::IntoIterator::into_iter(self.items),
                |__kz_x| (__kz_f0)(__kz_x),
            )),
            __kz_super: self.__kz_super,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn OutcomeMany<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>(
    items: ::std::vec::Vec<T>,
) -> OutcomeMany<T> {
    OutcomeMany::__kz_new(items)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq> OutcomeMany<T> {
    #[doc(hidden)]
    pub fn __kz_new(items: ::std::vec::Vec<T>) -> OutcomeMany<T> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Many"),
            ::core::option::Option::Some("Outcome.Many"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Self>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Self>(), |__kz_o| {
                OutcomeOpen::<::std::vec::Vec<T>>::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::named_args!(types(OutcomeMany(r)), {
            let __kz_v = OutcomeMany {
                items: ::core::clone::Clone::clone(&items),
                __kz_super: ::std::rc::Rc::new(OutcomeBase::__kz_empty()),
            };
            OutcomeOpen::<::std::vec::Vec<T>>::__kz_outcome_init(&__kz_v);
            __kz_v
        })
    }
    pub fn items(&self) -> ::std::vec::Vec<T> {
        ::core::clone::Clone::clone(&self.items)
    }
    pub fn component1(&self) -> ::std::vec::Vec<T> {
        self.items()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq> OutcomeMany<T> {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . items))] items: ::std::vec::Vec<T>,
    ) -> OutcomeMany<T> {
        OutcomeMany::__kz_new(items)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>
    ::core::cmp::PartialEq for OutcomeMany<T>
{
    fn eq(&self, other: &Self) -> bool {
        true && self.items == other.items
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq> ::core::hash::Hash
    for OutcomeMany<T>
where
    T: ::core::hash::Hash,
{
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.items, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq> ::core::cmp::Eq
    for OutcomeMany<T>
where
    T: ::core::cmp::Eq,
{
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>
    ::kompoz::runtime::kt::KtHashCode for OutcomeMany<T>
{
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::KtHashCode::kt_hash_code(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>
    ::kompoz::runtime::kt::KtToString for OutcomeMany<T>
{
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Many(");
        __kz_out.push_str("items=");
        (&::kompoz::runtime::kt::KtProbe(&self.items)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>
    ::core::fmt::Display for OutcomeMany<T>
{
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq> ::core::fmt::Debug
    for OutcomeMany<T>
{
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString + ::core::cmp::PartialEq>
    OutcomeOpen<::std::vec::Vec<T>> for OutcomeMany<T>
{
    fn __kz_outcome(&self) -> &OutcomeBase {
        &*self.__kz_super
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
        if to == ::core::any::TypeId::of::<Outcome<::std::vec::Vec<T>>>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(
                <Outcome<::std::vec::Vec<T>> as ::core::convert::From<Self>>::from(::core::clone::Clone::clone(self)),
            ));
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
pub fn entries(e: (::std::string::String, i32)) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtMapEntry::value(&e) })
}
// error 17:24: `stride` is protected in `Meter`: seen in its class and its subclasses only (Kotlin's rule)
// error 52:5: a destructuring declaration is a local one only, not a member (Kotlin's rule)
// error 53:5: `const` isn't allowed on a member function (Kotlin's rule)
// error 57:5: a class with a primary constructor is made by it: delegate to `this(…)` (Kotlin's rule)
// error 60:1: `open` isn't allowed on a top-level function (Kotlin's rule)
