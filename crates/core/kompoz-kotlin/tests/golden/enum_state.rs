#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
    :: core :: cmp :: PartialOrd,
    :: core :: cmp :: Ord,
    :: core :: fmt :: Debug,
    :: kompoz :: __KotlinSerializable,
)]
#[serial_name("Light")]
#[allow(non_camel_case_types)]
pub enum Light {
    RED,
    BLUE,
    GREEN,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Light {
    #[doc = r" The entry's name (Kotlin's `name`)."]
    pub fn name(self) -> ::std::string::String {
        let _ = Self::__kz_states();
        ::std::string::String::from(match self {
            Light::RED => "RED",
            Light::BLUE => "BLUE",
            Light::GREEN => "GREEN",
        })
    }
    #[doc = r" Its place among the entries (Kotlin's `ordinal`)."]
    pub fn ordinal(self) -> i32 {
        let _ = Self::__kz_states();
        self as i32
    }
    #[doc = r" The entries in order (Kotlin's `entries`)."]
    pub fn entries() -> ::std::vec::Vec<Light> {
        let _ = Self::__kz_states();
        ::std::vec![Light::RED, Light::BLUE, Light::GREEN]
    }
    #[doc = r" The entries in order (Kotlin's `values()`)."]
    pub fn values() -> ::std::vec::Vec<Light> {
        let _ = Self::__kz_states();
        ::std::vec![Light::RED, Light::BLUE, Light::GREEN]
    }
    #[doc = r" The entry of a name (Kotlin's `valueOf`: an IllegalArgumentException for another name)."]
    #[track_caller]
    pub fn value_of(value: impl ::core::convert::Into<::std::string::String>) -> Light {
        let _ = Self::__kz_states();
        let value: ::std::string::String = value.into();
        match value.as_str() {
            "RED" => Light::RED,
            "BLUE" => Light::BLUE,
            "GREEN" => Light::GREEN,
            _ => ::kompoz::runtime::kt::panic_kt(
                "IllegalArgumentException",
                &::std::format!("{}{}", "No enum constant Light.", value),
            ),
        }
    }
    pub fn label(&self) -> ::std::string::String {
        self.__kz_state().label.get()
    }
    pub fn count(&self) -> i32 {
        self.__kz_state().count.get()
    }
    pub fn set_count(&self, value: i32) {
        self.__kz_state().count.set(value)
    }
    pub fn upper(&self) -> ::std::string::String {
        self.__kz_state().upper.get()
    }
    pub fn seen(&self) -> bool {
        self.__kz_state().seen.get()
    }
    pub fn set_seen(&self, value: bool) {
        self.__kz_state().seen.set(value)
    }
    pub fn __kz_green_bonus(&self) -> i32 {
        self.__kz_state().__kz_green_bonus.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Light {
    pub fn describe(self) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            #[allow(unreachable_patterns)]
            match self {
                Light::GREEN => {
                    #[allow(unused_imports)]
                    use ::kompoz::runtime::kt::ext::*;
                    ::kompoz::runtime::named_args!({
                        ::kompoz::runtime::kt::template!(self.label(), "+", self.clone().__kz_green_extra())
                    })
                }
                _ => {
                    #[allow(unused_imports)]
                    use ::kompoz::runtime::kt::ext::*;
                    ::kompoz::runtime::named_args!({
                        ::kompoz::runtime::kt::template!(self.label(), "/", self.count(), "/", self.upper())
                    })
                }
            }
        })
    }
    pub fn bump(self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.set_count(::kompoz::runtime::kt::KtInc::inc(self.count()));
            self.set_seen(true);
        })
    }
    pub fn __kz_green_extra(self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ self.__kz_green_bonus() + self.count() })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Light {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Light {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&self.name());
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Light {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&self.name())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Light {
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        ::kompoz::runtime::SavedValue::String(self.name())
    }
    fn restore(saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let name = saved.as_str()?;
        Self::entries().into_iter().find(|e| e.name() == name)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzLight {
    label: ::kompoz::runtime::kt::KtVal<::std::string::String>,
    count: ::kompoz::runtime::kt::KtVar<i32>,
    upper: ::kompoz::runtime::kt::KtVal<::std::string::String>,
    seen: ::kompoz::runtime::kt::KtVar<bool>,
    __kz_green_bonus: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Light {
    #[doc(hidden)]
    #[allow(unused_variables, clippy::too_many_arguments)]
    fn __kz_init(self, label: ::std::string::String, count: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_state().label.init(::core::clone::Clone::clone(&label));
            self.__kz_state().count.set(count);
            self.__kz_state().upper.init(::kompoz::runtime::kt::KtStr::uppercase(&label));
            self.__kz_state().seen.set(false);
            {
                {
                    let __kz_o1 = &self;
                    __kz_o1.set_count(__kz_o1.count() + 1);
                }
            }
        })
    }
    #[doc(hidden)]
    #[allow(unused_variables, clippy::too_many_arguments)]
    fn __kz_ctor3(self, code: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        {
            let __kz_arg0: ::std::string::String =
                ::std::string::String::from(::kompoz::runtime::kt::template!("kod", code));
            #[allow(unused_variables)]
            let label: ::std::string::String = __kz_arg0;
            #[allow(unused_variables)]
            let count: i32 = 0;
            self.__kz_init(label, count);
        }
        ::kompoz::runtime::named_args!({})
    }
    #[doc(hidden)]
    fn __kz_entry0(self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                let __kz_arg0: ::std::string::String =
                    ::std::string::String::from(::std::string::String::from("kırmızı"));
                #[allow(unused_variables)]
                let label: ::std::string::String = __kz_arg0;
                #[allow(unused_variables)]
                let count: i32 = 0;
                self.__kz_init(label, count);
            }
        })
    }
    #[doc(hidden)]
    fn __kz_entry1(self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                let __kz_arg0: i32 = 3;
                #[allow(unused_variables)]
                let code: i32 = __kz_arg0;
                self.__kz_ctor3(code);
            }
        })
    }
    #[doc(hidden)]
    fn __kz_entry2(self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                let __kz_arg0: ::std::string::String =
                    ::std::string::String::from(::std::string::String::from("yeşil"));
                let __kz_arg1: i32 = 2;
                #[allow(unused_variables)]
                let label: ::std::string::String = __kz_arg0;
                #[allow(unused_variables)]
                let count: i32 = __kz_arg1;
                self.__kz_init(label, count);
            }
            self.__kz_state().__kz_green_bonus.init(10);
            {
                self.set_count(self.count() + self.__kz_green_bonus());
            }
        })
    }
    #[doc = r" (The entries' state, made at the enum's first use: each entry's in order.)"]
    #[doc(hidden)]
    fn __kz_states() -> &'static [__KzLight; 3usize] {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATES : :: kompoz :: runtime :: kt :: KtSingleton < [__KzLight ; 3usize] > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATES.with(|s| {
            s.get(
                || {
                    [
                        __KzLight {
                            label: ::kompoz::runtime::kt::KtVal::new(),
                            count: ::kompoz::runtime::kt::KtVar::new(),
                            upper: ::kompoz::runtime::kt::KtVal::new(),
                            seen: ::kompoz::runtime::kt::KtVar::new(),
                            __kz_green_bonus: ::kompoz::runtime::kt::KtVal::new(),
                        },
                        __KzLight {
                            label: ::kompoz::runtime::kt::KtVal::new(),
                            count: ::kompoz::runtime::kt::KtVar::new(),
                            upper: ::kompoz::runtime::kt::KtVal::new(),
                            seen: ::kompoz::runtime::kt::KtVar::new(),
                            __kz_green_bonus: ::kompoz::runtime::kt::KtVal::new(),
                        },
                        __KzLight {
                            label: ::kompoz::runtime::kt::KtVal::new(),
                            count: ::kompoz::runtime::kt::KtVar::new(),
                            upper: ::kompoz::runtime::kt::KtVal::new(),
                            seen: ::kompoz::runtime::kt::KtVar::new(),
                            __kz_green_bonus: ::kompoz::runtime::kt::KtVal::new(),
                        },
                    ]
                },
                |_| {
                    Light::RED.__kz_entry0();
                    Light::BLUE.__kz_entry1();
                    Light::GREEN.__kz_entry2();
                },
            )
        })
    }
    #[doc(hidden)]
    fn __kz_state(self) -> &'static __KzLight {
        &Self::__kz_states()[self as usize]
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
    :: core :: cmp :: PartialOrd,
    :: core :: cmp :: Ord,
    :: core :: fmt :: Debug,
    :: kompoz :: __KotlinSerializable,
)]
#[serial_name("Speed")]
#[allow(non_camel_case_types)]
pub enum Speed {
    SLOW,
    FAST,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Speed {
    #[doc = r" The entry's name (Kotlin's `name`)."]
    pub fn name(self) -> ::std::string::String {
        let _ = Self::__kz_states();
        ::std::string::String::from(match self {
            Speed::SLOW => "SLOW",
            Speed::FAST => "FAST",
        })
    }
    #[doc = r" Its place among the entries (Kotlin's `ordinal`)."]
    pub fn ordinal(self) -> i32 {
        let _ = Self::__kz_states();
        self as i32
    }
    #[doc = r" The entries in order (Kotlin's `entries`)."]
    pub fn entries() -> ::std::vec::Vec<Speed> {
        let _ = Self::__kz_states();
        ::std::vec![Speed::SLOW, Speed::FAST]
    }
    #[doc = r" The entries in order (Kotlin's `values()`)."]
    pub fn values() -> ::std::vec::Vec<Speed> {
        let _ = Self::__kz_states();
        ::std::vec![Speed::SLOW, Speed::FAST]
    }
    #[doc = r" The entry of a name (Kotlin's `valueOf`: an IllegalArgumentException for another name)."]
    #[track_caller]
    pub fn value_of(value: impl ::core::convert::Into<::std::string::String>) -> Speed {
        let _ = Self::__kz_states();
        let value: ::std::string::String = value.into();
        match value.as_str() {
            "SLOW" => Speed::SLOW,
            "FAST" => Speed::FAST,
            _ => ::kompoz::runtime::kt::panic_kt(
                "IllegalArgumentException",
                &::std::format!("{}{}", "No enum constant Speed.", value),
            ),
        }
    }
    pub fn kmh(&self) -> i32 {
        self.__kz_state().kmh.get()
    }
    pub fn __kz_super_limit(&self) -> i32 {
        self.__kz_state().__kz_super_limit.get()
    }
    pub fn __kz_fast_limit(&self) -> i32 {
        self.__kz_state().__kz_fast_limit.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Speed {
    pub fn limit(self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            #[allow(unreachable_patterns)]
            match self {
                Speed::FAST => {
                    #[allow(unused_imports)]
                    use ::kompoz::runtime::kt::ext::*;
                    ::kompoz::runtime::named_args!({ self.__kz_fast_limit() })
                }
                _ => {
                    #[allow(unused_imports)]
                    use ::kompoz::runtime::kt::ext::*;
                    ::kompoz::runtime::named_args!({ self.__kz_super_limit() })
                }
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Speed {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Speed {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&self.name());
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Speed {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&self.name())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Speed {
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        ::kompoz::runtime::SavedValue::String(self.name())
    }
    fn restore(saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let name = saved.as_str()?;
        Self::entries().into_iter().find(|e| e.name() == name)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzSpeed {
    kmh: ::kompoz::runtime::kt::KtVal<i32>,
    __kz_super_limit: ::kompoz::runtime::kt::KtVal<i32>,
    __kz_fast_limit: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Speed {
    #[doc(hidden)]
    #[allow(unused_variables, clippy::too_many_arguments)]
    fn __kz_init(self, kmh: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_state().kmh.init(kmh);
            self.__kz_state().__kz_super_limit.init(kmh + 5);
        })
    }
    #[doc(hidden)]
    fn __kz_entry0(self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                let __kz_arg0: i32 = 10;
                #[allow(unused_variables)]
                let kmh: i32 = __kz_arg0;
                self.__kz_init(kmh);
            }
        })
    }
    #[doc(hidden)]
    fn __kz_entry1(self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                let __kz_arg0: i32 = 100;
                #[allow(unused_variables)]
                let kmh: i32 = __kz_arg0;
                self.__kz_init(kmh);
            }
            self.__kz_state().__kz_fast_limit.init(120);
        })
    }
    #[doc = r" (The entries' state, made at the enum's first use: each entry's in order.)"]
    #[doc(hidden)]
    fn __kz_states() -> &'static [__KzSpeed; 2usize] {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATES : :: kompoz :: runtime :: kt :: KtSingleton < [__KzSpeed ; 2usize] > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATES.with(|s| {
            s.get(
                || {
                    [
                        __KzSpeed {
                            kmh: ::kompoz::runtime::kt::KtVal::new(),
                            __kz_super_limit: ::kompoz::runtime::kt::KtVal::new(),
                            __kz_fast_limit: ::kompoz::runtime::kt::KtVal::new(),
                        },
                        __KzSpeed {
                            kmh: ::kompoz::runtime::kt::KtVal::new(),
                            __kz_super_limit: ::kompoz::runtime::kt::KtVal::new(),
                            __kz_fast_limit: ::kompoz::runtime::kt::KtVal::new(),
                        },
                    ]
                },
                |_| {
                    Speed::SLOW.__kz_entry0();
                    Speed::FAST.__kz_entry1();
                },
            )
        })
    }
    #[doc(hidden)]
    fn __kz_state(self) -> &'static __KzSpeed {
        &Self::__kz_states()[self as usize]
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
    :: core :: cmp :: PartialOrd,
    :: core :: cmp :: Ord,
    :: core :: fmt :: Debug,
    :: kompoz :: __KotlinSerializable,
)]
#[serial_name("Shape")]
#[allow(non_camel_case_types)]
pub enum Shape {
    SQUARE,
    TRIANGLE,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shape {
    #[doc = r" The entry's name (Kotlin's `name`)."]
    pub fn name(self) -> ::std::string::String {
        ::std::string::String::from(match self {
            Shape::SQUARE => "SQUARE",
            Shape::TRIANGLE => "TRIANGLE",
        })
    }
    #[doc = r" Its place among the entries (Kotlin's `ordinal`)."]
    pub fn ordinal(self) -> i32 {
        self as i32
    }
    #[doc = r" The entries in order (Kotlin's `entries`)."]
    pub fn entries() -> ::std::vec::Vec<Shape> {
        ::std::vec![Shape::SQUARE, Shape::TRIANGLE]
    }
    #[doc = r" The entries in order (Kotlin's `values()`)."]
    pub fn values() -> ::std::vec::Vec<Shape> {
        ::std::vec![Shape::SQUARE, Shape::TRIANGLE]
    }
    #[doc = r" The entry of a name (Kotlin's `valueOf`: an IllegalArgumentException for another name)."]
    #[track_caller]
    pub fn value_of(value: impl ::core::convert::Into<::std::string::String>) -> Shape {
        let value: ::std::string::String = value.into();
        match value.as_str() {
            "SQUARE" => Shape::SQUARE,
            "TRIANGLE" => Shape::TRIANGLE,
            _ => ::kompoz::runtime::kt::panic_kt(
                "IllegalArgumentException",
                &::std::format!("{}{}", "No enum constant Shape.", value),
            ),
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Shape {
    pub fn sides(self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            #[allow(unreachable_patterns)]
            match self {
                Shape::SQUARE => {
                    #[allow(unused_imports)]
                    use ::kompoz::runtime::kt::ext::*;
                    ::kompoz::runtime::named_args!({ 4 })
                }
                Shape::TRIANGLE => {
                    #[allow(unused_imports)]
                    use ::kompoz::runtime::kt::ext::*;
                    ::kompoz::runtime::named_args!({ 3 })
                }
                _ => ::core::unreachable!(),
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Shape {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Shape {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&self.name());
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Shape {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&self.name())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Shape {
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        ::kompoz::runtime::SavedValue::String(self.name())
    }
    fn restore(saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let name = saved.as_str()?;
        Self::entries().into_iter().find(|e| e.name() == name)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct BaseBase {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl BaseBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        BaseBase {}
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait BaseOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_base(&self) -> &BaseBase;
    #[doc(hidden)]
    fn __kz_base_init(&self) {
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
pub fn Base() -> Base {
    Base::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Base {
    #[doc(hidden)]
    pub fn __kz_new() -> Base {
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
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        BaseOpen::__kz_base_init(self);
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
// error 51:18: an enum class can't extend a class (Kotlin's rule): it implements interfaces only
