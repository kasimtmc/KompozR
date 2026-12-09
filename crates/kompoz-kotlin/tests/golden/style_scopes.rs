#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait MediaPlayerStyleScope: StyleScope {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MediaPlayerStyleScope for ::kompoz::foundation::style::StyleScopeRef<'_> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait MediaPlayerStyle: ::kompoz::runtime::kt::KtObject {
    fn apply_style(&self, __kz_ext: &dyn MediaPlayerStyleScope);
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
impl dyn MediaPlayerStyle {
    #[allow(non_upper_case_globals)]
    pub const Companion: MediaPlayerStyleCompanion = MediaPlayerStyleCompanion {};
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzF: ::core::ops::Fn(&dyn MediaPlayerStyleScope) -> () + 'static> MediaPlayerStyle for __KzF {
    fn apply_style(&self, __kz_ext: &dyn MediaPlayerStyleScope) -> () {
        self(__kz_ext)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<'s> CustomStyle<dyn MediaPlayerStyleScope + 's> for dyn MediaPlayerStyle {
    fn apply_style(&self, scope: &(dyn MediaPlayerStyleScope + 's)) {
        MediaPlayerStyle::apply_style(self, scope)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for dyn MediaPlayerStyle {
    fn eq(&self, other: &Self) -> bool {
        MediaPlayerStyle::__kz_eq(self, MediaPlayerStyle::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn MediaPlayerStyle {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn MediaPlayerStyle {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(MediaPlayerStyle::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn MediaPlayerStyle {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        MediaPlayerStyle::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn MediaPlayerStyle {
    fn kt_hash_code(&self) -> i32 {
        MediaPlayerStyle::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn MediaPlayerStyle {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn MediaPlayerStyle {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn MediaPlayerStyle {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(MediaPlayerStyle::__kz_object(self), || {
            MediaPlayerStyle::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzMediaPlayerStyleCompanion {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
)]
pub struct MediaPlayerStyleCompanion {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for MediaPlayerStyleCompanion {
    fn default() -> Self {
        MediaPlayerStyleCompanion::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MediaPlayerStyleCompanion {
    #[doc(hidden)]
    pub fn __kz_object() -> MediaPlayerStyleCompanion {
        let _ = Self::__kz_state();
        MediaPlayerStyleCompanion {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzMediaPlayerStyleCompanion {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzMediaPlayerStyleCompanion > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzMediaPlayerStyleCompanion {}, |_| MediaPlayerStyleCompanion {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<MediaPlayerStyleCompanion>(
            ::core::option::Option::Some("Companion"),
            ::core::option::Option::Some("MediaPlayerStyle.Companion"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<MediaPlayerStyleCompanion>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<MediaPlayerStyleCompanion>(), |__kz_o| {
                MediaPlayerStyle::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<MediaPlayerStyleCompanion>(::core::option::Option::Some(
            |__kz_a, __kz_b| {
                __kz_a
                    .downcast_ref::<MediaPlayerStyleCompanion>()
                    .is_some_and(|__kz_a| MediaPlayerStyle::__kz_eq(__kz_a, __kz_b))
            },
        ));
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl MediaPlayerStyleCompanion {
    pub fn apply_style(&self, __kz_ext: &dyn MediaPlayerStyleScope) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for MediaPlayerStyleCompanion {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(
            Self::__kz_state() as *const __KzMediaPlayerStyleCompanion as *const ()
        )
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for MediaPlayerStyleCompanion {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "MediaPlayerStyle$Companion",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for MediaPlayerStyleCompanion {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for MediaPlayerStyleCompanion {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MediaPlayerStyle for MediaPlayerStyleCompanion {
    fn apply_style(&self, __kz_ext: &dyn MediaPlayerStyleScope) {
        MediaPlayerStyleCompanion::apply_style(self, __kz_ext)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn MediaPlayerStyle>>() {
            let o: ::std::rc::Rc<dyn MediaPlayerStyle> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<MediaPlayerStyleCompanion> for ::std::rc::Rc<dyn MediaPlayerStyle> {
    fn eq(&self, other: &MediaPlayerStyleCompanion) -> bool {
        MediaPlayerStyle::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn MediaPlayerStyle>> for MediaPlayerStyleCompanion {
    fn eq(&self, other: &::std::rc::Rc<dyn MediaPlayerStyle>) -> bool {
        MediaPlayerStyle::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn MediaPlayerStyle>> for MediaPlayerStyleCompanion {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn MediaPlayerStyle>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: named (pub trait MediaPlayerStyleToStyleExt)]
impl ::std::rc::Rc<dyn MediaPlayerStyle> {
    fn to_style(self) -> ::std::rc::Rc<dyn Style> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                let __kz_f1: ::std::rc::Rc<dyn Style> = ::std::rc::Rc::new({
                    let __kz_self = self.clone();
                    move |this1: &dyn StyleScope| {
                        let scope = ::kompoz::foundation::style::StyleScopeRef(this1);
                        ::kompoz::runtime::kt::with(scope.clone(), |this2: &mut _| __kz_self.apply_style(&*this2));
                    }
                });
                __kz_f1
            }
        })
    }
}
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] pub static playing_state_key : StyleStateKey < bool > = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (StyleStateKey :: new (false)) } ; }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: named (pub trait MediaPlayerStyleScopePlayerPlayingExt)]
impl dyn MediaPlayerStyleScope + '_ {
    fn player_playing(&self, block: impl ::core::ops::Fn()) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.state_key(&playing_state_key.with(::core::clone::Clone::clone), block);
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn MediaPlayer(
    url: impl ::core::convert::Into<::std::string::String>,
    #[default(Modifier)] modifier: Modifier,
    # [default (:: std :: rc :: Rc :: new (MediaPlayerStyleCompanion { }))] style: ::std::rc::Rc<dyn MediaPlayerStyle>,
    #[default(true)] playing: bool,
) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let style_state = remember_updated_style_state(
        ::core::option::Option::None,
        block = |state| {
            state.set(&playing_state_key.with(::core::clone::Clone::clone), playing);
        },
    );
    Box(
        modifier = modifier
            .clone()
            .styleable(::core::option::Option::Some(style_state.clone()), style = style.clone().to_style()),
        content = || {},
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn StyleStateKeySample(playing: bool) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    MediaPlayer(
        url = "https://example.com/media/video",
        modifier = Modifier.size(20.dp()),
        playing = playing,
        style = {
            let __kz_f2: ::std::rc::Rc<dyn MediaPlayerStyle> =
                ::std::rc::Rc::new(move |this: &dyn MediaPlayerStyleScope| {
                    this.border_width(2.dp());
                    this.border_color(Color::Gray);
                    this.player_playing(|| {
                        this.border_color(Color::Green);
                    });
                });
            __kz_f2
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Plain() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    MediaPlayer(url = "", modifier = Modifier.size(20.dp()).border(2.dp(), Color::Blue));
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: named (pub trait StyleScopeRedExt)]
impl dyn StyleScope + '_ {
    fn red(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.r#background(Color::Red);
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn plain_style() -> ::std::rc::Rc<dyn Style> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        {
            let __kz_f3: ::std::rc::Rc<dyn Style> = ::std::rc::Rc::new(move |this: &dyn StyleScope| {
                this.red();
                this.border_width(1.dp());
            });
            __kz_f3
        }
    })
}
