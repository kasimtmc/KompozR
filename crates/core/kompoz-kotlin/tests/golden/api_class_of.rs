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
pub struct __KzHome {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
    :: kompoz :: __KotlinRoute,
    :: kompoz :: runtime :: Saveable,
)]
# [saveable (object = Home :: __kz_object ())]
# [route (object = Home :: __kz_object ())]
pub struct Home {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Home {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for Home {
    fn default() -> Self {
        Home::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Home {
    #[doc(hidden)]
    pub fn __kz_object() -> Home {
        let _ = Self::__kz_state();
        Home {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzHome {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzHome > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzHome {}, |_| Home {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Home>(
            ::core::option::Option::Some("Home"),
            ::core::option::Option::Some("Home"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Home>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Home {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Home {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzHome as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Home {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str("Home");
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Home {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Home {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl NavKey for Home {}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("Home")] # [kotlin_floats] struct __KzHomeJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Home { const IS_NULLABLE : bool = < __KzHomeJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzHomeJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzHomeJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Home :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzHomeJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn shape_name(shape: ::std::sync::Arc<dyn Shape>) -> ::core::option::Option<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::core::option::Option::map({ KClass::of_value(&*shape) }.simple_name(), ::std::string::String::from)
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn names() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Tri(d), Dot()), {
        let a: ::std::sync::Arc<dyn Shape> = ::std::sync::Arc::new(rounded_corner_shape_of_size(4.dp()));
        let c: ::std::sync::Arc<dyn Shape> = ::std::sync::Arc::new(Tri());
        let p: ::std::rc::Rc<dyn Painter> = ::std::rc::Rc::new(ColorPainter(Color::Red));
        let k: ::std::rc::Rc<dyn NavKey> = ::std::rc::Rc::new(Home::__kz_object());
        let n: ::std::rc::Rc<dyn ::kompoz::ui::draw::DrawModifierNode> = ::std::rc::Rc::new(Dot());
        let m: ::std::rc::Rc<dyn ModifierNodeBase> = ::std::rc::Rc::new(Dot());
        let e: ::std::sync::Arc<dyn Easing> = ::std::sync::Arc::new(LinearEasing);
        return ::kompoz::runtime::kt::template!(
            ::kompoz::runtime::kt::template!(
                ::core::option::Option::map({ KClass::of_value(&*a) }.simple_name(), ::std::string::String::from),
                " ",
                ::core::option::Option::map({ KClass::of_value(&*c) }.qualified_name(), ::std::string::String::from),
                " ",
                ::core::option::Option::map({ KClass::of_value(&*p) }.simple_name(), ::std::string::String::from),
                " ",
                ::core::option::Option::map({ KClass::of_value(&*k) }.simple_name(), ::std::string::String::from),
                " "
            ),
            ::kompoz::runtime::kt::template!(
                ::core::option::Option::map({ KClass::of_value(&*n) }.simple_name(), ::std::string::String::from),
                " ",
                ::core::option::Option::map({ KClass::of_value(&*m) }.simple_name(), ::std::string::String::from),
                " ",
                ::core::option::Option::map({ KClass::of_value(&*e) }.simple_name(), ::std::string::String::from),
                " ",
                shape_name(::std::sync::Arc::new(CircleShape)),
                " "
            ),
            ::kompoz::runtime::kt::template!(
                { KClass::of_value(&*a) } == { KClass::of_value(&rounded_corner_shape_of_size(1.dp())) },
                " ",
                { KClass::of_value(&*a) } == { KClass::of_value(&*c) },
                " ",
                ::kompoz::runtime::kt::kt_is::<Tri, _>(&::kompoz::runtime::kt::KtDyn::of(&*c))
            )
        );
    })
}
#[allow(unused_imports)]
use ::kompoz::ui::draw::DrawModifierNode as _;
// error 15:9: write `me`'s return type: its expression's type isn't one KompozR can tell (`fun me(…): Type = …`)
