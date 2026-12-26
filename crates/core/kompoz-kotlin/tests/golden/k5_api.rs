::kompoz::__kompoz_feature_filekit!("rememberFilePickerLauncher");
::kompoz::__kompoz_feature_material3!("Button");
::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Tri {
    pub inset: f32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Tri(#[default(0_f32)] inset: f32) -> Tri {
    Tri::__kz_new(inset)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Tri {
    #[doc(hidden)]
    pub fn __kz_new(inset: f32) -> Tri {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Tri>(
            ::core::option::Option::Some("Tri"),
            ::core::option::Option::Some("Tri"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Tri>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Tri(d)), { Tri { inset } })
    }
    pub fn inset(&self) -> f32 {
        self.inset
    }
    pub fn component1(&self) -> f32 {
        self.inset()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Tri {
    pub fn copy(&self, # [default (self . inset)] inset: f32) -> Tri {
        Tri::__kz_new(inset)
    }
    pub fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: Density) -> Outline {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&size, &layout_direction, &density);
        ::kompoz::runtime::named_args!({ Outline::Rectangle(size.to_rect()) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Tri {
    fn eq(&self, other: &Self) -> bool {
        true && ::kompoz::runtime::kt::KtBits::kt_bits(&self.inset)
            == ::kompoz::runtime::kt::KtBits::kt_bits(&other.inset)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Tri {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&::kompoz::runtime::kt::KtBits::kt_bits(&self.inset), state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Tri {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Tri {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Tri {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Tri(");
        __kz_out.push_str("inset=");
        (&::kompoz::runtime::kt::KtProbe(&self.inset)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Tri {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Tri {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shape for Tri {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
        Tri::create_outline(self, size, layout_direction, ::core::clone::Clone::clone(density))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzBlob {
    grown: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Blob {
    #[doc(hidden)]
    pub __kz_this: ::kompoz::runtime::kt::KtThreadBound<::std::rc::Rc<__KzBlob>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Blob(grown: i32) -> Blob {
    Blob::__kz_new(grown)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Blob {
    #[doc(hidden)]
    pub fn __kz_new(grown: i32) -> Blob {
        ::kompoz::runtime::kt::kt_class_named::<Blob>(
            ::core::option::Option::Some("Blob"),
            ::core::option::Option::Some("Blob"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Blob>(::core::option::Option::None);
        let __kz_this = Blob {
            __kz_this: ::kompoz::runtime::kt::KtThreadBound::new(::std::rc::Rc::new(__KzBlob {
                grown: ::kompoz::runtime::kt::KtVar::new(),
            })),
        };
        __kz_this.__kz_init(grown);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, grown: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.grown.set(grown);
        ::kompoz::runtime::named_args!({})
    }
    pub fn grown(&self) -> i32 {
        self.__kz_this.grown.get()
    }
    pub fn set_grown(&self, value: i32) {
        self.__kz_this.grown.set(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Blob {
    pub fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: Density) -> Outline {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&size, &layout_direction, &density);
        ::kompoz::runtime::named_args!({
            self.set_grown(self.grown() + 1);
            return Outline::Rectangle(size.to_rect());
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Blob {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Blob {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Blob {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Blob {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Blob {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Blob",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Blob {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Blob {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shape for Blob {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
        Blob::create_outline(self, size, layout_direction, ::core::clone::Clone::clone(density))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzNoIndication {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
)]
pub struct NoIndication {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for NoIndication {
    fn default() -> Self {
        NoIndication::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl NoIndication {
    #[doc(hidden)]
    pub fn __kz_object() -> NoIndication {
        let _ = Self::__kz_state();
        NoIndication {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzNoIndication {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzNoIndication > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzNoIndication {}, |_| NoIndication {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<NoIndication>(
            ::core::option::Option::Some("NoIndication"),
            ::core::option::Option::Some("NoIndication"),
        );
        ::kompoz::runtime::kt::kt_object_class::<NoIndication>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl NoIndication {
    pub fn create(&self, interaction_source: InteractionSource) -> Box<dyn ModifierNode> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&interaction_source,);
        ::kompoz::runtime::named_args!({
            {
                #[allow(non_camel_case_types, clippy::type_complexity)]
                struct __KzObject {
                    #[doc(hidden)]
                    pub __kz_super: ::kompoz::runtime::kt::KtVal<ModifierNodeImpl>,
                }
                #[allow(non_snake_case, clippy::all)]
                impl ModifierNodeBase for __KzObject {
                    fn modifier_node_impl(&self) -> &ModifierNodeImpl {
                        (&self.__kz_super).get_ref()
                    }
                }
                let __kz_o = __KzObject { __kz_super: ::kompoz::runtime::kt::KtVal::new() };
                (&__kz_o).__kz_super.init(ModifierNodeImpl::new());
                let __kz_object1: ::std::rc::Rc<dyn ModifierNodeBase> = ::std::rc::Rc::new(__kz_o);
                __kz_object1
            }
        })
    }
    pub fn hash_code_kt(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ -1 })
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
        ::kompoz::runtime::named_args!({
            ::kompoz::runtime::kt::eq_object(
                ::core::option::Option::Some(self),
                ::core::option::Option::as_deref(&other),
            )
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for NoIndication {
    fn kt_hash_code(&self) -> i32 {
        self.hash_code_kt()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for NoIndication {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "NoIndication",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for NoIndication {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for NoIndication {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Indication for NoIndication {
    fn as_node_factory(&self) -> ::core::option::Option<&dyn IndicationNodeFactory> {
        ::core::option::Option::Some(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl IndicationNodeFactory for NoIndication {
    fn create(&self, interaction_source: InteractionSource) -> ::std::boxed::Box<dyn ModifierNode> {
        NoIndication::create(self, interaction_source)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn kind(s: ::std::sync::Arc<dyn Shape>) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Tri(d), Blob(r)), {
        {
            let __kz_w2 = s.clone();
            if let ::core::option::Option::Some(s) =
                ::kompoz::runtime::kt::KtAs::<Tri>::kt_as_safe(&::kompoz::runtime::kt::KtDyn::of(&*__kz_w2))
            {
                ::kompoz::runtime::kt::template!("tri ", s.inset())
            } else if let ::core::option::Option::Some(s) =
                ::kompoz::runtime::kt::KtAs::<Blob>::kt_as_safe(&::kompoz::runtime::kt::KtDyn::of(&*__kz_w2))
            {
                ::kompoz::runtime::kt::template!("blob ", s.grown())
            } else {
                ::std::string::String::from("other")
            }
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn as_tri(s: ::std::sync::Arc<dyn Shape>) -> ::core::option::Option<Tri> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Tri(d)), {
        ::kompoz::runtime::kt::KtAs::<Tri>::kt_as_safe(&::kompoz::runtime::kt::KtDyn::of(&*s))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn blob_of(s: ::std::sync::Arc<dyn Shape>) -> Blob {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Blob(r)), {
        ::kompoz::runtime::kt::KtAs::<Blob>::kt_as(&::kompoz::runtime::kt::KtDyn::of(&*s))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn is_blob(s: impl ::core::convert::Into<::core::option::Option<::std::sync::Arc<dyn Shape>>>) -> bool {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let s: ::core::option::Option<::std::sync::Arc<dyn Shape>> = ::core::convert::Into::into(s);
    ::kompoz::runtime::named_args!(types(Blob(r)), {
        ::kompoz::runtime::kt::kt_is::<Blob, _>(&::kompoz::runtime::kt::KtDyn(::core::option::Option::as_deref(&s)))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn name_of(s: ::std::sync::Arc<dyn Shape>) -> ::core::option::Option<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::core::option::Option::map({ KClass::of_value(&*s) }.simple_name(), ::std::string::String::from)
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn or_dash(n: impl ::core::convert::Into<::core::option::Option<::std::string::String>>) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let n: ::core::option::Option<::std::string::String> = ::core::convert::Into::into(n);
    ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::elvis(n.clone(), || ::std::string::String::from("-")) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn names(s: ::std::sync::Arc<dyn Shape>) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let n: ::core::option::Option<::std::string::String> =
            ::core::option::Option::map({ KClass::of_value(&*s) }.simple_name(), ::std::string::String::from);
        return ::kompoz::runtime::kt::template!(
            or_dash(n.clone()),
            " ",
            or_dash(::core::option::Option::map(
                { KClass::of_value(&*s) }.qualified_name(),
                ::std::string::String::from
            )),
            " ",
            ::kompoz::runtime::kt::elvis(
                ::core::option::Option::map({ KClass::of_value(&*s) }.simple_name(), ::std::string::String::from),
                || ::std::string::String::from("?")
            )
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn indication() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let i: ::std::rc::Rc<dyn Indication> = ::std::rc::Rc::new(NoIndication::__kz_object());
        return ::kompoz::runtime::kt::template!(
            ::core::option::Option::map({ KClass::of_value(&*i) }.simple_name(), ::std::string::String::from),
            " ",
            ::core::option::Option::map(
                KClass::of_type::<NoIndication>()
                    .named(::core::option::Option::Some("NoIndication"), ::core::option::Option::Some("NoIndication"))
                    .qualified_name(),
                ::std::string::String::from
            )
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn api_classes() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::template!(
            ::kompoz::runtime::kt::template!(
                ::core::option::Option::map(KClass::of_type::<dyn Shape>().simple_name(), ::std::string::String::from),
                " ",
                ::core::option::Option::map(
                    KClass::of_type::<RoundedCornerShape>().simple_name(),
                    ::std::string::String::from
                ),
                " ",
                ::core::option::Option::map(
                    KClass::of_type::<LayoutDirection>().simple_name(),
                    ::std::string::String::from
                ),
                " "
            ),
            ::kompoz::runtime::kt::template!(
                ::core::option::Option::map(
                    KClass::of_type::<dyn ModifierNodeBase>().kotlin_simple_name("Node").simple_name(),
                    ::std::string::String::from
                ),
                " ",
                KClass::of_type::<dyn Shape>() == KClass::of_type::<RoundedCornerShape>()
            )
        )
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Picks(log: impl ::core::ops::Fn(::std::string::String) + 'static) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let many = remember_file_picker_launcher_multiple_with_state(
        FileKitMode::MultipleWithState(::core::option::Option::Some(3)),
        {
            let log = ::kompoz::runtime::__private::capture(&log);
            move |state| {
                {
                    let __kz_w3 = state.clone();
                    if let ::core::option::Option::Some(state) = ::kompoz::runtime::kt::KtAs::<
                        FileKitPickerStateCompleted<::std::vec::Vec<PlatformFile>>,
                    >::kt_as_safe(&__kz_w3)
                    {
                        log(::kompoz::runtime::kt::template!(::kompoz::runtime::kt::KtList::size(&state.result())));
                    } else {
                    }
                }
                if let ::core::option::Option::Some(state) = ::kompoz::runtime::kt::KtAs::<
                    FileKitPickerStateCompleted<::std::vec::Vec<PlatformFile>>,
                >::kt_as_safe(&state)
                {
                    log(::kompoz::runtime::kt::KtList::join_to_string(
                        &state.result(),
                        ", ",
                        "",
                        "",
                        -1,
                        "...",
                        ::core::option::Option::Some(&|it| it.name()),
                    ));
                }
                let done = :: kompoz :: runtime :: kt :: KtAs :: < FileKitPickerStateCompleted < :: std :: vec :: Vec < PlatformFile > > > :: kt_as_safe (& state) ;
                log(::kompoz::runtime::kt::template!(::kompoz::runtime::kt::safe!(
                    ::kompoz::runtime::kt::safe!(done.clone(), |__kz_it4| __kz_it4.result()),
                    |__kz_it5| ::kompoz::runtime::kt::KtList::size(&__kz_it5)
                )));
            }
        },
    );
    Button(
        || {
            many.r#launch();
        },
        || {
            Text("Çok");
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn load(path: impl ::core::convert::Into<::std::string::String>) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let path: ::std::string::String = ::core::convert::Into::into(path);
    ::kompoz::runtime::named_args!({
        with_context_background(Dispatchers::IO, {
            let path = ::kompoz::runtime::__private::capture(&path);
            move || {
                let path = ::kompoz::runtime::__private::capture(&path);
                async move {
                    delay(5).await;
                    ::kompoz::runtime::kt::KtStr::length(&path) * 2
                }
            }
        })
        .await
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn here(n: i32) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        with_context_main(Dispatchers::Main, {
            let n = ::kompoz::runtime::__private::capture(&n);
            async move { n + 1 }
        })
        .await
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub async fn off_ui() -> bool {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        with_context_background(Dispatchers::Default, move || async move { on_worker_thread() }).await
    })
}
