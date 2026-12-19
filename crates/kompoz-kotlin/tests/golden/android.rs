::kompoz::__kompoz_feature_material3!("Text");
::kompoz::__kompoz_feature_material3!("calculateWindowSizeClass");
::kompoz::__kompoz_feature_resources!("painterResource");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(inline)]
pub fn Tall() -> bool {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let configuration = LocalConfiguration.current();
    return configuration.screen_height_dp().dp() > 400.dp();
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn newer() -> bool {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ BuildVersion::SDK_INT() >= BuildVersionCodes::O })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Hebrew() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let preferred_locales = AndroidLocaleList::for_language_tags("HE");
    let config = Configuration::new();
    config.set_locales(preferred_locales.clone());
    let new_context = LocalContext.current().create_configuration_context(config.clone());
    KompozitionLocalProvider(
        &[LocalContext.provides(new_context.clone()), LocalConfiguration.provides(config.clone())],
        content = || Text(::kompoz::runtime::kt::to_string(&preferred_locales.get(0))),
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(inline)]
pub fn Compact() -> bool {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    calculate_window_size_class({
        let __kz_f1: ::std::rc::Rc<dyn ComponentActivity> = ::kompoz::runtime::kt::not_null(LocalActivity.current());
        __kz_f1
    })
    .width_size_class()
        == Material3WindowWidthSizeClass::Compact
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Logo() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Image(
        {
            let __kz_f2: ::std::rc::Rc<dyn Painter> = painter_resource_of_id(Res::id::drawable::logo());
            __kz_f2
        },
        ::core::option::Option::None,
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzMyActivity {
    #[doc(hidden)]
    pub __kz_super: ::kompoz::runtime::kt::KtVal<ComponentActivityImpl>,
    visits: ::kompoz::runtime::kt::KtVal<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtDelegate<Value = i32>>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct MyActivity {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMyActivity>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn MyActivity() -> MyActivity {
    MyActivity::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MyActivity {
    #[doc(hidden)]
    pub fn __kz_new() -> MyActivity {
        ::kompoz::runtime::kt::kt_class_named::<MyActivity>(
            ::core::option::Option::Some("MyActivity"),
            ::core::option::Option::Some("MyActivity"),
        );
        ::kompoz::runtime::kt::kt_object_class::<MyActivity>(::core::option::Option::None);
        let __kz_this = MyActivity {
            __kz_this: ::std::rc::Rc::new(__KzMyActivity {
                __kz_super: ::kompoz::runtime::kt::KtVal::new(),
                visits: ::kompoz::runtime::kt::KtVal::new(),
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
        self.__kz_this.__kz_super.init(ComponentActivityImpl::new());
        ::kompoz::runtime::named_args!({
            self.__kz_this.visits.init(::std::rc::Rc::new(::kompoz::runtime::kt::delegate_of::<i32, _>(
                self.saved("MyActivity.visits", move || 0),
            )));
        })
    }
    pub fn visits(&self) -> i32 {
        self.__kz_this.visits.with(|__kz_d| ::kompoz::runtime::kt::KtDelegate::get_value(__kz_d))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl MyActivity {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for MyActivity {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for MyActivity {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for MyActivity {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for MyActivity {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for MyActivity {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "MyActivity",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for MyActivity {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for MyActivity {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ComponentActivity for MyActivity {
    fn component_activity_impl(&self) -> &ComponentActivityImpl {
        (&self.__kz_this.__kz_super).get_ref()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub struct Place {
    pub name: ::std::string::String,
    pub visits: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Place(name: impl ::core::convert::Into<::std::string::String>, visits: i32) -> Place {
    let name: ::std::string::String = ::core::convert::Into::into(name);
    Place::__kz_new(name, visits)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Place {
    #[doc(hidden)]
    pub fn __kz_new(name: ::std::string::String, visits: i32) -> Place {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Place>(
            ::core::option::Option::Some("Place"),
            ::core::option::Option::Some("Place"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Place>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Place(rr)), { Place { name, visits } })
    }
    pub fn name(&self) -> ::std::string::String {
        ::core::clone::Clone::clone(&self.name)
    }
    pub fn visits(&self) -> i32 {
        self.visits
    }
    pub fn component1(&self) -> ::std::string::String {
        self.name()
    }
    pub fn component2(&self) -> i32 {
        self.visits()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Place {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . name))] name: ::std::string::String,
        # [default (self . visits)] visits: i32,
    ) -> Place {
        Place::__kz_new(name, visits)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Place {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.name, state);
        ::core::hash::Hash::hash(&self.visits, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Place {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Place {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Place {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Place(");
        __kz_out.push_str("name=");
        (&::kompoz::runtime::kt::KtProbe(&self.name)).kt_write_probe(__kz_out);
        __kz_out.push_str(", visits=");
        (&::kompoz::runtime::kt::KtProbe(&self.visits)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Place {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Place {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Parcelable for Place {
    fn describe_contents(&self) -> i32 {
        0
    }
    fn write_to_parcel(&self, dest: ::kompoz::runtime::kt::Parcel, flags: i32) {
        let _ = flags;
        dest.write_value(::kompoz::runtime::Saveable::save(&self.name()));
        dest.write_value(::kompoz::runtime::Saveable::save(&self.visits()));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Place {
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        ::kompoz::runtime::kt::save_parcelable(self)
    }
    #[allow(unused_variables, clippy::question_mark)]
    fn restore(__kz_saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let __kz_parcel = ::kompoz::runtime::kt::Parcel::of_saved_value(__kz_saved)?;
        ::core::option::Option::Some(Place::__kz_new(
            <::std::string::String as ::kompoz::runtime::Saveable>::restore(&__kz_parcel.read_value())?,
            <i32 as ::kompoz::runtime::Saveable>::restore(&__kz_parcel.read_value())?,
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub struct Item {
    pub index: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Item(index: i32) -> Item {
    Item::__kz_new(index)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Item {
    #[doc(hidden)]
    pub fn __kz_new(index: i32) -> Item {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Item>(
            ::core::option::Option::Some("Item"),
            ::core::option::Option::Some("Item"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Item>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Item(r)), { Item { index } })
    }
    pub fn index(&self) -> i32 {
        self.index
    }
    pub fn component1(&self) -> i32 {
        self.index()
    }
    #[allow(non_upper_case_globals)]
    pub const Companion: ItemCREATOR = ItemCREATOR {};
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Item {
    pub fn copy(&self, # [default (self . index)] index: i32) -> Item {
        Item::__kz_new(index)
    }
    #[doc(hidden)]
    pub fn __kz_ctor0(parcel: Parcel) -> Item {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let __kz_this: Item = ::kompoz::runtime::named_args!(types(Item(r)), Item(parcel.read_int()));
        __kz_this
    }
    pub fn describe_contents(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_companion = ItemCREATOR {};
        ::kompoz::runtime::named_args!({ 0 })
    }
    pub fn write_to_parcel(&self, dest: Parcel, flags: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_companion = ItemCREATOR {};
        let _ = (&dest, &flags);
        ::kompoz::runtime::named_args!({
            dest.write_int(self.index());
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Item {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.index, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Item {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Item {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Item {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Item(");
        __kz_out.push_str("index=");
        (&::kompoz::runtime::kt::KtProbe(&self.index)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Item {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Item {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Parcelable for Item {
    fn describe_contents(&self) -> i32 {
        Item::describe_contents(self)
    }
    fn write_to_parcel(&self, dest: Parcel, flags: i32) {
        Item::write_to_parcel(self, dest, flags)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Item {
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        ::kompoz::runtime::kt::save_parcelable(self)
    }
    #[allow(unused_variables, clippy::question_mark)]
    fn restore(__kz_saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        ::kompoz::runtime::kt::restore_parcelable(__kz_saved, |__kz_parcel| {
            ::kompoz::runtime::kt::ParcelableCreator::create_from_parcel(&Item::Companion, __kz_parcel)
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzItemCREATOR {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone,
    :: core :: marker :: Copy,
    :: core :: cmp :: PartialEq,
    :: core :: cmp :: Eq,
    :: core :: hash :: Hash,
)]
pub struct ItemCREATOR {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for ItemCREATOR {
    fn default() -> Self {
        ItemCREATOR::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ItemCREATOR {
    #[doc(hidden)]
    pub fn __kz_object() -> ItemCREATOR {
        let _ = Self::__kz_state();
        ItemCREATOR {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzItemCREATOR {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzItemCREATOR > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzItemCREATOR {}, |_| ItemCREATOR {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<ItemCREATOR>(
            ::core::option::Option::Some("CREATOR"),
            ::core::option::Option::Some("Item.CREATOR"),
        );
        ::kompoz::runtime::kt::kt_object_class::<ItemCREATOR>(::core::option::Option::None);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl ItemCREATOR {
    pub fn create_from_parcel(&self, source: Parcel) -> Item {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&source,);
        ::kompoz::runtime::named_args!(types(Item(r)), { Item::__kz_ctor0(source.clone()) })
    }
    pub fn new_array(&self, size: i32) -> ::std::vec::Vec<::core::option::Option<Item>> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&size,);
        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::array_of_nulls(size) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for ItemCREATOR {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzItemCREATOR as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for ItemCREATOR {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Item$Companion",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for ItemCREATOR {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for ItemCREATOR {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ParcelableCreator<Item> for ItemCREATOR {
    fn create_from_parcel(&self, source: Parcel) -> Item {
        ItemCREATOR::create_from_parcel(self, source)
    }
    fn new_array(&self, size: i32) -> ::std::vec::Vec<::core::option::Option<Item>> {
        ::kompoz::runtime::kt::KtNullArray::kt_null_array(ItemCREATOR::new_array(self, size))
    }
}
