::kompoz::__kompoz_feature_material3!("Text");
::kompoz::__kompoz_feature_navigation!("NavHost");
::kompoz::__kompoz_feature_material3!("Button");
::kompoz::__kompoz_feature_navigation!("navArgument");
::kompoz::__kompoz_feature_navigation!("navDeepLink");
::kompoz::__kompoz_feature_navigation!("rememberNavController");
::kompoz::__kompoz_feature_navigation!("navOptions");
::kompoz::__kompoz_feature_material3!("SnackbarHostState");
::kompoz::__kompoz_feature_material3_adaptive!("NavigationSuiteScaffold");
::kompoz::__kompoz_feature_material3_adaptive!("NavigationSuiteItem");
::kompoz::__kompoz_feature_material3!("Scaffold");
::kompoz::__kompoz_feature_resources!("stringResource");
::kompoz::__kompoz_feature_material3!("HorizontalDivider");
::kompoz::__kompoz_feature_material3!("TextField");
::kompoz::__kompoz_feature_icons!("Icons.Filled.Home");
::kompoz::__kompoz_feature_icons!("Icons.Filled.Settings");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: __KotlinRoute, :: kompoz :: runtime :: Saveable,
)]
pub struct Detail {
    pub id: i32,
    # [route (default = :: core :: option :: Option :: None)]
    # [saveable (default = :: core :: option :: Option :: None)]
    pub tab: ::core::option::Option<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Detail {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Detail(
    id: i32,
    #[default(::core::option::Option::None)] tab: ::core::option::Option<::std::string::String>,
) -> Detail {
    Detail::__kz_new(id, tab)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Detail {
    #[doc(hidden)]
    pub fn __kz_new(id: i32, tab: ::core::option::Option<::std::string::String>) -> Detail {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Detail>(
            ::core::option::Option::Some("Detail"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Detail"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Detail>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Detail(rd)), { Detail { id, tab } })
    }
    pub fn id(&self) -> i32 {
        self.id
    }
    pub fn tab(&self) -> ::core::option::Option<::std::string::String> {
        ::core::clone::Clone::clone(&self.tab)
    }
    pub fn component1(&self) -> i32 {
        self.id()
    }
    pub fn component2(&self) -> ::core::option::Option<::std::string::String> {
        self.tab()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Detail {
    pub fn copy(
        &self,
        # [default (self . id)] id: i32,
        # [default (:: core :: clone :: Clone :: clone (& self . tab))] tab: ::core::option::Option<
            ::std::string::String,
        >,
    ) -> Detail {
        Detail::__kz_new(id, tab)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Detail {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.id, state);
        ::core::hash::Hash::hash(&self.tab, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Detail {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Detail {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Detail {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Detail(");
        __kz_out.push_str("id=");
        (&::kompoz::runtime::kt::KtProbe(&self.id)).kt_write_probe(__kz_out);
        __kz_out.push_str(", tab=");
        (&::kompoz::runtime::kt::KtProbe(&self.tab)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Detail {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Detail {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.Detail")] # [kotlin_floats] struct __KzDetailJson { # [serial_name ("id")] __kz_0 : i32 , # [serial_name ("tab")] # [default_value (:: core :: option :: Option :: None)] __kz_1 : :: core :: option :: Option < :: std :: string :: String > } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Detail { const IS_NULLABLE : bool = < __KzDetailJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzDetailJson { __kz_0 : self . id () , __kz_1 : self . tab () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzDetailJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Detail :: __kz_new (__kz_v . __kz_0 , __kz_v . __kz_1)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzDetailJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzStart {}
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
# [saveable (object = Start :: __kz_object ())]
# [route (object = Start :: __kz_object ())]
pub struct Start {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Start {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for Start {
    fn default() -> Self {
        Start::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Start {
    #[doc(hidden)]
    pub fn __kz_object() -> Start {
        let _ = Self::__kz_state();
        Start {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzStart {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzStart > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzStart {}, |_| Start {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Start>(
            ::core::option::Option::Some("Start"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Start"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Start>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Start {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Start {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzStart as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Start {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Start",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Start {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Start {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.Start")] # [kotlin_floats] struct __KzStartJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Start { const IS_NULLABLE : bool = < __KzStartJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzStartJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzStartJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Start :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzStartJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Detail(rd)))]
pub fn Navigator(nav: NavController) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let entry = nav.current_back_stack_entry_as_state();
    let route = ::kompoz::runtime::kt::safe!(
        ::kompoz::runtime::kt::safe!(::kompoz::runtime::kt::KtDelegate::get_value(&entry), |__kz_it1| __kz_it1
            .destination()),
        |__kz_it2| __kz_it2.route()
    );
    let selecting = remember(|| ::kompoz::runtime::mutable_state_of!(false));
    BackHandler(
        enabled = ::kompoz::runtime::kt::KtDelegate::get_value(&selecting),
        on_back = || {
            ::kompoz::runtime::kt::KtMutableDelegate::set_value(&selecting, false);
        },
    );
    Column(|| {
        Text(
            ::kompoz::runtime::kt::template!(
                "rota ",
                ::kompoz::runtime::kt::elvis(route.clone(), || ::std::string::String::from("yok"))
            ),
            modifier = Modifier.combined_clickable(
                on_click = || {},
                on_long_click = ::core::option::Option::Some({
                    let __kz_f3: ::std::rc::Rc<dyn ::core::ops::Fn()> = ::std::rc::Rc::new({
                        let selecting = ::kompoz::runtime::__private::capture(&selecting);
                        move || {
                            ::kompoz::runtime::kt::KtMutableDelegate::set_value(&selecting, true);
                        }
                    });
                    __kz_f3
                }),
            ),
        );
        NavHost_of(
            nav_controller = nav.clone(),
            start_destination = Start::__kz_object(),
            modifier = Modifier.size(200.dp()),
            enter_transition = |this| {
                let _ = &this;
                slide_in_horizontally(initial_offset_x = |it| it)
            },
            exit_transition = |this| {
                let _ = &this;
                slide_out_horizontally(target_offset_x = |it| -it)
            },
            builder = |this| {
                this.kompozable_of::<Start>({
                    let nav = ::kompoz::runtime::__private::capture(&nav);
                    move |this1, _| {
                        let _ = &this1;
                        Button(
                            || {
                                nav.navigate_with(Detail(id = 7, tab = ::std::string::String::from("b")), |this2| {
                                    this2.set_launch_single_top(true);
                                });
                            },
                            || {
                                Text("Aç");
                            },
                        );
                    }
                });
                this.kompozable_of::<Detail>({
                    let nav = ::kompoz::runtime::__private::capture(&nav);
                    move |this1, back_stack_entry| {
                        let _ = &this1;
                        let detail = back_stack_entry.to_route::<Detail>();
                        Text(::kompoz::runtime::kt::template!(
                            "ayrıntı ",
                            detail.id(),
                            " ",
                            ::kompoz::runtime::kt::elvis(detail.tab(), || ::std::string::String::from("-"))
                        ));
                        Button(
                            || {
                                nav.navigate_with(Start::__kz_object(), |this2| {
                                    this2.pop_up_to_of::<Start>(|this| {
                                        let _ = &this;
                                    });
                                    this2.set_launch_single_top(true);
                                });
                            },
                            || {
                                Text("Geri");
                            },
                        );
                    }
                });
                this.navigation("a/{n}", "grup", |this1| {
                    this1.kompozable(
                        "a/{n}",
                        arguments =
                            ::kompoz::runtime::kt::list_of([nav_argument("n", |this2: &mut NavArgumentBuilder| {
                                this2.set_type(NavType::IntType);
                            })]),
                        deep_links =
                            ::kompoz::runtime::kt::list_of([nav_deep_link(|this2: &mut NavDeepLinkDslBuilder| {
                                this2.set_uri_pattern(::core::option::Option::Some(::std::string::String::from(
                                    "kompoz://a/{n}",
                                )));
                            })]),
                        content = |this2, e| {
                            let _ = &this2;
                            Text(::kompoz::runtime::kt::template!(
                                "a ",
                                ::kompoz::runtime::kt::elvis(
                                    ::kompoz::runtime::kt::safe!(e.arguments(), |__kz_it4| __kz_it4.get_int("n")),
                                    || 0
                                )
                            ));
                        },
                    );
                });
            },
        );
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn NavigatorApp(on_controller: impl ::core::ops::Fn(NavHostController) + 'static) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let nav = remember_nav_controller();
    on_controller(nav.clone());
    Navigator(nav.clone());
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzShell {}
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
# [saveable (object = Shell :: __kz_object ())]
# [route (object = Shell :: __kz_object ())]
pub struct Shell {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shell {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for Shell {
    fn default() -> Self {
        Shell::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shell {
    #[doc(hidden)]
    pub fn __kz_object() -> Shell {
        let _ = Self::__kz_state();
        Shell {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzShell {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzShell > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzShell {}, |_| Shell {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Shell>(
            ::core::option::Option::Some("Shell"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Shell"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Shell>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Shell {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Shell {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzShell as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Shell {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Shell",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Shell {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Shell {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.Shell")] # [kotlin_floats] struct __KzShellJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Shell { const IS_NULLABLE : bool = < __KzShellJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzShellJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzShellJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Shell :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzShellJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzAccountGraph {}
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
# [saveable (object = AccountGraph :: __kz_object ())]
# [route (object = AccountGraph :: __kz_object ())]
pub struct AccountGraph {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl AccountGraph {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for AccountGraph {
    fn default() -> Self {
        AccountGraph::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl AccountGraph {
    #[doc(hidden)]
    pub fn __kz_object() -> AccountGraph {
        let _ = Self::__kz_state();
        AccountGraph {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzAccountGraph {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzAccountGraph > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzAccountGraph {}, |_| AccountGraph {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<AccountGraph>(
            ::core::option::Option::Some("AccountGraph"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.AccountGraph"),
        );
        ::kompoz::runtime::kt::kt_object_class::<AccountGraph>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl AccountGraph {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for AccountGraph {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzAccountGraph as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for AccountGraph {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "AccountGraph",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for AccountGraph {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for AccountGraph {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.AccountGraph")] # [kotlin_floats] struct __KzAccountGraphJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for AccountGraph { const IS_NULLABLE : bool = < __KzAccountGraphJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzAccountGraphJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzAccountGraphJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (AccountGraph :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzAccountGraphJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: __KotlinRoute, :: kompoz :: runtime :: Saveable,
)]
pub struct Member {
    pub n: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Member {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Member(n: i32) -> Member {
    Member::__kz_new(n)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Member {
    #[doc(hidden)]
    pub fn __kz_new(n: i32) -> Member {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Member>(
            ::core::option::Option::Some("Member"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Member"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Member>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Member(r)), { Member { n } })
    }
    pub fn n(&self) -> i32 {
        self.n
    }
    pub fn component1(&self) -> i32 {
        self.n()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Member {
    pub fn copy(&self, # [default (self . n)] n: i32) -> Member {
        Member::__kz_new(n)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Member {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.n, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Member {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Member {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Member {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Member(");
        __kz_out.push_str("n=");
        (&::kompoz::runtime::kt::KtProbe(&self.n)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Member {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Member {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.Member")] # [kotlin_floats] struct __KzMemberJson { # [serial_name ("n")] __kz_0 : i32 } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Member { const IS_NULLABLE : bool = < __KzMemberJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzMemberJson { __kz_0 : self . n () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzMemberJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Member :: __kz_new (__kz_v . __kz_0)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzMemberJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Member(r)))]
pub fn AppShellForms(nav: NavController) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let entry = nav.current_back_stack_entry_as_state();
    let destination =
        ::kompoz::runtime::kt::safe!(::kompoz::runtime::kt::KtDelegate::get_value(&entry), |__kz_it5| __kz_it5
            .destination());
    let in_account = ::kompoz::runtime::kt::eq_nullable(
        &::kompoz::runtime::kt::safe!(
            ::kompoz::runtime::kt::safe!(destination.clone(), |__kz_it6| __kz_it6.hierarchy()),
            |__kz_it7| ::kompoz::runtime::kt::KtList::any_that(&__kz_it7, |it| { it.has_route::<AccountGraph>() })
        ),
        &true,
    );
    let tabs = nav_options(|this: &mut NavOptionsBuilder| {
        this.pop_up_to_of::<Shell>(|this1| {
            this1.set_save_state(true);
        });
        this.set_launch_single_top(true);
        this.set_restore_state(true);
    });
    let snackbars = remember(|| SnackbarHostState());
    LaunchedEffect((), async {
        snackbars
            .show_snackbar(
                ::std::string::String::from("m"),
                action_label = ::core::option::Option::Some(::std::string::String::from("Geri al")),
                duration = ::core::option::Option::Some(SnackbarDuration::Indefinite),
            )
            .await;
    });
    let data = snackbars.current_snackbar_data();
    Column(|| {
        Text(::kompoz::runtime::kt::template!(
            "eylem ",
            ::kompoz::runtime::kt::elvis(
                ::kompoz::runtime::kt::safe!(
                    ::kompoz::runtime::kt::safe!(
                        ::kompoz::runtime::kt::safe!(data.clone(), |__kz_it8| __kz_it8.visuals()),
                        |__kz_it9| __kz_it9.action_label()
                    ),
                    |__kz_it10| ::kompoz::runtime::kt::KtStr::length(&__kz_it10)
                ),
                || 0
            )
        ));
        NavigationSuiteScaffold(
            navigation_items = || {
                NavigationSuiteItem(
                    !in_account,
                    || {
                        nav.navigate_options(
                            Shell::__kz_object(),
                            ::core::option::Option::Some(tabs.clone()),
                            ::core::option::Option::None,
                        );
                    },
                    || {
                        VectorIcon(Icons::Filled::Home(), ::core::option::Option::None);
                    },
                    label = ::core::option::Option::Some({
                        let __kz_f11: ::std::rc::Rc<dyn ::core::ops::Fn()> = ::std::rc::Rc::new(move || {
                            Text("Kabuk");
                        });
                        __kz_f11
                    }),
                );
                NavigationSuiteItem(
                    in_account,
                    || {
                        nav.navigate_options(
                            AccountGraph::__kz_object(),
                            ::core::option::Option::Some(tabs.clone()),
                            ::core::option::Option::None,
                        );
                    },
                    || {
                        VectorIcon(Icons::Filled::Settings(), ::core::option::Option::None);
                    },
                    label = ::core::option::Option::Some({
                        let __kz_f12: ::std::rc::Rc<dyn ::core::ops::Fn()> = ::std::rc::Rc::new(move || {
                            Text("Hesap");
                        });
                        __kz_f12
                    }),
                );
            },
            navigation_suite_type = NavigationSuiteType::NavigationRail,
            modifier = Modifier.weight(1_f32),
            content = || {
                NavHost_of(nav.clone(), Shell::__kz_object(), |this| {
                    this.kompozable_of::<Shell>({
                        let destination = ::kompoz::runtime::__private::capture(&destination);
                        move |this1, _| {
                            let _ = &this1;
                            Text(
                                if ::kompoz::runtime::kt::eq_nullable(
                                    &::kompoz::runtime::kt::safe!(destination.clone(), |__kz_it13| __kz_it13
                                        .has_route::<Shell>()),
                                    &true,
                                ) {
                                    ::std::string::String::from("kabuk ekranı")
                                } else {
                                    ::std::string::String::from("yolda")
                                },
                            );
                        }
                    });
                    this.navigation_of::<AccountGraph>(Member(0), |this1| {
                        this1.kompozable_of::<Member>(
                            deep_links =
                                ::kompoz::runtime::kt::list_of([nav_deep_link_of::<Member>("kompoz://member")]),
                            content = |this2, e| {
                                let _ = &this2;
                                Text(::kompoz::runtime::kt::template!("hesap ", e.to_route::<Member>().n()));
                            },
                        );
                    });
                });
            },
        );
        Text(if in_account {
            ::std::string::String::from("sekme hesap")
        } else {
            ::std::string::String::from("sekme kabuk")
        });
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn AppShellApp(on_controller: impl ::core::ops::Fn(NavHostController) + 'static) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let nav = remember_nav_controller();
    on_controller(nav.clone());
    AppShellForms(nav.clone());
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzProfile {
    resource_id: ::kompoz::runtime::kt::KtVal<i32>,
}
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
# [saveable (object = Profile :: __kz_object ())]
# [route (object = Profile :: __kz_object ())]
pub struct Profile {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Profile {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for Profile {
    fn default() -> Self {
        Profile::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Profile {
    #[doc(hidden)]
    pub fn __kz_object() -> Profile {
        let _ = Self::__kz_state();
        Profile {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzProfile {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzProfile > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| {
            s.get(|| __KzProfile { resource_id: ::kompoz::runtime::kt::KtVal::new() }, |_| Profile {}.__kz_init())
        })
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Profile>(
            ::core::option::Option::Some("Profile"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Profile"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Profile>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({
            Self::__kz_state().resource_id.init(Res::id::string::profile());
        })
    }
    pub fn resource_id(&self) -> i32 {
        Self::__kz_state().resource_id.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Profile {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Profile {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzProfile as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Profile {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Profile",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Profile {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Profile {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.Profile")] # [kotlin_floats] struct __KzProfileJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Profile { const IS_NULLABLE : bool = < __KzProfileJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzProfileJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzProfileJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Profile :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzProfileJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzScrollable {
    resource_id: ::kompoz::runtime::kt::KtVal<i32>,
}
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
# [saveable (object = Scrollable :: __kz_object ())]
# [route (object = Scrollable :: __kz_object ())]
pub struct Scrollable {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Scrollable {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for Scrollable {
    fn default() -> Self {
        Scrollable::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Scrollable {
    #[doc(hidden)]
    pub fn __kz_object() -> Scrollable {
        let _ = Self::__kz_state();
        Scrollable {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzScrollable {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzScrollable > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| {
            s.get(|| __KzScrollable { resource_id: ::kompoz::runtime::kt::KtVal::new() }, |_| Scrollable {}.__kz_init())
        })
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Scrollable>(
            ::core::option::Option::Some("Scrollable"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Scrollable"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Scrollable>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({
            Self::__kz_state().resource_id.init(Res::id::string::scrollable());
        })
    }
    pub fn resource_id(&self) -> i32 {
        Self::__kz_state().resource_id.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Scrollable {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Scrollable {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzScrollable as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Scrollable {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Scrollable",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Scrollable {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Scrollable {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.Scrollable")] # [kotlin_floats] struct __KzScrollableJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Scrollable { const IS_NULLABLE : bool = < __KzScrollableJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzScrollableJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzScrollableJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Scrollable :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzScrollableJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzDialog {
    resource_id: ::kompoz::runtime::kt::KtVal<i32>,
}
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
# [saveable (object = Dialog :: __kz_object ())]
# [route (object = Dialog :: __kz_object ())]
pub struct Dialog {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Dialog {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for Dialog {
    fn default() -> Self {
        Dialog::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Dialog {
    #[doc(hidden)]
    pub fn __kz_object() -> Dialog {
        let _ = Self::__kz_state();
        Dialog {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzDialog {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzDialog > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| {
            s.get(|| __KzDialog { resource_id: ::kompoz::runtime::kt::KtVal::new() }, |_| Dialog {}.__kz_init())
        })
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Dialog>(
            ::core::option::Option::Some("Dialog"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Dialog"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Dialog>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({
            Self::__kz_state().resource_id.init(Res::id::string::dialog());
        })
    }
    pub fn resource_id(&self) -> i32 {
        Self::__kz_state().resource_id.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Dialog {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Dialog {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzDialog as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Dialog {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Dialog",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Dialog {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Dialog {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.Dialog")] # [kotlin_floats] struct __KzDialogJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Dialog { const IS_NULLABLE : bool = < __KzDialogJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzDialogJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzDialogJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Dialog :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzDialogJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: __KotlinRoute, :: kompoz :: runtime :: Saveable,
)]
pub struct Dashboard {
    # [route (default = :: core :: option :: Option :: Some (:: std :: string :: String :: from ("no value given")))]
    # [saveable (default = :: core :: option :: Option :: Some (:: std :: string :: String :: from ("no value given")))]
    #[saveable(name = "userId")]
    pub user_id: ::core::option::Option<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Dashboard {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Dashboard(
    #[default(::core::option::Option::Some(::std::string::String::from("no value given")))]
    user_id: ::core::option::Option<::std::string::String>,
) -> Dashboard {
    Dashboard::__kz_new(user_id)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Dashboard {
    #[doc(hidden)]
    pub fn __kz_new(user_id: ::core::option::Option<::std::string::String>) -> Dashboard {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Dashboard>(
            ::core::option::Option::Some("Dashboard"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Dashboard"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Dashboard>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Dashboard(d)), { Dashboard { user_id } })
    }
    pub fn user_id(&self) -> ::core::option::Option<::std::string::String> {
        ::core::clone::Clone::clone(&self.user_id)
    }
    pub fn component1(&self) -> ::core::option::Option<::std::string::String> {
        self.user_id()
    }
    #[allow(non_upper_case_globals)]
    pub const Companion: DashboardCompanion = DashboardCompanion {};
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Dashboard {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . user_id))] user_id: ::core::option::Option<
            ::std::string::String,
        >,
    ) -> Dashboard {
        Dashboard::__kz_new(user_id)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Dashboard {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.user_id, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Dashboard {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Dashboard {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Dashboard {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Dashboard(");
        __kz_out.push_str("userId=");
        (&::kompoz::runtime::kt::KtProbe(&self.user_id)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Dashboard {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Dashboard {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.Dashboard")] # [kotlin_floats] struct __KzDashboardJson { # [serial_name ("userId")] # [default_value (:: core :: option :: Option :: Some (:: std :: string :: String :: from ("no value given")))] __kz_0 : :: core :: option :: Option < :: std :: string :: String > } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Dashboard { const IS_NULLABLE : bool = < __KzDashboardJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzDashboardJson { __kz_0 : self . user_id () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzDashboardJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Dashboard :: __kz_new (__kz_v . __kz_0)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzDashboardJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzDashboardCompanion {
    resource_id: ::kompoz::runtime::kt::KtVal<i32>,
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
pub struct DashboardCompanion {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for DashboardCompanion {
    fn default() -> Self {
        DashboardCompanion::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl DashboardCompanion {
    #[doc(hidden)]
    pub fn __kz_object() -> DashboardCompanion {
        let _ = Self::__kz_state();
        DashboardCompanion {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzDashboardCompanion {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzDashboardCompanion > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| {
            s.get(
                || __KzDashboardCompanion { resource_id: ::kompoz::runtime::kt::KtVal::new() },
                |_| DashboardCompanion {}.__kz_init(),
            )
        })
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<DashboardCompanion>(
            ::core::option::Option::Some("Companion"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Dashboard.Companion"),
        );
        ::kompoz::runtime::kt::kt_object_class::<DashboardCompanion>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({
            Self::__kz_state().resource_id.init(Res::id::string::dashboard());
        })
    }
    pub fn resource_id(&self) -> i32 {
        Self::__kz_state().resource_id.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl DashboardCompanion {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for DashboardCompanion {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzDashboardCompanion as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for DashboardCompanion {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Dashboard$Companion",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for DashboardCompanion {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for DashboardCompanion {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzNested {}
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
# [saveable (object = Nested :: __kz_object ())]
# [route (object = Nested :: __kz_object ())]
pub struct Nested {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Nested {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for Nested {
    fn default() -> Self {
        Nested::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Nested {
    #[doc(hidden)]
    pub fn __kz_object() -> Nested {
        let _ = Self::__kz_state();
        Nested {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzNested {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzNested > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzNested {}, |_| Nested {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Nested>(
            ::core::option::Option::Some("Nested"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.Nested"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Nested>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Nested {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Nested {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzNested as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Nested {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Nested",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Nested {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Nested {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.Nested")] # [kotlin_floats] struct __KzNestedJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Nested { const IS_NULLABLE : bool = < __KzNestedJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzNestedJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzNestedJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Nested :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzNestedJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: __KotlinRoute, :: kompoz :: runtime :: Saveable,
)]
pub struct NestedWithArg {
    # [route (default = :: core :: option :: Option :: Some (:: std :: string :: String :: from ("default nested arg")))]
    # [saveable (default = :: core :: option :: Option :: Some (:: std :: string :: String :: from ("default nested arg")))]
    #[saveable(name = "userId")]
    pub user_id: ::core::option::Option<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl NestedWithArg {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn NestedWithArg(
    #[default(::core::option::Option::Some(::std::string::String::from("default nested arg")))]
    user_id: ::core::option::Option<::std::string::String>,
) -> NestedWithArg {
    NestedWithArg::__kz_new(user_id)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl NestedWithArg {
    #[doc(hidden)]
    pub fn __kz_new(user_id: ::core::option::Option<::std::string::String>) -> NestedWithArg {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<NestedWithArg>(
            ::core::option::Option::Some("NestedWithArg"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.NestedWithArg"),
        );
        ::kompoz::runtime::kt::kt_object_class::<NestedWithArg>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(NestedWithArg(d)), { NestedWithArg { user_id } })
    }
    pub fn user_id(&self) -> ::core::option::Option<::std::string::String> {
        ::core::clone::Clone::clone(&self.user_id)
    }
    pub fn component1(&self) -> ::core::option::Option<::std::string::String> {
        self.user_id()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl NestedWithArg {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . user_id))] user_id: ::core::option::Option<
            ::std::string::String,
        >,
    ) -> NestedWithArg {
        NestedWithArg::__kz_new(user_id)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for NestedWithArg {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.user_id, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for NestedWithArg {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for NestedWithArg {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for NestedWithArg {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("NestedWithArg(");
        __kz_out.push_str("userId=");
        (&::kompoz::runtime::kt::KtProbe(&self.user_id)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for NestedWithArg {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for NestedWithArg {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("com.example.navigation.compose.samples.NestedWithArg")] # [kotlin_floats] struct __KzNestedWithArgJson { # [serial_name ("userId")] # [default_value (:: core :: option :: Option :: Some (:: std :: string :: String :: from ("default nested arg")))] __kz_0 : :: core :: option :: Option < :: std :: string :: String > } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for NestedWithArg { const IS_NULLABLE : bool = < __KzNestedWithArgJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzNestedWithArgJson { __kz_0 : self . user_id () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzNestedWithArgJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (NestedWithArg :: __kz_new (__kz_v . __kz_0)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzNestedWithArgJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Dashboard(d)))]
pub fn BasicNav() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let nav_controller = remember_nav_controller();
    NavHost_of(nav_controller.clone(), Profile::__kz_object(), |this| {
        this.kompozable_of::<Profile>({
            let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
            move |this1, _| {
                let _ = &this1;
                Profile(::core::convert::Into::into(nav_controller.clone()));
            }
        });
        this.kompozable_of::<Dashboard>(
            enter_transition = ::core::option::Option::Some({
                let __kz_f14: ::std::rc::Rc<
                    dyn ::core::ops::Fn(
                            &AnimatedContentTransitionScope<NavBackStackEntry>,
                        ) -> ::core::option::Option<EnterTransition>,
                > = ::std::rc::Rc::new(move |this1: &AnimatedContentTransitionScope<NavBackStackEntry>| {
                    if this1.initial_state().destination().has_route::<Scrollable>() {
                        ::core::option::Option::Some(this1.slide_into_container(SlideDirection::Start))
                    } else {
                        ::core::option::Option::None
                    }
                });
                __kz_f14
            }),
            pop_exit_transition = ::core::option::Option::Some({
                let __kz_f15: ::std::rc::Rc<
                    dyn ::core::ops::Fn(
                            &AnimatedContentTransitionScope<NavBackStackEntry>,
                        ) -> ::core::option::Option<ExitTransition>,
                > = ::std::rc::Rc::new(move |this1: &AnimatedContentTransitionScope<NavBackStackEntry>| {
                    if this1.target_state().destination().has_route::<Scrollable>() {
                        ::core::option::Option::Some(this1.slide_out_of_container(SlideDirection::End))
                    } else {
                        ::core::option::Option::None
                    }
                });
                __kz_f15
            }),
            content = |this1, _| {
                let _ = &this1;
                Dashboard_nav_controller_string_or_null(nav_controller.clone());
            },
        );
        this.kompozable_of::<Scrollable>(
            exit_transition = ::core::option::Option::Some({
                let __kz_f16: ::std::rc::Rc<
                    dyn ::core::ops::Fn(
                            &AnimatedContentTransitionScope<NavBackStackEntry>,
                        ) -> ::core::option::Option<ExitTransition>,
                > = ::std::rc::Rc::new(move |this1: &AnimatedContentTransitionScope<NavBackStackEntry>| {
                    if this1.target_state().destination().has_route::<Dashboard>() {
                        ::core::option::Option::Some(this1.slide_out_of_container(SlideDirection::Start))
                    } else {
                        ::core::option::Option::None
                    }
                });
                __kz_f16
            }),
            pop_enter_transition = ::core::option::Option::Some({
                let __kz_f17: ::std::rc::Rc<
                    dyn ::core::ops::Fn(
                            &AnimatedContentTransitionScope<NavBackStackEntry>,
                        ) -> ::core::option::Option<EnterTransition>,
                > = ::std::rc::Rc::new(move |this1: &AnimatedContentTransitionScope<NavBackStackEntry>| {
                    if this1.initial_state().destination().has_route::<Dashboard>() {
                        ::core::option::Option::Some(this1.slide_into_container(SlideDirection::End))
                    } else {
                        ::core::option::Option::None
                    }
                });
                __kz_f17
            }),
            content = |this1, _| {
                let _ = &this1;
                Scrollable(nav_controller.clone());
            },
        );
        this.dialog_of::<Dialog>({
            let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
            move |_| {
                DialogContent(nav_controller.clone());
            }
        });
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Dashboard(d)))]
pub fn NestedNavStartDestination() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let nav_controller = remember_nav_controller();
    NavHost_of(nav_controller.clone(), Nested::__kz_object(), |this| {
        this.navigation_of::<Nested>(Profile::__kz_object(), |this1| {
            this1.kompozable_of::<Profile>({
                let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
                move |this2, _| {
                    let _ = &this2;
                    Profile(::core::convert::Into::into(nav_controller.clone()));
                }
            });
        });
        this.kompozable_of::<Dashboard>({
            let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
            move |this1, _| {
                let _ = &this1;
                Dashboard_nav_controller_string_or_null(nav_controller.clone());
            }
        });
        this.kompozable_of::<Scrollable>({
            let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
            move |this1, _| {
                let _ = &this1;
                Scrollable(nav_controller.clone());
            }
        });
        this.dialog_of::<Dialog>({
            let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
            move |_| {
                DialogContent(nav_controller.clone());
            }
        });
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Dashboard(d)))]
pub fn NestedNavInGraph() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let nav_controller = remember_nav_controller();
    NavHost_of(nav_controller.clone(), Profile::__kz_object(), |this| {
        this.kompozable_of::<Profile>({
            let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
            move |this1, _| {
                let _ = &this1;
                Profile(::core::convert::Into::into(nav_controller.clone()));
            }
        });
        this.navigation_of::<Dashboard>(Nested::__kz_object(), |this1| {
            this1.kompozable_of::<Nested>({
                let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
                move |this2, _| {
                    let _ = &this2;
                    Dashboard_nav_controller_string_or_null(nav_controller.clone());
                }
            });
        });
        this.kompozable_of::<Scrollable>({
            let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
            move |this1, _| {
                let _ = &this1;
                Scrollable(nav_controller.clone());
            }
        });
        this.dialog_of::<Dialog>({
            let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
            move |_| {
                DialogContent(nav_controller.clone());
            }
        });
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Dashboard(d)))]
pub fn NavScaffold() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let nav_controller = remember_nav_controller();
    Scaffold(|inner_padding| {
        NavHost_of(
            nav_controller.clone(),
            Profile::__kz_object(),
            Modifier.padding_values(inner_padding.clone()),
            builder = |this| {
                this.kompozable_of::<Profile>({
                    let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
                    move |this1, _| {
                        let _ = &this1;
                        Profile(::core::convert::Into::into(nav_controller.clone()));
                    }
                });
                this.kompozable_of::<Dashboard>({
                    let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
                    move |this1, _| {
                        let _ = &this1;
                        Dashboard_nav_controller_string_or_null(nav_controller.clone());
                    }
                });
                this.kompozable_of::<Scrollable>({
                    let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
                    move |this1, _| {
                        let _ = &this1;
                        Scrollable(nav_controller.clone());
                    }
                });
                this.dialog_of::<Dialog>({
                    let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
                    move |_| {
                        DialogContent(nav_controller.clone());
                    }
                });
            },
        );
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Dashboard(d), NestedWithArg(d)))]
pub fn NavWithArgsInNestedGraph() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let nav_controller = remember_nav_controller();
    NavHost_of(nav_controller.clone(), Profile::__kz_object(), |this| {
        this.kompozable_of::<Profile>({
            let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
            move |this1, _| {
                let _ = &this1;
                ProfileWithArgs(nav_controller.clone());
            }
        });
        this.navigation_of::<Dashboard>(RouteClass::of::<NestedWithArg>(), |this1| {
            this1.kompozable_of::<NestedWithArg>({
                let nav_controller = ::kompoz::runtime::__private::capture(&nav_controller);
                move |this2, it| {
                    let _ = &this2;
                    let user_id = it.to_route::<NestedWithArg>().user_id();
                    Dashboard_nav_controller_string_or_null(nav_controller.clone(), user_id.clone());
                }
            });
        });
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Dashboard(d)))]
pub fn Profile(nav_controller: NavHostController) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Column(
        Modifier.fill_max_size().then(Modifier.padding(8.dp())),
        content = || {
            Text(string_resource_of_id(Profile::__kz_object().resource_id()));
            NavigateButton(string_resource_of_id(DashboardCompanion {}.resource_id()), || {
                nav_controller.navigate(Dashboard());
            });
            HorizontalDivider(color = Color::Black);
            NavigateButton(string_resource_of_id(Scrollable::__kz_object().resource_id()), || {
                nav_controller.navigate(Scrollable::__kz_object());
            });
            HorizontalDivider(color = Color::Black);
            NavigateButton(string_resource_of_id(Dialog::__kz_object().resource_id()), || {
                nav_controller.navigate(Dialog::__kz_object());
            });
            Spacer(Modifier.weight(1_f32));
            NavigateBackButton(nav_controller.clone());
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Dashboard(d)))]
pub fn ProfileWithArgs(nav_controller: NavController) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Column(
        Modifier.fill_max_size().then(Modifier.padding(8.dp())),
        content = || {
            Text(string_resource_of_id(Profile::__kz_object().resource_id()));
            HorizontalDivider(color = Color::Black);
            let state = remember_saveable(|| ::kompoz::runtime::mutable_state_of!(::std::string::String::from("")));
            Box(content = || {
                StringTextField(
                    value = state.value(),
                    on_value_change = |it| {
                        state.set_value(it.clone());
                    },
                    placeholder = ::core::option::Option::Some({
                        let __kz_f18: ::std::rc::Rc<dyn ::core::ops::Fn()> = ::std::rc::Rc::new(move || {
                            Text("Enter userId here");
                        });
                        __kz_f18
                    }),
                );
            });
            HorizontalDivider(color = Color::Black);
            NavigateButton("Dashboard with userId", || {
                nav_controller.navigate(Dashboard(state.value()));
            });
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Dashboard_nav_controller_string_or_null(
    nav_controller: NavController,
    #[default(::core::option::Option::None)] title: ::core::option::Option<::std::string::String>,
) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Column(
        Modifier.fill_max_size().then(Modifier.padding(8.dp())),
        content = || {
            Text(::kompoz::runtime::kt::elvis(title.clone(), || {
                string_resource_of_id(DashboardCompanion {}.resource_id())
            }));
            Spacer(Modifier.weight(1_f32));
            NavigateBackButton(nav_controller.clone());
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Dashboard(d)))]
pub fn Scrollable(nav_controller: NavController) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Column(
        Modifier.fill_max_size().then(Modifier.padding(8.dp())),
        content = || {
            NavigateButton(string_resource_of_id(DashboardCompanion {}.resource_id()), || {
                nav_controller.navigate(Dashboard());
            });
            LazyColumn(
                modifier = Modifier.weight(1_f32),
                content = |this| {
                    this.items_list(phrases.with(::core::clone::Clone::clone), move |phrase| {
                        let phrase = ::core::clone::Clone::clone(phrase);
                        Text(phrase.clone(), font_size = 30.sp());
                    });
                },
            );
            NavigateBackButton(nav_controller.clone());
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn DialogContent(nav_controller: NavController) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let dialog_width = 300.dp();
    let dialog_height = 300.dp();
    Column(
        Modifier.size_wh(dialog_width, dialog_height).background(Color::White).padding(8.dp()),
        content = || {
            NavigateBackButton(nav_controller.clone());
            LazyColumn(
                modifier = Modifier.weight(1_f32),
                content = |this| {
                    this.items_list(phrases.with(::core::clone::Clone::clone), move |phrase| {
                        let phrase = ::core::clone::Clone::clone(phrase);
                        Text(phrase.clone(), font_size = 16.sp());
                    });
                },
            );
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn NavigateButton(
    text: impl ::core::convert::Into<::std::string::String>,
    # [default (move | | { })] listener: impl ::core::ops::Fn() + 'static,
) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Button(
        on_click = listener,
        colors = ButtonDefaults.button_colors(container_color = Color::LightGray),
        modifier = Modifier.fill_max_width(),
        content = || {
            Text(::kompoz::runtime::kt::template!("Navigate to ", text));
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn NavigateBackButton(nav_controller: NavController) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    if ::kompoz::runtime::kt::eq_nullable(&nav_controller.current_back_stack_entry(), &LocalLifecycleOwner.current())
        && nav_controller.previous_back_stack_entry().is_some()
    {
        Button(
            on_click = || {
                nav_controller.pop_back_stack();
            },
            colors = ButtonDefaults.button_colors(container_color = Color::LightGray),
            modifier = Modifier.fill_max_width(),
            content = || {
                Text("Go to Previous screen");
            },
        );
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn NavHostPreview() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    KompozitionLocalProvider(&[::kompoz::ui::platform::LocalInspectionMode.provides(true)], || {
        Box(
            Modifier.fill_max_size().background(Color::Red),
            content = || {
                NavHost(remember_nav_controller(), "home", |this| {
                    this.kompozable("home", move |this1, _| {
                        let _ = &this1;
                        Box(
                            Modifier.fill_max_size().background(Color::Blue),
                            content = || {
                                Text(text = "test", modifier = Modifier.test_tag("text"));
                            },
                        );
                    });
                });
            },
        )
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(User(r), WrappedUUID(r)))]
pub fn ThirdPartySerializableType() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let nav_controller = remember_nav_controller();
    NavHost_of(nav_controller.clone(), User(WrappedUUID(UUID::random_uuid())), |this| {
        this.kompozable_of::<User>(
            type_map = ::kompoz::runtime::kt::map_of([::kompoz::runtime::kt::to(
                ::kompoz::runtime::kt::type_of::<WrappedUUID>(),
                <NavType as ::core::convert::From<WrappedUUIDNavType>>::from(WrappedUUIDNavType::__kz_object()),
            )]),
            content = |this1, entry| {
                let _ = &this1;
                let uuid = entry.to_route::<User>().id().uuid();
                Box(
                    Modifier.fill_max_size().background(Color::Blue),
                    content = || {
                        Text(
                            text = ::kompoz::runtime::kt::template!("uuid: ", uuid),
                            modifier = Modifier.test_tag("text"),
                        );
                    },
                );
            },
        );
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzWrappedUUIDNavType {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
)]
pub struct WrappedUUIDNavType {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for WrappedUUIDNavType {
    fn default() -> Self {
        WrappedUUIDNavType::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl WrappedUUIDNavType {
    #[doc(hidden)]
    pub fn __kz_object() -> WrappedUUIDNavType {
        let _ = Self::__kz_state();
        WrappedUUIDNavType {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzWrappedUUIDNavType {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzWrappedUUIDNavType > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzWrappedUUIDNavType {}, |_| WrappedUUIDNavType {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<WrappedUUIDNavType>(
            ::core::option::Option::Some("WrappedUUIDNavType"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.WrappedUUIDNavType"),
        );
        ::kompoz::runtime::kt::kt_object_class::<WrappedUUIDNavType>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl WrappedUUIDNavType {
    pub fn put(&self, bundle: Bundle, key: impl ::core::convert::Into<::std::string::String>, value: WrappedUUID) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let key: ::std::string::String = ::core::convert::Into::into(key);
        let _ = (&bundle, &key, &value);
        ::kompoz::runtime::named_args!({
            bundle.put_string(
                &key.clone(),
                ::core::option::Option::Some(::kompoz::runtime::kt::to_string(&value.uuid())),
            );
        })
    }
    pub fn get(
        &self,
        bundle: Bundle,
        key: impl ::core::convert::Into<::std::string::String>,
    ) -> ::core::option::Option<WrappedUUID> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let key: ::std::string::String = ::core::convert::Into::into(key);
        let _ = (&bundle, &key);
        ::kompoz::runtime::named_args!(types(WrappedUUID(r)), {
            ::core::option::Option::Some(WrappedUUID(UUID::from_string(&::kompoz::runtime::kt::not_null(
                bundle.get_string(&key.clone()),
            ))))
        })
    }
    pub fn parse_value(&self, value: impl ::core::convert::Into<::std::string::String>) -> WrappedUUID {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let value: ::std::string::String = ::core::convert::Into::into(value);
        let _ = (&value,);
        ::kompoz::runtime::named_args!(types(WrappedUUID(r)), { WrappedUUID(UUID::from_string(&value.clone())) })
    }
    pub fn serialize_as_value(&self, value: WrappedUUID) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&value,);
        ::kompoz::runtime::named_args!({
            Uri::encode(&::kompoz::runtime::kt::to_string(&value.uuid()), ::core::option::Option::None)
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for WrappedUUIDNavType {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzWrappedUUIDNavType as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for WrappedUUIDNavType {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "WrappedUUIDNavType",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for WrappedUUIDNavType {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for WrappedUUIDNavType {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<WrappedUUIDNavType> for NavType {
    fn from(o: WrappedUUIDNavType) -> NavType {
        NavType::new(o)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl NavTypeImpl for WrappedUUIDNavType {
    type Value = WrappedUUID;
    fn is_nullable_allowed(&self) -> bool {
        false
    }
    fn put(&self, bundle: &SavedState, key: &str, value: ::core::option::Option<&WrappedUUID>) {
        WrappedUUIDNavType::put(
            self,
            ::core::clone::Clone::clone(bundle),
            ::std::string::String::from(key),
            ::kompoz::runtime::kt::not_null(::core::option::Option::map(value, ::core::clone::Clone::clone)),
        )
    }
    fn get(&self, bundle: &SavedState, key: &str) -> ::core::option::Option<WrappedUUID> {
        WrappedUUIDNavType::get(self, ::core::clone::Clone::clone(bundle), ::std::string::String::from(key))
    }
    fn parse_value(&self, value: &str) -> ::core::result::Result<::core::option::Option<WrappedUUID>, NavTypeError> {
        ::core::result::Result::Ok(::core::option::Option::Some(WrappedUUIDNavType::parse_value(
            self,
            ::std::string::String::from(value),
        )))
    }
    fn serialize_as_value(&self, value: ::core::option::Option<&WrappedUUID>) -> ::std::string::String {
        WrappedUUIDNavType::serialize_as_value(
            self,
            ::kompoz::runtime::kt::not_null(::core::option::Option::map(value, ::core::clone::Clone::clone)),
        )
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzUser {
    id: ::kompoz::runtime::kt::KtVal<WrappedUUID>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: kompoz :: __KotlinRoute, :: kompoz :: __KotlinRouteValue)]
# [route (class (id : WrappedUUID))]
pub struct User {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzUser>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn User(id: WrappedUUID) -> User {
    User::__kz_new(id)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl User {
    #[doc(hidden)]
    pub fn __kz_new(id: WrappedUUID) -> User {
        ::kompoz::runtime::kt::kt_class_named::<User>(
            ::core::option::Option::Some("User"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.User"),
        );
        ::kompoz::runtime::kt::kt_object_class::<User>(::core::option::Option::None);
        let __kz_this = User { __kz_this: ::std::rc::Rc::new(__KzUser { id: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(id);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, id: WrappedUUID) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.id.init(::core::clone::Clone::clone(&id));
        ::kompoz::runtime::named_args!({})
    }
    pub fn id(&self) -> WrappedUUID {
        self.__kz_this.id.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl User {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for User {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for User {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for User {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for User {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for User {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "User",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for User {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for User {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for User {
    fn descriptor() -> ::kompoz::runtime::SerialDescriptor {
        ::kompoz::runtime::SerialDescriptor::class(
            ::core::any::type_name::<Self>(),
            ::std::vec![::kompoz::runtime::SerialElement::of::<WrappedUUID>("id", false)],
        )
    }
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        ::kompoz::runtime::SavedValue::map::<&str>([("id", ::kompoz::runtime::Saveable::save(&self.id()))])
    }
    #[allow(unused_variables, clippy::question_mark)]
    fn restore(__kz_saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let __kz_map = __kz_saved.as_map()?;
        ::core::option::Option::Some(User::__kz_new(<WrappedUUID as ::kompoz::runtime::Saveable>::restore(
            __kz_map.get("id")?,
        )?))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl User {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzWrappedUUID {
    uuid: ::kompoz::runtime::kt::KtVal<UUID>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: kompoz :: __KotlinRouteValue)]
pub struct WrappedUUID {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzWrappedUUID>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn WrappedUUID(uuid: UUID) -> WrappedUUID {
    WrappedUUID::__kz_new(uuid)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl WrappedUUID {
    #[doc(hidden)]
    pub fn __kz_new(uuid: UUID) -> WrappedUUID {
        ::kompoz::runtime::kt::kt_class_named::<WrappedUUID>(
            ::core::option::Option::Some("WrappedUUID"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.WrappedUUID"),
        );
        ::kompoz::runtime::kt::kt_object_class::<WrappedUUID>(::core::option::Option::None);
        let __kz_this = WrappedUUID {
            __kz_this: ::std::rc::Rc::new(__KzWrappedUUID { uuid: ::kompoz::runtime::kt::KtVal::new() }),
        };
        __kz_this.__kz_init(uuid);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, uuid: UUID) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.uuid.init(uuid);
        ::kompoz::runtime::named_args!({})
    }
    pub fn uuid(&self) -> UUID {
        self.__kz_this.uuid.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl WrappedUUID {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for WrappedUUID {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for WrappedUUID {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for WrappedUUID {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for WrappedUUID {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for WrappedUUID {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "WrappedUUID",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for WrappedUUID {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for WrappedUUID {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for WrappedUUID {
    fn descriptor() -> ::kompoz::runtime::SerialDescriptor {
        ::kompoz::runtime::SerialDescriptor::class(
            ::core::any::type_name::<Self>(),
            ::std::vec![::kompoz::runtime::SerialElement::of::<UUID>("uuid", false)],
        )
    }
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        ::kompoz::runtime::SavedValue::map::<&str>([(
            "uuid",
            ::kompoz::runtime::IntoSaver::into_saver(
                <KSerializer<UUID> as ::core::convert::From<UUIDSerializer>>::from(UUIDSerializer::__kz_object()),
            )
            .save(&self.uuid()),
        )])
    }
    #[allow(unused_variables, clippy::question_mark)]
    fn restore(__kz_saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let __kz_map = __kz_saved.as_map()?;
        ::core::option::Option::Some(WrappedUUID::__kz_new(
            ::kompoz::runtime::IntoSaver::<UUID>::into_saver(<KSerializer<UUID> as ::core::convert::From<
                UUIDSerializer,
            >>::from(UUIDSerializer::__kz_object()))
            .restore(__kz_map.get("uuid")?)?,
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl WrappedUUID {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzUUIDSerializer {
    descriptor: ::kompoz::runtime::kt::KtVal<SerialDescriptor>,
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
pub struct UUIDSerializer {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for UUIDSerializer {
    fn default() -> Self {
        UUIDSerializer::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl UUIDSerializer {
    #[doc(hidden)]
    pub fn __kz_object() -> UUIDSerializer {
        let _ = Self::__kz_state();
        UUIDSerializer {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzUUIDSerializer {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzUUIDSerializer > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| {
            s.get(
                || __KzUUIDSerializer { descriptor: ::kompoz::runtime::kt::KtVal::new() },
                |_| UUIDSerializer {}.__kz_init(),
            )
        })
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<UUIDSerializer>(
            ::core::option::Option::Some("UUIDSerializer"),
            ::core::option::Option::Some("com.example.navigation.compose.samples.UUIDSerializer"),
        );
        ::kompoz::runtime::kt::kt_object_class::<UUIDSerializer>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({
            Self::__kz_state().descriptor.init(PrimitiveSerialDescriptor("UUID", PrimitiveKind::STRING));
        })
    }
    pub fn descriptor(&self) -> SerialDescriptor {
        Self::__kz_state().descriptor.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl UUIDSerializer {
    pub fn deserialize(&self, decoder: Decoder) -> UUID {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&decoder,);
        ::kompoz::runtime::named_args!({ UUID::from_string(&decoder.decode_string()) })
    }
    pub fn serialize(&self, encoder: Encoder, value: UUID) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&encoder, &value);
        ::kompoz::runtime::named_args!({
            encoder.encode_string(::kompoz::runtime::kt::to_string(&value));
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for UUIDSerializer {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzUUIDSerializer as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for UUIDSerializer {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "UUIDSerializer",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for UUIDSerializer {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for UUIDSerializer {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<UUIDSerializer> for KSerializer<UUID> {
    fn from(o: UUIDSerializer) -> KSerializer<UUID> {
        KSerializer::new(o)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl KSerializerImpl for UUIDSerializer {
    type Value = UUID;
    fn descriptor(&self) -> SerialDescriptor {
        UUIDSerializer::descriptor(self)
    }
    fn deserialize(&self, decoder: &Decoder) -> UUID {
        UUIDSerializer::deserialize(self, ::core::clone::Clone::clone(decoder))
    }
    fn serialize(&self, encoder: &Encoder, value: &UUID) {
        UUIDSerializer::serialize(self, ::core::clone::Clone::clone(encoder), ::core::clone::Clone::clone(value))
    }
}
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] static phrases : :: std :: vec :: Vec < :: std :: string :: String > = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (:: kompoz :: runtime :: kt :: list_of ([:: std :: string :: String :: from ("Easy As Pie") , :: std :: string :: String :: from ("Wouldn't Harm a Fly") , :: std :: string :: String :: from ("No-Brainer") , :: std :: string :: String :: from ("Keep On Truckin'") , :: std :: string :: String :: from ("An Arm and a Leg") , :: std :: string :: String :: from ("Down To Earth") , :: std :: string :: String :: from ("Under the Weather") , :: std :: string :: String :: from ("Up In Arms") , :: std :: string :: String :: from ("Cup Of Joe") , :: std :: string :: String :: from ("Not the Sharpest Tool in the Shed") , :: std :: string :: String :: from ("Ring Any Bells?") , :: std :: string :: String :: from ("Son of a Gun") , :: std :: string :: String :: from ("Hard Pill to Swallow") , :: std :: string :: String :: from ("Close But No Cigar") , :: std :: string :: String :: from ("Beating a Dead Horse") , :: std :: string :: String :: from ("If You Can't Stand the Heat, Get Out of the Kitchen") , :: std :: string :: String :: from ("Cut To The Chase") , :: std :: string :: String :: from ("Heads Up") , :: std :: string :: String :: from ("Goody Two-Shoes") , :: std :: string :: String :: from ("Fish Out Of Water") , :: std :: string :: String :: from ("Cry Over Spilt Milk") , :: std :: string :: String :: from ("Elephant in the Room") , :: std :: string :: String :: from ("There's No I in Team") , :: std :: string :: String :: from ("Poke Fun At") , :: std :: string :: String :: from ("Talk the Talk") , :: std :: string :: String :: from ("Know the Ropes") , :: std :: string :: String :: from ("Fool's Gold") , :: std :: string :: String :: from ("It's Not Brain Surgery") , :: std :: string :: String :: from ("Fight Fire With Fire") , :: std :: string :: String :: from ("Go For Broke")])) } ; }
