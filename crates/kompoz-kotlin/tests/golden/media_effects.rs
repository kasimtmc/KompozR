#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn grey() -> ::std::vec::Vec<Effect> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::core::convert::identity::<::std::vec::Vec<Effect>>(::kompoz::runtime::kt::list_of([::core::convert::Into::<
            Effect,
        >::into(
            HslAdjustment::Builder().adjust_saturation(-100_f32).build(),
        )]))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn effects_of(choice: i32) -> ::std::vec::Vec<Effect> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        {
            let __kz_w1 = choice;
            if __kz_w1 == 1 {
                ::kompoz::runtime::kt::list_of([::core::convert::Into::<Effect>::into(
                    HslAdjustment::Builder().adjust_saturation(-100_f32).build(),
                )])
            } else if __kz_w1 == 2 {
                ::kompoz::runtime::kt::list_of([
                    ::core::convert::Into::<Effect>::into(
                        ScaleAndRotateTransformation::Builder().set_rotation_degrees(10_f32).build(),
                    ),
                    ::core::convert::Into::<Effect>::into(OverlayEffect::new(::kompoz::runtime::kt::list_of([
                        ::core::convert::Into::<TextureOverlay>::into(TextOverlay::create_static_text_overlay(
                            "KompozR",
                            StaticOverlaySettings::Builder().set_background_frame_anchor(0_f32, -0.7_f32).build(),
                        )),
                    ]))),
                ])
            } else {
                ::kompoz::runtime::kt::list_of([])
            }
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn mixed() -> ::std::vec::Vec<Effect> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::list_of([
            ::core::convert::Into::<Effect>::into(Presentation::create_for_height(720)),
            ::core::convert::Into::<Effect>::into(HslAdjustment::Builder().adjust_hue(30_f32).build()),
        ])
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn one(flat: bool) -> Effect {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        if flat {
            ::core::convert::Into::<Effect>::into(Presentation::create_for_height(480))
        } else {
            ::core::convert::Into::<Effect>::into(HslAdjustment::Builder().build())
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn shown() -> Effect {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let e: Effect = ::core::convert::Into::<Effect>::into(Presentation::create_for_height(360));
        let maybe: ::core::option::Option<Effect> =
            ::core::option::Option::Some(::core::convert::Into::<Effect>::into(HslAdjustment::Builder().build()));
        return e.clone();
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn count(effect: Effect) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ 1 })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn counted() -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        count(::core::convert::Into::<Effect>::into(::core::convert::Into::<Effect>::into(
            Presentation::create_for_height(240),
        )))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn overlay() -> TextureOverlay {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::core::convert::Into::<TextureOverlay>::into(TextOverlay::create_static_text_overlay(
            "A",
            StaticOverlaySettings::Builder().build(),
        ))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn guava() -> ::std::vec::Vec<Effect> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::list_of([
            ::core::convert::Into::<Effect>::into(Presentation::create_for_height(720)),
            ::core::convert::Into::<Effect>::into(HslAdjustment::Builder().build()),
        ])
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn changed(grey: bool) -> Effect {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let mut e: Effect = ::core::convert::Into::<Effect>::into(Presentation::create_for_height(360));
        if grey {
            e = ::core::convert::Into::<Effect>::into(HslAdjustment::Builder().build());
        }
        return e.clone();
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzHolder {
    effect: ::kompoz::runtime::kt::KtVal<Effect>,
    other: ::kompoz::runtime::kt::KtVal<Effect>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Holder {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzHolder>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Holder(
    # [default (:: core :: convert :: Into :: < Effect > :: into (:: core :: convert :: Into :: < Effect > :: into (Presentation :: create_for_height (720))))]
    effect: Effect,
) -> Holder {
    Holder::__kz_new(effect)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Holder {
    #[doc(hidden)]
    pub fn __kz_new(effect: Effect) -> Holder {
        ::kompoz::runtime::kt::kt_class_named::<Holder>(
            ::core::option::Option::Some("Holder"),
            ::core::option::Option::Some("Holder"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Holder>(::core::option::Option::None);
        let __kz_this = Holder {
            __kz_this: ::std::rc::Rc::new(__KzHolder {
                effect: ::kompoz::runtime::kt::KtVal::new(),
                other: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(effect);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, effect: Effect) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.effect.init(::core::clone::Clone::clone(&effect));
        ::kompoz::runtime::named_args!({
            self.__kz_this.other.init(::core::convert::Into::<Effect>::into(HslAdjustment::Builder().build()));
        })
    }
    pub fn effect(&self) -> Effect {
        self.__kz_this.effect.get()
    }
    pub fn other(&self) -> Effect {
        self.__kz_this.other.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Holder {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Holder {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Holder {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Holder {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Holder {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Holder {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Holder",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Holder {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Holder {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] pub static top_level : Effect = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (:: core :: convert :: Into :: < Effect > :: into (Presentation :: create_for_height (1080))) } ; }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn added() -> ::kompoz::runtime::kt::MutableList<Effect> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let l = ::core::convert::identity::<::kompoz::runtime::kt::MutableList<Effect>>(
            ::kompoz::runtime::kt::mutable_list_of([]),
        );
        l.add(::core::convert::Into::<Effect>::into(Presentation::create_for_height(720)));
        return l.clone();
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn effects() -> Effects {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        Effects::new(
            ::kompoz::runtime::kt::list_of([]),
            ::kompoz::runtime::kt::list_of([
                ::core::convert::Into::<Effect>::into(Presentation::create_for_height(720)),
                ::core::convert::Into::<Effect>::into(HslAdjustment::Builder().build()),
            ]),
        )
    })
}
